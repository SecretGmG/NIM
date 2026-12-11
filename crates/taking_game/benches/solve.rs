use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use impartial::Component;
use taking_game::{Builder, Evaluator};

fn solve(c: &mut Criterion) {
    let mut group = c.benchmark_group("solve");
    group.sample_size(10);
    for (name, builder) in [
        ("rect_5x5", Builder::rect(5, 5)),
        ("rect_4x7", Builder::rect(4, 7)),
        ("triangle_5", Builder::triangle(5)),
        ("cube_3x3x2", Builder::hyper_cuboid(&[3, 3, 2])),
    ] {
        let parts = builder.build().parts();
        for threads in [1, 4] {
            group.bench_function(format!("{name}/{threads}t"), |b| {
                b.iter(|| Evaluator::with_threads(threads).nimber(black_box(&parts)))
            });
        }
    }
    group.finish();
}

fn options(c: &mut Criterion) {
    let part = Builder::rect(7, 7).build().parts().remove(0);
    c.bench_function("options/rect_7x7", |b| {
        b.iter(|| black_box(&part).options())
    });
    let part = Builder::triangle(7).build().parts().remove(0);
    c.bench_function("options/triangle_7", |b| {
        b.iter(|| black_box(&part).options())
    });
}

criterion_group!(benches, solve, options);
criterion_main!(benches);
