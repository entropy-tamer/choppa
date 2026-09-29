fn looks_like_kubectl_describe_output(output: &str) -> bool {
    output.contains("Name:") || output.contains("Namespace:") || output.contains("Labels:")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Compress JSON output if kubectl describe was somehow invoked with json
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return Some(crate::filters::json_compress::compress_json(value));
        }
        return None;
    }

    if !looks_like_kubectl_describe_output(trimmed) {
        return None;
    }

    let describe_skip_sections = [
        "Annotations:",
        "Conditions:",
        "Tolerations:",
        "QoS Class:",
        "Node-Selectors:",
        "Priority:",
        "Service Account:",
        "IPs:",
    ];

    let describe_strip_keys = [
        "Limits:",
        "Requests:",
        "Liveness:",
        "Readiness:",
        "Startup:",
        "Environment:",
        "Mounts:",
        "Container ID:",
        "Image ID:",
        "Host Port:",
    ];

    let lines: Vec<&str> = output.lines().collect();

    let mut out = Vec::new();
    let mut skip_section = false;
    let mut in_volumes = false;
    let mut in_events = false;
    let mut skip_sub_key = false;

    let mut event_warnings = Vec::new();
    let mut event_normals = Vec::new();

    for line in &lines {
        let trimmed = line.trim();

        // Detect top-level keys (no leading whitespace)
        let is_top_level = !line.is_empty() && !line.starts_with(' ') && !line.starts_with('\t');

        // Reset flags on new top-level section
        if is_top_level {
            skip_section = false;
            in_volumes = false;
            in_events = false;
            skip_sub_key = false;
        }

        // Check if this top-level section should be skipped
        if is_top_level {
            for sec in &describe_skip_sections {
                if line.starts_with(sec) {
                    skip_section = true;
                    break;
                }
            }
        }

        if skip_section {
            continue;
        }

        // Volumes section: keep volume names only
        if is_top_level && line.starts_with("Volumes:") {
            in_volumes = true;
            out.push("Volumes:".to_string());
            continue;
        }
        if in_volumes {
            if is_top_level {
                in_volumes = false;
            } else {
                let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                if indent <= 2 && trimmed.ends_with(':') {
                    out.push(format!("  {trimmed}"));
                }
                continue;
            }
        }

        // Events section: collect and filter
        if is_top_level && line.starts_with("Events:") {
            in_events = true;
            continue;
        }
        if in_events {
            if is_top_level {
                in_events = false;
            } else {
                if trimmed.contains("----")
                    || (trimmed.contains("Type") && trimmed.contains("Reason"))
                {
                    // Skip header/separator lines
                } else if trimmed.contains("Warning") {
                    event_warnings.push(trimmed.to_string());
                } else if trimmed.contains("Normal") {
                    event_normals.push(trimmed.to_string());
                }
                continue;
            }
        }

        // Strip verbose container sub-keys
        if !is_top_level {
            for sk in &describe_strip_keys {
                if trimmed == *sk || trimmed.starts_with(&format!("{sk} ")) {
                    skip_sub_key = true;
                    break;
                }
            }
        }

        // When in a sub-key skip, detect end by finding next peer-level key
        if skip_sub_key {
            let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
            if is_top_level {
                skip_sub_key = false;
            } else if indent <= 4 && trimmed.contains(':') {
                // New sub-key at container level - stop skipping
                skip_sub_key = false;
                // Check if this new sub-key should also be skipped
                for sk in &describe_strip_keys {
                    if trimmed == *sk || trimmed.starts_with(&format!("{sk} ")) {
                        skip_sub_key = true;
                        break;
                    }
                }
                if skip_sub_key {
                    continue;
                }
            } else {
                continue;
            }
        }

        if !skip_section && !in_volumes && !in_events {
            out.push(line.to_string());
        }
    }

    // Append filtered events
    if !event_warnings.is_empty() || !event_normals.is_empty() {
        out.push("Events:".to_string());
        for w in &event_warnings {
            out.push(format!("  {w}"));
        }
        // Keep last 5 normal events
        let start = if event_normals.len() > 5 {
            event_normals.len() - 5
        } else {
            0
        };
        if start > 0 {
            out.push(format!("  ({start} earlier Normal events hidden)"));
        }
        for n in &event_normals[start..] {
            out.push(format!("  {n}"));
        }
    }

    Some(out.join("\n"))
}
