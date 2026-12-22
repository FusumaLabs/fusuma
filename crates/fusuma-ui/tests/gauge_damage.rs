#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Gauge text cannot leave stale pixels outside its retained node damage.

use fusuma_render::{Color, Font, Point, Probe, Rect, Renderer};
use fusuma_ui::{CrossAlign, NodeId, Style, TextRole, Theme, Tree};
use sumie::Rgba;

const SCREEN: Rect = Rect::new(0, 0, 640, 200);
const LONG: &str = "MMMMMMMMMMMMMMMM";

fn surface() -> Rgba {
    sumie::new(SCREEN.w, SCREEN.h).unwrap()
}

fn theme() -> Theme {
    let mut theme = Theme::DARK;
    theme.fonts.body = Font::Bitmap;
    theme.text.body = fusuma_ui::RoleMetrics::new(23, 28, 0);
    theme
}

fn scene(text: &str) -> (Tree<8>, NodeId) {
    let mut tree = Tree::new();
    let root = tree
        .column(None, Style::new().padding(64).align(CrossAlign::Center))
        .unwrap();
    let gauge = tree.gauge(Some(root), 600, text).unwrap();
    (tree, gauge)
}

fn pixels(surface: &Rgba) -> Vec<Color> {
    (0..SCREEN.h as i32)
        .flat_map(|y| (0..SCREEN.w as i32).map(move |x| (x, y)))
        .map(|(x, y)| surface.pixel(x, y).unwrap())
        .collect()
}

#[test]
fn changing_overwide_gauge_text_matches_an_independent_full_frame() {
    let theme = theme();
    let (mut tree, gauge) = scene(LONG);
    let mut retained = surface();
    tree.update(&retained, &theme, SCREEN);
    let rect = tree.rect(gauge).unwrap();
    assert!(rect.w > 0 && rect.h > 0);
    assert_eq!(
        tree.paint_frame(&mut retained, &theme, SCREEN).unwrap(),
        Some(SCREEN)
    );
    let before = pixels(&retained);

    // Independently prove the font/placement fixture has visible ink outside
    // the gauge, without asserting that the widget should expose that ink.
    let style = theme.text_style(TextRole::Body);
    let size = retained.measure_text(LONG, &style);
    assert!(
        size.w > rect.w,
        "fixture must exceed gauge: {size:?} {rect:?}"
    );
    let side = rect.w.min(rect.h);
    let square = Rect::new(
        rect.x + (rect.w.saturating_sub(side) / 2) as i32,
        rect.y + (rect.h.saturating_sub(side) / 2) as i32,
        side,
        side,
    );
    let at = Point::new(
        square.x + (side as i32 - size.w as i32) / 2,
        square.y + (side as i32 - size.h as i32) / 2,
    );
    let mut uncut = surface();
    uncut.clear(Color::BLACK).unwrap();
    uncut.draw_text(LONG, at, &style).unwrap();
    let mut outside = 0;
    for y in 0..SCREEN.h as i32 {
        for x in 0..SCREEN.w as i32 {
            if !rect.contains(Point::new(x, y)) && uncut.pixel(x, y).unwrap() != Color::BLACK {
                outside += 1;
            }
        }
    }
    assert!(outside > 0, "the raw rendered text must leave the gauge");

    tree.set_text(gauge, "");
    tree.update(&retained, &theme, SCREEN);
    assert_eq!(tree.rect(gauge), Some(rect));
    let damage = tree
        .paint_frame(&mut retained, &theme, SCREEN)
        .unwrap()
        .unwrap();
    assert_ne!(damage, SCREEN, "must exercise a retained partial repaint");
    assert_eq!(damage.intersect(&rect), rect, "gauge must be damaged");
    let after = pixels(&retained);

    let (mut fresh_tree, _) = scene("");
    let mut fresh = surface();
    fresh_tree.update(&fresh, &theme, SCREEN);
    assert_eq!(
        fresh_tree.paint_frame(&mut fresh, &theme, SCREEN).unwrap(),
        Some(SCREEN)
    );
    let full = pixels(&fresh);
    assert!(before.iter().zip(&full).any(|(a, b)| a != b));
    for (i, ((old, updated), full)) in before.iter().zip(&after).zip(&full).enumerate() {
        let p = Point::new(
            (i % SCREEN.w as usize) as i32,
            (i / SCREEN.w as usize) as i32,
        );
        if !damage.contains(p) {
            assert_eq!(
                updated, old,
                "partial repaint changed {p:?} outside {damage:?}"
            );
        }
        assert_eq!(
            updated, full,
            "stale gauge text at {p:?}, gauge={rect:?}, damage={damage:?}"
        );
    }
}

#[test]
fn gauge_text_keeps_the_callers_existing_clip() {
    let theme = theme();
    let sentinel = Color::rgb(7, 11, 13);
    let clip = Rect::new(312, 96, 12, 12);
    let (mut full_tree, _) = scene(LONG);
    let mut full = surface();
    full.clear(sentinel).unwrap();
    full_tree.update(&full, &theme, SCREEN);
    full_tree.paint(&mut full, &theme).unwrap();

    let (mut clipped_tree, gauge) = scene(LONG);
    let mut clipped = surface();
    clipped.clear(sentinel).unwrap();
    clipped_tree.update(&clipped, &theme, SCREEN);
    assert_eq!(clip.intersect(&clipped_tree.rect(gauge).unwrap()), clip);
    clipped.save().unwrap();
    clipped.clip(clip).unwrap();
    clipped_tree.paint(&mut clipped, &theme).unwrap();
    clipped.restore().unwrap();
    let mut changed_inside = 0;
    for y in 0..SCREEN.h as i32 {
        for x in 0..SCREEN.w as i32 {
            let p = Point::new(x, y);
            let actual = clipped.pixel(x, y).unwrap();
            if clip.contains(p) {
                let expected = full.pixel(x, y).unwrap();
                assert_eq!(actual, expected, "inside parent clip at {p:?}");
                changed_inside += usize::from(actual != sentinel);
            } else {
                assert_eq!(actual, sentinel, "paint escaped parent clip at {p:?}");
            }
        }
    }
    assert!(changed_inside > 0, "caller clip must cover painted content");
}
