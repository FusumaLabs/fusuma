#![allow(clippy::unwrap_used)]
//! Allocated-width adaptation keeps controlled property nodes and messages live.
use fusuma::render::Rect;
use fusuma::{
    Host, PropertyBoolean, View, property_boolean, property_grid, property_validated_text,
    text_field,
};
use fusuma_ui::{
    Assist, Assisted, Axis, CellMeasure, CrossAlign, Length, Role, Style, Theme, Tree,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Edited,
    On,
    Off,
}
fn view() -> impl View<Msg> {
    property_grid((
        property_validated_text(
            "Name",
            text_field("Ada").on_input(|_| Msg::Edited),
            8,
            Some("Invalid"),
        ),
        property_boolean("Visible", PropertyBoolean::Mixed, Msg::On, Msg::Off, 8),
    ))
}
#[test]
fn sibling_resize_retains_identity_validation_focus_and_handlers() {
    let mut tree = Tree::<32>::new();
    let root = tree
        .row(None, Style::new().align(CrossAlign::Stretch))
        .unwrap();
    let sibling = tree
        .spacer(Some(root), Style::new().width(Length::Fixed(10)))
        .unwrap();
    let panel = tree
        .column(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, Some(panel), &view()).unwrap();
    let field = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    let on = tree
        .semantics()
        .find(|s| s.name == "Set all on: Visible")
        .unwrap()
        .id;
    let off = tree
        .semantics()
        .find(|s| s.name == "Set all off: Visible")
        .unwrap()
        .id;
    let pair = tree.parent(field).unwrap();
    let label = tree.first_child(pair).unwrap();
    let error = tree.semantic(field).unwrap().error_message.unwrap();
    assert!(tree.is_adaptive_labelled_stack(pair));
    assert!(!tree.set_labelled_stack(pair, Axis::Column, label, field));
    assert!(tree.focus(field));
    let bounds = Rect::new(0, 0, 100, 100);
    for (sibling_width, stacked) in [(10, false), (75, true), (10, false)] {
        tree.set_style(sibling, Style::new().width(Length::Fixed(sibling_width)));
        tree.update(&CellMeasure, &Theme::CELLS, bounds);
        let (l, e) = (tree.rect(label).unwrap(), tree.rect(field).unwrap());
        if stacked {
            assert!(e.y >= l.bottom());
        } else {
            assert_eq!(e.y, l.y);
        }
        assert_eq!(tree.focused(), Some(field));
        assert_eq!(tree.semantic(field).unwrap().accessible_label, "Name");
        assert_eq!(tree.semantic(field).unwrap().error_message, Some(error));
        assert_eq!(host.msgs().len(), 3);
        for (request, msg) in [
            (Assist::Type(field, "x"), Msg::Edited),
            (Assist::Click(on), Msg::On),
            (Assist::Click(off), Msg::Off),
        ] {
            assert_eq!(tree.assist(request), Assisted::Done);
            let action = tree.pop_action().unwrap();
            assert_eq!(host.message(&tree, action), Some(msg));
        }
    }
}
#[test]
fn caller_owned_fixed_editor_width_survives_resizing() {
    use fusuma::{column, property_row};
    let mut tree = Tree::<16>::new();
    let mut host = Host::<(), 8>::new();
    let view = property_row(
        "Name",
        column((text_field("Ada"),)).width(Length::Fixed(10)),
        8,
    );
    host.sync(&mut tree, None, &view).unwrap();
    let field = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    let editor = tree.parent(field).unwrap();
    let pair = tree.parent(editor).unwrap();
    let label = tree.first_child(pair).unwrap();
    assert!(tree.focus(field));
    for (width, stacked) in [(50, false), (34, false), (33, true), (50, false)] {
        tree.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, width, 100));
        let (l, e) = (tree.rect(label).unwrap(), tree.rect(editor).unwrap());
        assert_eq!(e.w, 10);
        assert_eq!(e.y >= l.bottom(), stacked, "width {width}");
        assert_eq!(tree.focused(), Some(field));
    }
}
