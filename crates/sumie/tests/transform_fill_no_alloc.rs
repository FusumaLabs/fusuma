//! The optional oversized affine fast path must not alter no-alloc behavior.
#![cfg(not(feature = "alloc"))]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Affine, Color, Extend, Image, Probe, Rect, Renderer};
use sumie::{Embedded, Frame};

#[test]
fn no_alloc_refuses_affine_and_keeps_caller_clip_for_fill_image() {
    let target = Frame::new(8, 8, [0u16; 64]).unwrap();
    let mut r = Embedded::new(target);
    let red = [255, 0, 0, 255];
    let image = Image::new(1, 1, &red).unwrap();
    let clip = Rect::new(2, 2, 4, 4);
    r.clip(clip).unwrap();
    assert!(!r.transform(Affine::scale(2.0, 2.0)).unwrap());
    r.fill_image(
        Rect::new(0, 0, 8, 8),
        &image,
        Rect::new(-1, -1, 1, 1),
        Extend::Repeat,
    )
    .unwrap();
    for y in 0..8 {
        for x in 0..8 {
            let expected = if clip.contains(fusuma_render::Point::new(x, y)) {
                Color::rgb(255, 0, 0)
            } else {
                Color::rgb(0, 0, 0)
            };
            assert_eq!(r.pixel(x, y), Some(expected), "({x},{y})");
        }
    }
}
