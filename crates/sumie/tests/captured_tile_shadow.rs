//! Opt-in isolated tile shadows: real Frame32 pixels and atomic rejection.
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Rect, Renderer};
use sumie::{Embedded, Frame32};

fn over(dst: u32, src: u32) -> u32 {
    let keep = 255 - (src >> 24);
    let c = |shift: u32| -> u32 {
        let s = (src >> shift) & 255;
        let d = (dst >> shift) & 255;
        ((s * 255 + d * keep + 127) / 255).min(255)
    };
    c(24) << 24 | c(16) << 16 | c(8) << 8 | c(0)
}

#[test]
fn isolated_tile_shadow_matches_independent_padded_scene() {
    let mut tile_surface = Embedded::new(Frame32::new(4, 3, [0u32; 12]).unwrap());
    for (x, y, color) in [
        (0, 0, Color::rgba(220, 40, 100, 160)),
        (1, 0, Color::rgba(30, 240, 80, 57)),
        (2, 1, Color::rgba(10, 70, 250, 255)),
        (3, 2, Color::rgba(250, 200, 30, 128)),
    ] {
        tile_surface
            .fill_rect(Rect::new(x, y, 1, 1), 0, color)
            .unwrap();
    }
    let tile = tile_surface.framebuffer().pixels().to_vec();
    let shadow = Color::rgba(200, 30, 140, 171);
    for (rect, offset, clip) in [
        (Rect::new(-3, 3, 4, 3), (4, 0), Rect::new(0, 0, 12, 10)),
        (Rect::new(11, 3, 4, 3), (-4, 1), Rect::new(0, 0, 12, 10)),
        (Rect::new(4, -2, 4, 3), (0, 4), Rect::new(0, 0, 12, 10)),
        (Rect::new(4, 9, 4, 3), (0, -4), Rect::new(0, 0, 12, 10)),
        (Rect::new(-2, -1, 4, 3), (3, 2), Rect::new(1, 1, 6, 5)),
        (Rect::new(4, 4, 4, 3), (1, -1), Rect::new(3, 2, 5, 6)),
    ] {
        let mut actual = Embedded::new(Frame32::new(12, 10, [0u32; 120]).unwrap());
        actual.clear(Color::rgba(35, 91, 178, 191)).unwrap();
        actual.clip(clip).unwrap();
        let background = actual.framebuffer().pixels()[0];
        let mut scratch = [0x1234_5678; 128];
        assert!(actual.draw_captured_tile_shadow(rect, &tile, offset, shadow, &mut scratch));
        // Independent, padded global-coordinate scene: sample tile directly,
        // tint its shifted alpha, then composite shadow and foreground.
        let mut padded = vec![background; 32 * 30];
        let sample = |x: i32, y: i32| -> u32 {
            let x = x - rect.x;
            let y = y - rect.y;
            if x < 0 || y < 0 || x >= 4 || y >= 3 {
                0
            } else {
                tile[y as usize * 4 + x as usize]
            }
        };
        for y in 0..10i32 {
            for x in 0..12i32 {
                if x < clip.x
                    || y < clip.y
                    || x >= clip.x + clip.w as i32
                    || y >= clip.y + clip.h as i32
                {
                    continue;
                }
                let a = sample(x - offset.0, y - offset.1) >> 24;
                let tint =
                    |c: u8| (u32::from(c) * u32::from(shadow.a) * a + 255 * 127) / (255 * 255);
                let sh =
                    tint(255) << 24 | tint(shadow.r) << 16 | tint(shadow.g) << 8 | tint(shadow.b);
                let index = (y as usize + 10) * 32 + x as usize + 10;
                padded[index] = over(over(padded[index], sh), sample(x, y));
            }
        }
        for y in 0..10usize {
            for x in 0..12usize {
                assert_eq!(
                    actual.framebuffer().pixels()[y * 12 + x],
                    padded[(y + 10) * 32 + x + 10],
                    "rect={rect:?} ({x},{y})"
                );
            }
        }
    }
}

#[test]
fn tile_rejection_does_not_modify_scratch_or_frame() {
    let mut actual = Embedded::new(Frame32::new(4, 4, [0u32; 16]).unwrap());
    actual.clear(Color::rgb(20, 40, 60)).unwrap();
    let before = actual.framebuffer().pixels().to_vec();
    let tile = [0x8040_2010; 4];
    let mut scratch = [0x1234_5678; 32];
    for (rect, pixels, offset) in [
        (Rect::new(0, 0, 2, 2), &tile[..3], (0, 0)),
        (Rect::new(0, 0, 1, 1), &tile[..], (0, 0)),
        (Rect::new(0, 0, 1, 1), &[0x0102_0000][..], (0, 0)),
        (Rect::new(i32::MAX - 1, 0, 2, 2), &tile[..], (0, 0)),
        (Rect::new(0, 0, 0, 2), &[][..], (0, 0)),
        (Rect::new(0, 0, 2, 2), &tile[..], (i32::MIN, 0)),
    ] {
        assert!(!actual.draw_captured_tile_shadow(
            rect,
            pixels,
            offset,
            Color::rgb(1, 2, 3),
            &mut scratch
        ));
        assert_eq!(actual.framebuffer().pixels(), before);
        assert_eq!(scratch, [0x1234_5678; 32]);
    }
    let mut short = [0x1234_5678; 3];
    assert!(!actual.draw_captured_tile_shadow(
        Rect::new(0, 0, 2, 2),
        &tile,
        (0, 0),
        Color::rgb(1, 2, 3),
        &mut short
    ));
    assert_eq!(short, [0x1234_5678; 3]);
    actual.clip_rounded(Rect::new(0, 0, 4, 4), 2).unwrap();
    assert!(!actual.draw_captured_tile_shadow(
        Rect::new(0, 0, 2, 2),
        &tile,
        (0, 0),
        Color::rgb(1, 2, 3),
        &mut scratch
    ));
    assert_eq!(scratch, [0x1234_5678; 32]);
    assert_eq!(actual.framebuffer().pixels(), before);
}

#[cfg(feature = "alloc")]
#[test]
fn tile_matches_actual_padded_filter_layer() {
    use fusuma_render::Filter;
    let colors = [
        Color::rgba(220, 40, 100, 160),
        Color::rgba(30, 240, 80, 57),
        Color::rgba(10, 70, 250, 255),
        Color::rgba(250, 200, 30, 128),
    ];
    let points = [(0, 0), (1, 0), (2, 1), (3, 2)];
    let mut tile_surface = Embedded::new(Frame32::new(4, 3, [0u32; 12]).unwrap());
    for (&(x, y), &color) in points.iter().zip(&colors) {
        tile_surface
            .fill_rect(Rect::new(x, y, 1, 1), 0, color)
            .unwrap();
    }
    let tile = tile_surface.framebuffer().pixels().to_vec();
    let shadow = Color::rgba(200, 30, 140, 171);
    for (rect, offset, clip) in [
        (Rect::new(-3, 3, 4, 3), (4, 0), Rect::new(0, 0, 12, 10)),
        (Rect::new(11, 3, 4, 3), (-4, 1), Rect::new(0, 0, 12, 10)),
        (Rect::new(4, -2, 4, 3), (0, 4), Rect::new(0, 0, 12, 10)),
        (Rect::new(4, 9, 4, 3), (0, -4), Rect::new(0, 0, 12, 10)),
        (Rect::new(-2, -1, 4, 3), (3, 2), Rect::new(1, 1, 6, 5)),
        (Rect::new(4, 4, 4, 3), (1, -1), Rect::new(3, 2, 5, 6)),
    ] {
        let bg = Color::rgba(35, 91, 178, 191);
        let mut actual = Embedded::new(Frame32::new(12, 10, [0u32; 120]).unwrap());
        actual.clear(bg).unwrap();
        actual.clip(clip).unwrap();
        let mut scratch = [0x1234_5678; 128];
        assert!(actual.draw_captured_tile_shadow(rect, &tile, offset, shadow, &mut scratch));
        let mut reference = sumie::new(32, 30).unwrap();
        reference.clear(bg).unwrap();
        reference
            .clip(Rect::new(clip.x + 10, clip.y + 10, clip.w, clip.h))
            .unwrap();
        let padded = Rect::new(rect.x + 10, rect.y + 10, rect.w, rect.h);
        assert!(
            reference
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
        for (&(x, y), &color) in points.iter().zip(&colors) {
            reference
                .fill_rect(Rect::new(padded.x + x, padded.y + y, 1, 1), 0, color)
                .unwrap();
        }
        reference.pop_layer().unwrap();
        for y in 0..10usize {
            for x in 0..12usize {
                assert_eq!(
                    actual.framebuffer().pixels()[y * 12 + x],
                    reference.framebuffer().pixels()[(y + 10) * 32 + x + 10],
                    "rect={rect:?} ({x},{y})"
                );
            }
        }
    }
}

#[test]
fn tile_wider_than_capture_chunk_preserves_both_rows() {
    let mut tile = [0u32; 134];
    for (i, pixel) in tile.iter_mut().enumerate() {
        let x = (i % 67) as u32;
        let y = (i / 67) as u32;
        *pixel = 0xff00_0000 | (x << 16) | ((y * 99) << 8) | (x ^ 42);
    }
    let mut actual = Embedded::new(Frame32::new(67, 2, [0u32; 134]).unwrap());
    let mut scratch = [0u32; 134];
    assert!(actual.draw_captured_tile_shadow(
        Rect::new(0, 0, 67, 2),
        &tile,
        (0, 0),
        Color::rgba(0, 0, 0, 0),
        &mut scratch,
    ));
    assert_eq!(actual.framebuffer().pixels(), tile);
}

#[test]
fn unsupported_renderer_states_reject_tile_without_writes() {
    let mut actual = Embedded::with_layers(Frame32::new(4, 4, [0u32; 16]).unwrap(), [0u32; 32]);
    actual.clear(Color::rgb(20, 40, 60)).unwrap();
    let before = actual.framebuffer().pixels().to_vec();
    let mut scratch = [0x1234_5678; 16];
    let tile = [0xff00_ff00; 4];
    actual.save().unwrap();
    actual.translate(1, 0).unwrap();
    assert!(!actual.draw_captured_tile_shadow(
        Rect::new(0, 0, 2, 2),
        &tile,
        (0, 0),
        Color::rgb(0, 0, 0),
        &mut scratch
    ));
    actual.restore().unwrap();
    assert!(actual.push_layer(Rect::new(0, 0, 4, 4), 128).unwrap());
    assert!(!actual.draw_captured_tile_shadow(
        Rect::new(0, 0, 2, 2),
        &tile,
        (0, 0),
        Color::rgb(0, 0, 0),
        &mut scratch
    ));
    actual.pop_layer().unwrap();
    actual.clip(Rect::new(0, 0, 0, 0)).unwrap();
    assert!(!actual.draw_captured_tile_shadow(
        Rect::new(0, 0, 2, 2),
        &tile,
        (0, 0),
        Color::rgb(0, 0, 0),
        &mut scratch
    ));
    assert_eq!(scratch, [0x1234_5678; 16]);
    assert_eq!(actual.framebuffer().pixels(), before);
}
