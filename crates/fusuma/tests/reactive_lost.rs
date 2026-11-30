#![allow(clippy::unwrap_used, clippy::expect_used)]
//! An Elm program is told every message it is sent. When the runner has no room for one it says so: a debug build stops, and
//! a release build counts it where a test or a simulator can read it.

use fusuma::Env;
use fusuma::{Children, Lost, Program, Runner, TIMERS, Task, button};
use fusuma_ui::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Burst,
    Later,
}

struct Bursty;

impl Program for Bursty {
    type State = u32;
    type Msg = Msg;

    fn init() -> u32 {
        0
    }

    fn update(s: &mut u32, m: Msg) -> Task<Msg> {
        match m {
            // Four delayed messages at once: two bursts fill the eight timers.
            Msg::Burst => (0..4).fold(Task::none(), |t, k| t.and(Task::after(100 + k, Msg::Later))),
            Msg::Later => {
                *s += 1;
                Task::none()
            }
        }
    }

    fn view<'a>(_: &'a u32, _: &Env) -> impl Children<Msg> + 'a {
        (button("go").on_press(Msg::Burst),)
    }
}

type Run = Runner<Bursty, 16, 8, 0>;

#[test]
fn a_program_that_fits_loses_nothing_and_every_message_arrives() {
    let mut run = Run::new(100, 100);
    run.send(Msg::Burst);
    run.send(Msg::Burst);
    assert_eq!(run.lost(), Lost::default());
    assert!(!run.lost().any());
    run.tick(1000);
    assert_eq!(*run.state(), 8, "all eight delayed messages came");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a delayed message was lost")]
fn a_debug_build_stops_at_the_first_message_that_has_no_room() {
    let mut run = Run::new(100, 100);
    for _ in 0..=TIMERS / 4 {
        run.send(Msg::Burst);
    }
}

#[cfg(not(debug_assertions))]
#[test]
fn a_release_build_counts_what_it_could_not_keep() {
    let mut run = Run::new(100, 100);
    for _ in 0..=TIMERS / 4 {
        run.send(Msg::Burst);
    }
    assert_eq!(run.lost().timers, 4);
    assert!(run.lost().any());
}
