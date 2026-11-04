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
