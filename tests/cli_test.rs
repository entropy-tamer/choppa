use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

fn binary_path() -> PathBuf {
    // The test binary does not always live in `target/debug/deps`: with a build
    // script in play cargo can place it under `target/debug/build/<pkg>/<hash>/out`.
    // Climb from the test binary until a directory holds the CLI itself.
    let exe = std::env::current_exe().expect("failed to get test binary path");
    for dir in exe.ancestors().skip(1) {
        let candidate = dir.join("choppa-cli");
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("failed to locate choppa-cli from {}", exe.display());
}

#[test]
fn test_cli_no_stats() {
    let docker_images = "REPOSITORY\tTAG\tIMAGE ID\tCREATED\tSIZE\nubuntu\tlatest\tabc123\t2 days ago\t65.4MB\nalpine\t3.14\tdef456\t1 week ago\t5.6MB";

    let mut child = Command::new(binary_path())
        .arg("docker images")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to start choppa-cli");

    {
        let stdin = child.stdin.as_mut().expect("Failed to open stdin");
        stdin
            .write_all(docker_images.as_bytes())
            .expect("Failed to write to stdin");
    }

    let output = child.wait_with_output().expect("Failed to read output");

    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).expect("Invalid UTF-8 in stdout");
    let stderr = String::from_utf8(output.stderr).expect("Invalid UTF-8 in stderr");

    // Should contain compressed output
    assert!(stdout.contains("ubuntu"));
    assert!(stdout.contains("alpine"));
    assert!(stdout.contains("2 images total"));

    // Should NOT contain stats in stderr
    assert!(!stderr.contains("[choppa] Compressed:"));
    assert!(!stderr.contains("ratio:"));
    assert!(!stderr.contains("filter:"));
}

#[test]
fn test_cli_with_stats() {
    let docker_images = "REPOSITORY\tTAG\tIMAGE ID\tCREATED\tSIZE\nubuntu\tlatest\tabc123\t2 days ago\t65.4MB\nalpine\t3.14\tdef456\t1 week ago\t5.6MB";

    let mut child = Command::new(binary_path())
        .arg("--stats")
        .arg("docker images")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to start choppa-cli");

    {
        let stdin = child.stdin.as_mut().expect("Failed to open stdin");
        stdin
            .write_all(docker_images.as_bytes())
            .expect("Failed to write to stdin");
    }

    let output = child.wait_with_output().expect("Failed to read output");

    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).expect("Invalid UTF-8 in stdout");
    let stderr = String::from_utf8(output.stderr).expect("Invalid UTF-8 in stderr");

    // Should contain compressed output
    assert!(stdout.contains("ubuntu"));
    assert!(stdout.contains("alpine"));
    assert!(stdout.contains("2 images total"));

    // Should contain stats in stderr
    assert!(stderr.contains("[choppa] Compressed:"));
    assert!(stderr.contains("ratio:"));
    assert!(stderr.contains("filter:"));
    assert!(stderr.contains("docker_images"));
}

#[test]
fn test_cli_no_compression_with_stats() {
    let no_match_output = "This is just some random text that doesn't match any filter patterns";

    let mut child = Command::new(binary_path())
        .arg("--stats")
        .arg("random command")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to start choppa-cli");

    {
        let stdin = child.stdin.as_mut().expect("Failed to open stdin");
        stdin
            .write_all(no_match_output.as_bytes())
            .expect("Failed to write to stdin");
    }

    let output = child.wait_with_output().expect("Failed to read output");

    assert!(output.status.success());

    let stdout = String::from_utf8(output.stdout).expect("Invalid UTF-8 in stdout");
    let stderr = String::from_utf8(output.stderr).expect("Invalid UTF-8 in stderr");

    // Should contain original output (no compression)
    assert_eq!(stdout.trim(), no_match_output.trim());

    // Should show no compression message
    assert!(stderr.contains("[choppa] No compression applied"));
}

#[test]
fn test_cli_help() {
    let output = Command::new(binary_path())
        .arg("--help")
        .output()
        .expect("Failed to run choppa-cli --help");

    assert!(output.status.success());

    let _stdout = String::from_utf8(output.stdout).expect("Invalid UTF-8 in stdout");
    let stderr = String::from_utf8(output.stderr).expect("Invalid UTF-8 in stderr");

    // Should contain help text (help goes to stderr)
    assert!(stderr.contains("Usage:"));
    assert!(stderr.contains("--stats"));
    assert!(stderr.contains("Show compression statistics to stderr"));
}

#[test]
fn test_cli_error_no_command() {
    let output = Command::new(binary_path())
        .arg("--stats")
        .output()
        .expect("Failed to run choppa-cli --stats");

    assert!(!output.status.success());

    let stderr = String::from_utf8(output.stderr).expect("Invalid UTF-8 in stderr");

    // Should show error message
    assert!(stderr.contains("Error: command required"));
}

fn run_cli(args: &[&str], input: &str) -> std::process::Output {
    let mut child = Command::new(binary_path())
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to start choppa-cli");
    {
        let stdin = child.stdin.as_mut().expect("Failed to open stdin");
        stdin
            .write_all(input.as_bytes())
            .expect("Failed to write to stdin");
    }
    child.wait_with_output().expect("Failed to read output")
}

#[test]
fn test_cli_json_returns_exact_bytes() {
    let docker_images = "REPOSITORY\tTAG\tIMAGE ID\tCREATED\tSIZE\nubuntu\tlatest\tabc123\t2 days ago\t65.4MB\nalpine\t3.14\tdef456\t1 week ago\t5.6MB";
    let output = run_cli(&["--json", "docker images"], docker_images);
    assert!(output.status.success());
    // No trailing LF: the human mode's println! is not part of this contract.
    assert_eq!(output.stdout.last(), Some(&b'}'));

    let payload: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("JSON mode must emit JSON");
    assert_eq!(payload["compressed"], true);
    assert_eq!(payload["original_size"], docker_images.len());
    assert_eq!(payload["filter"], "docker_images");

    // The human mode adds exactly one LF. Asserting the whole string is the
    // point: a substring assertion cannot see an appended newline.
    let human = run_cli(&["docker images"], docker_images);
    let human_text = String::from_utf8(human.stdout).expect("Invalid UTF-8 in stdout");
    let expected = human_text.strip_suffix('\n').expect("human mode adds LF");
    assert_eq!(payload["stdout"], expected);
}

#[test]
fn test_cli_json_declines_without_mutation() {
    let plain = "This is just some random text that doesn't match any filter patterns";
    let output = run_cli(&["--json", "random command"], plain);
    assert!(output.status.success());
    let payload: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("JSON mode must emit JSON");
    assert_eq!(payload["compressed"], false);
    assert_eq!(payload["stdout"], plain);
    assert_eq!(payload["filter"], "");
    assert_eq!(payload["original_size"], plain.len());
    assert_eq!(payload["compressed_size"], plain.len());
}

#[test]
fn test_cli_json_terminator_keeps_dash_flags_in_the_command() {
    let output = run_cli(
        &["--json", "--", "--stats docker images"],
        "nothing here matches a filter",
    );
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let payload: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("JSON mode must emit JSON");
    assert_eq!(
        payload["original_size"],
        "nothing here matches a filter".len()
    );
}

#[test]
fn test_cli_json_counts_decorative_glyphs() {
    let decorated = "check: ✓ done\n";
    let output = run_cli(&["--json", "plain command"], decorated);
    assert!(output.status.success());
    let payload: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("JSON mode must emit JSON");
    // The daemon reports this same number from compress_captured. A harness
    // fallback that reported zero would silently drop the homoglyph signal.
    assert_eq!(payload["stripped"], 1);
}
