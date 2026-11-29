//! Woodpecker tool-output regressions.
//!
//! The fixture is a real step log from a `tod-flow-deb` build: 73 git
//! repository updates, two submodule updates, one crates.io index update, and
//! a single `getrandom` revspec failure at the end. A substring assertion on
//! `error` would pass on the `thiserror` URL alone, so the assertions below
//! count progress lines and compare the whole `Caused by:` chain.

use choppa::{Compressor, Config};

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read fixture {name}: {e}"))
}

fn progress_lines(text: &str) -> usize {
    text.lines()
        .filter(|line| {
            let t = line.trim_start();
            t.starts_with("Updating git repository")
                || t.starts_with("Updating git submodule")
                || t.starts_with("Updating crates.io index")
        })
        .count()
}

fn compress(command: &str, raw: &str) -> choppa::CompressionResult {
    Compressor::new(Config::default())
        .compress(command, raw, false)
        .unwrap_or_else(|| panic!("compressor declined {command}"))
}

#[test]
fn the_fixture_contains_the_hazard() {
    let raw = fixture("woodpecker-cargo-clone-storm-from-tool.txt");
    assert_eq!(progress_lines(&raw), 76, "fixture lost the clone storm");
    assert!(raw.contains("Updating git repository `https://git.example.invalid/kade/thiserror`"));
    assert!(raw.contains(
        "revspec 'ef807b338ba5818a80d45a4b6e310220928c6bd7' not found; \
         class=Reference (4); code=NotFound (-3)"
    ));
}

#[test]
fn clone_storm_collapses_but_the_error_chain_survives_verbatim() {
    let raw = fixture("woodpecker-cargo-clone-storm-from-tool.txt");
    let result = compress("woodpecker logs", &raw);
    assert_eq!(result.filter_used, "woodpecker");
    assert_eq!(progress_lines(&result.compressed), 0);
    assert!(
        result
            .compressed
            .contains("76 git update progress lines omitted")
    );
    assert!(result.compressed.contains("first: Updating git repository"));
    assert!(result.compressed.contains("last: Updating git repository"));
    assert!(
        result
            .compressed
            .contains("error: failed to get `getrandom`")
    );
    assert_eq!(result.compressed.matches("Caused by:").count(), 3);
    assert!(result.compressed.contains(
        "revspec 'ef807b338ba5818a80d45a4b6e310220928c6bd7' not found; \
         class=Reference (4); code=NotFound (-3)"
    ));
    assert!(choppa::filters::manifest::discloses_loss(
        &result.compressed
    ));
    assert!(result.compressed.len() * 2 < raw.len(), "barely compressed");
    assert_eq!(
        result.compressed.matches("[choppa:").count(),
        1,
        "one honest notice, not two"
    );
}

#[test]
fn the_single_blob_form_is_split_and_cut_too() {
    let raw = fixture("woodpecker-cargo-clone-storm-from-tool.txt");
    let blob = raw.replace('\n', " ");
    assert_eq!(blob.lines().count(), 1, "fixture must stay one blob");
    let result = compress("woodpecker logs", &blob);
    assert_eq!(result.filter_used, "woodpecker");
    assert!(
        result
            .compressed
            .contains("git update progress lines omitted")
    );
    assert!(
        result
            .compressed
            .contains("revspec 'ef807b338ba5818a80d45a4b6e310220928c6bd7'")
    );
}

#[test]
fn a_short_clean_log_is_left_alone() {
    let raw = fixture("woodpecker-short-clean-from-tool.txt");
    assert_eq!(progress_lines(&raw), 1);
    let compressor = Compressor::new(Config::default());
    let result = compressor.compress("woodpecker logs", &raw, false);
    assert!(
        result.is_none_or(|r| r.filter_used != "woodpecker"),
        "a normal log must not be claimed by the storm filter"
    );
    assert!(raw.contains("Finished `release` profile"));
}

#[test]
fn a_storm_without_a_failure_does_not_invent_one() {
    let raw = fixture("woodpecker-cargo-clone-storm-from-tool.txt");
    let benign = raw
        .replace("error: failed to get", "note: could not yet get")
        .replace("Error 101", "Error 0");
    let result = compress("woodpecker status", &benign);
    assert_eq!(result.filter_used, "woodpecker");
    assert!(!choppa::filters::absence::is_absence_claim(
        &result.compressed
    ));
    assert!(!result.compressed.contains("no errors"));
    assert!(result.compressed.contains("note: could not yet get"));
}
