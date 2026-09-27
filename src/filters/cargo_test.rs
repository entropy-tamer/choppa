use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_TEST_RESULT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^test result:\s*(ok|FAILED)\.\s*(\d+)\s*passed;\s*(\d+)\s*failed;\s*(\d+)\s*ignored;",
    )
    .expect("literal pattern for re_cargo_test_result")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_TEST_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^test\s+(\S+)\s+\.\.\.\s+(ok|FAILED|ignored)")
        .expect("literal pattern for re_cargo_test_line")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_TEST_RUNNING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^running \d+ tests?$").expect("literal pattern for re_cargo_test_running")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_DOC_TEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^Doc-tests\s+").expect("literal pattern for re_cargo_doc_test")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_TEST_DIAG_LOC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*-->\s*(.+?):(\d+):\d+").expect("literal pattern for re_cargo_test_diag_loc")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_TEST_NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(Compiling|Downloading|Finished|Executable|warning:)\s+")
        .expect("literal pattern for re_cargo_test_noise")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_FAILURE_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^-+\s+(.+?)\s+stdout\s+-+$").expect("literal pattern for re_cargo_failure_header")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_CARGO_FAILURES_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^failures:$").expect("literal pattern for re_cargo_failures_marker")
});

fn looks_like_cargo_test_output(output: &str) -> bool {
    output.contains("test result:") || output.contains("running") || output.contains("test ")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_cargo_test_output(trimmed) {
        return None;
    }

    // The compile preamble, not the tests themselves. `cargo test` builds
    // before it tests, and anything rustc said about the build was being
    // swallowed by the noise filter below — so a broken lint name in a
    // dependency reached the model as a clean "all 22 tests passed".
    let re_cargo_test_diag = Regex::new(r"^(warning|error)(\[[A-Z]?\d+\])?: (.+)$").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut total_passed = 0;
    let mut total_failed = 0;
    let mut total_ignored = 0;
    let mut result_count = 0;
    let mut failures = Vec::new();
    let mut in_fail_block = false;
    let mut in_doc_tests = false;
    let mut doc_failed = false;
    // (severity, message, location) for whatever rustc said before the tests
    // started, deduped and capped.
    let mut build_diags: Vec<(String, String, String)> = Vec::new();
    let mut pending_diag: Option<(String, String)> = None;

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            if in_fail_block {
                failures.push(String::new());
            }
            continue;
        }

        // Compile diagnostics, captured before the noise filter can eat them.
        if let Some(caps) = re_cargo_test_diag.captures(trimmed) {
            if let Some(prev) = pending_diag.take() {
                build_diags.push((prev.0, prev.1, String::new()));
            }
            pending_diag = Some((caps[1].to_string(), caps[3].to_string()));
            continue;
        }
        if let Some((_, _)) = pending_diag {
            if let Some(caps) = RE_CARGO_TEST_DIAG_LOC.captures(trimmed) {
                let loc = format!("{}:{}", &caps[1], &caps[2]);
                build_diags.push((
                    pending_diag
                        .as_ref()
                        .map_or_else(String::new, |p| p.0.clone()),
                    pending_diag
                        .as_ref()
                        .map_or_else(String::new, |p| p.1.clone()),
                    loc,
                ));
                pending_diag = None;
                continue;
            }
        }
        if pending_diag.is_some() {
            let prev = pending_diag.take();
            if let Some(p) = prev {
                build_diags.push((p.0, p.1, String::new()));
            }
        }

        // Skip compilation noise
        if RE_CARGO_TEST_NOISE.is_match(trimmed) {
            continue;
        }

        // Skip "running N tests"
        if RE_CARGO_TEST_RUNNING.is_match(trimmed) {
            continue;
        }

        // Doc-tests section
        if RE_CARGO_DOC_TEST.is_match(trimmed) {
            in_doc_tests = true;
            in_fail_block = false;
            continue;
        }

        // Test result summary line
        if let Some(caps) = RE_CARGO_TEST_RESULT.captures(trimmed) {
            let p = caps[2].parse::<i32>().unwrap_or(0);
            let f = caps[3].parse::<i32>().unwrap_or(0);
            let ig = caps[4].parse::<i32>().unwrap_or(0);
            total_passed += p;
            total_failed += f;
            total_ignored += ig;
            result_count += 1;
            if in_doc_tests && f > 0 {
                doc_failed = true;
            }
            in_fail_block = false;
            in_doc_tests = false;
            continue;
        }

        // Failure block header
        if RE_CARGO_FAILURE_HEADER.is_match(trimmed) {
            in_fail_block = true;
            failures.push(trimmed.to_string());
            continue;
        }

        // "failures:" marker
        if RE_CARGO_FAILURES_MARKER.is_match(trimmed) {
            in_fail_block = false;
            continue;
        }

        // Individual test line: skip passing, capture failed
        if let Some(caps) = RE_CARGO_TEST_LINE.captures(trimmed) {
            if caps[2] == *"FAILED" {
                in_fail_block = false;
            }
            continue;
        }

        // Collect failure context
        if in_fail_block {
            failures.push(line.to_string());
            continue;
        }
    }

    // Fallback if no results found
    if result_count == 0 {
        return None;
    }

    // Dedupe, keeping order. rustc repeats identical diagnostics per target and
    // the run summary repeats them again.
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let build_diags: Vec<_> = build_diags
        .into_iter()
        .filter(|(sev, msg, loc)| seen.insert(format!("{sev}|{msg}|{loc}")))
        .take(8)
        .collect();

    let total_all = total_passed + total_failed + total_ignored;

    // All passed
    if total_failed == 0 && total_all > 0 {
        let mut summary = format!("all {total_all} tests passed");
        if !build_diags.is_empty() {
            summary.push_str(&format!(" ({} build warning(s))", build_diags.len()));
            summary.push('\n');
            for (sev, msg, loc) in &build_diags {
                if loc.is_empty() {
                    summary.push_str(&format!("  {sev}: {msg}\n"));
                } else {
                    summary.push_str(&format!("  {sev}: {msg} -> {loc}\n"));
                }
            }
            if let Some(rollup) =
                crate::filters::rustc::format(&crate::filters::rustc::collect(output))
            {
                summary.push_str(&format!("  {rollup}\n"));
            }
        }
        return Some(summary.trim_end().to_string());
    }

    // Build failure output
    let mut out = String::new();

    if !build_diags.is_empty() {
        for (sev, msg, loc) in &build_diags {
            if loc.is_empty() {
                out.push_str(&format!("  {sev}: {msg}\n"));
            } else {
                out.push_str(&format!("  {sev}: {msg} -> {loc}\n"));
            }
        }
        out.push('\n');
    }

    if !failures.is_empty() {
        for f in &failures {
            out.push_str(f);
            out.push('\n');
        }
        out.push('\n');
    }

    let mut parts = Vec::new();
    if total_passed > 0 {
        parts.push(format!("{total_passed} passed"));
    }
    if total_failed > 0 {
        parts.push(format!("{total_failed} failed"));
    }
    if total_ignored > 0 {
        parts.push(format!("{total_ignored} ignored"));
    }
    out.push_str(&parts.join(", "));

    if doc_failed {
        out.push_str(" (includes doc-test failures)");
    }

    Some(out.trim().to_string())
}
