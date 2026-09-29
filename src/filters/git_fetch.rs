#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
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

        // Ref update lines: "abc..def main -> origin/main", "* [new branch]", "* [new tag]", "- [deleted]"
        if t.contains("->")
            || t.starts_with("* [new")
            || t.starts_with("- [deleted")
            || t.starts_with("+ [forced")
        {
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

        // Skip transfer progress noise
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
