//! `choppa-audit` — measure what choppa leaves on the table, and prove it did
//! not lose anything that mattered.
//!
//! The audit is two-sided on purpose. Compression ratio alone is a metric a
//! filter can win by throwing away the errors, so every report also carries a
//! **signal-retention** verdict: for each raw line that looks load-bearing
//! (an error, a failure, a panic), did any fingerprint of it survive into the
//! compressed text? A sample that compresses 90% and drops a single `error:`
//! line is a regression, and this tool is what makes that visible.
//!
//! ```text
//! choppa-audit corpus/                       # human table + summary
//! choppa-audit corpus/ --json report.json    # machine-readable
//! choppa-audit corpus/ --top 10              # worst offenders only
//! choppa-audit corpus/ --fail                # exit 1 on any threshold breach
//! ```
//!
//! Thresholds under `--fail` are deliberately generous. The point is to catch
//! a filter that started dropping errors or started *growing* text, not to
//! enforce a byte target that churns with every corpus capture.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use choppa::Compressor;
use choppa::waste::{self, TextMetrics};

/// How much safe waste a sample is allowed to retain under `--fail`.
const MAX_RETAINED_SAFE_RATIO: f64 = 0.02;
/// How much of the raw signal a sample is allowed to lose under `--fail`.
const MAX_LOST_SIGNAL_RATIO: f64 = 0.10;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return ExitCode::SUCCESS;
    }

    let corpus = PathBuf::from(&args[0]);
    let mut json_path: Option<PathBuf> = None;
    let mut top = usize::MAX;
    let mut fail_mode = false;
    let mut show_clean = true;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => {
                i += 1;
                json_path = args.get(i).map(PathBuf::from);
            }
            "--top" => {
                i += 1;
                top = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(10);
            }
            "--fail" => fail_mode = true,
            "--only-flagged" => show_clean = false,
            other => {
                eprintln!("choppa-audit: unknown argument {other}");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let manifest = corpus.join("manifest.jsonl");
    let samples = match load_samples(&manifest) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("choppa-audit: {e}");
            return ExitCode::from(2);
        }
    };

    if samples.is_empty() {
        eprintln!("choppa-audit: no samples in {}", manifest.display());
        eprintln!("choppa-audit: run tools/capture-corpus.sh <dir> first");
        return ExitCode::from(2);
    }

    let compressor = Compressor::default();
    let mut reports: Vec<Report> = samples.iter().map(|s| audit(&compressor, s)).collect();

    // Worst first: retained safe waste, then lost signal, then no-ops.
    reports.sort_by(|a, b| {
        b.retained_safe_pct
            .partial_cmp(&a.retained_safe_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(
                b.lost_signal_pct
                    .partial_cmp(&a.lost_signal_pct)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
            .then(b.waste_after.safe_now().cmp(&a.waste_after.safe_now()))
    });

    let shown: Vec<&Report> = if show_clean {
        reports.iter().take(top).collect()
    } else {
        reports
            .iter()
            .filter(|r| r.is_flagged())
            .take(top)
            .collect()
    };

    print_table(&shown);
    let summary = summarize(&reports);
    print_summary(&summary);

    if let Some(path) = json_path {
        match write_json(&path, &reports, &summary) {
            Ok(()) => println!("\njson: {}", path.display()),
            Err(e) => {
                eprintln!("choppa-audit: writing {}: {e}", path.display());
                return ExitCode::from(2);
            }
        }
    }

    if fail_mode {
        let breaches = breaches(&reports);
        if breaches.is_empty() {
            println!("\n--fail: clean");
            return ExitCode::SUCCESS;
        }
        println!("\n--fail: {} breach(es)", breaches.len());
        for b in &breaches {
            println!("  {b}");
        }
        return ExitCode::from(1);
    }

    ExitCode::SUCCESS
}

// ---------------------------------------------------------------- manifest

struct Sample {
    id: String,
    command: String,
    text: String,
}

fn load_samples(manifest: &Path) -> Result<Vec<Sample>, String> {
    let raw = std::fs::read_to_string(manifest)
        .map_err(|e| format!("reading {}: {e}", manifest.display()))?;

    let mut out = Vec::new();
    for (n, line) in raw.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let id = field(line, "id").map_err(|e| format!("{}:{}: {e}", manifest.display(), n + 1))?;
        let command =
            field(line, "command").map_err(|e| format!("{}:{}: {e}", manifest.display(), n + 1))?;

        let path = manifest
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!("{id}.txt"));
        let text = std::fs::read_to_string(&path).map_err(|e| {
            format!(
                "{}:{}: reading {}: {e}",
                manifest.display(),
                n + 1,
                path.display()
            )
        })?;

        out.push(Sample { id, command, text });
    }
    Ok(out)
}

/// Extract a top-level `"key":"value"` pair.
///
/// The manifest is written by `tools/capture-corpus.sh`, not by a JSON library,
/// and the one field that would need unescaping is `command`. A parser that
/// silently accepted a malformed manifest would turn a capture bug into a
/// misleading audit, so this fails loudly instead.
fn field(line: &str, key: &str) -> Result<String, String> {
    let needle = format!("\"{key}\":\"");
    let start = line
        .find(&needle)
        .ok_or_else(|| format!("no {key} field"))?
        + needle.len();
    let bytes = line.as_bytes();
    let mut out = String::new();
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    return Err(format!("trailing escape in {key}"));
                }
                out.push(match bytes[i] {
                    b'n' => '\n',
                    b't' => '\t',
                    b'r' => '\r',
                    b'"' => '"',
                    b'\\' => '\\',
                    other => other as char,
                });
                i += 1;
            }
            b'"' => return Ok(out),
            other => {
                // Copy the whole UTF-8 scalar, not one byte.
                let len = waste::utf8_len(other);
                out.push_str(&line[i..(i + len).min(line.len())]);
                i += len;
            }
        }
    }
    Err(format!("unterminated {key} field"))
}

// ---------------------------------------------------------------- audit

/// A line that must not silently vanish, expressed as diagnostic *forms*
/// rather than keywords.
///
/// The first version of this was a keyword list containing "error" and
/// "failed", and it produced 136 "lost" lines that were almost entirely false
/// positives: `test result: ok. 22 passed; 0 failed`, a commit message
/// containing the word "asserts", and a file named `ElunaErrors.log` in an
/// `ls` listing. A safety gate that cries wolf gets ignored, so a marker now
/// has to appear where a tool actually puts a diagnostic.
///
/// **Every rule is anchored at column zero.** Real tools print diagnostics
/// flush left — `error[E0308]:`, `FAILED tests/test_x.py::test_y`,
/// `RangeError: Invalid string length` — while the same words inside a commit
/// message or a wrapped paragraph arrive indented. Anchoring is what separates
/// the two; `^\s*` would not, and swallowed three commit bodies whole.
const SIGNAL_RULES: [(&str, &str); 14] = [
    ("rustc-error", r"^error(\[E\d+\])?[:\[]"),
    ("error-colon", r"\berror:\s"),
    ("py-exception", r"^[A-Z][A-Za-z0-9_]*(Error|Exception):\s"),
    ("traceback", r"Traceback \(most recent call last\)"),
    ("panic", r"\bpanicked at\b|\bthread '.*' panicked\b"),
    ("segfault", r"\b(Segmentation fault|core dumped)\b"),
    ("rustc-warning", r"^warning[:\[]"),
    ("failure", r"^FAIL\b|^FAILED\s|status=\d+/FAILURE"),
    (
        "test-failed-nonzero",
        r"\b[1-9]\d* failed\b|\bfailures?: [1-9]",
    ),
    (
        "assertion-failed",
        r"\bassertion\b.*\bfailed\b|\bExpected\b.*\bbut (got|found)\b",
    ),
    ("pytest-f", r"^FAILED\s+\S+::"),
    ("npm-error", r"^npm (error|ERR!)"),
    (
        "pm-lifecycle",
        r"\b(ELIFECYCLE|ELSPROBLEMS|ENOTFOUND|EAI_AGAIN|ETIMEDOUT)\b",
    ),
    ("test-marker", r"[\u{2717}\u{2715}\u{00d7}]"),
];

/// Lines that look like signal but are not.
///
/// `0 failed` inside a passing summary is the single largest source of noise:
/// every test runner prints it, including on a green run.
const SIGNAL_EXCLUSIONS: [&str; 6] = [
    r"test result:\s*ok\.",
    r"\b0 failed\b",
    r"\b0 errors?\b",
    r"^\s*\d*\s*\|\s", // compiler source-excerpt context
    r"^\s*(Compiling|Finished|Building|Downloading|Installing)\b",
    // A pointer to a log file that will not exist by the time anyone reads the
    // transcript, not a diagnostic. `npm_list` drops these on purpose; the
    // audit has to agree or the gate fires forever on a decision, not a defect.
    r"^npm error A complete log of this run can be found in",
];

/// Keyword-level mentions, tracked for coverage rather than safety.
///
/// Losing a mention is often the whole point of a filter — a `git log` that
/// keeps all 914 commit bodies is not compressing anything. This number is
/// reported, never gated.
const MENTION_MARKERS: [&str; 12] = [
    "error",
    "warn",
    "fail",
    "panic",
    "deprecat",
    "todo",
    "assert",
    "expected",
    "cannot",
    "missing",
    "not found",
    "denied",
];

struct Report {
    id: String,
    command: String,
    filter_used: String,
    raw_bytes: usize,
    out_bytes: usize,
    waste_before: TextMetrics,
    waste_after: TextMetrics,
    /// Safe waste the filter left in the output, in bytes.
    retained_safe: usize,
    /// Safe waste still present as a share of the output, 0.0..=1.0.
    retained_safe_pct: f64,
    /// Blank-line bytes recoverable by collapsing runs.
    blank_collapsible: usize,
    /// Indentation recoverable by a per-block common-prefix dedent.
    dedentable: usize,
    /// Interior alignment + non-ASCII. Real content, reported not stripped.
    semantic_after: usize,
    signal_total: usize,
    signal_lost: usize,
    lost_signal_pct: f64,
    /// `(rule_name, line)` pairs, for triage.
    lost_samples: Vec<(String, String)>,
    /// Keyword-level coverage. Informational: losing a mention is usually the
    /// entire point of a filter.
    mention_total: usize,
    mention_lost: usize,
    /// The filter returned the input unchanged.
    is_noop: bool,
    /// The filter made the text bigger.
    grew: bool,
    used_auto_detect: bool,
    duration_ms: u64,
    redactions: usize,
    /// Text the audit could not classify, i.e. `total - sum(buckets)`.
    unaccounted: usize,
}

impl Report {
    fn is_flagged(&self) -> bool {
        self.retained_safe_pct > MAX_RETAINED_SAFE_RATIO
            || self.lost_signal_pct > MAX_LOST_SIGNAL_RATIO
            || self.grew
            || self.signal_lost > 0
    }
}

fn audit(compressor: &Compressor, s: &Sample) -> Report {
    let result = compressor.compress(&s.command, &s.text, false);
    let filter_used = result
        .as_ref()
        .map_or_else(|| "none".to_string(), |r| r.filter_used.clone());
    let out = result
        .as_ref()
        .map_or_else(|| s.text.clone(), |r| r.compressed.clone());

    let waste_before = waste::analyze(&s.text);
    let waste_after = waste::analyze(&out);

    let (signal_total, lost_samples) = signal_retention(&s.text, &out);
    let signal_lost = lost_samples.len();
    let (mention_total, mention_lost) = mention_retention(&s.text, &out);
    let lost_signal_pct = if signal_total == 0 {
        0.0
    } else {
        signal_lost as f64 / signal_total as f64
    };

    let retained_safe = waste_after.safe_now();
    let retained_safe_pct = if out.is_empty() {
        0.0
    } else {
        retained_safe as f64 / out.len() as f64
    };

    let accounted = waste_after.classified();

    Report {
        id: s.id.clone(),
        command: s.command.clone(),
        filter_used: filter_used.clone(),
        raw_bytes: s.text.len(),
        out_bytes: out.len(),
        waste_before,
        waste_after,
        retained_safe,
        retained_safe_pct,
        blank_collapsible: TextMetrics::blank_line_savings(&out),
        dedentable: TextMetrics::dedentable(&out, 2),
        semantic_after: waste_after.semantic(),
        signal_total,
        signal_lost,
        lost_signal_pct,
        lost_samples,
        mention_total,
        mention_lost,
        is_noop: out == s.text,
        grew: out.len() > s.text.len(),
        used_auto_detect: filter_used == "auto_detect",
        duration_ms: result.as_ref().map_or(0, |r| r.duration_ms),
        redactions: result.as_ref().map_or(0, |r| r.redactions),
        unaccounted: waste_after.total_bytes.saturating_sub(accounted),
    }
}

/// Fingerprint a line down to its content-bearing words.
///
/// Two lines are considered the same signal when the rare content words they
/// share are the same. That survives reformatting, reordering, truncation,
/// whitespace collapse and summarisation — the transformations choppa is
/// allowed to perform — while still failing when the content itself changes.
/// [`FORM_WORDS`] are excluded so that a rolled-up line is recognised as the
/// same fact wearing different words.
fn fingerprint(line: &str) -> Vec<String> {
    words(line)
        .map(str::to_ascii_lowercase)
        .filter(|w| !FORM_WORDS.contains(&w.as_str()))
        .collect()
}

/// Split on anything that is not an identifier character, so a file path or a
/// dotted symbol survives as one token.
fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
        .filter(|w| w.len() > 2)
}

/// Words that belong to a tool's *reporting form* rather than to the content
/// being reported.
///
/// Without this, the audit could not tell "re-expressed" from "discarded".
/// rustc's `warning: \`tod-embed\` (lib) generated 3 warnings` is summarised by
/// choppa as `tod-embed/lib(3)` — the crate and the count survive, the words
/// "generated" and "warnings" do not, and the fingerprint test called that a
/// loss. It is not one: those two words identify the *line kind*, and every
/// line of that kind shares them.
///
/// Real losses still fail, because a dropped diagnostic's identity lives in its
/// rare words — a lint name, a symbol, a file path — and those are never on
/// this list.
///
/// `run` and `to` are here for the same reason as the rest: rustc's rollup
/// template is "(run `<cmd>` to apply N suggestions)", and a summary that keeps
/// the command has kept the content.
const FORM_WORDS: [&str; 16] = [
    "warning",
    "warnings",
    "error",
    "errors",
    "emitted",
    "generated",
    "duplicate",
    "suggestion",
    "suggestions",
    "apply",
    "failed",
    "failure",
    "cargo",
    "message",
    "run",
    "for",
];

struct Rule {
    name: &'static str,
    re: regex::Regex,
}

fn rules() -> &'static [Rule] {
    static RULES: std::sync::LazyLock<Vec<Rule>> = std::sync::LazyLock::new(|| {
        SIGNAL_RULES
            .iter()
            .map(|(name, pat)| Rule {
                name,
                re: regex::Regex::new(pat)
                    .unwrap_or_else(|e| panic!("bad signal rule {name}: {e}")),
            })
            .collect()
    });
    &RULES
}

fn exclusions() -> &'static [regex::Regex] {
    static EX: std::sync::LazyLock<Vec<regex::Regex>> = std::sync::LazyLock::new(|| {
        SIGNAL_EXCLUSIONS
            .iter()
            .filter_map(|p| regex::Regex::new(p).ok())
            .collect()
    });
    &EX
}

/// Does this line carry a hard diagnostic, in a form a tool actually emits?
fn signal_rule(line: &str) -> Option<&'static str> {
    if exclusions().iter().any(|re| re.is_match(line)) {
        return None;
    }
    rules().iter().find(|r| r.re.is_match(line)).map(|r| r.name)
}

/// Return `(distinct_signal_lines, lost_distinct_signal_lines)`.
///
/// **Distinct** on purpose. A service logging the same `status=1/FAILURE` every
/// thirty seconds is not carrying thirty pieces of information, and a filter
/// that keeps one copy has lost nothing. Counting occurrences would have made
/// the metric reward the opposite of the right behaviour.
fn signal_retention(raw: &str, compressed: &str) -> (usize, Vec<(String, String)>) {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for w in words(compressed) {
        *counts.entry(w.to_ascii_lowercase()).or_insert(0) += 1;
    }
    let occurrences = |w: &str| counts.get(w).copied().unwrap_or(0);

    // Normalise away the parts of a log line that vary between repeats: the
    // timestamp and the pid. Two lines that differ only there are one signal.
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut total = 0;
    let mut lost: Vec<(String, String)> = Vec::new();

    for line in raw.lines() {
        let Some(rule) = signal_rule(line) else {
            continue;
        };
        let fp = fingerprint(line);
        if fp.is_empty() {
            continue;
        }
        if !seen.insert(fp.join(" ")) {
            continue;
        }
        total += 1;

        let mut rare: Vec<&String> = fp.iter().collect();
        rare.sort_by_key(|w| occurrences(w));
        let survived = rare.iter().take(3).all(|w| counts.contains_key(w.as_str()));

        if !survived {
            lost.push((rule.to_string(), line.trim().to_string()));
        }
    }

    (total, lost)
}

/// Keyword-level coverage, informational only.
fn mention_retention(raw: &str, compressed: &str) -> (usize, usize) {
    let lower = compressed.to_ascii_lowercase();
    let mut total = 0;
    let mut lost = 0;
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for line in raw.lines() {
        let l = line.to_ascii_lowercase();
        if !MENTION_MARKERS.iter().any(|m| l.contains(m)) {
            continue;
        }
        let fp = fingerprint(line);
        if fp.is_empty() || !seen.insert(fp.join(" ")) {
            continue;
        }
        total += 1;
        let survivors = fp
            .iter()
            .filter(|w| w.len() > 4 && lower.contains(w.as_str()))
            .count();
        if survivors == 0 {
            lost += 1;
        }
    }

    (total, lost)
}

// ---------------------------------------------------------------- output

fn print_table(reports: &[&Report]) {
    println!(
        "{:<26} {:<17} {:>8} {:>8} {:>7} {:>7} {:>6} {:>6} {:>5}",
        "sample", "filter", "raw", "out", "ratio", "waste%", "sig%", "flag", "ms"
    );
    println!("{}", "-".repeat(96));

    for r in reports {
        let ratio = if r.raw_bytes == 0 {
            100.0
        } else {
            r.out_bytes as f64 / r.raw_bytes as f64 * 100.0
        };
        let mut flags = String::new();
        if r.signal_lost > 0 {
            let _ = write!(flags, "sig{} ", r.signal_lost);
        }
        if r.grew {
            flags.push_str("grew ");
        }
        if r.is_noop {
            flags.push_str("noop ");
        }
        if r.used_auto_detect {
            flags.push_str("auto ");
        }
        if r.retained_safe > 64 {
            flags.push_str("waste ");
        }
        let filter = if r.filter_used.len() > 17 {
            "…"
        } else {
            &r.filter_used
        };

        println!(
            "{:<26} {:<17} {:>8} {:>8} {:>6.1}% {:>6.2}% {:>5.1}% {:<6} {:>5}",
            truncate(&r.id, 26),
            filter,
            r.raw_bytes,
            r.out_bytes,
            ratio,
            r.retained_safe_pct * 100.0,
            r.lost_signal_pct * 100.0,
            flags.trim(),
            r.duration_ms
        );
    }
}

#[derive(Default)]
struct Summary {
    samples: usize,
    raw_bytes: usize,
    out_bytes: usize,
    /// Safe waste still present in compressed output, summed.
    retained_safe: usize,
    /// Safe waste in the raw captures, summed. The denominator for "how much
    /// of the available win was actually taken".
    available_safe: usize,
    blank_collapsible: usize,
    dedentable: usize,
    ansi_retained: usize,
    nonascii_retained: usize,
    signal_total: usize,
    signal_lost: usize,
    mention_total: usize,
    mention_lost: usize,
    noops: usize,
    grew: usize,
    auto_detects: usize,
    unaccounted: usize,
    by_filter: BTreeMap<String, (usize, usize, usize)>, // samples, raw, out
    worst: Vec<String>,
    lossy: Vec<String>,
}

fn summarize(reports: &[Report]) -> Summary {
    let mut s = Summary {
        samples: reports.len(),
        ..Summary::default()
    };

    for r in reports {
        s.raw_bytes += r.raw_bytes;
        s.out_bytes += r.out_bytes;
        s.retained_safe += r.retained_safe;
        s.available_safe += r.waste_before.safe_now();
        s.blank_collapsible += r.blank_collapsible;
        s.dedentable += r.dedentable;
        s.ansi_retained += r.waste_after.ansi_bytes;
        s.nonascii_retained += r.waste_after.nonascii_bytes;
        s.signal_total += r.signal_total;
        s.signal_lost += r.signal_lost;
        s.mention_total += r.mention_total;
        s.mention_lost += r.mention_lost;
        s.unaccounted += r.unaccounted;
        if r.is_noop {
            s.noops += 1;
        }
        if r.grew {
            s.grew += 1;
        }
        if r.used_auto_detect {
            s.auto_detects += 1;
        }
        if r.signal_lost > 0 {
            s.lossy.push(r.id.clone());
        }
        if r.retained_safe >= 64 {
            s.worst.push(r.id.clone());
        }

        let e = s
            .by_filter
            .entry(r.filter_used.clone())
            .or_insert((0, 0, 0));
        e.0 += 1;
        e.1 += r.raw_bytes;
        e.2 += r.out_bytes;
    }

    s.worst.sort();
    s.lossy.sort();
    s
}

fn print_summary(s: &Summary) {
    let ratio = pct(s.out_bytes, s.raw_bytes);
    let available = pct(
        s.retained_safe + s.available_safe - s.retained_safe,
        s.raw_bytes.max(1),
    );
    let retained_pct = pct(s.retained_safe, s.out_bytes.max(1));
    let taken = if s.available_safe + s.retained_safe == 0 {
        100.0
    } else {
        100.0 - (s.retained_safe as f64 / (s.available_safe + s.retained_safe) as f64 * 100.0)
    };

    println!("\n=== corpus ===");
    println!("samples            {}", s.samples);
    println!(
        "raw -> out         {} -> {} B ({ratio:.1}% of raw)",
        s.raw_bytes, s.out_bytes
    );
    println!(
        "safe waste in raw  {} B ({available:.2}% of raw)",
        s.available_safe
    );
    println!(
        "safe waste in out  {} B ({retained_pct:.2}% of out) — {taken:.0}% of available taken",
        s.retained_safe
    );
    println!(
        "  of which ANSI    {} B   (escapes surviving into context)",
        s.ansi_retained
    );
    println!(
        "opportunities      {} B blank-collapse, {} B per-block dedent",
        s.blank_collapsible, s.dedentable
    );
    println!(
        "non-ASCII kept     {} B (content; also the homoglyph surface)",
        s.nonascii_retained
    );
    println!(
        "signal retention   {}/{} lines kept ({})",
        s.signal_total - s.signal_lost,
        s.signal_total,
        if s.signal_lost == 0 {
            "clean".to_string()
        } else {
            format!("{} LOST", s.signal_lost)
        }
    );
    println!(
        "filters            {} auto-detect, {} no-op, {} grew",
        s.auto_detects, s.noops, s.grew
    );
    if s.unaccounted > 0 {
        println!(
            "unaccounted bytes  {} B (metric bug — investigate)",
            s.unaccounted
        );
    }

    println!("\n=== by filter (samples, raw -> out) ===");
    let mut rows: Vec<_> = s.by_filter.iter().collect();
    rows.sort_by_key(|(_, v)| std::cmp::Reverse(v.1));
    for (name, (n, raw, out)) in rows.iter().take(20) {
        println!(
            "{name:<20} {n:>3}  {raw:>8} -> {out:>8}  ({})",
            pct(*out, *raw)
        );
    }

    if !s.lossy.is_empty() {
        println!("\n=== signal loss ===");
        for id in &s.lossy {
            println!("  {id}");
        }
    }
}

fn breaches(reports: &[Report]) -> Vec<String> {
    let mut out = Vec::new();
    for r in reports {
        if r.signal_lost > 0 {
            out.push(format!(
                "{}: dropped {} signal line(s)",
                r.id, r.signal_lost
            ));
        }
        if r.grew {
            out.push(format!(
                "{}: output grew {} -> {} B",
                r.id, r.raw_bytes, r.out_bytes
            ));
        }
        if r.retained_safe_pct > MAX_RETAINED_SAFE_RATIO {
            out.push(format!(
                "{}: retained {} B safe waste ({:.2}% of out)",
                r.id,
                r.retained_safe,
                r.retained_safe_pct * 100.0
            ));
        }
        if r.unaccounted > 0 {
            out.push(format!("{}: {} unaccounted bytes", r.id, r.unaccounted));
        }
    }
    out
}

fn write_json(path: &Path, reports: &[Report], s: &Summary) -> std::io::Result<()> {
    let samples: Vec<serde_json::Value> = reports
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "command": r.command,
                "filter": r.filter_used,
                "raw_bytes": r.raw_bytes,
                "out_bytes": r.out_bytes,
                "safe_waste_out": r.retained_safe,
                "retained_safe_pct": r.retained_safe_pct,
                "blank_collapsible": r.blank_collapsible,
                "dedentable": r.dedentable,
                "semantic_after": r.semantic_after,
                "ansi_out": r.waste_after.ansi_bytes,
                "nonascii_out": r.waste_after.nonascii_bytes,
                "leading_ws_out": r.waste_after.leading_ws_bytes,
                "interior_ws_out": r.waste_after.interior_ws_bytes,
                "blank_lines_out": r.waste_after.blank_lines,
                "content_out": r.waste_after.content_bytes,
                "signal_total": r.signal_total,
                "signal_lost": r.signal_lost,
                "lost_signal_pct": r.lost_signal_pct,
                "mention_total": r.mention_total,
                "mention_lost": r.mention_lost,
                "noop": r.is_noop,
                "grew": r.grew,
                "auto_detect": r.used_auto_detect,
                "duration_ms": r.duration_ms,
                "redactions": r.redactions,
                "unaccounted": r.unaccounted,
                "lost": r.lost_samples,
            })
        })
        .collect();

    let doc = serde_json::json!({
        "summary": {
            "samples": s.samples,
            "raw_bytes": s.raw_bytes,
            "out_bytes": s.out_bytes,
            "safe_waste_in_raw": s.available_safe,
            "safe_waste_in_out": s.retained_safe,
            "blank_collapsible": s.blank_collapsible,
            "dedentable": s.dedentable,
            "ansi_retained": s.ansi_retained,
            "nonascii_retained": s.nonascii_retained,
            "signal_total": s.signal_total,
            "signal_lost": s.signal_lost,
            "mention_total": s.mention_total,
            "mention_lost": s.mention_lost,
            "noops": s.noops,
            "grew": s.grew,
            "auto_detects": s.auto_detects,
            "unaccounted": s.unaccounted,
        },
        "samples": samples,
    });

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap_or_default())
}

fn pct(num: usize, den: usize) -> f64 {
    if den == 0 {
        100.0
    } else {
        num as f64 / den as f64 * 100.0
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 1).collect::<String>() + "…"
    }
}

fn print_help() {
    let mut stdin = String::new();
    let _ = std::io::stdin().read_to_string(&mut stdin);
    println!(
        r#"choppa-audit — measure residual waste and signal retention

USAGE
  choppa-audit <corpus-dir> [--json <file>] [--top N] [--only-flagged] [--fail]

OPTIONS
  --json <file>     write the full machine-readable report
  --top N           show only the N worst samples (default: all)
  --only-flagged    show only samples that breach a threshold
  --fail            exit 1 when any threshold is breached
  --help            this text

THRESHOLDS (--fail)
  retained safe waste  <= {MAX_RETAINED_SAFE_RATIO:.1}% of output bytes
  lost signal lines    <= {MAX_LOST_SIGNAL_RATIO:.0}% of signal lines
  grew                 never
  unaccounted bytes    never (a metric bug, not a data property)

The corpus is produced by tools/capture-corpus.sh, which runs read-only
commands across local projects and stores their merged output verbatim."#
    );
}
