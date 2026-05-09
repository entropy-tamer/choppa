use regex::Regex;
use std::collections::HashMap;

fn looks_like_cargo_clippy_output(output: &str) -> bool {
    output.contains("warning:") || output.contains("error:") || output.contains("clippy::")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_cargo_clippy_output(trimmed) {
        return None;
    }

    let re_clippy_warning = Regex::new(r"^warning:\s*(.+)").ok()?;
    let re_clippy_error = Regex::new(r"^error(\[E\d+\])?:\s*(.+)").ok()?;
    let re_clippy_location = Regex::new(r"^\s*-->\s*(.+?):(\d+):\d+").ok()?;
    let re_clippy_lint_name = Regex::new(r"#\[(?:warn|deny|allow)\(([^)]+)\)\]").ok()?;
    let re_clippy_help_note = Regex::new(r"^\s*=\s*(help|note):\s*").ok()?;
    let re_clippy_further_info = Regex::new(r"(?i)for further information").ok()?;
    let re_clippy_warn_summary = Regex::new(r"^warning:.*generated \d+ warnings?").ok()?;
    let re_clippy_emitted = Regex::new(r"^warning: \d+ warnings? emitted").ok()?;
    let re_cargo_build_noise = Regex::new(r"(?i)^\s*(Compiling|Checking|Downloading|Downloaded|Finished|Packaging|Archiving|Updating|Updating|Locking|Adding|Removing|Fresh)\s+").ok()?;
    let re_cargo_could_not_compile = Regex::new(r"^error: could not compile").ok()?;
    let re_cargo_aborting = Regex::new(r"^error: aborting due to").ok()?;
    let re_cargo_more_info = Regex::new(r"^For more information about this error").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct ClippyDiag {
        severity: String,
        message: String,
        location: String,
        lint: String,
    }

    let mut diags = Vec::new();
    let mut current: Option<ClippyDiag> = None;

    let flush_current = |diags: &mut Vec<ClippyDiag>, current: &mut Option<ClippyDiag>| {
        if let Some(c) = current.take() {
            diags.push(c);
        }
    };

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        // Skip build noise
        if re_cargo_build_noise.is_match(trimmed) {
            continue;
        }

        // Skip warning summaries
        if re_clippy_warn_summary.is_match(trimmed) || re_clippy_emitted.is_match(trimmed) {
            continue;
        }

        // Skip "for further information..."
        if re_clippy_further_info.is_match(trimmed) {
            continue;
        }

        // Skip "could not compile" and "aborting"
        if re_cargo_could_not_compile.is_match(trimmed) || re_cargo_aborting.is_match(trimmed) {
            continue;
        }

        // Skip "For more information..."
        if re_cargo_more_info.is_match(trimmed) {
            continue;
        }

        // Error line
        if let Some(caps) = re_clippy_error.captures(trimmed) {
            flush_current(&mut diags, &mut current);
            let code = if !caps[1].is_empty() {
                caps[1].trim_matches(|c| c == '[' || c == ']').to_string()
            } else {
                String::new()
            };
            let msg = if !code.is_empty() {
                format!("{}: {}", code, caps[2].to_string())
            } else {
                caps[2].to_string()
            };
            current = Some(ClippyDiag {
                severity: "error".to_string(),
                message: msg,
                location: String::new(),
                lint: String::new(),
            });
            continue;
        }

        // Warning line
        if let Some(caps) = re_clippy_warning.captures(trimmed) {
            flush_current(&mut diags, &mut current);
            current = Some(ClippyDiag {
                severity: "warning".to_string(),
                message: caps[1].to_string(),
                location: String::new(),
                lint: String::new(),
            });
            continue;
        }

        // Location line
        if let Some(caps) = re_clippy_location.captures(trimmed) {
            if let Some(ref mut c) = current {
                c.location = format!("{}:{}", caps[1].to_string(), caps[2].to_string());
            }
            continue;
        }

        // Help/note lines - extract lint name if present
        if re_clippy_help_note.is_match(trimmed) {
            if let Some(ref mut c) = current {
                if let Some(caps) = re_clippy_lint_name.captures(trimmed) {
                    c.lint = caps[1].to_string();
                }
            }
            continue;
        }
    }

    flush_current(&mut diags, &mut current);

    if diags.is_empty() {
        // Check if it was all noise
        for line in &lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if re_cargo_build_noise.is_match(trimmed) {
                continue;
            }
            return None;
        }
        return Some("no warnings".to_string());
    }

    // Separate errors and warnings
    let mut errors = Vec::new();
    let mut rule_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut rule_msg: HashMap<String, String> = HashMap::new();
    let mut ungrouped = 0;

    for d in &diags {
        if d.severity == "error" {
            errors.push(d.clone());
            continue;
        }
        let rule = if !d.lint.is_empty() { &d.lint } else { &d.message };
        let loc = if !d.location.is_empty() { &d.location } else { "(unknown)" };
        rule_map.entry(rule.clone()).or_insert_with(Vec::new).push(loc.to_string());
        if !rule_msg.contains_key(rule) {
            rule_msg.insert(rule.clone(), d.message.clone());
        }
        ungrouped += 1;
    }

    let mut out = Vec::new();

    // Show errors in full
    if !errors.is_empty() {
        out.push("Errors:".to_string());
        for e in &errors {
            let line = format!("  error: {}", e.message);
            let line = if !e.location.is_empty() {
                format!("{} -> {}", line, e.location)
            } else {
                line
            };
            out.push(line);
        }
        out.push(String::new());
    }

    // Show warnings grouped by rule
    if !rule_map.is_empty() {
        out.push("Warnings:".to_string());

        let mut rules: Vec<String> = rule_map.keys().cloned().collect();
        rules.sort();

        for rule in &rules {
            let locs = &rule_map[rule];
            let msg = rule_msg.get(rule).map(|s| s.as_str()).unwrap_or("");
            out.push(format!("  {} ({}): {}", rule, locs.len(), msg));
        }
        out.push(String::new());
    }

    // Summary
    out.push(format!("{} warning(s), {} error(s)", ungrouped, errors.len()));

    Some(out.join("\n"))
}
