//! Components from the Dodai set that are made of the views that exist: a tag field, a one-time code input, a range slider, a
//! swatch picker, a file drop zone, a command palette and markdown.
//!
//! Like [`more`](super::more), none adds a node kind. Where a part has to change in number (the tags, the lines of a markdown
//! text) it is a keyed list or is built again when its text changes.

use fusuma_icons::Icon;
#[cfg(feature = "box-model")]
use fusuma_ui::Justify;
use fusuma_ui::{BuildError, CrossAlign, Length, NodeId, Round, Style, Surface, TextRole, Tone};

use super::widgets::{Special, hover_card};
use super::{
    Cx, Imperative, View, ViewMarker, button, chip_group, column, dialog, drop_target, each, icon,
    imperative, navigation_rail, row, search_bar, side_sheet, slider, stamp, stepper, text,
    text_field, wrap,
};
use fusuma_ui::FxSpec;

/// Tags as buttons that wrap, each with a cross to remove it, and a field to type the next one into (Enter adds it).
///
/// The app keeps the tags and the draft: `on_input` gets the whole draft on every edit, `on_add` is sent on Enter (the app
/// adds the draft to its tags and clears it), `on_remove` gets the tag pressed. Tags must differ from each other: they are the
/// keys of the list, so a tag keeps its node while others come and go.
///
/// # Example
///
/// ```
/// use fusuma::tag_field;
/// let view = tag_field(&["rust", "ui"], "wa", |_| 0, 1, |_| 2);
/// # fusuma::doc::picture::<i32, _>("tag_field", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["rust", "ui", "wa"]);
/// ```
#[must_use]
pub fn tag_field<'a, M: Clone + 'a>(
    tags: &'a [&'a str],
    draft: &'a str,
    on_input: fn(&str) -> M,
    on_add: M,
    on_remove: fn(&str) -> M,
) -> impl View<M> + 'a {
    column((
        wrap((each(
            tags,
            |t| stamp(*t),
            move |t| button(t).icon(Icon::X).on_press(on_remove(t)),
        ),))
        .gap(6),
        text_field(draft)
            .placeholder("Add a tag")
            .on_input(on_input)
            .on_submit(on_add),
    ))
    .gap(6)
    .padding(6)
    .align(CrossAlign::Stretch)
    .background(Surface::Raised)
    .round(Round::Medium)
}

/// The most boxes an [`otp_input`] has.
pub const OTP_MAX: usize = 12;

/// The numbers `0..OTP_MAX`, the keys of the boxes.
const SLOTS: [u8; OTP_MAX] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

/// The `i`th character of `text`, as a slice of it, or a space past the end.
fn nth_char(text: &str, i: usize) -> &str {
    text.char_indices()
        .nth(i)
        .map_or(" ", |(at, c)| &text[at..at + c.len_utf8()])
}

/// A one-time code: `len` boxes (at most [`OTP_MAX`]) showing what is typed, the next one marked, and the field the typing goes
/// into under them.
///
/// The app keeps the text and cuts it to `len` when it gets it (the boxes show no more than that).
///
/// # Example
///
/// ```
/// use fusuma::otp_input;
/// let view = otp_input("12", 4, |_| 0);
/// # fusuma::doc::picture::<i32, _>("otp_input", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts()[..4], ["1", "2", " ", " "]);
/// ```
#[must_use]
pub fn otp_input<'a, M: Clone + 'a>(
    value: &'a str,
    len: usize,
    on_input: fn(&str) -> M,
) -> OtpInput<'a, M> {
    let theme = fusuma_ui::Theme::FUSUMA;
    OtpInput {
        value,
        len,
        on_input,
        width: theme
            .control_height
            .saturating_sub(theme.spacing.sm + theme.spacing.xs),
        height: theme.control_height,
        gap: theme.spacing.sm,
    }
}

/// A one-time-code view. Use [`OtpInput::cell_size`] to follow the current theme's control height.
#[derive(Clone, Copy, Debug)]
pub struct OtpInput<'a, M> {
    value: &'a str,
    len: usize,
    on_input: fn(&str) -> M,
    width: u32,
    height: u32,
    gap: u32,
}

impl<'a, M: Clone + 'a> OtpInput<'a, M> {
    /// Sets the size of each code box; the caller can pass its theme's current control height.
    ///
    /// # Example
    ///
    /// ```
    /// let view = fusuma::otp_input("12", 4, |_| 0).cell_size(fusuma::Theme::FUSUMA.control());
    /// assert_eq!(fusuma::doc::built::<i32, _>(&view).texts()[..2], ["1", "2"]);
    /// ```
    #[must_use]
    pub const fn cell_size(mut self, side: u32) -> Self {
        self.width = side;
        self.height = side;
        self
    }

    /// Sets the gap between boxes and above the input field.
    ///
    /// # Example
    ///
    /// ```
    /// let view = fusuma::otp_input("12", 4, |_| 0).gap(fusuma::Theme::FUSUMA.spacing.sm);
    /// assert_eq!(fusuma::doc::built::<i32, _>(&view).texts()[..2], ["1", "2"]);
    /// ```
    #[must_use]
    pub const fn gap(mut self, gap: u32) -> Self {
        self.gap = gap;
        self
    }

    fn view(&self) -> impl View<M> + '_ {
        let (value, len, on_input) = (self.value, self.len.min(OTP_MAX), self.on_input);
        let (width, height, gap) = (self.width, self.height, self.gap);
        let typed = value.chars().count();
        column((
            row((each(
                &SLOTS[..len],
                |i| u32::from(*i),
                move |i| {
                    let i = usize::from(*i);
                    let cell = row((text(nth_char(value, i)),))
                        .width(Length::Fixed(width))
                        .height(Length::Fixed(height))
                        .align(CrossAlign::Center);
                    #[cfg(feature = "box-model")]
                    let cell = cell.justify(Justify::Center);
                    cell.background(if i == typed {
                        Surface::Border
                    } else if i < typed {
                        Surface::Raised
                    } else {
                        Surface::Surface
                    })
                    .round(Round::Small)
                },
            ),))
            .gap(gap),
            text_field(value).placeholder("Code").on_input(on_input),
        ))
        .gap(gap)
    }
}

impl<M> ViewMarker for OtpInput<'_, M> {}

impl<M: Clone> View<M> for OtpInput<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        self.view().build(cx, parent)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.view().rebuild(cx, node);
    }
}

/// The two ends in thousandths put in order: a range whose ends were dragged past each other is the same range.
///
/// # Example
///
/// ```
/// use fusuma::range_ordered;
/// assert_eq!(range_ordered(700, 200), (200, 700));
/// assert_eq!(range_ordered(100, 100), (100, 100));
/// ```
#[must_use]
pub const fn range_ordered(a: u16, b: u16) -> (u16, u16) {
    if a <= b { (a, b) } else { (b, a) }
}

/// A range: two sliders, "From" and "To", each in thousandths. Show the range with [`range_ordered`] where it is used; the ends
/// may cross while they are dragged.
///
/// # Example
///
/// ```
/// use fusuma::range_slider;
/// let view = range_slider(200, 700, |_| 0, |_| 1);
/// # fusuma::doc::picture::<i32, _>("range_slider", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["From", "To"]);
/// ```
#[must_use]
pub fn range_slider<'a, M: Clone + 'a>(
    low: u16,
    high: u16,
    on_low: fn(u16) -> M,
    on_high: fn(u16) -> M,
) -> impl View<M> + 'a {
    column((
        row((
            row((text("From").caption(),)).width(Length::Fixed(36)),
            slider(low).on_change(on_low),
        ))
        .gap(8)
        .align(CrossAlign::Center),
        row((
            row((text("To").caption(),)).width(Length::Fixed(36)),
            slider(high).on_change(on_high),
        ))
        .gap(8)
        .align(CrossAlign::Center),
    ))
    .gap(6)
}

/// The colours a [`swatch_picker`] offers, in the order of its choices: the main colour and the four tones.
pub const SWATCHES: [&str; 5] = ["Primary", "Info", "Success", "Warning", "Danger"];

/// The surface of swatch `i` of [`SWATCHES`] (the main colour past the end).
///
/// # Example
///
/// ```
/// use fusuma::{Surface, Tone, swatch_surface};
/// assert_eq!(swatch_surface(4), Surface::Tone(Tone::Danger));
/// ```
#[must_use]
pub const fn swatch_surface(i: usize) -> Surface {
    match i {
        1 => Surface::Tone(Tone::Info),
        2 => Surface::Tone(Tone::Success),
        3 => Surface::Tone(Tone::Warning),
        4 => Surface::Tone(Tone::Danger),
        _ => Surface::Primary,
    }
}

/// A colour of the design to choose: a square of each, the chosen one larger, and their names as chips to press.
///
/// It chooses among the colours the design has (so it follows the palette), not any colour.
///
/// # Example
///
/// ```
/// use fusuma::swatch_picker;
/// let view = swatch_picker(1, |i| i);
/// # fusuma::doc::picture::<usize, _>("swatch_picker", &view);
/// let built = fusuma::doc::built::<usize, _>(&view);
/// assert_eq!(built.texts(), ["Primary", "Info", "Success", "Warning", "Danger"]);
/// ```
#[must_use]
pub fn swatch_picker<'a, M: Clone + 'a>(
    chosen: usize,
    on_pick: fn(usize) -> M,
) -> impl View<M> + 'a {
    let square = |i: usize| {
        let side = if i == chosen { 32 } else { 20 };
        row(())
            .width(Length::Fixed(side))
            .height(Length::Fixed(side))
            .background(swatch_surface(i))
            .round(Round::Full)
    };
    column((
        row((square(0), square(1), square(2), square(3), square(4)))
            .gap(8)
            .align(CrossAlign::Center)
            .height(Length::Fixed(32)),
        chip_group(&SWATCHES, 1u32 << chosen.min(31), on_pick),
    ))
    .gap(8)
}

/// A place to drop files on: a card with an upload icon and what to do. `on_drop` is sent when something is dropped on it.
///
/// # Example
///
/// ```
/// use fusuma::file_drop;
/// let view = file_drop("Drop files here", ());
/// # fusuma::doc::picture::<(), _>("file_drop", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Drop files here"));
/// ```
#[must_use]
pub fn file_drop<'a, M: Clone + 'a>(label: &'a str, on_drop: M) -> impl View<M> + 'a {
    drop_target(
        column((
            icon(Icon::Upload),
            text(label),
            text("or press to choose").caption(),
        ))
        .gap(6)
        .padding(16)
        .align(CrossAlign::Center)
        .background(Surface::Raised)
        .round(Round::Medium),
        on_drop,
    )
}

/// A search box over a list of commands in a dialog: type to filter (the app filters `commands`), pick one with a press, Enter
/// sends `on_submit`, Escape or a press outside sends `on_dismiss`.
///
/// # Example
///
/// ```
/// use fusuma::command_palette;
/// let view = command_palette(true, "", |_| 0, 1, &["Open", "Save"], 0, |i| 2 + i as i32, 9);
/// # fusuma::doc::picture::<i32, _>("command_palette", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert!(built.texts().contains(&"Save"));
/// ```
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn command_palette<'a, M: Clone + 'a>(
    open: bool,
    query: &'a str,
    on_input: fn(&str) -> M,
    on_submit: M,
    commands: &'a [&'a str],
    chosen: u32,
    on_pick: fn(usize) -> M,
    on_dismiss: M,
) -> impl View<M> + 'a {
    dialog(
        open,
        (
            search_bar(Icon::Command, query, on_input, on_submit),
            navigation_rail(commands, chosen, on_pick),
        ),
    )
    .padding(8)
    .gap(8)
    .width(Length::Fixed(360))
    .on_dismiss(on_dismiss)
}

/// Markdown as views: `#`, `##` and `###` headings, `-` and `*` bullets, fenced code (```), and paragraphs (a blank line ends
/// one); anything else is a paragraph. It is built again when the text changes, and not otherwise.
///
/// No inline marks (`**bold**`, links) yet: they would show as typed.
///
/// # Example
///
/// ```
/// use fusuma::markdown;
/// let view = markdown::<()>("# Title\n\n- one\n- two\n\nSome text.");
/// # fusuma::doc::picture::<(), _>("markdown", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Title", "\u{2022} one", "\u{2022} two", "Some text."]);
/// ```
#[must_use]
pub fn markdown<M: Clone>(source: &str) -> impl View<M> + '_ {
    imperative(Markdown(source))
}

struct Markdown<'a>(&'a str);

impl Markdown<'_> {
    fn fill<M: Clone, const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        col: NodeId,
    ) -> Result<(), BuildError> {
        let mut code: Option<NodeId> = None;
        for line in self.0.lines() {
            if line.trim_start().starts_with("```") {
                code = match code {
                    Some(_) => None,
                    None => Some(
                        cx.tree.column(
                            Some(col),
                            Style::new()
                                .padding(8)
                                .align(CrossAlign::Stretch)
                                .background(Surface::Raised)
                                .round(Round::Small),
                        )?,
                    ),
                };
                continue;
            }
            if let Some(block) = code {
                cx.tree.label(Some(block), line, TextRole::Code)?;
                continue;
            }
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            let heading = t.trim_start_matches('#');
            if heading.len() < t.len() && heading.starts_with(' ') && t.len() - heading.len() <= 3 {
                cx.tree
                    .paragraph(Some(col), heading.trim(), TextRole::Title)?;
            } else if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
                let mut bullet = [0u8; 4];
                let mark = '\u{2022}'.encode_utf8(&mut bullet);
                let mut s = fusuma_ui::SmallText::new(mark);
                s.push_str(" ");
                s.push_str(item);
                cx.tree.paragraph(Some(col), s.as_str(), TextRole::Body)?;
            } else {
                cx.tree.paragraph(Some(col), t, TextRole::Body)?;
            }
        }
        Ok(())
    }
}

impl<M: Clone> Imperative<M> for Markdown<'_> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let col = cx
            .tree
            .column(parent, Style::new().gap(6).align(CrossAlign::Stretch))?;
        self.fill(cx, col)?;
        cx.tree.set_memo(col, stamp(self.0));
        Ok(col)
    }

    fn update<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if cx.tree.memo_of(node) == stamp(self.0) {
            return;
        }
        while let Some(child) = cx.tree.first_child(node) {
            cx.tree.remove(child);
        }
        let _ = self.fill(cx, node);
        cx.tree.set_memo(node, stamp(self.0));
    }
}

/// A tooltip: a short label over the node called `anchor` that opens by itself when the pointer has rested on it for 400 ms
/// and goes when it leaves. It is a [`hover_card`] with a caption in a small panel; `anchor` is a name given with
/// [`named`](crate::named).
///
/// # Example
///
/// ```
/// use fusuma::{Id, button, column, named, tooltip};
/// const SAVE: Id = Id::new(3);
/// let view = column((named(SAVE, button("Save")), tooltip(SAVE, "Save the file")));
/// # fusuma::doc::picture::<(), _>("tooltip", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Save the file"));
/// ```
#[must_use]
pub fn tooltip<'a, M>(anchor: fusuma_ui::Id, label: &'a str) -> Special<(super::Text<'a>,), M> {
    hover_card(anchor, (text(label).caption(),))
        .side(fusuma_ui::Side::Above, fusuma_ui::Align::Center)
        .after_ms(400)
        .padding(6)
}

/// A rich tooltip: a title and a line under it, over the node called `anchor`, opened like a [`tooltip`] but after 600 ms.
///
/// # Example
///
/// ```
/// use fusuma::{Id, button, column, named, rich_tooltip};
/// const SYNC: Id = Id::new(4);
/// let view = column((named(SYNC, button("Sync")), rich_tooltip(SYNC, "Sync", "Pushes every change.")));
/// # fusuma::doc::picture::<(), _>("rich_tooltip", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Sync", "Sync", "Pushes every change."]);
/// ```
#[must_use]
pub fn rich_tooltip<'a, M>(
    anchor: fusuma_ui::Id,
    title: &'a str,
    body: &'a str,
) -> Special<(super::Text<'a>, super::Text<'a>), M> {
    hover_card(anchor, (text(title), text(body).caption()))
        .side(fusuma_ui::Side::Above, fusuma_ui::Align::Center)
        .after_ms(600)
        .padding(8)
        .gap(2)
}

/// `value` moved by `delta` and kept in `min..=max` (it saturates, it does not wrap or overflow).
///
/// # Example
///
/// ```
/// use fusuma::stepped;
/// assert_eq!(stepped(2, 1, 0, 3), 3);
/// assert_eq!(stepped(3, 1, 0, 3), 3);
/// assert_eq!(stepped(0, -1, 0, 3), 0);
/// assert_eq!(stepped(i32::MAX, 1, 0, i32::MAX), i32::MAX);
/// ```
#[must_use]
pub const fn stepped(value: i32, delta: i32, min: i32, max: i32) -> i32 {
    let v = value.saturating_add(delta);
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// A number with a minus and a plus button that keep it in `min..=max`: `on_change` gets the new number. At an end the button
/// for that way sends nothing (the number would not change).
///
/// # Example
///
/// ```
/// use fusuma::number_stepper;
/// let view = number_stepper(3, 0, 10, |n| n);
/// # fusuma::doc::picture::<i32, _>("number_stepper", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert!(built.texts().contains(&"3"));
/// ```
#[must_use]
pub fn number_stepper<M: Clone>(
    value: i32,
    min: i32,
    max: i32,
    on_change: fn(i32) -> M,
) -> super::Stepper<M> {
    let mut digits = [0u8; 12];
    let mut at = digits.len();
    let mut n = i64::from(value);
    let neg = n < 0;
    n = n.abs();
    loop {
        at -= 1;
        digits[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    if neg {
        at -= 1;
        digits[at] = b'-';
    }
    let shown = core::str::from_utf8(&digits[at..]).unwrap_or("0");
    let mut s = stepper(shown);
    if value > min {
        s = s.on_dec(on_change(stepped(value, -1, min, max)));
    }
    if value < max {
        s = s.on_inc(on_change(stepped(value, 1, min, max)));
    }
    s
}

/// A navigation drawer: the destinations as a rail in a sheet that slides in from the left while `open`; a press on one sends
/// `on_pick(index)`, Escape and a press outside send `on_dismiss`.
///
/// # Example
///
/// ```
/// use fusuma::navigation_drawer;
/// let view = navigation_drawer(true, &["Home", "Search"], 0, |i| i as i32, -1);
/// # fusuma::doc::picture::<i32, _>("navigation_drawer", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["Home", "Search"]);
/// ```
#[must_use]
pub fn navigation_drawer<'a, M: Clone + 'a>(
    open: bool,
    labels: &'a [&'a str],
    chosen: u32,
    on_pick: fn(usize) -> M,
    on_dismiss: M,
) -> impl View<M> + 'a {
    side_sheet(open, false, (navigation_rail(labels, chosen, on_pick),))
        .padding(8)
        .on_dismiss(on_dismiss)
}

/// A block of moving light: a shimmer, CRT scanlines, a glow or an aurora, as `spec` says (see [`FxSpec`]). Give it a size
/// with `.width(..)` and `.height(..)`; its period, direction, strength, colour and corners are in the spec, so every one can
/// be changed. A spec with a period of 0 is a still frame, and an effect that does not move asks for no frames.
///
/// # Example
///
/// ```
/// use fusuma::{FxSpec, Length, Sweep, effect};
/// let view = effect::<()>(FxSpec::shimmer().period(900).direction(Sweep::Left))
///     .width(Length::Fixed(120))
///     .height(Length::Fixed(16));
/// # fusuma::doc::picture::<(), _>("effect", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 1);
/// ```
#[must_use]
pub const fn effect<M>(spec: FxSpec) -> super::Hosted<fusuma_ui::Fx, M> {
    super::widget(&fusuma_ui::FX, spec)
}

/// An animated loading placeholder where something will load: the design's own busy look, a chase of light around the border in
/// Cyberdeck and a shimmer band elsewhere. Unlike [`skeleton`](super::skeleton) it moves, so leave it out of e-paper views.
///
/// # Example
///
/// ```
/// use fusuma::{Length, column, loading};
/// let view = column((loading::<()>(Length::Fixed(240), 14), loading::<()>(Length::Fixed(160), 14)));
/// # fusuma::doc::picture::<(), _>("loading", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 3);
/// ```
#[must_use]
pub const fn loading<M>(width: fusuma_ui::Length, height: u32) -> super::Hosted<fusuma_ui::Fx, M> {
    effect(FxSpec::loading())
        .width(width)
        .height(fusuma_ui::Length::Fixed(height))
}
