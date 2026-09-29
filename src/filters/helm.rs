fn looks_like_helm_install_output(output: &str) -> bool {
    output.contains("NAME:") || output.contains("STATUS:") || output.contains("NAMESPACE:")
}

fn extract_column(line: &str, start: usize, end: usize) -> String {
    if start >= line.len() {
        return String::new();
    }
    let end = if end > line.len() { line.len() } else { end };
    line[start..end].trim().to_string()
}

#[must_use]
pub fn compress_install(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_helm_install_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let mut name = String::new();
    let mut namespace = String::new();
    let mut status = String::new();
    let mut revision = String::new();
    let mut in_notes = false;

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.starts_with("NOTES:") {
            in_notes = true;
            continue;
        }
        if in_notes {
            continue;
        }

        if trimmed.starts_with("NAME:") {
            name = trimmed.trim_start_matches("NAME:").trim().to_string();
        } else if trimmed.starts_with("NAMESPACE:") {
            namespace = trimmed.trim_start_matches("NAMESPACE:").trim().to_string();
        } else if trimmed.starts_with("STATUS:") {
            status = trimmed.trim_start_matches("STATUS:").trim().to_string();
        } else if trimmed.starts_with("REVISION:") {
            revision = trimmed.trim_start_matches("REVISION:").trim().to_string();
        }
    }

    if name.is_empty() && status.is_empty() {
        return None;
    }

    let mut parts = vec![name];
    if !status.is_empty() {
        parts.push(status);
    }

    let mut details = Vec::new();
    if !revision.is_empty() {
        details.push(format!("revision {revision}"));
    }
    if !namespace.is_empty() {
        details.push(format!("namespace {namespace}"));
    }

    let mut result = parts.join(" ");
    if !details.is_empty() {
        result.push_str(&format!(" ({})", details.join(", ")));
    }

    Some(result)
}

fn looks_like_helm_list_output(output: &str) -> bool {
    output.contains("NAME") && output.contains("NAMESPACE") && output.contains("STATUS")
}

#[must_use]
pub fn compress_list(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_helm_list_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() < 2 {
        return None;
    }

    let header = lines[0];
    let name_idx = header.find("NAME").unwrap_or(0);
    let ns_idx = header.find("NAMESPACE").unwrap_or(0);
    let status_idx = header.find("STATUS").unwrap_or(0);
    let chart_idx = header.find("CHART").unwrap_or(0);
    let app_ver_idx = header.find("APP VERSION").unwrap_or(0);

    if name_idx == 0 {
        return None;
    }

    let name_bound = if ns_idx == 0 { header.len() } else { ns_idx };

    let mut out = Vec::new();
    let mut count = 0;
    for line in &lines[1..] {
        if line.trim().is_empty() {
            continue;
        }
        count += 1;

        let name = extract_column(line, name_idx, name_bound);
        let ns = if ns_idx > 0 {
            let ns_bound = if status_idx == 0 {
                header.len()
            } else {
                status_idx
            };
            let rev_idx = header.find("REVISION").unwrap_or(0);
            let ns_bound = if rev_idx > 0 && rev_idx < ns_bound {
                rev_idx
            } else {
                ns_bound
            };
            extract_column(line, ns_idx, ns_bound)
        } else {
            String::new()
        };
        let status = if status_idx > 0 {
            let s_bound = if chart_idx == 0 {
                header.len()
            } else {
                chart_idx
            };
            extract_column(line, status_idx, s_bound)
        } else {
            String::new()
        };
        let chart = if chart_idx > 0 {
            let c_bound = if app_ver_idx == 0 {
                header.len()
            } else {
                app_ver_idx
            };
            extract_column(line, chart_idx, c_bound)
        } else {
            String::new()
        };

        let mut entry = name.clone();
        if !ns.is_empty() {
            entry.push_str(&format!(" ({ns})"));
        }
        if !status.is_empty() {
            entry.push_str(&format!(" {status}"));
        }
        if !chart.is_empty() {
            entry.push_str(&format!(" {chart}"));
        }
        out.push(entry);
    }

    if count == 0 {
        return Some("no releases".to_string());
    }

    out.push(format!("{count} releases"));
    Some(out.join("\n"))
}
