#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Views with variants: a node of the same branch is changed, a node of the other branch is replaced in the same place
//! with the old one torn down; the views around keep what they had, and the ones after it are still rebuilt in that pass.

use fusuma::{Either, Either3, Host, View, button, column, each, named, text, text_field};
use fusuma_ui::{Id, NodeId, Style, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    A,
    B,
}

const FIELD: Id = Id::new(7);
const SLOT: Id = Id::new(8);

struct Page {
    tree: Tree<64>,
    host: Host<Msg, 16>,
}

impl Page {
    fn new() -> Self {
        let mut tree = Tree::new();
        tree.column(None, Style::new()).unwrap();
        Self {
            tree,
            host: Host::new(),
        }
    }

    fn sync<V: View<Msg>>(&mut self, view: &V) {
        let root = self.tree.root_id();
        self.host.sync(&mut self.tree, root, view).unwrap();
    }

    fn kids(&self) -> Vec<NodeId> {
        self.tree.children(self.tree.root_id().unwrap()).collect()
    }
}

/// A page that is one branch or the other, between two fixed neighbours.
fn between(first: bool, tail: &'static str) -> impl View<Msg> {
    column((
        text("before"),
        if first {
            Either::First(button("go").on_press(Msg::A))
        } else {
            Either::Second(text("nothing to go to"))
        },
        text(tail),
    ))
}

#[test]
fn the_same_branch_keeps_its_node_and_another_replaces_it_in_the_same_place() {
    let mut p = Page::new();
    p.sync(&between(true, "after"));
    let col = p.kids()[0];
    let kids: Vec<_> = p.tree.children(col).collect();
    let (before, branch, after) = (kids[0], kids[1], kids[2]);
    assert_eq!(p.tree.text(branch), Some("go"));

    // Again, the same: nothing is replaced.
    p.sync(&between(true, "after"));
    let same: Vec<_> = p.tree.children(col).collect();
    assert_eq!(same, kids, "the same branch is the same nodes");

    // The other branch, and the text after it changes in the same pass: the cursor went on to the node after.
    p.sync(&between(false, "changed"));
    let now: Vec<_> = p.tree.children(col).collect();
    assert_eq!(now.len(), 3, "one node in its place, not an extra one");
    assert_eq!(now[0], before, "what was before it is untouched");
    assert_eq!(now[2], after, "what was after it is untouched");
    assert_ne!(now[1], branch, "the branch is a new node");
    assert!(!p.tree.contains(branch), "and the old one is torn down");
    assert_eq!(p.tree.text(now[1]), Some("nothing to go to"));
    assert_eq!(
        p.tree.text(now[2]),
        Some("changed"),
        "the sibling after it was still rebuilt in the pass that replaced it"
    );

    // And back.
    p.sync(&between(true, "changed"));
    let back: Vec<_> = p.tree.children(col).collect();
    assert_eq!(back.len(), 3);
    assert_eq!(p.tree.text(back[1]), Some("go"));
    assert_eq!((back[0], back[2]), (before, after));
}

#[test]
fn the_old_branch_lets_go_of_the_focus_and_its_messages() {
    let mut p = Page::new();
    let page = |first: bool| {
        column((
            if first {
                Either::First(named(FIELD, text_field("hello")))
            } else {
                Either::Second(button("ok").on_press(Msg::B))
            },
            text("after"),
        ))
    };
    p.sync(&page(true));
    assert!(p.tree.focus_id(FIELD), "the field takes the focus");
    let field = p.tree.find(FIELD).unwrap();
    assert!(p.tree.is_focused(field));

    p.sync(&page(false));
    assert!(p.tree.find(FIELD).is_none(), "its name goes with it");
    assert_eq!(
        p.tree.focused(),
        None,
        "the focus is let go, not left on a gone node"
    );
    assert_eq!(
        p.host.msgs().len(),
        1,
        "only the button of the branch on show answers"
    );
}

#[test]
fn a_name_is_kept_by_the_node_that_replaces_it() {
    let mut p = Page::new();
    let page = |first: bool| {
        column((named(
            SLOT,
            if first {
                Either::First(text("one"))
            } else {
                Either::Second(button("two"))
            },
        ),))
    };
    p.sync(&page(true));
    let one = p.tree.find(SLOT).unwrap();
    p.sync(&page(false));
    let two = p
        .tree
        .find(SLOT)
        .expect("the replacement is called the same");
    assert_ne!(one, two);
    assert_eq!(p.tree.text(two), Some("two"));
}

#[test]
fn a_view_with_variants_inside_one_keeps_both_choices_apart() {
    let mut p = Page::new();
    // Three branches, the middle one itself a choice: the two tags live on one node and do not overwrite each other.
    let page = |outer: u8, inner: bool| {
        column((match outer {
            0 => Either3::First(text("zero")),
            1 => Either3::Second(if inner {
                Either::First(text("one a"))
            } else {
                Either::Second(button("one b"))
            }),
            _ => Either3::Third(text("two")),
        },))
    };
    p.sync(&page(1, true));
    let col = p.kids()[0];
    let node = p.tree.children(col).next().unwrap();
    assert_eq!(p.tree.text(node), Some("one a"));

    // The same choices again, many times: the node stays (a tag that was lost would replace it every time).
    for _ in 0..5 {
        p.sync(&page(1, true));
        assert_eq!(p.tree.children(col).next(), Some(node), "stable");
    }
    // The inner choice changes: the node is replaced, the outer choice is still the second.
    p.sync(&page(1, false));
    let inner = p.tree.children(col).next().unwrap();
    assert_ne!(inner, node);
    assert_eq!(p.tree.text(inner), Some("one b"));
    for _ in 0..5 {
        p.sync(&page(1, false));
        assert_eq!(
            p.tree.children(col).next(),
            Some(inner),
            "stable after the inner switch"
        );
    }
    // The outer choice changes and comes back with the inner one as it was.
    p.sync(&page(2, false));
    assert_eq!(
        p.tree.text(p.tree.children(col).next().unwrap()),
        Some("two")
    );
    p.sync(&page(1, true));
    assert_eq!(
        p.tree.text(p.tree.children(col).next().unwrap()),
        Some("one a")
    );
    assert_eq!(p.tree.children(col).count(), 1);
}

#[test]
fn a_row_of_a_keyed_list_that_changes_what_it_is_keeps_its_key() {
    let mut p = Page::new();
    let rows = [1u32, 2, 3];
    let page = |done: &[u32]| {
        let done = done.to_vec();
        column((each(
            &rows,
            |r| *r,
            move |r| {
                if done.contains(r) {
                    Either::First(text("done"))
                } else {
                    Either::Second(button("todo"))
                }
            },
        ),))
        .gap(2)
    };
    // `each` borrows `rows`, so the page is built inline for each state.
    p.sync(&page(&[]));
    let col = p.kids()[0];
    let keys = |p: &Page| -> Vec<u32> { p.tree.children(col).map(|n| p.tree.key_of(n)).collect() };
    assert_eq!(keys(&p), [1, 2, 3]);
    p.sync(&page(&[2]));
    assert_eq!(
        keys(&p),
        [1, 2, 3],
        "the changed row has its key, so it is found again"
    );
    assert_eq!(p.texts_under(col), ["todo", "done", "todo"]);
    // It is found again: the next pass changes it in place and does not replace it.
    let rows_now: Vec<_> = p.tree.children(col).collect();
    p.sync(&page(&[2]));
    assert_eq!(p.tree.children(col).collect::<Vec<_>>(), rows_now);
}

#[test]
fn a_view_with_variants_at_the_root_of_a_host_does_not_pile_up() {
    let mut p = Page::new();
    for first in [true, false, false, true, true, false] {
        let view = if first {
            Either::First(text("one"))
        } else {
            Either::Second(button("two"))
        };
        p.sync(&view);
        assert_eq!(
            p.kids().len(),
            1,
            "one node at the root of the host, whichever it is"
        );
        assert_eq!(
            p.tree.text(p.kids()[0]),
            Some(if first { "one" } else { "two" })
        );
    }
}

impl Page {
    fn texts_under(&self, parent: NodeId) -> Vec<String> {
        self.tree
            .children(parent)
            .map(|k| self.tree.text(k).unwrap_or("-").to_owned())
            .collect()
    }
}
