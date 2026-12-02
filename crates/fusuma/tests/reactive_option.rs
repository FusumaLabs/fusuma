#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Optional parts: an `Option` that comes is built in its place, one that goes is removed, and every part that stays
//! (optional or not, before or after) keeps its node.

use fusuma::{Either, Host, View, button, column, named, text, text_field};
use fusuma_ui::{Id, NodeId, Style, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    A,
}

const FIELD: Id = Id::new(7);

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

    /// The children of the page's column: what each says and which node it is.
    fn kids(&self) -> Vec<(String, NodeId)> {
        let col = self
            .tree
            .children(self.tree.root_id().unwrap())
            .next()
            .unwrap();
        self.tree
            .children(col)
            .map(|n| (self.tree.text(n).unwrap_or("").to_string(), n))
            .collect()
    }
}

/// Fixed parts with optional ones between them: two side by side, one alone, one at the end. All the same kind of node,
/// so only the part's own mark can tell one from another.
fn page(on: u8) -> impl View<Msg> {
    let has = |bit: u8| on & (1 << bit) != 0;
    column((
        text("start"),
        has(0).then(|| text("a")),
        has(1).then(|| text("b")),
        text("middle"),
        has(2).then(|| text("c")),
        text("end"),
        has(3).then(|| text("d")),
    ))
}

fn wanted(on: u8) -> Vec<&'static str> {
    let mut out = vec!["start"];
    for (bit, name) in [
        (0, "a"),
        (1, "b"),
        (9, "middle"),
        (2, "c"),
        (9, "end"),
        (3, "d"),
    ] {
        if bit == 9 || on & (1 << bit) != 0 {
            out.push(name);
        }
    }
    out
}

#[test]
fn a_part_that_comes_or_goes_leaves_every_other_part_its_node() {
    for from in 0..16u8 {
        for to in 0..16u8 {
            let mut p = Page::new();
            p.sync(&page(from));
            let before = p.kids();
            p.sync(&page(to));
            let after = p.kids();
            let names: Vec<&str> = after.iter().map(|(t, _)| t.as_str()).collect();
            assert_eq!(names, wanted(to), "{from:04b} -> {to:04b}");
            for (name, node) in &before {
                match after.iter().find(|(t, _)| t == name) {
                    Some((_, now)) => {
                        assert_eq!(now, node, "{from:04b} -> {to:04b}: `{name}` keeps its node");
                    }
                    None => assert!(
                        !p.tree.contains(*node),
                        "{from:04b} -> {to:04b}: `{name}` is torn down"
                    ),
                }
            }
            // And a third pass of the same page changes nothing.
            p.sync(&page(to));
            assert_eq!(p.kids(), after, "{from:04b} -> {to:04b}, again");
        }
    }
}

#[test]
fn a_part_that_goes_lets_go_of_the_focus_and_its_messages() {
    let page = |on: bool| {
        column((
            on.then(|| named(FIELD, text_field("hello"))),
            button("ok").on_press(Msg::A),
        ))
    };
    let mut p = Page::new();
    p.sync(&page(true));
    assert!(p.tree.focus_id(FIELD));
    let ok = p.kids()[1].1;
    p.sync(&page(false));
    assert!(p.tree.find(FIELD).is_none(), "its name goes with it");
    assert_eq!(
        p.tree.focused(),
        None,
        "the focus is not left on a gone node"
    );
    assert_eq!(p.kids(), vec![("ok".to_string(), ok)]);
    assert_eq!(p.host.msgs().len(), 1, "the button still answers");
    p.sync(&page(true));
    assert_eq!(p.kids().len(), 2);
    assert_eq!(
        p.kids()[1].1,
        ok,
        "built before the button, which keeps its node"
    );
    assert!(p.tree.find(FIELD).is_some());
}

#[test]
fn a_part_whose_view_replaced_its_node_is_still_known_as_that_part() {
    // The view inside changes branch, so its node is a new one; it must still carry the part's mark, or the pass after
    // would take it for the part that follows and build a second one.
    let page = |on: bool, first: bool, also: bool| {
        column((
            on.then(|| {
                if first {
                    Either::First(text("one"))
                } else {
                    Either::Second(button("two"))
                }
            }),
            also.then(|| text("also")),
            text("end"),
        ))
    };
    let mut p = Page::new();
    p.sync(&page(true, true, true));
    let (also, end) = (p.kids()[1].1, p.kids()[2].1);
    p.sync(&page(true, false, true));
    let names = |p: &Page| p.kids().into_iter().map(|(t, _)| t).collect::<Vec<_>>();
    assert_eq!(names(&p), ["two", "also", "end"]);
    p.sync(&page(true, false, true));
    assert_eq!(names(&p), ["two", "also", "end"], "not built a second time");
    p.sync(&page(false, false, true));
    assert_eq!(names(&p), ["also", "end"]);
    assert_eq!((p.kids()[0].1, p.kids()[1].1), (also, end));
    // A branch chosen while the part is away is the one built when it comes back.
    p.sync(&page(true, true, false));
    assert_eq!(names(&p), ["one", "end"]);
    assert_eq!(p.kids()[1].1, end);
}

#[test]
fn optional_parts_in_a_slice_and_under_another_container_count_from_one_again() {
    // The inner column has optional parts of its own: their numbers must not run on from, or into, the outer ones.
    fn page<'a>(a: bool, inner: &'a [Option<fusuma::Text<'a>>], b: bool) -> impl View<Msg> + 'a {
        column((a.then(|| text("a")), column(inner), b.then(|| text("b"))))
    }
    let shape = |p: &Page| {
        let kids = p.kids();
        let mut out = Vec::new();
        for (name, node) in kids {
            if name.is_empty() {
                let inner: Vec<String> = p
                    .tree
                    .children(node)
                    .map(|n| p.tree.text(n).unwrap().to_string())
                    .collect();
                out.push(format!("[{}]", inner.join(",")));
            } else {
                out.push(name);
            }
        }
        out.join(" ")
    };
    let mut p = Page::new();
    let mut seed = 12345u32;
    let mut last: Option<(NodeId, NodeId)> = None;
    for _ in 0..200 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let bits = seed >> 20;
        let (a, x, y, b) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
        let inner = [x.then(|| text("x")), y.then(|| text("y"))];
        p.sync(&page(a, &inner, b));
        let mut want = Vec::new();
        if a {
            want.push("a".to_string());
        }
        want.push(format!(
            "[{}]",
            [x.then_some("x"), y.then_some("y")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(",")
        ));
        if b {
            want.push("b".to_string());
        }
        assert_eq!(shape(&p), want.join(" "));
        // The inner column, and its `y` while it stays, are the same nodes all along.
        let inner = p.kids().into_iter().find(|(t, _)| t.is_empty()).unwrap().1;
        let y_node = p
            .tree
            .children(inner)
            .find(|n| p.tree.text(*n) == Some("y"));
        if let (Some((was_inner, was_y)), Some(now_y)) = (last, y_node) {
            assert_eq!(was_inner, inner);
            assert_eq!(was_y, now_y, "`y` stayed, so it keeps its node");
        }
        last = y_node.map(|n| (inner, n));
    }
}

#[test]
fn a_part_after_a_list_keeps_its_number_however_many_rows_the_list_has() {
    // Each row has an optional part of its own. If their numbers ran on into the page's, the part after the list would
    // have one number after a list with rows and another after an empty one, and be built a second time.
    fn page(rows: &[u32]) -> impl View<Msg> + '_ {
        column((
            fusuma::each(rows, |r| *r, |_| column((Some(text("row")),))),
            Some(text("tail")),
            text("end"),
        ))
    }
    let mut p = Page::new();
    p.sync(&page(&[1, 2]));
    let tail = p.kids()[2].1;
    assert_eq!(p.kids()[2].0, "tail");
    p.sync(&page(&[1, 2, 3]));
    let kids = p.kids();
    assert_eq!(kids.len(), 5, "three rows, the tail, the end");
    assert_eq!(kids[3], ("tail".to_string(), tail));
    p.sync(&page(&[3]));
    assert_eq!(p.kids().len(), 3);
    assert_eq!(p.kids()[1].1, tail);
    // No rows at all: nothing under the list counted, and the tail is still the page's first optional part.
    p.sync(&page(&[]));
    assert_eq!(p.kids().len(), 2);
    assert_eq!(p.kids()[0], ("tail".to_string(), tail));
}
