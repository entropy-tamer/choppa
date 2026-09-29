//! `node --test` filter tests.
//!
//! Same load-bearing property as the Vitest filter, and for the same reason:
//! compressed output must be pure ASCII. A test runner is the highest-volume
//! source of decorative Unicode in a shell session, and every glyph that
//! survives reaches the agent as a tool result where the homoglyph detector
//! charges it for a warning it did not cause.
//!
//! The second property, learned the hard way by the choppa audit, is that a
//! filter must never eat a diagnostic. So these assert that failures survive
//! intact, not merely that something was returned.

use choppa::filters::node_test::compress;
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
fn node_test_passing_output_compresses_to_pure_ascii() {
    let raw = fixture("node-test-pass.txt");
    let out = compress(&raw, false).expect("fixture must compress");

    assert!(
        !has_non_ascii(&out),
        "non-ASCII survived compression: {:?}",
        out.chars().filter(|c| !c.is_ascii()).collect::<Vec<_>>()
    );
}

#[test]
fn node_test_summary_survives_compression() {
    let raw = fixture("node-test-pass.txt");
    let out = compress(&raw, false).expect("fixture must compress");

    // The counters are the entire point of a passing run.
    assert!(out.contains("pass:"), "summary lost in {out:?}");
    assert!(out.contains("tests:"), "summary lost in {out:?}");
    assert!(out.contains("fail: 0"), "summary lost in {out:?}");
}

#[test]
fn node_test_compression_actually_shrinks() {
    let raw = fixture("node-test-pass.txt");
    let out = compress(&raw, false).expect("fixture must compress");

    assert!(
        out.len() < raw.len(),
        "filter grew the output: {} -> {}",
        raw.len(),
        out.len()
    );
}

// ---------------------------------------------------------------------------
// Diagnostics survive
// ---------------------------------------------------------------------------

/// Built from escapes rather than literal glyphs, for the same reason
/// `filters/vitest.rs` maps them by codepoint: a source file that contains the
/// characters is a source file the detector complains about.
const FAILING_SPEC: &str = concat!(
    "\u{2714} passes (1.234ms)\n",
    "\u{25B6} aSuite\n",
    "  \u{2714} nested pass (0.5ms)\n",
    "\u{2716} does the thing (2.1ms)\n",
    "  AssertionError: expected 1 to equal 2\n",
    "      at Object.<anonymous> (test/thing.test.js:42:9)\n",
    "\u{2139} tests 3\n",
    "\u{2139} pass 2\n",
    "\u{2139} fail 1\n",
);

#[test]
fn node_test_failure_block_survives_intact() {
    let out = compress(FAILING_SPEC, false).expect("must compress");

    // The assertion text and the stack frame are the diagnostic. Losing either
    // is the exact failure the choppa audit found in the decline path.
    assert!(
        out.contains("AssertionError: expected 1 to equal 2"),
        "assertion eaten: {out:?}"
    );
    assert!(
        out.contains("test/thing.test.js:42:9"),
        "stack frame eaten: {out:?}"
    );
    assert!(
        out.contains("does the thing"),
        "failure name eaten: {out:?}"
    );
}

#[test]
fn node_test_failing_output_is_pure_ascii() {
    let out = compress(FAILING_SPEC, false).expect("must compress");

    assert!(
        !has_non_ascii(&out),
        "non-ASCII survived: {:?}",
        out.chars().filter(|c| !c.is_ascii()).collect::<Vec<_>>()
    );
    assert!(out.contains("fail: 1"), "failure count lost: {out:?}");
}

#[test]
fn node_test_tap_failures_survive() {
    let tap = concat!(
        "TAP version 13\n",
        "ok 1 - passes\n",
        "not ok 2 - breaks\n",
        "  ---\n",
        "  error: 'x' !== 'y'\n",
        "  ---\n",
        "# tests 2\n",
        "# pass 1\n",
        "# fail 1\n",
    );
    let out = compress(tap, false).expect("must compress");

    assert!(out.contains("breaks"), "TAP failure eaten: {out:?}");
    assert!(out.contains("'x' !== 'y'"), "TAP error eaten: {out:?}");
    assert!(out.contains("fail: 1"), "TAP summary lost: {out:?}");
}

// ---------------------------------------------------------------------------
// Declining
// ---------------------------------------------------------------------------

#[test]
fn node_test_declines_output_it_does_not_understand() {
    // A filter that rewrites output it does not recognise is how diagnostics
    // get masked, so declining is the safe default and is asserted here.
    assert!(compress("building the thing\nlinking target/debug/thing\n", false).is_none());
    assert!(compress("", false).is_none());
    assert!(compress("   \n", false).is_none());
}

#[test]
fn node_test_strips_ansi_before_matching() {
    // Colour must not hide a real failure from the failure detector.
    let coloured = "\u{1b}[31m\u{2716} broken thing\u{1b}[0m\n\u{1b}[2mi tests 1\u{1b}[22m\n";
    let out = compress(coloured, false).expect("must compress");

    assert!(out.contains("broken thing"), "failure eaten: {out:?}");
    assert!(!has_non_ascii(&out), "non-ASCII survived: {out:?}");
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------
//
// The filter's own unit tests stay green whether or not anything routes to it,
// so these go through the public API. The two ways the filter can be silently
// bypassed while its unit tests pass are: the dispatch never matching, and the
// dispatch matching only when the runner is the first word. The choppa audit
// found the second shape live -- `starts_with("cargo")` is false for
// `touch x && cargo build` -- so it is pinned here.

#[test]
fn compressor_routes_a_node_test_command_to_the_node_test_filter() {
    let compressor = Compressor::new(Config::default());
    let raw = fixture("node-test-pass.txt");

    let result = compressor
        .compress("node --test test/symbol-sets.test.ts", &raw, false)
        .expect("node --test command must compress");

    assert_eq!(result.filter_used, "node_test");
    assert!(!has_non_ascii(&result.compressed), "{}", result.compressed);
    assert!(result.compressed.contains("pass:"), "{}", result.compressed);
}

#[test]
fn compressor_routes_a_compound_node_test_command() {
    // `has_program` splits on `&&`, so a prefixed command still routes. A bare
    // `starts_with` would drop every glyph again, silently.
    let compressor = Compressor::new(Config::default());
    let raw = fixture("node-test-pass.txt");

    let result = compressor
        .compress(
            "touch x && node --test test/symbol-sets.test.ts",
            &raw,
            false,
        )
        .expect("compound node --test must compress");

    assert_eq!(result.filter_used, "node_test");
    assert!(!has_non_ascii(&result.compressed), "{}", result.compressed);
}

#[test]
fn a_plain_node_script_does_not_reach_the_node_test_filter() {
    // `node build.js` is not a test run. Routing it to a test-runner filter
    // would rewrite ordinary script output.
    let compressor = Compressor::new(Config::default());

    let result = compressor.compress("node build.js", "some build output\n", false);

    assert!(
        result.is_none_or(|r| r.filter_used != "node_test"),
        "the node_test filter must not fire on a non-test script"
    );
}

// ---------------------------------------------------------------------------
// Coverage guard: a document that QUOTES a run is not a run
// ---------------------------------------------------------------------------
//
// `looks_like_node_test_output` matches on bare substrings such as "tests " and
// "pass ", so a note about the tui test suite satisfies it. Before the guard,
// that note was reduced to its quoted counters, which read as a live result.

#[test]
fn declines_a_markdown_note_that_quotes_a_node_test_run() {
    let text = fixture("node-test-quoted-in-markdown.txt");
    assert!(
        compress(&text, false).is_none(),
        "a prose document containing a quoted run must not be summarised"
    );
}

#[test]
fn the_quoted_counters_are_not_returned_as_the_result() {
    let text = fixture("node-test-quoted-in-markdown.txt");
    if let Some(result) = compress(&text, false) {
        assert!(
            result.len() > 200,
            "result is {} bytes, which is a summary rather than the document: {result}",
            result.len()
        );
    }
}

#[test]
fn a_real_node_test_run_still_compresses() {
    // The guard must not cost the case it protects. Uses the existing fixture so
    // a regression here points at the threshold rather than at new input.
    let text = fixture("node-test-pass.txt");
    let result = compress(&text, false).expect("a real run still compresses");
    assert!(result.contains("pass"), "summary survived: {result}");
    assert!(!has_non_ascii(&result), "output is not ASCII: {result:?}");
}
