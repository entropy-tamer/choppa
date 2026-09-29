fn looks_like_docker_network_output(output: &str) -> bool {
    output.contains("NETWORK ID") || output.contains("NAME")
}

fn extract_column(line: &str, start: usize, end: usize) -> String {
    if start >= line.len() {
        return String::new();
    }
    let end = if end > line.len() { line.len() } else { end };
    line[start..end].trim().to_string()
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_docker_network_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() < 2 {
        return None;
    }

    let header = lines[0];
    let name_idx = header.find("NAME")?;
    let driver_idx = header.find("DRIVER")?;
    let scope_idx = header.find("SCOPE");

    let name_bound = driver_idx;
    let driver_bound = scope_idx.unwrap_or(header.len());

    let mut out = Vec::new();
    let mut count = 0;
    for line in &lines[1..] {
        if line.trim().is_empty() {
            continue;
        }
        count += 1;

        let name = extract_column(line, name_idx, name_bound);
        let driver = extract_column(line, driver_idx, driver_bound);
        let scope = if let Some(si) = scope_idx {
            extract_column(line, si, line.len())
        } else {
            String::new()
        };

        let entry = format!("{name} ({driver})");
        let entry = if scope.is_empty() {
            entry
        } else {
            format!("{entry} {scope}")
        };
        out.push(entry);
    }

    if count == 0 {
        return Some("no networks".to_string());
    }

    out.push(format!("{count} networks"));
    Some(out.join("\n"))
}
