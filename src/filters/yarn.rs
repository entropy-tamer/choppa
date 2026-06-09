use regex::Regex;

fn looks_like_yarn_install_output(output: &str) -> bool {
    output.contains("Done in") || output.contains("warning") || output.contains("error")
}

#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_yarn_install_output(trimmed) {
        return None;
    }

    let re_yarn_done = Regex::new(r"(?i)^(?:Done in|✨\s*Done in)\s+[\d.]+s").ok()?;
    let re_yarn_warn = Regex::new(r"(?i)^warning|WARN").ok()?;
    let re_yarn_err = Regex::new(r"(?i)^error|ERR").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut done_line = String::new();
    let mut warnings = 0;
    let mut errors = Vec::new();

    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if re_yarn_done.is_match(trimmed) {
            done_line = trimmed.to_string();
            continue;
        }
        if re_yarn_err.is_match(trimmed) {
            errors.push(trimmed.to_string());
            continue;
        }
        if re_yarn_warn.is_match(trimmed) {
            warnings += 1;
            continue;
        }
    }

    let mut out = String::new();
    if !done_line.is_empty() {
        out.push_str(&done_line);
    }

    for e in &errors {
        out.push_str(&format!("\n{e}"));
    }
    if warnings > 0 {
        out.push_str(&format!("\n{warnings} warnings"));
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}
