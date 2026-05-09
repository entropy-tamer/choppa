use regex::Regex;

fn looks_like_poetry_install_output(output: &str) -> bool {
    output.contains("Package operations") || output.contains("Installing") || output.contains("Updating")
}

pub fn compress_install(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_poetry_install_output(trimmed) {
        return None;
    }

    let re_poetry_ops = Regex::new(r"(?i)^Package operations:\s*(.+)").ok()?;
    let re_poetry_update = Regex::new(r"(?i)^\s*[•·\-]\s+Updating\s+\S+\s+\((.+?)\s*->\s*(.+?)\)").ok()?;
    let re_poetry_install = Regex::new(r"(?i)^\s*[•·\-]\s+Installing\s+(\S+)\s+\((.+?)\)").ok()?;
    let re_poetry_err = Regex::new(r"(?i)^(error|solveprob|could not solve)").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut ops_line = String::new();
    let mut updates = Vec::new();
    let mut installs = Vec::new();
    let mut errors = Vec::new();
    let mut wrote_lock = false;

    for line in &lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }

        if let Some(caps) = re_poetry_ops.captures(t) {
            ops_line = format!("Package operations: {}", caps[1].to_string());
            continue;
        }
        if re_poetry_update.is_match(t) {
            updates.push(t.to_string());
            continue;
        }
        if re_poetry_install.is_match(t) {
            installs.push(t.to_string());
            continue;
        }
        if re_poetry_err.is_match(t) {
            errors.push(t.to_string());
            continue;
        }
        if t.contains("Writing lock file") {
            wrote_lock = true;
            continue;
        }
    }

    // Detect "nothing to do" output
    if ops_line.is_empty() && updates.is_empty() && installs.is_empty() && errors.is_empty() {
        if trimmed.contains("up to date") || trimmed.contains("No dependencies to install") {
            return Some("up to date".to_string());
        }
        return None;
    }

    let mut out = String::new();

    if !ops_line.is_empty() {
        out.push_str(&ops_line);
    }

    for u in &updates {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(u);
    }

    const max_installs: usize = 2;
    if !installs.is_empty() {
        let shown = if installs.len() > max_installs {
            &installs[..max_installs]
        } else {
            &installs
        };
        for s in shown {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(s);
        }
        if installs.len() > max_installs {
            out.push_str(&format!("\n... and {} more installs", installs.len() - max_installs));
        }
    }

    if wrote_lock {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("Writing lock file");
    }

    for e in &errors {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(e);
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}

fn looks_like_poetry_show_output(output: &str) -> bool {
    output.contains("name") || output.contains("version") || output.contains("description")
}

pub fn compress_show(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_poetry_show_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    let count = lines.iter().filter(|line| !line.trim().is_empty()).count();

    if count <= 10 {
        return None;
    }

    Some(format!("{} packages installed", count))
}
