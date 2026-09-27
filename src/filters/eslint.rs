use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ESLINT_PROBLEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(\d+):(\d+)\s+(error|warning)\s+(.+?)\s{2,}(\S+)\s*$")
        .expect("literal pattern for re_eslint_problem")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ESLINT_FILE_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\S.*\.\w+)\s*$").expect("literal pattern for re_eslint_file_header")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ESLINT_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+)\s+problems?\s+\((\d+)\s+errors?,\s*(\d+)\s+warnings?\)")
        .expect("literal pattern for re_eslint_summary")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ESLINT_FIXABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+)\s+errors?\s+and\s+(\d+)\s+warnings?\s+potentially\s+fixable")
        .expect("literal pattern for re_eslint_fixable")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ESLINT_SOURCE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*\d+\s*\|").expect("literal pattern for re_eslint_source_line")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ESLINT_CARET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\^+\s*$").expect("literal pattern for re_eslint_caret"));

use std::collections::HashMap;

fn looks_like_eslint_output(output: &str) -> bool {
    output.contains("error") || output.contains("warning") || output.contains("problems")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Some("no problems".to_string());
    }
    if !looks_like_eslint_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct EslintProblem {
        file: String,
        line: String,
        level: String,
        message: String,
        rule: String,
    }

    let mut problems = Vec::new();
    let mut current_file = String::new();
    let mut fixable_msg = String::new();
    let mut error_count = 0;
    let mut warn_count = 0;

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        // Skip source code snippets and carets
        if RE_ESLINT_SOURCE_LINE.is_match(line) || RE_ESLINT_CARET.is_match(trimmed) {
            continue;
        }

        // Check for fixable message
        if RE_ESLINT_FIXABLE.is_match(trimmed) {
            fixable_msg = trimmed.to_string();
            continue;
        }

        // Skip summary line
        if RE_ESLINT_SUMMARY.is_match(trimmed) {
            continue;
        }

        // Problem line
        if let Some(caps) = RE_ESLINT_PROBLEM.captures(line) {
            let p = EslintProblem {
                file: current_file.clone(),
                line: caps[1].to_string(),
                level: caps[3].to_string(),
                message: caps[4].to_string(),
                rule: caps[5].to_string(),
            };
            problems.push(p);
            if caps[3] == *"error" {
                error_count += 1;
            } else {
                warn_count += 1;
            }
            continue;
        }

        // File header
        if RE_ESLINT_FILE_HEADER.is_match(trimmed) {
            current_file = trimmed.to_string();
            continue;
        }
    }

    if problems.is_empty() {
        return Some("no problems".to_string());
    }

    // Group by rule
    let mut rule_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut rule_level: HashMap<String, String> = HashMap::new();
    let mut rule_msg: HashMap<String, String> = HashMap::new();

    for p in &problems {
        let loc = format!("{}:{}", p.file, p.line);
        rule_map.entry(p.rule.clone()).or_default().push(loc);
        if !rule_level.contains_key(&p.rule) {
            rule_level.insert(p.rule.clone(), p.level.clone());
            rule_msg.insert(p.rule.clone(), p.message.clone());
        }
    }

    let mut rules: Vec<String> = rule_map.keys().cloned().collect();
    rules.sort();

    let mut out = Vec::new();
    for rule in &rules {
        let locs = &rule_map[rule];
        out.push(format!("{} ({}): {}", rule, locs.len(), locs.join(", ")));
    }

    out.push(String::new());
    out.push(format!(
        "{} problems ({} errors, {} warnings)",
        problems.len(),
        error_count,
        warn_count
    ));

    if !fixable_msg.is_empty() {
        out.push(fixable_msg);
    }

    Some(out.join("\n"))
}
