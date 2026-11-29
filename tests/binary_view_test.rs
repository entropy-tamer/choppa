use choppa::{Compressor, Config};
use std::fs;

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let raw = fs::read_to_string(path).expect("fixture should be readable");
    let value: serde_json::Value = serde_json::from_str(&raw).expect("fixture should be JSON");
    value["text"]
        .as_str()
        .expect("fixture should carry text")
        .to_string()
}

#[test]
fn grep_binary_is_rendered_as_hex() {
    let compressor = Compressor::new(Config::default());
    let result = compressor
        .compress(
            "rg -n set_rows bin/libllama.so.0",
            &fixture("grep-binary-from-session.json"),
            false,
        )
        .expect("binary payload should be claimed");
    assert_eq!(result.filter_used, "binary_view");
    assert!(result.compressed.starts_with("binary view:"));
    assert!(result.compressed.contains("nul bytes"));
    assert!(result.compressed.contains("strings:"));
    assert!(result.compressed.contains("libllama"));
    assert!(result.compressed.contains("bytes omitted"));
}

#[test]
fn woodpecker_log_is_not_mistaken_for_binary() {
    let compressor = Compressor::new(Config::default());
    let result = compressor.compress(
        "woodpecker logs",
        &fixture("woodpecker-step-log-from-session.json"),
        false,
    );
    assert_ne!(
        result.map(|r| r.filter_used),
        Some("binary_view".to_string())
    );
}

#[test]
fn ansi_coloured_vitest_failure_is_not_binary() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vitest5-fail.txt");
    let raw = fs::read_to_string(path).expect("fixture should be readable");
    assert!(choppa::filters::binary::reasons(raw.as_bytes()).is_empty());
    let result = Compressor::new(Config::default())
        .compress("pnpm exec vitest run x.test.ts", &raw, false)
        .expect("the vitest filter should claim this payload");
    assert_eq!(result.filter_used, "vitest");
}
