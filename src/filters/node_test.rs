use regex::Regex;
use std::sync::LazyLock;

/// The canonical escape-sequence stripper, re-exported from [`crate::waste`]
/// for the same reason `vitest` re-exports it: two strippers in one crate is
/// how a filter ends up one `ESC[2K` away from eating its own output.
pub use crate::waste::strip_ansi;

/// `packages/tui` runs its 44 test files with `node --test`, which resolves to
/// Node's built-in test runner rather than Vitest. Its spec reporter decorates
/// every line, and none of the decoration is ASCII:
///
/// ```text
/// U+2714 HEAVY CHECK MARK                 the pass marker
/// U+2716 HEAVY MULTIPLICATION X           the fail marker
/// U+25B6 BLACK RIGHT-POINTING TRIANGLE    the subtest marker
/// U+2139 INFORMATION SOURCE               the summary bullet, and a
///                                         homoglyph for `i`
/// ```
///
/// With no `node` entry in the dispatch table this fell through to
/// `auto_detect`, which strips nothing, so a tui test run charged the agent
/// ~43 homoglyph warnings for characters it never wrote. That is the same
/// defect the Vitest chain fixed for Vitest, on the one runner in this repo
/// nobody had looked at.
///
/// Mapped to ASCII explicitly rather than via a range fallback: these four are
/// what the reporter emits, and a range fallback here would rewrite ordinary
/// prose that happens to contain a check mark.
const HOMOGLYPH_MAP: [(&str, &str); 4] = [
    ("\u{2714}", "+"), // HEAVY CHECK MARK
    ("\u{2716}", "x"), // HEAVY MULTIPLICATION X
    ("\u{25B6}", ">"), // BLACK RIGHT-POINTING TRIANGLE
    ("\u{2139}", "i"), // INFORMATION SOURCE
];

fn strip_homoglyphs(input: &str) -> String {
    let mut out = input.to_string();
    for (from, to) in HOMOGLYPH_MAP {
        if out.contains(from) {
            out = out.replace(from, to);
        }
    }
    out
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
static RE_TAP_FAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^not ok\s+\d+").expect("literal pattern for re_tap_fail")
});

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
        || output.lines().any(|l| RE_SPEC_FAIL.is_match(l) || RE_TAP_FAIL.is_match(l))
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
