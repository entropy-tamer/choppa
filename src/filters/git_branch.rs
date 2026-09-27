fn looks_like_git_branch_output(output: &str) -> bool {
    output.contains("* ") || output.contains("remotes/")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_git_branch_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();

    let mut current = String::new();
    let mut local = Vec::new();
    let mut remote = Vec::new();

    for line in &lines {
        let name = line.trim();
        if name.is_empty() {
            continue;
        }
        if let Some(stripped) = name.strip_prefix("* ") {
            current = stripped.to_string();
        } else if name.starts_with("remotes/") {
            remote.push(name.to_string());
        } else {
            local.push(name.to_string());
        }
    }

    // Short output - show current first + local branches
    let total_branches = local.len() + remote.len() + usize::from(!current.is_empty());
    if total_branches <= 10 {
        let mut result = String::new();
        if !current.is_empty() {
            result.push_str("* ");
            result.push_str(&current);
            result.push('\n');
        }
        for b in &local {
            result.push_str("  ");
            result.push_str(b);
            result.push('\n');
        }
        for b in &remote {
            result.push_str("  ");
            result.push_str(b);
            result.push('\n');
        }
        return Some(result.trim().to_string());
    }

    // Summarize
    let mut result = String::new();
    if !current.is_empty() {
        result.push_str("* ");
        result.push_str(&current);
        result.push('\n');
    }

    // Show local branches (usually fewer)
    for b in &local {
        result.push_str("  ");
        result.push_str(b);
        result.push('\n');
    }

    // Summarize remote branches
    if !remote.is_empty() {
        result.push_str(&format!("\n{} remote branches", remote.len()));

        // Group by prefix (e.g. feat/, fix/, release/)
        let mut prefix_counts = std::collections::HashMap::new();
        for r in &remote {
            // Strip "remotes/origin/"
            let name = r;
            if let Some(idx) = name.find('/') {
                let rest = &name[idx + 1..];
                if let Some(idx2) = rest.find('/') {
                    let rest = &rest[idx2 + 1..];
                    if let Some(slash_idx) = rest.find('/') {
                        let prefix = &rest[..=slash_idx];
                        *prefix_counts.entry(prefix.to_string()).or_insert(0) += 1;
                    } else {
                        *prefix_counts.entry("other".to_string()).or_insert(0) += 1;
                    }
                }
            }
        }

        if !prefix_counts.is_empty() {
            result.push_str(": ");
            let parts: Vec<String> = prefix_counts
                .iter()
                .map(|(prefix, count)| format!("{prefix}({count})"))
                .collect();
            result.push_str(&parts.join(", "));
        }
    }

    Some(result.trim().to_string())
}
