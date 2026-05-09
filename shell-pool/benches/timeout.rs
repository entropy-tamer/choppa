use shell_pool::harness::BenchmarkHarness;
use criterion::{criterion_group, criterion_main, Criterion};
use std::hint::black_box;
use std::time::Duration;

/// # Panics
/// Panics if the tokio runtime cannot be created, which should never happen in normal operation.
pub fn criterion_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("timeout");
    
    // Test different timeout values
    for timeout_ms in &[100, 500, 1000, 2000] {
        group.bench_with_input(
            format!("timeout_{timeout_ms}ms"),
            timeout_ms,
            |b, &timeout_ms| {
                let rt = tokio::runtime::Runtime::new().expect("benchmark should not fail");
                b.iter(|| {
                    rt.block_on(async {
                        let harness = BenchmarkHarness::new(10);
                        let timeout = Duration::from_millis(timeout_ms);
                        drop(harness.execute_with_timeout(black_box("sleep"), &[black_box("10")], timeout).await);
                        harness.shutdown();
                    });
                });
            },
        );
    }
    
    group.finish();
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
