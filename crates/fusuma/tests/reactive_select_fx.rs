#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A container says which effect plays on what is chosen inside it; the design says it where the container does not.

use fusuma::{Host, SelectFx, column, tab, tab_bar};
use fusuma_render::Rect;
use fusuma_ui::{CellMeasure, NodeId, Style, Theme, Tree};

fn bar() -> impl fusuma::View<()> {
    tab_bar((tab("A", true).on_select(()), tab("B", false).on_select(())))
}

/// The first tab under the `n`th child of the root: the first leaf going down.
fn tabs_of(t: &Tree<64>, n: usize) -> Vec<NodeId> {
    let page = t.children(t.root().unwrap()).next().unwrap();
    let mut at = t.children(page).nth(n).unwrap();
    while let Some(c) = t.children(at).next() {
        at = c;
    }
    vec![at]
}

fn sync<V: fusuma::View<()>>(t: &mut Tree<64>, h: &mut Host<(), 16>, v: &V) {
    let root = t.root();
    h.sync(t, root, v).unwrap();
    t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, 60, 20));
}

#[test]
fn a_container_names_the_effect_and_dropping_it_hands_back_to_the_design() {
    let mut t = Tree::<64>::new();
    t.column(None, Style::new()).unwrap();
    let mut h = Host::<(), 16>::new();
    let with = |fx| {
        column((
            column((bar(),)).select_fx(fx),
            column((bar(),)).select_fx(SelectFx::None),
            column((bar(),)),
        ))
    };
    sync(&mut t, &mut h, &with(SelectFx::Scan));
    let fx = |t: &Tree<64>, n| {
        let tabs = tabs_of(t, n);
        assert!(!tabs.is_empty(), "tabs in child {n}");
        t.select_fx_of(tabs[0])
    };
    assert_eq!(fx(&t, 0), SelectFx::Scan, "named");
    assert_eq!(fx(&t, 1), SelectFx::None, "named none");
    assert_eq!(
        fx(&t, 2),
        SelectFx::None,
        "the design's (none in this theme)"
    );
    // The same view without the name: the design says again.
    let plain = column((column((bar(),)), column((bar(),)), column((bar(),))));
    sync(&mut t, &mut h, &plain);
    assert_eq!(fx(&t, 0), SelectFx::None, "dropped");
}
