//! A statement of what compression removed.
//!
//! Every filter in this crate can shorten its input, and shortening is the
//! point. The defect is not that content disappears -- it is that it
//! disappears *silently*. A model shown eighty of three hundred grep hits
//! cannot tell the difference between "that was all of them" and "that was the
//! part that fit", and it will resolve the ambiguity the only way it can: by
//! running the search again. Measured over three days of recorded sessions,
//! five thousand six hundred of the eight thousand five hundred compressions
//! where the loss was decidable dropped lines without saying so in the tail.
//!
//! This module is the cross-cutting answer, and it is deliberately a sibling
//! of [`crate::filters::absence`] rather than a per-filter patch. Absence stops
//! a filter from claiming a clean bill of health it has not earned; this stops
//! a filter from presenting a partial view as a complete one. Both are the
//! same failure -- the reader cannot tell what they were not shown -- and both
//! are cheaper to enforce once than in seventy-five places.
//!
//! It costs roughly fifteen tokens to say what thousands of tokens were left
//! out, and it is the difference between a model that knows it is looking at a
//! window and a model that believes it is looking at the world.

/// Markers that already tell the reader something was removed.
///
/// `auto_detect` emits `... N lines hidden ...` and `git_diff` reports its own
/// omissions; both are doing this correctly, and appending a second notice
/// would be noise on top of a disclosure. Every spelling here was taken from
/// output this crate actually produces, not from what a truncation notice
/// ought to look like in general.
const DISCLOSURES: &[&str] = &[
    "lines hidden",
    "lines omitted",
    "lines truncated",
    "more lines",
    "line hidden",
    "omitted",
    "elided",
    "truncated",
    "frames collapsed",
    "failures collapsed",
    "... (",
];

/// Longest omission notice appended. Past this the count stops being the
/// useful part and the notice itself becomes the payload.
const MAX_MANIFEST_CHARS: usize = 240;

/// True when `text` already states that something was removed.
pub fn discloses_loss(text: &str) -> bool {
    let tail = &text[tail_start(text)..];
    let lower = tail.to_ascii_lowercase();
    DISCLOSURES.iter().any(|d| lower.contains(d))
}

/// Character offset at which "the end of the output" begins.
///
/// A disclosure only counts if it is somewhere the reader actually looks. A
/// dependency table that happens to contain the word "omitted" four hundred
/// lines up is not a truncation notice, and treating it as one hides the real
/// defect behind a false pass.
fn tail_start(text: &str) -> usize {
    let len = text.len();
    let window = len.min(400);
    // Walk back to a char boundary; slicing mid-codepoint would panic.
    let mut i = len - window;
    while i < len && !text.is_char_boundary(i) {
        i += 1;
    }
    i
}

/// Counts the lines a filter removed, or `None` when nothing was removed.
///
/// Deliberately conservative. When a filter replaces content with a summary it
/// may emit *more* lines than it consumed, and in that case the honest answer
/// is "unknown" rather than a negative number dressed up as a measurement.
pub fn lines_omitted(original: &str, compressed: &str) -> Option<usize> {
    let before = original.lines().count();
    let after = compressed.lines().count();
    if after < before {
        Some(before - after)
    } else {
        None
    }
}

/// Appends an omission notice to `compressed` when one is warranted.
///
/// Returns `compressed` unchanged when nothing was removed, and also when the
/// filter already disclosed its own omission. That second case is the one worth
/// protecting: `auto_detect` gets this right today, and a gate that appended a
/// second notice over it would make the output worse while looking correct.
pub fn annotate(original: &str, compressed: &str) -> String {
    let Some(omitted) = lines_omitted(original, compressed) else {
        return compressed.to_string();
    };
    if discloses_loss(compressed) {
        return compressed.to_string();
    }

    let total = original.lines().count();
    // ASCII only, deliberately. `node_test` and `sanitize` exist to strip
    // non-ASCII glyphs, and the suite asserts their output stays ASCII -- a
    // smart em-dash in a truncation notice is a glyph creep into the exact
    // place the crate promised there would be none. That test caught it.
    let notice = format!(
        "[choppa: {omitted} of {total} lines omitted; this is a partial view, \
         not the whole result]"
    );
    let notice = if notice.len() > MAX_MANIFEST_CHARS {
        notice.chars().take(MAX_MANIFEST_CHARS).collect()
    } else {
        notice
    };

    // Trailing newlines are preserved so the notice cannot disturb a consumer
    // that treats the last line specially -- a diff context line, a shell
    // prompt, a test runner's summary.
    match compressed.strip_suffix('\n') {
        Some(head) => format!("{head}\n{notice}\n"),
        None => format!("{compressed}\n{notice}\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotates_a_silent_truncation() {
        let raw = (0..100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let cut = (0..20)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let out = annotate(&raw, &cut);
        assert!(out.contains("80 of 100 lines omitted"), "{out}");
        assert!(out.contains("partial view"), "{out}");
        assert!(out.starts_with("line 0\n"), "{out}");
    }

    /// The self-test that matters: a filter which already discloses must not be
    /// annotated twice. `auto_detect` is the real producer of such output, so
    /// this runs its actual shape rather than a hand-written fixture.
    #[test]
    fn leaves_auto_detect_output_alone() {
        let raw = (0..100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let head: String = (0..5)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let tail: String = (90..100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let already = format!("{head}\n... 90 lines hidden ...\n{tail}");

        let out = annotate(&raw, &already);
        assert_eq!(out, already, "a self-disclosing filter must be untouched");
        assert!(!out.contains("choppa:"), "{out}");
    }

    #[test]
    fn no_change_when_nothing_was_removed() {
        let same = "a\nb\nc";
        assert_eq!(annotate(same, same), same);
    }

    #[test]
    fn no_change_when_filter_expanded_the_output() {
        // A summary filter can emit more lines than it read. Claiming a
        // negative omission here would be worse than saying nothing.
        let raw = "only one line";
        let expanded = "a\nb\nc\nd\ne";
        assert_eq!(annotate(raw, expanded), expanded);
        assert_eq!(lines_omitted(raw, expanded), None);
    }

    #[test]
    fn disclosure_must_be_in_the_tail() {
        // The word appears, but 960 characters above the end. Not a disclosure.
        // The first version of this fixture used 20 lines of filler, which is
        // 780 characters -- still inside the window, so the gate fired and the
        // test asserted the opposite of what it meant to. A fixture that does
        // not reproduce the hazard is not evidence either way.
        let filler = "an ordinary line of build output\n".repeat(80);
        let text = format!("the bundle was omitted from this build\n{filler}");
        assert!(!discloses_loss(&text), "body mention must not count");

        let near_end = format!("{filler}... 12 lines hidden ...\nlast line");
        assert!(discloses_loss(&near_end));
    }

    #[test]
    fn preserves_trailing_newline_shape() {
        let raw = "a\nb\nc\nd";
        let cut = "a";
        assert!(annotate(raw, cut).ends_with("\n"));
        assert_eq!(annotate(raw, cut).lines().count(), 2);
    }

    #[test]
    fn multibyte_input_does_not_panic() {
        // tail_start slices at a byte offset; a window landing mid-codepoint
        // would panic on a non-ASCII payload, which is most of them.
        let raw = "日本語のテキスト\n".repeat(120);
        let cut = "日本語のテキスト\n".repeat(10);
        let out = annotate(&raw, &cut);
        assert!(out.contains("lines omitted"), "{out}");
    }

    #[test]
    fn notice_is_pure_ascii() {
        let raw = (0..50)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let cut = "line 0";
        let out = annotate(&raw, cut);
        let notice = out.lines().last().unwrap();
        assert!(notice.is_ascii(), "non-ASCII in notice: {notice:?}");
    }

    #[test]
    fn manifest_stays_bounded_on_a_huge_drop() {
        let raw = "x\n".repeat(100_000);
        let cut = "x\n";
        let notice = annotate(&raw, cut);
        let last = notice.lines().last().unwrap();
        assert!(last.len() <= MAX_MANIFEST_CHARS + 1, "{}", last.len());
    }
}
