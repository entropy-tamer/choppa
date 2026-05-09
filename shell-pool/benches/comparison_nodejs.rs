use std::process::Command;
use criterion::{criterion_group, criterion_main, Criterion};

/// # Panics
/// Panics if the tokio runtime cannot be created, which should never happen in normal operation.
pub fn criterion_benchmark(c: &mut Criterion) {

    let mut group = c.benchmark_group("comparison_nodejs");
    
    // Test different command counts (single execution, no pooling)
    for num_commands in &[10, 50, 100] {
        group.bench_with_input(
            format!("sequential_{num_commands}"),
            num_commands,
            |b, &num_commands| {
                b.iter(|| {
                    for _ in 0..num_commands {
                        if Command::new("node")
                            .args(["-e", "const { exec } = require('child_process'); exec('echo test');"])
                            .output()
                            .is_err() {}
                    }
                });
            },
        );
    }
    
    group.finish();
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
