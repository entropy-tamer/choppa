use regex::Regex;
use std::sync::LazyLock;

/// Characters that vitest uses as homoglyphs and their ASCII replacements.
/// Each entry is (homoglyph_codepoint, ascii_replacement).
const HOMOGLYPH_MAP: [(&str, &str); 13] = [
    // Arrow/pointer characters -> standard >
    ("\u{276F}", ">"), // HEAVY RIGHT-POINTING ANGLE QUOTATION MARK ORNAMENT
    ("\u{27A4}", ">"), // WHITE RIGHTWARDS ARROWHEAD
    ("\u{27A5}", ">"), // BLACK RIGHTWARDS ARROWHEAD
    ("\u{27A8}", ">"), // HEAVY ROUNDED RIGHTWARDS ARROWHEAD
    ("\u{27AA}", ">"), // BLACK RIGHTWARDS HEAD ARROW
    ("\u{27AB}", ">"), // HEAVY ROUND-ENDED RIGHTWARDS ARROW
    ("\u{FE64}", ">"), // SMALL RIGHT-SABING BULLET (compat form)

    // Line/drawing characters -> standard -
    ("\u{23AF}", "-"), // HORIZONTAL LINE EXTENSION
    ("\u{2393}", "-"), // TOP TORTOISE SHELL LINE
    ("\u{2500}", "-"), // BOX DRAWINGS LIGHT HORIZONTAL
    ("\u{2501}", "-"), // BOX DRAWINGS HEAVY HORIZONTAL

    // Timing characters -> removed (timing info is redundant in text)
    ("\u{23F1}", ""),  // STOPWATCH
    ("\u{23F2}", ""),  // FAST FORWARD
];

/// Checkmark/ballot characters -> ASCII + or x.
const CHECKMAP: [(&str, &str); 8] = [
    // Pass indicators
    ("\u{2714}", "+"), // HEAVY CHECK MARK
    ("\u{2713}", "+"), // CHECK MARK
    ("\u{2705}", "+"), // HEAVY WHITE CHECK MARK
    ("\u{2706}", "+"), // HEAVY MULTIPLICATION X (used as pass in some outputs)

    // Fail indicators
    ("\u{2717}", "x"), // BALLOT X
    ("\u{2715}", "x"), // MULTIPLICATION X
    ("\u{2716}", "x"), // NEGATIVE BALLOT X
    ("\u{26D4}", "x"), // BLACK CROSS (used as fail in some outputs)
];

static VITEST_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(vitest|Test Files|Tests:|Duration)").expect("vitest pattern"));

static VITEST_SUMMARY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Test Files\s+(.+)").expect("summary"));

static VITEST_TESTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Tests\s+(.+)").expect("tests"));

static VITEST_DURATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Duration\s+(.+)").expect("duration"));

static VITEST_PASS_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^[^\S\r\n]*[\u{2713}\u{2714}\u{FE51}]\s+").expect("pass line"));

static VITEST_FAIL_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^[^\S\r\n]*[\u{2717}\u{2715}\u{274C}]\s+").expect("fail line"));

/// Replace homoglyph characters with ASCII equivalents.
///
/// This is the core function that strips unicode homoglyphs from vitest output
/// before any other processing. The replacements map to standard ASCII characters
/// so LLMs can tokenize them reliably.
pub fn strip_homoglyphs(s: &str) -> String {
    let mut result = s.to_string();

    // Arrow/pointer characters
    for &(homoglyph, replacement) in HOMOGLYPH_MAP.iter() {
        if !replacement.is_empty() {
            result = result.replace(homoglyph, replacement);
        } else {
            // Remove timing characters (they leave the text after them intact)
            result = result.replace(homoglyph, "");
        }
    }

    // Check/ballot characters
    for &(homoglyph, replacement) in CHECKMAP.iter() {
        result = result.replace(homoglyph, replacement);
    }

    result
}

/// Check if output looks like vitest output.
fn looks_like_vitest(output: &str) -> bool {
    let cleaned = strip_homoglyphs(output);
    VITEST_PATTERN.is_match(&cleaned)
}

/// Compress vitest output: strip homoglyphs, keep summary and failures, hide passing tests.
#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    // First, strip homoglyphs
    let cleaned = strip_homoglyphs(trimmed);

    // Only process if it looks like vitest output
    if !looks_like_vitest(&cleaned) {
        return None;
    }

    let lines: Vec<&str> = cleaned.lines().collect();

    // Short output: just return cleaned version
    if lines.len() <= 10 {
        return Some(cleaned);
    }

    // Extract summary stats
    let mut summary_parts = Vec::new();

    for line in &lines {
        if let Some(caps) = VITEST_SUMMARY.captures(line) {
            summary_parts.push(format!("Test Files: {}", caps[1].trim()));
        }
        if let Some(caps) = VITEST_TESTS.captures(line) {
            summary_parts.push(format!("Tests: {}", caps[1].trim()));
        }
        if let Some(caps) = VITEST_DURATION.captures(line) {
            summary_parts.push(format!("Duration: {}", caps[1].trim()));
        }
    }

    // Find failures
    let mut failures = Vec::new();
    let mut in_failure = false;
    let mut failure_context = Vec::new();

    for line in &lines {
        // Start of failure block
        if VITEST_FAIL_LINE.is_match(line) {
            in_failure = true;
            failure_context.clear();
            failure_context.push(line.trim().to_string());
        } else if in_failure {
            // Continue collecting failure context until next test line or summary
            if VITEST_PASS_LINE.is_match(line) || VITEST_FAIL_LINE.is_match(line) {
                // Previous failure ended, save it
                if !failure_context.is_empty() {
                    failures.push(failure_context.join("\n"));
                    failure_context.clear();
                }
                // Start new block
                if VITEST_FAIL_LINE.is_match(line) {
                    in_failure = true;
                    failure_context.push(line.trim().to_string());
                } else {
                    in_failure = false;
                }
            } else if VITEST_SUMMARY.is_match(line) || VITEST_TESTS.is_match(line) || VITEST_DURATION.is_match(line) {
                // Summary section reached, save current failure
                if !failure_context.is_empty() {
                    failures.push(failure_context.join("\n"));
                }
                in_failure = false;
            } else {
                failure_context.push(line.trim().to_string());
            }
        }
    }

    // Save last failure context if pending
    if !failure_context.is_empty() {
        failures.push(failure_context.join("\n"));
    }

    // Build output
    let mut result = String::new();

    // Add summary
    if !summary_parts.is_empty() {
        for part in &summary_parts {
            result.push_str(part);
            result.push('\n');
        }
    }

    // Add failures
    if !failures.is_empty() {
        result.push('\n');
        result.push_str("Failures:\n");
        for failure in &failures {
            result.push('\n');
            result.push_str(failure);
            result.push('\n');
        }
    }

    // Count passing tests for info
    let passing_count = lines.iter()
        .filter(|l| VITEST_PASS_LINE.is_match(*l))
        .count();

    if passing_count > 0 && failures.is_empty() {
        result.push_str(&format!("{} tests passed\n", passing_count));
    } else if passing_count > 0 && !failures.is_empty() {
        result.push_str(&format!("\n{} other tests passed\n", passing_count));
    }

    let trimmed = result.trim();
    if trimmed.is_empty() {
        return None;
    }

    Some(trimmed.to_string())
}
