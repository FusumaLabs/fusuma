#![allow(clippy::unwrap_used)]
//! A typed read-only property is display text, not an inert-looking editor.
use fusuma::{
    Host, View, button, column, gestures, property_grid, property_read_only, property_row, text,
    text_field,
};
use fusuma_ui::{Assist, Assisted, Role, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Changed,
    Pressed,
}

fn display(value: i32, narrow: bool) -> impl View<Msg> {
    property_grid((property_read_only("Width & x", value, 100, narrow),))
}

#[test]
fn typed_values_update_as_unfocusable_text_without_edit_messages() {
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &display(42, false)).unwrap();
    let value = tree.semantics().find(|s| s.name == "42").unwrap().id;
    let sem = tree.semantic(value).unwrap();
    assert_eq!(
        (sem.role, sem.name, sem.accessible_label),
        (Role::Label, "42", "Width & x")
    );
    assert!(!tree.focus(value));
    assert_eq!(tree.assist(Assist::Click(value)), Assisted::Ignored);
    assert_eq!(tree.assist(Assist::Type(value, "9")), Assisted::Ignored);
    assert_eq!(tree.pop_action(), None);
    assert!(host.msgs().is_empty());
    host.sync(&mut tree, None, &display(-5, true)).unwrap();
    let sem = tree.semantic(value).unwrap();
    assert_eq!((sem.name, sem.accessible_label), ("-5", "Width & x"));
    assert!(host.msgs().is_empty());
}

#[test]
fn switching_a_composite_editor_to_read_only_removes_all_editors_and_handlers() {
    let mut tree = Tree::<32>::new();
    let mut host = Host::<Msg, 8>::new();
    let editable = property_grid((property_row(
        "Width & x",
        column((
            text_field("12").on_input(|_| Msg::Changed),
            button("Change").on_press(Msg::Pressed),
        )),
        100,
        false,
        "",
    ),));
    host.sync(&mut tree, None, &editable).unwrap();
    let field = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    assert!(tree.focus(field));
    assert_eq!(host.msgs().len(), 2);
    host.sync(&mut tree, None, &display(42, false)).unwrap();
    assert_eq!(tree.assist(Assist::Type(field, "x")), Assisted::Gone);
    assert!(
        !tree
            .semantics()
            .any(|s| matches!(s.role, Role::TextField | Role::Button))
    );
    assert_eq!(tree.focused(), None);
    assert!(host.msgs().is_empty());
    assert_eq!(tree.pop_action(), None);
}

#[test]
fn a_foreign_gesture_text_is_replaced_rather_than_retaining_its_actions() {
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    let editor = property_grid((property_row(
        "Width & x",
        gestures(text("old")).on_long_press(Msg::Pressed),
        100,
        false,
        "",
    ),));
    host.sync(&mut tree, None, &editor).unwrap();
    let old = tree.semantics().find(|s| s.name == "old").unwrap().id;
    assert!(tree.semantic(old).unwrap().gestures);
    host.sync(&mut tree, None, &display(42, false)).unwrap();
    assert!(!tree.contains(old));
    let value = tree.semantics().find(|s| s.name == "42").unwrap();
    assert!(!value.gestures);
    assert!(host.msgs().is_empty());
}

#[test]
fn both_accessibility_bridges_keep_the_typed_value_and_property_name() {
    use fusuma_access::{ak_id, tree_update};
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &display(42, false)).unwrap();
    let value = tree.semantics().find(|s| s.name == "42").unwrap().id;
    let update = tree_update(&tree, "Inspector");
    let node = &update
        .nodes
        .iter()
        .find(|(id, _)| *id == ak_id(value))
        .unwrap()
        .1;
    assert_eq!(node.label(), Some("Width & x: 42"));
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    let marker = format!("data-fid=\"{}\"", value.to_raw());
    let value_html = page
        .html
        .split_once(&marker)
        .unwrap()
        .1
        .split_once("</span>")
        .unwrap()
        .0;
    assert!(value_html.contains("aria-label=\"Width &amp; x: 42\""));
    assert!(value_html.ends_with(">42"));
    assert!(!value_html.contains("tabindex="));
    assert!(!value_html.contains("contenteditable"));
}

#[cfg(not(feature = "alloc"))]
#[test]
fn failed_read_only_mount_rolls_back_and_retries_without_partial_nodes() {
    use fusuma_ui::BuildError;
    let mut tree = Tree::<4>::new();
    let mut host = Host::<Msg, 8>::new();
    let row = property_read_only("Width", 42, 100, false);
    for _ in 0..2 {
        assert_eq!(host.sync(&mut tree, None, &row), Err(BuildError::Full));
        assert_eq!(tree.len(), 0);
        assert_eq!(host.root(), None);
        assert!(host.msgs().is_empty());
    }
}

#[test]
fn text_values_and_labels_are_escaped_without_masking_the_value() {
    use fusuma_access::{ak_id, tree_update};
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    let view = property_read_only("Formula & rule", "a < b & \"c\"", 100, false);
    host.sync(&mut tree, None, &view).unwrap();
    let value = tree
        .semantics()
        .find(|s| s.name == "a < b & \"c\"")
        .unwrap()
        .id;
    let update = tree_update(&tree, "Inspector");
    let node = &update
        .nodes
        .iter()
        .find(|(id, _)| *id == ak_id(value))
        .unwrap()
        .1;
    assert_eq!(node.label(), Some("Formula & rule: a < b & \"c\""));
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    let marker = format!("data-fid=\"{}\"", value.to_raw());
    let html = page
        .html
        .split_once(&marker)
        .unwrap()
        .1
        .split_once("</span>")
        .unwrap()
        .0;
    assert!(html.contains("aria-label=\"Formula &amp; rule: a &lt; b &amp; &quot;c&quot;\""));
    assert!(html.ends_with(">a &lt; b &amp; &quot;c&quot;"));
}

#[cfg(not(feature = "alloc"))]
#[test]
fn read_only_mount_recovers_after_capacity_becomes_available() {
    use fusuma_ui::{BuildError, Style};
    let mut tree = Tree::<7>::new();
    let parent = tree.column(None, Style::new()).unwrap();
    let existing = tree.text_input(Some(parent), "keep").unwrap();
    let blocker = tree.spacer(Some(parent), Style::new()).unwrap();
    assert!(tree.focus(existing));
    let mut host = Host::<Msg, 8>::new();
    let row = property_read_only("Width", 42, 100, false);
    assert_eq!(
        host.sync(&mut tree, Some(parent), &row),
        Err(BuildError::Full)
    );
    assert_eq!(
        tree.children(parent).collect::<Vec<_>>(),
        [existing, blocker]
    );
    assert_eq!(tree.focused(), Some(existing));
    assert!(host.msgs().is_empty());
    assert!(tree.remove(blocker));
    host.sync(&mut tree, Some(parent), &row).unwrap();
    assert_eq!(tree.focused(), Some(existing));
    assert!(
        tree.semantics()
            .any(|s| s.name == "42" && s.accessible_label == "Width")
    );
}

#[test]
fn long_formatted_values_are_bounded_on_utf8_character_boundaries() {
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    let long = "a".repeat(63) + "éx";
    let view = property_read_only("Value", &long, 100, false);
    host.sync(&mut tree, None, &view).unwrap();
    let value = tree
        .semantics()
        .find(|s| s.accessible_label == "Value")
        .unwrap();
    assert_eq!(value.name, "a".repeat(63));
    assert!(value.name.len() <= fusuma_ui::TEXT_CAP);
}
