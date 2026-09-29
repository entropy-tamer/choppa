use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_GCC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+):\s+(SC\d+)\s+\((error|warning|info)\):\s*(.+)$")
        .expect("literal pattern for re_gcc")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
///
/// The severity is OPTIONAL here, and that is the fix. The previous pattern
/// required `\s+\((error|warning|info)\):`, which is the `-f gcc` form.
/// Shellcheck's default human format emits
///
/// ```text
/// In cleanup.sh line 12:
///                  ^---------^ SC2086: Double quote to prevent globbing.
/// ```
///
/// with no severity anywhere, so the branch intended for the default format
/// could never match it. Same wrong assumption as the `looks_like` guard, in a
/// second place: the filter only worked if someone passed `-f gcc`.
static RE_DEFAULT: LazyLock<Regex> = LazyLock::new(|| {
    // The marker run is `^` then filler then `^`, e.g. `^---------^ SC2086:`.
    // The previous pattern wanted `^` then whitespace then dashes then SC, so
    // it missed the second caret that shellcheck actually emits.
    Regex::new(r"^\s*\^[~^-]*\s*(SC\d+)(?:\s+\((error|warning|info)\))?:\s*(.+)$")
        .expect("literal pattern for re_default")
});

/// This one was built inside the per-line loop, so it was recompiled for every
/// line of every shellcheck run.
static RE_SHELLCHECK_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^In\s+(.+?)\s+line\s+(\d+):").expect("literal pattern for re_shellcheck_file")
});

fn looks_like_shellcheck_output(output: &str) -> bool {
    shellcheck_code_present(output)
}

/// Does the text carry a shellcheck diagnostic code (`SC` followed by digits)?
///
/// The previous guard required `SC` plus one of `(error)`/`(warning)`/`(info)`.
/// That is eslint and ruff syntax. Shellcheck emits
///
/// ```text
/// In cleanup.sh line 12:
/// for f in $list; do rm $f
///                  ^---------^ SC2086: Double quote to prevent globbing.
/// ```
///
/// with no parenthesised severity anywhere, so the guard could never pass and
/// the filter was dead on every real shellcheck run. Measured 2026-09-27: a
/// 6.3 KB shellcheck payload fell through to `auto_detect`.
///
/// Scanning for the two-character prefix and validating the digit avoids
/// compiling a regex on a hot path, matching the lazy approach used elsewhere
/// in this crate.
fn shellcheck_code_present(output: &str) -> bool {
    let bytes = output.as_bytes();
    bytes
        .windows(3)
        .any(|w| w[0] == b'S' && w[1] == b'C' && w[2].is_ascii_digit())
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_shellcheck_output(trimmed) {
        return None;
    }

    // Actual shellcheck format:
    // file line N:
    // CODE
    // ^-- SCXXXX (error): message
    // OR: file:line:col: SCXXXX (error): message (when using --format=gcc)

    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut infos = Vec::new();
    let mut files = std::collections::HashSet::new();
    let mut current_file = String::new();
    let mut current_line = String::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Try GCC format first: file:line:col: SCXXXX (severity): message
        if let Some(caps) = RE_GCC.captures(trimmed) {
            let file = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let line_num = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let code = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            let severity = caps.get(5).map(|m| m.as_str()).unwrap_or("");
            let msg = caps.get(6).map(|m| m.as_str()).unwrap_or("");

            files.insert(file.to_string());
            let entry = format!("{file}:{line_num} {code}: {msg}");
            match severity {
                "error" => errors.push(entry),
                "warning" => warnings.push(entry),
                "info" => infos.push(entry),
                _ => warnings.push(entry),
            }
            continue;
        }

        // Try default format: ^-- SCXXXX (severity): message (need context from previous lines)
        if let Some(caps) = RE_DEFAULT.captures(trimmed) {
            let code = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            // The default format carries no severity. Shellcheck's own default
            // level is `style`, but "warning" is the safe bucket here: an
            // unlabelled diagnostic must not be filed as info and dropped.
            let severity = caps
                .get(2)
                .map(|m| m.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("warning");
            let msg = caps.get(3).map(|m| m.as_str()).unwrap_or("");

            let file_ctx = if !current_file.is_empty() {
                format!("{current_file}:{current_line}")
            } else {
                "unknown".to_string()
            };
            files.insert(current_file.clone());

            let entry = format!("{file_ctx} {code}: {msg}");
            match severity {
                "error" => errors.push(entry),
                "warning" => warnings.push(entry),
                "info" => infos.push(entry),
                _ => warnings.push(entry),
            }
            continue;
        }

        // Track file context: "In file line N:"
        if let Some(caps) = RE_SHELLCHECK_FILE.captures(trimmed) {
            current_file = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
            current_line = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
        }
    }

    if errors.is_empty() && warnings.is_empty() && infos.is_empty() {
        return None;
    }

    let mut out = String::new();
    out.push_str(&format!(
        "shellcheck: {} file(s), {} error(s), {} warning(s), {} info\n",
        files.len(),
        errors.len(),
        warnings.len(),
        infos.len()
    ));

    if !errors.is_empty() {
        out.push_str("  Errors:\n");
        for e in errors.iter().take(10) {
            out.push_str(&format!("    {e}\n"));
        }
        if errors.len() > 10 {
            out.push_str(&format!("    ... {} more errors\n", errors.len() - 10));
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

    if !infos.is_empty() {
        out.push_str("  Info:\n");
        for i in infos.iter().take(5) {
            out.push_str(&format!("    {i}\n"));
        }
        if infos.len() > 5 {
            out.push_str(&format!("    ... {} more info\n", infos.len() - 5));
        }
    }

    Some(out)
}
