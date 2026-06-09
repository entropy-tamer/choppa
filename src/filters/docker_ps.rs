fn looks_like_docker_ps_output(output: &str) -> bool {
    output.contains("CONTAINER ID") || output.contains("NAMES")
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
        return Some("no running containers".to_string());
    }
    if !looks_like_docker_ps_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.is_empty() {
        return Some("no running containers".to_string());
    }

    let header = lines[0];

    // Find column positions dynamically from the header
    let name_idx = header.find("NAMES")?;
    let image_idx = header.find("IMAGE")?;
    let status_idx = header.find("STATUS")?;

    // Standard docker ps has IMAGE before STATUS before NAMES.
    // Custom --format can reorder columns, breaking the bounds math - return raw.
    if image_idx > status_idx || status_idx > name_idx {
        return None;
    }

    let data_lines = &lines[1..];
    if data_lines.is_empty() {
        return Some("no running containers".to_string());
    }

    // Find column boundaries
    let command_idx = header.find("COMMAND");
    let ports_idx = header.find("PORTS");

    let image_bound = match command_idx {
        Some(cmd_idx) if cmd_idx > image_idx => cmd_idx,
        _ => status_idx,
    };
    let status_bound = match ports_idx {
        Some(p_idx) if p_idx > status_idx => p_idx,
        _ => name_idx,
    };

    let mut out = Vec::new();
    for line in data_lines {
        if line.trim().is_empty() {
            continue;
        }

        // NAMES is last column, extend to end of line
        let name = extract_column(line, name_idx, line.len());
        let image = extract_column(line, image_idx, image_bound);
        let status = extract_column(line, status_idx, status_bound);

        out.push(format!("{name} ({image}) {status}"));
    }

    if out.is_empty() {
        return Some("no running containers".to_string());
    }

    Some(out.join("\n"))
}
