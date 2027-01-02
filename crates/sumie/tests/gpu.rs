#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]
//! The GPU engine against the CPU engine: the shared conformance suite, and the same scenes drawn by both.
//!
//! A machine without a GPU (or a driver wgpu can use) skips these, saying so. A device whose blend keeps no source of
//! no whole level (lavapipe) is held to a mean difference instead of the bit (`EXACT`).

use fusuma_render::{Color, Point, Probe, Rect, Renderer, conformance};
use sumie::gpu::Gpu;

#[path = "support/clipped_shadow_reference.rs"]
mod clipped_shadow_reference;

/// Whether the device's fixed blend keeps a source that is no whole level (`Gpu::blends_exactly`), asked once. Metal
/// does and the pictures are the CPU engine's to the bit. Lavapipe turns the source into 8 bits before it blends, so
/// a quad's `colour × alpha / 65025` is rounded twice there: a level off, either way, on about half the see-through
/// pixels, and a colour filter that amplifies (saturate 65535) turns that into a few tens at a pixel. No engine bug:
/// the neighbours are exact, and a blend of whole levels is exact on lavapipe too.
static EXACT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// The most the mean difference of a channel may be on a device without that blend (the worst test: 0.25).
const MEAN_OFF_DEVICE: f64 = 0.5;

fn exact() -> bool {
    EXACT.get().copied().unwrap_or(true)
}

/// Two pictures the same: to the bit where the blend is exact, else with a mean difference under `MEAN_OFF_DEVICE`
/// (a wrong shader gives a mean of many levels; the largest difference says nothing there, filters amplify it).
#[track_caller]
fn same(most: u8, mean: f64, at: (i32, i32)) {
    if exact() {
        assert_eq!(most, 0, "{mean} at {at:?}");
    } else {
        assert!(mean < MEAN_OFF_DEVICE, "{mean} (largest {most} at {at:?})");
    }
}

fn gpu(w: u32, h: u32) -> Option<Gpu> {
    match Gpu::new(w, h) {
        Ok(g) => {
            let _ = EXACT.get_or_init(|| {
                let exact = g.blends_exactly() == Some(true);
                if !exact {
                    eprintln!("this device's blend is not exact on a source of no whole level: a mean bound, not the bit");
                }
                exact
            });
            Some(g)
        }
        // CI sets `SUMIE_GPU_REQUIRED` where it gave the machine an adapter (lavapipe): a skip there would hide it.
        Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("no GPU engine: {e}"),
        Err(e) => {
            eprintln!("no GPU engine, skipped: {e}");
            None
        }
    }
}

/// The mean and largest difference of the two pictures, per channel (0 to 255), and where the largest is.
fn apart(a: &dyn Probe, b: &dyn Probe, w: i32, h: i32) -> (f64, u8, (i32, i32)) {
    let (mut sum, mut most, mut at) = (0u64, 0u8, (0, 0));
    let shown = std::sync::atomic::AtomicUsize::new(0);
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
            if p != q && shown.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 12 {
                eprintln!("  differs at ({x}, {y}): {p:?} against {q:?}");
            }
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

/// A scale maps 5,000 user pixels into 1,250 device pixels, exercising the oversized
/// transformed-image fallback without requiring a device with a 5,000-pixel texture limit.
#[test]
fn regression_large_uniform_opaque_images_all_sampling_modes_match_gpu_and_damage() {
    use fusuma_render::{Affine, Image, Sampling};
    fn paint<R: Renderer>(r: &mut R, clip: Rect, image: &Image<'_>)
    where
        R::Error: core::fmt::Debug,
    {
        r.save().unwrap();
        r.clip(clip).unwrap();
        assert!(r.transform(Affine::scale(0.25, 2.0)).unwrap());
        r.draw_image_in(image, Rect::new(0, 0, 5000, 2)).unwrap();
        r.restore().unwrap();
    }
    let data = [200u8, 30, 70, 255];
    let four = data.repeat(4);
    let images = [
        Image::new(1, 1, &data).unwrap(),
        Image::new(2, 2, &four).unwrap(),
    ];
    let full = Rect::new(0, 0, 1300, 4);
    let Some(mut gpu) = gpu(1300, 4) else { return };
    for (image, sampling) in images.into_iter().flat_map(|image| {
        [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic]
            .map(move |sampling| (image, sampling))
    }) {
        let image = image.sampling(sampling);
        let mut cpu = cpu_twin(1300, 4);
        let mut cpu_parts = cpu_twin(1300, 4);
        cpu.clear(Color::BLACK).unwrap();
        cpu_parts.clear(Color::BLACK).unwrap();
        paint(&mut cpu, full, &image);
        for x in [0, 260, 520, 780, 1040] {
            paint(&mut cpu_parts, Rect::new(x, 0, 260, 4), &image);
        }
        assert_eq!(
            apart(&cpu, &cpu_parts, 1300, 4).1,
            0,
            "CPU {}×{} {sampling:?}",
            image.width(),
            image.height()
        );
        assert_eq!(cpu.pixel(1249, 1), Some(Color::rgb(200, 30, 70)));
        assert_eq!(cpu.pixel(1250, 1), Some(Color::BLACK));

        gpu.clear(Color::BLACK).unwrap();
        paint(&mut gpu, full, &image);
        let (mean, most, at) = apart(&cpu, &gpu, 1300, 4);
        same(most, mean, at);
        assert_eq!(gpu.pixel(1249, 1), Some(Color::rgb(200, 30, 70)));
        assert_eq!(gpu.pixel(1250, 1), Some(Color::BLACK));
        let whole = gpu.read();
        gpu.clear(Color::BLACK).unwrap();
        for x in [0, 260, 520, 780, 1040] {
            paint(&mut gpu, Rect::new(x, 0, 260, 4), &image);
        }
        assert_eq!(
            gpu.read(),
            whole,
            "GPU {}×{} {sampling:?}",
            image.width(),
            image.height()
        );
    }
}

/// The 1/16-pixel image shift has independently calculated premultiplied samples (188,239) and (13,16).
/// Unpremultiplying to nearest and compositing over (20,40,60) gives (190,3,4) and (32,37,56).
#[test]
fn regression_transformed_bitmap_rounding_and_damage_match_on_cpu_and_gpu() {
    use fusuma_render::{Affine, Image};
    fn paint<R: Renderer>(r: &mut R, clip: Rect, image: &Image<'_>)
    where
        R::Error: core::fmt::Debug,
    {
        r.save().unwrap();
        r.clip(clip).unwrap();
        assert!(r.transform(Affine::translate(0.0625, 0.0)).unwrap());
        r.draw_image(image, Point::new(0, 0)).unwrap();
        r.restore().unwrap();
    }
    let mut rgba = [0u8; 8 * 8 * 4];
    for y in 0..8 {
        rgba[(y * 8 + 3) * 4..(y * 8 + 4) * 4].copy_from_slice(&[200, 0, 0, 255]);
    }
    let image = Image::new(8, 8, &rgba).unwrap();
    let bg = Color::rgb(20, 40, 60);
    let mut cpu = cpu_twin(12, 12);
    cpu.clear(bg).unwrap();
    paint(&mut cpu, Rect::new(0, 0, 12, 12), &image);
    for y in 0..12 {
        for x in 0..12 {
            let expected = if y < 8 && x == 3 {
                Color::rgb(190, 3, 4)
            } else if y < 8 && x == 4 {
                Color::rgb(32, 37, 56)
            } else {
                bg
            };
            assert_eq!(cpu.pixel(x, y).unwrap(), expected, "CPU ({x},{y})");
        }
    }
    let Some(mut gpu_whole) = gpu(12, 12) else {
        return;
    };
    gpu_whole.clear(bg).unwrap();
    paint(&mut gpu_whole, Rect::new(0, 0, 12, 12), &image);
    let (mean, most, at) = apart(&cpu, &gpu_whole, 12, 12);
    same(most, mean, at);
    // Repaint just the changed stripe on a previous frame. Clearing is itself clipped; outside the
    // damage must retain its old contents, while both changed columns match a complete new frame.
    let mut old_rgba = rgba;
    for y in 0..8 {
        old_rgba[(y * 8 + 3) * 4] = 40;
    }
    let old_image = Image::new(8, 8, &old_rgba).unwrap();
    let mut cpu_damage = cpu_twin(12, 12);
    let mut gpu_damage = gpu(12, 12).unwrap();
    for r in [
        &mut cpu_damage as &mut dyn Renderer<Error = _>,
        &mut gpu_damage,
    ] {
        r.clear(bg).unwrap();
    }
    paint(&mut cpu_damage, Rect::new(0, 0, 12, 12), &old_image);
    paint(&mut gpu_damage, Rect::new(0, 0, 12, 12), &old_image);
    for r in [
        &mut cpu_damage as &mut dyn Renderer<Error = _>,
        &mut gpu_damage,
    ] {
        r.save().unwrap();
        r.clip(Rect::new(3, 0, 2, 8)).unwrap();
        r.fill_rect(Rect::new(0, 0, 12, 12), 0, bg).unwrap();
        assert!(r.transform(Affine::translate(0.0625, 0.0)).unwrap());
        r.draw_image(&image, Point::new(0, 0)).unwrap();
        r.restore().unwrap();
    }
    let (_, most, at) = apart(&cpu, &cpu_damage, 12, 12);
    assert_eq!(most, 0, "CPU changed damage at {at:?}");
    let (_, most, at) = apart(&gpu_whole, &gpu_damage, 12, 12);
    assert_eq!(most, 0, "GPU changed damage at {at:?}");
    for vertical in [true, false] {
        let mut cpu_parts = cpu_twin(12, 12);
        let mut gpu_parts = gpu(12, 12).unwrap();
        cpu_parts.clear(bg).unwrap();
        gpu_parts.clear(bg).unwrap();
        for n in 0..12 {
            let clip = if vertical {
                Rect::new(n, 0, 1, 12)
            } else {
                Rect::new(0, n, 12, 1)
            };
            paint(&mut cpu_parts, clip, &image);
            paint(&mut gpu_parts, clip, &image);
        }
        let (_, most, at) = apart(&cpu, &cpu_parts, 12, 12);
        assert_eq!(most, 0, "CPU partial vertical={vertical} at {at:?}");
        let (_, most, at) = apart(&gpu_whole, &gpu_parts, 12, 12);
        assert_eq!(most, 0, "GPU partial vertical={vertical} at {at:?}");
    }
}

#[test]
fn regression_transformed_bitmap_half_covered_clip_matches_on_cpu_and_gpu() {
    use fusuma_render::{Affine, Image, PathCmd};
    fn paint<R: Renderer>(r: &mut R, clip: Rect, image: &Image<'_>)
    where
        R::Error: core::fmt::Debug,
    {
        let triangle = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(8, 0)),
            PathCmd::LineTo(Point::new(0, 8)),
            PathCmd::Close,
        ];
        r.save().unwrap();
        r.clip(clip).unwrap();
        assert!(r.clip_path(&triangle).unwrap());
        assert!(r.transform(Affine::translate(0.0625, 0.0)).unwrap());
        r.draw_image(image, Point::new(0, 0)).unwrap();
        r.restore().unwrap();
    }
    let mut rgba = [0u8; 8 * 8 * 4];
    for y in 0..8 {
        rgba[(y * 8 + 3) * 4..(y * 8 + 4) * 4].copy_from_slice(&[200, 0, 0, 255]);
    }
    let image = Image::new(8, 8, &rgba).unwrap();
    let bg = Color::rgb(20, 40, 60);
    let Some(mut gpu_whole) = gpu(12, 12) else {
        return;
    };
    let mut cpu = cpu_twin(12, 12);
    cpu.clear(bg).unwrap();
    gpu_whole.clear(bg).unwrap();
    paint(&mut cpu, Rect::new(0, 0, 12, 12), &image);
    paint(&mut gpu_whole, Rect::new(0, 0, 12, 12), &image);
    // The diagonal cuts these pixels in half: coverage 128, sampled alpha 120 and 8.
    assert_eq!(cpu.pixel(3, 4), Some(Color::rgb(105, 21, 32)));
    assert_eq!(cpu.pixel(4, 3), Some(Color::rgb(26, 39, 58)));
    assert_eq!(cpu.pixel(3, 5), Some(bg));
    let (mean, most, at) = apart(&cpu, &gpu_whole, 12, 12);
    same(most, mean, at);
    for vertical in [true, false] {
        let mut cpu_parts = cpu_twin(12, 12);
        let mut gpu_parts = gpu(12, 12).unwrap();
        cpu_parts.clear(bg).unwrap();
        gpu_parts.clear(bg).unwrap();
        for n in 0..12 {
            let clip = if vertical {
                Rect::new(n, 0, 1, 12)
            } else {
                Rect::new(0, n, 12, 1)
            };
            paint(&mut cpu_parts, clip, &image);
            paint(&mut gpu_parts, clip, &image);
        }
        let (_, most, at) = apart(&cpu, &cpu_parts, 12, 12);
        assert_eq!(most, 0, "CPU partial vertical={vertical} at {at:?}");
        let (_, most, at) = apart(&gpu_whole, &gpu_parts, 12, 12);
        assert_eq!(most, 0, "GPU partial vertical={vertical} at {at:?}");
    }
}

#[test]
fn regression_transformed_text_rounding_and_damage_match_on_cpu_and_gpu() {
    use fusuma_render::{Affine, Font, TextStyle};
    fn paint<R: Renderer>(r: &mut R, clip: Rect, style: &TextStyle)
    where
        R::Error: core::fmt::Debug,
    {
        r.save().unwrap();
        r.clip(clip).unwrap();
        assert!(r.transform(Affine::translate(0.0625, 0.0)).unwrap());
        r.draw_text("Hi", Point::new(2, 2), style).unwrap();
        r.restore().unwrap();
    }
    let Some(mut gpu_whole) = gpu(32, 20) else {
        return;
    };
    for font in [Font::Bitmap, Font::Sans] {
        let style = TextStyle::new(10, Color::rgb(200, 0, 0)).font(font);
        let bg = Color::rgb(20, 40, 60);
        let mut cpu = cpu_twin(32, 20);
        cpu.clear(bg).unwrap();
        gpu_whole.clear(bg).unwrap();
        paint(&mut cpu, Rect::new(0, 0, 32, 20), &style);
        paint(&mut gpu_whole, Rect::new(0, 0, 32, 20), &style);
        assert!((0..20).any(|y| (0..32).any(|x| cpu.pixel(x, y).unwrap() != bg)));
        let (mean, most, at) = apart(&cpu, &gpu_whole, 32, 20);
        same(most, mean, at);
        for vertical in [true, false] {
            let mut cpu_parts = cpu_twin(32, 20);
            let mut gpu_parts = gpu(32, 20).unwrap();
            cpu_parts.clear(bg).unwrap();
            gpu_parts.clear(bg).unwrap();
            for n in 0..if vertical { 32 } else { 20 } {
                let clip = if vertical {
                    Rect::new(n, 0, 1, 20)
                } else {
                    Rect::new(0, n, 32, 1)
                };
                paint(&mut cpu_parts, clip, &style);
                paint(&mut gpu_parts, clip, &style);
            }
            let (_, most, at) = apart(&cpu, &cpu_parts, 32, 20);
            assert_eq!(
                most, 0,
                "CPU {font:?} partial vertical={vertical} at {at:?}"
            );
            let (_, most, at) = apart(&gpu_whole, &gpu_parts, 32, 20);
            assert_eq!(
                most, 0,
                "GPU {font:?} partial vertical={vertical} at {at:?}"
            );
        }
    }
}

#[cfg(feature = "icons")]
#[test]
fn regression_icon_overlap_gpu_cache_clip_damage_and_size_boundary() {
    use fusuma_icons::Icon;
    use fusuma_render::{Font, TextStyle};
    fn paint<R: Renderer>(r: &mut R, clip: Rect, size: u32, rounded: bool)
    where
        R::Error: core::fmt::Debug,
    {
        paint_color(r, clip, size, rounded, Color::rgba(255, 255, 255, 128));
    }
    fn paint_color<R: Renderer>(r: &mut R, clip: Rect, size: u32, rounded: bool, color: Color)
    where
        R::Error: core::fmt::Debug,
    {
        r.save().unwrap();
        r.clip(clip).unwrap();
        if rounded {
            r.clip_rounded(Rect::new(3, 3, 22, 22), 6).unwrap();
        }
        let glyph = Icon::Plus.glyph().to_string();
        r.draw_text(
            &glyph,
            Point::new(2, 2),
            &TextStyle::new(size, color).font(Font::Icons),
        )
        .unwrap();
        r.restore().unwrap();
    }
    let Some(mut gpu_whole) = gpu(32, 32) else {
        return;
    };
    for rounded in [false, true] {
        let mut cpu = cpu_twin(32, 32);
        cpu.clear(Color::BLACK).unwrap();
        gpu_whole.clear(Color::BLACK).unwrap();
        paint(&mut cpu, Rect::new(0, 0, 32, 32), 24, rounded);
        paint(&mut gpu_whole, Rect::new(0, 0, 32, 32), 24, rounded);
        assert_eq!(cpu.pixel(13, 13), Some(Color::rgb(128, 128, 128)));
        let (mean, most, at) = apart(&cpu, &gpu_whole, 32, 32);
        same(most, mean, at);
        for vertical in [true, false] {
            let mut cpu_parts = cpu_twin(32, 32);
            let mut gpu_parts = gpu(32, 32).unwrap();
            cpu_parts.clear(Color::BLACK).unwrap();
            gpu_parts.clear(Color::BLACK).unwrap();
            for n in 0..32 {
                let clip = if vertical {
                    Rect::new(n, 0, 1, 32)
                } else {
                    Rect::new(0, n, 32, 1)
                };
                paint(&mut cpu_parts, clip, 24, rounded);
                paint(&mut gpu_parts, clip, 24, rounded);
            }
            let (_, most, at) = apart(&cpu, &cpu_parts, 32, 32);
            assert_eq!(
                most, 0,
                "CPU rounded={rounded} vertical={vertical} at {at:?}"
            );
            let (_, most, at) = apart(&gpu_whole, &gpu_parts, 32, 32);
            assert_eq!(
                most, 0,
                "GPU rounded={rounded} vertical={vertical} at {at:?}"
            );
        }
        // Replace the opaque old icon only inside its 30x30 damaged bounds.
        let mut damaged = gpu(32, 32).unwrap();
        damaged.clear(Color::BLACK).unwrap();
        paint_color(
            &mut damaged,
            Rect::new(0, 0, 32, 32),
            24,
            rounded,
            Color::WHITE,
        );
        damaged.save().unwrap();
        damaged.clip(Rect::new(0, 0, 30, 30)).unwrap();
        damaged
            .fill_rect(Rect::new(0, 0, 32, 32), 0, Color::BLACK)
            .unwrap();
        damaged.restore().unwrap();
        paint(&mut damaged, Rect::new(0, 0, 30, 30), 24, rounded);
        let (_, most, at) = apart(&gpu_whole, &damaged, 32, 32);
        assert_eq!(most, 0, "GPU changed damage rounded={rounded} at {at:?}");
        // Clear and repaint the same icon with its kept mask/atlas on the same renderer.
        let first = gpu_whole.read();
        #[cfg(feature = "gpu-profile")]
        let before = gpu_whole.trace();
        gpu_whole.clear(Color::BLACK).unwrap();
        paint(&mut gpu_whole, Rect::new(0, 0, 32, 32), 24, rounded);
        assert_eq!(gpu_whole.read(), first, "repeat rounded={rounded}");
        #[cfg(feature = "gpu-profile")]
        assert!(gpu_whole.trace().glyph_atlas_hits > before.glyph_atlas_hits);
    }
    // The diagonal x+y=27 cuts the crossing pixel in half: clip 128/255 times glyph alpha
    // 128/255 rounds to 64/255. Reopening the shaped clip in strips must not alter the glyph.
    fn clipped<R: Renderer>(r: &mut R, clip: Rect)
    where
        R::Error: core::fmt::Debug,
    {
        use fusuma_render::PathCmd;
        let triangle = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(27, 0)),
            PathCmd::LineTo(Point::new(0, 27)),
            PathCmd::Close,
        ];
        r.save().unwrap();
        r.clip(clip).unwrap();
        assert!(r.clip_path(&triangle).unwrap());
        paint(r, Rect::new(0, 0, 32, 32), 24, false);
        r.restore().unwrap();
    }
    let mut cpu = cpu_twin(32, 32);
    cpu.clear(Color::BLACK).unwrap();
    gpu_whole.clear(Color::BLACK).unwrap();
    clipped(&mut cpu, Rect::new(0, 0, 32, 32));
    clipped(&mut gpu_whole, Rect::new(0, 0, 32, 32));
    assert_eq!(cpu.pixel(13, 13), Some(Color::rgb(64, 64, 64)));
    let (mean, most, at) = apart(&cpu, &gpu_whole, 32, 32);
    same(most, mean, at);
    let mut parts = gpu(32, 32).unwrap();
    parts.clear(Color::BLACK).unwrap();
    for n in 0..32 {
        clipped(&mut parts, Rect::new(n, 0, 1, 32));
    }
    let (_, most, at) = apart(&gpu_whole, &parts, 32, 32);
    assert_eq!(most, 0, "GPU shaped-clip damage at {at:?}");
    // Runtime mask reuse is bounded to 512px. At 513px the direct Plus outline must still blend once.
    for size in [512, 513] {
        let mut cpu = cpu_twin(520, 520);
        let mut device = gpu(520, 520).unwrap();
        cpu.clear(Color::BLACK).unwrap();
        device.clear(Color::BLACK).unwrap();
        paint(&mut cpu, Rect::new(0, 0, 520, 520), size, false);
        paint(&mut device, Rect::new(0, 0, 520, 520), size, false);
        let at = 2 + (size / 2) as i32;
        assert_eq!(
            cpu.pixel(at, at),
            Some(Color::rgb(128, 128, 128)),
            "size={size}"
        );
        let (mean, most, at) = apart(&cpu, &device, 520, 520);
        same(most, mean, at);
    }
}

#[test]
fn regression_gpu_shift_matches_cpu_with_overlap_clips_and_edges() {
    let Some(mut g) = gpu(12, 10) else { return };
    let mut c = sumie::new(12, 10).unwrap();
    let cases = [
        (Rect::new(1, 1, 9, 8), 3),
        (Rect::new(0, 0, 12, 10), -2),
        (Rect::new(3, 2, 4, 5), 1),
        (Rect::new(0, 0, 12, 10), 0),
        (Rect::new(0, 0, 12, 10), i32::MIN),
        (Rect::new(0, 0, 12, 10), 10),
        (Rect::new(-1, 0, 2, 2), 1),
        (Rect::new(11, 9, 2, 1), 1),
        (Rect::new(0, 0, 0, 2), 1),
        (Rect::new(i32::MAX, 0, 2, 2), 1),
    ];
    for (rect, dy) in cases {
        for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
            r.clear(Color::rgb(10, 20, 30)).unwrap();
            for y in 0..10 {
                r.fill_rect(
                    Rect::new(0, y, 12, 1),
                    0,
                    Color::rgb(y as u8 * 19, y as u8 * 7, 99),
                )
                .unwrap();
            }
            r.save().unwrap();
            r.clip_rounded(Rect::new(4, 3, 2, 2), 1).unwrap();
        }
        // Populate the read cache, then leave another draw pending before shifting.
        let _ = g.read();
        for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
            r.fill_rect(Rect::new(4, 3, 1, 1), 0, Color::rgb(250, 1, 3))
                .unwrap();
        }
        let reads = g.read_backs();
        assert_eq!(
            g.shift_area(rect, dy),
            c.shift_area(rect, dy),
            "{rect:?} {dy}"
        );
        assert_eq!(g.read_backs(), reads);
        assert_eq!(
            g.read(),
            (0..10)
                .flat_map(|y| (0..12).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let p = c.pixel(x, y).unwrap();
                    u32::from(p.a) << 24
                        | u32::from(p.r) << 16
                        | u32::from(p.g) << 8
                        | u32::from(p.b)
                })
                .collect::<Vec<_>>(),
            "{rect:?} {dy}"
        );
        g.restore().unwrap();
        c.restore().unwrap();
    }
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
        r.translate(2, 1).unwrap();
    }
    let rect = Rect::new(-1, 0, 8, 8);
    assert_eq!(g.shift_area(rect, -3), c.shift_area(rect, -3));
    let (mean, most, at) = apart(&g, &c, 12, 10);
    assert_eq!((mean, most), (0.0, 0), "{at:?}");
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
        r.transform(fusuma_render::Affine::scale(2.0, 2.0)).unwrap();
    }
    assert!(!g.shift_area(rect, 1));
    assert!(!c.shift_area(rect, 1));
}

#[test]
fn regression_large_corner_root_matches_cpu() {
    let Some(mut g) = gpu(2000, 2000) else { return };
    let mut c = sumie::new(2000, 2000).unwrap();
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
        r.clear(Color::BLACK).unwrap();
        r.fill_rect(Rect::new(0, 0, 2000, 2000), 1000, Color::WHITE)
            .unwrap();
    }
    let (mean, most, at) = apart(&g, &c, 2000, 2000);
    same(most, mean, at);
}

#[test]
fn regression_large_corner_root_rounding_down_matches_cpu() {
    // The opposite rounding direction, near the maximum radius accepted by the quad pipeline.
    let Some(mut g) = gpu(1, 1) else { return };
    let mut c = sumie::new(1, 1).unwrap();
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
        r.clear(Color::BLACK).unwrap();
        r.fill_rect(Rect::new(-3490, -5470, 30282, 30282), 15141, Color::WHITE)
            .unwrap();
    }
    assert_eq!(g.pixel(0, 0), c.pixel(0, 0));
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
    assert!(
        mean < 0.5 && (most <= 2 || !exact()),
        "{mean} {most} {at:?}"
    );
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

/// Boxes, rings and discs drawn by the quad pipeline: translucent, with small and large corners, rings whose hole has
/// the radius less the width, and a gradient each way, over an opaque picture.
fn quads<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::effects::Gradient;
    r.clear(Color::rgb(30, 60, 90)).unwrap();
    let mut seed = 7u32;
    let mut next = |m: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 8) % m
    };
    for i in 0..90 {
        // The last third inside two rounded clips: every pixel multiplied by both, each rounded.
        if i == 60 {
            r.save().unwrap();
            r.clip_rounded(Rect::new(30, 20, 240, 190), 40).unwrap();
            // Its corner's arc crosses the first one's (near 263, 193): pixels both clips take from.
            r.clip_rounded(Rect::new(30, 20, 250, 180), 40).unwrap();
        }
        let rect = Rect::new(
            next(280) as i32 - 20,
            next(200) as i32 - 20,
            next(90) + 1,
            next(90) + 1,
        );
        let color = Color::rgba(
            next(256) as u8,
            next(256) as u8,
            next(256) as u8,
            next(256) as u8,
        );
        match next(6) {
            0 => r.fill_rect(rect, next(60), color).unwrap(),
            1 => r.stroke_rect(rect, next(60), next(12) + 1, color).unwrap(),
            5 => r.stroke_rect(rect, 0, next(9) + 1, color).unwrap(),
            2 => r
                .fill_circle(fusuma_render::Point::new(rect.x, rect.y), next(40), color)
                .unwrap(),
            3 => r
                .fill_gradient(
                    rect,
                    next(30),
                    Gradient::vertical(color, Color::rgb(250, 240, 10)),
                )
                .unwrap(),
            _ => {
                let (from, to) = (Color::rgba(250, 10, 200, 90), color);
                let deg = next(400) as u16;
                let g = match next(4) {
                    0 => Gradient::horizontal(from, to),
                    1 => Gradient::radial(from, to).stop(300, Color::rgb(0, 200, 90)),
                    2 => Gradient::angle(from, to, deg),
                    _ => Gradient::sweep(from, to, deg).stop(700, Color::rgba(9, 9, 9, 0)),
                };
                r.fill_gradient(rect, next(30), g).unwrap();
            }
        }
    }
    r.restore().unwrap();
    // Steps by a table over a translated, partly hidden box, and one larger than the picture.
    r.save().unwrap();
    r.translate(-40, 15).unwrap();
    r.fill_gradient(
        Rect::new(10, 150, 120, 70),
        25,
        Gradient::radial(Color::rgb(255, 255, 255), Color::rgba(0, 0, 80, 200)),
    )
    .unwrap();
    r.restore().unwrap();
    r.fill_gradient(
        Rect::new(-50, -60, 500, 400),
        0,
        Gradient::sweep(Color::rgba(255, 0, 0, 40), Color::rgba(0, 0, 255, 40), 30),
    )
    .unwrap();
    // Steps over most of the picture, many times: the masks' buffer fills and is drawn between them.
    for k in 0..6 {
        r.fill_gradient(
            Rect::new(0, 0, 320, 230 + k),
            0,
            Gradient::angle(
                Color::rgba(255, 255, 0, 20),
                Color::rgba(0, 255, 255, 20),
                40 * k as u16,
            ),
        )
        .unwrap();
    }
    // Corners large enough that the root is past what 32 bits square.
    r.fill_rect(
        Rect::new(-30_000, -30_000, 60_200, 60_150),
        30_000,
        Color::rgba(255, 255, 255, 60),
    )
    .unwrap();
    r.stroke_rect(
        Rect::new(20, 20, 200, 150),
        70,
        9,
        Color::rgba(0, 0, 0, 200),
    )
    .unwrap();
    // A corner wider than 181 px: its distances square past 32 bits.
    r.stroke_rect(Rect::new(10, 10, 600, 500), 220, 3, Color::rgb(255, 200, 0))
        .unwrap();
    // A rim pixel (1 across, 64 down) whose distance squared, 268 500 992, has a float root one past the whole one.
    r.fill_circle(
        fusuma_render::Point::new(150, 100),
        64,
        Color::rgb(255, 255, 255),
    )
    .unwrap();
}

#[test]
fn quads_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = sumie::new(320, 240).unwrap();
    quads(&mut g);
    quads(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    println!("quads: mean {mean:.4}/255, largest {most} at {at:?}");
    // The same integer coverage and the same rounding: the same picture to the bit.
    same(most, mean, at);
}

/// The CPU engine as the GPU engine runs it: text laid out at run time.
fn cpu_twin(w: u16, h: u16) -> sumie::Embedded<sumie::Frame32<Vec<u32>>, Vec<u32>> {
    let n = usize::from(w) * usize::from(h);
    let frame = sumie::Frame32::new(w, h, vec![0u32; n]).unwrap();
    let mut r = sumie::Embedded::with_layers(frame, vec![0u32; n]);
    r.set_run_time_text(true);
    r
}

#[test]
fn runtime_text_ink_metrics_are_forwarded_to_the_cpu_glyph_engine() {
    use fusuma_render::{Font, TextStyle};
    let Some(mut gpu) = gpu(640, 128) else {
        return;
    };
    let mut cpu = cpu_twin(640, 128);
    let fonts = fusuma_fonts::FontSet::choose(Some("fusuma"), None, None).unwrap();
    gpu.set_fonts(fonts);
    cpu.set_fonts(fonts);
    gpu.translate(3, 4).unwrap();
    cpu.translate(3, 4).unwrap();
    let style = TextStyle::new(64, Color::WHITE).font(Font::SansBold);
    let at = Point::new(64, 40);
    let expected = cpu.measure_text_ink("ÎÉlévation Î", at, &style).unwrap();
    let ink = expected.ink.unwrap();
    cpu.clear(Color::BLACK).unwrap();
    cpu.draw_text("ÎÉlévation Î", at, &style).unwrap();
    let mut device = None::<fusuma_render::TextInkBounds>;
    for y in 0..128 {
        for x in 0..640 {
            if cpu.pixel(x, y).unwrap() == Color::BLACK {
                continue;
            }
            let (x, y) = (i64::from(x), i64::from(y));
            device = Some(match device {
                None => fusuma_render::TextInkBounds {
                    left: x,
                    top: y,
                    right: x + 1,
                    bottom: y + 1,
                },
                Some(b) => fusuma_render::TextInkBounds {
                    left: b.left.min(x),
                    top: b.top.min(y),
                    right: b.right.max(x + 1),
                    bottom: b.bottom.max(y + 1),
                },
            });
        }
    }
    let device = device.expect("runtime text must draw visible ink");
    assert_eq!(
        (ink.left + 3, ink.top + 4, ink.right + 3, ink.bottom + 4),
        (device.left, device.top, device.right, device.bottom)
    );
    assert_eq!(
        gpu.measure_text_ink("ÎÉlévation Î", at, &style),
        Some(expected)
    );
    gpu.clip(Rect::new(0, 0, 2, 2)).unwrap();
    assert_eq!(
        gpu.measure_text_ink("ÎÉlévation Î", at, &style),
        Some(expected)
    );
}

#[test]
fn regression_explicit_typography_cpu_gpu_geometry_ink_clips_and_cache() {
    use fusuma_render::{Affine, Font, TextStyle};
    use sumie::{TextMetrics, TextSpacing};

    let Some(mut gpu) = gpu(192, 96) else { return };
    let mut cpu = cpu_twin(192, 96);
    let fonts = fusuma_fonts::FontSet::choose(Some("fusuma"), None, None).unwrap();
    gpu.set_fonts(fonts);
    cpu.set_fonts(fonts);
    let text = "AV Îé אב";
    let at = Point::new(10, 15);
    let style = TextStyle::new(28, Color::WHITE)
        .font(Font::Sans)
        .typography(18, 32);
    let metrics = TextSpacing::new(TextMetrics::new(18, 28), 32);
    assert_eq!(
        cpu.measure_text(text, &style),
        cpu.measure_text_with_spacing(text, &style, metrics)
            .unwrap()
    );
    assert_eq!(
        gpu.measure_text(text, &style),
        cpu.measure_text(text, &style)
    );
    for i in [0, 1, 2, text.len()] {
        let expected = cpu.caret_x_with_spacing(text, &style, metrics, i).unwrap();
        assert_eq!(
            cpu.caret_x(text, &style, i),
            (expected.max(0.0) + 0.5) as u32
        );
        assert_eq!(gpu.caret_x(text, &style, i), cpu.caret_x(text, &style, i));
        let x = cpu.caret_x(text, &style, i) as i32;
        assert_eq!(
            cpu.index_at(text, &style, x),
            cpu.index_at_with_spacing(text, &style, metrics, x as f32)
                .unwrap()
        );
        assert_eq!(gpu.index_at(text, &style, x), cpu.index_at(text, &style, x));
    }
    let mut cpu_spans = Vec::new();
    let mut gpu_spans = Vec::new();
    cpu.selection_spans(text, &style, 1, text.len(), &mut |a, b| {
        cpu_spans.push((a, b))
    });
    gpu.selection_spans(text, &style, 1, text.len(), &mut |a, b| {
        gpu_spans.push((a, b))
    });
    assert!(!cpu_spans.is_empty());
    let shaped_spans: Vec<_> = cpu
        .selection_spans_with_spacing(text, &style, metrics, 1, text.len())
        .unwrap()
        .into_iter()
        .map(|(a, b)| (a.round() as i32, b.round() as i32))
        .collect();
    assert_eq!(cpu_spans, shaped_spans);
    assert_eq!(cpu_spans, gpu_spans);
    let ink = cpu.measure_text_ink(text, at, &style).unwrap();
    assert!(ink.ink.is_some());
    assert_eq!(ink.advance, cpu.measure_text(text, &style));
    assert_eq!(gpu.measure_text_ink(text, at, &style), Some(ink));

    for transformed in [false, true] {
        cpu.clear(Color::BLACK).unwrap();
        gpu.clear(Color::BLACK).unwrap();
        for r in [&mut cpu as &mut dyn Renderer<Error = _>, &mut gpu] {
            r.save().unwrap();
            r.clip(Rect::new(3, 5, 120, 70)).unwrap();
            if transformed {
                assert!(r.transform(Affine::scale(1.25, 1.25)).unwrap());
            }
            r.draw_text(text, at, &style).unwrap();
            r.restore().unwrap();
        }
        let (mean, most, position) = apart(&cpu, &gpu, 192, 96);
        same(most, mean, position);
        assert!((0..96).any(|y| (0..120).any(|x| cpu.pixel(x, y) != Some(Color::BLACK))));
        let first = gpu.read();
        gpu.clear(Color::BLACK).unwrap();
        gpu.save().unwrap();
        gpu.clip(Rect::new(3, 5, 120, 70)).unwrap();
        if transformed {
            assert!(gpu.transform(Affine::scale(1.25, 1.25)).unwrap());
        }
        gpu.draw_text(text, at, &style).unwrap();
        gpu.restore().unwrap();
        assert_eq!(gpu.read(), first, "cache hit changed the output");
    }
}

/// Inter's bundled runtime weights and JetBrains Mono use the same explicit style
/// through the standard CPU and GPU renderers. The explicit CPU spacing API is a
/// separate contract check; both paths share shaping/rasterization, not an independent
/// font oracle. Physical adapter and presentation acceptance are separate runs.
#[test]
fn styled_typography_roles_spacing_and_clip_match_cpu_and_gpu() {
    use fusuma_render::{Font, TextStyle};
    use sumie::{TextMetrics, TextSpacing};

    const W: u16 = 256;
    const H: u16 = 64;
    const CLIP: Rect = Rect::new(16, 0, 80, 64);
    let Some(mut gpu) = gpu(u32::from(W), u32::from(H)) else {
        return;
    };
    let fonts = fusuma_fonts::FontSet::choose(Some("fusuma"), None, None).unwrap();
    let sans = fonts.sans.expect("the Inter preset must be linked");
    assert!(sans.medium.is_some() && sans.semibold.is_some() && sans.bold.is_some());
    assert!(fonts.mono.is_some(), "the mono preset must be linked");
    gpu.set_fonts(fonts);
    let text = "AV Îé Șț café office";
    let at = Point::new(2, 8);

    for font in [
        Font::Sans,
        Font::SansMedium,
        Font::SansSemibold,
        Font::SansBold,
        Font::Mono,
    ] {
        for (tracking, color) in [(32, Color::WHITE), (96, Color::rgba(220, 100, 40, 180))] {
            let style = TextStyle::new(30, color)
                .font(font)
                .typography(20, tracking);
            let spacing = TextSpacing::new(TextMetrics::new(20, 30), tracking);
            let mut cpu = cpu_twin(W, H);
            let mut explicit = cpu_twin(W, H);
            let mut unclipped = cpu_twin(W, H);
            for renderer in [&mut cpu, &mut explicit, &mut unclipped] {
                renderer.set_fonts(fonts);
                renderer.clear(Color::BLACK).unwrap();
            }
            cpu.clip(CLIP).unwrap();
            explicit.clip(CLIP).unwrap();
            gpu.clear(Color::BLACK).unwrap();
            gpu.save().unwrap();
            gpu.clip(CLIP).unwrap();

            let expected = explicit
                .measure_text_with_spacing(text, &style, spacing)
                .expect("runtime shaping must accept these metrics");
            let unspaced = explicit
                .measure_text_with_spacing(
                    text,
                    &style,
                    TextSpacing::new(TextMetrics::new(20, 30), 0),
                )
                .unwrap();
            assert!(
                expected.w > unspaced.w,
                "{font:?}: tracking must affect advance"
            );
            assert_eq!(cpu.measure_text(text, &style), expected);
            assert_eq!(gpu.measure_text(text, &style), expected);
            cpu.draw_text(text, at, &style).unwrap();
            gpu.draw_text(text, at, &style).unwrap();
            gpu.restore().unwrap();
            assert_eq!(
                explicit
                    .draw_text_with_spacing(text, at, &style, spacing)
                    .unwrap(),
                Some(expected)
            );
            unclipped.draw_text(text, at, &style).unwrap();

            let mut visible = 0;
            let mut clipped = 0;
            for y in 0..i32::from(H) {
                for x in 0..i32::from(W) {
                    let pixel = cpu.pixel(x, y).unwrap();
                    assert_eq!(
                        pixel,
                        explicit.pixel(x, y).unwrap(),
                        "{font:?} tracking={tracking} ({x},{y})"
                    );
                    if pixel != Color::BLACK {
                        visible += 1;
                        assert!((16..96).contains(&x), "ink escaped the clip at ({x},{y})");
                    } else if unclipped.pixel(x, y).unwrap() != Color::BLACK {
                        clipped += 1;
                    }
                }
            }
            assert!(
                visible > 0 && clipped > 0,
                "{font:?} tracking={tracking}: clip must retain and remove ink"
            );
            assert_eq!(gpu.read().len(), usize::from(W) * usize::from(H));
            let mut gpu_visible = 0;
            for y in 0..i32::from(H) {
                for x in 0..i32::from(W) {
                    if gpu.pixel(x, y).unwrap() != Color::BLACK {
                        gpu_visible += 1;
                        assert!((16..96).contains(&x), "GPU ink escaped clip at ({x},{y})");
                    }
                }
            }
            assert!(
                gpu_visible > 0,
                "{font:?} tracking={tracking}: GPU must paint visible ink"
            );
            let (mean, most, position) = apart(&cpu, &gpu, i32::from(W), i32::from(H));
            same(most, mean, position);
        }
    }
}

/// Paths and text as coverage the GPU mixes: a stroke that crosses itself (its loop is covered once, not cut out),
/// paths and text over the picture's edges, text over boxes and over text, a box drawn by the CPU engine (a clip by
/// a rounded box) just before text.
fn masks<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Font, PathCmd, Point, TextStyle};
    r.clear(Color::rgb(240, 236, 228)).unwrap();
    r.fill_rect(Rect::new(10, 10, 140, 60), 12, Color::rgb(30, 60, 200))
        .unwrap();
    let knot = [
        PathCmd::MoveTo(Point::new(20, 150)),
        PathCmd::CubicTo(
            Point::new(220, 40),
            Point::new(220, 260),
            Point::new(20, 150),
        ),
        PathCmd::LineTo(Point::new(-40, 230)),
    ];
    r.stroke_path(&knot, 9, Color::rgba(200, 30, 60, 180))
        .unwrap();
    let star = [
        PathCmd::MoveTo(Point::new(260, -30)),
        PathCmd::LineTo(Point::new(300, 90)),
        PathCmd::LineTo(Point::new(190, 10)),
        PathCmd::LineTo(Point::new(330, 10)),
        PathCmd::LineTo(Point::new(220, 90)),
        PathCmd::Close,
    ];
    r.fill_path(&star, Color::rgba(20, 140, 60, 200)).unwrap();
    r.stroke_path_dashed(
        &knot,
        3,
        fusuma_render::dash::Dash::new(9, 5),
        Color::rgba(0, 0, 0, 160),
    )
    .unwrap();
    for (i, size) in [11, 14, 17, 23, 31].into_iter().enumerate() {
        let style =
            TextStyle::new(size, Color::rgba(10, 10, 20, 230 - 30 * i as u8)).font(Font::Sans);
        r.draw_text(
            "Sumie mixes glyphs, Ågå 1/7",
            Point::new(-12 + 9 * i as i32, 40 + 34 * i as i32),
            &style,
        )
        .unwrap();
    }
    r.save().unwrap();
    r.clip_rounded(Rect::new(150, 120, 120, 70), 20).unwrap();
    r.fill_rect(Rect::new(140, 110, 140, 90), 0, Color::rgb(250, 200, 40))
        .unwrap();
    r.restore().unwrap();
    // Text and paths inside two rounded clips.
    r.save().unwrap();
    r.clip_rounded(Rect::new(5, 100, 150, 130), 30).unwrap();
    r.clip_rounded(Rect::new(20, 120, 150, 130), 45).unwrap();
    r.stroke_path(&knot, 5, Color::rgba(20, 20, 160, 210))
        .unwrap();
    let small = TextStyle::new(15, Color::rgba(90, 0, 60, 200)).font(Font::Sans);
    for k in 0..6 {
        r.draw_text(
            "clipped clipped clipped",
            Point::new(0, 105 + 20 * k),
            &small,
        )
        .unwrap();
    }
    r.restore().unwrap();
    // Inside a clip by a path, a second one inside that, and a rounded clip inside both: each takes its share.
    r.save().unwrap();
    let cut = [
        PathCmd::MoveTo(Point::new(170, 5)),
        PathCmd::LineTo(Point::new(318, 30)),
        PathCmd::LineTo(Point::new(300, 140)),
        PathCmd::LineTo(Point::new(160, 110)),
        PathCmd::Close,
    ];
    assert!(r.clip_path(&cut).unwrap());
    r.fill_rect(
        Rect::new(150, 0, 170, 150),
        0,
        Color::rgba(250, 120, 0, 160),
    )
    .unwrap();
    let lens = [
        PathCmd::MoveTo(Point::new(190, 20)),
        PathCmd::CubicTo(
            Point::new(330, -10),
            Point::new(330, 150),
            Point::new(190, 120),
        ),
        PathCmd::Close,
    ];
    assert!(r.clip_path(&lens).unwrap());
    r.fill_path(&star, Color::rgba(0, 80, 200, 220)).unwrap();
    let mid = TextStyle::new(18, Color::rgba(255, 255, 240, 240)).font(Font::Sans);
    r.draw_text("masked twice over", Point::new(185, 60), &mid)
        .unwrap();
    r.clip_rounded(Rect::new(200, 40, 100, 80), 30).unwrap();
    r.fill_rect(
        Rect::new(150, 0, 170, 150),
        8,
        Color::rgba(30, 200, 90, 120),
    )
    .unwrap();
    r.restore().unwrap();
    // Another clip where the first was, while what was drawn inside the first still waits to go on.
    r.save().unwrap();
    assert!(r.clip_path(&lens).unwrap());
    r.fill_rect(
        Rect::new(150, 0, 170, 150),
        0,
        Color::rgba(120, 0, 160, 140),
    )
    .unwrap();
    r.restore().unwrap();
    let white = TextStyle::new(19, Color::WHITE).font(Font::Mono);
    r.draw_text("over the clip", Point::new(160, 150), &white)
        .unwrap();
    r.draw_text("off the edge", Point::new(250, 225), &white)
        .unwrap();
}

#[test]
fn paths_and_text_as_coverage_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    masks(&mut g);
    masks(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    println!("masks: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

#[test]
fn paths_drawn_again_from_what_was_kept_are_the_same_picture() {
    use fusuma_render::{PathCmd, Point};
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    // The whole scene twice: the second time every path is the one kept from the first.
    for _ in 0..2 {
        masks(&mut g);
        masks(&mut c);
    }
    // The same path moved: the local coverage is reused.
    let wedge = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(40, 6)),
        PathCmd::LineTo(Point::new(9, 37)),
        PathCmd::Close,
    ];
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
        for k in 0..4 {
            r.save().unwrap();
            r.translate(30 + 50 * k, 180).unwrap();
            r.fill_path(&wedge, Color::rgba(90, 20, 200, 200)).unwrap();
            r.restore().unwrap();
        }
    }
    let (mean, most, at) = apart(&g, &c, 320, 240);
    same(most, mean, at);
}

#[test]
fn regression_styled_strokes_are_the_cpu_engines_pixels() {
    use fusuma_render::{PathCmd, StrokeCap, StrokeJoin, StrokeStyle};
    let Some(mut g) = gpu(120, 100) else { return };
    let mut c = cpu_twin(120, 100);
    let path = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::CubicTo(Point::new(25, -5), Point::new(25, 30), Point::new(2, 28)),
        PathCmd::LineTo(Point::new(10, 12)),
        PathCmd::Close,
    ];
    let dot = [
        PathCmd::MoveTo(Point::new(12, 12)),
        PathCmd::LineTo(Point::new(12, 12)),
    ];
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
        r.clear(Color::rgb(20, 40, 60)).unwrap();
        for (i, cap) in [StrokeCap::Butt, StrokeCap::Round, StrokeCap::Square]
            .into_iter()
            .enumerate()
        {
            for (j, join) in [
                StrokeJoin::Bevel,
                StrokeJoin::Round,
                StrokeJoin::Miter { limit: 1800 },
            ]
            .into_iter()
            .enumerate()
            {
                r.save().unwrap();
                r.clip_rounded(Rect::new(2 + 38 * i as i32, 2 + 30 * j as i32, 35, 29), 4)
                    .unwrap();
                r.translate(5 + 38 * i as i32, 5 + 30 * j as i32).unwrap();
                let style = StrokeStyle::new(5)
                    .with_cap(cap)
                    .with_join(join)
                    .with_dash(&[7, 3, 2], 3);
                assert!(
                    r.stroke_path_styled(&path, &style, Color::rgba(220, 70, 30, 190))
                        .unwrap()
                );
                assert!(
                    r.stroke_path_styled(
                        &dot,
                        &style.with_dash(&[], 0),
                        Color::rgba(30, 180, 90, 150)
                    )
                    .unwrap()
                );
                r.restore().unwrap();
            }
        }
        r.save().unwrap();
        r.translate(85, 65).unwrap();
        let square = StrokeStyle::new(8).with_cap(StrokeCap::Square);
        assert!(
            r.stroke_path_styled(&dot, &square, Color::rgba(250, 220, 10, 180))
                .unwrap()
        );
        r.restore().unwrap();
        r.save().unwrap();
        let mask = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(36, 0)),
            PathCmd::LineTo(Point::new(0, 40)),
            PathCmd::Close,
        ];
        assert!(r.clip_path(&mask).unwrap());
        assert!(
            r.transform(fusuma_render::Affine::scale(1.25, 0.75))
                .unwrap()
        );
        let style = StrokeStyle::new(6)
            .with_cap(StrokeCap::Square)
            .with_join(StrokeJoin::Round)
            .with_dash(&[8, 2], 5);
        assert!(
            r.stroke_path_styled(&path, &style, Color::rgba(120, 20, 200, 180))
                .unwrap()
        );
        r.restore().unwrap();
    }
    let (mean, most, at) = apart(&g, &c, 120, 100);
    same(most, mean, at);
}

#[test]
fn regression_styled_gpu_noops_do_not_exhaust_dash_work() {
    use fusuma_render::{PathCmd, StrokeCap, StrokeStyle};
    let Some(mut g) = gpu(24, 16) else { return };
    let path = [
        PathCmd::MoveTo(Point::new(0, 8)),
        PathCmd::LineTo(Point::new(20_000, 8)),
    ];
    let dash = [1, 1];
    assert!(
        g.stroke_path_styled(
            &path,
            &StrokeStyle::new(0)
                .with_cap(StrokeCap::Butt)
                .with_dash(&dash, 0),
            Color::WHITE
        )
        .unwrap()
    );
    assert!(
        g.stroke_path_styled(
            &path,
            &StrokeStyle::new(3)
                .with_cap(StrokeCap::Butt)
                .with_dash(&dash, 0),
            Color::rgba(255, 255, 255, 0)
        )
        .unwrap()
    );
    let far = [
        PathCmd::MoveTo(Point::new(i32::MAX, 0)),
        PathCmd::LineTo(Point::new(i32::MAX, 8)),
    ];
    assert!(
        g.stroke_path_styled(
            &far,
            &StrokeStyle::new(3).with_cap(StrokeCap::Butt),
            Color::WHITE
        )
        .unwrap()
    );
    assert_eq!(g.pixel(4, 8).unwrap().a, 0);
}

#[test]
fn regression_styled_gpu_uses_cpu_fallback_when_masks_exceed_gpu_capacity() {
    use fusuma_render::{PathCmd, StrokeCap, StrokeStyle};
    let Some(mut g) = gpu(24, 16) else { return };
    let mask = [
        PathCmd::MoveTo(Point::new(1, 1)),
        PathCmd::LineTo(Point::new(23, 1)),
        PathCmd::LineTo(Point::new(23, 15)),
        PathCmd::LineTo(Point::new(1, 15)),
        PathCmd::Close,
    ];
    for _ in 0..5 {
        assert!(g.clip_path(&mask).unwrap());
    }
    let path = [
        PathCmd::MoveTo(Point::new(2, 8)),
        PathCmd::LineTo(Point::new(20, 8)),
    ];
    assert!(
        g.stroke_path_styled(
            &path,
            &StrokeStyle::new(4).with_cap(StrokeCap::Butt),
            Color::WHITE
        )
        .unwrap()
    );
    assert_eq!(g.pixel(10, 8), Some(Color::WHITE));
    assert_eq!(g.pixel(0, 8).unwrap().a, 0);
}

/// A styled stroke is mixed on the GPU from the CPU engine's coverage; a clip stack deeper than the
/// GPU's mask layers sends the whole stroke to the CPU sprite fallback instead. Both are held to the
/// CPU engine's own pixels here, over see-through ink. A clip whose coverage is entirely opaque takes
/// nothing from a clip already inside it, so it must not spend one of the four layers: the same
/// stroke under eight of those and a narrowing clip still reaches the GPU.
#[cfg(feature = "gpu-profile")]
#[test]
fn regression_styled_stroke_deep_clip_layers_parity_and_accounting() {
    use fusuma_render::{PathCmd, StrokeCap, StrokeJoin, StrokeStyle};

    // Not a rectangle (a point on an edge, so `as_rect` refuses it) and past every edge of the picture:
    // whatever clip is open inside it, its coverage is opaque everywhere that clip reaches.
    let full = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(32, 0)),
        PathCmd::LineTo(Point::new(64, 0)),
        PathCmd::LineTo(Point::new(64, 64)),
        PathCmd::LineTo(Point::new(0, 64)),
        PathCmd::Close,
    ];
    // A triangle whose lower edge cuts the clip: it narrows with real partial coverage.
    let cut = [
        PathCmd::MoveTo(Point::new(2, 2)),
        PathCmd::LineTo(Point::new(62, 2)),
        PathCmd::LineTo(Point::new(62, 50)),
        PathCmd::LineTo(Point::new(2, 62)),
        PathCmd::Close,
    ];
    let stroke = [
        PathCmd::MoveTo(Point::new(6, 12)),
        PathCmd::LineTo(Point::new(58, 12)),
        PathCmd::LineTo(Point::new(58, 52)),
    ];

    fn scene<R: Renderer>(
        r: &mut R,
        full: &[PathCmd],
        cut: &[PathCmd],
        stroke: &[PathCmd],
        redundant: usize,
        narrowing: usize,
    ) where
        R::Error: core::fmt::Debug,
    {
        r.clear(Color::BLACK).unwrap();
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::rgba(30, 80, 140, 160))
            .unwrap();
        r.save().unwrap();
        r.clip(Rect::new(8, 8, 48, 44)).unwrap();
        for _ in 0..redundant {
            assert!(r.clip_path(full).unwrap());
        }
        for _ in 0..narrowing {
            assert!(r.clip_path(cut).unwrap());
        }
        let style = StrokeStyle::new(5)
            .with_cap(StrokeCap::Square)
            .with_join(StrokeJoin::Round)
            .with_dash(&[7, 3], 2);
        assert!(
            r.stroke_path_styled(stroke, &style, Color::rgba(240, 60, 30, 190))
                .unwrap()
        );
        r.restore().unwrap();
    }

    // The mean and largest difference of the two pictures, quiet where `apart` names each pixel.
    let spread = |a: &dyn Probe, b: &dyn Probe| {
        let (mut sum, mut most, mut at) = (0u64, 0u8, (0, 0));
        for y in 0..64 {
            for x in 0..64 {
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
        (sum as f64 / (64.0 * 64.0 * 4.0), most, at)
    };

    let Some(mut g) = gpu(64, 64) else { return };
    let mut c = cpu_twin(64, 64);
    // The masks that narrow, which is what the GPU's layers are spent on.
    for (redundant, narrowing, on_gpu) in [
        (0, 1, true),
        (0, 4, true),
        (0, 5, false),
        (2, 1, true),
        (8, 1, true),
        (8, 0, true),
        (8, 5, false),
    ] {
        g.flush();
        let before = g.trace();
        scene(&mut g, &full, &cut, &stroke, redundant, narrowing);
        scene(&mut c, &full, &cut, &stroke, redundant, narrowing);
        g.flush();
        let after = g.trace();
        let staged = after.staged_pixels - before.staged_pixels;
        if on_gpu {
            assert_eq!(
                staged, 0,
                "{redundant} opaque and {narrowing} narrowing clip masks must mix on the GPU"
            );
            assert_eq!(
                after.clip_depth_fallbacks, before.clip_depth_fallbacks,
                "{redundant} opaque and {narrowing} narrowing clip masks must not decline"
            );
        } else {
            assert!(
                staged > 0,
                "{redundant} opaque and {narrowing} narrowing clip masks are deeper than the GPU holds"
            );
            assert!(
                after.clip_depth_fallbacks > before.clip_depth_fallbacks,
                "{redundant} opaque and {narrowing} narrowing clip masks must be counted as declined"
            );
        }
        let (mean, most, at) = apart(&g, &c, 64, 64);
        same(most, mean, at);
        // Outside the rectangular clip nothing is drawn, on either engine.
        let clip = Rect::new(8, 8, 48, 44);
        for (x, y) in [(0, 0), (7, 30), (60, 30), (30, 63), (63, 63)] {
            assert!(!clip.contains(Point::new(x, y)));
            assert_eq!(
                g.pixel(x, y),
                c.pixel(x, y),
                "({x}, {y}) {redundant} redundant, {narrowing} narrowing"
            );
        }
    }

    // The narrowing mask lands in layer zero, past the ones left out; reopened with the same
    // coverage it is the snapshot's, without another upload.
    scene(&mut g, &full, &cut, &stroke, 8, 1);
    g.flush();
    let reopened = g.trace();
    scene(&mut g, &full, &cut, &stroke, 8, 1);
    scene(&mut c, &full, &cut, &stroke, 8, 1);
    g.flush();
    assert_eq!(
        g.trace().clip_uploads,
        reopened.clip_uploads,
        "the same coverage behind opaque masks is layer zero's own"
    );
    let (mean, most, at) = apart(&g, &c, 64, 64);
    same(most, mean, at);

    // Cross the four-layer capacity inside one retained frame, with nothing flushed between the
    // draws: the strokes under four masks or fewer mix on the GPU, the one under five narrowing
    // masks is the CPU engine's and goes on as a sprite, and the ones after it mix again — in draw
    // order, or the see-through strokes would differ.
    scene(&mut g, &full, &cut, &stroke, 0, 4);
    scene(&mut c, &full, &cut, &stroke, 0, 4);
    let frame = |r: &mut dyn Renderer<Error = _>, depth: usize| {
        r.save().unwrap();
        for _ in 0..depth {
            assert!(r.clip_path(&cut).unwrap());
        }
        let style = StrokeStyle::new(6)
            .with_cap(StrokeCap::Butt)
            .with_join(StrokeJoin::Bevel)
            .with_dash(&[5, 4], 0);
        assert!(
            r.stroke_path_styled(&stroke, &style, Color::rgba(40, 220, 90, 210))
                .unwrap()
        );
        r.restore().unwrap();
    };
    g.flush();
    let before = g.trace();
    for depth in [4usize, 5, 4, 2, 0] {
        frame(&mut g, depth);
        frame(&mut c, depth);
    }
    g.flush();
    let after = g.trace();
    assert!(
        after.staged_pixels > before.staged_pixels,
        "the five-mask stroke is the CPU engine's"
    );
    assert_eq!(
        after.clip_depth_fallbacks - before.clip_depth_fallbacks,
        1,
        "one stroke crossed the layers"
    );
    let (mean, most, at) = apart(&g, &c, 64, 64);
    same(most, mean, at);
    assert_ne!(g.pixel(30, 12), Some(Color::BLACK), "the strokes show");
    assert_eq!(g.pixel(0, 30), c.pixel(0, 30), "outside the clip");

    // The same clips over the other draws: a box, a picture and text take the CPU fallback together
    // when the layers are exceeded, and every pixel of them is still the CPU engine's.
    let rgba = [
        230u8, 90, 20, 200, 10, 200, 90, 255, 30, 60, 240, 120, 250, 250, 40, 255,
    ];
    let image = fusuma_render::Image::new(2, 2, &rgba).unwrap();
    let mixed = |r: &mut dyn Renderer<Error = _>, depth: usize| {
        r.save().unwrap();
        for _ in 0..depth {
            assert!(r.clip_path(&cut).unwrap());
        }
        r.fill_rect(Rect::new(12, 14, 34, 18), 3, Color::rgba(120, 220, 60, 170))
            .unwrap();
        r.draw_image_in(&image, Rect::new(20, 20, 9, 7)).unwrap();
        r.draw_text(
            "deep clip",
            Point::new(14, 22),
            &fusuma_render::TextStyle::new(9, Color::rgba(250, 240, 30, 210)),
        )
        .unwrap();
        r.restore().unwrap();
    };
    for depth in [1usize, 4, 5] {
        g.flush();
        let before = g.trace();
        mixed(&mut g, depth);
        mixed(&mut c, depth);
        g.flush();
        let after = g.trace();
        if depth > 4 {
            assert!(
                after.staged_pixels > before.staged_pixels,
                "a box, a picture and text over five masks are the CPU engine's"
            );
            assert!(after.clip_depth_fallbacks > before.clip_depth_fallbacks);
        } else {
            assert_eq!(after.staged_pixels, before.staged_pixels, "depth {depth}");
            assert_eq!(after.clip_depth_fallbacks, before.clip_depth_fallbacks);
        }
        let (mean, most, at) = if depth > 4 {
            spread(&g, &c)
        } else {
            apart(&g, &c, 64, 64)
        };
        if depth > 4 {
            // The CPU engine's own pixels, mixed as a sprite over what the GPU already drew: a
            // coverage edge can round differently from the CPU's direct blend (README,
            // "Styled strokes"). Adapters that quantize the source before blending add rounding.
            let limit = if exact() { 1 } else { 4 };
            assert!(
                most <= limit && mean < 0.08,
                "mean {mean} most {most} at {at:?}"
            );
        } else {
            same(most, mean, at);
        }
        if exact() && depth <= 4 {
            assert_eq!(g.pixel(30, 30), c.pixel(30, 30), "depth {depth}");
        }
        assert_ne!(g.pixel(30, 30), Some(Color::BLACK), "depth {depth} drew");
    }
}

/// Whether a clip by a mask is opaque over all of its area is settled where its bytes are written, not read again on
/// every draw: this holds the GPU engine to the CPU engine's own pixels under opaque masks anywhere in the stack (first,
/// in the middle, last, eight of them), with the draws translated, and wants a mask that is opaque but for a hole in the
/// middle or a part of a pixel at the clip's own edge still to take a layer of its own.
#[cfg(feature = "gpu-profile")]
#[test]
fn regression_opaque_mask_classification_order_translation_and_fringe_parity() {
    use fusuma_render::PathCmd;

    // The rectangle every mask below is opened inside.
    let clip = Rect::new(8, 8, 48, 44);
    // All of it, and past it: opaque everywhere the clip reaches. Its point on an edge keeps it from being read as a
    // rectangle, which would be a clip by a rectangle and no mask at all.
    let whole = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(32, 0)),
        PathCmd::LineTo(Point::new(64, 0)),
        PathCmd::LineTo(Point::new(64, 64)),
        PathCmd::LineTo(Point::new(0, 64)),
        PathCmd::Close,
    ];
    // The same, its lower edge slanting out of the clip: the part of a pixel it leaves lies where nothing is drawn.
    let past = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(64, 0)),
        PathCmd::LineTo(Point::new(64, 54)),
        PathCmd::LineTo(Point::new(0, 58)),
        PathCmd::Close,
    ];
    // A triangle whose lower edge cuts through the clip: it narrows with partial coverage across it.
    let cut = [
        PathCmd::MoveTo(Point::new(2, 2)),
        PathCmd::LineTo(Point::new(62, 2)),
        PathCmd::LineTo(Point::new(62, 50)),
        PathCmd::LineTo(Point::new(2, 62)),
        PathCmd::Close,
    ];
    // 255 in every pixel of the clip but the row on its own bottom edge, where the edge leaves a part: the one place a
    // reading that stops early, or looks at corners or edges, would get it wrong.
    let fringe = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(64, 0)),
        PathCmd::LineTo(Point::new(64, 50)),
        PathCmd::LineTo(Point::new(0, 56)),
        PathCmd::Close,
    ];
    // 255 everywhere but a hole in the middle of the clip, on whole pixels: not a part anywhere, and still not opaque.
    let hole = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(64, 0)),
        PathCmd::LineTo(Point::new(64, 64)),
        PathCmd::LineTo(Point::new(0, 64)),
        PathCmd::Close,
        PathCmd::MoveTo(Point::new(28, 28)),
        PathCmd::LineTo(Point::new(40, 28)),
        PathCmd::LineTo(Point::new(40, 40)),
        PathCmd::LineTo(Point::new(28, 40)),
        PathCmd::Close,
    ];
    let masks: [(&[PathCmd], bool); 5] = [
        (&whole, true),
        (&cut, false),
        (&fringe, false),
        (&hole, false),
        (&past, true),
    ];
    let (whole, cut, fringe, hole, past) = (0usize, 1, 2, 3, 4);

    // The draws under the clips: see-through ink, a picture and text, all of it translated, so a mask's place and the
    // place of what it clips are not both at zero.
    fn scene<R: Renderer>(r: &mut R, masks: &[(&[PathCmd], bool)], plan: &[usize])
    where
        R::Error: core::fmt::Debug,
    {
        use fusuma_render::{Image, TextStyle};
        let rgba = [
            230u8, 90, 20, 200, 10, 200, 90, 255, 30, 60, 240, 120, 250, 250, 40, 255,
        ];
        let image = Image::new(2, 2, &rgba).unwrap();
        r.clear(Color::BLACK).unwrap();
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::rgba(30, 80, 140, 160))
            .unwrap();
        r.save().unwrap();
        r.clip(Rect::new(8, 8, 48, 44)).unwrap();
        for &k in plan {
            assert!(r.clip_path(masks[k].0).unwrap());
        }
        r.translate(3, 2).unwrap();
        r.fill_rect(Rect::new(12, 14, 34, 18), 3, Color::rgba(120, 220, 60, 170))
            .unwrap();
        r.draw_image_in(&image, Rect::new(20, 20, 12, 10)).unwrap();
        r.draw_text(
            "mask",
            Point::new(14, 22),
            &TextStyle::new(9, Color::rgba(250, 240, 30, 210)),
        )
        .unwrap();
        r.restore().unwrap();
    }

    let Some(mut g) = gpu(64, 64) else { return };
    let mut c = cpu_twin(64, 64);
    let mut control = gpu(64, 64).expect("same GPU as the fixture");
    let plans: [&[usize]; 12] = [
        &[whole],
        &[cut, whole],
        // Three masks only: none is left out, so the opaque one takes a layer, where it must multiply by 255 and
        // nothing else.
        &[cut, whole, cut],
        &[whole, cut, cut, cut, cut],
        &[cut, whole, cut, cut, cut],
        &[cut, cut, cut, cut, whole],
        &[cut, past, cut, cut, cut],
        &[whole, whole, whole, whole, whole, whole, whole, whole, cut],
        &[whole, cut, cut, cut, cut, cut],
        &[cut, fringe, cut, cut, cut],
        &[cut, hole, cut, cut, cut],
        &[fringe, fringe, fringe, fringe, fringe],
    ];
    for plan in plans {
        // What narrows is what the layers are spent on: everything else is a layer that would take nothing.
        let narrowing = plan.iter().filter(|k| !masks[**k].1).count();
        let mixes = narrowing <= 4;
        g.flush();
        let before = g.trace();
        scene(&mut g, &masks, plan);
        scene(&mut c, &masks, plan);
        g.flush();
        let after = g.trace();
        let staged = after.staged_pixels - before.staged_pixels;
        let declined = after.clip_depth_fallbacks - before.clip_depth_fallbacks;
        let why = format!("{plan:?}");
        let without_opaque: Vec<_> = plan.iter().copied().filter(|k| !masks[*k].1).collect();
        scene(&mut control, &masks, &without_opaque);
        control.flush();
        let (_, identity_error, at) = apart(&g, &control, 64, 64);
        assert_eq!(
            identity_error, 0,
            "{why}: opaque mask changed a GPU pixel at {at:?}"
        );
        if mixes {
            // What narrows is what the four layers are spent on, so this reaches the GPU.
            assert_eq!(staged, 0, "{why} must mix on the GPU");
            assert_eq!(declined, 0, "{why} must not decline");
            let (mean, most, at) = apart(&g, &c, 64, 64);
            same(most, mean, at);
        } else {
            // Past the four layers: the CPU engine draws, and the counters say so. Were an opaque mask classified as
            // narrowing, or a mask that narrows classified as opaque, the count and the pixels would both be wrong.
            assert!(staged > 0, "{why} is past the four layers");
            assert!(declined > 0, "{why} must be counted as declined");
            let (mean, most, at) = apart(&g, &c, 64, 64);
            // The CPU engine's own pixels, mixed as a sprite over what the GPU drew: text and a picture over
            // see-through ink round a level or two differently from the CPU's direct blend (README, "Styled
            // strokes"). Source quantization before blending can add rounding on some devices.
            // The GPU-only comparison above still requires exact opaque-mask identity.
            let (limit, mean_limit) = if exact() { (2, 0.02) } else { (4, 0.08) };
            assert!(
                most <= limit && mean < mean_limit,
                "{why}: mean {mean} most {most} at {at:?}"
            );
        }
        // Nothing outside the clip, and something inside it: the masks were opened and did their work.
        for (x, y) in [(0, 0), (60, 30), (30, 63)] {
            assert!(!clip.contains(Point::new(x, y)));
            assert_eq!(g.pixel(x, y), c.pixel(x, y), "({x}, {y}) {why}");
        }
        assert_ne!(g.pixel(30, 30), Some(Color::BLACK), "{why} drew");
    }

    // In one retained frame, nothing flushed between the draws: two masks first, both on the GPU — the opaque one too,
    // as there are no more than four — then five, the opaque one left out, so a layer that held it has to take a mask
    // that narrows. The order the layers hold them in is what keeps the see-through draws apart.
    scene(&mut g, &masks, &[cut, whole]);
    scene(&mut c, &masks, &[cut, whole]);
    for plan in [
        &[cut, whole, cut, cut, cut][..],
        &[cut, whole][..],
        &[whole][..],
    ] {
        scene(&mut g, &masks, plan);
        scene(&mut c, &masks, plan);
    }
    g.flush();
    let (mean, most, at) = apart(&g, &c, 64, 64);
    same(most, mean, at);

    // The same coverage behind eight opaque masks is layer zero's own: no upload at all, and the pixels are the CPU
    // engine's. One mask narrows, so one layer is all the GPU needs and the snapshot's bytes are what it holds.
    let deep = [whole, whole, whole, whole, whole, whole, whole, whole, cut];
    scene(&mut g, &masks, &deep);
    g.flush();
    let settled = g.trace();
    for _ in 0..3 {
        scene(&mut g, &masks, &deep);
    }
    g.flush();
    assert_eq!(
        g.trace().clip_uploads,
        settled.clip_uploads,
        "the same coverage in layer zero is the snapshot's, opaque masks or not"
    );
    for _ in 0..4 {
        scene(&mut c, &masks, &deep);
    }
    let (mean, most, at) = apart(&g, &c, 64, 64);
    same(most, mean, at);
}

/// Pictures by every sampling and extend, at their own size, larger and smaller, over the clip's edge, inside a
/// rounded clip and a clip by a path.
fn pictures<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Extend, Image, PathCmd, Point, Sampling};
    // 7 by 5, every alpha from clear to opaque, colours that change in each channel.
    let mut rgba = Vec::new();
    for y in 0..5u32 {
        for x in 0..7u32 {
            let a = [0, 40, 128, 200, 255][((x + 2 * y) % 5) as usize];
            rgba.extend_from_slice(&[
                (x * 37) as u8,
                (y * 61) as u8,
                ((x * y * 13) % 256) as u8,
                a,
            ]);
        }
    }
    let base = Image::new(7, 5, &rgba).unwrap();
    r.clear(Color::rgb(250, 248, 240)).unwrap();
    r.fill_rect(Rect::new(0, 0, 320, 40), 0, Color::rgb(20, 30, 40))
        .unwrap();
    // A path first: the coverage staged before a picture leaves the bytes not a whole number of words.
    let tri = [
        PathCmd::MoveTo(Point::new(300, 50)),
        PathCmd::LineTo(Point::new(317, 53)),
        PathCmd::LineTo(Point::new(305, 71)),
        PathCmd::Close,
    ];
    r.fill_path(&tri, Color::rgba(200, 30, 30, 220)).unwrap();
    let small = fusuma_render::TextStyle::new(13, Color::rgba(200, 30, 30, 220));
    r.draw_text("ij", Point::new(296, 74), &small).unwrap();
    let mut x = 4;
    for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
        let image = base.sampling(sampling);
        r.draw_image(&image, Point::new(x, 4)).unwrap();
        r.draw_image_in(&image, Rect::new(x, 14, 37, 23)).unwrap();
        r.draw_image_in(&image, Rect::new(x + 40, 14, 4, 3))
            .unwrap();
        r.draw_image_in(&image, Rect::new(x + 50, 4, 51, 75))
            .unwrap();
        for (k, extend) in [Extend::Pad, Extend::Repeat, Extend::Reflect]
            .into_iter()
            .enumerate()
        {
            let y = 90 + 40 * k as i32;
            r.fill_image(
                Rect::new(x, y, 90, 34),
                &image,
                Rect::new(x + 20, y + 6, 17, 11),
                extend,
            )
            .unwrap();
        }
        x += 105;
    }
    let image = base.sampling(Sampling::Bilinear);
    // Over the picture's edge, and moved.
    r.draw_image_in(&image, Rect::new(-9, 205, 30, 40)).unwrap();
    r.save().unwrap();
    r.translate(30, 200).unwrap();
    r.clip_rounded(Rect::new(0, 0, 60, 36), 14).unwrap();
    r.draw_image_in(&image, Rect::new(-3, -2, 70, 41)).unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    let wedge = [
        PathCmd::MoveTo(Point::new(110, 196)),
        PathCmd::LineTo(Point::new(190, 206)),
        PathCmd::LineTo(Point::new(130, 238)),
        PathCmd::Close,
    ];
    r.clip_path(&wedge).unwrap();
    r.draw_image_in(&base, Rect::new(100, 190, 100, 50))
        .unwrap();
    r.restore().unwrap();
}

#[test]
fn pictures_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    pictures(&mut g);
    pictures(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("pictures: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Bicubic pictures with hard edges (opaque beside clear, black beside white: the cubic overshoots most there),
/// larger and smaller than themselves, by every extend, moved, under a rounded clip and in a faded layer.
fn bicubic<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Extend, Image, Sampling};
    let mut hard = Vec::new();
    for y in 0..6u32 {
        for x in 0..6u32 {
            let on = (x + y) % 2 == 0;
            let a = if x == 5 {
                0
            } else {
                [255, 255, 3, 128][(y % 4) as usize]
            };
            let v = if on { 255 } else { 0 };
            hard.extend_from_slice(&[v, 255 - v, (x * 50) as u8, a]);
        }
    }
    let hard = Image::new(6, 6, &hard).unwrap().sampling(Sampling::Bicubic);
    let soft = made(23, 17, 5);
    let soft = Image::new(23, 17, &soft)
        .unwrap()
        .sampling(Sampling::Bicubic);
    r.clear(Color::rgb(30, 90, 160)).unwrap();
    let mut x = 2;
    for (w, h) in [(6, 6), (7, 5), (13, 29), (40, 40), (3, 2), (61, 9)] {
        r.draw_image_in(&hard, Rect::new(x, 2, w, h)).unwrap();
        r.draw_image_in(&soft, Rect::new(x, 50, w, h)).unwrap();
        x += w as i32 + 3;
    }
    r.draw_image_in(&soft, Rect::new(2, 100, 11, 8)).unwrap();
    r.draw_image_in(&soft, Rect::new(20, 100, 97, 71)).unwrap();
    for (k, extend) in [Extend::Pad, Extend::Repeat, Extend::Reflect]
        .into_iter()
        .enumerate()
    {
        let x = 125 + 65 * k as i32;
        r.fill_image(
            Rect::new(x, 100, 60, 70),
            &hard,
            Rect::new(x + 9, 110, 19, 13),
            extend,
        )
        .unwrap();
    }
    r.save().unwrap();
    r.translate(-7, 175).unwrap();
    r.clip_rounded(Rect::new(10, 0, 120, 60), 20).unwrap();
    r.draw_image_in(&hard, Rect::new(0, -5, 150, 70)).unwrap();
    r.restore().unwrap();
    r.push_layer(Rect::new(140, 175, 170, 60), 140).unwrap();
    r.draw_image_in(&soft, Rect::new(140, 175, 170, 60))
        .unwrap();
    r.pop_layer().unwrap();
}

#[test]
fn bicubic_pictures_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    bicubic(&mut g);
    bicubic(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("bicubic: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// A bicubic picture is sampled on the GPU: kept, it sends only its columns and rows (eight words each), not the
/// pixels the CPU engine would draw (21 600 bytes here); from a lent texture the same, and the same picture. 256 bytes\n/// are left for what a draw sends besides (the lent texture's own uniforms).
#[test]
fn a_bicubic_picture_is_drawn_on_the_gpu() {
    use fusuma_render::{Image, Sampling};
    use sumie::gpu::wgpu::TextureFormat;
    let Some(mut g) = gpu(200, 100) else { return };
    let rgba = made(30, 20, 9);
    let image = Image::new(30, 20, &rgba)
        .unwrap()
        .sampling(Sampling::Bicubic);
    g.draw_image_in(&image.keep(3), Rect::new(0, 0, 90, 60))
        .unwrap();
    let at = g.sent();
    g.draw_image_in(&image.keep(3), Rect::new(0, 0, 90, 60))
        .unwrap();
    let kept = g.sent() - at;
    assert!(kept <= 4 * 8 * (90 + 60) + 256, "{kept}");
    let t = lent(&g, (30, 20), &rgba, TextureFormat::Rgba8Unorm);
    assert!(g.set_texture(4, &t));
    let at = g.sent();
    g.draw_image_in(&image.keep(4), Rect::new(100, 0, 90, 60))
        .unwrap();
    let from_texture = g.sent() - at;
    assert!(from_texture <= 4 * 8 * (90 + 60) + 256, "{from_texture}");
    let mut c = cpu_twin(200, 100);
    c.draw_image_in(&image, Rect::new(0, 0, 90, 60)).unwrap();
    c.draw_image_in(&image, Rect::new(0, 0, 90, 60)).unwrap();
    c.draw_image_in(&image, Rect::new(100, 0, 90, 60)).unwrap();
    let (mean, most, at) = apart(&g, &c, 200, 100);
    same(most, mean, at);
}

/// A picture whose pixels and two words a column and row fit the room a 20 by 20 target stages in, and whose eight
/// words for bicubic do not: drawn by the CPU engine, the same picture. Staged past the room it would spill into the
/// atlas after it, over the kept picture drawn on top.
#[test]
fn a_bicubic_picture_past_the_room_is_drawn_by_the_cpu() {
    use fusuma_render::{Image, Sampling};
    // Room: 20 × 20 + 65 536 bytes; 128 × 127 pixels and 2 × 40 words fit it, 8 × 40 do not.
    let (w, h) = (128, 127);
    assert!((w * h + 2 * 40) * 4 + 4 <= 20 * 20 + 65_536);
    assert!((w * h + 8 * 40) * 4 + 4 > 20 * 20 + 65_536);
    let Some(mut g) = gpu(20, 20) else { return };
    let rgba = made(w, h, 4);
    let image = Image::new(w, h, &rgba).unwrap().sampling(Sampling::Bicubic);
    let kept = made(16, 16, 8);
    let kept = Image::new(16, 16, &kept).unwrap();
    g.draw_image(&kept.keep(5), Point::new(2, 2)).unwrap();
    g.draw_image_in(&image, Rect::new(0, 0, 20, 20)).unwrap();
    g.draw_image(&kept.keep(5), Point::new(2, 2)).unwrap();
    let mut c = cpu_twin(20, 20);
    c.draw_image(&kept, Point::new(2, 2)).unwrap();
    c.draw_image_in(&image, Rect::new(0, 0, 20, 20)).unwrap();
    c.draw_image(&kept, Point::new(2, 2)).unwrap();
    let (mean, most, at) = apart(&g, &c, 20, 20);
    same(most, mean, at);
}

/// A picture of `w` by `h` whose pixels depend on `seed`.
fn made(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let v = x.wrapping_mul(31) ^ y.wrapping_mul(17) ^ seed.wrapping_mul(97);
            rgba.extend_from_slice(&[
                v as u8,
                (v >> 3) as u8,
                (v >> 6) as u8,
                [255, 128, 40][(v % 3) as usize],
            ]);
        }
    }
    rgba
}

/// Pictures with an id, over three frames: drawn again, an id that comes back at another size, and many large ones
/// that fill the atlas so it is emptied between them.
fn kept_pictures<R: Renderer>(r: &mut R, frame: u32)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Image, Sampling};
    r.clear(Color::rgb(240, 240, 240)).unwrap();
    let small = made(9, 6, 1);
    let image = Image::new(9, 6, &small).unwrap().keep(1);
    for i in 0..4 {
        r.draw_image_in(
            &image.sampling(Sampling::Bilinear),
            Rect::new(4 + 40 * i as i32, 4, 30 + 3 * i, 20),
        )
        .unwrap();
    }
    r.draw_image(&image, Point::new(200, 4)).unwrap();
    // The same id at another size: another picture.
    let other = made(5, 8 + frame, 2);
    r.draw_image_in(
        &Image::new(5, 8 + frame, &other).unwrap().keep(1),
        Rect::new(220, 4, 40, 40),
    )
    .unwrap();
    // Large pictures, more than the atlas holds together.
    for k in 0..10u32 {
        // Each id with its own pixels; every other frame they move along by one.
        let id = k + frame % 2;
        let rgba = made(600, 600, 10 + id);
        let large = Image::new(600, 600, &rgba)
            .unwrap()
            .keep(100 + u64::from(id));
        let (x, y) = (4 + 31 * k as i32, 60 + 20 * (k % 3) as i32);
        r.draw_image_in(
            &large.sampling(Sampling::Bilinear),
            Rect::new(x, y, 29, 120),
        )
        .unwrap();
    }
    r.draw_image_in(&image, Rect::new(10, 200, 300, 30))
        .unwrap();
}

#[test]
fn kept_pictures_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    for frame in 0..3 {
        kept_pictures(&mut g, frame);
        kept_pictures(&mut c, frame);
        let (mean, most, at) = apart(&g, &c, 320, 240);
        eprintln!("kept pictures {frame}: mean {mean:.4}/255, largest {most} at {at:?}");
        same(most, mean, at);
        let _ = g.read();
    }
}

#[test]
fn a_kept_picture_is_not_read_again() {
    use fusuma_render::Image;
    let Some(mut g) = gpu(20, 10) else { return };
    let (red, blue) = ([255, 0, 0, 255].repeat(4), [0, 0, 255, 255].repeat(4));
    g.draw_image(&Image::new(2, 2, &red).unwrap().keep(7), Point::new(0, 0))
        .unwrap();
    let _ = g.read();
    // Other pixels under the same id (a promise broken): the kept ones are drawn.
    g.draw_image(&Image::new(2, 2, &blue).unwrap().keep(7), Point::new(5, 0))
        .unwrap();
    g.draw_image(&Image::new(2, 2, &blue).unwrap(), Point::new(10, 0))
        .unwrap();
    assert_eq!(g.pixel(5, 0), Some(Color::rgb(255, 0, 0)));
    assert_eq!(g.pixel(10, 0), Some(Color::rgb(0, 0, 255)));
}

/// What `g` draws at `(x, 0)` for a picture of one colour under `id` drawn there, `w` by `h` (into 2 by 2).
fn kept_colour(g: &mut Gpu, id: u64, (w, h): (u32, u32), rgb: [u8; 3], x: i32) -> Option<Color> {
    let rgba = [rgb[0], rgb[1], rgb[2], 255].repeat((w * h) as usize);
    let image = fusuma_render::Image::new(w, h, &rgba).unwrap().keep(id);
    g.draw_image_in(&image, Rect::new(x, 0, 2, 2)).unwrap();
    g.pixel(x, 0)
}

/// The atlas is seen from outside by a promise broken: other pixels under a kept id show the kept ones while they are
/// kept, and the new ones once they are not.
#[test]
fn kept_pictures_are_placed_again_by_size_and_after_the_atlas_empties() {
    let (red, blue, green) = ([255, 0, 0], [0, 0, 255], [0, 255, 0]);
    let (r, b, gr) = (
        Color::rgb(255, 0, 0),
        Color::rgb(0, 0, 255),
        Color::rgb(0, 255, 0),
    );
    let Some(mut g) = gpu(40, 10) else { return };
    assert_eq!(kept_colour(&mut g, 7, (2, 2), red, 0), Some(r));
    assert_eq!(kept_colour(&mut g, 7, (2, 2), blue, 3), Some(r));
    // Another height, then another width: another picture.
    assert_eq!(kept_colour(&mut g, 7, (2, 3), blue, 6), Some(b));
    assert_eq!(kept_colour(&mut g, 7, (3, 3), green, 9), Some(gr));
    // Larger than the room a frame stages in: kept, and drawn from what was kept.
    assert_eq!(kept_colour(&mut g, 8, (200, 200), red, 12), Some(r));
    assert_eq!(kept_colour(&mut g, 8, (200, 200), blue, 15), Some(r));

    // An atlas of 1 MB keeps pictures of no more than a quarter of it: four of 336 kB would fill it.
    g.keep_at_most(1 << 20);
    assert_eq!(kept_colour(&mut g, 7, (2, 2), red, 0), Some(r));
    for k in 0..4 {
        kept_colour(&mut g, 30 + k, (290, 290), green, 20);
    }
    assert_eq!(kept_colour(&mut g, 7, (2, 2), blue, 3), Some(r));
    // Four of 250 kB nearly fill it: the fifth empties it first, and what was kept is forgotten.
    for k in 0..5 {
        kept_colour(&mut g, 40 + k, (250, 250), green, 20);
    }
    assert_eq!(kept_colour(&mut g, 7, (2, 2), blue, 6), Some(b));
}

/// Pending atlas users must be submitted before an atlas generation is reused. Do not probe a pixel between
/// draws: that would flush the pending work and hide an ordering bug at rotation.
#[test]
fn regression_pending_atlas_paths_and_pictures_survive_rotation_and_fallback() {
    use fusuma_render::{Image, PathCmd};

    fn paint<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        r.clear(Color::rgb(7, 11, 13)).unwrap();
        r.save().unwrap();
        r.clip(Rect::new(1, 1, 62, 30)).unwrap();
        for k in 0..5 {
            // Four 250 kB images fill more than 7/8 of the 1 MiB atlas. The next path or image rotates it.
            let rgba = [20 + k as u8 * 35, 40, 190 - k as u8 * 20, 255].repeat(250 * 250);
            let image = Image::new(250, 250, &rgba).unwrap().keep(100 + k as u64);
            r.draw_image_in(&image, Rect::new(k * 12, 4, 10, 10))
                .unwrap();
            // Distinct slanted paths create independent coverage masks, interleaved with kept pictures.
            let x = k * 12;
            let triangle = [
                PathCmd::MoveTo(Point::new(x, 16)),
                PathCmd::LineTo(Point::new(x + 11, 17)),
                PathCmd::LineTo(Point::new(x + 4, 30)),
                PathCmd::Close,
            ];
            r.fill_path(&triangle, Color::rgb(200, 30 + k as u8 * 30, 50))
                .unwrap();
        }
        // Larger than a quarter of the atlas: exercise the non-kept image path after rotation.
        let rgba = [33, 180, 90, 255].repeat(520 * 520);
        let image = Image::new(520, 520, &rgba).unwrap().keep(999);
        r.draw_image_in(&image, Rect::new(48, 1, 8, 3)).unwrap();
        r.restore().unwrap();
    }

    let Some(mut g) = gpu(64, 32) else { return };
    g.keep_at_most(1 << 20);
    let mut c = cpu_twin(64, 32);
    paint(&mut g);
    paint(&mut c);
    let (mean, most, at) = apart(&g, &c, 64, 32);
    same(most, mean, at);
    #[cfg(feature = "gpu-profile")]
    assert!(
        g.trace().atlas_rotations > 0,
        "fixture must rotate the atlas"
    );
}

/// Path masks must arrive before interleaved glyphs and kept images consume the atlas.
#[test]
fn regression_batched_paths_before_glyphs_and_images_match_cpu() {
    use fusuma_render::{Image, PathCmd, TextStyle};

    fn paths<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        r.clear(Color::rgb(7, 11, 13)).unwrap();
        for k in 0..12 {
            let x = k * 7;
            let p = [
                PathCmd::MoveTo(Point::new(x, 2)),
                PathCmd::LineTo(Point::new(x + 6 + k, 21)),
                PathCmd::LineTo(Point::new(x + 1, 26)),
                PathCmd::Close,
            ];
            r.fill_path(&p, Color::rgb(70 + k as u8 * 8, 120, 200))
                .unwrap();
        }
    }
    fn rest<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        let rgba = [35, 185, 90, 255].repeat(10 * 10);
        let img = Image::new(10, 10, &rgba).unwrap().keep(849);
        r.draw_image(&img, Point::new(2, 30)).unwrap();
        r.draw_text(
            "atlas",
            Point::new(20, 29),
            &TextStyle::new(16, Color::WHITE),
        )
        .unwrap();
    }
    let Some(mut g) = gpu(128, 64) else { return };
    let mut c = cpu_twin(128, 64);
    #[cfg(feature = "gpu-profile")]
    let before = g.trace();
    paths(&mut g);
    paths(&mut c);
    #[cfg(feature = "gpu-profile")]
    {
        let t = g.trace();
        assert_eq!(t.path_misses - before.path_misses, 12);
        assert_eq!(
            t.atlas_uploads - before.atlas_uploads,
            0,
            "paths must remain pending until consumed"
        );
    }
    rest(&mut g);
    rest(&mut c);
    let (mean, most, at) = apart(&g, &c, 128, 64);
    same(most, mean, at);
    #[cfg(feature = "gpu-profile")]
    {
        let t = g.trace();
        assert!(t.atlas_uploads - before.atlas_uploads < 12);
        assert!(t.glyph_atlas_misses > before.glyph_atlas_misses);
    }
}

/// The deferred byte budget flushes before a consuming draw, without losing its queued paths.
#[cfg(feature = "gpu-profile")]
#[test]
fn regression_batched_path_upload_budget_flushes_before_draw() {
    use fusuma_render::PathCmd;
    fn paint<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        r.clear(Color::rgb(7, 11, 13)).unwrap();
        for k in 0..400 {
            let p = [
                PathCmd::MoveTo(Point::new(1, 1)),
                PathCmd::LineTo(Point::new(240, 2 + k % 160)),
                PathCmd::LineTo(Point::new(2 + k / 160, 240)),
                PathCmd::Close,
            ];
            r.fill_path(&p, Color::rgb(90, 130, 170)).unwrap();
        }
    }
    let Some(mut g) = gpu(256, 256) else { return };
    let mut c = cpu_twin(256, 256);
    let before = g.trace();
    paint(&mut g);
    let pending = g.trace();
    assert_eq!(pending.path_misses - before.path_misses, 400);
    assert_eq!(pending.draw_submits - before.draw_submits, 0);
    assert!(
        pending.atlas_uploads > before.atlas_uploads,
        "budget must flush before draw"
    );
    assert!(pending.atlas_bytes >= 256 * 1024 - 4096);
    paint(&mut c);
    let (mean, most, at) = apart(&g, &c, 256, 256);
    same(most, mean, at);
}

/// Shadows, elevations (cut out and not, corners of their own) and inner shadows, over the picture's edge, moved,
/// inside a rounded clip and a clip by a path.
fn shadows<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::effects::Shadow;
    use fusuma_render::{PathCmd, Point, Shape};
    r.clear(Color::rgb(236, 238, 242)).unwrap();
    let tint = |a| Color::rgba(20, 30, 90, a);
    r.draw_shadow(Rect::new(20, 20, 90, 60), 12, Shadow::drop(16, 6, 120))
        .unwrap();
    r.draw_shadow(
        Rect::new(-20, 150, 80, 120),
        0,
        Shadow {
            offset: (5, -4),
            blur: 9,
            spread: 4,
            color: tint(200),
        },
    )
    .unwrap();
    r.draw_shadow(Rect::new(140, 10, 30, 8), 4, Shadow::drop(30, 2, 255))
        .unwrap();
    for (k, (shape, cut)) in [
        (Shape::rounded(14), true),
        (Shape::Rounded([0, 20, 6, 30]), false),
        (Shape::Pill, true),
        (Shape::Circle, false),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::new(130 + 45 * (k as i32 % 2), 40 + 60 * (k as i32 / 2), 40, 44);
        // The key and the ambient in colours of their own: each is mixed in its own, the ambient first.
        let key = Shadow {
            color: Color::rgba(160, 20, 20, 90),
            ..Shadow::drop(10, 4, 0)
        };
        let ambient = Shadow {
            color: Color::rgba(20, 20, 160, 60),
            ..Shadow::drop(3, 1, 0)
        };
        r.draw_elevation(rect, shape, key, ambient, cut).unwrap();
    }
    r.draw_inner_shadow(
        Rect::new(240, 20, 70, 50),
        Shape::rounded(10),
        Shadow {
            offset: (3, 4),
            blur: 8,
            spread: 2,
            color: tint(180),
        },
    )
    .unwrap();
    r.save().unwrap();
    r.translate(200, 120).unwrap();
    r.clip_rounded(Rect::new(0, 0, 100, 90), 30).unwrap();
    r.draw_shadow(Rect::new(10, 10, 80, 60), 10, Shadow::drop(20, 8, 160))
        .unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    let wedge = [
        PathCmd::MoveTo(Point::new(20, 100)),
        PathCmd::LineTo(Point::new(120, 120)),
        PathCmd::LineTo(Point::new(40, 230)),
        PathCmd::Close,
    ];
    r.clip_path(&wedge).unwrap();
    r.draw_shadow(Rect::new(30, 120, 60, 60), 20, Shadow::drop(12, 0, 220))
        .unwrap();
    r.restore().unwrap();
}

#[test]
fn shadows_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    shadows(&mut g);
    shadows(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("shadows: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

#[test]
fn glyphs_kept_on_the_gpu_through_a_full_atlas_are_the_cpu_engines_pixels() {
    use fusuma_render::{Font, PathCmd, Point, TextStyle};
    let Some(mut g) = gpu(320, 240) else { return };
    g.keep_at_most(96 << 10);
    let mut c = cpu_twin(320, 240);
    let text = "Wag 0123456789 &%@ Qjy";
    let ring = [
        PathCmd::MoveTo(Point::new(160, 20)),
        PathCmd::CubicTo(
            Point::new(320, 20),
            Point::new(320, 220),
            Point::new(160, 220),
        ),
        PathCmd::CubicTo(Point::new(0, 220), Point::new(0, 20), Point::new(160, 20)),
        PathCmd::Close,
        PathCmd::MoveTo(Point::new(160, 50)),
        PathCmd::CubicTo(
            Point::new(40, 50),
            Point::new(40, 190),
            Point::new(160, 190),
        ),
        PathCmd::CubicTo(
            Point::new(280, 190),
            Point::new(280, 50),
            Point::new(160, 50),
        ),
        PathCmd::Close,
    ];
    // Large glyphs at many sizes: more than the (small) atlas holds, so it is emptied and filled again; each size twice,
    // the second time from the atlas, the first glyph of a line cut by the picture's left edge and the last by its
    // right.
    for size in (60..=300).step_by(6) {
        for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
            r.clear(Color::rgb(250, 250, 245)).unwrap();
            let style = TextStyle::new(size, Color::rgba(30, 20, 90, 230)).font(Font::Sans);
            r.draw_text(text, Point::new(-17, -(size as i32) / 5), &style)
                .unwrap();
            let style = TextStyle::new(size, Color::rgba(160, 20, 20, 200)).font(Font::Sans);
            r.draw_text(text, Point::new(-23, 240 - size as i32 / 2), &style)
                .unwrap();
            r.draw_text(text, Point::new(-17, 120 - size as i32 / 2), &style)
                .unwrap();
            // The same path every time: kept, in the atlas when drawn again, put there again after it is emptied.
            // Drawn before any text of the next frame, so that its own upload is the one that counts.
            r.fill_path(&ring, Color::rgba(0, 120, 60, 180)).unwrap();
        }
        let (mean, most, at) = apart(&g, &c, 320, 240);
        same(most, mean, at);
    }
}

/// Shapes that are not one box: squircles of several powers, corners of their own, pills and discs, filled and
/// stroked, opaque and translucent, in a colour and a gradient, moved, over the picture's edge and inside clips.
fn shapes<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Border, Gradient, Paint, PathCmd, Point, Shape};
    r.clear(Color::rgb(244, 240, 232)).unwrap();
    let kinds = [
        Shape::Squircle {
            radius: 18,
            power: 40,
        },
        Shape::Squircle {
            radius: 30,
            power: 25,
        },
        Shape::Squircle {
            radius: 60,
            power: 70,
        },
        Shape::Rounded([0, 22, 6, 40]),
        Shape::Pill,
        Shape::Circle,
    ];
    for (k, shape) in kinds.into_iter().enumerate() {
        let (col, row) = (k as i32 % 3, k as i32 / 3);
        let rect = Rect::new(-6 + 108 * col, 8 + 70 * row, 96, 58);
        let a = [255, 170, 90][k % 3];
        r.fill_shape(rect, shape, Paint::Solid(Color::rgba(30, 90, 200, a)))
            .unwrap();
        r.stroke_shape(
            rect,
            shape,
            Border::new(1 + k as u32 % 4, Color::rgba(200, 40, 20, 255 - a / 2)),
        )
        .unwrap();
    }
    let g = Gradient::vertical(Color::rgba(250, 200, 0, 220), Color::rgba(0, 120, 90, 160));
    r.fill_shape(
        Rect::new(10, 150, 90, 60),
        Shape::Squircle {
            radius: 24,
            power: 40,
        },
        Paint::Gradient(g),
    )
    .unwrap();
    r.save().unwrap();
    r.translate(120, 150).unwrap();
    r.clip_rounded(Rect::new(0, 0, 90, 70), 26).unwrap();
    r.fill_shape(
        Rect::new(-10, -5, 100, 70),
        Shape::Squircle {
            radius: 30,
            power: 40,
        },
        Paint::Solid(Color::rgba(90, 0, 120, 200)),
    )
    .unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    let wedge = [
        PathCmd::MoveTo(Point::new(220, 150)),
        PathCmd::LineTo(Point::new(320, 170)),
        PathCmd::LineTo(Point::new(240, 240)),
        PathCmd::Close,
    ];
    r.clip_path(&wedge).unwrap();
    r.stroke_shape(
        Rect::new(220, 150, 90, 80),
        Shape::Squircle {
            radius: 30,
            power: 50,
        },
        Border::new(9, Color::rgba(0, 0, 0, 180)),
    )
    .unwrap();
    r.restore().unwrap();
}

#[test]
fn shapes_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    shapes(&mut g);
    shapes(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("shapes: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Layers: faded ones nested, one at full alpha, one at the picture's edge and one of no area, a blend mode inside a
/// faded one and a faded one inside a blend mode, a blur and a filter inside one, and in them drawing of every kind
/// (quads, paths, text, a turned box the CPU engine draws), over a picture partly see-through, inside clips.
fn layers<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Affine, BlendMode, Filter, PathCmd, Point, TextStyle};
    r.clear(Color::rgba(0, 0, 0, 0)).unwrap();
    r.fill_rect(Rect::new(0, 0, 200, 240), 0, Color::rgb(240, 236, 228))
        .unwrap();
    r.fill_rect(
        Rect::new(60, 20, 180, 60),
        12,
        Color::rgba(20, 110, 200, 160),
    )
    .unwrap();
    let style = TextStyle::new(16, Color::rgb(10, 10, 10)).font(fusuma_render::Font::Sans);
    // Faded, two deep, with overlapping shapes.
    r.save().unwrap();
    assert!(r.push_layer(Rect::new(10, 10, 150, 100), 140).unwrap());
    r.fill_rect(Rect::new(20, 20, 80, 60), 8, Color::rgb(200, 30, 30))
        .unwrap();
    r.fill_rect(Rect::new(60, 40, 80, 60), 0, Color::rgb(30, 160, 60))
        .unwrap();
    r.push_layer(Rect::new(30, 30, 100, 60), 90).unwrap();
    r.fill_circle(Point::new(80, 60), 30, Color::rgba(250, 200, 0, 230))
        .unwrap();
    r.draw_text("fade", Point::new(40, 50), &style).unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    // Full alpha (nothing to fade) and no area.
    r.push_layer(Rect::new(0, 120, 100, 40), 255).unwrap();
    r.fill_rect(Rect::new(5, 125, 60, 20), 4, Color::rgba(0, 0, 0, 120))
        .unwrap();
    r.pop_layer().unwrap();
    r.push_layer(Rect::new(500, 500, 10, 10), 30).unwrap();
    r.pop_layer().unwrap();
    // At the edge, moved, clipped by a rounded box, with a path, a turned box and a filter inside.
    r.save().unwrap();
    r.translate(230, 110).unwrap();
    r.clip_rounded(Rect::new(0, 0, 120, 120), 20).unwrap();
    r.push_layer(Rect::new(-10, -10, 140, 140), 200).unwrap();
    r.fill_rect(Rect::new(0, 0, 120, 120), 0, Color::rgba(90, 40, 160, 200))
        .unwrap();
    let tri = [
        PathCmd::MoveTo(Point::new(10, 100)),
        PathCmd::LineTo(Point::new(60, 5)),
        PathCmd::LineTo(Point::new(110, 100)),
        PathCmd::Close,
    ];
    r.fill_path(&tri, Color::rgba(255, 255, 255, 180)).unwrap();
    r.save().unwrap();
    r.transform(Affine([0.9, 0.35, -0.35, 0.9, 40.0, 30.0]))
        .unwrap();
    r.fill_rect(Rect::new(0, 0, 50, 30), 6, Color::rgb(250, 120, 0))
        .unwrap();
    r.restore().unwrap();
    r.push_filter_layer(Rect::new(20, 60, 60, 40), Filter::Opacity(400))
        .unwrap();
    r.fill_rect(Rect::new(20, 60, 60, 40), 0, Color::rgb(0, 0, 0))
        .unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    // A blend mode inside a faded layer, and a faded layer inside a blend mode.
    r.push_layer(Rect::new(10, 170, 140, 60), 180).unwrap();
    r.fill_rect(Rect::new(10, 170, 140, 60), 0, Color::rgb(250, 220, 120))
        .unwrap();
    r.push_layer_blend(Rect::new(40, 180, 80, 40), 255, BlendMode::Multiply)
        .unwrap();
    r.fill_rect(Rect::new(40, 180, 80, 40), 10, Color::rgb(60, 140, 220))
        .unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    r.push_layer_blend(Rect::new(160, 170, 150, 60), 220, BlendMode::Screen)
        .unwrap();
    r.fill_rect(Rect::new(160, 170, 150, 60), 0, Color::rgb(30, 60, 90))
        .unwrap();
    r.push_layer(Rect::new(170, 180, 100, 40), 120).unwrap();
    r.fill_rect(Rect::new(170, 180, 100, 40), 6, Color::rgb(240, 40, 120))
        .unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    // A faded layer opened under a scale: its area in device pixels is twice the one given.
    r.save().unwrap();
    r.transform(Affine([2.0, 0.0, 0.0, 2.0, 100.0, 0.0]))
        .unwrap();
    r.push_layer(Rect::new(0, 0, 30, 20), 120).unwrap();
    r.fill_rect(Rect::new(0, 0, 30, 20), 0, Color::rgb(0, 0, 0))
        .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    // A blur inside a faded layer.
    r.push_layer(Rect::new(250, 0, 70, 100), 160).unwrap();
    r.push_blur_layer(Rect::new(260, 10, 50, 50), 3).unwrap();
    r.fill_rect(Rect::new(270, 20, 30, 30), 0, Color::rgb(0, 90, 40))
        .unwrap();
    r.pop_layer().unwrap();
    r.fill_rect(Rect::new(255, 70, 60, 20), 0, Color::rgb(200, 0, 0))
        .unwrap();
    r.pop_layer().unwrap();
}

#[test]
fn layers_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    layers(&mut g);
    layers(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("layers: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Layers that open with nothing to keep (no area), inside a faded one and alone, of every kind: when they have all
/// ended, the GPU's own picture (its texture, read back) is the CPU engine's, the faded one ended where it opened.
#[test]
fn layers_of_no_area_end_with_the_picture_on_the_gpu() {
    use fusuma_render::{BlendMode, Filter};
    let Some(mut g) = gpu(64, 48) else { return };
    let mut c = cpu_twin(64, 48);
    fn draw<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        r.clear(Color::rgb(250, 250, 250)).unwrap();
        r.push_layer(Rect::new(0, 0, 40, 40), 100).unwrap();
        r.fill_rect(Rect::new(4, 4, 30, 30), 0, Color::rgb(200, 0, 0))
            .unwrap();
        r.push_layer(Rect::new(90, 90, 4, 4), 50).unwrap();
        r.push_layer_blend(Rect::new(90, 90, 4, 4), 200, BlendMode::Multiply)
            .unwrap();
        r.pop_layer().unwrap();
        r.pop_layer().unwrap();
        r.fill_rect(Rect::new(10, 10, 30, 30), 0, Color::rgb(0, 0, 200))
            .unwrap();
        r.pop_layer().unwrap();
        r.push_filter_layer(Rect::new(90, 90, 4, 4), Filter::Opacity(500))
            .unwrap();
        r.pop_layer().unwrap();
        r.fill_rect(Rect::new(30, 20, 30, 20), 0, Color::rgba(0, 150, 0, 200))
            .unwrap();
    }
    draw(&mut g);
    draw(&mut c);
    let read = g.read();
    let mut off = 0u64;
    for y in 0..48 {
        for x in 0..64 {
            let p = c.pixel(x, y).unwrap();
            let v = read[(y * 64 + x) as usize];
            let want = (u32::from(p.a) << 24)
                | (u32::from(p.r) << 16)
                | (u32::from(p.g) << 8)
                | u32::from(p.b);
            if exact() {
                assert_eq!(v, want, "at ({x}, {y})");
            } else {
                off += (0..4)
                    .map(|i| u64::from(((v >> (8 * i)) & 255).abs_diff((want >> (8 * i)) & 255)))
                    .sum::<u64>();
            }
        }
    }
    assert!(off as f64 / (64.0 * 48.0 * 4.0) < MEAN_OFF_DEVICE, "{off}");
}

/// Layers in every blend mode, at full strength and faded, over grounds that give many pairs of backdrop and source:
/// a gradient across each channel, a strip of grey 128 (where overlay turns), and a hole made see-through by a compose
/// layer; the group see-through colours and a gradient over a box of its own, part of its area left untouched.
fn blend_layers<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{BlendMode, Compose, Gradient};
    r.clear(Color::rgb(255, 255, 255)).unwrap();
    let ground = Gradient::horizontal(Color::rgb(0, 255, 40), Color::rgb(255, 0, 220));
    r.fill_gradient(Rect::new(0, 0, 300, 160), 0, ground)
        .unwrap();
    r.fill_rect(Rect::new(0, 60, 300, 12), 0, Color::rgb(128, 128, 128))
        .unwrap();
    r.push_compose_layer(Rect::new(0, 100, 300, 30), Compose::DestOut)
        .unwrap();
    let hole = Gradient::horizontal(Color::rgba(0, 0, 0, 255), Color::rgba(0, 0, 0, 40));
    r.fill_gradient(Rect::new(0, 100, 300, 30), 0, hole)
        .unwrap();
    r.pop_layer().unwrap();
    let modes = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
    ];
    for (i, mode) in modes.into_iter().enumerate() {
        for (j, alpha) in [255u8, 150].into_iter().enumerate() {
            let x = 4 + 49 * i as i32;
            let rect = Rect::new(x + 22 * j as i32, 4, 22, 150);
            r.push_layer_blend(rect, alpha, mode).unwrap();
            r.fill_rect(
                Rect::new(rect.x, 4, 22, 140),
                0,
                Color::rgba(250, 60, 20, 200),
            )
            .unwrap();
            let g = Gradient::vertical(
                Color::rgba(20, 220, 240, 255),
                Color::rgba(240, 240, 20, 90),
            );
            r.fill_gradient(Rect::new(rect.x + 3, 10, 16, 140), 0, g)
                .unwrap();
            r.pop_layer().unwrap();
        }
    }
    // A blend layer opened while the CPU engine draws on a copy (inside a filter): the CPU engine mixes it.
    r.push_filter_layer(
        Rect::new(250, 20, 40, 40),
        fusuma_render::Filter::Opacity(600),
    )
    .unwrap();
    r.fill_rect(Rect::new(250, 20, 40, 40), 0, Color::rgb(30, 30, 160))
        .unwrap();
    r.push_layer_blend(Rect::new(255, 25, 30, 30), 200, BlendMode::Screen)
        .unwrap();
    r.fill_rect(Rect::new(255, 25, 30, 30), 4, Color::rgb(200, 100, 0))
        .unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
}

#[test]
fn blend_layers_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(300, 160) else { return };
    let mut c = cpu_twin(300, 160);
    blend_layers(&mut g);
    blend_layers(&mut c);
    let (mean, most, at) = apart(&g, &c, 300, 160);
    eprintln!("blend layers: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
    assert!(
        c.pixel(200, 120).unwrap().a < 255,
        "the hole is see-through"
    );
}

/// Groups drawn alone and put back: every Porter-Duff operator, masks (soft, with see-through shapes over each other,
/// moved, at the picture's edge, of no area, under a turn), every colour filter (extreme amounts too), nested in each
/// other and in faded layers, inside rounded clips, over a ground with a see-through hole.
fn alone_layers<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Affine, Compose, Filter, Gradient, Point};
    r.clear(Color::rgb(255, 255, 255)).unwrap();
    let ground = Gradient::horizontal(Color::rgb(0, 200, 90), Color::rgb(230, 20, 200));
    r.fill_gradient(Rect::new(0, 0, 320, 240), 0, ground)
        .unwrap();
    r.push_compose_layer(Rect::new(0, 0, 320, 20), Compose::DestOut)
        .unwrap();
    r.fill_gradient(
        Rect::new(0, 0, 320, 20),
        0,
        Gradient::horizontal(Color::rgb(0, 0, 0), Color::rgba(0, 0, 0, 30)),
    )
    .unwrap();
    r.pop_layer().unwrap();
    let ops = [
        Compose::Clear,
        Compose::Copy,
        Compose::Dest,
        Compose::SrcOver,
        Compose::DestOver,
        Compose::SrcIn,
        Compose::DestIn,
        Compose::SrcOut,
        Compose::DestOut,
        Compose::SrcAtop,
        Compose::DestAtop,
        Compose::Xor,
        Compose::Plus,
    ];
    for (i, op) in ops.into_iter().enumerate() {
        let x = 2 + 24 * i as i32;
        assert!(
            r.push_compose_layer(Rect::new(x, 4, 22, 40), op).unwrap(),
            "{op:?}"
        );
        r.fill_rect(
            Rect::new(x + 2, 4, 16, 30),
            5,
            Color::rgba(240, 120, 0, 190),
        )
        .unwrap();
        r.pop_layer().unwrap();
    }
    // Masks: a soft ramp over two see-through discs over each other, then moved and inside a rounded clip and a fade.
    let (mw, mh) = (60u32, 40u32);
    let ramp: Vec<u8> = (0..mw * mh)
        .map(|i| ((i % mw) * 255 / (mw - 1)) as u8 ^ ((i / mw) as u8 * 3))
        .collect();
    r.push_mask_layer(Rect::new(10, 50, mw, mh), &ramp).unwrap();
    r.fill_circle(Point::new(30, 70), 18, Color::rgba(0, 0, 200, 160))
        .unwrap();
    r.fill_circle(Point::new(48, 70), 18, Color::rgba(200, 0, 0, 160))
        .unwrap();
    r.pop_layer().unwrap();
    r.save().unwrap();
    r.translate(80, 40).unwrap();
    r.clip_rounded(Rect::new(0, 10, 60, 40), 14).unwrap();
    r.push_layer(Rect::new(0, 0, 80, 60), 170).unwrap();
    r.push_mask_layer(Rect::new(0, 10, mw, mh), &ramp).unwrap();
    r.fill_rect(Rect::new(0, 0, 70, 60), 0, Color::rgba(250, 250, 0, 220))
        .unwrap();
    r.draw_text(
        "mask",
        Point::new(4, 30),
        &fusuma_render::TextStyle::new(16, Color::rgb(0, 0, 0)).font(fusuma_render::Font::Sans),
    )
    .unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    r.push_mask_layer(Rect::new(290, 220, mw, mh), &ramp)
        .unwrap();
    r.fill_rect(Rect::new(280, 210, 60, 40), 0, Color::rgb(0, 0, 0))
        .unwrap();
    r.pop_layer().unwrap();
    r.push_mask_layer(Rect::new(400, 400, mw, mh), &ramp)
        .unwrap();
    r.fill_rect(Rect::new(0, 0, 320, 240), 0, Color::rgba(0, 0, 0, 1))
        .unwrap();
    r.pop_layer().unwrap();
    r.save().unwrap();
    r.transform(Affine([0.95, 0.3, -0.3, 0.95, 160.0, 40.0]))
        .unwrap();
    r.push_mask_layer(Rect::new(0, 0, mw, mh), &ramp).unwrap();
    r.fill_rect(Rect::new(0, 0, 60, 40), 0, Color::rgb(20, 20, 20))
        .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    // Every colour filter, over a group of see-through colours, a gradient and text.
    let filters = [
        Filter::Brightness(1700),
        Filter::Brightness(65535),
        Filter::Contrast(0),
        Filter::Contrast(2500),
        Filter::Grayscale(700),
        Filter::HueRotate(200),
        Filter::Invert(1000),
        Filter::Opacity(450),
        Filter::Saturate(65535),
        Filter::Saturate(300),
        Filter::Sepia(1000),
    ];
    for (i, f) in filters.into_iter().enumerate() {
        let (x, y) = (2 + 29 * i as i32, 110);
        r.push_filter_layer(Rect::new(x, y, 27, 60), f).unwrap();
        r.fill_rect(Rect::new(x, y, 27, 30), 0, Color::rgba(200, 90, 30, 170))
            .unwrap();
        let g = Gradient::vertical(Color::rgb(20, 120, 250), Color::rgba(250, 250, 250, 60));
        r.fill_gradient(Rect::new(x + 4, y + 20, 20, 40), 6, g)
            .unwrap();
        r.pop_layer().unwrap();
    }
    // Nested: a filter in a compose layer, a compose layer in a mask, inside a rounded clip; a filter of no area.
    r.save().unwrap();
    r.clip_rounded(Rect::new(10, 180, 200, 56), 20).unwrap();
    r.push_compose_layer(Rect::new(10, 180, 200, 56), Compose::Xor)
        .unwrap();
    r.push_filter_layer(Rect::new(20, 185, 120, 40), Filter::Grayscale(1000))
        .unwrap();
    r.fill_rect(
        Rect::new(20, 185, 120, 40),
        8,
        Color::rgba(220, 30, 60, 230),
    )
    .unwrap();
    r.pop_layer().unwrap();
    r.push_mask_layer(Rect::new(120, 190, mw, mh), &ramp)
        .unwrap();
    r.push_compose_layer(Rect::new(120, 190, 60, 40), Compose::SrcIn)
        .unwrap();
    r.fill_circle(Point::new(150, 210), 20, Color::rgb(0, 160, 255))
        .unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    r.push_filter_layer(Rect::new(-50, -50, 10, 10), Filter::Sepia(500))
        .unwrap();
    r.fill_rect(Rect::new(0, 0, 320, 240), 0, Color::rgba(0, 0, 0, 2))
        .unwrap();
    r.pop_layer().unwrap();
    r.push_compose_layer(Rect::new(-50, -50, 10, 10), Compose::Copy)
        .unwrap();
    r.pop_layer().unwrap();
}

#[test]
fn groups_drawn_alone_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    alone_layers(&mut g);
    alone_layers(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("alone layers: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Blurs and drop shadows as layers: small and wide blurs (more box passes than four), shadows moved every way, past
/// the picture's edge, nested in each other and in faded and compose layers, under a turn, inside a rounded clip, over
/// a ground with a see-through hole; and a blur of nothing.
fn blur_layers<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Affine, Compose, Filter, Gradient, Point};
    r.clear(Color::rgb(250, 248, 240)).unwrap();
    r.fill_gradient(
        Rect::new(0, 0, 320, 240),
        0,
        Gradient::vertical(Color::rgb(40, 90, 160), Color::rgb(240, 200, 120)),
    )
    .unwrap();
    r.push_compose_layer(Rect::new(0, 200, 320, 40), Compose::DestOut)
        .unwrap();
    r.fill_rect(Rect::new(0, 200, 320, 40), 0, Color::rgba(0, 0, 0, 160))
        .unwrap();
    r.pop_layer().unwrap();
    for (i, sigma) in [1u32, 3, 8, 40].into_iter().enumerate() {
        let x = 10 + 75 * i as i32;
        r.push_blur_layer(Rect::new(x, 10, 50, 50), sigma).unwrap();
        r.fill_rect(
            Rect::new(x + 10, 20, 30, 30),
            4,
            Color::rgba(200, 20, 40, 220),
        )
        .unwrap();
        r.fill_circle(Point::new(x + 35, 45), 10, Color::rgba(0, 160, 60, 160))
            .unwrap();
        r.pop_layer().unwrap();
    }
    // A layer over the whole picture, opaque, so that the GPU's spare textures hold something past each later box.
    r.push_compose_layer(Rect::new(0, 0, 320, 240), Compose::Copy)
        .unwrap();
    r.fill_rect(Rect::new(0, 0, 320, 240), 0, Color::rgb(120, 140, 170))
        .unwrap();
    r.pop_layer().unwrap();
    let shadows = [
        ((4, 6), 3u32, Color::rgba(0, 0, 0, 160)),
        ((-6, 2), 6, Color::rgba(200, 0, 80, 200)),
        ((0, -5), 0, Color::rgba(20, 20, 200, 255)),
        ((12, 12), 12, Color::rgba(0, 0, 0, 90)),
    ];
    for (i, (offset, sigma, color)) in shadows.into_iter().enumerate() {
        let x = 20 + 75 * i as i32;
        r.push_filter_layer(
            Rect::new(x, 80, 40, 40),
            Filter::DropShadow {
                offset,
                sigma,
                color,
            },
        )
        .unwrap();
        r.fill_rect(
            Rect::new(x, 80, 40, 40),
            10,
            Color::rgba(250, 250, 250, 230),
        )
        .unwrap();
        r.draw_text(
            "Aa",
            Point::new(x + 8, 88),
            &fusuma_render::TextStyle::new(18, Color::rgb(10, 10, 10))
                .font(fusuma_render::Font::Sans),
        )
        .unwrap();
        r.pop_layer().unwrap();
    }
    // Past the edge, nested in a faded layer, a blur in a shadow, inside a rounded clip.
    r.push_layer(Rect::new(250, 140, 70, 100), 170).unwrap();
    r.push_blur_layer(Rect::new(290, 150, 40, 40), 5).unwrap();
    r.fill_rect(Rect::new(295, 155, 40, 30), 0, Color::rgb(0, 0, 0))
        .unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    r.save().unwrap();
    r.clip_rounded(Rect::new(10, 140, 120, 80), 24).unwrap();
    r.push_filter_layer(
        Rect::new(20, 150, 80, 50),
        Filter::DropShadow {
            offset: (5, 5),
            sigma: 4,
            color: Color::rgba(0, 0, 0, 200),
        },
    )
    .unwrap();
    r.push_blur_layer(Rect::new(20, 150, 80, 50), 2).unwrap();
    r.fill_rect(Rect::new(30, 160, 60, 30), 6, Color::rgb(250, 200, 0))
        .unwrap();
    r.pop_layer().unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    // At the picture's left and top edges, the shadow moved right and down from them.
    r.push_filter_layer(
        Rect::new(-10, 60, 30, 30),
        Filter::DropShadow {
            offset: (6, 3),
            sigma: 1,
            color: Color::rgba(0, 0, 0, 255),
        },
    )
    .unwrap();
    r.fill_rect(Rect::new(-10, 60, 30, 30), 0, Color::rgb(255, 255, 255))
        .unwrap();
    r.pop_layer().unwrap();
    r.push_filter_layer(
        Rect::new(160, -10, 30, 30),
        Filter::DropShadow {
            offset: (3, 6),
            sigma: 1,
            color: Color::rgba(0, 0, 0, 255),
        },
    )
    .unwrap();
    r.fill_rect(Rect::new(160, -10, 30, 30), 0, Color::rgb(255, 255, 255))
        .unwrap();
    r.pop_layer().unwrap();
    // Under a turn.
    r.save().unwrap();
    r.transform(Affine([0.9, 0.4, -0.4, 0.9, 170.0, 130.0]))
        .unwrap();
    r.push_blur_layer(Rect::new(0, 0, 40, 30), 3).unwrap();
    r.fill_rect(Rect::new(0, 0, 40, 30), 0, Color::rgb(90, 0, 140))
        .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    // A blur of nothing, and one at zero.
    r.push_blur_layer(Rect::new(-90, -90, 10, 10), 6).unwrap();
    r.pop_layer().unwrap();
    assert!(!r.push_blur_layer(Rect::new(140, 140, 20, 20), 0).unwrap());
    r.fill_rect(Rect::new(140, 140, 20, 20), 0, Color::rgb(0, 200, 200))
        .unwrap();
    r.pop_layer().unwrap();
}

/// The planner's complete-ink input must produce exactly the full-surface GPU pixels,
/// including at the surface edge. This compares the same backend, not CPU/GPU tolerance.
#[test]
fn regression_planned_filter_bounds_match_full_gpu_pixels() {
    use fusuma_render::Filter;
    use sumie::effect_bounds::{Scope, plan};

    const W: u32 = 96;
    const H: u32 = 72;
    const FULL: Rect = Rect::new(0, 0, W, H);
    fn frame(g: &mut Gpu, layer: Rect, content: Rect, clip: Rect, filter: Filter) -> Vec<u32> {
        g.clear(Color::rgb(24, 43, 61)).unwrap();
        g.save().unwrap();
        g.clip(clip).unwrap();
        assert!(g.push_filter_layer(layer, filter).unwrap());
        g.fill_rect(content, 0, Color::rgba(220, 30, 70, 190))
            .unwrap();
        g.pop_layer().unwrap();
        g.restore().unwrap();
        g.read()
    }

    let Some(mut gpu) = gpu(W, H) else { return };
    gpu.clear(Color::rgb(24, 43, 61)).unwrap();
    let background = gpu.read();
    assert_eq!(background.len(), (W * H) as usize, "readback required");
    for (content, clip, offset) in [
        (Rect::new(18, 14, 30, 24), FULL, (5, -3)),
        (Rect::new(-5, 8, 32, 28), Rect::new(0, 0, 38, 42), (-5, 4)),
        (Rect::new(74, 54, 30, 26), FULL, (5, 4)),
        (Rect::new(18, 14, 30, 24), FULL, (5, -3)),
    ] {
        for filter in [
            Filter::Blur(3),
            Filter::DropShadow {
                offset,
                sigma: 3,
                color: Color::rgba(10, 15, 20, 180),
            },
        ] {
            let bounds = plan(content, filter, Scope::Isolated).expect("isolated filter plan");
            let full = frame(&mut gpu, FULL, content, clip, filter);
            let planned = frame(&mut gpu, bounds.input, content, clip, filter);
            assert_ne!(full, background, "nonempty {content:?} {filter:?}");
            assert_eq!(full, planned, "full/planned {content:?} {filter:?}");
        }
    }
}

/// Exact opaque control: the output clip cuts a shifted, zero-blur shadow at
/// nonzero origins. A padded, unclipped CPU render is cropped only after the
/// effect, and a separate integer rectangle oracle verifies the whole image.
/// Unlike antialiased or translucent effects, this fixture uses only whole
/// channel levels and therefore allows no GPU/CPU tolerance on any backend.
#[test]
fn regression_clipped_shifted_shadow_matches_padded_cpu_and_integer_oracle() {
    use clipped_shadow_reference::{Box2, CASES, Pixel, expected};
    use fusuma_render::Filter;

    const W: u16 = 64;
    const H: u16 = 48;
    const PAD: i32 = 24;
    const BG: Color = Color::rgb(17, 43, 69);
    const FG: Color = Color::rgb(224, 172, 91);
    const SHADOW: Color = Color::rgb(39, 101, 198);

    fn rect(b: Box2, pad: i32) -> Rect {
        Rect::new(b.x + pad, b.y + pad, b.w, b.h)
    }
    fn paint<R: Renderer>(r: &mut R, ink: Rect, offset: (i32, i32))
    where
        R::Error: core::fmt::Debug,
    {
        assert!(
            r.push_filter_layer(
                ink,
                Filter::DropShadow {
                    offset,
                    sigma: 0,
                    color: SHADOW,
                }
            )
            .unwrap()
        );
        r.fill_rect(ink, 0, FG).unwrap();
        r.pop_layer().unwrap();
    }

    let Some(mut gpu) = gpu(u32::from(W), u32::from(H)) else {
        return;
    };
    for case in CASES {
        // The reference draws on a larger surface without an input or output
        // clip; only its final pixels are cropped to the GPU clip below.
        let mut cpu = cpu_twin(W + 48, H + 48);
        cpu.clear(BG).unwrap();
        paint(&mut cpu, rect(case.ink, PAD), case.offset);

        gpu.clear(BG).unwrap();
        gpu.save().unwrap();
        gpu.clip(rect(case.clip, 0)).unwrap();
        paint(&mut gpu, rect(case.ink, 0), case.offset);
        gpu.restore().unwrap();
        let pixels = gpu.read();
        assert_eq!(
            pixels.len(),
            usize::from(W) * usize::from(H),
            "GPU readback required"
        );
        for y in 0..i32::from(H) {
            for x in 0..i32::from(W) {
                let expected = match expected(case, x, y) {
                    Pixel::Background => BG,
                    Pixel::Foreground => FG,
                    Pixel::Shadow => SHADOW,
                };
                let padded = if case.clip.contains(x, y) {
                    cpu.pixel(x + PAD, y + PAD).unwrap()
                } else {
                    BG
                };
                assert_eq!(padded, expected, "padded CPU: {case:?} at ({x},{y})");
                assert_eq!(
                    gpu.pixel(x, y),
                    Some(expected),
                    "GPU: {case:?} at ({x},{y})"
                );
            }
        }
    }
}

#[test]
fn blurs_and_drop_shadows_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    blur_layers(&mut g);
    blur_layers(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("blur layers: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Frosted glass: backdrop blurs of several radii (one pass and many), rounded and square, moved, at the picture's
/// edge, inside a clip by a path and a rounded clip, inside a faded layer, over a busy ground with a see-through hole;
/// and some of no area.
fn backdrops<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Compose, Gradient, PathCmd, Point};
    r.clear(Color::rgb(255, 255, 255)).unwrap();
    for i in 0..16 {
        let c = Color::rgb((i * 16) as u8, (255 - i * 13) as u8, ((i * 71) % 255) as u8);
        r.fill_rect(Rect::new(i * 20, 0, 10, 240), 0, c).unwrap();
    }
    r.fill_gradient(
        Rect::new(0, 100, 320, 40),
        0,
        Gradient::horizontal(Color::rgba(0, 0, 0, 200), Color::rgba(250, 250, 0, 120)),
    )
    .unwrap();
    r.push_compose_layer(Rect::new(0, 200, 320, 40), Compose::DestOut)
        .unwrap();
    r.fill_rect(Rect::new(0, 200, 320, 40), 0, Color::rgba(0, 0, 0, 180))
        .unwrap();
    r.pop_layer().unwrap();
    for (i, (blur, radius)) in [(1u32, 0u32), (3, 8), (8, 16), (20, 30)]
        .into_iter()
        .enumerate()
    {
        assert!(
            r.blur_backdrop(Rect::new(8 + 78 * i as i32, 10, 70, 80), radius, blur)
                .unwrap()
        );
    }
    r.save().unwrap();
    r.translate(-20, 150).unwrap();
    r.blur_backdrop(Rect::new(0, 0, 90, 80), 12, 5).unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    let wedge = [
        PathCmd::MoveTo(Point::new(100, 120)),
        PathCmd::LineTo(Point::new(220, 140)),
        PathCmd::LineTo(Point::new(140, 235)),
        PathCmd::Close,
    ];
    r.clip_path(&wedge).unwrap();
    r.clip_rounded(Rect::new(90, 110, 120, 120), 30).unwrap();
    r.blur_backdrop(Rect::new(100, 120, 120, 110), 20, 6)
        .unwrap();
    r.restore().unwrap();
    r.push_layer(Rect::new(220, 120, 100, 120), 160).unwrap();
    r.blur_backdrop(Rect::new(230, 130, 100, 100), 10, 9)
        .unwrap();
    r.fill_rect(
        Rect::new(240, 140, 40, 40),
        8,
        Color::rgba(255, 255, 255, 120),
    )
    .unwrap();
    r.pop_layer().unwrap();
    // Inside a mask layer under a turn, inside more clips by a path than the GPU's quads take, and under a turn.
    r.save().unwrap();
    r.transform(fusuma_render::Affine([1.0, 0.1, -0.1, 1.0, 150.0, 10.0]))
        .unwrap();
    r.push_mask_layer(Rect::new(0, 0, 4, 4), &[200; 16])
        .unwrap();
    r.restore().unwrap();
    r.blur_backdrop(Rect::new(150, 10, 60, 60), 6, 7).unwrap();
    r.pop_layer().unwrap();
    // A mask of the wrong size inside a faded layer, with drawing after it ends: a clip by its box, each thing masked
    // as drawn, and the faded layer still open after it.
    r.push_layer(Rect::new(140, 60, 80, 70), 120).unwrap();
    r.push_mask_layer(Rect::new(150, 70, 60, 50), &[180; 30])
        .unwrap();
    r.blur_backdrop(Rect::new(150, 70, 60, 50), 6, 7).unwrap();
    r.pop_layer().unwrap();
    r.fill_rect(Rect::new(140, 60, 80, 70), 0, Color::rgb(0, 0, 0))
        .unwrap();
    r.pop_layer().unwrap();
    // A mask layer of no area, which the CPU engine turns into a clip by the mask.
    r.push_mask_layer(Rect::new(400, 70, 6, 5), &[180; 30])
        .unwrap();
    r.pop_layer().unwrap();
    r.save().unwrap();
    for k in 0..6 {
        let d = [
            PathCmd::MoveTo(Point::new(250 - k, 10)),
            PathCmd::LineTo(Point::new(320, 20 + k)),
            PathCmd::LineTo(Point::new(260, 90)),
            PathCmd::Close,
        ];
        r.clip_path(&d).unwrap();
    }
    assert!(r.blur_backdrop(Rect::new(240, 0, 80, 100), 4, 3).unwrap());
    r.restore().unwrap();
    r.save().unwrap();
    r.transform(fusuma_render::Affine([0.9, 0.4, -0.4, 0.9, 60.0, 120.0]))
        .unwrap();
    assert!(r.blur_backdrop(Rect::new(0, 0, 60, 40), 8, 5).unwrap());
    r.restore().unwrap();
    assert!(r.blur_backdrop(Rect::new(-90, -90, 20, 20), 4, 4).unwrap());
    assert!(r.blur_backdrop(Rect::new(10, 10, 0, 20), 4, 4).unwrap());
    assert!(r.blur_backdrop(Rect::new(10, 10, 20, 20), 4, 0).unwrap());
    // Every layer ended: one more end is an error.
    assert!(r.pop_layer().is_err());
}

#[test]
fn backdrop_blurs_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    backdrops(&mut g);
    // Under a turn and inside more clips by a path than the quads take too: the GPU's, nothing read back.
    assert_eq!(g.read_backs(), 0);
    backdrops(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    assert_eq!(g.read_backs(), 1);
    eprintln!("backdrops: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Saturation of the picture behind a rounded panel, including transparent pixels and nested clips.
fn saturated_backdrops<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Affine, PathCmd};
    r.fill_rect(Rect::new(0, 0, 120, 100), 0, Color::rgb(120, 80, 40))
        .unwrap();
    r.fill_rect(
        Rect::new(120, 0, 100, 100),
        0,
        Color::rgba(90, 150, 210, 128),
    )
    .unwrap();
    assert!(
        r.saturate_backdrop(Rect::new(10, 10, 190, 80), 18, 1750)
            .unwrap()
    );
    r.save().unwrap();
    r.clip_path(&[
        PathCmd::MoveTo(Point::new(20, 100)),
        PathCmd::LineTo(Point::new(190, 115)),
        PathCmd::LineTo(Point::new(95, 220)),
        PathCmd::Close,
    ])
    .unwrap();
    r.fill_rect(Rect::new(0, 100, 220, 130), 0, Color::rgb(130, 120, 80))
        .unwrap();
    assert!(
        r.saturate_backdrop(Rect::new(0, 110, 200, 100), 14, 0)
            .unwrap()
    );
    r.restore().unwrap();
    r.save().unwrap();
    r.transform(Affine([0.9, 0.4, -0.4, 0.9, 220.0, 100.0]))
        .unwrap();
    assert!(
        r.saturate_backdrop(Rect::new(0, 0, 80, 60), 10, 3000)
            .unwrap()
    );
    r.restore().unwrap();
    r.push_layer(Rect::new(210, 150, 100, 80), 160).unwrap();
    r.fill_rect(Rect::new(210, 150, 100, 80), 0, Color::rgb(120, 60, 180))
        .unwrap();
    assert!(
        r.saturate_backdrop(Rect::new(220, 160, 80, 60), 10, 1600)
            .unwrap()
    );
    r.pop_layer().unwrap();
    r.save().unwrap();
    for k in 0..6 {
        let path = [
            PathCmd::MoveTo(Point::new(10 + k, 10)),
            PathCmd::LineTo(Point::new(110, 15 + k)),
            PathCmd::LineTo(Point::new(30, 95)),
            PathCmd::Close,
        ];
        r.clip_path(&path).unwrap();
    }
    assert!(
        r.saturate_backdrop(Rect::new(10, 10, 100, 85), 7, 1800)
            .unwrap()
    );
    r.restore().unwrap();
    assert!(
        r.saturate_backdrop(Rect::new(15, 15, 40, 35), 9, u16::MAX)
            .unwrap()
    );
    assert!(
        r.saturate_backdrop(Rect::new(0, 0, 100, 100), 0, 1000)
            .unwrap()
    );
    assert!(
        r.saturate_backdrop(Rect::new(0, 0, 0, 100), 0, 3000)
            .unwrap()
    );
}

#[test]
fn regression_backdrop_saturation_is_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    saturated_backdrops(&mut g);
    assert_eq!(g.read_backs(), 0);
    saturated_backdrops(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("saturated backdrops: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Pictures under the ids 1 and 2 (37 by 23 and 8 by 8, translucent pixels among them), drawn every way a picture is:
/// at their size, scaled nearest and bilinear, filling a box padded, repeated and mirrored, moved, under a rounded
/// clip and a clip by a path, in a faded layer, between a kept picture and a plain one. `own` is what the pictures
/// themselves hold: their pixels on the CPU engine, nothing on the GPU, which reads the textures lent under the ids.
fn outside<R: Renderer>(r: &mut R, own: bool)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Extend, Image, PathCmd, Sampling};
    let (a, b) = (made(37, 23, 5), made(8, 8, 6));
    let none = (vec![0u8; a.len()], vec![0u8; b.len()]);
    let (a, b) = if own { (&a, &b) } else { (&none.0, &none.1) };
    let one = Image::new(37, 23, a).unwrap().keep(1);
    let two = Image::new(8, 8, b).unwrap().keep(2);
    r.clear(Color::rgb(30, 90, 60)).unwrap();
    r.draw_image(&one, Point::new(3, 3)).unwrap();
    r.draw_image(&two, Point::new(-3, 200)).unwrap();
    r.draw_image_in(&one, Rect::new(50, 3, 90, 51)).unwrap();
    r.draw_image_in(&one.sampling(Sampling::Bilinear), Rect::new(150, 3, 70, 80))
        .unwrap();
    r.draw_image_in(&two.sampling(Sampling::Bilinear), Rect::new(230, 3, 80, 13))
        .unwrap();
    let kept = made(6, 6, 7);
    r.draw_image_in(
        &Image::new(6, 6, &kept).unwrap().keep(3),
        Rect::new(230, 20, 30, 30),
    )
    .unwrap();
    for (k, extend) in [Extend::Pad, Extend::Repeat, Extend::Reflect]
        .into_iter()
        .enumerate()
    {
        let x = 3 + 70 * k as i32;
        r.fill_image(
            Rect::new(x, 90, 64, 50),
            &two,
            Rect::new(x + 5, 97, 11, 9),
            extend,
        )
        .unwrap();
    }
    let plain = made(5, 5, 8);
    r.draw_image_in(
        &Image::new(5, 5, &plain).unwrap(),
        Rect::new(270, 20, 20, 20),
    )
    .unwrap();
    r.save().unwrap();
    r.translate(17, 9).unwrap();
    r.clip_rounded(Rect::new(0, 140, 90, 70), 25).unwrap();
    r.draw_image_in(
        &one.sampling(Sampling::Bilinear),
        Rect::new(-10, 135, 120, 80),
    )
    .unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    r.clip_path(&[
        PathCmd::MoveTo(Point::new(130, 150)),
        PathCmd::LineTo(Point::new(220, 140)),
        PathCmd::LineTo(Point::new(180, 235)),
        PathCmd::Close,
    ])
    .unwrap();
    r.fill_image(
        Rect::new(120, 140, 110, 100),
        &one,
        Rect::new(121, 141, 20, 30),
        Extend::Reflect,
    )
    .unwrap();
    r.restore().unwrap();
    r.push_layer(Rect::new(230, 140, 80, 90), 150).unwrap();
    r.draw_image_in(&two, Rect::new(235, 145, 70, 80)).unwrap();
    r.pop_layer().unwrap();
}

/// A texture of `w` by `h` on `g`'s device holding `rgba` (straight, row by row), in `format`.
fn lent(
    g: &Gpu,
    (w, h): (u32, u32),
    rgba: &[u8],
    format: sumie::gpu::wgpu::TextureFormat,
) -> sumie::gpu::wgpu::Texture {
    use sumie::gpu::wgpu;
    let t = g.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("lent"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let mut bytes = rgba.to_vec();
    if format == wgpu::TextureFormat::Bgra8Unorm {
        for p in bytes.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
    }
    g.queue().write_texture(
        t.as_image_copy(),
        &bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: None,
        },
        t.size(),
    );
    t
}

#[test]
fn textures_from_outside_are_the_cpu_engines_pixels() {
    use sumie::gpu::wgpu::TextureFormat;
    let Some(mut g) = gpu(320, 240) else { return };
    let one = lent(&g, (37, 23), &made(37, 23, 5), TextureFormat::Rgba8Unorm);
    let two = lent(&g, (8, 8), &made(8, 8, 6), TextureFormat::Bgra8Unorm);
    assert!(g.set_texture(1, &one));
    assert!(g.set_texture(2, &two));
    let mut c = cpu_twin(320, 240);
    outside(&mut g, false);
    outside(&mut c, true);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("textures from outside: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Clears `t` to `color` in a render pass of its own: a texture another pipeline fills.
fn fill(g: &Gpu, t: &sumie::gpu::wgpu::Texture, [r, gr, b]: [u8; 3]) {
    use sumie::gpu::wgpu;
    let view = t.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = g
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let c = |v: u8| f64::from(v) / 255.0;
    drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: c(r),
                    g: c(gr),
                    b: c(b),
                    a: 1.0,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    }));
    g.queue().submit([encoder.finish()]);
}

/// The texture is read where it is, each draw: what another pipeline drew into it last shows, the picture's own
/// pixels (none) do not, and a texture lent again or let go is so only for what is drawn after.
#[test]
fn a_texture_from_outside_shows_what_was_drawn_into_it_last() {
    use fusuma_render::Image;
    use sumie::gpu::wgpu::TextureFormat;
    let Some(mut g) = gpu(40, 10) else { return };
    let none = [0u8; 4 * 4];
    let image = Image::new(2, 2, &none).unwrap().keep(9);
    let t = lent(&g, (2, 2), &none, TextureFormat::Rgba8Unorm);
    assert!(g.set_texture(9, &t));
    fill(&g, &t, [200, 10, 30]);
    g.draw_image(&image, Point::new(0, 0)).unwrap();
    assert_eq!(g.pixel(0, 0), Some(Color::rgb(200, 10, 30)));
    fill(&g, &t, [5, 250, 60]);
    g.draw_image(&image, Point::new(3, 0)).unwrap();
    assert_eq!(g.pixel(3, 0), Some(Color::rgb(5, 250, 60)));
    assert_eq!(g.pixel(0, 0), Some(Color::rgb(200, 10, 30)));
    // Lent again under the same id while a draw of the first waits: that draw still reads the first.
    let u = lent(
        &g,
        (2, 2),
        &[9, 8, 7, 255].repeat(4),
        TextureFormat::Rgba8Unorm,
    );
    g.draw_image(&image, Point::new(6, 0)).unwrap();
    assert!(g.set_texture(9, &u));
    g.draw_image(&image, Point::new(9, 0)).unwrap();
    assert_eq!(g.pixel(6, 0), Some(Color::rgb(5, 250, 60)));
    assert_eq!(g.pixel(9, 0), Some(Color::rgb(9, 8, 7)));
    // Let go while a draw waits: that draw still reads it; after, the picture's own pixels show.
    g.draw_image(&image, Point::new(12, 0)).unwrap();
    assert!(g.remove_texture(9));
    assert!(!g.remove_texture(9));
    let red = [255, 0, 0, 255].repeat(4);
    g.draw_image(&Image::new(2, 2, &red).unwrap().keep(10), Point::new(15, 0))
        .unwrap();
    assert_eq!(g.pixel(12, 0), Some(Color::rgb(9, 8, 7)));
    assert_eq!(g.pixel(15, 0), Some(Color::rgb(255, 0, 0)));
    // A picture of another size than the texture is its own pixels.
    assert!(g.set_texture(10, &u));
    let red3 = [255, 0, 0, 255].repeat(6);
    g.draw_image(
        &Image::new(3, 2, &red3).unwrap().keep(10),
        Point::new(18, 0),
    )
    .unwrap();
    assert_eq!(g.pixel(18, 0), Some(Color::rgb(255, 0, 0)));
    g.draw_image(&Image::new(2, 2, &red).unwrap().keep(10), Point::new(22, 0))
        .unwrap();
    assert_eq!(g.pixel(22, 0), Some(Color::rgb(9, 8, 7)));
}

#[test]
fn only_a_plain_texture_of_8_bit_colours_is_lent() {
    use sumie::gpu::wgpu;
    let Some(mut g) = gpu(8, 8) else { return };
    let make = |format, usage, layers, samples| {
        g.device().create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 4,
                height: 4,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let bind = wgpu::TextureUsages::TEXTURE_BINDING;
    let draw = wgpu::TextureUsages::RENDER_ATTACHMENT;
    let ok = make(wgpu::TextureFormat::Rgba8Unorm, bind, 1, 1);
    let srgb = make(wgpu::TextureFormat::Rgba8UnormSrgb, bind, 1, 1);
    let wide = make(wgpu::TextureFormat::Rgba16Float, bind, 1, 1);
    let unbound = make(
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureUsages::COPY_DST,
        1,
        1,
    );
    let layers = make(wgpu::TextureFormat::Rgba8Unorm, bind, 2, 1);
    let samples = make(wgpu::TextureFormat::Rgba8Unorm, bind | draw, 1, 4);
    let flat = g.device().create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 4,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D1,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: bind,
        view_formats: &[],
    });
    for t in [&srgb, &wide, &unbound, &layers, &samples, &flat] {
        assert!(!g.set_texture(1, t), "{:?}", t.format());
    }
    assert!(!g.remove_texture(1));
    assert!(g.set_texture(1, &ok));
}

/// A picture read from a texture sends its columns and rows, not its pixels: a 40 px one drawn smaller sends less than a
/// kilobyte, where the same picture without the texture sends its 6400 bytes of pixels too.
#[test]
fn a_texture_from_outside_is_not_sent() {
    use fusuma_render::Image;
    use sumie::gpu::wgpu::TextureFormat;
    let Some(mut g) = gpu(64, 64) else { return };
    let rgba = made(40, 40, 3);
    let t = lent(&g, (40, 40), &rgba, TextureFormat::Rgba8Unorm);
    assert!(g.set_texture(4, &t));
    let image = Image::new(40, 40, &rgba).unwrap();
    let at = g.sent();
    g.draw_image_in(&image.keep(4), Rect::new(0, 0, 32, 32))
        .unwrap();
    let lent_cost = g.sent() - at;
    let at = g.sent();
    g.draw_image_in(&image, Rect::new(32, 0, 32, 32)).unwrap();
    let plain_cost = g.sent() - at;
    eprintln!("sent: {lent_cost} bytes from a texture, {plain_cost} for the picture");
    assert!(lent_cost < 1024, "{lent_cost}");
    assert!(plain_cost >= 40 * 40 * 4, "{plain_cost}");
    let mut c = cpu_twin(64, 64);
    c.draw_image_in(&image, Rect::new(0, 0, 32, 32)).unwrap();
    c.draw_image_in(&image, Rect::new(32, 0, 32, 32)).unwrap();
    let (mean, most, at) = apart(&g, &c, 64, 64);
    same(most, mean, at);
}

/// Every kind of layer, under clips that miss it, cut it, hold it or are empty, plain and turned, each ended by one
/// `pop_layer` whether it said true or false, many more times than layers nest: the stack ends where it began, on the
/// GPU and on the CPU engine with room for layers, with none, with too little, and on RGB565. (A review read
/// `Ok(false)` as "nothing to end" and saw the stack fill; following the doc, it does not.)
#[test]
fn every_layer_ends_with_one_pop_on_every_target() {
    use fusuma_render::{Affine, BlendMode, Compose, Filter};
    fn run<R: Renderer>(r: &mut R, name: &str)
    where
        R::Error: core::fmt::Debug,
    {
        let mask = vec![128u8; 30 * 30];
        for round in 0..20 {
            // Inside a faded group: a layer that ended the wrong one would end it early.
            r.push_layer(Rect::new(0, 0, 100, 100), 200).unwrap();
            for clip in [
                Rect::new(200, 200, 10, 10),
                Rect::new(0, 0, 7, 7),
                Rect::new(0, 0, 100, 100),
                Rect::new(0, 0, 0, 0),
            ] {
                for turned in [false, true] {
                    for kind in 0..9 {
                        r.save().unwrap();
                        r.clip(clip).unwrap();
                        if turned {
                            r.transform(Affine([0.9, 0.35, -0.35, 0.9, 10.0, 5.0]))
                                .unwrap();
                        }
                        let at = Rect::new(20, 20, 30, 30);
                        let pushed = match kind {
                            0 => r.push_layer(at, 128),
                            1 => r.push_layer(at, 255),
                            2 => r.push_layer_blend(at, 200, BlendMode::Multiply),
                            3 => r.push_blur_layer(at, 3),
                            4 => r.push_blur_layer(at, 0),
                            5 => r.push_filter_layer(at, Filter::Grayscale(1000)),
                            6 => r.push_compose_layer(at, Compose::DestOut),
                            7 => r.push_mask_layer(at, &mask),
                            _ => r.push_filter_layer(
                                at,
                                Filter::DropShadow {
                                    offset: (2, 2),
                                    sigma: 2,
                                    color: Color::rgb(0, 0, 0),
                                },
                            ),
                        };
                        if let Err(e) = pushed {
                            panic!(
                                "{name}: round {round} clip {clip:?} turned {turned} kind {kind}: {e:?}"
                            );
                        }
                        r.fill_rect(Rect::new(25, 25, 10, 10), 0, Color::rgba(200, 0, 0, 160))
                            .unwrap();
                        r.pop_layer()
                            .unwrap_or_else(|e| panic!("{name}: pop kind {kind}: {e:?}"));
                        r.restore().unwrap_or_else(|e| {
                            panic!(
                                "{name}: restore kind {kind} clip {clip:?} turned {turned}: {e:?}"
                            )
                        });
                    }
                }
            }
            r.fill_rect(Rect::new(0, 0, 100, 100), 0, Color::rgba(0, 0, 200, 20))
                .unwrap();
            r.pop_layer().unwrap();
        }
        assert!(r.restore().is_err(), "{name}: a save left over");
    }
    let mut c = cpu_twin(100, 100);
    run(&mut c, "cpu");
    let mut c = sumie::Embedded::new(sumie::Frame32::new(100, 100, vec![0u32; 10_000]).unwrap());
    run(&mut c, "cpu no store");
    let mut c = sumie::Embedded::with_layers(
        sumie::Frame::new(100, 100, vec![0u16; 10_000]).unwrap(),
        vec![0u16; 10_000],
    );
    run(&mut c, "565");
    let mut c = sumie::Embedded::with_layers(
        sumie::Frame32::new(100, 100, vec![0u32; 10_000]).unwrap(),
        vec![0u32; 100],
    );
    run(&mut c, "cpu small store");
    let Some(mut g) = gpu(100, 100) else { return };
    run(&mut g, "gpu");
    // Room for the outer group and one inside it (the twin's one screen leaves the inner none: drawn as it is).
    let mut c = sumie::Embedded::with_layers(
        sumie::Frame32::new(100, 100, vec![0u32; 10_000]).unwrap(),
        vec![0u32; 20_000],
    );
    c.set_run_time_text(true);
    run(&mut c, "cpu");
    let (mean, most, at) = apart(&g, &c, 100, 100);
    same(most, mean, at);
}

/// Every layer whose group reaches past it (a blur, a drop shadow) and the ones that do not (a colour filter, a cut, a
/// mask, a fade), over a striped picture, inside a rounded clip or not; `cut` is the clip the whole is drawn in (a
/// strip a damaged repaint draws). Not a backdrop blur: it reads the picture, which past a repaint's clip is not drawn
/// yet, so a repaint must take its whole box.
fn reaching<R: Renderer>(r: &mut R, cut: Rect, rounded: bool)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Compose, Filter};
    r.save().unwrap();
    r.clip(cut).unwrap();
    for k in 0..14 {
        let c = if k % 2 == 0 {
            Color::rgb(230, 200, 40)
        } else {
            Color::rgb(30, 60, 160)
        };
        r.fill_rect(Rect::new(k * 9, 0, 9, 120), 0, c).unwrap();
    }
    if rounded {
        r.clip_rounded(Rect::new(4, 6, 112, 108), 14).unwrap();
    }
    let blob = |r: &mut R, x: i32, y: i32| {
        r.fill_rect(Rect::new(x, y, 14, 10), 3, Color::rgba(200, 20, 90, 220))
            .unwrap();
        r.fill_rect(
            Rect::new(x + 6, y + 5, 10, 12),
            0,
            Color::rgba(20, 180, 90, 160),
        )
        .unwrap();
    };
    let layers: [(Rect, Option<Filter>); 3] = [
        (Rect::new(8, 8, 30, 28), Some(Filter::Blur(4))),
        (
            Rect::new(50, 10, 30, 28),
            Some(Filter::DropShadow {
                offset: (3, 4),
                sigma: 3,
                color: Color::rgba(0, 0, 0, 180),
            }),
        ),
        (Rect::new(84, 8, 28, 28), Some(Filter::Sepia(800))),
    ];
    for (at, f) in layers {
        r.push_filter_layer(at, f.unwrap()).unwrap();
        blob(r, at.x + 4, at.y + 4);
        r.pop_layer().unwrap();
    }
    r.push_compose_layer(Rect::new(8, 82, 30, 30), Compose::Xor)
        .unwrap();
    blob(r, 12, 86);
    r.pop_layer().unwrap();
    let mask: Vec<u8> = (0..30 * 30).map(|i| (i % 30 * 8) as u8).collect();
    r.push_mask_layer(Rect::new(46, 82, 30, 30), &mask).unwrap();
    blob(r, 50, 86);
    r.pop_layer().unwrap();
    r.push_layer(Rect::new(84, 82, 30, 30), 150).unwrap();
    blob(r, 88, 86);
    r.pop_layer().unwrap();
    r.restore().unwrap();
}

/// A picture drawn whole and drawn again in strips of 7 (rows, then columns), each strip clipped, is the same picture:
/// what a repaint of damaged parts draws is what a whole frame draws. On the CPU engine and the GPU's.
#[test]
fn effects_drawn_in_strips_are_the_picture_drawn_whole() {
    fn check<R: Renderer + Probe>(make: &dyn Fn() -> R, name: &str)
    where
        R::Error: core::fmt::Debug,
    {
        for rounded in [false, true] {
            let mut whole = make();
            reaching(&mut whole, Rect::new(0, 0, 120, 120), rounded);
            for across in [false, true] {
                let mut parts = make();
                for k in 0..(120 / 7 + 1) {
                    let cut = if across {
                        Rect::new(k * 7, 0, 7, 120)
                    } else {
                        Rect::new(0, k * 7, 120, 7)
                    };
                    reaching(&mut parts, cut, rounded);
                }
                let (mean, most, at) = apart(&whole, &parts, 120, 120);
                assert!(
                    most == 0,
                    "{name} rounded {rounded} across {across}: most {most} mean {mean} at {at:?}"
                );
            }
        }
    }
    check(
        &|| {
            let mut c = sumie::Embedded::with_layers(
                sumie::Frame32::new(120, 120, vec![0u32; 14_400]).unwrap(),
                vec![0u32; 14_400],
            );
            c.set_run_time_text(true);
            c
        },
        "cpu",
    );
    if gpu(120, 120).is_some() {
        check(&|| gpu(120, 120).unwrap(), "gpu");
    }
}

/// Squircles, corners of their own, pills and circles filled and stroked in gradients of every direction, with stops
/// and see-through ends: moved, at and past the picture's edges, in a rounded clip, a clip by a path and a faded layer,
/// and four large radial ones in a row, whose steps and edges fill the room the masks are staged in.
fn gradient_shapes<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Border, Gradient, Paint, PathCmd, Point, Shape};
    r.clear(Color::rgba(0, 0, 0, 0)).unwrap();
    r.fill_rect(Rect::new(0, 0, 160, 240), 0, Color::rgb(236, 232, 224))
        .unwrap();
    let (a, b) = (Color::rgba(250, 200, 0, 230), Color::rgba(0, 90, 200, 150));
    let gradients = [
        Gradient::vertical(a, b).stop(400, Color::rgb(200, 20, 60)),
        Gradient::horizontal(b, a),
        Gradient::radial(a, b),
        Gradient::angle(a, b, 30).stop(500, Color::rgba(20, 200, 90, 90)),
        Gradient::angle(b, a, 200),
        Gradient::sweep(a, b, 90),
    ];
    let shapes = [
        Shape::Squircle {
            radius: 24,
            power: 40,
        },
        Shape::Rounded([0, 22, 6, 40]),
        Shape::Pill,
        Shape::Circle,
        Shape::Squircle {
            radius: 40,
            power: 70,
        },
        Shape::Rect,
    ];
    for (k, (g, shape)) in gradients.into_iter().zip(shapes).enumerate() {
        let (col, row) = (k as i32 % 3, k as i32 / 3);
        let rect = Rect::new(-8 + 112 * col, -6 + 74 * row, 100, 64);
        r.fill_shape(rect, shape, Paint::Gradient(g)).unwrap();
        r.stroke_shape(
            rect.inset(6),
            shape,
            Border::painted(3 + k as u32 % 5, Paint::Gradient(g.straight())),
        )
        .unwrap();
    }
    // Squarish corners stroked in a gradient across: their edges reach a pixel past the box, left and above.
    r.stroke_shape(
        Rect::new(250, 150, 60, 80),
        Shape::Squircle {
            radius: 20,
            power: 70,
        },
        Border::painted(5, Paint::Gradient(Gradient::horizontal(a, b))),
    )
    .unwrap();
    let g = Gradient::sweep(a, b, 300).stop(250, Color::rgb(0, 0, 0));
    r.save().unwrap();
    r.translate(30, 150).unwrap();
    r.clip_rounded(Rect::new(0, 0, 90, 70), 26).unwrap();
    r.fill_shape(
        Rect::new(-10, -5, 100, 80),
        Shape::Squircle {
            radius: 30,
            power: 40,
        },
        Paint::Gradient(g),
    )
    .unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    let wedge = [
        PathCmd::MoveTo(Point::new(130, 150)),
        PathCmd::LineTo(Point::new(330, 170)),
        PathCmd::LineTo(Point::new(150, 240)),
        PathCmd::Close,
    ];
    r.clip_path(&wedge).unwrap();
    r.push_layer(Rect::new(120, 140, 200, 100), 170).unwrap();
    r.stroke_shape(
        Rect::new(130, 150, 120, 80),
        Shape::Squircle {
            radius: 30,
            power: 50,
        },
        Border::painted(11, Paint::Gradient(Gradient::radial(b, a))),
    )
    .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    // Five clips by a path, one more than the GPU takes: the CPU engine draws inside them, exactly as it does.
    r.save().unwrap();
    for k in 0..5 {
        let tri = [
            PathCmd::MoveTo(Point::new(150 + k, 2)),
            PathCmd::LineTo(Point::new(318, 10 + k)),
            PathCmd::LineTo(Point::new(200 - k, 140)),
            PathCmd::Close,
        ];
        r.clip_path(&tri).unwrap();
    }
    r.fill_shape(
        Rect::new(160, 10, 140, 120),
        Shape::Squircle {
            radius: 40,
            power: 40,
        },
        Paint::Gradient(g),
    )
    .unwrap();
    r.restore().unwrap();
    // Longer than 2^14 at an angle, where the CPU engine's sums leave 64 bits and it draws rings: the same rings.
    let long = Gradient::angle(a, b, 10).stop(500, Color::rgb(40, 40, 40));
    r.fill_shape(
        Rect::new(-30_000, 120, 60_000, 26),
        Shape::Squircle {
            radius: 12,
            power: 40,
        },
        Paint::Gradient(long),
    )
    .unwrap();
    r.fill_gradient(Rect::new(-30_000, 200, 60_000, 20), 0, long)
        .unwrap();
    for k in 0..4 {
        let g = Gradient::radial(
            Color::rgba(255, 0, 0, 40 + k * 20),
            Color::rgba(0, 0, 255, 60),
        );
        r.fill_shape(
            Rect::new(-2, -3, 324, 246),
            Shape::Squircle {
                radius: 90,
                power: 40,
            },
            Paint::Gradient(g),
        )
        .unwrap();
    }
}

#[test]
fn gradient_shapes_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    gradient_shapes(&mut g);
    gradient_shapes(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("gradient shapes: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// A squircle filled and stroked in a gradient goes up as its edges and the gradient's colours, not as pixels the CPU
/// engine drew.
#[test]
fn a_gradient_squircle_is_drawn_on_the_gpu() {
    use fusuma_render::{Border, Gradient, Paint, Shape};
    let Some(mut g) = gpu(200, 120) else { return };
    let shape = Shape::Squircle {
        radius: 30,
        power: 40,
    };
    let paint = Paint::Gradient(Gradient::vertical(
        Color::rgb(250, 200, 0),
        Color::rgb(0, 90, 200),
    ));
    let at = g.sent();
    g.fill_shape(Rect::new(10, 10, 160, 100), shape, paint)
        .unwrap();
    g.stroke_shape(
        Rect::new(10, 10, 160, 100),
        shape,
        Border::painted(6, paint),
    )
    .unwrap();
    g.flush();
    let sent = g.sent() - at;
    // Drawn by the CPU engine it was 184 512 bytes: every pixel of the box, twice.
    assert!(sent < 2 * 160 * 100, "{sent}");
    // Clipped to inside the ring's hole, it covers nothing there: nothing goes up, not even the gradient's colours.
    for gradient in [
        Gradient::vertical(Color::rgb(250, 200, 0), Color::rgb(0, 90, 200)),
        Gradient::radial(Color::rgb(250, 200, 0), Color::rgb(0, 90, 200)),
    ] {
        g.save().unwrap();
        g.clip(Rect::new(50, 40, 60, 40)).unwrap();
        let at = g.sent();
        g.stroke_shape(
            Rect::new(10, 10, 160, 100),
            shape,
            Border::painted(6, Paint::Gradient(gradient)),
        )
        .unwrap();
        g.flush();
        g.restore().unwrap();
        assert_eq!(g.sent(), at);
    }
}

/// Gradient shapes that fill the room a frame stages its masks in, with a kept picture (in the atlas after that room)
/// drawn before and after each: two large radial fills that fit it each but not together (what waits is drawn
/// between them), and a wide ring whose steps and edges together do not fit it (the CPU engine draws it). Staged past
/// the room, they would spill over the kept picture.
#[test]
fn gradient_shapes_past_the_room_spill_nothing() {
    use fusuma_render::{Border, Gradient, Image, Paint, Point, Shape};
    let (w, h) = (1200, 1000);
    let Some(mut g) = gpu(w, h) else { return };
    let mut c = cpu_twin(w as u16, h as u16);
    let kept = made(16, 16, 8);
    let kept = Image::new(16, 16, &kept).unwrap();
    let shape = Shape::Squircle {
        radius: 500,
        power: 20,
    };
    let radial = |k: u8| {
        Paint::Gradient(Gradient::radial(
            Color::rgba(250, 0, 0, 90 + k),
            Color::rgba(0, 0, 250, 120),
        ))
    };
    let full = Rect::new(0, 0, w, h);
    for k in 0..3u8 {
        g.draw_image(&kept.keep(5), Point::new(2, 2)).unwrap();
        c.draw_image(&kept, Point::new(2, 2)).unwrap();
        if k < 2 {
            g.fill_shape(full, shape, radial(k * 60)).unwrap();
            c.fill_shape(full, shape, radial(k * 60)).unwrap();
        } else {
            g.stroke_shape(full, shape, Border::painted(300, radial(30)))
                .unwrap();
            c.stroke_shape(full, shape, Border::painted(300, radial(30)))
                .unwrap();
        }
    }
    g.draw_image(&kept.keep(5), Point::new(2, 2)).unwrap();
    c.draw_image(&kept, Point::new(2, 2)).unwrap();
    let (mean, most, at) = apart(&g, &c, w as i32, h as i32);
    same(most, mean, at);
}

/// Google's COLRv1 test glyphs (`tests/fonts/README.md`): every paint on a glyph of its own, from U+F0100.
static COLR: &[u8] = include_bytes!("fonts/colr_1.ttf");

/// The characters of the test font, in order.
fn colr_chars() -> Vec<char> {
    use skrifa::MetadataProvider;
    let face = skrifa::FontRef::new(COLR).unwrap();
    face.charmap()
        .mappings()
        .filter_map(|(c, _)| char::from_u32(c))
        .collect()
}

/// Every colour glyph of the test font in rows, in opaque and translucent text, among grey glyphs, moved by a part of
/// a pixel, cut by the picture's edges, in a rounded clip, a clip by a path and a faded layer, drawn twice (kept).
fn colour_text<R: Renderer>(r: &mut R, frame: u32)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{PathCmd, Point, TextStyle};
    let chars = colr_chars();
    r.clear(Color::rgb(240, 236, 228)).unwrap();
    for (k, line) in chars.chunks(12).enumerate() {
        let mut s: String = line.iter().collect();
        s.insert_str(s.len() / 2, "Ag");
        let color = if k % 2 == 0 {
            Color::rgb(30, 90, 200)
        } else {
            Color::rgba(200, 40, 30, 110)
        };
        let y = -6 + k as i32 * 22 + (frame as i32 % 2);
        match k % 4 {
            1 => {
                r.save().unwrap();
                r.clip_rounded(Rect::new(20, y + 2, 300, 18), 9).unwrap();
                r.draw_text(&s, Point::new(-5 + k as i32, y), &TextStyle::new(20, color))
                    .unwrap();
                r.restore().unwrap();
            }
            2 => {
                r.save().unwrap();
                let wedge = [
                    PathCmd::MoveTo(Point::new(0, y)),
                    PathCmd::LineTo(Point::new(320, y + 4)),
                    PathCmd::LineTo(Point::new(40, y + 24)),
                    PathCmd::Close,
                ];
                r.clip_path(&wedge).unwrap();
                r.draw_text(&s, Point::new(3, y), &TextStyle::new(20, color))
                    .unwrap();
                r.restore().unwrap();
            }
            3 => {
                r.push_layer(Rect::new(0, y, 320, 24), 160).unwrap();
                r.draw_text(&s, Point::new(1, y), &TextStyle::new(20, color))
                    .unwrap();
                r.pop_layer().unwrap();
            }
            _ => r
                .draw_text(
                    &s,
                    Point::new(-8 + k as i32 * 3, y),
                    &TextStyle::new(20, color),
                )
                .unwrap(),
        }
    }
}

#[test]
fn colour_glyphs_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    assert!(g.add_fallback_font(COLR));
    assert!(c.add_fallback_font(COLR));
    for frame in 0..2 {
        colour_text(&mut g, frame);
        colour_text(&mut c, frame);
        let (mean, most, at) = apart(&g, &c, 320, 240);
        eprintln!("colour glyphs, frame {frame}: mean {mean:.4}/255, largest {most} at {at:?}");
        same(most, mean, at);
    }
}

/// Colour glyphs drawn again go up as nothing: kept in the atlas, a word a pixel, not drawn by the CPU engine again.
#[test]
fn colour_glyphs_drawn_again_send_nothing_more() {
    use fusuma_render::{Point, TextStyle};
    let Some(mut g) = gpu(320, 80) else { return };
    assert!(g.add_fallback_font(COLR));
    let s: String = colr_chars()[..8].iter().collect();
    let style = TextStyle::new(32, Color::rgb(30, 90, 200));
    g.draw_text(&s, Point::new(4, 10), &style).unwrap();
    g.flush();
    let at = g.sent();
    g.draw_text(&s, Point::new(4, 10), &style).unwrap();
    g.flush();
    let sent = g.sent() - at;
    // A quad each (128 bytes). Drawn by the CPU engine they were every pixel of the glyphs' boxes again, 4 bytes each.
    assert!(sent <= 8 * 128, "{sent}");
    // Others past the clip's columns, or above its rows, are not kept: nothing goes up but the first's part inside.
    let others: String = colr_chars()[8..16].iter().collect();
    let at = g.sent();
    g.save().unwrap();
    g.clip(Rect::new(0, 0, 14, 80)).unwrap();
    g.draw_text(&others, Point::new(4, 4), &style).unwrap();
    g.flush();
    g.restore().unwrap();
    let sent = g.sent() - at;
    assert!(sent < 40 * 40 * 4, "{sent}");
    g.save().unwrap();
    g.clip(Rect::new(0, 41, 320, 20)).unwrap();
    let at = g.sent();
    g.draw_text(&others, Point::new(4, 4), &style).unwrap();
    g.flush();
    g.restore().unwrap();
    assert_eq!(g.sent(), at);
}

/// Colour glyphs too large to keep (more than a quarter of the atlas) are drawn by the CPU engine, the same pixels,
/// and do not push the small ones kept out: drawn again after four of them, the small ones send only their quads.
#[test]
fn colour_glyphs_too_large_to_keep_leave_the_kept_ones() {
    use fusuma_render::{Point, TextStyle};
    let (w, h) = (1000u16, 1000u16);
    let Some(mut g) = gpu(w.into(), h.into()) else {
        return;
    };
    let mut c = cpu_twin(w, h);
    assert!(g.add_fallback_font(COLR));
    assert!(c.add_fallback_font(COLR));
    let small: String = colr_chars()[..6].iter().collect();
    let small = |r: &mut dyn FnMut(&str, Point, &TextStyle)| {
        r(
            &small,
            Point::new(4, 4),
            &TextStyle::new(28, Color::rgb(30, 90, 200)),
        )
    };
    // About 780 pixels square, 2.4 MB a word a pixel, in an atlas of 3.2 times that: three, kept, would leave it
    // nearly full, to be emptied.
    let big = TextStyle::new(1340, Color::rgba(200, 40, 30, 120));
    g.keep_at_most(7_760_000);
    let mut draw_g = |s: &str, at: Point, style: &TextStyle| g.draw_text(s, at, style).unwrap();
    small(&mut draw_g);
    let mut draw_c = |s: &str, at: Point, style: &TextStyle| c.draw_text(s, at, style).unwrap();
    small(&mut draw_c);
    for &ch in &colr_chars()[20..24] {
        g.draw_text(&ch.to_string(), Point::new(-40, 20), &big)
            .unwrap();
        c.draw_text(&ch.to_string(), Point::new(-40, 20), &big)
            .unwrap();
    }
    g.flush();
    let at = g.sent();
    let mut draw_g = |s: &str, at: Point, style: &TextStyle| g.draw_text(s, at, style).unwrap();
    small(&mut draw_g);
    g.flush();
    let sent = g.sent() - at;
    assert!(sent < 1024, "{sent}");
    let mut draw_c = |s: &str, at: Point, style: &TextStyle| c.draw_text(s, at, style).unwrap();
    small(&mut draw_c);
    let (mean, most, at) = apart(&g, &c, w.into(), h.into());
    same(most, mean, at);
}

/// A shader in integer arithmetic, its Rust and its WGSL the same: a ramp across and down, a pattern that moves with
/// the time, and an alpha by cells (opaque, half, clear, and the first parameter's).
struct Ink;

const INK: &str = "
fn ink(x: u32, y: u32, cx: ShaderCx) -> vec4<u32> {
    let t = cx.time_ms / 16u;
    var a = 255u;
    switch (x / 7u + y / 5u) % 4u {
        case 1u: { a = 128u; }
        case 2u: { a = 0u; }
        case 3u: { a = u32(cx.params.x) & 255u; }
        default: {}
    }
    return vec4<u32>(x * 255u / max(cx.w, 1u), y * 255u / max(cx.h, 1u), ((x ^ y) + t) & 255u, a);
}
";

impl fusuma_render::Shader for Ink {
    fn shade(&self, x: u32, y: u32, cx: &fusuma_render::ShaderCx) -> Color {
        let t = cx.time_ms / 16;
        let a = match (x / 7 + y / 5) % 4 {
            0 => 255,
            1 => 128,
            2 => 0,
            _ => (cx.params[0] & 255) as u8,
        };
        Color::rgba(
            (x * 255 / cx.w.max(1)) as u8,
            (y * 255 / cx.h.max(1)) as u8,
            ((x ^ y).wrapping_add(t) & 255) as u8,
            a,
        )
    }

    fn wgsl(&self) -> Option<fusuma_render::Wgsl> {
        Some(fusuma_render::Wgsl {
            module: INK,
            function: "ink",
        })
    }
}

/// `Ink` whose WGSL does not compile: the CPU engine draws it.
struct Broken;

impl fusuma_render::Shader for Broken {
    fn shade(&self, x: u32, y: u32, cx: &fusuma_render::ShaderCx) -> Color {
        fusuma_render::Shader::shade(&Ink, x, y, cx)
    }

    fn wgsl(&self) -> Option<fusuma_render::Wgsl> {
        Some(fusuma_render::Wgsl {
            module: "fn broken(x: u32) -> vec4<u32> { return x; }",
            function: "broken",
        })
    }
}

/// A shader whose WGSL gives more than 255, which is 255, as its Rust gives.
struct Loud;

impl fusuma_render::Shader for Loud {
    fn shade(&self, x: u32, _: u32, _: &fusuma_render::ShaderCx) -> Color {
        Color::rgba(255, (x * 2).min(255) as u8, 255, 200)
    }

    fn wgsl(&self) -> Option<fusuma_render::Wgsl> {
        Some(fusuma_render::Wgsl {
            module: "fn loud(x: u32, y: u32, cx: ShaderCx) -> vec4<u32> { return vec4<u32>(300u, x * 2u, 70000u, 200u); }",
            function: "loud",
        })
    }
}

/// Shaders over stripes: plain, with round corners, half off the picture, moved, inside a rounded clip, inside a clip
/// by a path and a faded layer, under a turn (the CPU engine draws it), with WGSL that does not compile, and one whose
/// WGSL gives more than 255.
fn shaders<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{Affine, PathCmd, Point, Uniforms};
    r.clear(Color::rgba(0, 0, 0, 0)).unwrap();
    for k in 0..16 {
        r.fill_rect(
            Rect::new(k * 20, 0, 10, 240),
            0,
            Color::rgb(230, 120 + k as u8 * 8, 40),
        )
        .unwrap();
    }
    let u = Uniforms::at(1234).param(0, 77);
    r.draw_shader(Rect::new(4, 4, 90, 60), 0, &Ink, u).unwrap();
    r.draw_shader(Rect::new(100, 4, 90, 60), 22, &Ink, u.param(0, 200))
        .unwrap();
    r.draw_shader(Rect::new(-40, 70, 100, 50), 18, &Ink, u)
        .unwrap();
    r.draw_shader(Rect::new(280, 200, 90, 60), 9, &Ink, u)
        .unwrap();
    r.save().unwrap();
    r.translate(200, 10).unwrap();
    r.clip_rounded(Rect::new(0, 0, 100, 70), 30).unwrap();
    r.draw_shader(Rect::new(-10, -5, 130, 90), 12, &Ink, Uniforms::at(99))
        .unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    let wedge = [
        PathCmd::MoveTo(Point::new(70, 80)),
        PathCmd::LineTo(Point::new(250, 100)),
        PathCmd::LineTo(Point::new(90, 180)),
        PathCmd::Close,
    ];
    r.clip_path(&wedge).unwrap();
    r.push_layer(Rect::new(60, 80, 200, 100), 170).unwrap();
    r.draw_shader(Rect::new(70, 80, 170, 100), 30, &Ink, u)
        .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    r.translate(60, 190).unwrap();
    r.transform(Affine::rotate(0.2079, 0.9781)).unwrap();
    r.draw_shader(Rect::new(0, 0, 80, 40), 10, &Ink, u).unwrap();
    r.restore().unwrap();
    r.draw_shader(Rect::new(160, 190, 100, 46), 8, &Broken, u)
        .unwrap();
    r.draw_shader(Rect::new(0, 125, 320, 20), 0, &Loud, u)
        .unwrap();
}

#[test]
fn shaders_with_wgsl_are_the_cpu_engines_pixels() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    shaders(&mut g);
    shaders(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("shaders: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// A shader with WGSL is drawn on the GPU: what goes up is its job and its quad, not its pixels; the same shader
/// without it (the closure) goes up as the CPU engine drew it.
#[test]
fn a_shader_with_wgsl_sends_no_pixels() {
    use fusuma_render::{ShaderCx, Uniforms};
    let Some(mut g) = gpu(320, 240) else { return };
    let at = g.sent();
    g.draw_shader(Rect::new(10, 10, 300, 200), 16, &Ink, Uniforms::at(5))
        .unwrap();
    g.flush();
    let gpu = g.sent() - at;
    assert!(gpu < 1024, "{gpu}");
    use fusuma_render::Shader;
    let rust = |x: u32, y: u32, cx: &ShaderCx| Ink.shade(x, y, cx);
    let at = g.sent();
    g.draw_shader(Rect::new(10, 10, 300, 200), 16, &rust, Uniforms::at(5))
        .unwrap();
    g.flush();
    let cpu = g.sent() - at;
    assert!(cpu > 300 * 200 * 2, "{cpu}");
}

/// A shader over more pixels than the buffer of colours holds (a million) is drawn in bands, and two that together
/// do not fit draw what waits between them: still the CPU engine's picture.
#[test]
fn shaders_larger_than_their_buffer_are_drawn_in_bands() {
    use fusuma_render::Uniforms;
    let (w, h) = (1200, 1000);
    let Some(mut g) = gpu(w, h) else { return };
    let mut c = cpu_twin(w as u16, h as u16);
    let draw = |r: &mut dyn FnMut(Rect, u32, Uniforms)| {
        r(
            Rect::new(0, 0, 1200, 1000),
            0,
            Uniforms::at(7).param(0, 150),
        );
        r(
            Rect::new(30, 40, 1100, 900),
            200,
            Uniforms::at(900).param(0, 30),
        );
    };
    g.clear(Color::rgb(20, 40, 60)).unwrap();
    c.clear(Color::rgb(20, 40, 60)).unwrap();
    draw(&mut |rect, rad, u| g.draw_shader(rect, rad, &Ink, u).unwrap());
    draw(&mut |rect, rad, u| c.draw_shader(rect, rad, &Ink, u).unwrap());
    let (mean, most, at) = apart(&g, &c, w as i32, h as i32);
    eprintln!("shaders in bands: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Kernels laid out as a shader library's (pixshade's): params at binding 0, the colours at 2. Their arithmetic is exact in `f32` (sums and
/// products of small integers and powers of two), so the GPU's floats are the Rust's.
const KERNELS: &str = "
struct Params { res: vec2<f32>, time: f32, tint: f32 }
@group(0) @binding(0) var<storage> params: Params;
@group(0) @binding(1) var<storage> source: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> colours: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> packed: array<u32>;

@compute @workgroup_size(8, 8, 1)
fn stripes(@builtin(global_invocation_id) id: vec3<u32>) {
    let w = u32(params.res.x);
    let h = u32(params.res.y);
    if id.x >= w || id.y >= h {
        return;
    }
    let t = u32(params.time);
    let r = f32((id.x * 3u + t) & 255u) / 256.0;
    let g = f32((id.y * 5u) & 255u) / 256.0;
    colours[id.y * w + id.x] = vec4<f32>(r, g, params.tint, 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn rings(@builtin(global_invocation_id) id: vec3<u32>) {
    let w = u32(params.res.x);
    let h = u32(params.res.y);
    if id.x >= w || id.y >= h {
        return;
    }
    let dx = f32(id.x) - params.res.x * 0.5;
    let dy = f32(id.y) - params.res.y * 0.5;
    let d = u32(dx * dx + dy * dy) / 64u;
    let v = f32(d & 7u) / 8.0;
    colours[id.y * w + id.x] = vec4<f32>(v * 2.0 - 0.25, params.tint, 1.0 - v, select(0.5, 1.0, (d & 1u) == 0u));
}
";

/// A kernel-drawn shader drawn by one of `KERNELS`' entry points, and its Rust.
struct Kernelled {
    entry: &'static str,
    tint: f32,
}

/// A kernel whose module does not compile: the CPU engine draws it.
struct BrokenKernel;

impl fusuma_render::Shader for BrokenKernel {
    fn shade(&self, x: u32, y: u32, cx: &fusuma_render::ShaderCx) -> Color {
        let rings = Kernelled {
            entry: "rings",
            tint: 0.5,
        };
        fusuma_render::Shader::shade(&rings, x, y, cx)
    }

    fn kernel(&self, _: &fusuma_render::ShaderCx) -> Option<fusuma_render::Kernel> {
        Some(fusuma_render::Kernel {
            module: "@compute @workgroup_size(8, 8, 1) fn rings() { let x: u32 = 1.5; }",
            entry: "rings",
            params: [0; 32],
        })
    }
}

impl fusuma_render::Shader for Kernelled {
    fn shade(&self, x: u32, y: u32, cx: &fusuma_render::ShaderCx) -> Color {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        if self.entry == "stripes" {
            let r = ((x * 3 + cx.time_ms) & 255) as f32 / 256.0;
            let g = ((y * 5) & 255) as f32 / 256.0;
            Color::rgba(q(r), q(g), q(self.tint), 255)
        } else {
            let dx = x as f32 - cx.w as f32 * 0.5;
            let dy = y as f32 - cx.h as f32 * 0.5;
            let d = (dx * dx + dy * dy) as u32 / 64;
            let v = (d & 7) as f32 / 8.0;
            let a = if d & 1 == 0 { 1.0 } else { 0.5 };
            Color::rgba(q(v * 2.0 - 0.25), q(self.tint), q(1.0 - v), q(a))
        }
    }

    fn kernel(&self, cx: &fusuma_render::ShaderCx) -> Option<fusuma_render::Kernel> {
        let mut params = [0u32; 32];
        params[..4].copy_from_slice(&[
            (cx.w as f32).to_bits(),
            (cx.h as f32).to_bits(),
            (cx.time_ms as f32).to_bits(),
            self.tint.to_bits(),
        ]);
        Some(fusuma_render::Kernel {
            module: KERNELS,
            entry: self.entry,
            params,
        })
    }
}

/// Kernels over stripes as `shaders` draws functions: plain, rounded, half off the picture, inside a rounded clip,
/// a path clip and a faded layer, two entry points of one module, one entry point that is not in it, and a module
/// that does not compile.
fn kernels<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    use fusuma_render::{PathCmd, Point, Uniforms};
    r.clear(Color::rgba(0, 0, 0, 0)).unwrap();
    for k in 0..16 {
        r.fill_rect(
            Rect::new(k * 20, 0, 10, 240),
            0,
            Color::rgb(40, 120 + k as u8 * 8, 230),
        )
        .unwrap();
    }
    let stripes = Kernelled {
        entry: "stripes",
        tint: 0.75,
    };
    let rings = Kernelled {
        entry: "rings",
        tint: 0.25,
    };
    let u = Uniforms::at(40);
    r.draw_shader(Rect::new(4, 4, 90, 60), 0, &stripes, u)
        .unwrap();
    r.draw_shader(Rect::new(100, 4, 90, 60), 22, &rings, u)
        .unwrap();
    r.draw_shader(Rect::new(-40, 70, 100, 50), 18, &stripes, Uniforms::at(7))
        .unwrap();
    r.draw_shader(Rect::new(280, 200, 90, 60), 9, &rings, u)
        .unwrap();
    r.save().unwrap();
    r.translate(200, 10).unwrap();
    r.clip_rounded(Rect::new(0, 0, 100, 70), 30).unwrap();
    r.draw_shader(Rect::new(-10, -5, 130, 90), 12, &rings, u)
        .unwrap();
    r.restore().unwrap();
    r.save().unwrap();
    let wedge = [
        PathCmd::MoveTo(Point::new(70, 80)),
        PathCmd::LineTo(Point::new(250, 100)),
        PathCmd::LineTo(Point::new(90, 180)),
        PathCmd::Close,
    ];
    r.clip_path(&wedge).unwrap();
    r.push_layer(Rect::new(60, 80, 200, 100), 170).unwrap();
    r.draw_shader(Rect::new(70, 80, 170, 100), 30, &stripes, u)
        .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
    let missing = Kernelled {
        entry: "missing",
        tint: 0.5,
    };
    r.draw_shader(Rect::new(160, 190, 100, 46), 8, &missing, u)
        .unwrap();
    r.draw_shader(Rect::new(10, 150, 60, 80), 14, &BrokenKernel, u)
        .unwrap();
}

#[test]
fn regression_gpu_reports_uncaptured_validation_error() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use sumie::gpu::{GpuError, wgpu};
    struct WakeCount(AtomicUsize);
    impl std::task::Wake for WakeCount {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let Some(mut g) = gpu(8, 8) else { return };
    let count = Arc::new(WakeCount(AtomicUsize::new(0)));
    g.set_error_waker(std::task::Waker::from(count.clone()));
    assert!(g.status().is_ok());
    assert_eq!(count.0.load(Ordering::SeqCst), 0);
    let _invalid = g.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("intentional invalid buffer"),
        size: 4,
        usage: wgpu::BufferUsages::empty(),
        mapped_at_creation: false,
    });
    let _ = g.device().poll(wgpu::PollType::wait_indefinitely());
    let first = g.status().unwrap_err();
    assert!(matches!(first, GpuError::Uncaptured(_)));
    assert!(count.0.load(Ordering::SeqCst) > 0);
    assert!(matches!(g.resize(10, 10), Err(GpuError::Uncaptured(_))));
    let _invalid_again = g.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("second invalid buffer"),
        size: 4,
        usage: wgpu::BufferUsages::empty(),
        mapped_at_creation: false,
    });
    assert_eq!(g.status(), Err(first));
    g.device().destroy();
    let _ = g.device().poll(wgpu::PollType::wait_indefinitely());
    assert!(matches!(g.status(), Err(GpuError::Lost(_))));
}

#[test]
fn regression_gpu_reports_destroyed_device() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use sumie::gpu::{GpuError, wgpu};
    struct WakeCount(AtomicUsize);
    impl std::task::Wake for WakeCount {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let Some(g) = gpu(8, 8) else { return };
    assert!(g.status().is_ok());
    g.device().destroy();
    let _ = g.device().poll(wgpu::PollType::wait_indefinitely());
    assert!(matches!(g.status(), Err(GpuError::Lost(_))));
    let count = Arc::new(WakeCount(AtomicUsize::new(0)));
    g.set_error_waker(std::task::Waker::from(count.clone()));
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
}

#[test]
fn regression_gpu_resize_preserves_lent_textures_and_resets_clip() {
    use fusuma_render::Image;
    use sumie::gpu::wgpu::TextureFormat;
    let Some(mut g) = gpu(8, 8) else { return };
    let red = [255, 0, 0, 255].repeat(4);
    let none = [0; 16];
    let texture = lent(&g, (2, 2), &red, TextureFormat::Rgba8Unorm);
    assert!(g.set_texture(42, &texture));
    let image = Image::new(2, 2, &none).unwrap().keep(42);
    g.save().unwrap();
    g.clip(Rect::new(0, 0, 1, 1)).unwrap();
    g.resize(16, 12).unwrap();
    g.draw_image(&image, Point::new(10, 7)).unwrap();
    assert_eq!(g.pixel(10, 7), Some(Color::rgb(255, 0, 0)));
    assert!(g.remove_texture(42));
    // The resized atlas must still keep new pictures, rather than silently uploading them every time.
    let blue = [0, 0, 255, 255].repeat(4);
    g.draw_image(&Image::new(2, 2, &red).unwrap().keep(43), Point::new(0, 0))
        .unwrap();
    g.draw_image(&Image::new(2, 2, &blue).unwrap().keep(43), Point::new(3, 0))
        .unwrap();
    assert_eq!(g.pixel(3, 0), Some(Color::rgb(255, 0, 0)));
}

#[test]
fn lent_image_refuses_missing_and_wrong_size_without_cpu_fallback() {
    use fusuma_render::Image;
    use sumie::gpu::wgpu::TextureFormat;
    let Some(mut g) = gpu(8, 8) else { return };
    let transparent = [0; 16];
    let image = Image::new(2, 2, &transparent).unwrap().keep(42);
    assert!(!g.draw_lent_image(&image, Rect::new(0, 0, 2, 2)));
    let red = [255, 0, 0, 255].repeat(4);
    let invalid = lent(&g, (2, 2), &red, TextureFormat::Rgba8UnormSrgb);
    assert!(!g.set_texture(42, &invalid));
    let wrong = lent(&g, (1, 1), &red[..4], TextureFormat::Rgba8Unorm);
    assert!(g.set_texture(42, &wrong));
    assert!(!g.draw_lent_image(&image, Rect::new(0, 0, 2, 2)));
    let valid = lent(&g, (2, 2), &red, TextureFormat::Rgba8Unorm);
    assert!(g.set_texture(42, &valid));
    assert!(g.draw_lent_image(&image, Rect::new(0, 0, 2, 2)));
    assert_eq!(g.read_backs(), 0);
    assert_eq!(g.pixel(0, 0), Some(Color::rgb(255, 0, 0)));
    assert!(g.remove_texture(42));
    assert!(!g.draw_lent_image(&image, Rect::new(0, 0, 2, 2)));
}

#[test]
fn regression_gpu_resize_keeps_fallback_fonts() {
    let Some(mut g) = gpu(40, 40) else { return };
    assert!(g.add_fallback_font(COLR));
    g.resize(80, 60).unwrap();
    let mut c = cpu_twin(80, 60);
    assert!(c.add_fallback_font(COLR));
    let text: String = colr_chars()[..3].iter().collect();
    let style = fusuma_render::TextStyle::new(32, Color::rgb(20, 90, 200));
    for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
        r.clear(Color::rgb(240, 236, 228)).unwrap();
        r.draw_text(&text, Point::new(0, 0), &style).unwrap();
    }
    let (mean, most, at) = apart(&g, &c, 80, 60);
    same(most, mean, at);
}

#[test]
fn regression_gpu_resize_reuses_compiled_kernels_and_rejects_bad_sizes() {
    use fusuma_render::Uniforms;
    use sumie::gpu::GpuError;
    let Some(mut g) = gpu(24, 16) else { return };
    let stripes = Kernelled {
        entry: "stripes",
        tint: 0.5,
    };
    g.draw_shader(Rect::new(0, 0, 24, 16), 0, &stripes, Uniforms::at(5))
        .unwrap();
    g.flush();
    assert_eq!(g.kernel_modules(), 1);
    let limit = g
        .device()
        .limits()
        .max_texture_dimension_2d
        .min(u32::from(u16::MAX));
    for (w, h) in [
        (0, 10),
        (10, 0),
        (limit + 1, 1),
        (1, limit + 1),
        (u32::MAX, 1),
        (1, u32::MAX),
    ] {
        assert_eq!(g.resize(w, h), Err(GpuError::BadSize));
        assert_eq!(g.size(), fusuma_render::Size::new(24, 16));
    }
    for (w, h) in [(45, 37), (8, 7), (24, 16)] {
        g.resize(w, h).unwrap();
        assert_eq!(g.size(), fusuma_render::Size::new(w, h));
        assert_eq!(g.kernel_modules(), 1);
        let mut c = sumie::new(w, h).unwrap();
        let sent = g.sent();
        for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
            r.clear(Color::rgb(10, 20, 30)).unwrap();
            r.draw_shader(Rect::new(0, 0, w, h), 0, &stripes, Uniforms::at(5))
                .unwrap();
        }
        let (mean, most, at) = apart(&g, &c, w as i32, h as i32);
        same(most, mean, at);
        let bytes = g.sent() - sent;
        assert!(
            bytes < 1024,
            "resized shader must fit in one batch: {bytes} bytes"
        );
        assert_eq!(g.kernel_modules(), 1);
    }
    for (w, h) in [(limit, 1), (1, limit)] {
        g.resize(w, h).unwrap();
        assert_eq!(g.size(), fusuma_render::Size::new(w, h));
    }
}

#[test]
fn kernels_are_the_cpu_engines_pixels_and_their_module_is_compiled_once() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut c = cpu_twin(320, 240);
    kernels(&mut g);
    kernels(&mut c);
    let (mean, most, at) = apart(&g, &c, 320, 240);
    eprintln!("kernels: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
    assert_eq!(g.kernel_modules(), 1);
}

/// A kernel goes up as its params and a quad, and a kernel larger than the words a frame holds (a million) is drawn in
/// bands, its box drawn again after each run of the jobs it outlives.
#[test]
fn kernels_send_no_pixels_and_are_drawn_in_bands() {
    use fusuma_render::Uniforms;
    let (w, h) = (1200, 1000);
    let Some(mut g) = gpu(w, h) else { return };
    let mut c = cpu_twin(w as u16, h as u16);
    let stripes = Kernelled {
        entry: "stripes",
        tint: 0.5,
    };
    let rings = Kernelled {
        entry: "rings",
        tint: 1.0,
    };
    g.clear(Color::rgb(20, 40, 60)).unwrap();
    g.flush();
    let at = g.sent();
    g.draw_shader(Rect::new(10, 10, 300, 200), 16, &rings, Uniforms::at(5))
        .unwrap();
    g.flush();
    let sent = g.sent() - at;
    assert!(sent < 1024, "{sent}");
    c.clear(Color::rgb(20, 40, 60)).unwrap();
    c.draw_shader(Rect::new(10, 10, 300, 200), 16, &rings, Uniforms::at(5))
        .unwrap();
    g.draw_shader(Rect::new(0, 0, 1200, 1000), 0, &stripes, Uniforms::at(9))
        .unwrap();
    g.draw_shader(Rect::new(30, 40, 1100, 900), 200, &rings, Uniforms::at(0))
        .unwrap();
    c.draw_shader(Rect::new(0, 0, 1200, 1000), 0, &stripes, Uniforms::at(9))
        .unwrap();
    c.draw_shader(Rect::new(30, 40, 1100, 900), 200, &rings, Uniforms::at(0))
        .unwrap();
    let (mean, most, at) = apart(&g, &c, w as i32, h as i32);
    eprintln!("kernels in bands: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// Kernels over frames send their params and uniforms, no more: what one frame's jobs wrote is not written again.
#[test]
fn kernels_frame_after_frame_send_the_same() {
    use fusuma_render::Uniforms;
    let Some(mut g) = gpu(640, 480) else { return };
    let rings = Kernelled {
        entry: "rings",
        tint: 0.5,
    };
    let mut sent = Vec::new();
    for k in 0..40 {
        let at = g.sent();
        g.draw_shader(Rect::new(0, 0, 640, 480), 0, &rings, Uniforms::at(k))
            .unwrap();
        g.flush();
        sent.push(g.sent() - at);
    }
    assert_eq!(
        sent[0] - sent[1],
        128,
        "only the first frame uploads the unchanged quad"
    );
    assert!(
        sent[1..].iter().all(|&s| s == sent[1] && s < 1024),
        "{sent:?}"
    );
}

/// A kernel larger than a binding holds (8 Mi colours by the limits wgpu asks for) goes through the CPU engine, and
/// two that together do not fit draw the first before the second is queued: still the CPU engine's picture.
#[test]
fn kernels_past_a_binding_are_drawn_by_the_cpu_engine_or_one_at_a_time() {
    use fusuma_render::Uniforms;
    let (w, h) = (2900u32, 2900u32);
    let Some(mut g) = gpu(w, h) else { return };
    let mut c = cpu_twin(w as u16, h as u16);
    let stripes = Kernelled {
        entry: "stripes",
        tint: 0.25,
    };
    let rings = Kernelled {
        entry: "rings",
        tint: 0.75,
    };
    let draw = |r: &mut dyn FnMut(Rect, &Kernelled)| {
        r(Rect::new(0, 0, w, h), &stripes);
        r(Rect::new(10, 10, 2400, 2000), &rings);
        r(Rect::new(400, 700, 2400, 2000), &stripes);
    };
    let u = Uniforms::at(3);
    let at = g.sent();
    draw(&mut |rect, s| g.draw_shader(rect, 40, s, u).unwrap());
    g.flush();
    let sent = g.sent() - at;
    assert!(sent > u64::from(w * h * 2), "{sent}");
    draw(&mut |rect, s| c.draw_shader(rect, 40, s, u).unwrap());
    let (mean, most, at) = apart(&g, &c, w as i32, h as i32);
    eprintln!("kernels past a binding: mean {mean:.4}/255, largest {most} at {at:?}");
    same(most, mean, at);
}

/// The traffic split follows uploaded instances, not calls or draws reusing a byte-identical batch.
#[cfg(feature = "gpu-profile")]
#[test]
fn regression_path_quad_traffic_counts_uploads_not_reused_draws() {
    use fusuma_render::PathCmd;
    fn draw<R: Renderer>(r: &mut R, x: i32)
    where
        R::Error: core::fmt::Debug,
    {
        r.clear(Color::rgb(10, 20, 30)).unwrap();
        let path = [
            PathCmd::MoveTo(Point::new(4, 4)),
            PathCmd::LineTo(Point::new(42, 9)),
            PathCmd::LineTo(Point::new(9, 48)),
            PathCmd::Close,
        ];
        r.fill_path(&path, Color::rgba(30, 190, 90, 180)).unwrap();
        r.fill_rect(Rect::new(x, 15, 20, 20), 4, Color::rgb(220, 40, 90))
            .unwrap();
    }
    let Some(mut g) = gpu(64, 64) else { return };
    let mut c = cpu_twin(64, 64);
    let initial = g.trace();
    draw(&mut g, 30);
    let pending = g.trace();
    assert_eq!(pending.path_quad_bytes, initial.path_quad_bytes);
    g.flush();
    let first = g.trace();
    assert!(first.path_quad_bytes > initial.path_quad_bytes);
    assert!(first.other_quad_bytes > initial.other_quad_bytes);
    assert_eq!(
        first.quad_bytes - initial.quad_bytes,
        first.path_quad_bytes - initial.path_quad_bytes + first.other_quad_bytes
            - initial.other_quad_bytes
    );
    assert_eq!((first.path_quad_bytes - initial.path_quad_bytes) % 128, 0);
    draw(&mut g, 30);
    g.flush();
    let reused = g.trace();
    assert_eq!(reused.path_quad_bytes, first.path_quad_bytes);
    assert_eq!(reused.other_quad_bytes, first.other_quad_bytes);
    draw(&mut g, 31);
    draw(&mut c, 31);
    g.flush();
    let changed = g.trace();
    assert_eq!(
        changed.quad_bytes - reused.quad_bytes,
        changed.path_quad_bytes - reused.path_quad_bytes + changed.other_quad_bytes
            - reused.other_quad_bytes
    );
    assert!(changed.path_quad_bytes > reused.path_quad_bytes);
    assert!(changed.other_quad_bytes > reused.other_quad_bytes);
    let (mean, most, at) = apart(&g, &c, 64, 64);
    same(most, mean, at);
}

#[test]
fn regression_repeated_batches_reuse_instance_bytes_without_skipping_draws() {
    let Some(mut g) = gpu(96, 80) else { return };
    let mut c = cpu_twin(96, 80);
    let draw = |r: &mut dyn Renderer<Error = _>, x: i32| {
        r.clear(Color::rgb(10, 20, 30)).unwrap();
        r.fill_rect(Rect::new(x, 6, 25, 30), 4, Color::rgb(230, 60, 10))
            .unwrap();
    };
    draw(&mut g, 8);
    g.flush();
    let at = g.sent();
    draw(&mut g, 8);
    g.flush();
    assert_eq!(
        g.sent() - at,
        0,
        "an identical sprite and quad batch needs no instance writes"
    );
    draw(&mut c, 8);
    let (mean, most, at) = apart(&g, &c, 96, 80);
    same(most, mean, at);
    let at = g.sent();
    draw(&mut g, 9);
    g.flush();
    assert_eq!(g.sent() - at, 128, "only the changed quad needs an upload");
    draw(&mut c, 9);
    let (mean, most, at) = apart(&g, &c, 96, 80);
    same(most, mean, at);
}

#[test]
fn regression_reused_instances_survive_growth_multiple_flushes_and_resize() {
    let Some(mut g) = gpu(96, 80) else { return };
    let mut c = cpu_twin(96, 80);
    for count in [1, 25, 25, 2, 2] {
        for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
            r.clear(Color::rgb(10, 20, 30)).unwrap();
            for k in 0..count {
                r.fill_rect(
                    Rect::new(k * 3, 5, 15, 20),
                    2,
                    Color::rgba(100, 30, 200, 80),
                )
                .unwrap();
            }
        }
        g.flush();
        let (mean, most, at) = apart(&g, &c, 96, 80);
        same(most, mean, at);
        // Flush between identical batches: draws must still blend, not be skipped.
        for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
            r.fill_rect(Rect::new(1, 2, 12, 12), 1, Color::rgba(200, 40, 30, 120))
                .unwrap();
        }
        g.flush();
        for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
            r.fill_rect(Rect::new(1, 2, 12, 12), 1, Color::rgba(200, 40, 30, 120))
                .unwrap();
        }
        g.flush();
        let (mean, most, at) = apart(&g, &c, 96, 80);
        same(most, mean, at);
    }
    g.resize(96, 80).unwrap();
    let at = g.sent();
    g.fill_rect(Rect::new(1, 2, 12, 12), 1, Color::rgba(200, 40, 30, 120))
        .unwrap();
    g.flush();
    assert_eq!(g.sent() - at, 128, "resize invalidates the snapshot");
    let mut c = cpu_twin(96, 80);
    c.fill_rect(Rect::new(1, 2, 12, 12), 1, Color::rgba(200, 40, 30, 120))
        .unwrap();
    let (mean, most, at) = apart(&g, &c, 96, 80);
    same(most, mean, at);
}

#[test]
fn regression_oversized_instance_batch_is_not_retained() {
    let Some(mut g) = gpu(16, 16) else { return };
    for _ in 0..2 {
        let at = g.sent();
        for _ in 0..8193 {
            g.fill_rect(Rect::new(0, 0, 2, 2), 0, Color::WHITE).unwrap();
        }
        g.flush();
        assert_eq!(g.sent() - at, 8193 * 128);
    }
}

#[test]
#[ignore = "manual synchronized repeated-batch benchmark"]
fn repeated_batch_benchmark() {
    let Some(mut g) = gpu(320, 240) else { return };
    let mut times = Vec::new();
    let start_bytes = g.sent();
    let dynamic = std::env::var_os("SUMIE_DYNAMIC").is_some();
    for frame in 0..250 {
        let t = std::time::Instant::now();
        g.clear(Color::rgb(10, 20, 30)).unwrap();
        for k in 0..100 {
            g.fill_rect(
                Rect::new(
                    (k % 10) * 30 + i32::from(dynamic && frame % 2 == 0),
                    (k / 10) * 22,
                    24,
                    18,
                ),
                4,
                Color::rgb(230, 60, 10),
            )
            .unwrap();
        }
        g.flush();
        let elapsed = t.elapsed().as_nanos() as u64;
        let _ = g.read(); // Synchronize after, not inside, each timed interval.
        if frame >= 50 {
            times.push(elapsed);
        }
    }
    times.sort_unstable();
    let pixels = g.read();
    let checksum = pixels
        .iter()
        .fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(u64::from(*b)));
    println!(
        "repeated-batch median={} p95={} bytes={} checksum={checksum:016x}",
        times[100],
        times[190],
        g.sent() - start_bytes
    );
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_trace_is_boundary_sampled_and_accounts_for_draws() {
    use fusuma_render::Affine;
    let Some(mut g) = gpu(64, 64) else { return };
    let before = g.trace();
    g.clear(Color::BLACK).unwrap();
    g.fill_rect(Rect::new(1, 1, 10, 10), 0, Color::WHITE)
        .unwrap();
    assert_eq!(
        g.trace().draw_submits,
        before.draw_submits,
        "snapshot must not flush"
    );
    g.flush();
    let t = g.trace();
    assert_eq!(t.draw_submits - before.draw_submits, 1);
    assert_eq!(t.sprite_bytes - before.sprite_bytes, 48);
    assert_eq!(t.quad_bytes - before.quad_bytes, 128);
    assert_eq!(t.runs - before.runs, 2);
    let sent = g.sent();
    assert_eq!(g.trace().sprite_bytes + g.trace().quad_bytes, sent);
    g.transform(Affine::scale(2.0, 2.0)).unwrap();
    g.fill_rect(Rect::new(1, 1, 8, 8), 0, Color::WHITE).unwrap();
    g.flush();
    let after = g.trace();
    assert!(after.cpu_callbacks > t.cpu_callbacks);
    assert_eq!(after.staged_runs - t.staged_runs, 1);
    assert_eq!(after.staged_pixels - t.staged_pixels, 32 * 32);
    assert!(after.staged_peak_bytes > 0);
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_trace_counts_clip_mask_uploads() {
    use fusuma_render::PathCmd;
    let Some(mut g) = gpu(64, 64) else { return };
    let path = [
        PathCmd::MoveTo(Point::new(1, 1)),
        PathCmd::LineTo(Point::new(50, 1)),
        PathCmd::LineTo(Point::new(1, 50)),
        PathCmd::Close,
    ];
    g.save().unwrap();
    assert!(g.clip_path(&path).unwrap());
    g.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::WHITE)
        .unwrap();
    g.flush();
    let t = g.trace();
    assert_eq!(t.clip_uploads, 1);
    assert_eq!(t.clip_pixels, 49 * 49);
    assert_eq!(t.clip_stage_bytes, 49 * 256);
    assert_eq!(t.clip_stage_bytes, t.staged_bytes);
    assert_eq!(t.staged_runs, 0);
}

#[cfg(all(feature = "gpu-profile", feature = "gpu-admission-trial"))]
#[test]
fn regression_trial_admission_translation_rotation_and_cpu_pixels() {
    use fusuma_render::{Image, PathCmd};

    fn draw<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        let path = [
            PathCmd::MoveTo(Point::new(1, 1)),
            PathCmd::LineTo(Point::new(11, 3)),
            PathCmd::LineTo(Point::new(2, 13)),
            PathCmd::Close,
        ];
        r.clear(Color::rgb(7, 11, 13)).unwrap();
        for dx in [0, 12, 24] {
            r.save().unwrap();
            r.translate(dx, 0).unwrap();
            r.fill_path(&path, Color::rgb(200, 30, 50)).unwrap();
            r.restore().unwrap();
        }
        // Force atlas rotation without intermediate reads, then reuse the retained path in its new generation.
        for k in 0..5 {
            let rgba = [20 + k as u8 * 35, 40, 90, 255].repeat(250 * 250);
            let image = Image::new(250, 250, &rgba).unwrap().keep(100 + k as u64);
            r.draw_image_in(&image, Rect::new(k * 8, 20, 7, 7)).unwrap();
        }
        r.fill_path(&path, Color::rgb(200, 30, 50)).unwrap();
    }

    let Some(mut g) = gpu(64, 32) else { return };
    g.keep_at_most(1 << 20);
    g.set_path_cache_admission_trial(true);
    let mut c = cpu_twin(64, 32);
    let before = g.trace();
    draw(&mut g);
    draw(&mut c);
    let (mean, most, at) = apart(&g, &c, 64, 32);
    same(most, mean, at);
    let after = g.trace();
    assert_eq!(after.path_misses - before.path_misses, 2);
    assert_eq!(after.path_hits - before.path_hits, 2);
    assert!(after.atlas_rotations > before.atlas_rotations);
}

/// Each changing path is inserted on a miss, then revisited; the reference forgets all
/// retained coverage before every draw. Admission requires one extra miss before its hit.
#[cfg(all(feature = "gpu-profile", feature = "gpu-admission-trial"))]
#[test]
fn regression_streaming_path_keys_insert_and_retain_fresh_gpu_pixels() {
    use fusuma_render::PathCmd;

    let Some(mut retained) = gpu(48, 48) else {
        return;
    };
    let Some(mut fresh) = gpu(48, 48) else { return };
    const BUDGET: u32 = 1 << 20;
    fresh.clear(Color::BLACK).unwrap();
    let background = fresh.read();
    for admission in [false, true] {
        retained.keep_at_most(BUDGET);
        retained.set_path_cache_admission_trial(admission);
        for k in 0..4 {
            let path = [
                PathCmd::MoveTo(Point::new(4, 4)),
                PathCmd::LineTo(Point::new(30 + k, 7)),
                PathCmd::LineTo(Point::new(9, 28 + k)),
                PathCmd::Close,
            ];
            // Same commands with fill and stroke are different cache identities.
            for stroke in [false, true] {
                for repeat in 0..3 {
                    fresh.keep_at_most(BUDGET);
                    retained.clear(Color::BLACK).unwrap();
                    fresh.clear(Color::BLACK).unwrap();
                    let before = retained.trace();
                    let fresh_before = fresh.trace();
                    for renderer in [&mut retained, &mut fresh] {
                        if stroke {
                            renderer.stroke_path(&path, 3, Color::WHITE).unwrap();
                        } else {
                            renderer.fill_path(&path, Color::WHITE).unwrap();
                        }
                    }
                    let pixels = retained.read();
                    let reference = fresh.read();
                    assert_ne!(reference, background, "blank path {k}, stroke={stroke}");
                    assert_eq!(
                        pixels, reference,
                        "path {k}, stroke={stroke}, admission={admission}, repeat={repeat}"
                    );
                    let after = retained.trace();
                    let fresh_after = fresh.trace();
                    assert_eq!(fresh_after.path_misses - fresh_before.path_misses, 1);
                    assert_eq!(fresh_after.path_hits - fresh_before.path_hits, 0);
                    assert_eq!(fresh_after.path_clipped - fresh_before.path_clipped, 0);
                    assert_eq!(
                        fresh_after.path_cpu_fallbacks - fresh_before.path_cpu_fallbacks,
                        0
                    );
                    let miss = repeat == 0 || (admission && repeat == 1);
                    assert_eq!(after.path_misses - before.path_misses, u64::from(miss));
                    assert_eq!(after.path_hits - before.path_hits, u64::from(!miss));
                    assert_eq!(after.path_clipped - before.path_clipped, 0);
                    assert_eq!(after.path_cpu_fallbacks - before.path_cpu_fallbacks, 0);
                }
            }
        }
    }
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_trace_counts_path_hit_and_miss() {
    use fusuma_render::PathCmd;
    let Some(mut g) = gpu(64, 64) else { return };
    let path = [
        PathCmd::MoveTo(Point::new(2, 2)),
        PathCmd::LineTo(Point::new(30, 2)),
        PathCmd::LineTo(Point::new(4, 30)),
        PathCmd::Close,
    ];
    let before = g.trace();
    g.fill_path(&path, Color::WHITE).unwrap();
    g.fill_path(&path, Color::WHITE).unwrap();
    g.flush();
    let after = g.trace();
    assert_eq!(after.path_misses - before.path_misses, 1);
    assert_eq!(after.path_hits - before.path_hits, 1);
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_trace_distinguishes_glyph_reuse_and_cpu_fallbacks() {
    use fusuma_render::{Affine, PathCmd, TextStyle, Uniforms};
    let Some(mut g) = gpu(128, 64) else { return };
    let style = TextStyle::new(20, Color::WHITE);
    g.draw_text("Trace", Point::new(5, 5), &style).unwrap();
    g.flush();
    let first = g.trace();
    assert!(first.glyph_atlas_misses > 0);
    assert!(first.atlas_bytes > 0);
    g.draw_text("Trace", Point::new(5, 5), &style).unwrap();
    g.flush();
    let second = g.trace();
    assert!(second.glyph_atlas_hits > first.glyph_atlas_hits);
    assert_eq!(second.glyph_atlas_misses, first.glyph_atlas_misses);
    g.transform(Affine::scale(2.0, 2.0)).unwrap();
    let p = [
        PathCmd::MoveTo(Point::new(1, 1)),
        PathCmd::LineTo(Point::new(15, 2)),
        PathCmd::LineTo(Point::new(2, 15)),
        PathCmd::Close,
    ];
    g.fill_path(&p, Color::WHITE).unwrap();
    g.stroke_path(&p, 2, Color::WHITE).unwrap();
    g.draw_shader(Rect::new(0, 0, 8, 8), 0, &BrokenKernel, Uniforms::at(0))
        .unwrap();
    g.flush();
    let after = g.trace();
    assert_eq!(after.path_cpu_fallbacks - second.path_cpu_fallbacks, 2);
    assert_eq!(after.shader_cpu_fallbacks - second.shader_cpu_fallbacks, 1);
    assert!(after.staged_pixels > second.staged_pixels);
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_trace_shader_fallback_reasons_and_pixels() {
    use fusuma_render::{Affine, TextShader, Uniforms};

    fn paint<R: Renderer>(r: &mut R, text: &TextShader)
    where
        R::Error: core::fmt::Debug,
    {
        let u = Uniforms::at(31).param(0, -17);
        r.clear(Color::rgba(30, 50, 90, 255)).unwrap();
        r.save().unwrap();
        r.clip_rounded(Rect::new(2, 1, 23, 19), 3).unwrap();
        r.draw_shader(Rect::new(0, 0, 16, 16), 2, text, u).unwrap();
        r.draw_shader(Rect::new(10, 0, 16, 16), 2, &Ink, u).unwrap();
        r.draw_shader(Rect::new(0, 8, 16, 16), 2, &Broken, u)
            .unwrap();
        r.restore().unwrap();
    }

    let Some(mut gpu) = gpu(32, 24) else { return };
    let mut cpu = cpu_twin(32, 24);
    // Includes negative values, division by zero, saturation and non-opaque alpha.
    let text = TextShader::parse("x*255/w, p0/0, 2147483647*2147483647*4, 123").unwrap();
    let before = gpu.trace();
    paint(&mut cpu, &text);
    paint(&mut gpu, &text);
    gpu.flush();
    let (mean, most, at) = apart(&cpu, &gpu, 32, 24);
    same(most, mean, at);
    assert!(gpu.transform(Affine::scale(2.0, 2.0)).unwrap());
    gpu.draw_shader(Rect::new(4, 4, 8, 8), 1, &Ink, Uniforms::at(31))
        .unwrap();
    gpu.flush();
    let after = gpu.trace();
    assert_eq!(after.shader_cpu_fallbacks - before.shader_cpu_fallbacks, 3);
    assert_eq!(
        after.shader_cpu_no_gpu_implementation - before.shader_cpu_no_gpu_implementation,
        1
    );
    assert_eq!(
        after.shader_cpu_gpu_path_unavailable - before.shader_cpu_gpu_path_unavailable,
        2
    );
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_trace_categorizes_gradient_and_shader_uploads() {
    use fusuma_render::{Gradient, Uniforms};
    let Some(mut g) = gpu(64, 64) else { return };
    let before = g.trace();
    g.fill_gradient(
        Rect::new(1, 1, 10, 20),
        0,
        Gradient::vertical(Color::BLACK, Color::WHITE),
    )
    .unwrap();
    g.flush();
    let linear = g.trace();
    assert_eq!(linear.ramp_bytes - before.ramp_bytes, 80);
    g.fill_gradient(
        Rect::new(2, 2, 10, 20),
        0,
        Gradient::radial(Color::BLACK, Color::WHITE),
    )
    .unwrap();
    g.flush();
    let radial = g.trace();
    assert_eq!(radial.mask_bytes - linear.mask_bytes, 1024 + 200);
    assert!(radial.mask_peak_bytes >= 1024 + 200);
    g.draw_shader(Rect::new(4, 4, 10, 10), 0, &Ink, Uniforms::at(1))
        .unwrap();
    g.flush();
    let shader = g.trace();
    assert!(shader.shader_bytes > radial.shader_bytes);
    assert_eq!(
        g.sent(),
        shader.sprite_bytes
            + shader.quad_bytes
            + shader.staged_bytes
            + shader.mask_bytes
            + shader.atlas_bytes
            + shader.shader_bytes
            + shader.ramp_bytes
    );
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_trace_counts_clipped_path_and_atlas_rotation() {
    use fusuma_render::{PathCmd, TextStyle};
    let Some(mut g) = gpu(64, 64) else { return };
    let huge = [
        PathCmd::MoveTo(Point::new(1, 1)),
        PathCmd::LineTo(Point::new(2000, 1)),
        PathCmd::LineTo(Point::new(1, 2000)),
        PathCmd::Close,
    ];
    g.fill_path(&huge, Color::WHITE).unwrap();
    g.flush();
    assert_eq!(g.trace().path_clipped, 1);
    g.keep_at_most(1024);
    let style = TextStyle::new(20, Color::WHITE);
    for i in 0..10 {
        g.draw_text(
            if i % 2 == 0 {
                "ABCDEFGHIJ"
            } else {
                "KLMNOPQRST"
            },
            Point::new(0, 0),
            &style,
        )
        .unwrap();
    }
    g.flush();
    assert!(g.trace().atlas_rotations > 0);
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_trace_counts_colr_atlas_reuse() {
    use fusuma_render::TextStyle;
    let Some(mut g) = gpu(128, 64) else { return };
    assert!(g.add_fallback_font(COLR));
    let style = TextStyle::new(32, Color::WHITE);
    g.draw_text("\u{f0100}", Point::new(5, 5), &style).unwrap();
    g.flush();
    let first = g.trace();
    assert_eq!(first.glyph_atlas_misses, 1);
    assert_eq!(first.glyph_atlas_hits, 0);
    g.draw_text("\u{f0100}", Point::new(5, 5), &style).unwrap();
    g.flush();
    let second = g.trace();
    assert_eq!(second.glyph_atlas_hits, 1);
    assert_eq!(second.glyph_atlas_misses, 1);
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_reopened_root_clip_reuses_only_exact_coverage_and_invalidates() {
    use fusuma_render::PathCmd;
    let Some(mut g) = gpu(64, 64) else { return };
    let a = [
        PathCmd::MoveTo(Point::new(2, 2)),
        PathCmd::LineTo(Point::new(60, 2)),
        PathCmd::LineTo(Point::new(2, 60)),
        PathCmd::Close,
    ];
    let b = [
        PathCmd::MoveTo(Point::new(60, 60)),
        PathCmd::LineTo(Point::new(2, 60)),
        PathCmd::LineTo(Point::new(60, 2)),
        PathCmd::Close,
    ];
    let frame = |r: &mut dyn Renderer<Error = _>, path: &[PathCmd]| {
        r.clear(Color::rgb(10, 20, 30)).unwrap();
        r.save().unwrap();
        assert!(r.clip_path(path).unwrap());
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::rgb(230, 70, 10))
            .unwrap();
        r.restore().unwrap();
    };
    frame(&mut g, &a);
    g.flush();
    let first = g.trace();
    let pixels = g.read();
    assert_eq!(first.clip_uploads, 1);
    // The path/glyph atlas has an independent lifetime from the clip texture.
    g.keep_at_most(0);
    frame(&mut g, &a);
    g.flush();
    assert_eq!(
        g.trace().clip_uploads,
        first.clip_uploads,
        "identical newly opened clip should reuse"
    );
    assert_eq!(g.read(), pixels);
    frame(&mut g, &b);
    g.flush();
    assert_eq!(
        g.trace().clip_uploads,
        first.clip_uploads + 1,
        "same bounds but different coverage must upload"
    );
    assert_ne!(g.read(), pixels);
    let mut cpu = cpu_twin(64, 64);
    frame(&mut cpu, &b);
    if exact() {
        let (mean, most, at) = apart(&g, &cpu, 64, 64);
        assert_eq!((mean, most), (0.0, 0), "{at:?}");
    }
    frame(&mut g, &a);
    g.flush();
    assert_eq!(g.trace().clip_uploads, first.clip_uploads + 2);
    assert_eq!(g.read(), pixels);
    g.resize(64, 64).unwrap();
    let before = g.trace();
    frame(&mut g, &a);
    g.flush();
    assert_eq!(
        g.trace().clip_uploads,
        before.clip_uploads + 1,
        "resize replaces mask texture"
    );
    assert_eq!(g.read(), pixels);
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_root_clip_reuse_keeps_nested_masks_and_pending_draw_order() {
    use fusuma_render::PathCmd;
    let Some(mut g) = gpu(64, 64) else { return };
    let Some(mut reference) = gpu(64, 64) else {
        return;
    };
    let a = [
        PathCmd::MoveTo(Point::new(1, 1)),
        PathCmd::LineTo(Point::new(62, 1)),
        PathCmd::LineTo(Point::new(1, 62)),
        PathCmd::Close,
    ];
    let b = [
        PathCmd::MoveTo(Point::new(62, 62)),
        PathCmd::LineTo(Point::new(1, 62)),
        PathCmd::LineTo(Point::new(62, 1)),
        PathCmd::Close,
    ];
    let inner = [
        PathCmd::MoveTo(Point::new(4, 4)),
        PathCmd::LineTo(Point::new(58, 4)),
        PathCmd::LineTo(Point::new(4, 58)),
        PathCmd::Close,
    ];
    let mut cpu = cpu_twin(64, 64);
    for r in [
        &mut g as &mut dyn Renderer<Error = _>,
        &mut reference,
        &mut cpu,
    ] {
        r.clear(Color::rgb(20, 40, 60)).unwrap();
    }
    let scene = |r: &mut dyn Renderer<Error = _>, path: &[PathCmd], color: Color| {
        r.save().unwrap();
        assert!(r.clip_path(path).unwrap());
        r.save().unwrap();
        assert!(r.clip_path(&inner).unwrap());
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, color).unwrap();
        r.restore().unwrap();
        r.restore().unwrap();
    };
    for (path, color) in [
        (&a, Color::rgba(220, 30, 30, 160)),
        (&b, Color::rgba(20, 220, 50, 180)),
        (&b, Color::rgba(50, 30, 220, 130)),
        (&a, Color::rgba(230, 150, 20, 110)),
    ] {
        scene(&mut g, path, color);
        scene(&mut reference, path, color);
        reference.flush();
        scene(&mut cpu, path, color);
    }
    // Several uploads and a reuse are queued before this flush; the reference
    // flushes after every paint, so pending mask ordering must not change pixels.
    g.flush();
    assert_eq!(g.trace().clip_uploads, 7); // four inner uploads and A/B/A roots
    assert!(
        g.trace().draw_submits >= 2,
        "staging pressure should flush pending masks"
    );
    assert_eq!(g.read(), reference.read());
    if exact() {
        let (mean, most, at) = apart(&g, &cpu, 64, 64);
        assert_eq!((mean, most), (0.0, 0), "{at:?}");
    }
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_root_clip_snapshot_oversize_and_new_device_are_cold() {
    use fusuma_render::PathCmd;
    use sumie::gpu::{GpuError, wgpu};
    let Some(mut g) = gpu(1024, 700) else { return };
    let make = |w: i32, h: i32| {
        [
            PathCmd::MoveTo(Point::new(1, 1)),
            PathCmd::LineTo(Point::new(w, 1)),
            PathCmd::LineTo(Point::new(w - 1, h)),
            PathCmd::LineTo(Point::new(1, h)),
            PathCmd::Close,
        ]
    };
    let small = make(600, 500);
    let large = make(1000, 650);
    let frame = |r: &mut Gpu, path: &[PathCmd]| {
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(r.clip_path(path).unwrap());
        r.fill_rect(Rect::new(0, 0, 1024, 700), 0, Color::WHITE)
            .unwrap();
        r.restore().unwrap();
        r.flush();
    };
    frame(&mut g, &small);
    let snap = g.clip_snapshot_bytes();
    assert!(snap > 0 && snap <= 512 * 1024);
    frame(&mut g, &small);
    assert_eq!(g.trace().clip_uploads, 1);
    frame(&mut g, &large);
    assert_eq!(
        g.clip_snapshot_bytes(),
        0,
        "oversize must evict the previous root snapshot"
    );
    let boundary = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(1024, 0)),
        PathCmd::LineTo(Point::new(1023, 512)),
        PathCmd::LineTo(Point::new(0, 512)),
        PathCmd::Close,
    ];
    frame(&mut g, &boundary);
    assert_eq!(g.clip_snapshot_bytes(), 512 * 1024);
    frame(&mut g, &boundary);
    assert_eq!(g.trace().clip_uploads, 3, "the exact budget still fits");
    frame(&mut g, &small);
    assert_eq!(g.trace().clip_uploads, 4);
    assert_eq!(g.clip_snapshot_bytes(), snap);
    let expected = g.read();
    if exact() {
        let mut cpu = cpu_twin(1024, 700);
        cpu.clear(Color::BLACK).unwrap();
        cpu.save().unwrap();
        assert!(cpu.clip_path(&small).unwrap());
        cpu.fill_rect(Rect::new(0, 0, 1024, 700), 0, Color::WHITE)
            .unwrap();
        cpu.restore().unwrap();
        let (mean, most, at) = apart(&g, &cpu, 1024, 700);
        assert_eq!((mean, most), (0.0, 0), "{at:?}");
    }
    g.device().destroy();
    let _ = g.device().poll(wgpu::PollType::wait_indefinitely());
    assert!(matches!(g.status(), Err(GpuError::Lost(_))));
    assert!(matches!(g.resize(1024, 700), Err(GpuError::Lost(_))));
    drop(g);
    let Some(mut replacement) = gpu(1024, 700) else {
        return;
    };
    assert_eq!(replacement.clip_snapshot_bytes(), 0);
    frame(&mut replacement, &small);
    assert_eq!(replacement.trace().clip_uploads, 1);
    assert_eq!(replacement.read(), expected);
}

#[cfg(feature = "gpu-profile")]
#[test]
fn regression_root_clip_reuse_translation_and_transforms_preserve_pixels() {
    use fusuma_render::{Affine, PathCmd};
    let Some(mut g) = gpu(64, 64) else { return };
    let mut c = cpu_twin(64, 64);
    let p = [
        PathCmd::MoveTo(Point::new(3, 3)),
        PathCmd::LineTo(Point::new(40, 3)),
        PathCmd::LineTo(Point::new(3, 40)),
        PathCmd::Close,
    ];
    let scene = |r: &mut dyn Renderer<Error = _>, x, scaled| {
        r.clear(Color::rgb(30, 40, 50)).unwrap();
        r.save().unwrap();
        r.translate(x, 2).unwrap();
        if scaled {
            assert!(r.transform(Affine::scale(1.25, 0.75)).unwrap());
        }
        assert!(r.clip_path(&p).unwrap());
        r.fill_rect(Rect::new(0, 0, 48, 48), 0, Color::rgba(200, 30, 90, 190))
            .unwrap();
        r.restore().unwrap();
    };
    for (x, scaled) in [
        (0, false),
        (0, false),
        (1, false),
        (0, false),
        (0, true),
        (0, false),
    ] {
        scene(&mut g, x, scaled);
        scene(&mut c, x, scaled);
        g.flush();
        if exact() {
            let (mean, most, at) = apart(&g, &c, 64, 64);
            assert_eq!((mean, most), (0.0, 0), "{x} {scaled} {at:?}");
        }
    }
    // The translated root must not be mistaken for the previous device-space coverage.
    assert_eq!(g.trace().clip_uploads, 3);
}

#[cfg(all(feature = "gpu-profile", feature = "gpu-compact-path-trial"))]
#[test]
fn regression_compact_path_mixed_order_snapshots_and_resize() {
    use fusuma_render::PathCmd;
    fn scene<R: Renderer>(r: &mut R, complex: bool)
    where
        R::Error: core::fmt::Debug,
    {
        let path = [
            PathCmd::MoveTo(Point::new(4, 4)),
            PathCmd::LineTo(Point::new(50, 9)),
            PathCmd::LineTo(Point::new(9, 52)),
            PathCmd::Close,
        ];
        r.clear(Color::rgb(10, 20, 30)).unwrap();
        r.fill_path(&path, Color::rgba(30, 190, 90, 180)).unwrap();
        r.fill_rect(Rect::new(15, 15, 25, 20), 4, Color::rgba(220, 40, 90, 160))
            .unwrap();
        if complex {
            r.save().unwrap();
            r.clip_rounded(Rect::new(4, 4, 50, 50), 8).unwrap();
            assert!(r.clip_path(&path).unwrap());
            r.translate(5, 3).unwrap();
            r.fill_path(&path, Color::rgba(50, 60, 200, 150)).unwrap();
            r.restore().unwrap();
            r.fill_rect(Rect::new(30, 3, 10, 30), 0, Color::rgba(90, 90, 20, 120))
                .unwrap();
        }
    }
    let Some(mut full) = gpu(64, 64) else { return };
    let Some(mut compact) = gpu(64, 64) else {
        return;
    };
    compact.set_compact_path_trial(true);
    let (a0, b0) = (full.trace(), compact.trace());
    scene(&mut full, false);
    scene(&mut compact, false);
    full.flush();
    compact.flush();
    let (a1, b1) = (full.trace(), compact.trace());
    let a = a1.path_quad_bytes - a0.path_quad_bytes;
    let b = b1.path_quad_bytes - b0.path_quad_bytes;
    assert!(a > 0 && b > 0);
    assert_eq!(a % 128, 0);
    assert_eq!(b % 80, 0);
    assert_eq!(a / 128, b / 80);
    assert_eq!(full.read(), compact.read());
    scene(&mut full, false);
    scene(&mut compact, false);
    full.flush();
    compact.flush();
    let b2 = compact.trace();
    assert_eq!(
        b2.path_quad_bytes, b1.path_quad_bytes,
        "identical compact instance snapshot"
    );
    assert_eq!(full.read(), compact.read());
    scene(&mut full, true);
    scene(&mut compact, true);
    let mut cpu = cpu_twin(64, 64);
    scene(&mut cpu, true);
    full.flush();
    compact.flush();
    assert_eq!(
        full.read(),
        compact.read(),
        "mixed paths, quads and clip-mask transitions"
    );
    let (mean, most, at) = apart(&compact, &cpu, 64, 64);
    same(most, mean, at);
    let b3 = compact.trace();
    assert_eq!(b3.quad_bytes, b3.path_quad_bytes + b3.other_quad_bytes);
    full.resize(72, 72).unwrap();
    compact.resize(72, 72).unwrap();
    scene(&mut full, true);
    scene(&mut compact, true);
    full.flush();
    compact.flush();
    assert_eq!(
        full.read(),
        compact.read(),
        "resize resets both instance snapshots"
    );
    compact.set_compact_path_trial(false);
    scene(&mut full, false);
    scene(&mut compact, false);
    full.flush();
    compact.flush();
    assert_eq!(full.read(), compact.read(), "runtime escape");
}

#[cfg(feature = "gpu-shadow-cache-trial")]
#[test]
fn regression_shadow_cache_trial_exact_replay_and_fallbacks() {
    use fusuma_render::{Affine, PathCmd, Shadow};

    fn scene<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        let mut shadow = Shadow::drop(6, 2, 137);
        shadow.spread = 2;
        shadow.color = Color::rgba(30, 80, 190, 137);
        r.clear(Color::rgb(20, 50, 70)).unwrap();
        r.draw_shadow(Rect::new(24, 24, 18, 16), 6, shadow).unwrap();
        r.fill_rect(Rect::new(32, 25, 16, 15), 0, Color::rgba(200, 30, 80, 180))
            .unwrap();
        shadow.color = Color::rgba(180, 20, 60, 137);
        r.draw_shadow(Rect::new(45, 37, 18, 16), 6, shadow).unwrap();
        // Preclipped and rounded clips must not reuse complete masks.
        r.save().unwrap();
        r.clip(Rect::new(45, 37, 10, 10)).unwrap();
        r.draw_shadow(Rect::new(45, 37, 18, 16), 6, shadow).unwrap();
        r.restore().unwrap();
        r.save().unwrap();
        r.clip_rounded(Rect::new(5, 5, 105, 105), 8).unwrap();
        r.draw_shadow(Rect::new(45, 37, 18, 16), 6, shadow).unwrap();
        r.restore().unwrap();
        r.save().unwrap();
        let path = [
            PathCmd::MoveTo(Point::new(1, 1)),
            PathCmd::LineTo(Point::new(118, 1)),
            PathCmd::LineTo(Point::new(60, 118)),
            PathCmd::Close,
        ];
        assert!(r.clip_path(&path).unwrap());
        r.draw_shadow(Rect::new(45, 37, 18, 16), 6, shadow).unwrap();
        r.restore().unwrap();
        // Unsupported transform and new opacity must not reuse the entry.
        r.save().unwrap();
        assert!(r.transform(Affine::scale(0.75, 0.75)).unwrap());
        r.draw_shadow(Rect::new(45, 37, 18, 16), 6, shadow).unwrap();
        r.restore().unwrap();
        shadow.color.a = 138;
        r.draw_shadow(Rect::new(24, 55, 18, 16), 6, shadow).unwrap();
    }

    let Some(mut full) = gpu(128, 128) else {
        return;
    };
    let Some(mut trial) = gpu(128, 128) else {
        return;
    };
    let mut cpu = cpu_twin(128, 128);
    trial.set_shadow_cache_trial(true);
    scene(&mut full);
    scene(&mut trial);
    scene(&mut cpu);
    assert_eq!(
        trial.shadow_cache_trial_hits(),
        1,
        "only the translated opaque-RGB change hits"
    );
    full.flush();
    trial.flush();
    assert_eq!(full.read(), trial.read(), "trial and established GPU path");
    let (mean, most, at) = apart(&trial, &cpu, 128, 128);
    same(most, mean, at);
    full.resize(144, 144).unwrap();
    trial.resize(144, 144).unwrap();
    scene(&mut full);
    scene(&mut trial);
    full.flush();
    trial.flush();
    // Both opacity-specific styles survive the first frame: the next scene
    // hits twice for opacity 137 and once for opacity 138.
    assert_eq!(trial.shadow_cache_trial_hits(), 4);
    assert_eq!(full.read(), trial.read(), "retained CPU runs after resize");
    trial.set_shadow_cache_trial(false);
    scene(&mut trial);
    trial.flush();
    assert_eq!(trial.shadow_cache_trial_hits(), 0);
    assert_eq!(full.read(), trial.read(), "runtime escape");
}

#[cfg(feature = "gpu-shadow-cache-trial")]
#[test]
fn regression_shadow_cache_mixed_eviction_clip_and_compositing_order() {
    use fusuma_render::Shadow;

    fn scene<R: Renderer>(
        r: &mut R,
        clip: bool,
        overlay_last: bool,
        mut after: impl FnMut(&R, usize),
    ) where
        R::Error: core::fmt::Debug,
    {
        let styles = [2, 3, 4, 5, 6].map(|blur| Shadow::drop(blur, 2, 137));
        let mut step = 0;
        let mut draw = |r: &mut R, index: usize, rect: Rect, color: Color| {
            let mut shadow = styles[index];
            shadow.color = color;
            r.draw_shadow(rect, 6, shadow).unwrap();
            after(r, step);
            step += 1;
        };
        r.clear(Color::rgb(20, 50, 70)).unwrap();
        let rect = Rect::new(44, 44, 18, 16);
        for (index, color) in [
            Color::rgba(230, 35, 40, 137),
            Color::rgba(25, 210, 80, 137),
            Color::rgba(45, 80, 235, 137),
            Color::rgba(215, 160, 20, 137),
        ]
        .into_iter()
        .enumerate()
        {
            draw(r, index, rect, color);
        }
        // Refresh A, making B the least recently used of the four resident styles.
        draw(
            r,
            0,
            Rect::new(46, 45, 18, 16),
            Color::rgba(220, 30, 180, 137),
        );
        r.save().unwrap();
        if clip {
            r.clip(Rect::new(52, 48, 8, 10)).unwrap();
        }
        // A preclipped draw must neither replay A nor alter the LRU order.
        draw(r, 0, rect, Color::rgba(20, 220, 220, 137));
        r.restore().unwrap();
        // E evicts B; B's return evicts C; the promoted A must still hit.
        draw(r, 4, rect, Color::rgba(240, 110, 30, 137));
        draw(r, 1, rect, Color::rgba(40, 200, 80, 137));
        let overlay = |r: &mut R| {
            r.fill_rect(Rect::new(47, 46, 14, 14), 0, Color::rgba(250, 40, 20, 180))
                .unwrap();
        };
        if !overlay_last {
            overlay(r);
        }
        draw(
            r,
            0,
            Rect::new(45, 46, 18, 16),
            Color::rgba(30, 70, 235, 137),
        );
        if overlay_last {
            overlay(r);
        }
    }

    let Some(mut baseline) = gpu(128, 128) else {
        return;
    };
    let Some(mut trial) = gpu(128, 128) else {
        return;
    };
    trial.set_shadow_cache_trial(true);
    scene(&mut baseline, true, true, |_, _| {});
    scene(&mut trial, true, true, |gpu, step| {
        assert_eq!(
            gpu.shadow_cache_trial_hits(),
            [0, 0, 0, 0, 1, 1, 1, 1, 2][step],
            "shadow step {step}"
        );
    });
    baseline.flush();
    trial.flush();
    assert_eq!(
        baseline.read(),
        trial.read(),
        "eviction, clip and draw order"
    );

    let mut cpu = cpu_twin(128, 128);
    let mut no_clip = cpu_twin(128, 128);
    let mut reverse_order = cpu_twin(128, 128);
    scene(&mut cpu, true, true, |_, _| {});
    scene(&mut no_clip, false, true, |_, _| {});
    scene(&mut reverse_order, true, false, |_, _| {});
    assert_ne!(
        apart(&cpu, &no_clip, 128, 128).1,
        0,
        "clip must affect the reference pixels"
    );
    assert_ne!(
        apart(&cpu, &reverse_order, 128, 128).1,
        0,
        "order must affect the reference pixels"
    );
    let (mean, most, at) = apart(&trial, &cpu, 128, 128);
    same(most, mean, at);
}
