fn looks_like_brew_output(output: &str) -> bool {
    output.contains("==>") || output.contains("🍺") || output.contains("Warning:")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_brew_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    let mut out = Vec::new();

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }

        // Drop: ==> Fetching and ==> Downloading first
        if t.starts_with("==> Fetching") || t.starts_with("==> Downloading") {
            continue;
        }

        // Keep other section headers
        if t.starts_with("==>") {
            out.push(t.to_string());
            continue;
        }

        // Keep beer emoji lines (successful install)
        if t.starts_with("🍺") {
            out.push(t.to_string());
            continue;
        }

        // Keep warnings and errors
        if t.starts_with("Warning:") || t.starts_with("Error") || t.starts_with("error") {
            out.push(t.to_string());
            continue;
        }

        // Keep "already installed" and "up-to-date"
        if t.contains("already installed") || t.contains("up-to-date") {
            out.push(t.to_string());
            continue;
        }

        // Keep update summary lines
        if t.contains("Updated") && t.contains("tap") {
            out.push(t.to_string());
            continue;
        }
        if t.contains("new formulae") || t.contains("updated formulae") {
            out.push(t.to_string());
            continue;
        }

        // Drop: Downloading, Already downloaded, progress bars, checksums, bottle paths
        if t.starts_with("Downloading")
            || t.starts_with("Already downloaded:")
            || t.starts_with("==> Fetching")
            || t.starts_with('#')
            || t.starts_with("###")
            || t.contains("sha256")
            || t.contains(".tar.gz")
            || t.contains(".bottle.")
            || t.contains("Cellar/")
        {
            continue;
        }

        // Keep anything else that wasn't explicitly dropped
        out.push(t.to_string());
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
