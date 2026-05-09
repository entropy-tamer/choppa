use regex::Regex;

fn looks_like_npm_install_output(output: &str) -> bool {
    output.contains("added") || output.contains("removed") || output.contains("changed") || output.contains("updated")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_npm_install_output(trimmed) {
        return None;
    }

    let re_added = Regex::new(r"added (\d+) packages?").ok()?;
    let re_removed = Regex::new(r"removed (\d+) packages?").ok()?;
    let re_changed = Regex::new(r"changed (\d+) packages?").ok()?;
    let re_updated = Regex::new(r"updated (\d+) packages?").ok()?;
    let re_audit_clean = Regex::new(r"found 0 vulnerabilities").ok()?;
    let re_audit_issues = Regex::new(r"(\d+ vulnerabilities? \(.*?\))").ok()?;
    let re_npm_warn = Regex::new(r"(?i)^npm warn").ok()?;
    let re_npm_err = Regex::new(r"(?i)^npm error|^ERR!").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let mut summary_line = String::new();
    let mut audit_line = String::new();

    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Capture warnings
        if re_npm_warn.is_match(trimmed) {
            warnings.push(trimmed.to_string());
            continue;
        }

        // Capture errors
        if re_npm_err.is_match(trimmed) {
            errors.push(trimmed.to_string());
            continue;
        }

        // Capture summary line
        if re_added.is_match(trimmed) || re_removed.is_match(trimmed) || re_changed.is_match(trimmed) || re_updated.is_match(trimmed) {
            summary_line = trimmed.to_string();
            continue;
        }

        // Capture audit info
        if re_audit_clean.is_match(trimmed) {
            audit_line = String::new();
            continue;
        }
        if re_audit_issues.is_match(trimmed) {
            audit_line = trimmed.to_string();
            continue;
        }
        if trimmed.contains("vulnerabilities") && !trimmed.contains("found 0") {
            audit_line = trimmed.to_string();
            continue;
        }
    }

    let mut out = String::new();

    // Build compact summary
    if !summary_line.is_empty() {
        let mut parts = Vec::new();
        if let Some(caps) = re_added.captures(&summary_line) {
            parts.push(format!("added {} packages", &caps[1]));
        }
        if let Some(caps) = re_removed.captures(&summary_line) {
            parts.push(format!("removed {} packages", &caps[1]));
        }
        if let Some(caps) = re_changed.captures(&summary_line) {
            parts.push(format!("changed {} packages", &caps[1]));
        }
        if let Some(caps) = re_updated.captures(&summary_line) {
            parts.push(format!("updated {} packages", &caps[1]));
        }

        let summary = parts.join(", ");
        if !audit_line.is_empty() {
            out.push_str(&format!("{} ({})", summary, audit_line));
        } else {
            out.push_str(&summary);
        }
    } else if errors.is_empty() && warnings.is_empty() {
        return None;
    }

    // Append errors
    for e in &errors {
        out.push_str(&format!("\n{}", e));
    }

    // Condense warnings to a grouped count by type
    if !warnings.is_empty() {
        let mut deprecated = 0;
        let mut engine_incompat = 0;
        let mut other = 0;
        for w in &warnings {
            let lower = w.to_lowercase();
            if lower.contains("deprecated") {
                deprecated += 1;
            } else if lower.contains("ebadengine") || lower.contains("engine") {
                engine_incompat += 1;
            } else {
                other += 1;
            }
        }
        let mut parts = Vec::new();
        if deprecated > 0 {
            parts.push(format!("{} deprecated", deprecated));
        }
        if engine_incompat > 0 {
            parts.push(format!("{} engine incompatibility", engine_incompat));
        }
        if other > 0 {
            parts.push(format!("{} other", other));
        }
        if parts.len() == 1 {
            out.push_str(&format!("\n{} warnings", parts[0]));
        } else {
            out.push_str(&format!("\n{} warnings", parts.join(", ")));
        }
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}
