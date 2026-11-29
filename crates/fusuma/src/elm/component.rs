//! Components: a piece of state, its messages, its `update` and its `view`, written once and placed in a program as many
//! times as it is wanted, with no closures and no allocation.
//!
//! In Elm a parent wraps a child's messages with `Html.map Left`. Here a message is `Copy` data and a handler is a plain
//! `fn` pointer, so there is nothing to capture; the wrapping is done by a *type* instead. A [`Lift`] is a type with no
//! value that says how a child's message becomes the parent's (`Msg::Left(child_msg)`). A component's view takes the
//! lift as a type parameter, so two counters on one page are two lifts (`Left`, `Right`), and a component inside a
//! component is a [`Then`] of two lifts. A non-capturing closure that names the lift still coerces to the `fn` pointer a
//! handler is, so `|on| L::lift(Counter::Toggled(on))` is a handler like any other.
//!
//! ```
//! use fusuma::{Component, Lift, Screen, Task, View, button, column, lift, text_fmt};
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq)]
//! enum Step { Up }
//!
//! struct Counter;
//! impl Component for Counter {
//!     type State = i32;
//!     type Msg = Step;
//!     fn update(n: &mut i32, Step::Up: Step) -> Task<Step> { *n += 1; Task::none() }
//!     fn view<'a, M: Copy + 'a, L: Lift<Step, M>>(n: &'a i32, _: &Screen) -> impl View<M> + 'a {
//!         column((text_fmt(format_args!("{n}")), button("+").on_press(L::lift(Step::Up))))
//!     }
//! }
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq)]
//! enum Msg { Left(Step), Right(Step) }
//! lift!(Left: Step => Msg = Msg::Left);
//! lift!(Right: Step => Msg = Msg::Right, slot = 1);
//!
//! let mut left = 0;
//! let task: Task<Msg> = Counter::update(&mut left, Step::Up).lift::<Left, _>();
//! assert!(task.is_none() && left == 1);
//! ```

use core::marker::PhantomData;

use fusuma_ui::Screen;

use super::{Sub, Task, View};

/// How a child's message `C` becomes a parent's message `M`. Implemented by a type with no value (made by the `lift!` macro), so
/// a view can name it as a type parameter and call it from a handler that captures nothing.
pub trait Lift<C, M> {
    /// Which place this is among the components of a program (0 for the first). A component that subscribes
    /// ([`Component::subscription`]) adds it to the ids of its recipes, because the runtime takes two recipes with one id
    /// for one recipe: two counters on a page would otherwise share a clock.
    const SLOT: u16 = 0;

    /// The parent's message for the child's.
    fn lift(message: C) -> M;
}

/// The lift of a program's own message: the identity, for a component that is the whole program.
#[derive(Clone, Copy, Debug, Default)]
pub struct Here;

impl<M> Lift<M, M> for Here {
    fn lift(message: M) -> M {
        message
    }
}

/// Two lifts one after the other: `A` takes the message `C` of a component to the message `N` of the component that holds
/// it, and `B` takes that to the `M` of the program. It is how a component inside a component reaches the program.
#[derive(Clone, Copy, Debug, Default)]
pub struct Then<A, B, N>(PhantomData<(A, B, N)>);

impl<C, N, M, A: Lift<C, N>, B: Lift<N, M>> Lift<C, M> for Then<A, B, N> {
    const SLOT: u16 = B::SLOT.wrapping_mul(16).wrapping_add(A::SLOT);

    fn lift(message: C) -> M {
        B::lift(A::lift(message))
    }
}

/// Defines a lift: `lift!(Left: CounterMsg => Msg = Msg::Left)` makes the type `Left`, which takes a `CounterMsg` to a `Msg` with
/// `Msg::Left` (any function from the child's message to the parent's will do in place of the variant). `, slot = 1` gives it
/// a place among the components of a program, for the ids of their subscriptions (see [`Lift::SLOT`]).
#[macro_export]
macro_rules! lift {
    ($(#[$meta:meta])* $vis:vis $name:ident : $child:ty => $parent:ty = $with:expr $(, slot = $slot:expr)?) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default)]
        $vis struct $name;

        impl $crate::Lift<$child, $parent> for $name {
            const SLOT: u16 = 0 $(+ $slot)?;

            fn lift(message: $child) -> $parent {
                ($with)(message)
            }
        }
    };
}

/// A piece of a program that has its own state and messages, and can be placed anywhere a lift reaches the program's
/// message from.
pub trait Component {
    /// What the component knows.
    type State;
    /// What can happen in it.
    type Msg: Copy;

    /// The one place the component's state changes, as in a [`Program`](super::Program). What it asks for comes back as
    /// the component's own messages; the parent turns the task into its own with [`Task::lift`].
    fn update(state: &mut Self::State, msg: Self::Msg) -> Task<Self::Msg>;

    /// The component's part of the page: one view, with a node of its own as root. `L` takes its messages to the program's, `M`: every handler is made with it.
    fn view<'a, M: Copy + 'a, L: Lift<Self::Msg, M>>(
        state: &'a Self::State,
        screen: &Screen,
    ) -> impl View<M> + 'a;

    /// What the component wants to hear while its state is this. Nothing by default.
    fn subscription<M: Copy, L: Lift<Self::Msg, M>>(state: &Self::State) -> Sub<M> {
        let _ = state;
        Sub::none()
    }
}
