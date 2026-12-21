//! Real text fallback through generated CBDT/sbix fonts, not the built-in monochrome bitmap font.
#![cfg(feature = "bitmap-color")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Point, Probe, Rect, Renderer, TextStyle};
use sumie::{Embedded, Frame32};

static SBIX: &[u8] = include_bytes!("fonts/bitmap_sbix.ttf");
static CBDT: &[u8] = include_bytes!("fonts/bitmap_cbdt.ttf");
// 4x4 texel regions have opaque interiors even after bilinear/transform sampling.
static BLOCK_SBIX: &[u8] = include_bytes!("fonts/blocks_sbix.ttf");
static BLOCK_CBDT: &[u8] = include_bytes!("fonts/blocks_cbdt.ttf");
static COLR: &[u8] = include_bytes!("fonts/colr_1.ttf");
static HYBRID_CBDT: &[u8] = include_bytes!("fonts/hybrid_cbdt.ttf");
static HYBRID_SBIX: &[u8] = include_bytes!("fonts/hybrid_sbix.ttf");
const W: u16 = 64;
const H: u16 = 64;

type Engine = Embedded<Frame32<Vec<u32>>, Vec<u32>>;
fn engine(font: &'static [u8]) -> Engine {
    let n = usize::from(W) * usize::from(H);
    let frame = Frame32::new(W, H, vec![0; n]).unwrap();
    let mut r = Embedded::with_layers(frame, vec![0; n]);
    r.set_run_time_text(true);
    assert!(r.add_fallback_font(font));
    r.clear(Color::WHITE).unwrap();
    r
}

fn paint(r: &mut Engine, color: Color) {
    r.draw_text("\u{f0100}", Point::new(8, 8), &TextStyle::new(32, color))
        .unwrap();
}

/// Diagnostic only: reports both fonts and every non-white output pixel without stopping at the first assertion.
#[test]
#[ignore = "ENG-13 quality-audit diagnosis; run explicitly with --nocapture"]
fn diagnose_bitmap_audit_pixels_by_font_and_target() {
    fn dump(label: &str, probe: &impl Probe) {
        let mut pixels = Vec::new();
        for y in 0..i32::from(H) {
            for x in 0..i32::from(W) {
                let c = probe.pixel(x, y).unwrap();
                if c != Color::WHITE {
                    pixels.push((x, y, c));
                }
            }
        }
        eprintln!("{label}: {} non-white pixels: {pixels:?}", pixels.len());
    }
    for (name, font) in [("CBDT", CBDT), ("sbix", SBIX)] {
        let mut rgba = engine(font);
        paint(&mut rgba, Color::BLACK);
        dump(&format!("{name} RGBA"), &rgba);
        let mut transformed = engine(font);
        assert!(
            transformed
                .transform(fusuma_render::Affine::scale(1.5, 1.5))
                .unwrap()
        );
        paint(&mut transformed, Color::BLACK);
        dump(&format!("{name} transformed RGBA"), &transformed);
        let n = usize::from(W) * usize::from(H);
        let frame = sumie::Frame::new(W, H, vec![0u16; n]).unwrap();
        let mut rgb565 = Embedded::new(frame);
        rgb565.set_run_time_text(true);
        assert!(rgb565.add_fallback_font(font));
        rgb565.clear(Color::WHITE).unwrap();
        rgb565
            .draw_text(
                "\u{f0100}",
                Point::new(8, 8),
                &TextStyle::new(32, Color::BLACK),
            )
            .unwrap();
        dump(&format!("{name} RGB565"), &rgb565);
    }
}

#[test]
fn regression_cbdt_and_sbix_fallback_draw_the_embedded_colors() {
    for font in [BLOCK_CBDT, BLOCK_SBIX] {
        let mut r = engine(font);
        paint(&mut r, Color::BLACK);
        let pixels: Vec<_> = (0..i32::from(H))
            .flat_map(|y| (0..i32::from(W)).map(move |x| (x, y)))
            .map(|(x, y)| r.pixel(x, y).unwrap())
            .collect();
        assert!(
            pixels.iter().any(|c| c.r > 200 && c.g < 30 && c.b < 30),
            "missing opaque red glyph pixel"
        );
        assert!(
            pixels.iter().any(|c| c.b > 200 && c.r < 30 && c.g < 30),
            "missing opaque blue glyph pixel"
        );
        assert!(
            pixels
                .iter()
                .any(|c| c.g > 200 && (80..=180).contains(&c.r) && (80..=180).contains(&c.b)),
            "missing half-transparent green glyph pixel"
        );
    }
}

#[test]
fn regression_original_two_by_two_strikes_blend_expected_sampled_colors() {
    // These are independently calculated from the original RGBA texels and 16->26.446 ppem
    // bilinear weights, then compared with the remote 50780629827 CPU diagnostic. Do not
    // infer that the isolated red/blue texels must remain fully opaque after interpolation.
    for (font, red, blue) in [
        (CBDT, [255u8, 53, 53], [53u8, 53, 255]),
        (SBIX, [254u8, 66, 65], [62u8, 66, 251]),
    ] {
        let mut r = engine(font);
        paint(&mut r, Color::BLACK);
        let pixels: Vec<_> = (0..i32::from(H))
            .flat_map(|y| (0..i32::from(W)).map(move |x| (x, y)))
            .map(|(x, y)| r.pixel(x, y).unwrap())
            .collect();
        for (name, expected) in [("red", red), ("blue", blue)] {
            assert!(
                pixels.iter().any(|pixel| {
                    [pixel.r, pixel.g, pixel.b]
                        .into_iter()
                        .zip(expected)
                        .all(|(actual, wanted)| actual.abs_diff(wanted) <= 1)
                }),
                "missing expected interpolated {name} sample {expected:?}"
            );
        }
    }
}

#[test]
fn regression_color_bitmap_partial_repaint_matches_full_and_ignores_text_color() {
    for font in [CBDT, SBIX] {
        let mut full = engine(font);
        paint(&mut full, Color::BLACK);
        let mut partial = engine(font);
        partial.clip(Rect::new(0, 0, 32, 64)).unwrap();
        paint(&mut partial, Color::rgba(100, 30, 200, 80));
        let mut ink = false;
        for y in 0..i32::from(H) {
            for x in 0..32 {
                let a = full.pixel(x, y).unwrap();
                assert_eq!(Some(a), partial.pixel(x, y), "partial repaint at {x},{y}");
                ink |= a != Color::WHITE;
            }
        }
        assert!(ink, "the comparison must include glyph pixels");
    }
}

#[test]
fn regression_bitmap_text_with_zero_style_alpha_is_a_no_op() {
    for font in [CBDT, SBIX] {
        let mut r = engine(font);
        paint(&mut r, Color::rgba(30, 60, 120, 0));
        for y in 0..i32::from(H) {
            for x in 0..i32::from(W) {
                assert_eq!(r.pixel(x, y), Some(Color::WHITE));
            }
        }
    }
}

#[test]
fn regression_transformed_bitmap_text_keeps_its_fallback_font_and_colors() {
    for font in [BLOCK_CBDT, BLOCK_SBIX] {
        let mut r = engine(font);
        assert!(r.transform(fusuma_render::Affine::scale(1.5, 1.5)).unwrap());
        paint(&mut r, Color::BLACK);
        let mut red = false;
        let mut blue = false;
        for y in 0..i32::from(H) {
            for x in 0..i32::from(W) {
                let c = r.pixel(x, y).unwrap();
                red |= c.r > 200 && c.g < 70 && c.b < 70;
                blue |= c.b > 200 && c.r < 70 && c.g < 70;
            }
        }
        assert!(
            red && blue,
            "transformed fallback must keep the color bitmap"
        );
    }
}

#[cfg(feature = "gpu")]
#[test]
fn regression_gpu_bitmap_color_matches_cpu_for_both_formats() {
    for font in [CBDT, SBIX] {
        let mut gpu = match sumie::gpu::Gpu::new(u32::from(W), u32::from(H)) {
            Ok(gpu) => gpu,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
                panic!("GPU required: {e}")
            }
            Err(e) => {
                eprintln!("GPU unavailable; skipped: {e}");
                return;
            }
        };
        let exact = gpu.blends_exactly() == Some(true);
        assert!(gpu.add_fallback_font(font));
        let mut cpu = engine(font);
        for (background, text) in [
            (Color::WHITE, Color::BLACK),
            (Color::rgba(30, 50, 80, 120), Color::rgba(80, 60, 120, 64)),
        ] {
            gpu.clear(background).unwrap();
            cpu.clear(background).unwrap();
            let style = TextStyle::new(32, text);
            gpu.draw_text("\u{f0100}", Point::new(8, 8), &style)
                .unwrap();
            paint(&mut cpu, text);
            let mut sum = 0u64;
            let mut max = 0u8;
            let mut ink = false;
            for y in 0..i32::from(H) {
                for x in 0..i32::from(W) {
                    let a = gpu.pixel(x, y).unwrap();
                    let b = cpu.pixel(x, y).unwrap();
                    ink |= b != background;
                    for d in [
                        a.r.abs_diff(b.r),
                        a.g.abs_diff(b.g),
                        a.b.abs_diff(b.b),
                        a.a.abs_diff(b.a),
                    ] {
                        sum += u64::from(d);
                        max = max.max(d);
                    }
                }
            }
            assert!(ink, "parity must compare rendered glyphs, not empty output");
            if exact {
                assert_eq!(max, 0);
            } else {
                assert!((sum as f64) / f64::from(u32::from(W) * u32::from(H) * 4) < 0.5);
                assert!(
                    max <= 1,
                    "glyph-local channel difference exceeds known adapter rounding: {max}"
                );
            }
        }
    }
}

/// Exercise the existing bounded GPU atlas with multiple real bitmap-mask identities and rotations.
#[cfg(feature = "gpu-profile")]
#[test]
fn regression_gpu_bitmap_atlas_rotates_without_stale_colors() {
    let mut gpu = match sumie::gpu::Gpu::new(u32::from(W), u32::from(H)) {
        Ok(gpu) => gpu,
        Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("GPU required: {e}"),
        Err(e) => {
            eprintln!("GPU unavailable; skipped: {e}");
            return;
        }
    };
    let exact = gpu.blends_exactly() == Some(true);
    gpu.keep_at_most(64);
    assert!(gpu.add_fallback_font(SBIX));
    let mut cpu = engine(SBIX);
    for _ in 0..3 {
        for size in 2..=12 {
            gpu.clear(Color::WHITE).unwrap();
            cpu.clear(Color::WHITE).unwrap();
            let style = TextStyle::new(size, Color::BLACK);
            gpu.draw_text("\u{f0100}", Point::new(8, 8), &style)
                .unwrap();
            cpu.draw_text("\u{f0100}", Point::new(8, 8), &style)
                .unwrap();
            for y in 0..i32::from(H) {
                for x in 0..i32::from(W) {
                    let a = gpu.pixel(x, y).unwrap();
                    let b = cpu.pixel(x, y).unwrap();
                    let difference = [
                        a.r.abs_diff(b.r),
                        a.g.abs_diff(b.g),
                        a.b.abs_diff(b.b),
                        a.a.abs_diff(b.a),
                    ];
                    assert!(
                        difference.iter().all(|&d| d <= u8::from(!exact)),
                        "size {size} at {x},{y}: GPU {a:?}, CPU {b:?}"
                    );
                }
            }
        }
    }
    let trace = gpu.trace();
    assert!(
        trace.glyph_atlas_misses > 0,
        "bitmap masks must reach the GPU atlas"
    );
    assert!(
        trace.atlas_rotations > 0,
        "the small GPU atlas must actually rotate"
    );
}

#[test]
fn regression_bitmap_glyphs_draw_on_rgb565() {
    for font in [BLOCK_CBDT, BLOCK_SBIX] {
        let n = usize::from(W) * usize::from(H);
        let frame = sumie::Frame::new(W, H, vec![0u16; n]).unwrap();
        let mut r = Embedded::new(frame);
        r.set_run_time_text(true);
        assert!(r.add_fallback_font(font));
        r.clear(Color::WHITE).unwrap();
        r.draw_text(
            "\u{f0100}",
            Point::new(8, 8),
            &TextStyle::new(32, Color::BLACK),
        )
        .unwrap();
        let mut red = false;
        let mut blue = false;
        for y in 0..i32::from(H) {
            for x in 0..i32::from(W) {
                let c = r.pixel(x, y).unwrap();
                red |= c.r > 200 && c.g < 30 && c.b < 30;
                blue |= c.b > 200 && c.r < 30 && c.g < 30;
            }
        }
        assert!(red && blue, "RGB565 must retain bitmap glyph colors");
    }
}

#[test]
fn regression_corrupt_png_falls_back_to_outline() {
    for source in [CBDT, SBIX] {
        let mut font = source.to_vec();
        let pos = font
            .windows(8)
            .position(|w| w == b"\x89PNG\r\n\x1a\n")
            .unwrap();
        font[pos] = 0;
        let font = Box::leak(font.into_boxed_slice());
        let mut r = engine(font);
        paint(&mut r, Color::BLACK);
        let mut ink = false;
        for y in 0..i32::from(H) {
            for x in 0..i32::from(W) {
                let p = r.pixel(x, y).unwrap();
                assert_eq!(p.r, p.g);
                assert_eq!(p.g, p.b);
                ink |= p.r < 250;
            }
        }
        assert!(ink, "invalid bitmap must fall back to the glyph outline");
    }
}

#[test]
fn regression_colr_wins_over_a_bitmap_strike_for_the_same_glyph() {
    for (hybrid, bitmap) in [(HYBRID_CBDT, CBDT), (HYBRID_SBIX, SBIX)] {
        let mut reference = engine(COLR);
        let mut candidate = engine(hybrid);
        let mut bitmap_only = engine(bitmap);
        let color = Color::rgba(100, 30, 200, 80);
        paint(&mut reference, color);
        paint(&mut candidate, color);
        paint(&mut bitmap_only, color);
        let mut differs_from_bitmap = false;
        let mut ink = false;
        for y in 0..i32::from(H) {
            for x in 0..i32::from(W) {
                let a = reference.pixel(x, y).unwrap();
                assert_eq!(Some(a), candidate.pixel(x, y), "COLR priority at {x},{y}");
                differs_from_bitmap |= Some(a) != bitmap_only.pixel(x, y);
                ink |= a != Color::WHITE;
            }
        }
        assert!(
            ink && differs_from_bitmap,
            "fixture must distinguish COLR from the bitmap"
        );
    }
}
