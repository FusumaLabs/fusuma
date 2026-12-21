#![allow(clippy::unwrap_used)]
//! Key caps and code surfaces follow the active theme on build and rebuild.
use fusuma::render::Rect;
use fusuma::{Host, View, code_block, code_view, kbd};
use fusuma_ui::{CellMeasure, Density, NodeId, Style, Theme, Tree};

fn assert_insets<V: View<()>>(view: &V, code: bool) {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let mut host = Host::<(), 4>::new();
    let mut custom = Theme::FUSUMA;
    custom.spacing.xs = 3;
    custom.spacing.sm = 7;
    custom.spacing.md = 13;
    let themes = [
        custom,
        Theme::FUSUMA,
        Theme::MATERIAL3,
        Theme::MATERIAL3.scaled(200),
        custom.with_density(Density::Compact),
        Theme::CELLS,
        custom,
    ];
    let mut nodes: Option<(NodeId, NodeId)> = None;
    for theme in themes {
        host.sync_themed(&mut tree, Some(root), view, &theme)
            .unwrap();
        tree.update(&CellMeasure, &theme, Rect::new(0, 0, 800, 800));
        let parent = tree.first_child(root).unwrap();
        let child = tree.first_child(parent).unwrap();
        if let Some(old) = nodes {
            assert_eq!(old, (parent, child));
        }
        nodes = Some((parent, child));
        assert_eq!(tree.children(parent).count(), 1);
        let outer = tree.rect(parent).unwrap();
        let inner = tree.rect(child).unwrap();
        let pad = if code { theme.pad_md() } else { theme.pad_sm() } as i32;
        assert_eq!(inner.x - outer.x, pad);
        assert_eq!(inner.y - outer.y, pad);
        assert_eq!(outer.right() - inner.right(), pad);
        assert_eq!(outer.bottom() - inner.bottom(), pad);
        assert!(tree.semantics().any(|s| s.name == "Hello"));
    }
}

#[test]
fn cap_follows_theme_tokens() {
    assert_insets(&kbd("Hello"), false);
}
#[test]
fn code_block_follows_theme_tokens() {
    assert_insets(&code_block::<()>("Hello"), true);
}
#[test]
fn code_view_follows_theme_tokens() {
    assert_insets(&code_view::<()>("Hello"), true);
}

#[test]
fn cached_surfaces_revisit_on_theme_change() {
    assert_insets(&fusuma::lazy(&1, || kbd("Hello")), false);
    assert_insets(&fusuma::lazy(&1, || code_block::<()>("Hello")), true);
    assert_insets(&fusuma::lazy(&1, || code_view::<()>("Hello")), true);
}

#[test]
fn changed_content_keeps_node_identity_and_updates_semantics() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let mut host = Host::<(), 4>::new();
    host.sync_themed(&mut tree, Some(root), &kbd("Old"), &Theme::FUSUMA)
        .unwrap();
    let cap = tree.first_child(root).unwrap();
    let label = tree.first_child(cap).unwrap();
    host.sync_themed(&mut tree, Some(root), &kbd("New"), &Theme::MATERIAL3)
        .unwrap();
    assert_eq!(tree.first_child(root), Some(cap));
    assert_eq!(tree.first_child(cap), Some(label));
    assert!(tree.semantics().any(|s| s.name == "New"));
    assert!(!tree.semantics().any(|s| s.name == "Old"));
}

#[test]
fn code_surfaces_rebuild_content_without_replacing_nodes() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let mut host = Host::<(), 4>::new();
    host.sync_themed(
        &mut tree,
        Some(root),
        &code_block::<()>("Old"),
        &Theme::FUSUMA,
    )
    .unwrap();
    let panel = tree.first_child(root).unwrap();
    let text = tree.first_child(panel).unwrap();
    host.sync_themed(
        &mut tree,
        Some(root),
        &code_block::<()>("New"),
        &Theme::MATERIAL3,
    )
    .unwrap();
    assert_eq!(tree.first_child(root), Some(panel));
    assert_eq!(tree.first_child(panel), Some(text));
    assert!(tree.semantics().any(|s| s.name == "New"));

    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let mut host = Host::<(), 4>::new();
    host.sync_themed(
        &mut tree,
        Some(root),
        &code_view::<()>("one\n  two"),
        &Theme::FUSUMA,
    )
    .unwrap();
    let panel = tree.first_child(root).unwrap();
    let text = tree.first_child(panel).unwrap();
    host.sync_themed(
        &mut tree,
        Some(root),
        &code_view::<()>("new\n  lines"),
        &Theme::MATERIAL3,
    )
    .unwrap();
    assert_eq!(tree.first_child(root), Some(panel));
    assert_eq!(tree.first_child(panel), Some(text));
    assert_eq!(tree.children(panel).count(), 1);
    assert!(tree.semantics().any(|s| s.name == "new\n  lines"));
}
