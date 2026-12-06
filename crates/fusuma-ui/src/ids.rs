//! Names the app gives to nodes: stable numbers that survive a page being built again, so a message can say "focus the
//! search field" or "scroll the list to the top" without holding a [`NodeId`], and a test can find a widget by what the
//! app called it. A node's own id (the handle [`Tree`] gives it) changes whenever it is rebuilt; an [`Id`] does not.

use crate::tree::{NodeId, Tree};

/// A name for a node, chosen by the app: usually the variant of an enum cast to a number
/// (`Id::new(Field::Search as u16)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u16);

impl Id {
    /// The id `n`.
    #[must_use]
    pub const fn new(n: u16) -> Self {
        Self(n)
    }
}

/// The names that are in use and the nodes they point at.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Names<const N: usize> {
    /// The name of each node, at the node's place in the tree and with the node it was given to (the place is used
    /// again when a node goes). So every node can have a name, and a node's name is found without a search.
    list: [Option<(Id, NodeId)>; N],
}

impl<const N: usize> Names<N> {
    pub(crate) const fn new() -> Self {
        Self { list: [None; N] }
    }
}

impl<const N: usize> Tree<N> {
    /// Gives node `node` the name `id`. A name belongs to one node: giving it to another takes it from the first, and a
    /// node has one name: naming it again changes it. There is room for a name for every node of the tree's first size (`N`):
    /// a node of a tree that has grown past it cannot be named. Returns false when the node is gone or cannot be named.
    pub fn set_id(&mut self, node: NodeId, id: Id) -> bool {
        let Some(at) = self.slot(node) else {
            return false;
        };
        // A tree that has grown past its first size has nodes the list has no place for: they cannot be named.
        if at >= self.names.list.len() {
            return false;
        }
        // What a view does on every pass: the name it has. Nothing to look for.
        if self.names.list[at] == Some((id, node)) {
            return true;
        }
        // The name is taken from the node that had it.
        for e in &mut self.names.list {
            if e.is_some_and(|(i, _)| i == id) {
                *e = None;
            }
        }
        self.names.list[at] = Some((id, node));
        true
    }

    /// The node called `id`, if there is one still in the tree.
    #[must_use]
    pub fn find(&self, id: Id) -> Option<NodeId> {
        self.names
            .list
            .iter()
            .flatten()
            .find(|(i, n)| *i == id && self.slot(*n).is_some())
            .map(|&(_, n)| n)
    }

    /// The name of node `node`, if it has one.
    #[must_use]
    pub fn id_of_node(&self, node: NodeId) -> Option<Id> {
        // A name is kept at its node's place, with the node: one of a node that was there before is not this one's.
        self.names
            .list
            .get(self.slot(node)?)?
            .filter(|(_, n)| *n == node)
            .map(|(i, _)| i)
    }

    /// Gives the focus to the node called `id`; false when there is none or it cannot take it.
    pub fn focus_id(&mut self, id: Id) -> bool {
        self.find(id).is_some_and(|n| self.focus(n))
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::Rect;
    use fusuma_render_vello_cpu::VelloCpu;

    use super::*;
    use crate::theme::{ButtonVariant, Theme};
    use crate::tree::Style;

    const THEME: Theme = crate::theme::BITMAP_TEST;

    fn page() -> (Tree<64>, NodeId, [NodeId; 3]) {
        let mut t = Tree::<64>::new();
        let root = t.column(None, Style::new().gap(4)).unwrap();
        let ids = [
            t.text_input(Some(root), "a").unwrap(),
            t.button(Some(root), "Go", ButtonVariant::Primary).unwrap(),
            t.checkbox(Some(root), "Opt", false).unwrap(),
        ];
        let s: VelloCpu = fusuma_render_vello_cpu::new(8, 8).unwrap();
        t.update(&s, &THEME, Rect::new(0, 0, 200, 200));
        (t, root, ids)
    }

    #[test]
    fn a_name_finds_its_node_and_a_node_finds_its_name() {
        let (mut t, _, [field, go, _]) = page();
        assert!(t.set_id(field, Id::new(1)) && t.set_id(go, Id::new(2)));
        assert_eq!(t.find(Id::new(1)), Some(field));
        assert_eq!(t.find(Id::new(2)), Some(go));
        assert_eq!(t.find(Id::new(3)), None);
        assert_eq!(t.id_of_node(go), Some(Id::new(2)));
        assert!(t.focus_id(Id::new(1)));
        assert_eq!(t.focused(), Some(field));
        assert!(!t.focus_id(Id::new(3)), "no such name");
    }

    #[test]
    fn a_name_belongs_to_one_node_and_a_node_has_one_name() {
        let (mut t, _, [field, go, check]) = page();
        t.set_id(field, Id::new(7));
        // Giving the name to another node moves it.
        t.set_id(go, Id::new(7));
        assert_eq!(t.find(Id::new(7)), Some(go));
        assert_eq!(t.id_of_node(field), None);
        // Naming a node again changes its name; the old one is free.
        t.set_id(go, Id::new(8));
        assert_eq!((t.find(Id::new(8)), t.find(Id::new(7))), (Some(go), None));
        t.set_id(check, Id::new(7));
        assert_eq!(t.find(Id::new(7)), Some(check));
    }

    #[test]
    fn a_rebuilt_node_takes_the_name_again_and_a_removed_one_loses_it() {
        let (mut t, root, [field, go, _]) = page();
        t.set_id(field, Id::new(1));
        t.set_id(go, Id::new(2));
        t.remove(go);
        assert_eq!(t.find(Id::new(2)), None, "gone with the node");
        assert_eq!(t.id_of_node(go), None);
        let again = t.button(Some(root), "Go", ButtonVariant::Primary).unwrap();
        assert_ne!(again, go, "a rebuilt node is a new handle");
        assert!(t.set_id(again, Id::new(2)));
        assert_eq!(
            t.find(Id::new(2)),
            Some(again),
            "the name is stable, the handle is not"
        );
        assert!(
            !t.set_id(go, Id::new(9)),
            "a handle that is gone cannot be named"
        );
    }

    #[test]
    fn every_node_of_a_tree_can_have_a_name_and_a_node_that_goes_leaves_its_place() {
        // Found by the showcase as an Elm program: the table held 64 names whatever the tree, and its sidebar, palettes and
        // page together have more, so the last ones silently had none.
        let mut t = Tree::<100>::new();
        let root = t.column(None, Style::new()).unwrap();
        assert!(t.set_id(root, Id::new(999)));
        let nodes: Vec<NodeId> = (0..99)
            .map(|_| t.button(Some(root), "x", ButtonVariant::Primary).unwrap())
            .collect();
        for (k, n) in nodes.iter().enumerate() {
            assert!(t.set_id(*n, Id::new(k as u16)), "node {k} of a full tree");
        }
        for (k, n) in nodes.iter().enumerate() {
            assert_eq!(t.find(Id::new(k as u16)), Some(*n));
        }
        // One goes and another comes in its place: its name's place is free for it.
        t.remove(nodes[3]);
        let extra = t.button(Some(root), "y", ButtonVariant::Primary).unwrap();
        assert!(t.set_id(extra, Id::new(500)));
        assert_eq!(t.find(Id::new(500)), Some(extra));
        assert_eq!(t.find(Id::new(3)), None);
        assert_eq!(t.id_of_node(extra), Some(Id::new(500)));
        // A name belongs to one node, whichever of the two comes first in the tree.
        for (from, to) in [(nodes[10], nodes[20]), (nodes[20], nodes[10])] {
            assert!(t.set_id(from, Id::new(700)) && t.set_id(to, Id::new(700)));
            assert_eq!(t.find(Id::new(700)), Some(to));
            assert_eq!(t.id_of_node(from), None, "it was taken from the first");
        }
        // It has the place of the one that went, and not its name.
        t.remove(extra);
        let unnamed = t.button(Some(root), "z", ButtonVariant::Primary).unwrap();
        assert_eq!(t.id_of_node(unnamed), None);
        assert_eq!(t.find(Id::new(500)), None);
        assert_eq!(
            t.find(Id::new(4)),
            Some(nodes[4]),
            "the others are untouched"
        );
    }
}
