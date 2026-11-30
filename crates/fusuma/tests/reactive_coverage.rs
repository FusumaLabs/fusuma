#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Every kind of `Ui` built, changed and swapped for every other; a leaf view given a node of another kind.

use fusuma::{Children, Cx, Host, Msgs, Ui, View, button, checkbox, column, progress, text};
use fusuma_ui::{Role, Style, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    P,
    T(u16, bool),
    V(u16, u16),
    I(u16, usize),
}

fn all(n: u16) -> Vec<Ui<Msg>> {
    let kids = || vec![Ui::text("in"), Ui::button("b", Msg::P)];
    vec![
        Ui::text(format!("t{n}")),
        Ui::title(format!("h{n}")),
        Ui::caption(format!("c{n}")),
        Ui::button(format!("b{n}"), Msg::P).primary(),
        Ui::Button {
            label: "nb".into(),
            primary: false,
            on_press: None,
        },
        Ui::checkbox("ck", n.is_multiple_of(2), 1, Msg::T),
        Ui::switch("sw", n % 2 == 1, 2, Msg::T),
        Ui::slider(n * 100, 3, Msg::V),
        Ui::text_field("tf", 4, |i, t| Msg::I(i, t.len())),
        Ui::Progress(n * 100),
        Ui::Divider,
        Ui::Spacer,
        Ui::column(kids()).gap(3),
        Ui::row(kids()).gap(3),
        Ui::card(kids()).gap(3),
    ]
}

struct Page {
    tree: Tree<128>,
    host: Host<Msg, 32>,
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
    fn sync<C: Children<Msg>>(&mut self, c: C) {
        let root = self.tree.root_id();
        self.host.sync(&mut self.tree, root, &column(c)).unwrap();
    }
    fn holder(&self) -> fusuma_ui::NodeId {
        self.tree
            .children(self.tree.root_id().unwrap())
            .next()
            .unwrap()
    }
    fn kids(&self) -> Vec<fusuma_ui::NodeId> {
        self.tree.children(self.holder()).collect()
    }
    fn count(&self) -> usize {
        self.kids().len()
    }
}

#[test]
fn every_kind_builds_changes_and_keeps_its_node() {
    let mut p = Page::new();
    p.sync(all(0).as_slice());
    assert_eq!(p.count(), 15);
    let ids = p.kids();
    p.sync(all(5).as_slice());
    let again = p.kids();
    assert_eq!(
        ids, again,
        "same kinds: every node was changed, none replaced"
    );
}

#[test]
fn every_kind_swapped_for_every_other_is_replaced_in_place() {
    let mut p = Page::new();
    let a = all(1);
    for shift in 1..a.len() {
        let mut b = all(2);
        b.rotate_left(shift);
        p.sync(a.as_slice());
        p.sync(b.as_slice());
        assert_eq!(p.count(), 15, "shift {shift}");
        let roles: Vec<Role> = p.tree.semantics().map(|s| s.role).collect();
        assert!(roles.contains(&Role::Slider) && roles.contains(&Role::Button));
        // And back, so a replaced node is itself changed or replaced cleanly.
        p.sync(a.as_slice());
        assert_eq!(p.count(), 15);
    }
}

#[test]
fn a_slice_grows_and_shrinks() {
    let mut p = Page::new();
    p.sync(all(0).as_slice());
    let few = all(0)[..4].to_vec();
    p.sync(few.as_slice());
    assert_eq!(p.count(), 4);
    p.sync(Vec::<Ui<Msg>>::new());
    assert_eq!(p.count(), 0);
    p.sync(all(0));
    assert_eq!(p.count(), 15);
}

#[test]
fn a_leaf_view_given_the_wrong_kind_of_node_replaces_it_in_place() {
    let mut tree: Tree<32> = Tree::new();
    tree.column(None, Style::new()).unwrap();
    let mut msgs: Msgs<Msg, 8> = Msgs::new();
    let root = tree.root_id();
    let mut cx = Cx::new(&mut tree, &mut msgs);
    let first = text("x").build(&mut cx, root).unwrap();
    let last = text("end").build(&mut cx, root).unwrap();
    // A text node is asked to become a button, a checkbox, a progress bar, and a text again.
    let b = cx.rebuild(&button::<Msg>("go"), first);
    assert_ne!(b, first);
    let c = cx.rebuild(&checkbox::<Msg>("ck", true), b);
    assert_ne!(c, b);
    let p = cx.rebuild(&progress(500), c);
    assert_ne!(p, c);
    let t = cx.rebuild(&text("back"), p);
    assert_ne!(t, p);
    let kids: Vec<_> = tree.children(root.unwrap()).collect();
    assert_eq!(
        kids,
        [t, last],
        "always in the first place, the sibling after it untouched"
    );
    // A button asked to be a text, a checkbox asked to be a button.
    let mut cx = Cx::new(&mut tree, &mut msgs);
    let btn = button::<Msg>("g").build(&mut cx, root).unwrap();
    assert_ne!(cx.rebuild(&text("t"), btn), btn);
    let ck = checkbox::<Msg>("c", false).build(&mut cx, root).unwrap();
    assert_ne!(cx.rebuild(&button::<Msg>("b"), ck), ck);
}

#[test]
fn optional_parts_and_locales() {
    use fusuma::Locale;
    // An `Option` keeps its shape for the life of the host (use `show` to toggle): fixed `Some` and fixed `None`.
    let mut p = Page::new();
    for n in 0..3 {
        p.sync((
            text("always"),
            None::<fusuma::Text<'_>>,
            Some(Ui::<Msg>::Divider),
            fusuma::show(n == 1, text("shown")),
        ));
    }
    assert_eq!(p.count(), 3, "text, divider, the hidden `show`");
    const A: Locale = Locale::new("en", &["one", "two"]);
    const B: Locale = Locale::new("ro", &["unu", "doi"]);
    assert_eq!((A.get(1), A.get(9), A.tag()), ("two", "", "en"));
    assert!(A == A && A != B);
    let env = fusuma::Env::new(fusuma_ui::Screen::new(10, 20));
    assert_eq!(env.width, 10, "derefs to the screen");
    assert_eq!(env.t(0), "");
}
