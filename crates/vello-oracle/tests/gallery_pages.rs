#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]
//! The S2 gate of `docs/plans/SUMIE.md`: every gallery page, in both designs and both themes, drawn by sumie and by
//! Vello on the CPU (this crate), how far apart the pictures are and how long each takes. Run on its own:
//!
//! ```sh
//! cargo test --release -p vello-oracle --test gallery_pages -- --ignored --nocapture
//! ```
//!
//! `FUSUMA_SUMIE_PPM` names a folder to write each pair side by side into (sumie on the left). Both timed draws read one
//! pixel to complete lazy rendering; the pixel read itself is included for both engines.
//! `regression_profiled_frame_finishes_before_next` can be profiled with `FUSUMA_ORACLE_PAGE=Charts|List`,
//! `FUSUMA_ORACLE_ENGINE=sumie|vello` and `FUSUMA_ORACLE_FRAMES=N`.

use fusuma::render::Probe;
use fusuma::sumie::{Embedded, Frame32};
use fusuma_gallery::Showcase;

type Sumie = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

/// Profile one Cyberdeck page with either oracle adapter. This is separate from the correctness/timing sweep.
/// `FUSUMA_ORACLE_PAGE=Charts|List`, `FUSUMA_ORACLE_ENGINE=sumie|vello`, `FUSUMA_ORACLE_FRAMES=N`.
#[test]
#[ignore = "profile one CPU adapter by hand"]
fn regression_profiled_frame_finishes_before_next() {
    let page = std::env::var("FUSUMA_ORACLE_PAGE").unwrap_or_else(|_| "Charts".to_owned());
    let engine = std::env::var("FUSUMA_ORACLE_ENGINE").unwrap_or_else(|_| "vello".to_owned());
    let rounds = std::env::var("FUSUMA_ORACLE_FRAMES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(20_000)
        .max(1);
    assert!(
        matches!(page.as_str(), "Charts" | "List"),
        "unknown page: {page}"
    );
    let (w, h) = (1024u16, 600u16);
    let n = usize::from(w) * usize::from(h);
    let mut showcase = Showcase::new(u32::from(w), u32::from(h));
    showcase.set_design(1);
    showcase.set_start(Some(&page), Some(true), None, true, false);
    assert!(showcase.has_page(&page));
    let mut a: Sumie = Embedded::with_layers(
        Frame32::new(w, h, vec![0u32; n]).unwrap(),
        vec![0u32; n * 2],
    );
    a.set_run_time_text(true);
    let mut b = vello_oracle::new(w.into(), h.into()).unwrap();
    b.set_fonts(fusuma::fonts::FontSet::default());
    let mut draw = |showcase: &mut Showcase| match engine.as_str() {
        "sumie" => {
            showcase.frame(&mut a).unwrap();
            assert!(a.pixel(0, 0).is_some());
        }
        "vello" => {
            showcase.frame(&mut b).unwrap();
            assert!(b.pixel(0, 0).is_some());
        }
        _ => panic!("unknown engine: {engine}"),
    };
    showcase.invalidate();
    draw(&mut showcase);
    let start = std::time::Instant::now();
    for _ in 0..rounds {
        showcase.invalidate();
        draw(&mut showcase);
    }
    let elapsed = start.elapsed().as_secs_f64();
    eprintln!(
        "profile cyberdeck-dark-{page} {engine}: {rounds} frames, {:.3} ms/frame, {:.3} s",
        elapsed * 1_000.0 / rounds as f64,
        elapsed
    );
}

/// The fastest of six whole frames (the first warms the caches), in milliseconds.
fn time(s: &mut Showcase, draw: &mut dyn FnMut(&mut Showcase)) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..6 {
        s.invalidate();
        let t = std::time::Instant::now();
        draw(s);
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    best
}

#[test]
#[ignore = "the S2 gate's measure: run on its own"]
fn sumie_draws_every_page_as_vello() {
    let (w, h) = (1024u16, 600u16);
    let n = usize::from(w) * usize::from(h);
    let (mut worst, mut most_off) = ((0.0f64, String::new()), 0u8);
    let mut times = [(0.0f64, 0.0f64); 2];
    for design in [0u8, 1] {
        for dark in [true, false] {
            for page in Showcase::page_names() {
                let mut s = Showcase::new(u32::from(w), u32::from(h));
                s.set_design(design);
                s.set_start(Some(page), Some(dark), None, true, false);
                if !s.has_page(page) {
                    continue;
                }
                let mut a: Sumie = Embedded::with_layers(
                    Frame32::new(w, h, vec![0u32; n]).unwrap(),
                    vec![0u32; n * 2],
                );
                a.set_run_time_text(true);
                let mut b = vello_oracle::new(w.into(), h.into()).unwrap();
                b.set_fonts(fusuma::fonts::FontSet::default());
                let ta = time(&mut s, &mut |s| {
                    s.frame(&mut a).unwrap();
                    assert!(a.pixel(0, 0).is_some());
                });
                let tb = time(&mut s, &mut |s| {
                    s.frame(&mut b).unwrap();
                    // Vello's scene is lazy: reading a pixel completes and resets each frame inside the timing.
                    assert!(b.pixel(0, 0).is_some());
                });
                times[usize::from(design)].0 += ta;
                times[usize::from(design)].1 += tb;
                let px = |r: &dyn Probe, x: i32, y: i32| r.pixel(x, y).unwrap();
                // The mean of a channel, and the largest difference where both pictures are flat over 3 by 3 (off the
                // edges, where a sub-pixel apart is no error).
                let (mut sum, mut most, mut at) = (0u64, 0u8, (0, 0));
                for y in 0..i32::from(h) {
                    for x in 0..i32::from(w) {
                        let (p, q) = (px(&a, x, y), px(&b, x, y));
                        let d = [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)];
                        sum += d.iter().map(|&v| u64::from(v)).sum::<u64>();
                        let m = d.into_iter().max().unwrap_or(0);
                        let flat = |r: &dyn Probe| {
                            let c = px(r, x, y);
                            (-1..=1).all(|dy| {
                                (-1..=1).all(|dx| r.pixel(x + dx, y + dy).is_none_or(|v| v == c))
                            })
                        };
                        if m > most && flat(&a) && flat(&b) {
                            (most, at) = (m, (x, y));
                        }
                    }
                }
                let mean = sum as f64 / (3 * n) as f64;
                let name = format!(
                    "{}-{}-{page}",
                    ["fusuma", "cyberdeck"][usize::from(design)],
                    if dark { "dark" } else { "light" }
                );
                eprintln!(
                    "{name:40} mean {mean:6.3}  off edges {most:3} at {at:?}  sumie {ta:6.2} ms  vello_cpu {tb:6.2} ms"
                );
                if mean > worst.0 {
                    worst = (mean, name.clone());
                }
                most_off = most_off.max(most);
                if let Ok(dir) = std::env::var("FUSUMA_SUMIE_PPM") {
                    let mut out = format!("P6 {} {} 255\n", 2 * w, h).into_bytes();
                    for y in 0..i32::from(h) {
                        for x in 0..2 * i32::from(w) {
                            let c = if x < i32::from(w) {
                                px(&a, x, y)
                            } else {
                                px(&b, x - i32::from(w), y)
                            };
                            out.extend([c.r, c.g, c.b]);
                        }
                    }
                    std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
                }
            }
        }
    }
    eprintln!(
        "worst mean {:.3} on {}; largest off edges {most_off}",
        worst.0, worst.1
    );
    for (k, (a, b)) in times.iter().enumerate() {
        eprintln!(
            "{}: sumie {a:.1} ms, vello_cpu {b:.1} ms",
            ["fusuma", "cyberdeck"][k]
        );
    }
    // The pictures: Vello's tolerance (the oracle's: a mean under 1/255, nothing off an edge over 8/255).
    assert!(worst.0 < 1.0 && most_off <= 8, "{worst:?} {most_off}");
}
