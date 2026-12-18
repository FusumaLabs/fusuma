//! Chip-tier RGB565 scenes and a seeded drawing test, using fixed storage throughout.
#![cfg(not(feature = "alloc"))]

use fusuma_render::{Color, PathCmd, Point, Rect, Renderer, effects::Gradient};
use sumie::{Embedded, Frame, Frame32};

const W: usize = 24;
const H: usize = 20;

type Chip = Embedded<Frame<[u16; W * H]>>;

fn chip() -> Chip {
    Embedded::new(Frame::new(W as u16, H as u16, [0; W * H]).expect("array fits the frame"))
}

// A scalar CPU reference, deliberately independent of the renderer's packing and blending.
fn packed(c: Color) -> u16 {
    (u16::from(c.r / 8) << 11) | (u16::from(c.g / 4) << 5) | u16::from(c.b / 8)
}

fn over(dst: u16, c: Color) -> u16 {
    let src = packed(c);
    let a = u32::from(c.a);
    let channel = |shift: u32, mask: u16| {
        let d = u32::from((dst >> shift) & mask);
        let s = u32::from((src >> shift) & mask);
        ((s * a + d * (255 - a) + 127) / 255) as u16
    };
    (channel(11, 31) << 11) | (channel(5, 63) << 5) | channel(0, 31)
}

fn reference(pixels: &mut [u16; W * H], clip: Rect, rect: Rect, c: Color) {
    for y in 0..H {
        for x in 0..W {
            let p = Point::new(x as i32, y as i32);
            if clip.contains(p) && rect.contains(p) {
                let at = y * W + x;
                pixels[at] = over(pixels[at], c);
            }
        }
    }
}

fn path(rect: Rect) -> [PathCmd; 5] {
    [
        PathCmd::MoveTo(Point::new(rect.x, rect.y)),
        PathCmd::LineTo(Point::new(rect.right(), rect.y)),
        PathCmd::LineTo(Point::new(rect.right(), rect.bottom())),
        PathCmd::LineTo(Point::new(rect.x, rect.bottom())),
        PathCmd::Close,
    ]
}

#[test]
fn regression_styled_strokes_work_without_a_heap() {
    use fusuma_render::{Probe, StrokeCap, StrokeJoin, StrokeStyle};
    let mut r = chip();
    let path = [
        PathCmd::MoveTo(Point::new(2, 8)),
        PathCmd::LineTo(Point::new(20, 8)),
    ];
    let style = StrokeStyle::new(2)
        .with_cap(StrokeCap::Butt)
        .with_join(StrokeJoin::Bevel)
        .with_dash(&[4, 3], 0);
    assert!(r.stroke_path_styled(&path, &style, Color::WHITE).unwrap());
    assert_eq!(r.pixel(3, 8), Some(Color::WHITE));
    assert_eq!(r.pixel(7, 8), Some(Color::BLACK));
    assert_eq!(r.pixel(10, 8), Some(Color::WHITE));
}

#[test]
fn regression_chip_stroke_caps_joins_and_noops() {
    use fusuma_render::{Probe, StrokeCap, StrokeJoin, StrokeStyle};
    let dot = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(10, 10)),
    ];
    let mut legacy = chip();
    let mut square = chip();
    let mut round = chip();
    assert!(
        legacy
            .stroke_path_styled(&dot, &StrokeStyle::new(6), Color::WHITE)
            .unwrap()
    );
    assert!(
        square
            .stroke_path_styled(
                &dot,
                &StrokeStyle::new(6).with_cap(StrokeCap::Square),
                Color::WHITE
            )
            .unwrap()
    );
    assert!(
        round
            .stroke_path_styled(
                &dot,
                &StrokeStyle::new(6).with_join(StrokeJoin::Bevel),
                Color::WHITE
            )
            .unwrap()
    );
    assert_eq!(legacy.pixel(10, 10), Some(Color::BLACK));
    assert_eq!(square.pixel(10, 10), Some(Color::WHITE));
    assert_eq!(round.pixel(10, 10), Some(Color::WHITE));
    let line = [
        PathCmd::MoveTo(Point::new(2, 8)),
        PathCmd::LineTo(Point::new(20, 8)),
    ];
    let mut centred = chip();
    assert!(
        centred
            .stroke_path_styled(
                &line,
                &StrokeStyle::new(2).with_cap(StrokeCap::Butt),
                Color::WHITE
            )
            .unwrap()
    );
    assert_eq!(centred.pixel(6, 8), Some(Color::WHITE));
    assert_ne!(centred.pixel(6, 7), Some(Color::WHITE));
    assert_ne!(centred.pixel(6, 9), Some(Color::BLACK));
    let huge = [
        PathCmd::MoveTo(Point::new(0, 8)),
        PathCmd::LineTo(Point::new(20_000, 8)),
    ];
    let dash = [1, 1];
    assert!(
        centred
            .stroke_path_styled(
                &huge,
                &StrokeStyle::new(0)
                    .with_cap(StrokeCap::Butt)
                    .with_dash(&dash, 0),
                Color::WHITE
            )
            .unwrap()
    );
    assert!(
        centred
            .stroke_path_styled(
                &huge,
                &StrokeStyle::new(3)
                    .with_cap(StrokeCap::Butt)
                    .with_dash(&dash, 0),
                Color::rgba(255, 255, 255, 0)
            )
            .unwrap()
    );
}

#[test]
fn rgb565_scene_matches_scalar_cpu_reference() {
    let mut r = chip();
    let mut expected = [0; W * H];
    let clip = Rect::new(2, 3, 17, 14);
    let ground = Color::rgb(40, 100, 170);
    let rect = Rect::new(-3, 6, 14, 8);
    let ink = Color::rgb(235, 31, 127).with_alpha(128);
    let polygon = Rect::new(8, 1, 15, 11);
    let accent = Color::rgb(12, 215, 54);
    r.clear(ground).unwrap();
    expected.fill(packed(ground));
    r.clip(clip).unwrap();
    r.fill_rect(rect, 0, ink).unwrap();
    reference(&mut expected, clip, rect, ink);
    r.fill_path(&path(polygon), accent).unwrap();
    reference(&mut expected, clip, polygon, accent);
    assert_eq!(r.target().pixels(), &expected);
}

// RGBA is opaque here: convert 0xAARRGGBB by truncating R/B to 5 bits and G to 6.
// RGB565 quantizes its inputs and each blend instead of only the final pixel, so a
// channel may differ by one 565 level after one operation (two for a faded layer).
fn render_feature<R: Renderer>(r: &mut R, case: usize) {
    r.clear(Color::rgb(40, 100, 160)).expect("clear");
    r.clip(Rect::new(2, 2, 19, 16)).expect("clip");
    let color = Color::rgba(225, 85, 45, 193);
    let curve = [
        PathCmd::MoveTo(Point::new(1, 15)),
        PathCmd::QuadTo(Point::new(5, -2), Point::new(12, 8)),
        PathCmd::CubicTo(Point::new(15, 20), Point::new(23, 0), Point::new(22, 16)),
        PathCmd::Close,
    ];
    match case {
        0 => r
            .fill_rect(Rect::new(0, 0, 23, 18), 6, color)
            .expect("rounded rectangle"),
        1 => r.fill_path(&curve, color).expect("filled curves"),
        2 => r.stroke_path(&curve, 3, color).expect("stroked curves"),
        3 => r
            .fill_gradient(
                Rect::new(0, 0, 23, 18),
                4,
                Gradient::horizontal(Color::rgb(18, 220, 73), Color::rgb(231, 15, 185)),
            )
            .expect("gradient"),
        4 => {
            assert!(r.push_layer(Rect::new(1, 1, 21, 17), 137).expect("layer"));
            r.fill_rect(Rect::new(0, 0, 23, 18), 5, color)
                .expect("layer contents");
            r.pop_layer().expect("pop layer");
        }
        _ => unreachable!(),
    }
}

#[test]
fn chip_features_follow_the_opaque_rgba_cpu_reference() {
    for case in 0..5 {
        let mut chip = Embedded::with_layers(
            Frame::new(W as u16, H as u16, [0; W * H]).expect("array fits"),
            [0u16; W * H],
        );
        let mut rgba = Embedded::with_layers(
            Frame32::new(W as u16, H as u16, [0; W * H]).expect("array fits"),
            [0u32; W * H],
        );
        render_feature(&mut chip, case);
        render_feature(&mut rgba, case);
        let mut changed = 0;
        for (i, (&a, &b)) in chip
            .target()
            .pixels()
            .iter()
            .zip(rgba.target().pixels())
            .enumerate()
        {
            assert_eq!(b >> 24, 255, "case {case}, pixel {i}: RGBA must be opaque");
            let p = Point::new((i % W) as i32, (i / W) as i32);
            if !Rect::new(2, 2, 19, 16).contains(p) {
                assert_eq!(
                    a,
                    packed(Color::rgb(40, 100, 160)),
                    "case {case}, outside clip {p:?}"
                );
            }
            let expected = (((b >> 19) & 31) << 11) | (((b >> 10) & 63) << 5) | ((b >> 3) & 31);
            let actual = u32::from(a);
            for (shift, mask) in [(11, 31), (5, 63), (0, 31)] {
                let left = (actual >> shift) & mask;
                let right = (expected >> shift) & mask;
                assert!(
                    left.abs_diff(right) <= if case == 4 { 2 } else { 1 },
                    "case {case}, pixel {i}, channel {shift}: {a:04x} vs {expected:04x} (RGBA {b:08x})"
                );
            }
            changed += usize::from(a != packed(Color::rgb(40, 100, 160)));
        }
        assert!(changed > 20, "case {case} drew too little: {changed}");
    }
}

// Reproducible fuzzing in CI without a libFuzzer dependency or a heap on the tested path.
#[test]
fn seeded_rgb565_rectangles_and_paths_match_scalar_cpu_reference() {
    let mut seed = 0x9e37_79b9_u32;
    let mut byte = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    for case in 0..8192 {
        let mut r = chip();
        let mut expected = [0; W * H];
        let bg = Color::rgb(byte(), byte(), byte());
        r.clear(bg).unwrap();
        expected.fill(packed(bg));
        let clip = Rect::new(
            i32::from(byte() % 30) - 5,
            i32::from(byte() % 26) - 5,
            u32::from(byte() % 30),
            u32::from(byte() % 26),
        );
        r.clip(clip).unwrap();
        for _ in 0..4 {
            let rect = Rect::new(
                i32::from(byte() % 34) - 8,
                i32::from(byte() % 30) - 8,
                u32::from(byte() % 25),
                u32::from(byte() % 21),
            );
            let color = Color::rgb(byte(), byte(), byte()).with_alpha(byte());
            r.fill_rect(rect, 0, color).unwrap();
            reference(&mut expected, clip, rect, color);
            let rect = Rect::new(
                i32::from(byte() % 34) - 8,
                i32::from(byte() % 30) - 8,
                u32::from(byte() % 25),
                u32::from(byte() % 21),
            );
            // Opaque paths exercise edge clipping; translucent rectangles test repeated quantization.
            let color = Color::rgb(byte(), byte(), byte());
            r.fill_path(&path(rect), color).unwrap();
            reference(&mut expected, clip, rect, color);
        }
        assert_eq!(r.target().pixels(), &expected, "seeded case {case}");
    }
}
