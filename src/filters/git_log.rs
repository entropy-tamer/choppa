fn looks_like_git_log_output(output: &str) -> bool {
    output.contains("commit ") || output.lines().any(|line| line.starts_with("commit "))
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_git_log_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();

    // Detect oneline format: no line starts with "commit "
    let is_verbose = lines
        .iter()
        .any(|line| line.starts_with("commit ") && line.len() >= 47);

    if !is_verbose {
        return Some(trimmed.to_string());
    }

    // Parse verbose format into condensed one-line entries
    #[derive(Clone)]
    struct Entry {
        hash: String,
        message: String,
    }

    let mut entries = Vec::new();
    let mut current_hash = String::new();
    let mut msg_lines: Vec<String> = Vec::new();
    let mut in_header = true;

    for line in &lines {
        if line.starts_with("commit ") {
            // Flush previous entry
            if !current_hash.is_empty() {
                let msg = msg_lines
                    .iter()
                    .find(|ml| !ml.is_empty())
                    .cloned()
                    .unwrap_or_else(|| "(no message)".to_string());
                let short = if current_hash.len() > 7 {
                    &current_hash[..7]
                } else {
                    &current_hash
                };
                entries.push(Entry {
                    hash: short.to_string(),
                    message: msg,
                });
            }

            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                current_hash = parts[1].to_string();
            }
            in_header = true;
            msg_lines.clear();
            continue;
        }

        if in_header {
            if line.starts_with("Author:")
                || line.starts_with("Date:")
                || line.starts_with("Merge:")
            {
                continue;
            }
            if line.is_empty() {
                in_header = false;
                continue;
            }
        }

        if !in_header {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                msg_lines.push(trimmed.to_string());
            }
        }
    }

    // Flush last entry
    if !current_hash.is_empty() {
        let msg = msg_lines
            .iter()
            .find(|ml| !ml.is_empty())
            .cloned()
            .unwrap_or_else(|| "(no message)".to_string());
        let short = if current_hash.len() > 7 {
            &current_hash[..7]
        } else {
            &current_hash
        };
        entries.push(Entry {
            hash: short.to_string(),
            message: msg,
        });
    }

    const MAX_ENTRIES: usize = 20;
    let total = entries.len();
    let entries = if total > MAX_ENTRIES {
        &entries[..MAX_ENTRIES]
    } else {
        &entries
    };

    let mut result = String::new();
    for entry in entries {
        result.push_str(&format!("{} {}\n", entry.hash, entry.message));
    }
    if total > MAX_ENTRIES {
        result.push_str(&format!("({} more)\n", total - MAX_ENTRIES));
    }

    Some(result.trim().to_string())
}
