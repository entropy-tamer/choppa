fn looks_like_apt_output(output: &str) -> bool {
    output.contains("Setting up") || output.contains("Installing") || output.contains("upgraded")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_apt_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    let mut out = Vec::new();

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }

        // Keep: Setting up, Upgrading, Installing
        if t.starts_with("Setting up") || t.starts_with("Upgrading") || t.starts_with("Installing")
        {
            out.push(t.to_string());
            continue;
        }

        // Keep: summary lines
        if t.contains("upgraded,")
            || t.contains("newly installed")
            || t.contains("to remove")
            || t.contains("not upgraded")
        {
            out.push(t.to_string());
            continue;
        }

        // Keep: errors and warnings
        let lower = t.to_lowercase();
        if lower.starts_with("e:")
            || lower.starts_with("err:")
            || lower.starts_with("w:")
            || lower.starts_with("warning:")
            || lower.contains("error")
        {
            out.push(t.to_string());
            continue;
        }

        // Drop: network fetch lines
        if t.starts_with("Get:")
            || t.starts_with("Fetched")
            || t.starts_with("Reading database")
            || t.starts_with("Preparing to unpack")
            || t.starts_with("Processing triggers")
            || t.starts_with("Unpacking")
            || t.starts_with("Selecting previously")
            || t.starts_with("Reading package lists")
            || t.starts_with("Building dependency tree")
            || t.starts_with("Scanning processes")
            || t.starts_with("Scanning linux images")
        {
            continue;
        }
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
