#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Keyed lists anywhere in a container: what is before and after them is left alone, and rows keep their nodes through
//! every kind of change.

use fusuma::{Host, View, column, each, text};
use fusuma_ui::{NodeId, Style, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {}

struct Page {
    tree: Tree<128>,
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
    fn col(&self) -> NodeId {
        self.tree
            .children(self.tree.root_id().unwrap())
            .next()
            .unwrap()
    }
    fn kids(&self) -> Vec<NodeId> {
        self.tree.children(self.col()).collect()
    }
    fn texts(&self) -> Vec<String> {
        self.kids()
            .iter()
            .map(|&k| self.tree.text(k).unwrap().to_owned())
            .collect()
    }
}

const NAMES: [&str; 10] = [
    "row 0", "row 1", "row 2", "row 3", "row 4", "row 5", "row 6", "row 7", "row 8", "row 9",
];

fn labels(ids: &[u32]) -> Vec<String> {
    ids.iter().map(|i| format!("row {i}")).collect()
}

fn id(r: &u32) -> u32 {
    *r
}

fn page(rows: &[u32]) -> impl View<Msg> + '_ {
    column((
        text("header"),
        each(rows, id, |r| text(NAMES[*r as usize])),
        text("footer"),
    ))
}

fn show(p: &mut Page, ids: &[u32]) {
    p.sync(&page(ids));
}

fn expect(p: &Page, ids: &[u32]) {
    let mut want = vec!["header".to_owned()];
    want.extend(labels(ids));
    want.push("footer".to_owned());
    assert_eq!(p.texts(), want);
}

#[test]
fn a_list_between_a_header_and_a_footer_leaves_both_alone() {
    let mut p = Page::new();
    show(&mut p, &[1, 2, 3]);
    expect(&p, &[1, 2, 3]);
    let k = p.kids();
    let (header, footer) = (k[0], k[4]);
    for ids in [
        &[1u32, 2, 3][..],
        &[][..],
        &[7][..],
        &[1, 2, 3, 4, 5][..],
        &[][..],
    ] {
        show(&mut p, ids);
        expect(&p, ids);
        let k = p.kids();
        assert_eq!((k[0], *k.last().unwrap()), (header, footer), "{ids:?}");
    }
}

#[test]
fn rows_that_stay_keep_their_nodes_through_every_kind_of_change() {
    let mut p = Page::new();
    show(&mut p, &[1, 2, 3, 4, 5]);
    let node = |p: &Page, i: usize| p.kids()[i];
    let (n1, n2, n3, n4, n5) = (
        node(&p, 1),
        node(&p, 2),
        node(&p, 3),
        node(&p, 4),
        node(&p, 5),
    );

    show(&mut p, &[1, 3, 4, 5]); // a deletion
    expect(&p, &[1, 3, 4, 5]);
    assert_eq!(p.kids()[1..5], [n1, n3, n4, n5]);

    show(&mut p, &[1, 3, 9, 4, 5]); // an insertion
    expect(&p, &[1, 3, 9, 4, 5]);
    let k = p.kids();
    assert_eq!([k[1], k[2], k[4], k[5]], [n1, n3, n4, n5]);

    show(&mut p, &[5, 4, 3, 1]); // a reversal and a deletion
    expect(&p, &[5, 4, 3, 1]);
    assert_eq!(p.kids()[1..5], [n5, n4, n3, n1]);

    show(&mut p, &[3, 5]); // many gone at once
    expect(&p, &[3, 5]);
    assert_eq!(p.kids()[1..3], [n3, n5]);
    assert!(!p.tree.contains(n2));
}

#[test]
fn a_swap_is_a_move_and_not_a_delete_and_a_make() {
    let mut p = Page::new();
    show(&mut p, &[1, 2]);
    let k = p.kids();
    show(&mut p, &[2, 1]);
    expect(&p, &[2, 1]);
    assert_eq!(p.kids()[1..3], [k[2], k[1]]);
}

#[test]
fn a_list_that_is_the_whole_container_and_one_that_is_last_still_work() {
    let mut p = Page::new();
    p.sync(&column((each(&[1u32, 2], id, |r| {
        text(NAMES[*r as usize])
    }),)));
    assert_eq!(p.texts(), ["row 1", "row 2"]);
    p.sync(&column((each(&[2u32], id, |r| text(NAMES[*r as usize])),)));
    assert_eq!(p.texts(), ["row 2"]);
}

#[test]
fn two_lists_with_a_part_between_them_stay_two() {
    let mut p = Page::new();
    fn p_view<'a>(a: &'a [u32], b: &'a [u32]) -> impl View<Msg> + 'a {
        column((
            each(a, id, |r| text(NAMES[*r as usize])),
            text("mid"),
            each(b, id, |r| text(NAMES[*r as usize])),
        ))
    }
    p.sync(&p_view(&[1, 2], &[3]));
    assert_eq!(p.texts(), ["row 1", "row 2", "mid", "row 3"]);
    p.sync(&p_view(&[2], &[3, 4]));
    assert_eq!(p.texts(), ["row 2", "mid", "row 3", "row 4"]);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "same key")]
fn a_repeated_key_is_caught_in_a_debug_build() {
    let mut p = Page::new();
    let rows = [1u32, 1];
    let v = || column((text("a"), each(&rows, |_| 1, |r| text(NAMES[*r as usize]))));
    p.sync(&v());
    p.sync(&v());
}
