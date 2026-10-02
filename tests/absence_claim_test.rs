//! The absence-claim gate, and the ruff filter that motivated it.
//!
//! # The defect
//!
//! `ruff.rs` answered `no problems` about a payload ending `Found 3 errors.`.
//! Measured against `ruff` 0.16.9 on this host: 1017 bytes of three concrete
//! lint failures compressed to 11 bytes, at ratio 0.01 — the best-looking
//! compression number in the system, attached to the most destructive
//! transformation it performs.
//!
//! Two independent causes, and fixing only one leaves the hole:
//!
//! 1. **Format vintage.** `RE_RUFF_PROBLEM` expects
//!    `path:line:col: CODE message`, which is `--output-format=concise`. Ruff
//!    has defaulted to the `full` renderer since 0.2, where the code is first
//!    and the location is on the *next* line. Every real finding was
//!    unparseable, so `problems` was empty.
//! 2. **Unearned verdict.** `problems.is_empty()` returned the string
//!    `"no problems"` — asserting absence from a failed parse. `tsc.rs` had
//!    already solved this for itself by declining when unparsed content
//!    remained, and `eslint.rs`, `golangci_lint.rs` and every later filter
//!    still carry the unguarded shape.
//!
//! (1) is a fix in one filter. (2) is the same lesson the audit note recorded
//! three times — *a cross-cutting guarantee implemented inside one filter
//! instead of on the pipeline* — so the guarantee went to
//! `filters::absence`, on the single seam every filter returns through.
//!
//! # What these tests are for
//!
//! Both directions. A gate that rejects everything would make every one of the
//! fabrication cases pass and would silently delete compression for clean
//! runs, which is the case the gate exists to protect. So each guarded case has
//! a sibling asserting the clean run still compresses, and the fabrication
//! fixtures contain the real hazard — an actual `ruff` payload from this host,
//! not a tidy reconstruction that cannot express the bug.

use choppa::config::CommandCompressionConfig;
use choppa::filters::{absence, compress as dispatch, ruff};

fn selected_filter(command: &str, output: &str) -> Option<String> {
    dispatch(command, output, true, &CommandCompressionConfig::default()).map(|(_, name)| name)
}

/// Real `ruff` 0.16.9 output, captured from `ruff check --isolated` on a file
/// with an unsorted import block, an unused import and an unused variable.
const FULL: &str = include_str!("fixtures/ruff-full-renderer.txt");
/// The legacy `--output-format=concise` shape the filter used to parse, and
/// still must.
const CONCISE: &str = include_str!("fixtures/ruff-concise.txt");
/// `ruff` reporting that it could not lint a file *and* saying all checks
/// passed, because zero files were linted. Both lines are in one payload.
const UNPARSEABLE: &str = include_str!("fixtures/ruff-unparseable-with-findings.txt");

// ---------------------------------------------------------------------------
// the fabrication. These must not be able to come back as a clean bill.
// ---------------------------------------------------------------------------

#[test]
fn ruff_full_renderer_is_parsed_not_declared_clean() {
    // The precondition. If this ever stops holding, the tests below are
    // measuring a fixture that can no longer express the defect -- which is
    // exactly what a hand-written tidy fixture always does.
    assert!(
        FULL.contains("Found 3 errors."),
        "fixture must contain the tool's own nonzero verdict"
    );
    assert!(
        FULL.contains("\n --> /tmp/ruffrepro_broken.py:1:1"),
        "fixture must contain the full renderer's location line, which is the \
         line the old pattern could not see"
    );

    let out = ruff::compress(FULL, true).expect("ruff recognises its own output");
    assert_ne!(out.trim(), "no problems");
    for code in ["I001", "F401", "F841"] {
        assert!(out.contains(code), "missing {code} in:\n{out}");
    }
    assert!(out.contains("3 problems"), "missing count in:\n{out}");
}

#[test]
fn ruff_full_renderer_keeps_the_message_not_just_the_location() {
    // The filter built a `code_msg` map and never read it, so the model got
    // `F401 (1): /tmp/x.py:1` with the reason deleted -- the same mistake as
    // `npm_list` dropping the `npm error missing:` lines.
    let out = ruff::compress(FULL, true).expect("compresses");
    assert!(
        out.contains("`sys` imported but unused"),
        "the actionable half of the diagnostic was dropped:\n{out}"
    );
    assert!(out.contains("fixable"), "fixable hint dropped:\n{out}");
}

#[test]
fn ruff_truncated_payload_still_reports_what_it_saw() {
    // `2>&1 | head -6` is the model's own idiom, and 1197 of the 1556
    // non-dispatched vitest commands in the corpus are piped. A diagnostic cut
    // in half must not become `no problems`.
    //
    // Several findings plus a cut-off header rather than two lines: an 88-byte
    // payload has nothing to compress, and a filter that correctly declines to
    // pad it would fail an assertion demanding a summary. What this needs to
    // prove is that truncation loses nothing — which needs more than one
    // finding to be a claim at all.
    let mut cut: String = FULL.lines().take(28).collect::<Vec<_>>().join("\n");
    cut.push_str("\nE501 Line too long (120 > 88)\n");

    let out = ruff::compress(&cut, true).expect("compresses");
    assert!(out.contains("I001"), "dropped an early finding:\n{out}");
    assert!(out.contains("F401"), "dropped a later finding:\n{out}");
    assert!(
        out.contains("E501"),
        "dropped the truncated finding:\n{out}"
    );
    assert_ne!(out.trim(), "no problems");
}

#[test]
fn a_header_with_no_location_is_reported_rather_than_dropped() {
    // A finding whose `-->` line was cut off. The location is unknown; the
    // finding is not.
    //
    // Twelve copies rather than one: a single 34-byte header has nothing to
    // compress, and a filter that correctly declines to pad it would fail an
    // assertion demanding a summary. The grouping path is what makes this
    // worth compressing, and the grouping path is what proves a location-less
    // finding survives into the summary.
    let mut payload = String::new();
    for _ in 0..12 {
        payload.push_str("E501 Line too long (120 > 88)\n");
    }
    let out = ruff::compress(&payload, true).expect("compresses");
    assert!(out.contains("E501 (12)"), "dropped it:\n{out}");
    assert!(out.contains("Line too long"), "message dropped:\n{out}");
    assert!(
        !out.contains("no location"),
        "a location that does not exist is noise, not information:\n{out}"
    );
}

#[test]
fn a_python_traceback_is_not_answered_with_no_problems() {
    // Live in the corpus: `cat > x.py <<EOF ... ruff check x.py` produced a
    // traceback, and `contains("Found")` matched something in it, handing a
    // Python stack trace to the ruff filter. The old answer was `no problems`.
    let tb = "Traceback (most recent call last):\n  File \"<stdin>\", line 3\nValueError: bad\n";
    assert!(
        dispatch(
            "ruff check x.py",
            tb,
            true,
            &CommandCompressionConfig::default()
        )
        .is_none(),
        "a payload this filter cannot parse must be declined, never summarised"
    );
}

#[test]
fn unparseable_payload_containing_findings_never_reaches_the_model_as_clean() {
    assert!(UNPARSEABLE.contains("warning:"));
    assert!(UNPARSEABLE.contains("All checks passed!"));
    assert!(
        !absence::claim_is_earned(UNPARSEABLE),
        "a payload the tool itself contradicted must not license an absence claim"
    );
    // Through the pipeline, and from a filter this change did not touch.
    assert_eq!(
        dispatch(
            "golangci-lint run",
            "level=error msg=\"govet: unkeyed fields\"\nlevel=error msg=\"errcheck: unchecked\"\n\n2 issues\n",
            true,
            &CommandCompressionConfig::default()
        ),
        None,
        "golangci_lint still answers 'no issues' from a failed parse; the gate \
         must catch that on the pipeline rather than in each filter"
    );
}

// ---------------------------------------------------------------------------
// the other direction. A gate that rejects everything passes everything above.
// ---------------------------------------------------------------------------

#[test]
fn a_genuinely_clean_ruff_run_still_compresses() {
    let out = ruff::compress("All checks passed!\n", true).expect("must still compress");
    assert_eq!(out.trim(), "no problems");
    assert!(
        absence::claim_is_earned("All checks passed!\n"),
        "the tool said it found nothing; that is evidence"
    );
}

#[test]
fn an_empty_payload_is_an_earned_claim() {
    // A linter that printed nothing did find nothing. Without this the gate
    // would cost the cheapest correct case there is.
    assert!(absence::claim_is_earned(""));
    assert!(absence::claim_is_earned("   \n\n  "));
    assert_eq!(ruff::compress("\n", true).as_deref(), Some("no problems"));
}

#[test]
fn concise_output_still_parses_after_the_guard_change() {
    // Regression, found by running this suite's cases rather than by reading
    // them: tightening `looks_like_ruff_output` to line-based matching left it
    // testing the summary against the whole payload, and `Found N errors.` is
    // the *last* line in concise output. Every legacy fixture stopped
    // parsing.
    //
    // This asserts *parsing*, so it must use a concise payload that is worth
    // compressing. The two-line fixture is not: with messages restored, its
    // summary came out at 145 B against 132 B of input, so `ruff::compress`
    // now declines it for having no gain. Asserting "must still parse" through
    // that fixture would have coupled a parsing guarantee to a size threshold,
    // and the next threshold change would have looked like a parsing
    // regression. The size behaviour is asserted separately, below.
    let mut payload = String::new();
    for i in 1..=24 {
        payload.push_str(&format!(
            "/tmp/mod{i}.py:1:1: F401 `sys` imported but unused\n"
        ));
    }
    payload.push_str("Found 24 errors.\n");

    let out = ruff::compress(&payload, true).expect("concise must still parse");
    assert!(out.contains("F401 (24)"), "{out}");
    assert!(out.contains("24 problems"), "{out}");
    assert!(out.contains("/tmp/mod1.py:1"), "locations kept: {out}");
    assert!(
        out.contains("`sys` imported but unused"),
        "message kept: {out}"
    );
}

#[test]
fn kebab_case_codes_are_parsed_not_dropped() {
    // Found while rebuilding the live reproduction: I typed a literal
    // `/ import sys` instead of recreating the fixture's contents, and ruff
    // answered `invalid-syntax: Expected a statement`. The header pattern was
    // `[A-Z]+\d+`, so it matched nothing, parsed nothing, and -- because
    // `Found 1 error.` was present -- answered `no problems` about a syntax
    // error. The very defect this work exists to remove, reintroduced inside
    // the fix by a pattern nobody had run against a parse failure.
    //
    // Asserted through `dispatch`, not `ruff::compress`. The first draft called
    // the filter directly and so never exercised `filters::absence` -- which
    // is how a second, independent gap survived the first fix: the gate also
    // failed to recognise `invalid-syntax:` as diagnostic form, so it had
    // nothing in the payload to contradict the filter's claim and let
    // `no problems` through. Two filters in series, and only the one on the
    // outside was tested.
    let mut payload = String::new();
    for i in 1..=12 {
        payload.push_str(&format!(
            "invalid-syntax: Expected a statement\n --> /tmp/mod{i}.py:1:1\n  |\n1 | / import sys\n  | ^\n\n"
        ));
    }
    payload.push_str("Found 12 errors.\n");

    let cfg = CommandCompressionConfig {
        enabled: true,
        ..CommandCompressionConfig::default()
    };
    let (out, filter) = dispatch("ruff check x.py", &payload, true, &cfg).expect("must compress");
    assert_eq!(filter, "ruff");
    assert!(
        out.contains("invalid-syntax (12)"),
        "a parse failure must not be dropped:\n{out}"
    );
    assert_ne!(out.trim(), "no problems");

    // And the single-finding form, which is small enough that the size guard
    // declines it. Declining is the correct answer here; what must never
    // happen is the decline being replaced by a clean verdict.
    let one = "invalid-syntax: Expected a statement\n --> /tmp/x.py:1:1\n\nFound 1 error.\n";
    if let Some((out, _)) = dispatch("ruff check x.py", one, true, &cfg) {
        assert_ne!(out.trim(), "no problems", "{out}");
    }
}

#[test]
fn a_payload_with_nothing_to_compress_is_declined_rather_than_padded() {
    // The corpus gate reported `ruff` at 132 B -> 145 B after the messages
    // were restored: a `grew` flag where the previous state was `0 grew`.
    // Growing is a failure, not a formatting preference -- but the fix is not
    // to drop the messages again, because the messages are the actionable
    // half. The fix is to decline, and hand back the 132 raw bytes.
    assert_eq!(ruff::compress(CONCISE, true), None, "must decline, not pad");
}

#[test]
fn unrelated_payloads_are_declined_not_answered() {
    for payload in [
        "hello world\n",
        "total 0\ndrwxr-xr-x 2 kade kade 4096 .\n",
        "All done. 2 files changed.\n",
    ] {
        assert!(
            dispatch(
                "ruff check .",
                payload,
                true,
                &CommandCompressionConfig::default()
            )
            .is_none(),
            "ruff claimed a payload that is not ruff output: {payload:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// the gate itself
// ---------------------------------------------------------------------------

#[test]
fn absence_claim_detection_is_about_the_verdict_not_a_substring() {
    assert!(absence::is_absence_claim("no problems"));
    assert!(absence::is_absence_claim("  no errors\n"));
    assert!(absence::is_absence_claim("No Issues"));
    // A summary that merely contains a zero is not a claim that nothing is
    // wrong -- it is a claim about a subset.
    assert!(!absence::is_absence_claim(
        "2 problems (0 errors, 2 warnings)"
    ));
    // Nor is a report that happens to have the words somewhere in it.
    assert!(!absence::is_absence_claim(
        "no problems found in 3 of 12 files\nscanning..."
    ));
    assert!(!absence::is_absence_claim(""));
}

#[test]
fn diagnostic_form_is_anchored_at_column_zero() {
    // From the audit note's measurement discipline: `test result: ok. 22
    // passed; 0 failed` matched a bare keyword list, a commit message
    // containing "asserts" matched, and `ElunaErrors.log` in an `ls` matched.
    // Requiring column-zero form is what removed those, and it is what keeps
    // this gate from crying wolf.
    assert!(absence::has_diagnostic_form(
        "error[E0599]: no method named `insert`"
    ));
    assert!(absence::has_diagnostic_form("Found 3 errors."));
    assert!(absence::has_diagnostic_form("warning: unused variable `x`"));

    // A ruff location line is a location, not a finding. It appeared in the
    // positive group in the first draft of this test, and the red was the
    // test's fault -- the same shape as the vitest short-branch test that
    // asserted the coverage guard's bug.
    assert!(!absence::has_diagnostic_form("  --> /tmp/x.py:1:1"));
    assert!(!absence::has_diagnostic_form(
        "    the test asserts that errors are counted"
    ));
    assert!(!absence::has_diagnostic_form(
        "ElunaErrors.log\nREADME.md\nsrc/errors.ts"
    ));
    assert!(!absence::has_diagnostic_form("All checks passed!"));

    // ...but a bare column-zero count IS diagnostic form, because that is
    // exactly how `tsc --noEmit` reports: `3 errors in 2 files`. The first
    // draft of this test bundled that phrase into a file listing and asserted
    // the wrong answer; the two cases are separate.
    assert!(absence::has_diagnostic_form("3 errors in 2 files"));
}

#[test]
fn a_clean_statement_alone_is_not_enough() {
    // The payload must both state cleanliness in the tool's own words and
    // contain nothing in diagnostic form. One half without the other is a
    // payload whose cleanliness this crate has no evidence for.
    assert!(!absence::claim_is_earned(
        "Found 0 errors.\nAll checks passed!"
    ));
    assert!(!absence::claim_is_earned(
        "a build with 0 errors, 0 warnings\nerror: linker failed"
    ));
}

#[test]
fn the_gate_runs_on_the_pipeline_not_per_filter() {
    // `ruff` on a payload it parses makes no absence claim, so this exercises
    // the gate rather than the filter: any filter that answers `no problems`
    // from a failed parse is declined without its own code changing.
    let cfg = CommandCompressionConfig {
        enabled: true,
        ..CommandCompressionConfig::default()
    };
    let out = dispatch("eslint app.js", UNPARSEABLE, true, &cfg);
    assert!(
        out.is_none() || !absence::is_absence_claim(&out.as_ref().expect("some").0),
        "the pipeline let an unearned absence claim through: {out:?}"
    );
}

#[test]
fn dispatch_still_names_the_filter_on_a_real_run() {
    // A filter that is never dispatched is indistinguishable from a missing
    // one while its unit tests stay green (the node_test lesson).
    assert_eq!(
        selected_filter("ruff check --isolated src/", FULL).as_deref(),
        Some("ruff")
    );
}
