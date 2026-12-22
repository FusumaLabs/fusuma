#![allow(clippy::unwrap_used)]
//! Pagination updates its themed gap without losing flow sizing or controlled actions.
use fusuma::render::Rect;
use fusuma::{Host, View, lazy, pagination};
use fusuma_ui::{Assist, Assisted, CellMeasure, Density, Length, Style, Theme, Tree};

const BOUNDS: Rect = Rect::new(0, 0, 1000, 1000);
fn page(n: u32) -> u32 {
    n
}

fn themes() -> [Theme; 7] {
    let mut custom = Theme::FUSUMA;
    custom.spacing.xs = 3;
    custom.spacing.sm = 11;
    custom.spacing.md = 17;
    [
        custom,
        Theme::FUSUMA,
        Theme::MATERIAL3,
        Theme::MATERIAL3.scaled(200),
        custom.with_density(Density::Compact),
        Theme::CELLS,
        custom,
    ]
}

fn check_wide<V: View<u32>>(view: &V) {
    let mut tree = Tree::<24>::new();
    let root = tree
        .column(None, Style::new().width(Length::Fixed(900)))
        .unwrap();
    let mut host = Host::<u32, 16>::new();
    let mut ids = None;
    for theme in themes() {
        host.sync_themed(&mut tree, Some(root), view, &theme)
            .unwrap();
        tree.update(&CellMeasure, &theme, BOUNDS);
        let bar = tree.first_child(root).unwrap();
        let prev = tree.first_child(bar).unwrap();
        let first = tree.next_sibling(prev).unwrap();
        let second = tree.next_sibling(first).unwrap();
        if let Some(old) = ids {
            assert_eq!(old, (bar, prev, first, second));
        }
        ids = Some((bar, prev, first, second));
        let a = tree.rect(prev).unwrap();
        let b = tree.rect(first).unwrap();
        assert_eq!(a.y, b.y);
        assert_eq!(b.x - a.right(), theme.component_spacing().sm as i32);
        assert!(!tree.is_disabled(prev));
        assert_eq!(tree.semantic(second).unwrap().name, "2");
        assert_eq!(tree.assist(Assist::Click(second)), Assisted::Done);
        let event = tree.pop_action().unwrap();
        assert_eq!(host.message(&tree, event), Some(2));
    }
}

#[test]
fn wide_pagination_uses_theme_gap_and_keeps_actions() {
    check_wide(&pagination(2, 3, page));
    check_wide(&lazy(&0, || pagination(2, 3, page)));
}

#[cfg(feature = "box-model")]
#[test]
fn narrow_row_keeps_automatic_flow_shrink_across_theme_rebuilds() {
    let mut tree = Tree::<24>::new();
    let root = tree
        .row(None, Style::new().width(Length::Fixed(200)))
        .unwrap();
    let sibling = tree
        .spacer(Some(root), Style::new().width(Length::Fixed(80)))
        .unwrap();
    let mut host = Host::<u32, 16>::new();
    let mut small = Theme::FUSUMA;
    small.spacing.sm = 3;
    let mut large = small;
    large.spacing.sm = 11;
    let view = pagination(2, 3, page);
    let mut id = None;
    for theme in [small, large, small] {
        host.sync_themed(&mut tree, Some(root), &view, &theme)
            .unwrap();
        // Root layout takes its width from the viewport, not its Style width.
        tree.update(&CellMeasure, &theme, Rect::new(0, 0, 200, BOUNDS.h));
        let bar = tree.next_sibling(sibling).unwrap();
        if let Some(old) = id {
            assert_eq!(old, bar);
        }
        id = Some(bar);
        let parent = tree.rect(root).unwrap();
        let flow = tree.rect(bar).unwrap();
        let sibling_rect = tree.rect(sibling).unwrap();
        assert!(flow.x >= sibling_rect.right());
        assert!(
            flow.right() <= parent.right(),
            "flow lost its row shrink: {flow:?} in {parent:?}"
        );
        let visible: Vec<_> = tree
            .children(bar)
            .filter(|child| !tree.is_hidden(*child))
            .collect();
        assert_eq!(visible.len(), 5, "two arrows and three page buttons");
        let width_sum: u32 = visible.iter().map(|id| tree.rect(*id).unwrap().w).sum();
        let one_line = width_sum + (visible.len() as u32 - 1) * theme.component_spacing().sm;
        let room = (parent.right() - sibling_rect.right()) as u32;
        assert!(
            one_line > room,
            "fixture must require wrapping: {one_line}px needed, {room}px available"
        );
        let first_rect = tree.rect(visible[0]).unwrap();
        assert!(
            visible
                .iter()
                .any(|child| tree.rect(*child).unwrap().y > first_rect.y),
            "narrow flow must wrap"
        );
    }
}
