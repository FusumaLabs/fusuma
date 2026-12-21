#![allow(clippy::unwrap_used)]
//! Invalid adaptive associations fall back without redirecting semantics.
use fusuma_render::Rect;
use fusuma_ui::{Axis, CellMeasure, CrossAlign, Length, NodeId, Style, TextRole, Theme, Tree};
fn build(adaptive: bool) -> (Tree<12>, NodeId, NodeId, NodeId, NodeId, NodeId) {
    let mut t = Tree::<12>::new();
    let root = t
        .column(None, Style::new().align(CrossAlign::Stretch))
        .unwrap();
    let st = Style::new()
        .width(Length::Fill(1))
        .align(CrossAlign::Center)
        .gap(1);
    let p = if adaptive {
        t.adaptive_labelled_stack(Some(root), st)
    } else {
        t.flow(Some(root), st)
    }
    .unwrap();
    let l = t.label(Some(p), "Name", TextRole::Caption).unwrap();
    t.set_style(l, Style::new().width(Length::Fixed(8)));
    let e = t.text_input(Some(p), "x").unwrap();
    if adaptive {
        assert!(t.set_labelled_stack(p, Axis::Row, l, e));
    }
    let error = t.label(Some(root), "Error", TextRole::Caption).unwrap();
    if adaptive {
        assert!(t.set_labelled_stack_error(p, Some(error)));
    }
    let extra = t
        .spacer(Some(p), Style::new().width(Length::Fixed(3)))
        .unwrap();
    (t, p, l, e, error, extra)
}
#[test]
fn extra_in_flow_falls_back_and_recovery_keeps_live_association() {
    let b = Rect::new(0, 0, 20, 30);
    let (mut t, p, l, e, err, x) = build(true);
    let (mut f, fp, fl, fe, _, fx) = build(false);
    t.update(&CellMeasure, &Theme::CELLS, b);
    f.update(&CellMeasure, &Theme::CELLS, b);
    assert!(t.focus(e));
    assert!(!t.set_labelled_stack(p, Axis::Row, l, e));
    for hidden in [false, true, false, true] {
        t.set_hidden(x, hidden);
        f.set_hidden(fx, hidden);
        t.update(&CellMeasure, &Theme::CELLS, b);
        f.update(&CellMeasure, &Theme::CELLS, b);
        assert_eq!(t.focused(), Some(e));
        assert_eq!(t.semantic(e).unwrap().accessible_label, "Name");
        assert_eq!(t.semantic(e).unwrap().error_message, Some(err));
        if !hidden {
            assert_eq!(
                [t.rect(p), t.rect(l), t.rect(e), t.rect(x)],
                [f.rect(fp), f.rect(fl), f.rect(fe), f.rect(fx)]
            );
        } else {
            let a = t.rect(l).unwrap();
            let z = t.rect(e).unwrap();
            assert_eq!(a.y, z.y);
            assert_eq!(z.w, 11);
        }
    }
}
#[test]
fn hiding_associated_label_falls_back_without_redirecting_semantics() {
    let b = Rect::new(0, 0, 20, 30);
    let (mut t, p, l, e, err, x) = build(true);
    let (mut f, fp, fl, fe, _, fx) = build(false);
    t.remove(x);
    f.remove(fx);
    t.update(&CellMeasure, &Theme::CELLS, b);
    assert!(t.focus(e));
    for hidden in [true, false, true, false] {
        t.set_hidden(l, hidden);
        f.set_hidden(fl, hidden);
        t.update(&CellMeasure, &Theme::CELLS, b);
        f.update(&CellMeasure, &Theme::CELLS, b);
        assert_eq!(t.focused(), Some(e));
        assert_eq!(t.semantic(e).unwrap().error_message, Some(err));
        if hidden {
            assert_eq!(t.semantic(e).unwrap().accessible_label, "");
            assert_eq!([t.rect(p), t.rect(e)], [f.rect(fp), f.rect(fe)]);
        } else {
            assert_eq!(t.semantic(e).unwrap().accessible_label, "Name");
            assert_eq!(t.rect(e).unwrap().w, 11);
        }
    }
}
#[test]
fn reused_editor_slot_is_not_implicitly_reassociated() {
    let (mut tree, pair, label, editor, error, extra) = build(true);
    assert!(tree.remove(extra));
    tree.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, 20, 30));
    assert!(tree.remove(editor));
    let replacement = tree.text_input(Some(pair), "replacement").unwrap();
    assert_ne!(replacement, editor);
    tree.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, 20, 30));
    let semantic = tree.semantic(replacement).unwrap();
    assert_eq!(semantic.accessible_label, "");
    assert_eq!(semantic.error_message, None);
    assert!(tree.set_labelled_stack(pair, Axis::Row, label, replacement));
    assert_eq!(tree.semantic(replacement).unwrap().accessible_label, "Name");
    assert_eq!(tree.semantic(replacement).unwrap().error_message, None);
    assert!(tree.set_labelled_stack_error(pair, Some(error)));
    assert_eq!(
        tree.semantic(replacement).unwrap().error_message,
        Some(error)
    );
}
