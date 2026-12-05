#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A virtual list whose rows are views: a name, a price and a button, in a tree that holds a few rows.

use allocation_counter::measure;
use fusuma::{
    App, Children, Env, Program, Runner, Task, button, row, text, text_fmt, virtual_rows,
};
use fusuma_render::Point;
use fusuma_render_integer::{Embedded, Frame};
use fusuma_render_vello_cpu::VelloCpu;
use fusuma_ui::{Length, Pointer};

const ROWS: usize = 5000;
const ROW_H: u32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Buy(usize),
    Tick(usize),
}

struct State {
    names: Vec<String>,
    prices: Vec<u32>,
    bought: Option<usize>,
}

struct Book;

impl Program for Book {
    type State = State;
    type Msg = Msg;

    fn init() -> State {
        State {
            names: (0..ROWS).map(|i| format!("SYM{i}")).collect(),
            prices: (0..ROWS as u32).map(|i| 1000 + i).collect(),
            bought: None,
        }
    }

    fn update(s: &mut State, m: Msg) -> Task<Msg> {
        match m {
            Msg::Buy(i) => s.bought = Some(i),
            Msg::Tick(i) => s.prices[i] += 1,
        }
        Task::none()
    }

    fn view<'a>(s: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        (
            text("book"),
            virtual_rows(ROWS, ROW_H, 8, |i| {
                row((
                    text(s.names[i].as_str()),
                    text_fmt(format_args!("p{}", s.prices[i])),
                    button("buy").on_press(Msg::Buy(i)),
                ))
                .gap(8)
            })
            .height(Length::Fixed(200)),
        )
    }
}

type Run = Runner<Book, 128, 32, 0>;

fn start() -> (Run, VelloCpu) {
    let mut run = Run::new(320, 320);
    let mut r = fusuma_render_vello_cpu::new(320, 320).unwrap();
    run.frame(&mut r).unwrap();
    (run, r)
}

fn settle(run: &mut Run, r: &mut VelloCpu) {
    for _ in 0..200 {
        let more = run.tick(16);
        run.frame(r).unwrap();
        if !more {
            break;
        }
    }
}

fn syms(run: &Run) -> Vec<usize> {
    run.tree()
        .semantics()
        .filter_map(|s| s.name.strip_prefix("SYM")?.parse().ok())
        .collect()
}

fn first_sym_point(run: &Run) -> Point {
    let id = run
        .tree()
        .semantics()
        .find(|s| s.name.starts_with("SYM"))
        .unwrap()
        .id;
    let r = run.tree().rect(id).unwrap();
    Point::new(r.x + 3, r.y + 3)
}

#[test]
fn rows_of_widgets_follow_the_scroll_in_a_small_tree() {
    let (mut run, mut r) = start();
    let first = syms(&run);
    assert_eq!(first.first(), Some(&0));
    assert!(first.len() <= 8, "{first:?}");
    let before = run.tree().len();
    let p = first_sym_point(&run);
    run.pointer(Pointer::Wheel(p, ROW_H as i32 * 2000));
    settle(&mut run, &mut r);
    let now = syms(&run);
    assert!(now[0] > 1000, "{now:?}");
    assert!(now.windows(2).all(|w| w[1] == w[0] + 1), "{now:?}");
    assert_eq!(run.tree().len(), before, "the tree did not grow");
    // The price in a row is the price of its own symbol.
    let any = now[1];
    assert!(
        run.tree()
            .semantics()
            .any(|s| s.name == format!("p{}", 1000 + any)),
        "row {any} shows its own price"
    );
}

#[test]
fn the_button_in_a_scrolled_row_sends_that_rows_index() {
    let (mut run, mut r) = start();
    let p = first_sym_point(&run);
    run.pointer(Pointer::Wheel(p, ROW_H as i32 * 300));
    settle(&mut run, &mut r);
    let first = syms(&run)[0];
    // The first "buy" button in the tree belongs to the first row shown.
    let buy = run.tree().semantics().find(|s| s.name == "buy").unwrap().id;
    let rect = run.tree().rect(buy).unwrap();
    let tap = Point::new(rect.x + 3, rect.y + 3);
    for e in [Pointer::Down(tap), Pointer::Up(tap), Pointer::Leave] {
        run.pointer(e);
    }
    run.frame(&mut r).unwrap();
    assert_eq!(run.state().bought, Some(first));
}

#[test]
fn a_change_in_the_state_shows_in_the_row_without_moving_the_window() {
    let (mut run, mut r) = start();
    run.send(Msg::Tick(2));
    run.frame(&mut r).unwrap();
    assert!(run.tree().semantics().any(|s| s.name == "p1003"));
    assert!(!run.tree().semantics().any(|s| s.name == "p1002"));
}

#[test]
#[cfg_attr(feature = "check-layout", ignore = "the layout check allocates")]
fn scrolling_and_updating_ask_the_allocator_for_nothing() {
    // The integer renderer, as on a board: the allocator's count is the toolkit's alone.
    let mut run = Run::new(320, 320);
    let mut r = Embedded::new(Frame::new(320, 320, vec![0u16; 320 * 320]).unwrap());
    run.frame(&mut r).unwrap();
    let p = first_sym_point(&run);
    let go = |run: &mut Run, r: &mut Embedded<Frame<Vec<u16>>>, dy: i32, tick: usize| {
        run.pointer(Pointer::Wheel(p, dy));
        run.send(Msg::Tick(tick % ROWS));
        run.tick(16);
        run.frame(r).unwrap();
    };
    // Warm up: a window at every offset once.
    for k in 0..60 {
        go(&mut run, &mut r, 33, k);
    }
    let info = measure(|| {
        for k in 0..60 {
            go(&mut run, &mut r, if k % 2 == 0 { 57 } else { -41 }, k);
        }
    });
    assert_eq!(info.count_total, 0, "{info:?}");
    assert!(syms(&run)[0] > 10, "it did scroll");
}
