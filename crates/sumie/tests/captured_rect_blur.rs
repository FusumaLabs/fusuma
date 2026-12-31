//! Explicit captured rectangle blur, against the ordinary padded CPU filter layer.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Filter, Rect, Renderer};
use sumie::{Embedded, Frame32};

#[test]
fn blurred_rectangle_matches_padded_filter_at_surface_edges_and_clip() {
    const BG: Color = Color::rgba(19, 34, 59, 190);
    const FG: Color = Color::rgb(223, 190, 145);
    const SHADE: Color = Color::rgba(231, 39, 181, 143);
    for (ink, offset, clip) in [
        (Rect::new(-4, 4, 4, 4), (6, 0), Rect::new(0, 0, 16, 12)),
        (Rect::new(17, 4, 4, 4), (-6, 0), Rect::new(0, 0, 16, 12)),
        (Rect::new(5, -4, 4, 4), (0, 6), Rect::new(0, 0, 16, 12)),
        (Rect::new(5, 13, 4, 4), (0, -6), Rect::new(0, 0, 16, 12)),
        (Rect::new(-2, -2, 6, 6), (3, 3), Rect::new(2, 1, 8, 8)),
        (Rect::new(4, 3, 6, 5), (2, -1), Rect::new(0, 0, 16, 12)),
    ] {
        for sigma in [1, 3, 8, 16] {
            let mut actual = Embedded::new(Frame32::new(16, 12, [0u32; 192]).unwrap());
            actual.clear(BG).unwrap();
            actual.clip(clip).unwrap();
            let mut scratch = vec![0x1234_5678; 128 * 128];
            assert!(actual.draw_captured_rect_blurred_shadow(
                ink,
                FG,
                offset,
                sigma,
                SHADE,
                &mut scratch
            ));
            // More than the maximum kernel reach of transparent padding around the input.
            let mut expected = sumie::new(192, 192).unwrap();
            expected.clear(BG).unwrap();
            expected
                .clip(Rect::new(clip.x + 80, clip.y + 80, clip.w, clip.h))
                .unwrap();
            let padded = Rect::new(ink.x + 80, ink.y + 80, ink.w, ink.h);
            assert!(
                expected
                    .push_filter_layer(
                        padded,
                        Filter::DropShadow {
                            offset,
                            sigma,
                            color: SHADE
                        }
                    )
                    .unwrap()
            );
            expected.fill_rect(padded, 0, FG).unwrap();
            expected.pop_layer().unwrap();
            let reference = expected.framebuffer();
            for yy in 0..12usize {
                for xx in 0..16usize {
                    assert_eq!(
                        actual.framebuffer().pixels()[yy * 16 + xx],
                        reference.pixels()[(yy + 80) * 192 + xx + 80],
                        "ink={ink:?} offset={offset:?} sigma={sigma} at ({xx},{yy})"
                    );
                }
            }
        }
    }
}

#[test]
fn blurred_rectangle_rejects_small_scratch_and_invalid_sigma_atomically() {
    let mut actual = Embedded::new(Frame32::new(16, 12, [0u32; 192]).unwrap());
    actual.clear(Color::rgb(22, 33, 44)).unwrap();
    let before = actual.framebuffer().pixels().to_vec();
    let mut scratch = [0x1234_5678; 100];
    for sigma in [0, 3, 17, u32::MAX] {
        assert!(!actual.draw_captured_rect_blurred_shadow(
            Rect::new(-3, 1, 4, 4),
            Color::rgb(1, 2, 3),
            (4, 0),
            sigma,
            Color::rgb(5, 6, 7),
            &mut scratch
        ));
        assert_eq!(scratch, [0x1234_5678; 100]);
        assert_eq!(actual.framebuffer().pixels(), before);
    }
}

#[test]
fn blurred_rectangle_rejects_state_and_overflow_without_writes() {
    let mut actual = Embedded::with_layers(Frame32::new(16, 12, [0u32; 192]).unwrap(), [0u32; 384]);
    actual.clear(Color::rgb(10, 20, 30)).unwrap();
    let before = actual.framebuffer().pixels().to_vec();
    let mut scratch = [0x1234_5678; 4096];
    let fg = Color::rgb(10, 40, 90);
    let shadow = Color::rgba(100, 25, 30, 147);
    for (rect, color, sigma) in [
        (Rect::new(-2, 1, 4, 4), fg, 0),
        (Rect::new(-2, 1, 4, 4), fg, 17),
        (Rect::new(-2, 1, 4, 4), Color::rgba(10, 40, 90, 254), 2),
        (Rect::new(i32::MIN, 1, 4, 4), fg, 2),
        (Rect::new(i32::MAX - 2, 1, 4, 4), fg, 2),
        (Rect::new(0, 0, 0, 4), fg, 2),
    ] {
        assert!(!actual.draw_captured_rect_blurred_shadow(
            rect,
            color,
            (1, 0),
            sigma,
            shadow,
            &mut scratch
        ));
        assert!(scratch.iter().all(|&p| p == 0x1234_5678));
        assert_eq!(actual.framebuffer().pixels(), before);
    }
    let ink = Rect::new(-2, 1, 4, 4);
    actual.save().unwrap();
    actual.clip_rounded(Rect::new(0, 0, 16, 12), 2).unwrap();
    assert!(!actual.draw_captured_rect_blurred_shadow(ink, fg, (1, 0), 2, shadow, &mut scratch));
    actual.restore().unwrap();
    actual.save().unwrap();
    actual.translate(1, 0).unwrap();
    assert!(!actual.draw_captured_rect_blurred_shadow(ink, fg, (1, 0), 2, shadow, &mut scratch));
    actual.restore().unwrap();
    assert!(actual.push_layer(Rect::new(0, 0, 16, 12), 128).unwrap());
    assert!(!actual.draw_captured_rect_blurred_shadow(ink, fg, (1, 0), 2, shadow, &mut scratch));
    actual.pop_layer().unwrap();
    assert!(scratch.iter().all(|&p| p == 0x1234_5678));
    assert_eq!(actual.framebuffer().pixels(), before);
}

#[test]
fn blurred_rectangle_exact_plane_budget_is_atomic() {
    let mut r = Embedded::new(Frame32::new(8, 8, [0u32; 64]).unwrap());
    r.clear(Color::rgb(10, 20, 30)).unwrap();
    let before = r.framebuffer().pixels().to_vec();
    let ink = Rect::new(-2, 1, 4, 4);
    // sigma=1 has one pixel of total box-filter reach. The union of the
    // foreground and expanded offset shadow is (-2,0)..(4,6), i.e. 36 pixels.
    let mut short = [0x1234_5678; 35];
    assert!(!r.draw_captured_rect_blurred_shadow(
        ink,
        Color::rgb(60, 70, 80),
        (1, 0),
        1,
        Color::rgb(100, 30, 40),
        &mut short
    ));
    assert_eq!(short, [0x1234_5678; 35]);
    assert_eq!(r.framebuffer().pixels(), before);
    let mut exact = [0x1234_5678; 37];
    assert!(r.draw_captured_rect_blurred_shadow(
        ink,
        Color::rgb(60, 70, 80),
        (1, 0),
        1,
        Color::rgb(100, 30, 40),
        &mut exact[..36]
    ));
    assert_eq!(exact[36], 0x1234_5678);
    assert_ne!(r.framebuffer().pixels(), before);
}
