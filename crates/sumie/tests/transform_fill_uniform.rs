//! Bounded-footprint reference for oversized transformed uniform image fills.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_render::{
    Affine, Color, Extend, Image, PathCmd, Point, Probe, Rect, Renderer, Sampling,
};
use sumie::{Embedded, Frame32, Rgba};

const RED: Color = Color::rgb(200, 30, 70);
const BLACK: Color = Color::rgb(0, 0, 0);

fn surface(w: u16, h: u16, shaped: bool) -> Rgba {
    // Premultiplied translucent destination: compare stored pixels, not just RGB.
    let target = Frame32::new(w, h, vec![0x800a_141eu32; usize::from(w) * usize::from(h)]).unwrap();
    let mut r = Embedded::with_layers(target, Vec::new());
    if shaped {
        let path = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(i32::from(w), 1)),
            PathCmd::LineTo(Point::new(i32::from(w), i32::from(h))),
            PathCmd::LineTo(Point::new(0, i32::from(h) - 1)),
            PathCmd::Close,
        ];
        assert!(r.clip_path(&path).unwrap());
        r.clip_rounded(Rect::new(0, 0, u32::from(w), u32::from(h)), 2)
            .unwrap();
    }
    r
}

#[test]
fn oversized_opaque_uniform_fill_matches_bounded_reference_for_all_samplers_and_extends() {
    for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
        for extend in [Extend::Pad, Extend::Repeat, Extend::Reflect] {
            for source_side in [1u32, 2] {
                let pixels = [200u8, 30, 70, 255].repeat((source_side * source_side) as usize);
                let image = Image::new(source_side, source_side, &pixels)
                    .unwrap()
                    .sampling(sampling);
                for horizontal in [true, false] {
                    for shaped in [false, true] {
                        let (w, h) = if horizontal { (5003, 5) } else { (5, 5003) };
                        let rect = if horizontal {
                            Rect::new(0, 0, 5000, 2)
                        } else {
                            Rect::new(0, 0, 2, 5000)
                        };
                        let xf = if horizontal {
                            Affine([1.0, 0.0, 0.0, 1.5, 0.25, 0.25])
                        } else {
                            Affine([1.5, 0.0, 0.0, 1.0, 0.25, 0.25])
                        };
                        // Offset and small: repeat/reflect see many periods, while Pad
                        // samples beyond the placed image on all long-axis pixels.
                        let place = Rect::new(-7, -3, 3, 7);
                        let draw = |r: &mut Rgba, clip| {
                            r.save().unwrap();
                            r.clip(clip).unwrap();
                            assert!(r.transform(xf).unwrap());
                            r.fill_image(rect, &image, place, extend).unwrap();
                            r.restore().unwrap();
                        };
                        let mut whole = surface(w, h, shaped);
                        draw(&mut whole, Rect::new(0, 0, u32::from(w), u32::from(h)));
                        // Each pass sees fewer than 4096 source pixels. This is a
                        // reference rendering, not replay of a stateful shader.
                        let mut reference = surface(w, h, shaped);
                        let length = if horizontal { w } else { h };
                        let mut start = 0u16;
                        while start < length {
                            let n = (length - start).min(997);
                            let clip = if horizontal {
                                Rect::new(i32::from(start), 0, u32::from(n), u32::from(h))
                            } else {
                                Rect::new(0, i32::from(start), u32::from(w), u32::from(n))
                            };
                            draw(&mut reference, clip);
                            start += n;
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
                                "pixel ({},{}), {sampling:?} {extend:?}, source={source_side}, horizontal={horizontal}, shaped={shaped}",
                                i % usize::from(w),
                                i / usize::from(w)
                            );
                        }
                        if !shaped {
                            let (x, y) = if horizontal { (4998, 1) } else { (1, 4998) };
                            assert_eq!(whole.pixel(x, y), Some(RED));
                        } else {
                            let changed_at_far_edge = if horizontal {
                                (0..i32::from(h)).any(|y| {
                                    whole.target().pixels()[y as usize * usize::from(w) + 4998]
                                        != 0x800a_141e
                                })
                            } else {
                                (0..i32::from(w)).any(|x| {
                                    whole.target().pixels()[4998 * usize::from(w) + x as usize]
                                        != 0x800a_141e
                                })
                            };
                            assert!(
                                changed_at_far_edge,
                                "shaped clip must exercise the far edge"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn empty_placement_is_a_noop_and_nonuniform_or_translucent_fills_reach_far_edge() {
    let red = [200u8, 30, 70, 255];
    for place in [Rect::new(0, 0, 0, 2), Rect::new(0, 0, 2, 0)] {
        for extend in [Extend::Pad, Extend::Repeat, Extend::Reflect] {
            let image = Image::new(1, 1, &red).unwrap();
            let mut r = sumie::new(5002, 4).unwrap();
            r.clear(BLACK).unwrap();
            assert!(r.transform(Affine::scale(1.0, 2.0)).unwrap());
            r.fill_image(Rect::new(0, 0, 5000, 2), &image, place, extend)
                .unwrap();
            assert!(
                (0..5002).all(|x| r.pixel(x, 1) == Some(BLACK)),
                "empty {place:?} {extend:?}"
            );
        }
    }
    for rgba in [[200u8, 30, 70, 128], [200, 30, 70, 0]] {
        let image = Image::new(1, 1, &rgba).unwrap();
        let mut r = sumie::new(5002, 4).unwrap();
        r.clear(BLACK).unwrap();
        assert!(r.transform(Affine::scale(1.0, 2.0)).unwrap());
        r.fill_image(
            Rect::new(0, 0, 5000, 2),
            &image,
            Rect::new(0, 0, 2, 2),
            Extend::Repeat,
        )
        .unwrap();
        let expected = if rgba[3] == 0 {
            BLACK
        } else {
            Color::rgb(100, 15, 35)
        };
        assert_eq!(r.pixel(100, 1), Some(expected));
        assert_eq!(r.pixel(4999, 1), Some(expected));
    }
    let rgba = [200, 30, 70, 255, 0, 60, 200, 255];
    let image = Image::new(2, 1, &rgba).unwrap();
    let mut r = sumie::new(5002, 4).unwrap();
    r.clear(BLACK).unwrap();
    assert!(r.transform(Affine::scale(1.0, 2.0)).unwrap());
    r.fill_image(
        Rect::new(0, 0, 5000, 2),
        &image,
        Rect::new(0, 0, 2, 2),
        Extend::Repeat,
    )
    .unwrap();
    assert_eq!(r.pixel(100, 1), Some(RED));
    assert_eq!(r.pixel(4999, 1), Some(Color::rgb(0, 60, 200)));
}

#[test]
fn scratch_threshold_and_uniform_scan_boundary_preserve_pixels() {
    for size in [4095u16, 4096, 4097] {
        let rgba = [200u8, 30, 70, 255];
        let image = Image::new(1, 1, &rgba).unwrap();
        let rect = Rect::new(0, 0, u32::from(size), 2);
        let draw = |r: &mut Rgba, clip| {
            r.save().unwrap();
            r.clip(clip).unwrap();
            assert!(r.transform(Affine::translate(0.25, 0.25)).unwrap());
            r.fill_image(rect, &image, Rect::new(-7, 0, 3, 2), Extend::Reflect)
                .unwrap();
            r.restore().unwrap();
        };
        let mut whole = surface(size + 2, 4, false);
        draw(&mut whole, Rect::new(0, 0, u32::from(size + 2), 4));
        let mut reference = surface(size + 2, 4, false);
        let mut x = 0u16;
        while x < size + 2 {
            let w = (size + 2 - x).min(997);
            draw(&mut reference, Rect::new(i32::from(x), 0, u32::from(w), 4));
            x += w;
        }
        assert_eq!(
            whole.target().pixels(),
            reference.target().pixels(),
            "size={size}"
        );
    }

    fn far(data: &[u8], width: u32) -> Color {
        let image = Image::new(width, 1, data).unwrap();
        let mut r = sumie::new(5002, 4).unwrap();
        r.clear(BLACK).unwrap();
        assert!(r.transform(Affine::scale(1.0, 2.0)).unwrap());
        r.fill_image(
            Rect::new(0, 0, 5000, 2),
            &image,
            Rect::new(0, 0, width, 2),
            Extend::Repeat,
        )
        .unwrap();
        assert_ne!(r.pixel(100, 1), Some(BLACK));
        r.pixel(4999, 1).unwrap()
    }
    for n in [255u32, 256, 257] {
        let data = [200u8, 30, 70, 255].repeat(n as usize);
        assert_eq!(far(&data, n), RED, "{n} source pixels");
    }
    for (index, channel) in [(0usize, 3usize), (1, 0), (127, 3), (255, 0), (255, 3)] {
        let mut data = [200u8, 30, 70, 255].repeat(256);
        data[index * 4 + channel] = data[index * 4 + channel].saturating_sub(1);
        // The modified texels are not at the selected far-edge sample.
        assert_eq!(far(&data, 256), RED, "pixel {index}, channel {channel}");
    }
}

#[test]
fn oversized_uniform_fill_preserves_paint_order_on_rgba_and_rgb565() {
    let data = [255u8, 0, 0, 255];
    let image = Image::new(1, 1, &data).unwrap();
    let rect = Rect::new(0, 0, 5000, 2);
    let place = Rect::new(-5, 0, 3, 2);
    let blue = Color::rgb(0, 0, 255);
    let solid_red = Color::rgb(255, 0, 0);
    let mut rgba = sumie::new(5002, 4).unwrap();
    rgba.clear(BLACK).unwrap();
    assert!(rgba.transform(Affine::scale(1.0, 2.0)).unwrap());
    rgba.fill_image(rect, &image, place, Extend::Repeat)
        .unwrap();
    rgba.fill_rect(Rect::new(4998, 0, 1, 2), 0, blue).unwrap();
    assert_eq!(rgba.pixel(4997, 1), Some(solid_red));
    assert_eq!(rgba.pixel(4998, 1), Some(blue));
    assert_eq!(rgba.pixel(4999, 1), Some(solid_red));
    assert_eq!(rgba.pixel(5000, 1), Some(BLACK));

    let frame = sumie::Frame::new(5002, 4, vec![0u16; 5002 * 4]).unwrap();
    let mut rgb565 = Embedded::new(frame);
    assert!(rgb565.transform(Affine::scale(1.0, 2.0)).unwrap());
    rgb565
        .fill_image(rect, &image, place, Extend::Reflect)
        .unwrap();
    rgb565.fill_rect(Rect::new(4998, 0, 1, 2), 0, blue).unwrap();
    assert_eq!(rgb565.pixel(4997, 1), Some(solid_red));
    assert_eq!(rgb565.pixel(4998, 1), Some(blue));
    assert_eq!(rgb565.pixel(4999, 1), Some(solid_red));
    assert_eq!(rgb565.pixel(5000, 1), Some(BLACK));
}

#[test]
fn existing_uniform_draw_image_path_still_covers_the_far_edge() {
    let data = [200u8, 30, 70, 255].repeat(4);
    for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
        let image = Image::new(2, 2, &data).unwrap().sampling(sampling);
        let mut r = sumie::new(5002, 4).unwrap();
        r.clear(BLACK).unwrap();
        assert!(r.transform(Affine::scale(1.0, 2.0)).unwrap());
        r.draw_image_in(&image, Rect::new(0, 0, 5000, 2)).unwrap();
        assert_eq!(r.pixel(4097, 1), Some(RED));
        assert_eq!(r.pixel(4999, 1), Some(RED));
        assert_eq!(r.pixel(5000, 1), Some(BLACK));
    }
}

#[test]
fn uniform_opaque_fill_sampling_is_constant_at_every_fractional_phase_outside_placement() {
    // Two texels over 512 destination pixels visit all 256 subpixel phases.
    // Both placements are wholly away from the screen, on opposite sides, so
    // this exercises extension itself rather than only sampling inside `place`.
    let color = Color::rgb(1, 127, 254);
    let rgba = [1u8, 127, 254, 255].repeat(4);
    for sampling in [Sampling::Bilinear, Sampling::Bicubic] {
        let image = Image::new(2, 2, &rgba).unwrap().sampling(sampling);
        for extend in [Extend::Pad, Extend::Repeat, Extend::Reflect] {
            for origin in [400, -600] {
                let mut r = sumie::new(256, 256).unwrap();
                r.clear(BLACK).unwrap();
                r.fill_image(
                    Rect::new(0, 0, 256, 256),
                    &image,
                    Rect::new(origin, origin, 512, 512),
                    extend,
                )
                .unwrap();
                for y in 0..256 {
                    for x in 0..256 {
                        assert_eq!(
                            r.pixel(x, y),
                            Some(color),
                            "{sampling:?} {extend:?} place={origin}, pixel=({x},{y})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn oversized_uniform_fill_matches_bounded_reference_on_clipped_rgb565() {
    type Rgb = Embedded<sumie::Frame<Vec<u16>>>;
    fn make() -> Rgb {
        let frame = sumie::Frame::new(5003, 5, vec![0x4208u16; 5003 * 5]).unwrap();
        let mut r = Embedded::new(frame);
        let path = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(5003, 1)),
            PathCmd::LineTo(Point::new(5003, 5)),
            PathCmd::LineTo(Point::new(0, 4)),
            PathCmd::Close,
        ];
        assert!(r.clip_path(&path).unwrap());
        r.clip_rounded(Rect::new(0, 0, 5003, 5), 2).unwrap();
        r
    }
    let data = [200u8, 30, 70, 255].repeat(4);
    for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
        let image = Image::new(2, 2, &data).unwrap().sampling(sampling);
        for extend in [Extend::Pad, Extend::Repeat, Extend::Reflect] {
            let draw = |r: &mut Rgb, clip| {
                r.save().unwrap();
                r.clip(clip).unwrap();
                assert!(
                    r.transform(Affine([1.0, 0.0, 0.0, 1.5, 0.25, 0.25]))
                        .unwrap()
                );
                r.fill_image(
                    Rect::new(0, 0, 5000, 2),
                    &image,
                    Rect::new(-7, -3, 3, 7),
                    extend,
                )
                .unwrap();
                r.restore().unwrap();
            };
            let mut whole = make();
            draw(&mut whole, Rect::new(0, 0, 5003, 5));
            let mut reference = make();
            let mut x = 0;
            while x < 5003 {
                let w = (5003 - x).min(997);
                draw(&mut reference, Rect::new(x, 0, w as u32, 5));
                x += w;
            }
            for (i, (&a, &b)) in whole
                .target()
                .pixels()
                .iter()
                .zip(reference.target().pixels())
                .enumerate()
            {
                assert_eq!(
                    a,
                    b,
                    "{sampling:?} {extend:?} at ({},{})",
                    i % 5003,
                    i / 5003
                );
            }
            assert!((0..5).any(|y| whole.target().pixels()[y * 5003 + 4998] != 0x4208));
        }
    }
}
