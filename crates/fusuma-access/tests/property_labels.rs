//! Explicit labels do not change the editor's value or placeholder.
use fusuma_access::{ak_id, tree_update};
use fusuma_ui::{Axis, Style, TextRole, Tree};

#[test]
fn a_label_names_the_focused_editor_in_accesskit_and_html() {
    let mut tree = Tree::<16>::new();
    let root = tree.labelled_stack(None, Axis::Row, Style::new()).unwrap();
    let label = tree
        .label(Some(root), "Width & height", TextRole::Caption)
        .unwrap();
    let field = tree.text_input(Some(root), "2.5").unwrap();
    tree.set_placeholder(field, "metres");
    assert!(tree.set_labelled_stack(root, Axis::Row, label, field));
    assert!(tree.focus(field));
    let s = tree.semantic(field).unwrap();
    assert_eq!(
        (s.accessible_label, s.name, s.hint),
        ("Width & height", "2.5", "metres")
    );
    let a = tree_update(&tree, "Inspector");
    let node = &a
        .nodes
        .iter()
        .find(|(id, _)| *id == ak_id(field))
        .unwrap()
        .1;
    assert_eq!(node.label(), Some("Width & height"));
    assert_eq!(node.value(), Some("2.5"));
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    assert_eq!(page.focus, Some(field));
    assert!(page.html.contains("aria-label=\"Width &amp; height\""));
    assert!(page.html.contains("placeholder=\"metres\""));
    assert!(!page.html.contains("aria-label=\"metres\""));
}

#[test]
fn exact_target_does_not_follow_reordering_removal_or_slot_reuse() {
    let mut tree = Tree::<16>::new();
    let root = tree.labelled_stack(None, Axis::Row, Style::new()).unwrap();
    let label = tree.label(Some(root), "Width", TextRole::Body).unwrap();
    let field = tree.text_input(Some(root), "x").unwrap();
    let other = tree.text_input(Some(root), "y").unwrap();
    tree.set_placeholder(field, "metres");
    assert!(tree.set_labelled_stack(root, Axis::Row, label, field));
    assert!(tree.focus(field));
    tree.move_before(other, Some(field));
    assert_eq!(tree.semantic(field).unwrap().accessible_label, "Width");
    assert_eq!(tree.semantic(other).unwrap().accessible_label, "");
    tree.remove(label);
    let retained = tree.semantic(field).unwrap();
    assert!(retained.focused);
    assert_eq!(retained.hint, "metres");
    let replacement = tree.label(Some(root), "Wrong", TextRole::Body).unwrap();
    assert_eq!(tree.semantic(field).unwrap().accessible_label, "");
    assert!(tree.set_labelled_stack(root, Axis::Column, replacement, field));
    assert_eq!(tree.semantic(field).unwrap().accessible_label, "Wrong");
    tree.remove(field);
    let reused = tree.text_input(Some(root), "z").unwrap();
    assert_eq!(tree.semantic(reused).unwrap().accessible_label, "");
}

#[test]
fn a_composite_target_does_not_name_its_descendants() {
    let mut tree = Tree::<16>::new();
    let row = tree.labelled_stack(None, Axis::Row, Style::new()).unwrap();
    let label = tree.label(Some(row), "Position", TextRole::Body).unwrap();
    let group = tree.column(Some(row), Style::new()).unwrap();
    let x = tree.text_input(Some(group), "1").unwrap();
    let y = tree.text_input(Some(group), "2").unwrap();
    assert!(tree.set_labelled_stack(row, Axis::Row, label, group));
    assert_eq!(tree.semantic(group).unwrap().accessible_label, "Position");
    assert_eq!(tree.semantic(x).unwrap().accessible_label, "");
    assert_eq!(tree.semantic(y).unwrap().accessible_label, "");
}

#[test]
fn a_moved_label_is_not_read_from_another_row() {
    let mut tree = Tree::<16>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let row = tree
        .labelled_stack(Some(root), Axis::Row, Style::new())
        .unwrap();
    let elsewhere = tree.column(Some(root), Style::new()).unwrap();
    let label = tree.label(Some(row), "Width", TextRole::Body).unwrap();
    let field = tree.text_input(Some(row), "x").unwrap();
    assert!(tree.set_labelled_stack(row, Axis::Row, label, field));
    assert!(tree.reparent(label, elsewhere, None));
    assert_eq!(tree.semantic(field).unwrap().accessible_label, "");
    assert!(!tree.set_labelled_stack(row, Axis::Row, label, field));
}

#[test]
fn composite_controls_can_have_distinct_explicit_target_labels() {
    let mut tree = Tree::<20>::new();
    let parent = tree.column(None, Style::new()).unwrap();
    let xrow = tree
        .labelled_stack(Some(parent), Axis::Row, Style::new())
        .unwrap();
    let xlabel = tree.label(Some(xrow), "X", TextRole::Body).unwrap();
    let x = tree.text_input(Some(xrow), "1").unwrap();
    let yrow = tree
        .labelled_stack(Some(parent), Axis::Row, Style::new())
        .unwrap();
    let ylabel = tree.label(Some(yrow), "Y", TextRole::Body).unwrap();
    let y = tree.text_input(Some(yrow), "2").unwrap();
    assert!(tree.set_labelled_stack(xrow, Axis::Row, xlabel, x));
    assert!(tree.set_labelled_stack(yrow, Axis::Row, ylabel, y));
    assert_eq!(tree.semantic(x).unwrap().accessible_label, "X");
    assert_eq!(tree.semantic(y).unwrap().accessible_label, "Y");
}

#[test]
fn explicit_labels_override_tree_and_tab_names_without_duplicate_html_attributes() {
    let mut tree = Tree::<20>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let row = tree
        .labelled_stack(Some(root), Axis::Row, Style::new())
        .unwrap();
    let label = tree
        .label(Some(row), "Scene property", TextRole::Body)
        .unwrap();
    let hierarchy = tree
        .hierarchy(Some(row), "Original hierarchy", Style::new())
        .unwrap();
    assert!(tree.set_labelled_stack(row, Axis::Row, label, hierarchy));
    let tab_row = tree
        .labelled_stack(Some(root), Axis::Row, Style::new())
        .unwrap();
    let tab_label = tree
        .label(Some(tab_row), "View property", TextRole::Body)
        .unwrap();
    let tabs = tree.tab_bar(Some(tab_row), Style::new()).unwrap();
    tree.set_tab_bar_label(tabs, "Original tabs");
    assert!(tree.set_labelled_stack(tab_row, Axis::Row, tab_label, tabs));

    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    assert_eq!(
        page.html.matches("aria-label=\"Scene property\"").count(),
        1
    );
    assert_eq!(page.html.matches("aria-label=\"View property\"").count(), 1);
    assert!(!page.html.contains("aria-label=\"Original hierarchy\""));
    assert!(!page.html.contains("aria-label=\"Original tabs\""));
    let update = tree_update(&tree, "Inspector");
    let label_for = |id| {
        update
            .nodes
            .iter()
            .find(|(node, _)| *node == ak_id(id))
            .unwrap()
            .1
            .label()
    };
    assert_eq!(label_for(hierarchy), Some("Scene property"));
    assert_eq!(label_for(tabs), Some("View property"));
}

#[test]
fn labelled_stack_rejects_non_label_as_label_without_changing_existing_pair() {
    let mut tree = Tree::<8>::new();
    let row = tree.labelled_stack(None, Axis::Row, Style::new()).unwrap();
    let label = tree.label(Some(row), "Width", TextRole::Body).unwrap();
    let field = tree.text_input(Some(row), "2").unwrap();
    let non_label = tree.text_input(Some(row), "not a label").unwrap();
    assert!(tree.set_labelled_stack(row, Axis::Row, label, field));
    assert!(!tree.set_labelled_stack(row, Axis::Column, non_label, field));
    assert_eq!(tree.semantic(field).unwrap().accessible_label, "Width");
}

#[test]
fn explicitly_labelled_image_is_not_hidden_from_html_or_accesskit() {
    let mut tree = Tree::<8>::new();
    let row = tree.labelled_stack(None, Axis::Row, Style::new()).unwrap();
    let label = tree.label(Some(row), "Preview", TextRole::Body).unwrap();
    let image = tree.image(Some(row), 1, 1, &[0, 0, 0, 255]).unwrap();
    assert!(tree.set_labelled_stack(row, Axis::Row, label, image));
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    let marker = format!("data-fid=\"{}\"", image.to_raw());
    let tag = page
        .html
        .split_once(&marker)
        .unwrap()
        .1
        .split('>')
        .next()
        .unwrap();
    assert!(tag.contains("role=\"img\""));
    assert!(tag.contains("aria-label=\"Preview\""));
    assert!(!tag.contains("aria-hidden=\"true\""));
    let update = tree_update(&tree, "Inspector");
    let node = &update
        .nodes
        .iter()
        .find(|(id, _)| *id == ak_id(image))
        .unwrap()
        .1;
    assert_eq!(node.label(), Some("Preview"));
}

#[test]
fn a_labelled_segment_group_keeps_its_label_in_both_bridges() {
    let mut tree = Tree::<12>::new();
    let pair = tree.labelled_stack(None, Axis::Row, Style::new()).unwrap();
    let label = tree
        .label(Some(pair), "Animate", TextRole::Caption)
        .unwrap();
    let group = tree.row(Some(pair), Style::new()).unwrap();
    tree.list_item(Some(group), "Off", true).unwrap();
    tree.list_item(Some(group), "On", false).unwrap();
    assert!(tree.set_labelled_stack(pair, Axis::Row, label, group));
    assert_eq!(tree.semantic(group).unwrap().accessible_label, "Animate");

    let update = tree_update(&tree, "Preferences");
    let node = &update
        .nodes
        .iter()
        .find(|(id, _)| *id == ak_id(group))
        .unwrap()
        .1;
    assert_eq!(node.label(), Some("Animate"));
    let page = fusuma_access::web::page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    let marker = format!("id=\"fusuma-node-{}\"", group.to_raw());
    let tag = page
        .html
        .split_once(&marker)
        .unwrap()
        .1
        .split_once('>')
        .unwrap()
        .0;
    assert!(tag.contains("aria-label=\"Animate\""));
    assert!(tag.contains("role=\"listbox\""));
}
