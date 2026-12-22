//! Components made of the views that exist: nothing here adds a node kind, an arrangement of widgets is a component. Taken
//! from the Material 3 and Dodai lists (alert, banner, tag, chip, segmented control, breadcrumbs, pagination, steps, stat
//! card, empty state, skeleton, snackbar), each as small as it can be and each the same on every size of screen.
//!
//! A message type `M` is only named by the handlers a component has; the ones with none work for every `M`.

use core::fmt::Write;

use fusuma_ui::{
    BuildError, CHART_MAX, ChartStyle, CrossAlign, Length, NodeId, Round, SmallText, Style,
    Surface, TextRole, Tone,
};

use super::{
    Button, Children, Cx, Handler, Themed, View, ViewMarker, button, card, column, item, row, show,
    spacer, text, text_field, wrap,
};

/// A message in a card with a bar of its tone down the side: a title and a line under it.
///
/// # Example
///
/// ```
/// use fusuma::{Tone, alert};
/// let view = alert(Tone::Info, "Update available", "Version 2 is ready to install.");
/// # fusuma::doc::picture::<(), _>("alert", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Update available", "Version 2 is ready to install."]);
/// ```
#[must_use]
pub fn alert<'a, M: Clone + 'a>(tone: Tone, title: &'a str, body: &'a str) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        row((
            row(())
                .width(Length::Fixed(theme.spacing.xs))
                .height(Length::Fill(1))
                .background(Surface::Tone(tone)),
            column((text(title), text(body).caption())).gap(theme.spacing.xs),
        ))
        .padding(theme.spacing.md)
        .gap(theme.spacing.sm)
        .align(CrossAlign::Stretch)
        .background(Surface::ToneSoft(tone))
        .round(Round::Medium)
    })
}

/// A solid strip of a tone with one line on it (text in black or white, whichever reads).
///
/// # Example
///
/// ```
/// use fusuma::{Tone, banner};
/// let view = banner(Tone::Danger, "You are offline");
/// # fusuma::doc::picture::<(), _>("banner", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["You are offline"]);
/// ```
#[must_use]
pub fn banner<'a, M: Clone + 'a>(tone: Tone, message: &'a str) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        row((text(message),))
            .padding(theme.spacing.md)
            .align(CrossAlign::Center)
            .background(Surface::Tone(tone))
            .round(Round::Medium)
    })
}

/// A short word in a pill of a tone: a status, a count, a label.
///
/// # Example
///
/// ```
/// use fusuma::{Tone, row, tag, text};
/// let view = row((text("Build"), tag(Tone::Success, "passing")));
/// # fusuma::doc::picture::<(), _>("tag", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Build", "passing"]);
/// ```
#[must_use]
pub fn tag<'a, M: Clone + 'a>(tone: Tone, label: &'a str) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        row((text(label).caption(),))
            .padding(theme.spacing.sm)
            .align(CrossAlign::Center)
            .background(Surface::Tone(tone))
            .round(Round::Full)
    })
}

/// A number with its name and, under it, how it changed (a soft tag in the tone of the change).
///
/// # Example
///
/// ```
/// use fusuma::{Tone, stat_card};
/// let view = stat_card("Steps today", "8,412", "+12%", Tone::Success);
/// # fusuma::doc::picture::<(), _>("stat_card", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Steps today", "8,412", "+12%"]);
/// ```
#[must_use]
pub fn stat_card<'a, M: Clone + 'a>(
    label: &'a str,
    value: &'a str,
    change: &'a str,
    tone: Tone,
) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        card((
            text(label).caption(),
            text(value).title(),
            row((text(change).caption(),))
                .padding(theme.spacing.sm)
                .align(CrossAlign::Center)
                .background(Surface::ToneSoft(tone))
                .round(Round::Full),
        ))
        .padding(theme.spacing.md)
        .gap(theme.spacing.sm)
    })
}

/// What to show when there is nothing to show: a title and a sentence, centred; put an action under it in the same column.
///
/// # Example
///
/// ```
/// use fusuma::{button, column, empty_state};
/// let view = column((empty_state("No messages", "New ones will show up here."), button("Refresh")));
/// # fusuma::doc::picture::<(), _>("empty_state", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["No messages", "New ones will show up here.", "Refresh"]);
/// ```
#[must_use]
pub fn empty_state<'a, M: Clone + 'a>(title: &'a str, hint: &'a str) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        column((text(title).title(), text(hint).caption()))
            .gap(theme.spacing.sm)
            .padding(theme.spacing.md)
            .align(CrossAlign::Center)
            .width(Length::Fill(1))
    })
}

/// A grey bar where something will load (a line of text is about `height` 12). Still, so it costs an e-paper panel nothing.
///
/// # Example
///
/// ```
/// use fusuma::{Length, column, skeleton};
/// let view = column((skeleton(Length::Fixed(240), 14), skeleton(Length::Fixed(160), 14)));
/// # fusuma::doc::picture::<(), _>("skeleton", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 3);
/// ```
#[must_use]
pub fn skeleton<'a, M: Clone + 'a>(width: Length, height: u32) -> impl View<M> + 'a {
    row(())
        .width(width)
        .height(Length::Fixed(height))
        .background(Surface::Raised)
        .round(Round::Small)
}

/// A line of text and the action it offers (undo, retry) in one strip.
///
/// For a short message with one thing to do about it: "Message deleted" and Undo. Show it for as long as the app keeps it in the view.
///
/// # Example
///
/// ```
/// use fusuma::snackbar;
/// let view = snackbar("Message deleted", "Undo", ());
/// # fusuma::doc::picture::<(), _>("snackbar", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Message deleted", "Undo"]);
/// ```
#[must_use]
pub fn snackbar<'a, M: Clone + 'a>(
    message: &'a str,
    action: &'a str,
    on_action: M,
) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        row((
            text(message),
            spacer(),
            button(action).on_press(on_action.clone()),
        ))
        .padding(theme.spacing.md)
        .gap(theme.spacing.sm)
        .align(CrossAlign::Center)
        .background(Surface::Raised)
        .round(Round::Medium)
    })
}

/// A choice that can be switched on and off: a filter, a tag to pick. It is a button that is filled with the main
/// action's colour while `selected` and plain otherwise, and sends what `.on_press` says; the app flips its state (a row
/// of them can have any number chosen, which the list rows and tabs, one-of-a-group, cannot).
///
/// # Example
///
/// ```
/// use fusuma::{chip, wrap};
/// let view = wrap((chip("Rust", true).on_press(0), chip("C++", false).on_press(1)));
/// # fusuma::doc::picture::<i32, _>("chip", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["Rust", "C++"]);
/// ```
#[must_use]
pub fn chip<M>(label: &str, selected: bool) -> Button<'_, M> {
    let b = button(label);
    if selected { b.primary() } else { b }
}

/// A heading that opens and closes what is under it: the heading is a button (filled while open), the body is kept and hidden
/// when closed, so what is in it keeps its state. `on_toggle` is what pressing the heading sends; the app flips `open`.
///
/// # Example
///
/// ```
/// use fusuma::{accordion, text};
/// let view = accordion("Details", false, (), (text("Hidden until opened"),));
/// # fusuma::doc::picture::<(), _>("accordion", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Details", "Hidden until opened"]);
/// ```
#[must_use]
pub fn accordion<'a, M: Clone + 'a, C: Children<M> + 'a>(
    title: &'a str,
    open: bool,
    on_toggle: M,
    body: C,
) -> impl View<M> + 'a {
    let head = button(title).on_press(on_toggle);
    column((
        if open { head.primary() } else { head },
        show(open, column(body).gap(4).padding(4)),
    ))
    .gap(4)
    .align(CrossAlign::Stretch)
}

// ── Segmented control ───────────────────────────────────────────────────────────────────────────────────────────

/// One of a few choices side by side in one box, the chosen one marked.
#[derive(Clone, Copy, Debug)]
pub struct Segmented<'a, M> {
    labels: &'a [&'a str],
    selected: usize,
    on_select: fn(usize) -> M,
}

/// A segmented control: `labels`, the chosen index, and the message made from the index that was pressed. The number of
/// labels is part of the shape of the page: it stays the same for as long as the control is shown.
///
/// # Example
///
/// ```
/// use fusuma::segmented;
/// let view = segmented(&["Day", "Week", "Month"], 1, |i| i);
/// # fusuma::doc::picture::<usize, _>("segmented", &view);
/// let built = fusuma::doc::built::<usize, _>(&view);
/// assert_eq!(built.texts(), ["Day", "Week", "Month"]);
/// ```
#[must_use]
pub const fn segmented<'a, M>(
    labels: &'a [&'a str],
    selected: usize,
    on_select: fn(usize) -> M,
) -> Segmented<'a, M> {
    Segmented {
        labels,
        selected,
        on_select,
    }
}

impl<M: Clone> Segmented<'_, M> {
    fn style(theme: &fusuma_ui::Theme) -> Style {
        Style::new()
            .padding(theme.component_spacing().xs)
            .gap(theme.component_spacing().xs)
            .width(Length::Fill(1))
            .align(CrossAlign::Stretch)
            .background(Surface::Raised)
            .round(Round::Medium)
    }

    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_style(node, Self::style(cx.theme));
        let mut at = cx.tree.first_child(node);
        for (i, label) in self.labels.iter().enumerate() {
            let Some(id) = at else { break };
            cx.tree.set_text(id, label);
            cx.tree.set_checked(id, i == self.selected);
            cx.msgs.on(id, Handler::Press((self.on_select)(i)));
            at = cx.tree.next_sibling(id);
        }
    }
}

impl<M: Clone> View<M> for Segmented<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let bar = cx.tree.row(parent, Self::style(cx.theme))?;
        for (i, label) in self.labels.iter().enumerate() {
            let id = cx.tree.list_item(Some(bar), label, i == self.selected)?;
            cx.tree.set_style(id, Style::new().width(Length::Fill(1)));
            cx.tree.set_class(id, fusuma_ui::SEGMENT);
        }
        self.sync(cx, bar);
        Ok(bar)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Segmented<'_, M> {}

// ── Breadcrumbs ─────────────────────────────────────────────────────────────────────────────────────────────────

/// Where you are: `Home / Settings / Display`, every part but the last one pressable.
#[derive(Clone, Copy, Debug)]
pub struct Breadcrumbs<'a, M> {
    parts: &'a [&'a str],
    on_press: fn(usize) -> M,
}

/// Breadcrumbs for `parts`, sending the index of the part that was pressed. The last part is where you are: plain text.
///
/// # Example
///
/// ```
/// use fusuma::breadcrumbs;
/// let view = breadcrumbs(&["Home", "Library", "Jazz"], |i| i);
/// # fusuma::doc::picture::<usize, _>("breadcrumbs", &view);
/// let built = fusuma::doc::built::<usize, _>(&view);
/// assert!(built.texts().contains(&"Library"));
/// ```
#[must_use]
pub const fn breadcrumbs<'a, M>(
    parts: &'a [&'a str],
    on_press: fn(usize) -> M,
) -> Breadcrumbs<'a, M> {
    Breadcrumbs { parts, on_press }
}

impl<M: Clone> Breadcrumbs<'_, M> {
    fn style(theme: &fusuma_ui::Theme) -> Style {
        Style::new()
            .gap(theme.component_spacing().sm)
            .align(CrossAlign::Center)
    }

    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_style(node, Self::style(cx.theme));
        let mut at = cx.tree.first_child(node);
        for (i, part) in self.parts.iter().enumerate() {
            if i > 0 {
                // The separator.
                at = at.and_then(|s| cx.tree.next_sibling(s));
            }
            let Some(id) = at else { break };
            cx.tree.set_text(id, part);
            if i + 1 < self.parts.len() {
                cx.msgs.on(id, Handler::Press((self.on_press)(i)));
            }
            at = cx.tree.next_sibling(id);
        }
    }
}

impl<M: Clone> View<M> for Breadcrumbs<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let bar = cx.tree.row(parent, Self::style(cx.theme))?;
        for (i, part) in self.parts.iter().enumerate() {
            if i > 0 {
                cx.tree.label(Some(bar), "/", TextRole::Caption)?;
            }
            if i + 1 < self.parts.len() {
                cx.tree.list_action(Some(bar), part)?;
            } else {
                cx.tree.label(Some(bar), part, TextRole::Body)?;
            }
        }
        self.sync(cx, bar);
        Ok(bar)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Breadcrumbs<'_, M> {}

// ── Pagination ──────────────────────────────────────────────────────────────────────────────────────────────────

/// How many page buttons a pagination has between its arrows.
pub const PAGE_SLOTS: usize = 7;

/// What one of the page buttons shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageSlot {
    /// A page, counted from 1.
    Page(u32),
    /// A gap: pages left out.
    Gap,
    /// Nothing (fewer pages than buttons).
    Empty,
}

/// The [`PAGE_SLOTS`] buttons for page `current` of `total` (both counted from 1; out-of-range values are held in range):
/// every page when they fit, else the first, the last, the neighbours of the current one and a gap where pages are left
/// out, the current one never at the edge of a gap.
///
/// # Example
///
/// ```
/// use fusuma::{PageSlot, page_window};
/// // Five pages all fit; fifty do not: the first, the neighbours of page 25, the last, and gaps between.
/// assert_eq!(page_window(2, 3)[..3], [PageSlot::Page(1), PageSlot::Page(2), PageSlot::Page(3)]);
/// let slots = page_window(25, 50);
/// assert_eq!(slots[0], PageSlot::Page(1));
/// assert!(slots.contains(&PageSlot::Gap));
/// assert!(slots.contains(&PageSlot::Page(25)));
/// assert_eq!(slots[slots.len() - 1], PageSlot::Page(50));
/// ```
#[must_use]
pub fn page_window(current: u32, total: u32) -> [PageSlot; PAGE_SLOTS] {
    use PageSlot::{Empty, Gap, Page};
    let total = total.max(1);
    let c = current.clamp(1, total);
    let mut out = [Empty; PAGE_SLOTS];
    let n = PAGE_SLOTS as u32;
    if total <= n {
        for (i, slot) in out.iter_mut().enumerate().take(total as usize) {
            *slot = Page(i as u32 + 1);
        }
    } else if c <= n - 3 {
        // Near the start: 1 2 3 4 5 … last.
        for (i, slot) in out.iter_mut().enumerate().take(PAGE_SLOTS - 2) {
            *slot = Page(i as u32 + 1);
        }
        out[PAGE_SLOTS - 2] = Gap;
        out[PAGE_SLOTS - 1] = Page(total);
    } else if c > total - (n - 3) {
        // Near the end: 1 … last-4 … last.
        out[0] = Page(1);
        out[1] = Gap;
        for (i, slot) in out.iter_mut().enumerate().skip(2) {
            *slot = Page(total - (n - 3) + (i as u32 - 2));
        }
    } else {
        // In the middle: 1 … c-1 c c+1 … last.
        out = [
            Page(1),
            Gap,
            Page(c - 1),
            Page(c),
            Page(c + 1),
            Gap,
            Page(total),
        ];
    }
    out
}

/// Previous, a window of page numbers, next.
#[derive(Clone, Copy, Debug)]
pub struct Pagination<M> {
    current: u32,
    total: u32,
    on_page: fn(u32) -> M,
}

/// Pagination for page `current` of `total` (from 1), sending the page that was pressed (the arrows send the one before
/// and after, and cannot be pressed at the ends).
///
/// # Example
///
/// ```
/// use fusuma::pagination;
/// let view = pagination(3, 20, |page| page);
/// # fusuma::doc::picture::<u32, _>("pagination", &view);
/// let built = fusuma::doc::built::<u32, _>(&view);
/// assert!(built.texts().contains(&"3"));
/// ```
#[must_use]
pub const fn pagination<M>(current: u32, total: u32, on_page: fn(u32) -> M) -> Pagination<M> {
    Pagination {
        current,
        total,
        on_page,
    }
}

impl<M: Clone> Pagination<M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_gap(node, cx.theme.component_spacing().sm);
        let total = self.total.max(1);
        let c = self.current.clamp(1, total);
        let Some(prev) = cx.tree.first_child(node) else {
            return;
        };
        cx.tree.set_enabled(prev, c > 1);
        cx.msgs.on(
            prev,
            Handler::Press((self.on_page)(c.saturating_sub(1).max(1))),
        );
        let mut at = cx.tree.next_sibling(prev);
        for slot in page_window(c, total) {
            let Some(id) = at else { return };
            let mut label = SmallText::EMPTY;
            match slot {
                PageSlot::Page(p) => {
                    let _ = write!(label, "{p}");
                    cx.tree.set_hidden(id, false);
                    cx.tree.set_enabled(id, true);
                    cx.tree.set_variant(
                        id,
                        if p == c {
                            fusuma_ui::ButtonVariant::Primary
                        } else {
                            fusuma_ui::ButtonVariant::Secondary
                        },
                    );
                    cx.msgs.on(id, Handler::Press((self.on_page)(p)));
                }
                PageSlot::Gap => {
                    let _ = write!(label, "...");
                    cx.tree.set_hidden(id, false);
                    cx.tree.set_enabled(id, false);
                    cx.tree.set_variant(id, fusuma_ui::ButtonVariant::Secondary);
                }
                PageSlot::Empty => cx.tree.set_hidden(id, true),
            }
            if slot != PageSlot::Empty {
                cx.tree.set_text(id, label.as_str());
            }
            at = cx.tree.next_sibling(id);
        }
        if let Some(next) = at {
            cx.tree.set_enabled(next, c < total);
            cx.msgs
                .on(next, Handler::Press((self.on_page)((c + 1).min(total))));
        }
    }
}

impl<M: Clone> View<M> for Pagination<M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        // The buttons go onto a second line when the width is narrow (a phone), rather than off the screen.
        let bar = cx.tree.flow(
            parent,
            Style::new()
                .gap(cx.theme.component_spacing().sm)
                .align(CrossAlign::Center),
        )?;
        let prev = cx
            .tree
            .button(Some(bar), "", fusuma_ui::ButtonVariant::Secondary)?;
        cx.tree
            .set_icon(prev, Some(fusuma_icons::Icon::ChevronLeft));
        for _ in 0..PAGE_SLOTS {
            cx.tree
                .button(Some(bar), "1", fusuma_ui::ButtonVariant::Secondary)?;
        }
        let next = cx
            .tree
            .button(Some(bar), "", fusuma_ui::ButtonVariant::Secondary)?;
        cx.tree
            .set_icon(next, Some(fusuma_icons::Icon::ChevronRight));
        self.sync(cx, bar);
        Ok(bar)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Pagination<M> {}

// ── Steps ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// How far along a step is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Finished.
    Done,
    /// The one being done.
    Current,
    /// Not yet.
    Todo,
}

/// The state of step `index` when the current one is `current` (counted from 0).
///
/// # Example
///
/// ```
/// use fusuma::{StepState, step_state};
/// assert_eq!(step_state(0, 1), StepState::Done);
/// assert_eq!(step_state(1, 1), StepState::Current);
/// assert_eq!(step_state(2, 1), StepState::Todo);
/// ```
#[must_use]
pub const fn step_state(index: usize, current: usize) -> StepState {
    if index < current {
        StepState::Done
    } else if index == current {
        StepState::Current
    } else {
        StepState::Todo
    }
}

/// Steps of a process in a line: a numbered circle and a name for each, a rule between them.
#[derive(Clone, Copy, Debug)]
pub struct Steps<'a> {
    labels: &'a [&'a str],
    current: usize,
}

/// Steps named `labels`, the current one marked (earlier ones are done).
///
/// # Example
///
/// ```
/// use fusuma::steps;
/// let view = steps(&["Account", "Address", "Payment"], 1);
/// # fusuma::doc::picture::<(), _>("steps", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Address"));
/// ```
#[must_use]
pub const fn steps<'a>(labels: &'a [&'a str], current: usize) -> Steps<'a> {
    Steps { labels, current }
}

impl Steps<'_> {
    fn surface(state: StepState) -> Surface {
        match state {
            StepState::Done | StepState::Current => Surface::Primary,
            StepState::Todo => Surface::Raised,
        }
    }

    fn sync<M: Clone, const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        node: NodeId,
    ) {
        let mut at = cx.tree.first_child(node);
        for (i, name) in self.labels.iter().enumerate() {
            let state = step_state(i, self.current);
            // The circle (a number, or a tick when done), the name, and the rule that follows.
            let Some(circle) = at else { break };
            let style = Style::new()
                .padding(6)
                .align(CrossAlign::Center)
                .background(Self::surface(state))
                .round(Round::Full);
            cx.tree.set_style(circle, style);
            if let Some(num) = cx.tree.first_child(circle) {
                let mut s = SmallText::EMPTY;
                if state == StepState::Done {
                    let _ = write!(s, "+");
                } else {
                    let _ = write!(s, "{}", i + 1);
                }
                cx.tree.set_text(num, s.as_str());
            }
            let label = cx.tree.next_sibling(circle);
            if let Some(l) = label {
                cx.tree.set_text(l, name);
            }
            at = label.and_then(|l| cx.tree.next_sibling(l));
            if i + 1 < self.labels.len() {
                at = at.and_then(|rule| cx.tree.next_sibling(rule));
            }
        }
    }
}

impl<M: Clone> View<M> for Steps<'_> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let bar = cx
            .tree
            .row(parent, Style::new().gap(6).align(CrossAlign::Center))?;
        for (i, name) in self.labels.iter().enumerate() {
            let circle = cx.tree.row(Some(bar), Style::new())?;
            cx.tree.label(Some(circle), "1", TextRole::Caption)?;
            cx.tree.label(Some(bar), name, TextRole::Caption)?;
            if i + 1 < self.labels.len() {
                cx.tree.row(
                    Some(bar),
                    Style::new()
                        .width(Length::Fill(1))
                        .height(Length::Fixed(1))
                        .background(Surface::Border),
                )?;
            }
        }
        self.sync::<M, N, K>(cx, bar);
        Ok(bar)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync::<M, N, K>(cx, node);
    }
}

impl ViewMarker for Steps<'_> {}

// ── Gauge ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// An arc of 270 degrees that fills with a value, with a short text in the middle (a speed, a heart rate, a battery).
#[derive(Clone, Copy, Debug)]
pub struct Gauge {
    permille: u16,
    text: SmallText,
    size: Option<u32>,
}

/// A gauge filled to `permille` thousandths, `text` in the middle.
///
/// `.size(px)` sets the diameter.
///
/// # Example
///
/// ```
/// use fusuma::gauge;
/// let view = gauge(640, "64%").size(96);
/// # fusuma::doc::picture::<(), _>("gauge", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub fn gauge(permille: u16, text: &str) -> Gauge {
    Gauge {
        permille,
        text: SmallText::new(text),
        size: None,
    }
}

impl Gauge {
    /// `px` pixels across (the theme's size by default).
    #[must_use]
    pub const fn size(mut self, px: u32) -> Self {
        self.size = Some(px);
        self
    }

    fn sync<M: Clone, const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        node: NodeId,
    ) {
        cx.tree.set_gauge(node, self.permille);
        cx.tree.set_text(node, self.text.as_str());
        let style = match self.size {
            Some(px) => Style::new()
                .width(Length::Fixed(px))
                .height(Length::Fixed(px)),
            None => Style::new(),
        };
        cx.tree.set_style(node, style);
    }
}

impl<M: Clone> View<M> for Gauge {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.gauge(parent, self.permille, self.text.as_str())?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl ViewMarker for Gauge {}

// ── Spinner, key cap, dismissible alert, rating ─────────────────────────────────────────────────────────────────

/// A quarter ring that turns while it is shown: a load of unknown length. It stands still where the theme has no motion
/// (e-paper), so it never makes a panel refresh for ever.
#[derive(Clone, Copy, Debug)]
pub struct Spinner {
    size: Option<u32>,
}

/// A spinner of the theme's size.
///
/// # Example
///
/// ```
/// use fusuma::{row, spinner, text};
/// let view = row((spinner().size(16), text("Loading")));
/// # fusuma::doc::picture::<(), _>("spinner", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Loading"]);
/// ```
#[must_use]
pub const fn spinner() -> Spinner {
    Spinner { size: None }
}

impl Spinner {
    /// `px` pixels across.
    #[must_use]
    pub const fn size(mut self, px: u32) -> Self {
        self.size = Some(px);
        self
    }

    fn style(&self) -> Style {
        match self.size {
            Some(px) => Style::new()
                .width(Length::Fixed(px))
                .height(Length::Fixed(px)),
            None => Style::new(),
        }
    }
}

impl<M: Clone> View<M> for Spinner {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.spinner(parent)?;
        cx.tree.set_style(node, self.style());
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_style(node, self.style());
    }
}

impl ViewMarker for Spinner {}

/// A key cap: a short label in a small raised box, for shortcuts (`Ctrl`, `Esc`, `OK`).
#[derive(Clone, Copy, Debug)]
pub struct Kbd<'a>(&'a str);

/// A key cap labelled `label`.
///
/// # Example
///
/// ```
/// use fusuma::{kbd, row, text};
/// let view = row((kbd("Ctrl"), kbd("K"), text("to search")));
/// # fusuma::doc::picture::<(), _>("kbd", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Ctrl", "K", "to search"]);
/// ```
#[must_use]
pub const fn kbd(label: &str) -> Kbd<'_> {
    Kbd(label)
}

impl<M: Clone> View<M> for Kbd<'_> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let cap = cx.tree.row(parent, Self::style(cx.theme))?;
        cx.tree.label(Some(cap), self.0, TextRole::Caption)?;
        Ok(cap)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_style(node, Self::style(cx.theme));
        if let Some(l) = cx.tree.first_child(node) {
            cx.tree.set_text(l, self.0);
        }
    }
}

impl Kbd<'_> {
    fn style(theme: &fusuma_ui::Theme) -> Style {
        Style::new()
            .padding(theme.pad_sm())
            .align(CrossAlign::Center)
            .background(Surface::Raised)
            .round(Round::Small)
    }
}

impl ViewMarker for Kbd<'_> {}

/// A block of code or any text that keeps its letters in a grid: the lines in the mono font, in a raised box with a rounded corner.
///
/// # Example
///
/// ```
/// use fusuma::code_block;
/// let view = code_block("let x = 42;");
/// # fusuma::doc::picture::<(), _>("code_block", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["let x = 42;"]);
/// ```
#[must_use]
pub fn code_block<'a, M: Clone + 'a>(source: &'a str) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        column((crate::text(source).code(),))
            .padding(theme.pad_md())
            .background(Surface::Raised)
            .round(Round::Small)
            .align(CrossAlign::Stretch)
    })
}

/// Lines of code that live for ever (a constant, or text built into the program), in the mono font in a raised box with a
/// rounded corner.
///
/// Unlike [`code_block`], which is one line of text, this is a [`paragraph`](super::widgets::paragraph): a newline starts a line, the spaces at the
/// start of a line are kept, and a line wider than the box wraps at a space. It is one node however long the code is.
///
/// # Example
///
/// ```
/// use fusuma::code_view;
/// let view = code_view::<()>("fn main() {\n    run();\n}");
/// # fusuma::doc::picture::<(), _>("code_view", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 2, "the box and its text");
/// ```
#[must_use]
pub fn code_view<M: Clone>(source: &'static str) -> impl View<M> {
    Themed(move |theme: &fusuma_ui::Theme| {
        column((crate::paragraph(source).code(),))
            .padding(theme.pad_md())
            .background(Surface::Raised)
            .round(Round::Small)
            .align(CrossAlign::Stretch)
    })
}

/// An [`alert`] with a close button: pressing it sends `on_dismiss`, and the app stops showing the alert (the view for it
/// is left out, or wrapped in [`show`]).
///
/// # Example
///
/// ```
/// use fusuma::{Tone, dismissible_alert};
/// let view = dismissible_alert(Tone::Warning, "Low battery", "Plug in soon.", ());
/// # fusuma::doc::picture::<(), _>("dismissible_alert", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Low battery"));
/// ```
#[must_use]
pub fn dismissible_alert<'a, M: Clone + 'a>(
    tone: Tone,
    title: &'a str,
    body: &'a str,
    on_dismiss: M,
) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        wrap((
            column((text(title), text(body).caption())).gap(theme.spacing.xs),
            spacer(),
            button("Dismiss").on_press(on_dismiss.clone()),
        ))
        .padding(theme.spacing.md)
        .gap(theme.spacing.md)
        .align(CrossAlign::Center)
        .width(Length::Fill(1))
        .background(Surface::ToneSoft(tone))
        .round(Round::Medium)
    })
}

/// How many stars a [`rating`] has.
pub const STARS: u8 = 5;

/// Five stars, the first `value` of them filled; pressing the n-th sends `on_rate(n)` (pressing the one that is already the
/// value is the app's to treat as clearing it).
///
/// # Example
///
/// ```
/// use fusuma::rating;
/// let stars = 3;
/// let view = rating(stars, |n| n);
/// # fusuma::doc::picture::<u8, _>("rating", &view);
/// let built = fusuma::doc::built::<u8, _>(&view);
/// assert_eq!(built.texts(), ["*", "*", "*", "*", "*"]);
/// ```
#[must_use]
pub fn rating<'a, M: Clone + 'a>(value: u8, on_rate: fn(u8) -> M) -> impl View<M> + 'a {
    let star = move |n: u8| chip("*", value >= n).on_press(on_rate(n));
    row((star(1), star(2), star(3), star(4), star(5))).gap(2)
}

// ── Page dots and carousel ──────────────────────────────────────────────────────────────────────────────────────

/// Small dots, one for each of `count` pages, the current one filled.
#[derive(Clone, Copy, Debug)]
pub struct PageDots {
    count: usize,
    current: usize,
}

/// Dots for `count` pages with `current` marked.
///
/// The dots of a pager or a carousel: one for each page, the current one filled.
///
/// # Example
///
/// ```
/// use fusuma::page_dots;
/// let view = page_dots(5, 2);
/// # fusuma::doc::picture::<(), _>("page_dots", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 6, "a row and its five dots");
/// ```
#[must_use]
pub const fn page_dots(count: usize, current: usize) -> PageDots {
    PageDots { count, current }
}

impl PageDots {
    fn sync<const N: usize, const K: usize, M: Clone>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        node: NodeId,
    ) {
        let mut at = cx.tree.first_child(node);
        for i in 0..self.count {
            let Some(id) = at else { break };
            let on = i == self.current;
            cx.tree.set_style(
                id,
                Style::new()
                    .width(Length::Fixed(if on { 10 } else { 6 }))
                    .height(Length::Fixed(if on { 10 } else { 6 }))
                    .background(if on {
                        Surface::Primary
                    } else {
                        Surface::Border
                    })
                    .round(Round::Full),
            );
            at = cx.tree.next_sibling(id);
        }
    }
}

impl<M: Clone> View<M> for PageDots {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let bar = cx
            .tree
            .row(parent, Style::new().gap(6).align(CrossAlign::Center))?;
        for _ in 0..self.count {
            cx.tree.row(Some(bar), Style::new())?;
        }
        self.sync(cx, bar);
        Ok(bar)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl ViewMarker for PageDots {}

/// One page of `total` at a time, with arrows and dots under it: `content` is the current page's view, `on_page` what an
/// arrow sends (the page it goes to, held to the ends).
///
/// # Example
///
/// ```
/// use fusuma::{carousel, text};
/// let page = 1;
/// let view = carousel(page, 3, |to| to, text("Page two"));
/// # fusuma::doc::picture::<usize, _>("carousel", &view);
/// let built = fusuma::doc::built::<usize, _>(&view);
/// assert!(built.texts().contains(&"Page two"));
/// ```
#[must_use]
pub fn carousel<'a, M: Clone + 'a, V: View<M> + 'a>(
    index: usize,
    total: usize,
    on_page: fn(usize) -> M,
    content: V,
) -> impl View<M> + 'a {
    let last = total.saturating_sub(1);
    let i = index.min(last);
    column((
        content,
        row((
            button("")
                .icon(fusuma_icons::Icon::ChevronLeft)
                .on_press(on_page(i.saturating_sub(1)))
                .enabled(i > 0),
            page_dots(total, i),
            button("")
                .icon(fusuma_icons::Icon::ChevronRight)
                .on_press(on_page((i + 1).min(last)))
                .enabled(i < last),
        ))
        .gap(8)
        .align(CrossAlign::Center),
    ))
    .gap(8)
    .align(CrossAlign::Center)
}

// ── Timeline ────────────────────────────────────────────────────────────────────────────────────────────────────

/// Events one under another along a line: a dot, a title and a caption for each, the ones up to `current` filled.
#[derive(Clone, Copy, Debug)]
pub struct Timeline<'a> {
    items: &'a [(&'a str, &'a str)],
    current: usize,
}

/// A timeline of `(title, caption)` items, the first `current + 1` marked as reached.
///
/// # Example
///
/// ```
/// use fusuma::timeline;
/// let view = timeline(&[("Ordered", "Mon"), ("Shipped", "Tue"), ("Delivered", "Thu")], 1);
/// # fusuma::doc::picture::<(), _>("timeline", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Shipped"));
/// ```
#[must_use]
pub const fn timeline<'a>(items: &'a [(&'a str, &'a str)], current: usize) -> Timeline<'a> {
    Timeline { items, current }
}

impl Timeline<'_> {
    fn sync<const N: usize, const K: usize, M: Clone>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        node: NodeId,
    ) {
        let mut at = cx.tree.first_child(node);
        for (i, (title, caption)) in self.items.iter().enumerate() {
            let Some(item) = at else { break };
            // Row: [dot column (dot, rule)] [text column (title, caption)].
            if let Some(dots) = cx.tree.first_child(item)
                && let Some(dot) = cx.tree.first_child(dots)
            {
                let reached = i <= self.current;
                cx.tree.set_style(
                    dot,
                    Style::new()
                        .width(Length::Fixed(10))
                        .height(Length::Fixed(10))
                        .background(if reached {
                            Surface::Primary
                        } else {
                            Surface::Border
                        })
                        .round(Round::Full),
                );
                if let Some(rule) = cx.tree.next_sibling(dot) {
                    cx.tree.set_hidden(rule, i + 1 == self.items.len());
                }
            }
            if let Some(texts) = cx
                .tree
                .first_child(item)
                .and_then(|d| cx.tree.next_sibling(d))
                && let Some(t) = cx.tree.first_child(texts)
            {
                cx.tree.set_text(t, title);
                if let Some(c) = cx.tree.next_sibling(t) {
                    cx.tree.set_text(c, caption);
                }
            }
            at = cx.tree.next_sibling(item);
        }
    }
}

impl<M: Clone> View<M> for Timeline<'_> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let col = cx.tree.column(parent, Style::new())?;
        for _ in self.items {
            let item = cx
                .tree
                .row(Some(col), Style::new().gap(8).align(CrossAlign::Stretch))?;
            let dots = cx
                .tree
                .column(Some(item), Style::new().align(CrossAlign::Center))?;
            cx.tree.row(Some(dots), Style::new())?;
            cx.tree.row(
                Some(dots),
                Style::new()
                    .width(Length::Fixed(2))
                    .height(Length::Fill(1))
                    .background(Surface::Border),
            )?;
            let texts = cx.tree.column(Some(item), Style::new().gap(2))?;
            cx.tree.label(Some(texts), "", TextRole::Body)?;
            cx.tree.label(Some(texts), "", TextRole::Caption)?;
        }
        self.sync(cx, col);
        Ok(col)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl ViewMarker for Timeline<'_> {}

// ── Table ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// Rows of cells in equal columns under a header: a grid of labels, the header on the raised surface and every other row
/// tinted so a long row can be followed across.
#[derive(Clone, Copy, Debug)]
pub struct Table<'a> {
    headers: &'a [&'a str],
    rows: &'a [&'a [&'a str]],
}

/// A table with `headers` for the columns and `rows` of cells (a row with fewer cells than headers leaves the rest empty; a
/// longer one is cut). The shape (the number of columns and rows) stays the same for as long as the table is shown.
///
/// The table is read-only and sized to its cells: for rows that are chosen, edited or too many for the screen use a list or [`virtual_rows`](crate::virtual_rows).
///
/// # Example
///
/// ```
/// use fusuma::table;
/// let view = table(&["Item", "Qty"], &[&["Bolt", "10"], &["Nut", "25"]]);
/// # fusuma::doc::picture::<(), _>("table", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Bolt"));
/// ```
#[must_use]
pub const fn table<'a>(headers: &'a [&'a str], rows: &'a [&'a [&'a str]]) -> Table<'a> {
    Table { headers, rows }
}

impl Table<'_> {
    fn cols(&self) -> u8 {
        u8::try_from(self.headers.len().clamp(1, 255)).unwrap_or(1)
    }

    fn cell_style(row: usize, theme: &fusuma_ui::Theme) -> Style {
        // Row 0 is the header.
        Style::new().padding(theme.pad_sm()).background(match row {
            0 => Surface::Border,
            r if r % 2 == 1 => Surface::None,
            _ => Surface::Raised,
        })
    }

    fn sync<M: Clone, const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        node: NodeId,
    ) {
        let cols = usize::from(self.cols());
        let mut at = cx.tree.first_child(node);
        for row in 0..=self.rows.len() {
            for col in 0..cols {
                let Some(cell) = at else { return };
                cx.tree.set_style(cell, Self::cell_style(row, cx.theme));
                if let Some(l) = cx.tree.first_child(cell) {
                    let t = if row == 0 {
                        self.headers.get(col).copied()
                    } else {
                        self.rows[row - 1].get(col).copied()
                    };
                    cx.tree.set_text(l, t.unwrap_or(""));
                }
                at = cx.tree.next_sibling(cell);
            }
        }
    }
}

impl<M: Clone> View<M> for Table<'_> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let grid = cx.tree.grid(
            parent,
            self.cols(),
            Style::new()
                .width(Length::Fill(1))
                .align(CrossAlign::Stretch)
                .round(Round::Small),
        )?;
        for row in 0..=self.rows.len() {
            for _ in 0..self.cols() {
                let cell = cx.tree.row(Some(grid), Self::cell_style(row, cx.theme))?;
                cx.tree.label(
                    Some(cell),
                    "",
                    if row == 0 {
                        TextRole::Caption
                    } else {
                        TextRole::Body
                    },
                )?;
            }
        }
        self.sync::<M, N, K>(cx, grid);
        Ok(grid)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync::<M, N, K>(cx, node);
    }
}

impl ViewMarker for Table<'_> {}

// ── Split view ──────────────────────────────────────────────────────────────────────────────────────────────────

/// The bar between two panes: dragged (or moved with the arrow keys) it sends the new position in thousandths.
#[derive(Clone, Copy, Debug)]
pub struct Splitter<M> {
    permille: u16,
    on_change: fn(u16) -> M,
    on_release: Option<M>,
}

impl<M> Splitter<M> {
    /// Also sends `message` when the bar is let go (or an arrow key has moved it): the moment an app lets it settle on a spring.
    #[must_use]
    pub fn on_release(mut self, message: M) -> Self {
        self.on_release = Some(message);
        self
    }
}

/// A splitter at `permille` thousandths, sending what `on_change` makes of the new position.
///
/// # Example
///
/// ```
/// use fusuma::splitter;
/// let view = splitter(500, |permille| permille);
/// # fusuma::doc::picture::<u16, _>("splitter", &view);
/// let built = fusuma::doc::built::<u16, _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub const fn splitter<M>(permille: u16, on_change: fn(u16) -> M) -> Splitter<M> {
    Splitter {
        permille,
        on_change,
        on_release: None,
    }
}

impl<M: Clone> View<M> for Splitter<M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.splitter(parent, self.permille)?;
        cx.msgs.on(node, Handler::Value(self.on_change));
        if let Some(m) = &self.on_release {
            cx.msgs.on(node, Handler::Release(m.clone()));
        }
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        // Not moved under a finger that holds it by a view that lags a frame behind.
        if !cx.tree.is_active(node) {
            cx.tree.set_slider(node, self.permille);
        }
        cx.msgs.on(node, Handler::Value(self.on_change));
        if let Some(m) = &self.on_release {
            cx.msgs.on(node, Handler::Release(m.clone()));
        }
    }
}

impl<M> ViewMarker for Splitter<M> {}

/// Two panes side by side with a draggable bar between them: `permille` of the width goes to `left` (held between 50 and 950, so
/// neither pane can be dragged shut). The app keeps the position and gives it back.
///
/// # Example
///
/// ```
/// use fusuma::{split_view, text};
/// let view = split_view(300, |permille| permille, (text("List"),), (text("Detail"),));
/// # fusuma::doc::picture::<u16, _>("split_view", &view);
/// let built = fusuma::doc::built::<u16, _>(&view);
/// assert_eq!(built.texts(), ["List", "Detail"]);
/// ```
#[must_use]
pub fn split_view<'a, M: Clone + 'a, L: Children<M> + 'a, R: Children<M> + 'a>(
    permille: u16,
    on_change: fn(u16) -> M,
    left: L,
    right: R,
) -> impl View<M> + 'a {
    let p = permille.clamp(50, 950);
    row((
        column(left).width(Length::Fill(p)),
        splitter(p, on_change),
        column(right).width(Length::Fill(1000 - p)),
    ))
    .align(CrossAlign::Stretch)
    .width(Length::Fill(1))
}

/// Two panes one above the other, the same way (`permille` of the height goes to `top`).
///
/// # Example
///
/// ```
/// use fusuma::{split_view_vertical, text};
/// let view = split_view_vertical(600, |permille| permille, (text("Editor"),), (text("Console"),));
/// # fusuma::doc::picture::<u16, _>("split_view_vertical", &view);
/// let built = fusuma::doc::built::<u16, _>(&view);
/// assert_eq!(built.texts(), ["Editor", "Console"]);
/// ```
#[must_use]
pub fn split_view_vertical<'a, M: Clone + 'a, T: Children<M> + 'a, B: Children<M> + 'a>(
    permille: u16,
    on_change: fn(u16) -> M,
    top: T,
    bottom: B,
) -> impl View<M> + 'a {
    let p = permille.clamp(50, 950);
    column((
        column(top).height(Length::Fill(p)),
        splitter(p, on_change),
        column(bottom).height(Length::Fill(1000 - p)),
    ))
    .align(CrossAlign::Stretch)
    .height(Length::Fill(1))
}

// ── Image ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// A picture of straight RGBA bytes that lives for the whole program (flash on a chip, `include_bytes!` on a computer).
#[derive(Clone, Copy, Debug)]
pub struct Image {
    width: u32,
    height: u32,
    rgba: &'static [u8],
    size: Option<(u32, u32)>,
    /// One side given, the other from the picture's shape: (is it the width, the length).
    #[cfg(feature = "box-model")]
    side: Option<(bool, u32)>,
    fit: fusuma_ui::Fit,
    at: fusuma_ui::Anchor,
    smooth: bool,
}

/// An image of `width` x `height` pixels. A picture whose bytes are not `width * height * 4` is left out (the build fails
/// with [`BuildError::BadImage`], which a view reports like any other).
///
/// `rgba` is straight RGBA, 4 bytes a pixel, `width * height * 4` of them. `.fit(..)` and `.anchor(..)` say how it fills a box of another shape; `.boxed(w, h)`, `.wide(w)` and `.high(h)` size the box.
///
/// # Example
///
/// ```
/// use fusuma::image;
/// // A 2 by 1 picture: a red pixel and a blue one.
/// static PIXELS: [u8; 8] = [255, 0, 0, 255, 0, 0, 255, 255];
/// let view = image(2, 1, &PIXELS).boxed(64, 32);
/// # fusuma::doc::picture::<(), _>("image", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub const fn image(width: u32, height: u32, rgba: &'static [u8]) -> Image {
    Image {
        width,
        height,
        rgba,
        size: None,
        #[cfg(feature = "box-model")]
        side: None,
        fit: fusuma_ui::Fit::Own,
        at: fusuma_ui::Anchor::CENTER,
        smooth: false,
    }
}

impl Image {
    /// A box of `width` x `height` pixels for the picture: it sits in the middle, cut to the box.
    #[must_use]
    pub const fn boxed(mut self, width: u32, height: u32) -> Self {
        self.size = Some((width, height));
        self
    }

    /// A box `width` pixels wide and as high as the picture's shape makes it (`aspect-ratio`): a 32 x 20 picture `wide(64)` is 64 x
    /// 40. Needs the box model; without it the picture keeps its own size.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn wide(mut self, width: u32) -> Self {
        self.side = Some((true, width));
        self
    }

    /// A box `height` pixels high and as wide as the picture's shape makes it. Needs the box model.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn high(mut self, height: u32) -> Self {
        self.side = Some((false, height));
        self
    }

    /// How the picture fills its box: stretched (`Fit::Fill`), as big as goes in (`Fit::Contain`), covering it
    /// (`Fit::Cover`), or at its own size (`Fit::Own`, what it is without this).
    #[must_use]
    pub const fn fit(mut self, fit: fusuma_ui::Fit) -> Self {
        self.fit = fit;
        self
    }

    /// Smooths the picture (bilinear) where it is scaled to a box that is not its own size, instead of drawing each pixel as a block
    /// (the default, which pixel art wants). A backend that cannot smooth draws it as it is.
    ///
    /// # Example
    ///
    /// ```
    /// use fusuma::{column, image};
    /// static PIXELS: [u8; 16] = [255; 16];
    /// let view = column((image(2, 2, &PIXELS).boxed(8, 8).fit(fusuma::Fit::Fill).smooth(true),));
    /// let built = fusuma::doc::built::<(), _>(&view);
    /// assert_eq!(built.nodes(), 2);
    /// ```
    #[must_use]
    pub const fn smooth(mut self, on: bool) -> Self {
        self.smooth = on;
        self
    }

    /// Where the picture sits in its box, along each side (`object-position`): the middle by default.
    #[must_use]
    pub const fn anchor(mut self, at: fusuma_ui::Anchor) -> Self {
        self.at = at;
        self
    }

    fn style(&self) -> Style {
        #[cfg(feature = "box-model")]
        if let Some((wide, len)) = self.side {
            let shape = Style::new().aspect(
                self.width.min(65_535) as u16,
                self.height.min(65_535) as u16,
            );
            return if wide {
                shape.width(Length::Fixed(len))
            } else {
                shape.height(Length::Fixed(len))
            };
        }
        match self.size {
            Some((w, h)) => Style::new()
                .width(Length::Fixed(w))
                .height(Length::Fixed(h)),
            None => Style::new(),
        }
    }
}

impl<M: Clone> View<M> for Image {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.image(parent, self.width, self.height, self.rgba)?;
        cx.tree.set_style(node, self.style());
        cx.tree.set_image_fit(node, self.fit);
        cx.tree.set_image_anchor(node, self.at);
        cx.tree.set_image_smooth(node, self.smooth);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_style(node, self.style());
        cx.tree.set_image_fit(node, self.fit);
        cx.tree.set_image_anchor(node, self.at);
        cx.tree.set_image_smooth(node, self.smooth);
    }
}

impl ViewMarker for Image {}

// ── Segmented bar, sprite, tile ─────────────────────────────────────────────────────────────────────────────────

/// A bar of separate ticks, lit up to a level: how much of something is used (context, signal, a job's steps).
#[derive(Clone, Copy, Debug)]
pub struct Segments {
    permille: u16,
    count: u8,
}

/// A segmented bar lit to `permille` thousandths, as many ticks as fit.
///
/// A bar of ticks, as many as fit; `.count(n)` fixes how many.
///
/// # Example
///
/// ```
/// use fusuma::segments;
/// let view = segments(700).count(10);
/// # fusuma::doc::picture::<(), _>("segments", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub const fn segments(permille: u16) -> Segments {
    Segments { permille, count: 0 }
}

impl Segments {
    /// Exactly `count` ticks (as many as fit by default).
    #[must_use]
    pub const fn count(mut self, count: u8) -> Self {
        self.count = count;
        self
    }
}

impl<M: Clone> View<M> for Segments {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        cx.tree.segments(parent, self.permille, self.count)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_segments(node, self.permille, self.count);
    }
}

impl ViewMarker for Segments {}

/// Pixel art in the theme's colours (`#` is the text colour, `o` the main action's, `i s w d` the four tones, `b` the strong border, anything else is empty), drawn as large a whole number of times
/// as its box allows.
#[derive(Clone, Copy, Debug)]
pub struct Sprite {
    art: &'static [&'static str],
    size: Option<(u32, u32)>,
}

/// Pixel art, one string per row.
///
/// Each string is a row of the picture and each character a pixel, in a colour of the theme: `#` the text colour, `o` primary, `i` info, `s` success, `w` warning, `d` danger, `b` the strong border; any other character is clear.
///
/// # Example
///
/// ```
/// use fusuma::sprite;
/// static HEART: [&str; 3] = [".d.d.", "ddddd", "..d.."];
/// let view = sprite(&HEART).boxed(50, 30);
/// # fusuma::doc::picture::<(), _>("sprite", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub const fn sprite(art: &'static [&'static str]) -> Sprite {
    Sprite { art, size: None }
}

impl Sprite {
    /// A box of `width` x `height` pixels; the art is drawn as large as fits it, in the middle.
    #[must_use]
    pub const fn boxed(mut self, width: u32, height: u32) -> Self {
        self.size = Some((width, height));
        self
    }

    fn style(&self) -> Style {
        match self.size {
            Some((w, h)) => Style::new()
                .width(Length::Fixed(w))
                .height(Length::Fixed(h)),
            None => Style::new(),
        }
    }
}

impl<M: Clone> View<M> for Sprite {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.sprite(parent, self.art)?;
        cx.tree.set_style(node, self.style());
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_sprite(node, self.art);
        cx.tree.set_style(node, self.style());
    }
}

impl ViewMarker for Sprite {}

/// A square card for one thing among many (a session, a device, a room): its picture, its name and a line of state under
/// it, centred, `width` wide (the room the theme keeps for its elevation is in it). `active` fills it a step so the one that needs a look
/// stands out.
///
/// A pixel-art picture with a title and a state under it; the `active` one stands out. A touch target for a home or a settings grid.
///
/// # Example
///
/// ```
/// use fusuma::{Length, tile};
/// static LAMP: [&str; 2] = ["www", ".w."];
/// let view = tile(&LAMP, "Lamp", "On", true, Length::Fixed(120));
/// # fusuma::doc::picture::<(), _>("tile", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Lamp"));
/// ```
#[must_use]
pub fn tile<'a, M: Clone + 'a>(
    art: &'static [&'static str],
    title: &'a str,
    state: &'a str,
    active: bool,
    width: Length,
) -> impl View<M> + 'a {
    column((
        sprite(art).boxed(36, 27),
        text(title),
        text(state).caption(),
    ))
    .gap(4)
    .padding(8)
    .width(width)
    .align(CrossAlign::Center)
    .background(if active {
        Surface::Raised
    } else {
        Surface::Surface
    })
    .round(Round::Medium)
    .elevation(fusuma_ui::Elevation::Raised)
}

// ── Select, combobox, tree item ─────────────────────────────────────────────────────────────────────────────────

/// A drop-down: a button that shows the chosen option and, when pressed, a menu of all of them under it.
#[derive(Clone, Copy, Debug)]
pub struct Select<'a, M> {
    options: &'a [&'a str],
    selected: Option<usize>,
    open: bool,
    placeholder: &'a str,
    on_toggle: M,
    on_pick: fn(usize) -> M,
    on_dismiss: M,
}

/// A select over `options` with `selected` chosen, the menu `open` or not. `on_toggle` is what pressing the button sends (the app
/// flips `open`), `on_pick` what choosing an option sends (the app stores it and closes), `on_dismiss` a press outside or
/// Escape (the app closes). The number of options stays the same for as long as it is shown.
///
/// # Example
///
/// ```
/// use fusuma::select;
/// let view = select(&["Small", "Medium", "Large"], Some(1), false, 0, |i| i + 10, 0).placeholder("Size");
/// # fusuma::doc::picture::<usize, _>("select", &view);
/// let built = fusuma::doc::built::<usize, _>(&view);
/// assert!(built.nodes() > 1);
/// ```
#[must_use]
pub const fn select<'a, M>(
    options: &'a [&'a str],
    selected: Option<usize>,
    open: bool,
    on_toggle: M,
    on_pick: fn(usize) -> M,
    on_dismiss: M,
) -> Select<'a, M> {
    Select {
        options,
        selected,
        open,
        placeholder: "Select...",
        on_toggle,
        on_pick,
        on_dismiss,
    }
}

impl<'a, M> Select<'a, M> {
    /// What the button says while nothing is chosen.
    #[must_use]
    pub const fn placeholder(mut self, text: &'a str) -> Self {
        self.placeholder = text;
        self
    }
}

impl<M: Clone> Select<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, group: NodeId) {
        let Some(button) = cx.tree.first_child(group) else {
            return;
        };
        let Some(menu) = cx.tree.next_sibling(button) else {
            return;
        };
        cx.tree.set_style(
            menu,
            Style::new()
                .padding(cx.theme.spacing.sm)
                .gap(cx.theme.spacing.xs)
                .align(CrossAlign::Stretch),
        );
        let shown = self
            .selected
            .and_then(|i| self.options.get(i))
            .copied()
            .unwrap_or(self.placeholder);
        cx.tree.set_text(button, shown);
        cx.tree.set_icon(
            button,
            Some(if self.open {
                fusuma_icons::Icon::ChevronUp
            } else {
                fusuma_icons::Icon::ChevronDown
            }),
        );
        cx.msgs.on(button, Handler::Press(self.on_toggle.clone()));
        let mut at = cx.tree.first_child(menu);
        for (i, name) in self.options.iter().enumerate() {
            let Some(row) = at else { break };
            cx.tree.set_text(row, name);
            cx.tree.set_checked(row, Some(i) == self.selected);
            cx.msgs.on(row, Handler::Press((self.on_pick)(i)));
            at = cx.tree.next_sibling(row);
        }
        cx.msgs.on(menu, Handler::Dismiss(self.on_dismiss.clone()));
        if self.open != cx.tree.is_menu_open(menu) {
            if self.open {
                cx.tree.open_menu(menu, button);
            } else {
                cx.tree.close_menu(menu);
            }
        }
    }
}

impl<M: Clone> View<M> for Select<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let group = cx.tree.column(parent, Style::new())?;
        cx.tree
            .button(Some(group), "", fusuma_ui::ButtonVariant::Secondary)?;
        let menu = cx.tree.menu(Some(group), Style::new())?;
        for name in self.options {
            cx.tree.list_item(Some(menu), name, false)?;
        }
        self.sync(cx, group);
        Ok(group)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Select<'_, M> {}

/// How many suggestions a [`combobox`] shows.
pub const SUGGESTIONS: usize = 5;

/// A text field with a list of suggestions under it: the app filters its options by what was typed and gives the first
/// [`SUGGESTIONS`] of them; pressing one sends `on_pick(index)` (the app puts it in the field and clears the list). The list is
/// part of the page, not a floating menu, so the field keeps the focus while the person types.
///
/// # Example
///
/// ```
/// use fusuma::combobox;
/// let view = combobox("ru", "City", |_| 0, &["Rust City"], |_| 1);
/// # fusuma::doc::picture::<i32, _>("combobox", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert!(built.texts().contains(&"Rust City"));
/// ```
#[must_use]
pub fn combobox<'a, M: Clone + 'a>(
    value: &'a str,
    placeholder: &'static str,
    on_input: fn(&str) -> M,
    suggestions: &'a [&'a str],
    on_pick: fn(usize) -> M,
) -> impl View<M> + 'a {
    Themed(move |theme: &fusuma_ui::Theme| {
        let slot = move |i: usize| {
            let name = suggestions.get(i).copied();
            show(
                name.is_some(),
                button(name.unwrap_or("")).on_press(on_pick(i)),
            )
        };
        column((
            text_field(value)
                .placeholder(placeholder)
                .on_input(on_input),
            column((slot(0), slot(1), slot(2), slot(3), slot(4)))
                .gap(theme.component_spacing().xs)
                .align(CrossAlign::Stretch),
        ))
        .gap(theme.component_spacing().xs)
        .align(CrossAlign::Stretch)
    })
}

/// One row of a tree: indented by `depth`, a triangle that opens and closes it when it has children (`expanded` is `Some`), and
/// the label as a choice. Build a tree by putting a row and then, under `show(expanded, column(..))`, its children's rows one
/// level deeper.
///
/// One row of a tree, `depth` levels in. `expanded` is `None` for a leaf, `Some(open)` for a branch; `on_toggle` opens and closes it, `on_select` chooses it.
///
/// # Example
///
/// ```
/// use fusuma::{column, tree_item};
/// let view = column((
///     tree_item("src", 0, Some(true), false, (), ()),
///     tree_item("main.rs", 1, None, true, (), ()),
/// ));
/// # fusuma::doc::picture::<(), _>("tree_item", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"main.rs"));
/// ```
#[must_use]
pub fn tree_item<'a, M: Clone + 'a>(
    label: &'a str,
    depth: u32,
    expanded: Option<bool>,
    selected: bool,
    on_toggle: M,
    on_select: M,
) -> impl View<M> + 'a {
    row((
        row(()).width(Length::Fixed(depth.saturating_mul(16))),
        // A slot of the same width with a triangle in it or nothing, so a leaf lines up with its folder's label.
        column((show(
            expanded.is_some(),
            button("")
                .icon(if expanded == Some(true) {
                    fusuma_icons::Icon::ChevronDown
                } else {
                    fusuma_icons::Icon::ChevronRight
                })
                .ghost()
                .on_press(on_toggle),
        ),))
        .width(Length::Fixed(40))
        .align(CrossAlign::Stretch),
        item(label, selected).on_select(on_select),
    ))
    .gap(2)
    .align(CrossAlign::Center)
}

/// One row of a navigation tree, as in a showcase sidebar: indented by `depth`, a chevron when it has children (`expanded` is
/// `Some`), the label, and a count or other `badge` at the end. One press, `on_press`, does it all: the app chooses the row and,
/// for a branch, opens it or closes it. Build the tree as a column of rows, with the children of a closed branch left out.
///
/// # Example
///
/// ```
/// use fusuma::{column, nav_row};
/// let view = column((
///     nav_row("Foundations", 0, Some(true), false, "", 1),
///     nav_row("Tokens", 1, Some(false), false, "3", 2),
///     nav_row("Shape", 2, None, true, "", 3),
/// ));
/// # fusuma::doc::picture::<i32, _>("nav_row", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert!(built.texts().contains(&"Tokens"));
/// ```
#[must_use]
pub fn nav_row<'a, M: Clone + 'a>(
    label: &'a str,
    depth: u32,
    expanded: Option<bool>,
    selected: bool,
    badge: &'a str,
    on_press: M,
) -> impl View<M> + 'a {
    let mut it = item(label, selected).on_select(on_press);
    if let Some(open) = expanded {
        it = it.icon(if open {
            fusuma_icons::Icon::ChevronDown
        } else {
            fusuma_icons::Icon::ChevronRight
        });
    }
    row((
        show(
            depth > 0,
            row(()).width(Length::Fixed(depth.saturating_mul(16))),
        ),
        column((it,))
            .width(Length::Fill(1))
            .align(CrossAlign::Stretch),
        show(!badge.is_empty(), text(badge).caption()),
    ))
    .gap(4)
    .align(CrossAlign::Center)
}

// ── Charts ──────────────────────────────────────────────────────────────────────────────────────────────────────

/// A line, area or bar chart of up to [`CHART_MAX`] values, scaled to its height.
#[derive(Clone, Copy, Debug)]
pub struct Chart {
    data: [u8; CHART_MAX],
    len: usize,
    style: ChartStyle,
    size: Option<(u32, u32)>,
    spans: bool,
}

/// `values` scaled to 0 to 255 between `lo` and `hi` (a value outside is held to the ends; `hi <= lo` is all zero), the first
/// [`CHART_MAX`] of them.
///
/// For a chart of your own: the samples a [`line_chart`] draws.
///
/// # Example
///
/// ```
/// use fusuma::scale_samples;
/// let (scaled, n) = scale_samples(&[10, 20, 30], 10, 30);
/// assert_eq!(n, 3);
/// assert_eq!(scaled[..3], [0, 128, 255]);
/// ```
#[must_use]
pub fn scale_samples(values: &[i32], lo: i32, hi: i32) -> ([u8; CHART_MAX], usize) {
    let mut data = [0u8; CHART_MAX];
    let len = values.len().min(CHART_MAX);
    let span = i64::from(hi) - i64::from(lo);
    for (slot, v) in data.iter_mut().zip(values) {
        *slot = if span <= 0 {
            0
        } else {
            let along = (i64::from(*v) - i64::from(lo)).clamp(0, span);
            ((along * 255 + span / 2) / span) as u8
        };
    }
    (data, len)
}

fn chart_of(style: ChartStyle, values: &[i32]) -> Chart {
    let lo = values.iter().copied().min().unwrap_or(0);
    let hi = values.iter().copied().max().unwrap_or(0);
    let (data, len) = scale_samples(values, lo, hi);
    Chart {
        data,
        len,
        style,
        size: None,
        spans: false,
    }
}

/// A line through `values`, scaled between their smallest and largest (change that with [`Chart::range`]).
///
/// The chart is scaled between the smallest and the largest value, or between the two `.range(values, lo, hi)` gives. At most [`CHART_MAX`](fusuma_ui::CHART_MAX) values are drawn.
///
/// # Example
///
/// ```
/// use fusuma::line_chart;
/// let view = line_chart(&[3, 5, 4, 8, 6]).size(300, 80);
/// # fusuma::doc::picture::<(), _>("line_chart", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub fn line_chart(values: &[i32]) -> Chart {
    chart_of(ChartStyle::Line, values)
}

/// The same with the area under the line filled.
///
/// # Example
///
/// ```
/// use fusuma::area_chart;
/// let view = area_chart(&[3, 5, 4, 8, 6]).size(300, 80);
/// # fusuma::doc::picture::<(), _>("area_chart", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub fn area_chart(values: &[i32]) -> Chart {
    chart_of(ChartStyle::Area, values)
}

/// One bar for each value. Bars start at the bottom, so the smallest value is a short bar and not none: give a range from 0
/// with [`Chart::range`] when the bars should show proportions.
///
/// # Example
///
/// ```
/// use fusuma::bar_chart;
/// let values = [3, 5, 4, 8, 6];
/// let view = bar_chart(&values).range(&values, 0, 10);
/// # fusuma::doc::picture::<(), _>("bar_chart", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub fn bar_chart(values: &[i32]) -> Chart {
    chart_of(ChartStyle::Bars, values)
}

impl Chart {
    /// Scales between `lo` and `hi` instead of the data's own smallest and largest, so two charts of the same thing agree and a
    /// bar chart can start at 0. `values` must be the ones the chart was made from.
    #[must_use]
    pub fn range(mut self, values: &[i32], lo: i32, hi: i32) -> Self {
        let (data, len) = scale_samples(values, lo, hi);
        self.data = data;
        self.len = len;
        self
    }

    /// `width` x `height` pixels (the theme's size by default).
    #[must_use]
    pub const fn size(mut self, width: u32, height: u32) -> Self {
        self.size = Some((width, height));
        self
    }

    /// As wide as the room it is in, `height` pixels high (a chart in a card of any width).
    #[must_use]
    pub const fn fill(mut self, height: u32) -> Self {
        self.size = Some((0, height));
        self.spans = true;
        self
    }

    fn sync<M: Clone, const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        node: NodeId,
    ) {
        cx.tree.set_chart(node, self.style, &self.data[..self.len]);
        cx.tree.set_style(
            node,
            match self.size {
                Some((_, h)) if self.spans => {
                    Style::new().width(Length::Fill(1)).height(Length::Fixed(h))
                }
                Some((w, h)) => Style::new()
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(h)),
                None => Style::new(),
            },
        );
    }
}

impl<M: Clone> View<M> for Chart {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.chart(parent, self.style, &self.data[..self.len])?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl ViewMarker for Chart {}
