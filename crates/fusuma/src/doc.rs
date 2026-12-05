//! What the examples in the documentation of the views build them on: a tree of 128 nodes, the view put in it and laid out
//! in 60 by 20 character cells. Not part of the API; it is here so an example can show what a view builds, and be run.

use alloc::vec::Vec;

use fusuma_render::Rect;
use fusuma_ui::{CellMeasure, NodeId, Style, Theme, Tree};

use crate::{Host, View};

/// A view built in a tree.
#[derive(Debug)]
pub struct Built {
    tree: Tree<128>,
    root: NodeId,
}

/// Puts `view` in a tree and lays it out.
///
/// # Panics
/// When the view does not build (no room in 128 nodes, a bad image).
#[must_use]
pub fn built<M: Clone, V: View<M>>(view: &V) -> Built {
    let mut tree = Tree::<128>::new();
    let mut host = Host::<M, 32>::new();
    let root = tree
        .column(None, Style::new())
        .expect("a tree with room for a root");
    host.sync(&mut tree, Some(root), view)
        .expect("the view builds");
    tree.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, 60, 20));
    Built { tree, root }
}

impl Built {
    /// The tree, for what an example looks at.
    #[must_use]
    pub fn tree(&self) -> &Tree<128> {
        &self.tree
    }

    /// How many nodes the view made (not counting the root it sits under).
    #[must_use]
    pub fn nodes(&self) -> usize {
        self.tree.len() - 1
    }

    /// The text of every node that has some, in tree order.
    #[must_use]
    pub fn texts(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.walk(self.root, &mut out);
        out
    }

    fn walk<'a>(&'a self, id: NodeId, out: &mut Vec<&'a str>) {
        if let Some(text) = self.tree.text(id).filter(|t| !t.is_empty()) {
            out.push(text);
        }
        for child in self.tree.children(id) {
            self.walk(child, out);
        }
    }
}
