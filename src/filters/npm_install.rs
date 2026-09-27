use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ADDED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"added (\d+) packages?").expect("literal pattern for re_added"));

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_REMOVED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"removed (\d+) packages?").expect("literal pattern for re_removed")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CHANGED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"changed (\d+) packages?").expect("literal pattern for re_changed")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_UPDATED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"updated (\d+) packages?").expect("literal pattern for re_updated")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_AUDIT_CLEAN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"found 0 vulnerabilities").expect("literal pattern for re_audit_clean")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_AUDIT_ISSUES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+ vulnerabilities? \(.*?\))").expect("literal pattern for re_audit_issues")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_NPM_WARN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^npm warn").expect("literal pattern for re_npm_warn"));

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_NPM_ERR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^npm error|^ERR!").expect("literal pattern for re_npm_err"));

fn looks_like_npm_install_output(output: &str) -> bool {
    output.contains("added")
        || output.contains("removed")
        || output.contains("changed")
        || output.contains("updated")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_npm_install_output(trimmed) {
        return None;
    }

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
        if RE_NPM_WARN.is_match(trimmed) {
            warnings.push(trimmed.to_string());
            continue;
        }

        // Capture errors
        if RE_NPM_ERR.is_match(trimmed) {
            errors.push(trimmed.to_string());
            continue;
        }

        // Capture summary line
        if RE_ADDED.is_match(trimmed)
            || RE_REMOVED.is_match(trimmed)
            || RE_CHANGED.is_match(trimmed)
            || RE_UPDATED.is_match(trimmed)
        {
            summary_line = trimmed.to_string();
            continue;
        }

        // Capture audit info
        if RE_AUDIT_CLEAN.is_match(trimmed) {
            audit_line = String::new();
            continue;
        }
        if RE_AUDIT_ISSUES.is_match(trimmed) {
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
        if let Some(caps) = RE_ADDED.captures(&summary_line) {
            parts.push(format!("added {} packages", &caps[1]));
        }
        if let Some(caps) = RE_REMOVED.captures(&summary_line) {
            parts.push(format!("removed {} packages", &caps[1]));
        }
        if let Some(caps) = RE_CHANGED.captures(&summary_line) {
            parts.push(format!("changed {} packages", &caps[1]));
        }
        if let Some(caps) = RE_UPDATED.captures(&summary_line) {
            parts.push(format!("updated {} packages", &caps[1]));
        }

        let summary = parts.join(", ");
        if audit_line.is_empty() {
            out.push_str(&summary);
        } else {
            out.push_str(&format!("{summary} ({audit_line})"));
        }
    } else if errors.is_empty() && warnings.is_empty() {
        return None;
    }

    // Append errors
    for e in &errors {
        out.push_str(&format!("\n{e}"));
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
            parts.push(format!("{deprecated} deprecated"));
        }
        if engine_incompat > 0 {
            parts.push(format!("{engine_incompat} engine incompatibility"));
        }
        if other > 0 {
            parts.push(format!("{other} other"));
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
