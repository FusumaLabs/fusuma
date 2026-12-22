#![allow(clippy::unwrap_used)]
//! Navigation controls follow theme spacing across rebuilds without changing controlled actions.
use fusuma::render::{Point, Rect};
use fusuma::{Host, View, breadcrumbs, lazy, segmented};
use fusuma_ui::{CellMeasure, Density, Length, NodeId, Pointer, Style, Theme, Tree};

const LABELS: [&str; 3] = ["Home", "Library", "Current"];
const BOUNDS: Rect = Rect::new(0, 0, 1000, 1000);

fn choose(index: usize) -> u32 {
    index as u32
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

fn tap(tree: &mut Tree<32>, host: &Host<u32, 16>, node: NodeId) -> Option<u32> {
    let r = tree.rect(node).unwrap();
    let p = Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32);
    tree.pointer(Pointer::Down(p));
    tree.pointer(Pointer::Up(p));
    tree.pointer(Pointer::Leave);
    let event = tree.pop_action()?;
    host.message(tree, event)
}

fn check<V: View<u32>>(view: &V, segment: bool, action: u32) {
    let mut tree = Tree::<32>::new();
    let root = tree
        .column(None, Style::new().width(Length::Fixed(900)))
        .unwrap();
    let mut host = Host::<u32, 16>::new();
    let mut identity = None;
    for theme in themes() {
        host.sync_themed(&mut tree, Some(root), view, &theme)
            .unwrap();
        tree.update(&CellMeasure, &theme, BOUNDS);
        let bar = tree.first_child(root).unwrap();
        let first = tree.first_child(bar).unwrap();
        let second = tree.next_sibling(first).unwrap();
        if let Some(old) = identity {
            assert_eq!(old, (bar, first, second));
        }
        identity = Some((bar, first, second));
        let a = tree.rect(first).unwrap();
        let b = tree.rect(second).unwrap();
        let gap = if segment {
            theme.component_spacing().xs
        } else {
            theme.component_spacing().sm
        };
        assert_eq!(b.x - a.right(), gap as i32);
        if segment {
            assert_eq!(a.x - tree.rect(bar).unwrap().x, gap as i32);
            assert!(tree.is_checked(second));
            assert_eq!(tap(&mut tree, &host, first), Some(action));
        } else {
            assert_eq!(tap(&mut tree, &host, first), Some(action));
        }
    }
}

#[test]
fn segmented_and_breadcrumbs_follow_themes_and_preserve_actions() {
    check(&segmented(&LABELS, 1, choose), true, 0);
    check(&breadcrumbs(&LABELS, choose), false, 0);
}

#[test]
fn cached_navigation_revisits_theme_changes() {
    check(&lazy(&0, || segmented(&LABELS, 1, choose)), true, 0);
    check(&lazy(&0, || breadcrumbs(&LABELS, choose)), false, 0);
}

#[test]
fn breadcrumb_actions_repeat_without_rebuild_and_through_unchanged_lazy_sync() {
    let mut tree = Tree::<32>::new();
    let root = tree
        .column(None, Style::new().width(Length::Fixed(900)))
        .unwrap();
    let mut host = Host::<u32, 16>::new();
    let view = lazy(&0, || breadcrumbs(&LABELS, choose));
    host.sync_themed(&mut tree, Some(root), &view, &Theme::FUSUMA)
        .unwrap();
    tree.update(&CellMeasure, &Theme::FUSUMA, BOUNDS);
    let bar = tree.first_child(root).unwrap();
    let first = tree.first_child(bar).unwrap();
    let sem = tree.semantic(first).unwrap();
    assert_eq!(sem.role, fusuma_ui::Role::Button);
    assert_eq!(sem.selected, None);
    assert_eq!(tap(&mut tree, &host, first), Some(0));
    assert_eq!(tap(&mut tree, &host, first), Some(0));
    host.sync_themed(&mut tree, Some(root), &view, &Theme::FUSUMA)
        .unwrap();
    assert_eq!(tree.first_child(bar), Some(first));
    tree.update(&CellMeasure, &Theme::FUSUMA, BOUNDS);
    assert_eq!(tap(&mut tree, &host, first), Some(0));
    assert_eq!(tree.semantic(first).unwrap().selected, None);
}
