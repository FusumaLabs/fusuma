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

#[cfg(not(feature = "alloc"))]
#[test]
fn failed_root_property_row_mount_rolls_back_and_can_be_retried() {
    use fusuma_ui::BuildError;
    let mut tree = Tree::<4>::new();
    let mut host = Host::<(), 8>::new();
    let row = property_row("Width", text_field("2.5"), 100, false, "");
    for _ in 0..2 {
        assert_eq!(host.sync(&mut tree, None, &row), Err(BuildError::Full));
        assert_eq!(
            tree.len(),
            0,
            "failed root mount must remove its entire subtree"
        );
        assert_eq!(host.root(), None);
        assert!(host.msgs().is_empty());
    }
}

#[cfg(not(feature = "alloc"))]
#[test]
fn failed_multirow_grid_mount_preserves_existing_nodes_and_retries_after_room() {
    use fusuma_ui::{BuildError, Style};
    let mut tree = Tree::<13>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let existing = tree.text_input(Some(root), "keep").unwrap();
    let blocker = tree.spacer(Some(root), Style::new()).unwrap();
    assert!(tree.focus(existing));
    let mut host = Host::<(), 8>::new();
    let grid = property_grid((
        property_row("Width", text_field("2.5"), 100, false, ""),
        property_row("Height", text_field("4.0"), 100, false, ""),
    ));
    assert_eq!(
        host.sync(&mut tree, Some(root), &grid),
        Err(BuildError::Full)
    );
    assert_eq!(tree.children(root).collect::<Vec<_>>(), [existing, blocker]);
    assert_eq!(
        tree.len(),
        3,
        "all partial rows and their grid must be removed"
    );
    assert_eq!(tree.focused(), Some(existing));
    assert_eq!(host.root(), None);
    assert!(host.msgs().is_empty());
    assert!(tree.remove(blocker));
    host.sync(&mut tree, Some(root), &grid).unwrap();
    assert_eq!(tree.focused(), Some(existing));
    assert_eq!(tree.children(root).count(), 2);
    assert_eq!(
        tree.semantics()
            .filter(|s| s.role == Role::TextField)
            .count(),
        3
    );
}

#[cfg(not(feature = "alloc"))]
#[test]
fn failed_optional_row_mount_restores_handlers_focus_and_sibling_then_retries() {
    use fusuma_ui::{Action, ActionKind, Style};
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Msg {
        Before,
        New,
        Existing,
    }
    fn view(add: bool) -> impl View<Msg> {
        property_grid((
            text_field("before").on_input(|_| Msg::Before),
            add.then(|| {
                property_row(
                    "New",
                    text_field("new").on_input(|_| Msg::New),
                    100,
                    false,
                    "",
                )
            }),
            Some(text_field("keep").on_input(|_| Msg::Existing)),
        ))
    }
    let mut tree = Tree::<9>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let blocker = tree.spacer(Some(root), Style::new()).unwrap();
    let mut host = Host::<Msg, 3>::new();
    host.sync(&mut tree, Some(root), &view(false)).unwrap();
    let grid = host.root().unwrap();
    let before = tree.children(grid).next().unwrap();
    let existing = tree.next_sibling(before).unwrap();
    assert!(tree.focus(existing));
    host.sync(&mut tree, Some(root), &view(true)).unwrap();
    assert!(
        tree.refused() > 0,
        "the attempted optional row mount must run out of capacity"
    );
    assert_eq!(tree.children(grid).collect::<Vec<_>>(), [before, existing]);
    assert_eq!(tree.focused(), Some(existing));
    assert_eq!(
        host.msgs().len(),
        2,
        "failed editor handlers must be rolled back"
    );
    let changed = |source| Action {
        source,
        kind: ActionKind::TextChanged,
    };
    assert_eq!(host.message(&tree, changed(before)), Some(Msg::Before));
    assert_eq!(host.message(&tree, changed(existing)), Some(Msg::Existing));
    assert!(tree.remove(blocker));
    host.sync(&mut tree, Some(root), &view(true)).unwrap();
    assert_eq!(tree.focused(), Some(existing));
    assert_eq!(tree.children(grid).count(), 3);
    assert_eq!(host.msgs().len(), 3);
    assert_eq!(host.message(&tree, changed(before)), Some(Msg::Before));
    assert_eq!(host.message(&tree, changed(existing)), Some(Msg::Existing));
}

#[test]
fn transactional_grid_keeps_the_same_layout_as_the_original_column_composition() {
    use fusuma::{CrossAlign, Length, column};
    use fusuma_render::Rect;
    use fusuma_ui::Theme;
    let mut actual = Tree::<8>::new();
    let mut expected = Tree::<8>::new();
    let mut actual_host = Host::<(), 8>::new();
    let mut expected_host = Host::<(), 8>::new();
    let grid = property_grid((text("First"), text("Second")));
    let column = column((text("First"), text("Second")))
        .width(Length::Fill(1))
        .align(CrossAlign::Stretch);
    actual_host.sync(&mut actual, None, &grid).unwrap();
    expected_host.sync(&mut expected, None, &column).unwrap();
    let renderer: sumie::Rgba = sumie::new(240, 120).unwrap();
    let bounds = Rect::new(0, 0, 240, 120);
    actual.update(&renderer, &Theme::DARK, bounds);
    expected.update(&renderer, &Theme::DARK, bounds);
    let a = actual_host.root().unwrap();
    let e = expected_host.root().unwrap();
    assert_eq!(actual.rect(a), expected.rect(e));
    let actual_rects: Vec<_> = actual.children(a).map(|id| actual.rect(id)).collect();
    let expected_rects: Vec<_> = expected.children(e).map(|id| expected.rect(id)).collect();
    assert_eq!(actual_rects, expected_rects);
}
