//! Ansible output: the devel-version banner, the header fill, and the
//! per-result status lines.
//!
//! Three things are cut, and the list is the whole contract.
//!
//! **1. The development-version banner.** Every `ansible`, `ansible-playbook`,
//! `ansible-galaxy` and `ansible-vault` invocation from a `devel` checkout
//! prints the same 266-byte paragraph before it does anything else, on stderr,
//! ahead of the real output. It is emitted by
//! `ansible/cli/__init__.py` whenever `C.DEVEL_WARNING` is set and
//! `__version__` ends in `dev0` — that is, on *every* run on a devel
//! checkout, which is how the whole mesh runs ansible. It carries no
//! information about this invocation: same bytes, every time, for the life of
//! the checkout. The whole `WARNING: Host ... discovered Python interpreter`
//! paragraph, by contrast, is a *real* warning about a *real* fact and stays.
//!
//! The banner is one line and does not wrap. Verified with `COLUMNS=60` and
//! again under a 60-column pty via `script`, because a filter that assumed
//! wrapping would silently stop matching the moment someone ran ansible in a
//! narrow pane. `display.warning` is called without a width, so the text is
//! emitted verbatim on a single line regardless of terminal size.
//!
//! **2. The header fill.** `PLAY [name] ****...` and `TASK [name] ****...`
//! spend 60-80 bytes on asterisks each. The fill width is cosmetic (it tracks
//! the configured display width) and the *name* is kept.
//!
//! **3. The per-result status lines.** `ok:`, `changed:`, `skipping:`,
//! `...ignoring` and the `=> {...}` result bodies are counted and dropped. On a
//! three-host, sixty-task run that is 180 lines. The `PLAY RECAP` block
//! already carries the same totals, and it is kept verbatim.
//!
//! ## What is never cut
//!
//! `PLAY RECAP` and its rows, every `fatal:` / `failed:` / `unreachable:` line
//! *with its payload*, every `[ERROR]:` line with its `Origin:` and source
//! context, every `[WARNING]:` line other than the banner, and **every line
//! the filter does not recognise**.
//!
//! That last one is the load-bearing rule. This filter recognises a narrow
//! slice of the ansible format, and the response to a line outside it is to
//! pass it through untouched, not to discard it as uninteresting. A filter
//! that throws away the errors and reports a healthy run is the failure mode
//! `npm_list` had, and the `choppa-compression-bug` note records what it
//! costs: a ratio assertion alone passes for it.
//!
//! ## The `TASK` lookahead
//!
//! A `TASK [name]` header is emitted only when the next non-blank line is one
//! this filter keeps. A task whose only result is `ok: [host]` is already
//! accounted for in the recap, and sixty of those headers is most of what
//! makes a large run large. A task that produced a `fatal:`, an `[ERROR]:` or
//! anything unrecognised keeps its header, so the name of the task that broke
//! is never lost — which matters because ansible's default callback prints
//! `fatal: [host]: FAILED! => {...}` with *no* task name in it.
//!
//! ## Scope
//!
//! Dispatch is on the program, so this only fires for a command line that
//! actually runs ansible. The banner is a constant that also ends up
//! *transcribed into* things that are not ansible runs — a container build
//! script whose log is later read with `head` is the case that motivated
//! this filter, and that payload does not route here. Widening the strip to
//! `auto_detect` would cover it and is deliberately not done here: see the
//! ACTIONABLE note for why, and for the empty-payload hazard it introduces.

use regex::Regex;
use std::sync::LazyLock;

/// The distinguishing clause of the devel-version banner.
///
/// Matched rather than the whole 266-byte string, so a wording change
/// upstream still matches. The full literal is pinned in
/// `tests/ansible_test.rs` against bytes captured from a real `devel`
/// checkout, so the two cannot drift apart silently.
pub const DEVEL_WARNING: &str = "You are running the development version of Ansible";

/// The name dispatch reports for this filter.
///
/// Also the name the per-filter kill switch uses, and the name that governs
/// the banner strip on unclaimed payloads. They are deliberately the same
/// switch: "turn off the ansible chop" should put the banner back everywhere
/// it was going, not leave half of it removed.
pub const FILTER_NAME: &str = "ansible";

/// Is this line the devel-version banner?
///
/// The single definition, used both by this filter and by the compressor's
/// unclaimed-payload strip. One predicate, so the two cannot disagree about
/// which line is the banner.
#[must_use]
pub fn is_devel_banner(line: &str) -> bool {
    RE_DEVEL.is_match(line)
}

static RE_DEVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\[WARNING\]: You are running the development version of Ansible\.")
        .expect("literal pattern for re_devel")
});

/// `PLAY [deploy the mesh] ****************************************`
static RE_PLAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^PLAY \[(?P<name>[^\]]*)\] \*+").expect("literal pattern for re_play")
});

/// `TASK [work_pool : Restart work-pool.service] *******************`
static RE_TASK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^TASK \[(?P<name>[^\]]*)\] \*+").expect("literal pattern for re_task")
});

/// `PLAY RECAP *****************************************************************`
static RE_RECAP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^PLAY RECAP \*+").expect("literal pattern for re_recap"));

// ---------------------------------------------------------------------------
// The `minimal` stdout callback -- what every real deployment on this host
// actually prints.
//
// `~/ansible/ansible.cfg` sets `stdout_callback = minimal`, and that callback
// emits none of the `PLAY [...]` / `TASK [...]` banners and **no `PLAY RECAP`
// at all**. A filter written only against the default callback does not fire
// on real deployments, which is the third instance of the shape the 2026-09-27
// audit found in `shellcheck`, `cmake_build` and `docker_build`: a filter that
// is never wrong, only never called. Measured on a real 37 KB verbose
// deployment: the filter declined, `auto_detect` took the payload, and 947 of
// 968 lines were replaced by "... 947 lines hidden ...".
//
// Two shapes, and the difference matters:
//
//   laptop | SUCCESS | rc=0 >>      -- a task that ran a command; the
//                                      command's own stdout follows, unindented
//   laptop | SUCCESS => {           -- a task that returned a result; an
//    ...json...                      indented JSON body follows
//   laptop | SKIPPED               -- bare status
//
// The `!` on `FAILED!` is real and is what the callback prints for a failure;
// matching only the bare word silently declines every failure in a real
// deployment, which is the one line that must never be missed.
// ---------------------------------------------------------------------------

static RE_MINIMAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<host>\S+)\s\|\s(?P<status>SUCCESS|FAILED|CHANGED|SKIPPED|UNREACHABLE|OK)!?(?:\s\|\src=(?P<rc>\d+))?(?P<arrow>\s=>\s\{\s*)?(?: >>)?$")
        .expect("literal pattern for re_minimal")
});

/// Statuses under the minimal callback that mean something went wrong.
const MINIMAL_NOTABLE: &[&str] = &["FAILED", "UNREACHABLE"];

/// Is this an ansible payload at all?
///
/// `PLAY RECAP` and the `PLAY [...] ***` header are unique to the default
/// callback. The `TASK [...] ***` header is accepted on its own: it is
/// specific enough in practice, and the cost of a false positive is bounded
/// by the never-cut rule above, whereas the cost of a false negative is a
/// banner that stays.
///
/// The minimal-callback forms are accepted too, for the same reason with a
/// worse default: without them the filter never fires on a real deployment.
fn looks_like_ansible(output: &str) -> bool {
    if output.contains("PLAY RECAP")
        || output.contains(DEVEL_WARNING)
        || RE_MINIMAL.is_match(first_line(output))
    {
        return true;
    }
    output
        .lines()
        .any(|l| RE_PLAY.is_match(l) || RE_TASK.is_match(l) || RE_MINIMAL.is_match(l))
}

/// First non-blank line, so a leading devel banner cannot hide the marker.
fn first_line(output: &str) -> &str {
    output.lines().find(|l| !l.trim().is_empty()).unwrap_or("")
}

/// Status prefixes ansible prints as `<status>: [host]...`.
///
/// `ok` is listed before the rest and matched with a `:` terminator rather
/// than by prefix, so a hypothetical `okay: [host]` is not counted as `ok`.
static STATUSES: &[&str] = &[
    "ok",
    "changed",
    "skipping",
    "fatal",
    "failed",
    "unreachable",
    "rescued",
    "included",
    "ignoring",
];

/// Statuses that mean something went wrong. Their lines are kept verbatim,
/// payload and all.
const NOTABLE: &[&str] = &["fatal", "failed", "unreachable"];

/// A status reported by the `minimal` callback, if this line is one.
fn minimal_status_of(line: &str) -> Option<(&'static str, bool)> {
    let caps = RE_MINIMAL.captures(line)?;
    let raw = caps.name("status")?.as_str();
    let status: &'static str = MINIMAL_STATUSES.iter().copied().find(|s| *s == raw)?;
    let opens = caps.name("arrow").is_some();
    Some((status, opens))
}

/// Interned so the count can be keyed on a `&'static str` like the default
/// callback's statuses, so one tally can hold both dialects.
static MINIMAL_STATUSES: &[&str] = &[
    "SUCCESS",
    "CHANGED",
    "SKIPPED",
    "FAILED",
    "UNREACHABLE",
    "OK",
];

/// The status this line reports, if it reports one.
fn status_of(line: &str) -> Option<&'static str> {
    for name in STATUSES {
        if let Some(rest) = line.strip_prefix(name) {
            if rest.starts_with(':') {
                return Some(name);
            }
        }
    }
    None
}

/// A classified line. The filter never drops a `Keep`.
enum Line {
    /// Passed through untouched: an unrecognised line, a real warning, an
    /// error, a notable status, or a recap row.
    Keep(String),
    /// A `TASK` header, emitted only if the line after it is a `Keep`.
    Task(String),
    /// A `PLAY` header.
    Play(String),
    /// The `PLAY RECAP` banner line and its rows. Kept verbatim -- this is the
    /// result of the run -- and a hard boundary for the `TASK` lookahead, so
    /// the last task of a play does not keep its header just because the recap
    /// follows it.
    Recap(String),
    /// Counted, not emitted.
    Status(&'static str),
    /// The devel banner, counted, not emitted.
    Banner,
    /// Nothing worth saying.
    Blank,
}

/// Does this status line's `=> {` payload run past the end of the line?
///
/// `ok: [host] => {` is followed by an indented YAML body and a closing `}`,
/// and those continuation lines are unrecognised, so without this they would
/// all be kept as `Keep` and the compaction would do nothing. The single-line
/// form `fatal: [host]: FAILED! => {"changed": true, ...}` does not end in
/// `=> {` and is untouched.
fn opens_block(line: &str) -> bool {
    line.trim_end().ends_with("=> {")
}

/// Consume an indented `=> {` body and its closing brace.
///
/// Stops at the first line that is neither indented nor a lone `}`. Only the
/// body is consumed -- the header line has already been classified, and under
/// the minimal callback a notable header is pushed as a `Keep` first so the
/// failure is never dropped.
fn consume_block(all: &[&str], i: &mut usize) {
    while let Some(next) = all.get(*i) {
        if next.starts_with(' ') || next.starts_with('\t') {
            *i += 1;
        } else if next.trim_end() == "}" {
            *i += 1;
            break;
        } else {
            break;
        }
    }
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() || !looks_like_ansible(trimmed) {
        return None;
    }

    let mut banner_bytes = 0usize;
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    let mut classified: Vec<Line> = Vec::new();
    let mut in_recap = false;

    let all: Vec<&str> = output.lines().collect();
    let mut i = 0;
    while i < all.len() {
        let raw = all[i];
        let line = raw.trim_end();
        i += 1;

        if line.is_empty() {
            classified.push(Line::Blank);
            continue;
        }
        if is_devel_banner(line) {
            banner_bytes += line.len() + 1;
            classified.push(Line::Banner);
            continue;
        }
        if let Some(caps) = RE_PLAY.captures(line) {
            in_recap = false;
            classified.push(Line::Play(caps["name"].to_string()));
            continue;
        }
        if let Some(caps) = RE_TASK.captures(line) {
            in_recap = false;
            classified.push(Line::Task(caps["name"].to_string()));
            continue;
        }
        if RE_RECAP.is_match(line) {
            in_recap = true;
            classified.push(Line::Recap("PLAY RECAP".to_string()));
            continue;
        }
        if in_recap {
            // The recap's per-host rows are the result of the run. Kept whole,
            // including their column padding: the numbers are the output.
            classified.push(Line::Recap(line.to_string()));
            continue;
        }
        // The `minimal` callback, checked before the default callback's
        // `ok:`/`changed:` forms because its lines are a different shape and
        // a real deployment here produces only these.
        if let Some((status, opens)) = minimal_status_of(line) {
            let notable = MINIMAL_NOTABLE.contains(&status);
            // The body is consumed only for a *quiet* status. For `FAILED!` the
            // JSON body is the message -- the assert, the assertion, the path --
            // and dropping it leaves a bare "FAILED!" that says nothing, which
            // is the one outcome worse than not compressing at all.
            if opens && !notable {
                consume_block(&all, &mut i);
            }
            if notable {
                classified.push(Line::Keep(line.to_string()));
            }
            classified.push(Line::Status(status));
            continue;
        }
        if let Some(status) = status_of(line) {
            let notable = NOTABLE.contains(&status);
            if opens_block(line) && !notable {
                consume_block(&all, &mut i);
            }
            // A `fatal:` / `failed:` / `unreachable:` line is BOTH kept
            // verbatim and counted. The `Status` entry carries the count; the
            // `Keep` carries the payload, which is the entire reason the run
            // failed and the one thing the recap does not contain.
            //
            // Dropping it here and reporting only `ok=2 changed=0` is the
            // `npm_list` failure: a compression ratio that looks great because
            // the error is in the discarded part.
            if notable {
                classified.push(Line::Keep(line.to_string()));
            }
            classified.push(Line::Status(status));
            continue;
        }
        if line.starts_with("...") {
            // `...ignoring`, `...item=1`, `...skipping`: continuation markers
            // whose content is on the preceding line. `...ignoring` is counted
            // under the name the recap uses for it, so the tally and the recap
            // row can be compared by eye.
            classified.push(Line::Status(if line.starts_with("...ignoring") {
                "ignoring"
            } else {
                "other"
            }));
            continue;
        }
        classified.push(Line::Keep(line.to_string()));
    }

    for line in &classified {
        if let Line::Status(name) = line {
            match counts.iter_mut().find(|(n, _)| *n == *name) {
                Some((_, c)) => *c += 1,
                None => counts.push((name, 1)),
            }
        }
    }

    if banner_bytes == 0 && counts.is_empty() && !has_kept(&classified) {
        return None;
    }

    // Emit. A `TASK` header survives only when the next non-blank line
    // survived, which is the lookahead described at the top of the module.
    let mut out = String::new();
    let mut kept_any = false;
    let mut idx = 0;
    while idx < classified.len() {
        match &classified[idx] {
            Line::Blank | Line::Banner | Line::Status(_) => {}
            Line::Play(name) => {
                out.push_str("PLAY [");
                out.push_str(name);
                out.push_str("]\n");
                kept_any = true;
            }
            Line::Task(name) => {
                if next_is_kept(&classified, idx + 1) {
                    out.push_str("TASK [");
                    out.push_str(name);
                    out.push_str("]\n");
                    kept_any = true;
                }
            }
            Line::Recap(text) => {
                out.push_str(text);
                out.push('\n');
                kept_any = true;
            }
            Line::Keep(text) => {
                out.push_str(text);
                out.push('\n');
                kept_any = true;
            }
        }
        idx += 1;
    }

    if !kept_any {
        // The payload was nothing but the banner, status lines and fills. Say
        // so rather than returning an empty string: a filter that returns "" is
        // the `(no output)` bug in archive/choppa-compression-bug.md, and it
        // costs the model the line it needed.
        out.push_str("ansible: no result lines\n");
    }

    let mut facts: Vec<String> = Vec::new();
    if banner_bytes > 0 {
        facts.push(format!("removed {banner_bytes} B of devel-version banner"));
    }
    facts.extend(counts.iter().map(|(name, count)| format!("{count} {name}")));
    if facts.is_empty() {
        facts.push("no result lines".to_string());
    }

    // Header first: the banner removal and the counts are what the reader
    // needs before the body, and the claim is made even when the run produced
    // nothing but the banner.
    Some(
        format!("ansible: {}\n{out}", facts.join("; "))
            .trim_end()
            .to_string(),
    )
}

fn has_kept(classified: &[Line]) -> bool {
    classified.iter().any(|l| {
        matches!(
            l,
            Line::Keep(_) | Line::Play(_) | Line::Task(_) | Line::Recap(_)
        )
    })
}

/// Is the next line one this filter keeps?
///
/// `Status` is skipped rather than terminating the search: a `TASK` header
/// followed by a notable status is followed immediately by that status's own
/// `Keep`, and stopping at the `Status` would drop the name of the task that
/// failed. Everything else -- `Recap` included -- terminates it, because a
/// recap row is not something a task header can be said to introduce.
fn next_is_kept(classified: &[Line], from: usize) -> bool {
    classified
        .iter()
        .skip(from)
        .find(|l| !matches!(l, Line::Blank | Line::Status(_)))
        .is_some_and(|l| matches!(l, Line::Keep(_)))
}
