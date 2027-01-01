//! W9 guard: independent path paints must remain independent, including their AA edge.
//! This is not a glyph-union implementation or a replacement for the ignored W9 test.
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, PathCmd, Point, Rect, Renderer};
use sumie::{Embedded, Frame32};

const SIDE: usize = 8;
type Cpu = Embedded<Frame32<[u32; SIDE * SIDE]>, [u32; 0]>;

// The right triangle covers pixel (1,1) fully and pixel (2,3) by exactly one half.
// All coordinates are integer device pixels; no sampled renderer output is used
// to derive the expected coverage.
const TRIANGLE: [PathCmd; 4] = [
    PathCmd::MoveTo(Point::new(1, 1)),
    PathCmd::LineTo(Point::new(5, 1)),
    PathCmd::LineTo(Point::new(1, 5)),
    PathCmd::Close,
];

// The complementary half of the same 4×4 square shares the hypotenuse.
const COMPLEMENT: [PathCmd; 4] = [
    PathCmd::MoveTo(Point::new(5, 5)),
    PathCmd::LineTo(Point::new(1, 5)),
    PathCmd::LineTo(Point::new(5, 1)),
    PathCmd::Close,
];

fn make(background: u32) -> Cpu {
    Embedded::new(Frame32::new(SIDE as u16, SIDE as u16, [background; SIDE * SIDE]).unwrap())
}

fn paint(r: &mut Cpu, clip: Rect, count: usize) {
    r.save().unwrap();
    r.clip(clip).unwrap();
    for _ in 0..count {
        r.fill_path(&TRIANGLE, Color::rgba(255, 255, 255, 128))
            .unwrap();
    }
    r.restore().unwrap();
}

#[test]
fn equal_coverage_pairs_do_not_determine_geometric_union() {
    // At (2,3), each triangle covers half the pixel. Two copies of TRIANGLE
    // have geometric union 1/2, but TRIANGLE plus COMPLEMENT has union 1.
    // Their individual raster coverage bytes are identical, so an operation
    // on those bytes alone cannot distinguish the two geometric unions.
    for path in [&TRIANGLE, &COMPLEMENT] {
        let mut r = make(0xff00_0000);
        r.fill_path(path, Color::WHITE).unwrap();
        assert_eq!(r.target().pixels()[3 * SIDE + 2], 0xff80_8080);
    }
    for second in [&TRIANGLE, &COMPLEMENT] {
        let mut r = make(0xff00_0000);
        r.fill_path(&TRIANGLE, Color::WHITE).unwrap();
        r.fill_path(second, Color::WHITE).unwrap();
        // Independent source-over paints both produce 192, even though their
        // hypothetical geometric unions would produce 128 and 255 respectively.
        assert_eq!(r.target().pixels()[3 * SIDE + 2], 0xffc0_c0c0);
    }
}

#[test]
fn separate_identical_paths_composite_twice_at_full_and_half_coverage() {
    for (background, full_once, full_twice, edge_once, edge_twice) in [
        (
            0xff00_0000,
            0xff80_8080,
            0xffc0_c0c0,
            0xff40_4040,
            0xff70_7070,
        ),
        (
            0x0000_0000,
            0x8080_8080,
            0xc0c0_c0c0,
            0x4040_4040,
            0x7070_7070,
        ),
    ] {
        for (count, full, edge) in [(1, full_once, edge_once), (2, full_twice, edge_twice)] {
            let mut whole = make(background);
            paint(&mut whole, Rect::new(0, 0, SIDE as u32, SIDE as u32), count);
            // Coverage 255 then opacity 128 gives 128; source-over again gives 192.
            assert_eq!(
                whole.target().pixels()[SIDE + 1],
                full,
                "full, count={count}"
            );
            // Half coverage rounds to 128, then 128*128/255 truncates to 64;
            // independently painting again gives round(64 + 64*191/255) = 112.
            assert_eq!(
                whole.target().pixels()[3 * SIDE + 2],
                edge,
                "edge, count={count}"
            );

            // Whole and one-column damage clips agree without changing painter order.
            let mut strips = make(background);
            for x in 0..SIDE {
                paint(&mut strips, Rect::new(x as i32, 0, 1, SIDE as u32), count);
            }
            assert_eq!(
                strips.target().pixels(),
                whole.target().pixels(),
                "count={count}"
            );
        }
    }
}

#[test]
fn separate_crossing_strokes_keep_independent_opacity() {
    let horizontal = [
        PathCmd::MoveTo(Point::new(1, 4)),
        PathCmd::LineTo(Point::new(7, 4)),
    ];
    let vertical = [
        PathCmd::MoveTo(Point::new(4, 1)),
        PathCmd::LineTo(Point::new(4, 7)),
    ];
    let mut r = make(0xff00_0000);
    let ink = Color::rgba(255, 255, 255, 128);
    r.stroke_path(&horizontal, 2, ink).unwrap();
    r.stroke_path(&vertical, 2, ink).unwrap();
    assert_eq!(r.target().pixels()[4 * SIDE + 4], 0xffc0_c0c0);
}

#[cfg(feature = "icons")]
#[test]
fn filled_icon_detail_keeps_its_order_and_knockout_color_without_heap() {
    use fusuma_icons::Icon;
    use fusuma_render::{Font, TextStyle};
    type IconCpu = Embedded<Frame32<[u32; 64 * 64]>, [u32; 0]>;
    fn make(runtime: bool) -> IconCpu {
        let r = Embedded::new(Frame32::new(64, 64, [0xff00_0000; 64 * 64]).unwrap());
        #[cfg(feature = "text")]
        let r = {
            let mut r = r;
            r.set_run_time_text(runtime);
            r
        };
        let _ = runtime;
        r
    }
    fn draw(r: &mut IconCpu, clip: Rect) {
        let mut encoded = [0; 4];
        let glyph = Icon::Info.glyph_filled().encode_utf8(&mut encoded);
        let style = TextStyle::new(48, Color::WHITE)
            .font(Font::Icons)
            .knockout(Color::rgb(200, 0, 0));
        r.save().unwrap();
        r.clip(clip).unwrap();
        r.draw_text(glyph, Point::new(4, 4), &style).unwrap();
        r.restore().unwrap();
    }
    for &runtime in if cfg!(feature = "text") {
        &[false, true][..]
    } else {
        &[false][..]
    } {
        let mut whole = make(runtime);
        draw(&mut whole, Rect::new(0, 0, 64, 64));
        assert_eq!(
            whole.target().pixels()[28 * 64 + 38],
            0xffff_ffff,
            "filled circle"
        );
        assert_eq!(
            whole.target().pixels()[32 * 64 + 28],
            0xffc8_0000,
            "line drawn after fill in knockout color"
        );
        assert_eq!(
            whole.target().pixels()[19 * 64 + 28],
            0xffc8_0000,
            "dot drawn after fill in knockout color"
        );
        let mut strips = make(runtime);
        for x in 0..64 {
            draw(&mut strips, Rect::new(x, 0, 1, 64));
        }
        assert_eq!(
            strips.target().pixels(),
            whole.target().pixels(),
            "runtime={runtime}"
        );
    }
}

#[cfg(feature = "icons")]
#[test]
fn plus_target_error_is_returned_and_original_clip_is_restored() {
    use embedded_graphics::{
        Pixel,
        geometry::{OriginDimensions, Size},
        prelude::DrawTarget,
    };
    use fusuma_icons::Icon;
    use fusuma_render::{Error, Font, TextStyle};
    use sumie::{Blend, Rgba8};

    struct Fallible {
        pixels: Frame32<[u32; 32 * 32]>,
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

    for (clip, probe) in [
        // This probe is inside the original clip but outside the first temporary partition.
        (Rect::new(4, 4, 24, 24), (23, 23)),
        // Only the junction is visible: the error occurs in the analytic blend instead.
        (Rect::new(13, 13, 1, 1), (13, 13)),
    ] {
        let target = Fallible {
            pixels: Frame32::new(32, 32, [0; 32 * 32]).unwrap(),
            fail: true,
            calls: 0,
        };
        let mut r = Embedded::new(target);
        #[cfg(feature = "text")]
        r.set_run_time_text(false);
        r.clip(clip).unwrap();
        let mut encoded = [0; 4];
        let glyph = Icon::Plus.glyph().encode_utf8(&mut encoded);
        assert!(matches!(
            r.draw_text(
                glyph,
                Point::new(2, 2),
                &TextStyle::new(24, Color::rgba(255, 255, 255, 128)).font(Font::Icons),
            ),
            Err(Error::Target(17))
        ));
        assert_eq!(r.target().calls, 1, "no fallback after a target error");
        r.target_mut().fail = false;
        r.fill_rect(Rect::new(probe.0, probe.1, 1, 1), 0, Color::WHITE)
            .unwrap();
        r.fill_rect(Rect::new(1, 1, 1, 1), 0, Color::WHITE).unwrap();
        assert_eq!(
            r.target().pixels.pixels()[probe.1 as usize * 32 + probe.0 as usize],
            0xffff_ffff
        );
        assert_eq!(r.target().pixels.pixels()[33], 0);
    }
}
