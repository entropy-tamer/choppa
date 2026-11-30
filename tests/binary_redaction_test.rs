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

#[test]
#[test]
fn credential_columns_are_redacted_in_sanitized_text() {
    let row = include_str!("fixtures/canary/credential-columns.txt");
    let result = choppa::sanitize_text(row);
    assert!(
        !result
            .text
            .contains("CANARY-CLIENT-ID-000000000000000000000000")
    );
    assert!(
        !result
            .text
            .contains("$2b$12$CANARYCANARYCANARYCANARYCANARYCANARYCANARYCANARYCANAR")
    );
    assert!(result.report.count >= 2);
    assert!(
        result.report.kinds.contains_key("credential-column")
            || result.report.kinds.contains_key("credential-assignment")
            || result.report.kinds.contains_key("bcrypt-hash")
    );
}
