use regex::Regex;

fn looks_like_composer_output(output: &str) -> bool {
    output.contains("Package operations")
        || output.contains("Generating")
        || output.contains("Exception")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_composer_output(trimmed) {
        return None;
    }

    let re_composer_ops = Regex::new(r"(?i)^Package operations:\s*(.+)").ok()?;
    let re_composer_gen = Regex::new(r"(?i)^Generating\s+").ok()?;
    let re_composer_err = Regex::new(r"(?i)^\s*\[.+?Exception\]").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut ops_line = String::new();
    let mut gen_line = String::new();
    let mut errors = Vec::new();

    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(caps) = re_composer_ops.captures(trimmed) {
            ops_line = caps[1].to_string();
            continue;
        }
        if re_composer_gen.is_match(trimmed) {
            gen_line = trimmed.to_string();
            continue;
        }
        if re_composer_err.is_match(trimmed) {
            errors.push(trimmed.to_string());
            continue;
        }
    }

    let mut out = String::new();
    if !ops_line.is_empty() {
        out.push_str(&ops_line);
    }
    if !gen_line.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&gen_line);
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
