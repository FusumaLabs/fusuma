#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A row that scrolls sideways, as a view: it is a scroll container that runs along a row, the cards keep their width,
//! a drag moves them, and the scroll survives a new view of the same tree.

use fusuma::{Host, Length, View, button, column, scroll_x};
use fusuma_render::{Point, Rect};
use fusuma_render_integer::{Embedded, Frame};
use fusuma_ui::{Pointer, Style, Theme, Tree};

const BOUNDS: Rect = Rect::new(0, 0, 300, 200);
const THEME: Theme = Theme::DARK;

fn view(label: &'static str) -> impl View<()> {
    column((scroll_x((
        button(label),
        button(label),
        button(label),
        button(label),
        button(label),
        button(label),
    ))
    .width(Length::Fixed(120)),))
}

fn screen() -> Embedded<Frame<Vec<u16>>> {
    Embedded::new(Frame::new(300, 200, vec![0u16; 300 * 200]).unwrap())
}

#[test]
fn it_scrolls_sideways_and_keeps_its_place_through_a_new_view() {
    let mut tree = Tree::<32>::new();
    let mut host = Host::<(), 16>::new();
    tree.column(None, Style::new()).unwrap();
    let root = tree.root_id().unwrap();
    host.sync(&mut tree, Some(root), &view("One")).unwrap();
    let r = screen();
    tree.update(&r, &THEME, BOUNDS);
    let page = tree.children(root).next().unwrap();
    let row = tree.children(page).next().unwrap();
    let window = tree.rect(row).unwrap();
    assert_eq!(window.w, 120, "the width it was given");
    let max = tree.scroll_max(row).unwrap();
    assert!(max > 0, "six buttons are wider than 120 px");
    let first = tree.children(row).next().unwrap();
    let before = tree.rect(first).unwrap();
    assert_eq!(before.x, window.x);
    // A drag to the left moves the cards to the left.
    let (x, y) = (window.x + 100, window.y + before.h as i32 / 2);
    tree.pointer(Pointer::Down(Point::new(x, y)));
    tree.pointer(Pointer::Move(Point::new(x - 50, y)));
    tree.pointer(Pointer::Up(Point::new(x - 50, y)));
    tree.update(&r, &THEME, BOUNDS);
    let at = tree.scroll_offset(row).unwrap();
    assert!(at > 0);
    assert_eq!(tree.rect(first).unwrap().x, window.x - at);
    // The same view again, with other text: the node and its scroll are the same.
    host.sync(&mut tree, Some(root), &view("Two")).unwrap();
    tree.update(&r, &THEME, BOUNDS);
    assert_eq!(tree.scroll_offset(row), Some(at));
    assert_eq!(tree.children(page).next(), Some(row));
}
