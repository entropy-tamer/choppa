use regex::Regex;
use std::sync::LazyLock;

// ============================================================================
// ANSI
// ============================================================================

/// Length in bytes of the UTF-8 sequence starting with `first`.
fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

/// Strip ANSI escape sequences.
///
/// Vitest 5 is the reason this exists. It colourises *every* line, including the
/// summary block, so a summary line is not `\s*Tests\s+` but
/// `ESC[2m Tests ESC[22m ESC[1m...`. Every `^`-anchored pattern in this filter
/// silently stops matching, so the filter degrades to "return the input
/// unchanged" and every glyph survives into the tool result — which is what
/// makes the agent's homoglyph detector fire on test output.
///
/// The parser handles the three forms that appear in practice: CSI
/// (`ESC [ ... final`), OSC (`ESC ] ... BEL` or `ESC ] ... ESC \`), and
/// two-byte escapes.
pub fn strip_ansi(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] != 0x1b {
            let end = (i + utf8_len(bytes[i])).min(bytes.len());
            out.push_str(&s[i..end]);
            i = end;
            continue;
        }

        i += 1; // consume ESC
        if i >= bytes.len() {
            break;
        }

        match bytes[i] {
            b'[' => {
                i += 1; // consume '['
                // Parameter bytes, then intermediate bytes, then a final byte.
                while i < bytes.len() && (0x30..=0x3F).contains(&bytes[i]) {
                    i += 1;
                }
                while i < bytes.len() && (0x20..=0x2F).contains(&bytes[i]) {
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1; // final byte
                }
            }
            b']' => {
                i += 1; // consume ']'
                while i < bytes.len() {
                    if bytes[i] == 0x07 {
                        i += 1;
                        break;
                    }
                    if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
            }
            // A two-byte escape consumes its second byte when that byte is a
            // valid intermediate; anything else is left for the next iteration.
            b if (0x20..=0x2F).contains(&b) => i += 1,
            _ => {}
        }
    }

    out
}

// ============================================================================
// Homoglyph normalisation
// ============================================================================

/// Explicit (codepoint, ASCII) mappings.
///
/// These are the glyphs Vitest 5 actually emits. Vitest 5 is not the only
/// change: the failure marker moved from a ballot X to U+00D7 MULTIPLICATION
/// SIGN, and a skipped test gained a marker, neither of which older versions
/// used. The range fallback below catches everything not named here.
const HOMOGLYPH_MAP: [(&str, &str); 25] = [
    // Vitest 5 file and location pointer.
    ("\u{276F}", ">"), // HEAVY RIGHT-POINTING ANGLE QUOTATION MARK ORNAMENT
    ("\u{27A4}", ">"), // WHITE RIGHTWARDS ARROWHEAD
    ("\u{27A5}", ">"), // BLACK RIGHTWARDS ARROWHEAD
    ("\u{27A8}", ">"), // HEAVY ROUNDED RIGHTWARDS ARROWHEAD
    ("\u{27AA}", ">"), // BLACK RIGHTWARDS HEAD ARROW
    ("\u{27AB}", ">"), // HEAVY ROUNDY-ENDED RIGHTWARDS ARROW
    ("\u{FE64}", ">"), // SMALL RIGHT-SABING BULLET (compat form)

    // Vitest 5 result markers. The multiplication sign and the down arrow are
    // the load-bearing additions: without them a failing run has no marker the
    // fail pattern can see, and a skipped test is indistinguishable from noise.
    ("\u{2713}", "+"), // CHECK MARK
    ("\u{2714}", "+"), // HEAVY CHECK MARK
    ("\u{2705}", "+"), // HEAVY WHITE CHECK MARK
    ("\u{00D7}", "x"), // MULTIPLICATION SIGN - Vitest 5 failure marker
    ("\u{2717}", "x"), // BALLOT X
    ("\u{2715}", "x"), // MULTIPLICATION X
    ("\u{2716}", "x"), // HEAVY MULTIPLICATION X
    ("\u{274C}", "x"), // CROSS MARK
    ("\u{26D4}", "x"), // BLACK CROSS
    ("\u{2193}", "-"), // DOWNWARDS ARROW - Vitest 5 skipped marker

    // Separators. Vitest 5 draws its rules with U+250F, not the U+2500 that
    // older versions used, so a map covering only the light rule misses it.
    ("\u{2500}", "-"), // BOX DRAWINGS LIGHT HORIZONTAL
    ("\u{2501}", "-"), // BOX DRAWINGS HEAVY HORIZONTAL
    ("\u{250F}", "-"), // BOX DRAWINGS LIGHT DOWN AND RIGHT
    ("\u{23AF}", "-"), // HORIZONTAL LINE EXTENSION
    ("\u{2393}", "-"), // TOP TORTOISE SHELL LINE
    ("\u{2026}", "..."), // HORIZONTAL ELLIPSIS - Vitest 5 code-frame elision
    ("\u{23F1}", ""),  // STOPWATCH
    ("\u{23F2}", ""),  // FAST FORWARD
];

/// Replace box-drawing, arrow, geometric, dingbat and symbol characters with
/// ASCII.
///
/// A named map is a maintenance liability: it only covers glyphs somebody
/// thought to list, and a new Vitest release ships new ones silently. These
/// ranges are decorative-only, so no information is lost by flattening them.
/// Whatever is left after this is text, and text is what the caller wants.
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

    let mut result = without_ansi;
    for (homoglyph, replacement) in HOMOGLYPH_MAP.iter() {
        result = result.replace(homoglyph, replacement);
    }

    strip_remaining_symbols(&result)
}

// ============================================================================
// Patterns
// ============================================================================

/// Vitest 5 prints `RUN  v5.0.1 <root>`; older versions printed the version
/// alone. Accept either, and accept the summary words that every version has.
static VITEST_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(v\d+\.\d+\.\d+|vitest|Test Files|\bTests\s+\d|Start at|Duration)").expect("vitest pattern")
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

fn looks_like_vitest(output: &str) -> bool {
    let cleaned = strip_homoglyphs(output);
    VITEST_PATTERN.is_match(&cleaned)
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
        return None;
    }

    let lines: Vec<&str> = cleaned.lines().collect();

    // Short output: the summary is most of it, so hand back the clean text
    // rather than a restructured one. The banner and the wall-clock start time
    // are still dropped -- they are structural, and the banner carries a
    // version string that reads like content.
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

    // Count passes only when there is no summary to read them from.
    //
    // Two reasons. The summary is authoritative and already carries the
    // breakdown. And a marker count over raw lines is wrong anyway: a
    // `+ Received` header and every `+   "field": value` line in an assertion
    // diff look exactly like a passing test line once `+` replaces the check
    // mark, so a run with one real pass reported six.
    if summary.is_empty() {
        let passing = lines
            .iter()
            .filter(|l| VITEST_PASS_LINE.is_match(l))
            .count();
        if passing > 0 {
            if failures.is_empty() {
                result.push_str(&format!("{passing} tests passed"));
            } else {
                result.push_str(&format!("\n{passing} other tests passed"));
            }
        }
    }

    let final_trimmed = result.trim();
    if final_trimmed.is_empty() {
        return None;
    }

    Some(final_trimmed.to_string())
}
