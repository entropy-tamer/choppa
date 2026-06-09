fn looks_like_git_clone_output(output: &str) -> bool {
    output.contains("Cloning into") || output.contains("remote:")
}

#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_git_clone_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    let mut out = Vec::new();

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }

        // Keep: "Cloning into"
        if t.starts_with("Cloning into") {
            out.push(t.to_string());
            continue;
        }

        // Keep: "remote: Total"
        if t.starts_with("remote: Total") {
            out.push(t.to_string());
            continue;
        }

        // Keep: "Resolving deltas" when done
        if t.starts_with("Resolving deltas:") && t.contains("done") {
            out.push(t.to_string());
            continue;
        }

        // Keep: error lines
        let lower = t.to_lowercase();
        if lower.contains("error") ||
           lower.contains("fatal") ||
           lower.contains("warning") {
            out.push(t.to_string());
            continue;
        }

        // Drop: progress/counting lines
        if t.starts_with("remote: Enumerating") ||
           t.starts_with("remote: Counting") ||
           t.starts_with("remote: Compressing") ||
           t.starts_with("Receiving objects:") ||
           t.starts_with("remote:") {
            continue;
        }

        // Keep anything else
        out.push(t.to_string());
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
