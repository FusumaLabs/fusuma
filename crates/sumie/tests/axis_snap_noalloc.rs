//! No-allocation device-aligned stroke fallback.
#![allow(clippy::unwrap_used)]
#![cfg(not(feature = "alloc"))]
use fusuma_render::{Color, PathCmd, Point, Probe, Renderer};

#[test]
fn noalloc_declines_without_changing_legacy_pixels() {
    let mut actual = sumie::Embedded::new(sumie::Frame32::new(32, 32, [0_u32; 32 * 32]).unwrap());
    let mut expected = sumie::Embedded::new(sumie::Frame32::new(32, 32, [0_u32; 32 * 32]).unwrap());
    actual.clear(Color::BLACK).unwrap();
    expected.clear(Color::BLACK).unwrap();
    let a = Point::new(5, 10);
    let b = Point::new(25, 10);
    assert!(
        !actual
            .try_stroke_axis_pixel_aligned(a, b, 4, Color::WHITE)
            .unwrap()
    );
    let path = [PathCmd::MoveTo(a), PathCmd::LineTo(b)];
    actual.stroke_path(&path, 4, Color::WHITE).unwrap();
    expected.stroke_path(&path, 4, Color::WHITE).unwrap();
    for y in 0..32 {
        for x in 0..32 {
            assert_eq!(actual.pixel(x, y), expected.pixel(x, y));
        }
    }
}
