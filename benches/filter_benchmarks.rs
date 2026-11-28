use choppa::{Compressor, Config};
use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

fn bench_auto_detect(c: &mut Criterion) {
    let output = include_str!("../test_data/git_status.txt");
    c.bench_function("auto_detect", |b| {
        b.iter(|| choppa::filters::auto_detect::compress(black_box(output), false));
    });
}

fn bench_json_compress(c: &mut Criterion) {
    let output =
        r#"{"users":[{"id":1,"name":"Alice"},{"id":2,"name":"Bob"},{"id":3,"name":"Charlie"}]}"#;
    c.bench_function("json_compress", |b| {
        b.iter(|| {
            choppa::filters::json_compress::compress_json(
                serde_json::from_str(black_box(output)).expect("operation should succeed"),
            )
        });
    });
}

fn bench_compression(c: &mut Criterion) {
    let config = Config::default();
    let compressor = Compressor::new(config);
    let output = include_str!("../test_data/git_status.txt");

    c.bench_function("compress_git_status", |b| {
        b.iter(|| compressor.compress(black_box("git status"), black_box(output), false));
    });
}

fn bench_progress_frames(c: &mut Criterion) {
    let output = include_str!("../tests/fixtures/nsys-export-events-from-session.txt");
    c.bench_function("progress_frames", |b| {
        b.iter(|| choppa::filters::progress::compress(black_box(output)));
    });
}

criterion_group!(
    benches,
    bench_auto_detect,
    bench_json_compress,
    bench_compression,
    bench_progress_frames
);
criterion_main!(benches);
