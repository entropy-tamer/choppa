use shell_pool::harness::BenchmarkHarness;
use criterion::{criterion_group, criterion_main, Criterion, BenchmarkId};
use std::hint::black_box;

/// # Panics
/// Panics if the tokio runtime cannot be created, which should never happen in normal operation.
pub fn criterion_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("concurrency");
    
    // Test different pool sizes
    for pool_size in &[2, 10, 30] {
        // Test different command counts
        for num_commands in &[10, 50, 100] {
            group.bench_with_input(
                BenchmarkId::new(format!("pool_{pool_size}_commands_{num_commands}"), pool_size),
                num_commands,
                |b, &num_commands| {
                    let rt = tokio::runtime::Runtime::new().expect("benchmark should not fail");
                    b.iter(|| {
                        rt.block_on(async {
                            let harness = BenchmarkHarness::new(*pool_size);
                            let mut handles = vec![];
                            for _ in 0..num_commands {
                                let handle = tokio::spawn(async move {
                                    let harness = BenchmarkHarness::new(*pool_size);
                                    drop(harness.execute(black_box("echo"), &[black_box("test")]).await);
                                    harness.shutdown();
                                });
                                handles.push(handle);
                            }
                            
                            for handle in handles {
                                drop(handle.await);
                            }
                            
                            harness.shutdown();
                        });
                    });
                },
            );
        }
    }
    
    group.finish();
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
