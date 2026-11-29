//! Woodpecker tool output: cut cargo's git-update storm, keep the failure.
//!
//! A real `woodpecker logs` result carried 73 `Updating git repository` lines,
//! two submodule updates and a crates.io index update, then one genuine
//! `getrandom` revspec failure. The progress lines say where cargo looked; they
//! say nothing about what happened, and the model re-read the same 7 KB four
//! times to find the line that mattered.
//!
//! This filter only removes lines that are *pure progress*. Every other line
//! survives verbatim, including the `Caused by:` chain, so the error is never
//! reconstructed from memory. The summary records the count and the first and
//! last update; a reader who needs the full list still has the raw result.
//!
//! `first error:` is deliberately not produced here. The harness decides what
//! the first error is, and a repo named `thiserror` is not one.

pub const FILTER_NAME: &str = "woodpecker";

const MIN_LINES: usize = 12;
const MIN_UPDATES: usize = 3;

const UPDATE_PREFIXES: &[&str] = &[
    "Updating git repository",
    "Updating git submodule",
    "Updating crates.io index",
];

#[must_use]
fn is_update(line: &str) -> bool {
    let t = line.trim_start();
    UPDATE_PREFIXES.iter().any(|prefix| t.starts_with(prefix))
}

fn has_diagnostic(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    [
        "error:",
        "error[",
        "fatal:",
        "failed to",
        "fault:",
        "caused by:",
        "warning:",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

/// The harness used to hand choppa a decoded log as one enormous line, and
/// `auto_detect` declined it because it could not find line boundaries.
/// Split on the markers we know rather than guessing at arbitrary columns:
/// a quoted document that merely mentions a marker stays one line.
fn logical_lines(output: &str) -> Vec<String> {
    if output.lines().count() > 3 {
        return output.lines().map(str::to_string).collect();
    }
    let mut text = output.to_string();
    for marker in [
        "Updating git repository",
        "Updating git submodule",
        "Updating crates.io index",
        "Caused by:",
        "error:",
    ] {
        if text.matches(marker).count() > 1 {
            text = text.replace(marker, &format!("\n{marker}"));
        }
    }
    text.lines().map(str::to_string).collect()
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let lines = logical_lines(output.trim_end_matches(['\r', '\n']));
    if lines.len() < MIN_LINES {
        return None;
    }
    let updates = lines.iter().filter(|line| is_update(line)).count();
    if updates < MIN_UPDATES {
        return None;
    }

    let mut kept: Vec<String> = Vec::with_capacity(lines.len());
    let mut first: Option<String> = None;
    let mut last: Option<String> = None;
    for line in lines {
        if is_update(&line) && !has_diagnostic(&line) {
            first.get_or_insert_with(|| line.trim().to_string());
            last = Some(line.trim().to_string());
            continue;
        }
        kept.push(line);
    }

    // The notice goes at the end, the way every other filter's disclosure
    // does. `filters::compress` annotates every named filter on return, and a
    // mid-log notice is outside its tail window: that produced two notices,
    // one about progress and one about line counts. Examples are bounded -- a
    // 73-repo URL list is the noise being removed, not information worth
    // keeping.
    let examples = format!(
        "first: {}, last: {}",
        first.as_deref().unwrap_or("?"),
        last.as_deref().unwrap_or("?")
    );
    let notice = format!(
        "[choppa: {updates} git update progress lines omitted; {examples}; no diagnostics were in the omitted lines]"
    );
    kept.push(notice);
    let compressed = kept.join("\n");
    if compressed.len() >= output.len() {
        return None;
    }
    Some(compressed)
}
