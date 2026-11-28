use regex::Regex;
use std::sync::LazyLock;

// ============================================================================
// ANSI
// ============================================================================

/// The canonical escape-sequence stripper lives in [`crate::waste`] and is
/// re-exported here so the vitest entry point keeps working unchanged.
///
/// Vitest 5 is why it exists at all. Vitest colourises *every* line, including
/// the summary block, so a summary line is not `\s*Tests\s+` but
/// `ESC[2m Tests ESC[22m ESC[1m...`. Every `^`-anchored pattern in this filter
/// silently stops matching, the filter degrades to "return the input unchanged",
/// and every glyph survives into the tool result — which is what makes the
/// agent's homoglyph detector fire on its own test output.
///
/// Having two strippers in one crate is how a filter ends up one `ESC[2K` away
/// from eating its own output, so there is exactly one.
pub use crate::waste::strip_ansi;

// ============================================================================
// Homoglyph normalisation
// ============================================================================

/// Replace box-drawing, arrow, geometric, dingbat and symbol characters with
/// ASCII.
///
/// Vitest 5 glyphs used to be a named table in this file. The named
/// substitutions now live in [`crate::waste::strip_status_glyphs`] so they
/// apply to every payload, not just one that matched this filter; what stays
/// here is the range sweep, which is aggressive enough that it belongs only
/// where the format is known.
///
/// The sweep exists because a named map is a maintenance liability: it only
/// covers glyphs somebody thought to list, and a new Vitest release ships new
/// ones silently. These ranges are decorative-only, so no information is lost
/// by flattening them. Whatever is left after this is text, and text is what
/// the caller wants.
fn strip_remaining_symbols(s: &str) -> String {
    s.chars()
        .map(|c| {
            let cp = c as u32;
            let decorative = matches!(cp,
                0x2190..=0x21FF  // arrows
                | 0x2300..=0x23FF // misc technical (brackets, stopwatch)
                | 0x2500..=0x257F // box drawing
                | 0x2580..=0x259F // block elements
                | 0x25A0..=0x25FF // geometric shapes
                | 0x2600..=0x26FF // misc symbols
                | 0x2700..=0x27BF // dingbats
                | 0x2B00..=0x2BFF // misc symbols and arrows
                | 0x00A0..=0x00BF // latin-1 punctuation commonly used as symbols
            );
            if decorative {
                // Box-drawing and block runes read as a rule; everything else
                // is a marker or separator. A single hyphen is a safe stand-in
                // for both and cannot itself be a homoglyph.
                '-'
            } else {
                c
            }
        })
        .collect()
}

/// Normalise Vitest output to ASCII: ANSI first, then named glyphs, then a
/// range-based sweep for anything not named.
pub fn strip_homoglyphs(s: &str) -> String {
    let without_ansi = strip_ansi(s);
    strip_remaining_symbols(&crate::waste::strip_status_glyphs(&without_ansi))
}

// ============================================================================
// Patterns
// ============================================================================

/// Vitest 5 prints `RUN  v5.0.1 <root>`; older versions printed the version
/// alone. Accept either, and accept the summary words that every version has.
static VITEST_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(v\d+\.\d+\.\d+|vitest|Test Files|\bTests\s+\d|Start at|Duration)")
        .expect("vitest pattern")
});

/// ` Test Files  1 passed (1)` in Vitest 5, `Test Files  1 passed` in older.
/// The colon is optional because Vitest 5 dropped it.
static VITEST_SUMMARY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Test Files\s*:?\s*(.+)").expect("summary"));

static VITEST_TESTS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Tests\s*:?\s*(.+)").expect("tests"));

static VITEST_DURATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Duration\s*:?\s*(.+)").expect("duration"));

/// A Vitest 5 failure block header: ` FAIL  path/to/file.test.ts > suite > name`.
///
/// The whole header is kept, not just the path. The `> suite > name` tail is
/// the only place the output says *which* test failed; dropping it leaves an
/// agent with two identical `FAIL <file>` lines and no way to tell them apart.
static VITEST_FAIL_HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*FAIL\s+(.+)$").expect("fail header"));

/// Indented per-test result lines. After normalisation a pass is `+`, a fail is
/// `x`, and a skip is `-`, so the marker alone is enough to classify.
static VITEST_PASS_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*\+\s+\S").expect("pass line"));
static VITEST_FAIL_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*x\s+\S").expect("fail line"));

/// The `RUN  v5.0.1 <root>` banner. Dropped from the summary: it is the least
/// useful line in the output and the most likely to be mistaken for content.
static VITEST_BANNER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*RUN\s+v\d+\.\d+\.\d+.*$").expect("banner"));

/// A `Failed Tests 2` section header, and the `[1/2]` rule that separates
/// individual failure blocks. Both are structural, not content.
static VITEST_FAILED_HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Failed Tests\s+\d+").expect("failed header"));
static VITEST_BLOCK_RULE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*-+\s*\[\d+/\d+\]\s*-*\s*$").expect("block rule"));

/// A line of Vitest 5's source frame: `    9|         expect(...)`. Dropped in
/// favour of the `> file:line:col` reference, which carries the same location
/// in a fraction of the tokens.
static VITEST_CODE_FRAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(?:\d+\||\|)\s*\S?").expect("code frame"));

/// The `> file:line:col` pointer that precedes the frame.
static VITEST_LOCATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*>\s+\S+:\d+:\d+").expect("location"));

/// `Start at 17:59:35`. A wall-clock time is noise in a tool result.
static VITEST_START_AT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*Start at\s+.*$").expect("start at"));

/// A skipped test: `- path/to/file.test.ts > suite > name`.
static VITEST_SKIP_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*-\s+\S").expect("skip line"));

/// A failure-only capture reached through `grep | head`: an assertion and its
/// diff, with no summary and often with a harness run separator between
/// repeats. These are the lines that were being lost to `auto_detect`.
static VITEST_ASSERTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(AssertionError|Error)\b").expect("assertion line"));
static VITEST_DIFF_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*[+-]\s+(Expected|Received):").expect("diff line"));
static VITEST_RUN_SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*---\s*end run \d+\s*---\s*$").expect("run separator"));
static VITEST_HIDDEN_MARKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*\.\.\. \d+ lines hidden \.\.\.\s*$").expect("hidden marker")
});

/// Is this line one the filter either keeps or knowingly drops?
///
/// This mirrors the assembly below line for line. A line that is none of these
/// is deleted without a decision, which is the deletion the coverage guard
/// exists to catch — see [`crate::filters::coverage`].
fn is_accounted_line(line: &str, in_failure: bool) -> bool {
    // Inside a failure block the line is kept verbatim; that is the point of
    // the block.
    if in_failure {
        return true;
    }

    VITEST_BANNER.is_match(line)
        || VITEST_START_AT.is_match(line)
        || VITEST_FAILED_HEADER.is_match(line)
        || VITEST_BLOCK_RULE.is_match(line)
        || VITEST_CODE_FRAME.is_match(line)
        || VITEST_LOCATION.is_match(line)
        || VITEST_FAIL_HEADER.is_match(line)
        || VITEST_SUMMARY.is_match(line)
        || VITEST_TESTS.is_match(line)
        || VITEST_DURATION.is_match(line)
        || VITEST_PASS_LINE.is_match(line)
        || VITEST_FAIL_LINE.is_match(line)
        || VITEST_SKIP_LINE.is_match(line)
        || VITEST_ASSERTION.is_match(line)
        || VITEST_DIFF_LINE.is_match(line)
        || VITEST_RUN_SEPARATOR.is_match(line)
        || VITEST_HIDDEN_MARKER.is_match(line)
}

/// Track whether the cursor is inside a failure block, using the same
/// transitions the assembly loop applies.
fn account_for() -> impl FnMut(&str) -> bool + use<> {
    let mut in_failure = false;
    move |line: &str| {
        if VITEST_BLOCK_RULE.is_match(line) {
            in_failure = false;
        } else if VITEST_FAIL_HEADER.is_match(line) {
            in_failure = true;
        } else if VITEST_SUMMARY.is_match(line)
            || VITEST_TESTS.is_match(line)
            || VITEST_DURATION.is_match(line)
        {
            in_failure = false;
        }
        is_accounted_line(line, in_failure)
    }
}

fn looks_like_vitest(output: &str) -> bool {
    let cleaned = strip_homoglyphs(output);
    VITEST_PATTERN.is_match(&cleaned)
}

/// Two `FAIL` headers and an assertion, with no summary to summarise.
///
/// A document quoting a single failure would also contain those lines, so the
/// second header is the floor: an agent that piped four flaky runs through
/// `head` has four, and a note has none or one.
fn looks_like_failure_capture(output: &str) -> bool {
    if VITEST_SUMMARY.is_match(output) {
        return false;
    }
    let lines: Vec<&str> = output.lines().collect();
    let fails = lines
        .iter()
        .filter(|line| VITEST_FAIL_HEADER.is_match(line))
        .count();
    fails >= 2 && lines.iter().any(|line| VITEST_ASSERTION.is_match(line))
}

/// Typographic dashes are punctuation, not status glyphs, so the shared
/// stripper leaves them alone. A failure capture is promised as ASCII by the
/// test suite; folding them here keeps the promise without changing the
/// meaning of a test name.
fn ascii_fold(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c == '\u{2014}' || c == '\u{2013}' {
                '-'
            } else {
                c
            }
        })
        .collect()
}

/// Preserve a failure-only capture. Nothing is inferred: no summary is
/// invented and every line survives unless it is an exact repeat of a whole
/// run, in which case the count is stated.
fn compress_failure_capture(lines: &[&str]) -> Option<String> {
    if !crate::filters::coverage::may_summarise(lines, account_for()) {
        return None;
    }

    let mut segments: Vec<Vec<String>> = vec![Vec::new()];
    let mut separators: Vec<String> = Vec::new();
    for line in lines {
        if VITEST_RUN_SEPARATOR.is_match(line) {
            separators.push((*line).to_string());
            segments.push(Vec::new());
        } else if let Some(last) = segments.last_mut() {
            last.push((*line).to_string());
        }
    }

    // A trailing separator leaves an empty tail segment; it is not a run.
    segments.retain(|segment| !segment.is_empty());
    let identical = segments.len() >= 2 && segments.iter().all(|s| s == &segments[0]);
    let kept = if identical {
        let mut out = segments[0].clone();
        if let Some(sep) = separators.first() {
            out.push(sep.clone());
        }
        out.push(format!(
            "[choppa: {} failures collapsed; showing one]",
            segments.len() - 1
        ));
        out
    } else {
        let mut out = Vec::new();
        for (index, segment) in segments.iter().enumerate() {
            out.extend(segment.iter().cloned());
            if let Some(sep) = separators.get(index) {
                out.push(sep.clone());
            }
        }
        out
    };

    let mut text = ascii_fold(&kept.join("\n"));
    if kept.last().is_some_and(|line| line.ends_with('\n')) {
        text.push('\n');
    }
    let out = text.trim().to_string();
    if out.is_empty() { None } else { Some(out) }
}

/// Normalise a captured line for summary use: collapse runs of whitespace.
///
/// The summary line is colourised and padded in Vitest 5, so after ANSI removal
/// it carries stray leading and trailing space and inconsistent gaps.
fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Compress Vitest output: ASCII-normalise, keep the summary and the failures,
/// drop the passes and the source frames.
#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    let cleaned = strip_homoglyphs(trimmed);

    if !looks_like_vitest(&cleaned) {
        if looks_like_failure_capture(&cleaned) {
            let lines: Vec<&str> = cleaned.lines().collect();
            return compress_failure_capture(&lines);
        }
        return None;
    }

    let lines: Vec<&str> = cleaned.lines().collect();

    // Short output: the summary is most of it, so hand back the clean text
    // rather than a restructured one. The banner and the wall-clock start time
    // are still dropped -- they are structural, and the banner carries a
    // version string that reads like content.
    //
    // The coverage guard sits *after* this branch deliberately; see below.
    if lines.len() <= 10 {
        let kept: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| !VITEST_BANNER.is_match(l) && !VITEST_START_AT.is_match(l))
            .collect();
        let mut out = kept.join("\n");
        // Re-anchor the summary labels: Vitest 5 right-aligns them.
        for (label, re) in [
            ("Test Files", &*VITEST_SUMMARY),
            ("Tests", &*VITEST_TESTS),
            ("Duration", &*VITEST_DURATION),
        ] {
            if let Some(caps) = re.captures(&out) {
                let want = format!("{label}: {}", squeeze(&caps[1]));
                let found = caps.get(0).unwrap().as_str().to_string();
                out = out.replace(&found, &want);
            }
        }
        let out = out.trim().to_string();
        return if out.is_empty() { None } else { Some(out) };
    }

    // Coverage guard, placed here and not above the short-output branch on
    // purpose.
    //
    // The invariant is that a *summarising* filter may only discard what it can
    // account for. The branch above is not summarising: it returns every line it
    // was given, minus the banner and the start time, both of which are
    // structural. Running the guard there rejected payloads it was never going
    // to damage -- a short run whose failure detail is not preceded by a `FAIL`
    // header, and vitest's own `No test files found` error, whose six lines are
    // a message and a filter/include/exclude triple with no summary to extract.
    // Those then fell through to `auto_detect` and came back larger and less
    // normalised, which is a small loss bought by a guard that was protecting
    // nothing. Measured on the live daemon: 349 -> 168 became 349 -> 223, with
    // `filter` reported as `sanitize` instead of `vitest`.
    //
    // Everything below this line DELETES: the summary is extracted and every
    // line that is not part of it is dropped. That is correct for a test run
    // and destructive for a document that quotes one. See
    // `crate::filters::coverage` for the measured case -- a 37 KB note reduced
    // to 112 bytes that read `Tests: 11 passed (11)`.
    if !crate::filters::coverage::may_summarise(&lines, account_for()) {
        return None;
    }

    // ---- summary ----------------------------------------------------------
    let mut summary: Vec<String> = Vec::new();
    for line in &lines {
        if let Some(caps) = VITEST_SUMMARY.captures(line) {
            summary.push(format!("Test Files: {}", squeeze(&caps[1])));
        } else if let Some(caps) = VITEST_TESTS.captures(line) {
            summary.push(format!("Tests: {}", squeeze(&caps[1])));
        } else if let Some(caps) = VITEST_DURATION.captures(line) {
            summary.push(format!("Duration: {}", squeeze(&caps[1])));
        }
    }

    // ---- failures ---------------------------------------------------------
    // Keyed on the `FAIL <file>` header rather than on a result marker. Vitest 5
    // prints the header once per failing test and the marker only in the
    // per-test list, so the header is the reliable boundary; the marker set is
    // a fallback for a run that fails without printing a header.
    let mut failures: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut in_failure = false;

    for line in &lines {
        if VITEST_BANNER.is_match(line)
            || VITEST_FAILED_HEADER.is_match(line)
            || VITEST_BLOCK_RULE.is_match(line)
            || VITEST_START_AT.is_match(line)
        {
            // Structural noise. A block rule also closes the block in progress.
            if VITEST_BLOCK_RULE.is_match(line) && in_failure && !current.is_empty() {
                failures.push(current.join("\n"));
                current.clear();
                in_failure = false;
            }
            continue;
        }

        if VITEST_FAIL_HEADER.is_match(line) {
            if in_failure && !current.is_empty() {
                failures.push(current.join("\n"));
            }
            current.clear();
            in_failure = true;
            let header = VITEST_FAIL_HEADER
                .captures(line)
                .map(|c| squeeze(&c[1]))
                .unwrap_or_default();
            current.push(format!("FAIL {header}"));
            continue;
        }

        if VITEST_SUMMARY.is_match(line)
            || VITEST_TESTS.is_match(line)
            || VITEST_DURATION.is_match(line)
        {
            if in_failure && !current.is_empty() {
                failures.push(current.join("\n"));
                current.clear();
            }
            in_failure = false;
            continue;
        }

        if !in_failure {
            continue;
        }

        // Inside a failure block: keep the assertion and its diff, keep the
        // file:line reference, drop the numbered source frame.
        let trimmed_line = line.trim_end();
        if trimmed_line.trim().is_empty() {
            continue;
        }
        if VITEST_CODE_FRAME.is_match(trimmed_line) && !VITEST_LOCATION.is_match(trimmed_line) {
            continue;
        }
        current.push(trimmed_line.to_string());
    }

    if !current.is_empty() {
        failures.push(current.join("\n"));
    }

    // Fallback for a run whose failures carried no header: collect the lines
    // that carry a failure marker and at least one non-blank of body.
    if failures.is_empty() {
        let mut capture = false;
        for line in &lines {
            if VITEST_FAIL_LINE.is_match(line) {
                capture = true;
            }
            if capture {
                if VITEST_PASS_LINE.is_match(line) || VITEST_SUMMARY.is_match(line) {
                    capture = false;
                    continue;
                }
                if !line.trim().is_empty() {
                    failures.push(line.trim().to_string());
                }
            }
        }
    }

    // ---- assemble ---------------------------------------------------------
    let mut result = String::new();

    for part in &summary {
        result.push_str(part);
        result.push('\n');
    }

    if !failures.is_empty() {
        result.push('\n');
        result.push_str("Failures:\n");
        for failure in &failures {
            result.push('\n');
            result.push_str(failure);
            result.push('\n');
        }
    }

    // Deliberately no pass count when the summary is missing.
    //
    // The summary is authoritative and carries the breakdown. Without it there
    // is no way to count passes honestly: `+` is both the normalised check mark
    // and the diff's added-line marker, so `+ Received` and every
    // `+   "field": value` in an assertion diff are indistinguishable from a
    // passing test line. Counting them invents a number, and it invents it in
    // the direction that stops the developer looking -- a real `| head -25`
    // truncation of a 2-failed-1-passed run reported "3 other tests passed".
    //
    // Saying nothing costs a scan. A wrong count costs the agent its ground
    // truth, and nothing downstream can tell the two apart: the failure blocks
    // below are real, so the output reads as a complete report of a run whose
    // passes it simply has no evidence for. This is the same call as the
    // coverage guard -- decline rather than fabricate.
    let final_trimmed = result.trim();
    if final_trimmed.is_empty() {
        return None;
    }

    Some(final_trimmed.to_string())
}
