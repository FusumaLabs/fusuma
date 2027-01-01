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
    assert!(!actual.draw_captured_rect_shadow(
        ink,
        Color::rgba(255, 255, 255, 128),
        (4, 0),
        SHADE,
        &mut short
    ));
    assert_eq!(short, [0x1234_5678; 11]);
    let mut scratch = [0x1234_5678; 12];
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
    assert!(!actual.draw_captured_rect_shadow(
        ink,
        Color::rgba(83, 169, 240, 128),
        (4, 0),
        SHADE,
        &mut scratch
    ));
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

#[cfg(feature = "alloc")]
#[test]
fn translucent_capture_matches_padded_filter_layer_at_edges_and_overlap() {
    use fusuma_render::Filter;
    for (ink, offset, clip) in [
        (Rect::new(-4, 4, 4, 4), (6, 0), Rect::new(0, 0, 16, 12)),
        (Rect::new(17, 4, 4, 4), (-6, 0), Rect::new(0, 0, 16, 12)),
        (Rect::new(5, -4, 4, 4), (0, 6), Rect::new(0, 0, 16, 12)),
        (Rect::new(5, 13, 4, 4), (0, -6), Rect::new(0, 0, 16, 12)),
        (Rect::new(-2, -2, 6, 6), (3, 3), Rect::new(2, 1, 8, 8)),
        (Rect::new(4, 3, 6, 5), (2, -1), Rect::new(0, 0, 16, 12)),
    ] {
        for alpha in 0..=255 {
            let bg = Color::rgba(19, 34, 59, 190);
            let fg = Color::rgba(223, 190, 145, alpha);
            let shadow = Color::rgba(231, 39, 181, 143);
            let mut actual = Embedded::new(Frame32::new(16, 12, [0u32; 192]).unwrap());
            actual.clear(bg).unwrap();
            actual.clip(clip).unwrap();
            let mut scratch = [0x1234_5678; 256];
            assert!(actual.draw_captured_rect_shadow(ink, fg, offset, shadow, &mut scratch));
            let mut expected = sumie::new(48, 44).unwrap();
            expected.clear(bg).unwrap();
            expected
                .clip(Rect::new(clip.x + 16, clip.y + 16, clip.w, clip.h))
                .unwrap();
            let padded = Rect::new(ink.x + 16, ink.y + 16, ink.w, ink.h);
            assert!(
                expected
                    .push_filter_layer(
                        padded,
                        Filter::DropShadow {
                            offset,
                            sigma: 0,
                            color: shadow
                        }
                    )
                    .unwrap()
            );
            expected.fill_rect(padded, 0, fg).unwrap();
            expected.pop_layer().unwrap();
            for y in 0..12usize {
                for x in 0..16usize {
                    assert_eq!(
                        actual.framebuffer().pixels()[y * 16 + x],
                        expected.framebuffer().pixels()[(y + 16) * 48 + x + 16],
                        "ink={ink:?} alpha={alpha} at ({x},{y})"
                    );
                }
            }
        }
    }
}

#[test]
fn translucent_capture_matches_padded_rectangles_without_alloc() {
    for (ink, offset) in [
        (Rect::new(-3, 3, 3, 3), (5, 0)),
        (Rect::new(17, 3, 3, 3), (-5, 0)),
        (Rect::new(3, -3, 3, 3), (0, 5)),
        (Rect::new(3, 13, 3, 3), (0, -5)),
        (Rect::new(3, 3, 4, 4), (2, 1)),
    ] {
        for alpha in 0..=255 {
            let fg = Color::rgba(37, 173, 228, alpha);
            let mut actual = Embedded::new(Frame32::new(16, 12, [0u32; 192]).unwrap());
            actual.clear(BG).unwrap();
            let mut scratch = [0x1234_5678; 128];
            assert!(actual.draw_captured_rect_shadow(ink, fg, offset, SHADE, &mut scratch));
            let mut expected = Embedded::new(Frame32::new(48, 44, [0u32; 2112]).unwrap());
            expected.clear(BG).unwrap();
            // An opaque pure red shadow tinted by group alpha is a red solid
            // drawn at that same alpha. This uses the ordinary fill path.
            expected
                .fill_rect(
                    Rect::new(ink.x + offset.0 + 16, ink.y + offset.1 + 16, ink.w, ink.h),
                    0,
                    Color::rgba(255, 0, 0, alpha),
                )
                .unwrap();
            // The group first paints over transparent; compositing that
            // premultiplied pixel is not the same rounding as a direct fill.
            let mut group = Embedded::new(Frame32::new(48, 44, [0u32; 2112]).unwrap());
            group
                .fill_rect(Rect::new(ink.x + 16, ink.y + 16, ink.w, ink.h), 0, fg)
                .unwrap();
            for y in 0..12usize {
                for x in 0..16usize {
                    let index = (y + 16) * 48 + x + 16;
                    let src = group.framebuffer().pixels()[index];
                    let dst = expected.framebuffer().pixels()[index];
                    let keep = 255 - (src >> 24);
                    let component = |shift: u32| -> u32 {
                        let s = (src >> shift) & 255;
                        let d = (dst >> shift) & 255;
                        ((s * 255 + d * keep + 127) / 255).min(255)
                    };
                    let reference = (component(24) << 24)
                        | (component(16) << 16)
                        | (component(8) << 8)
                        | component(0);
                    assert_eq!(
                        actual.framebuffer().pixels()[y * 16 + x],
                        reference,
                        "ink={ink:?} alpha={alpha} at ({x},{y})"
                    );
                }
            }
        }
    }
}
