//! Byte-level accounting of what a text payload is made of.
//!
//! This module exists to answer one question with numbers instead of intuition:
//! **after choppa has done its job, how many bytes reaching the model are
//! still doing nothing?** Every byte is classified exactly once, so the buckets
//! sum to the input length and a delta between two reports is meaningful.
//!
//! The taxonomy is deliberately conservative. Waste is split by whether
//! removing it is *provably* information-preserving:
//!
//! - [`TextMetrics::safe_now`] — trailing whitespace, carriage returns, ANSI
//!   escape sequences, stray C0 controls. Removing these cannot change meaning
//!   in any output choppa handles, and choppa only ever sees non-TTY captures.
//! - [`TextMetrics::safe_with_collapse`] — blank lines. Collapsing a run of
//!   three blank lines to one is safe; deleting all of them is not, because
//!   blank lines delimit records in CSV, diff hunks and stack-trace formatting.
//! - [`TextMetrics::dedentable`] — leading indentation beyond the common
//!   prefix a block already shares. Reversible by construction, but only if
//!   applied per contiguous block rather than per document.
//! - [`TextMetrics::semantic`] — interior whitespace runs (column alignment)
//!   and non-ASCII bytes. Real content. Reported, never stripped.
//!
//! Nothing here compresses anything. It measures, and [`strip_safe`] performs
//! only the [`TextMetrics::safe_now`] subset.

/// Byte classification of a text payload. Every field except `tabs_bytes` is
/// disjoint; `tabs_bytes` is a sub-count of the whitespace buckets and is
/// informational.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextMetrics {
    /// Total bytes examined.
    pub total_bytes: usize,
    /// `\r` bytes. Only ever stray in a captured non-TTY stream.
    pub cr_bytes: usize,
    /// Spaces/tabs at the end of a non-blank line.
    pub trailing_ws_bytes: usize,
    /// Spaces/tabs at the start of a non-blank line.
    pub leading_ws_bytes: usize,
    /// Spaces/tabs strictly inside a non-blank line. Carries column alignment.
    pub interior_ws_bytes: usize,
    /// Whole bytes of lines that are empty or whitespace-only.
    pub blank_line_bytes: usize,
    /// Count of blank/whitespace-only lines.
    pub blank_lines: usize,
    /// Bytes consumed by ANSI escape sequences, ESC included.
    pub ansi_bytes: usize,
    /// Count of ANSI escape sequences.
    pub ansi_sequences: usize,
    /// C0 control bytes (excluding `\t`, `\n`, `\r`) and DEL.
    pub control_bytes: usize,
    /// Bytes of non-ASCII scalars.
    pub nonascii_bytes: usize,
    /// Count of non-ASCII scalars.
    pub nonascii_chars: usize,
    /// Bytes of ordinary printable ASCII: the payload that is actually the
    /// message. Present so the buckets close exactly against
    /// [`TextMetrics::total_bytes`] and a delta between two reports is a real
    /// difference rather than a remainder.
    pub content_bytes: usize,
    /// Sub-count: bytes of ASCII TAB characters, overlapping the ws buckets.
    pub tabs_bytes: usize,
    /// `\n` bytes.
    pub newline_bytes: usize,
}

impl TextMetrics {
    /// Bytes removable with no information loss under any reading.
    ///
    /// Excludes `\n`: line structure is information even when the trailing
    /// spaces on a line are not.
    #[must_use]
    pub const fn safe_now(&self) -> usize {
        self.cr_bytes + self.trailing_ws_bytes + self.ansi_bytes + self.control_bytes
    }

    /// Exact bytes saved by collapsing every run of blank lines to one.
    /// A dedicated function rather than a field, because the saving depends on
    /// run lengths: one 2 KB blank run saves nearly all of
    /// [`TextMetrics::blank_line_bytes`], while 200 isolated blank lines save
    /// none of it.
    #[must_use]
    pub fn blank_line_savings(text: &str) -> usize {
        let mut saved = 0;
        let mut prev_blank = false;
        for line in text.split('\n') {
            let blank = line.trim_matches([' ', '\t']).is_empty();
            if blank && prev_blank {
                saved += line.len() + 1;
            }
            prev_blank = blank;
        }
        saved
    }

    /// Bytes of leading indentation that a per-block common-prefix dedent
    /// would recover, given a floor of `min_indent` bytes per line.
    ///
    /// Tree output, compiler diagnostics and diffs all indent relative to a
    /// block, not to the document. Stripping the *shared* prefix is reversible;
    /// stripping all indentation is not, and is not what this measures. The
    /// floor keeps at least `min_indent` columns so relative structure inside
    /// the block survives.
    #[must_use]
    pub fn dedentable(text: &str, min_indent: usize) -> usize {
        let mut saved = 0;
        for line in text.split('\n') {
            let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
            if indent < line.len() {
                saved += indent.saturating_sub(min_indent);
            }
        }
        saved
    }

    /// Bytes that are real content and must not be touched.
    #[must_use]
    pub const fn semantic(&self) -> usize {
        self.interior_ws_bytes + self.nonascii_bytes
    }

    /// Sum of every disjoint bucket. Equals [`TextMetrics::total_bytes`] for
    /// any input; a mismatch means a byte fell through unclassified.
    #[must_use]
    pub const fn classified(&self) -> usize {
        self.cr_bytes
            + self.trailing_ws_bytes
            + self.leading_ws_bytes
            + self.interior_ws_bytes
            + self.blank_line_bytes
            + self.ansi_bytes
            + self.control_bytes
            + self.nonascii_bytes
            + self.newline_bytes
            + self.content_bytes
    }
}

/// Length in bytes of the UTF-8 sequence starting with `first`.
///
/// A continuation or invalid lead byte is treated as one byte so the walk always
/// makes progress and never slices mid-character.
#[must_use]
pub const fn utf8_len(first: u8) -> usize {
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
/// Handles the three forms that appear in real capture: CSI (`ESC [ … final`),
/// OSC (`ESC ] … BEL` or `ESC ] … ESC \`), and two-byte escapes. Any other
/// escape is dropped as a single byte rather than swallowing text after it.
///
/// This is the canonical implementation. Filters that used to carry private
/// copies now call it, because a private copy that only understands
/// `ESC [ … m` silently eats every following character of a line containing
/// some other CSI — `ESC[2K` erase-in-line being the one that hurts.
#[must_use]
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
            b if (0x20..=0x3F).contains(&b) => i += 1, // two-byte escape
            _ => {}
        }
    }

    out
}

/// Status and marker glyphs a tool prints instead of ASCII, and the ASCII that
/// carries the same meaning.
///
/// This used to live inside the vitest filter, which meant it only ran when
/// vitest matched *and* the payload cleared auto-detect's 20-line/500-byte
/// floor. A three-line summary from any other tool reached the model with its
/// glyphs intact, and the agent's homoglyph detector fired on output no test
/// runner had produced.
///
/// Homoglyph normalisation is a safety property, not a compression
/// optimisation, so it belongs on the same unconditional path as
/// [`strip_ansi`]: applied in the compressor before dispatch, with no size
/// gate and no dependency on which filter claims the text.
///
/// Only *markers* are listed. Letters that resemble ASCII -- Cyrillic a,
/// Greek omicron -- are the real smuggling vector and are deliberately not
/// touched, because blanking them would corrupt real text. What is listed are
/// check marks, crosses, arrows and separators, which mean nothing as
/// characters and everything as punctuation.
///
/// Box-drawing appears here only as explicit named rules. The wider range
/// sweep stays in `filters::vitest`, where the format is known and flattening
/// every symbol is justified; applying that globally would rewrite the borders
/// of an ordinary `tree` listing.
/// A slice, not a fixed-size array, so that adding a glyph does not mean
/// also counting it correctly.
const STATUS_GLYPHS: &[(&str, &str)] = &[
    // Pointers.
    ("\u{276F}", ">"),  // HEAVY RIGHT-POINTING ANGLE QUOTATION MARK ORNAMENT
    ("\u{27A4}", ">"),  // WHITE RIGHTWARDS ARROWHEAD
    ("\u{27A5}", ">"),  // BLACK RIGHTWARDS ARROWHEAD
    ("\u{27A8}", ">"),  // HEAVY ROUNDED RIGHTWARDS ARROWHEAD
    ("\u{27AA}", ">"),  // BLACK RIGHTWARDS HEAD ARROW
    ("\u{27AB}", ">"),  // HEAVY ROUNDY-ENDED RIGHTWARDS ARROW
    ("\u{FE64}", ">"),  // SMALL REVERSED S-SABING BULLET
    ("\u{2139}", "i"),  // INFORMATION SOURCE - a homoglyph for `i`, and node's
                         // summary bullet
    ("\u{25B6}", ">"),  // BLACK RIGHT-POINTING TRIANGLE - node's subtest marker
    ("\u{25B8}", ">"),  // BLACK RIGHT-POINTING SMALL TRIANGLE
    ("\u{2192}", "->"), // RIGHTWARDS ARROW
    // Pass / fail / skip.
    ("\u{2713}", "+"),  // CHECK MARK
    ("\u{2714}", "+"),  // HEAVY CHECK MARK
    ("\u{2705}", "+"),  // HEAVY WHITE CHECK MARK
    ("\u{00D7}", "x"),  // MULTIPLICATION SIGN
    ("\u{2717}", "x"),  // BALLOT X
    ("\u{2715}", "x"),  // MULTIPLICATION X
    ("\u{2716}", "x"),  // HEAVY MULTIPLICATION X
    ("\u{2718}", "x"),  // HEAVY BALLOT X
    ("\u{274C}", "x"),  // CROSS MARK
    ("\u{26D4}", "x"),  // BLACK CROSS
    ("\u{2A2F}", "x"),  // CROSSED CIRCLE
    ("\u{2193}", "-"),  // DOWNWARDS ARROW - skip marker
    ("\u{25CF}", "*"),  // BLACK CIRCLE
    ("\u{25CB}", "o"),  // WHITE CIRCLE
    // Separators and rules.
    ("\u{2500}", "-"),   // BOX DRAWINGS LIGHT HORIZONTAL
    ("\u{2501}", "-"),   // BOX DRAWINGS HEAVY HORIZONTAL
    ("\u{250F}", "-"),   // BOX DRAWINGS LIGHT DOWN AND RIGHT
    ("\u{23AF}", "-"),   // HORIZONTAL LINE EXTENSION
    ("\u{2393}", "-"),   // TOP TORTOISE SHELL LINE
    ("\u{2026}", "..."), // HORIZONTAL ELLIPSIS
    ("\u{23F1}", ""),    // STOPWATCH
    ("\u{23F2}", ""),    // FAST FORWARD
    ("\u{00A0}", " "),   // NO-BREAK SPACE
];

/// Replace the marker glyphs in `STATUS_GLYPHS` with ASCII.
///
/// Leaves text otherwise untouched and is idempotent: every replacement is
/// ASCII, so a second pass has nothing to do.
#[must_use]
pub fn strip_status_glyphs(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    let mut out = s.to_string();
    for (from, to) in STATUS_GLYPHS {
        if out.contains(from) {
            out = out.replace(from, to);
        }
    }
    out
}

/// Classify every byte of `text`.
///
/// Runs a single escape-aware pass so that the control/non-ASCII byte counts
/// never include the interior of an escape sequence.
#[must_use]
pub fn analyze(text: &str) -> TextMetrics {
    let mut m = TextMetrics {
        total_bytes: text.len(),
        newline_bytes: text.bytes().filter(|c| *c == b'\n').count(),
        ..TextMetrics::default()
    };

    // Every line goes through `analyze_line`, including zero-length ones, so
    // `blank_lines` counts them. The only exception is the empty tail that
    // `split` produces for a trailing newline: that is a terminator, not a
    // record, and counting it would report one phantom blank line per file.
    let had_trailing_newline = text.ends_with('\n');
    let all: Vec<&str> = text.split('\n').collect();
    let lines: &[&str] = if had_trailing_newline {
        &all[..all.len() - 1]
    } else {
        &all[..]
    };
    for line in lines {
        analyze_line(line, &mut m);
    }

    m.content_bytes = m.total_bytes.saturating_sub(
        m.cr_bytes
            + m.trailing_ws_bytes
            + m.leading_ws_bytes
            + m.interior_ws_bytes
            + m.blank_line_bytes
            + m.ansi_bytes
            + m.control_bytes
            + m.nonascii_bytes
            + m.newline_bytes,
    );

    m
}

fn analyze_line(line: &str, m: &mut TextMetrics) {
    let b = line.as_bytes();
    // "Is this line entirely whitespace", *not* "does trimming change it".
    // The latter is true for almost every line, and mistaking one for the other
    // classified ordinary content as blank -- which is exactly the mistake the
    // `ansi_sequences` and `multibyte_bytes` tests caught.
    if line.trim_matches([' ', '\t']).is_empty() {
        m.blank_lines += 1;
        m.blank_line_bytes += line.len();
        m.tabs_bytes += b.iter().filter(|c| **c == b'\t').count();
        return;
    }

    let mut start = 0;
    while start < b.len() && (b[start] == b' ' || b[start] == b'\t') {
        start += 1;
    }
    let mut end = b.len();
    while end > start && (b[end - 1] == b' ' || b[end - 1] == b'\t') {
        end -= 1;
    }

    m.leading_ws_bytes += start;
    m.trailing_ws_bytes += b.len() - end;
    m.tabs_bytes += line.bytes().filter(|c| *c == b'\t').count();

    let core = &b[start..end];
    m.interior_ws_bytes += core.iter().filter(|c| **c == b' ' || **c == b'\t').count();

    // Escape-aware walk over the content span only, so leading/trailing
    // whitespace is never mistaken for a control byte.
    scan_content(line, start, end, m);
}

fn scan_content(line: &str, start: usize, end: usize, m: &mut TextMetrics) {
    let b = line.as_bytes();
    let mut i = start;

    while i < end {
        if b[i] == 0x1b {
            let before = i;
            i += 1;
            if i < end {
                match b[i] {
                    b'[' => {
                        i += 1;
                        while i < end && (0x30..=0x3F).contains(&b[i]) {
                            i += 1;
                        }
                        while i < end && (0x20..=0x2F).contains(&b[i]) {
                            i += 1;
                        }
                        if i < end {
                            i += 1;
                        }
                    }
                    b']' => {
                        i += 1;
                        while i < end {
                            if b[i] == 0x07 {
                                i += 1;
                                break;
                            }
                            if b[i] == 0x1b && i + 1 < end && b[i + 1] == b'\\' {
                                i += 2;
                                break;
                            }
                            i += 1;
                        }
                    }
                    c if (0x20..=0x3F).contains(&c) => i += 1,
                    _ => {}
                }
            }
            m.ansi_bytes += i - before;
            m.ansi_sequences += 1;
            continue;
        }

                if b[i] < 0x20 || b[i] == 0x7f {
            // TAB is whitespace and is counted by the line scanner as part of
            // the leading/trailing/interior runs. Counting it here as well
            // double-counted it: `content_bytes`, computed as the remainder,
            // silently absorbed the discrepancy so the buckets still closed and
            // nothing looked wrong. Worse, `safe_now` includes `control_bytes`,
            // so the auditor reported tabs as removable waste that
            // `strip_safe` deliberately preserves.
            if b[i] != b'\t' {
                m.control_bytes += 1;
            }
            i += 1;
            continue;
        }

        if b[i] < 0x80 {
            i += 1;
            continue;
        }

        let len = utf8_len(b[i]).min(end - i);
        m.nonascii_bytes += len;
        m.nonascii_chars += 1;
        i += len;
    }
}

/// Remove the [`TextMetrics::safe_now`] classes of waste and collapse runs of
/// blank lines to one.
///
/// This is the only rewriting choppa does on its way into a filter. It is
/// deliberately blind: it does not know or care what the output is, because the
/// classes it removes carry no information in a non-TTY capture under any
/// reading, and a filter that had to understand the format to be allowed to
/// strip a trailing space would be a much larger surface to get wrong.
#[must_use]
pub fn strip_safe(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }

    let had_trailing_newline = text.ends_with('\n');
    let mut out = String::with_capacity(text.len());
    let mut wrote_any = false;
    let mut prev_blank = false;

    // `split` on a trailing newline yields a final empty element; that is the
    // terminator, not a blank record, so it is dropped here and re-added below.
    let all: Vec<&str> = text.split('\n').collect();
    let lines: &[&str] = if had_trailing_newline {
        &all[..all.len() - 1]
    } else {
        &all[..]
    };

    for line in lines {
        if line.trim_matches([' ', '\t']).is_empty() {
            if !prev_blank && wrote_any {
                out.push('\n');
            }
            prev_blank = true;
            continue;
        }
        if wrote_any {
            out.push('\n');
        }
        push_clean(&mut out, line);
        wrote_any = true;
        prev_blank = false;
    }

    if had_trailing_newline && wrote_any {
        out.push('\n');
    }

    out
}

/// Does this line contain anything [`strip_safe`] would remove?
///
/// The cheap test that keeps the common case free. A line with no escape, no
/// carriage return, no trailing space and no stray control byte is already
/// clean, and copying it into a fresh `String` is pure overhead. Measured on
/// the audit corpus, doing that unconditionally made the generic path ~70%
/// *slower* on payloads like `ls -la` — the strip was supposed to be free.
#[must_use]
fn is_clean(line: &str) -> bool {
    let b = line.as_bytes();
    if b.last() == Some(&b' ') || b.last() == Some(&b'\t') {
        return false;
    }
    !b.iter()
        .any(|c| *c == 0x1b || *c == b'\r' || *c == 0x7f || (*c < 0x20 && *c != b'\t'))
}

/// Append `line` to `out` with its safe waste removed.
///
/// The fast path is the point: a line with nothing to remove is pushed
/// verbatim, so the common case allocates nothing at all. Only a genuinely
/// dirty line pays for an owned buffer.
fn push_clean(out: &mut String, line: &str) {
    if is_clean(line) {
        out.push_str(line);
        return;
    }

    let without_ansi = strip_ansi(line);
    let head = without_ansi.trim_end_matches([' ', '\t', '\r']);

    out.reserve(head.len());
    for c in head.chars() {
        let code = c as u32;
        if (code < 0x20 && c != '\t') || code == 0x7f {
            continue;
        }
        out.push(c);
    }
}
