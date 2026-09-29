use regex::Regex;
use std::sync::LazyLock;

/// The canonical escape-sequence stripper, re-exported from [`crate::waste`]
/// for the same reason `vitest` re-exports it: two strippers in one crate is
/// how a filter ends up one `ESC[2K` away from eating its own output.
pub use crate::waste::strip_ansi;

fn strip_homoglyphs(input: &str) -> String {
    crate::waste::strip_status_glyphs(input)
}

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
/// A failure line in the spec reporter. The reporter prints the failing test
/// name, the assertion and the stack under it, and every one of those lines is
/// load-bearing, so this only *detects* — it never truncates. Pass lines are
/// deliberately not matched: they are the bulk of the output and carry no
/// diagnostic, so dropping them is the whole compression.
static RE_SPEC_FAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*x\s").expect("literal pattern for re_spec_fail"));

/// `ℹ tests 38` and friends, already glyph-normalised to `i`.
static RE_SUMMARY_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^i\s+(tests|suites|pass|fail|cancelled|skipped|todo)\s+(\S+)\s*$")
        .expect("literal pattern for re_summary_item")
});

/// TAP is the other reporter `node --test` can be configured to use, and it is
/// what CI tends to select. `ok 1 - name` / `not ok 2 - name`.
static RE_TAP_FAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^not ok\s+\d+").expect("literal pattern for re_tap_fail"));

/// A passing test in the spec reporter and in TAP. Dropped deliberately, so
/// the coverage guard counts these as accounted rather than as deletions.
static RE_SPEC_PASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\+\s").expect("literal pattern for re_spec_pass"));
static RE_TAP_PASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ok\s+\d+").expect("literal pattern for re_tap_pass"));

static RE_TAP_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^#\s+(tests|pass|fail|cancelled|skipped|todo)\s+(\S+)\s*$")
        .expect("literal pattern for re_tap_summary")
});

/// Cheap guard, checked before any restructuring. The Vitest chain learned the
/// hard way that a filter reached from a broad `contains` will happily rewrite
/// output it does not understand, so the cost of running the rest of this file
/// is only paid once the output is known to be a test run.
fn looks_like_node_test_output(output: &str) -> bool {
    output.contains("tests ")
        || output.contains("pass ")
        || output.contains("not ok")
        || output
            .lines()
            .any(|l| RE_SPEC_FAIL.is_match(l) || RE_TAP_FAIL.is_match(l))
}

/// Is this line one the filter either keeps or knowingly drops?
///
/// A passing test line is dropped deliberately — that is the compression — so
/// it counts as accounted. Anything else that is neither a failure line, a
/// summary counter, nor part of a failure block is deleted without a decision.
fn is_accounted_line(line: &str, in_failure_block: bool) -> bool {
    if in_failure_block {
        return true;
    }
    let t = line.trim();
    RE_SPEC_FAIL.is_match(line)
        || RE_TAP_FAIL.is_match(line)
        || RE_SUMMARY_ITEM.is_match(t)
        || RE_TAP_SUMMARY.is_match(t)
        || RE_SPEC_PASS.is_match(line)
        || RE_TAP_PASS.is_match(line)
}

/// Track the failure-block state with the same transitions the loop below uses.
fn account_for() -> impl FnMut(&str) -> bool + use<> {
    let mut in_failure_block = false;
    move |line: &str| {
        if RE_SPEC_FAIL.is_match(line) || RE_TAP_FAIL.is_match(line) {
            in_failure_block = true;
        } else if RE_SUMMARY_ITEM.is_match(line.trim()) || RE_TAP_SUMMARY.is_match(line.trim()) {
            in_failure_block = false;
        }
        is_accounted_line(line, in_failure_block)
    }
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    let cleaned = strip_homoglyphs(&strip_ansi(trimmed));
    if !looks_like_node_test_output(&cleaned) {
        return None;
    }

    // Coverage guard. The loop below keeps failures and summary counters and
    // discards everything else, so a payload this filter does not actually
    // understand would be silently reduced to whatever counters it happened to
    // contain. `looks_like_node_test_output` above matches on bare substrings
    // such as "tests ", which a document quoting a run satisfies; see
    // `crate::filters::coverage`.
    let lines: Vec<&str> = cleaned.lines().collect();
    if !crate::filters::coverage::may_summarise(&lines, account_for()) {
        return None;
    }

    let mut failures: Vec<String> = Vec::new();
    let mut summary: Vec<String> = Vec::new();
    let mut in_failure_block = false;

    for line in cleaned.lines() {
        let line = line.trim_end();

        if RE_SPEC_FAIL.is_match(line) || RE_TAP_FAIL.is_match(line) {
            in_failure_block = true;
            failures.push(line.trim_start().to_string());
            continue;
        }

        if let Some(caps) = RE_SUMMARY_ITEM.captures(line.trim()) {
            summary.push(format!("{}: {}", &caps[1], &caps[2]));
            continue;
        }
        if let Some(caps) = RE_TAP_SUMMARY.captures(line.trim()) {
            summary.push(format!("{}: {}", &caps[1], &caps[2]));
            continue;
        }

        // The stack under a failing assertion is part of the failure.
        if in_failure_block && !line.trim().is_empty() {
            failures.push(line.to_string());
        }
    }

    // Nothing recognisable survived, so decline rather than rewrite. Returning
    // the original untouched is what `auto_detect` does, and it is the safe
    // default: a filter that declines has cost nothing but a scan.
    if summary.is_empty() && failures.is_empty() {
        return None;
    }

    let mut out = failures;
    if !out.is_empty() {
        out.push(String::new());
    }
    out.extend(summary);
    Some(out.join("\n"))
}
