fn looks_like_docker_volume_output(output: &str) -> bool {
    output.contains("VOLUME NAME") || output.contains("DRIVER")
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
    if !looks_like_docker_volume_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() < 2 {
        return None;
    }

    let header = lines[0];
    let driver_idx = header.find("DRIVER")?;
    let name_idx = header.find("VOLUME NAME")?;

    let mut out = Vec::new();
    let mut count = 0;
    for line in &lines[1..] {
        if line.trim().is_empty() {
            continue;
        }
        count += 1;

        let driver = extract_column(line, driver_idx, name_idx);
        let name = extract_column(line, name_idx, line.len());
        out.push(format!("{name} ({driver})"));
    }

    if count == 0 {
        return None;
    }

    out.push(format!("{count} volumes"));
    Some(out.join("\n"))
}
