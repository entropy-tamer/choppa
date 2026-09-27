//! Per-sample latency for the audit corpus.
//!
//! `cargo run --release --bin choppa_timing` prints a table of the slowest
//! samples, which is the view that answers "where did the time go" — the
//! whole-corpus mean hides a single filter that costs more than everything
//! else combined. Compare against another checkout by pointing both at the
//! same corpus:
//!
//! ```text
//! git worktree add --detach ../choppa-before HEAD
//! cp -r corpus ../choppa-before/
//! ```

use choppa::Compressor;
use std::time::Instant;
fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let manifest = std::fs::read_to_string(dir.join("manifest.jsonl")).unwrap();
    let mut samples = Vec::new();
    for line in manifest.lines().filter(|l| !l.trim().is_empty()) {
        let id = line
            .split("\"id\":\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_string();
        let cmd = line
            .split("\"command\":\"")
            .nth(1)
            .unwrap()
            .split("\",")
            .next()
            .unwrap()
            .to_string();
        if let Ok(t) = std::fs::read_to_string(dir.join(format!("{id}.txt"))) {
            samples.push((cmd, t));
        }
    }
    let c = Compressor::default();
    let mut rows = Vec::new();
    for (cmd, t) in &samples {
        let mut best = f64::MAX;
        for _ in 0..7 {
            let t0 = Instant::now();
            for _ in 0..20 {
                std::hint::black_box(c.compress(cmd, t, false));
            }
            let el = t0.elapsed().as_secs_f64() / 20.0;
            if el < best {
                best = el;
            }
        }
        rows.push((cmd.clone(), t.len(), best));
    }
    rows.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    println!("{:>9}  {:>10}  command", "bytes", "us/call");
    for (cmd, len, el) in rows.iter().take(14) {
        println!(
            "{:>9}  {:>10.1}  {}",
            len,
            el * 1e6,
            &cmd[..cmd.len().min(74)]
        );
    }
    let total: f64 = rows.iter().map(|r| r.2).sum();
    println!(
        "\nsum over all {} samples: {:.2} ms/pass",
        rows.len(),
        total * 1000.0
    );
}
