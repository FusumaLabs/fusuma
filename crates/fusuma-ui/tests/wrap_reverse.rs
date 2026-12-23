//! Toolkit wrap-reverse uses the same cross-axis reflection as the generic walk.
use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{Length, Style, Theme, Tree};

struct MeasureOnly;
impl Measure for MeasureOnly {
    fn measure_text(&self, _: &str, _: &TextStyle) -> Size {
        Size::new(0, 0)
    }
}

fn fixed(w: u32, h: u32) -> Style {
    Style::new()
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
}

#[test]
fn row_reverse_cross_axis_preserves_order_and_incremental_updates() {
    let mut tree = Tree::<8>::new();
    let flow = tree.flow(None, fixed(50, 100).gap(7)).unwrap();
    let a = tree.spacer(Some(flow), fixed(30, 10)).unwrap();
    let b = tree.spacer(Some(flow), fixed(40, 20)).unwrap();
    let bounds = Rect::new(3, 5, 50, 100);
    let update = |tree: &mut Tree<8>| tree.update(&MeasureOnly, &Theme::default(), bounds);
    update(&mut tree);
    assert_eq!(tree.rect(a), Some(Rect::new(3, 5, 30, 10)));
    assert_eq!(tree.rect(b), Some(Rect::new(3, 22, 40, 20)));
    tree.set_wrap_reverse(flow, true);
    update(&mut tree);
    assert_eq!(tree.rect(a), Some(Rect::new(3, 95, 30, 10)));
    assert_eq!(tree.rect(b), Some(Rect::new(3, 68, 40, 20)));
    assert_eq!(tree.first_child(flow), Some(a));
    assert_eq!(tree.next_sibling(a), Some(b));
    tree.set_wrap_reverse(flow, false);
    update(&mut tree);
    assert_eq!(tree.rect(a), Some(Rect::new(3, 5, 30, 10)));
    assert_eq!(tree.rect(b), Some(Rect::new(3, 22, 40, 20)));
}

#[test]
fn column_reverse_cross_axis_keeps_column_and_child_order() {
    let mut tree = Tree::<8>::new();
    let flow = tree.column_flow(None, fixed(100, 50).gap(7)).unwrap();
    let a = tree.spacer(Some(flow), fixed(10, 30)).unwrap();
    let b = tree.spacer(Some(flow), fixed(20, 40)).unwrap();
    tree.set_wrap_reverse(flow, true);
    tree.update(&MeasureOnly, &Theme::default(), Rect::new(3, 5, 100, 50));
    assert_eq!(tree.rect(a), Some(Rect::new(93, 5, 10, 30)));
    assert_eq!(tree.rect(b), Some(Rect::new(66, 5, 20, 40)));
    assert_eq!(tree.next_sibling(a), Some(b));
}

#[cfg(feature = "alloc")]
#[test]
fn reversed_flow_survives_growing_the_backing_storage() {
    let mut tree = Tree::<1>::new();
    let flow = tree.flow(None, fixed(50, 100).gap(7)).unwrap();
    tree.set_wrap_reverse(flow, true);
    let a = tree.spacer(Some(flow), fixed(30, 10)).unwrap();
    let b = tree.spacer(Some(flow), fixed(40, 20)).unwrap();
    tree.update(&MeasureOnly, &Theme::default(), Rect::new(3, 5, 50, 100));
    assert_eq!(tree.rect(a), Some(Rect::new(3, 95, 30, 10)));
    assert_eq!(tree.rect(b), Some(Rect::new(3, 68, 40, 20)));
}

#[cfg(feature = "box-model")]
#[test]
fn reversed_cross_axis_keeps_physical_asymmetric_margins() {
    let mut tree = Tree::<8>::new();
    let flow = tree.flow(None, fixed(100, 100).gap(7)).unwrap();
    let a = tree
        .spacer(Some(flow), fixed(30, 10).margin_sides(0, 3, 0, 5))
        .unwrap();
    let b = tree.spacer(Some(flow), fixed(40, 20)).unwrap();
    tree.set_wrap_reverse(flow, true);
    tree.update(&MeasureOnly, &Theme::default(), Rect::new(0, 0, 100, 100));
    assert_eq!(tree.rect(a), Some(Rect::new(0, 85, 30, 10)));
    assert_eq!(tree.rect(b), Some(Rect::new(37, 80, 40, 20)));
}

#[test]
fn rtl_changes_inline_placement_without_changing_reversed_cross_axis() {
    let mut tree = Tree::<8>::new();
    let flow = tree.flow(None, fixed(50, 100).gap(7)).unwrap();
    let a = tree.spacer(Some(flow), fixed(30, 10)).unwrap();
    let b = tree.spacer(Some(flow), fixed(40, 20)).unwrap();
    tree.set_wrap_reverse(flow, true);
    tree.set_rtl(true);
    tree.update(&MeasureOnly, &Theme::default(), Rect::new(3, 5, 50, 100));
    assert_eq!(tree.rect(a), Some(Rect::new(23, 95, 30, 10)));
    assert_eq!(tree.rect(b), Some(Rect::new(13, 68, 40, 20)));
    assert_eq!(tree.next_sibling(a), Some(b));
}

#[test]
fn line_clamp_hides_the_same_siblings_after_cross_reversal() {
    let mut tree = Tree::<8>::new();
    let flow = tree.flow(None, fixed(50, 100).gap(7)).unwrap();
    let first = tree.spacer(Some(flow), fixed(30, 10)).unwrap();
    let second = tree.spacer(Some(flow), fixed(40, 20)).unwrap();
    tree.set_flow_lines(flow, 1);
    tree.set_wrap_reverse(flow, true);
    tree.update(&MeasureOnly, &Theme::default(), Rect::new(3, 5, 50, 100));
    assert_eq!(tree.rect(first), Some(Rect::new(3, 95, 30, 10)));
    assert_eq!(tree.rect(second), Some(Rect::new(3, 5, 0, 0)));
}

#[test]
fn reversed_cross_axis_preserves_signed_overflow() {
    let mut tree = Tree::<4>::new();
    let flow = tree.flow(None, fixed(40, 20)).unwrap();
    let child = tree.spacer(Some(flow), fixed(30, 30)).unwrap();
    tree.set_wrap_reverse(flow, true);
    tree.update(&MeasureOnly, &Theme::default(), Rect::new(0, 0, 40, 20));
    assert_eq!(tree.rect(child), Some(Rect::new(0, -10, 30, 30)));
}

#[cfg(feature = "box-model")]
#[test]
fn reversed_flow_uses_reversed_align_content_and_physical_column_margins() {
    let mut row = Tree::<8>::new();
    let style = fixed(50, 100)
        .gap(7)
        .row_gap(11)
        .align_content(fusuma_ui::Justify::End);
    let flow = row.flow(None, style).unwrap();
    let a = row.spacer(Some(flow), fixed(30, 10)).unwrap();
    let b = row.spacer(Some(flow), fixed(40, 20)).unwrap();
    row.set_wrap_reverse(flow, true);
    row.update(&MeasureOnly, &Theme::default(), Rect::new(3, 5, 50, 100));
    assert_eq!(row.rect(a), Some(Rect::new(3, 36, 30, 10)));
    assert_eq!(row.rect(b), Some(Rect::new(3, 5, 40, 20)));

    let mut column = Tree::<8>::new();
    let flow = column.column_flow(None, fixed(100, 50).gap(7)).unwrap();
    let child = column
        .spacer(Some(flow), fixed(10, 30).margin_sides(3, 0, 5, 0))
        .unwrap();
    column.set_wrap_reverse(flow, true);
    column.update(&MeasureOnly, &Theme::default(), Rect::new(0, 0, 100, 50));
    assert_eq!(column.rect(child), Some(Rect::new(85, 0, 10, 30)));
}

#[test]
fn grids_and_stale_or_non_flow_ids_ignore_the_setting() {
    let mut tree = Tree::<8>::new();
    let grid = tree.grid(None, 2, fixed(100, 50)).unwrap();
    let a = tree.spacer(Some(grid), fixed(10, 10)).unwrap();
    let bounds = Rect::new(0, 0, 100, 50);
    tree.update(&MeasureOnly, &Theme::default(), bounds);
    let before = tree.rect(a);
    tree.set_wrap_reverse(grid, true);
    tree.set_wrap_reverse(a, true);
    tree.update(&MeasureOnly, &Theme::default(), bounds);
    assert_eq!(tree.rect(a), before);
    assert!(tree.remove(a));
    tree.set_wrap_reverse(a, true);
}
