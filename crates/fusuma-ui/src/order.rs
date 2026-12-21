//! Keys and order: what a keyed list needs from the tree. A row is called by a key the app chooses; when the list
//! changes, rows that are still in it keep their node (and so their text, focus and scroll), new ones are made, gone
//! ones removed, and rows that moved are moved, not rebuilt.

use crate::theme::TextRole;
use crate::tree::{Flags, Kind, NodeId, Tree};

/// The top bit of the branch tag: the node is a row of a keyed list, which a list finds as the run of such siblings it
/// starts at. The views with variants use the three bits below it for each of up to five levels, so the two do not meet.
const KEYED: u16 = 0x8000;

impl<const N: usize> Tree<N> {
    /// Gives node `id` the key `key`, which makes it a row of a keyed list.
    pub fn set_key(&mut self, id: NodeId, key: u32) {
        if let Some(i) = self.slot(id) {
            self.nodes[i].key = key;
            self.nodes[i].branch |= KEYED;
        }
    }

    /// Whether node `id` is a row of a keyed list (it was given a key).
    #[must_use]
    pub fn is_keyed(&self, id: NodeId) -> bool {
        self.slot(id)
            .is_some_and(|i| self.nodes[i].branch & KEYED != 0)
    }

    /// The key of node `id` (0 when it has none).
    #[must_use]
    pub fn key_of(&self, id: NodeId) -> u32 {
        self.slot(id).map_or(0, |i| self.nodes[i].key)
    }

    /// Gives node `id` the style class `class`: a number the theme's hooks map to a look (`Theme::button_in` and friends), so
    /// a design system restyles a widget by name. Class 0 is the default look.
    pub fn set_class(&mut self, id: NodeId, class: u8) {
        if let Some(i) = self.slot(id)
            && self.nodes[i].class != class
        {
            self.nodes[i].class = class;
            self.request(i, Flags::PAINT);
        }
    }

    /// The style class of node `id`.
    #[must_use]
    pub fn class_of(&self, id: NodeId) -> u8 {
        self.slot(id).map_or(0, |i| self.nodes[i].class)
    }

    /// Whether `id` is an ordinary column (not a row or a labelled stack).
    #[must_use]
    pub fn is_column(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|i| {
            matches!(
                self.nodes[i].kind,
                Kind::Stack(crate::tree::Axis::Column, crate::tree::StackRole::Ordinary)
            )
        })
    }

    /// Whether `id` is a label (`text`, a title, a caption).
    #[must_use]
    pub fn is_label(&self, id: NodeId) -> bool {
        self.slot(id)
            .is_some_and(|i| matches!(self.nodes[i].kind, Kind::Label { .. }))
    }

    /// Whether `id` is a button.
    #[must_use]
    pub fn is_button(&self, id: NodeId) -> bool {
        self.slot(id)
            .is_some_and(|i| matches!(self.nodes[i].kind, Kind::Button { .. }))
    }

    /// Whether `id` is a checkbox.
    #[must_use]
    pub fn is_checkbox(&self, id: NodeId) -> bool {
        self.slot(id)
            .is_some_and(|i| matches!(self.nodes[i].kind, Kind::Checkbox { .. }))
    }

    /// Whether `id` is a progress bar.
    #[must_use]
    pub fn is_progress(&self, id: NodeId) -> bool {
        self.slot(id)
            .is_some_and(|i| matches!(self.nodes[i].kind, Kind::Progress { .. }))
    }

    /// Changes what a label is for (a title that became a caption); the node is laid out and drawn again when it differs.
    pub fn set_text_role(&mut self, id: NodeId, role: TextRole) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Label { role: r, .. } | Kind::Paragraph { role: r, .. } =
            &mut self.nodes[i].kind
            && *r != role
        {
            *r = role;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// Writes which kind (1 to 15) of a screen described as data this node was made from, so the next pass can tell a node to
    /// change from a node to replace. It lives in the high bits of the node's flag byte, apart from `memo`, so a `lazy` around
    /// the node does not overwrite it.
    pub fn set_shape(&mut self, id: NodeId, shape: u8) {
        debug_assert!(shape < 16, "a shape is four bits");
        if let Some(i) = self.slot(id) {
            self.nodes[i].bits = (self.nodes[i].bits & 0x0F) | (shape << 4);
        }
    }

    /// What [`set_shape`](Self::set_shape) wrote; 0 for a node it was not written on.
    #[must_use]
    pub fn shape_of(&self, id: NodeId) -> u8 {
        self.slot(id).map_or(0, |i| self.nodes[i].bits >> 4)
    }

    /// Remembers what node `id` (the root of a memoised view) was last made from: 32 bits, a version or a hash of the data it shows.
    pub fn set_memo(&mut self, id: NodeId, value: u32) {
        if let Some(i) = self.slot(id) {
            self.nodes[i].memo = value;
        }
    }

    /// Remembers which branches of the views with variants node `id` was built from (three bits for each of up to five views
    /// one inside the other), so the next pass can tell a node of the same branch (to be changed) from one of another (to
    /// be replaced). 0 is no branch.
    pub fn set_branch(&mut self, id: NodeId, branch: u16) {
        if let Some(i) = self.slot(id) {
            self.nodes[i].branch = branch;
        }
    }

    /// Remembers that node `id` is the optional part number `part` of its parent's children (1 for the first), so the next
    /// pass can tell it from the node of the part that follows when this one is gone. 0 is a part that is always there.
    pub fn set_part(&mut self, id: NodeId, part: u8) {
        if let Some(i) = self.slot(id) {
            self.nodes[i].part = part;
        }
    }

    /// Which optional part node `id` is (0 when it is not one).
    #[must_use]
    pub fn part_of(&self, id: NodeId) -> u8 {
        self.slot(id).map_or(0, |i| self.nodes[i].part)
    }

    /// The branch node `id` was built from (0 when it has none).
    #[must_use]
    pub fn branch_of(&self, id: NodeId) -> u16 {
        self.slot(id).map_or(0, |i| self.nodes[i].branch)
    }

    /// What node `id` was last made from (0 when never set).
    #[must_use]
    pub fn memo_of(&self, id: NodeId) -> u32 {
        self.slot(id).map_or(0, |i| self.nodes[i].memo)
    }

    /// Whether `node` is `ancestor` or somewhere under it.
    #[must_use]
    pub fn is_within(&self, ancestor: NodeId, node: NodeId) -> bool {
        match (self.slot(ancestor), self.slot(node)) {
            (Some(a), Some(n)) => a == n || self.is_inside(n, a),
            _ => false,
        }
    }

    /// Moves node `id` (with what it holds) into `parent`, just before its child `before` (to the end when `before` is `None`):
    /// a card into another list, a thumbnail into a detail page. Returns false, and changes nothing, when `id` is the root, `parent`
    /// is not a container, `parent` is `id` or inside it, or `before` is not a child of `parent`.
    ///
    /// To have it **travel** from where it was to where it lands, use [`move_shared`](Self::move_shared).
    pub fn reparent(&mut self, id: NodeId, parent: NodeId, before: Option<NodeId>) -> bool {
        let (Some(i), Some(to)) = (self.slot(id), self.slot(parent)) else {
            return false;
        };
        let Some(from) = self.nodes[i].parent.map(usize::from) else {
            return false;
        };
        if to == i
            || self.is_inside(to, i)
            || !matches!(
                self.nodes[to].kind,
                Kind::Stack(_, _)
                    | Kind::LabelledStack { .. }
                    | Kind::Flow { .. }
                    | Kind::Scroll { .. }
                    | Kind::Dialog { .. }
                    | Kind::Surface { .. }
            )
        {
            return false;
        }
        let before = match before {
            Some(b) => match self.slot(b) {
                Some(bi) if bi != i && self.nodes[bi].parent.map(usize::from) == Some(to) => {
                    Some(bi)
                }
                _ => return false,
            },
            None => None,
        };
        // Out of the old parent.
        let (prev, next) = (self.nodes[i].prev, self.nodes[i].next);
        match prev {
            Some(p) => self.nodes[usize::from(p)].next = next,
            None => self.nodes[from].first = next,
        }
        match next {
            Some(n) => self.nodes[usize::from(n)].prev = prev,
            None => self.nodes[from].last = prev,
        }
        // Into the new one.
        let (new_prev, new_next) = match before {
            Some(b) => (self.nodes[b].prev, Some(b as u16)),
            None => (self.nodes[to].last, None),
        };
        self.nodes[i].parent = Some(to as u16);
        self.nodes[i].prev = new_prev;
        self.nodes[i].next = new_next;
        match new_prev {
            Some(p) => self.nodes[usize::from(p)].next = Some(i as u16),
            None => self.nodes[to].first = Some(i as u16),
        }
        match new_next {
            Some(n) => self.nodes[usize::from(n)].prev = Some(i as u16),
            None => self.nodes[to].last = Some(i as u16),
        }
        // What is disabled is passed down again, and both pages are laid out and drawn again.
        self.disabled_dirty = true;
        for p in [from, to] {
            let rect = self.nodes[p].rect;
            self.add_damage(rect);
            self.request(p, Flags::LAYOUT | Flags::PAINT);
        }
        let rect = self.nodes[i].rect;
        self.add_damage(rect);
        true
    }

    /// Moves `id` to just before its sibling `before` (to the end when `before` is `None`), in the same parent. Does
    /// nothing if they do not share a parent, or `id` is already there.
    pub fn move_before(&mut self, id: NodeId, before: Option<NodeId>) {
        let Some(i) = self.slot(id) else { return };
        let Some(parent) = self.nodes[i].parent.map(usize::from) else {
            return;
        };
        let before = match before {
            Some(b) => {
                let Some(bi) = self.slot(b) else { return };
                if self.nodes[bi].parent.map(usize::from) != Some(parent) || bi == i {
                    return;
                }
                Some(bi)
            }
            None => None,
        };
        // Already in place?
        let after = self.nodes[i].next.map(usize::from);
        if after == before {
            return;
        }
        // Unlink.
        let (prev, next) = (self.nodes[i].prev, self.nodes[i].next);
        match prev {
            Some(p) => self.nodes[usize::from(p)].next = next,
            None => self.nodes[parent].first = next,
        }
        match next {
            Some(n) => self.nodes[usize::from(n)].prev = prev,
            None => self.nodes[parent].last = prev,
        }
        // Link before `before`, or at the end.
        let (new_prev, new_next) = match before {
            Some(b) => (self.nodes[b].prev, Some(b as u16)),
            None => (self.nodes[parent].last, None),
        };
        self.nodes[i].prev = new_prev;
        self.nodes[i].next = new_next;
        match new_prev {
            Some(p) => self.nodes[usize::from(p)].next = Some(i as u16),
            None => self.nodes[parent].first = Some(i as u16),
        }
        match new_next {
            Some(n) => self.nodes[usize::from(n)].prev = Some(i as u16),
            None => self.nodes[parent].last = Some(i as u16),
        }
        let rect = self.nodes[parent].rect;
        self.add_damage(rect);
        self.request(parent, Flags::LAYOUT | Flags::PAINT);
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::Rect;
    use sumie::Rgba;

    use super::*;
    use crate::theme::{ButtonVariant, Theme};
    use crate::tree::Style;

    fn order(t: &Tree<16>, parent: NodeId) -> Vec<String> {
        t.children(parent)
            .map(|c| t.text(c).unwrap().to_owned())
            .collect()
    }

    fn page() -> (Tree<16>, NodeId, [NodeId; 4]) {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new().gap(2)).unwrap();
        let ids =
            ["a", "b", "c", "d"].map(|s| t.button(Some(root), s, ButtonVariant::Primary).unwrap());
        let r: Rgba = sumie::new(8, 8).unwrap();
        t.update(&r, &Theme::DARK, Rect::new(0, 0, 100, 200));
        (t, root, ids)
    }

    #[test]
    fn keys_belong_to_nodes_and_stale_handles_have_none() {
        let (mut t, _, [a, b, ..]) = page();
        t.set_key(a, 7);
        assert_eq!((t.key_of(a), t.key_of(b)), (7, 0));
        t.remove(a);
        assert_eq!(t.key_of(a), 0);
        t.set_key(a, 9);
        assert_eq!(t.key_of(a), 0);
    }

    #[test]
    fn a_node_moves_before_a_sibling_or_to_the_end_and_the_places_follow() {
        let (mut t, root, [a, b, c, d]) = page();
        t.move_before(d, Some(a));
        assert_eq!(order(&t, root), ["d", "a", "b", "c"]);
        t.move_before(d, None);
        assert_eq!(order(&t, root), ["a", "b", "c", "d"]);
        t.move_before(a, Some(c));
        assert_eq!(order(&t, root), ["b", "a", "c", "d"]);
        t.move_before(c, Some(b));
        assert_eq!(order(&t, root), ["c", "b", "a", "d"]);
        // Backwards too: the links agree both ways.
        let rev: Vec<_> = {
            let mut v = Vec::new();
            let mut cur = t.children(root).last();
            while let Some(n) = cur {
                v.push(t.text(n).unwrap().to_owned());
                cur = t.nodes_prev(n);
            }
            v
        };
        assert_eq!(rev, ["d", "a", "b", "c"]);
        let r: Rgba = sumie::new(8, 8).unwrap();
        t.update(&r, &Theme::DARK, Rect::new(0, 0, 100, 200));
        let ys: Vec<i32> = t.children(root).map(|n| t.rect(n).unwrap().y).collect();
        assert!(
            ys.windows(2).all(|w| w[0] < w[1]),
            "laid out in the new order: {ys:?}"
        );
        let _ = (a, b, c, d);
    }

    #[test]
    fn odd_moves_do_nothing() {
        let (mut t, root, [a, b, ..]) = page();
        t.move_before(a, Some(a));
        t.move_before(a, Some(b));
        assert_eq!(order(&t, root), ["a", "b", "c", "d"], "already there");
        // The root has no siblings to move among.
        t.move_before(root, Some(a));
        t.remove(b);
        t.move_before(a, Some(b));
        assert_eq!(order(&t, root), ["a", "c", "d"], "a stale handle");
    }
}
