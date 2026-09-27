//! Tests for the waste accounting and the pipeline guarantees built on it.
//!
//! The audit binary is the tool that finds problems; these are the tests that
//! stop them coming back. Each one names the defect it pins.

use choppa::filters::rustc;
use choppa::filters::{auto_detect, cargo_build, cargo_test, npm_list};
use choppa::waste::{self, TextMetrics};
use choppa::{Compressor, Config};

// ---------------------------------------------------------------- accounting

#[test]
fn buckets_sum_to_the_input_length() {
    // A metric that does not close cannot be differenced, and an audit built
    // on a metric that cannot be differenced reports a remainder as a finding.
    let samples = [
        "",
        "plain",
        "a\n\nb",
        "line   \n\tindented\n",
        "\u{1b}[31mred\u{1b}[0m   \n",
        "caf\u{e9} \u{276f} \u{200b}\n",
        "windows\r\nlines\r\n",
        "a\u{0}b\u{7f}c",
        "\u{1b}]0;title\u{7}text",
    ];
    for s in samples {
        let m = waste::analyze(s);
        assert_eq!(
            m.classified(),
            m.total_bytes,
            "buckets do not close for {s:?}: {m:?}"
        );
    }
}

#[test]
fn trailing_whitespace_is_counted_not_guessed() {
    let m = waste::analyze("a   \nb\t\t\n");
    assert_eq!(m.trailing_ws_bytes, 5);
    assert_eq!(m.leading_ws_bytes, 0);
}

#[test]
fn blank_lines_are_separate_from_whitespace() {
    // Three blank lines: the "   " line and the two empties.
    let m = waste::analyze("a\n   \nb\n\n\nc");
    assert_eq!(m.blank_lines, 3);
    // A blank line is a delimiter in CSV, diff hunks and stack traces; counting
    // it as ordinary trailing whitespace would invite a filter to delete it.
    assert_eq!(m.safe_now(), 0);
    assert_eq!(TextMetrics::blank_line_savings("a\n\n\nc"), 1);
}

#[test]
fn ansi_sequences_are_measured_including_the_escape() {
    let m = waste::analyze("\u{1b}[1;31mred\u{1b}[0m");
    assert_eq!(m.ansi_sequences, 2);
    assert_eq!(m.ansi_bytes, "\u{1b}[1;31m".len() + "\u{1b}[0m".len());
    assert_eq!(m.content_bytes, 3);
}

#[test]
fn multibyte_bytes_are_counted_once_per_scalar() {
    // U+276F is three bytes, e-acute is two.
    let m = waste::analyze("\u{276f} caf\u{e9}");
    assert_eq!(m.nonascii_chars, 2);
    assert_eq!(m.nonascii_bytes, 3 + 2);
    assert_eq!(m.classified(), m.total_bytes);
}

#[test]
fn a_trailing_newline_is_not_a_phantom_blank_line() {
    let m = waste::analyze("a\nb\n");
    assert_eq!(m.blank_lines, 0);
    assert_eq!(m.newline_bytes, 2);
}

// ---------------------------------------------------------------- strip_safe

#[test]
fn strip_safe_removes_the_safe_classes() {
    assert_eq!(waste::strip_safe("a   \n"), "a\n");
    assert_eq!(waste::strip_safe("\u{1b}[31mred\u{1b}[0m"), "red");
    assert_eq!(waste::strip_safe("windows\r\n"), "windows\n");
    assert_eq!(waste::strip_safe("a\u{0}b"), "ab");
}

#[test]
fn strip_safe_collapses_blank_runs_but_keeps_one() {
    assert_eq!(waste::strip_safe("a\n\n\n\nb"), "a\n\nb");
    assert_eq!(waste::strip_safe("a\nb"), "a\nb");
}

#[test]
fn strip_safe_is_a_noop_on_clean_text() {
    // The regression this pins: doing the strip unconditionally made the
    // generic path ~70% slower, because every line was copied twice.
    // A trailing tab is superfluous whitespace and *is* stripped. Only text
    // with genuinely nothing to remove may round-trip untouched.
    for s in [
        "a\nb\nc\n",
        "no escapes here",
        "  indented stays",
        "tabs\there\n",
    ] {
        assert_eq!(
            waste::strip_safe(s),
            s,
            "clean input must round-trip: {s:?}"
        );
    }
    assert_eq!(waste::strip_safe("trailing tab\t\n"), "trailing tab\n");
    assert_eq!(waste::strip_safe("trailing sp  \n"), "trailing sp\n");
}

#[test]
fn strip_safe_preserves_leading_indentation() {
    // Leading indent is *reported* as dedentable but never stripped: it carries
    // tree structure, diff context and source excerpts.
    assert_eq!(waste::strip_safe("    src/a.rs:1\n"), "    src/a.rs:1\n");
}

#[test]
fn strip_safe_does_not_leak() {
    // A `Box::leak` fast path would pass every assertion above while growing the
    // daemon's heap forever. Run enough dirty lines to make a leak observable.
    let dirty = "\u{1b}[31mred   \u{1b}[0m\n";
    for _ in 0..50_000 {
        assert_eq!(waste::strip_safe(dirty), "red\n");
    }
}

// ---------------------------------------------------------------- pipeline

#[test]
fn escapes_are_removed_even_when_no_filter_matches() {
    // `ls --color=always` is nine lines long, so every filter declines. The
    // decline used to hand the caller the original payload with all 33 escape
    // bytes still attached.
    let c = Compressor::default();
    let out =
        "\u{1b}[0;34mrw-r--r--\u{1b}[0m   1 kade kade  616 Sep 26 \u{1b}[1;34mrng\x3b5m\n\u{1b}[0m";
    let r = c
        .compress("ls -la", out, false)
        .expect("sanitize alone should produce a result");
    assert!(!r.compressed.contains('\u{1b}'));
    assert_eq!(r.filter_used, "sanitize");
}

#[test]
fn redaction_still_wins_the_filter_name() {
    let c = Compressor::default();
    let r = c
        .compress(
            "curl",
            "Authorization: Bearer abcdefghijklmnopqrst\n",
            false,
        )
        .expect("redaction should produce a result");
    assert!(!r.compressed.contains("abcdefghijklmnopqrst"));
    assert!(r.redactions > 0);
}

#[test]
fn tiny_output_with_nothing_to_strip_still_declines() {
    let c = Compressor::default();
    assert!(c.compress("ls", "one\n", false).is_none());
}

#[test]
fn tabs_count_as_whitespace_exactly_once() {
    // TAB was counted both by the line scanner, as part of the whitespace
    // runs, and again by the content scanner as a C0 control. The buckets still
    // closed -- `content_bytes` is a remainder, so the double count was
    // absorbed silently -- but `safe_now` includes `control_bytes`, so the
    // auditor reported tabs as removable waste that `strip_safe` preserves.
    let m = waste::analyze("origin\tremote\tname\n");
    assert_eq!(m.tabs_bytes, 2);
    assert_eq!(m.interior_ws_bytes, 2);
    assert_eq!(m.control_bytes, 0);
    assert_eq!(m.safe_now(), 0, "tabs are alignment, not stray controls");
    assert_eq!(m.classified(), m.total_bytes);
}

#[test]
fn interior_tabs_are_not_stripped() {
    // The counterpart: they are kept, so the metric must agree.
    assert_eq!(waste::strip_safe("origin\tremote\n"), "origin\tremote\n");
}

#[test]
fn marker_glyphs_are_normalised_even_when_nothing_compresses_the_output() {
    // The failure this pins: normalisation lived inside the vitest and
    // node_test filters, so it required a filter to claim the text *and* the
    // payload to clear auto-detect's 20-line/500-byte floor. Three lines from
    // an unrecognised tool went to the model with its glyphs intact and the
    // agent's homoglyph detector fired on output no test runner produced.
    let c = Compressor::default();
    let raw = "\u{2139} tests 45\n\u{2139} pass 45\n\u{2139} fail 0\n";

    let r = c
        .compress("acme-report", raw, false)
        .expect("sanitizing alone should produce a result");
    assert_eq!(r.filter_used, "sanitize");
    assert!(r.compressed.is_ascii(), "got {:?}", r.compressed);
    assert!(!r.compressed.contains('\u{2139}'));
}

#[test]
fn every_marker_class_is_normalised() {
    let c = Compressor::default();
    let raw = "\u{2714} pass\n\u{2717} fail\n\u{25B6} subtest\n\u{25B8} subtest\n\u{2193} skipped\n";
    let r = c.compress("acme-report", raw, false).expect("result");
    assert!(
        r.compressed.is_ascii(),
        "not ascii: {:?}",
        r.compressed
    );
}

#[test]
fn letters_that_look_like_ascii_are_not_mangled() {
    // The real smuggling vector is a Cyrillic a in an English word, and
    // blanking it would corrupt legitimate text. The marker table deliberately
    // covers only punctuation, and this pins that boundary.
    let raw = "path: /home/user/\u{430}\u{440}\u{43A}\u{430}\u{44B}\n";
    let c = Compressor::default();
    // `sanitize` is the unconditional path. `compress` would decline here,
    // which is correct -- nothing changed -- but it would say nothing about
    // whether the Cyrillic had been rewritten on the way there.
    let safe = c.sanitize(raw);
    assert!(
        safe.text.contains('\u{430}'),
        "Cyrillic was rewritten: {:?}",
        safe.text
    );
    // "no transliteration" has to be counted, not substring-searched. The
    // previous assertion was `!safe.text.contains("a")`, but the fixture's own
    // prefix is `path: /home/user/`, which contains a literal `a` -- so it
    // could never pass and was pinning nothing. Counting is also the property
    // actually meant: sanitising must not change how many ASCII `a` the text
    // has, whether it removes one or adds one.
    let ascii_a_before = raw.matches('a').count();
    let ascii_a_after = safe.text.matches('a').count();
    assert_eq!(
        ascii_a_after, ascii_a_before,
        "ASCII 'a' count changed, which means a Cyrillic glyph was transliterated: {:?}",
        safe.text
    );
}

#[test]
fn strip_status_glyphs_is_idempotent_and_leaves_plain_text_alone() {
    assert_eq!(waste::strip_status_glyphs("plain ascii"), "plain ascii");
    let once = waste::strip_status_glyphs("\u{2714} ok");
    assert_eq!(once, "+ ok");
    assert_eq!(waste::strip_status_glyphs(&once), once);
}

#[test]
fn a_compound_command_line_still_reaches_its_filter() {
    // `starts_with("cargo")` is false for this line, so the whole payload used
    // to fall through to auto_detect and lose every rustc warning in it.
    let c = Compressor::default();
    let out = "   Compiling tod-mention v0.1.0\n\
               warning: constant `kMentionTopGapStep` should have an upper case name\n  \
               --> src/tracein.rs:9:5\n\
                warning: `tod-mention` (lib) generated 1 warning\n\
               warning: 1 warning emitted\n";
    let cmd = "touch src/lib.rs && cargo build --workspace --release 2>&1 | tail -50";
    let r = c.compress(cmd, out, false).expect("should compress");
    assert_eq!(r.filter_used, "cargo_build");
    assert!(r.compressed.contains("kMentionTopGapStep"));
    assert!(r.compressed.contains("tod-mention"));
}

#[test]
fn program_detection_splits_on_shell_operators() {
    use choppa::filters::has_program;
    assert!(has_program("cargo build", "cargo"));
    assert!(has_program("cd /x && cargo test", "cargo"));
    assert!(has_program("touch a.rs; cargo build | tail -5", "cargo"));
    assert!(has_program("a || cargo clippy", "cargo"));
    assert!(!has_program("echo cargo build", "cargo"));
    assert!(!has_program("cargoctl build", "cargo"));
}

// ---------------------------------------------------------------- rollup

#[test]
fn rustc_rollup_keeps_crate_count_and_fix_command() {
    let out = "warning: `tod-embed` (lib) generated 3 warnings (run `cargo fix --lib -p tod-embed` to apply 3 suggestions)\n\
               warning: 3 warnings emitted\n";
    let rollups = rustc::collect(out);
    assert_eq!(rollups.len(), 1);
    assert_eq!(rollups[0].package, "tod-embed");
    assert_eq!(rollups[0].target, "lib");
    assert_eq!(rollups[0].count, 3);
    assert_eq!(rollups[0].fix, "cargo fix --lib -p tod-embed");
    let line = rustc::format(&rollups).expect("should render");
    assert!(line.contains("tod-embed/lib(3)"));
    assert!(line.contains("cargo fix --lib -p tod-embed"));
    assert!(rustc::is_emitted_total("warning: 3 warnings emitted"));
    assert!(!rustc::is_emitted_total(
        "warning: `a` (lib) generated 3 warnings"
    ));
}

#[test]
fn cargo_build_ends_with_the_rollup() {
    let out = "   Compiling x v0.1.0\n\
               warning: unused variable: `a`\n --> src/lib.rs:1:1\n\
               warning: `x` (lib) generated 1 warning\n";
    let c = cargo_build::compress(out, false).expect("should compress");
    assert!(c.contains("by crate: x/lib(1)"), "got: {c}");
}

// ---------------------------------------------------------------- cargo test

#[test]
fn cargo_test_surfaces_the_compile_preamble() {
    // A broken lint name in a dependency used to arrive as a clean
    // "all N tests passed", because the noise filter ate it.
    let out = "warning: unknown lint: `non_upper_case_consts`\n\
               \n\
               running 2 tests\n\
               test a ... ok\n\
               test b ... ok\n\
               \n\
               test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
    let c = cargo_test::compress(out, false).expect("should compress");
    assert!(c.contains("all 2 tests passed"), "got: {c}");
    assert!(c.contains("unknown lint"), "got: {c}");
    assert!(c.contains("non_upper_case_consts"), "got: {c}");
}

#[test]
fn cargo_test_still_collapses_a_plain_green_run() {
    let out = "running 3 tests\ntest a ... ok\ntest b ... ok\ntest c ... ok\n\n\
               test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";
    assert_eq!(
        cargo_test::compress(out, false).as_deref(),
        Some("all 3 tests passed")
    );
}

// ---------------------------------------------------------------- npm ls

#[test]
fn npm_list_parses_the_modern_tree() {
    // npm 7+ draws `├──`, not `+--`. The filter only understood npm 6, so every
    // modern `npm ls` produced an empty dep list and returned None.
    let out = "r@0.0.3 /home/kade/src/r\n\
               \u{251c}\u{2500}\u{2500} @scope/one@0.1.0 -> ./node_modules/.pnpm/x\n\
               \u{2514}\u{2500}\u{2500} react@19.0.0 -> ./node_modules/.pnpm/y\n";
    let c = npm_list::compress(out, false).expect("should compress");
    assert!(c.contains("@scope/one@0.1.0"), "got: {c}");
    assert!(c.contains("react@19.0.0"), "got: {c}");
}

#[test]
fn npm_list_still_parses_the_npm6_tree() {
    let out = "r@0.0.3 /x\n\
               +-- react@19.0.0\n\
               `-- lodash@4.17.21\n";
    let c = npm_list::compress(out, false).expect("should compress");
    assert!(c.contains("react@19.0.0"), "got: {c}");
    assert!(c.contains("lodash@4.17.21"), "got: {c}");
}

#[test]
fn npm_list_keeps_the_error_block() {
    // Twenty `npm error missing:` lines were dropped and the agent saw a
    // package list, i.e. a broken install reported as a healthy one.
    let out = "r@0.0.3 /x\n\
               \u{2514}\u{2500}\u{2500} react@19.0.0\n\
               npm error code ELSPROBLEMS\n\
               npm error missing: pkg-a@file:/x, required by r@0.0.3\n\
               npm error A complete log of this run can be found in: /tmp/debug.log\n";
    let c = npm_list::compress(out, false).expect("should compress");
    assert!(c.contains("ELSPROBLEMS"), "got: {c}");
    assert!(c.contains("missing: pkg-a"), "got: {c}");
    assert!(
        !c.contains("A complete log"),
        "the log pointer is noise: {c}"
    );
}

// ---------------------------------------------------------------- log path

#[test]
fn log_compression_keeps_failures_from_the_middle() {
    // 40 benign lines, one failure buried in the middle. A first-5/last-5
    // window drops it, which is how a journalctl capture lost its only
    // `status=1/FAILURE` line.
    let mut text = String::new();
    for i in 0..20 {
        text.push_str(&format!(
            "Sep 26 10:00:{i:02} host app[{i}]: routine message {i}\n"
        ));
    }
    text.push_str("Sep 26 10:01:00 host systemd[1]: svc: Main process exited, code=exited, status=1/FAILURE\n");
    for i in 0..20 {
        text.push_str(&format!(
            "Sep 26 10:02:{i:02} host app[{i}]: routine message {i}b\n"
        ));
    }

    let c = auto_detect::compress(&text, false).expect("log-shaped input should compress");
    assert!(c.contains("status=1/FAILURE"), "got: {c}");
}

#[test]
fn log_compression_collapses_repeats() {
    // Forty identical failures are one fact, not forty.
    let mut text = String::new();
    for i in 0..20 {
        text.push_str(&format!(
            "Sep 26 10:00:{i:02} host systemd[1]: svc: exited, status=1/FAILURE\n"
        ));
    }
    for i in 0..20 {
        text.push_str(&format!("Sep 26 10:01:{i:02} host app: routine {i}\n"));
    }
    let c = auto_detect::compress(&text, false).expect("should compress");
    assert_eq!(
        c.matches("status=1/FAILURE").count(),
        1,
        "repeats should collapse: {c}"
    );
}

#[test]
fn plain_text_without_signal_keeps_the_old_window() {
    let text: String = (0..100).map(|i| format!("line {i}\n")).collect();
    let c = auto_detect::compress(&text, false).expect("should compress");
    assert!(c.contains("line 0"));
    assert!(c.contains("line 99"));
    assert!(c.contains("lines hidden"), "got: {c}");
}

// ---------------------------------------------------------------- config

#[test]
fn disabled_command_produces_nothing() {
    let mut config = Config::default();
    config.disabled_commands.push("git".to_string());
    let c = Compressor::new(config);
    let out = "On branch main\nChanges not staged for commit:\n  modified:   a\n  modified:   b\n  modified:   c\n  modified:   d\n  modified:   e\n  modified:   f\n  modified:   g\n  modified:   h\n  modified:   i\n  modified:   j\n  modified:   k\n";
    assert!(c.compress("git status", out, false).is_none());
}
