//! Exact old/new uniform-shadow frame capture. Run only on an assigned build slot.
//!
//! Before and after applying the candidate, run this ignored test with the same toolchain and
//! features and `-- --ignored --nocapture`, retaining only lines starting `FRAME `. Compare
//! those lines byte-for-byte, not only a checksum. Set `SUMIE_SHADOW_NEGATIVE_CONTROL` to make
//! one known pixel differ and prove the comparison detects a change. The output belongs in owned
//! /tmp, not Git.
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Probe, Rect, Renderer, Shape, effects::Shadow};
use std::fmt::Write as _;
use sumie::{Embedded, Frame, Frame32};

const W: usize = 40;
const H: usize = 40;
const BOX: Rect = Rect::new(8, 8, 24, 24);
const WIDE_BOX: Rect = Rect::new(8, 11, 24, 18);

fn capture<R: Renderer + Probe>(label: &str, make: impl Fn() -> R)
where
    R::Error: core::fmt::Debug,
{
    let shapes = [
        Shape::Rect,
        Shape::Rounded([1; 4]),
        Shape::rounded(4),
        Shape::rounded(8),
        Shape::rounded(1000),
        Shape::Pill,
        Shape::Circle,
        Shape::Squircle {
            radius: 8,
            power: 40,
        },
    ];
    let casts = [
        Shadow {
            offset: (0, 0),
            blur: 0,
            spread: 0,
            color: Color::rgba(30, 20, 10, 160),
        },
        Shadow {
            offset: (3, -2),
            blur: 4,
            spread: 2,
            color: Color::rgba(30, 20, 10, 160),
        },
        Shadow {
            offset: (-2, 1),
            blur: 6,
            spread: -2,
            color: Color::rgba(20, 60, 120, 110),
        },
    ];
    let ambient = Shadow::drop(3, 1, 50);
    let negative = std::env::var_os("SUMIE_SHADOW_NEGATIVE_CONTROL").is_some();
    for (shape_index, shape) in shapes.into_iter().enumerate() {
        // Rectangular bounds test the non-square pill and the centered circle as well.
        let rect = if matches!(shape, Shape::Pill | Shape::Circle) {
            WIDE_BOX
        } else {
            BOX
        };
        for (cast_index, cast) in casts.into_iter().enumerate() {
            for (clip_index, clip) in [Rect::new(0, 0, 40, 40), Rect::new(10, 5, 17, 25)]
                .into_iter()
                .enumerate()
            {
                for kind in 0..3 {
                    let mut r = make();
                    r.clear(Color::rgb(235, 220, 205)).unwrap();
                    r.save().unwrap();
                    r.clip(clip).unwrap();
                    match kind {
                        0 => r.draw_elevation(rect, shape, cast, ambient, false).unwrap(),
                        1 => r.draw_elevation(rect, shape, cast, ambient, true).unwrap(),
                        _ => r.draw_inner_shadow(rect, shape, cast).unwrap(),
                    }
                    r.restore().unwrap();
                    if negative
                        && label == "rgba8"
                        && shape_index == 0
                        && cast_index == 0
                        && clip_index == 0
                        && kind == 0
                    {
                        // Outside the shadow; exactly one known background pixel differs.
                        r.fill_rect(Rect::new(0, 0, 1, 1), 0, Color::BLACK).unwrap();
                    }
                    let mut out = String::new();
                    for y in 0..H as i32 {
                        for x in 0..W as i32 {
                            let p = r.pixel(x, y).unwrap();
                            write!(&mut out, "{:02x}{:02x}{:02x}{:02x}", p.r, p.g, p.b, p.a)
                                .unwrap();
                        }
                    }
                    println!(
                        "FRAME {label} shape={shape_index} cast={cast_index} clip={clip:?} kind={kind} {out}"
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "captures every pixel for an explicit baseline-versus-candidate comparison"]
fn capture_uniform_shadows_for_exact_comparison() {
    // Separate libtest's progress prefix from the first machine-readable frame line.
    println!();
    capture("rgba8", || {
        Embedded::new(Frame32::new(W as u16, H as u16, [0; W * H]).unwrap())
    });
    capture("rgb565", || {
        Embedded::new(Frame::new(W as u16, H as u16, [0; W * H]).unwrap())
    });
}
