fn looks_like_docker_history_output(output: &str) -> bool {
    output.contains("IMAGE") && (output.contains("CREATED") || output.contains("SIZE"))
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
    if !looks_like_docker_history_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() < 2 {
        return None;
    }

    let header = lines[0];
    let image_idx = header.find("IMAGE")?;
    let created_idx = header.find("CREATED")?;
    let size_idx = header.find("SIZE")?;

    let created_by_idx = header.find("CREATED BY");
    let comment_idx = header.find("COMMENT");
    let size_bound = comment_idx.unwrap_or(header.len());

    let mut out = Vec::new();
    let mut count = 0;
    for line in &lines[1..] {
        if line.trim().is_empty() {
            continue;
        }

        let size = extract_column(line, size_idx, size_bound);
        if size == "0B" {
            continue;
        }

        count += 1;
        let mut image = extract_column(line, image_idx, created_idx);
        if image.len() > 12 {
            image = image[..12].to_string();
        }

        let mut created_by = String::new();
        if let Some(cbi) = created_by_idx {
            created_by = extract_column(line, cbi, size_idx);
            if created_by.len() > 60 {
                created_by = format!("{}...", &created_by[..57]);
            }
        }

        let entry = format!("{image} {size} {created_by}");
        out.push(entry.trim().to_string());
    }

    if count == 0 {
        return None;
    }

    out.push(format!("{count} layers (non-zero)"));
    Some(out.join("\n"))
}
