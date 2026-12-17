//! Glass on CPU and GPU: full-frame cost at 1024x600. Run alone with `--ignored --test-threads 1 --nocapture`.

#![cfg(feature = "gpu")]
#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use fusuma::render::Probe;
use fusuma::sumie::gpu::{Gpu, PollType};
use fusuma_gallery::Showcase;
use std::time::Instant;

/// Measure consecutive complete frames and compare CPU and GPU pictures for both modes.
#[test]
#[ignore = "manual full-frame timing on a GPU"]
fn glass_buttons_and_components_frame_cost() {
    let (w, h) = (1024, 600);
    let mut gpu = Gpu::new(w, h).unwrap();
    let mut cpu = fusuma::sumie::new(w, h).unwrap();
    for dark in [true, false] {
        for page in ["Buttons", "Components"] {
            let mut s = Showcase::new(w, h);
            s.set_design(2);
            s.set_start(Some(page), Some(dark), None, true, false);
            s.frame(&mut cpu).unwrap();
            s.invalidate();
            s.frame(&mut gpu).unwrap();
            gpu.texture();
            gpu.device().poll(PollType::wait_indefinitely()).unwrap();
            let start = Instant::now();
            for _ in 0..10 {
                s.invalidate();
                s.frame(&mut cpu).unwrap();
            }
            let cpu_ms = start.elapsed().as_secs_f64() * 100.0;
            let start = Instant::now();
            for _ in 0..10 {
                s.invalidate();
                s.frame(&mut gpu).unwrap();
                gpu.texture();
            }
            gpu.device().poll(PollType::wait_indefinitely()).unwrap();
            let gpu_ms = start.elapsed().as_secs_f64() * 100.0;
            eprintln!(
                "glass {} {page}: CPU {cpu_ms:.3} ms; GPU in row {gpu_ms:.3} ms",
                if dark { "dark" } else { "light" }
            );
            let (mut sum, mut max) = (0u64, 0u8);
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let a = cpu.pixel(x, y).unwrap();
                    let b = gpu.pixel(x, y).unwrap();
                    for d in [a.r.abs_diff(b.r), a.g.abs_diff(b.g), a.b.abs_diff(b.b)] {
                        sum += u64::from(d);
                        max = max.max(d);
                    }
                }
            }
            let mean = sum as f64 / f64::from(w * h * 3);
            eprintln!("  CPU/GPU mean {mean:.5}, max {max}");
            if gpu.blends_exactly() == Some(true) {
                assert_eq!(max, 0, "GPU page differs: {mean}");
            } else {
                assert!(mean < 0.5, "GPU page differs: {mean} max {max}");
            }
        }
    }
}
