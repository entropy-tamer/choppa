use regex::Regex;

fn looks_like_cargo_build_output(output: &str) -> bool {
    output.contains("Compiling") || output.contains("error:") || output.contains("warning:")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_cargo_build_output(trimmed) {
        return None;
    }

    let re_cargo_error = Regex::new(r"^error(\[E\d+\])?:\s*(.+)").ok()?;
    let re_cargo_warning = Regex::new(r"^warning:\s*(.+)").ok()?;
    let re_cargo_location = Regex::new(r"^\s*-->\s*(.+?):(\d+):\d+").ok()?;
    let re_cargo_build_noise = Regex::new(r"(?i)^\s*(Compiling|Checking|Downloading|Downloaded|Finished|Packaging|Archiving|Uploading|Updating|Locking|Adding|Removing|Fresh)\s+").ok()?;
    let re_cargo_warning_summary = Regex::new(r"^warning:.*(\d+) warnings?").ok()?;
    let re_cargo_help_note = Regex::new(r"^\s*=\s*(help|note):\s*").ok()?;
    let re_cargo_more_info = Regex::new(r"^For more information about this error").ok()?;
    let re_cargo_could_not_compile = Regex::new(r"^error: could not compile").ok()?;
    let re_cargo_aborting = Regex::new(r"^error: aborting due to").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct Diagnostic {
        severity: String,
        code: String,
        message: String,
        location: String,
    }

    let mut diags = Vec::new();
    let mut current: Option<Diagnostic> = None;
    let mut has_errors = false;
    let mut warn_count = 0;
    let mut error_count = 0;

    let flush_current = |diags: &mut Vec<Diagnostic>, current: &mut Option<Diagnostic>, has_errors: &mut bool, warn_count: &mut i32, error_count: &mut i32| {
        if let Some(c) = current.take() {
            if c.severity == "error" {
                *has_errors = true;
                *error_count += 1;
            } else {
                *warn_count += 1;
            }
            diags.push(c);
        }
    };

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        // Skip noise
        if re_cargo_build_noise.is_match(trimmed) {
            continue;
        }

        // Skip warning summary lines
        if re_cargo_warning_summary.is_match(trimmed) {
            continue;
        }

        // Skip "For more information..."
        if re_cargo_more_info.is_match(trimmed) {
            continue;
        }

        // Skip "could not compile" and "aborting"
        if re_cargo_could_not_compile.is_match(trimmed) || re_cargo_aborting.is_match(trimmed) {
            continue;
        }

        // Skip help/note lines
        if re_cargo_help_note.is_match(trimmed) {
            continue;
        }

        // Error line
        if let Some(caps) = re_cargo_error.captures(trimmed) {
            flush_current(&mut diags, &mut current, &mut has_errors, &mut warn_count, &mut error_count);
            let code = if !caps[1].is_empty() {
                caps[1].trim_matches(|c| c == '[' || c == ']').to_string()
            } else {
                String::new()
            };
            current = Some(Diagnostic {
                severity: "error".to_string(),
                code,
                message: caps[2].to_string(),
                location: String::new(),
            });
            continue;
        }

        // Warning line
        if let Some(caps) = re_cargo_warning.captures(trimmed) {
            flush_current(&mut diags, &mut current, &mut has_errors, &mut warn_count, &mut error_count);
            current = Some(Diagnostic {
                severity: "warning".to_string(),
                code: String::new(),
                message: caps[1].to_string(),
                location: String::new(),
            });
            continue;
        }

        // Location line
        if let Some(caps) = re_cargo_location.captures(trimmed) {
            if let Some(ref mut c) = current {
                c.location = format!("{}:{}", caps[1].to_string(), caps[2].to_string());
            }
            continue;
        }
    }

    flush_current(&mut diags, &mut current, &mut has_errors, &mut warn_count, &mut error_count);

    // Fallback if nothing found
    if diags.is_empty() {
        // Check if it was a clean build (just noise lines)
        for line in &lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if re_cargo_build_noise.is_match(trimmed) {
                continue;
            }
            // Has non-noise content we didn't parse
            return None;
        }
        return Some("built ok".to_string());
    }

    if !has_errors && warn_count == 0 {
        return Some("built ok".to_string());
    }

    let mut out = Vec::new();

    if has_errors {
        out.push("build FAILED".to_string());
    } else {
        out.push(format!("built ({} warnings)", warn_count));
    }

    // Show errors
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for d in &diags {
        if d.severity == "error" {
            let line = if !d.code.is_empty() {
                format!("error {}: {}", d.code, d.message)
            } else {
                format!("error: {}", d.message)
            };
            let line = if !d.location.is_empty() {
                format!("{} -> {}", line, d.location)
            } else {
                line
            };
            errors.push(line);
        } else {
            let line = format!("warning: {}", d.message);
            let line = if !d.location.is_empty() {
                format!("{} -> {}", line, d.location)
            } else {
                line
            };
            warnings.push(line);
        }
    }

    if !errors.is_empty() {
        out.push(String::new());
        for e in &errors {
            out.push(format!("  {}", e));
        }
    }

    if !warnings.is_empty() {
        out.push(String::new());
        for w in &warnings {
            out.push(format!("  {}", w));
        }
    }

    out.push(String::new());
    out.push(format!("{} error(s), {} warning(s)", error_count, warn_count));

    Some(out.join("\n"))
}
