#![allow(clippy::unwrap_used)]
//! Validation is a live relationship, not an informational status string.
use fusuma::{Host, View, button, property_row, property_validated_text, text_field};
use fusuma_ui::{Assist, Assisted, Role, Tree};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Changed(String),
    Pressed,
}
fn changed(value: &str) -> Msg {
    Msg::Changed(value.to_owned())
}
fn view<'a>(value: &'a str, error: Option<&'a str>) -> impl View<Msg> + 'a {
    property_validated_text(
        "Width & size",
        text_field(value).placeholder("Width").on_input(changed),
        100,
        false,
        error,
    )
}
fn field<const N: usize>(tree: &Tree<N>) -> fusuma_ui::NodeId {
    tree.semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id
}

#[test]
fn invalid_updates_and_clears_without_changing_the_controlled_value() {
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &view("bad", Some("Use a number")))
        .unwrap();
    let input = field(&tree);
    let s = tree.semantic(input).unwrap();
    let error = s.error_message.unwrap();
    assert_eq!((s.name, s.accessible_label), ("bad", "Width & size"));
    assert_eq!(tree.semantic(error).unwrap().name, "Use a number");
    assert_eq!(tree.pop_action(), None);
    host.sync(&mut tree, None, &view("bad", Some("Must be positive")))
        .unwrap();
    assert_eq!(tree.semantic(input).unwrap().error_message, Some(error));
    assert_eq!(tree.semantic(error).unwrap().name, "Must be positive");
    host.sync(&mut tree, None, &view("12", None)).unwrap();
    let s = tree.semantic(input).unwrap();
    assert_eq!((s.name, s.error_message), ("12", None));
    assert_eq!(tree.pop_action(), None);
}

#[test]
fn both_bridges_reference_the_visible_error_node_not_just_decorative_text() {
    use fusuma_access::{ak_id, tree_update};
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &view("<bad>", Some("Use < 3 & retry")))
        .unwrap();
    let input = field(&tree);
    let error = tree.semantic(input).unwrap().error_message.unwrap();
    let update = tree_update(&tree, "Inspector");
    let node = &update
        .nodes
        .iter()
        .find(|(id, _)| *id == ak_id(input))
        .unwrap()
        .1;
    assert_eq!(format!("{:?}", node.invalid()), "Some(True)");
    assert_eq!(node.error_message(), Some(ak_id(error)));
    assert_eq!(node.described_by(), &[ak_id(error)]);
    assert_eq!(node.label(), Some("Width & size"));
    assert_eq!(node.value(), Some("<bad>"));
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    let input_html = page
        .html
        .split_once(&format!("data-fid=\"{}\"", input.to_raw()))
        .unwrap()
        .1
        .split_once('>')
        .unwrap()
        .0;
    assert!(input_html.contains("aria-invalid=\"true\""));
    assert!(input_html.contains(&format!(
        "aria-errormessage=\"fusuma-node-{}\"",
        error.to_raw()
    )));
    assert!(input_html.contains(&format!(
        "aria-describedby=\"fusuma-node-{}\"",
        error.to_raw()
    )));
    assert!(
        page.html
            .contains(&format!("id=\"fusuma-node-{}\"", error.to_raw()))
    );
    assert!(page.html.contains("Use &lt; 3 &amp; retry"));
    host.sync(&mut tree, None, &view("3", None)).unwrap();
    let update = tree_update(&tree, "Inspector");
    let node = &update
        .nodes
        .iter()
        .find(|(id, _)| *id == ak_id(input))
        .unwrap()
        .1;
    assert_eq!(node.invalid(), None);
    assert_eq!(node.error_message(), None);
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    assert!(!page.html.contains("aria-invalid="));
    assert!(!page.html.contains("aria-errormessage="));
}

#[test]
fn hidden_moved_removed_and_reused_error_nodes_do_not_redirect_the_relationship() {
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &view("x", Some("Problem")))
        .unwrap();
    let input = field(&tree);
    let error = tree.semantic(input).unwrap().error_message.unwrap();
    tree.set_hidden(error, true);
    assert_eq!(tree.semantic(input).unwrap().error_message, None);
    tree.set_hidden(error, false);
    assert_eq!(tree.semantic(input).unwrap().error_message, Some(error));
    let root = host.root().unwrap();
    let pair = tree.first_child(root).unwrap();
    assert!(tree.reparent(error, pair, None));
    assert_eq!(tree.semantic(input).unwrap().error_message, None);
    assert!(tree.remove(error));
    let replacement = tree
        .label(Some(root), "Different", fusuma_ui::TextRole::Caption)
        .unwrap();
    assert_ne!(replacement, error);
    assert_eq!(tree.semantic(input).unwrap().error_message, None);
    assert!(!tree.set_labelled_stack_error(pair, Some(error)));
}

#[test]
fn an_ordinary_row_never_inherits_a_previous_validation_error() {
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &view("bad", Some("Problem")))
        .unwrap();
    let input = field(&tree);
    let plain = property_row(
        "Width & size",
        text_field("bad").on_input(changed),
        100,
        false,
    );
    host.sync(&mut tree, None, &plain).unwrap();
    assert_eq!(tree.semantic(input).unwrap().error_message, None);
}

#[test]
fn a_foreign_button_is_replaced_not_marked_invalid() {
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(
        &mut tree,
        None,
        &property_row("Width", button("Change").on_press(Msg::Pressed), 100, false),
    )
    .unwrap();
    let old = tree
        .semantics()
        .find(|s| s.role == Role::Button)
        .unwrap()
        .id;
    host.sync(&mut tree, None, &view("bad", Some("Problem")))
        .unwrap();
    assert!(!tree.contains(old));
    assert!(tree.semantic(field(&tree)).unwrap().error_message.is_some());
}

#[test]
fn assist_typing_still_sends_a_proposal_without_accepting_it() {
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &view("", None)).unwrap();
    let input = field(&tree);
    assert_eq!(tree.assist(Assist::Focus(input)), Assisted::Done);
    assert_eq!(tree.assist(Assist::Type(input, "7")), Assisted::Done);
    let action = tree.pop_action().unwrap();
    assert_eq!(
        host.message(&tree, action),
        Some(Msg::Changed("7".to_owned()))
    );
    host.sync(&mut tree, None, &view("", Some("Rejected")))
        .unwrap();
    assert_eq!(tree.semantic(input).unwrap().name, "");
    assert!(tree.semantic(input).unwrap().error_message.is_some());
}

#[cfg(not(feature = "alloc"))]
#[test]
fn failed_mount_rolls_back_nodes_and_handlers_and_can_retry() {
    let mut tree = Tree::<3>::new();
    let mut host = Host::<Msg, 8>::new();
    for _ in 0..2 {
        assert_eq!(
            host.sync(&mut tree, None, &view("", Some("Required"))),
            Err(fusuma_ui::BuildError::Full)
        );
        assert_eq!(tree.len(), 0);
        assert!(host.msgs().is_empty());
        assert_eq!(host.root(), None);
    }
}

#[cfg(not(feature = "alloc"))]
#[test]
fn full_capacity_plain_and_validated_transitions_reuse_the_reserved_error_slot() {
    let mut tree = Tree::<5>::new();
    let mut host = Host::<Msg, 8>::new();
    let plain = property_row(
        "Width & size",
        text_field("bad").on_input(changed),
        100,
        false,
    );
    host.sync(&mut tree, None, &plain).unwrap();
    assert_eq!(tree.len(), 5);
    let input = field(&tree);
    assert!(tree.focus(input));
    assert_eq!(tree.semantic(input).unwrap().error_message, None);

    host.sync(&mut tree, None, &view("bad", Some("Problem")))
        .unwrap();
    assert_eq!(tree.len(), 5);
    assert_eq!(tree.focused(), Some(input));
    let error = tree.semantic(input).unwrap().error_message.unwrap();
    assert_eq!(tree.semantic(error).unwrap().name, "Problem");
    assert_eq!(tree.refused(), 0);

    host.sync(&mut tree, None, &plain).unwrap();
    assert_eq!(tree.focused(), Some(input));
    assert_eq!(tree.semantic(input).unwrap().error_message, None);
    assert!(!tree.semantics().any(|s| s.name == "Problem"));
    assert_eq!(tree.len(), 5);
    assert_eq!(tree.refused(), 0);
}
