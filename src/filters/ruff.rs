use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RUFF_PROBLEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):\d+:\s+([A-Z]+\d+)\s+(.+)")
        .expect("literal pattern for re_ruff_problem")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RUFF_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Found\s+(\d+)\s+errors?").expect("literal pattern for re_ruff_summary")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RUFF_FIXABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\d+\s+fixable").expect("literal pattern for re_ruff_fixable")
});

use std::collections::HashMap;

fn looks_like_ruff_output(output: &str) -> bool {
    output.contains(": E")
        || output.contains(": F")
        || output.contains(": W")
        || output.contains("Found")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Some("no problems".to_string());
    }
    if !looks_like_ruff_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct RuffProblem {
        file: String,
        line: String,
        code: String,
        msg: String,
    }

    let mut problems = Vec::new();
    let mut fixable_msg = String::new();

    for line in &lines {
        let trimmed = line.trim();

        if RE_RUFF_FIXABLE.is_match(trimmed) {
            fixable_msg = trimmed.to_string();
            continue;
        }
        if RE_RUFF_SUMMARY.is_match(trimmed) {
            continue;
        }

        if let Some(caps) = RE_RUFF_PROBLEM.captures(trimmed) {
            problems.push(RuffProblem {
                file: caps[1].to_string(),
                line: caps[2].to_string(),
                code: caps[3].to_string(),
                msg: caps[4].to_string(),
            });
        }
    }

    if problems.is_empty() {
        return Some("no problems".to_string());
    }

    // Group by code
    let mut code_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut code_msg: HashMap<String, String> = HashMap::new();
    for p in &problems {
        let loc = format!("{}:{}", p.file, p.line);
        code_map.entry(p.code.clone()).or_default().push(loc);
        if !code_msg.contains_key(&p.code) {
            code_msg.insert(p.code.clone(), p.msg.clone());
        }
    }

    let mut codes: Vec<String> = code_map.keys().cloned().collect();
    codes.sort();

    let mut out = Vec::new();
    for code in &codes {
        let locs = &code_map[code];
        out.push(format!("{} ({}): {}", code, locs.len(), locs.join(", ")));
    }

    out.push(String::new());
    out.push(format!("{} problems", problems.len()));
    if !fixable_msg.is_empty() {
        out.push(fixable_msg);
    }

    Some(out.join("\n"))
}
