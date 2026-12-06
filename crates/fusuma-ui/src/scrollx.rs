//! Tests of the scroll container that runs along a row ([`Tree::scroll_x`]): layout, drag, wheel, fling, bounce, focus,
//! scrollbar, snap and the redraw.

use fusuma_render::{Point, Probe, Rect, Renderer};
use fusuma_render_vello_cpu::VelloCpu;

use crate::event::Pointer;
use crate::theme::{ButtonVariant, Theme};
use crate::tree::{CrossAlign, Length, NodeId, Style, Tree};

const THEME: Theme = crate::theme::BITMAP_TEST;
const W: u32 = 200;
const H: u32 = 300;
/// The window's width; the ten cards are 60 wide with 4 between: 636 in all, 536 to scroll.
const VIEW: u32 = 100;
const MAX: i32 = 10 * 60 + 9 * 4 - VIEW as i32;

fn screen() -> VelloCpu {
    fusuma_render_vello_cpu::new(W, H).unwrap()
}

struct Ui {
    t: Tree<64>,
    row: NodeId,
    cards: Vec<NodeId>,
}

fn card() -> Style {
    Style::new()
        .width(Length::Fixed(60))
        .height(Length::Fixed(40))
}

/// A page (a column) holding a row that scrolls sideways in a 100 px window: ten cards.
fn ui_with(row_style: Style) -> Ui {
    let mut t = Tree::<64>::new();
    let root = t
        .column(None, Style::new().gap(8).align(CrossAlign::Start))
        .unwrap();
    let row = t
        .scroll_x(
            Some(root),
            row_style
                .width(Length::Fixed(VIEW))
                .gap(4)
                .align(CrossAlign::Start),
        )
        .unwrap();
    let cards = (0..10)
        .map(|_| t.spacer(Some(row), card()).unwrap())
        .collect();
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    Ui { t, row, cards }
}

fn ui() -> Ui {
    ui_with(Style::new())
}

fn relayout(u: &mut Ui) {
    u.t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
}

fn offset(u: &Ui) -> i32 {
    u.t.scroll_offset(u.row).unwrap()
}

/// A finger on the window that moves `dx` pixels every 16 ms frame for `frames` frames, then lifts.
fn flick(u: &mut Ui, dx: i32, frames: i32) {
    let r = u.t.rect(u.row).unwrap();
    let (mut x, y) = (r.x + 80, r.y + 20);
    u.t.pointer(Pointer::Down(Point::new(x, y)));
    for _ in 0..frames {
        x += dx;
        u.t.pointer(Pointer::Move(Point::new(x, y)));
        u.t.advance(&THEME, 16);
    }
    u.t.pointer(Pointer::Up(Point::new(x, y)));
}

fn settle(u: &mut Ui) {
    for _ in 0..600 {
        if !u.t.advance(&THEME, 16) {
            return;
        }
    }
    panic!("still moving");
}

#[test]
fn the_cards_are_laid_out_along_a_row_and_the_range_is_what_does_not_fit() {
    let u = ui();
    let r = u.t.rect(u.row).unwrap();
    assert_eq!((r.w, offset(&u)), (VIEW, 0), "a fixed width is kept");
    assert_eq!(u.t.scroll_max(u.row), Some(MAX));
    let c = |k: usize| u.t.rect(u.cards[k]).unwrap();
    assert_eq!((c(0).x, c(0).y), (r.x, r.y));
    assert_eq!(c(1).x, r.x + 64);
    assert_eq!(c(9).x, r.x + 9 * 64);
    assert_eq!(c(9).w, 60, "the cards keep their width");
    assert_eq!(c(3).y, r.y, "and sit on one line");
    assert_eq!(r.h, 40, "the window is as tall as the cards");
}

#[test]
fn scrolling_moves_the_cards_sideways_and_is_clamped_at_both_ends() {
    let mut u = ui();
    let left = u.t.rect(u.row).unwrap().x;
    u.t.scroll_to(u.row, 70);
    relayout(&mut u);
    assert_eq!(offset(&u), 70);
    assert_eq!(u.t.rect(u.cards[0]).unwrap().x, left - 70);
    assert_eq!(u.t.rect(u.cards[2]).unwrap().x, left + 128 - 70);
    u.t.scroll_to(u.row, 10_000);
    relayout(&mut u);
    assert_eq!(offset(&u), MAX);
    assert_eq!(
        u.t.rect(u.cards[9]).unwrap().right(),
        left + VIEW as i32,
        "the last card ends at the right edge"
    );
    u.t.scroll_to(u.row, -50);
    assert_eq!(offset(&u), 0);
}

#[test]
fn content_that_fits_does_not_scroll() {
    let mut t = Tree::<8>::new();
    let root = t.column(None, Style::new()).unwrap();
    let row = t
        .scroll_x(Some(root), Style::new().width(Length::Fixed(300)))
        .unwrap();
    t.spacer(Some(row), card()).unwrap();
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    assert_eq!(t.scroll_max(row), Some(0));
    t.scroll_to(row, 20);
    assert_eq!(t.scroll_offset(row), Some(0));
}

#[test]
fn a_drag_sideways_follows_the_finger_and_a_fling_carries_on_and_rests_inside() {
    let mut u = ui();
    let r = u.t.rect(u.row).unwrap();
    let (x, y) = (r.x + 80, r.y + 20);
    u.t.pointer(Pointer::Down(Point::new(x, y)));
    u.t.pointer(Pointer::Move(Point::new(x - 30, y)));
    assert_eq!(offset(&u), 30, "the content follows the finger");
    u.t.pointer(Pointer::Up(Point::new(x - 30, y)));
    let mut u = ui();
    flick(&mut u, -15, 5);
    let at = offset(&u);
    assert!(at > 0);
    settle(&mut u);
    assert!(offset(&u) > at, "a fling goes on after the lift");
    assert!((0..=MAX).contains(&offset(&u)));
    assert_eq!(u.t.scroll_over(u.row), Some(0));
}

#[test]
fn a_drag_past_an_end_resists_and_springs_back() {
    let mut u = ui();
    flick(&mut u, 20, 6);
    // Pulled to the right of the start: the content is stretched, not moved.
    assert_eq!(offset(&u), 0);
    settle(&mut u);
    assert_eq!(u.t.scroll_over(u.row), Some(0), "it came back");
    u.t.scroll_to(u.row, MAX);
    flick(&mut u, -20, 6);
    assert_eq!(offset(&u), MAX);
    settle(&mut u);
    assert_eq!((offset(&u), u.t.scroll_over(u.row)), (MAX, Some(0)));
}

#[test]
fn a_press_that_barely_moves_is_a_click_and_a_drag_leaves_the_card_unpressed() {
    let mut t = Tree::<16>::new();
    let root = t.column(None, Style::new()).unwrap();
    let row = t
        .scroll_x(Some(root), Style::new().width(Length::Fixed(VIEW)).gap(4))
        .unwrap();
    let buttons: Vec<_> = (0..6)
        .map(|_| t.button(Some(row), "Go", ButtonVariant::Primary).unwrap())
        .collect();
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    let at = |t: &Tree<16>, k: usize| {
        let r = t.rect(buttons[k]).unwrap();
        Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32)
    };
    let p = at(&t, 0);
    t.pointer(Pointer::Down(p));
    t.pointer(Pointer::Up(p));
    assert!(t.pop_action().is_some(), "a tap is a click");
    let p = at(&t, 1);
    t.pointer(Pointer::Down(p));
    t.pointer(Pointer::Move(Point::new(p.x - 40, p.y)));
    t.pointer(Pointer::Up(Point::new(p.x - 40, p.y)));
    assert!(t.pop_action().is_none(), "a drag is not a click");
    assert!(t.scroll_offset(row).unwrap() > 0);
}

/// A tall column that scrolls, with a row that scrolls sideways in it, then more rows under it.
fn nested() -> (Tree<64>, NodeId, NodeId) {
    let mut t = Tree::<64>::new();
    let root = t
        .column(None, Style::new().align(CrossAlign::Start))
        .unwrap();
    let page = t
        .scroll(
            Some(root),
            Style::new()
                .height(Length::Fixed(120))
                .width(Length::Fixed(W))
                .gap(6),
        )
        .unwrap();
    let row = t
        .scroll_x(Some(page), Style::new().width(Length::Fixed(VIEW)).gap(4))
        .unwrap();
    for _ in 0..10 {
        t.spacer(Some(row), card()).unwrap();
    }
    for _ in 0..8 {
        t.spacer(
            Some(page),
            Style::new()
                .width(Length::Fixed(50))
                .height(Length::Fixed(40)),
        )
        .unwrap();
    }
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    (t, page, row)
}

#[test]
fn a_drag_that_is_mostly_up_or_down_goes_to_the_column_and_a_sideways_one_to_the_row() {
    let (mut t, page, row) = nested();
    let r = t.rect(row).unwrap();
    let (x, y) = (r.x + 50, r.y + 20);
    t.pointer(Pointer::Down(Point::new(x, y)));
    t.pointer(Pointer::Move(Point::new(x + 3, y - 40)));
    t.pointer(Pointer::Up(Point::new(x + 3, y - 40)));
    assert_eq!(t.scroll_offset(row), Some(0), "not the row");
    assert!(t.scroll_offset(page).unwrap() > 0, "the page followed");
    let (mut t, page, row) = nested();
    t.pointer(Pointer::Down(Point::new(x, y)));
    t.pointer(Pointer::Move(Point::new(x - 40, y - 3)));
    t.pointer(Pointer::Up(Point::new(x - 40, y - 3)));
    assert!(t.scroll_offset(row).unwrap() > 0, "the row followed");
    assert_eq!(t.scroll_offset(page), Some(0), "not the page");
}

#[test]
fn the_wheel_turns_a_column_and_only_a_row_where_no_column_is_round_it() {
    let (mut t, page, row) = nested();
    let r = t.rect(row).unwrap();
    let p = Point::new(r.x + 20, r.y + 10);
    t.pointer(Pointer::Wheel(p, 30));
    assert_eq!(
        (t.scroll_offset(page), t.scroll_offset(row)),
        (Some(30), Some(0))
    );
    let mut u = ui();
    let r = u.t.rect(u.row).unwrap();
    u.t.pointer(Pointer::Wheel(Point::new(r.x + 20, r.y + 10), 30));
    assert_eq!(offset(&u), 30, "alone, the row takes it");
    u.t.pointer(Pointer::Wheel(Point::new(r.x + 20, r.y + 200), 30));
    assert_eq!(offset(&u), 30, "nothing under the pointer");
}

#[test]
fn moving_the_focus_to_a_card_out_of_the_window_scrolls_it_into_view() {
    let mut t = Tree::<16>::new();
    let root = t.column(None, Style::new()).unwrap();
    let row = t
        .scroll_x(Some(root), Style::new().width(Length::Fixed(VIEW)).gap(4))
        .unwrap();
    let buttons: Vec<_> = (0..8)
        .map(|_| t.button(Some(row), "Go", ButtonVariant::Primary).unwrap())
        .collect();
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    assert!(t.focus(buttons[7]));
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    let view = t.rect(row).unwrap();
    let b = t.rect(buttons[7]).unwrap();
    assert!(
        b.x >= view.x && b.right() <= view.right(),
        "{b:?} in {view:?}"
    );
    assert!(t.scroll_offset(row).unwrap() > 0);
    assert!(t.focus(buttons[0]));
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    assert_eq!(t.scroll_offset(row), Some(0), "and back");
}

fn paint(u: &mut Ui, s: &mut VelloCpu) {
    u.t.update(s, &THEME, Rect::new(0, 0, W, H));
    s.clear(THEME.colors.background).unwrap();
    u.t.paint(s, &THEME).unwrap();
}

#[test]
fn nothing_is_drawn_outside_the_window_and_the_scrollbar_lies_along_the_bottom() {
    let mut u = ui_with(Style::new().background(crate::theme::Surface::Surface));
    let mut s = screen();
    paint(&mut u, &mut s);
    let view = u.t.rect(u.row).unwrap();
    assert_eq!(
        s.pixel(view.right() + 3, view.y + 5).unwrap(),
        THEME.colors.background,
        "clipped at the right edge"
    );
    let bar_y = view.bottom() - 4;
    let bar = |s: &VelloCpu| {
        (view.x..view.right())
            .any(|x| s.pixel(x, bar_y).unwrap() == crate::scrollbar::bar_base(&THEME))
    };
    assert!(!bar(&s), "no bar before anything moved");
    u.t.scroll_to(u.row, 1);
    paint(&mut u, &mut s);
    assert_eq!(
        s.pixel(view.x + 6, bar_y).unwrap(),
        crate::scrollbar::bar_base(&THEME),
        "the thumb at the left for a small offset"
    );
    assert_ne!(
        s.pixel(view.right() - 6, bar_y).unwrap(),
        crate::scrollbar::bar_base(&THEME)
    );
    u.t.scroll_to(u.row, MAX);
    paint(&mut u, &mut s);
    assert_eq!(
        s.pixel(view.right() - 6, bar_y).unwrap(),
        crate::scrollbar::bar_base(&THEME),
        "at the right at the end"
    );
    assert_ne!(
        s.pixel(view.x + 6, bar_y).unwrap(),
        crate::scrollbar::bar_base(&THEME)
    );
}

#[test]
fn a_fading_scrollbar_redraws_only_its_row_and_a_scroll_redraws_the_window() {
    let mut u = ui();
    let mut s = screen();
    u.t.scroll_to(u.row, 40);
    paint(&mut u, &mut s);
    let view = u.t.rect(u.row).unwrap();
    assert!(u.t.advance(
        &THEME,
        THEME.motion.bar_hold_ms + THEME.motion.bar_fade_ms / 2
    ));
    let d = u.t.take_damage_in(Rect::new(0, 0, W, H)).unwrap();
    assert!(
        d.h <= 8 && d.bottom() == view.bottom(),
        "the bar's row only: {d:?} in {view:?}"
    );
    assert!(d.x >= view.x && d.right() <= view.right(), "{d:?}");
    // A move is drawn over the whole window (a row is not shifted as pixels).
    u.t.scroll_to(u.row, 90);
    let d = u.t.take_damage_in(Rect::new(0, 0, W, H)).unwrap();
    assert!(d.w >= view.w && d.h >= view.h, "{d:?} for {view:?}");
}

#[cfg(feature = "box-model")]
#[test]
fn a_snapping_row_comes_to_rest_with_a_card_at_its_left_edge() {
    let mut u = ui_with(Style::new().snap(true));
    let r = u.t.rect(u.row).unwrap();
    let (x, y) = (r.x + 90, r.y + 20);
    // Dragged 70 px and held there: no fling. The cards start every 64 px, so the nearest rest is 64.
    u.t.pointer(Pointer::Down(Point::new(x, y)));
    u.t.pointer(Pointer::Move(Point::new(x - 70, y)));
    for _ in 0..20 {
        u.t.advance(&THEME, 16);
    }
    u.t.pointer(Pointer::Up(Point::new(x - 70, y)));
    settle(&mut u);
    assert_eq!(offset(&u), 64);
    relayout(&mut u);
    assert_eq!(
        u.t.rect(u.cards[1]).unwrap().x,
        r.x,
        "the second card at the left edge"
    );
}

#[cfg(feature = "box-model")]
#[test]
fn the_bar_of_a_row_with_padding_starts_after_it() {
    let mut u = ui_with(Style::new().padding_sides(30, 0, 0, 0));
    let mut s = screen();
    u.t.scroll_to(u.row, 1);
    paint(&mut u, &mut s);
    let view = u.t.rect(u.row).unwrap();
    let bar_y = view.bottom() - 4;
    let at = |s: &VelloCpu, x| s.pixel(x, bar_y).unwrap() == crate::scrollbar::bar_base(&THEME);
    assert!(!at(&s, view.x + 8), "not over the padding");
    assert!(at(&s, view.x + 34), "from the padding on");
}

#[test]
fn a_row_in_a_right_to_left_tree_still_starts_at_the_left() {
    let mut t = Tree::<16>::new();
    t.set_rtl(true);
    let root = t
        .column(None, Style::new().align(CrossAlign::Start))
        .unwrap();
    let row = t
        .scroll_x(Some(root), Style::new().width(Length::Fixed(VIEW)).gap(4))
        .unwrap();
    let a = t.spacer(Some(row), card()).unwrap();
    let b = t.spacer(Some(row), card()).unwrap();
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    let (ra, rb) = (t.rect(a).unwrap(), t.rect(b).unwrap());
    assert!(ra.x < rb.x, "{ra:?} {rb:?}");
    assert_eq!(ra.x, t.rect(row).unwrap().x);
}

#[test]
fn a_column_is_as_it_was() {
    let mut t = Tree::<8>::new();
    let root = t.column(None, Style::new()).unwrap();
    let col = t
        .scroll(Some(root), Style::new().height(Length::Fixed(50)))
        .unwrap();
    for _ in 0..4 {
        t.spacer(Some(col), card()).unwrap();
    }
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    assert_eq!(t.scroll_max(col), Some(4 * 40 - 50));
}

#[test]
fn the_offset_is_held_to_the_content_again_when_the_content_shrinks() {
    let mut u = ui();
    u.t.scroll_to(u.row, MAX);
    relayout(&mut u);
    for &c in &u.cards[5..] {
        u.t.remove(c);
    }
    relayout(&mut u);
    // Five cards: 5 * 60 + 4 * 4 = 316, 216 more than the window shows.
    assert_eq!(u.t.scroll_max(u.row), Some(216));
    assert_eq!(offset(&u), 216, "pulled back from {MAX}");
}

#[test]
fn a_pull_past_an_end_may_go_as_far_as_the_window_is_wide_and_no_further() {
    let mut u = ui();
    let r = u.t.rect(u.row).unwrap();
    let (x, y) = (r.x + 10, r.y + 20);
    u.t.pointer(Pointer::Down(Point::new(x, y)));
    // Dragged 5000 px past the start, the content stretches by what the band allows, which is under the width of the window.
    u.t.pointer(Pointer::Move(Point::new(x + 5000, y)));
    relayout(&mut u);
    let over = u.t.scroll_over(u.row).unwrap();
    assert!(over != 0, "stretched: {over}");
    assert!(
        over.unsigned_abs() > 40,
        "more than the cards are tall: {over}"
    );
    assert!(
        over.unsigned_abs() <= VIEW,
        "never more than the window is wide: {over}"
    );
}

#[test]
fn a_drag_taken_over_by_the_column_starts_from_where_the_column_is() {
    let (mut t, page, row) = nested();
    t.scroll_to(page, 25);
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    let r = t.rect(row).unwrap();
    let (x, y) = (r.x + 50, t.rect(page).unwrap().y + 5);
    t.pointer(Pointer::Down(Point::new(x, y)));
    t.pointer(Pointer::Move(Point::new(x, y - 30)));
    assert_eq!(
        t.scroll_offset(page),
        Some(55),
        "25 and the 30 px the finger moved"
    );
    assert_eq!(t.scroll_offset(row), Some(0));
}

#[test]
fn a_page_that_scrolls_without_a_row_round_it_is_turned_by_the_wheel_as_it_was() {
    let (mut t, page, _) = nested();
    let p = t.rect(page).unwrap();
    // Over the cards below the row.
    t.pointer(Pointer::Wheel(Point::new(p.x + 10, p.bottom() - 10), 20));
    assert_eq!(t.scroll_offset(page), Some(20));
}

#[cfg(feature = "box-model")]
#[test]
fn a_fling_hits_the_end_and_bounces_back_inside_along_the_row() {
    let mut u = ui_with(Style::new().snap(true));
    u.t.scroll_to(u.row, MAX - 30);
    flick(&mut u, -20, 6);
    settle(&mut u);
    assert_eq!(
        (offset(&u), u.t.scroll_over(u.row)),
        (MAX, Some(0)),
        "rested at the end, the last card at the right edge"
    );
}

#[test]
fn a_sideways_wheel_moves_a_row_and_says_when_it_has_nothing_to_move() {
    let mut u = ui();
    let r = u.t.rect(u.row).unwrap();
    let on = Point::new(r.x + 20, r.y + 20);
    let off = Point::new(r.x + 20, r.y + 200);
    // Along the row: moves it, and says so.
    assert!(u.t.wheel_moves(on, true, 30));
    u.t.pointer(Pointer::WheelX(on, 30));
    assert_eq!(offset(&u), 30);
    // The up and down wheel turns a row too where there is no column under the pointer.
    assert!(u.t.wheel_moves(on, false, 30));
    u.t.pointer(Pointer::Wheel(on, 30));
    assert_eq!(offset(&u), 60);
    // Over nothing that scrolls: nothing moves and the page may keep the turn.
    assert!(!u.t.wheel_moves(off, true, 30));
    u.t.pointer(Pointer::WheelX(off, 30));
    assert_eq!(offset(&u), 60);
    // At the end of the row there is nowhere to go further, but back is possible.
    u.t.pointer(Pointer::WheelX(on, 10_000));
    assert_eq!(offset(&u), MAX);
    assert!(!u.t.wheel_moves(on, true, 30));
    assert!(u.t.wheel_moves(on, true, -30));
    u.t.pointer(Pointer::WheelX(on, -10_000));
    assert_eq!(offset(&u), 0);
}

#[test]
fn a_sideways_wheel_does_not_turn_a_column() {
    // A column that scrolls, 60 px high with ten 40 px cards: the up and down wheel moves it, a sideways one does not.
    let mut t = Tree::<64>::new();
    let root = t.column(None, Style::new()).unwrap();
    let col = t
        .scroll(
            Some(root),
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(60))
                .align(CrossAlign::Start),
        )
        .unwrap();
    for _ in 0..10 {
        t.spacer(Some(col), card()).unwrap();
    }
    t.update(&screen(), &THEME, Rect::new(0, 0, W, H));
    let r = t.rect(col).unwrap();
    let on = Point::new(r.x + 20, r.y + 20);
    assert!(!t.wheel_moves(on, true, 30));
    t.pointer(Pointer::WheelX(on, 30));
    assert_eq!(t.scroll_offset(col), Some(0));
    assert!(t.wheel_moves(on, false, 30));
    t.pointer(Pointer::Wheel(on, 30));
    assert_eq!(t.scroll_offset(col), Some(30));
}
