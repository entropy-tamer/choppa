fn looks_like_kubectl_get_output(output: &str) -> bool {
    output.contains("NAME") || output.contains("No resources found")
}

fn safe_extract(line: &str, start: usize, end: usize) -> String {
    if start >= line.len() {
        return String::new();
    }
    let end = if end > line.len() { line.len() } else { end };
    line[start..end].trim().to_string()
}

fn contains_all(s: &str, substrs: &[&str]) -> bool {
    for sub in substrs {
        if !s.contains(sub) {
            return false;
        }
    }
    true
}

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

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Some("No resources found".to_string());
    }
    if !looks_like_kubectl_get_output(trimmed) {
        return None;
    }

    // Pass through JSON/YAML output but compress JSON if possible
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return Some(crate::filters::json_compress::compress_json(value));
        }
        return None;
    }
    if trimmed.starts_with("apiVersion:") || trimmed.starts_with("kind:") {
        return None;
    }

    // Handle "No resources found" messages
    if trimmed.starts_with("No resources found") {
        return Some(trimmed.to_string());
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.is_empty() {
        return None;
    }

    let header = lines[0];
    let fields: Vec<&str> = header.split_whitespace().collect();
    if fields.is_empty() {
        return None;
    }

    // Detect resource type from header and pick columns to keep
    let header_str = fields.join(" ");
    let keep_cols = if contains_all(&header_str, &["READY", "STATUS", "RESTARTS"]) {
        // Pods: NAME STATUS RESTARTS AGE
        find_indices(&fields, &["NAME", "STATUS", "RESTARTS", "AGE"])
    } else if contains_all(&header_str, &["UP-TO-DATE", "AVAILABLE"]) {
        // Deployments: NAME READY UP-TO-DATE AGE
        find_indices(&fields, &["NAME", "READY", "UP-TO-DATE", "AGE"])
    } else if contains_all(&header_str, &["TYPE", "CLUSTER-IP", "PORT(S)"]) {
        // Services: NAME TYPE CLUSTER-IP PORT(S)
        find_indices(&fields, &["NAME", "TYPE", "CLUSTER-IP", "PORT(S)"])
    } else if contains_all(&header_str, &["ROLES", "VERSION"]) {
        // Nodes: NAME STATUS ROLES AGE
        find_indices(&fields, &["NAME", "STATUS", "ROLES", "AGE"])
    } else {
        // Generic: keep first 4 columns max
        let max = 4.min(fields.len());
        (0..max).collect()
    };

    // Find column boundaries from header using position-based parsing
    let mut col_bounds = vec![(0, 0); fields.len()];
    let mut search_from = 0;
    for (i, f) in fields.iter().enumerate() {
        if let Some(idx) = header[search_from..].find(f) {
            let start = search_from + idx;
            col_bounds[i] = (start, start);
            search_from = start + f.len();
        }
    }
    // Set end boundaries
    let bounds_len = col_bounds.len();
    for i in 0..bounds_len - 1 {
        col_bounds[i].1 = col_bounds[i + 1].0;
    }
    if !col_bounds.is_empty() {
        col_bounds[bounds_len - 1].1 = header.len();
    }

    let mut out = Vec::new();
    // Build filtered header
    let header_parts: Vec<&str> = keep_cols
        .iter()
        .filter_map(|&idx| fields.get(idx).copied())
        .collect();
    out.push(header_parts.join("\t"));

    // Process data lines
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

    if out.len() <= 1 {
        return Some("No resources found".to_string());
    }

    Some(out.join("\n"))
}
