//! Expected-red ENG-10 regression: oversized nonuniform affine image sampling.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Affine, Extend, Image, PathCmd, Point, Rect, Renderer, Sampling};
use sumie::{Embedded, Frame32, Rgba};

fn surface() -> Rgba {
    let mut r = Embedded::with_layers(
        Frame32::new(1253, 6, vec![0x800a_141eu32; 1253 * 6]).unwrap(),
        Vec::new(),
    );
    let path = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(1253, 1)),
        PathCmd::LineTo(Point::new(1253, 6)),
        PathCmd::LineTo(Point::new(0, 5)),
        PathCmd::Close,
    ];
    assert!(r.clip_path(&path).unwrap());
    r
}

#[test]
fn oversized_nonuniform_repeated_image_matches_bounded_device_clips() {
    // Distinct translucent texels ensure neither the uniform-image fast path nor
    // a phase reset at a clip boundary can stand in for the original sampling.
    let bytes = [
        255, 0, 0, 128, 0, 255, 0, 192, 0, 0, 255, 255, 255, 255, 0, 160, 0, 255, 255, 96, 255, 0,
        255, 224,
    ];
    let image = Image::new(3, 2, &bytes)
        .unwrap()
        .sampling(Sampling::Bilinear);
    for size in [4095u32, 4096, 4097, 5000] {
        let rect = Rect::new(0, 0, size, 4);
        let place = Rect::new(-7, -3, 11, 7);
        // Binary-exact scale, shear and translation: the far side is visible, the
        // 4096-source-pixel cap is exceeded, and no large-origin rounding is involved.
        let xf = Affine([0.25, 0.0, 0.125, 1.0, 0.25, 0.25]);
        let draw = |r: &mut Rgba, clip| {
            r.save().unwrap();
            r.clip(clip).unwrap();
            assert!(r.transform(xf).unwrap());
            r.fill_image(rect, &image, place, Extend::Repeat).unwrap();
            r.restore().unwrap();
        };
        let mut whole = surface();
        draw(&mut whole, Rect::new(0, 0, 1253, 6));
        let mut reference = surface();
        // Disjoint integer device clips preserve paint order and never composite a
        // destination pixel twice. Each inverse footprint is well below the cap;
        // image placement and affine remain global and unchanged on every draw.
        for x in (0..1253).step_by(113) {
            draw(
                &mut reference,
                Rect::new(x, 0, (1253 - x).min(113) as u32, 6),
            );
        }
        let background = 0x800a_141e;
        if size == 5000 {
            assert_ne!(reference.target().pixels()[2 * 1253 + 1200], background);
        }
        for (i, (&actual, &expected)) in whole
            .target()
            .pixels()
            .iter()
            .zip(reference.target().pixels())
            .enumerate()
        {
            assert_eq!(
                actual,
                expected,
                "size {size}, device pixel ({}, {})",
                i % 1253,
                i / 1253
            );
        }
    }
}

#[test]
fn oversized_image_modes_match_bounded_reference_in_both_axes() {
    let bytes = [
        255, 0, 0, 128, 0, 255, 0, 192, 0, 0, 255, 255, 255, 255, 0, 160, 0, 255, 255, 96, 255, 0,
        255, 224,
    ];
    for horizontal in [true, false] {
        let (w, h) = if horizontal { (1253, 6) } else { (6, 1253) };
        let rect = if horizontal {
            Rect::new(0, 0, 5000, 4)
        } else {
            Rect::new(0, 0, 4, 5000)
        };
        let place = if horizontal {
            Rect::new(-7, -3, 11, 7)
        } else {
            Rect::new(-3, -7, 7, 11)
        };
        for reflected in [false, true] {
            let xf = match (horizontal, reflected) {
                (true, false) => Affine([0.25, 0.0, 0.125, 1.0, 0.25, 0.25]),
                (true, true) => Affine([-0.25, 0.0, 0.125, 1.0, 1250.25, 0.25]),
                (false, false) => Affine([1.0, 0.125, 0.0, 0.25, 0.25, 0.25]),
                (false, true) => Affine([1.0, 0.125, 0.0, -0.25, 0.25, 1250.25]),
            };
            for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
                let image = Image::new(3, 2, &bytes).unwrap().sampling(sampling);
                for extend in [Extend::Pad, Extend::Repeat, Extend::Reflect] {
                    let make = || {
                        let mut r = Embedded::with_layers(
                            Frame32::new(w, h, vec![0x800a_141e; usize::from(w) * usize::from(h)])
                                .unwrap(),
                            Vec::new(),
                        );
                        r.clip_rounded(Rect::new(0, 0, u32::from(w), u32::from(h)), 2)
                            .unwrap();
                        r
                    };
                    let draw = |r: &mut Rgba, clip| {
                        r.save().unwrap();
                        r.clip(clip).unwrap();
                        assert!(r.transform(xf).unwrap());
                        r.fill_image(rect, &image, place, extend).unwrap();
                        r.restore().unwrap();
                    };
                    let mut full = make();
                    draw(&mut full, Rect::new(0, 0, u32::from(w), u32::from(h)));
                    let mut small = make();
                    let length = if horizontal { w } else { h };
                    for n in (0..length).step_by(113) {
                        let count = u32::from((length - n).min(113));
                        let clip = if horizontal {
                            Rect::new(i32::from(n), 0, count, u32::from(h))
                        } else {
                            Rect::new(0, i32::from(n), u32::from(w), count)
                        };
                        draw(&mut small, clip);
                    }
                    let diff = full
                        .target()
                        .pixels()
                        .iter()
                        .zip(small.target().pixels())
                        .position(|(a, b)| a != b);
                    assert_eq!(
                        diff, None,
                        "horizontal={horizontal}, reflected={reflected}, sampling={sampling:?}, extend={extend:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn extreme_downscale_samples_visible_far_side_without_large_scratch() {
    use fusuma_render::Probe;
    let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
    let image = Image::new(2, 1, &rgba).unwrap();
    let mut r = sumie::new(12, 4).unwrap();
    r.clear(fusuma_render::Color::BLACK).unwrap();
    assert!(r.transform(Affine::scale(0.0001, 2.0)).unwrap());
    r.draw_image_in(&image, Rect::new(0, 0, 100_000, 2))
        .unwrap();
    assert_eq!(r.pixel(1, 1), Some(fusuma_render::Color::rgb(255, 0, 0)));
    assert_eq!(r.pixel(8, 1), Some(fusuma_render::Color::rgb(0, 255, 0)));
}

#[test]
fn oversized_nonuniform_rgb565_draw_matches_bounded_reference() {
    use sumie::Frame;
    type Rgb = Embedded<Frame<Vec<u16>>>;
    let rgba = [255, 0, 0, 128, 0, 255, 255, 224];
    let image = Image::new(2, 1, &rgba).unwrap().sampling(Sampling::Bicubic);
    let rect = Rect::new(0, 0, 5000, 2);
    let xf = Affine([0.25, 0.0, 0.125, 1.5, 0.25, 0.25]);
    let make = || {
        let mut r = Embedded::new(Frame::new(1253, 5, vec![0x4208u16; 1253 * 5]).unwrap());
        r.clip_rounded(Rect::new(0, 0, 1253, 5), 2).unwrap();
        r
    };
    let draw = |r: &mut Rgb, clip| {
        r.save().unwrap();
        r.clip(clip).unwrap();
        assert!(r.transform(xf).unwrap());
        r.draw_image_in(&image, rect).unwrap();
        r.restore().unwrap();
    };
    let mut full = make();
    draw(&mut full, Rect::new(0, 0, 1253, 5));
    let mut bounded = make();
    for x in (0..1253).step_by(113) {
        draw(&mut bounded, Rect::new(x, 0, (1253 - x).min(113) as u32, 5));
    }
    assert_ne!(bounded.target().pixels()[2 * 1253 + 1200], 0x4208);
    let mismatch = full
        .target()
        .pixels()
        .iter()
        .zip(bounded.target().pixels())
        .position(|(a, b)| a != b);
    assert_eq!(mismatch, None, "first mismatching RGB565 pixel");
}
