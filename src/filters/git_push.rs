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

        // Always keep
        if t == "Everything up-to-date" {
            out.push(t.to_string());
            continue;
        }
        if t.starts_with("To ") {
            out.push(t.to_string());
            continue;
        }
        // Ref update lines: "   abc..def  main -> main" or " * [new branch]" or " + [forced]"
        if t.contains("->")
            || t.starts_with("* [new")
            || t.starts_with("+ [forced")
            || t.starts_with("- [deleted")
        {
            out.push(t.to_string());
            continue;
        }
        // "Branch 'x' set up to track..."
        if t.starts_with("Branch '") {
            out.push(t.to_string());
            continue;
        }
        // Error/hint lines
        if t.starts_with("error:") || t.starts_with("fatal:") || t.starts_with("hint:") {
            out.push(t.to_string());
            continue;
        }
        // remote: lines - keep if they contain meaningful content (URL, PR, non-empty)
        if t.starts_with("remote:") {
            let content = t.trim_start_matches("remote:").trim();
            if content.is_empty() || content.starts_with("Resolving deltas") {
                continue;
            }
            out.push(t.to_string());
            continue;
        }
        // Skip progress noise: Enumerating, Counting, Compressing, Writing, Total, Delta compression
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
