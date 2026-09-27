pub mod apt;
pub mod argocd;
pub mod auto_detect;
pub mod aws;
pub mod azure;
pub mod brew;
pub mod bun;
pub mod cargo_build;
pub mod cargo_clippy;
pub mod cargo_test;
pub mod cmake_build;
pub mod composer;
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
pub mod mypy;
pub mod node_test;
pub mod npm_install;
pub mod npm_list;
pub mod npm_test;
pub mod pip;
pub mod pnpm;
pub mod poetry;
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

    // Try command-specific filters first
    if let Some(result) = apply_command_filter(command, output, is_stderr, config) {
        // Guard against empty strings from command-specific filters
        if result.0.is_empty() {
            return None;
        }
        return Some(result);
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
#[must_use]
pub fn has_program(command_lower: &str, prefix: &str) -> bool {
    command_lower
        .split([';', '|', '\n'])
        .flat_map(|seg| seg.split("&&").chain(seg.split("||")))
        .map(str::trim)
        .any(|seg| is_program(seg, prefix))
}

/// Does this segment run `prefix` as its first word?
///
/// A bare `starts_with` matches `cargoctl` when asked about `cargo`, which would
/// route an unrelated tool's output to the cargo filter. The match is on the
/// first *token*, so the boundary is a word boundary.
fn is_program(segment: &str, prefix: &str) -> bool {
    let first = segment
        .split([' ', '\t'])
        .next()
        .unwrap_or(segment)
        .trim_start_matches('/');
    first == prefix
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

    // Command-specific filters
    if has_program(&command_lower, "git") {
        if command_lower.contains("status") {
            return git_status::compress(output, is_stderr).map(|c| (c, "git_status".to_string()));
        }
        if command_lower.contains("log") {
            return git_log::compress(output, is_stderr).map(|c| (c, "git_log".to_string()));
        }
        if command_lower.contains("diff") {
            return git_diff::compress(output, is_stderr).map(|c| (c, "git_diff".to_string()));
        }
        if command_lower.contains("branch") {
            return git_branch::compress(output, is_stderr).map(|c| (c, "git_branch".to_string()));
        }
        if command_lower.contains("clone") {
            return git_clone::compress(output, is_stderr).map(|c| (c, "git_clone".to_string()));
        }
        if command_lower.contains("fetch") {
            return git_fetch::compress(output, is_stderr).map(|c| (c, "git_fetch".to_string()));
        }
        if command_lower.contains("pull") {
            return git_pull::compress(output, is_stderr).map(|c| (c, "git_pull".to_string()));
        }
        if command_lower.contains("push") {
            return git_push::compress(output, is_stderr).map(|c| (c, "git_push".to_string()));
        }
        if command_lower.contains("stat") {
            return git_stat::compress(output, is_stderr).map(|c| (c, "git_stat".to_string()));
        }
    }

    if has_program(&command_lower, "docker") {
        if command_lower.contains("ps") {
            return docker_ps::compress(output, is_stderr).map(|c| (c, "docker_ps".to_string()));
        }
        if command_lower.contains("images") {
            return docker_images::compress(output, is_stderr)
                .map(|c| (c, "docker_images".to_string()));
        }
        if command_lower.contains("build") {
            return docker_build::compress(output, is_stderr)
                .map(|c| (c, "docker_build".to_string()));
        }
        if command_lower.contains("logs") {
            return docker_logs::compress(output, is_stderr)
                .map(|c| (c, "docker_logs".to_string()));
        }
        if command_lower.contains("pull") {
            return docker_pull::compress(output, is_stderr)
                .map(|c| (c, "docker_pull".to_string()));
        }
        if command_lower.contains("rmi") {
            return docker_rmi::compress(output, is_stderr).map(|c| (c, "docker_rmi".to_string()));
        }
        if command_lower.contains("diff") {
            return docker_diff::compress(output, is_stderr)
                .map(|c| (c, "docker_diff".to_string()));
        }
        if command_lower.contains("history") {
            return docker_history::compress(output, is_stderr)
                .map(|c| (c, "docker_history".to_string()));
        }
        if command_lower.contains("inspect") {
            return docker_inspect::compress(output, is_stderr)
                .map(|c| (c, "docker_inspect".to_string()));
        }
        if command_lower.contains("network") {
            return docker_network::compress(output, is_stderr)
                .map(|c| (c, "docker_network".to_string()));
        }
        if command_lower.contains("stats") {
            return docker_stats::compress(output, is_stderr)
                .map(|c| (c, "docker_stats".to_string()));
        }
        if command_lower.contains("system") {
            return docker_system::compress(output, is_stderr)
                .map(|c| (c, "docker_system".to_string()));
        }
        if command_lower.contains("top") {
            return docker_top::compress(output, is_stderr).map(|c| (c, "docker_top".to_string()));
        }
        if command_lower.contains("volume") {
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
        if command_lower.contains("install") || command_lower.contains("i ") {
            return npm_install::compress(output, is_stderr)
                .map(|c| (c, "npm_install".to_string()));
        }
        // `npm ls` is the standard spelling; `npm list` is the alias almost
        // nobody types. Matching only the alias meant a real dependency-tree
        // error — `npm error code ELSPROBLEMS` — fell through to auto_detect
        // and was truncated away by the generic first/last window.
        if command_lower.contains("list") || command_lower.contains("ls") {
            return npm_list::compress(output, is_stderr).map(|c| (c, "npm_list".to_string()));
        }
        if command_lower.contains("test") {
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
        if command_lower.contains("build") {
            return cargo_build::compress(output, is_stderr)
                .map(|c| (c, "cargo_build".to_string()));
        }
        if command_lower.contains("clippy") {
            return cargo_clippy::compress(output, is_stderr)
                .map(|c| (c, "cargo_clippy".to_string()));
        }
        if command_lower.contains("test") {
            return cargo_test::compress(output, is_stderr).map(|c| (c, "cargo_test".to_string()));
        }
    }

    if has_program(&command_lower, "kubectl") {
        if command_lower.contains("apply") {
            return kubectl_apply::compress(output, is_stderr)
                .map(|c| (c, "kubectl_apply".to_string()));
        }
        if command_lower.contains("describe") {
            return kubectl_describe::compress(output, is_stderr)
                .map(|c| (c, "kubectl_describe".to_string()));
        }
        if command_lower.contains("get") {
            return kubectl_get::compress(output, is_stderr)
                .map(|c| (c, "kubectl_get".to_string()));
        }
        return kubectl::compress(output, is_stderr).map(|c| (c, "kubectl".to_string()));
    }

    if has_program(&command_lower, "terraform") {
        if command_lower.contains("apply") {
            return terraform_apply::compress(output, is_stderr)
                .map(|c| (c, "terraform_apply".to_string()));
        }
        if command_lower.contains("init") {
            return terraform_init::compress(output, is_stderr)
                .map(|c| (c, "terraform_init".to_string()));
        }
        if command_lower.contains("plan") {
            return terraform_plan::compress(output, is_stderr)
                .map(|c| (c, "terraform_plan".to_string()));
        }
        return terraform::compress(output, is_stderr).map(|c| (c, "terraform".to_string()));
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
        if command_lower.contains("install") {
            return pip::compress_install(output, is_stderr)
                .map(|c| (c, "pip_install".to_string()));
        }
        if command_lower.contains("list") {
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
        if command_lower.contains("install")
            || command_lower.contains("add")
            || command_lower.contains("update")
        {
            return poetry::compress_install(output, is_stderr)
                .map(|c| (c, "poetry_install".to_string()));
        }
        if command_lower.contains("show") {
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
        if command_lower.contains("s3") && command_lower.contains("ls") {
            return aws::compress_s3_ls(output, is_stderr).map(|c| (c, "aws_s3_ls".to_string()));
        }
        if command_lower.contains("ec2") && command_lower.contains("describe-instances") {
            return aws::compress_ec2_describe(output, is_stderr)
                .map(|c| (c, "aws_ec2_describe".to_string()));
        }
        if command_lower.contains("logs") {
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
        if command_lower.contains("install") || command_lower.contains("upgrade") {
            return helm::compress_install(output, is_stderr)
                .map(|c| (c, "helm_install".to_string()));
        }
        if command_lower.contains("list") {
            return helm::compress_list(output, is_stderr).map(|c| (c, "helm_list".to_string()));
        }
    }
    if has_program(&command_lower, "argocd") && command_lower.contains("app") {
        if command_lower.contains("list") {
            return argocd::compress_app_list(output, is_stderr)
                .map(|c| (c, "argocd_app_list".to_string()));
        }
        if command_lower.contains("sync") {
            return argocd::compress_app_sync(output, is_stderr)
                .map(|c| (c, "argocd_app_sync".to_string()));
        }
        if command_lower.contains("get") {
            return argocd::compress_app_get(output, is_stderr)
                .map(|c| (c, "argocd_app_get".to_string()));
        }
    }
    if has_program(&command_lower, "flux") {
        if command_lower.contains("get") {
            return flux::compress_get(output, is_stderr).map(|c| (c, "flux_get".to_string()));
        }
        if command_lower.contains("reconcile") {
            return flux::compress_reconcile(output, is_stderr)
                .map(|c| (c, "flux_reconcile".to_string()));
        }
    }
    if has_program(&command_lower, "az") {
        if command_lower.contains("vm") && command_lower.contains("list") {
            return azure::compress_vm_list(output, is_stderr)
                .map(|c| (c, "azure_vm_list".to_string()));
        }
        if command_lower.contains("resource") && command_lower.contains("list") {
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
