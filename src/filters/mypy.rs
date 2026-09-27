use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_MYPY_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):\s*(error|warning|note):\s*(.+?)(?:\s+\[(.+?)\])?\s*$")
        .expect("literal pattern for re_mypy_error")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_MYPY_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Found\s+\d+\s+errors?\s+in").expect("literal pattern for re_mypy_summary")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_MYPY_SUCCESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^Success:").expect("literal pattern for re_mypy_success"));

use std::collections::HashMap;

fn looks_like_mypy_output(output: &str) -> bool {
    output.contains("error:") || output.contains("Success:") || output.contains("Found")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_mypy_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct MypyError {
        file: String,
        line: String,
        code: String,
        msg: String,
    }

    let mut errors = Vec::new();
    let mut summary_line = String::new();

    for line in &lines {
        let trimmed = line.trim();

        if RE_MYPY_SUMMARY.is_match(trimmed) || RE_MYPY_SUCCESS.is_match(trimmed) {
            summary_line = trimmed.to_string();
            continue;
        }

        if let Some(caps) = RE_MYPY_ERROR.captures(trimmed) {
            let level = &caps[3];
            if level == "note" {
                continue;
            }
            let code = if caps[5].is_empty() {
                "other".to_string()
            } else {
                caps[5].to_string()
            };
            errors.push(MypyError {
                file: caps[1].to_string(),
                line: caps[2].to_string(),
                code,
                msg: caps[4].to_string(),
            });
        }
    }

    if errors.is_empty() && !summary_line.is_empty() {
        return Some(summary_line);
    }
    if errors.is_empty() {
        return None;
    }

    // Group by code
    let mut code_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut code_msg: HashMap<String, String> = HashMap::new();
    for e in &errors {
        let loc = format!("{}:{}", e.file, e.line);
        code_map.entry(e.code.clone()).or_default().push(loc);
        if !code_msg.contains_key(&e.code) {
            code_msg.insert(e.code.clone(), e.msg.clone());
        }
    }

    let mut codes: Vec<String> = code_map.keys().cloned().collect();
    codes.sort();

    let mut out = Vec::new();
    for code in &codes {
        let locs = &code_map[code];
        out.push(format!("[{}] ({}): {}", code, locs.len(), code_msg[code]));
        out.push(format!("  {}", locs.join(", ")));
    }

    if summary_line.is_empty() {
        out.push(String::new());
        out.push(format!("{} errors", errors.len()));
    } else {
        out.push(String::new());
        out.push(summary_line);
    }

    Some(out.join("\n"))
}
