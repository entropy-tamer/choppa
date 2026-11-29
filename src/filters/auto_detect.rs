use crate::filters::{ctest, gpp_build, json_compress, shellcheck};
use regex::Regex;
use std::sync::LazyLock;

static LOG_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d{4}[-/]\d{2}[-/]\d{2}[T ]\d{2}:\d{2}|\d{2}:\d{2}:\d{2}|\w{3}\s+\d{1,2}\s+\d{2}:\d{2}:\d{2})").expect("operation should succeed")
});
static LOG_LEVEL_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(DEBUG|INFO|WARN(?:ING)?|ERROR|FATAL|TRACE|CRITICAL)\b")
        .expect("operation should succeed")
});

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();

    // Don't compress short output
    if lines.len() < 20 && trimmed.len() < 500 {
        return None;
    }

    // JSON detection
    if let Some(result) = try_json_compress(trimmed) {
        return Some(result);
    }

    // g++/gcc/clang detection
    if let Some(result) = gpp_build::compress(trimmed, false) {
        return Some(result);
    }

    // shellcheck detection
    if let Some(result) = shellcheck::compress(trimmed, false) {
        return Some(result);
    }

    // ctest detection
    if let Some(result) = ctest::compress(trimmed, false) {
        return Some(result);
    }

    // Vitest by output: a runner reached through a wrapper choppa has never
    // heard of. Ahead of the C/C++ detections -- a test failure is worth more
    // than a guessed build error. See a31700d.
    if let Some(result) = crate::filters::vitest::compress(trimmed, false) {
        return Some(result);
    }

    // Progress bars: repeated frames on one line are noise, but the text
    // around them is the reason the command was run. See `filters::progress`.
    if let Some(result) = crate::filters::progress::compress(trimmed) {
        return Some(result);
    }

    // Log detection
    if looks_like_log(&lines) {
        return Some(compress_log(&lines));
    }

    // Plain text fallback
    Some(compress_plain_text(&lines))
}

fn try_json_compress(output: &str) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Check if it looks like JSON
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(trimmed)
    {
        return Some(json_compress::compress_json(parsed));
    }

    None
}

fn looks_like_log(lines: &[&str]) -> bool {
    if lines.len() < 5 {
        return false;
    }

    let mut log_like_count = 0;
    for line in lines.iter().take(10) {
        if LOG_PATTERN.is_match(line) || LOG_LEVEL_PATTERN.is_match(line) {
            log_like_count += 1;
        }
    }

    log_like_count >= 3
}

fn compress_log(lines: &[&str]) -> String {
    // Log-shaped output is the one place where "first N and last N" is actively
    // the wrong policy: a service that has been failing for an hour puts the
    // failure in the middle of the window and the first five lines are
    // yesterday's start-up chatter. Measured on the audit corpus, a
    // `journalctl` capture lost its only `status=1/FAILURE` line to exactly
    // this.
    //
    // So: signal-bearing lines win a slot in the window, and the remaining
    // slots go to the head and tail as before. Repetition is the common case
    // in a log, so each distinct fingerprint is kept once.
    let mut signals: Vec<&str> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for line in lines {
        if is_log_signal(line) {
            seen.insert(log_fingerprint(line));
        }
    }
    let mut emitted: std::collections::HashSet<String> = std::collections::HashSet::new();
    for line in lines {
        if is_log_signal(line) && emitted.insert(log_fingerprint(line)) {
            signals.push(line);
        }
    }

    const MAX_SIGNALS: usize = 10;
    if signals.len() > MAX_SIGNALS {
        let extra = signals.len() - MAX_SIGNALS;
        signals.truncate(MAX_SIGNALS);
        let mut out = signals.join("\n");
        out.push_str(&format!("\n... {extra} further problem line(s) hidden ..."));
        return out;
    }

    if signals.is_empty() {
        if lines.len() <= 10 {
            return lines.join("\n");
        }
        let first = lines.iter().take(5).copied().collect::<Vec<_>>().join("\n");
        let last = lines
            .iter()
            .skip(lines.len() - 5)
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        return format!(
            "{first}\n... {} log lines hidden ...\n{last}",
            lines.len() - 10
        );
    }

    // Context lines, skipping anything whose fingerprint a signal already used.
    // Skipping only for *exact* equality with a kept line let a run of twenty
    // identical failures put five copies in the head window while the dedup
    // reported one.
    let is_repeat = |l: &str| seen.contains(&log_fingerprint(l));
    let head: Vec<&str> = lines
        .iter()
        .take(5)
        .copied()
        .filter(|l| !is_repeat(l))
        .collect();
    let tail: Vec<&str> = lines
        .iter()
        .skip(lines.len().saturating_sub(5))
        .copied()
        .filter(|l| !is_repeat(l))
        .collect();

    let mut parts: Vec<String> = Vec::new();
    if !head.is_empty() {
        parts.push(head.join("\n"));
    }
    parts.push(signals.join("\n"));
    if !tail.is_empty() {
        parts.push(tail.join("\n"));
    }
    parts.join("\n")
}

/// Does this log line report something that went wrong?
///
/// Mirrors the audit tool's signal rules, narrowed to the forms a log actually
/// carries. A line mentioning the word "error" in passing is not a problem
/// line; one that says `status=1/FAILURE` or starts `error:` is.
fn is_log_signal(line: &str) -> bool {
    let l = line.trim_start();
    l.contains("status=1/FAILURE")
        || l.contains("status=2/FAILURE")
        || l.contains("status=255/FAILURE")
        || l.starts_with("error:")
        || l.starts_with("ERROR")
        || l.starts_with("FATAL")
        || l.starts_with("CRITICAL")
        || l.starts_with("panic")
        || l.contains("OOMKilled")
        || l.contains("Segmentation fault")
        || l.contains("Traceback (most recent call last)")
}

/// A log line reduced to its variable parts, so thirty identical failures
/// fingerprint as one.
fn log_fingerprint(line: &str) -> String {
    line.split_whitespace()
        .filter(|w| {
            // Timestamps, pids and durations are what makes a repeat a repeat.
            !(w.len() >= 6
                && w.as_bytes()
                    .iter()
                    .all(|c| c.is_ascii_digit() || *c == b':' || *c == b'-' || *c == b'.'))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A whole-line outcome, not the word `ok` inside prose or a test name.
///
/// `compress_log` promotes problem lines into its window for the same reason:
/// a run's verdict is the thing the reader came for, and head/tail windows put
/// it in the elided middle whenever the interesting check ran early. Keeping
/// the failure tail while dropping `OK - demo verified` makes two renderings
/// of one run disagree about which checks passed.
fn is_outcome_line(line: &str) -> bool {
    let l = line.trim_start();
    let word = l
        .split(|c: char| c.is_whitespace() || c == '-' || c == ':')
        .next()
        .unwrap_or("");
    matches!(word, "OK" | "PASS" | "PASSED" | "SUCCESS" | "SUCCESSFULLY")
        && (l.len() == word.len()
            || l[word.len()..].starts_with(|c: char| c.is_whitespace() || c == '-' || c == ':'))
}

fn compress_plain_text(lines: &[&str]) -> String {
    // Simple truncation for plain text
    if lines.len() <= 20 {
        return lines.join("\n");
    }

    const HEAD: usize = 10;
    const TAIL: usize = 10;
    const MAX_OUTCOMES: usize = 5;

    // Only outcomes outside the head/tail window need promoting. Anything
    // inside it already survives; emitting it twice would double-report.
    let mut outcomes: Vec<&str> = Vec::new();
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (index, line) in lines.iter().enumerate() {
        if index < HEAD || index >= lines.len() - TAIL {
            continue;
        }
        if is_outcome_line(line) && seen.insert(line.trim()) {
            outcomes.push(line);
            if outcomes.len() == MAX_OUTCOMES {
                break;
            }
        }
    }

    let promoted = outcomes.len();
    let first = lines
        .iter()
        .take(HEAD)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let mut parts: Vec<String> = Vec::new();
    parts.push(first);
    for line in outcomes {
        parts.push(line.trim().to_string());
    }
    let hidden = lines.len() - HEAD - TAIL - promoted;
    let last = lines
        .iter()
        .skip(lines.len() - TAIL)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    parts.push(format!("... {hidden} lines hidden ..."));
    parts.push(last);
    parts.join("\n")
}

#[cfg(test)]
mod outcome_tests {
    use super::*;

    #[test]
    fn whole_line_outcomes_match() {
        for line in [
            "OK",
            "OK - demo verified",
            "PASS 12/12",
            "PASSED",
            "SUCCESS: build complete",
            "  OK: linked",
        ] {
            assert!(is_outcome_line(line), "should match: {line:?}");
        }
    }

    #[test]
    fn prose_and_test_names_do_not_match() {
        for line in [
            "runbook line 1: OK means continue",
            "test_ok passed",
            "ok",
            "OKAY then continue",
            "not OK yet",
            "the build succeeded",
        ] {
            assert!(!is_outcome_line(line), "should not match: {line:?}");
        }
    }
}
