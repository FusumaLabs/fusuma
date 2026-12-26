#![allow(clippy::unwrap_used)]
#![cfg(all(feature = "sumie", feature = "text", feature = "fonts-fusuma"))]
//! Real-font regressions for local ink eligibility and retained damage locality.

use fusuma_render::{Color, Point, Probe, Rect};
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
fn registered_but_inactive_layers_cannot_clip_title_ink() {
    let theme = Theme::FUSUMA.scaled(150);
    let (mut plain, label) = sibling_scene(false);
    let mut left = surface();
    plain.update(&left, &theme, SCREEN);
    let title = plain.rect(label).unwrap();
    plain.paint_frame(&mut left, &theme, SCREEN).unwrap();

    // A closed dialog, a hidden toast and host mode without a surface each sit over
    // nothing, so they must leave a label's ink alone.
    for case in [0, 1, 2] {
        let mut tree = plain.clone();
        let root = tree.root().unwrap();
        match case {
            0 => {
                tree.dialog(Some(root), Style::new()).unwrap();
            }
            1 => {
                tree.toast(Some(root)).unwrap();
            }
            _ => tree.set_host_surfaces(true),
        }
        let mut right = surface();
        tree.invalidate();
        tree.update(&right, &theme, SCREEN);
        assert_eq!(
            tree.rect(label).unwrap(),
            title,
            "case {case} moved the title"
        );
        tree.paint_frame(&mut right, &theme, SCREEN).unwrap();
        assert_pixels(&left, &right, "inactive layer");
    }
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
fn disjoint_toast_keeps_ink_and_incremental_frames_match_fresh() {
    let theme = Theme::FUSUMA.scaled(150);
    let (mut tree, label) = sibling_scene(false);
    let root = tree.root().unwrap();
    let toast = tree.toast(Some(root)).unwrap();
    let mut retained = surface();
    tree.update(&retained, &theme, SCREEN);
    tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
    let rect = tree.rect(label).unwrap();
    assert!(outside_pixels(&retained, rect, theme.colors.background) > 0);

    tree.show_toast(toast, "Saved", 10000);
    for dt in [0, 20, theme.motion.normal_ms] {
        tree.advance(&theme, dt);
        tree.update(&retained, &theme, SCREEN);
        let toast_rect = tree.rect(toast).unwrap();
        assert!(toast_rect.intersect(&rect).is_empty());
        tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
        assert!(
            outside_pixels(&retained, rect, theme.colors.background) > 0,
            "disjoint active toast must not clip the overhang"
        );
        assert_pixels(&retained, &fresh(&tree, &theme), "toast enters");
    }
    tree.hide_toast(toast);
    for dt in [20, theme.motion.normal_ms.saturating_mul(2)] {
        tree.advance(&theme, dt);
        tree.update(&retained, &theme, SCREEN);
        tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
        assert_pixels(&retained, &fresh(&tree, &theme), "toast leaves");
    }
    assert!(!tree.is_toast_shown(toast));
}

#[test]
fn overlapping_toast_lifecycle_matches_fresh_frames() {
    let theme = Theme::FUSUMA.scaled(150);
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Center))
        .unwrap();
    let spacer = tree
        .spacer(Some(root), Style::new().height(Length::Fixed(0)))
        .unwrap();
    let label = tree.label(Some(root), ACCENTED, TextRole::Title).unwrap();
    let toast = tree.toast(Some(root)).unwrap();
    let mut retained = surface();
    tree.show_toast(toast, "Saved", 10000);
    tree.update(&retained, &theme, SCREEN);
    let toast_y = tree.rect(toast).unwrap().y;
    let h = tree.rect(label).unwrap().h;
    let height = (toast_y - 24 - (h / 2) as i32).max(0) as u32;
    tree.set_style(spacer, Style::new().height(Length::Fixed(height)));
    tree.update(&retained, &theme, SCREEN);
    assert!(
        !tree
            .rect(toast)
            .unwrap()
            .intersect(&tree.rect(label).unwrap())
            .is_empty(),
        "fixture must overlap the actual toast panel"
    );
    for dt in [0, 20, theme.motion.normal_ms] {
        tree.advance(&theme, dt);
        tree.update(&retained, &theme, SCREEN);
        tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
        assert_pixels(&retained, &fresh(&tree, &theme), "overlapping toast enters");
    }
    tree.hide_toast(toast);
    for dt in [20, theme.motion.normal_ms.saturating_mul(2)] {
        tree.advance(&theme, dt);
        tree.update(&retained, &theme, SCREEN);
        tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
        assert_pixels(&retained, &fresh(&tree, &theme), "overlapping toast leaves");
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

#[test]
fn steady_disjoint_toast_keeps_counter_damage_local_but_exit_damages_toast() {
    let theme = Theme::FUSUMA.scaled(150);
    let (mut tree, title) = sibling_scene(false);
    let root = tree.root().unwrap();
    let counter = tree.label(Some(root), "12", TextRole::Body).unwrap();
    let toast = tree.toast(Some(root)).unwrap();
    let mut retained = surface();
    tree.update(&retained, &theme, SCREEN);
    let initial_counter = tree.rect(counter).unwrap();
    tree.set_style(
        counter,
        Style::new().width(Length::Fixed(initial_counter.w)),
    );
    tree.show_toast(toast, "Saved", 10_000);
    tree.update(&retained, &theme, SCREEN);
    tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
    tree.advance(&theme, theme.motion.normal_ms);
    tree.update(&retained, &theme, SCREEN);
    tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
    let title_rect = tree.rect(title).unwrap();
    let counter_rect = tree.rect(counter).unwrap();
    let toast_rect = tree.rect(toast).unwrap();
    assert!(toast_rect.intersect(&title_rect).is_empty());
    assert!(toast_rect.intersect(&counter_rect).is_empty());
    assert!(outside_pixels(&retained, title_rect, theme.colors.background) > 0);
    assert_pixels(&retained, &fresh(&tree, &theme), "steady toast");

    tree.set_text(counter, "21");
    tree.update(&retained, &theme, SCREEN);
    assert_eq!(tree.rect(counter).unwrap(), counter_rect);
    tree.paint_frame(&mut retained, &theme, SCREEN)
        .unwrap()
        .unwrap();
    assert_eq!(
        tree.frame_rects(),
        [counter_rect],
        "steady disjoint overlay must not expand the counter's damage"
    );
    assert_pixels(
        &retained,
        &fresh(&tree, &theme),
        "counter under steady toast",
    );

    // Negative control: an overlay that changes is not a disjoint, steady layer.
    // Its exiting shadow and panel have to be redrawn too, not just the counter.
    let before = fresh(&tree, &theme);
    tree.hide_toast(toast);
    tree.advance(&theme, (theme.motion.normal_ms / 2).max(1));
    tree.update(&retained, &theme, SCREEN);
    tree.paint_frame(&mut retained, &theme, SCREEN)
        .unwrap()
        .unwrap();
    let damage = tree.frame_rects();
    assert!(damage.iter().any(|r| !r.intersect(&toast_rect).is_empty()));
    assert!(
        damage.iter().all(|r| *r != SCREEN),
        "toast exit should stay local"
    );
    let after = fresh(&tree, &theme);
    assert_pixels(&retained, &after, "toast exiting");
    let mut changed = 0;
    for y in 0..SCREEN.h as i32 {
        for x in 0..SCREEN.w as i32 {
            if before.pixel(x, y) != after.pixel(x, y) {
                let point = Point::new(x, y);
                assert!(
                    damage.iter().any(|r| r.contains(point)),
                    "changed pixel outside damage at ({x}, {y})"
                );
                changed += 1;
            }
        }
    }
    assert!(changed > 0, "exit must visibly change pixels");
}
