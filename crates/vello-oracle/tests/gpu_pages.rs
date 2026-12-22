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

#[path = "support/matched_gallery.rs"]
mod matched_gallery;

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

/// Conservative local bounds for the ignored GPU gallery sweep, in addition to its existing RGB mean <2.
const MAX_TILE_MEAN: f64 = 16.0;
const MAX_BAD_PIXELS_DENOMINATOR: u64 = 50; // At most 2% may exceed 10 levels in any RGB channel.

/// A 32-pixel tile makes a concentrated error visible even when the page-wide mean is small.
struct Metrics {
    across: usize,
    tiles: Vec<(u64, u64)>,
    rgb_sum: u64,
    count: u64,
    rgb_max: u8,
    rgb_over_10: u64,
    alpha_sum: u64,
    alpha_max: u8,
    alpha_different: u64,
}

impl Metrics {
    fn new(w: u32, h: u32) -> Self {
        let across = w.div_ceil(32) as usize;
        Self {
            across,
            tiles: vec![(0, 0); across * h.div_ceil(32) as usize],
            rgb_sum: 0,
            count: 0,
            rgb_max: 0,
            rgb_over_10: 0,
            alpha_sum: 0,
            alpha_max: 0,
            alpha_different: 0,
        }
    }

    fn add(&mut self, x: u32, y: u32, p: fusuma::render::Color, q: fusuma::render::Color) {
        let d = [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)];
        let sum = rgb_distance(p, q);
        let max = d.into_iter().max().unwrap_or(0);
        let tile = &mut self.tiles[(y / 32) as usize * self.across + (x / 32) as usize];
        tile.0 += sum;
        tile.1 += 1;
        self.rgb_sum += sum;
        self.count += 1;
        self.rgb_max = self.rgb_max.max(max);
        self.rgb_over_10 += u64::from(max > 10);
        let alpha = p.a.abs_diff(q.a);
        self.alpha_sum += u64::from(alpha);
        self.alpha_max = self.alpha_max.max(alpha);
        self.alpha_different += u64::from(alpha != 0);
    }

    fn rgb_mean(&self) -> f64 {
        self.rgb_sum as f64 / (3 * self.count) as f64
    }
    fn alpha_mean(&self) -> f64 {
        self.alpha_sum as f64 / self.count as f64
    }
    fn local_ok(&self) -> bool {
        self.worst_tile_mean() <= MAX_TILE_MEAN
            && self.rgb_over_10 <= self.count / MAX_BAD_PIXELS_DENOMINATOR
    }

    fn worst_tile_mean(&self) -> f64 {
        self.tiles
            .iter()
            .filter(|(_, n)| *n != 0)
            .map(|(sum, n)| *sum as f64 / (3 * n) as f64)
            .fold(0.0, f64::max)
    }
}

/// Absence is visible; initialization errors are never hidden. A designated GPU runner requires an adapter.
fn adapter_or_skip<T, E: core::fmt::Display>(
    result: Result<T, E>,
    missing: bool,
    required: bool,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) if missing && !required => {
            eprintln!("SKIPPED: GPU adapter unavailable: {error}");
            None
        }
        Err(error) => panic!("GPU oracle could not initialize: {error}"),
    }
}

/// Record the adapter of the device actually used by each renderer, not a separately enumerated adapter.
fn report_adapter(engine: &str, info: &wgpu::AdapterInfo) {
    eprintln!("FUSUMA_ORACLE_ADAPTER_{engine}={info:?}");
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
    let required = std::env::var_os("SUMIE_GPU_REQUIRED").is_some();
    let g = Gpu::new(w, h);
    let missing = matches!(g, Err(sumie::gpu::GpuError::NoAdapter));
    let Some(mut g) = adapter_or_skip(g, missing, required) else {
        eprintln!("FUSUMA_ORACLE_RESULT=SKIP");
        return;
    };
    report_adapter("SUMIE", &g.device().adapter_info());
    // A matching adapter description is not a unique device identity. Both
    // renderers use the exact same device and queue, including health callbacks.
    let mut v = vello_oracle::gpu::from_device(g.device().clone(), g.queue().clone(), w, h)
        .expect("Vello oracle on Sumie's device");
    v.with_scene(|scene| report_adapter("VELLO", &scene.device().adapter_info()));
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
                let mut metrics = Metrics::new(w, h);
                for y in 0..h {
                    for x in 0..w {
                        let (p, q) = (
                            g.pixel(x as i32, y as i32).unwrap(),
                            v.pixel(x as i32, y as i32).unwrap(),
                        );
                        assert_eq!(p.a, 255, "sumie opaque page {page} at {x},{y}");
                        assert_eq!(q.a, 255, "vello opaque page {page} at {x},{y}");
                        metrics.add(x, y, p, q);
                    }
                }
                let mean = metrics.rgb_mean();
                assert_eq!(metrics.alpha_max, 0, "opaque page alpha differs");
                assert!(
                    metrics.local_ok(),
                    "localized RGB error: tile mean {}, {}/{} pixels over 10",
                    metrics.worst_tile_mean(),
                    metrics.rgb_over_10,
                    metrics.count
                );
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
                eprintln!(
                    "  tile32 worst {:.3}, RGB max {} count >10 {}, alpha mean {:.3} max {} count {}",
                    metrics.worst_tile_mean(),
                    metrics.rgb_max,
                    metrics.rgb_over_10,
                    metrics.alpha_mean(),
                    metrics.alpha_max,
                    metrics.alpha_different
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
    g.status().expect("shared GPU device failed");
    eprintln!("FUSUMA_ORACLE_RESULT=PASS");
}

#[test]
fn regression_localized_and_alpha_only_errors_are_not_hidden_by_global_rgb_mean() {
    use fusuma::render::Color;
    let mut m = Metrics::new(256, 256);
    for y in 0..256 {
        for x in 0..256 {
            let expected = Color::rgba(0, 0, 0, 255);
            let actual = if x < 32 && y < 32 {
                Color::rgba(20, 20, 20, 254)
            } else {
                expected
            };
            m.add(x, y, actual, expected);
        }
    }
    assert_eq!(m.rgb_mean(), 0.3125);
    assert_eq!(m.worst_tile_mean(), 20.0);
    assert_eq!(m.alpha_max, 1);
    assert_eq!(m.alpha_different, 1024);
    assert_eq!(m.rgb_over_10, 1024);
    assert!(
        !m.local_ok(),
        "a concentrated defect must not pass the local gate"
    );
}

#[test]
fn regression_alpha_only_difference_is_counted_even_when_rgb_matches() {
    use fusuma::render::Color;
    let mut m = Metrics::new(1, 1);
    m.add(
        0,
        0,
        Color::rgba(30, 40, 50, 255),
        Color::rgba(30, 40, 50, 250),
    );
    assert_eq!(m.rgb_mean(), 0.0);
    assert_eq!(m.alpha_max, 5);
    assert_eq!(m.alpha_mean(), 5.0);
    assert_eq!(m.alpha_different, 1);
}

#[test]
fn regression_local_checks_independently_reject_spread_errors() {
    use fusuma::render::Color;
    let mut m = Metrics::new(128, 128);
    for y in 0..128 {
        for x in 0..128 {
            let expected = Color::rgb(0, 0, 0);
            let actual = if x % 32 == 0 {
                Color::rgb(20, 20, 20)
            } else {
                expected
            };
            m.add(x, y, actual, expected);
        }
    }
    assert_eq!(m.rgb_over_10, 512);
    assert_eq!(m.worst_tile_mean(), 0.625);
    assert!(!m.local_ok());
    let mut good = Metrics::new(1, 1);
    good.add(0, 0, Color::BLACK, Color::BLACK);
    assert!(good.local_ok());
}

#[test]
fn regression_missing_adapter_is_explicit_and_required_can_fail() {
    assert!(adapter_or_skip::<(), _>(Err("missing"), true, false).is_none());
    assert!(
        std::panic::catch_unwind(|| adapter_or_skip::<(), _>(Err("missing"), true, true)).is_err()
    );
    assert!(
        std::panic::catch_unwind(|| adapter_or_skip::<(), _>(Err("broken"), false, false)).is_err()
    );
    assert!(adapter_or_skip::<_, &str>(Ok(5), false, true).is_some());
}

#[test]
fn regression_gpu_translucent_alpha_matches_on_solid_regions() {
    use fusuma::render::{Color, Rect, Renderer};
    let required = std::env::var_os("SUMIE_GPU_REQUIRED").is_some();
    let g = Gpu::new(32, 24);
    let missing = matches!(g, Err(sumie::gpu::GpuError::NoAdapter));
    let Some(mut g) = adapter_or_skip(g, missing, required) else {
        eprintln!("FUSUMA_ORACLE_RESULT=SKIP");
        return;
    };
    report_adapter("SUMIE", &g.device().adapter_info());
    let mut v = vello_oracle::gpu::from_device(g.device().clone(), g.queue().clone(), 32, 24)
        .expect("Vello oracle on Sumie's device");
    v.with_scene(|scene| report_adapter("VELLO", &scene.device().adapter_info()));
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut v] {
        r.fill_rect(Rect::new(4, 4, 16, 12), 0, Color::rgba(255, 0, 0, 128))
            .unwrap();
    }
    let mut m = Metrics::new(32, 24);
    for y in 0..24 {
        for x in 0..32 {
            let (p, q) = (g.pixel(x, y).unwrap(), v.pixel(x, y).unwrap());
            m.add(x as u32, y as u32, p, q);
            let expected = if (4..20).contains(&x) && (4..16).contains(&y) {
                128
            } else {
                0
            };
            assert_eq!(p.a, expected, "sumie alpha at {x},{y}");
            assert_eq!(q.a, expected, "vello alpha at {x},{y}");
        }
    }
    assert_eq!(m.alpha_max, 0);
    assert_eq!(m.alpha_different, 0);
    g.status().expect("shared GPU device failed");
    eprintln!("FUSUMA_ORACLE_RESULT=PASS");
}
