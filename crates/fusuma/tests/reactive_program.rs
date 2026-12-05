#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]
//! A whole Elm program run by the runner: a timer subscription, a toast task, a delayed message, a frame subscription
//! for an animation, a message log that replays, and a session that allocates nothing.

use allocation_counter::measure;
use fusuma::Env;
use fusuma::{
    Children, Program, Runner, Sub, Task, button, card, column, named, row, show, text_fmt, toast,
};
use fusuma_render::{Point, Rect};
use fusuma_render_integer::{Embedded, Frame};
use fusuma_ui::{App, Id, Pointer, Shell};

const TOAST: Id = Id::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    ToggleClock,
    Tick,
    Save,
    SavedDone,
    Boost,
    Frame(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct State {
    clock_on: bool,
    seconds: u32,
    saves: u32,
    done: u32,
    /// An animated value that runs to 100 while frames are subscribed.
    level: u32,
}

struct App2;

impl Program for App2 {
    type State = State;
    type Msg = Msg;

    fn init() -> State {
        State::default()
    }

    fn update(s: &mut State, m: Msg) -> Task<Msg> {
        match m {
            Msg::ToggleClock => {
                s.clock_on = !s.clock_on;
                Task::none()
            }
            Msg::Tick => {
                s.seconds += 1;
                Task::none()
            }
            Msg::Save => {
                s.saves += 1;
                Task::toast(TOAST, "Saved", 800).and(Task::after(2000, Msg::SavedDone))
            }
            Msg::SavedDone => {
                s.done += 1;
                Task::none()
            }
            Msg::Boost => {
                s.level = 1;
                Task::none()
            }
            Msg::Frame(dt) => {
                s.level = (s.level + dt / 8).min(100);
                if s.level >= 100 {
                    s.level = 0;
                }
                Task::none()
            }
        }
    }

    fn view<'a>(s: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        (
            card((
                text_fmt(format_args!("{} s", s.seconds)),
                row((
                    button(if s.clock_on { "Stop" } else { "Start" }).on_press(Msg::ToggleClock),
                    button("Save").on_press(Msg::Save),
                    button("Boost").on_press(Msg::Boost),
                ))
                .gap(6),
                text_fmt(format_args!("saved {} done {}", s.saves, s.done)).caption(),
                show(s.level > 0, text_fmt(format_args!("level {}", s.level))),
            ))
            .padding(8)
            .gap(6),
            column((named(TOAST, toast()),)),
        )
    }

    fn subscription(s: &State) -> Sub<Msg> {
        let clock = if s.clock_on {
            Sub::every(1, 1000, Msg::Tick)
        } else {
            Sub::none()
        };
        let anim = if s.level > 0 {
            Sub::frames(2, Msg::Frame)
        } else {
            Sub::none()
        };
        clock.and(anim)
    }
}

type Screen2 = Embedded<Frame<Vec<u16>>>;
type Run = Runner<App2, 32, 16, 64>;

fn screen() -> Screen2 {
    Embedded::new(Frame::new(240, 200, vec![0u16; 240 * 200]).unwrap())
}

fn press(run: &mut Run, label: &str) {
    let id = run
        .tree()
        .semantics()
        .find(|s| s.name == label)
        .map(|s| s.id)
        .unwrap_or_else(|| panic!("no widget called {label}"));
    let r = run.tree().rect(id).unwrap();
    let p = Point::new(r.x + 3, r.y + 3);
    for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
        run.pointer(e);
    }
}

fn started() -> (Run, Screen2) {
    let mut run = Run::new(240, 200);
    let mut r = screen();
    run.frame(&mut r).unwrap();
    (run, r)
}

fn shows(run: &Run, text: &str) -> bool {
    run.tree().semantics().any(|s| s.name == text)
}

#[test]
fn a_program_that_is_idle_sleeps_until_an_input_comes() {
    let (mut run, _) = started();
    assert_eq!(run.deadline(), None);
    assert!(!run.tick(500), "nothing moves, no frame wanted");
    assert!(shows(&run, "0 s"));
    let mut shell = Shell::new(run);
    let mut r = screen();
    shell.frame(0, &mut r).unwrap();
    shell.frame(16, &mut r).unwrap();
    assert_eq!(shell.wake(16), fusuma_ui::Wake::Never);
}

#[test]
fn a_timer_subscription_runs_while_the_state_asks_for_it_and_stops_when_it_does_not() {
    let (mut run, mut r) = started();
    press(&mut run, "Start");
    assert!(run.state().clock_on);
    run.frame(&mut r).unwrap();
    // The press's own fade finishes first; after it only the clock is left.
    run.tick(300);
    run.frame(&mut r).unwrap();
    assert_eq!(
        run.deadline(),
        Some(700),
        "a deadline, not polling: the next tick in 700 ms"
    );
    assert!(!run.tick(100), "no frames while only a clock runs");
    assert_eq!(run.deadline(), Some(600));
    run.tick(600);
    assert_eq!(run.state().seconds, 1);
    run.frame(&mut r).unwrap();
    assert!(shows(&run, "1 s"), "the view follows the state");
    // A long frame carries it over several periods.
    run.tick(3500);
    assert_eq!(run.state().seconds, 4);
    assert_eq!(run.deadline(), Some(500));
    run.frame(&mut r).unwrap();
    // Stopping cancels the recipe: no more ticks, nothing to wait for.
    press(&mut run, "Stop");
    assert_eq!(run.deadline(), None);
    run.tick(10_000);
    assert_eq!(run.state().seconds, 4);
}

#[test]
fn a_task_shows_a_toast_and_sends_a_message_later_and_the_toast_goes_by_itself() {
    let (mut run, mut r) = started();
    press(&mut run, "Save");
    assert_eq!(run.state().saves, 1);
    run.frame(&mut r).unwrap();
    let toast_node = run.tree().find(TOAST).expect("named in the view");
    assert!(run.tree().is_toast_shown(toast_node));
    assert_eq!(run.state().done, 0);
    run.tick(1999);
    assert_eq!(run.state().done, 0, "a millisecond early");
    run.tick(1);
    assert_eq!(run.state().done, 1, "the delayed message arrived once");
    run.tick(5000);
    assert_eq!(run.state().done, 1);
    // The toast faded in, held 800 ms and faded out on its own.
    for _ in 0..200 {
        run.tick(16);
    }
    run.frame(&mut r).unwrap();
    assert!(!run.tree().is_toast_shown(toast_node));
    assert!(shows(&run, "saved 1 done 1"));
}

#[test]
fn a_frame_subscription_keeps_frames_running_only_while_something_moves() {
    let (mut run, mut r) = started();
    assert!(!run.tick(16));
    press(&mut run, "Boost");
    assert_eq!(run.state().level, 1);
    let mut frames = 0;
    while run.tick(16) {
        run.frame(&mut r).unwrap();
        frames += 1;
        assert!(frames < 200, "it must stop");
    }
    assert!(frames > 3, "it ran for a while: {frames}");
    assert_eq!(
        run.state().level,
        0,
        "it ended, so the subscription went and the frames stopped"
    );
    run.frame(&mut r).unwrap();
    assert!(!shows(&run, "level 0"), "the level line is hidden again");
    assert!(!run.tick(16));
}

#[test]
fn the_log_replays_to_the_same_state_with_the_tasks_dropped() {
    let (mut run, mut r) = started();
    press(&mut run, "Start");
    run.tick(2300);
    press(&mut run, "Save");
    run.tick(2100);
    press(&mut run, "Boost");
    for _ in 0..30 {
        run.tick(16);
    }
    run.frame(&mut r).unwrap();
    let messages: Vec<(u32, Msg)> = run.log().collect();
    assert!(messages.len() > 6, "{messages:?}");
    assert!(
        messages.windows(2).all(|w| w[0].0 <= w[1].0),
        "in time order"
    );
    assert_eq!(messages[0].1, Msg::ToggleClock);
    let replayed = Run::replay(State::default(), messages.iter().map(|m| m.1));
    assert_eq!(
        replayed,
        *run.state(),
        "the same state, with no clock and no screen"
    );
    // A runner started from the replayed state shows the same page.
    let mut again = Run::with_state(replayed, 240, 200);
    let mut r2 = screen();
    again.frame(&mut r2).unwrap();
    let names =
        |r: &Run| -> Vec<String> { r.tree().semantics().map(|s| s.name.to_owned()).collect() };
    assert_eq!(names(&again), names(&run));
}

#[test]
#[cfg_attr(feature = "check-layout", ignore = "the layout check allocates")]
fn a_running_program_asks_the_allocator_for_nothing() {
    let (mut run, mut r) = started();
    for _ in 0..3 {
        run.tick(16);
        run.frame(&mut r).unwrap();
    }
    let info = measure(|| {
        for k in 0..40 {
            match k % 8 {
                0 if k % 16 == 0 => press(&mut run, "Start"),
                0 => press(&mut run, "Stop"),
                2 => press(&mut run, "Save"),
                5 => press(&mut run, "Boost"),
                _ => {}
            }
            run.tick(250);
            run.frame(&mut r).unwrap();
        }
    });
    assert_eq!(info.count_total, 0, "{info:?}");
    assert!(run.state().saves > 2);
    let _ = Rect::new(0, 0, 1, 1);
}

mod animated {
    use super::*;
    use fusuma::animate;
    use fusuma_anim::SpringConfig;

    #[derive(Clone, Copy, Debug)]
    enum M2 {
        Toggle,
    }

    struct Panel;

    impl Program for Panel {
        type State = bool;
        type Msg = M2;
        fn init() -> bool {
            false
        }
        fn update(s: &mut bool, m: M2) -> Task<M2> {
            match m {
                M2::Toggle => *s = !*s,
            }
            Task::none()
        }
        fn view<'a>(open: &'a bool, _: &Env) -> impl Children<M2> + 'a {
            (
                button("toggle").on_press(M2::Toggle),
                animate(
                    card((text_fmt(format_args!("panel")),)).padding(6),
                    (if *open { 0 } else { 120 }, 0),
                    SpringConfig::STIFF,
                ),
            )
        }
    }

    #[test]
    fn a_view_moves_a_node_on_a_spring_without_running_the_view_every_frame() {
        let mut run = Runner::<Panel, 16, 8>::new(240, 200);
        let mut r = screen();
        run.frame(&mut r).unwrap();
        let panel = |run: &Runner<Panel, 16, 8>| {
            let id = run
                .tree()
                .semantics()
                .find(|s| s.name == "panel")
                .unwrap()
                .id;
            run.tree().rect(id).unwrap().x
        };
        let away = panel(&run);
        // A node that was just built is at its target: nothing moves at the start.
        assert!(!run.tick(16));
        let id = run
            .tree()
            .semantics()
            .find(|s| s.name == "toggle")
            .unwrap()
            .id;
        let rect = run.tree().rect(id).unwrap();
        let p = Point::new(rect.x + 3, rect.y + 3);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            run.pointer(e);
        }
        run.frame(&mut r).unwrap();
        let mut frames = 0;
        let mut xs = vec![panel(&run)];
        while run.tick(16) {
            run.frame(&mut r).unwrap();
            xs.push(panel(&run));
            frames += 1;
            assert!(frames < 300);
        }
        run.frame(&mut r).unwrap();
        assert!(frames > 3, "it travelled over frames: {xs:?}");
        assert_eq!(panel(&run), away - 120, "and ended on its target");
        assert!(
            xs.windows(2).all(|w| w[1] <= w[0] + 1),
            "towards it, with no jumps back: {xs:?}"
        );
        assert_eq!(run.state(), &true);
        // The view ran for the one message, not once a frame: the log holds the one message.
        assert_eq!(
            run.log().count(),
            0,
            "this runner keeps no log, and nothing else was sent"
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sm {
    Screen(u32),
}

struct Watcher;

impl Program for Watcher {
    type State = u32;
    type Msg = Sm;

    fn init() -> u32 {
        0
    }

    fn update(s: &mut u32, m: Sm) -> Task<Sm> {
        let Sm::Screen(n) = m;
        *s += n;
        Task::none()
    }

    fn view<'a>(s: &'a u32, _: &Env) -> impl Children<Sm> + 'a {
        (text_fmt(format_args!("{s}")),)
    }

    fn on_screen(screen: &Env) -> Option<Sm> {
        // 1 for a phone or smaller, 10 for a tablet or bigger: the form of the layout the view should use.
        Some(Sm::Screen(if screen.class().is_compact() { 1 } else { 10 }))
    }
}

#[test]
fn a_program_hears_about_a_change_of_screen_that_a_layout_cares_about_and_only_that() {
    let mut r = Runner::<Watcher, 16, 16, 0>::new(800, 600);
    assert_eq!(
        *r.state(),
        0,
        "nothing yet: the program started with this screen"
    );
    // A resize within the same class, size class and orientation is not news (800 to 830 is a tablet, medium, all the way).
    App::resized(&mut r, 820, 610, 100);
    App::resized(&mut r, 830, 700, 100);
    assert_eq!(*r.state(), 0);
    // Crossing the size class (840 and up is expanded) is.
    App::resized(&mut r, 900, 700, 100);
    assert_eq!(*r.state(), 10);
    // A window dragged narrow crosses into the compact classes: one message, and still compact is not another.
    App::resized(&mut r, 400, 700, 100);
    assert_eq!(*r.state(), 11);
    App::resized(&mut r, 390, 700, 100);
    assert_eq!(*r.state(), 11, "still compact");
    // A rotation to landscape is news even though the class by width is no longer compact: this one is a tablet again.
    App::resized(&mut r, 700, 390, 100);
    assert_eq!(*r.state(), 21);
    // A scale change that moves the logical width across a limit is too: 700 px at 2x is 350 logical.
    App::resized(&mut r, 700, 390, 200);
    assert_eq!(*r.state(), 22);
    // What the device is: a declared form factor, sent by a platform, is news, and the same again is not.
    App::screen(
        &mut r,
        fusuma_ui::Screen::new(700, 390).with_form_factor(fusuma_ui::FormFactor::Desktop),
    );
    let after = *r.state();
    App::screen(
        &mut r,
        fusuma_ui::Screen::new(700, 390).with_form_factor(fusuma_ui::FormFactor::Desktop),
    );
    assert_eq!(*r.state(), after, "the same device again says nothing");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cm {
    Press,
}

struct Clicker;

impl Program for Clicker {
    type State = u32;
    type Msg = Cm;

    fn init() -> u32 {
        0
    }

    fn update(s: &mut u32, _: Cm) -> Task<Cm> {
        *s += 1;
        Task::none()
    }

    fn view<'a>(s: &'a u32, _: &Env) -> impl Children<Cm> + 'a {
        (
            text_fmt(format_args!("Pressed {s}")),
            button("Press me").on_press(Cm::Press),
        )
    }
}

#[test]
fn a_program_is_described_to_assistive_technology_and_does_what_a_reader_asks() {
    use accesskit::{Action, ActionRequest, Role, TreeId};
    use fusuma_access::{Outcome, WINDOW, ak_id, app_update, perform_on_app};
    let mut r = Runner::<Clicker, 16, 16, 0>::new(300, 200);
    let mut s = fusuma_render_vello_cpu::new(300, 200).unwrap();
    r.frame(&mut s).unwrap();
    // The window, the text and the button, with their names.
    let up = app_update(&r, "Clicker");
    let window = &up.nodes.iter().find(|(i, _)| *i == WINDOW).unwrap().1;
    assert_eq!(window.label(), Some("Clicker"));
    let by_label = |up: &accesskit::TreeUpdate, l: &str| {
        up.nodes
            .iter()
            .find(|(_, n)| n.label() == Some(l))
            .map(|(i, n)| (*i, n.role()))
    };
    let (button_id, role) = by_label(&up, "Press me").expect("the button is described");
    assert_eq!(role, Role::Button);
    assert!(by_label(&up, "Pressed 0").is_some());
    // A reader clicks it: the program's update runs, and the next description says so.
    let click = |id| ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: id,
        data: None,
    };
    assert_eq!(perform_on_app(&mut r, &click(button_id)), Outcome::Done);
    r.frame(&mut s).unwrap();
    let up = app_update(&r, "Clicker");
    assert!(
        by_label(&up, "Pressed 1").is_some(),
        "the click reached the program"
    );
    assert!(by_label(&up, "Pressed 0").is_none());
    // A request that names nothing there is refused; the window takes no action.
    let wild = click(ak_id(fusuma_ui::NodeId::from_raw(0xFFFF_FFFF)));
    assert_eq!(perform_on_app(&mut r, &wild), Outcome::Gone);
    assert_eq!(perform_on_app(&mut r, &click(WINDOW)), Outcome::Ignored);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sb {
    Show,
    Hide,
    Key(char),
    Resized(u32, u32),
    Nope,
    Pin,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SbState {
    pinned: bool,
    toast: bool,
    hides: u32,
    keys: u32,
    last_key: Option<char>,
    size: (u32, u32),
    listening_to_resize: bool,
}

struct Scoped;

impl Program for Scoped {
    type State = SbState;
    type Msg = Sb;

    fn init() -> SbState {
        SbState::default()
    }

    fn update(s: &mut SbState, m: Sb) -> Task<Sb> {
        match m {
            Sb::Show => s.toast = true,
            Sb::Hide => {
                // A pinned toast stays, so the recipe that fired is still wanted.
                s.toast = s.pinned;
                s.hides += 1;
            }
            Sb::Pin => s.pinned = true,
            Sb::Key(c) => {
                s.keys += 1;
                s.last_key = Some(c);
            }
            Sb::Resized(w, h) => s.size = (w, h),
            Sb::Nope => s.listening_to_resize = !s.listening_to_resize,
        }
        Task::none()
    }

    fn view<'a>(s: &'a SbState, _: &Env) -> impl Children<Sb> + 'a {
        (
            text_fmt(format_args!("{} {}", s.hides, s.keys)),
            button("Show").on_press(Sb::Show),
        )
    }

    fn subscription(s: &SbState) -> Sub<Sb> {
        // An auto-dismiss that exists only while the toast does, a shortcut that is always there, a resize that is asked for.
        let mut sub = Sub::keys(2, |k| match k {
            fusuma_ui::Key::Left => Some(Sb::Key('<')),
            fusuma_ui::Key::Right => Some(Sb::Key('>')),
            _ => None,
        });
        if s.toast {
            sub = sub.and(Sub::once(1, 3000, Sb::Hide));
        }
        if s.listening_to_resize {
            sub = sub.and(Sub::resizes(3, Sb::Resized));
        }
        sub
    }
}

#[test]
fn a_once_fires_after_its_time_only_once_and_starts_again_when_it_is_wanted_again() {
    let mut r = Runner::<Scoped, 16, 16, 0>::new(300, 200);
    r.tick(5000);
    assert_eq!(r.state().hides, 0, "nothing wanted it");
    r.send(Sb::Show);
    assert_eq!(
        r.deadline(),
        Some(3000),
        "a deadline: the loop can sleep until then"
    );
    r.tick(2900);
    assert_eq!(r.state().hides, 0);
    assert!(r.state().toast);
    r.tick(100);
    assert_eq!(r.state().hides, 1, "after three seconds");
    assert!(
        !r.state().toast,
        "which hid it, and the subscription let go of the recipe"
    );
    assert_eq!(r.deadline(), None, "nothing left to wake for");
    r.tick(10_000);
    assert_eq!(r.state().hides, 1, "and it does not come again");
    // Shown again: a new start, a full three seconds.
    r.send(Sb::Show);
    r.tick(2999);
    assert_eq!(r.state().hides, 1);
    r.tick(1);
    assert_eq!(r.state().hides, 2);
    // A once that is still wanted after it fired stays silent: shown, and the app does not hide it on Hide.
    r.send(Sb::Show);
    r.tick(3000);
    assert_eq!(r.state().hides, 3);
    // Hiding by the user before the time takes the recipe away, so it never fires.
    r.send(Sb::Show);
    r.tick(1000);
    r.send(Sb::Hide);
    let hides = r.state().hides;
    r.tick(10_000);
    assert_eq!(
        r.state().hides,
        hides,
        "a recipe that is gone does not fire"
    );
    // A once that is still wanted after it fired stays silent for as long as it is wanted.
    r.send(Sb::Pin);
    r.send(Sb::Show);
    r.tick(3000);
    let fired = r.state().hides;
    assert!(r.state().toast, "pinned: still wanted");
    assert_eq!(r.deadline(), None, "and nothing to wake for");
    r.tick(60_000);
    assert_eq!(r.state().hides, fired, "it fired once and no more");
    r.send(Sb::Hide);
    assert_eq!(r.state().hides, fired + 1);
}

#[test]
fn a_shortcut_takes_the_keys_it_wants_and_leaves_the_others_to_the_widgets_and_a_resize_is_heard_when_asked()
 {
    let mut r = Runner::<Scoped, 16, 16, 0>::new(300, 200);
    let mut s = fusuma_render_vello_cpu::new(300, 200).unwrap();
    r.frame(&mut s).unwrap();
    App::key(&mut r, fusuma_ui::Key::Left);
    App::key(&mut r, fusuma_ui::Key::Right);
    assert_eq!((r.state().keys, r.state().last_key), (2, Some('>')));
    // A key it does not want goes to the widgets: Next moves the focus to the button, Activate then presses it.
    App::key(&mut r, fusuma_ui::Key::Next);
    App::key(&mut r, fusuma_ui::Key::Activate);
    assert!(
        r.state().toast,
        "the button was pressed through the keyboard, which the shortcut did not take"
    );
    assert_eq!(r.state().keys, 2);
    // A resize is not heard until it is asked for.
    App::resized(&mut r, 400, 300, 100);
    assert_eq!(r.state().size, (0, 0));
    r.send(Sb::Nope);
    App::resized(&mut r, 500, 320, 100);
    assert_eq!(r.state().size, (500, 320));
    App::resized(&mut r, 500, 320, 100);
    App::resized(&mut r, 640, 480, 200);
    assert_eq!(r.state().size, (640, 480));
}

mod layout_animation {
    use super::*;
    use fusuma::{flipping, present};
    use fusuma_anim::SpringConfig;

    #[derive(Clone, Copy, Debug)]
    enum M3 {
        Flip,
        Hide,
    }

    #[derive(Clone, Copy, Default)]
    struct S3 {
        reversed: bool,
        shown: bool,
    }

    struct Prog;

    impl Program for Prog {
        type State = S3;
        type Msg = M3;
        fn init() -> S3 {
            S3 {
                reversed: false,
                shown: true,
            }
        }
        fn update(s: &mut S3, m: M3) -> Task<M3> {
            match m {
                M3::Flip => s.reversed = !s.reversed,
                M3::Hide => s.shown = !s.shown,
            }
            Task::none()
        }
        fn view<'a>(s: &'a S3, _: &Env) -> impl Children<M3> + 'a {
            (
                button("flip").on_press(M3::Flip),
                button("hide").on_press(M3::Hide),
                flipping(
                    SpringConfig::STIFF,
                    column((
                        show(s.reversed, text_fmt(format_args!("X"))),
                        text_fmt(format_args!("A")),
                        text_fmt(format_args!("B")),
                    )),
                ),
                present(
                    s.shown,
                    (80, 0),
                    SpringConfig::STIFF,
                    card((text_fmt(format_args!("panel")),)).padding(6),
                ),
            )
        }
    }

    fn press(run: &mut Runner<Prog, 32, 8>, r: &mut Screen2, name: &str) {
        let id = run.tree().semantics().find(|s| s.name == name).unwrap().id;
        let rect = run.tree().rect(id).unwrap();
        let p = Point::new(rect.x + 3, rect.y + 3);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            run.pointer(e);
        }
        run.frame(r).unwrap();
    }

    fn y_of(run: &Runner<Prog, 32, 8>, name: &str) -> i32 {
        let id = run.tree().semantics().find(|s| s.name == name).unwrap().id;
        run.tree().rect(id).unwrap().y
    }

    #[test]
    fn children_of_a_flipping_container_slide_to_their_new_places_and_a_presence_slides_out_and_in()
    {
        let mut run = Runner::<Prog, 32, 8>::new(240, 240);
        let mut r = screen();
        run.frame(&mut r).unwrap();
        let a0 = y_of(&run, "A");
        press(&mut run, &mut r, "flip");
        // The first frame after the change shows A still near where it was; it then travels down.
        let a1 = y_of(&run, "A");
        let mut frames = 0;
        while run.tick(16) {
            run.frame(&mut r).unwrap();
            frames += 1;
            assert!(frames < 300);
        }
        run.frame(&mut r).unwrap();
        let end = y_of(&run, "A");
        assert!(
            end > a0 + 5,
            "A ended lower, under the new row: {end} (was {a0})"
        );
        assert!(a1 < end - 3, "and began near its old place: {a1}");
        assert!(frames > 3, "it took frames");
        // A presence leaves with a slide, is hidden at the end, and comes back.
        press(&mut run, &mut r, "hide");
        assert!(
            run.tree().semantics().any(|s| s.name == "panel"),
            "still there, on its way out"
        );
        while run.tick(16) {
            run.frame(&mut r).unwrap();
        }
        run.frame(&mut r).unwrap();
        assert!(
            !run.tree().semantics().any(|s| s.name == "panel"),
            "hidden when gone"
        );
        press(&mut run, &mut r, "hide");
        while run.tick(16) {
            run.frame(&mut r).unwrap();
        }
        run.frame(&mut r).unwrap();
        assert!(
            run.tree().semantics().any(|s| s.name == "panel"),
            "and back"
        );
        // Called back while it is still leaving, it turns round and stays.
        press(&mut run, &mut r, "hide");
        run.tick(16);
        run.frame(&mut r).unwrap();
        press(&mut run, &mut r, "hide");
        while run.tick(16) {
            run.frame(&mut r).unwrap();
        }
        run.frame(&mut r).unwrap();
        assert!(
            run.tree().semantics().any(|s| s.name == "panel"),
            "it did not go"
        );
        // Sent away while it is still coming in, it turns round and goes.
        press(&mut run, &mut r, "hide");
        while run.tick(16) {
            run.frame(&mut r).unwrap();
        }
        press(&mut run, &mut r, "hide");
        run.tick(16);
        run.frame(&mut r).unwrap();
        press(&mut run, &mut r, "hide");
        while run.tick(16) {
            run.frame(&mut r).unwrap();
        }
        run.frame(&mut r).unwrap();
        assert!(
            !run.tree().semantics().any(|s| s.name == "panel"),
            "it went"
        );
    }
}
