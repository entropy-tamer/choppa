use criterion::{criterion_group, criterion_main, Criterion};

fn criterion_benchmark(_c: &mut Criterion) {
    // Placeholder for benchmark configuration
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
