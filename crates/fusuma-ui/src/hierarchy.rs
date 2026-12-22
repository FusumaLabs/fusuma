//! Native, controlled hierarchy rows. The caller supplies the visible preorder and owns expansion.
use crate::focus::Key;
use crate::tree::{
    Action, ActionKind, Axis, BuildError, Flags, Kind, NodeId, StackRole, Style, Tree,
};

/// The visible hierarchy metadata stored with a row, not with every node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowMeta {
    pub(crate) depth: u32,
    pub(crate) expanded: Option<bool>,
}

impl RowMeta {
    /// Keep a disclosure and some label room on narrow rows, even at untrusted depths.
    pub(crate) fn slot(self, rect: fusuma_render::Rect) -> (u32, u32) {
        let unit = (rect.h / 2).max(1);
        let indent = self
            .depth
            .min(16)
            .saturating_mul(unit)
            .min(rect.w.saturating_sub(unit.saturating_mul(2)));
        (indent, unit)
    }
}

impl<const N: usize> Tree<N> {
    /// Adds a hierarchy container. Its children are the visible rows in preorder.
    ///
    /// # Errors
    /// Returns a build error if the node cannot be added.
    pub fn hierarchy(
        &mut self,
        parent: Option<NodeId>,
        label: &str,
        style: Style,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Stack(
                Axis::Column,
                StackRole::Hierarchy(crate::SmallText::new(label)),
            ),
            style,
        )
    }

    /// Updates the accessible name of a hierarchy container.
    pub fn set_hierarchy_label(&mut self, id: NodeId, label: &str) {
        let Some(i) = self.slot(id) else { return };
        let Kind::Stack(_, StackRole::Hierarchy(current)) = &mut self.nodes[i].kind else {
            return;
        };
        let name = crate::SmallText::new(label);
        if *current != name {
            *current = name;
            self.request(i, Flags::PAINT);
        }
    }

    /// Adds a visible row under a hierarchy container. `depth` is zero for roots; `expanded` is
    /// `None` for leaves. Selection and expansion requests are reported as actions; the caller
    /// owns the state.
    ///
    /// # Errors
    /// Returns a build error if the node cannot be added.
    pub fn hierarchy_item(
        &mut self,
        parent: Option<NodeId>,
        label: &str,
        depth: u32,
        expanded: Option<bool>,
        selected: bool,
    ) -> Result<NodeId, BuildError> {
        let parent = parent.ok_or(BuildError::NoSuchParent)?;
        let parent_slot = self.slot(parent).ok_or(BuildError::NoSuchParent)?;
        if !matches!(
            self.nodes[parent_slot].kind,
            Kind::Stack(Axis::Column, StackRole::Hierarchy(_))
        ) {
            return Err(BuildError::NotContainer);
        }
        let id = self.list_item(Some(parent), label, selected)?;
        self.set_hierarchy_item(id, depth, expanded);
        Ok(id)
    }

    /// Updates a row's controlled hierarchy state without emitting an action.
    pub fn set_hierarchy_item(&mut self, id: NodeId, depth: u32, expanded: Option<bool>) {
        let Some(i) = self.slot(id) else { return };
        let Some(parent) = self.nodes[i].parent.map(usize::from) else {
            return;
        };
        if !matches!(
            self.nodes[parent].kind,
            Kind::Stack(Axis::Column, StackRole::Hierarchy(_))
        ) {
            return;
        }
        let Kind::ListItem {
            hierarchy,
            action: false,
            ..
        } = &mut self.nodes[i].kind
        else {
            return;
        };
        let value = Some(RowMeta { depth, expanded });
        if *hierarchy != value {
            *hierarchy = value;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// Whether this node is a hierarchy container.
    #[must_use]
    pub fn is_hierarchy(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|i| {
            matches!(
                self.nodes[i].kind,
                Kind::Stack(Axis::Column, StackRole::Hierarchy(_))
            )
        })
    }

    pub(crate) fn hierarchy_member(&self, i: usize) -> bool {
        self.hierarchy_meta(i).is_some()
            && self.nodes[i].parent.map(usize::from).is_some_and(|p| {
                matches!(
                    self.nodes[p].kind,
                    Kind::Stack(Axis::Column, StackRole::Hierarchy(_))
                )
            })
    }

    pub(crate) fn hierarchy_request_expand(&mut self, id: NodeId, expanded: bool) -> bool {
        let Some(i) = self.slot(id) else { return false };
        if !self.hierarchy_member(i)
            || !self.focusable(i)
            || self.hierarchy_meta(i).and_then(|r| r.expanded) != Some(!expanded)
        {
            return false;
        }
        self.hierarchy_toggle(i, expanded);
        true
    }

    /// The logical depth of a hierarchy row, if this is one.
    #[must_use]
    pub fn hierarchy_depth(&self, id: NodeId) -> Option<u32> {
        self.slot(id)
            .and_then(|i| self.hierarchy_meta(i))
            .map(|row| row.depth)
    }

    fn hierarchy_meta(&self, i: usize) -> Option<RowMeta> {
        match self.nodes[i].kind {
            Kind::ListItem { hierarchy, .. } => hierarchy,
            _ => None,
        }
    }

    fn hierarchy_usable(&self, i: usize) -> bool {
        self.hierarchy_meta(i).is_some() && self.focusable(i) && !self.nodes[i].hidden()
    }

    /// The containing hierarchy of a row, if it is in an input scope.
    pub(crate) fn hierarchy_parent(&self, i: usize) -> Option<usize> {
        if !self.hierarchy_member(i) {
            return None;
        }
        self.nodes[i].parent.map(usize::from)
    }

    /// A hierarchy contributes one tab stop: the focused row, otherwise its selected or first enabled row.
    pub(crate) fn hierarchy_tab_target(&self, parent: usize) -> Option<usize> {
        if let Some(focused) = self.focus.and_then(|id| self.slot(id))
            && self.nodes[focused].parent == Some(parent as u16)
            && self.hierarchy_usable(focused)
        {
            return Some(focused);
        }
        let mut at = self.nodes[parent].first.map(usize::from);
        let mut first = None;
        while let Some(row) = at {
            if self.hierarchy_usable(row) {
                first = first.or(Some(row));
                if matches!(self.nodes[row].kind, Kind::ListItem { selected: true, .. }) {
                    return Some(row);
                }
            }
            at = self.nodes[row].next.map(usize::from);
        }
        first
    }

    /// Offers a hierarchy navigation key only to the focused hierarchy row. Returns whether the
    /// row owned the key, even at a boundary. Hosts use this before global shortcuts.
    pub fn scoped_hierarchy_key(&mut self, key: Key) -> bool {
        let Some(i) = self.focus.and_then(|id| self.slot(id)) else {
            return false;
        };
        self.focusable(i) && self.hierarchy_key(i, key)
    }

    /// Handle navigation only when a hierarchy row itself has focus. Boundaries do not wrap.
    pub(crate) fn hierarchy_key(&mut self, i: usize, key: Key) -> bool {
        let Some(meta) = self.hierarchy_meta(i) else {
            return false;
        };
        let Some(parent) = self.nodes[i].parent.map(usize::from) else {
            return false;
        };
        if !matches!(
            self.nodes[parent].kind,
            Kind::Stack(Axis::Column, StackRole::Hierarchy(_))
        ) {
            return false;
        }
        if !matches!(
            key,
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::Activate
        ) {
            return false;
        }
        let mut target = None;
        match key {
            Key::Left if meta.expanded == Some(true) => self.hierarchy_toggle(i, false),
            Key::Right if meta.expanded == Some(false) => self.hierarchy_toggle(i, true),
            Key::Activate => self.hierarchy_activate(i),
            Key::Right if meta.expanded != Some(true) => {}
            Key::Down | Key::Up | Key::Home | Key::End | Key::Left | Key::Right => {
                let forward = matches!(key, Key::Down | Key::Home | Key::Right);
                let mut at = match key {
                    Key::Home => self.nodes[parent].first,
                    Key::End => self.nodes[parent].last,
                    _ if forward => self.nodes[i].next,
                    _ => self.nodes[i].prev,
                }
                .map(usize::from);
                let mut ancestor_depth = meta.depth;
                while let Some(row) = at {
                    let Some(candidate) = self.hierarchy_meta(row) else {
                        break;
                    };
                    if key == Key::Right && candidate.depth <= meta.depth {
                        break;
                    }
                    if key == Key::Left {
                        if candidate.depth >= ancestor_depth {
                            at = self.nodes[row].prev.map(usize::from);
                            continue;
                        }
                        ancestor_depth = candidate.depth;
                    }
                    if self.hierarchy_usable(row) {
                        target = Some(row);
                        break;
                    }
                    at = if forward {
                        self.nodes[row].next
                    } else {
                        self.nodes[row].prev
                    }
                    .map(usize::from);
                }
            }
            _ => {}
        }
        if let Some(to) = target.filter(|&to| to != i) {
            self.set_focus(Some(to), true);
            self.hierarchy_select(to);
        }
        true
    }

    /// Whether a point is in this branch's disclosure slot.
    pub(crate) fn hierarchy_disclosure_at(&self, i: usize, p: fusuma_render::Point) -> bool {
        let Some(row) = self.hierarchy_meta(i) else {
            return false;
        };
        if row.expanded.is_none() {
            return false;
        }
        let rect = self.nodes[i].rect;
        let (start, unit) = row.slot(rect);
        let end = start.saturating_add(unit);
        let x = i64::from(p.x) - i64::from(rect.x);
        x >= i64::from(start) && x < i64::from(end)
    }

    pub(crate) fn hierarchy_disclose(&mut self, i: usize) {
        if let Some(expanded) = self.hierarchy_meta(i).and_then(|row| row.expanded) {
            self.hierarchy_toggle(i, !expanded);
        }
    }

    /// Pointer label presses select; the disclosure and keyboard activation have separate meanings.
    pub(crate) fn hierarchy_pointer_select(&mut self, i: usize) -> bool {
        if self.hierarchy_meta(i).is_none() {
            return false;
        }
        self.hierarchy_select(i);
        true
    }

    /// Branch activation requests a toggle; leaf activation is delivered once even when selected.
    pub(crate) fn hierarchy_activate(&mut self, i: usize) {
        match self.hierarchy_meta(i).and_then(|row| row.expanded) {
            Some(expanded) => self.hierarchy_toggle(i, !expanded),
            None => self.push_action(Action {
                source: self.id_of(i),
                kind: ActionKind::Clicked,
            }),
        }
    }

    pub(crate) fn hierarchy_select(&mut self, i: usize) {
        if matches!(
            self.nodes[i].kind,
            Kind::ListItem {
                selected: false,
                hierarchy: Some(_),
                ..
            }
        ) {
            self.push_action(Action {
                source: self.id_of(i),
                kind: ActionKind::Selected,
            });
        }
    }

    pub(crate) fn hierarchy_toggle(&mut self, i: usize, expanded: bool) {
        self.push_action(Action {
            source: self.id_of(i),
            kind: ActionKind::Toggled(expanded),
        });
    }
}
