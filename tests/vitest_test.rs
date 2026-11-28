//! Vitest filter tests.
//!
//! The load-bearing property across all of these is that compressed output is
//! pure ASCII. A test runner is the single highest-volume source of decorative
//! Unicode in a shell session, and every glyph that survives compression
//! reaches the agent as a tool result, where the homoglyph detector sees it and
//! charges the agent for a warning it did nothing to cause. So these assert
//! ASCII-ness directly rather than eyeballing the rendering.

use choppa::filters::vitest::{compress, strip_ansi, strip_homoglyphs};
use choppa::{Compressor, Config};

/// True when `s` contains any byte outside printable ASCII, tab, or newline.
fn has_non_ascii(s: &str) -> bool {
    s.bytes()
        .any(|b| !(0x09..=0x0A).contains(&b) && !(0x20..=0x7E).contains(&b))
}

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read fixture {name}: {e}"))
}

// ---------------------------------------------------------------------------
// ASCII guarantee
// ---------------------------------------------------------------------------

#[test]
fn vitest5_failure_output_compresses_to_pure_ascii() {
    let raw = fixture("vitest5-fail.txt");
    let out = compress(&raw, false).expect("fixture must compress");

    assert!(
        !has_non_ascii(&out),
        "non-ASCII survived compression: {:?}",
        out.chars().filter(|c| !c.is_ascii()).collect::<Vec<_>>()
    );
}

#[test]
fn vitest5_passing_output_compresses_to_pure_ascii() {
    let raw = fixture("vitest5-pass.txt");
    let out = compress(&raw, false).expect("fixture must compress");

    assert!(!has_non_ascii(&out), "non-ASCII survived: {out:?}");
}

#[test]
fn legacy_vitest_output_compresses_to_pure_ascii() {
    let raw = fixture("vitest_old_format.txt");
    let out = compress(&raw, false).expect("fixture must compress");

    assert!(!has_non_ascii(&out), "non-ASCII survived: {out:?}");
}

/// The whole point of the change: these are the codepoints Vitest 5 emits that
/// the previous map did not name. U+00D7 is the failure marker, so a missing
/// entry means a failing run is invisible to the filter's own fail pattern.
#[test]
fn vitest5_marker_codepoints_are_mapped() {
    // U+00D7 MULTIPLICATION SIGN - the Vitest 5 failure marker.
    assert_eq!(strip_homoglyphs("\u{d7} failing test"), "x failing test");
    // U+2193 DOWNWARDS ARROW - the Vitest 5 skipped marker.
    assert_eq!(strip_homoglyphs("\u{2193} skipped test"), "- skipped test");
    // U+276F - the file and location pointer.
    assert_eq!(
        strip_homoglyphs("\u{276f} test/a.test.ts"),
        "> test/a.test.ts"
    );
    // U+2713 - the pass marker.
    assert_eq!(strip_homoglyphs("\u{2713} passing"), "+ passing");
    // U+250F - the rule Vitest 5 draws its separators with.
    assert_eq!(strip_homoglyphs("a\u{250f}b"), "a-b");
    // U+2026 - the code-frame elision.
    assert_eq!(strip_homoglyphs("retries \u{2026}"), "retries ...");
}

/// A named map only covers glyphs somebody listed. The range sweep is what stops
/// the next Vitest release from silently reintroducing the problem, so assert it
/// catches codepoints nobody named.
#[test]
fn unnamed_decorative_codepoints_are_still_flattened() {
    // U+2502 box drawings light vertical, U+25CF black circle, U+21B5 downwards
    // arrow with tip leftwards -- none of these are in the named map.
    for c in ['\u{2502}', '\u{25cf}', '\u{21b5}', '\u{2b1b}'] {
        let mapped = strip_homoglyphs(&format!("a{c}b"));
        assert!(
            mapped.is_ascii(),
            "U+{:04X} survived as {mapped:?}",
            c as u32
        );
    }
}

/// Non-ASCII that is real text must be left alone. The sweep is scoped to
/// decorative ranges precisely so it does not mangle content.
#[test]
fn text_outside_decorative_ranges_is_preserved() {
    assert_eq!(
        strip_homoglyphs("caf\u{e9} na\u{ef}ve"),
        "caf\u{e9} na\u{ef}ve"
    );
    assert_eq!(strip_homoglyphs("\u{4f60}\u{597d}"), "\u{4f60}\u{597d}");
}

// ---------------------------------------------------------------------------
// ANSI
// ---------------------------------------------------------------------------

/// Vitest 5 colourises the summary block, so an unstripped `^`-anchored pattern
/// cannot match it and the filter silently degrades to a pass-through.
#[test]
fn ansi_sgr_sequences_are_stripped() {
    let s = "\u{1b}[2m Tests \u{1b}[22m \u{1b}[1m\u{1b}[32m5 passed\u{1b}[39m\u{1b}[22m";
    assert_eq!(strip_ansi(s), " Tests  5 passed");
}

/// Private-mode, erase-in-line and cursor-position sequences -- the ones a live
/// progress renderer emits. `\u{3f}` (the `?` of `ESC[?25l`) is a parameter
/// byte, so it has to be inside the parameter run or the final byte is read
/// from the middle of the sequence.
#[test]
fn ansi_cursor_and_colour_sequences_are_stripped() {
    let s = "\u{1b}[2K\u{1b}[1G\u{1b}[?25lhidden";
    let out = strip_ansi(s);
    assert_eq!(out, "hidden");
}

#[test]
fn ansi_osc_title_sequence_is_stripped() {
    // OSC terminated by BEL.
    let s = "\u{1b}]0;title\u{7}body";
    assert_eq!(strip_ansi(s), "body");
    // OSC terminated by ST (ESC backslash).
    let s = "\u{1b}]8;;http://x\u{1b}\\body";
    assert_eq!(strip_ansi(s), "body");
}

#[test]
fn ansi_stripping_preserves_multibyte_text() {
    let s = "caf\u{e9} \u{1b}[31mr\u{e9}d\u{1b}[0m \u{1f600}";
    assert_eq!(strip_ansi(s), "caf\u{e9} r\u{e9}d \u{1f600}");
}

/// A lone trailing ESC must not panic or loop.
#[test]
fn dangling_escape_is_dropped() {
    assert_eq!(strip_ansi("text\u{1b}"), "text");
    assert_eq!(strip_ansi("\u{1b}"), "");
}

// ---------------------------------------------------------------------------
// Structure
// ---------------------------------------------------------------------------

#[test]
fn vitest5_summary_is_recovered() {
    let out = compress(&fixture("vitest5-fail.txt"), false).unwrap();
    assert!(out.contains("Test Files: 1 failed (1)"), "{out}");
    assert!(
        out.contains("Tests: 2 failed | 1 passed | 1 skipped (4)"),
        "{out}"
    );
    assert!(out.contains("Duration: 196ms"), "{out}");
}

/// Vitest 5 dropped the colon after the summary label; the pattern has to accept
/// both spellings or the whole summary block is lost.
#[test]
fn summary_labels_match_with_and_without_a_colon() {
    let with = "Test Files:  1 passed (1)\nTests:  1 passed (1)\nDuration:  1s\n";
    let without = "Test Files  1 passed (1)\nTests  1 passed (1)\nDuration  1s\n";
    for s in [with, without] {
        let out = compress(s, false).unwrap();
        assert!(out.contains("Test Files: 1 passed (1)"), "{out}");
    }
}

/// Every failing test is reported, not just the first. A filter that keeps one
/// failure and drops the rest is worse than no filter, because the agent sees a
/// clean summary and assumes the rest passed.
#[test]
fn all_failing_tests_are_reported() {
    let out = compress(&fixture("vitest5-fail.txt"), false).unwrap();
    let blocks = out
        .matches("FAIL test/suite/zz-choppa-fixture.test.ts")
        .count();
    assert_eq!(blocks, 2, "expected both failure blocks in:\n{out}");
    assert!(out.contains("fails with a string comparison"), "{out}");
}

/// The regression that made the pass count useless: after `+` replaces the
/// check mark, every `+` line in an assertion diff is indistinguishable from a
/// passing test line, and a run with one real pass reported six.
#[test]
fn diff_plus_lines_are_not_counted_as_passes() {
    let out = compress(&fixture("vitest5-fail.txt"), false).unwrap();
    assert!(
        !out.contains("other tests passed"),
        "pass count derived from marker lines instead of the summary:\n{out}"
    );
    assert!(
        out.contains("+ Received"),
        "the diff itself must survive:\n{out}"
    );
}

/// The same regression on a payload with no summary to read from.
///
/// The test above cannot see the defect, and that is the point: `vitest5-fail.txt`
/// is a complete run, so `summary` is non-empty and the marker-count fallback is
/// never reached. The hazard needs a payload the model cut itself --
/// `pnpm exec vitest ... 2>&1 | head -25` is one of the commonest shapes in a
/// real session, and it removes the summary block that would have made the count
/// honest.
#[test]
fn truncated_output_invents_no_pass_count() {
    let raw = fixture("vitest-truncated-fail.txt");
    let out = compress(&raw, false).unwrap();

    // The fixture must actually be truncated, or this asserts nothing. A
    // complete run has no `Tests:` summary and the branch is unreachable.
    assert!(
        !raw.contains("Tests:"),
        "fixture lost its hazard -- it now carries a summary:\n{raw}"
    );

    // Two `+` diff lines (`+ Received`, `+   "b": 2`) plus one real check-mark
    // pass, which normalise to three indistinguishable `+` lines.
    assert!(
        !out.contains("tests passed"),
        "invented a pass count from diff markers:\n{out}"
    );

    // Declining to count is only acceptable if the actionable half survives. A
    // bare failure with no assertion body is not a better answer than a wrong
    // number; it is just a quieter wrong one.
    assert!(
        out.contains("keeps the assertion body"),
        "the failure must still be reported:\n{out}"
    );
    assert!(
        out.contains("AssertionError"),
        "the assertion body must survive:\n{out}"
    );
    assert!(
        out.contains("fail.test.ts:5:32"),
        "the location must survive:\n{out}"
    );
}

/// The same fixture through the public compressor, because a filter that is
/// never dispatched is indistinguishable from a missing one while its unit
/// tests stay green.
#[test]
fn truncated_output_invents_no_pass_count_through_the_dispatcher() {
    let raw = fixture("vitest-truncated-fail.txt");
    let compressor = Compressor::new(Config::default());
    let result = compressor
        .compress(
            "pnpm exec vitest run x.test.ts 2>&1 | head -25",
            &raw,
            false,
        )
        .expect("the vitest filter should claim this payload");

    assert!(
        result.filter_used == "vitest",
        "expected the vitest filter, got {:?}",
        result.filter_used
    );
    assert!(
        !result.compressed.contains("tests passed"),
        "invented a pass count through the dispatcher:\n{}",
        result.compressed
    );
}

#[test]
fn source_frames_are_dropped_but_the_location_is_kept() {
    let out = compress(&fixture("vitest5-fail.txt"), false).unwrap();
    assert!(
        out.contains("test/suite/zz-choppa-fixture.test.ts:9:52"),
        "{out}"
    );
    // A numbered frame line is `    9|         expect(...)`.
    assert!(!out.contains("9|"), "source frame leaked:\n{out}");
}

#[test]
fn structural_lines_are_dropped() {
    let out = compress(&fixture("vitest5-fail.txt"), false).unwrap();
    assert!(!out.contains("RUN  v"), "banner leaked:\n{out}");
    assert!(
        !out.contains("Failed Tests 2"),
        "section header leaked:\n{out}"
    );
    assert!(!out.contains("Start at"), "wall clock leaked:\n{out}");
    assert!(!out.contains("[1/2]"), "block rule leaked:\n{out}");
}

// ---------------------------------------------------------------------------
// Dispatch guards
// ---------------------------------------------------------------------------

#[test]
fn non_vitest_output_is_declined() {
    assert!(compress("total 0\ndrwxr-xr-x 2 root root 4096 Jan 1 .", false).is_none());
    assert!(compress("", false).is_none());
    assert!(compress("   \n  \n", false).is_none());
}

#[test]
fn vitest5_is_detected_without_the_word_vitest() {
    // The banner names the version, not the runner. Detection must key on the
    // structure too, or a stripped path makes the whole filter a no-op.
    let raw = fixture("vitest5-fail.txt").replace("vitest", "zz");
    assert!(compress(&raw, false).is_some());
}

// ---------------------------------------------------------------------------
// The work-pool call path
// ---------------------------------------------------------------------------

/// `work-pool` never calls `vitest::compress` directly. `executor.rs` does
///
///     self.compressor.compress(command, &sanitized.text, false)
///
/// with `Compressor::new(Config::default())`, and the filter is chosen by
/// `command_lower.contains("vitest")` rather than by sniffing the output. Both
/// are properties of the public API, so both are testable here -- and both are
/// ways for the filter to be silently bypassed while its own unit tests stay
/// green. The only work-pool step not covered here is `security::sanitize_text`,
/// which redacts secrets and adds no Unicode.
#[test]
fn compressor_routes_a_vitest_command_to_the_vitest_filter() {
    let compressor = Compressor::new(Config::default());
    let raw = fixture("vitest5-fail.txt");

    let result = compressor
        .compress("pnpm exec vitest run test/suite/foo.test.ts", &raw, false)
        .expect("vitest command must compress");

    assert_eq!(result.filter_used, "vitest");
    assert!(
        !has_non_ascii(&result.compressed),
        "{:?}",
        result.compressed
    );
    assert!(
        result.compressed.contains("Test Files:"),
        "{}",
        result.compressed
    );
}

/// The dispatch is on the command string. A vitest run reached by some other
/// spelling is not compressed, so the output keeps every glyph. Worth pinning
/// because it is the difference between "the filter is broken" and "the filter
/// was never called".
#[test]
fn a_command_without_vitest_in_it_does_not_reach_the_vitest_filter() {
    let compressor = Compressor::new(Config::default());
    let raw = fixture("vitest5-fail.txt");

    let result = compressor.compress("node ./run-tests.mjs", &raw, false);

    assert!(
        result.is_none_or(|r| r.filter_used != "vitest"),
        "the vitest filter must not fire on an unrelated command"
    );
}

/// `Config::default()` is `Conservative`. If that mode ever stops dispatching
/// the vitest filter, every test below would still pass while the agent got
/// raw glyphs again.
#[test]
fn default_config_enables_the_command() {
    let config = Config::default();
    assert!(config.is_command_enabled("pnpm exec vitest run test/a.test.ts"));
}

// ---------------------------------------------------------------------------
// Coverage guard: a document that QUOTES a test run is not a test run
// ---------------------------------------------------------------------------
//
// Measured against the live daemon before the guard existed: this shape
// reduced a 37,313-byte note to 112 bytes, and the 112 bytes read
// `Tests: 11 passed (11)` — a statement about a run quoted inside the document
// rather than one that had just happened. The filter returned a plausible
// string and a filter name, so nothing downstream could tell.
//
// These assert the DECLINE, not the compression. A filter that declines has
// cost a scan; one that fabricates has cost the agent its ground truth.

#[test]
fn declines_a_markdown_note_that_quotes_a_vitest_summary() {
    let text = fixture("vitest-quoted-in-markdown.txt");

    assert!(
        compress(&text, false).is_none(),
        "a prose document containing a quoted summary must not be summarised by \
         the vitest filter"
    );
}

#[test]
fn the_quoted_summary_is_not_returned_as_the_result() {
    let text = fixture("vitest-quoted-in-markdown.txt");

    // Belt and braces against the specific failure: even if some future change
    // makes compress() return something, it must not be the summary lifted out
    // of the middle of the document.
    if let Some(result) = compress(&text, false) {
        assert!(
            result.len() > 200,
            "result is {} bytes, which is a summary rather than the document: {result}",
            result.len()
        );
    }
}

#[test]
fn declines_through_the_public_compressor_api() {
    // The unit test above calls `compress` directly. This goes through the
    // public API, because the dispatch table is a separate code path and a
    // filter that is never dispatched is indistinguishable from a missing one
    // while its unit tests stay green.
    let text = fixture("vitest-quoted-in-markdown.txt");
    let compressor = Compressor::new(Config::default());

    let result = compressor.compress("cat notes.md", &text, false);

    // Either it declines, or it returns something that still contains the
    // document. What it must never do is return the extracted summary.
    if let Some(r) = result {
        assert!(
            r.compressed.contains("Action items") || r.compressed.len() > 200,
            "public API returned a {} byte summary of a document: {}",
            r.compressed.len(),
            r.compressed
        );
    }
}

#[test]
fn a_real_vitest_run_still_compresses() {
    // The guard must not cost the case it exists to protect. If this fails the
    // threshold is too tight; if the fixture above fails it is too loose.
    let text = fixture("vitest5-fail.txt");
    let result = compress(&text, false).expect("a real vitest run still compresses");

    assert!(result.contains("FAIL"), "failure survived: {result}");
    assert!(result.len() < text.len(), "output got larger");
}

#[test]
fn a_passing_run_still_compresses() {
    let text = fixture("vitest5-pass.txt");
    let result = compress(&text, false).expect("a real vitest pass still compresses");
    assert!(!has_non_ascii(&result), "output is not ASCII: {result:?}");
}

// ---------------------------------------------------------------------------
// The guard must not reject the branch it does not protect
// ---------------------------------------------------------------------------
//
// The coverage guard exists to stop the summarising path from deleting a
// document. The short-output branch returns every line it is given, so gating it
// buys nothing and costs normalisation. Placing the guard above both rejected
// vitest's own "No test files found" error — six lines of message plus a
// filter/include/exclude triple, with no summary to extract — which then fell
// through to auto_detect at 349 -> 223 instead of the filter's 349 -> 168.
//
// This is the sibling of the fabrication test: the fixture has to contain the
// case the guard must NOT reject, or a future tightening passes both tests
// while breaking the filter it was meant to protect.

#[test]
fn a_short_vitest_error_is_still_handled_by_the_vitest_filter() {
    let text = fixture("vitest-no-test-files.txt");
    let result = compress(&text, false).expect(
        "a short vitest error is not a summarisation problem and must not be \
         declined by the coverage guard",
    );
    assert!(
        result.contains("No test files found"),
        "the error message must survive: {result}"
    );
    assert!(
        !result.contains("RUN  v5.0.1"),
        "the banner is structural and is dropped by the short branch: {result}"
    );
    assert!(!has_non_ascii(&result), "output is not ASCII: {result:?}");
}

#[test]
fn a_short_document_still_goes_through_the_short_branch_whole() {
    // A document short enough to take the short-output branch (<=10 lines) is
    // not a fabrication risk: that branch returns every line it was given. So
    // the guard must stay out of its way, and the content has to come back.
    let doc = "\
# Notes

A short note.
```
Test Files: 1 passed (1)
Tests: 11 passed (11)
Duration: 207ms (transform 68%, import 16%, tests 11%, worker 5%)
```

Follow-up: review the socket defaults.
";
    let result = compress(doc, false).expect("short output is not gated");
    assert!(
        result.contains("Follow-up") && result.contains("socket defaults"),
        "a short document must come back whole, got: {result}"
    );
}

#[test]
fn one_more_line_moves_the_document_under_the_guard() {
    // The sibling of the test above, and the reason the guard sits where it
    // does. One extra line tips the payload off the short branch and onto the
    // summarising path, where the unaccounted prose becomes a majority and the
    // filter has to decline rather than return only the quoted summary.
    //
    // An earlier draft of this test used an 11-line document and asserted it
    // should come back whole. It returned None, and it was the test that was
    // wrong: the guard was right, and the assertion was describing the bug the
    // guard exists to prevent.
    let doc = "\
# Notes

A short note.
```
Test Files: 1 passed (1)
Tests: 11 passed (11)
Duration: 207ms (transform 68%, import 16%, tests 11%, worker 5%)
```

Follow-up: review the socket defaults.
And also revisit the ansible role.
";
    assert!(
        compress(doc, false).is_none(),
        "past the short branch the document is a summarisation payload and must \
         be declined"
    );
}

// ---------------------------------------------------------------------------
// Failure-only captures from a real session
// ---------------------------------------------------------------------------

#[test]
fn four_flaky_runs_keep_one_full_failure_and_state_the_collapse() {
    let raw = fixture("vitest-repeated-failure-from-session.txt");
    assert_eq!(raw.matches("AssertionError").count(), 4, "fixture hazard");
    let result = Compressor::new(Config::default())
        .compress(
            "pnpm exec vitest run test/unit/tier-promotion-integration.test.ts",
            &raw,
            false,
        )
        .expect("a failure-only capture must be claimed");
    let out = &result.compressed;
    assert_eq!(result.filter_used, "vitest");
    assert_eq!(out.matches("AssertionError").count(), 1, "{out}");
    assert!(out.contains("failures collapsed"), "{out}");
    assert!(out.contains("Expected: >= 1"), "diff was dropped: {out}");
    assert!(out.contains("405|"), "only location was dropped: {out}");
    assert!(!out.contains("Test Files:"), "summary invented: {out}");
    assert!(!out.contains("Tests:"), "summary invented: {out}");
    assert!(!has_non_ascii(out), "output is not ASCII: {out:?}");
    assert!(out.len() < raw.len());
}

#[test]
fn an_already_compressed_failure_capture_is_not_chopped_again() {
    let raw = fixture("vitest-failure-only-second-pass.txt");
    let result = Compressor::new(Config::default())
        .compress(
            "grep -n 'FAIL|AssertionError' out.txt | head -12",
            &raw,
            false,
        )
        .expect("a failure-only capture must be claimed");
    let out = &result.compressed;
    // By-output claims travel through `auto_detect`, which reports its own
    // name; the named `vitest` claim is covered by the run above.
    assert_eq!(result.filter_used, "auto_detect");
    assert_eq!(
        out.matches("AssertionError").count(),
        raw.matches("AssertionError").count(),
        "{out}"
    );
    assert!(out.contains("... 4 lines hidden ..."), "{out}");
    assert!(!out.contains("Test Files:"), "summary invented: {out}");
    assert!(!has_non_ascii(out), "output is not ASCII: {out:?}");
}
