#![allow(clippy::unwrap_used)]
//! Adaptive labelled stack respects editor sizing and bounds.
use fusuma_render::Rect;
use fusuma_ui::{Axis, CellMeasure, CrossAlign, Length, Style, TextRole, Theme, Tree};
fn build(style: Style) -> (Tree<8>, fusuma_ui::NodeId, fusuma_ui::NodeId) {
    let mut t = Tree::<8>::new();
    let p = t
        .adaptive_labelled_stack(
            None,
            Style::new()
                .width(Length::Fill(1))
                .align(CrossAlign::Center)
                .gap(1),
        )
        .unwrap();
    let l = t.label(Some(p), "Name", TextRole::Caption).unwrap();
    t.set_style(l, Style::new().width(Length::Fixed(8)));
    let e = t.text_input(Some(p), "x").unwrap();
    t.set_style(e, style);
    assert!(t.set_labelled_stack(p, Axis::Row, l, e));
    (t, l, e)
}
#[test]
fn fixed_width_stays_fixed_and_breakpoint_uses_it() {
    let (mut t, l, e) = build(Style::new().width(Length::Fixed(10)));
    for (w, stacked) in [(50, false), (19, false), (18, true), (50, false)] {
        t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, w, 100));
        let (a, b) = (t.rect(l).unwrap(), t.rect(e).unwrap());
        assert_eq!(b.w, 10, "width={w}");
        assert_eq!(b.y >= a.bottom(), stacked, "width={w}");
    }
}
#[test]
fn percent_width_keeps_its_meaning() {
    let (mut t, l, e) = build(Style::new().width(Length::Percent(50)));
    for (w, expected, stacked) in [
        (50, 25, false),
        (18, 9, false),
        (16, 8, true),
        (50, 25, false),
    ] {
        t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, w, 100));
        let (a, b) = (t.rect(l).unwrap(), t.rect(e).unwrap());
        assert_eq!(b.w, expected, "width={w}");
        assert_eq!(b.y >= a.bottom(), stacked, "width={w}");
    }
}
#[test]
fn padding_floor_is_never_erased() {
    let (mut t, l, e) = build(Style::new().padding(6));
    for (w, stacked) in [(21, false), (20, true), (5, true), (21, false)] {
        t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, w, 100));
        let (a, b) = (t.rect(l).unwrap(), t.rect(e).unwrap());
        assert!(b.w >= 12, "width={w} editor={b:?}");
        assert_eq!(b.y >= a.bottom(), stacked, "width={w}");
    }
}
#[cfg(feature = "box-model")]
#[test]
fn min_max_constraints_are_respected() {
    let (mut t, l, e) = build(Style::new().min_size(12, 0).max_size(15, 100));
    for (w, stacked) in [(40, false), (21, false), (20, true), (5, true), (40, false)] {
        t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, w, 100));
        let (a, b) = (t.rect(l).unwrap(), t.rect(e).unwrap());
        assert!((12..=15).contains(&b.w), "width={w} editor={b:?}");
        assert_eq!(b.y >= a.bottom(), stacked, "width={w}");
    }
}
