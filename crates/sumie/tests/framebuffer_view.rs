//! Borrowed CPU framebuffer views work with fixed storage and both pixel formats.
#![allow(clippy::unwrap_used)]

use embedded_graphics::pixelcolor::Rgb565;
use fusuma_render::{Color, Rect, Renderer};
use sumie::{Embedded, Frame, Frame32, FrameView, Rgba8};

fn rgb565_format(_: &FrameView<'_, Rgb565>) {}
fn rgba_format(_: &FrameView<'_, Rgba8>) {}

#[test]
fn rgb565_view_borrows_fixed_storage_and_tracks_drawing() {
    let mut r = Embedded::new(Frame::new(3, 2, [0u16; 6]).unwrap());
    r.fill_rect(Rect::new(1, 0, 1, 1), 0, Color::rgb(0, 255, 0))
        .unwrap();
    {
        let view = r.framebuffer();
        rgb565_format(&view);
        assert_eq!((view.width(), view.height()), (3, 2));
        assert_eq!(view.pixels(), &[0, 0x07e0, 0, 0, 0, 0]);
        assert!(core::ptr::eq(
            view.pixels().as_ptr(),
            r.target().pixels().as_ptr()
        ));
    }
    r.fill_rect(Rect::new(2, 1, 1, 1), 0, Color::WHITE).unwrap();
    assert_eq!(r.framebuffer().pixels(), &[0, 0x07e0, 0, 0, 0, 0xffff]);
}

#[test]
fn rgba_view_exposes_premultiplied_words_not_straight_rgba() {
    let mut r = Embedded::new(Frame32::new(2, 1, [0u32; 2]).unwrap());
    r.fill_rect(Rect::new(0, 0, 1, 1), 0, Color::rgba(255, 0, 0, 128))
        .unwrap();
    let view = r.framebuffer();
    rgba_format(&view);
    assert_eq!((view.width(), view.height()), (2, 1));
    assert_eq!(view.pixels(), &[0x8080_0000, 0]);
    assert!(core::ptr::eq(
        view.pixels().as_ptr(),
        r.target().pixels().as_ptr()
    ));
}
