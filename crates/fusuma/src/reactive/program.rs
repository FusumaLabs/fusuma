//! A program: the Elm architecture as one type a platform can run. You write `State`, `Msg`, `update`, `view` and
//! `subscription`; [`Runner`] owns the tree and does the rest, and is an [`App`], so it runs wherever a showcase does:
//! a window, a browser, a terminal, a board.

use fusuma_render::{Rect, Renderer};
use fusuma_ui::{App, Edit, Key, NodeId, Palette, Pointer, Screen, Shape, Style, Theme, Tree};

use super::{Children, Effect, Env, Host, Locale, Recipe, Sub, Task};

/// How many timers (`Task::after`) can be waiting at once.
pub const TIMERS: usize = 8;
/// How many messages can be waiting to be handled at once (a message that sends more than this many is cut off).
pub const QUEUE: usize = 16;

/// What a [`Runner`] had no room for. An Elm program is told every message it is sent, so each of these is a bug in the
/// capacities (`QUEUE`, `TIMERS`, `SUB_CAP`, the `K` of the runner), not a normal event: a debug build stops at the first one,
/// and a release build keeps going and counts, so a test or a simulator can show the number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    /// Messages that found the queue full ([`QUEUE`]).
    pub messages: u32,
    /// Delayed messages that found every timer busy ([`TIMERS`]).
    pub timers: u32,
    /// Recipes of a subscription that found every place busy ([`SUB_CAP`](super::SUB_CAP)).
    pub recipes: u32,
    /// Handlers of widgets that found the table full (`K`): a widget that then answers nothing.
    pub handlers: u32,
    /// Nodes the tree had no room for (`N`): widgets missing from the page.
    pub nodes: u32,
    /// Work that found every place busy ([`JOBS`](super::JOBS), with the `async` feature): it was not started.
    pub jobs: u32,
}

impl Lost {
    /// Whether anything was lost.
    #[must_use]
    pub const fn any(&self) -> bool {
        self.messages | self.timers | self.recipes | self.handlers | self.nodes | self.jobs != 0
    }
}

/// An Elm program.
pub trait Program {
    /// Everything the program knows.
    type State: 'static;
    /// What can happen: small, and `Copy`, so a task and a subscription can hold it and a log can keep it. A value that
    /// comes with an event (a slider's position, the text of a field) is made by a `fn(..) -> Msg`, such as a variant.
    type Msg: Copy;

    /// The state to start from.
    fn init() -> Self::State;

    /// The one place the state changes. Returns what should happen next.
    fn update(state: &mut Self::State, msg: Self::Msg) -> Task<Self::Msg>;

    /// The screen for this state: the children of the page's root column. `env` is what the view is made for besides the
    /// state: the size, scale, shape and class of the display (`env.width`, `env.class()`), the text-size setting and the
    /// language (`env.t(key)`), so the layout and the words can change with them. When any of them changes the view is made
    /// again.
    fn view<'a>(state: &'a Self::State, env: &Env) -> impl Children<Self::Msg> + 'a;

    /// Named starting states: a place to begin a demo, a screenshot or a test from (`Runner::from_preset`). None by
    /// default.
    fn presets() -> &'static [Preset<Self::State>] {
        &[]
    }

    /// The program's own theme for this state, or `None` (the default) for the runner's: the palette and the appearance the
    /// platform set, at the person's text size and the display's scale. A program that keeps its colours, its sizes or its
    /// design in its state (a theme switcher, a setting) returns the whole theme here, and it is used as it is: the text
    /// size, the scale and the motion are the program's to apply (`env.text_scale`, `env.scale()`, `env.motion()`). It is
    /// asked again whenever the state or the environment changes.
    fn theme(state: &Self::State, env: &Env) -> Option<Theme> {
        let _ = (state, env);
        None
    }

    /// A message for a change of the screen, or `None` (the default). It is asked when the device or its window changes in a way a
    /// layout cares about: the form factor, the layout class, the size class or the orientation (a rotation, a window dragged
    /// narrow, a monitor with another scale). Not for every pixel of a resize. The first screen the platform sends counts as a
    /// change from the one the program started with.
    fn on_screen(env: &Env) -> Option<Self::Msg> {
        let _ = env;
        None
    }

    /// The work called `id`, asked for by [`Task::perform`]: a future that ends with a message, made from what the state
    /// says now (the address to ask, the page to load). It may not borrow the state, so it takes a copy of what it needs.
    /// A program that returns `Task::perform` has to write this.
    ///
    /// ```
    /// # use fusuma::{work, Inbox, Work};
    /// # #[derive(Clone, Copy)] enum Msg { Loaded }
    /// # struct State { page: u32, answer: Inbox<String> }
    /// # async fn fetch(page: u32) -> String { format!("page {page}") }
    /// fn perform(state: &State, _id: u16) -> Work<Msg> {
    ///     let (page, answer) = (state.page, state.answer.clone());
    ///     work(async move {
    ///         answer.put(fetch(page).await);
    ///         Msg::Loaded
    ///     })
    /// }
    /// ```
    ///
    /// # Panics
    /// The default does: work was asked for and none is written.
    #[cfg(feature = "async")]
    fn perform(state: &Self::State, id: u16) -> super::Work<Self::Msg> {
        let _ = state;
        panic!("Task::perform({id}) was returned, and the program has no `perform`")
    }

    /// What the program wants to hear while its state is this. Nothing by default: the program sleeps until an input
    /// comes.
    fn subscription(state: &Self::State) -> Sub<Self::Msg> {
        let _ = state;
        Sub::none()
    }
}

/// A named starting state.
#[derive(Debug)]
pub struct Preset<S> {
    /// What it is called (in an address, a script, a test).
    pub name: &'static str,
    /// Makes the state.
    pub state: fn() -> S,
}

/// A recipe that is running.
#[derive(Clone, Copy, Debug)]
struct Active<M> {
    recipe: Recipe<M>,
    /// Milliseconds until an `Every` fires again, or a `Once` fires.
    left: u32,
    /// A `Once` that has fired: it stays so, and silent, for as long as it is wanted.
    spent: bool,
}

/// A timer started by `Task::after`.
#[derive(Clone, Copy, Debug)]
struct Timer<M> {
    left: u32,
    msg: M,
}

/// Runs a [`Program`] on a tree of `N` nodes with room for `K` message handlers, remembering the last `L` messages.
#[derive(Debug)]
pub struct Runner<P: Program, const N: usize, const K: usize, const L: usize = 0> {
    state: P::State,
    tree: Tree<N>,
    host: Host<P::Msg, K>,
    root: NodeId,
    theme: Theme,
    /// The theme before the person's text size and the display's scale are applied.
    base: Theme,
    dark: bool,
    /// The palette asked for, if any: its colours for the dark or the light appearance.
    palette: Option<Palette>,
    /// A whole theme set by the program: it wins over the palette and the appearance.
    chosen: Option<Theme>,
    /// A host's density choice, when it has sent one.
    density: Option<fusuma_ui::Density>,
    screen: Screen,
    text_scale: u16,
    locale: Locale,
    timers: [Option<Timer<P::Msg>>; TIMERS],
    active: [Option<Active<P::Msg>>; super::SUB_CAP],
    queue: [Option<P::Msg>; QUEUE],
    queued: usize,
    /// The view has to be made again (a message was handled, or the screen changed).
    dirty: bool,
    /// The app's own clock, in milliseconds.
    now: u32,
    log: [Option<(u32, P::Msg)>; L],
    logged: usize,
    /// What did not fit, so far.
    lost: Lost,
    /// The work going on.
    #[cfg(feature = "async")]
    jobs: super::work::Jobs<P::Msg>,
}

impl<P: Program, const N: usize, const K: usize, const L: usize> Runner<P, N, K, L> {
    /// The program on a screen of `width` x `height` pixels.
    ///
    /// # Panics
    /// If `N` is too small for even the root node.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self::with_state(P::init(), width, height)
    }
}

impl<P: Program, const N: usize, const K: usize, const L: usize> Runner<P, N, K, L> {
    /// The program started from the preset called `name` (see [`Program::presets`]), or `None` if there is none.
    #[must_use]
    pub fn from_preset(name: &str, width: u32, height: u32) -> Option<Self> {
        let preset = P::presets().iter().find(|p| p.name == name)?;
        Some(Self::with_state((preset.state)(), width, height))
    }

    /// The program, starting from `state` (a preset, or a state a log replayed to).
    ///
    /// # Panics
    /// If `N` is too small for even the root node.
    #[must_use]
    pub fn with_state(state: P::State, width: u32, height: u32) -> Self {
        let mut tree = Tree::new();
        let root = tree
            .column(None, Style::DEFAULT)
            .expect("a tree has room for its root");
        let mut r = Self {
            state,
            tree,
            host: Host::new(),
            root,
            theme: Theme::DARK,
            base: Theme::DARK,
            dark: true,
            palette: None,
            chosen: None,
            density: None,
            screen: Screen::new(width, height),
            text_scale: 100,
            locale: Locale::NONE,
            timers: [None; TIMERS],
            active: [None; super::SUB_CAP],
            queue: [None; QUEUE],
            queued: 0,
            dirty: true,
            now: 0,
            log: [None; L],
            logged: 0,
            lost: Lost::default(),
            #[cfg(feature = "async")]
            jobs: super::work::Jobs::new(),
        };
        r.refresh_subscriptions();
        r.theme_of_state();
        r
    }

    /// The tree, to drive by hand what the program does not: a test that moves the focus or scrolls, a host that sets the
    /// reading direction. What the view describes is put back at the next pass.
    pub const fn tree_mut(&mut self) -> &mut Tree<N> {
        &mut self.tree
    }

    /// The theme in use.
    #[must_use]
    pub const fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Makes the tree match the state now, when anything changed, and not at the next frame: for a host or a test that
    /// looks at the tree right after an input.
    pub fn settle(&mut self) {
        self.refresh_virtual();
        self.sync();
    }

    /// Lays the widgets of the tree as it is out without drawing (call [`settle`](Self::settle) first after a change), so
    /// a pointer event finds them where they will be drawn. [`App::frame`] does both.
    pub fn layout<Me: fusuma_render::Measure>(&mut self, measure: &Me) {
        let bounds = self.screen.bounds();
        self.tree.update(measure, &self.theme, bounds);
    }

    /// Lays out and draws what changed in the tree as it is: [`App::frame`] without [`settle`](Self::settle) before it.
    ///
    /// For an app that wraps its runner in a type of its own, in a crate of its own: what is generic over the renderer is
    /// compiled in the crate of the host, for each renderer, and with [`App::frame`] the code of every view would be
    /// compiled there a second time. The wrapper calls `settle` in a function that is not generic, then this.
    ///
    /// # Errors
    /// The renderer's error.
    pub fn paint<R: Renderer>(&mut self, renderer: &mut R) -> Result<Option<Rect>, R::Error> {
        let bounds = self.screen.bounds();
        self.tree.update(renderer, &self.theme, bounds);
        self.tree.paint_frame(renderer, &self.theme, bounds)
    }

    /// For a text UI, where the screen is counted in character cells: lays the tree as it is out in cells and draws the
    /// page, the dialogs and the toasts into `sink`. Call [`App::tick`] and [`settle`](Self::settle) first.
    pub fn paint_cells<S: fusuma_ui::CellSink>(
        &mut self,
        sink: &mut S,
        cells: &fusuma_ui::CellTheme,
    ) {
        let bounds = self.screen.bounds();
        self.tree
            .update(&fusuma_ui::CellMeasure, &self.theme, bounds);
        self.tree.paint_cells(sink, &self.theme, cells);
    }

    /// The program's state.
    #[must_use]
    pub const fn state(&self) -> &P::State {
        &self.state
    }

    /// The tree, to read (a test, a debugger, the semantic tree).
    #[must_use]
    pub const fn tree(&self) -> &Tree<N> {
        &self.tree
    }

    /// Gives the keyboard focus to `node`, as a user tabbing to it would: for a simulator or an assistive tool that
    /// activates a widget by keyboard. Returns whether it could take the focus. This is the only way in that is not an input
    /// event or a message: the tree is not handed out to be changed, so what is on screen is always what the views say.
    pub fn focus_node(&mut self, node: NodeId) -> bool {
        self.tree.focus(node)
    }

    /// What the runner had no room for, so far: all zeros for a program whose capacities are big enough.
    #[must_use]
    pub const fn lost(&self) -> Lost {
        self.lost
    }

    /// How many pieces of work are going on (started by [`Task::perform`] and not yet ended).
    #[cfg(feature = "async")]
    #[must_use]
    pub fn working(&self) -> usize {
        self.jobs.len()
    }

    /// The program's clock, in milliseconds since it started.
    #[must_use]
    pub const fn now(&self) -> u32 {
        self.now
    }

    /// The screen the view is made for.
    #[must_use]
    pub const fn screen(&self) -> &Screen {
        &self.screen
    }

    /// What the view is made for: the screen, the text-size setting and the language.
    #[must_use]
    pub const fn env(&self) -> Env {
        Env {
            screen: self.screen,
            text_scale: self.text_scale,
            locale: self.locale,
            dark: self.dark,
        }
    }

    /// Whether the dark appearance is on.
    #[must_use]
    pub const fn is_dark(&self) -> bool {
        self.dark
    }

    /// Switches to the dark (`true`) or the light appearance: the palette's colours for it, or the plain dark or light
    /// theme. The tree is painted again and the view is made again (it may choose a picture by `env.dark`). Nothing
    /// happens when it is already so. A theme set by [`set_theme`](Self::set_theme) has its own colours and stays.
    pub fn set_dark(&mut self, dark: bool) {
        if self.dark != dark {
            self.dark = dark;
            self.rebase();
            self.dirty = true;
        }
    }

    /// Uses `theme` as it is (its colours, sizes and design), until [`set_palette`](Self::set_palette) or
    /// [`clear_theme`](Self::clear_theme).
    pub fn set_theme(&mut self, theme: Theme) {
        self.chosen = Some(theme);
        self.rebase();
    }

    /// Goes back to the palette and the appearance after a [`set_theme`](Self::set_theme).
    pub fn clear_theme(&mut self) {
        if self.chosen.take().is_some() {
            self.rebase();
        }
    }

    /// Uses the colours of `palette` (for the appearance that is on), and drops a theme set by `set_theme`.
    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = Some(palette);
        self.chosen = None;
        self.rebase();
    }

    /// The base theme from what was asked for, then the text size and the display on top.
    fn rebase(&mut self) {
        self.base = match (self.chosen, self.palette) {
            (Some(t), _) => t,
            (None, Some(p)) => Theme::DARK.with_colors(p.colors(self.dark)),
            (None, None) if self.dark => Theme::DARK,
            (None, None) => Theme::LIGHT,
        };
        self.retheme();
    }

    /// Draws everything again on the next frame (the surface was lost or replaced).
    pub fn invalidate(&mut self) {
        self.tree.invalidate();
    }

    /// Changes the language. The view is made again, and only the texts that differ are touched.
    pub fn set_locale(&mut self, locale: Locale) {
        if self.locale != locale {
            self.locale = locale;
            self.dirty = true;
        }
    }

    /// Changes the person's text-size setting (`percent`, 50 to 400; 100 is the theme's own sizes). The tree draws with it
    /// and the view is made again, since it may choose another layout for large text.
    pub fn set_text_scale(&mut self, percent: u32) {
        let percent = percent.clamp(50, 400) as u16;
        if self.text_scale != percent {
            self.text_scale = percent;
            self.retheme();
            self.dirty = true;
        }
    }

    /// The theme for the base theme, the text size and the display.
    fn retheme(&mut self) {
        let themed = self.base.with_text_scale(u32::from(self.text_scale));
        let theme =
            P::theme(&self.state, &self.env()).unwrap_or_else(|| self.screen.theme(&themed));
        self.theme = self.density.map_or(theme, |d| theme.with_density(d));
        self.tree.invalidate();
        self.dirty = true;
    }

    /// After the state changed: the program's own theme may be another one now.
    fn theme_of_state(&mut self) {
        if let Some(theme) = P::theme(&self.state, &self.env())
            .map(|theme| self.density.map_or(theme, |d| theme.with_density(d)))
            && theme != self.theme
        {
            self.theme = theme;
            self.tree.invalidate();
        }
    }

    /// The last messages handled, oldest first, with the time each was handled at (at most `L`: older ones are
    /// dropped). Empty when `L` is 0.
    pub fn log(&self) -> impl Iterator<Item = (u32, P::Msg)> + '_ {
        self.log[..self.logged.min(L)].iter().flatten().copied()
    }

    /// Sends `msg` to the program, as if a widget had: `update`, its task, and the view made again.
    pub fn send(&mut self, msg: P::Msg) {
        self.push(msg);
        self.drain();
    }

    fn push(&mut self, msg: P::Msg) {
        if let Some(slot) = self.queue.get_mut(self.queued) {
            *slot = Some(msg);
            self.queued += 1;
        } else {
            self.lost.messages = self.lost.messages.saturating_add(1);
            debug_assert!(
                false,
                "a message was lost: the queue holds {QUEUE} and is full (a message that sends many more, or many \
                 subscriptions due at once)"
            );
        }
    }

    fn pop(&mut self) -> Option<P::Msg> {
        if self.queued == 0 {
            return None;
        }
        let first = self.queue[0].take();
        // Shift the rest down: the queue is a handful of entries.
        for i in 1..self.queued {
            self.queue[i - 1] = self.queue[i].take();
        }
        self.queued -= 1;
        first
    }

    /// Handles every waiting message, and what they ask for, until there are none.
    fn drain(&mut self) {
        while let Some(msg) = self.pop() {
            self.record(msg);
            let task = P::update(&mut self.state, msg);
            self.dirty = true;
            self.run(task);
            self.refresh_subscriptions();
            self.theme_of_state();
        }
    }

    /// Tells the program about a change that a layout cares about (see [`Program::on_screen`]).
    fn screen_changed(&mut self, before: &Screen) {
        let env = self.env();
        let now = &env.screen;
        let same = before.form_factor() == now.form_factor()
            && before.class() == now.class()
            && before.size_class() == now.size_class()
            && before.is_reflective() == now.is_reflective()
            && (before.width >= before.height) == (now.width >= now.height);
        if !same && let Some(m) = P::on_screen(&env) {
            self.push(m);
            self.drain();
        }
    }

    fn record(&mut self, msg: P::Msg) {
        if L == 0 {
            return;
        }
        let at = self.logged % L;
        self.log[at] = Some((self.now, msg));
        self.logged += 1;
    }

    fn run(&mut self, task: Task<P::Msg>) {
        for effect in task.effects().copied() {
            match effect {
                Effect::Send(m) => self.push(m),
                Effect::After(ms, m) => {
                    if let Some(slot) = self.timers.iter_mut().find(|t| t.is_none()) {
                        *slot = Some(Timer { left: ms, msg: m });
                    } else {
                        self.lost.timers = self.lost.timers.saturating_add(1);
                        debug_assert!(
                            false,
                            "a delayed message was lost: all {TIMERS} timers are waiting"
                        );
                    }
                }
                Effect::Focus(id) => {
                    self.tree.focus_id(id);
                }
                Effect::ScrollTo(id, offset) => {
                    if let Some(n) = self.tree.find(id) {
                        self.tree.scroll_to(n, offset);
                    }
                }
                Effect::ScrollToText(id, text) => {
                    let found = self.tree.find(id).and_then(|n| {
                        let t = self.tree.find_text(n, text)?;
                        Some((
                            n,
                            self.tree.scroll_offset(n)?,
                            self.tree.rect(n)?,
                            self.tree.rect(t)?,
                        ))
                    });
                    if let Some((n, from, at, r)) = found {
                        // A little above, so the heading is not against the edge.
                        self.tree.scroll_to(n, from + r.y - at.y - 8);
                    }
                }
                Effect::Toast(id, text, hold) => {
                    if let Some(n) = self.tree.find(id) {
                        self.tree.show_toast(n, text, hold);
                    }
                }
                Effect::HideToast(id) => {
                    if let Some(n) = self.tree.find(id) {
                        self.tree.hide_toast(n);
                    }
                }
                #[cfg(feature = "async")]
                Effect::Cancel(id) => self.jobs.cancel(id),
                #[cfg(feature = "async")]
                Effect::Perform(id) => {
                    if !self.jobs.start(id, P::perform(&self.state, id)) {
                        self.lost.jobs = self.lost.jobs.saturating_add(1);
                        debug_assert!(
                            false,
                            "work was not started: all {} places are busy",
                            super::JOBS
                        );
                    }
                }
            }
        }
    }

    /// Starts the recipes that are new, keeps the ones still wanted, stops the rest.
    fn refresh_subscriptions(&mut self) {
        let wanted = P::subscription(&self.state);
        for slot in &mut self.active {
            if slot.is_some_and(|a| !wanted.recipes().any(|r| r.id() == a.recipe.id())) {
                *slot = None;
            }
        }
        for recipe in wanted.recipes().copied() {
            let running = self
                .active
                .iter()
                .flatten()
                .any(|a| a.recipe.id() == recipe.id());
            if running {
                continue;
            }
            if let Some(slot) = self.active.iter_mut().find(|a| a.is_none()) {
                let left = match recipe {
                    Recipe::Every(_, ms, _) | Recipe::Once(_, ms, _) => ms,
                    Recipe::Frames(..) | Recipe::Key(..) | Recipe::Resize(..) => 0,
                };
                *slot = Some(Active {
                    recipe,
                    left,
                    spent: false,
                });
            } else {
                self.lost.recipes = self.lost.recipes.saturating_add(1);
                debug_assert!(
                    false,
                    "a subscription was lost: all {} places are in use",
                    super::SUB_CAP
                );
            }
        }
    }

    /// Takes the tree's actions and turns the ones that are this program's into messages.
    fn collect_actions(&mut self) {
        while let Some(a) = self.tree.pop_action() {
            if let Some(m) = self.host.message(&self.tree, a) {
                self.push(m);
            }
        }
    }

    /// A virtual list that has scrolled to another window needs its rows filled again, which is the view's work.
    fn refresh_virtual(&mut self) {
        for list in self.host.msgs().virtual_lists() {
            if self.tree.virtual_stale(list) {
                self.dirty = true;
            }
        }
    }

    /// Makes the tree match the view of the state, if the state changed.
    fn sync(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let env = self.env();
        let children = P::view(&self.state, &env);
        // The tree has room for the program (a program is checked to fit), so a failure leaves a smaller page.
        let _ = self
            .host
            .sync_children_themed(&mut self.tree, self.root, &children, &self.theme);
        let refused = self.tree.refused();
        if refused > self.lost.nodes {
            self.lost.nodes = refused;
            debug_assert!(
                false,
                "a widget did not fit: the tree of {N} nodes is full, so the page is missing some (a bigger N, or virtual_rows)"
            );
        }
        let handlers = self.host.msgs().dropped();
        if handlers > self.lost.handlers {
            self.lost.handlers = handlers;
            debug_assert!(
                false,
                "a widget's handler was lost: the table of {K} is full, so a widget on the page answers nothing"
            );
        }
    }

    /// Looks at the work that asked for it and queues the message of each piece that ended. Whether any did.
    #[cfg(feature = "async")]
    fn finish_work(&mut self) -> bool {
        // Two steps, so the queue is not filled while the work is held.
        let mut ended = [None; super::JOBS];
        let mut n = 0;
        self.jobs.poll(|m| {
            ended[n] = Some(m);
            n += 1;
        });
        for m in ended.into_iter().flatten() {
            self.push(m);
        }
        n > 0
    }

    /// Whether anything keeps frames running: a frame subscription, or a change not yet shown.
    fn frames_wanted(&self) -> bool {
        self.dirty
            || self
                .active
                .iter()
                .flatten()
                .any(|a| matches!(a.recipe, Recipe::Frames(..)))
    }

    /// Replays `messages` through `update` from `state`, dropping the tasks they return (what a task caused arrives as
    /// messages of its own, which the log has). The state they lead to.
    pub fn replay(mut state: P::State, messages: impl IntoIterator<Item = P::Msg>) -> P::State {
        for m in messages {
            let _ = P::update(&mut state, m);
        }
        state
    }
}

impl<P: Program, const N: usize, const K: usize, const L: usize> App for Runner<P, N, K, L> {
    fn pointer(&mut self, event: Pointer) {
        self.tree.pointer(event);
        self.collect_actions();
        self.drain();
    }

    fn key(&mut self, key: Key) {
        // A focused hierarchy owns its navigation keys, including at a boundary; shortcuts
        // must not steal arrows from it (and other focused widgets keep the existing policy).
        if self.tree.scoped_hierarchy_key(key) || self.tree.scoped_tab_key(key) {
            self.collect_actions();
            self.drain();
            return;
        }
        // A shortcut the program subscribed to takes the key before the widgets do.
        let mut consumed = false;
        for i in 0..self.active.len() {
            if let Some(Active {
                recipe: Recipe::Key(_, f),
                ..
            }) = self.active[i]
                && let Some(m) = f(key)
            {
                self.push(m);
                consumed = true;
            }
        }
        if !consumed {
            self.tree.key(key);
        }
        self.collect_actions();
        self.drain();
    }

    fn text(&mut self, text: &str) {
        self.tree.type_text(text);
        self.collect_actions();
        self.drain();
    }

    fn edit(&mut self, edit: Edit) {
        self.tree.edit(edit);
        self.collect_actions();
        self.drain();
    }

    fn preedit(&mut self, text: &str) {
        self.tree.set_preedit(text);
    }

    fn editor_state(&self) -> Option<fusuma_ui::EditorState<'_>> {
        self.tree.editor_state()
    }

    fn editor_caret<M: fusuma_render::Measure>(
        &self,
        measure: &M,
        guard: fusuma_ui::EditorGuard<'_>,
        offset: usize,
    ) -> Option<Rect> {
        if self.dirty {
            return None;
        }
        self.tree.editor_caret(measure, &self.theme, guard, offset)
    }

    fn editor_range_rects<M: fusuma_render::Measure>(
        &self,
        measure: &M,
        guard: fusuma_ui::EditorGuard<'_>,
        range: core::ops::Range<usize>,
        out: &mut [Rect],
    ) -> Option<usize> {
        if self.dirty {
            return None;
        }
        self.tree
            .editor_range_rects(measure, &self.theme, guard, range, out)
    }

    fn editor_hit_test<M: fusuma_render::Measure>(
        &self,
        measure: &M,
        guard: fusuma_ui::EditorGuard<'_>,
        point: fusuma_render::Point,
    ) -> Option<usize> {
        if self.dirty {
            return None;
        }
        self.tree
            .editor_hit_test(measure, &self.theme, guard, point)
    }

    fn editor_select(
        &mut self,
        guard: fusuma_ui::EditorGuard<'_>,
        selection: (usize, usize),
    ) -> bool {
        self.tree.editor_select(guard, selection)
    }

    fn editor_replace(
        &mut self,
        guard: fusuma_ui::EditorGuard<'_>,
        range: core::ops::Range<usize>,
        text: &str,
    ) -> bool {
        let changed = self.tree.editor_replace(guard, range, text);
        if changed {
            self.collect_actions();
            self.drain();
        }
        changed
    }

    fn editor_preedit(
        &mut self,
        guard: fusuma_ui::EditorGuard<'_>,
        text: &str,
        selection: (usize, usize),
    ) -> bool {
        self.tree.editor_preedit(guard, text, selection)
    }

    fn wants_text(&self) -> bool {
        self.tree.wants_text()
    }

    fn text_cursor(&self) -> Option<Rect> {
        self.tree.text_cursor()
    }

    fn selected_text(&self) -> Option<&str> {
        self.tree.selected_text()
    }

    fn palette(&mut self, palette: Palette) {
        self.set_palette(palette);
    }

    fn density(&mut self, density: fusuma_ui::Density) {
        if self.density != Some(density) {
            self.density = Some(density);
            self.retheme();
            self.dirty = true;
        }
    }

    fn appearance(&mut self, dark: bool) {
        self.set_dark(dark);
    }

    fn shape(&mut self, shape: Shape) {
        self.screen = self.screen.with_shape(shape);
        self.theme_of_state();
        self.dirty = true;
    }

    fn screen(&mut self, screen: Screen) {
        // What the device is; the area and the scale are the ones the program already has.
        let before = self.screen;
        self.screen = Screen {
            width: self.screen.width,
            height: self.screen.height,
            scale_percent: self.screen.scale_percent,
            ..screen
        };
        self.retheme();
        self.dirty = true;
        self.screen_changed(&before);
    }

    fn resized(&mut self, width: u32, height: u32, scale_percent: u32) {
        let before = self.screen;
        self.screen = Screen {
            width,
            height,
            ..self.screen
        }
        .with_scale(scale_percent);
        // The same size again is nothing to do: a host may say it at every frame.
        if self.screen == before {
            return;
        }
        self.retheme();
        // The view can choose its layout by the screen.
        self.dirty = true;
        // Whoever asked to hear of every resize does.
        if (before.width, before.height) != (width, height) {
            for i in 0..self.active.len() {
                if let Some(Active {
                    recipe: Recipe::Resize(_, f),
                    ..
                }) = self.active[i]
                {
                    self.push(f(width, height));
                }
            }
            self.drain();
        }
        self.screen_changed(&before);
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        self.now = self.now.saturating_add(dt_ms);
        let moving = self.tree.advance(&self.theme, dt_ms);
        // Timers.
        for i in 0..TIMERS {
            if let Some(t) = &mut self.timers[i] {
                t.left = t.left.saturating_sub(dt_ms);
                if t.left == 0 {
                    let msg = t.msg;
                    self.timers[i] = None;
                    self.push(msg);
                }
            }
        }
        // Subscriptions.
        for i in 0..self.active.len() {
            let Some(a) = self.active[i] else { continue };
            match a.recipe {
                Recipe::Frames(_, f) => self.push(f(dt_ms)),
                Recipe::Key(..) | Recipe::Resize(..) => {}
                Recipe::Once(_, _, m) => {
                    if a.spent {
                        continue;
                    }
                    let left = a.left.saturating_sub(dt_ms);
                    if let Some(slot) = &mut self.active[i] {
                        slot.left = left;
                        slot.spent = left == 0;
                    }
                    if left == 0 {
                        self.push(m);
                    }
                }
                Recipe::Every(_, ms, m) => {
                    let mut left = a.left;
                    let mut due = 0;
                    // A long frame can carry it over several periods.
                    let mut carry = dt_ms;
                    while carry >= left && ms > 0 && due < 4 {
                        carry -= left;
                        left = ms;
                        due += 1;
                    }
                    left = left.saturating_sub(carry);
                    if let Some(slot) = &mut self.active[i] {
                        slot.left = left;
                    }
                    for _ in 0..due {
                        self.push(m);
                    }
                }
            }
        }
        self.collect_actions();
        self.drain();
        // Work that has ended says so with its message, after everything else of this tick, so work a message of this tick
        // started is looked at too. A message may start more: a few rounds, then the next tick.
        #[cfg(feature = "async")]
        for _ in 0..=super::JOBS {
            if !self.finish_work() {
                break;
            }
            self.drain();
        }
        #[cfg(feature = "async")]
        let moving = moving || self.jobs.any_woken();
        moving || self.tree.needs_frame() || self.frames_wanted()
    }

    #[cfg(feature = "async")]
    fn waker(&mut self, waker: core::task::Waker) {
        self.jobs.set_host(waker);
    }

    fn deadline(&self) -> Option<u32> {
        let timers = self.timers.iter().flatten().map(|t| t.left);
        let every = self.active.iter().flatten().filter_map(|a| match a.recipe {
            Recipe::Every(..) => Some(a.left),
            Recipe::Once(..) if !a.spent => Some(a.left),
            Recipe::Once(..) | Recipe::Frames(..) | Recipe::Key(..) | Recipe::Resize(..) => None,
        });
        // Work going on is looked at on the clock where its waker cannot reach the host's loop.
        #[cfg(feature = "async")]
        let timers = timers.chain(self.jobs.needs_clock().then_some(super::JOB_POLL_MS));
        timers.chain(every).chain(self.tree.deadline()).min()
    }

    fn frame<R: Renderer>(&mut self, renderer: &mut R) -> Result<Option<Rect>, R::Error> {
        self.settle();
        self.paint(renderer)
    }

    fn frame_rects(&self) -> &[Rect] {
        self.tree.frame_rects()
    }

    fn changed(&self) -> Option<Rect> {
        self.tree.changed()
    }

    fn redraw_all(&mut self) {
        self.tree.invalidate();
    }

    fn scrolls_at(&self, at: fusuma_render::Point, horizontal: bool, delta: i32) -> bool {
        self.tree.wheel_moves(at, horizontal, delta)
    }

    fn host_surfaces(&mut self, on: bool) {
        self.tree.set_host_surfaces(on);
    }

    fn paint_over<R: Renderer>(
        &mut self,
        renderer: &mut R,
        id: u32,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.tree.paint_over(renderer, &self.theme, id, region)
    }

    fn paint_overlays<R: Renderer>(
        &mut self,
        renderer: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.tree.paint_overlays(renderer, &self.theme, region)
    }

    fn paint_topmost<R: Renderer>(
        &mut self,
        renderer: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.tree.paint_topmost(renderer, &self.theme, region)
    }

    fn layers(&self) -> Option<fusuma_ui::LayerPlan> {
        Some(self.tree.layers())
    }

    fn semantics(&self, visit: &mut dyn FnMut(&fusuma_ui::Semantic<'_>)) {
        for s in self.tree.semantics() {
            visit(&s);
        }
    }

    fn assist(&mut self, request: fusuma_ui::Assist<'_>) -> fusuma_ui::Assisted {
        let r = self.tree.assist(request);
        // What was asked changed the tree (a press makes a message): handle it as any input is.
        self.collect_actions();
        self.drain();
        r
    }
}
