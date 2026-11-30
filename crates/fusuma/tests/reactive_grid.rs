#![allow(clippy::unwrap_used)]
//! A grid of views: what a cell does with its column (fill it, keep its own width, sit at the start, middle or end of it).

use fusuma::{Host, SelfAlign, View, column, grid, text};
use fusuma_render::Rect;
use fusuma_render_integer::{Embedded, Frame};
use fusuma_ui::{Length, Style, Theme, Tree};

const BOUNDS: Rect = Rect::new(0, 0, 200, 100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {}

/// The rectangle of the cell around the text `name`, laid out under a grid 200 wide with two columns and no gap.
fn cell_of(view: &impl View<Msg>, name: &str) -> Rect {
    let mut tree = Tree::<32>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let mut host = Host::<Msg, 4>::new();
    host.sync(&mut tree, Some(root), view).unwrap();
    let scr = Embedded::new(Frame::new(200, 100, vec![0u16; 200 * 100]).unwrap());
    tree.update(&scr, &Theme::DARK, BOUNDS);
    let id = tree.semantics().find(|s| s.name == name).unwrap().id;
    tree.rect(tree.parent_of(id).unwrap()).unwrap()
}

#[test]
fn cells_fill_their_column_or_keep_a_width_and_sit_where_they_are_told() {
    let sized = |a: SelfAlign| {
        grid(
            2,
            (
                column((text("A"),))
                    .width(Length::Fixed(30))
                    .justify_self(a),
                column((text("B"),)),
            ),
        )
        .width(Length::Fixed(200))
        .gap(0)
    };
    // The column is 100 wide; the cell has 30 of its own.
    let auto = cell_of(&sized(SelfAlign::Auto), "A");
    assert_eq!((auto.x, auto.w), (0, 30));
    let end = cell_of(&sized(SelfAlign::End), "A");
    assert_eq!((end.x, end.w), (70, 30));
    let mid = cell_of(&sized(SelfAlign::Center), "A");
    assert_eq!((mid.x, mid.w), (35, 30));
    // The one with no width fills its column, and the grid's `justify_items` puts it at the end at its own size.
    let b = cell_of(&sized(SelfAlign::Auto), "B");
    assert_eq!((b.x, b.w), (100, 100));
    let items = grid(2, (column((text("A"),)), column((text("B"),))))
        .width(Length::Fixed(200))
        .gap(0)
        .justify_items(SelfAlign::End);
    let a = cell_of(&items, "A");
    assert!(a.w < 100 && a.x + a.w as i32 == 100, "{a:?}");
}
