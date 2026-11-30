#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]
//! A virtual list in an Elm program: a thousand rows in a tree that holds a few dozen nodes.

use fusuma::Env;
use fusuma::{App, Children, Program, Runner, Task, button, text, virtual_list};
use fusuma_render::Point;
use fusuma_render_vello_cpu::VelloCpu;
use fusuma_ui::{Length, Pointer};

const ROWS: usize = 1000;
const ROW_H: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Pick(usize),
    Clear,
}

struct State {
    names: Vec<String>,
    picked: Option<usize>,
}

struct Big;

impl Program for Big {
    type State = State;
    type Msg = Msg;

    fn init() -> State {
        State {
            names: (0..ROWS).map(|i| format!("row {i}")).collect(),
            picked: None,
        }
    }

    fn update(s: &mut State, m: Msg) -> Task<Msg> {
        match m {
            Msg::Pick(i) => s.picked = Some(i),
            Msg::Clear => s.picked = None,
        }
        Task::none()
    }

    fn view<'a>(s: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        (
            button("clear").on_press(Msg::Clear),
            text("header"),
            virtual_list(s.names.len(), ROW_H, 8, |i| s.names[i].as_str())
                .height(Length::Fixed(100))
                .selected(s.picked)
                .on_pick(Msg::Pick),
        )
    }
}

type Run = Runner<Big, 32, 16, 0>;

fn shown(run: &Run) -> Vec<String> {
    run.tree()
        .semantics()
        .map(|s| s.name.to_owned())
        .filter(|n| n.starts_with("row "))
        .collect()
}

fn list_point(run: &Run) -> Point {
    let id = run
        .tree()
        .semantics()
        .find(|s| s.name == "row 0")
        .unwrap()
        .id;
    let r = run.tree().rect(id).unwrap();
    Point::new(r.x + 5, r.y + 5)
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

#[test]
fn a_thousand_rows_live_in_a_small_tree_and_follow_the_scroll() {
    let mut run = Run::new(240, 300);
    let mut r = fusuma_render_vello_cpu::new(240, 300).unwrap();
    run.frame(&mut r).unwrap();
    let first = shown(&run);
    assert_eq!(first.first().map(String::as_str), Some("row 0"));
    assert!(
        first.len() <= 8,
        "only the pool is in the tree: {}",
        first.len()
    );

    let p = list_point(&run);
    run.pointer(Pointer::Wheel(p, ROW_H as i32 * 500));
    settle(&mut run, &mut r);
    let names = shown(&run);
    assert!(!names.contains(&"row 0".to_owned()), "{names:?}");
    // Every row that is drawn shows its own index where it belongs: the names run on without a gap.
    let idx: Vec<usize> = names
        .iter()
        .map(|n| n["row ".len()..].parse().unwrap())
        .collect();
    assert!(idx[0] > 100, "scrolled far: {idx:?}");
    assert!(idx.windows(2).all(|w| w[1] == w[0] + 1), "{idx:?}");
}

#[test]
fn a_tap_on_a_row_sends_its_index_and_the_choice_stays_with_the_row() {
    let mut run = Run::new(240, 300);
    let mut r = fusuma_render_vello_cpu::new(240, 300).unwrap();
    run.frame(&mut r).unwrap();
    let p = list_point(&run);
    run.pointer(Pointer::Wheel(p, ROW_H as i32 * 40));
    settle(&mut run, &mut r);
    let id = run
        .tree()
        .semantics()
        .find(|s| s.name.starts_with("row "))
        .unwrap()
        .id;
    let rect = run.tree().rect(id).unwrap();
    let tap = Point::new(rect.x + 5, rect.y + 5);
    for e in [Pointer::Down(tap), Pointer::Up(tap), Pointer::Leave] {
        run.pointer(e);
    }
    run.frame(&mut r).unwrap();
    let picked = run.state().picked.expect("the tap reached update");
    assert!(
        picked > 30,
        "the index is the list's, not the pool's: {picked}"
    );
    // Away and back: the row of that index is the chosen one, and no other.
    run.pointer(Pointer::Wheel(p, -(ROW_H as i32) * 1000));
    settle(&mut run, &mut r);
    assert_eq!(run.state().picked, Some(picked));
    let chosen = |run: &Run| {
        run.tree()
            .semantics()
            .filter(|s| s.name.starts_with("row "))
            .filter(|s| run.tree().is_checked(s.id))
            .map(|s| s.name.to_owned())
            .collect::<Vec<_>>()
    };
    assert!(chosen(&run).is_empty(), "away from it, no row is chosen");
    run.pointer(Pointer::Wheel(p, ROW_H as i32 * (picked as i32 - 2)));
    settle(&mut run, &mut r);
    assert_eq!(chosen(&run), vec![format!("row {picked}")]);
}
