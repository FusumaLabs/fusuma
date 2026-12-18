#![no_main]
//! Chip RGB565 drawing with fixed storage: nothing outside the initial clip may change.

use fusuma_render::{Color, PathCmd, Point, Rect, Renderer, effects::Gradient};
use libfuzzer_sys::fuzz_target;
use sumie::{Embedded, Frame};

struct Bytes<'a>(&'a [u8]);
impl Bytes<'_> {
    fn byte(&mut self) -> u8 {
        let (&first, rest) = self.0.split_first().unwrap_or((&0, &[]));
        self.0 = rest;
        first
    }
    fn point(&mut self) -> Point {
        Point::new(
            i32::from(self.byte() % 72) - 24,
            i32::from(self.byte() % 64) - 24,
        )
    }
    fn rect(&mut self) -> Rect {
        let p = self.point();
        Rect::new(
            p.x,
            p.y,
            u32::from(self.byte() % 48),
            u32::from(self.byte() % 40),
        )
    }
    fn color(&mut self) -> Color {
        Color::rgba(self.byte(), self.byte(), self.byte(), self.byte())
    }
}

const W: usize = 32;
const H: usize = 24;

fuzz_target!(|data: &[u8]| {
    let mut b = Bytes(data);
    let mut r = Embedded::with_layers(
        Frame::new(W as u16, H as u16, [0u16; W * H]).unwrap(),
        [0u16; W * H],
    );
    r.clear(Color::BLACK).unwrap();
    let clip = Rect::new(4, 3, 24, 18);
    r.clip(clip).unwrap();
    for _ in 0..32 {
        let op = b.byte() % 7;
        let area = b.rect();
        let color = b.color();
        match op {
            0 => {
                let _ = r.fill_rect(area, u32::from(b.byte() % 20), color);
            }
            1 => {
                let _ = r.fill_gradient(
                    area,
                    u32::from(b.byte() % 20),
                    Gradient::horizontal(color, b.color()),
                );
            }
            2 | 3 => {
                let path = [
                    PathCmd::MoveTo(b.point()),
                    PathCmd::QuadTo(b.point(), b.point()),
                    PathCmd::CubicTo(b.point(), b.point(), b.point()),
                    PathCmd::Close,
                ];
                if op == 2 {
                    let _ = r.fill_path(&path, color);
                } else {
                    let _ = r.stroke_path(&path, u32::from(b.byte() % 12), color);
                }
            }
            4 => {
                if r.save().is_ok() {
                    let _ = r.clip_rounded(area, u32::from(b.byte() % 20));
                    let _ = r.fill_rect(b.rect(), u32::from(b.byte() % 20), color);
                    let _ = r.restore();
                }
            }
            5 => {
                if r.push_layer(area, b.byte()).is_ok() {
                    let _ = r.fill_rect(b.rect(), u32::from(b.byte() % 20), color);
                    let _ = r.pop_layer();
                }
            }
            _ => {
                let _ = r.fill_rect(area, 0, color);
            }
        }
    }
    for (i, &pixel) in r.target().pixels().iter().enumerate() {
        let p = Point::new((i % W) as i32, (i / W) as i32);
        if !clip.contains(p) {
            assert_eq!(pixel, 0, "pixel {p:?} escaped {clip:?}");
        }
    }
});
