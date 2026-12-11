#![no_main]
//! `sumie`'s CPU filler on its own (`docs/plans/SUMIE.md`, S2): random paths and strokes of any size, filled and stroked
//! on RGBA8 under a random clip and translation. Nothing panics, nothing is written outside the clip, every pixel stays
//! premultiplied, and white on black stays grey (one coverage for every channel).

use fusuma_render::{Color, Dash, PathCmd, Point, Probe, Rect, Renderer};
use libfuzzer_sys::fuzz_target;
use sumie::{Embedded, Frame32};

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u8(&mut self) -> u8 {
        let (&b, rest) = self.0.split_first().unwrap_or((&0, &[]));
        self.0 = rest;
        b
    }
    /// Mostly on the frame, sometimes far off or at the ends of `i32`.
    fn i32(&mut self) -> i32 {
        match self.u8() % 10 {
            0 => i32::MIN + i32::from(self.u8()),
            1 => i32::MAX - i32::from(self.u8()),
            2 => i32::from(self.u8()) * 4000 - 500_000,
            _ => i32::from(self.u8()) - 40,
        }
    }
    fn point(&mut self) -> Point {
        Point::new(self.i32(), self.i32())
    }
}

const W: u16 = 96;
const H: u16 = 72;

fuzz_target!(|data: &[u8]| {
    let mut b = Bytes(data);
    let mut r = Embedded::new(Frame32::new(W, H, vec![0u32; usize::from(W) * usize::from(H)]).unwrap());
    r.clear(Color::BLACK).unwrap();
    let clip = Rect::new(
        i32::from(b.u8() % 40),
        i32::from(b.u8() % 30),
        u32::from(b.u8() % 90),
        u32::from(b.u8() % 70),
    );
    r.clip(clip).unwrap();
    let (tx, ty) = (i32::from(b.u8()) - 128, i32::from(b.u8()) - 128);
    r.translate(tx, ty).unwrap();
    for _ in 0..6 {
        let mut path = Vec::new();
        for _ in 0..(b.u8() % 24) {
            path.push(match b.u8() % 6 {
                0 => PathCmd::MoveTo(b.point()),
                1 | 2 => PathCmd::LineTo(b.point()),
                3 => PathCmd::QuadTo(b.point(), b.point()),
                4 => PathCmd::CubicTo(b.point(), b.point(), b.point()),
                _ => PathCmd::Close,
            });
        }
        let width = u32::from(b.u8() % 40);
        let white = Color::WHITE;
        match b.u8() % 3 {
            0 => drop(r.fill_path(&path, white)),
            1 => drop(r.stroke_path(&path, width, white)),
            _ => drop(r.stroke_path_dashed(&path, width, Dash::new(u32::from(b.u8() % 20), u32::from(b.u8() % 20)), white)),
        }
    }
    for y in 0..i32::from(H) {
        for x in 0..i32::from(W) {
            let c = r.pixel(x, y).unwrap();
            assert!(c.r == c.g && c.g == c.b, "one coverage for every channel at {x},{y}: {c:?}");
            let inside = x >= clip.x && y >= clip.y && x < clip.right() && y < clip.bottom();
            if !inside {
                assert_eq!(c, Color::BLACK, "written outside the clip at {x},{y}");
            }
        }
    }
});
