use shell_pool::harness::BenchmarkHarness;
use criterion::{criterion_group, criterion_main, Criterion};
use std::hint::black_box;

/// # Panics
/// Panics if the tokio runtime cannot be created, which should never happen in normal operation.
pub fn criterion_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("safety");
    
    group.bench_function("safe_execution", |b| {
        let rt = tokio::runtime::Runtime::new().expect("benchmark should not fail");
        b.iter(|| {
            rt.block_on(async {
                let harness = BenchmarkHarness::new(10);
                drop(harness.execute(black_box("echo"), &[black_box("test")]).await);
                harness.shutdown();
            });
        });
    });
    
    group.finish();
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
