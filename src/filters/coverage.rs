//! Coverage guard for summarising filters.
//!
//! # The failure this exists to prevent
//!
//! Some filters *summarise*: they keep a handful of load-bearing lines and drop
//! everything else. That is the right thing to do for a test run, where the
//! passes are bulk and the failures are signal. It is catastrophic for anything
//! that merely *mentions* a test run.
//!
//! A markdown note that quotes a summary block is the case that actually
//! happens, because notes about this very problem quote one:
//!
//! ````text
//! # Deployment runbook
//! ...
//! The model replied:
//!
//! ```
//! Test Files: 1 passed (1)
//! Tests: 11 passed (11)
//! Duration: 207ms (transform 68%, import 16%, tests 11%, worker 5%)
//! ```
//!
//! ## Action items
//! - Alice to draft the migration plan
//! ````
//!
//! Every `looks_like_*` guard in this crate is a substring or pattern test over
//! the whole payload, so that document passes. The filter then extracts the
//! three summary lines and returns *only* those, discarding the other 99.7% of
//! the file and presenting the extracted fragment as the complete result. The
//! caller sees a shorter string and a `filter:` name, so nothing signals a
//! problem.
//!
//! Measured on the live daemon: a 37,313-byte note became 112 bytes, and the
//! 112 bytes read `Tests: 11 passed (11)` — a statement about a run that was
//! quoted in the document and had not just happened. A filter that does this is
//! worse than no filter, because the output is not merely lossy, it is
//! confidently wrong.
//!
//! # The invariant
//!
//! **A summarising filter may only discard what it can account for.**
//!
//! Every line must be one of:
//!
//! * kept in the output, or
//! * recognised as structure the filter deliberately drops (a banner, a
//!   wall-clock timestamp, a per-test result marker, a source frame).
//!
//! A line that is neither is being deleted without a decision. If those lines
//! are the majority, the payload is not the format the filter was written for,
//! and the honest answer is to decline.
//!
//! Declining costs a scan. Fabricating costs the agent its ground truth, and
//! there is no signal downstream that it happened.

/// May a summarising filter proceed on this payload?
///
/// `is_accounted` receives each non-empty line and the filter's own state at
/// that point (for a filter with block structure, whether the line falls inside
/// a block whose contents are kept verbatim). It must return `true` for a line
/// the filter either keeps or knowingly drops.
///
/// Returns `false` — the filter must decline — when blank, or when the payload
/// is dominated by lines the filter cannot account for.
pub fn may_summarise<F>(lines: &[&str], mut is_accounted: F) -> bool
where
    F: FnMut(&str) -> bool,
{
    let mut total = 0usize;
    let mut accounted = 0usize;

    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        total += 1;
        if is_accounted(line) {
            accounted += 1;
        }
    }

    if total == 0 {
        return false;
    }

    // Integer arithmetic against a doubled numerator: no float comparison, and
    // the boundary case is exact rather than dependent on rounding.
    accounted * 2 >= total
}

/// Share of non-empty lines `may_summarise` would accept, for diagnostics and
/// for tests that want to assert how close a payload sits to the boundary.
#[must_use]
pub fn accounted_ratio<F>(lines: &[&str], mut is_accounted: F) -> f64
where
    F: FnMut(&str) -> bool,
{
    let mut total = 0usize;
    let mut accounted = 0usize;

    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        total += 1;
        if is_accounted(line) {
            accounted += 1;
        }
    }

    if total == 0 {
        return 0.0;
    }
    accounted as f64 / total as f64
}
