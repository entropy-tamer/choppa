use criterion::{criterion_group, criterion_main, Criterion};
use choppa::{Compressor, Config};
use std::hint::black_box;

fn bench_overhead_small(c: &mut Criterion) {
    let config = Config::default();
    let compressor = Compressor::new(config);
    let output = "small output";

    c.bench_function("overhead_small", |b| {
        b.iter(|| {
            compressor.compress(black_box("echo"), black_box(output), false)
        });
    });
}

fn bench_overhead_medium(c: &mut Criterion) {
    let config = Config::default();
    let compressor = Compressor::new(config);
    let output = "a\n".repeat(100);

    c.bench_function("overhead_medium", |b| {
        b.iter(|| {
            compressor.compress(black_box("echo"), black_box(&output), false)
        });
    });
}

fn bench_overhead_large(c: &mut Criterion) {
    let config = Config::default();
    let compressor = Compressor::new(config);
    let output = "a\n".repeat(1000);

    c.bench_function("overhead_large", |b| {
        b.iter(|| {
            compressor.compress(black_box("echo"), black_box(&output), false)
        });
    });
}

criterion_group!(benches, bench_overhead_small, bench_overhead_medium, bench_overhead_large);
criterion_main!(benches);
