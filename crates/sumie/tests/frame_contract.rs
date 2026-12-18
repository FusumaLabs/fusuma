//! Public framebuffer and fallback blending contracts at row boundaries.

use embedded_graphics::{
    Pixel,
    geometry::Point,
    pixelcolor::{Rgb565, RgbColor},
    prelude::DrawTarget,
};
use sumie::{Blend, Frame};

#[derive(Default)]
struct Recording {
    calls: usize,
    len: [usize; 2],
    x: [i32; 2],
}

impl Blend for Recording {
    fn blend_row(&mut self, x: i32, _y: i32, alpha: &[u8], _color: Rgb565) -> bool {
        self.x[self.calls] = x;
        self.len[self.calls] = alpha.len();
        self.calls += 1;
        true
    }
}

#[test]
fn default_blend_span_sends_every_chunk_and_default_read_refuses() {
    let mut target = Recording::default();
    assert!(target.blend_span(3, 0, 100, 128, Rgb565::RED));
    assert_eq!(target.calls, 2);
    assert_eq!(target.x, [3, 67]);
    assert_eq!(target.len, [64, 36]);
    let mut pixel = [0u16; 1];
    assert!(!target.read_row(0, 0, &mut pixel));
}

#[test]
fn pixels_at_the_right_edge_do_not_wrap_into_the_next_row() {
    let mut target = Frame::new(2, 2, [0u16; 4]).expect("array fits");
    target
        .draw_iter([
            Pixel(Point::new(1, 0), Rgb565::RED),
            Pixel(Point::new(2, 0), Rgb565::GREEN),
        ])
        .unwrap();
    assert_eq!(target.pixels(), &[0, 0xf800, 0, 0]);
}
