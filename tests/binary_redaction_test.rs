use choppa::{Compressor, Config};

#[test]
fn canary_key_is_redacted_before_hex_view() {
    let key = include_str!("fixtures/canary/private-key.pem");
    let payload = format!("\0\0\0{key}\0tail");
    let result = Compressor::new(Config::default())
        .compress("rg secret.bin", &payload, false)
        .expect("binary payload should be claimed");
    assert_eq!(result.filter_used, "binary_view");
    assert!(result.redactions > 0);
    assert!(!result.compressed.contains("PRIVATE KEY"));
    assert!(result.compressed.contains("REDACTED"));
}
