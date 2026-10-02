//! The absence-claim gate.
//!
//! A filter that cannot find what it is looking for has learned nothing about
//! the run. Several filters in this crate were written to return `"no problems"`
//! when their parse came up empty, which quietly turns two completely different
//! situations into the same confident sentence:
//!
//! * the tool ran and found nothing, and
//! * the tool said something this filter does not understand.
//!
//! Measured against real output, `ruff.rs` did the second while claiming the
//! first. `ruff` 0.16.9 draws its findings as
//!
//! ```text
//! I001 [*] Import block is un-sorted or un-formatted
//!  --> /tmp/x.py:1:1
//! ```
//!
//! rule code first, location on the following line. `RE_RUFF_PROBLEM` expects
//! the location first, which is the shape `ruff --output-format=concise` emits
//! and that no longer defaults. So `problems` was empty, and the filter
//! answered `no problems` about a payload that ended `Found 3 errors.` —
//! 1017 bytes of three concrete lint failures compressed to 11 bytes at ratio
//! 0.01, the best-looking compression number in the system.
//!
//! That is the same failure the crate has hit three times already, in a new
//! place: **a cross-cutting guarantee implemented inside one filter instead of
//! on the pipeline**. `tsc.rs` had already worked this out for itself — when
//! its parse came up empty it looked for unparsed content and returned `None`.
//! The lesson was written down and the fix stayed local, so `eslint.rs`,
//! `golangci_lint.rs` and every filter written afterwards still have the hole.
//!
//! So the guarantee lives here, on the single seam every filter returns
//! through. A filter may still say "no problems"; it may not say it unless the
//! payload proves it.

/// Does this string assert that there is nothing wrong?
///
/// Deliberately a small closed list rather than a pattern over the output.
/// The list is the vocabulary of this crate's own filters, so a new filter has
/// to be added here to be gated — which is the point: the guarantee is visible
/// in one place instead of implied by sixty filters.
const ABSENCE_CLAIMS: &[&str] = &[
    "no problems",
    "no problem",
    "no issues",
    "no issue",
    "no errors",
    "no error",
    "no failures",
    "no warnings",
    "nothing to commit",
    "working tree clean",
];

/// Kebab-case diagnostic code at column zero, e.g. `invalid-syntax: Expected a
/// statement` from `ruff`, or `unresolved-import: no such package`. Kept
/// separate from `DIAG_FORM` because it carries no digits, and because it is
/// the one shape that made the pipeline agree with a filter that had dropped
/// every finding in the payload: the filter said `no problems`, and the gate
/// then found nothing in the payload to contradict it.
static KEBAB_CODE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"^[a-z][a-z0-9]*(?:-[a-z0-9]+)+:\s").expect("literal pattern for kebab_code")
});

/// Would `text` be read by a reader — human or model — as "there is nothing
/// wrong here"?
#[must_use]
pub fn is_absence_claim(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    // A claim that is the entire verdict, not a phrase buried in a report.
    // `"3 problems (0 errors, 2 warnings)"` contains "0 errors" but is not a
    // claim that nothing is wrong.
    if t.lines().count() > 1 {
        return false;
    }
    let lowered = t.to_ascii_lowercase();
    ABSENCE_CLAIMS.iter().any(|c| lowered == *c)
}

/// Diagnostic *form*, anchored at column zero.
///
/// This is the fix the audit note already worked out and recorded: requiring
/// structural form at column zero is what separates a real diagnostic from a
/// commit message that says "asserts" or a file listing that contains
/// `Errors.log`. Real tools print flush left.
///
/// Covers both directions: a payload with `warning:` lines is not clean, and a
/// payload with no column-zero diagnostic form is not *disproved* — this is a
/// guard against over-claiming, not a detector.
#[must_use]
pub fn has_diagnostic_form(payload: &str) -> bool {
    payload.lines().any(|line| {
        let line = line.trim_end();
        line.starts_with("error:")
            // rustc and friends draw the code in brackets, not after a colon:
            // `error[E0599]: no method named `insert``.
            || line.starts_with("error[")
            || line.starts_with("warning:")
            || line.starts_with("warning[")
            || line.starts_with("ERROR")
            || line.starts_with("FAILED")
            || line.starts_with("FAIL ")
            || line.starts_with("Traceback (most recent call last):")
            || KEBAB_CODE.is_match(line)
            || DIAG_FORM.is_match(line)
    })
}

/// `Found 3 errors.` · `Found 0 errors` · `3 errors in 2 files`
static DIAG_FORM: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?x)
    ^Found\s+\d+\s+(errors?|warnings?|problems?|issues?|failures?)
    | ^\d+\s+(errors?|warnings?|problems?|issues?|failures?)\b
    | ^\S+\(\d+,\d+\):\s*(error|warning)
    | ^\S+:\d+:\d+:\s*(error|warning|note)
    | ^[A-Z]{1,6}\d{3,4}\b
",
    )
    .expect("literal pattern for DIAG_FORM")
});

/// The tool's own affirmative statement that it found nothing.
///
/// Sourced from the tools this crate filters, and deliberately requiring the
/// tool's own words rather than inferring a clean run from "nothing matched".
/// `All checks passed!` is ruff. `Success: no issues found` is `cargo clippy`.
/// `All tests passed` is `cargo test`. A payload with none of these is a
/// payload whose cleanliness this crate has no evidence for.
const CLEAN_STATEMENTS: &[&str] = &[
    "all checks passed",
    "no issues found",
    "success: no issues found",
    "all tests passed",
    "0 errors",
    "0 problems",
    "0 errors, 0 warnings",
];

/// May this absence claim be accepted, given the payload it was derived from?
///
/// The verdict is "earned" only when the payload both states cleanliness in the
/// tool's own words and contains nothing in diagnostic form. The first half
/// stops a filter from inventing a clean bill for a payload it never
/// understood; the second stops it from inventing one for a payload the tool
/// itself contradicted.
///
/// A payload that is empty or blank *is* earned — a linter that printed nothing
/// did find nothing, and `ruff.rs` relies on this for its own empty branch.
#[must_use]
pub fn claim_is_earned(payload: &str) -> bool {
    if payload.trim().is_empty() {
        return true;
    }
    if has_diagnostic_form(payload) {
        return false;
    }
    let lowered = payload.to_ascii_lowercase();
    CLEAN_STATEMENTS.iter().any(|c| lowered.contains(c))
}
