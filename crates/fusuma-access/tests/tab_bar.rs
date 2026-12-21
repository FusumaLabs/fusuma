#![allow(clippy::unwrap_used)]
//! Accessible tab groups retain grouping, selected state and one roving tab stop on each bridge.

use accesskit::Role as AkRole;
use fusuma_access::{ak_id, tree_update, web::page_of};
use fusuma_render::Rect;
use fusuma_ui::{Style, Theme, Tree};

#[test]
fn regression_accesskit_and_html_have_scoped_tab_group_semantics() {
    let mut tree = Tree::<8>::new();
    let bar = tree.tab_bar(None, Style::new()).unwrap();
    tree.set_tab_bar_label(bar, "Views");
    let a = tree.tab(Some(bar), None, "Plan", true).unwrap();
    let b = tree.tab(Some(bar), None, "Section", false).unwrap();
    let c = tree.tab(Some(bar), None, "Volume", false).unwrap();
    tree.set_enabled(b, false);
    let surface = sumie::new(240, 80).unwrap();
    tree.update(&surface, &Theme::FUSUMA, Rect::new(0, 0, 240, 80));
    assert!(tree.focus(a));
    let update = tree_update(&tree, "Studio");
    let node = |id| {
        &update
            .nodes
            .iter()
            .find(|(n, _)| *n == ak_id(id))
            .unwrap()
            .1
    };
    assert_eq!(node(bar).role(), AkRole::TabList);
    assert_eq!(node(bar).label(), Some("Views"));
    assert_eq!(node(a).role(), AkRole::Tab);
    assert_eq!(node(a).is_selected(), Some(true));
    assert_eq!(node(c).is_selected(), Some(false));
    assert!(node(b).is_disabled());

    let page = page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    assert!(page.html.contains("role=\"tablist\""));
    assert!(page.html.contains("aria-label=\"Views\""));
    assert_eq!(page.html.matches("role=\"tab\"").count(), 3);
    assert_eq!(page.html.matches("tabindex=\"0\"").count(), 1);
    assert!(page.html.contains("aria-selected=\"true\""));
    assert!(page.html.contains("aria-selected=\"false\""));
    assert!(page.html.contains("aria-disabled=\"true\""));
}

#[test]
fn regression_dom_focus_not_selection_is_the_roving_stop_after_rejection() {
    use fusuma_ui::Key;
    let mut tree = Tree::<8>::new();
    let bar = tree.tab_bar(None, Style::new()).unwrap();
    let selected = tree.tab(Some(bar), None, "Plan", true).unwrap();
    let focused = tree.tab(Some(bar), None, "Volume", false).unwrap();
    assert!(tree.focus(selected));
    tree.key(Key::Right);
    tree.set_checked(selected, true);
    assert_eq!(tree.focused(), Some(focused));
    let page = page_of(|visit| tree.semantics().for_each(|s| visit(&s)));
    let element = |id: fusuma_ui::NodeId| {
        let marker = format!("data-fid=\"{}\"", id.to_raw());
        let from = page.html.find(&marker).unwrap();
        let end = page.html[from..].find('>').unwrap() + from;
        &page.html[from..end]
    };
    assert!(element(selected).contains("tabindex=\"-1\""));
    assert!(element(focused).contains("tabindex=\"0\""));
}
