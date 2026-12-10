//! Effects as values. `update` returns a [`Task`]: what should happen next, described, not done. The runtime does it and,
//! where there is an answer, sends it back as a message. The set is closed (a chip has nothing else to offer), small and
//! fixed in size, so a task needs no allocation and a test can read it.

use fusuma_ui::Id;

/// How many effects one task can carry.
pub const TASK_CAP: usize = 4;

/// One effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect<M> {
    /// Send this message at once (after the current one is finished).
    Send(M),
    /// Send this message after this many milliseconds of the app's time.
    After(u32, M),
    /// Give the focus to the node called this.
    Focus(Id),
    /// Scroll the container called this to this many pixels from the top.
    ScrollTo(Id, i32),
    /// Scroll the container called this so the first text in it that reads this is at its top.
    ScrollToText(Id, &'static str),
    /// Show this text in the toast called this, for this many milliseconds once it is in.
    Toast(Id, &'static str, u32),
    /// Hide the toast called this now.
    HideToast(Id),
    /// Start the work the program calls this number (see [`Program::perform`](super::Program::perform)).
    #[cfg(feature = "async")]
    Perform(u16),
    /// Drop the work called this number where it stands.
    #[cfg(feature = "async")]
    Cancel(u16),
}

/// What `update` asks the runtime to do: nothing, or up to [`TASK_CAP`] effects in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Task<M> {
    effects: [Option<Effect<M>>; TASK_CAP],
    len: usize,
}

impl<M: Copy> Task<M> {
    /// Nothing to do.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            effects: [None; TASK_CAP],
            len: 0,
        }
    }

    /// One effect.
    #[must_use]
    pub const fn of(effect: Effect<M>) -> Self {
        let mut t = Self::none();
        t.effects[0] = Some(effect);
        t.len = 1;
        t
    }

    /// Send `message` right after this one.
    #[must_use]
    pub const fn send(message: M) -> Self {
        Self::of(Effect::Send(message))
    }

    /// Send `message` after `ms` milliseconds.
    #[must_use]
    pub const fn after(ms: u32, message: M) -> Self {
        Self::of(Effect::After(ms, message))
    }

    /// Give the focus to the node called `id`.
    #[must_use]
    pub const fn focus(id: Id) -> Self {
        Self::of(Effect::Focus(id))
    }

    /// Scroll the container called `id` to `offset` pixels.
    #[must_use]
    pub const fn scroll_to(id: Id, offset: i32) -> Self {
        Self::of(Effect::ScrollTo(id, offset))
    }

    /// Scroll the container called `id` so the first text in it that reads `text` is at its top: a jump to a part of a page.
    #[must_use]
    pub const fn scroll_to_text(id: Id, text: &'static str) -> Self {
        Self::of(Effect::ScrollToText(id, text))
    }

    /// Show `text` in the toast called `id` for `hold_ms`.
    #[must_use]
    pub const fn toast(id: Id, text: &'static str, hold_ms: u32) -> Self {
        Self::of(Effect::Toast(id, text, hold_ms))
    }

    /// Start the work the program calls `id`: the runner asks [`Program::perform`](super::Program::perform) for its
    /// future, keeps it, and sends the message it ends with. Only the number is in the task, so a task stays small and
    /// `Copy`; what the work needs to know, `perform` reads from the state.
    #[cfg(feature = "async")]
    #[must_use]
    pub const fn perform(id: u16) -> Self {
        Self::of(Effect::Perform(id))
    }

    /// Drop the work called `id` where it stands (its future is dropped, and its message never comes): the person left
    /// the page, or asked for something else. Nothing happens when no such work is going on. To start it again with what
    /// the state says now: `Task::cancel(id).and(Task::perform(id))`.
    #[cfg(feature = "async")]
    #[must_use]
    pub const fn cancel(id: u16) -> Self {
        Self::of(Effect::Cancel(id))
    }

    /// This task, then `other`. Past [`TASK_CAP`] effects a debug build panics (an effect that is asked for and never
    /// happens is a bug, not a choice), and a release build drops the rest; [`Task::is_full`] says when it is at the cap, so
    /// a program that has more to ask sends a message that continues.
    #[must_use]
    pub fn and(mut self, other: Self) -> Self {
        for e in other.effects().copied() {
            if self.len < TASK_CAP {
                self.effects[self.len] = Some(e);
                self.len += 1;
            } else {
                debug_assert!(false, "an effect was lost: a task holds {TASK_CAP}");
                break;
            }
        }
        self
    }

    /// The same task for a parent's message type: every message in it goes through `L`, the way a component's task is
    /// handed to the program that holds the component (see [`Component`](super::Component)).
    #[must_use]
    pub fn lift<L: super::Lift<M, N>, N: Copy>(self) -> Task<N> {
        let mut out = Task::none();
        for e in self.effects().copied() {
            out.effects[out.len] = Some(match e {
                Effect::Send(m) => Effect::Send(L::lift(m)),
                Effect::After(ms, m) => Effect::After(ms, L::lift(m)),
                Effect::Focus(id) => Effect::Focus(id),
                Effect::ScrollTo(id, y) => Effect::ScrollTo(id, y),
                Effect::ScrollToText(id, t) => Effect::ScrollToText(id, t),
                Effect::Toast(id, text, hold) => Effect::Toast(id, text, hold),
                Effect::HideToast(id) => Effect::HideToast(id),
                #[cfg(feature = "async")]
                Effect::Perform(id) => Effect::Perform(id),
                #[cfg(feature = "async")]
                Effect::Cancel(id) => Effect::Cancel(id),
            });
            out.len += 1;
        }
        out
    }

    /// Whether the task is at its cap, so a further `and` drops effects. A program that needs more sends a message that
    /// continues.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.len == TASK_CAP
    }

    /// The effects, in order.
    pub fn effects(&self) -> impl Iterator<Item = &Effect<M>> + '_ {
        self.effects[..self.len].iter().flatten()
    }

    /// Whether there is nothing to do.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        self.len == 0
    }
}

impl<M: Copy> Default for Task<M> {
    fn default() -> Self {
        Self::none()
    }
}

/// How many recipes one subscription can carry.
pub const SUB_CAP: usize = 4;

/// What a program wants to hear about while its state is what it is.
#[derive(Clone, Copy, Debug)]
pub enum Recipe<M> {
    /// A message made from the milliseconds since the last frame, every frame. It keeps frames running: ask for it only
    /// while something is moving.
    Frames(u16, fn(u32) -> M),
    /// This message every so many milliseconds, from when it first appears.
    Every(u16, u32, M),
    /// This message once, so many milliseconds after it first appears (an auto-dismiss). It does not come again while the recipe
    /// stays in the subscription; when the state changes so that the subscription no longer has it, and later has it again, it is
    /// a new start.
    Once(u16, u32, M),
    /// A message made from each key press, or `None` to leave the key to the widgets: a shortcut. A key that gets a message does
    /// not reach the widgets (it is consumed).
    Key(u16, fn(fusuma_ui::Key) -> Option<M>),
    /// A message made from the new size of the window or screen, in pixels, every time it changes.
    Resize(u16, fn(u32, u32) -> M),
}

impl<M> Recipe<M> {
    /// The recipe's identity: the same id in two subscriptions is the same recipe, which the runtime keeps running
    /// instead of starting again.
    #[must_use]
    pub const fn id(&self) -> u16 {
        match self {
            Self::Frames(id, _)
            | Self::Every(id, ..)
            | Self::Once(id, ..)
            | Self::Key(id, _)
            | Self::Resize(id, _) => *id,
        }
    }
}

/// A set of recipes, derived from the state by `subscription` after every `update`. The runtime starts the ones that
/// are new, keeps the ones that are still there and stops the ones that went, so a program says *what it wants now*
/// and never has to remember to cancel.
#[derive(Clone, Copy, Debug)]
pub struct Sub<M> {
    recipes: [Option<Recipe<M>>; SUB_CAP],
    len: usize,
}

impl<M: Copy> Sub<M> {
    /// Nothing to hear: the program sleeps until an input comes.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            recipes: [None; SUB_CAP],
            len: 0,
        }
    }

    /// One recipe.
    #[must_use]
    pub const fn of(recipe: Recipe<M>) -> Self {
        let mut s = Self::none();
        s.recipes[0] = Some(recipe);
        s.len = 1;
        s
    }

    /// `f(dt)` every frame, `id` naming the recipe.
    #[must_use]
    pub const fn frames(id: u16, f: fn(u32) -> M) -> Self {
        Self::of(Recipe::Frames(id, f))
    }

    /// `message` every `ms` milliseconds, `id` naming the recipe.
    #[must_use]
    pub const fn every(id: u16, ms: u32, message: M) -> Self {
        Self::of(Recipe::Every(id, ms, message))
    }

    /// `message` once, `ms` milliseconds after this appears in a subscription, `id` naming the recipe.
    #[must_use]
    pub const fn once(id: u16, ms: u32, message: M) -> Self {
        Self::of(Recipe::Once(id, ms, message))
    }

    /// A shortcut: `f(key)` for every key press; a `Some` is sent and the key is consumed, a `None` leaves it to the widgets.
    #[must_use]
    pub const fn keys(id: u16, f: fn(fusuma_ui::Key) -> Option<M>) -> Self {
        Self::of(Recipe::Key(id, f))
    }

    /// `f(width, height)` every time the screen changes size.
    #[must_use]
    pub const fn resizes(id: u16, f: fn(u32, u32) -> M) -> Self {
        Self::of(Recipe::Resize(id, f))
    }

    /// This subscription and `other`. Past [`SUB_CAP`] recipes a debug build panics and a release build drops the rest.
    #[must_use]
    pub fn and(mut self, other: Self) -> Self {
        for r in other.recipes().copied() {
            if self.len < SUB_CAP {
                self.recipes[self.len] = Some(r);
                self.len += 1;
            } else {
                debug_assert!(false, "a recipe was lost: a subscription holds {SUB_CAP}");
            }
        }
        self
    }

    /// The recipes.
    pub fn recipes(&self) -> impl Iterator<Item = &Recipe<M>> + '_ {
        self.recipes[..self.len].iter().flatten()
    }

    /// Whether there is nothing to hear.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        self.len == 0
    }
}

impl<M: Copy> Default for Sub<M> {
    fn default() -> Self {
        Self::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Msg {
        A,
        B,
        Tick(u32),
    }

    #[test]
    fn a_task_is_a_list_of_effects_in_order_and_none_is_nothing() {
        assert!(Task::<Msg>::none().is_none());
        let t = Task::send(Msg::A)
            .and(Task::after(10, Msg::B))
            .and(Task::focus(Id::new(1)));
        let got: Vec<_> = t.effects().copied().collect();
        assert_eq!(
            got,
            [
                Effect::Send(Msg::A),
                Effect::After(10, Msg::B),
                Effect::Focus(Id::new(1))
            ]
        );
        assert_eq!(Task::<Msg>::none().and(Task::none()), Task::none());
    }

    #[test]
    fn a_task_at_its_cap_says_it_is_full_and_keeps_the_first_ones() {
        let mut t = Task::send(Msg::A);
        for _ in 1..TASK_CAP {
            assert!(!t.is_full());
            t = t.and(Task::send(Msg::B));
        }
        assert_eq!(t.effects().count(), TASK_CAP);
        assert!(t.is_full());
        assert_eq!(
            t.effects().next(),
            Some(&Effect::Send(Msg::A)),
            "the first ones are the ones kept"
        );
    }

    #[test]
    fn a_subscription_is_recipes_with_identities() {
        assert!(Sub::<Msg>::none().is_none());
        let s = Sub::frames(1, Msg::Tick).and(Sub::every(2, 500, Msg::A));
        let ids: Vec<u16> = s.recipes().map(Recipe::id).collect();
        assert_eq!(ids, [1, 2]);
        let mut many = Sub::<Msg>::none();
        for k in 0..SUB_CAP as u16 {
            many = many.and(Sub::every(k, 1, Msg::B));
        }
        assert_eq!(many.recipes().count(), SUB_CAP);
        let Some(Recipe::Frames(_, f)) = s.recipes().next().copied() else {
            panic!()
        };
        assert_eq!(f(16), Msg::Tick(16));
    }

    /// An effect that is asked for and never happens is a bug: a debug build says so at once.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "an effect was lost")]
    fn a_task_past_its_cap_is_loud_in_a_debug_build() {
        let mut t = Task::send(Msg::A);
        for _ in 0..TASK_CAP {
            t = t.and(Task::send(Msg::B));
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "a recipe was lost")]
    fn a_subscription_past_its_cap_is_loud_in_a_debug_build() {
        let mut many = Sub::<Msg>::none();
        for k in 0..=SUB_CAP as u16 {
            many = many.and(Sub::every(k, 1, Msg::B));
        }
    }
}
