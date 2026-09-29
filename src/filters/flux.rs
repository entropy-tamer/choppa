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
pub fn compress_get(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains("NAME") || !trimmed.contains("READY") {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    if lines.len() < 2 {
        return None;
    }

    let header = lines[0];
    let fields: Vec<&str> = header.split_whitespace().collect();
    let keep_names = ["NAME", "READY", "MESSAGE"];
    let keep_cols = find_indices(&fields, &keep_names);
    if keep_cols.is_empty() {
        return None;
    }

    let mut suspended_idx = -1;
    for (i, f) in fields.iter().enumerate() {
        if *f == "SUSPENDED" {
            suspended_idx = i as i32;
            break;
        }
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

        let is_suspended = if suspended_idx >= 0 && (suspended_idx as usize) < col_bounds.len() {
            let suspended_val = safe_extract(
                line,
                col_bounds[suspended_idx as usize].0,
                col_bounds[suspended_idx as usize].1,
            );
            suspended_val.eq_ignore_ascii_case("true")
        } else {
            false
        };

        let mut parts = Vec::new();
        for &col_idx in &keep_cols {
            if col_idx < col_bounds.len() {
                let (start, end) = col_bounds[col_idx];
                let val = safe_extract(line, start, end);
                parts.push(val);
            }
        }

        let mut row = parts.join("\t");

        if is_suspended {
            row.push_str("\t[SUSPENDED]");
        } else if parts.len() >= 2 && !parts[1].eq_ignore_ascii_case("true") {
            row.push_str("\t[NOT READY]");
        }

        out.push(row);
    }

    Some(out.join("\n"))
}

#[must_use]
pub fn compress_reconcile(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains("✔") && !trimmed.contains("✗") {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let mut successes = Vec::new();
    let mut errors = Vec::new();
    let mut succeeded = true;

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }

        if t.starts_with("✔") {
            successes.push(t.to_string());
            continue;
        }

        let lower = t.to_lowercase();
        if t.starts_with("✗") || lower.contains("failed") || lower.contains("error") {
            errors.push(t.to_string());
            succeeded = false;
            continue;
        }

        if !succeeded && (t.starts_with("►") || t.starts_with("◎")) {
            errors.push(t.to_string());
        }
    }

    let mut out = Vec::new();
    if errors.is_empty() {
        out.extend(successes);
    } else {
        out.extend(errors);
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
