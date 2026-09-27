use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TSC_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?)\((\d+),\d+\):\s*error\s+(TS\d+):\s*(.+)")
        .expect("literal pattern for re_tsc_error")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TSC_FOUND_ERRORS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Found\s+\d+\s+errors?\s+in\s+\d+\s+files?")
        .expect("literal pattern for re_tsc_found_errors")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TSC_FOUND_ERRORS_SINGLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Found\s+\d+\s+errors?\.")
        .expect("literal pattern for re_tsc_found_errors_single")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TSC_TILDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*~+\s*$").expect("literal pattern for re_tsc_tilde"));

use std::collections::HashMap;

fn looks_like_tsc_output(output: &str) -> bool {
    output.contains("error TS") || output.contains("Found") || output.contains("TS")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Some("no errors".to_string());
    }
    if !looks_like_tsc_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct TscError {
        file: String,
        line: String,
        code: String,
        msg: String,
    }

    let mut errors = Vec::new();

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        // Skip tilde underlines
        if RE_TSC_TILDE.is_match(trimmed) {
            continue;
        }

        // Skip "Found N errors" summary
        if RE_TSC_FOUND_ERRORS.is_match(trimmed) || RE_TSC_FOUND_ERRORS_SINGLE.is_match(trimmed) {
            continue;
        }

        // Parse error lines
        if let Some(caps) = RE_TSC_ERROR.captures(line) {
            errors.push(TscError {
                file: caps[1].to_string(),
                line: caps[2].to_string(),
                code: caps[3].to_string(),
                msg: caps[4].to_string(),
            });
            continue;
        }
    }

    if errors.is_empty() {
        // Check if there's any non-empty content we couldn't parse
        for line in &lines {
            let trimmed = line.trim();
            if trimmed.is_empty() || RE_TSC_TILDE.is_match(trimmed) {
                continue;
            }
            if RE_TSC_FOUND_ERRORS.is_match(trimmed) || RE_TSC_FOUND_ERRORS_SINGLE.is_match(trimmed)
            {
                continue;
            }
            // Has unparseable content, return raw
            return None;
        }
        return Some("no errors".to_string());
    }

    // Group by error code
    let mut code_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut code_msg: HashMap<String, String> = HashMap::new();
    let mut file_set: HashMap<String, bool> = HashMap::new();

    for e in &errors {
        let loc = format!("{}:{}", e.file, e.line);
        code_map.entry(e.code.clone()).or_default().push(loc);
        if !code_msg.contains_key(&e.code) {
            code_msg.insert(e.code.clone(), e.msg.clone());
        }
        file_set.insert(e.file.clone(), true);
    }

    let mut codes: Vec<String> = code_map.keys().cloned().collect();
    codes.sort();

    let mut out = Vec::new();
    for code in &codes {
        let locs = &code_map[code];
        out.push(format!("{} ({}): {}", code, locs.len(), code_msg[code]));
        out.push(format!("  {}", locs.join(", ")));
    }

    out.push(String::new());
    out.push(format!(
        "{} errors in {} files",
        errors.len(),
        file_set.len()
    ));

    Some(out.join("\n"))
}
