#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]
//! The S3 gate's measure against Vello on the GPU (`docs/plans/SUMIE.md`): every gallery page, in both designs and
//! both themes, drawn by sumie's GPU engine and by `vello_gpu` on the same machine, each frame until the GPU is done
//! with it (latency) and twenty in a row waited for at the end (what a window drawing each frame gets). Neither reads
//! the picture back: sumie's stays in its texture, Vello's is copied into a texture as a window's would be. Run on its
//! own:
//!
//! ```sh
//! cargo test --release -p vello-oracle --features gpu --test gpu_pages -- --ignored --nocapture
//! ```

use fusuma::render::Probe;
use fusuma_gallery::Showcase;
use sumie::gpu::{Gpu, wgpu};

#[test]
fn regression_rgb_distance_widens_before_adding_channels() {
    use fusuma::render::Color;
    let black = Color::rgb(0, 0, 0);
    for (p, expected) in [
        (Color::rgb(0, 0, 0), 0),
        (Color::rgb(255, 0, 0), 255),
        (Color::rgb(255, 1, 0), 256),
        (Color::rgb(255, 255, 0), 510),
        (Color::rgb(255, 255, 255), 765),
    ] {
        let reference: u64 = [p.r, p.g, p.b].into_iter().map(u64::from).sum();
        assert_eq!(rgb_distance(p, black), expected);
        assert_eq!(rgb_distance(p, black), reference);
        assert_eq!(rgb_distance(black, p), expected);
    }
}

fn rgb_distance(p: fusuma::render::Color, q: fusuma::render::Color) -> u64 {
    u64::from(p.r.abs_diff(q.r)) + u64::from(p.g.abs_diff(q.g)) + u64::from(p.b.abs_diff(q.b))
}

/// The fastest of six whole frames (the first warms the caches) in milliseconds, and twenty in a row, a frame.
fn time(s: &mut Showcase, draw: &mut dyn FnMut(&mut Showcase), wait: &dyn Fn()) -> (f64, f64) {
    let mut best = f64::MAX;
    for _ in 0..6 {
        s.invalidate();
        let t = std::time::Instant::now();
        draw(s);
        wait();
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    let t = std::time::Instant::now();
    for _ in 0..20 {
        s.invalidate();
        draw(s);
    }
    wait();
    (best, t.elapsed().as_secs_f64() * 1e3 / 20.0)
}

#[test]
#[ignore = "the S3 gate's measure: run on its own"]
fn sumie_on_the_gpu_against_vello_on_the_gpu() {
    let (w, h) = (1024u32, 600u32);
    let Ok(mut g) = Gpu::new(w, h) else {
        eprintln!("no GPU, skipped");
        return;
    };
    let Ok(mut v) = vello_oracle::gpu::new(w, h) else {
        eprintln!("no GPU for Vello, skipped");
        return;
    };
    v.set_fonts(fusuma_fonts::FontSet::default());
    // What a window shows: Vello's picture is copied into it.
    let shown = v.with_scene(|s| {
        s.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("shown"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: s.texture().format(),
            usage: wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    });
    let (mut ours, mut theirs) = ([(0.0, 0.0); 2], [(0.0, 0.0); 2]);
    let (mut slower, mut most) = (Vec::new(), 0.0f64);
    for design in [0u8, 1] {
        for dark in [true, false] {
            for page in Showcase::page_names() {
                let mut s = Showcase::new(w, h);
                s.set_design(design);
                s.set_start(Some(page), Some(dark), None, true, false);
                if !s.has_page(page) {
                    continue;
                }
                let gw = g.device().clone();
                let a = time(
                    &mut s,
                    &mut |s| {
                        s.frame(&mut g).unwrap();
                        g.texture();
                    },
                    &|| {
                        gw.poll(wgpu::PollType::wait_indefinitely()).ok();
                    },
                );
                let vw = v.with_scene(|s| s.device().clone());
                let b = time(
                    &mut s,
                    &mut |s| {
                        s.frame(&mut v).unwrap();
                        v.with_scene(|scene| scene.present(&shown));
                    },
                    &|| {
                        vw.poll(wgpu::PollType::wait_indefinitely()).ok();
                    },
                );
                // Both drew the page: the mean difference per channel (their text and curves differ a little), of a
                // frame Vello reads back (`present` leaves its copy on the CPU as it was).
                s.invalidate();
                s.frame(&mut v).unwrap();
                let mut sum = 0u64;
                for y in 0..h as i32 {
                    for x in 0..w as i32 {
                        let (p, q) = (g.pixel(x, y).unwrap(), v.pixel(x, y).unwrap());
                        sum += rgb_distance(p, q);
                    }
                }
                let mean = sum as f64 / f64::from(3 * w * h);
                most = most.max(mean);
                let d = usize::from(design);
                ours[d] = (ours[d].0 + a.0, ours[d].1 + a.1);
                theirs[d] = (theirs[d].0 + b.0, theirs[d].1 + b.1);
                let name = format!(
                    "{}-{}-{page}",
                    ["fusuma", "cyberdeck"][d],
                    if dark { "dark" } else { "light" }
                );
                eprintln!(
                    "{name:40} sumie {:6.2} ms (in a row {:5.2})  vello {:6.2} ms (in a row {:5.2})  apart {mean:.3}",
                    a.0, a.1, b.0, b.1
                );
                // Below a fifth apart is the noise between runs of frames this short.
                if a.1 > b.1 * 1.2 {
                    slower.push(name);
                }
            }
        }
    }
    for d in 0..2 {
        eprintln!(
            "{}: sumie {:.1} ms (in a row {:.1}), vello {:.1} ms (in a row {:.1})",
            ["fusuma", "cyberdeck"][d],
            ours[d].0,
            ours[d].1,
            theirs[d].0,
            theirs[d].1
        );
    }
    eprintln!(
        "pages where sumie is a fifth slower or more in a row: {slower:?}; most apart {most:.3}"
    );
    assert!(most < 2.0, "{most}");
}
