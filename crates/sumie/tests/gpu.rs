#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]
//! The GPU engine against the CPU engine: the shared conformance suite, and the same scenes drawn by both.
//!
//! A machine without a GPU (or a driver wgpu can use) skips these, saying so.

use fusuma_render::{Color, Probe, Rect, Renderer, conformance};
use sumie::gpu::Gpu;

fn gpu(w: u32, h: u32) -> Option<Gpu> {
    match Gpu::new(w, h) {
        Ok(g) => Some(g),
        Err(e) => {
            eprintln!("no GPU engine, skipped: {e}");
            None
        }
    }
}

/// The mean and largest difference of the two pictures, per channel (0 to 255), and where the largest is.
fn apart(a: &dyn Probe, b: &dyn Probe, w: i32, h: i32) -> (f64, u8, (i32, i32)) {
    let (mut sum, mut most, mut at) = (0u64, 0u8, (0, 0));
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
            for (u, v) in [(p.r, q.r), (p.g, q.g), (p.b, q.b), (p.a, q.a)] {
                let d = u.abs_diff(v);
                sum += u64::from(d);
                if d > most {
                    (most, at) = (d, (x, y));
                }
            }
        }
    }
    (sum as f64 / f64::from(w * h * 4), most, at)
}

#[test]
fn passes_the_shared_conformance_suite() {
    if gpu(8, 8).is_none() {
        return;
    }
    conformance::run_all(|| gpu(64, 64).unwrap());
    conformance::run_all(|| gpu(200, 120).unwrap());
}

#[test]
fn the_complex_scene_is_the_cpu_engines() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = sumie::new(320, 240).unwrap();
    conformance::complex_scene(&mut g);
    conformance::complex_scene(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    println!("complex scene: mean {mean:.3}/255, largest {most} at {at:?}");
    // What the CPU engine draws over a transparent picture and the GPU puts on is rounded twice: within 2.
    assert!(mean < 0.5 && most <= 2, "{mean} {most} {at:?}");
}

#[test]
fn a_clear_fills_the_plain_clip_in_place_and_a_shaped_one_over() {
    let Some(mut g) = gpu(40, 30) else { return };
    let mut c = sumie::new(40, 30).unwrap();
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
        r.clear(Color::rgb(200, 10, 10)).unwrap();
        r.save().unwrap();
        r.clip(Rect::new(5, 5, 20, 10)).unwrap();
        r.clear(Color::rgba(0, 0, 255, 100)).unwrap();
        r.restore().unwrap();
        r.save().unwrap();
        r.clip_rounded(Rect::new(10, 12, 25, 16), 8).unwrap();
        r.clear(Color::rgba(0, 200, 0, 128)).unwrap();
        r.restore().unwrap();
    }
    let (mean, most, at) = apart(&g, &c, 40, 30);
    assert!(mean < 0.2 && most <= 3, "{mean} {most} {at:?}");
    assert_eq!(g.pixel(6, 6), c.pixel(6, 6));
}
