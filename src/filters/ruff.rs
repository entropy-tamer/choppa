use regex::Regex;
use std::sync::LazyLock;

// Every pattern below is compiled once. `Regex::new` costs tens of
// microseconds; building these per call put a full automaton build inside
// every invocation, and for a filter reached from `auto_detect` that is
// every unrecognised command.

/// `--output-format=concise`: location first, then code and message.
///
/// ```text
/// /tmp/x.py:1:1: I001 Import block is un-sorted or un-formatted
/// ```
static RE_RUFF_CONCISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+):\s+([A-Z]+\d+)\s+(.+)")
        .expect("literal pattern for re_ruff_concise")
});

/// The default renderer, `full`: code and message on the first line, location
/// on the next.
///
/// ```text
/// I001 [*] Import block is un-sorted or un-formatted
///  --> /tmp/x.py:1:1
/// ```
///
/// This was not a format this filter had never heard of — it is the one ruff
/// has defaulted to since 0.2, and `ruff --version` on this host reads
/// `0.16.9`. Matching only `concise` meant every real finding fell through the
/// parse, `problems` came back empty, and the filter answered `no problems`
/// about a payload ending `Found 3 errors.`.
static RE_RUFF_FULL_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    // Ruff's rule codes are not all `XX###`. Beyond `I001`, `F401`, `E501`
    // and `UP007` there is a whole class of kebab-case codes -- `invalid-syntax`
    // above all -- that a parse failure emits. A `[A-Z]+\d+` header matched
    // none of them, so every syntax error went unparsed and became a
    // `no problems` claim. That is the same defect as the original one, one
    // level down: the filter was not merely unaware of ruff's default
    // renderer, it was unaware of ruff's own naming.
    Regex::new(r"^((?:[A-Z]{1,6}\d{1,5}|[a-z][a-z0-9]*(?:-[a-z0-9]+)+))\s*:?\s+(?:\[\*\])?\s*(.+)$")
        .expect("literal pattern for re_ruff_full_header")
});

static RE_RUFF_FULL_LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*-->\s+(.+?):(\d+):(\d+)\s*$")
        .expect("literal pattern for re_ruff_full_location")
});

static RE_RUFF_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Found\s+\d+\s+errors?").expect("literal pattern for re_ruff_summary")
});

static RE_RUFF_FIXABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\d+\s+fixable").expect("literal pattern for re_ruff_fixable")
});

use std::collections::BTreeMap;

/// Recognise ruff's output by its shape rather than by one loose substring.
///
/// `contains("Found")` matched any payload with that word anywhere — a python
/// traceback, a markdown heading, another tool's summary — and each of those
/// was then handed to a filter that could only answer "no problems".
///
/// Line-based, not payload-based. The summary line is anchored at `^`, and in
/// `concise` output `Found N errors.` is the *last* line, so testing the whole
/// payload at once misses every legacy fixture. That regressed here and was
/// caught by the concise case, which is the reason it is still a test.
fn looks_like_ruff_output(output: &str) -> bool {
    if output.contains("All checks passed!") {
        return true;
    }
    output.lines().any(|line| {
        let line = line.trim();
        RE_RUFF_SUMMARY.is_match(line)
            || RE_RUFF_CONCISE.is_match(line)
            || RE_RUFF_FULL_HEADER.is_match(line)
            || RE_RUFF_FULL_LOCATION.is_match(line)
    })
}

/// Placeholder for a finding whose `-->` line was absent, so that the count
/// stays honest. Never printed: it is filtered back out when the summary is
/// built, because a location that does not exist is noise, not information.
const NO_LOCATION: &str = "(no location)";

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        // A linter that printed nothing found nothing. Earned, not assumed —
        // `absence::claim_is_earned` agrees, and says so explicitly.
        return Some("no problems".to_string());
    }
    if !looks_like_ruff_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct RuffProblem {
        file: String,
        line: String,
        code: String,
        msg: String,
    }

    let mut problems: Vec<RuffProblem> = Vec::new();
    let mut fixable_msg = String::new();
    // A `full`-renderer header whose `-->` line has not arrived yet. Kept
    // across lines because the two halves are separate lines by design.
    let mut pending: Option<RuffProblem> = None;

    for line in &lines {
        let line = line.trim_end();

        if RE_RUFF_FIXABLE.is_match(line.trim()) {
            fixable_msg = line.trim().to_string();
            continue;
        }
        if RE_RUFF_SUMMARY.is_match(line.trim()) {
            continue;
        }

        if let Some(caps) = RE_RUFF_FULL_LOCATION
            .is_match(line)
            .then(|| RE_RUFF_FULL_LOCATION.captures(line).expect("matched above"))
        {
            if let Some(problem) = pending.take() {
                let mut problem = problem;
                problem.file = caps[1].to_string();
                problem.line = caps[2].to_string();
                problems.push(problem);
            }
            continue;
        }

        if let Some(caps) = RE_RUFF_CONCISE.captures(line.trim()) {
            problems.push(RuffProblem {
                file: caps[1].to_string(),
                line: caps[2].to_string(),
                code: caps[4].to_string(),
                msg: caps[5].to_string(),
            });
            continue;
        }

        if let Some(caps) = RE_RUFF_FULL_HEADER.captures(line.trim()) {
            // A header without its location — truncated by `head`, or a
            // parse error with no rule code. Report it anyway. Dropping it
            // is what turns a red run into `no problems`.
            if let Some(problem) = pending.take() {
                problems.push(problem);
            }
            pending = Some(RuffProblem {
                file: String::new(),
                line: String::new(),
                code: caps[1].to_string(),
                msg: caps[2].to_string(),
            });
            continue;
        }

        if let Some(problem) = pending.take() {
            problems.push(problem);
        }
    }
    if let Some(problem) = pending.take() {
        problems.push(problem);
    }

    if problems.is_empty() {
        // The verdict is the filter's to make; whether it is *earned* is the
        // pipeline's. `filters::absence` re-derives the claim from this same
        // payload and declines it unless the tool said in its own words that
        // it found nothing. So it is correct for a filter to return the claim
        // here without proving it -- and it is why `golangci_lint` still gets
        // caught despite never being touched.
        return Some("no problems".to_string());
    }

    // Group by code. BTreeMap so the output is already in code order — the
    // previous version collected the keys into a Vec and sorted it, which is
    // the same guarantee with a step in it.
    let mut code_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut code_msg: BTreeMap<String, String> = BTreeMap::new();
    let mut file_set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for p in &problems {
        let loc = if p.file.is_empty() {
            NO_LOCATION.to_string()
        } else if p.line.is_empty() {
            p.file.clone()
        } else {
            format!("{}:{}", p.file, p.line)
        };
        code_map.entry(p.code.clone()).or_default().push(loc);
        if !p.file.is_empty() {
            file_set.insert(p.file.clone());
        }
        code_msg
            .entry(p.code.clone())
            .or_insert_with(|| p.msg.clone());
    }

    let mut out = Vec::new();
    for (code, locs) in &code_map {
        // The message is the actionable half. This filter built `code_msg` and
        // never read it, so `F401 (1): /tmp/x.py:1` reached the model with the
        // reason deleted — the same mistake as `npm_list` dropping the
        // `npm error missing:` lines in the audit note.
        //
        // Locations are listed only when they were actually reported. A
        // truncated payload has none, and twelve repetitions of "(no
        // location)" is worse than the twelve lines it replaced.
        let sites = {
            let known: Vec<&str> = locs
                .iter()
                .map(String::as_str)
                .filter(|l| *l != NO_LOCATION)
                .collect();
            if known.is_empty() {
                String::new()
            } else {
                format!(" [{}]", known.join(", "))
            }
        };
        out.push(format!(
            "{} ({}): {}{}",
            code,
            locs.len(),
            code_msg.get(code).map_or("", String::as_str),
            sites
        ));
    }

    out.push(String::new());
    let files = file_set.len();
    out.push(format!(
        "{} problems in {} files",
        problems.len(),
        if files == 0 { 1 } else { files }
    ));
    if !fixable_msg.is_empty() {
        out.push(fixable_msg);
    }

    let compressed = out.join("\n");
    // Restoring the messages made this text longer than ruff's own concise
    // output for a two-finding run: 132 B in, 145 B out. That is not a
    // formatting bug to be tuned away by dropping the messages again — it is
    // a payload with nothing to compress. A filter that cannot make its input
    // smaller has not compressed anything, so decline and let the raw through
    // rather than pad the model with 145 bytes of worse-than-original summary.
    // (The corpus gate's `grew` counter is what caught this; the same
    // "compression ratio is a metric a filter can win by discarding errors"
    // pressure applies in reverse, to keeping them.)
    if compressed.len() >= trimmed.len() {
        return None;
    }

    Some(compressed)
}
