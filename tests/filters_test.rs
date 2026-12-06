use choppa::{CompressionMode, Compressor, Config};

#[test]
fn test_git_status_compression() {
    let git_status = "On branch main
Your branch is up to date with 'origin/main'.

Changes not staged for commit:
  modified:   src/main.rs
  modified:   src/lib.rs
  modified:   Cargo.toml
  modified:   README.md
  modified:   tests/integration_test.rs
  modified:   benches/compression_bench.rs
  modified:   src/config/mod.rs
  modified:   src/filters/mod.rs
  modified:   src/filters/auto_detect.rs
  modified:   src/filters/json_compress.rs
  modified:   src/filters/log_pattern.rs
  modified:   src/filters/sanity_guards.rs
  modified:   src/filters/redact.rs
  modified:   src/compression.rs
  modified:   src/lib.rs
  modified:   CHANGELOG.md
  modified:   .gitignore
  modified:   Cargo.toml
  modified:   README.md
  modified:   tests/integration_test.rs
  modified:   benches/compression_bench.rs";

    let config = Config::default();
    let compressor = Compressor::new(config);

    let result = compressor.compress("git status", git_status, false);
    assert!(result.is_some());

    let compressed = result.expect("operation should succeed");
    assert!(compressed.compressed.contains("unstaged(21):"));
    assert_eq!(compressed.filter_used, "git_status");
    assert_eq!(compressed.filter_used, "git_status");
}

#[test]
fn test_log_pattern_compression() {
    let log_output = "2024-04-16T10:30:00.123Z INFO  Starting service
2024-04-16T10:30:00.456Z INFO  Loading configuration
2024-04-16T10:30:01.789Z INFO  Configuration loaded
2024-04-16T10:30:02.012Z INFO  Connecting to database
2024-04-16T10:30:02.345Z INFO  Database connection established
2024-04-16T10:30:03.678Z INFO  Starting HTTP server
2024-04-16T10:30:04.901Z INFO  HTTP server started on port 8080
2024-04-16T10:30:05.234Z INFO  Ready to accept connections
2024-04-16T10:30:06.567Z INFO  New connection from 192.168.1.100
2024-04-16T10:30:07.890Z INFO  Processing request
2024-04-16T10:30:08.123Z INFO  Request processed successfully
2024-04-16T10:30:09.456Z INFO  Connection closed
2024-04-16T10:30:10.789Z INFO  New connection from 192.168.1.101
2024-04-16T10:30:11.012Z INFO  Processing request
2024-04-16T10:30:12.345Z INFO  Request processed successfully
2024-04-16T10:30:13.678Z INFO  Connection closed";

    let config = Config::default();
    let compressor = Compressor::new(config);

    let result = compressor.compress("test", log_output, false);
    assert!(result.is_some());

    let compressed = result.expect("operation should succeed");
    assert!(compressed.compressed.len() < log_output.len());
}

#[test]
fn test_redaction() {
    let sensitive_output = r#"HTTP/1.1 200 OK
Content-Type: application/json
Authorization: Bearer secret-token-12345
X-API-Key: api-key-67890
X-Auth-Token: auth-token-abcdef123456
Set-Cookie: session_id=session-xyz789

{"data":"response","user_id":12345,"api_secret":"super-secret-key"}
{"data":"response","user_id":12346,"api_secret":"super-secret-key-2"}
{"data":"response","user_id":12347,"api_secret":"super-secret-key-3"}
{"data":"response","user_id":12348,"api_secret":"super-secret-key-4"}
{"data":"response","user_id":12349,"api_secret":"super-secret-key-5"}
{"data":"response","user_id":12350,"api_secret":"super-secret-key-6"}
{"data":"response","user_id":12351,"api_secret":"super-secret-key-7"}
{"data":"response","user_id":12352,"api_secret":"super-secret-key-8"}
{"data":"response","user_id":12353,"api_secret":"super-secret-key-9"}
{"data":"response","user_id":12354,"api_secret":"super-secret-key-10"}
{"data":"response","user_id":12355,"api_secret":"super-secret-key-11"}
{"data":"response","user_id":12356,"api_secret":"super-secret-key-12"}
{"data":"response","user_id":12357,"api_secret":"super-secret-key-13"}
{"data":"response","user_id":12358,"api_secret":"super-secret-key-14"}
{"data":"response","user_id":12359,"api_secret":"super-secret-key-15"}
{"data":"response","user_id":12360,"api_secret":"super-secret-key-16"}
{"data":"response","user_id":12361,"api_secret":"super-secret-key-17"}
{"data":"response","user_id":12362,"api_secret":"super-secret-key-18"}
{"data":"response","user_id":12363,"api_secret":"super-secret-key-19"}
{"data":"response","user_id":12364,"api_secret":"super-secret-key-20"}
{"data":"response","user_id":12365,"api_secret":"super-secret-key-21"}
{"data":"response","user_id":12366,"api_secret":"super-secret-key-22"}
{"data":"response","user_id":12367,"api_secret":"super-secret-key-23"}
{"data":"response","user_id":12368,"api_secret":"super-secret-key-24"}
{"data":"response","user_id":12369,"api_secret":"super-secret-key-25"}"#;

    let config = Config::default();
    let compressor = Compressor::new(config);

    let result = compressor.compress("curl", sensitive_output, false);
    assert!(result.is_some());

    let compressed = result.expect("operation should succeed");
    assert!(!compressed.compressed.is_empty());
    assert!(!compressed.compressed.contains("secret-token-12345"));
    assert!(!compressed.compressed.contains("super-secret-key"));
    assert!(compressed.redactions > 0);
}

#[test]
fn test_redaction_jwt_and_signing_key_shapes() {
    let canary = include_str!("fixtures/canary/jwt-shapes.txt");
    let result = choppa::sanitize_text(canary);

    assert!(!result.text.contains("CANARY-SIGNING-KEY"));
    assert!(!result.text.contains("CANARY-JWT-SECRET"));
    assert!(!result.text.contains("CANARY-QUOTED-SECRET"));
    assert!(
        !result
            .text
            .contains("Q0FOQVJZLVNJR05BVFVSRS1OT1QtQS1TRUNSRVQ")
    );
    assert!(result.report.kinds.contains_key("jwt"));
    assert!(result.report.kinds.contains_key("credential-assignment"));
}

#[test]
fn test_redaction_leaves_git_sha_and_plain_base64_alone() {
    let input = "commit 0123456789abcdef0123456789abcdef01234567\n\
                 blob SGVsbG8gd29ybGQhIFRoaXMgaXMgbm90IGEgc2VjcmV0Lg==\n\
                 payload eyJzb21lIGpzb24gYmxvYg==\n";
    let result = choppa::sanitize_text(input);

    assert_eq!(result.text, input);
    assert_eq!(result.report.count, 0);
}

#[test]
fn test_redaction_when_compression_disabled() {
    let output = "password=DO_NOT_RETURN_CANARY";
    let config = Config {
        mode: CompressionMode::Off,
        ..Config::default()
    };
    let compressor = Compressor::new(config);

    let result = compressor
        .compress("test", output, false)
        .expect("redaction should return a safe result");
    assert!(!result.compressed.contains("DO_NOT_RETURN_CANARY"));
    assert_eq!(result.filter_used, "redact");
    assert!(result.redactions >= 1);
}

#[test]
fn test_compression_disabled() {
    let output = "Some output";

    let config = Config {
        mode: CompressionMode::Off,
        ..Config::default()
    };
    let compressor = Compressor::new(config);

    let result = compressor.compress("test", output, false);
    assert!(result.is_none());
}

#[test]
fn test_short_output_not_compressed() {
    let short_output = "Short output";

    let config = Config::default();
    let compressor = Compressor::new(config);

    let result = compressor.compress("test", short_output, false);
    assert!(result.is_none());
}
