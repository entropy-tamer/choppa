use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^error(\[E\d+\])?:\s*(.+)").expect("literal pattern for re_cargo_error")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_WARNING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^warning:\s*(.+)").expect("literal pattern for re_cargo_warning")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*-->\s*(.+?):(\d+):\d+").expect("literal pattern for re_cargo_location")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_BUILD_NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(Compiling|Checking|Downloading|Downloaded|Finished|Packaging|Archiving|Uploading|Updating|Locking|Adding|Removing|Fresh)\s+").expect("literal pattern for re_cargo_build_noise")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_WARNING_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^warning:.*(\d+) warnings?").expect("literal pattern for re_cargo_warning_summary")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_HELP_NOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*=\s*(help|note):\s*").expect("literal pattern for re_cargo_help_note")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_MORE_INFO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^For more information about this error")
        .expect("literal pattern for re_cargo_more_info")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_COULD_NOT_COMPILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^error: could not compile")
        .expect("literal pattern for re_cargo_could_not_compile")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_ABORTING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^error: aborting due to").expect("literal pattern for re_cargo_aborting")
});

fn looks_like_cargo_build_output(output: &str) -> bool {
    output.contains("Compiling") || output.contains("error:") || output.contains("warning:")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_cargo_build_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    // Kept, not discarded: the per-crate rollup is the only place rustc says
    // *which crate* produced the warnings. See `filters::rustc`.
    let crate_rollup = crate::filters::rustc::collect(output);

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

    let flush_current = |diags: &mut Vec<Diagnostic>,
                         current: &mut Option<Diagnostic>,
                         has_errors: &mut bool,
                         warn_count: &mut i32,
                         error_count: &mut i32| {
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
        if RE_CARGO_BUILD_NOISE.is_match(trimmed) {
            continue;
        }

        // Skip warning summary lines
        if RE_CARGO_WARNING_SUMMARY.is_match(trimmed) {
            continue;
        }

        // Skip "For more information..."
        if RE_CARGO_MORE_INFO.is_match(trimmed) {
            continue;
        }

        // Skip "could not compile" and "aborting"
        if RE_CARGO_COULD_NOT_COMPILE.is_match(trimmed) || RE_CARGO_ABORTING.is_match(trimmed) {
            continue;
        }

        // Skip help/note lines
        if RE_CARGO_HELP_NOTE.is_match(trimmed) {
            continue;
        }

        // Error line
        if let Some(caps) = RE_CARGO_ERROR.captures(trimmed) {
            flush_current(
                &mut diags,
                &mut current,
                &mut has_errors,
                &mut warn_count,
                &mut error_count,
            );
            let code = if caps[1].is_empty() {
                String::new()
            } else {
                caps[1].trim_matches(|c| c == '[' || c == ']').to_string()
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
        if let Some(caps) = RE_CARGO_WARNING.captures(trimmed) {
            flush_current(
                &mut diags,
                &mut current,
                &mut has_errors,
                &mut warn_count,
                &mut error_count,
            );
            current = Some(Diagnostic {
                severity: "warning".to_string(),
                code: String::new(),
                message: caps[1].to_string(),
                location: String::new(),
            });
            continue;
        }

        // Location line
        if let Some(caps) = RE_CARGO_LOCATION.captures(trimmed) {
            if let Some(ref mut c) = current {
                c.location = format!("{}:{}", &caps[1], &caps[2]);
            }
            continue;
        }
    }

    flush_current(
        &mut diags,
        &mut current,
        &mut has_errors,
        &mut warn_count,
        &mut error_count,
    );

    // Fallback if nothing found
    if diags.is_empty() {
        // Check if it was a clean build (just noise lines)
        for line in &lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if RE_CARGO_BUILD_NOISE.is_match(trimmed) {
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
        out.push(format!("built ({warn_count} warnings)"));
    }

    // Show errors
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for d in &diags {
        if d.severity == "error" {
            let line = if d.code.is_empty() {
                format!("error: {}", d.message)
            } else {
                format!("error {}: {}", d.code, d.message)
            };
            let line = if d.location.is_empty() {
                line
            } else {
                format!("{} -> {}", line, d.location)
            };
            errors.push(line);
        } else {
            let line = format!("warning: {}", d.message);
            let line = if d.location.is_empty() {
                line
            } else {
                format!("{} -> {}", line, d.location)
            };
            warnings.push(line);
        }
    }

    if !errors.is_empty() {
        out.push(String::new());
        for e in &errors {
            out.push(format!("  {e}"));
        }
    }

    if !warnings.is_empty() {
        out.push(String::new());
        for w in &warnings {
            out.push(format!("  {w}"));
        }
    }

    out.push(String::new());
    out.push(format!("{error_count} error(s), {warn_count} warning(s)"));
    if let Some(rollup) = crate::filters::rustc::format(&crate_rollup) {
        out.push(rollup);
    }

    Some(out.join("\n"))
}
