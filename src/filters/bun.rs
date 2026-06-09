use regex::Regex;

fn looks_like_bun_install_output(output: &str) -> bool {
    output.contains("Installed") || output.contains("Resolved") || output.contains("error")
}

#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_bun_install_output(trimmed) {
        return None;
    }

    let re_bun_installed = Regex::new(r"(?i)^Installed\s+\d+\s+packages?\s+in").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut installed_line = String::new();
    let mut errors = Vec::new();

    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if re_bun_installed.is_match(trimmed) {
            installed_line = trimmed.to_string();
            continue;
        }
        if trimmed.to_lowercase().starts_with("error") {
            errors.push(trimmed.to_string());
            continue;
        }
    }

    let mut out = String::new();
    if !installed_line.is_empty() {
        out.push_str(&installed_line);
    }
    for e in &errors {
        out.push_str(&format!("\n{e}"));
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}
