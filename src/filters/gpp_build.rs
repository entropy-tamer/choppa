use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+):\s+(fatal\s+)?error:\s*(.+)$")
        .expect("literal pattern for re_error")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_WARNING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+):\s+warning:\s*(.+)$").expect("literal pattern for re_warning")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_NOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+):\s+note:\s*(.+)$").expect("literal pattern for re_note")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_INCLUDED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s+from\s+(.+?):(\d+):").expect("literal pattern for re_included")
});

fn looks_like_gpp_output(output: &str) -> bool {
    output.contains("error:") || output.contains("warning:") || output.contains("fatal error:")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_gpp_output(trimmed) {
        return None;
    }

    // Pattern: file:line:col: error: message

    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut notes = Vec::new();
    let mut files = std::collections::HashSet::new();
    let mut current_file = String::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(caps) = RE_ERROR.captures(trimmed) {
            let file = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let line_num = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let msg = caps.get(5).map(|m| m.as_str()).unwrap_or("");
            let is_fatal = caps.get(4).is_some();

            files.insert(file.to_string());
            current_file = file.to_string();

            let prefix = if is_fatal { "fatal " } else { "" };
            errors.push(format!("{file}:{line_num} {prefix}error: {msg}"));
        } else if let Some(caps) = RE_WARNING.captures(trimmed) {
            let file = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let line_num = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let msg = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            files.insert(file.to_string());
            warnings.push(format!("{file}:{line_num} warning: {msg}"));
        } else if let Some(caps) = RE_NOTE.captures(trimmed) {
            let file = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let line_num = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let msg = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            notes.push(format!("{file}:{line_num} note: {msg}"));
        } else if let Some(caps) = RE_INCLUDED.captures(trimmed) {
            // Track include chain for context
            let file = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let line_num = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            if !current_file.is_empty() && file != current_file {
                notes.push(format!("  included from {file}:{line_num}"));
            }
        }
    }

    if errors.is_empty() && warnings.is_empty() {
        return None;
    }

    let mut out = String::new();
    out.push_str(&format!(
        "g++: {} file(s), {} error(s), {} warning(s)\n",
        files.len(),
        errors.len(),
        warnings.len()
    ));

    if !errors.is_empty() {
        out.push_str("  Errors:\n");
        for e in errors.iter().take(15) {
            out.push_str(&format!("    {e}\n"));
        }
        if errors.len() > 15 {
            out.push_str(&format!("    ... {} more errors\n", errors.len() - 15));
        }
    }

    if !warnings.is_empty() {
        out.push_str("  Warnings:\n");
        for w in warnings.iter().take(10) {
            out.push_str(&format!("    {w}\n"));
        }
        if warnings.len() > 10 {
            out.push_str(&format!("    ... {} more warnings\n", warnings.len() - 10));
        }
    }

    if !notes.is_empty() {
        out.push_str("  Notes:\n");
        for n in notes.iter().take(8) {
            out.push_str(&format!("    {n}\n"));
        }
        if notes.len() > 8 {
            out.push_str(&format!("    ... {} more notes\n", notes.len() - 8));
        }
    }

    Some(out)
}
