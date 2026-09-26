use regex::Regex;
use std::sync::LazyLock;
use crate::filters::{json_compress, gpp_build, shellcheck, ctest};

static LOG_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4}[-/]\d{2}[-/]\d{2}[T ]\d{2}:\d{2}|\d{2}:\d{2}:\d{2}|\w{3}\s+\d{1,2}\s+\d{2}:\d{2}:\d{2})").expect("operation should succeed"));
static LOG_LEVEL_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(DEBUG|INFO|WARN(?:ING)?|ERROR|FATAL|TRACE|CRITICAL)\b").expect("operation should succeed"));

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
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return Some(json_compress::compress_json(parsed));
        }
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
    // Simple log compression: show first 5 and last 5 lines
    if lines.len() <= 10 {
        return lines.join("\n");
    }

    let first = lines.iter().take(5).copied().collect::<Vec<_>>().join("\n");
    let last = lines.iter().skip(lines.len() - 5).copied().collect::<Vec<_>>().join("\n");
    let hidden = lines.len() - 10;

    format!("{first}\n... {hidden} log lines hidden ...\n{last}")
}

fn compress_plain_text(lines: &[&str]) -> String {
    // Simple truncation for plain text
    if lines.len() <= 20 {
        return lines.join("\n");
    }

    let first = lines.iter().take(10).copied().collect::<Vec<_>>().join("\n");
    let last = lines.iter().skip(lines.len() - 10).copied().collect::<Vec<_>>().join("\n");
    let hidden = lines.len() - 20;

    format!("{first}\n... {hidden} lines hidden ...\n{last}")
}