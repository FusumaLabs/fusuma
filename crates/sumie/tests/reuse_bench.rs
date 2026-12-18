//! Same-sitting scratch reuse benchmark: `cargo test --release -p sumie --features alloc --test reuse_bench -- --ignored --nocapture`.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use allocation_counter::measure;
use fusuma_render::{Affine, Color, Compose, Gradient, Paint, Rect, Renderer, Shape};

fn bench(name: &str, mut r: sumie::Rgba, mut draw: impl FnMut(&mut sumie::Rgba)) {
    draw(&mut r);
    let alloc = measure(|| draw(&mut r));
    let mut best = f64::MAX;
    for _ in 0..5 {
        let start = std::time::Instant::now();
        for _ in 0..1000 {
            draw(&mut r);
        }
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
    }
    let checksum = sumie::rgba8(&r)
        .iter()
        .fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(u64::from(*b)));
    println!(
        "{name}: {best:.3} us, {} allocs, {} bytes, {checksum:016x}",
        alloc.count_total, alloc.bytes_total
    );
}

#[test]
#[ignore = "benchmark, run by hand"]
fn speed() {
    let mut transformed = sumie::new(64, 64).unwrap();
    transformed.transform(Affine::translate(0.5, 0.5)).unwrap();
    bench("transformed gradient", transformed, |r| {
        r.fill_gradient(
            Rect::new(3, 3, 30, 30),
            4,
            Gradient::vertical(Color::BLACK, Color::WHITE),
        )
        .unwrap();
    });
    bench("isolated compose", sumie::new(64, 64).unwrap(), |r| {
        r.push_compose_layer(Rect::new(4, 4, 24, 24), Compose::Copy)
            .unwrap();
        r.fill_rect(Rect::new(5, 5, 10, 10), 0, Color::WHITE)
            .unwrap();
        r.pop_layer().unwrap();
    });
    bench("squircle", sumie::new(64, 64).unwrap(), |r| {
        r.fill_shape(
            Rect::new(4, 4, 32, 32),
            Shape::Squircle {
                radius: 8,
                power: 40,
            },
            Paint::Solid(Color::WHITE),
        )
        .unwrap();
    });
}
