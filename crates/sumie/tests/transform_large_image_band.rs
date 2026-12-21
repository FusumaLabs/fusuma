//! A large image placement with a bounded visible source footprint.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{
    Affine, Color, Extend, Image, PathCmd, Point, Probe, Rect, Renderer, Sampling,
};
use sumie::{Embedded, Frame32, Rgba};

fn surface(w: u16, h: u16) -> Rgba {
    Embedded::with_layers(
        Frame32::new(w, h, vec![0xff00_0000u32; usize::from(w) * usize::from(h)]).unwrap(),
        Vec::new(),
    )
}

fn geometry(horizontal: bool, width: u32) -> (Rect, Affine) {
    let shift = -2.0 * (width - 2) as f32;
    if horizontal {
        (
            Rect::new(0, 0, width, 2),
            Affine([2.0, 0.0, 0.0, 2.0, shift, 0.0]),
        )
    } else {
        (
            Rect::new(0, 0, 2, width),
            Affine([2.0, 0.0, 0.0, 2.0, 0.0, shift]),
        )
    }
}

#[test]
fn far_visible_translucent_nonuniform_image_matches_same_rect_pad_fill() {
    // Last source pixel is translucent red; its exact premultiplied contribution
    // over opaque black is (100, 15, 35). The other source pixel differs.
    let rgba = [20, 40, 120, 255, 200, 30, 70, 128];
    for horizontal in [true, false] {
        let (iw, ih) = if horizontal { (2, 1) } else { (1, 2) };
        for width in [16_777_214, 16_777_216, 16_777_220, 20_000_002] {
            let (rect, xf) = geometry(horizontal, width);
            for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
                let image = Image::new(iw, ih, &rgba).unwrap().sampling(sampling);
                let mut draw = surface(8, 8);
                assert!(draw.transform(xf).unwrap());
                draw.draw_image_in(&image, rect).unwrap();
                let mut fill = surface(8, 8);
                assert!(fill.transform(xf).unwrap());
                fill.fill_image(rect, &image, rect, Extend::Pad).unwrap();
                // Bicubic's negative lobes can include the preceding texel even
                // at this edge; it need not equal the last texel's colour.
                assert_ne!(fill.pixel(0, 0), Some(Color::BLACK));
                if horizontal && width == 16_777_214 && sampling == Sampling::Bicubic {
                    assert_eq!(fill.pixel(0, 0), Some(Color::rgb(103, 14, 32)));
                    assert_eq!(draw.pixel(0, 0), Some(Color::rgb(103, 14, 32)));
                }
                if sampling != Sampling::Bicubic {
                    assert_eq!(
                        fill.pixel(0, 0),
                        Some(Color::rgb(100, 15, 35)),
                        "oracle witness, horizontal={horizontal}, width={width}, {sampling:?}"
                    );
                    assert_eq!(
                        draw.pixel(0, 0),
                        Some(Color::rgb(100, 15, 35)),
                        "image witness, horizontal={horizontal}, width={width}, {sampling:?}"
                    );
                }
                assert_eq!(
                    draw.target().pixels(),
                    fill.target().pixels(),
                    "horizontal={horizontal}, width={width}, {sampling:?}"
                );
            }
        }
    }
}

#[test]
fn far_visible_image_respects_existing_rectangular_and_path_clips() {
    let rgba = [20, 40, 120, 255, 200, 30, 70, 128];
    let image = Image::new(2, 1, &rgba)
        .unwrap()
        .sampling(Sampling::Bilinear);
    let (rect, xf) = geometry(true, 20_000_002);
    let path = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(4, 0)),
        PathCmd::LineTo(Point::new(0, 4)),
        PathCmd::Close,
    ];
    for shaped in [false, true] {
        let make = || {
            let mut r = surface(8, 8);
            r.clip(Rect::new(1, 1, 3, 3)).unwrap();
            if shaped {
                assert!(r.clip_path(&path).unwrap());
            }
            assert!(r.transform(xf).unwrap());
            r
        };
        let mut draw = make();
        draw.draw_image_in(&image, rect).unwrap();
        let mut fill = make();
        fill.fill_image(rect, &image, rect, Extend::Pad).unwrap();
        assert_eq!(draw.pixel(0, 0), Some(Color::BLACK));
        assert_eq!(fill.pixel(1, 1), Some(Color::rgb(100, 15, 35)));
        assert_eq!(draw.pixel(1, 1), Some(Color::rgb(100, 15, 35)));
        assert_eq!(
            draw.target().pixels(),
            fill.target().pixels(),
            "shaped={shaped}"
        );
    }
}

#[test]
fn nonuniform_far_origin_keeps_the_capped_scratch_fallback() {
    let rgba = [20, 40, 120, 255, 200, 30, 70, 128];
    let image = Image::new(2, 1, &rgba).unwrap();
    let rect = Rect::new(0, 0, 20_005_000, 2);
    let xf = Affine([2.0, 0.0, 0.0, 2.0, -40_000_000.0, 0.0]);
    let mut draw = surface(10_004, 4);
    assert!(draw.transform(xf).unwrap());
    draw.draw_image_in(&image, rect).unwrap();
    let mut fill = surface(10_004, 4);
    assert!(fill.transform(xf).unwrap());
    fill.fill_image(rect, &image, rect, Extend::Pad).unwrap();
    assert_ne!(fill.pixel(100, 1), Some(Color::BLACK));
    assert_eq!(fill.pixel(9_000, 1), Some(Color::BLACK));
    let mismatch = draw
        .target()
        .pixels()
        .iter()
        .zip(fill.target().pixels())
        .position(|(a, b)| a != b);
    assert_eq!(mismatch, None, "first mismatching stored pixel");
}

#[test]
fn ordinary_translucent_oversized_scratch_remains_capped() {
    let rgba = [255, 0, 0, 128];
    let image = Image::new(1, 1, &rgba).unwrap();
    let mut r = surface(5002, 4);
    assert!(r.transform(Affine::scale(1.0, 2.0)).unwrap());
    r.draw_image_in(&image, Rect::new(0, 0, 5000, 2)).unwrap();
    assert_ne!(r.pixel(100, 1), Some(Color::BLACK));
    assert_eq!(r.pixel(4097, 1), Some(Color::BLACK));
    assert_eq!(r.pixel(4999, 1), Some(Color::BLACK));
}

#[test]
fn far_visible_translucent_image_on_rgb565_matches_pad_fill() {
    use sumie::Frame;
    type Rgb = Embedded<Frame<Vec<u16>>>;
    let rgba = [20, 40, 120, 255, 200, 30, 70, 128];
    for horizontal in [true, false] {
        let (iw, ih) = if horizontal { (2, 1) } else { (1, 2) };
        let (rect, xf) = geometry(horizontal, 20_000_002);
        for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
            let image = Image::new(iw, ih, &rgba).unwrap().sampling(sampling);
            let make = || -> Rgb {
                let mut r = Embedded::new(Frame::new(8, 8, vec![0x4208u16; 64]).unwrap());
                r.clip(Rect::new(1, 1, 3, 3)).unwrap();
                assert!(r.transform(xf).unwrap());
                r
            };
            let mut draw = make();
            draw.draw_image_in(&image, rect).unwrap();
            let mut fill = make();
            fill.fill_image(rect, &image, rect, Extend::Pad).unwrap();
            assert_eq!(fill.target().pixels()[0], 0x4208);
            assert_ne!(fill.target().pixels()[9], 0x4208);
            assert_eq!(
                draw.target().pixels(),
                fill.target().pixels(),
                "horizontal={horizontal}, {sampling:?}"
            );
        }
    }
}

#[test]
fn far_origin_scratch_threshold_is_unchanged() {
    let rgba = [20, 40, 120, 255, 200, 30, 70, 128];
    let image = Image::new(2, 1, &rgba).unwrap();
    // These are even because f32 coordinates at 20 million have a two-pixel ULP.
    for tail in [4094u16, 4096, 4098] {
        let rect = Rect::new(0, 0, 20_000_000 + u32::from(tail), 2);
        let xf = Affine([2.0, 0.0, 0.0, 2.0, -40_000_000.0, 0.0]);
        let mut r = surface(tail * 2 + 4, 4);
        assert!(r.transform(xf).unwrap());
        r.draw_image_in(&image, rect).unwrap();
        assert_ne!(r.pixel(100, 1), Some(Color::BLACK));
        let far = r.pixel(i32::from(tail) * 2 - 1, 1);
        if tail <= 4096 {
            assert_ne!(far, Some(Color::BLACK), "tail={tail}");
        } else {
            assert_eq!(far, Some(Color::BLACK), "tail={tail}");
        }
    }
}

#[test]
fn far_visible_translucent_image_composites_over_premultiplied_rgba() {
    let rgba = [20, 40, 120, 255, 200, 30, 70, 128];
    let image = Image::new(2, 1, &rgba).unwrap();
    let (rect, xf) = geometry(true, 20_000_002);
    let make = || {
        let mut r = Embedded::with_layers(
            Frame32::new(8, 8, vec![0x800a_141eu32; 64]).unwrap(),
            Vec::new(),
        );
        r.clip(Rect::new(1, 1, 3, 3)).unwrap();
        assert!(r.transform(xf).unwrap());
        r
    };
    let mut draw = make();
    draw.draw_image_in(&image, rect).unwrap();
    let mut fill = make();
    fill.fill_image(rect, &image, rect, Extend::Pad).unwrap();
    assert_eq!(fill.target().pixels()[0], 0x800a_141e);
    assert_eq!(fill.target().pixels()[9], 0xc069_1932);
    assert_eq!(draw.target().pixels()[9], 0xc069_1932);
    assert_eq!(draw.target().pixels(), fill.target().pixels());
}

#[test]
fn far_visible_image_works_with_nonzero_positive_and_negative_origins() {
    let rgba = [20, 40, 120, 255, 200, 30, 70, 128];
    for horizontal in [true, false] {
        let (iw, ih) = if horizontal { (2, 1) } else { (1, 2) };
        let image = Image::new(iw, ih, &rgba).unwrap();
        for origin in [-8_000_000, 8_000_000] {
            let end_origin = origin + 20_000_000;
            let shift = -2.0 * end_origin as f32;
            let (rect, xf) = if horizontal {
                (
                    Rect::new(origin, 0, 20_000_002, 2),
                    Affine([2.0, 0.0, 0.0, 2.0, shift, 0.0]),
                )
            } else {
                (
                    Rect::new(0, origin, 2, 20_000_002),
                    Affine([2.0, 0.0, 0.0, 2.0, 0.0, shift]),
                )
            };
            let mut draw = surface(8, 8);
            assert!(draw.transform(xf).unwrap());
            draw.draw_image_in(&image, rect).unwrap();
            let mut fill = surface(8, 8);
            assert!(fill.transform(xf).unwrap());
            fill.fill_image(rect, &image, rect, Extend::Pad).unwrap();
            assert_eq!(fill.pixel(0, 0), Some(Color::rgb(100, 15, 35)));
            assert_eq!(
                draw.pixel(0, 0),
                Some(Color::rgb(100, 15, 35)),
                "horizontal={horizontal}, origin={origin}"
            );
            assert_eq!(
                draw.target().pixels(),
                fill.target().pixels(),
                "horizontal={horizontal}, origin={origin}"
            );
        }
    }
}

#[test]
fn far_visible_nearest_image_handles_transparent_and_alpha_boundaries() {
    let (rect, xf) = geometry(true, 20_000_002);
    for alpha in [0u8, 1, 127, 128, 254, 255] {
        let rgba = [20, 40, 120, 255, 200, 30, 70, alpha];
        let image = Image::new(2, 1, &rgba).unwrap();
        let mut r = surface(8, 8);
        assert!(r.transform(xf).unwrap());
        r.draw_image_in(&image, rect).unwrap();
        let channel = |c: u32| ((c * u32::from(alpha) + 127) / 255) as u8;
        assert_eq!(
            r.pixel(0, 0),
            Some(Color::rgb(channel(200), channel(30), channel(70))),
            "alpha={alpha}"
        );
    }
}
