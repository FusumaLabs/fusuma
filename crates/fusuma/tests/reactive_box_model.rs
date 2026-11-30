#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(feature = "box-model")]
//! The box model through views: a grid with tracks and spans, a pinned badge, padding on each side, a basis.

use fusuma::{Host, Length, Pin, Track, View, column, grid_tracks, row, text};
use fusuma_render::Rect;
use fusuma_render_integer::{Embedded, Frame};
use fusuma_ui::{Style, Theme, Tree};

type Screen = Embedded<Frame<Vec<u16>>>;

fn view() -> impl View<()> {
    column((
        grid_tracks(
            &[Track::fixed(40), Track::AUTO, Track::fill(1)],
            (
                text("a"),
                text("bb"),
                text("c"),
                column((text("wide"),)).span(2),
                text("d"),
            ),
        )
        .width(Length::Fixed(200))
        .gap(4),
        row((column((text("one"),)).basis(30), text("two"))).padding_sides(1, 2, 3, 4),
        column((text("new"),)).pin(Pin::TopRight, 1, 2),
    ))
}

#[test]
fn a_view_with_tracks_spans_a_pin_and_sides_lays_out() {
    let mut r: Screen = Embedded::new(Frame::new(300, 300, vec![0u16; 300 * 300]).unwrap());
    let mut tree: Tree<64> = Tree::new();
    tree.column(None, Style::new()).unwrap();
    let mut host: Host<(), 16> = Host::new();
    let root = tree.root_id();
    host.sync(&mut tree, root, &view()).unwrap();
    tree.update(&r, &Theme::DARK, Rect::new(0, 0, 300, 300));
    tree.paint_frame(&mut r, &Theme::DARK, Rect::new(0, 0, 300, 300))
        .unwrap();
    let find = |n: &str| {
        tree.semantics()
            .find(|s| s.name == n)
            .map(|s| tree.rect(s.id).unwrap())
    };
    let (a, bb, c, wide, d) = (find("a"), find("bb"), find("c"), find("wide"), find("d"));
    let (a, bb, c, wide, d) = (
        a.unwrap(),
        bb.unwrap(),
        c.unwrap(),
        wide.unwrap(),
        d.unwrap(),
    );
    // One row of three, the wide cell spans two columns on the next row, and `d` takes the third.
    assert_eq!(bb.x - a.x, 44);
    assert!(c.x > bb.x);
    assert_eq!(wide.x, a.x);
    assert!(wide.y > a.y && d.y == wide.y);
    // `d` follows the spanned cell in the third column.
    assert!(d.x > bb.x);
    // The pinned label is at the top right, out of the flow.
    let new = find("new").unwrap();
    // Its parent is as wide as the grid (200).
    assert_eq!(new.right(), 200 - 1);
    assert_eq!(new.y, 2);
}
