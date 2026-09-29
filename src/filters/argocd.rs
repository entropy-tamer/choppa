fn find_indices(fields: &[&str], names: &[&str]) -> Vec<usize> {
    let mut field_map = std::collections::HashMap::new();
    for (i, f) in fields.iter().enumerate() {
        field_map.insert(*f, i);
    }
    let mut indices = Vec::new();
    for name in names {
        if let Some(&i) = field_map.get(name) {
            indices.push(i);
        }
    }
    indices
}

fn find_column_boundaries(header: &str, fields: &[&str]) -> Vec<(usize, usize)> {
    let mut bounds = vec![(0, 0); fields.len()];
    let mut search_from = 0;
    for (i, f) in fields.iter().enumerate() {
        if let Some(idx) = header[search_from..].find(f) {
            let start = search_from + idx;
            bounds[i] = (start, start);
            search_from = start + f.len();
        }
    }
    for i in 0..bounds.len() - 1 {
        bounds[i].1 = bounds[i + 1].0;
    }
    if !bounds.is_empty() {
        let bounds_len = bounds.len();
        bounds[bounds_len - 1].1 = header.len();
    }
    bounds
}

fn safe_extract(line: &str, start: usize, end: usize) -> String {
    if start >= line.len() {
        return String::new();
    }
    let end = if end > line.len() { line.len() } else { end };
    line[start..end].trim().to_string()
}

#[must_use]
pub fn compress_app_list(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains("NAME") || !trimmed.contains("STATUS") {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    if lines.len() < 2 {
        return None;
    }

    let header = lines[0];
    let fields: Vec<&str> = header.split_whitespace().collect();
    let keep_names = ["NAME", "STATUS", "HEALTH"];
    let keep_cols = find_indices(&fields, &keep_names);
    if keep_cols.is_empty() {
        return None;
    }

    let col_bounds = find_column_boundaries(header, &fields);

    let mut out = Vec::new();
    let header_parts: Vec<&str> = keep_cols
        .iter()
        .filter_map(|&idx| fields.get(idx).copied())
        .collect();
    out.push(header_parts.join("\t"));

    for line in &lines[1..] {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = Vec::new();
        for &col_idx in &keep_cols {
            if col_idx < col_bounds.len() {
                let (start, end) = col_bounds[col_idx];
                let val = safe_extract(line, start, end);
                parts.push(val);
            }
        }
        out.push(parts.join("\t"));
    }

    Some(out.join("\n"))
}

#[must_use]
pub fn compress_app_sync(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains("TIMESTAMP") && !trimmed.contains("Sync Status") {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let mut resources = Vec::new();
    let mut sync_status = String::new();
    let mut health_status = String::new();
    let mut in_table = false;

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }

        if t.starts_with("TIMESTAMP") {
            in_table = true;
            continue;
        }

        if in_table {
            if t.contains(':') && !t.starts_with("20") {
                in_table = false;
            } else {
                let fields: Vec<&str> = t.split_whitespace().collect();
                if fields.len() >= 6 {
                    let kind = fields[2];
                    let name = fields[4];
                    let status = fields[5];
                    resources.push(format!("{kind}/{name} {status}"));
                }
                continue;
            }
        }

        if t.starts_with("Sync Status:") {
            sync_status = t.trim_start_matches("Sync Status:").trim().to_string();
        } else if t.starts_with("Health Status:") {
            health_status = t.trim_start_matches("Health Status:").trim().to_string();
        }
    }

    let mut out = Vec::new();
    if !resources.is_empty() {
        out.push(resources.join("\n"));
    }
    if !sync_status.is_empty() {
        out.push(format!("Sync: {sync_status}"));
    }
    if !health_status.is_empty() {
        out.push(format!("Health: {health_status}"));
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}

#[must_use]
pub fn compress_app_get(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains("Name:") && !trimmed.contains("Sync Status") {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let keep_prefixes = [
        "Name:",
        "Sync Status:",
        "Health Status:",
        "Message:",
        "Conditions:",
        "Condition:",
        "Error:",
        "Warning:",
    ];

    let mut out = Vec::new();
    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        for prefix in &keep_prefixes {
            if t.starts_with(prefix) {
                out.push(t.to_string());
                break;
            }
        }
        let lower = t.to_lowercase();
        if (lower.contains("degraded") || lower.contains("error") || lower.contains("failed"))
            && (out.is_empty() || out.last() != Some(&t.to_string()))
        {
            out.push(t.to_string());
        }
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
