use regex::Regex;

fn looks_like_pnpm_install_output(output: &str) -> bool {
    output.contains("Packages:") || output.contains("Progress:") || output.contains("WARN") || output.contains("ERROR")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_pnpm_install_output(trimmed) {
        return None;
    }

    let re_pnpm_packages = Regex::new(r"(?i)^Packages:\s*\+(\d+)").ok()?;
    let re_pnpm_done = Regex::new(r"(?i)^Progress:.*done").ok()?;
    let re_pnpm_warn = Regex::new(r"(?i)^WARN|warn").ok()?;
    let re_pnpm_err = Regex::new(r"(?i)^ERR|ERROR").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut package_count = String::new();
    let mut warnings = 0;
    let mut errors = Vec::new();

    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(caps) = re_pnpm_packages.captures(trimmed) {
            package_count = caps[1].to_string();
            continue;
        }
        if re_pnpm_err.is_match(trimmed) {
            errors.push(trimmed.to_string());
            continue;
        }
        if re_pnpm_warn.is_match(trimmed) {
            warnings += 1;
            continue;
        }
    }

    let mut out = String::new();
    if !package_count.is_empty() {
        out.push_str(&format!("added {} packages", package_count));
    }

    for e in &errors {
        out.push_str(&format!("\n{}", e));
    }
    if warnings > 0 {
        out.push_str(&format!("\n{} warnings", warnings));
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}
