#![allow(clippy::unwrap_used)]
#![cfg(all(feature = "sumie", feature = "text", feature = "fonts-fusuma"))]
//! Full glyph coverage through an actual retained label, independent of the label's chosen origin.

use fusuma_render::{Color, Point, Probe, Rect, Renderer};
use fusuma_ui::{CrossAlign, Style, TextRole, Theme, Tree};
use sumie::Rgba;

const SCREEN: Rect = Rect::new(0, 0, 800, 220);

fn surface() -> Rgba {
    let mut r = sumie::new(SCREEN.w, SCREEN.h).unwrap();
    r.set_fonts(fusuma::fonts::FontSet::choose(Some("fusuma"), None, None).unwrap());
    r.set_run_time_text(true);
    r
}

/// Crop to non-background pixels, retaining the exact color of every pixel in the crop.
/// Normalizing position allows the label to reserve optical insets without weakening the
/// glyph-pixel oracle. Both images still have to contain precisely the same shape and colors.
fn ink(r: &Rgba, background: Color) -> (u32, u32, Vec<Color>) {
    let mut left = SCREEN.w;
    let mut top = SCREEN.h;
    let mut right = 0;
    let mut bottom = 0;
    for y in 0..SCREEN.h {
        for x in 0..SCREEN.w {
            if r.pixel(x as i32, y as i32).unwrap() != background {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    assert!(
        left < right && top < bottom,
        "the fixture must draw visible ink"
    );
    // The full reference and the hosted label must have surrounding room, so an
    // off-surface truncation cannot be mistaken for a legitimate tight crop.
    assert!(left > 0 && top > 0 && right < SCREEN.w && bottom < SCREEN.h);
    let mut pixels = Vec::new();
    for y in top..bottom {
        for x in left..right {
            pixels.push(r.pixel(x as i32, y as i32).unwrap());
        }
    }
    (right - left, bottom - top, pixels)
}

#[test]
fn regression_hosted_labels_keep_all_signed_ink_when_room_is_available() {
    let samples = [
        (TextRole::Caption, "Ăă Șș Țț café naïve"),
        (TextRole::Caption, "Hello il1 | AV 08:42"),
        (TextRole::Body, "jfj ÉÅgjypq"),
        (TextRole::Body, "Hello il1 | AV 08:42"),
        (TextRole::Title, "ÎÉlévation Î"),
    ];
    let mut failures = Vec::new();
    let mut cases = 0;
    for scale in [100, 125, 150, 175, 200] {
        let theme = Theme::FUSUMA.scaled(scale);
        for (role, text) in samples {
            let mut reference = surface();
            reference.clear(theme.colors.background).unwrap();
            reference
                .draw_text(text, Point::new(48, 48), &theme.text_style(role))
                .unwrap();

            let mut tree = Tree::<8>::new();
            let root = tree
                .column(None, Style::new().padding(24).align(CrossAlign::Start))
                .unwrap();
            let label = tree.label(Some(root), text, role).unwrap();
            let mut actual = surface();
            tree.update(&actual, &theme, SCREEN);
            let rect = tree.rect(label).unwrap();
            assert!(rect.x >= 24 && rect.y >= 24 && rect.right() < SCREEN.right());
            assert_eq!(
                tree.paint_frame(&mut actual, &theme, SCREEN).unwrap(),
                Some(SCREEN)
            );
            let actual_ink = ink(&actual, theme.colors.background);
            let reference_ink = ink(&reference, theme.colors.background);
            if actual_ink != reference_ink {
                failures.push((
                    scale,
                    role,
                    text,
                    rect,
                    (actual_ink.0, actual_ink.1),
                    (reference_ink.0, reference_ink.1),
                ));
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 25);
    assert!(
        failures.is_empty(),
        "hosted ink differs from direct ink: {failures:?}"
    );
}

fn assert_pixels_equal(a: &Rgba, b: &Rgba, context: &str) {
    for y in 0..SCREEN.h as i32 {
        for x in 0..SCREEN.w as i32 {
            assert_eq!(a.pixel(x, y), b.pixel(x, y), "{context} at ({x}, {y})");
        }
    }
}

fn fresh_frame(tree: &Tree<8>, theme: &Theme) -> Rgba {
    let mut copy = tree.clone();
    let mut result = surface();
    copy.invalidate();
    copy.update(&result, theme, SCREEN);
    copy.paint_frame(&mut result, theme, SCREEN).unwrap();
    result
}

#[test]
fn regression_hosted_ink_repaints_same_box_replacement_and_removal() {
    let mut theme = Theme::FUSUMA.scaled(150);
    // Deliberately guarantee an overhang instead of relying on the default role's current ppem.
    theme.text.title = fusuma_ui::RoleMetrics::new(53, 64, 0);
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let label = tree
        .label(Some(root), "ÎÉlévation Î", TextRole::Title)
        .unwrap();
    let mut actual = surface();
    tree.update(&actual, &theme, SCREEN);
    // Pin the original advance width, not an arbitrary width that may truncate the
    // original run or absorb its overhang. The replacement below is shorter.
    let width = tree.rect(label).unwrap().w;
    tree.set_style(label, Style::new().width(fusuma_ui::Length::Fixed(width)));
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let original = tree.rect(label).unwrap();
    let outside = (0..SCREEN.h as i32)
        .flat_map(|y| (0..SCREEN.w as i32).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            !original.contains(Point::new(x, y))
                && actual.pixel(x, y).unwrap() != theme.colors.background
        })
        .count();
    assert!(
        outside > 0,
        "the fixture must actually paint outside its label"
    );
    let before = fresh_frame(&tree, &theme);
    assert_pixels_equal(&actual, &before, "first frame");
    tree.set_text(label, "Élévation");
    tree.update(&actual, &theme, SCREEN);
    assert_eq!(
        tree.rect(label).unwrap(),
        original,
        "same-footprint precondition"
    );
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let expected = fresh_frame(&tree, &theme);
    assert_pixels_equal(&actual, &expected, "same-footprint replacement");
    assert!(tree.remove(label));
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let expected = fresh_frame(&tree, &theme);
    assert_pixels_equal(&actual, &expected, "label removal");
}

#[test]
fn regression_raw_region_retires_hosted_overhang_to_the_clipped_path() {
    let mut theme = Theme::FUSUMA.scaled(150);
    // Deliberately guarantee an overhang instead of relying on the default role's current ppem.
    theme.text.title = fusuma_ui::RoleMetrics::new(53, 64, 0);
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let label = tree
        .label(Some(root), "ÎÉlévation Î", TextRole::Title)
        .unwrap();
    let mut actual = surface();
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    tree.set_text(label, "Élévation Î");
    tree.update(&actual, &theme, SCREEN);
    let region = tree.take_damage_in(SCREEN).expect("changed label");
    actual.save().unwrap();
    actual.clip(region).unwrap();
    actual.clear(theme.colors.background).unwrap();
    tree.paint_region(&mut actual, &theme, region).unwrap();
    actual.restore().unwrap();
    let mut expected = surface();
    expected.clear(theme.colors.background).unwrap();
    let mut copy = tree.clone();
    copy.paint(&mut expected, &theme).unwrap();
    assert_pixels_equal(&actual, &expected, "raw region retires overhang");
    tree.set_text(label, "ÎÉlévation Î");
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let expected = fresh_frame(&tree, &theme);
    assert_pixels_equal(&actual, &expected, "hosted frame resumes after raw region");
}

#[test]
fn regression_hosted_ink_respects_translated_caller_clip() {
    let mut theme = Theme::FUSUMA;
    theme.text.title = fusuma_ui::RoleMetrics::new(53, 64, 0);
    let text = "ÎÉlévation Î";
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let label = tree.label(Some(root), text, TextRole::Title).unwrap();
    let mut actual = surface();
    tree.update(&actual, &theme, SCREEN);
    let rect = tree.rect(label).unwrap();
    let style = theme.text_style(TextRole::Title);
    let size = actual.measure_text(text, &style);
    let at = Point::new(rect.x, rect.y + (rect.h as i32 - size.h as i32) / 2);
    let clip = Rect::new(rect.x, 0, 360, SCREEN.h);
    actual.clear(theme.colors.background).unwrap();
    actual.save().unwrap();
    actual.translate(7, 3).unwrap();
    actual.clip(clip).unwrap();
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    actual.restore().unwrap();

    let mut reference = surface();
    reference.clear(theme.colors.background).unwrap();
    reference.save().unwrap();
    reference.translate(7, 3).unwrap();
    reference.clip(clip).unwrap();
    reference.draw_text(text, at, &style).unwrap();
    reference.restore().unwrap();
    assert_pixels_equal(&actual, &reference, "translated caller clip");
}
