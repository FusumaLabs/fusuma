#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A page that does not fit its tree is reported, not silently smaller.

use fusuma::{App, Children, Env, Program, Runner, Task, column, text};

#[derive(Clone, Copy)]
enum Msg {}

struct P;

impl Program for P {
    type State = ();
    type Msg = Msg;
    fn init() {}
    fn update((): &mut (), m: Msg) -> Task<Msg> {
        match m {}
    }
    fn view<'a>((): &'a (), _: &Env) -> impl Children<Msg> + 'a {
        (column((
            text("a"),
            text("b"),
            text("c"),
            text("d"),
            text("e"),
            text("f"),
            text("g"),
            text("h"),
        )),)
    }
}

#[cfg(not(feature = "alloc"))]
#[test]
fn a_tree_too_small_for_the_page_counts_what_it_refused() {
    let mut run = Runner::<P, 6, 4, 0>::new(200, 100);
    let mut r = fusuma_render_vello_cpu::new(200, 100).unwrap();
    run.frame(&mut r).unwrap();
    // In a debug build this is a debug assertion; the release build keeps going and says so here.
    assert!(run.lost().nodes > 0, "{:?}", run.lost());
    assert!(run.lost().any());
}

#[test]
fn a_tree_with_room_loses_nothing() {
    let mut run = Runner::<P, 16, 4, 0>::new(200, 100);
    let mut r = fusuma_render_vello_cpu::new(200, 100).unwrap();
    run.frame(&mut r).unwrap();
    assert!(!run.lost().any());
}

/// With an allocator the tree grows: the same page that did not fit now does, and nothing is lost.
#[cfg(feature = "alloc")]
#[test]
fn a_tree_too_small_for_the_page_grows_instead() {
    let mut run = Runner::<P, 6, 4, 0>::new(200, 100);
    let mut r = fusuma_render_vello_cpu::new(200, 100).unwrap();
    run.frame(&mut r).unwrap();
    assert!(!run.lost().any(), "{:?}", run.lost());
    assert!(run.tree().len() >= 9);
}
