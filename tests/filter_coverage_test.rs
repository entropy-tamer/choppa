//! Coverage for the six filters that had none.
//!
//! The 2026-09-26 audit named this as "the largest remaining blind spot":
//! 71 filter modules, and `ctest`, `shellcheck`, `gpp_build`, `cmake_build`,
//! `docker_build` and `terraform` were named by zero test files while the corpus
//! could not exercise them either, because the tools are not installed here.
//!
//! Probing the built binary on 2026-09-27 found what that blind spot had been
//! hiding: **three of the six never fired on realistic output at all.**
//!
//! | filter | before | cause |
//! |---|---|---|
//! | `shellcheck` | fell through to `auto_detect` | guard and `RE_DEFAULT` both required a `(error)`/`(warning)` severity, which is the `-f gcc` form. Default shellcheck output has no severity, and the caret run is `^---------^`, not `^--`. |
//! | `cmake_build` | fell through to `auto_detect` | guard required a literal `[` plus `%]`/`Building`/... , which only matches the *build* phase. A configure failure prints `-- Configuring done` and `CMake Error at ...` with no bracket, and the body had no pattern for cmake's own diagnostics at all. |
//! | `docker_build` | fell through to `auto_detect` | guard accepted only `Step` / `Successfully built` / `writing image`, all of which are the *legacy* builder. BuildKit is the default since Docker 23 and prints `[builder 2/5]` and `ERROR: failed to solve`. |
//!
//! These are the same class as the 2026-09-26 finding #1: a filter that was
//! never wrong, only never called. So these tests assert **both** halves:
//! that dispatch selects the filter, and that the diagnostic text survives it.
//! A ratio assertion alone would pass for a filter that threw the errors away,
//! which is how `npm_list` once reported a broken install as a healthy one.

use choppa::config::CommandCompressionConfig;
use choppa::filters::{compress as dispatch, ctest, shellcheck};

/// Run a command line's payload through dispatch, returning the selected filter.
fn selected_filter(command: &str, output: &str) -> Option<String> {
    dispatch(command, output, true, &CommandCompressionConfig::default()).map(|(_, name)| name)
}

const CTEST: &str = "\
Test project /home/kade/build
      Start 1: test_alpha
1/3 Test #1: test_alpha ........................   Passed    0.12 sec
      Start 2: test_beta
2/3 Test #2: test_beta ..........................   Passed    0.34 sec
      Start 3: test_gamma
3/3 Test #3: test_gamma .........................***Failed    0.05 sec
Output:
/home/kade/src/gamma.c:42:3: error: expected ';' before '}' token
/home/kade/src/gamma.c:41: warning: unused variable 'x'
0% tests passed, 1 tests failed out of 3
Total Test time (real) = 0.51 sec
";

const SHELLCHECK: &str = "\
In cleanup.sh line 12:
for f in $list; do rm $f
                 ^---------^ SC2086: Double quote to prevent globbing and word splitting.
In build.sh line 3:
cd $PROJECT
   ^--^ SC2164: Use 'cd ... || exit' in case cd fails.
For more information:
  https://www.shellcheck.net/wiki/SC2086
";

const CMAKE: &str = "\
-- The C compiler identification is GNU 13.2.0
-- Configuring done
-- Generating done
-- Build files have been written to: /home/kade/build/CMakeCache.txt
CMake Error at CMakeLists.txt:42 (message):
  Could NOT find Vulkan (missing: Vulkan_LIBRARY)
Call Stack (most recent call first):
  CMakeLists.txt:42 (message)
";

const DOCKER_BUILD: &str = "\
[builder 2/5] RUN apt-get update
#8 18.441 /app # apt-get update
#9 24.115 Selecting packages unselected.
#10 31.208 E: Unable to locate package libfoo-dev
------
 > [builder 4/5] RUN apt-get install -y libfoo-dev:
ERROR: failed to solve: process \"/bin/sh -c apt-get install -y libfoo-dev\" did not complete successfully: exit code: 100
";

const TERRAFORM: &str = "\
Terraform used the selected providers to generate the following execution plan.
Plan: 3 to add, 0 to change, 0 to destroy.

Error: Invalid resource type

  on main.tf line 30:
  30:   resource \"aws_s3_buckt\" \"b\" {
";

const GPP: &str = "\
main.cpp:12:5: error: 'n' was not declared in this scope
   12 |     cout << n;
main.cpp:20:1: warning: control reaches end of non-void function
   20 | }
g++: fatal error: no input files
compilation terminated.
";

// --- the filter must be selected -------------------------------------------

#[test]
fn ctest_is_selected() {
    assert_eq!(
        selected_filter("ctest --output-on-failure", CTEST).as_deref(),
        Some("ctest")
    );
}

#[test]
fn shellcheck_is_selected() {
    assert_eq!(
        selected_filter("shellcheck cleanup.sh", SHELLCHECK).as_deref(),
        Some("shellcheck")
    );
}

#[test]
fn cmake_is_selected() {
    assert_eq!(
        selected_filter("cmake --build .", CMAKE).as_deref(),
        Some("cmake_build")
    );
}

#[test]
fn buildkit_docker_build_is_selected() {
    assert_eq!(
        selected_filter("docker build .", DOCKER_BUILD).as_deref(),
        Some("docker_build")
    );
}

#[test]
fn terraform_is_selected() {
    assert!(
        selected_filter("terraform plan", TERRAFORM)
            .as_deref()
            .is_some_and(|f| f.starts_with("terraform")),
        "terraform payload should reach a terraform filter"
    );
}

#[test]
fn gpp_build_is_selected() {
    assert!(
        selected_filter("g++ -o app main.cpp", GPP)
            .as_deref()
            .is_some_and(|f| f.starts_with("gpp")),
        "g++ payload should reach a g++ filter"
    );
}

// --- and the diagnostic must survive it -------------------------------------
//
// A ratio assertion would pass here even for a filter that discarded every
// error, which is the failure the audit documented twice.

#[test]
fn shellcheck_retains_every_code() {
    let out =
        shellcheck::compress(SHELLCHECK, true).expect("shellcheck must accept its own output");
    assert!(out.contains("SC2086"), "SC2086 lost:\n{out}");
    assert!(out.contains("SC2164"), "SC2164 lost:\n{out}");
    assert!(
        out.contains("cleanup.sh:12"),
        "file:line context lost:\n{out}"
    );
    assert!(out.contains("build.sh:3"), "second file lost:\n{out}");
    // Default-format diagnostics carry no severity. They must still be
    // reported, not filed as info and dropped.
    assert!(
        out.contains("warning"),
        "unlabelled diagnostics vanished:\n{out}"
    );
}

#[test]
fn cmake_retains_the_configure_reason() {
    let (out, _) = dispatch(
        "cmake --build .",
        CMAKE,
        true,
        &CommandCompressionConfig::default(),
    )
    .expect("cmake payload must not decline");
    assert!(
        out.contains("Could NOT find Vulkan"),
        "the reason was dropped:\n{out}"
    );
    assert!(out.contains("CMakeLists.txt:42"), "file:line lost:\n{out}");
    // The call stack belongs to cmake, not to the message. Folding it in is the
    // "filter discards the part that explains the failure" shape, inverted.
    assert!(
        !out.contains("Call Stack"),
        "call stack folded into the message:\n{out}"
    );
}

#[test]
fn docker_build_retains_the_solve_failure() {
    let (out, _) = dispatch(
        "docker build .",
        DOCKER_BUILD,
        true,
        &CommandCompressionConfig::default(),
    )
    .expect("BuildKit payload must not decline");
    assert!(
        out.contains("failed to solve"),
        "the failure was dropped:\n{out}"
    );
    assert!(
        out.contains("libfoo-dev"),
        "the failing package was dropped:\n{out}"
    );
}

#[test]
fn ctest_retains_the_failure() {
    let out = ctest::compress(CTEST, true).expect("ctest must accept its own output");
    // The name used to be dropped: `RE_SUMMARY` required `\s+` before the
    // keyword, and ctest writes `***Failed` with no space, so the pattern only
    // ever matched `Passed`.
    assert!(
        out.contains("test_gamma"),
        "the failing test name was dropped:\n{out}"
    );
    assert!(
        out.contains("1 failed"),
        "the failure count was dropped:\n{out}"
    );
}

#[test]
#[ignore = "KNOWN GAP: ctest keeps the failing test name and count but drops the Output: block, so the compile error that caused the failure is still lost"]
fn ctest_gap_retains_the_output_block() {
    let out = ctest::compress(CTEST, true).expect("ctest must accept its own output");
    assert!(
        out.contains("expected ';'"),
        "the compile error was dropped:\n{out}"
    );
}

#[test]
fn gpp_retains_the_errors() {
    let (out, _) = dispatch(
        "g++ -o app main.cpp",
        GPP,
        true,
        &CommandCompressionConfig::default(),
    )
    .expect("g++ payload must not decline");
    assert!(
        out.contains("was not declared"),
        "first error dropped:\n{out}"
    );
    assert!(
        out.contains("control reaches end"),
        "the warning was dropped:\n{out}"
    );
}

#[test]
#[ignore = "KNOWN GAP: gpp keeps the per-line compiler diagnostics but drops the trailing `fatal error:` summary, which is the actual reason the build stopped"]
fn gpp_gap_retains_the_fatal_summary() {
    let (out, _) = dispatch(
        "g++ -o app main.cpp",
        GPP,
        true,
        &CommandCompressionConfig::default(),
    )
    .expect("g++ payload must not decline");
    assert!(out.contains("fatal error"), "fatal error dropped:\n{out}");
}

#[test]
fn terraform_retains_the_error() {
    let (out, _) = dispatch(
        "terraform plan",
        TERRAFORM,
        true,
        &CommandCompressionConfig::default(),
    )
    .expect("terraform payload must not decline");
    assert!(
        out.contains("Invalid resource type"),
        "the error was dropped:\n{out}"
    );
}

#[test]
#[ignore = "KNOWN GAP: terraform keeps the `Error:` headers but drops the indented `on <file> line N:` body, so which resource and which line caused it is still lost"]
fn terraform_gap_retains_the_error_body() {
    let (out, _) = dispatch(
        "terraform plan",
        TERRAFORM,
        true,
        &CommandCompressionConfig::default(),
    )
    .expect("terraform payload must not decline");
    assert!(
        out.contains("aws_s3_buckt"),
        "the offending resource was dropped:\n{out}"
    );
    assert!(
        out.contains("main.tf line 30"),
        "the location was dropped:\n{out}"
    );
}

// --- guards, so the fix cannot silently regress to "never called" -----------

#[test]
fn unrelated_payloads_are_still_declined() {
    // If these started matching, the broadened guards would be routing other
    // tools' output into these filters.
    assert!(selected_filter("cargo build", CTEST).as_deref() != Some("ctest"));
    assert!(selected_filter("cargo build", CMAKE).as_deref() != Some("cmake_build"));
    assert!(selected_filter("git log", DOCKER_BUILD).as_deref() != Some("docker_build"));
}
