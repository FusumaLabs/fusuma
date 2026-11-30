#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The Elm showcase, driven the way a user would: pages, a moving market, a form from data.

use allocation_counter::measure;
use fusuma::render::Point;
use fusuma::{App, Runner};
use fusuma_render_integer::{Embedded, Frame};
use fusuma_showcase_elm::{Msg, SYMBOLS, Showcase};
use fusuma_ui::{Pointer, Role};

type Run = Runner<Showcase, 160, 48, 0>;
type Target = Embedded<Frame<Vec<u16>>>;

fn start() -> (Run, Target) {
    let mut run = Run::new(480, 640);
    let mut r = Embedded::new(Frame::new(480, 640, vec![0u16; 480 * 640]).unwrap());
    run.frame(&mut r).unwrap();
    (run, r)
}

fn tap(run: &mut Run, r: &mut Target, name: &str) {
    let id = run
        .tree()
        .semantics()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id;
    let rect = run.tree().rect(id).unwrap();
    let p = Point::new(rect.x + 4, rect.y + 4);
    for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
        run.pointer(e);
    }
    run.frame(r).unwrap();
}

#[test]
fn the_market_is_a_small_tree_however_many_symbols() {
    let (run, _) = start();
    const { assert!(SYMBOLS >= 2000) };
    assert!(run.tree().len() < 160, "{}", run.tree().len());
}

#[test]
fn a_buy_button_sends_its_own_row() {
    let (mut run, mut r) = start();
    tap(&mut run, &mut r, "Buy");
    assert_eq!(run.state().bought, Some(0));
}

#[test]
fn the_market_moves_with_ticks() {
    let (mut run, mut r) = start();
    let before = run.state().prices.clone();
    for _ in 0..50 {
        run.send(Msg::Tick);
    }
    run.frame(&mut r).unwrap();
    assert!(run.state().prices != before);
}

#[test]
fn pages_swap_and_the_form_answers() {
    let (mut run, mut r) = start();
    tap(&mut run, &mut r, "Form");
    assert_eq!(run.state().page(), 1);
    assert!(run.tree().semantics().any(|s| s.role == Role::Slider));
    tap(&mut run, &mut r, "Notify me");
    tap(&mut run, &mut r, "Send");
    assert_eq!(run.state().sent, 1);
    tap(&mut run, &mut r, "About");
    assert!(
        run.tree()
            .semantics()
            .any(|s| s.name == "light" || s.name == "dark")
    );
    tap(&mut run, &mut r, "Market");
    assert!(run.tree().semantics().any(|s| s.name == "Buy"));
}

#[test]
fn ticking_the_market_asks_the_allocator_for_nothing() {
    let (mut run, mut r) = start();
    for _ in 0..10 {
        run.send(Msg::Tick);
        run.frame(&mut r).unwrap();
    }
    let info = measure(|| {
        for _ in 0..50 {
            run.send(Msg::Tick);
            run.frame(&mut r).unwrap();
        }
    });
    assert_eq!(info.count_total, 0, "{info:?}");
}
