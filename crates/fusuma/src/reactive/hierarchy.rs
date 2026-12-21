//! A keyed, controlled hierarchy view over the application's visible preorder.
use fusuma_ui::{BuildError, Length, NodeId, Style};

use super::{Cx, Handler, Part, View, ViewMarker, each};

/// One visible row. IDs must be unique within the hierarchy and stable across rebuilds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HierarchyRow<'a> {
    /// Application-owned stable ID, independent of the toolkit's node handles.
    pub id: u32,
    /// Accessible and visible row name.
    pub label: &'a str,
    /// Number of ancestors. Roots have depth zero.
    pub depth: u32,
    /// A branch's controlled expansion state, or `None` for a leaf.
    pub expanded: Option<bool>,
    /// Whether this row can be focused and operated.
    pub enabled: bool,
}

/// A controlled hierarchy. Rows describe only the currently visible preorder.
#[derive(Clone, Copy, Debug)]
pub struct Hierarchy<'a, M> {
    label: &'a str,
    rows: &'a [HierarchyRow<'a>],
    selected: Option<u32>,
    select: fn(u32) -> M,
    toggle: fn(u32, bool) -> M,
}

/// Creates a named hierarchy over the visible rows. Supply a nonempty accessible `label`.
/// Selection and expansion are changed by the app in response to messages, not by the view.
/// IDs must be unique; after collapse or filtering the application must choose an appropriate
/// visible selection. Focus is restored after rebuilding to the nearest surviving ancestor,
/// then the selected row, then the first enabled row, and revealed after layout.
///
/// # Example
/// ```
/// use fusuma::{HierarchyRow, hierarchy};
/// let rows = [HierarchyRow { id: 1, label: "Camera", depth: 0, expanded: None, enabled: true }];
/// let scene = hierarchy("Scene", &rows, Some(1), |id| (id, None), |id, open| (id, Some(open)));
/// # let _ = scene;
/// ```
#[must_use]
pub const fn hierarchy<'a, M>(
    label: &'a str,
    rows: &'a [HierarchyRow<'a>],
    selected: Option<u32>,
    select: fn(u32) -> M,
    toggle: fn(u32, bool) -> M,
) -> Hierarchy<'a, M> {
    Hierarchy {
        label,
        rows,
        selected,
        select,
        toggle,
    }
}

#[derive(Clone, Copy)]
struct RowView<'a, M> {
    row: HierarchyRow<'a>,
    selected: bool,
    select: fn(u32) -> M,
    toggle: fn(u32, bool) -> M,
}
impl<M> ViewMarker for RowView<'_, M> {}
impl<M: Clone> RowView<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_text(node, self.row.label);
        cx.tree
            .set_hierarchy_item(node, self.row.depth, self.row.expanded);
        cx.tree.set_checked(node, self.selected);
        cx.tree.set_enabled(node, self.row.enabled);
        cx.tree.set_style(node, Style::new().width(Length::Fill(1)));
        cx.msgs.on(node, Handler::Press((self.select)(self.row.id)));
        if self.row.expanded.is_some() {
            cx.msgs
                .on(node, Handler::ToggleKey(self.row.id, self.toggle));
        }
    }
}
impl<M: Clone> View<M> for RowView<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.hierarchy_item(
            parent,
            self.row.label,
            self.row.depth,
            self.row.expanded,
            self.selected,
        )?;
        self.sync(cx, node);
        Ok(node)
    }
    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Hierarchy<'_, M> {}
impl<M: Clone> View<M> for Hierarchy<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let root = cx
            .tree
            .hierarchy(parent, self.label, Style::new().width(Length::Fill(1)))?;
        let rows = each(
            self.rows,
            |r| r.id,
            |r| RowView {
                row: *r,
                selected: self.selected == Some(r.id),
                select: self.select,
                toggle: self.toggle,
            },
        );
        if let Err(error) = rows.build_part(cx, root) {
            cx.tree.remove(root);
            return Err(error);
        }
        Ok(root)
    }
    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, root: NodeId) {
        if !cx.tree.is_hierarchy(root) {
            cx.replace(self, root);
            return;
        }
        cx.tree.set_hierarchy_label(root, self.label);
        // If a focused row disappears (e.g. an external collapse), retain the nearest surviving
        // enabled ancestor. Remember keys before reconciliation, not indices into either list.
        let focused = cx
            .tree
            .focused()
            .filter(|&n| cx.tree.parent_of(n) == Some(root));
        let mut fallback = None;
        if let Some(node) = focused {
            let key = cx.tree.key_of(node);
            if !self.rows.iter().any(|r| r.id == key && r.enabled) {
                let mut depth = cx.tree.hierarchy_depth(node).unwrap_or(0);
                let mut at = cx.tree.nodes_prev(node);
                while let Some(n) = at {
                    if let Some(ancestor_depth) = cx.tree.hierarchy_depth(n)
                        && ancestor_depth < depth
                    {
                        // Once a parent is found, earlier siblings at the same depth are
                        // cousins, not ancestors, even if the parent disappeared.
                        depth = ancestor_depth;
                        let key = cx.tree.key_of(n);
                        if self.rows.iter().any(|r| r.id == key && r.enabled) {
                            fallback = Some(key);
                            break;
                        }
                    }
                    at = cx.tree.nodes_prev(n);
                }
                fallback = fallback
                    .or_else(|| {
                        self.rows
                            .iter()
                            .find(|r| r.enabled && self.selected == Some(r.id))
                            .map(|r| r.id)
                    })
                    .or_else(|| self.rows.iter().find(|r| r.enabled).map(|r| r.id));
            }
        }
        let rows = each(
            self.rows,
            |r| r.id,
            |r| RowView {
                row: *r,
                selected: self.selected == Some(r.id),
                select: self.select,
                toggle: self.toggle,
            },
        );
        let mut cursor = cx.tree.first_child(root);
        rows.rebuild_part(cx, root, &mut cursor);
        if let Some(key) = fallback {
            let mut at = cx.tree.first_child(root);
            while let Some(n) = at {
                if cx.tree.key_of(n) == key {
                    cx.tree.focus_after_update(n);
                    break;
                }
                at = cx.tree.next_sibling(n);
            }
        }
    }
}
