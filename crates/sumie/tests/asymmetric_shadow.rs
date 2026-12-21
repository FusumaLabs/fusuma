//! Per-corner shadow behavior and damage replay on both fixed-storage pixel formats.
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Point, Probe, Rect, Renderer, Shape, effects::Shadow};
use sumie::{Embedded, Frame, Frame32};

const W: usize = 64;
const H: usize = 64;
const BOX: Rect = Rect::new(12, 12, 40, 40);
const BG: Color = Color::WHITE;
const EMPTY: Shadow = Shadow::drop(0, 0, 0);
const RADII: [u16; 4] = [0, 8, 2, 6];

fn rgba() -> Embedded<Frame32<[u32; W * H]>, [u32; 0]> {
    Embedded::new(Frame32::new(W as u16, H as u16, [0; W * H]).unwrap())
}

fn rgb565() -> Embedded<Frame<[u16; W * H]>> {
    Embedded::new(Frame::new(W as u16, H as u16, [0; W * H]).unwrap())
}

fn deep() -> Shadow {
    Shadow {
        offset: (0, 0),
        blur: 0,
        spread: 50,
        color: Color::rgba(0, 0, 0, 180),
    }
}

fn render<R: Renderer>(r: &mut R, shape: Shape, inner: bool, clip: Rect)
where
    R::Error: core::fmt::Debug,
{
    r.clear(BG).unwrap();
    r.save().unwrap();
    r.clip(clip).unwrap();
    if inner {
        r.draw_inner_shadow(BOX, shape, deep()).unwrap();
    } else {
        r.draw_elevation(BOX, shape, deep(), EMPTY, true).unwrap();
    }
    r.restore().unwrap();
}

/// The deep unblurred cast covers the entire well; only the silhouette can distinguish these
/// samples. Each corner of an asymmetric shape must equal the corresponding corner of a uniform
/// shape with that corner's radius. This oracle uses existing uniform rendering, not shadow maths.
fn corner_reference<R: Renderer + Probe>(make: impl Fn() -> R, dark: Color)
where
    R::Error: core::fmt::Debug,
{
    let full = Rect::new(0, 0, W as u32, H as u32);
    for inner in [false, true] {
        let mut actual = make();
        render(&mut actual, Shape::Rounded(RADII), inner, full);
        // At the square corner, the well covers all 255 levels. The inner cast's
        // spread removes all light, so alpha is exactly 180; the cut outer casts no
        // shadow there. At the opposite radius-8 extreme corner, coverage is zero
        // and the deep unblurred outer cast is fully present. These pin exact
        // independently worked-out levels, not just equality with another render.
        assert_eq!(actual.pixel(12, 12), Some(if inner { dark } else { BG }));
        assert_eq!(actual.pixel(51, 12), Some(if inner { BG } else { dark }));
        for (corner, &radius) in RADII.iter().enumerate() {
            let mut reference = make();
            render(&mut reference, Shape::rounded(radius), inner, full);
            let (x0, y0) = match corner {
                0 => (12, 12),
                1 => (44, 12),
                2 => (44, 44),
                _ => (12, 44),
            };
            for y in y0..y0 + 8 {
                for x in x0..x0 + 8 {
                    assert_eq!(
                        actual.pixel(x, y),
                        reference.pixel(x, y),
                        "inner={inner} corner={corner} radius={radius} at ({x},{y})"
                    );
                }
            }
        }
    }
}

#[test]
fn regression_asymmetric_shadow_cut_and_inner_follow_each_corner_rgba() {
    // Black alpha 180 over opaque white is 255 - 180 = 75 per channel.
    corner_reference(rgba, Color::rgb(75, 75, 75));
}

#[test]
fn regression_asymmetric_shadow_cut_and_inner_follow_each_corner_rgb565() {
    // Rounded 5/6/5-bit white × 75/255 gives (9, 19, 9); bit expansion is (74,77,74).
    corner_reference(rgb565, Color::rgb(74, 77, 74));
}

/// Repainting disjoint clips must equal one full replay as radii and offsets change across frames.
fn damage_reference<R: Renderer + Probe>(make: impl Fn() -> R)
where
    R::Error: core::fmt::Debug,
{
    for radii in [RADII, [8, 0, 6, 2], [0, 0, 0, 0], [4, 4, 4, 4]] {
        for inner in [false, true] {
            let mut full = make();
            let mut strips = make();
            full.clear(BG).unwrap();
            strips.clear(BG).unwrap();
            for (r, clips) in [
                (&mut full, [Rect::new(0, 0, 64, 64), Rect::new(0, 0, 0, 0)]),
                (
                    &mut strips,
                    [Rect::new(0, 0, 31, 64), Rect::new(31, 0, 33, 64)],
                ),
            ] {
                for clip in clips {
                    r.save().unwrap();
                    r.clip(clip).unwrap();
                    let mut cast = deep();
                    cast.blur = 7;
                    cast.spread = 2;
                    cast.offset = (3, -2);
                    if inner {
                        r.draw_inner_shadow(BOX, Shape::Rounded(radii), cast)
                            .unwrap();
                    } else {
                        r.draw_elevation(BOX, Shape::Rounded(radii), cast, EMPTY, true)
                            .unwrap();
                    }
                    r.restore().unwrap();
                }
            }
            for y in 0..H as i32 {
                for x in 0..W as i32 {
                    assert_eq!(
                        full.pixel(x, y),
                        strips.pixel(x, y),
                        "{radii:?} inner={inner} ({x},{y})"
                    );
                }
            }
        }
    }
}

#[test]
fn regression_asymmetric_shadow_damage_matches_full_rgba_and_rgb565() {
    damage_reference(rgba);
    damage_reference(rgb565);
}

/// Each strip is painted on a freshly cleared, independent target, so prior strips cannot
/// mask a missing pixel or accidental draw outside the clip. Strips cross all four corners,
/// the shadow's outer halo and the straight interior; horizontal and vertical paths both run.
fn independent_clips<R: Renderer + Probe>(make: impl Fn() -> R)
where
    R::Error: core::fmt::Debug,
{
    let clips = [
        Rect::new(0, 0, 1, 64),
        Rect::new(11, 0, 3, 64),
        Rect::new(19, 0, 1, 64),
        Rect::new(45, 0, 6, 64),
        Rect::new(55, 0, 1, 64),
        Rect::new(0, 11, 64, 3),
        Rect::new(0, 19, 64, 1),
        Rect::new(0, 45, 64, 6),
        Rect::new(0, 55, 64, 1),
        Rect::new(0, 0, 0, 64),
    ];
    let cast = Shadow {
        offset: (2, -1),
        blur: 5,
        spread: 1,
        color: Color::rgba(0, 0, 0, 180),
    };
    for radii in [RADII, [8, 0, 6, 2], [0, 0, 0, 0], [4, 4, 4, 4]] {
        for inner in [false, true] {
            let draw = |r: &mut R| {
                if inner {
                    r.draw_inner_shadow(BOX, Shape::Rounded(radii), cast)
                        .unwrap();
                } else {
                    r.draw_elevation(BOX, Shape::Rounded(radii), cast, EMPTY, true)
                        .unwrap();
                }
            };
            let mut full = make();
            full.clear(BG).unwrap();
            draw(&mut full);
            for clip in clips {
                let mut strip = make();
                strip.clear(BG).unwrap();
                strip.save().unwrap();
                strip.clip(clip).unwrap();
                draw(&mut strip);
                strip.restore().unwrap();
                for y in 0..H as i32 {
                    for x in 0..W as i32 {
                        let expected = if clip.contains(Point::new(x, y)) {
                            full.pixel(x, y)
                        } else {
                            Some(BG)
                        };
                        assert_eq!(
                            strip.pixel(x, y),
                            expected,
                            "{radii:?} inner={inner} clip={clip:?} ({x},{y})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn regression_asymmetric_shadow_independent_clipped_strips_match_full() {
    independent_clips(rgba);
    independent_clips(rgb565);
}

/// The same retained target is cleared only in the conservative damage region on each frame.
/// The result must equal a new full frame, including after a corner becomes square.
fn animation_reference<R: Renderer + Probe>(make: impl Fn() -> R)
where
    R::Error: core::fmt::Debug,
{
    for inner in [false, true] {
        let mut retained = make();
        retained.clear(BG).unwrap();
        for (radii, offset) in [
            (RADII, (2, -2)),
            ([8, 0, 6, 2], (-2, 1)),
            ([0, 0, 0, 0], (0, 0)),
            ([4, 4, 4, 4], (-1, -1)),
        ] {
            let cast = Shadow {
                offset,
                blur: 3,
                spread: 1,
                color: Color::rgba(0, 0, 0, 180),
            };
            let mut fresh = make();
            fresh.clear(BG).unwrap();
            let draw = |r: &mut R| {
                if inner {
                    r.draw_inner_shadow(BOX, Shape::Rounded(radii), cast)
                        .unwrap();
                } else {
                    r.draw_elevation(BOX, Shape::Rounded(radii), cast, EMPTY, true)
                        .unwrap();
                }
            };
            draw(&mut fresh);
            for clip in [Rect::new(5, 5, 27, 54), Rect::new(32, 5, 27, 54)] {
                retained.save().unwrap();
                retained.clip(clip).unwrap();
                retained.fill_rect(clip, 0, BG).unwrap();
                draw(&mut retained);
                retained.restore().unwrap();
            }
            for y in 0..H as i32 {
                for x in 0..W as i32 {
                    assert_eq!(
                        retained.pixel(x, y),
                        fresh.pixel(x, y),
                        "frame {radii:?} offset={offset:?} inner={inner} ({x},{y})"
                    );
                }
            }
        }
    }
}

#[test]
fn regression_animated_asymmetric_shadow_partial_repaint_matches_full() {
    animation_reference(rgba);
    animation_reference(rgb565);
}
