#![allow(clippy::unwrap_used)]
//! Controlled hierarchy integration through the real reactive host and toolkit event path.
use fusuma::{HierarchyRow, Host, hierarchy};
use fusuma_render::Rect;
use fusuma_ui::{Key, NodeId, Style, Theme, Tree};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Select(u32),
    Expand(u32, bool),
}

const ROOT: HierarchyRow<'static> = HierarchyRow {
    id: u32::MAX,
    label: "Scene",
    depth: 0,
    expanded: Some(true),
    enabled: true,
};
const CHILD: HierarchyRow<'static> = HierarchyRow {
    id: 70000,
    label: "Mesh",
    depth: 1,
    expanded: None,
    enabled: true,
};
const OTHER: HierarchyRow<'static> = HierarchyRow {
    id: 4,
    label: "Light",
    depth: 0,
    expanded: None,
    enabled: true,
};

struct Page {
    tree: Tree<32>,
    host: Host<Msg, 32>,
    root: NodeId,
}
impl Page {
    fn new() -> Self {
        let mut tree = Tree::new();
        let root = tree.column(None, Style::new()).unwrap();
        Self {
            tree,
            host: Host::new(),
            root,
        }
    }
    fn sync(&mut self, rows: &[HierarchyRow<'_>], selected: Option<u32>) {
        self.host
            .sync(
                &mut self.tree,
                Some(self.root),
                &hierarchy("Scene hierarchy", rows, selected, Msg::Select, Msg::Expand),
            )
            .unwrap();
        let screen = sumie::new(8, 8).unwrap();
        self.tree
            .update(&screen, &Theme::DARK, Rect::new(0, 0, 240, 160));
    }
    fn node(&self, id: u32) -> NodeId {
        let tree = self.tree.first_child(self.root).unwrap();
        self.tree
            .children(tree)
            .find(|&node| self.tree.key_of(node) == id)
            .unwrap()
    }
    fn message(&mut self) -> Option<Msg> {
        self.tree
            .pop_action()
            .and_then(|a| self.host.message(&self.tree, a))
    }
}

#[test]
fn stable_ids_and_focus_survive_reorder_and_recover_after_external_collapse() {
    let mut p = Page::new();
    p.sync(&[ROOT, CHILD, OTHER], Some(CHILD.id));
    let child = p.node(CHILD.id);
    let root = p.node(ROOT.id);
    assert!(p.tree.focus(child));
    p.sync(&[OTHER, ROOT, CHILD], Some(CHILD.id));
    assert_eq!(p.node(CHILD.id), child);
    assert_eq!(p.tree.focused(), Some(child));
    let collapsed = HierarchyRow {
        expanded: Some(false),
        ..ROOT
    };
    p.sync(&[OTHER, collapsed], Some(ROOT.id));
    assert_eq!(p.node(ROOT.id), root);
    assert_eq!(
        p.tree.focused(),
        Some(root),
        "focus recovers after the child is removed"
    );
    assert_eq!(p.tree.semantic(root).unwrap().expanded, Some(false));
}

#[test]
fn keyboard_requests_keep_full_application_ids_and_are_controlled() {
    let mut p = Page::new();
    let collapsed = HierarchyRow {
        expanded: Some(false),
        ..ROOT
    };
    p.sync(&[collapsed, OTHER], Some(ROOT.id));
    let root = p.node(ROOT.id);
    assert!(p.tree.focus(root));
    p.tree.key(Key::Right);
    assert_eq!(p.message(), Some(Msg::Expand(u32::MAX, true)));
    assert_eq!(p.tree.semantic(root).unwrap().expanded, Some(false));
    p.sync(&[ROOT, CHILD, OTHER], Some(ROOT.id));
    p.tree.key(Key::Right);
    assert_eq!(p.message(), Some(Msg::Select(70000)));
    assert_eq!(p.tree.focused(), Some(p.node(CHILD.id)));
}

#[cfg(not(feature = "check-layout"))]
#[test]
fn steady_hierarchy_rebuild_has_no_allocations_and_no_dirty_frame() {
    use allocation_counter::measure;
    let rows = [ROOT, CHILD, OTHER];
    let mut p = Page::new();
    p.sync(&rows, Some(ROOT.id));
    let mut screen = sumie::new(240, 160).unwrap();
    p.tree.paint(&mut screen, &Theme::DARK).unwrap();
    let allocations = measure(|| {
        p.host
            .sync(
                &mut p.tree,
                Some(p.root),
                &hierarchy(
                    "Scene hierarchy",
                    &rows,
                    Some(ROOT.id),
                    Msg::Select,
                    Msg::Expand,
                ),
            )
            .unwrap();
    });
    assert_eq!(allocations.count_total, 0, "{allocations:?}");
    p.tree
        .update(&screen, &Theme::DARK, Rect::new(0, 0, 240, 160));
    assert!(!p.tree.needs_frame(), "unchanged hierarchy must be idle");
}

#[cfg(not(feature = "alloc"))]
#[test]
fn initial_capacity_error_does_not_leave_an_orphaned_partial_hierarchy() {
    use fusuma_ui::BuildError;
    let mut tree = Tree::<3>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let mut host = Host::<Msg, 16>::new();
    let rows = [ROOT, CHILD];
    let view = hierarchy(
        "Scene hierarchy",
        &rows,
        Some(ROOT.id),
        Msg::Select,
        Msg::Expand,
    );
    assert_eq!(
        host.sync(&mut tree, Some(root), &view),
        Err(BuildError::Full)
    );
    assert_eq!(
        tree.children(root).count(),
        0,
        "failed initial build is removed"
    );
    assert!(tree.refused() > 0);
}

#[test]
fn focus_recovery_waits_until_a_surviving_ancestor_is_reenabled() {
    let mut p = Page::new();
    let disabled_root = HierarchyRow {
        enabled: false,
        ..ROOT
    };
    p.sync(&[disabled_root, CHILD], Some(CHILD.id));
    let child = p.node(CHILD.id);
    let root = p.node(ROOT.id);
    assert!(p.tree.focus(child));
    let collapsed = HierarchyRow {
        expanded: Some(false),
        ..ROOT
    };
    p.sync(&[collapsed], Some(ROOT.id));
    assert_eq!(
        p.tree.focused(),
        Some(root),
        "focus happens after disabled state propagates"
    );
}

#[test]
fn removed_branch_recovers_to_its_ancestor_not_a_preceding_cousin() {
    let mut p = Page::new();
    let earlier = HierarchyRow {
        id: 21,
        label: "Earlier",
        depth: 1,
        expanded: Some(true),
        enabled: true,
    };
    let earlier_child = HierarchyRow {
        id: 22,
        label: "Earlier child",
        depth: 2,
        expanded: None,
        enabled: true,
    };
    let removed = HierarchyRow {
        id: 31,
        label: "Removed",
        depth: 1,
        expanded: Some(true),
        enabled: true,
    };
    let focused = HierarchyRow {
        id: 32,
        label: "Focused",
        depth: 2,
        expanded: None,
        enabled: true,
    };
    p.sync(
        &[ROOT, earlier, earlier_child, removed, focused],
        Some(focused.id),
    );
    let root = p.node(ROOT.id);
    let focused_node = p.node(focused.id);
    assert!(p.tree.focus(focused_node));
    p.sync(&[ROOT, earlier, earlier_child], Some(ROOT.id));
    assert_eq!(
        p.tree.focused(),
        Some(root),
        "preceding cousin is not an ancestor"
    );
}
