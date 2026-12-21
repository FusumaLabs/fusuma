#![allow(clippy::unwrap_used)]
//! Tree roles, logical levels, expansion, and keyboard focus in accessibility bridges.
use accesskit::{Action, Role as AkRole};
use fusuma_access::{ak_id, tree_update, web::page_of};
use fusuma_render::Rect;
use fusuma_ui::{Style, Theme, Tree};

#[test]
fn accesskit_and_html_preserve_hierarchy_semantics() {
    let mut t = Tree::<8>::new();
    let tree = t.hierarchy(None, "Scene hierarchy", Style::new()).unwrap();
    let root = t
        .hierarchy_item(Some(tree), "Scene", 0, Some(true), true)
        .unwrap();
    let child = t
        .hierarchy_item(Some(tree), "Mesh", 1, None, false)
        .unwrap();
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 240, 160));
    let update = tree_update(&t, "Studio");
    let node = |id| {
        &update
            .nodes
            .iter()
            .find(|(n, _)| *n == ak_id(id))
            .unwrap()
            .1
    };
    assert_eq!(node(tree).role(), AkRole::Tree);
    assert_eq!(node(tree).label(), Some("Scene hierarchy"));
    assert_eq!(node(root).role(), AkRole::TreeItem);
    assert_eq!(
        node(root).level(),
        Some(0),
        "AccessKit levels are zero based"
    );
    assert_eq!(node(root).is_expanded(), Some(true));
    assert!(node(root).supports_action(Action::Collapse));
    assert!(node(root).supports_action(Action::ScrollIntoView));
    assert!(node(child).supports_action(Action::ScrollIntoView));
    assert_eq!(node(child).level(), Some(1));
    assert_eq!(node(child).is_expanded(), None);
    let page = page_of(|visit| t.semantics().for_each(|s| visit(&s)));
    assert!(page.html.contains("role=\"tree\""));
    assert!(page.html.contains("aria-label=\"Scene hierarchy\""));
    assert!(page.html.contains("role=\"treeitem\""));
    assert!(page.html.contains("aria-level=\"1\""));
    assert!(page.html.contains("aria-level=\"2\""));
    assert!(page.html.contains("aria-expanded=\"true\""));
    assert_eq!(page.html.matches("tabindex=\"0\"").count(), 1);
    assert_eq!(page.html.matches("tabindex=\"-1\"").count(), 1);
}
