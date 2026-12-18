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

/// The damage path: a frame where one label changes (the Buttons page's count, after a click), drawn by the GPU
/// engine and the CPU engine from what the last frame left. The rectangle redrawn, the bytes the GPU engine sent for
/// it, how long each took (the GPU's waited for), and the pictures still the same.
#[test]
#[ignore = "the S3 gate's measure: run on its own"]
fn a_small_change_is_drawn_as_the_cpu_and_timed() {
    use fusuma::render::Point;
    use fusuma::{App, Pointer};
    let (w, h) = (1024u32, 600u32);
    let mut g = match Gpu::new(w, h) {
        Ok(g) => g,
        Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("no GPU: {e}"),
        Err(e) => {
            eprintln!("no GPU, skipped: {e}");
            return;
        }
    };
    let mut c = fusuma::sumie::new(w, h).unwrap();
    let exact = g.blends_exactly() == Some(true);
    let start = |design| {
        let mut s = Showcase::new(w, h);
        s.set_design(design);
        s.set_start(Some("Buttons"), Some(true), None, true, false);
        s
    };
    for design in [0u8, 1] {
        let (mut sg, mut sc) = (start(design), start(design));
        sg.frame(&mut g).unwrap();
        sc.frame(&mut c).unwrap();
        let mut button = None;
        sg.semantics(&mut |n| {
            if n.name == "Click me" {
                button = Some(n.rect);
            }
        });
        let b = button.expect("the Buttons page has a Click me button");
        let at = Point::new(b.x + b.w as i32 / 2, b.y + b.h as i32 / 2);
        let (mut tg, mut tc, mut sent, mut area) = (f64::MAX, f64::MAX, u64::MAX, 0u64);
        let mut side = f64::MAX;
        for _ in 0..12 {
            for s in [&mut sg, &mut sc] {
                s.pointer(Pointer::Down(at));
                s.pointer(Pointer::Up(at));
                // Past the press's fade: the frame timed is the label alone.
                App::tick(s, 1000);
            }
            let before = g.sent();
            let t = std::time::Instant::now();
            let drawn = sg.frame(&mut g).unwrap();
            g.texture();
            side = side.min(t.elapsed().as_secs_f64() * 1e3);
            g.device().poll(wgpu_wait()).ok();
            tg = tg.min(t.elapsed().as_secs_f64() * 1e3);
            sent = sent.min(g.sent() - before);
            let t = std::time::Instant::now();
            sc.frame(&mut c).unwrap();
            tc = tc.min(t.elapsed().as_secs_f64() * 1e3);
            // The parts redrawn (the button's and the label's), not the box around them.
            let parts: u64 = sg
                .frame_rects()
                .iter()
                .map(|r| u64::from(r.w) * u64::from(r.h))
                .sum();
            area = if parts > 0 {
                parts
            } else {
                drawn.map_or(0, |r| u64::from(r.w) * u64::from(r.h))
            };
        }
        // The floor: one pixel drawn, its submission waited for (the pixel is put back as it was).
        let mut floor = f64::MAX;
        for _ in 0..12 {
            let p = g.pixel(0, 0).unwrap();
            let t = std::time::Instant::now();
            fusuma::render::Renderer::fill_rect(
                &mut g,
                fusuma::render::Rect::new(0, 0, 1, 1),
                0,
                p,
            )
            .unwrap();
            g.texture();
            g.device().poll(wgpu_wait()).ok();
            floor = floor.min(t.elapsed().as_secs_f64() * 1e3);
        }
        // regression_incremental_matches_full_redraw: compare each picture on the *same* engine. On lavapipe the
        // initial full Cyberdeck picture already differs by two levels from the CPU outside the damaged region.
        let mut incremental = Vec::with_capacity((w * h) as usize);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                incremental.push((g.pixel(x, y).unwrap(), c.pixel(x, y).unwrap()));
            }
        }
        sg.invalidate();
        sc.invalidate();
        sg.frame(&mut g).unwrap();
        sc.frame(&mut c).unwrap();
        let (mut sum, mut most) = (0u64, 0u8);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let (p, q) = (g.pixel(x, y).unwrap(), c.pixel(x, y).unwrap());
                let d = [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)];
                sum += d.iter().map(|&v| u64::from(v)).sum::<u64>();
                assert_eq!(
                    incremental[y as usize * w as usize + x as usize],
                    (p, q),
                    "redraw at ({x}, {y})"
                );
                most = most.max(d.into_iter().max().unwrap_or(0));
            }
        }
        let mean = sum as f64 / f64::from(3 * w * h);
        eprintln!(
            "{}: a click redraws {area} px; gpu {tg:.3} ms (one pixel: {floor:.3}; on the CPU's side, not waited for: {side:.3}) sending {sent} bytes, cpu {tc:.3} ms; mean {mean:.3} largest {most}",
            ["fusuma", "cyberdeck"][usize::from(design)]
        );
        assert!(area > 0 && area < u64::from(w * h) / 3, "{area}");
        // Cross-engine comparison uses the full-page gate's bound on devices with inexact fixed blending;
        // the stronger same-engine comparisons above hold the incremental path to the bit on every device.
        if exact {
            assert!(mean == 0.0 && most == 0, "{mean} {most}");
        } else {
            assert!(mean < 1.0, "{mean} {most}");
        }
    }
}
