use choppa::{Compressor, Config};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use std::hint::black_box;

fn bench_json_compression(c: &mut Criterion) {
    let large_json = r#"{"users":[{"id":1,"name":"Alice","email":"alice@example.com"},{"id":2,"name":"Bob","email":"bob@example.com"},{"id":3,"name":"Charlie","email":"charlie@example.com"},{"id":4,"name":"Diana","email":"diana@example.com"},{"id":5,"name":"Eve","email":"eve@example.com"},{"id":6,"name":"Frank","email":"frank@example.com"},{"id":7,"name":"Grace","email":"grace@example.com"},{"id":8,"name":"Henry","email":"henry@example.com"},{"id":9,"name":"Ivy","email":"ivy@example.com"},{"id":10,"name":"Jack","email":"jack@example.com"}]}"#.repeat(10);

    let mut group = c.benchmark_group("json_compression");

    group.bench_with_input(
        BenchmarkId::from_parameter(large_json.len()),
        &large_json,
        |b, input| {
            let compressor = Compressor::new(Config::default());
            b.iter(|| black_box(compressor.compress("test", input, false)));
        },
    );

    group.finish();
}

fn bench_git_status_compression(c: &mut Criterion) {
    let git_status = "On branch main
Your branch is up to date with 'origin/main'.

Changes not staged for commit:
  modified:   src/main.rs
  modified:   src/lib.rs
  modified:   Cargo.toml
  modified:   README.md
  modified:   tests/integration_test.rs
  modified:   benches/compression_bench.rs
  modified:   src/config/mod.rs
  modified:   src/filters/mod.rs
  modified:   src/filters/auto_detect.rs
  modified:   src/filters/json_compress.rs
  modified:   src/filters/log_pattern.rs
  modified:   src/filters/sanity_guards.rs
  modified:   src/filters/redact.rs
  modified:   src/compression.rs
  modified:   src/lib.rs
  modified:   CHANGELOG.md
  modified:   .gitignore
  modified:   Cargo.toml
  modified:   README.md
  modified:   tests/integration_test.rs
  modified:   benches/compression_bench.rs"
        .repeat(5);

    let mut group = c.benchmark_group("git_status_compression");

    group.bench_with_input(
        BenchmarkId::from_parameter(git_status.len()),
        &git_status,
        |b, input| {
            let compressor = Compressor::new(Config::default());
            b.iter(|| black_box(compressor.compress("git status", input, false)));
        },
    );

    group.finish();
}

fn bench_log_compression(c: &mut Criterion) {
    let log_output = "2024-04-16T10:30:00.123Z INFO  Starting service
2024-04-16T10:30:00.456Z INFO  Loading configuration
2024-04-16T10:30:01.789Z INFO  Configuration loaded
2024-04-16T10:30:02.012Z INFO  Connecting to database
2024-04-16T10:30:02.345Z INFO  Database connection established
2024-04-16T10:30:03.678Z INFO  Starting HTTP server
2024-04-16T10:30:04.901Z INFO  HTTP server started on port 8080
2024-04-16T10:30:05.234Z INFO  Ready to accept connections
2024-04-16T10:30:06.567Z INFO  New connection from 192.168.1.100
2024-04-16T10:30:07.890Z INFO  Processing request
2024-04-16T10:30:08.123Z INFO  Request processed successfully
2024-04-16T10:30:09.456Z INFO  Connection closed
2024-04-16T10:30:10.789Z INFO  New connection from 192.168.1.101
2024-04-16T10:30:11.012Z INFO  Processing request
2024-04-16T10:30:12.345Z INFO  Request processed successfully
2024-04-16T10:30:13.678Z INFO  Connection closed"
        .repeat(10);

    let mut group = c.benchmark_group("log_compression");

    group.bench_with_input(
        BenchmarkId::from_parameter(log_output.len()),
        &log_output,
        |b, input| {
            let compressor = Compressor::new(Config::default());
            b.iter(|| black_box(compressor.compress("test", input, false)));
        },
    );

    group.finish();
}

criterion_group!(
    benches,
    bench_json_compression,
    bench_git_status_compression,
    bench_log_compression
);
criterion_main!(benches);
