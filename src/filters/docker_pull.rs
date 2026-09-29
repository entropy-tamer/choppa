fn looks_like_docker_pull_output(output: &str) -> bool {
    output.contains("Pulling from") || output.contains("Digest:") || output.contains("Status:")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_docker_pull_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    let mut out = Vec::new();

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }

        // Keep: Status and Digest lines
        if t.starts_with("Status:") || t.starts_with("Digest:") {
            out.push(t.to_string());
            continue;
        }

        // Keep: final image reference (docker.io/... or other registry)
        if t.contains("docker.io/") && !t.contains("Pulling from") {
            out.push(t.to_string());
            continue;
        }

        // Keep: error lines
        let lower = t.to_lowercase();
        if lower.contains("error") || lower.contains("denied") || lower.contains("unauthorized") {
            out.push(t.to_string());
            continue;
        }

        // Drop: individual layer lines
        if t.contains(": Pull complete")
            || t.contains(": Waiting")
            || t.contains(": Downloading")
            || t.contains(": Extracting")
            || t.contains(": Verifying Checksum")
            || t.contains(": Already exists")
            || t.contains(": Download complete")
            || t.starts_with("Using default tag:")
            || t.starts_with("Pulling from")
            || t.contains("Pulling from")
        {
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
