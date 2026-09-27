use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_PROGRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\[\s*(\d+)%\]\s+(Building|Linking|Generating)\s+(\w+)\s+object\s+(.+)$")
        .expect("literal pattern for re_progress")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+):\s+(error|warning):\s*(.+)$")
        .expect("literal pattern for re_error")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_LINK_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?): error: (.+)$").expect("literal pattern for re_link_error")
});

fn looks_like_cmake_build(output: &str) -> bool {
    output.contains("[")
        && (output.contains("%]")
            || output.contains("Building")
            || output.contains("Linking")
            || output.contains("error:")
            || output.contains("warning:"))
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_cmake_build(trimmed) {
        return None;
    }

    // Pattern: [  1%] Building CXX object ... or [ 99%] Linking CXX executable ...

    let mut progress_lines = 0;
    let mut last_progress = String::new();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(caps) = RE_PROGRESS.captures(trimmed) {
            progress_lines += 1;
            let pct = caps.get(1).map(|m| m.as_str()).unwrap_or("0");
            let action = caps.get(2).map(|m| m.as_str()).unwrap_or("Building");
            let lang = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let target = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            last_progress = format!("[{pct}%] {action} {lang} {target}");
        } else if let Some(caps) = RE_ERROR.captures(trimmed) {
            let file = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let line = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let sev = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            let msg = caps.get(5).map(|m| m.as_str()).unwrap_or("");
            if sev == "error" {
                errors.push(format!("{file}:{line} error: {msg}"));
            } else {
                warnings.push(format!("{file}:{line} warning: {msg}"));
            }
        } else if let Some(caps) = RE_LINK_ERROR.captures(trimmed) {
            errors.push(format!(
                "linker error: {}",
                caps.get(2).map(|m| m.as_str()).unwrap_or("")
            ));
        }
    }

    if progress_lines == 0 && errors.is_empty() && warnings.is_empty() {
        return None;
    }

    let mut out = String::new();
    if progress_lines > 0 {
        out.push_str(&format!(
            "cmake: {progress_lines} steps, last: {last_progress}\n"
        ));
    }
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

    Some(out)
}
