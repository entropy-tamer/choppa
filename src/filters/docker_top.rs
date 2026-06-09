#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();

    // Short output, pass through
    if lines.len() < 20 {
        return None;
    }

    // Keep header + first 15 + tail 5
    let mut out = Vec::new();
    out.push(lines[0].to_string());
    let data_lines = &lines[1..];

    let head_count = 15;
    let tail_count = 5;
    if data_lines.len() <= head_count + tail_count {
        return None;
    }

    for item in data_lines.iter().take(head_count) {
        out.push(item.to_string());
    }
    let hidden = data_lines.len() - head_count - tail_count;
    out.push(format!("... ({hidden} processes hidden)"));
    for item in data_lines.iter().skip(data_lines.len() - tail_count) {
        out.push(item.to_string());
    }
    out.push(format!("{} processes total", data_lines.len()));

    Some(out.join("\n"))
}
