//! Explicit CPU capture pilot; ordinary filter-layer routing is unchanged.
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Rect, Renderer};
use sumie::{Embedded, Frame32};

const BG: Color = Color::rgb(10, 20, 30);
const FORE: Color = Color::rgb(255, 255, 255);
const SHADE: Color = Color::rgb(255, 0, 0);

#[test]
fn captured_rectangle_matches_padded_direct_scene_on_every_surface_edge() {
    for (ink, offset, clip, shadow) in [
        (
            Rect::new(-4, 4, 2, 2),
            (7, 0),
            Rect::new(0, 0, 16, 12),
            SHADE,
        ),
        (
            Rect::new(18, 4, 2, 2),
            (-7, 0),
            Rect::new(0, 0, 16, 12),
            SHADE,
        ),
        (
            Rect::new(5, -4, 2, 2),
            (0, 7),
            Rect::new(0, 0, 16, 12),
            SHADE,
        ),
        (
            Rect::new(5, 14, 2, 2),
            (0, -7),
            Rect::new(0, 0, 16, 12),
            SHADE,
        ),
        (
            Rect::new(-2, -2, 4, 4),
            (3, 3),
            Rect::new(2, 2, 3, 3),
            SHADE,
        ),
        (
            Rect::new(3, 3, 4, 4),
            (2, 1),
            Rect::new(0, 0, 16, 12),
            Color::rgba(100, 20, 200, 130),
        ),
    ] {
        let mut actual = Embedded::new(Frame32::new(16, 12, [0u32; 192]).unwrap());
        actual.clear(BG).unwrap();
        actual.clip(clip).unwrap();
        let mut scratch = [0x1234_5678; 256];
        assert!(actual.draw_captured_rect_shadow(ink, FORE, offset, shadow, &mut scratch));

        // Independent expected picture, drawn directly with ordinary renderer
        // rectangles on a larger surface; no capture/filter helper is used.
        let mut expected = Embedded::new(Frame32::new(48, 44, [0u32; 2112]).unwrap());
        expected.clear(BG).unwrap();
        expected
            .clip(Rect::new(clip.x + 16, clip.y + 16, clip.w, clip.h))
            .unwrap();
        expected
            .fill_rect(
                Rect::new(ink.x + offset.0 + 16, ink.y + offset.1 + 16, ink.w, ink.h),
                0,
                shadow,
            )
            .unwrap();
        expected
            .fill_rect(Rect::new(ink.x + 16, ink.y + 16, ink.w, ink.h), 0, FORE)
            .unwrap();
        for y in 0..12usize {
            for x in 0..16usize {
                assert_eq!(
                    actual.framebuffer().pixels()[y * 16 + x],
                    expected.framebuffer().pixels()[(y + 16) * 48 + x + 16],
                    "ink={ink:?} ({x},{y})"
                );
            }
        }
    }
}

#[test]
fn capture_rejects_unsupported_state_and_short_scratch_without_any_write() {
    let ink = Rect::new(-2, 1, 2, 2);
    let mut actual = Embedded::new(Frame32::new(4, 4, [0u32; 16]).unwrap());
    actual.clear(BG).unwrap();
    let before = actual.framebuffer().pixels().to_vec();
    let mut short = [0x1234_5678; 11];
    assert!(!actual.draw_captured_rect_shadow(ink, FORE, (4, 0), SHADE, &mut short));
    assert_eq!(short, [0x1234_5678; 11]);
    assert_eq!(actual.framebuffer().pixels(), before);
    let mut scratch = [0x1234_5678; 12];
    assert!(!actual.draw_captured_rect_shadow(
        ink,
        Color::rgba(255, 255, 255, 128),
        (4, 0),
        SHADE,
        &mut scratch
    ));
    assert_eq!(scratch, [0x1234_5678; 12]);
    actual.translate(1, 0).unwrap();
    assert!(!actual.draw_captured_rect_shadow(ink, FORE, (4, 0), SHADE, &mut scratch));
    assert_eq!(scratch, [0x1234_5678; 12]);
    assert_eq!(actual.framebuffer().pixels(), before);
}

#[test]
fn capture_rejects_rounded_clips_open_layers_and_empty_output_atomically() {
    let ink = Rect::new(-2, 1, 2, 2);
    let mut actual = Embedded::with_layers(Frame32::new(4, 4, [0u32; 16]).unwrap(), [0u32; 32]);
    actual.clear(BG).unwrap();
    let before = actual.framebuffer().pixels().to_vec();
    let mut scratch = [0x1234_5678; 12];
    actual.save().unwrap();
    actual.clip_rounded(Rect::new(0, 0, 4, 4), 2).unwrap();
    assert!(!actual.draw_captured_rect_shadow(ink, FORE, (4, 0), SHADE, &mut scratch));
    assert_eq!(scratch, [0x1234_5678; 12]);
    assert_eq!(actual.framebuffer().pixels(), before);
    actual.restore().unwrap();
    assert!(actual.push_layer(Rect::new(0, 0, 4, 4), 128).unwrap());
    let layer_before = actual.framebuffer().pixels().to_vec();
    assert!(!actual.draw_captured_rect_shadow(ink, FORE, (4, 0), SHADE, &mut scratch));
    assert_eq!(scratch, [0x1234_5678; 12]);
    assert_eq!(actual.framebuffer().pixels(), layer_before);
    actual.pop_layer().unwrap();
    actual.clip(Rect::new(0, 0, 0, 0)).unwrap();
    assert!(!actual.draw_captured_rect_shadow(ink, FORE, (4, 0), SHADE, &mut scratch));
    assert_eq!(scratch, [0x1234_5678; 12]);
    assert_eq!(actual.framebuffer().pixels(), before);
}

#[test]
fn capture_rejects_coordinate_overflow_and_empty_ink_without_writes() {
    let mut actual = Embedded::new(Frame32::new(4, 4, [0u32; 16]).unwrap());
    actual.clear(BG).unwrap();
    let before = actual.framebuffer().pixels().to_vec();
    let mut scratch = [0x1234_5678; 64];
    for (rect, offset) in [
        (Rect::new(i32::MIN, 1, 2, 2), (-1, 0)),
        (Rect::new(i32::MAX - 1, 1, 2, 2), (0, 0)),
        (Rect::new(0, 0, 0, 2), (0, 0)),
    ] {
        assert!(!actual.draw_captured_rect_shadow(rect, FORE, offset, SHADE, &mut scratch));
        assert_eq!(scratch, [0x1234_5678; 64]);
        assert_eq!(actual.framebuffer().pixels(), before);
    }
}
