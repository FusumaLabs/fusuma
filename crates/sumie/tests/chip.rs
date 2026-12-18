//! Chip-tier RGB565 scenes and a seeded drawing test, using fixed storage throughout.
#![cfg(not(feature = "alloc"))]

use fusuma_render::{Color, PathCmd, Point, Rect, Renderer};
use sumie::{Embedded, Frame};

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

// Reproducible fuzzing in CI without a libFuzzer dependency or a heap on the tested path.
#[test]
fn seeded_rgb565_rectangles_and_paths_match_scalar_cpu_reference() {
    let mut seed = 0x9e37_79b9_u32;
    let mut byte = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    for case in 0..512 {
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
