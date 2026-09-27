use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CLIPPY_WARNING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^warning:\s*(.+)").expect("literal pattern for re_clippy_warning")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CLIPPY_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^error(\[E\d+\])?:\s*(.+)").expect("literal pattern for re_clippy_error")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CLIPPY_LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*-->\s*(.+?):(\d+):\d+").expect("literal pattern for re_clippy_location")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CLIPPY_LINT_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"#\[(?:warn|deny|allow)\(([^)]+)\)\]")
        .expect("literal pattern for re_clippy_lint_name")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CLIPPY_HELP_NOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*=\s*(help|note):\s*").expect("literal pattern for re_clippy_help_note")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CLIPPY_FURTHER_INFO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)for further information").expect("literal pattern for re_clippy_further_info")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CLIPPY_WARN_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^warning:.*generated \d+ warnings?")
        .expect("literal pattern for re_clippy_warn_summary")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CLIPPY_EMITTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^warning: \d+ warnings? emitted").expect("literal pattern for re_clippy_emitted")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_BUILD_NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(Compiling|Checking|Downloading|Downloaded|Finished|Packaging|Archiving|Updating|Updating|Locking|Adding|Removing|Fresh)\s+").expect("literal pattern for re_cargo_build_noise")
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

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_MORE_INFO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^For more information about this error")
        .expect("literal pattern for re_cargo_more_info")
});

use std::collections::HashMap;

fn looks_like_cargo_clippy_output(output: &str) -> bool {
    output.contains("warning:") || output.contains("error:") || output.contains("clippy::")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_cargo_clippy_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    let crate_rollup = crate::filters::rustc::collect(output);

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
        if RE_CARGO_BUILD_NOISE.is_match(trimmed) {
            continue;
        }

        // Skip warning summaries
        if RE_CLIPPY_WARN_SUMMARY.is_match(trimmed) || RE_CLIPPY_EMITTED.is_match(trimmed) {
            continue;
        }

        // Skip "for further information..."
        if RE_CLIPPY_FURTHER_INFO.is_match(trimmed) {
            continue;
        }

        // Skip "could not compile" and "aborting"
        if RE_CARGO_COULD_NOT_COMPILE.is_match(trimmed) || RE_CARGO_ABORTING.is_match(trimmed) {
            continue;
        }

        // Skip "For more information..."
        if RE_CARGO_MORE_INFO.is_match(trimmed) {
            continue;
        }

        // Error line
        if let Some(caps) = RE_CLIPPY_ERROR.captures(trimmed) {
            flush_current(&mut diags, &mut current);
            let code = if caps[1].is_empty() {
                String::new()
            } else {
                caps[1].trim_matches(|c| c == '[' || c == ']').to_string()
            };
            let msg = if code.is_empty() {
                caps[2].to_string()
            } else {
                format!("{}: {}", code, &caps[2])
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
        if let Some(caps) = RE_CLIPPY_WARNING.captures(trimmed) {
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
        if let Some(caps) = RE_CLIPPY_LOCATION.captures(trimmed) {
            if let Some(ref mut c) = current {
                c.location = format!("{}:{}", &caps[1], &caps[2]);
            }
            continue;
        }

        // Help/note lines - extract lint name if present
        if RE_CLIPPY_HELP_NOTE.is_match(trimmed) {
            if let Some(ref mut c) = current {
                if let Some(caps) = RE_CLIPPY_LINT_NAME.captures(trimmed) {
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
            if RE_CARGO_BUILD_NOISE.is_match(trimmed) {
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
        let rule = if d.lint.is_empty() {
            &d.message
        } else {
            &d.lint
        };
        let loc = if d.location.is_empty() {
            "(unknown)"
        } else {
            &d.location
        };
        rule_map
            .entry(rule.clone())
            .or_default()
            .push(loc.to_string());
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
            let line = if e.location.is_empty() {
                line
            } else {
                format!("{} -> {}", line, e.location)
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
            let msg = rule_msg.get(rule).map_or("", std::string::String::as_str);
            out.push(format!("  {} ({}): {}", rule, locs.len(), msg));
        }
        out.push(String::new());
    }

    // Summary
    out.push(format!(
        "{} warning(s), {} error(s)",
        ungrouped,
        errors.len()
    ));
    if let Some(rollup) = crate::filters::rustc::format(&crate_rollup) {
        out.push(rollup);
    }

    Some(out.join("\n"))
}
