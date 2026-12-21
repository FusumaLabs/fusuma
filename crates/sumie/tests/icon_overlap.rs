//! W9: characterize a Lucide Plus as a single icon glyph versus independently painted SVG paths.
#![cfg(feature = "icons")]
#![allow(clippy::unwrap_used)]

use fusuma_icons::Icon;
use fusuma_render::{Color, Font, Point, Rect, Renderer, TextStyle};
use sumie::{Embedded, Frame32};

type Cpu = Embedded<Frame32<Vec<u32>>, [u32; 0]>;

fn make(bg: u32, runtime: bool) -> Cpu {
    let r = Embedded::new(Frame32::new(32, 32, vec![bg; 1024]).unwrap());
    #[cfg(feature = "text")]
    let r = {
        let mut r = r;
        r.set_run_time_text(runtime);
        r
    };
    let _ = runtime;
    r
}

fn paint(r: &mut Cpu, clip: Rect, rounded: bool, color: Color) {
    r.save().unwrap();
    r.clip(clip).unwrap();
    if rounded {
        r.clip_rounded(Rect::new(3, 3, 22, 22), 6).unwrap();
    }
    let glyph = Icon::Plus.glyph().to_string();
    r.draw_text(
        &glyph,
        Point::new(2, 2),
        &TextStyle::new(24, color).font(Font::Icons),
    )
    .unwrap();
    r.restore().unwrap();
}

#[test]
fn regression_icon_overlap_glyph_and_per_path_have_distinct_reference_pixels() {
    use fusuma_icons::{Cmd, Pt, STROKE, UNIT};
    let shapes: Vec<_> = Icon::Plus.shapes().unwrap().collect();
    assert_eq!(STROKE, 2 * UNIT);
    assert_eq!(shapes.len(), 2);
    assert!(shapes.iter().all(|s| !s.filled && !s.is_closed()));
    let p = |x, y| Pt {
        x: x * UNIT,
        y: y * UNIT,
    };
    assert_eq!(
        shapes[0].clone().collect::<Vec<_>>(),
        [Cmd::Move(p(5, 12)), Cmd::Line(p(19, 12))]
    );
    assert_eq!(
        shapes[1].clone().collect::<Vec<_>>(),
        [Cmd::Move(p(12, 5)), Cmd::Line(p(12, 19))]
    );
    // Plus is two 2px-wide SVG paths. At 24px, (9,13) is in only the horizontal path;
    // (13,13) is fully in both. Source white at alpha 128 over opaque channel d is
    // round((255*128+d*127)/255). Repeating source-over uses the first answer as d.
    // For opaque black: once=128, twice=192. For RGB (20,40,60): once=(138,148,158),
    // twice=(197,202,207). Transparent input additionally distinguishes alpha 128 from 192.
    // These are independent integer calculations, not colors sampled from either renderer.
    for (bg, once, _twice) in [
        (0xff00_0000, 0xff80_8080, 0xffc0_c0c0u32),
        (0xff14_283c, 0xff8a_949e, 0xffc5_cacf),
        (0x0000_0000, 0x8080_8080, 0xc0c0_c0c0),
        (0x800a_141e, 0xc085_8a8f, 0xe0c2_c5c7),
    ] {
        let mut path = make(bg, false);
        paint(
            &mut path,
            Rect::new(0, 0, 32, 32),
            false,
            Color::rgba(255, 255, 255, 128),
        );
        assert_eq!(path.target().pixels()[13 * 32 + 9], once, "arm {bg:08x}");
        // The Plus glyph is composited once; separate path calls remain separate paints.
        assert_eq!(
            path.target().pixels()[13 * 32 + 13],
            once,
            "overlap {bg:08x}"
        );
        #[cfg(feature = "text")]
        {
            let mut glyph = make(bg, true);
            paint(
                &mut glyph,
                Rect::new(0, 0, 32, 32),
                false,
                Color::rgba(255, 255, 255, 128),
            );
            assert_eq!(
                glyph.target().pixels()[13 * 32 + 9],
                once,
                "glyph arm {bg:08x}"
            );
            assert_eq!(
                glyph.target().pixels()[13 * 32 + 13],
                once,
                "glyph overlap {bg:08x}"
            );
        }
    }
}

#[test]
fn regression_icon_overlap_clips_and_damage_replay_are_stable_per_mode() {
    let modes: &[bool] = if cfg!(feature = "text") {
        &[false, true]
    } else {
        &[false]
    };
    let bg = 0xff14_283c;
    let color = Color::rgba(255, 255, 255, 128);
    for &runtime in modes {
        for rounded in [false, true] {
            let mut whole = make(bg, runtime);
            paint(&mut whole, Rect::new(0, 0, 32, 32), rounded, color);
            assert_ne!(whole.target().pixels()[13 * 32 + 13], bg);
            for vertical in [true, false] {
                let mut parts = make(bg, runtime);
                for n in 0..32 {
                    let clip = if vertical {
                        Rect::new(n, 0, 1, 32)
                    } else {
                        Rect::new(0, n, 32, 1)
                    };
                    paint(&mut parts, clip, rounded, color);
                }
                assert_eq!(
                    parts.target().pixels(),
                    whole.target().pixels(),
                    "runtime={runtime} rounded={rounded} vertical={vertical}"
                );
            }
            // Change the old (opaque) icon to the translucent icon in its full damaged bounds.
            let mut damaged = make(bg, runtime);
            paint(&mut damaged, Rect::new(0, 0, 32, 32), rounded, Color::WHITE);
            damaged.save().unwrap();
            damaged.clip(Rect::new(0, 0, 30, 30)).unwrap();
            damaged
                .fill_rect(Rect::new(0, 0, 32, 32), 0, Color::rgb(20, 40, 60))
                .unwrap();
            damaged.restore().unwrap();
            paint(&mut damaged, Rect::new(0, 0, 30, 30), rounded, color);
            assert_eq!(
                damaged.target().pixels(),
                whole.target().pixels(),
                "changed damage runtime={runtime} rounded={rounded}"
            );
        }
    }
}

#[cfg(feature = "text")]
#[test]
fn regression_icon_overlap_matches_font_oracle_at_arm_and_crossing() {
    use fusuma_render::Probe;
    let glyph = Icon::Plus.glyph().to_string();
    let style = TextStyle::new(24, Color::rgba(255, 255, 255, 128)).font(Font::Icons);
    let mut oracle = vello_oracle::new(32, 32).unwrap();
    oracle.clear(Color::BLACK).unwrap();
    oracle.draw_text(&glyph, Point::new(2, 2), &style).unwrap();
    // The font oracle draws one glyph, so independently calculated source-over is 128 in both places.
    let expected = Color::rgb(128, 128, 128);
    assert_eq!(oracle.pixel(9, 14), Some(expected), "oracle arm");
    assert_eq!(oracle.pixel(13, 13), Some(expected), "oracle intersection");
    assert_eq!(oracle.pixel(14, 14), Some(expected), "oracle interior");
    // As two independently painted SVG-like paths (not one glyph), the same oracle source-overs twice.
    // Its current path raster/composite gives 191, one below the independently rounded 192.
    let mut separate = vello_oracle::new(32, 32).unwrap();
    separate.clear(Color::BLACK).unwrap();
    let h = [
        fusuma_render::PathCmd::MoveTo(Point::new(7, 14)),
        fusuma_render::PathCmd::LineTo(Point::new(21, 14)),
    ];
    let v = [
        fusuma_render::PathCmd::MoveTo(Point::new(14, 7)),
        fusuma_render::PathCmd::LineTo(Point::new(14, 21)),
    ];
    separate.stroke_path(&h, 2, style.color).unwrap();
    separate.stroke_path(&v, 2, style.color).unwrap();
    assert_eq!(
        separate.pixel(14, 14),
        Some(Color::rgb(191, 191, 191)),
        "two oracle paths"
    );
    let mut mask = make(0xff00_0000, true);
    paint(&mut mask, Rect::new(0, 0, 32, 32), false, style.color);
    assert_eq!(mask.pixel(9, 14), Some(expected));
    assert_eq!(mask.pixel(13, 13), Some(expected));
    let mut paths = make(0xff00_0000, false);
    paint(&mut paths, Rect::new(0, 0, 32, 32), false, style.color);
    // The no-runtime Plus glyph now agrees at the fully covered crossing.
    assert_eq!(paths.pixel(13, 13), Some(expected));
    // Record whole-frame deviations as diagnostics, not a newly invented oracle tolerance:
    // the font and shape rasterizers have independently different edge coverage.
    for size in [512, 513] {
        let mut large = vello_oracle::new(520, 520).unwrap();
        large.clear(Color::BLACK).unwrap();
        large
            .draw_text(
                &glyph,
                Point::new(2, 2),
                &TextStyle::new(size, style.color).font(Font::Icons),
            )
            .unwrap();
        let mid = 2 + i32::try_from(size / 2).unwrap();
        assert_eq!(large.pixel(mid, mid), Some(expected), "oracle size={size}");
    }
    for (name, image) in [("mask", &mask), ("paths", &paths)] {
        let (mut sum, mut max, mut changed) = (0u64, 0u8, 0usize);
        for y in 0..32 {
            for x in 0..32 {
                let a = image.pixel(x, y).unwrap();
                let b = oracle.pixel(x, y).unwrap();
                let delta = a.r.abs_diff(b.r);
                sum += u64::from(delta);
                max = max.max(delta);
                changed += usize::from(delta != 0);
            }
        }
        eprintln!(
            "{name} vs font oracle: red mean {:.4}, max {max}, changed pixels {changed}",
            f64::from(u32::try_from(sum).unwrap()) / 1024.0
        );
    }
}

#[test]
fn regression_plus_513_once_composited_union_and_clip_strips() {
    // The center is 12 * 513 / 24 - 235 = 21.5; the width is 2 * 513 / 24 = 42.75.
    // The two near edges are therefore x=y=21.5-42.75/2=1/8. Each bar covers
    // 7/8 of (0,0), and their geometric union is 63/64. It rounds to coverage 251;
    // the existing CPU mask stage truncates 251*128/255 to 125. This is the
    // expected once-composited result for this Plus crop only.
    fn draw(r: &mut Embedded<Frame32<[u32; 16]>, [u32; 0]>, clip: Rect) {
        r.save().unwrap();
        r.clip(clip).unwrap();
        let mut bytes = [0u8; 4];
        let glyph = Icon::Plus.glyph().encode_utf8(&mut bytes);
        r.draw_text(
            glyph,
            Point::new(-235, -235),
            &TextStyle::new(513, Color::rgba(255, 255, 255, 128)).font(Font::Icons),
        )
        .unwrap();
        r.restore().unwrap();
    }
    let make = |runtime: bool| {
        let r = Embedded::new(Frame32::new(4, 4, [0xff00_0000; 16]).unwrap());
        #[cfg(feature = "text")]
        let r = {
            let mut r = r;
            r.set_run_time_text(runtime);
            r
        };
        let _ = runtime;
        r
    };
    let modes: &[bool] = if cfg!(feature = "text") {
        &[false, true]
    } else {
        &[false]
    };
    for &runtime in modes {
        let mut whole = make(runtime);
        draw(&mut whole, Rect::new(0, 0, 4, 4));
        let union_coverage = (63u32 * 255 + 32) / 64;
        assert_eq!(union_coverage, 251);
        let geometric_once = (union_coverage * 128 / 255) as u8;
        assert_eq!(geometric_once, 125);
        let observed: [u8; 16] = [
            125, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
        ];
        for (i, (&pixel, expected)) in whole.target().pixels().iter().zip(observed).enumerate() {
            let c = u32::from(expected);
            assert_eq!(
                pixel,
                0xff00_0000 | c << 16 | c << 8 | c,
                "runtime={runtime} pixel {i}"
            );
        }
        assert_eq!(whole.target().pixels()[0] as u8, geometric_once);
        for vertical in [true, false] {
            let mut parts = make(runtime);
            for n in 0..4 {
                let clip = if vertical {
                    Rect::new(n, 0, 1, 4)
                } else {
                    Rect::new(0, n, 4, 1)
                };
                draw(&mut parts, clip);
            }
            assert_eq!(
                parts.target().pixels(),
                whole.target().pixels(),
                "runtime={runtime} vertical={vertical}"
            );
        }
    }
}

#[test]
fn regression_small_plus_fallback_remains_a_known_overlap_gap() {
    let mut r = make(0xff00_0000, false);
    r.draw_text(
        &Icon::Plus.glyph().to_string(),
        Point::new(2, 2),
        &TextStyle::new(23, Color::rgba(255, 255, 255, 128)).font(Font::Icons),
    )
    .unwrap();
    // The candidate deliberately applies only at sizes >=24. This is a
    // characterization of the remaining gap, not its desired glyph result.
    assert_eq!(r.target().pixels()[13 * 32 + 13], 0xffc0_c0c0);
}

#[test]
fn regression_icon_glyph_should_composite_once_without_runtime_text() {
    let mut r = make(0xff00_0000, false);
    paint(
        &mut r,
        Rect::new(0, 0, 32, 32),
        false,
        Color::rgba(255, 255, 255, 128),
    );
    // One white glyph at alpha 128 over black: round(255 * 128 / 255) = 128.
    assert_eq!(r.target().pixels()[13 * 32 + 13], 0xff80_8080);
}

#[cfg(feature = "alloc")]
#[test]
fn regression_plus_513_geometric_edge_obeys_shaped_clip_once() {
    use fusuma_render::PathCmd;
    let mut r = Embedded::new(Frame32::new(4, 4, [0xff00_0000u32; 16]).unwrap());
    #[cfg(feature = "text")]
    r.set_run_time_text(false);
    // The clip covers half of (0,0): 128/255. The straight-body union's
    // opacity is 251 * 128 / 255 = 125, then the clip rounds 125 * 128 / 255 to 63.
    let triangle = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(1, 0)),
        PathCmd::LineTo(Point::new(0, 1)),
        PathCmd::Close,
    ];
    assert!(r.clip_path(&triangle).unwrap());
    let mut encoded = [0; 4];
    let glyph = Icon::Plus.glyph().encode_utf8(&mut encoded);
    r.draw_text(
        glyph,
        Point::new(-235, -235),
        &TextStyle::new(513, Color::rgba(255, 255, 255, 128)).font(Font::Icons),
    )
    .unwrap();
    assert_eq!(r.target().pixels()[0], 0xff3f_3f3f);
}

#[test]
fn regression_plus_junctions_match_independent_rectangle_union() {
    // These are independently constructed axis-aligned bar/pixel intersections,
    // not summed coverage bytes or samples from the implementation.
    const SIDE: usize = 88;
    fn overlap(lo: i64, hi: i64, pixel: i64) -> i64 {
        (hi.min((pixel + 1) * 256) - lo.max(pixel * 256)).clamp(0, 256)
    }
    let mut encoded = [0; 4];
    let glyph = Icon::Plus.glyph().encode_utf8(&mut encoded);
    for size in 24u32..=80 {
        for background in [0xff00_0000u32, 0] {
            let mut r = Embedded::new(
                Frame32::new(SIDE as u16, SIDE as u16, [background; SIDE * SIDE]).unwrap(),
            );
            #[cfg(feature = "text")]
            r.set_run_time_text(false);
            r.draw_text(
                glyph,
                Point::new(2, 2),
                &TextStyle::new(size, Color::rgba(255, 255, 255, 128)).font(Font::Icons),
            )
            .unwrap();
            // Grid scaling to sixteenths, then 24.8; 12/24 = 1/2.
            let center = (2 * 16 + i64::from(size) * 8) * 16;
            let width_16 = (i64::from(size) * 32 + 12) / 24;
            let (low, high) = (center - width_16 * 8, center + width_16 * 8);
            let from = low.div_euclid(256);
            let to = (high + 255).div_euclid(256);
            for y in from..to {
                for x in from..to {
                    let h = overlap(low, high, y) * 256;
                    let v = overlap(low, high, x) * 256;
                    let intersection = overlap(low, high, x) * overlap(low, high, y);
                    let coverage = ((h + v - intersection) * 255 + 32768) / 65536;
                    let alpha = (coverage * 128 / 255) as u32;
                    let expected = if background == 0 {
                        alpha << 24
                    } else {
                        0xff00_0000
                    } | alpha << 16
                        | alpha << 8
                        | alpha;
                    assert_eq!(
                        r.target().pixels()[y as usize * SIDE + x as usize],
                        expected,
                        "size={size}, background={background:08x}, ({x},{y})"
                    );
                }
            }
        }
    }
}
