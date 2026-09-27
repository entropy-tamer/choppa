use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RUBOCOP_OFFENSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):\d+:\s*[CWEF]:\s*(.+?):\s*(.+)")
        .expect("literal pattern for re_rubocop_offense")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RUBOCOP_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+)\s+files?\s+inspected,\s*(\d+)\s+offenses?")
        .expect("literal pattern for re_rubocop_summary")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RUBOCOP_AUTO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+)\s+offenses?\s+autocorrectable").expect("literal pattern for re_rubocop_auto")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RUBOCOP_CARET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\^+\s*$").expect("literal pattern for re_rubocop_caret"));

use std::collections::HashMap;

fn looks_like_rubocop_output(output: &str) -> bool {
    output.contains("offense") || output.contains("inspected") || output.contains(": C:")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Some("no offenses".to_string());
    }
    if !looks_like_rubocop_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct Offense {
        file: String,
        line: String,
        cop: String,
    }

    let mut offenses = Vec::new();
    let mut summary_line = String::new();
    let mut auto_line = String::new();

    for line in &lines {
        let trimmed = line.trim();

        if RE_RUBOCOP_CARET.is_match(trimmed) {
            continue;
        }
        if RE_RUBOCOP_SUMMARY.is_match(trimmed) {
            summary_line = trimmed.to_string();
            continue;
        }
        if RE_RUBOCOP_AUTO.is_match(trimmed) {
            auto_line = trimmed.to_string();
            continue;
        }

        if let Some(caps) = RE_RUBOCOP_OFFENSE.captures(trimmed) {
            offenses.push(Offense {
                file: caps[1].to_string(),
                line: caps[2].to_string(),
                cop: caps[3].to_string(),
            });
        }
    }

    if offenses.is_empty() {
        if !summary_line.is_empty() {
            return Some(summary_line);
        }
        return None;
    }

    // Group by cop
    let mut cop_map: HashMap<String, Vec<String>> = HashMap::new();
    for o in &offenses {
        let loc = format!("{}:{}", o.file, o.line);
        cop_map.entry(o.cop.clone()).or_default().push(loc);
    }

    let mut cops: Vec<String> = cop_map.keys().cloned().collect();
    cops.sort();

    let mut out = Vec::new();
    for cop in &cops {
        let locs = &cop_map[cop];
        out.push(format!("{} ({}): {}", cop, locs.len(), locs.join(", ")));
    }

    out.push(String::new());
    if summary_line.is_empty() {
        out.push(format!("{} offenses", offenses.len()));
    } else {
        let line = if auto_line.is_empty() {
            summary_line
        } else {
            format!("{summary_line} ({auto_line})")
        };
        out.push(line);
    }

    Some(out.join("\n"))
}
