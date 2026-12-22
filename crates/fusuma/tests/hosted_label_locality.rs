#![allow(clippy::unwrap_used)]
#![cfg(all(feature = "sumie", feature = "text", feature = "fonts-fusuma"))]
//! Real-font regressions for local ink eligibility and retained damage locality.

use fusuma_render::{Color, Point, Probe, Rect, Renderer};
use fusuma_ui::{CrossAlign, Length, NodeId, Style, TextRole, Theme, Tree};
use sumie::Rgba;

const SCREEN: Rect = Rect::new(0, 0, 1600, 1200);
const ACCENTED: &str = "ÎÉlévation Î";
const PLAIN: &str = "Hi";

fn surface() -> Rgba {
    let mut r = sumie::new(SCREEN.w, SCREEN.h).unwrap();
    r.set_fonts(fusuma::fonts::FontSet::choose(Some("fusuma"), None, None).unwrap());
    r.set_run_time_text(true);
    r
}

fn fresh<const N: usize>(tree: &Tree<N>, theme: &Theme) -> Rgba {
    let mut tree = tree.clone();
    let mut result = surface();
    tree.invalidate();
    tree.update(&result, theme, SCREEN);
    tree.paint_frame(&mut result, theme, SCREEN).unwrap();
    result
}

fn assert_pixels(a: &Rgba, b: &Rgba, context: &str) {
    for y in 0..SCREEN.h as i32 {
        for x in 0..SCREEN.w as i32 {
            assert_eq!(a.pixel(x, y), b.pixel(x, y), "{context} at ({x}, {y})");
        }
    }
}

/// Count actual drawn pixels immediately outside one box. The gap around the
/// first title must keep every other allocation out of this witness region.
fn outside_pixels(r: &Rgba, rect: Rect, background: Color) -> usize {
    let outer = Rect::new(rect.x - 12, rect.y - 12, rect.w + 24, rect.h + 24).intersect(&SCREEN);
    (outer.y..outer.bottom())
        .flat_map(|y| (outer.x..outer.right()).map(move |x| (x, y)))
        .filter(|&(x, y)| !rect.contains(Point::new(x, y)) && r.pixel(x, y).unwrap() != background)
        .count()
}

fn sibling_scene(scroll: bool) -> (Tree<8>, NodeId) {
    let mut tree = Tree::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    tree.set_gap(root, 48);
    let label = tree.label(Some(root), ACCENTED, TextRole::Title).unwrap();
    let style = Style::new()
        .width(Length::Fixed(80))
        .height(Length::Fixed(40));
    let sibling = if scroll {
        tree.scroll(Some(root), style).unwrap()
    } else {
        tree.column(Some(root), style).unwrap()
    };
    tree.label(Some(sibling), " ", TextRole::Body).unwrap();
    (tree, label)
}

#[test]
fn unrelated_scroll_sibling_cannot_clip_title_ink() {
    let theme = Theme::FUSUMA.scaled(150);
    let (mut regular, regular_label) = sibling_scene(false);
    let (mut scrolled, scrolled_label) = sibling_scene(true);
    let mut left = surface();
    let mut right = surface();
    regular.update(&left, &theme, SCREEN);
    scrolled.update(&right, &theme, SCREEN);
    let title = regular.rect(regular_label).unwrap();
    assert_eq!(
        title,
        scrolled.rect(scrolled_label).unwrap(),
        "title geometry differs"
    );
    regular.paint_frame(&mut left, &theme, SCREEN).unwrap();
    scrolled.paint_frame(&mut right, &theme, SCREEN).unwrap();
    assert!(
        outside_pixels(&left, title, theme.colors.background) > 0,
        "the regular sibling scene must contain real title overhang"
    );
    assert_pixels(&left, &right, "unrelated scroll sibling");
}

#[test]
fn scrolling_a_disjoint_viewport_keeps_title_ink_and_reuses_pixels() {
    let theme = Theme::FUSUMA.scaled(150);
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    tree.set_gap(root, 48);
    let title = tree.label(Some(root), ACCENTED, TextRole::Title).unwrap();
    let scroll = tree
        .scroll(
            Some(root),
            Style::new()
                .width(Length::Fixed(240))
                .height(Length::Fixed(50)),
        )
        .unwrap();
    for text in ["First row", "Second row", "Third row"] {
        tree.label(Some(scroll), text, TextRole::Title).unwrap();
    }
    let mut retained = surface();
    tree.update(&retained, &theme, SCREEN);
    tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
    let title = tree.rect(title).unwrap();
    let viewport = tree.rect(scroll).unwrap();
    assert!(outside_pixels(&retained, title, theme.colors.background) > 0);
    assert!(tree.scroll_max(scroll).unwrap() >= 12);
    for offset in [12, 0] {
        tree.scroll_to(scroll, offset);
        tree.update(&retained, &theme, SCREEN);
        assert_eq!(
            tree.paint_frame(&mut retained, &theme, SCREEN).unwrap(),
            Some(viewport)
        );
        let draws = tree.frame_rects();
        let drawn: u64 = draws.iter().map(|r| u64::from(r.w) * u64::from(r.h)).sum();
        assert!(
            drawn > 0 && drawn < u64::from(viewport.w) * u64::from(viewport.h),
            "disjoint title must not disable strip repaint: {draws:?}"
        );
        assert_pixels(
            &retained,
            &fresh(&tree, &theme),
            "scroll shift beside title",
        );
    }
}

fn counter_damage(count: usize, title: &str) -> (u64, Rect) {
    let theme = Theme::FUSUMA.scaled(150);
    let mut tree = Tree::<128>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    tree.set_gap(root, 24);
    let mut first = None;
    for row_index in 0..count.div_ceil(8) {
        // Leave genuine room inside the row's ancestor allocation for signed ink.
        let row = tree.row(Some(root), Style::new().padding(12)).unwrap();
        tree.set_gap(row, 24);
        for _ in 0..(count - row_index * 8).min(8) {
            let id = tree.label(Some(row), title, TextRole::Title).unwrap();
            first.get_or_insert(id);
        }
    }
    let counter = tree.label(Some(root), "12", TextRole::Body).unwrap();
    let mut retained = surface();
    tree.update(&retained, &theme, SCREEN);
    // Force the counter's footprint to be independent of the two glyph advances.
    let old_counter = tree.rect(counter).unwrap();
    tree.set_style(counter, Style::new().width(Length::Fixed(old_counter.w)));
    tree.update(&retained, &theme, SCREEN);
    tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
    let counter_rect = tree.rect(counter).unwrap();
    assert!(SCREEN.contains(Point::new(counter_rect.x, counter_rect.y)));
    assert!(
        counter_rect.bottom() <= SCREEN.bottom(),
        "counter must fit the screen"
    );
    if title == ACCENTED {
        let label_rect = tree.rect(first.unwrap()).unwrap();
        assert!(
            outside_pixels(&retained, label_rect, theme.colors.background) > 0,
            "accented title must paint actual ink outside its allocation"
        );
    }
    tree.set_text(counter, "21");
    tree.update(&retained, &theme, SCREEN);
    assert_eq!(
        tree.rect(counter).unwrap(),
        counter_rect,
        "same-size counter change"
    );
    tree.paint_frame(&mut retained, &theme, SCREEN)
        .unwrap()
        .unwrap();
    let draws = tree.frame_rects();
    assert_eq!(draws, [counter_rect], "only the counter should be damaged");
    let area = u64::from(counter_rect.w) * u64::from(counter_rect.h);
    assert_pixels(
        &retained,
        &fresh(&tree, &theme),
        "counter incremental vs full",
    );
    (area, counter_rect)
}

#[test]
fn unrelated_accented_titles_do_not_amplify_counter_damage() {
    for count in [1, 8, 32, 96] {
        let (plain_area, plain_counter) = counter_damage(count, PLAIN);
        let (accented_area, accented_counter) = counter_damage(count, ACCENTED);
        assert_eq!(
            plain_counter, accented_counter,
            "counter geometry for {count} titles"
        );
        assert_eq!(
            accented_area, plain_area,
            "{count} unrelated titles: accented damage {accented_area}, plain damage {plain_area}"
        );
    }
}
