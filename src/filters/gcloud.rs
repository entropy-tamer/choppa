fn is_gcloud_error(output: &str) -> bool {
    output.contains("ERROR:")
        || output.contains("error:")
        || output.starts_with("ERROR")
        || output.contains("PERMISSION_DENIED")
        || output.contains("NOT_FOUND")
        || output.contains("could not be found")
}

#[must_use]
pub fn compress_generic(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_gcloud_error(trimmed) {
        return None;
    }

    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return Some(crate::filters::json_compress::compress_json(value));
        }
        return None;
    }

    Some(filter_gcloud_table(trimmed))
}

#[must_use]
pub fn compress_instances_list(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_gcloud_error(trimmed) {
        return None;
    }

    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return Some(crate::filters::json_compress::compress_json(value));
        }
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    let mut non_empty = Vec::new();
    for l in &lines {
        let l = l.trim_end_matches('\r');
        if !l.trim().is_empty() {
            non_empty.push(l);
        }
    }

    if non_empty.is_empty() {
        return None;
    }

    let header = non_empty[0];
    let data_lines = &non_empty[1..];

    let (name_idx, zone_idx, status_idx) = find_column_indices(header);

    if name_idx < 0 {
        return Some(filter_gcloud_table(trimmed));
    }

    let mut out = Vec::new();
    out.push("NAME  ZONE  STATUS".to_string());

    for line in data_lines {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let name = field_at(&fields, name_idx);
        let zone = field_at(&fields, zone_idx);
        let status = field_at(&fields, status_idx);
        out.push(format!("{name}  {zone}  {status}"));
    }

    Some(format!(
        "Instances ({}):\n{}",
        data_lines.len(),
        out.join("\n")
    ))
}

fn find_column_indices(header: &str) -> (i32, i32, i32) {
    let mut name_idx = -1;
    let mut zone_idx = -1;
    let mut status_idx = -1;

    let fields: Vec<&str> = header.split_whitespace().collect();
    for (i, f) in fields.iter().enumerate() {
        match *f {
            "NAME" => name_idx = i as i32,
            "ZONE" => zone_idx = i as i32,
            "STATUS" => status_idx = i as i32,
            _ => {}
        }
    }
    (name_idx, zone_idx, status_idx)
}

fn field_at(fields: &[&str], idx: i32) -> String {
    if idx >= 0 && (idx as usize) < fields.len() {
        fields[idx as usize].to_string()
    } else {
        String::new()
    }
}

fn filter_gcloud_table(raw: &str) -> String {
    let lines: Vec<&str> = raw.lines().collect();
    let mut non_empty = Vec::new();
    for l in &lines {
        let l = l.trim_end_matches('\r');
        if !l.trim().is_empty() {
            non_empty.push(l);
        }
    }

    if non_empty.len() <= 1 {
        return raw.to_string();
    }

    let header = non_empty[0];
    let data_lines = &non_empty[1..];

    let extra_header = if !data_lines.is_empty() && is_separator_line(data_lines[0]) {
        format!("\n{}", data_lines[0])
    } else {
        String::new()
    };
    let data_lines = if !data_lines.is_empty() && is_separator_line(data_lines[0]) {
        &data_lines[1..]
    } else {
        data_lines
    };

    const MAX_ROWS: usize = 10;
    if data_lines.len() <= MAX_ROWS {
        return non_empty.join("\n");
    }

    let mut out = Vec::new();
    out.push(format!("{header}{extra_header}"));
    for data_line in data_lines.iter().take(MAX_ROWS.min(data_lines.len())) {
        out.push(data_line.to_string());
    }
    out.push(format!(
        "... ({} more rows, {} total)",
        data_lines.len() - MAX_ROWS,
        data_lines.len()
    ));

    out.join("\n")
}

fn is_separator_line(line: &str) -> bool {
    line.trim().starts_with("---")
}
