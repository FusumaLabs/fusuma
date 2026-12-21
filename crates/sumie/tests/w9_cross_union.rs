//! Independent expected-red cross-union regressions. These do not use Sumie's mask as an oracle.
#![cfg(feature = "icons")]
#![allow(clippy::unwrap_used)]

use fusuma_icons::Icon;
use fusuma_render::{Color, Font, Point, Rect, Renderer, TextStyle};
use sumie::{Embedded, Frame32};

const SIDE: usize = 32;
type Cpu = Embedded<Frame32<[u32; SIDE * SIDE]>, [u32; 0]>;

fn make(runtime: bool) -> Cpu {
    let r = Embedded::new(Frame32::new(32, 32, [0xff00_0000; SIDE * SIDE]).unwrap());
    #[cfg(feature = "text")]
    let r = {
        let mut r = r;
        r.set_run_time_text(runtime);
        r
    };
    let _ = runtime;
    r
}

fn paint(r: &mut Cpu, size: u32, at: Point, alpha: u8, clip: Rect) {
    r.save().unwrap();
    r.clip(clip).unwrap();
    let mut bytes = [0; 4];
    let glyph = Icon::Plus.glyph().encode_utf8(&mut bytes);
    r.draw_text(
        glyph,
        at,
        &TextStyle::new(size, Color::rgba(255, 255, 255, alpha)).font(Font::Icons),
    )
    .unwrap();
    r.restore().unwrap();
}

fn picture(size: u32, at: Point, alpha: u8, runtime: bool) -> [u32; SIDE * SIDE] {
    let mut r = make(runtime);
    paint(&mut r, size, at, alpha, Rect::new(0, 0, 32, 32));
    let mut pixels = [0; SIDE * SIDE];
    pixels.copy_from_slice(r.target().pixels());
    pixels
}

fn rgb(coverage: u32) -> u32 {
    0xff00_0000 | (coverage * 0x010101)
}

#[test]
fn direct_23_center_is_one_paint() {
    // The full crossing is 100% inside the union: white at alpha 128 over black.
    let pixels = picture(23, Point::new(2, 2), 128, false);
    assert_eq!(pixels[13 * SIDE + 13], rgb(128));
}

#[test]
fn direct_23_partial_junction_is_geometric_union() {
    // Width rounds to 31/16px; each bar covers 15/32 of pixel (12,12).
    // Inclusion-exclusion yields 735/1024, which rounds to 183/255. Apply opacity once.
    let union = (735u32 * 255 + 512) / 1024;
    assert_eq!(union, 183);
    assert_eq!(
        picture(23, Point::new(2, 2), 128, false)[12 * SIDE + 12],
        rgb(union * 128 / 255)
    );
}

#[test]
fn direct_24_center_is_one_paint() {
    assert_eq!(
        picture(24, Point::new(2, 2), 128, false)[13 * SIDE + 13],
        rgb(128)
    );
}

#[test]
fn direct_513_cropped_junction_is_geometric_union() {
    // Center 21.5 and width 42.75 after placement make the near edges 1/8.
    // Union area in (0,0) is 1-(1/8)^2=63/64, or 251/255 after rounding.
    let union = (63u32 * 255 + 32) / 64;
    assert_eq!(union, 251);
    let pixels = picture(513, Point::new(-235, -235), 128, false);
    assert_eq!(pixels[0], rgb(union * 128 / 255));
    for y in 0..4 {
        for x in 0..4 {
            if x != 0 || y != 0 {
                assert_eq!(pixels[y * SIDE + x], rgb(128), "({x},{y})");
            }
        }
    }
}

#[cfg(feature = "text")]
#[test]
fn cached_23_partial_junction_is_geometric_union() {
    let union = (735u32 * 255 + 512) / 1024;
    assert_eq!(
        picture(23, Point::new(2, 2), 128, true)[12 * SIDE + 12],
        rgb(union * 128 / 255)
    );
}

#[cfg(feature = "text")]
#[test]
fn cached_24_center_is_one_paint() {
    assert_eq!(
        picture(24, Point::new(2, 2), 128, true)[13 * SIDE + 13],
        rgb(128)
    );
}

#[test]
fn cap_and_arm_antialiasing_is_retained_outside_the_23_junction() {
    let opaque = picture(23, Point::new(2, 2), 255, false);
    let half = picture(23, Point::new(2, 2), 128, false);
    let mut fractional_caps = 0;
    for y in 0..SIDE {
        for x in 0..SIDE {
            if (12..=14).contains(&x) && (12..=14).contains(&y) {
                continue;
            }
            let coverage = opaque[y * SIDE + x] & 255;
            assert_eq!(half[y * SIDE + x], rgb(coverage * 128 / 255), "({x},{y})");
            if (x <= 8 || x >= 19 || y <= 8 || y >= 19) && (1..255).contains(&coverage) {
                fractional_caps += 1;
            }
        }
    }
    assert!(
        fractional_caps > 0,
        "round-cap antialiasing must be exercised"
    );
}

#[test]
fn separate_glyph_paints_still_composite_independently() {
    let mut r = make(false);
    let clip = Rect::new(0, 0, 32, 32);
    paint(&mut r, 24, Point::new(2, 2), 128, clip);
    paint(&mut r, 24, Point::new(2, 2), 128, clip);
    assert_eq!(r.target().pixels()[13 * SIDE + 13], rgb(192));
}

#[test]
fn separate_rectangle_paints_still_composite_independently() {
    let mut r = make(false);
    let ink = Color::rgba(255, 255, 255, 128);
    r.fill_rect(Rect::new(4, 12, 24, 3), 0, ink).unwrap();
    r.fill_rect(Rect::new(12, 4, 3, 24), 0, ink).unwrap();
    assert_eq!(r.target().pixels()[13 * SIDE + 13], rgb(192));
}

#[test]
fn rectangular_clip_strips_replay_the_same_frame() {
    for (size, at) in [
        (23, Point::new(2, 2)),
        (24, Point::new(2, 2)),
        (513, Point::new(-235, -235)),
    ] {
        let expected = picture(size, at, 128, false);
        for vertical in [true, false] {
            let mut r = make(false);
            for n in 0..32 {
                let clip = if vertical {
                    Rect::new(n, 0, 1, 32)
                } else {
                    Rect::new(0, n, 32, 1)
                };
                paint(&mut r, size, at, 128, clip);
            }
            assert_eq!(
                r.target().pixels(),
                &expected,
                "size={size}, vertical={vertical}"
            );
        }
    }
}

#[test]
fn oversized_513_round_cap_keeps_its_fractional_coverage() {
    // Crop the left end of the horizontal stroke, with the vertical stroke outside the frame.
    let at = Point::new(-87, -243);
    let opaque = picture(513, at, 255, false);
    let half = picture(513, at, 128, false);
    let mut fractional = 0;
    for (i, (&o, &h)) in opaque.iter().zip(&half).enumerate() {
        let coverage = o & 255;
        assert_eq!(h, rgb(coverage * 128 / 255), "pixel {i}");
        fractional += usize::from((1..255).contains(&coverage));
    }
    assert!(
        fractional > 0,
        "the cropped 513px cap must exercise antialiasing"
    );
}

#[cfg(feature = "text")]
#[test]
fn runtime_513_uses_the_same_oversized_geometric_union() {
    // Sizes above 512 currently bypass the cache, even when runtime text is enabled.
    let union = (63u32 * 255 + 32) / 64;
    assert_eq!(
        picture(513, Point::new(-235, -235), 128, true)[0],
        rgb(union * 128 / 255)
    );
}

#[cfg(feature = "alloc")]
#[test]
fn partial_junction_respects_a_half_covered_shaped_clip() {
    use fusuma_render::PathCmd;
    let mut r = make(false);
    let triangle = [
        PathCmd::MoveTo(Point::new(12, 12)),
        PathCmd::LineTo(Point::new(13, 12)),
        PathCmd::LineTo(Point::new(12, 13)),
        PathCmd::Close,
    ];
    assert!(r.clip_path(&triangle).unwrap());
    paint(&mut r, 23, Point::new(2, 2), 128, Rect::new(0, 0, 32, 32));
    // The independently derived 91-alpha junction, clipped at 128/255, rounds to 46.
    assert_eq!(
        r.target().pixels()[12 * SIDE + 12],
        rgb((91 * 128 + 127) / 255)
    );
}

#[test]
fn plus_caps_match_the_original_single_minus_stroke() {
    // Lucide Minus is the same 5..19 horizontal stroke as the first Plus path.
    // The vertical cap is the same single-stroke shape transposed.
    fn minus(size: u32, at: Point) -> [u32; SIDE * SIDE] {
        let mut r = make(false);
        let mut bytes = [0; 4];
        let glyph = Icon::Minus.glyph().encode_utf8(&mut bytes);
        r.draw_text(
            glyph,
            at,
            &TextStyle::new(size, Color::rgba(255, 255, 255, 128)).font(Font::Icons),
        )
        .unwrap();
        let mut pixels = [0; SIDE * SIDE];
        pixels.copy_from_slice(r.target().pixels());
        pixels
    }
    for (size, last) in [(23, 14), (24, 14)] {
        let at = Point::new(2, 2);
        let cross = picture(size, at, 128, false);
        let single = minus(size, at);
        for y in 0..SIDE {
            for x in 0..SIDE {
                if !(12..=last).contains(&x) {
                    assert_eq!(
                        cross[y * SIDE + x],
                        single[y * SIDE + x],
                        "horizontal size={size} ({x},{y})"
                    );
                }
                if !(12..=last).contains(&y) {
                    assert_eq!(
                        cross[y * SIDE + x],
                        single[x * SIDE + y],
                        "vertical size={size} ({x},{y})"
                    );
                }
            }
        }
    }
    // A close crop of the 513px horizontal cap does not intersect the vertical stroke.
    let at = Point::new(-87, -243);
    assert_eq!(picture(513, at, 128, false), minus(513, at));
}

#[cfg(feature = "text")]
#[test]
fn cached_cross_matches_direct_pixels_including_caps_and_clip_strips() {
    for (size, at) in [
        (23, Point::new(2, 2)),
        (24, Point::new(2, 2)),
        (512, Point::new(-234, -234)),
        (513, Point::new(-235, -235)),
    ] {
        let expected = picture(size, at, 128, false);
        assert_eq!(picture(size, at, 128, true), expected, "size={size}");
        for vertical in [true, false] {
            let mut r = make(true);
            for n in 0..32 {
                let clip = if vertical {
                    Rect::new(n, 0, 1, 32)
                } else {
                    Rect::new(0, n, 32, 1)
                };
                paint(&mut r, size, at, 128, clip);
            }
            assert_eq!(
                r.target().pixels(),
                &expected,
                "size={size} vertical={vertical}"
            );
        }
    }
}

#[test]
fn target_error_does_not_retry_the_fallback_or_change_the_clip() {
    use embedded_graphics::{
        Pixel,
        geometry::{OriginDimensions, Size},
        prelude::DrawTarget,
    };
    use fusuma_render::Error;
    use sumie::{Blend, Rgba8};
    struct Fallible {
        pixels: Frame32<[u32; SIDE * SIDE]>,
        fail: bool,
        calls: usize,
    }
    impl OriginDimensions for Fallible {
        fn size(&self) -> Size {
            self.pixels.size()
        }
    }
    impl DrawTarget for Fallible {
        type Color = Rgba8;
        type Error = u8;
        fn draw_iter<I>(&mut self, pixels: I) -> Result<(), u8>
        where
            I: IntoIterator<Item = Pixel<Rgba8>>,
        {
            self.calls += 1;
            if self.fail {
                return Err(17);
            }
            self.pixels.draw_iter(pixels).unwrap();
            Ok(())
        }
    }
    impl Blend<Rgba8> for Fallible {}
    let target = Fallible {
        pixels: Frame32::new(32, 32, [0; SIDE * SIDE]).unwrap(),
        fail: true,
        calls: 0,
    };
    let mut r: Embedded<_, [u32; 0]> = Embedded::new(target);
    #[cfg(feature = "text")]
    r.set_run_time_text(false);
    r.clip(Rect::new(13, 13, 1, 1)).unwrap();
    let mut bytes = [0; 4];
    let glyph = Icon::Plus.glyph().encode_utf8(&mut bytes);
    assert!(matches!(
        r.draw_text(
            glyph,
            Point::new(2, 2),
            &TextStyle::new(23, Color::rgba(255, 255, 255, 128)).font(Font::Icons)
        ),
        Err(Error::Target(17))
    ));
    assert_eq!(
        r.target().calls,
        1,
        "a failed paint must not trigger shape-by-shape retry"
    );
    r.target_mut().fail = false;
    r.fill_rect(Rect::new(13, 13, 1, 1), 0, Color::WHITE)
        .unwrap();
    r.fill_rect(Rect::new(1, 1, 1, 1), 0, Color::WHITE).unwrap();
    assert_eq!(r.target().pixels.pixels()[13 * SIDE + 13], 0xffff_ffff);
    assert_eq!(r.target().pixels.pixels()[SIDE + 1], 0);
}

#[test]
fn translated_plus_and_filled_plus_keep_their_existing_placement() {
    for &runtime in if cfg!(feature = "text") {
        &[false, true][..]
    } else {
        &[false][..]
    } {
        let expected = picture(23, Point::new(2, 2), 128, runtime);
        let mut r = make(runtime);
        r.translate(-10, -8).unwrap();
        paint(
            &mut r,
            23,
            Point::new(12, 10),
            128,
            Rect::new(10, 8, 32, 32),
        );
        assert_eq!(
            r.target().pixels(),
            &expected,
            "translated runtime={runtime}"
        );
        let mut r = make(runtime);
        let mut bytes = [0; 4];
        let glyph = Icon::Plus.glyph_filled().encode_utf8(&mut bytes);
        r.draw_text(
            glyph,
            Point::new(2, 2),
            &TextStyle::new(23, Color::rgba(255, 255, 255, 128)).font(Font::Icons),
        )
        .unwrap();
        assert_eq!(r.target().pixels(), &expected, "filled runtime={runtime}");
    }
}
