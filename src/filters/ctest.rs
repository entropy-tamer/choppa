use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    // ctest marks a non-passing result by attaching asterisks to the keyword
    // with NO separating space:
    //
    //     3/3 Test #3: test_gamma .................***Failed    0.05 sec
    //     1/3 Test #1: test_alpha ...............   Passed    0.01 sec
    //
    // The previous pattern required `\s+` before the keyword, so it matched
    // `Passed` and a bare `Failed` but never `***Failed`, `***Timeout` or
    // `***Not Run` -- that is, it matched only the cases where nothing went
    // wrong, and the failing test's name was dropped exactly when it mattered.
    // Measured 2026-09-27: `ctest: 0 passed, 1 failed / 3 total ( 0.51s)` with
    // no test name anywhere in the output.
    Regex::new(r"(\d+)/(\d+) Test #(\d+):\s*(.+?)\s*(?:\*{3})?\s*(Passed|Failed|Timeout|Not Run)\b")
        .expect("literal pattern for re_summary")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TOTAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+)% tests passed, (\d+) tests failed out of (\d+)")
        .expect("literal pattern for re_total")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Total Test time.*?=(\s*[\d.]+)").expect("literal pattern for re_time")
});

fn looks_like_ctest_output(output: &str) -> bool {
    output.contains("Test #")
        || output.contains("tests passed")
        || output.contains("tests failed")
        || output.contains("FAILED")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_ctest_output(trimmed) {
        return None;
    }

    // CTest summary patterns

    let mut passed = 0;
    let mut failed = 0;
    let mut failed_tests = Vec::new();
    let mut total_tests = 0;
    let mut total_time = String::new();

    for line in output.lines() {
        let trimmed = line.trim();

        if let Some(caps) = RE_SUMMARY.captures(trimmed) {
            total_tests += 1;
            let test_name = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            let status = caps.get(5).map(|m| m.as_str()).unwrap_or("");
            match status {
                "Passed" => passed += 1,
                "Failed" | "Timeout" => {
                    failed += 1;
                    failed_tests.push(format!(
                        "Test #{}: {} ({})",
                        caps.get(3).map(|m| m.as_str()).unwrap_or("?"),
                        test_name,
                        status
                    ));
                }
                _ => {}
            }
        } else if let Some(caps) = RE_TOTAL.captures(trimmed) {
            // Summary line at end
            passed = caps
                .get(1)
                .map(|m| m.as_str())
                .unwrap_or("0")
                .parse()
                .unwrap_or(0);
            failed = caps
                .get(2)
                .map(|m| m.as_str())
                .unwrap_or("0")
                .parse()
                .unwrap_or(0);
            total_tests = caps
                .get(3)
                .map(|m| m.as_str())
                .unwrap_or("0")
                .parse()
                .unwrap_or(0);
        } else if let Some(caps) = RE_TIME.captures(trimmed) {
            total_time = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        }
    }

    if total_tests == 0 && failed_tests.is_empty() {
        return None;
    }

    let mut out = String::new();
    if !total_time.is_empty() {
        out.push_str(&format!(
            "ctest: {} passed, {} failed / {} total ({}s)\n",
            passed, failed, total_tests, total_time
        ));
    } else {
        out.push_str(&format!(
            "ctest: {} passed, {} failed / {} total\n",
            passed, failed, total_tests
        ));
    }

    if !failed_tests.is_empty() {
        out.push_str("  Failed:\n");
        for f in failed_tests.iter().take(10) {
            out.push_str(&format!("    {f}\n"));
        }
        if failed_tests.len() > 10 {
            out.push_str(&format!(
                "    ... {} more failed\n",
                failed_tests.len() - 10
            ));
        }
    }

    Some(out)
}
