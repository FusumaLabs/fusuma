#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]
//! Components: one counter written once, placed twice in a pair, and the pair placed twice in a program. Each place keeps
//! its own state, a handler that carries a value (a checkbox) and a task (a delayed message) both find their way
//! up through the lifts, and two instances do not share a subscription.

use fusuma::{
    Component, Here, Lift, Program, Runner, Sub, Task, Then, View, button, card, checkbox, column,
    lift, row, text_fmt,
};
use fusuma_render::Point;
use fusuma_ui::{App, Pointer, Screen};

// --- the leaf: a counter ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Up,
    Loud(bool),
    /// Counts up again after a pause: a task whose message has to be lifted.
    Echo,
    Tick,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Count {
    n: u32,
    loud: bool,
}

struct Counter;

impl Component for Counter {
    type State = Count;
    type Msg = Step;

    fn update(s: &mut Count, m: Step) -> Task<Step> {
        match m {
            Step::Up => s.n += 1,
            Step::Loud(on) => s.loud = on,
            Step::Echo => return Task::after(500, Step::Up),
            Step::Tick => s.n += 100,
        }
        Task::none()
    }

    fn view<'a, M: Copy + 'a, L: Lift<Step, M>>(s: &'a Count, _: &Screen) -> impl View<M> + 'a {
        card((
            text_fmt(format_args!("n={}{}", s.n, if s.loud { "!" } else { "" })),
            row((
                button("+").on_press(L::lift(Step::Up)),
                button("echo").on_press(L::lift(Step::Echo)),
            ))
            .gap(4),
            // A handler that carries a value: a function pointer made of a closure that names the lift.
            checkbox("loud", s.loud).on_toggle(|on| L::lift(Step::Loud(on))),
        ))
        .gap(4)
    }

    fn subscription<M: Copy, L: Lift<Step, M>>(s: &Count) -> Sub<M> {
        if s.loud {
            // One id for each place, or the two clocks would be one.
            Sub::every(100 + L::SLOT, 1000, L::lift(Step::Tick))
        } else {
            Sub::none()
        }
    }
}

// --- a component of components ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PairMsg {
    Left(Step),
    Right(Step),
}

lift!(Left: Step => PairMsg = PairMsg::Left);
lift!(Right: Step => PairMsg = PairMsg::Right, slot = 1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Two {
    left: Count,
    right: Count,
}

struct Pair;

impl Component for Pair {
    type State = Two;
    type Msg = PairMsg;

    fn update(s: &mut Two, m: PairMsg) -> Task<PairMsg> {
        match m {
            PairMsg::Left(m) => Counter::update(&mut s.left, m).lift::<Left, _>(),
            PairMsg::Right(m) => Counter::update(&mut s.right, m).lift::<Right, _>(),
        }
    }

    fn view<'a, M: Copy + 'a, L: Lift<PairMsg, M>>(
        s: &'a Two,
        screen: &Screen,
    ) -> impl View<M> + 'a {
        let l = screen;
        column((
            Counter::view::<M, Then<Left, L, PairMsg>>(&s.left, l),
            Counter::view::<M, Then<Right, L, PairMsg>>(&s.right, l),
        ))
        .gap(4)
    }

    fn subscription<M: Copy, L: Lift<PairMsg, M>>(s: &Two) -> Sub<M> {
        Counter::subscription::<M, Then<Left, L, PairMsg>>(&s.left)
            .and(Counter::subscription::<M, Then<Right, L, PairMsg>>(
                &s.right,
            ))
    }
}

// --- the program ------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    A(PairMsg),
    B(PairMsg),
}

lift!(A: PairMsg => Msg = Msg::A);
lift!(B: PairMsg => Msg = Msg::B, slot = 1);

struct Outer;

impl Program for Outer {
    type State = (Two, Two);
    type Msg = Msg;

    fn init() -> Self::State {
        (Two::default(), Two::default())
    }

    fn update(s: &mut Self::State, m: Msg) -> Task<Msg> {
        match m {
            Msg::A(m) => Pair::update(&mut s.0, m).lift::<A, _>(),
            Msg::B(m) => Pair::update(&mut s.1, m).lift::<B, _>(),
        }
    }

    fn view<'a>(s: &'a Self::State, screen: &Screen) -> impl fusuma::Children<Msg> + 'a {
        (
            Pair::view::<Msg, A>(&s.0, screen),
            Pair::view::<Msg, B>(&s.1, screen),
        )
    }

    fn subscription(s: &Self::State) -> Sub<Msg> {
        Pair::subscription::<Msg, A>(&s.0).and(Pair::subscription::<Msg, B>(&s.1))
    }
}

type Run = Runner<Outer, 64, 32, 16>;

/// Presses the `nth` widget called `label` in the order the page has them.
fn press(run: &mut Run, label: &str, nth: usize) {
    let id = run
        .tree()
        .semantics()
        .filter(|s| s.name == label)
        .nth(nth)
        .map(|s| s.id)
        .unwrap_or_else(|| panic!("no {nth}th widget called {label}"));
    let r = run.tree().rect(id).unwrap();
    let p = Point::new(r.x + 3, r.y + 3);
    for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
        run.pointer(e);
    }
}

fn started() -> Run {
    let mut run = Run::new(240, 600);
    let mut r = fusuma_render_integer::Embedded::new(
        fusuma_render_integer::Frame::new(240, 600, vec![0u16; 240 * 600]).unwrap(),
    );
    run.frame(&mut r).unwrap();
    run
}

#[test]
fn a_component_placed_four_times_keeps_four_states() {
    let mut run = started();
    // The four "+" buttons are, in page order: A.left, A.right, B.left, B.right.
    press(&mut run, "+", 0);
    press(&mut run, "+", 2);
    press(&mut run, "+", 2);
    press(&mut run, "+", 3);
    let (a, b) = run.state();
    assert_eq!((a.left.n, a.right.n), (1, 0));
    assert_eq!((b.left.n, b.right.n), (2, 1));
}

#[test]
fn a_value_and_a_task_come_up_through_every_lift() {
    let mut run = started();
    // A checkbox's value: the closure that names the lift is the handler.
    press(&mut run, "loud", 3);
    assert!(run.state().1.right.loud && !run.state().1.left.loud && !run.state().0.right.loud);
    // A delayed message of a component arrives at the same place it came from.
    press(&mut run, "echo", 1);
    assert_eq!(run.state().0.right.n, 0, "not yet");
    run.tick(499);
    assert_eq!(run.state().0.right.n, 0, "a millisecond early");
    run.tick(1);
    assert_eq!(run.state().0.right.n, 1, "the lifted message found A.right");
    assert_eq!(run.state().1.right.n, 0);
}

#[test]
fn two_instances_have_two_clocks_and_not_one() {
    let mut run = started();
    press(&mut run, "loud", 0);
    press(&mut run, "loud", 3);
    // Both are loud: each place has its own recipe id, so each fires once a second.
    run.tick(1000);
    let (a, b) = run.state();
    assert_eq!(a.left.n, 100, "A.left ticked");
    assert_eq!(b.right.n, 100, "B.right ticked");
    assert_eq!((a.right.n, b.left.n), (0, 0));
    // One goes quiet: only its clock stops.
    press(&mut run, "loud", 0);
    run.tick(1000);
    let (a, b) = run.state();
    assert_eq!(a.left.n, 100, "stopped");
    assert_eq!(b.right.n, 200, "still going");
}

#[test]
fn the_slot_of_a_lift_inside_a_lift_tells_the_places_apart() {
    type Deep = Then<Right, B, PairMsg>;
    assert_eq!(<Left as Lift<Step, PairMsg>>::SLOT, 0);
    assert_eq!(<Right as Lift<Step, PairMsg>>::SLOT, 1);
    assert_eq!(<Deep as Lift<Step, Msg>>::SLOT, 17, "B.right: 1 * 16 + 1");
    assert_eq!(<Then<Left, A, PairMsg> as Lift<Step, Msg>>::SLOT, 0);
    assert_eq!(<Here as Lift<Msg, Msg>>::SLOT, 0);
    assert_eq!(
        <Then<Left, Here, PairMsg> as Lift<Step, PairMsg>>::lift(Step::Up),
        PairMsg::Left(Step::Up)
    );
}
