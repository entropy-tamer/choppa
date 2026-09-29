//! Ansible filter tests.
//!
//! The fixtures are real captures, taken 2026-09-29 from
//! `ansible [core 2.22.0.dev0]` on a devel checkout — a passing play, a failing
//! play, a loop, a delegation, an ignored failure and a real `[ERROR]` block
//! with its source context. Invented fixtures would not have shown the
//! `discovered Python interpreter` warning (which looks exactly like the banner
//! and must *not* be dropped) or the `=> {` result body.
//!
//! Every test goes through the public [`Compressor`] API rather than calling
//! `ansible::compress` directly, because a filter that is never dispatched and
//! a filter that does not work produce the same green test suite. That is not
//! hypothetical: three of the six filters audited on 2026-09-27 were correct
//! and never fired.

use choppa::config::CommandCompressionConfig;
use choppa::filters::{ansible, compress as dispatch};
use choppa::{CompressionResult, Compressor, Config};

/// Bytes captured from a real devel checkout, 2026-09-29.
///
/// Hardcoded rather than built from [`choppa::filters::ansible::DEVEL_WARNING`]
/// on purpose: a fixture assembled from the same constant the filter matches
/// on proves nothing, and cannot fail if the constant is wrong. This string is
/// what ansible actually printed, and `the_banner_matches_real_ansible_output`
/// is what ties the two together.
const BANNER: &str = "[WARNING]: You are running the development version of Ansible. You should only run Ansible from \"devel\" if you are modifying the Ansible engine, or trying out features under development. This is a rapidly changing source of code and can become unstable at any point.";

/// A real failing play: loop, delegation, then a task that stops the run.
const FAILING_PLAY: &str = "\
[WARNING]: You are running the development version of Ansible. You should only run Ansible from \"devel\" if you are modifying the Ansible engine, or trying out features under development. This is a rapidly changing source of code and can become unstable at any point.

PLAY [Choppa fixture probe failure] ********************************************

TASK [A loop task] *************************************************************
[WARNING]: Host 'localhost' is using the discovered Python interpreter at '/home/kade/ansible/.venv/bin/python3.14', but future installation of another Python interpreter could cause a different interpreter to be discovered. See https://docs.ansible.com/ansible-core/devel/reference_appendices/interpreter_discovery.html for more information.
ok: [localhost] => (item=alpha)
ok: [localhost] => (item=beta)

TASK [A delegated task] ********************************************************
ok: [localhost]

TASK [A task that really fails] ************************************************
[ERROR]: Task failed: Module failed: The command exited with a non-zero return code.
Origin: /home/kade/work/ansible-probe-fail.yml:19:7

17       changed_when: false
18
19     - name: A task that really fails
         ^ column 7

fatal: [localhost]: FAILED! => {\"changed\": true, \"cmd\": [\"/bin/false\"], \"rc\": 1, \"msg\": \"The command exited with a non-zero return code.\"}

PLAY RECAP *********************************************************************
localhost                  : ok=2    changed=0    unreachable=0    failed=1    skipped=0    rescued=0    ignored=0
";

/// A real passing play, with an ignored failure and a `=> {` result body.
const PASSING_PLAY: &str = "\
[WARNING]: You are running the development version of Ansible. You should only run Ansible from \"devel\" if you are modifying the Ansible engine, or trying out features under development. This is a rapidly changing source of code and can become unstable at any point.

PLAY [Choppa fixture probe] ****************************************************

TASK [Gathering Facts] *********************************************************
ok: [localhost]

TASK [A task that changes nothing] *********************************************
ok: [localhost] => {
    \"msg\": \"hello\"
}

TASK [A task that fails] *******************************************************
fatal: [localhost]: FAILED! => {\"changed\": true, \"rc\": 1, \"msg\": \"The command exited with a non-zero return code.\"}
...ignoring

TASK [A task that is skipped] **************************************************
skipping: [localhost]

PLAY RECAP *********************************************************************
localhost                  : ok=3    changed=1    unreachable=0    failed=0    skipped=1    rescued=0    ignored=1
";

/// Run a command line's payload through the compressor, as the daemon does.
fn compress_with(config: Config, command: &str, output: &str) -> Option<CompressionResult> {
    Compressor::new(config).compress(command, output, true)
}

fn compressed(command: &str, output: &str) -> CompressionResult {
    compress_with(Config::default(), command, output)
        .unwrap_or_else(|| panic!("expected a compression result for: {command}"))
}

/// Compress a payload with no command filter able to claim it, so the only
/// thing that can select is the `auto_detect` fallback.
fn compressed_dispatching_to(expected: &str, output: &str) -> CompressionResult {
    let result = compress_with(Config::default(), "true", output)
        .unwrap_or_else(|| panic!("expected a compression result for {expected}"));
    assert_eq!(result.filter_used, expected);
    result
}

// --- The banner ------------------------------------------------------------

/// Ties the constant the filter matches on to bytes ansible actually printed.
///
/// Without this, `DEVEL_WARNING` and the fixtures could drift together and
/// every test below would keep passing while the filter stopped matching the
/// real banner.
#[test]
fn the_banner_matches_real_ansible_output() {
    assert!(BANNER.contains(ansible::DEVEL_WARNING), "constant drifted");
    assert!(BANNER.starts_with("[WARNING]: You are running the development version of Ansible."));
    assert_eq!(
        BANNER.len(),
        266,
        "banner length changed; re-capture from a devel checkout"
    );
    // A fixture lacking the banner would make the removal tests vacuous.
    assert!(FAILING_PLAY.contains(BANNER));
    assert!(PASSING_PLAY.contains(BANNER));
}

#[test]
fn the_banner_is_removed() {
    let result = compressed(
        "ansible-playbook -i localhost, -c local play.yml",
        FAILING_PLAY,
    );
    assert!(!result.compressed.contains("development version of Ansible"));
    assert!(!result.compressed.contains("[WARNING]: You are running"));
}

#[test]
fn the_banner_is_one_unwrapped_line() {
    // `display.warning` is called without a width, so the paragraph never
    // wraps -- checked against a real 60-column pty, not assumed. A filter
    // that expected wrapping would keep matching today and stop the first time
    // someone ran ansible in a narrow pane, so the shape is pinned here and the
    // removal is asserted on the real single-line form.
    assert_eq!(BANNER.lines().count(), 1);
    let out = compressed("ansible --version", &format!("{BANNER}\n")).compressed;
    assert!(!out.contains("development version of Ansible"), "{out}");
}

/// The banner is *not* the only `[WARNING]` ansible prints.
///
/// This is the sibling assertion that makes the removal test mean something:
/// the neighbouring warning is byte-for-byte the same shape, and a filter that
/// matched on `[WARNING]:` rather than on the specific sentence would drop it.
#[test]
fn real_warnings_survive() {
    let out = compressed("ansible-playbook play.yml", FAILING_PLAY).compressed;
    assert!(
        out.contains("discovered Python interpreter"),
        "a real ansible warning was dropped:\n{out}"
    );
    assert!(out.contains("[WARNING]"), "{out}");
}

/// Guards the vacuity trap in the other direction: if the fixture had contained
/// no real warning, the test above could not fail.
#[test]
fn the_fixture_contains_a_real_warning_to_preserve() {
    let warnings = FAILING_PLAY
        .lines()
        .filter(|l| l.starts_with("[WARNING]:"))
        .count();
    assert_eq!(warnings, 2, "expected the banner plus one real warning");
}

// --- Signal that must not be lost ------------------------------------------

/// The `npm_list` guard: a filter that discards errors and reports a healthy
/// run compresses beautifully and is worse than no filter at all.
#[test]
fn the_failure_and_its_payload_survive() {
    let out = compressed("ansible-playbook play.yml", FAILING_PLAY).compressed;
    assert!(out.contains("fatal: [localhost]: FAILED!"), "{out}");
    assert!(
        out.contains("The command exited with a non-zero return code"),
        "the failure payload was dropped:\n{out}"
    );
    assert!(out.contains("[ERROR]: Task failed"), "{out}");
    assert!(
        out.contains("Origin: /home/kade/work/ansible-probe-fail.yml:19:7"),
        "{out}"
    );
}

/// The recap is the result of the run. Kept whole.
#[test]
fn the_play_recap_survives_verbatim() {
    let out = compressed("ansible-playbook play.yml", FAILING_PLAY).compressed;
    let row = "localhost                  : ok=2    changed=0    unreachable=0    failed=1    skipped=0    rescued=0    ignored=0";
    assert!(out.contains(row), "recap row changed or dropped:\n{out}");
    assert!(out.contains("PLAY RECAP"), "{out}");
}

/// A big payload is worth compressing.
///
/// Asserted against `auto_detect` on the same bytes rather than a fixed ratio:
/// a hard-coded ratio either rots when the fixtures change or is loose enough
/// to pass for a filter that did nothing. Comparing against the fallback this
/// filter replaces says what is actually being claimed.
#[test]
fn it_beats_the_generic_fallback_on_the_same_bytes() {
    let generic = compressed_dispatching_to("auto_detect", FAILING_PLAY);
    let specific = compressed("ansible-playbook play.yml", FAILING_PLAY);
    assert!(
        specific.compressed_size < generic.compressed_size,
        "ansible {} B did not beat auto_detect {} B",
        specific.compressed_size,
        generic.compressed_size
    );
}

/// What is left is signal: the real warning, the error block, the code frame,
/// the failure payload and the recap. Nothing that was cut has reappeared.
#[test]
fn the_remainder_is_signal_not_the_banner() {
    let result = compressed("ansible-playbook play.yml", FAILING_PLAY);
    for line in result.compressed.lines().filter(|l| !l.is_empty()) {
        assert!(
            !line.contains("development version of Ansible"),
            "banner line survived: {line}"
        );
        assert!(!line.ends_with("****"), "header fill survived: {line}");
        assert!(
            !line.starts_with("ok: [") && !line.starts_with("changed: ["),
            "status line survived: {line}"
        );
    }
}

/// The task that failed is named by its header, because ansible's default
/// callback prints `fatal: [host]: FAILED! => {...}` with no task name in it.
///
/// The delegated task's only result is `ok: [host]`, which the recap already
/// accounts for, so its header goes. The loop task keeps its header for a
/// different reason: the interpreter warning is real and sits directly under
/// it, and a header with nothing attached to it is the first line a reader
/// sees.
#[test]
fn task_headers_follow_the_lookahead() {
    let out = compressed("ansible-playbook play.yml", FAILING_PLAY).compressed;
    assert!(out.contains("TASK [A task that really fails]"), "{out}");
    assert!(
        out.contains("TASK [A loop task]"),
        "warning lost its task:\n{out}"
    );
    assert!(
        !out.contains("TASK [A delegated task]"),
        "clean task kept:\n{out}"
    );
}

/// The `=> {` body must be consumed, not emitted as a run of loose lines.
#[test]
fn the_result_block_body_is_consumed() {
    let out = compressed("ansible-playbook play.yml", PASSING_PLAY).compressed;
    assert!(
        !out.contains("\"msg\": \"hello\""),
        "result body leaked:\n{out}"
    );
    assert!(out.contains("2 ok"), "{out}");
    assert!(
        out.contains("1 ignoring"),
        "ignoring was not counted:\n{out}"
    );
    assert!(out.contains("1 skipping"), "{out}");
    assert!(!out.contains("TASK [A task that is skipped]"), "{out}");
}

/// Unrecognised lines are kept. The filter recognises a narrow slice of the
/// format and the response to anything else is passthrough, not deletion.
#[test]
fn unrecognised_content_is_kept() {
    let payload = format!(
        "{BANNER}\n\nPLAY [probe] ****\n\nTASK [odd] ****\nsomething nobody predicted: 42\n\nPLAY RECAP ****\nlocalhost : ok=1 changed=0 unreachable=0 failed=0 skipped=0 rescued=0 ignored=0\n"
    );
    let out = compressed("ansible-playbook play.yml", &payload).compressed;
    assert!(out.contains("something nobody predicted: 42"), "{out}");
}

/// A filter returning `""` is the `(no output)` bug in
/// `archive/choppa-compression-bug.md`: the model loses the line it needed.
#[test]
fn it_never_returns_nothing_for_ansible_output() {
    for payload in [
        format!("{BANNER}\n"),
        format!("{BANNER}\n\nPLAY [p] ****\n"),
        "PLAY RECAP ****\n".to_string(),
    ] {
        let out = compressed("ansible-playbook play.yml", &payload)
            .compressed
            .trim()
            .to_string();
        assert!(!out.is_empty(), "empty result for: {payload:?}");
    }
}

// --- Dispatch --------------------------------------------------------------

#[test]
fn dispatch_selects_the_ansible_filter() {
    for command in [
        "ansible-playbook -i localhost, -c local play.yml",
        "ansible localhost -m ping",
        "ansible-galaxy collection install community.general",
        "ansible-vault encrypt secret.yml",
        "cd ~/ansible && ansible-playbook playbooks/deploy.yml --limit laptop",
        "sudo ansible-playbook play.yml",
    ] {
        let result = compressed(command, FAILING_PLAY);
        assert_eq!(result.filter_used, "ansible", "wrong filter for: {command}");
    }
}

/// `has_program` compares whole tokens, so `ansible-playbook` needs its own
/// arm. A substring match would also capture an unrelated command that merely
/// mentions the word.
#[test]
fn dispatch_is_program_scoped() {
    for command in ["ansiblex", "myansible play.yml", "echo ansible-playbook"] {
        let selected = dispatch(
            command,
            FAILING_PLAY,
            true,
            &CommandCompressionConfig::default(),
        )
        .map(|(_, name)| name);
        assert_ne!(
            selected.as_deref(),
            Some("ansible"),
            "hijacked a non-ansible command: {command}"
        );
    }
}

/// And it declines output that is not ansible's, even for an ansible command.
#[test]
fn it_declines_non_ansible_output() {
    assert_eq!(ansible::compress("ok: [host]\nfatal: nope\n", true), None);
    assert_eq!(ansible::compress("", true), None);
    assert_eq!(ansible::compress("   \n\n  ", true), None);
}

// --- The banner off an ansible command -------------------------------------

/// The case that motivated the filter: a build script's log carries the banner
/// because the script ran ansible, and is later read back with `head`. That
/// command line does not run ansible, so it never dispatches to the filter,
/// and the noise the filter was written for would survive in exactly the place
/// the user saw it.
#[test]
fn the_banner_is_stripped_from_a_non_ansible_command() {
    let payload = "=== build start 2026-09-29T10:07:14+02:00 source=/home/kade/.cache/foxbox-pinned-src ===\n";
    let result = compressed(
        "head -2 /home/kade/work/build.log",
        &format!("{BANNER}\n{payload}"),
    );
    assert!(
        !result.compressed.contains("development version of Ansible"),
        "{:?}",
        result.compressed
    );
    assert!(
        result.compressed.contains("build start"),
        "the real line was lost"
    );
}

/// One toggle governs both: turning the ansible filter off puts the banner
/// back on a non-ansible command too. Half a toggle is a worse bug than none.
#[test]
fn the_toggle_also_governs_the_unclaimed_strip() {
    let payload = format!("{BANNER}\nsome build output\n");
    let config = Config {
        disabled_filters: vec![ansible::FILTER_NAME.to_string()],
        ..Config::default()
    };
    let sanitized = Compressor::new(config).sanitize(&payload);
    assert!(
        sanitized.text.contains("development version of Ansible"),
        "the toggle did not restore the banner: {:?}",
        sanitized.text
    );
    assert!(sanitized.text.contains("some build output"));
}

/// A payload that is nothing but the banner must not become an empty tool
/// result. That is the `(no output)` bug, and it is worse than 266 redundant
/// bytes.
///
/// Returning `None` here is the *correct* answer, not a failure: with nothing
/// left to say there is nothing to compress, and `None` means the caller
/// renders the raw payload. What must never happen is an empty result.
#[test]
fn a_banner_only_payload_does_not_become_empty() {
    let compressor = Compressor::new(Config::default());
    let only = format!("{BANNER}\n");
    match compressor.compress("head -1 build.log", &only, true) {
        Some(result) => assert!(
            !result.compressed.trim().is_empty(),
            "compressed to nothing: {:?}",
            result.compressed
        ),
        None => assert!(
            !compressor.sanitize(&only).text.trim().is_empty(),
            "compress said None but sanitize lost the line too"
        ),
    }
}

/// And through `sanitize` directly, which is the path that reaches the model
/// when no filter claims anything.
#[test]
fn sanitize_strips_the_banner_but_never_returns_nothing() {
    let compressor = Compressor::new(Config::default());
    let mixed = compressor.sanitize(&format!("{BANNER}\nreal line\n")).text;
    assert!(!mixed.contains("development version of Ansible"), "{mixed}");
    assert!(mixed.contains("real line"), "{mixed}");

    let only = compressor.sanitize(&format!("{BANNER}\n")).text;
    assert!(!only.trim().is_empty(), "sanitize returned an empty string");
}

// --- The `minimal` callback, which is what real deployments actually print --

/// Real capture, 2026-09-29: `ansible-playbook playbooks/deploy-work-pool.yml
/// -v` under `~/ansible/ansible.cfg`, whose `stdout_callback = minimal` emits
/// none of the default callback's banners and no `PLAY RECAP`.
///
/// Trimmed to the shapes, not invented. A fixture written from imagination
/// would have the default callback's `PLAY [...]`/`TASK [...]` headers in it
/// and the filter would appear to work.
const MINIMAL_OK: &str = "\
[WARNING]: You are running the development version of Ansible. You should only run Ansible from \"devel\" if you are modifying the Ansible engine, or trying out features under development. This is a rapidly changing source of code and can become unstable at any point.

Using /home/kade/ansible/ansible.cfg as config file
otter_den | SUCCESS | rc=0 >>
1001
otter_den | SUCCESS => {
    \"ansible_facts\": {
        \"work_pool_uid\": \"1001\"
    },
    \"changed\": false
}
otter_den | SUCCESS | rc=0 >>
HEAD=535a0fe2336b3c31a23957e5c1f3217dade918bb
MOVED=no
otter_den | SKIPPED
otter_den | SUCCESS => {
    \"mode\": \"0755\",
    \"path\": \"/home/kade/.local/bin\"
}
";

/// The failing half of the same real run -- an assert with a deliberately
/// wrong socket path. Note `FAILED!` with the exclamation mark: that is what
/// the callback prints, and a filter matching only the bare word declines
/// every failure in a real deployment.
const MINIMAL_FAIL: &str = "\
otter_den | SUCCESS | rc=0 >>
1001
otter_den | SKIPPED
otter_den | FAILED! => {
    \"assertion\": \"work_pool_socket_path == \\\"%t/work-pool/work-pool.sock\\\"\",
    \"changed\": false,
    \"evaluated_to\": false,
    \"msg\": \"The unit would bind /nonexistent/work-pool.sock but the harness resolves $XDG_RUNTIME_DIR/work-pool/work-pool.sock.\"
}
";

/// The regression: the filter declined a real 37 KB deployment because
/// `~/ansible/ansible.cfg` sets `stdout_callback = minimal`, which prints
/// neither the `PLAY`/`TASK` banners nor a `PLAY RECAP` the guard could key
/// on. `auto_detect` took it and replaced 947 of 968 lines with an elision.
#[test]
fn it_fires_on_the_minimal_callback() {
    for (name, payload) in [("ok", MINIMAL_OK), ("failed", MINIMAL_FAIL)] {
        let result = compressed(
            "ansible-playbook playbooks/deploy-work-pool.yml -v",
            payload,
        );
        assert_eq!(result.filter_used, "ansible", "declined the {name} capture");
    }
}

/// The fixture must contain the hazard, or nothing above can fail.
#[test]
fn the_minimal_fixture_carries_no_default_callback_markers() {
    // If either of these appeared, the filter could pass on the default
    // callback's guard and the regression would be invisible.
    assert!(
        !MINIMAL_OK.contains("PLAY RECAP"),
        "fixture is not minimal-callback shaped"
    );
    assert!(
        !MINIMAL_OK.contains("PLAY ["),
        "fixture is not minimal-callback shaped"
    );
    assert!(
        !MINIMAL_OK.contains("TASK ["),
        "fixture is not minimal-callback shaped"
    );
    assert!(MINIMAL_OK.contains("otter_den | SUCCESS => {"));
    assert!(
        MINIMAL_FAIL.contains("otter_den | FAILED! => {"),
        "the ! is the shape"
    );
}

/// The failure is the line that must never be lost, and it arrives with a
/// JSON body. Both survive.
#[test]
fn a_minimal_callback_failure_survives_with_its_payload() {
    let out = compressed("ansible-playbook play.yml -v", MINIMAL_FAIL).compressed;
    assert!(out.contains("otter_den | FAILED!"), "{out}");
    assert!(
        out.contains("The unit would bind /nonexistent/work-pool.sock"),
        "the failure message was dropped:\n{out}"
    );
    assert!(
        out.contains("work_pool_socket_path =="),
        "the assertion was dropped:\n{out}"
    );
}

/// Successes are counted, and the command stdout that follows an `rc=` line
/// is kept -- it is the only place a build script's output appears under this
/// callback, since there is no recap to carry it.
#[test]
fn minimal_successes_are_counted_and_command_output_is_kept() {
    let out = compressed("ansible-playbook play.yml -v", MINIMAL_OK).compressed;
    assert!(out.contains("4 SUCCESS"), "successes not counted:\n{out}");
    assert!(out.contains("HEAD=535a0fe"), "command stdout lost:\n{out}");
    assert!(
        out.contains("Using /home/kade/ansible/ansible.cfg"),
        "{out}"
    );
    assert!(
        !out.contains("otter_den | SUCCESS"),
        "status line survived:\n{out}"
    );
    assert!(
        !out.contains("\"ansible_facts\""),
        "result body leaked:\n{out}"
    );
    assert!(
        !out.contains("development version of Ansible"),
        "banner survived:\n{out}"
    );
}

/// And it must actually shrink a realistic one. Measured against the input
/// rather than against `auto_detect`: a small fixture can clear auto_detect's
/// size floor, in which case the generic path is `sanitize` (the banner strip
/// alone), and comparing against that would flatter the filter rather than
/// measure it.
#[test]
fn the_minimal_capture_actually_shrinks() {
    let result = compressed("ansible-playbook play.yml -v", MINIMAL_OK);
    assert!(
        result.compressed_size * 2 < result.original_size,
        "{} B -> {} B, filter {}",
        result.original_size,
        result.compressed_size,
        result.filter_used
    );
}

// --- The toggle ------------------------------------------------------------

/// The reason the toggle exists: turning the filter off gives the generic
/// compaction rather than raw output, and the banner comes back — that
/// difference is observable, and it is the whole reason to have a toggle.
///
/// Asserting only "not the ansible filter" would also pass for a filter that
/// had quietly broken, which is the failure mode this project has hit three
/// times.
#[test]
fn a_disabled_filter_falls_through_to_auto_detect() {
    let config = Config {
        disabled_filters: vec!["ansible".to_string()],
        ..Config::default()
    };
    let result = compress_with(config, "ansible-playbook play.yml", FAILING_PLAY)
        .expect("disabling one filter must not disable compression");

    assert_eq!(result.filter_used, "auto_detect");
    assert!(result.compressed.contains("development version of Ansible"));
}

/// Disabling an unrelated filter must not touch this one.
#[test]
fn disabling_another_filter_leaves_ansible_alone() {
    let config = Config {
        disabled_filters: vec!["vitest".to_string()],
        ..Config::default()
    };
    let result = compress_with(config, "ansible-playbook play.yml", FAILING_PLAY).unwrap();
    assert_eq!(result.filter_used, "ansible");
    assert!(!result.compressed.contains("development version of Ansible"));
}

#[test]
fn is_filter_enabled_is_an_exact_name_match() {
    let config = Config {
        disabled_filters: vec!["ansible".to_string()],
        ..Config::default()
    };
    assert!(!config.is_filter_enabled("ansible"));
    assert!(config.is_filter_enabled("vitest"));
    assert!(config.is_filter_enabled("ansible_playbook"));
    assert!(Config::default().is_filter_enabled("ansible"));
}

/// A disabled *command* still works, and is still a different control.
/// The two switches do different things, and that is the point.
///
/// `disabled_commands` bypasses the **command filters**. It does not bypass
/// the sanitize pass, which is where redaction and the no-information strips
/// live — so a payload carrying the banner still comes back as
/// `filter_used: "sanitize"` rather than as `None`. That is the safer
/// direction and it predates the banner strip: the pass has always run for
/// disabled commands, it just used to have nothing to do on clean text.
///
/// `disabled_filters` turns off one filter and leaves everything else in
/// place, including the generic `auto_detect` path. A control that silently
/// meant the other one is the kind of surprise a toggle exists to avoid.
#[test]
fn the_two_switches_are_independent() {
    let filter_only = Config {
        disabled_filters: vec![ansible::FILTER_NAME.to_string()],
        ..Config::default()
    };
    let via_filter = compress_with(filter_only, "ansible-playbook play.yml", FAILING_PLAY)
        .expect("a disabled filter must not disable compression");
    assert_eq!(via_filter.filter_used, "auto_detect");

    let command_off = Config {
        disabled_commands: vec!["ansible-playbook".to_string()],
        ..Config::default()
    };
    let via_command = compress_with(
        command_off.clone(),
        "ansible-playbook play.yml",
        FAILING_PLAY,
    )
    .expect("sanitize still runs for a disabled command");
    assert_eq!(via_command.filter_used, "sanitize");
    assert_ne!(via_command.filter_used, "ansible");

    // And with a command that carries neither the banner nor anything else to
    // strip, it really is off.
    assert!(compress_with(command_off, "true", "clean text\n").is_none());
}
