#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]
//! The S3 gate of `docs/plans/SUMIE.md`: every gallery page, in both designs and both themes, drawn by sumie's GPU
//! engine and its CPU engine, how far apart the pictures are and how long each takes: the GPU's frame waited for
//! (its latency) and frames one after another, waited for at the end (what a window drawing each frame gets). Run on
//! its own:
//!
//! ```sh
//! cargo test --release -p fusuma-platform-desktop --features gpu --test gpu_pages -- --ignored --nocapture
//! ```
//!
//! `FUSUMA_GPU_PPM` names a folder to write each pair side by side into (the GPU on the left).

use fusuma::render::Probe;
use fusuma::sumie::gpu::Gpu;
use fusuma_gallery::Showcase;

/// The fastest of six whole frames (the first warms the caches), in milliseconds, each until its picture is done.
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
#[ignore = "the S3 gate's measure: run on its own"]
fn the_gpu_draws_every_page_as_the_cpu() {
    let (w, h) = (1024u32, 600u32);
    let mut g = match Gpu::new(w, h) {
        Ok(g) => g,
        // CI sets `SUMIE_GPU_REQUIRED` where it gave the machine an adapter (lavapipe).
        Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("no GPU: {e}"),
        Err(_) => {
            eprintln!("no GPU, skipped");
            return;
        }
    };
    let (mut worst, mut most_off) = ((0.0f64, String::new()), 0u8);
    let mut times = [(0.0f64, 0.0f64, 0.0f64); 2];
    for design in [0u8, 1] {
        for dark in [true, false] {
            for page in Showcase::page_names() {
                let mut s = Showcase::new(w, h);
                s.set_design(design);
                s.set_start(Some(page), Some(dark), None, true, false);
                if !s.has_page(page) {
                    continue;
                }
                let mut c = fusuma::sumie::new(w, h).unwrap();
                let tg = time(&mut s, &mut |s| {
                    s.frame(&mut g).unwrap();
                    g.texture();
                    g.device().poll(wgpu_wait()).ok();
                });
                // Twenty frames in a row, the GPU drawing one while the next is made.
                let t = std::time::Instant::now();
                for _ in 0..20 {
                    s.invalidate();
                    s.frame(&mut g).unwrap();
                    g.texture();
                }
                g.device().poll(wgpu_wait()).ok();
                let tr = t.elapsed().as_secs_f64() * 1e3 / 20.0;
                let tc = time(&mut s, &mut |s| {
                    s.frame(&mut c).unwrap();
                });
                times[usize::from(design)].0 += tg;
                times[usize::from(design)].2 += tr;
                times[usize::from(design)].1 += tc;
                let px = |r: &dyn Probe, x: i32, y: i32| r.pixel(x, y).unwrap();
                let (mut sum, mut most, mut at) = (0u64, 0u8, (0, 0));
                let n = (w * h) as usize;
                for y in 0..h as i32 {
                    for x in 0..w as i32 {
                        let (p, q) = (px(&g, x, y), px(&c, x, y));
                        let d = [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)];
                        sum += d.iter().map(|&v| u64::from(v)).sum::<u64>();
                        let m = d.into_iter().max().unwrap_or(0);
                        if m > most {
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
                    "{name:40} mean {mean:6.3}  largest {most:3} at {at:?}  gpu {tg:6.2} ms  cpu {tc:6.2} ms"
                );
                if mean > worst.0 {
                    worst = (mean, name.clone());
                }
                most_off = most_off.max(most);
                if let Ok(dir) = std::env::var("FUSUMA_GPU_PPM") {
                    let mut out = format!("P6 {} {} 255\n", 2 * w, h).into_bytes();
                    for y in 0..h as i32 {
                        for x in 0..2 * w as i32 {
                            let c = if x < w as i32 {
                                px(&g, x, y)
                            } else {
                                px(&c, x - w as i32, y)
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
        "worst mean {:.3} on {}; largest {most_off}",
        worst.0, worst.1
    );
    for (k, (a, b, r)) in times.iter().enumerate() {
        eprintln!(
            "{}: gpu {a:.1} ms (in a row {r:.1}), cpu {b:.1} ms",
            ["fusuma", "cyberdeck"][k]
        );
    }
    assert!(worst.0 < 1.0, "{worst:?} {most_off}");
}

fn wgpu_wait() -> fusuma::sumie::gpu::PollType {
    fusuma::sumie::gpu::PollType::wait_indefinitely()
}
