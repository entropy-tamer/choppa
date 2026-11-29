pub mod absence;
pub mod ansible;
pub mod apt;
pub mod argocd;
pub mod auto_detect;
pub mod aws;
pub mod azure;
pub mod binary;
pub mod brew;
pub mod bun;
pub mod cargo_build;
pub mod cargo_clippy;
pub mod cargo_test;
pub mod cmake_build;
pub mod composer;
pub mod coverage;
pub mod ctest;
pub mod docker_build;
pub mod docker_diff;
pub mod docker_history;
pub mod docker_images;
pub mod docker_inspect;
pub mod docker_logs;
pub mod docker_network;
pub mod docker_ps;
pub mod docker_pull;
pub mod docker_rmi;
pub mod docker_stats;
pub mod docker_system;
pub mod docker_top;
pub mod docker_volume;
pub mod eslint;
pub mod flux;
pub mod gcloud;
pub mod git_branch;
pub mod git_clone;
pub mod git_diff;
pub mod git_fetch;
pub mod git_log;
pub mod git_pull;
pub mod git_push;
pub mod git_stat;
pub mod git_status;
pub mod golangci_lint;
pub mod gpp_build;
pub mod helm;
pub mod json_compress;
pub mod kubectl;
pub mod kubectl_apply;
pub mod kubectl_describe;
pub mod kubectl_get;
pub mod log_pattern;
pub mod manifest;
pub mod mypy;
pub mod node_test;
pub mod npm_install;
pub mod npm_list;
pub mod npm_test;
pub mod opentofu_plan_json;
pub mod pip;
pub mod pnpm;
pub mod poetry;
pub mod progress;
pub mod pytest;
pub mod redact;
pub mod rspec;
pub mod rubocop;
pub mod ruff;
pub mod rustc;
pub mod sanity_guards;
pub mod shellcheck;
pub mod terraform;
pub mod terraform_apply;
pub mod terraform_init;
pub mod terraform_plan;
pub mod tsc;
pub mod vitest;
pub mod woodpecker;
pub mod yarn;

use crate::config::CommandCompressionConfig;

#[must_use]
pub fn compress(
    command: &str,
    output: &str,
    is_stderr: bool,
    config: &CommandCompressionConfig,
) -> Option<(String, String)> {
    if output.is_empty() {
        return None;
    }

    // Binary bytes are not a text compression problem. A grep that matches a
    // shared object arrives here with NULs and lossy-decoded runs; the first
    // thing the model needs is an offset-addressed view, not first-five/last-five.
    let why = binary::reasons(output.as_bytes());
    if !why.is_empty() {
        return Some((
            binary::render(output.as_bytes(), command, 0, &why),
            binary::FILTER_NAME.to_string(),
        ));
    }

    // Try command-specific filters first
    if let Some(result) = apply_command_filter(command, output, is_stderr, config) {
        // Guard against empty strings from command-specific filters
        if result.0.is_empty() {
            return None;
        }
        // An absence claim has to be earned by the payload it came from.
        //
        // "no problems" says two very different things depending on whether
        // the filter understood the run or merely failed to parse it, and the
        // model cannot tell them apart. Declining is strictly better than
        // emitting an unearned one: the caller gets the raw text, which is
        // longer and honest, and the filter name becomes absent rather than
        // confidently wrong. See `filters::absence`.
        if absence::is_absence_claim(&result.0) && !absence::claim_is_earned(output) {
            return None;
        }
        // If the filter shortened the payload without saying so, say so here.
        // The absence gate above runs first on purpose: it reads `result.0`, and
        // appending a notice first could change what that gate sees.
        return Some((manifest::annotate(output, &result.0), result.1));
    }

    // Fall back to auto-detection
    auto_detect::compress(output, is_stderr)
        .filter(|compressed| !compressed.is_empty())
        .map(|compressed| (compressed, "auto_detect".to_string()))
}

/// Does this command line *run* `prefix` as a program?
///
/// The obvious test — `command.starts_with("cargo")` — silently fails on every
/// command that does setup first. `touch src/*.rs && cargo build` does not
/// start with "cargo", so the whole line fell through to `auto_detect`, and a
/// build log carrying 26 distinct rustc warnings came out as a first-five /
/// last-five window with every warning in it discarded. Compression "worked";
/// the filter simply never ran.
///
/// Splitting on the shell operators and testing each segment's first word
/// matches how the line actually executes. A false positive here is cheap: a
/// filter that does not recognise the output returns `None`, and dispatch
/// falls through to `auto_detect` exactly as before.
///
/// It also has to know how a shell *launches* a program, not just what the
/// segment contains. `sudo cargo build`, `time cargo build`,
/// `env FOO=1 cargo build` and `(cargo build)` all run cargo, and all four
/// used to reach `auto_detect` with every rustc warning intact. See
/// `segments()` for the wrapper handling.
#[must_use]
pub fn has_program(command_lower: &str, prefix: &str) -> bool {
    segments(command_lower)
        .iter()
        .any(|seg| seg.first().is_some_and(|tok| program_name(tok) == prefix))
}

/// The arguments given to `prefix`, if it runs in this line.
///
/// Subcommand dispatch used to test `command.contains("status")` against the
/// whole line, so a word in an *argument* chose the filter: `git log --grep
/// status` selected `git_status`, that filter declined a log payload, and a
/// 339-byte log that compresses to 119 B reached the model uncompressed. The
/// subcommand has to be read out of the segment that actually runs the
/// program.
#[must_use]
pub fn program_args(command_lower: &str, prefix: &str) -> Option<String> {
    segments(command_lower)
        .into_iter()
        .find(|seg| seg.first().is_some_and(|tok| program_name(tok) == prefix))
        .map(|seg| seg[1..].join(" "))
}

/// Does `prefix` run here with `sub` as its subcommand?
///
/// The subcommand is the first non-flag argument of the segment, which is how
/// git, npm, cargo, kubectl and terraform all parse. Scanning every argument
/// looked equivalent and is not: in `git log --grep status` the token `status`
/// is the *value* of an option, and matching it sent the git_log payload to
/// git_status, which declined it, and a 339-byte log that compresses to 119 B
/// reached the model uncompressed.
#[must_use]
pub fn has_subcommand(command_lower: &str, prefix: &str, sub: &str) -> bool {
    program_args(command_lower, prefix)
        .is_some_and(|args| first_positional(&args).as_deref() == Some(sub))
}

/// Like [`has_subcommand`] but also matches the second positional.
///
/// Needed for the two-level families where the first token is a namespace:
/// `docker compose ps` is `compose` then `ps`, `aws s3 ls` is `s3` then `ls`,
/// `az vm list` is `vm` then `list`. Matching either position keeps those
/// working without re-introducing the scan-the-whole-args bug, because the
/// candidates are still only the leading positions rather than every token.
#[must_use]
pub fn has_subcommand_deep(command_lower: &str, prefix: &str, sub: &str) -> bool {
    program_args(command_lower, prefix)
        .is_some_and(|args| positional_args(&args).take(2).any(|pos| pos == sub))
}

/// First argument that is not a flag and not the value of a preceding flag.
fn first_positional(args: &str) -> Option<String> {
    positional_args(args).next()
}

/// The positional arguments of a segment, skipping flags.
///
/// An argument starting with `-` is a flag. A bare token after a flag that
/// takes a value is that flag's value (`--grep status`), and treating it as
/// positional is what let a search term masquerade as a subcommand.
fn positional_args(args: &str) -> impl Iterator<Item = String> + '_ {
    let mut expect_value = false;
    args.split_whitespace()
        .filter_map(move |tok| {
            if expect_value {
                expect_value = false;
                return None;
            }
            if tok.starts_with('-') {
                if takes_value(tok, tok) {
                    expect_value = true;
                }
                return None;
            }
            Some(tok.to_string())
        })
        .filter(|t| !t.contains('='))
}

/// Last path component of a program token.
///
/// `has_program` has to match `/usr/bin/cargo` as `cargo`, the way a shell
/// resolves PATH. The previous implementation used `trim_start_matches('/')`,
/// which handles `/cargo` but not `/usr/bin/cargo`.
fn program_name(token: &str) -> &str {
    token.rsplit('/').next().unwrap_or(token)
}

/// Tokens that invoke another command rather than being the command itself.
///
/// `sudo` and friends are the ones that actually show up: an agent that
/// installs packages or writes outside `$HOME` prefixes them routinely, and
/// every filter silently vanished for those calls.
const WRAPPERS: &[&str] = &[
    "sudo", "doas", "time", "nohup", "nice", "ionice", "stdbuf", "timeout", "command", "exec",
    "xargs", "unbuffer", "setsid", "script", "watch", "env", "builtin", "eval", "then", "do",
    "else", "else", "fi", "!", "{",
];

/// Split a command line into per-invocation token vectors.
///
/// Handles, in order: shell operators as segment separators; grouping
/// punctuation around a segment; leading `VAR=value` assignments; and wrapper
/// commands, which may nest (`sudo -u root env FOO=1 cargo build`).
fn segments(command_lower: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for raw in split_segments(command_lower) {
        let tokens: Vec<String> = raw
            .split_whitespace()
            .map(|t| {
                t.trim_matches(|c| matches!(c, '(' | ')' | '{' | '}' | '`' | '"' | '\''))
                    .to_string()
            })
            .filter(|t| !t.is_empty())
            .collect();
        let Some(program) = strip_wrappers(&tokens) else {
            continue;
        };
        let rest = strip_assignments(&tokens[program..]);
        if rest.is_empty() {
            continue;
        }
        out.push(rest.to_vec());
    }
    out
}

/// Index of the first token that is the command being invoked, or `None`.
fn strip_wrappers(tokens: &[String]) -> Option<usize> {
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i].as_str();
        if tok.contains('=') && !tok.starts_with('-') {
            // VAR=value assignment: consumed by the shell, not a command.
            i += 1;
            continue;
        }
        if WRAPPERS.contains(&tok) {
            i += 1;
            // `timeout` takes a bare duration operand before the command
            // (`timeout 300 cargo build`).
            if tok == "timeout" && i < tokens.len() && !tokens[i].starts_with('-') {
                i += 1;
            }
            while i < tokens.len() && tokens[i].starts_with('-') {
                if takes_value(tok, &tokens[i]) {
                    i += 1;
                }
                i += 1;
            }
            continue;
        }
        return Some(i);
    }
    None
}

/// Long options that take a separate value token.
///
/// Heuristic by necessity: `--grep=status` is self-describing, but `--grep
/// status` is not, and a long option table can never be complete. The set is
/// the options that appear in real agent command lines often enough that
/// misreading one changes which filter is selected. The cost of an omission is
/// a hijack risk, not a crash, and it is the same risk the whole-line
/// `contains` check had.
const VALUE_LONG_OPTS: &[&str] = &[
    "--grep",
    "--tail",
    "--since",
    "--until",
    "--after",
    "--before",
    "--max",
    "--lines",
    "--filter",
    "--output",
    "--name",
    "--context",
    "--user",
    "--group",
    "--chdir",
    "--config",
    "--format",
    "--message",
    "--file",
    "--path",
    "--depth",
    "--limit",
    "--count",
];

/// Does `opt`, as an option of `wrapper`, consume the next token as a value?
///
/// Per-wrapper on purpose. One shared table for a family of unrelated programs
/// is where this class of bug comes from: `sudo -n` is a boolean while
/// `nice -n 10` takes a value, and a single table made `sudo -n cargo build`
/// skip past `cargo` and lose the program entirely.
fn takes_value(wrapper: &str, opt: &str) -> bool {
    if VALUE_LONG_OPTS.contains(&opt) {
        return true;
    }
    match wrapper {
        "sudo" | "doas" => matches!(opt, "-u" | "-g" | "-U" | "-C" | "-p"),
        "nice" | "ionice" => matches!(opt, "-n" | "-c"),
        "timeout" => matches!(opt, "-k" | "-s" | "--signal"),
        "stdbuf" => matches!(opt, "-i" | "-o" | "-e"),
        "xargs" | "setsid" | "unbuffer" | "script" => matches!(opt, "-n" | "-a"),
        _ => false,
    }
}

/// Drop `VAR=value` prefixes from an already-located command.
fn strip_assignments(tokens: &[String]) -> &[String] {
    let mut i = 0;
    while i < tokens.len() - 1 && tokens[i].contains('=') && !tokens[i].starts_with('-') {
        i += 1;
    }
    &tokens[i..]
}

/// Split on the shell operators that start a new command.
///
/// `&` is a separator as well as a background operator, and it must be split
/// from `&&` first or `&&` would leave a stray `&` on the following token.
fn split_segments(command_lower: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let bytes: Vec<char> = command_lower.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        let two: String = bytes[i..(i + 2).min(bytes.len())].iter().collect();
        if two == "&&" || two == "||" {
            parts.push(std::mem::take(&mut cur));
            i += 2;
        } else if matches!(c, ';' | '|' | '\n' | '&') {
            parts.push(std::mem::take(&mut cur));
            i += 1;
        } else {
            cur.push(c);
            i += 1;
        }
    }
    parts.push(cur);
    parts.into_iter().filter(|p| !p.trim().is_empty()).collect()
}

fn apply_command_filter(
    command: &str,
    output: &str,
    is_stderr: bool,
    config: &CommandCompressionConfig,
) -> Option<(String, String)> {
    let command_lower = command.to_lowercase();

    // Check for custom filters
    for custom_filter in &config.custom_filters {
        if command_lower.contains(custom_filter) {
            // Custom filter bodies are not implemented. Dispatch continues to
            // the command-specific and auto-detect paths rather than silently
            // claiming a custom filter ran.
        }
    }

    // Woodpecker results are captured tool output, not a shell pipeline. The
    // command label is `woodpecker <verb>`; decline here falls through to the
    // generic path exactly as any other filter declining would.
    if has_program(&command_lower, "woodpecker")
        && let Some(compressed) = woodpecker::compress(output, is_stderr)
    {
        return Some((compressed, woodpecker::FILTER_NAME.to_string()));
    }

    // Command-specific filters
    if has_program(&command_lower, "git") {
        if has_subcommand(&command_lower, "git", "status") {
            return git_status::compress(output, is_stderr).map(|c| (c, "git_status".to_string()));
        }
        if has_subcommand(&command_lower, "git", "log") {
            return git_log::compress(output, is_stderr).map(|c| (c, "git_log".to_string()));
        }
        if has_subcommand(&command_lower, "git", "diff") {
            return git_diff::compress(output, is_stderr).map(|c| (c, "git_diff".to_string()));
        }
        if has_subcommand(&command_lower, "git", "branch") {
            return git_branch::compress(output, is_stderr).map(|c| (c, "git_branch".to_string()));
        }
        if has_subcommand(&command_lower, "git", "clone") {
            return git_clone::compress(output, is_stderr).map(|c| (c, "git_clone".to_string()));
        }
        if has_subcommand(&command_lower, "git", "fetch") {
            return git_fetch::compress(output, is_stderr).map(|c| (c, "git_fetch".to_string()));
        }
        if has_subcommand(&command_lower, "git", "pull") {
            return git_pull::compress(output, is_stderr).map(|c| (c, "git_pull".to_string()));
        }
        if has_subcommand(&command_lower, "git", "push") {
            return git_push::compress(output, is_stderr).map(|c| (c, "git_push".to_string()));
        }
        if has_subcommand(&command_lower, "git", "stat") {
            return git_stat::compress(output, is_stderr).map(|c| (c, "git_stat".to_string()));
        }
    }

    if has_program(&command_lower, "docker") {
        if has_subcommand_deep(&command_lower, "docker", "ps") {
            return docker_ps::compress(output, is_stderr).map(|c| (c, "docker_ps".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "images") {
            return docker_images::compress(output, is_stderr)
                .map(|c| (c, "docker_images".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "build") {
            return docker_build::compress(output, is_stderr)
                .map(|c| (c, "docker_build".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "logs") {
            return docker_logs::compress(output, is_stderr)
                .map(|c| (c, "docker_logs".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "pull") {
            return docker_pull::compress(output, is_stderr)
                .map(|c| (c, "docker_pull".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "rmi") {
            return docker_rmi::compress(output, is_stderr).map(|c| (c, "docker_rmi".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "diff") {
            return docker_diff::compress(output, is_stderr)
                .map(|c| (c, "docker_diff".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "history") {
            return docker_history::compress(output, is_stderr)
                .map(|c| (c, "docker_history".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "inspect") {
            return docker_inspect::compress(output, is_stderr)
                .map(|c| (c, "docker_inspect".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "network") {
            return docker_network::compress(output, is_stderr)
                .map(|c| (c, "docker_network".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "stats") {
            return docker_stats::compress(output, is_stderr)
                .map(|c| (c, "docker_stats".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "system") {
            return docker_system::compress(output, is_stderr)
                .map(|c| (c, "docker_system".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "top") {
            return docker_top::compress(output, is_stderr).map(|c| (c, "docker_top".to_string()));
        }
        if has_subcommand_deep(&command_lower, "docker", "volume") {
            return docker_volume::compress(output, is_stderr)
                .map(|c| (c, "docker_volume".to_string()));
        }
    }

    // Test runners, matched anywhere in the command and ahead of every
    // package-manager branch. See 24830cb, fb25596, f426b4b, a31700d.
    if command_lower.contains("vitest") {
        return vitest::compress(output, is_stderr).map(|c| (c, "vitest".to_string()));
    }
    if command_lower.contains("pytest") {
        return pytest::compress(output, is_stderr).map(|c| (c, "pytest".to_string()));
    }
    // `node --test` is Node's built-in runner, and it is what `packages/tui`
    // uses for its 44 test files. Matching on the program rather than a bare
    // `contains("node")` matters: `has_program` splits compound commands, so
    // `touch x && node --test` is routed here the same way a leading `node`
    // is. A `contains` would also capture `node build.js` and hand arbitrary
    // script output to a test-runner filter.
    if has_program(&command_lower, "node") && command_lower.contains("--test") {
        return node_test::compress(output, is_stderr).map(|c| (c, "node_test".to_string()));
    }

    if has_program(&command_lower, "npm") {
        if has_subcommand(&command_lower, "npm", "install")
            || has_subcommand(&command_lower, "npm", "i")
        {
            return npm_install::compress(output, is_stderr)
                .map(|c| (c, "npm_install".to_string()));
        }
        // `npm ls` is the standard spelling; `npm list` is the alias almost
        // nobody types. Matching only the alias meant a real dependency-tree
        // error — `npm error code ELSPROBLEMS` — fell through to auto_detect
        // and was truncated away by the generic first/last window.
        if has_subcommand(&command_lower, "npm", "list")
            || has_subcommand(&command_lower, "npm", "ls")
        {
            return npm_list::compress(output, is_stderr).map(|c| (c, "npm_list".to_string()));
        }
        if has_subcommand(&command_lower, "npm", "test") {
            // `npm test` in a vitest project runs vitest but names no runner.
            for (name, run) in [
                (
                    "vitest",
                    vitest::compress as fn(&str, bool) -> Option<String>,
                ),
                (
                    "pytest",
                    pytest::compress as fn(&str, bool) -> Option<String>,
                ),
            ] {
                if let Some(result) = run(output, is_stderr) {
                    return Some((result, name.to_string()));
                }
            }
            return npm_test::compress(output, is_stderr).map(|c| (c, "npm_test".to_string()));
        }
    }

    if has_program(&command_lower, "cargo") {
        if has_subcommand(&command_lower, "cargo", "build") {
            return cargo_build::compress(output, is_stderr)
                .map(|c| (c, "cargo_build".to_string()));
        }
        if has_subcommand(&command_lower, "cargo", "clippy") {
            return cargo_clippy::compress(output, is_stderr)
                .map(|c| (c, "cargo_clippy".to_string()));
        }
        if has_subcommand(&command_lower, "cargo", "test") {
            return cargo_test::compress(output, is_stderr).map(|c| (c, "cargo_test".to_string()));
        }
    }

    if has_program(&command_lower, "kubectl") {
        if has_subcommand_deep(&command_lower, "kubectl", "apply") {
            return kubectl_apply::compress(output, is_stderr)
                .map(|c| (c, "kubectl_apply".to_string()));
        }
        if has_subcommand_deep(&command_lower, "kubectl", "describe") {
            return kubectl_describe::compress(output, is_stderr)
                .map(|c| (c, "kubectl_describe".to_string()));
        }
        if has_subcommand_deep(&command_lower, "kubectl", "get") {
            return kubectl_get::compress(output, is_stderr)
                .map(|c| (c, "kubectl_get".to_string()));
        }
        return kubectl::compress(output, is_stderr).map(|c| (c, "kubectl".to_string()));
    }

    if has_program(&command_lower, "terraform") {
        if has_subcommand(&command_lower, "terraform", "apply") {
            return terraform_apply::compress(output, is_stderr)
                .map(|c| (c, "terraform_apply".to_string()));
        }
        if has_subcommand(&command_lower, "terraform", "init") {
            return terraform_init::compress(output, is_stderr)
                .map(|c| (c, "terraform_init".to_string()));
        }
        if has_subcommand(&command_lower, "terraform", "plan") {
            return terraform_plan::compress(output, is_stderr)
                .map(|c| (c, "terraform_plan".to_string()));
        }
        return terraform::compress(output, is_stderr).map(|c| (c, "terraform".to_string()));
    }

    // ansible. `has_program` compares the *whole* program token, so
    // `ansible-playbook` needs its own arm -- matching on "ansible" alone
    // would not reach it, and the alternative (`contains("ansible")`) is the
    // bare-substring dispatch the 2026-09-26 audit already caught once.
    if has_program(&command_lower, "ansible")
        || has_program(&command_lower, "ansible-playbook")
        || has_program(&command_lower, "ansible-galaxy")
        || has_program(&command_lower, "ansible-vault")
        || has_program(&command_lower, "ansible-lint")
        || has_program(&command_lower, "molecule")
    {
        return ansible::compress(output, is_stderr).map(|c| (c, ansible::FILTER_NAME.to_string()));
    }

    if has_program(&command_lower, "rspec") {
        return rspec::compress(output, is_stderr).map(|c| (c, "rspec".to_string()));
    }
    if has_program(&command_lower, "rubocop") {
        return rubocop::compress(output, is_stderr).map(|c| (c, "rubocop".to_string()));
    }
    if has_program(&command_lower, "ruff") {
        return ruff::compress(output, is_stderr).map(|c| (c, "ruff".to_string()));
    }
    if has_program(&command_lower, "mypy") {
        return mypy::compress(output, is_stderr).map(|c| (c, "mypy".to_string()));
    }
    if has_program(&command_lower, "eslint") {
        return eslint::compress(output, is_stderr).map(|c| (c, "eslint".to_string()));
    }
    if has_program(&command_lower, "tsc") {
        return tsc::compress(output, is_stderr).map(|c| (c, "tsc".to_string()));
    }
    if has_program(&command_lower, "golangci-lint") {
        return golangci_lint::compress(output, is_stderr)
            .map(|c| (c, "golangci_lint".to_string()));
    }
    if has_program(&command_lower, "pip") {
        if has_subcommand(&command_lower, "pip", "install") {
            return pip::compress_install(output, is_stderr)
                .map(|c| (c, "pip_install".to_string()));
        }
        if has_subcommand(&command_lower, "pip", "list") {
            return pip::compress_list(output, is_stderr).map(|c| (c, "pip_list".to_string()));
        }
    }
    if has_program(&command_lower, "yarn") {
        return yarn::compress(output, is_stderr).map(|c| (c, "yarn".to_string()));
    }
    if has_program(&command_lower, "pnpm") {
        return pnpm::compress(output, is_stderr).map(|c| (c, "pnpm".to_string()));
    }
    if has_program(&command_lower, "bun") {
        return bun::compress(output, is_stderr).map(|c| (c, "bun".to_string()));
    }
    if has_program(&command_lower, "poetry") {
        if has_subcommand(&command_lower, "poetry", "install")
            || has_subcommand(&command_lower, "poetry", "add")
            || has_subcommand(&command_lower, "poetry", "update")
        {
            return poetry::compress_install(output, is_stderr)
                .map(|c| (c, "poetry_install".to_string()));
        }
        if has_subcommand(&command_lower, "poetry", "show") {
            return poetry::compress_show(output, is_stderr)
                .map(|c| (c, "poetry_show".to_string()));
        }
    }
    if has_program(&command_lower, "composer") {
        return composer::compress(output, is_stderr).map(|c| (c, "composer".to_string()));
    }
    if has_program(&command_lower, "brew") {
        return brew::compress(output, is_stderr).map(|c| (c, "brew".to_string()));
    }
    if has_program(&command_lower, "apt") {
        return apt::compress(output, is_stderr).map(|c| (c, "apt".to_string()));
    }
    if has_program(&command_lower, "aws") {
        if has_subcommand_deep(&command_lower, "aws", "s3")
            && has_subcommand_deep(&command_lower, "aws", "ls")
        {
            return aws::compress_s3_ls(output, is_stderr).map(|c| (c, "aws_s3_ls".to_string()));
        }
        if has_subcommand_deep(&command_lower, "aws", "ec2")
            && has_subcommand_deep(&command_lower, "aws", "describe-instances")
        {
            return aws::compress_ec2_describe(output, is_stderr)
                .map(|c| (c, "aws_ec2_describe".to_string()));
        }
        if has_subcommand_deep(&command_lower, "aws", "logs") {
            return aws::compress_logs(output, is_stderr).map(|c| (c, "aws_logs".to_string()));
        }
        return aws::compress_generic(output, is_stderr).map(|c| (c, "aws".to_string()));
    }
    if has_program(&command_lower, "gcloud") {
        if command_lower.contains("compute")
            && command_lower.contains("instances")
            && command_lower.contains("list")
        {
            return gcloud::compress_instances_list(output, is_stderr)
                .map(|c| (c, "gcloud_instances_list".to_string()));
        }
        return gcloud::compress_generic(output, is_stderr).map(|c| (c, "gcloud".to_string()));
    }
    if has_program(&command_lower, "helm") {
        if has_subcommand(&command_lower, "helm", "install")
            || has_subcommand(&command_lower, "helm", "upgrade")
        {
            return helm::compress_install(output, is_stderr)
                .map(|c| (c, "helm_install".to_string()));
        }
        if has_subcommand(&command_lower, "helm", "list") {
            return helm::compress_list(output, is_stderr).map(|c| (c, "helm_list".to_string()));
        }
    }
    if has_program(&command_lower, "argocd") && has_subcommand(&command_lower, "argocd", "app") {
        if has_subcommand(&command_lower, "argocd", "list") {
            return argocd::compress_app_list(output, is_stderr)
                .map(|c| (c, "argocd_app_list".to_string()));
        }
        if has_subcommand(&command_lower, "argocd", "sync") {
            return argocd::compress_app_sync(output, is_stderr)
                .map(|c| (c, "argocd_app_sync".to_string()));
        }
        if has_subcommand(&command_lower, "argocd", "get") {
            return argocd::compress_app_get(output, is_stderr)
                .map(|c| (c, "argocd_app_get".to_string()));
        }
    }
    if has_program(&command_lower, "flux") {
        if has_subcommand(&command_lower, "flux", "get") {
            return flux::compress_get(output, is_stderr).map(|c| (c, "flux_get".to_string()));
        }
        if has_subcommand(&command_lower, "flux", "reconcile") {
            return flux::compress_reconcile(output, is_stderr)
                .map(|c| (c, "flux_reconcile".to_string()));
        }
    }
    if has_program(&command_lower, "az") {
        if has_subcommand_deep(&command_lower, "az", "vm")
            && has_subcommand_deep(&command_lower, "az", "list")
        {
            return azure::compress_vm_list(output, is_stderr)
                .map(|c| (c, "azure_vm_list".to_string()));
        }
        if has_subcommand_deep(&command_lower, "az", "resource")
            && has_subcommand_deep(&command_lower, "az", "list")
        {
            return azure::compress_resource_list(output, is_stderr)
                .map(|c| (c, "azure_resource_list".to_string()));
        }
        return azure::compress_generic(output, is_stderr).map(|c| (c, "azure".to_string()));
    }

    // g++ / gcc / clang / gpp
    if has_program(&command_lower, "g++")
        || has_program(&command_lower, "gcc")
        || has_program(&command_lower, "clang")
        || has_program(&command_lower, "clang++")
    {
        return gpp_build::compress(output, is_stderr).map(|c| (c, "gpp_build".to_string()));
    }

    // shellcheck
    if has_program(&command_lower, "shellcheck") {
        return shellcheck::compress(output, is_stderr).map(|c| (c, "shellcheck".to_string()));
    }

    // ctest
    if has_program(&command_lower, "ctest") {
        return ctest::compress(output, is_stderr).map(|c| (c, "ctest".to_string()));
    }

    // cmake --build
    if has_program(&command_lower, "cmake") && command_lower.contains("--build") {
        return cmake_build::compress(output, is_stderr).map(|c| (c, "cmake_build".to_string()));
    }

    None
}
