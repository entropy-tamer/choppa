//! Progress-bar fixtures from real sessions.
//!
//! The load-bearing check is geometry: at most one frame may survive, and the
//! bytes around the frames must survive with it. A substring assertion on
//! "100%" would pass on the uncompressed payload, which is the defect.

use choppa::{Compressor, Config};

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read fixture {name}: {e}"))
}

/// Count bracketed `digits%` frames, including ones joined without a separator.
fn frames(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut count = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'['
            && let Some(rel) = bytes[i + 1..].iter().position(|b| *b == b']')
        {
            let end = i + 1 + rel + 1;
            if s[i + 1..end - 1].contains('%') {
                count += 1;
                i = end;
                continue;
            }
        }
        i += 1;
    }
    count
}

fn compress(command: &str, raw: &str) -> choppa::CompressionResult {
    Compressor::new(Config::default())
        .compress(command, raw, false)
        .unwrap_or_else(|| panic!("compressor declined {command}"))
}

#[test]
fn nsys_export_keeps_one_frame_and_every_piece_of_context() {
    let raw = fixture("nsys-export-events-from-session.txt");
    assert_eq!(frames(&raw), 81, "fixture must contain the hazard");
    let result = compress(
        "ssh mesh-host 'nsys export --type=sqlite -o /x/trace.sqlite /x/trace.nsys-rep' 2>&1 | head -20",
        &raw,
    );
    assert_eq!(result.filter_used, "auto_detect");
    assert!(
        frames(&result.compressed) <= 1,
        "{} frames left",
        frames(&result.compressed)
    );
    assert!(result.compressed.contains("100%"), "terminal frame lost");
    assert!(result.compressed.contains("Processing 6590405 events:"));
    assert!(result.compressed.contains("trace.sqlite"));
    assert!(result.compressed.contains("choices"), "response head lost");
    assert!(result.compressed.contains("... 1533 chars truncated ..."));
    assert!(result.compressed.contains("progress frames collapsed"));
    assert!(choppa::filters::manifest::discloses_loss(
        &result.compressed
    ));
    assert!(result.compressed.is_ascii());
    assert!(result.compressed.len() * 2 < raw.len(), "barely compressed");
}

#[test]
fn nsys_profile_collapses_named_frames_but_keeps_the_error_and_path() {
    let raw = fixture("nsys-profile-smoke-from-session.txt");
    assert!(frames(&raw) >= 2, "fixture must contain the hazard");
    let result = compress("nsys profile --stats=true --output=/x/smoke smoke", &raw);
    assert!(
        frames(&result.compressed) <= 1,
        "{} frames left",
        frames(&result.compressed)
    );
    assert!(result.compressed.contains("libllama-server-impl.so"));
    assert!(result.compressed.contains("Generated:"));
    assert!(result.compressed.contains("smoke.nsys-rep"));
    assert!(result.compressed.contains("progress frames collapsed"));
    assert!(result.compressed.is_ascii());
}

#[test]
fn a_runbook_quoting_a_bar_is_returned_whole() {
    let raw = fixture("progress-quoted-in-markdown.txt");
    let compressor = Compressor::new(Config::default());
    let out = compressor
        .compress("cat ~/notes/runbook.md", &raw, false)
        .map(|r| r.compressed)
        .unwrap_or_else(|| raw.clone());
    assert_eq!(out, raw, "a quoted bar is prose, not a run");
    assert!(!out.contains("progress frames collapsed"));
}

#[test]
fn an_incomplete_run_never_claims_completion() {
    let raw = fixture("nsys-export-events-from-session.txt").replace("100%", "99%");
    assert_eq!(frames(&raw), 81);
    let result = compress(
        "nsys export --type=sqlite -o /x/trace.sqlite /x/trace.nsys-rep",
        &raw,
    );
    assert!(frames(&result.compressed) <= 1);
    assert!(!result.compressed.contains("100%"), "invented completion");
    assert!(
        result.compressed.contains("99%"),
        "last observed frame lost"
    );
}
