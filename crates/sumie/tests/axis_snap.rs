//! Device-aligned stroke raster and fallback regressions.
#![allow(clippy::unwrap_used)]
#![cfg(feature = "alloc")]
use fusuma_render::{Affine, Color, PathCmd, Point, Probe, Rect, Renderer};

fn path(a: Point, b: Point) -> [PathCmd; 2] {
    [PathCmd::MoveTo(a), PathCmd::LineTo(b)]
}

#[test]
fn quarter_parent_stem_matches_one_translated_round_cap_stroke_and_clip() {
    for w in [4_u32, 8] {
        for (a, b, vertical) in [
            (Point::new(20, 30), Point::new(55, 30), false),
            (Point::new(55, 30), Point::new(20, 30), false),
            (Point::new(30, 20), Point::new(30, 55), true),
            (Point::new(30, 55), Point::new(30, 20), true),
        ] {
            for clip in [Rect::new(0, 0, 96, 96), Rect::new(18, 18, 40, 35)] {
                let bg = Color::rgb(38, 51, 65);
                let ink = Color::rgba(220, 80, 120, 140);
                let mut actual = sumie::new(96, 96).unwrap();
                let mut expected = sumie::new(96, 96).unwrap();
                actual.clear(bg).unwrap();
                expected.clear(bg).unwrap();
                actual.clip(clip).unwrap();
                expected.clip(clip).unwrap();
                assert!(actual.transform(Affine::translate(0.25, 0.25)).unwrap());
                assert!(actual.try_stroke_axis_pixel_aligned(a, b, w, ink).unwrap());
                // The +0.25 parent puts the legacy center at +0.75. Its nearest pixel edge is +1.
                assert!(expected.transform(Affine::translate(0.25, 0.25)).unwrap());
                expected.save().unwrap();
                assert!(expected.transform(Affine::translate(0.25, 0.25)).unwrap());
                expected.stroke_path(&path(a, b), w, ink).unwrap();
                expected.restore().unwrap();
                // The operation must leave both current transform and clipping unchanged.
                let marker = Rect::new(25, 20, 3, 3);
                actual
                    .fill_rect(marker, 0, Color::rgb(7, 199, 101))
                    .unwrap();
                expected
                    .fill_rect(marker, 0, Color::rgb(7, 199, 101))
                    .unwrap();
                for y in 0..96 {
                    for x in 0..96 {
                        assert_eq!(
                            actual.pixel(x, y),
                            expected.pixel(x, y),
                            "w={w} vertical={vertical} clip={clip:?} at {x},{y}"
                        );
                    }
                }
            }
            let mut opaque = sumie::new(96, 96).unwrap();
            opaque.clear(Color::BLACK).unwrap();
            assert!(opaque.transform(Affine::translate(0.25, 0.25)).unwrap());
            assert!(
                opaque
                    .try_stroke_axis_pixel_aligned(a, b, w, Color::WHITE)
                    .unwrap()
            );
            let line: Vec<_> = (30 - w as i32 / 2..=31 + w as i32 / 2)
                .map(|k| {
                    if vertical {
                        opaque.pixel(k, 36).unwrap().r
                    } else {
                        opaque.pixel(36, k).unwrap().r
                    }
                })
                .collect();
            let mut want = vec![0];
            want.extend(vec![255; w as usize]);
            want.push(0);
            assert_eq!(line, want);
        }
    }
}

#[test]
fn declined_requests_leave_pixels_and_state_unchanged() {
    let bg = Color::rgb(15, 22, 38);
    let ink = Color::rgba(225, 70, 50, 140);
    for (xf, a, b, width) in [
        (
            Affine::rotate(1.0, 0.0).then(Affine::translate(80.0, 0.0)),
            Point::new(20, 30),
            Point::new(55, 30),
            4,
        ),
        (
            Affine::translate(0.25, 0.25),
            Point::new(20, 20),
            Point::new(55, 47),
            4,
        ),
        (Affine::IDENTITY, Point::new(20, 30), Point::new(55, 30), 3),
        (Affine::IDENTITY, Point::new(20, 30), Point::new(20, 30), 4),
        (
            Affine::scale(2.0, 2.0),
            Point::new(10, 15),
            Point::new(28, 15),
            4,
        ),
    ] {
        let mut actual = sumie::new(96, 96).unwrap();
        let mut expected = sumie::new(96, 96).unwrap();
        actual.clear(bg).unwrap();
        expected.clear(bg).unwrap();
        assert!(actual.transform(xf).unwrap());
        assert!(expected.transform(xf).unwrap());
        assert!(
            !actual
                .try_stroke_axis_pixel_aligned(a, b, width, ink)
                .unwrap()
        );
        actual.stroke_path(&path(a, b), width, ink).unwrap();
        expected.stroke_path(&path(a, b), width, ink).unwrap();
        if a != b {
            assert!(
                (0..96).any(|y| (0..96).any(|x| actual.pixel(x, y) != Some(bg))),
                "case must paint pixels: {xf:?}"
            );
        }
        for y in 0..96 {
            for x in 0..96 {
                assert_eq!(
                    actual.pixel(x, y),
                    expected.pixel(x, y),
                    "{xf:?} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn large_local_coordinates_preserve_the_whole_translated_cap() {
    let mut actual = sumie::new(96, 96).unwrap();
    let mut expected = sumie::new(96, 96).unwrap();
    let ink = Color::rgba(220, 80, 120, 140);
    actual.clear(Color::BLACK).unwrap();
    expected.clear(Color::BLACK).unwrap();
    assert!(
        actual
            .transform(Affine::translate(-999_999.75, 0.25))
            .unwrap()
    );
    assert!(
        actual
            .try_stroke_axis_pixel_aligned(
                Point::new(1_000_020, 30),
                Point::new(1_000_055, 30),
                4,
                ink
            )
            .unwrap()
    );
    assert!(expected.transform(Affine::translate(-0.5, -0.5)).unwrap());
    expected
        .stroke_path(&path(Point::new(21, 31), Point::new(56, 31)), 4, ink)
        .unwrap();
    for y in 0..96 {
        for x in 0..96 {
            assert_eq!(actual.pixel(x, y), expected.pixel(x, y), "{x},{y}");
        }
    }
}

#[test]
fn unsuitable_widths_and_out_of_bound_coordinates_decline_without_drawing() {
    let mut r = sumie::new(96, 96).unwrap();
    r.clear(Color::BLACK).unwrap();
    for (a, b, w) in [
        (Point::new(20, 30), Point::new(55, 30), 0),
        (Point::new(20, 30), Point::new(55, 30), 1026),
        (Point::new(2_000_001, 30), Point::new(2_000_002, 30), 4),
    ] {
        assert!(
            !r.try_stroke_axis_pixel_aligned(a, b, w, Color::WHITE)
                .unwrap()
        );
    }
    for y in 0..96 {
        for x in 0..96 {
            assert_eq!(r.pixel(x, y), Some(Color::BLACK));
        }
    }
}

#[test]
fn subpixel_values_either_side_of_a_half_tie_choose_the_nearest_pixel() {
    for (offset, expected_delta) in [
        (-1.001_f32, -1.5_f32),
        (-1.0, -1.5),
        (-0.999, -0.5),
        (-0.001, -0.5),
        (0.0, -0.5),
        (0.001, 0.5),
        (1.0, 0.5),
        (1.001, 1.5),
    ] {
        let mut actual = sumie::new(96, 96).unwrap();
        let mut expected = sumie::new(96, 96).unwrap();
        actual.clear(Color::BLACK).unwrap();
        expected.clear(Color::BLACK).unwrap();
        assert!(actual.transform(Affine::translate(offset, offset)).unwrap());
        let a = Point::new(20, 30);
        let b = Point::new(55, 30);
        assert!(
            actual
                .try_stroke_axis_pixel_aligned(a, b, 4, Color::WHITE)
                .unwrap()
        );
        assert!(
            expected
                .transform(Affine::translate(expected_delta, expected_delta))
                .unwrap()
        );
        expected.stroke_path(&path(a, b), 4, Color::WHITE).unwrap();
        for y in 0..96 {
            for x in 0..96 {
                assert_eq!(
                    actual.pixel(x, y),
                    expected.pixel(x, y),
                    "offset {offset}: {x},{y}"
                );
            }
        }
    }
}
