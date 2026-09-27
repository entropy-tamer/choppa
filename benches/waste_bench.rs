//! Benchmarks for the waste accounting and the hot path it sits on.
//!
//! Run with `cargo bench --bench waste_bench`.
//!
//! The `sanitize_*` group is an A/B, not a benchmark of current code. It keeps
//! the pre-optimisation implementation next to the current one so the claimed
//! win stays checkable: the old form called `Regex::replace_all` ten times per
//! payload, and each call allocated a fresh `String` whether or not anything
//! matched. If someone changes `sanitize_text` again, these two numbers are
//! what says whether the change was worth making.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use std::hint::black_box;

use choppa::Compressor;
use choppa::filters::redact;
use choppa::waste;

// ---------------------------------------------------------------- fixtures

/// Load the audit corpus, if it has been captured.
///
/// Benches must not fail on a fresh clone, so a missing corpus degrades to a
/// couple of inline strings rather than panicking. The point of the corpus is
/// that it is *real*; a synthetic string would flatter every number here.
fn corpus() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.jsonl")) else {
        return vec![
            (
                "git log".to_string(),
                (0..80)
                    .map(|i| format!("commit {i:040}\nAuthor: A <a@b.c>\nDate: today\n\n    message {i}\n"))
                    .collect::<String>(),
            ),
            (
                "cargo build".to_string(),
                (0..200)
                    .map(|i| format!("   Compiling crate-{i} v0.1.0 (/tmp/x)\nwarning: unused variable: `v{i}`\n  --> src/lib.rs:{i}:5\n"))
                    .collect::<String>(),
            ),
        ];
    };

    let mut out = Vec::new();
    for line in manifest.lines().filter(|l| !l.trim().is_empty()) {
        let Some(id) = between(line, "\"id\":\"", "\"") else {
            continue;
        };
        let Some(command) = between(line, "\"command\":\"", "\",") else {
            continue;
        };
        if let Ok(text) = std::fs::read_to_string(dir.join(format!("{id}.txt"))) {
            out.push((command.to_string(), text));
        }
    }
    out
}

/// Cheap extraction of one JSON string field from a manifest line.
fn between<'a>(line: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let s = line.find(start)? + start.len();
    let e = line[s..].find(end)? + s;
    Some(&line[s..e])
}

fn bench_analyze(c: &mut Criterion) {
    let corpus = corpus();
    let mut group = c.benchmark_group("waste/analyze");
    for (name, text) in &corpus {
        if text.len() < 512 {
            continue;
        }
        group.throughput(Throughput::Bytes(text.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(name), text, |b, t| {
            b.iter(|| waste::analyze(black_box(t)));
        });
    }
    group.finish();
}

fn bench_strip_safe(c: &mut Criterion) {
    let corpus = corpus();
    let mut group = c.benchmark_group("waste/strip_safe");
    for (name, text) in &corpus {
        if text.len() < 512 {
            continue;
        }
        group.throughput(Throughput::Bytes(text.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(name), text, |b, t| {
            b.iter(|| waste::strip_safe(black_box(t)));
        });
    }
    group.finish();
}

// ---------------------------------------------------------------- sanitize A/B

// The pre-optimisation implementation, verbatim in behaviour: ten chained
// `replace_all` calls, each producing an owned String whether it matched or not.
mod baseline {
    use regex::{Captures, Regex};
    use std::sync::LazyLock;

    static PRIVATE_KEY_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)-----BEGIN [^\r\n]+ PRIVATE KEY-----.*?-----END [^\r\n]+ PRIVATE KEY-----")
            .unwrap()
    });
    static KNOWN_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"\b(?:AKIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{36,}|xox[baprs]-[A-Za-z0-9-]{10,})\b",
        )
        .unwrap()
    });
    static BEARER_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)((?:authorization|proxy-authorization)\s*:\s*bearer\s+)[A-Za-z0-9._~+/=-]{12,}",
        )
        .unwrap()
    });
    static QUOTED_ASSIGNMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)((?:password|passwd|secret|token|api[_-]?key|client[_-]?secret|private[_-]?key)\s*[:=]\s*)(["'])([^"']{6,})(["'])"#).unwrap()
    });
    static UNQUOTED_ASSIGNMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)((?:password|passwd|secret|token|api[_-]?key|client[_-]?secret|private[_-]?key)\s*[:=]\s*)[^\s\"',;}\]]{6,}"#).unwrap()
    });
    static JSON_ASSIGNMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(\"[^\"]*(?:password|passwd|secret|token|api[_-]?key|client[_-]?secret|private[_-]?key)[^\"]*\"\s*:\s*\")([^\"]*)(\")"#).unwrap()
    });
    static DEFAULT_SECRET_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)(\bdefault\s*\(\s*["'])[^"']{6,}(["']\s*\))"#).unwrap());
    static URL_CREDENTIALS_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(https?://[^/\s:@]+:)[^@\s/]+@").unwrap());
    static ENVIRONMENT_VALUE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^([A-Z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL|PRIVATE|AUTH|COOKIE|SESSION|VAULT)[A-Z0-9_]*=)\S+$").unwrap()
    });

    fn replace_with<F>(text: &str, pattern: &Regex, replacement: F) -> String
    where
        F: Fn(&Captures<'_>) -> String,
    {
        pattern
            .replace_all(text, |c: &Captures<'_>| replacement(c))
            .into_owned()
    }

    pub fn sanitize_text(text: &str) -> String {
        let mut r = text.to_string();
        r = replace_with(&r, &PRIVATE_KEY_RE, |_| {
            "[REDACTED:private-key]".to_string()
        });
        r = replace_with(&r, &KNOWN_TOKEN_RE, |_| "[REDACTED:token]".to_string());
        r = replace_with(&r, &BEARER_RE, |c| format!("{}[REDACTED:token]", &c[1]));
        r = replace_with(&r, &QUOTED_ASSIGNMENT_RE, |c| {
            format!("{}{}[REDACTED:credential]{}", &c[1], &c[2], &c[4])
        });
        r = replace_with(&r, &UNQUOTED_ASSIGNMENT_RE, |c| {
            format!("{}[REDACTED:credential]", &c[1])
        });
        r = replace_with(&r, &JSON_ASSIGNMENT_RE, |c| {
            format!("{}[REDACTED:credential]{}", &c[1], &c[3])
        });
        r = replace_with(&r, &DEFAULT_SECRET_RE, |c| {
            format!("{}[REDACTED:default]{}", &c[1], &c[2])
        });
        r = replace_with(&r, &URL_CREDENTIALS_RE, |c| {
            format!("{}[REDACTED:credentials]@", &c[1])
        });
        r = replace_with(&r, &ENVIRONMENT_VALUE_RE, |c| {
            format!("{}[REDACTED:environment]", &c[1])
        });
        r
    }
}

fn bench_sanitize_ab(c: &mut Criterion) {
    let corpus = corpus();
    let clean: Vec<&(String, String)> = corpus
        .iter()
        .filter(|(_, t)| t.len() >= 2048)
        .take(6)
        .collect();
    if clean.is_empty() {
        return;
    }

    let mut group = c.benchmark_group("sanitize/ab");

    group.bench_function("baseline_chained_replace_all", |b| {
        for (_, text) in &clean {
            b.iter(|| baseline::sanitize_text(black_box(text)));
        }
    });
    group.bench_function("current_apply_in_place", |b| {
        for (_, text) in &clean {
            b.iter(|| redact::sanitize_text(black_box(text)));
        }
    });
    group.finish();
}

// ---------------------------------------------------------------- end to end

fn bench_compress_corpus(c: &mut Criterion) {
    let corpus = corpus();
    let total: usize = corpus.iter().map(|(_, t)| t.len()).sum();
    let compressor = Compressor::default();

    let mut group = c.benchmark_group("compress/whole_corpus");
    group.throughput(Throughput::Bytes(total as u64));
    group.bench_function("all_samples", |b| {
        b.iter(|| {
            let mut sink = 0usize;
            for (command, text) in &corpus {
                if let Some(r) = compressor.compress(black_box(command), black_box(text), false) {
                    sink += r.compressed.len();
                }
            }
            sink
        });
    });
    group.finish();
}

/// The largest corpus samples on their own, since per-call cost is what a
/// daemon pays and a mean over 65 samples hides the tail.
fn bench_compress_worst(c: &mut Criterion) {
    let mut corpus = corpus();
    corpus.sort_by_key(|(_, t)| std::cmp::Reverse(t.len()));
    corpus.truncate(5);
    let compressor = Compressor::default();

    let mut group = c.benchmark_group("compress/largest");
    for (command, text) in &corpus {
        group.throughput(Throughput::Bytes(text.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(command), text, |b, t| {
            b.iter(|| compressor.compress(black_box(command), black_box(t), false));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_analyze,
    bench_strip_safe,
    bench_sanitize_ab,
    bench_compress_corpus,
    bench_compress_worst
);
criterion_main!(benches);
