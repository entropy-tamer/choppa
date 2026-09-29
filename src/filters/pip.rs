use regex::Regex;

fn looks_like_pip_install_output(output: &str) -> bool {
    output.contains("Successfully installed")
        || output.contains("already satisfied")
        || output.contains("Requirement already satisfied")
}

#[must_use]
pub fn compress_install(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_pip_install_output(trimmed) {
        return None;
    }

    let re_pip_installed = Regex::new(r"(?i)^Successfully installed\s+(.+)").ok()?;
    let re_pip_up_to_date = Regex::new(r"(?i)already satisfied").ok()?;
    let re_pip_warn = Regex::new(r"(?i)^WARNING:").ok()?;
    let re_pip_err = Regex::new(r"(?i)^ERROR:").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut installed_line = String::new();
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let mut up_to_date = 0;

    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(caps) = re_pip_installed.captures(trimmed) {
            installed_line = caps[1].to_string();
            continue;
        }
        if re_pip_up_to_date.is_match(trimmed) {
            up_to_date += 1;
            continue;
        }
        if re_pip_warn.is_match(trimmed) {
            warnings.push(trimmed.to_string());
            continue;
        }
        if re_pip_err.is_match(trimmed) {
            errors.push(trimmed.to_string());
            continue;
        }
    }

    let mut out = String::new();

    if !installed_line.is_empty() {
        let pkgs: Vec<&str> = installed_line.split_whitespace().collect();
        out.push_str(&format!(
            "installed {} packages: {}",
            pkgs.len(),
            installed_line
        ));
    } else if up_to_date > 0 {
        out.push_str(&format!("{up_to_date} packages already up to date"));
    }

    for e in &errors {
        out.push_str(&format!("\n{e}"));
    }
    if !warnings.is_empty() {
        out.push_str(&format!("\n{} warnings", warnings.len()));
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}

fn looks_like_pip_list_output(output: &str) -> bool {
    output.contains("Package") && output.contains("Version") || output.contains("---")
}

#[must_use]
pub fn compress_list(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_pip_list_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let mut count = 0;
    let mut pkgs = Vec::new();
    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("---") || trimmed.starts_with("Package") {
            continue;
        }
        count += 1;
        let fields: Vec<&str> = trimmed.split_whitespace().collect();
        if !fields.is_empty() && count <= 10 {
            pkgs.push(fields[0].to_string());
        }
    }

    if count == 0 {
        return None;
    }

    let mut out = format!("{count} packages installed");
    if !pkgs.is_empty() {
        out.push_str(&format!(": {}", pkgs.join(", ")));
        if count > 10 {
            out.push_str(&format!(" ... and {} more", count - 10));
        }
    }

    Some(out)
}
