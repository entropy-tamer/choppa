use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RSPEC_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+)\s+examples?,\s*(\d+)\s+failures?")
        .expect("literal pattern for re_rspec_summary")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RSPEC_FINISHED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Finished in\s+([\d.]+)\s+seconds?")
        .expect("literal pattern for re_rspec_finished")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_RSPEC_FAILED_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^rspec\s+(.+)").expect("literal pattern for re_rspec_failed_line")
});

fn looks_like_rspec_output(output: &str) -> bool {
    output.contains("examples")
        || output.contains("Finished in")
        || output.contains("Failed examples")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_rspec_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let mut summary_line = String::new();
    let mut time_line = String::new();
    let mut failed_examples = Vec::new();
    let mut in_failed_examples = false;

    for line in &lines {
        let trimmed = line.trim();

        if trimmed == "Failed examples:" {
            in_failed_examples = true;
            continue;
        }

        if in_failed_examples && RE_RSPEC_FAILED_LINE.is_match(trimmed) {
            failed_examples.push(trimmed.to_string());
        }

        if RE_RSPEC_SUMMARY.is_match(trimmed) {
            summary_line = trimmed.to_string();
        }
        if let Some(caps) = RE_RSPEC_FINISHED.captures(trimmed) {
            time_line = format!("{}s", &caps[1]);
        }
    }

    if summary_line.is_empty() {
        return None;
    }

    let mut out = Vec::new();
    for f in &failed_examples {
        out.push(f.clone());
    }
    if !out.is_empty() {
        out.push(String::new());
    }

    let summary = if time_line.is_empty() {
        summary_line
    } else {
        format!("{summary_line} ({time_line})")
    };
    out.push(summary);

    Some(out.join("\n"))
}
