fn looks_like_docker_system_output(output: &str) -> bool {
    output.contains("TYPE") && output.contains("TOTAL") && output.contains("ACTIVE")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_docker_system_output(trimmed) {
        return None;
    }

    // docker system df is already compact - just strip empty lines
    let lines: Vec<&str> = trimmed.lines().collect();
    let out: Vec<String> = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(std::string::ToString::to_string)
        .collect();

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
