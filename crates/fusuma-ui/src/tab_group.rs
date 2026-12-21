//! Group-scoped tab focus and selection. Built on the existing `Kind::Tab` and its normal activation path.

use crate::focus::Key;
use crate::tab_navigation::{TabKey, navigate, tab_stop};
use crate::tree::{Flags, Kind, NodeId, SmallText, StackRole, Tree};

impl<const N: usize> Tree<N> {
    /// Update the accessible name of an existing tab bar. Other node kinds are left unchanged.
    pub fn set_tab_bar_label(&mut self, id: NodeId, label: &str) {
        let Some(i) = self.slot(id) else { return };
        let Kind::Stack(_, StackRole::TabList(current)) = &mut self.nodes[i].kind else {
            return;
        };
        let name = SmallText::new(label);
        if *current != name {
            *current = name;
            self.request(i, Flags::PAINT);
        }
    }

    pub(crate) fn tab_group_parent(&self, i: usize) -> Option<usize> {
        if !matches!(self.nodes[i].kind, Kind::Tab { .. }) {
            return None;
        }
        let parent = self.nodes[i].parent.map(usize::from)?;
        matches!(
            self.nodes[parent].kind,
            Kind::Stack(_, StackRole::TabList(_))
        )
        .then_some(parent)
    }

    pub(crate) fn tab_group_usable(&self, i: usize) -> bool {
        if !self.focusable(i) {
            return false;
        }
        let mut at = Some(i);
        while let Some(node) = at {
            if self.is_absent(node) {
                return false;
            }
            at = self.nodes[node].parent.map(usize::from);
        }
        true
    }

    /// One stop per group, retaining a focused (but not necessarily selected) tab after a rejected request.
    pub(crate) fn tab_group_stop(&self, parent: usize) -> Option<usize> {
        if let Some(i) = self.focus.and_then(|id| self.slot(id))
            && self.tab_group_parent(i) == Some(parent)
            && self.tab_group_usable(i)
        {
            return Some(i);
        }
        let mut at = self.nodes[parent].first.map(usize::from);
        let mut selected = None;
        while let Some(i) = at {
            if matches!(self.nodes[i].kind, Kind::Tab { selected: true, .. }) {
                selected = Some(i);
                break;
            }
            at = self.nodes[i].next.map(usize::from);
        }
        let mut at = self.nodes[parent].first.map(usize::from);
        let siblings = core::iter::from_fn(|| {
            let current = at?;
            at = self.nodes[current].next.map(usize::from);
            Some(current)
        })
        .filter(|&node| self.tab_group_parent(node) == Some(parent));
        tab_stop(siblings, selected, |node| self.tab_group_usable(node))
    }

    /// Let the focused tab own plain horizontal navigation even when no other enabled tab exists.
    pub fn scoped_tab_key(&mut self, key: Key) -> bool {
        let Some(i) = self.focus.and_then(|id| self.slot(id)) else {
            return false;
        };
        self.tab_group_usable(i) && self.tab_group_key(i, key)
    }

    pub(crate) fn tab_group_key(&mut self, i: usize, key: Key) -> bool {
        let Some(parent) = self.tab_group_parent(i) else {
            return false;
        };
        let key = match key {
            Key::Left => TabKey::Previous,
            Key::Right => TabKey::Next,
            Key::Home => TabKey::First,
            Key::End => TabKey::Last,
            _ => return false,
        };
        let mut at = self.nodes[parent].first.map(usize::from);
        let siblings = core::iter::from_fn(|| {
            let current = at?;
            at = self.nodes[current].next.map(usize::from);
            Some(current)
        })
        .filter(|&node| self.tab_group_parent(node) == Some(parent));
        let target = navigate(siblings, Some(i), key, |node| self.tab_group_usable(node));
        if let Some(target) = target {
            self.set_focus(Some(target), true);
            // Existing primitive changes checked state and emits Selected. Caller can reject by rebuilding.
            self.activate(target);
        }
        true
    }
}

/// Whether an application's focused tab is a direct child of a typed tab bar.
///
/// Hosts use this to avoid downgrading an unhandled modified chord to a bare
/// tab-navigation key. Two streaming visits avoid allocation, including in no-std hosts.
#[must_use]
pub fn focused_tab_group<A: crate::App>(app: &A) -> bool {
    let mut focused = None;
    app.semantics(&mut |s| {
        if s.focused && s.role == crate::Role::Tab {
            focused = Some((s.id, s.depth));
        }
    });
    let Some((id, depth)) = focused else {
        return false;
    };
    let Some(parent_depth) = depth.checked_sub(1) else {
        return false;
    };
    let mut found = false;
    let mut parent_is_group = false;
    app.semantics(&mut |s| {
        if s.id == id {
            found = true;
        } else if !found && s.depth == parent_depth {
            parent_is_group = s.role == crate::Role::TabList;
        }
    });
    found && parent_is_group
}
