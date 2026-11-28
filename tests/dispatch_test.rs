//! Dispatch tests.
//!
//! These do not test what any filter *does* with its payload. They test which
//! filter dispatch *selects* for a given command line — the layer where both
//! bugs found on 2026-09-27 lived, and the layer no test covered.
//!
//! The first is subcommand hijacking: subcommand matching used to be
//! `command.contains("status")` over the whole line, so `git log --grep status`
//! selected `git_status`, that filter declined a log payload, and a 339-byte
//! log that compresses to 119 B reached the model uncompressed.
//!
//! The second is invocation form: `has_program` matched a segment's first
//! token, so `sudo cargo build`, `time cargo build`, `env FOO=1 cargo build`,
//! `nohup cargo build` and `(cargo build)` all reached `auto_detect` with every
//! rustc warning intact. That is the same defect as the `starts_with` bug the
//! 2026-09-26 audit fixed, one layer over: that fix handled command *structure*
//! and not command *invocation form*.

use choppa::filters::{has_program, has_subcommand, has_subcommand_deep, program_args};
use choppa::{Compressor, Config};

/// Dispatch used to drop these on the floor entirely.
#[test]
fn wrappers_do_not_hide_the_program() {
    for cmd in [
        "cargo build",
        "sudo cargo build",
        "sudo -n cargo build",
        "sudo -u kade cargo build",
        "time cargo build",
        "env FOO=1 cargo build",
        "env FOO=1 BAR=2 cargo build",
        "sudo -n -u kade env FOO=1 cargo build",
        "nohup cargo build",
        "nice -n 10 cargo build",
        "timeout 300 cargo build",
        "stdbuf -oL cargo build",
        "(cargo build)",
        "{ cargo build; }",
        "cargo build &",
        "cd /x && cargo build",
        "cargo build 2>&1 | tee log",
        "FOO=bar cargo build",
    ] {
        assert!(has_program(cmd, "cargo"), "should find cargo in: {cmd}");
    }
}

/// The word-boundary property that made `is_program` necessary: a longer
/// program name must not match a shorter prefix.
#[test]
fn similar_program_names_do_not_match() {
    assert!(!has_program("cargoctl build", "cargo"));
    assert!(!has_program("cargo-watch -x", "cargo"));
    assert!(!has_program("npmls", "npm"));
    assert!(!has_program("mygit status", "git"));
    assert!(has_program("/usr/bin/cargo build", "cargo"));
}

/// A subcommand must be a positional argument, never the value of a flag.
///
/// This is the regression that shipped: `status` is a *value* in
/// `git log --grep status`, and matching it hijacked the filter.
#[test]
fn a_flag_value_is_not_a_subcommand() {
    assert!(has_subcommand("git status", "git", "status"));
    assert!(has_subcommand("git --no-pager status", "git", "status"));
    assert!(!has_subcommand("git log --grep status", "git", "status"));
    assert!(!has_subcommand("git log --grep=status", "git", "status"));
    assert!(!has_subcommand(
        "git commit -m 'fix the status bar'",
        "git",
        "status"
    ));
    assert!(has_subcommand("git log --grep status", "git", "log"));
    assert!(has_subcommand("git log -S diff --oneline", "git", "log"));
    assert!(has_subcommand("git status --short", "git", "status"));
    assert!(!has_subcommand("git show --stat", "git", "stat"));
}

/// Two-level families: `docker compose ps` is `compose` then `ps`.
#[test]
fn two_level_families_match_either_leading_position() {
    assert!(has_subcommand_deep("docker compose ps", "docker", "ps"));
    assert!(has_subcommand_deep(
        "docker compose ps",
        "docker",
        "compose"
    ));
    assert!(has_subcommand_deep("docker ps", "docker", "ps"));
    assert!(has_subcommand_deep("aws s3 ls bucket", "aws", "ls"));
    assert!(has_subcommand_deep(
        "aws ec2 describe-instances",
        "aws",
        "describe-instances"
    ));
    assert!(has_subcommand_deep("az vm list", "az", "list"));
    // ...but a flag value still cannot impersonate a verb.
    assert!(!has_subcommand_deep(
        "docker logs --tail status",
        "docker",
        "status"
    ));
}

/// Arguments are read out of the segment that runs the program, so a second
/// invocation on the same line does not leak its arguments into the first.
#[test]
fn program_args_are_segment_scoped() {
    assert_eq!(
        program_args("git log --oneline; npm install", "git").as_deref(),
        Some("log --oneline")
    );
    assert_eq!(
        program_args("npm install; git log", "git").as_deref(),
        Some("log")
    );
    assert_eq!(
        program_args("sudo git log -n 5", "git").as_deref(),
        Some("log -n 5")
    );
    assert_eq!(program_args("git status", "nonexistent-tool"), None);
}

/// Guards the specific regressions end to end at the selector level.
#[test]
fn regression_git_log_grep_status() {
    // Was: git_status selected, declined, and the payload passed through raw.
    assert!(has_program("git log --grep status", "git"));
    assert!(has_subcommand("git log --grep status", "git", "log"));
    assert!(!has_subcommand("git log --grep status", "git", "status"));
}

#[test]
fn regression_sudo_cargo_build() {
    assert!(has_program("sudo cargo build", "cargo"));
    assert_eq!(
        program_args("sudo cargo build", "cargo").as_deref(),
        Some("build")
    );
    assert!(has_subcommand("sudo cargo build", "cargo", "build"));
}

/// A scrubber reached through the fallback is still a scrubber. The real
/// capture arrived through `ssh`, so a filter keyed on `nsys` would never see
/// it; the assert is on the result, not on the selector helper.
#[test]
fn progress_fixture_is_reached_through_ssh_and_bare_command() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/nsys-export-events-from-session.txt");
    let raw = std::fs::read_to_string(path).expect("fixture");
    let compressor = Compressor::new(Config::default());
    for command in [
        "ssh mesh-host 'nsys export --type=sqlite -o /x/trace.sqlite /x/trace.nsys-rep'",
        "nsys export --type=sqlite -o /x/trace.sqlite /x/trace.nsys-rep",
    ] {
        let result = compressor
            .compress(command, &raw, false)
            .unwrap_or_else(|| panic!("no compression for {command}"));
        assert_eq!(result.filter_used, "auto_detect", "{command}");
        assert!(result.compressed.contains("100%"), "{command}");
        assert!(result.compressed.len() * 2 < raw.len(), "{command}");
    }
}
