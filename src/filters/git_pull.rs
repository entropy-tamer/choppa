#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Pass through short messages unchanged
    if trimmed == "Already up to date." || trimmed == "Already up-to-date." {
        return Some(trimmed.to_string());
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    let mut out = Vec::new();

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }

        // Remote URL
        if t.starts_with("From ") {
            out.push(t.to_string());
            continue;
        }

        // Strategy / result lines
        if t == "Fast-forward"
            || t.starts_with("Merge made by")
            || t.starts_with("Successfully rebased")
        {
            out.push(t.to_string());
            continue;
        }

        // Diffstat summary line: "N file(s) changed, ..."
        if t.contains("changed") && (t.contains("insertion") || t.contains("deletion")) {
            out.push(t.to_string());
            continue;
        }

        // Conflict and auto-merge lines — always keep
        if t.starts_with("CONFLICT")
            || t.starts_with("Auto-merging")
            || t.starts_with("Automatic merge failed")
        {
            out.push(t.to_string());
            continue;
        }

        // Create mode / delete mode lines (new/removed files)
        if t.starts_with("create mode") || t.starts_with("delete mode") {
            out.push(t.to_string());
            continue;
        }

        // Error/hint lines
        if t.starts_with("error:") || t.starts_with("fatal:") || t.starts_with("hint:") {
            out.push(t.to_string());
            continue;
        }

        // remote: lines - keep meaningful content (not progress)
        if t.starts_with("remote:") {
            let content = t.trim_start_matches("remote:").trim();
            if content.is_empty()
                || content.starts_with("Enumerating")
                || content.starts_with("Counting")
                || content.starts_with("Compressing")
                || content.starts_with("Total")
                || content.starts_with("Resolving deltas")
            {
                continue;
            }
            out.push(t.to_string());
            continue;
        }

        // Skip: transfer progress (Unpacking, Enumerating, etc.)
        // Skip: "Updating abc..def" hash range line
        // Skip: per-file diffstat lines (contain " | ")
        // The summary line above captures the totals.
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
