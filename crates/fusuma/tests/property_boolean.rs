#![allow(clippy::unwrap_used)]
//! Mixed booleans are controlled values with explicit set-all requests.
use fusuma::{
    Host, PropertyBoolean, PropertyEdit, View, property_boolean, property_grid, property_row,
    text_field,
};
use fusuma_ui::{Assist, Assisted, Key, Role, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Set(PropertyEdit<bool>),
    Old,
}
const ID: u32 = u32::MAX;
fn view(state: PropertyBoolean) -> impl View<Msg> {
    property_grid((property_boolean(
        "Visible",
        state,
        Msg::Set(PropertyEdit::new(ID, true)),
        Msg::Set(PropertyEdit::new(ID, false)),
        100,
        false,
    ),))
}
fn node(tree: &Tree<32>, name: &str) -> fusuma_ui::NodeId {
    tree.semantics().find(|s| s.name == name).unwrap().id
}

#[test]
fn aggregation_distinguishes_empty_uniform_false_and_mixed() {
    assert_eq!(PropertyBoolean::from_values(&[]), None);
    assert_eq!(
        PropertyBoolean::from_values(&[false]),
        Some(PropertyBoolean::Uniform(false))
    );
    assert_eq!(
        PropertyBoolean::from_values(&[false, false]),
        Some(PropertyBoolean::Uniform(false))
    );
    assert_eq!(
        PropertyBoolean::from_values(&[true, true]),
        Some(PropertyBoolean::Uniform(true))
    );
    assert_eq!(
        PropertyBoolean::from_values(&[false, true]),
        Some(PropertyBoolean::Mixed)
    );
    assert_eq!(
        PropertyBoolean::from_values(&[true, false]),
        Some(PropertyBoolean::Mixed)
    );
}

#[test]
fn mixed_is_visible_and_only_explicit_actions_propose_replacement() {
    let mut tree = Tree::<32>::new();
    let mut host = Host::<Msg, 8>::new();
    let mut selection = [false, true];
    assert_eq!(
        PropertyBoolean::from_values(&selection),
        Some(PropertyBoolean::Mixed)
    );
    host.sync(&mut tree, None, &view(PropertyBoolean::Mixed))
        .unwrap();
    assert!(
        tree.semantics()
            .any(|s| s.role == Role::Label && s.name == "Multiple values")
    );
    assert!(!tree.semantics().any(|s| s.role == Role::Checkbox));
    let on = node(&tree, "Set all on: Visible");
    let off = node(&tree, "Set all off: Visible");
    assert!(tree.focus(on));
    assert_eq!(
        tree.pop_action(),
        None,
        "viewing or focusing must not propose an edit"
    );
    host.sync(&mut tree, None, &view(PropertyBoolean::Mixed))
        .unwrap();
    assert_eq!(tree.pop_action(), None);
    assert_eq!(selection, [false, true]);
    assert_eq!(tree.assist(Assist::Click(off)), Assisted::Done);
    let action = tree.pop_action().unwrap();
    assert_eq!(
        host.message(&tree, action),
        Some(Msg::Set(PropertyEdit::new(ID, false)))
    );
    assert!(
        tree.semantics().any(|s| s.name == "Multiple values"),
        "requests are not acceptance"
    );
    host.sync(&mut tree, None, &view(PropertyBoolean::Mixed))
        .unwrap();
    assert!(
        tree.semantics().any(|s| s.name == "Multiple values"),
        "rejection leaves mixed state"
    );
    tree.key(Key::Activate);
    let action = tree.pop_action().unwrap();
    assert_eq!(
        host.message(&tree, action),
        Some(Msg::Set(PropertyEdit::new(ID, true)))
    );
    // Only the application accepts the proposal and updates its selection.
    selection.fill(true);
    let accepted = PropertyBoolean::from_values(&selection).unwrap();
    host.sync(&mut tree, None, &view(accepted)).unwrap();
    assert!(tree.semantics().any(|s| s.name == "On"));
    assert_eq!(tree.focused(), Some(on));
    assert_eq!(tree.pop_action(), None);
    host.sync(&mut tree, None, &view(PropertyBoolean::Uniform(false)))
        .unwrap();
    assert!(tree.semantics().any(|s| s.name == "Off"));
    assert!(!tree.semantics().any(|s| s.name == "Multiple values"));
}

#[test]
fn composite_buttons_have_distinct_property_specific_names_in_access_bridges() {
    use fusuma_access::{ak_id, tree_update};
    let mut tree = Tree::<32>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &view(PropertyBoolean::Mixed))
        .unwrap();
    let on = node(&tree, "Set all on: Visible");
    let off = node(&tree, "Set all off: Visible");
    let update = tree_update(&tree, "Inspector");
    for (id, name) in [(on, "Set all on: Visible"), (off, "Set all off: Visible")] {
        let n = &update
            .nodes
            .iter()
            .find(|(target, _)| *target == ak_id(id))
            .unwrap()
            .1;
        assert_eq!(n.label(), Some(name));
    }
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    assert!(page.html.contains("Multiple values"));
    assert!(page.html.contains(">Set all on: Visible</button>"));
    assert!(page.html.contains(">Set all off: Visible</button>"));
    assert!(!page.html.contains("aria-checked=\"false\""));
}

#[test]
fn replacing_foreign_editor_removes_old_handlers_and_input() {
    let mut tree = Tree::<32>::new();
    let mut host = Host::<Msg, 8>::new();
    let editable = property_grid((property_row(
        "Visible",
        text_field("old").on_input(|_| Msg::Old),
        100,
        false,
        "",
    ),));
    host.sync(&mut tree, None, &editable).unwrap();
    let old = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    host.sync(&mut tree, None, &view(PropertyBoolean::Mixed))
        .unwrap();
    assert_eq!(tree.assist(Assist::Type(old, "x")), Assisted::Gone);
    assert_eq!(host.msgs().len(), 2);
    assert!(tree.semantics().any(|s| s.name == "Multiple values"));
    assert!(tree.semantics().any(|s| s.name == "Set all off: Visible"));
}

#[cfg(not(feature = "alloc"))]
#[test]
fn incomplete_mixed_row_mount_rolls_back_nodes_and_handlers_and_can_retry() {
    use fusuma_ui::{BuildError, Style};
    let mut tree = Tree::<10>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let existing = tree.text_input(Some(root), "keep").unwrap();
    let blocker = tree.spacer(Some(root), Style::new()).unwrap();
    assert!(tree.focus(existing));
    let mut host = Host::<Msg, 8>::new();
    let row = property_boolean(
        "Visible",
        PropertyBoolean::Mixed,
        Msg::Set(PropertyEdit::new(ID, true)),
        Msg::Set(PropertyEdit::new(ID, false)),
        100,
        false,
    );
    assert_eq!(
        host.sync(&mut tree, Some(root), &row),
        Err(BuildError::Full)
    );
    assert_eq!(tree.children(root).collect::<Vec<_>>(), [existing, blocker]);
    assert_eq!(tree.focused(), Some(existing));
    assert!(host.msgs().is_empty());
    assert!(tree.remove(blocker));
    host.sync(&mut tree, Some(root), &row).unwrap();
    assert_eq!(tree.focused(), Some(existing));
    assert_eq!(host.msgs().len(), 2);
}

#[cfg(not(feature = "alloc"))]
#[test]
fn failed_nested_mounts_do_not_leak_partial_buttons_or_handlers() {
    use fusuma_ui::BuildError;
    fn attempt<const N: usize>() {
        let mut tree = Tree::<N>::new();
        let mut host = Host::<Msg, 8>::new();
        let row = property_boolean(
            "Visible",
            PropertyBoolean::Mixed,
            Msg::Set(PropertyEdit::new(ID, true)),
            Msg::Set(PropertyEdit::new(ID, false)),
            100,
            false,
        );
        assert_eq!(host.sync(&mut tree, None, &row), Err(BuildError::Full));
        assert_eq!(tree.len(), 0);
        assert!(host.msgs().is_empty());
        assert_eq!(host.root(), None);
    }
    attempt::<5>(); // first button fails
    attempt::<6>(); // second button fails after the first handler is registered
    attempt::<7>(); // outer status fails after both handlers are registered
}

#[test]
fn action_labels_include_and_escape_the_property_name() {
    let mut tree = Tree::<32>::new();
    let mut host = Host::<Msg, 8>::new();
    let row = property_boolean(
        "A & B",
        PropertyBoolean::Mixed,
        Msg::Set(PropertyEdit::new(ID, true)),
        Msg::Set(PropertyEdit::new(ID, false)),
        100,
        false,
    );
    host.sync(&mut tree, None, &row).unwrap();
    assert!(
        tree.semantics()
            .any(|s| s.role == Role::Button && s.name == "Set all on: A & B")
    );
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    assert!(page.html.contains(">Set all on: A &amp; B</button>"));
    assert!(page.html.contains(">Set all off: A &amp; B</button>"));
}

#[test]
fn a_foreign_composite_with_an_editable_descendant_is_not_reused() {
    use fusuma::{button, column, text};
    let mut tree = Tree::<32>::new();
    let mut host = Host::<Msg, 8>::new();
    let editor = property_grid((property_row(
        "Visible",
        column((
            text("old"),
            button("old action").on_press(Msg::Old),
            text_field("edit").on_input(|_| Msg::Old),
        )),
        100,
        false,
        "",
    ),));
    host.sync(&mut tree, None, &editor).unwrap();
    let old = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    host.sync(&mut tree, None, &view(PropertyBoolean::Mixed))
        .unwrap();
    assert_eq!(tree.assist(Assist::Type(old, "x")), Assisted::Gone);
    assert!(
        !tree
            .semantics()
            .any(|s| s.name == "old action" || s.role == Role::TextField)
    );
    assert_eq!(host.msgs().len(), 2);
    assert!(tree.semantics().any(|s| s.name == "Multiple values"));
}

#[test]
fn a_foreign_horizontal_group_with_matching_children_is_replaced() {
    use fusuma::{button, row, text};
    let mut tree = Tree::<32>::new();
    let mut host = Host::<Msg, 8>::new();
    let editor = property_grid((property_row(
        "Visible",
        row((
            text("old"),
            button("old one").on_press(Msg::Old),
            button("old two").on_press(Msg::Old),
        )),
        100,
        false,
        "",
    ),));
    host.sync(&mut tree, None, &editor).unwrap();
    let old_child = tree.semantics().find(|s| s.name == "old one").unwrap().id;
    let old_group = tree.parent_of(old_child).unwrap();
    assert!(!tree.is_column(old_group));
    host.sync(&mut tree, None, &view(PropertyBoolean::Mixed))
        .unwrap();
    assert!(!tree.contains(old_group));
    let new_on = node(&tree, "Set all on: Visible");
    assert!(tree.is_column(tree.parent_of(new_on).unwrap()));
    assert_eq!(host.msgs().len(), 2);
}
