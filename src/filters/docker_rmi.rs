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
        // Skip "Deleted: sha256:..." - internal layer IDs, no value to the user
        if t.starts_with("Deleted: sha256:") {
            continue;
        }
        out.push(t.to_string());
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
