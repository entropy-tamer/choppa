fn looks_like_kubectl_apply_output(output: &str) -> bool {
    output.contains("created")
        || output.contains("configured")
        || output.contains("unchanged")
        || output.contains("deleted")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_kubectl_apply_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let mut groups: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    let mut warnings = Vec::new();

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.to_lowercase().starts_with("warning:") {
            warnings.push(trimmed.to_string());
            continue;
        }

        // Match lines like "resource/name created" or "resource/name configured"
        for action in &["created", "configured", "unchanged", "replaced", "deleted"] {
            if trimmed.ends_with(&format!(" {action}")) {
                let resource = trimmed.trim_end_matches(&format!(" {action}"));
                groups
                    .entry(action.to_string())
                    .or_default()
                    .push(resource.to_string());
                break;
            }
        }
    }

    let total: usize = groups.values().map(std::vec::Vec::len).sum();
    if total == 0 {
        return None;
    }

    let mut out = Vec::new();
    for action in &["created", "configured", "replaced", "unchanged", "deleted"] {
        if let Some(resources) = groups.get(*action) {
            if !resources.is_empty() {
                out.push(format!(
                    "{}({}): {}",
                    action,
                    resources.len(),
                    resources.join(", ")
                ));
            }
        }
    }

    for w in &warnings {
        out.push(w.clone());
    }

    Some(out.join("\n"))
}
