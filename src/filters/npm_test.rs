use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TESTS_FAILED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d+) failed").expect("literal pattern for re_tests_failed"));

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TESTS_PASSED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d+) passed").expect("literal pattern for re_tests_passed"));

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TESTS_SKIPPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\d+) skipped").expect("literal pattern for re_tests_skipped")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_FAIL_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(FAIL|FAILED|x)\s+").expect("literal pattern for re_fail_block")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_FAIL_SUITE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^FAIL\s+(.+)").expect("literal pattern for re_fail_suite"));

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_SUMMARY_SECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(Tests?|Test Suites?|Snapshots?|Time):")
        .expect("literal pattern for re_summary_section")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_MOCHA_PASSING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+) passing").expect("literal pattern for re_mocha_passing"));

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_MOCHA_FAILING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+) failing").expect("literal pattern for re_mocha_failing"));

fn looks_like_npm_test_output(output: &str) -> bool {
    output.contains("Test Suites")
        || output.contains("Tests")
        || output.contains("passing")
        || output.contains("failing")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_npm_test_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let mut failures = Vec::new();
    let mut summary_lines = Vec::new();
    let mut in_failure = false;
    let mut total_passed = 0;
    let mut total_failed = 0;
    let mut total_skipped = 0;
    let mut found_summary = false;

    for line in &lines {
        let trimmed = line.trim();

        // Collect summary section lines
        if RE_SUMMARY_SECTION.is_match(trimmed) {
            summary_lines.push(trimmed.to_string());
            found_summary = true;

            if let Some(caps) = RE_TESTS_FAILED.captures(trimmed) {
                total_failed = caps[1].parse().unwrap_or(0);
            }
            if let Some(caps) = RE_TESTS_PASSED.captures(trimmed) {
                total_passed = caps[1].parse().unwrap_or(0);
            }
            if let Some(caps) = RE_TESTS_SKIPPED.captures(trimmed) {
                total_skipped = caps[1].parse().unwrap_or(0);
            }
            continue;
        }

        // Detect start of failure block
        if RE_FAIL_BLOCK.is_match(trimmed)
            || RE_FAIL_SUITE.is_match(trimmed)
            || trimmed.contains("FAIL")
                && (trimmed.contains(".test.") || trimmed.contains(".spec."))
        {
            in_failure = true;
            failures.push(line.to_string());
            continue;
        }

        // Detect error assertion lines
        if trimmed.contains("Expected:")
            || trimmed.contains("Received:")
            || trimmed.contains("expect(")
            || trimmed.contains("AssertionError")
            || trimmed.contains("Error:")
            || trimmed.contains("thrown:")
        {
            in_failure = true;
            failures.push(line.to_string());
            continue;
        }

        // Continue collecting failure context
        if in_failure {
            if trimmed.is_empty() {
                failures.push(String::new());
                in_failure = false;
                continue;
            }
            if trimmed.starts_with("PASS") || trimmed.starts_with("Test Suites:") {
                in_failure = false;
                if RE_SUMMARY_SECTION.is_match(trimmed) {
                    summary_lines.push(trimmed.to_string());
                    found_summary = true;
                }
                continue;
            }
            failures.push(line.to_string());
            continue;
        }
    }

    // If no summary found, try to count from raw output
    if !found_summary {
        for line in &lines {
            let trimmed = line.trim();
            if trimmed.contains("passing") {
                if let Some(caps) = RE_MOCHA_PASSING.captures(trimmed) {
                    total_passed = caps[1].parse().unwrap_or(0);
                }
            }
            if trimmed.contains("failing") {
                if let Some(caps) = RE_MOCHA_FAILING.captures(trimmed) {
                    total_failed = caps[1].parse().unwrap_or(0);
                }
            }
        }
    }

    // All passed - ultra compact
    let total = total_passed + total_failed + total_skipped;
    if total_failed == 0 && total > 0 {
        return Some(format!("all {total} tests passed"));
    }

    // Build output with failures + summary
    let mut out = String::new();

    if !failures.is_empty() {
        for f in &failures {
            out.push_str(f);
            out.push('\n');
        }
    }

    // Summary line
    let mut parts = Vec::new();
    if total_passed > 0 {
        parts.push(format!("{total_passed} passed"));
    }
    if total_failed > 0 {
        parts.push(format!("{total_failed} failed"));
    }
    if total_skipped > 0 {
        parts.push(format!("{total_skipped} skipped"));
    }
    if !parts.is_empty() {
        out.push_str(&format!("\n{}", parts.join(", ")));
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}
