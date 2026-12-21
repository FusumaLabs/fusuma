//! Property rows compose heterogeneous controls and keep labels on the focusable node.
use fusuma::{Host, View, lazy, memo, property_grid, property_row, slider, text, text_field};
use fusuma_ui::{Role, Tree};

fn view<'a>(
    narrow: bool,
    label: &'a str,
    value: &'a str,
    status: &'a str,
) -> impl View<()> + use<'a> {
    property_grid((
        property_row(
            label,
            text_field(value).placeholder("metres"),
            100,
            narrow,
            status,
        ),
        property_row("Opacity", slider(500), 100, narrow, "Mixed"),
        property_row("Area", text("3 m²"), 100, narrow, "Read only"),
    ))
}

#[test]
fn label_changes_and_axis_rebuild_preserve_focus_value_and_placeholder() {
    let mut tree = Tree::<64>::new();
    let mut host = Host::<(), 8>::new();
    host.sync(&mut tree, None, &view(false, "Width", "2.5", ""))
        .unwrap();
    let field = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    assert!(tree.focus(field));
    host.sync(
        &mut tree,
        None,
        &view(true, "Height", "2.5", "Invalid length"),
    )
    .unwrap();
    let s = tree.semantic(field).unwrap();
    assert!(s.focused);
    assert_eq!(
        (s.name, s.accessible_label, s.hint),
        ("2.5", "Height", "metres")
    );
    assert!(tree.semantics().any(|s| s.name == "Invalid length"));
    host.sync(&mut tree, None, &view(false, "", "2.5", ""))
        .unwrap();
    let s = tree.semantic(field).unwrap();
    assert!(s.focused);
    assert_eq!((s.accessible_label, s.hint), ("", "metres"));
    assert_eq!(
        tree.semantics()
            .find(|s| s.role == Role::Slider)
            .unwrap()
            .accessible_label,
        "Opacity"
    );
}

#[test]
fn lazy_editor_skips_without_losing_its_label() {
    fn row() -> impl View<()> {
        property_row(
            "Width",
            lazy(&1, || text_field("2.5").placeholder("metres")),
            100,
            false,
            "",
        )
    }
    let mut tree = Tree::<16>::new();
    let mut host = Host::<(), 8>::new();
    host.sync(&mut tree, None, &row()).unwrap();
    let id = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    assert!(tree.focus(id));
    host.sync(&mut tree, None, &row()).unwrap();
    let s = tree.semantic(id).unwrap();
    assert!(s.focused);
    assert_eq!((s.accessible_label, s.hint), ("Width", "metres"));
}

#[test]
fn lazy_entire_row_preserves_the_relation_without_rebuild() {
    fn row() -> impl View<()> {
        lazy(&1, || {
            property_row("Width", text_field("2.5"), 100, false, "")
        })
    }
    let mut tree = Tree::<16>::new();
    let mut host = Host::<(), 8>::new();
    host.sync(&mut tree, None, &row()).unwrap();
    let id = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    host.sync(&mut tree, None, &row()).unwrap();
    assert_eq!(tree.semantic(id).unwrap().accessible_label, "Width");
}

#[test]
fn memo_entire_row_preserves_the_relation_without_rebuild() {
    fn row() -> impl View<()> {
        memo(1, property_row("Width", text_field("2.5"), 100, false, ""))
    }
    let mut tree = Tree::<16>::new();
    let mut host = Host::<(), 8>::new();
    host.sync(&mut tree, None, &row()).unwrap();
    let id = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    host.sync(&mut tree, None, &row()).unwrap();
    assert_eq!(tree.semantic(id).unwrap().accessible_label, "Width");
}

#[test]
fn a_foreign_row_is_replaced_by_a_real_labelled_pair() {
    use fusuma::column;
    let mut tree = Tree::<24>::new();
    let mut host = Host::<(), 8>::new();
    let old = property_grid((column((text("Not a property pair"), text("Old"))),));
    host.sync(&mut tree, None, &old).unwrap();
    let replacement = property_grid((property_row("Width", text_field("2.5"), 100, false, ""),));
    host.sync(&mut tree, None, &replacement).unwrap();
    let field = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap();
    assert_eq!((field.name, field.accessible_label), ("2.5", "Width"));
}
