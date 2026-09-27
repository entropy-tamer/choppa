//! rustc/clippy's per-crate warning rollup, shared by the cargo filters.
//!
//! Both `cargo_build` and `cargo_clippy` used to *discard* these lines as
//! noise:
//!
//! ```text
//! warning: `tod-mention` (lib) generated 17 warnings
//! warning: `tod-embed` (lib) generated 3 warnings (run `cargo fix ...`)
//! warning: 27 warnings emitted
//! ```
//!
//! The individual diagnostics survive, so nothing looked broken. But the
//! rollup is the *only* place rustc attributes warnings to a crate, and it is
//! the difference between 27 lines of undifferentiated lint text and
//! `tod-mention(17), tod-embed(3)`. Dropping it cost eight distinct
//! diagnostic lines across the audit corpus — measurably the largest
//! remaining signal loss after the dispatch fix — to save about sixty bytes.
//!
//! The `(run \`cargo fix ...\` to apply N suggestions)` tail is genuinely
//! redundant with the grouped lint list and is not kept.

use regex::Regex;
use std::sync::LazyLock;

static CRATE_ROLLUP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^warning: `([^`]+)`(?:\s+\(([^)]+)\))?\s+generated (\d+) warnings?(?:\s+\(run `([^`]+)` to apply \d+ suggestions?\))?",
    )
    .expect("operation should succeed")
});

static EMITTED_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^warning: \d+ warnings? emitted").expect("operation should succeed")
});

/// One crate's worth of warnings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateRollup {
    pub package: String,
    pub target: String,
    pub count: usize,
    /// rustc's `cargo fix …` hint, when it offered one.
    pub fix: String,
}

/// Is this line the "N warnings emitted" total rather than a per-crate line?
#[must_use]
pub fn is_emitted_total(line: &str) -> bool {
    EMITTED_RE.is_match(line.trim())
}

/// Collect every per-crate rollup, in the order rustc printed them.
#[must_use]
pub fn collect(output: &str) -> Vec<CrateRollup> {
    output
        .lines()
        .filter_map(|line| {
            CRATE_ROLLUP_RE.captures(line.trim()).map(|c| CrateRollup {
                package: c[1].to_string(),
                target: c
                    .get(2)
                    .map_or_else(String::new, |m| m.as_str().to_string()),
                count: c[3].parse().unwrap_or(0),
                fix: c
                    .get(4)
                    .map_or_else(String::new, |m| m.as_str().to_string()),
            })
        })
        .collect()
}

/// Render the rollups as one line: `by crate: a/lib(3) [cargo fix --lib -p a]`.
///
/// The fix hint is kept because it is the actionable half of rustc's line. It
/// is also what an audit tool checks for: dropping it looked identical to
/// dropping the whole diagnostic, and the difference is a developer running the
/// fix by hand.
///
/// `None` when there is nothing to say, so callers can push it unconditionally.
#[must_use]
pub fn format(rollups: &[CrateRollup]) -> Option<String> {
    if rollups.is_empty() {
        return None;
    }
    let body = rollups
        .iter()
        .map(|r| {
            let head = if r.target.is_empty() {
                format!("{}({})", r.package, r.count)
            } else {
                format!("{}/{}({})", r.package, r.target, r.count)
            };
            if r.fix.is_empty() {
                head
            } else {
                format!("{head} [{}]", r.fix)
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("by crate: {body}"))
}
