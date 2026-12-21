//! Regression: a deep clip must not disappear during an oversized affine image draw.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Affine, Color, Image, PathCmd, Point, Probe, Rect, Renderer};
use sumie::{Embedded, Frame32, Rgba};

// The extra point prevents this rectangle from taking clip_path's rectangle shortcut.
const FULL: [PathCmd; 6] = [
    PathCmd::MoveTo(Point::new(0, 0)),
    PathCmd::LineTo(Point::new(4, 0)),
    PathCmd::LineTo(Point::new(8, 0)),
    PathCmd::LineTo(Point::new(8, 4)),
    PathCmd::LineTo(Point::new(0, 4)),
    PathCmd::Close,
];
const HOLE: [PathCmd; 11] = [
    PathCmd::MoveTo(Point::new(0, 0)),
    PathCmd::LineTo(Point::new(4, 0)),
    PathCmd::LineTo(Point::new(8, 0)),
    PathCmd::LineTo(Point::new(8, 4)),
    PathCmd::LineTo(Point::new(0, 4)),
    PathCmd::Close,
    PathCmd::MoveTo(Point::new(1, 1)),
    PathCmd::LineTo(Point::new(3, 1)),
    PathCmd::LineTo(Point::new(3, 3)),
    PathCmd::LineTo(Point::new(1, 3)),
    PathCmd::Close,
];

fn surface() -> Rgba {
    let target = Frame32::new(8, 4, vec![0xff00_0000u32; 32]).unwrap();
    Embedded::with_layers(target, Vec::new())
}

#[test]
fn oversized_affine_image_obeys_last_deep_path_mask() {
    assert!(fusuma_render::as_rect(&FULL).is_none());
    assert!(fusuma_render::as_rect(&HOLE).is_none());
    for previous in [0, 1, 253, 254, 255, 256] {
        let mut r = surface();
        r.save().unwrap();
        for _ in 0..previous {
            assert!(r.clip_path(&FULL).unwrap());
        }
        // The saved state must preserve all previous masks across an additional clip.
        r.save().unwrap();
        assert!(r.clip_path(&HOLE).unwrap());
        assert!(r.transform(Affine::scale(0.001, 2.0)).unwrap());
        let rgba = [200, 30, 70, 128, 20, 180, 60, 128];
        let image = Image::new(2, 1, &rgba).unwrap();
        r.draw_image_in(&image, Rect::new(0, 0, 5000, 2)).unwrap();
        assert_ne!(
            r.pixel(0, 1),
            Some(Color::BLACK),
            "outside hole at depth {}",
            previous + 1
        );
        assert_eq!(
            r.pixel(1, 1),
            Some(Color::BLACK),
            "hole at depth {}",
            previous + 1
        );
        r.restore().unwrap();
        r.fill_rect(Rect::new(1, 1, 1, 1), 0, Color::WHITE).unwrap();
        assert_eq!(
            r.pixel(1, 1),
            Some(Color::WHITE),
            "restore depth {}",
            previous + 1
        );
        r.restore().unwrap();
    }
}

#[test]
fn oversized_affine_image_obeys_last_deep_mask_layer_without_group_storage() {
    for previous in [0, 254, 255] {
        let mut r = surface();
        r.save().unwrap();
        for _ in 0..previous {
            assert!(r.clip_path(&FULL).unwrap());
        }
        let mut mask = [255u8; 32];
        for y in 1..3 {
            for x in 1..3 {
                mask[y * 8 + x] = 0;
            }
        }
        assert!(r.push_mask_layer(Rect::new(0, 0, 8, 4), &mask).unwrap());
        assert!(r.transform(Affine::scale(0.001, 2.0)).unwrap());
        let rgba = [200, 30, 70, 128, 20, 180, 60, 128];
        let image = Image::new(2, 1, &rgba).unwrap();
        r.draw_image_in(&image, Rect::new(0, 0, 5000, 2)).unwrap();
        assert_ne!(
            r.pixel(0, 1),
            Some(Color::BLACK),
            "outside mask at depth {}",
            previous + 1
        );
        assert_eq!(
            r.pixel(1, 1),
            Some(Color::BLACK),
            "mask at depth {}",
            previous + 1
        );
        r.pop_layer().unwrap();
        r.fill_rect(Rect::new(1, 1, 1, 1), 0, Color::WHITE).unwrap();
        assert_eq!(
            r.pixel(1, 1),
            Some(Color::WHITE),
            "mask-layer restore at depth {}",
            previous + 1
        );
        r.restore().unwrap();
    }
}

#[test]
fn saved_deep_masks_survive_new_clip_and_restore() {
    let mut second_hole = HOLE;
    second_hole[6] = PathCmd::MoveTo(Point::new(3, 1));
    second_hole[7] = PathCmd::LineTo(Point::new(5, 1));
    second_hole[8] = PathCmd::LineTo(Point::new(5, 3));
    second_hole[9] = PathCmd::LineTo(Point::new(3, 3));

    let mut r = surface();
    r.save().unwrap();
    for _ in 0..255 {
        assert!(r.clip_path(&FULL).unwrap());
    }
    assert!(r.clip_path(&HOLE).unwrap()); // 256
    r.save().unwrap();
    assert!(r.clip_path(&FULL).unwrap()); // 257, then restore to 256
    r.restore().unwrap();
    assert!(r.clip_path(&second_hole).unwrap()); // replace the closed mask at 257
    r.fill_rect(Rect::new(0, 0, 8, 4), 0, Color::WHITE).unwrap();
    assert_eq!(r.pixel(0, 1), Some(Color::WHITE));
    assert_eq!(r.pixel(1, 1), Some(Color::BLACK), "saved mask at 256");
    assert_eq!(r.pixel(3, 1), Some(Color::BLACK), "replacement mask at 257");
    assert_eq!(r.pixel(5, 1), Some(Color::WHITE));
    r.restore().unwrap();
    r.fill_rect(Rect::new(1, 1, 1, 1), 0, Color::WHITE).unwrap();
    assert_eq!(r.pixel(1, 1), Some(Color::WHITE));
}

#[test]
fn deep_clip_does_not_change_oversized_stateful_shader_order() {
    use core::cell::RefCell;
    use fusuma_render::{ShaderCx, Uniforms};

    fn draw(previous: usize) -> (Vec<(u32, u32)>, Vec<u32>) {
        let mut r = surface();
        for _ in 0..previous {
            assert!(r.clip_path(&FULL).unwrap());
        }
        assert!(r.clip_path(&HOLE).unwrap());
        assert!(r.transform(Affine::scale(0.001, 2.0)).unwrap());
        let trace = RefCell::new(Vec::new());
        let shader = |x: u32, y: u32, _cx: &ShaderCx| {
            let mut trace = trace.borrow_mut();
            trace.push((x, y));
            Color::rgb((trace.len() % 251) as u8, 80, 120)
        };
        r.draw_shader(Rect::new(0, 0, 5000, 2), 0, &shader, Uniforms::at(0))
            .unwrap();
        (trace.into_inner(), r.target().pixels().to_vec())
    }

    let (shallow_calls, shallow_pixels) = draw(0);
    let (deep_calls, deep_pixels) = draw(255);
    assert_eq!(shallow_calls.len(), 4096 * 2);
    assert_eq!(shallow_calls[0], (0, 0));
    assert_eq!(shallow_calls[4095], (4095, 0));
    assert_eq!(shallow_calls[4096], (0, 1));
    assert_eq!(deep_calls, shallow_calls, "scratch shader order and count");
    assert_eq!(deep_pixels, shallow_pixels, "parent clip after scratch");
}

#[test]
fn deep_antialiased_clip_matches_shallow_for_image_samplers_and_extends() {
    use fusuma_render::{Extend, Sampling};
    const TRIANGLE: [PathCmd; 4] = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(8, 0)),
        PathCmd::LineTo(Point::new(0, 4)),
        PathCmd::Close,
    ];

    fn draw(
        previous: usize,
        clipped: bool,
        sampling: Sampling,
        extend: Option<Extend>,
    ) -> Vec<u32> {
        let mut r = surface();
        for _ in 0..previous {
            assert!(r.clip_path(&FULL).unwrap());
        }
        if clipped {
            assert!(r.clip_path(&TRIANGLE).unwrap());
        }
        assert!(r.transform(Affine::scale(0.001, 2.0)).unwrap());
        let rgba = [200, 30, 70, 180, 20, 180, 60, 80];
        let image = Image::new(2, 1, &rgba).unwrap().sampling(sampling);
        let rect = Rect::new(0, 0, 5000, 2);
        if let Some(extend) = extend {
            r.fill_image(rect, &image, Rect::new(-1, 0, 3, 1), extend)
                .unwrap();
        } else {
            r.draw_image_in(&image, rect).unwrap();
        }
        r.target().pixels().to_vec()
    }

    for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
        for extend in [
            None,
            Some(Extend::Pad),
            Some(Extend::Repeat),
            Some(Extend::Reflect),
        ] {
            let shallow = draw(0, true, sampling, extend);
            let deep = draw(255, true, sampling, extend);
            let uncut = draw(0, false, sampling, extend);
            assert!(
                shallow
                    .iter()
                    .zip(&uncut)
                    .any(|(&a, &b)| a != 0xff00_0000 && a != b),
                "no partially covered witness for {sampling:?} {extend:?}"
            );
            assert_eq!(deep, shallow, "{sampling:?} {extend:?}");
        }
    }
}

#[test]
fn stored_mask_group_keeps_deep_parent_clip_across_pop_and_restore() {
    let target = Frame32::new(8, 4, vec![0xff00_0000u32; 32]).unwrap();
    let mut r = Embedded::with_layers(target, vec![0u32; 32]);
    r.save().unwrap();
    for _ in 0..255 {
        assert!(r.clip_path(&FULL).unwrap());
    }
    assert!(r.clip_path(&HOLE).unwrap());
    assert!(
        r.push_mask_layer(Rect::new(0, 0, 8, 4), &[255u8; 32])
            .unwrap()
    );
    assert!(r.transform(Affine::scale(0.001, 2.0)).unwrap());
    let rgba = [200, 30, 70, 128, 20, 180, 60, 128];
    let image = Image::new(2, 1, &rgba).unwrap();
    r.draw_image_in(&image, Rect::new(0, 0, 5000, 2)).unwrap();
    r.pop_layer().unwrap();
    assert_ne!(r.pixel(0, 1), Some(Color::BLACK));
    assert_eq!(
        r.pixel(1, 1),
        Some(Color::BLACK),
        "parent hole after group pop"
    );
    r.fill_rect(Rect::new(1, 1, 1, 1), 0, Color::WHITE).unwrap();
    assert_eq!(
        r.pixel(1, 1),
        Some(Color::BLACK),
        "parent clip still active"
    );
    r.restore().unwrap();
    r.fill_rect(Rect::new(1, 1, 1, 1), 0, Color::WHITE).unwrap();
    assert_eq!(r.pixel(1, 1), Some(Color::WHITE), "parent clip restored");
}

#[test]
fn bitmap_text_obeys_deep_path_mask() {
    use fusuma_render::TextStyle;
    fn draw(previous: usize, clipped: bool) -> Vec<u32> {
        let mut r = surface();
        for _ in 0..previous {
            assert!(r.clip_path(&FULL).unwrap());
        }
        if clipped {
            assert!(r.clip_path(&HOLE).unwrap());
        }
        r.draw_text("MMMM", Point::new(0, -1), &TextStyle::new(8, Color::WHITE))
            .unwrap();
        r.target().pixels().to_vec()
    }
    let shallow = draw(0, true);
    let deep = draw(255, true);
    let uncut = draw(0, false);
    assert_ne!(shallow, uncut, "text must cover some of the hole");
    assert!(
        shallow.iter().any(|&p| p != 0xff00_0000),
        "text must also paint outside the hole"
    );
    assert_eq!(deep, shallow);
}
