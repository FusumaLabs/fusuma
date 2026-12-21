//! Views for the rest of the widgets: radio buttons, switches, sliders, text fields, list rows, tabs, wrapped text,
//! scrolling lists, dialogs, menus, and the gestures a view can listen for.

use fusuma_ui::{
    BuildError, ButtonVariant, CrossAlign, Length, NodeId, Style, Swipe, SwipeDir, TextRole,
};

use super::{Children, Cx, Handler, View, ViewMarker};

/// A radio button: ticked or not; a group is the radio buttons that share a parent, one ticked at most.
#[derive(Clone, Copy, Debug)]
pub struct Radio<'a, M> {
    text: &'a str,
    checked: bool,
    on_select: Option<M>,
}

/// A radio button.
///
/// Radios that belong together are one choice: the app keeps which is chosen and gives `checked` to each.
///
/// # Example
///
/// ```
/// use fusuma::{column, radio};
/// let chosen = 1;
/// let view = column((
///     radio("Small", chosen == 0).on_select(0),
///     radio("Medium", chosen == 1).on_select(1),
///     radio("Large", chosen == 2).on_select(2),
/// ));
/// # fusuma::doc::picture::<i32, _>("radio", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["Small", "Medium", "Large"]);
/// ```
#[must_use]
pub const fn radio<M>(text: &str, checked: bool) -> Radio<'_, M> {
    Radio {
        text,
        checked,
        on_select: None,
    }
}

impl<M> Radio<'_, M> {
    /// Sends `message` when it is chosen.
    #[must_use]
    pub fn on_select(mut self, message: M) -> Self {
        self.on_select = Some(message);
        self
    }
}

impl<M: Clone> Radio<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_text(node, self.text);
        cx.tree.set_checked(node, self.checked);
        if let Some(m) = &self.on_select {
            cx.msgs.on(node, Handler::Press(m.clone()));
        }
    }
}

impl<M: Clone> View<M> for Radio<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.radio(parent, self.text, self.checked)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Radio<'_, M> {}

/// A switch.
#[derive(Clone, Copy, Debug)]
pub struct Switch<'a, M> {
    text: &'a str,
    on: bool,
    on_toggle: Option<fn(bool) -> M>,
}

/// A switch with `text`, on or off.
///
/// `.on_toggle(f)` sends what `f` makes of the new state.
///
/// # Example
///
/// ```
/// use fusuma::{column, switch};
/// let view = column((switch("Wi-Fi", true).on_toggle(|on| on),));
/// # fusuma::doc::picture::<bool, _>("switch", &view);
/// let built = fusuma::doc::built::<bool, _>(&view);
/// assert_eq!(built.texts(), ["Wi-Fi"]);
/// ```
#[must_use]
pub const fn switch<M>(text: &str, on: bool) -> Switch<'_, M> {
    Switch {
        text,
        on,
        on_toggle: None,
    }
}

impl<M> Switch<'_, M> {
    /// Sends a message made from the new state when it is toggled.
    #[must_use]
    pub const fn on_toggle(mut self, f: fn(bool) -> M) -> Self {
        self.on_toggle = Some(f);
        self
    }
}

impl<M: Clone> Switch<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_text(node, self.text);
        cx.tree.set_checked(node, self.on);
        if let Some(f) = self.on_toggle {
            cx.msgs.on(node, Handler::Toggle(f));
        }
    }
}

impl<M: Clone> View<M> for Switch<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.switch(parent, self.text, self.on)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Switch<'_, M> {}

/// A slider, `permille` thousandths along.
#[derive(Clone, Copy, Debug)]
pub struct Slider<M> {
    permille: u16,
    on_change: Option<fn(u16) -> M>,
}

/// A slider.
///
/// `permille` is thousandths, 0 to 1000. A drag, the wheel and the arrow keys change it; `.on_change(f)` sends what `f` makes of the new value.
///
/// # Example
///
/// ```
/// use fusuma::{column, slider};
/// let view = column((slider(300).on_change(|permille| permille),));
/// # fusuma::doc::picture::<u16, _>("slider", &view);
/// let built = fusuma::doc::built::<u16, _>(&view);
/// assert_eq!(built.nodes(), 2);
/// ```
#[must_use]
pub const fn slider<M>(permille: u16) -> Slider<M> {
    Slider {
        permille,
        on_change: None,
    }
}

impl<M> Slider<M> {
    /// Sends a message made from the new position (thousandths) when it moves.
    #[must_use]
    pub const fn on_change(mut self, f: fn(u16) -> M) -> Self {
        self.on_change = Some(f);
        self
    }
}

impl<M: Clone> Slider<M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        // A slider that is being dragged is not moved under the finger by a view that lags a frame behind.
        if !cx.tree.is_active(node) {
            cx.tree.set_slider(node, self.permille);
        }
        if let Some(f) = self.on_change {
            cx.msgs.on(node, Handler::Value(f));
        }
    }
}

impl<M: Clone> View<M> for Slider<M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.slider(parent, self.permille)?;
        cx.tree.set_style(node, Style::new().width(Length::Fill(1)));
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Slider<M> {}

/// A text field (one line, or a text area with [`TextField::rows`]). The view gives the value; the tree keeps the caret, the selection and the undo; every change
/// the user makes is a message with the new text, and the program's state becomes the value again.
#[derive(Clone, Copy, Debug)]
pub struct TextField<'a, M> {
    value: &'a str,
    placeholder: &'static str,
    on_input: Option<fn(&str) -> M>,
    on_submit: Option<M>,
    rows: u8,
}

/// A text field holding `value`.
///
/// One line of text (`.rows(n)` makes it an area of `n` lines). `.on_input(f)` sends the whole new text on every edit, `.on_submit(message)` the Enter key; `.placeholder(..)` shows while it is empty. The app keeps the text and gives it back, so it can refuse or change what was typed.
///
/// # Example
///
/// ```
/// use fusuma::{column, text_field};
/// let name = "Ada";
/// let view = column((text_field(name).placeholder("Your name").on_input(|_| ()),));
/// # fusuma::doc::picture::<(), _>("text_field", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 2);
/// ```
#[must_use]
pub const fn text_field<M>(value: &str) -> TextField<'_, M> {
    TextField {
        value,
        placeholder: "",
        on_input: None,
        on_submit: None,
        rows: 0,
    }
}

impl<M> TextField<'_, M> {
    /// Shown, muted, while it is empty.
    #[must_use]
    pub const fn placeholder(mut self, text: &'static str) -> Self {
        self.placeholder = text;
        self
    }

    /// Makes it a text area of `rows` lines (at least 2): Enter breaks the line instead of submitting, Up and Down move between
    /// lines. The text is kept like a field's, at most [`fusuma_ui::INPUT_CAP`] bytes, breaks included.
    #[must_use]
    pub const fn rows(mut self, rows: u8) -> Self {
        self.rows = rows;
        self
    }

    /// Sends `message` when Enter is pressed in the field.
    #[must_use]
    pub fn on_submit(mut self, message: M) -> Self {
        self.on_submit = Some(message);
        self
    }

    /// Sends a message made from the new text whenever it changes.
    #[must_use]
    pub const fn on_input(mut self, f: fn(&str) -> M) -> Self {
        self.on_input = Some(f);
        self
    }
}

impl<M: Clone> TextField<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        // Only when it differs: the user's own typing comes back as the value, and setting it again would move the caret.
        if cx.tree.text(node) != Some(self.value) {
            cx.tree.set_text(node, self.value);
        }
        cx.tree.set_placeholder(node, self.placeholder);
        if let Some(f) = self.on_input {
            cx.msgs.on(node, Handler::Text(f));
        }
        if let Some(m) = &self.on_submit {
            cx.msgs.on(node, Handler::Press(m.clone()));
        }
    }
}

impl<M: Clone> View<M> for TextField<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = if self.rows > 0 {
            cx.tree.text_area(parent, self.value, self.rows)?
        } else {
            cx.tree.text_input(parent, self.value)?
        };
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for TextField<'_, M> {}

/// A row of a list or a menu.
#[derive(Clone, Copy, Debug)]
pub struct Item<'a, M> {
    text: &'a str,
    selected: bool,
    icon: Option<fusuma_icons::Icon>,
    on_select: Option<M>,
}

/// A list row.
///
/// A row of a list: chosen or not, pressed to choose it. `.icon(..)` puts an icon before the text.
///
/// # Example
///
/// ```
/// use fusuma::{column, item};
/// let view = column((item("Inbox", true).on_select(0), item("Sent", false).on_select(1)));
/// # fusuma::doc::picture::<i32, _>("item", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["Inbox", "Sent"]);
/// ```
#[must_use]
pub const fn item<M>(text: &str, selected: bool) -> Item<'_, M> {
    Item {
        text,
        selected,
        icon: None,
        on_select: None,
    }
}

impl<M> Item<'_, M> {
    /// Sends `message` when it is chosen (or pressed, in a menu).
    #[must_use]
    pub fn on_select(mut self, message: M) -> Self {
        self.on_select = Some(message);
        self
    }

    /// An icon before the text.
    #[must_use]
    pub const fn icon(mut self, icon: fusuma_icons::Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl<M: Clone> Item<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_text(node, self.text);
        cx.tree.set_icon(node, self.icon);
        cx.tree.set_checked(node, self.selected);
        if let Some(m) = &self.on_select {
            cx.msgs.on(node, Handler::Press(m.clone()));
        }
    }
}

impl<M: Clone> View<M> for Item<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.list_item(parent, self.text, self.selected)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Item<'_, M> {}

/// A tab.
#[derive(Clone, Copy, Debug)]
pub struct Tab<'a, M> {
    text: &'a str,
    selected: bool,
    icon: Option<fusuma_icons::Icon>,
    enabled: bool,
    on_select: Option<M>,
}

/// A tab of a tab bar.
///
/// Put tabs in a [`tab_bar`]; the chosen one has the bar under it.
///
/// # Example
///
/// ```
/// use fusuma::{tab, tab_bar};
/// let view = tab_bar((tab("Day", true).on_select(0), tab("Week", false).on_select(1)));
/// # fusuma::doc::picture::<i32, _>("tab", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["Day", "Week"]);
/// ```
#[must_use]
pub const fn tab<M>(text: &str, selected: bool) -> Tab<'_, M> {
    Tab {
        text,
        selected,
        icon: None,
        enabled: true,
        on_select: None,
    }
}

impl<M> Tab<'_, M> {
    /// Sends `message` when it is chosen.
    #[must_use]
    pub fn on_select(mut self, message: M) -> Self {
        self.on_select = Some(message);
        self
    }

    /// An icon before the text.
    #[must_use]
    pub const fn icon(mut self, icon: fusuma_icons::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Whether this tab may be selected or focused. Tabs are enabled by default.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl<M: Clone> Tab<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_text(node, self.text);
        cx.tree.set_icon(node, self.icon);
        cx.tree.set_enabled(node, self.enabled);
        cx.tree.set_checked(node, self.selected);
        if let Some(m) = &self.on_select {
            cx.msgs.on(node, Handler::Press(m.clone()));
        }
    }
}

impl<M: Clone> View<M> for Tab<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.tab(parent, self.icon, self.text, self.selected)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<M> ViewMarker for Tab<'_, M> {}

/// Wrapped text that lives for ever (a constant), as wide as its parent gives it.
#[derive(Clone, Copy, Debug)]
pub struct Paragraph {
    text: &'static str,
    role: TextRole,
    lines: u8,
}

/// A paragraph.
///
/// It wraps at the width its parent gives it, breaks a word that is too long, and follows the text direction. The text is `'static`: for text that changes use [`text_fmt`](crate::text_fmt) or a field.
///
/// # Example
///
/// ```
/// use fusuma::{column, paragraph};
/// let view = column((paragraph("A paragraph wraps at the width it is given, and grows as tall as it needs.").caption(),));
/// # fusuma::doc::picture::<(), _>("paragraph", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 2);
/// ```
#[must_use]
pub const fn paragraph(text: &'static str) -> Paragraph {
    Paragraph {
        text,
        role: TextRole::Body,
        lines: 0,
    }
}

impl Paragraph {
    /// Shows at most `lines` lines; the last ends in an ellipsis when there is more text (`-webkit-line-clamp`). 0 is all of it.
    ///
    /// # Example
    ///
    /// ```
    /// use fusuma::{column, paragraph};
    /// let view = column((paragraph("One two three four five six seven eight nine ten.").lines(2),));
    /// let built = fusuma::doc::built::<(), _>(&view);
    /// assert_eq!(built.nodes(), 2);
    /// ```
    #[must_use]
    pub const fn lines(mut self, lines: u8) -> Self {
        self.lines = lines;
        self
    }

    /// In the small, quiet type of a caption or a hint, which wraps where `text(..).caption()` is cut off.
    #[must_use]
    pub const fn caption(mut self) -> Self {
        self.role = TextRole::Caption;
        self
    }

    /// In the fixed-width font, for lines of code: a newline starts a line and the spaces at the start of one are kept.
    ///
    /// # Example
    ///
    /// ```
    /// use fusuma::{column, paragraph};
    /// let view = column((paragraph("fn main() {\n    run();\n}").code(),));
    /// let built = fusuma::doc::built::<(), _>(&view);
    /// assert_eq!(built.nodes(), 2);
    /// ```
    #[must_use]
    pub const fn code(mut self) -> Self {
        self.role = TextRole::Code;
        self
    }
}

impl<M: Clone> View<M> for Paragraph {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let id = cx.tree.paragraph_static(parent, self.text, self.role)?;
        cx.tree.set_max_lines(id, self.lines);
        Ok(id)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_paragraph_static(node, self.text);
        cx.tree.set_max_lines(node, self.lines);
    }
}

impl ViewMarker for Paragraph {}

/// An icon as a view of its own.
#[derive(Clone, Copy, Debug)]
pub struct IconView(fusuma_icons::Icon, bool);

/// An icon, as an outline (see [`IconView::filled`]).
///
/// The icons are Lucide's, linked only when asked for (`icons` feature), so an icon is a small cost on a chip.
///
/// # Example
///
/// ```
/// use fusuma::{Icon, icon, row};
/// let view = row((icon(Icon::Home), icon(Icon::Settings).filled(true)));
/// # fusuma::doc::picture::<(), _>("icon", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 3);
/// ```
#[must_use]
pub const fn icon(icon: fusuma_icons::Icon) -> IconView {
    IconView(icon, false)
}

impl IconView {
    /// Whether the icon is filled in (its closed shapes as well as its outline), as for a chosen item; an outline when
    /// not, which is how it starts.
    #[must_use]
    pub const fn filled(self, filled: bool) -> Self {
        Self(self.0, filled)
    }

    fn glyph(&self) -> char {
        if self.1 {
            self.0.glyph_filled()
        } else {
            self.0.glyph()
        }
    }
}

impl<M: Clone> View<M> for IconView {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        cx.tree.icon_filled(parent, self.0, self.1)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let mut buf = [0u8; 4];
        cx.tree.set_text(node, self.glyph().encode_utf8(&mut buf));
    }
}

impl ViewMarker for IconView {}

/// What a container made by [`scroll`] or [`tab_bar`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Scroll,
    ScrollX,
    TabBar,
    Dialog,
    Sheet,
    /// A side sheet, on the right when true.
    Side(bool),
    Menu,
    Hover,
}

/// A container with a window onto taller content, a tab bar, a dialog or a menu.
#[derive(Clone, Copy, Debug)]
pub struct Special<C, M> {
    kind: Kind,
    style: Style,
    children: C,
    open: bool,
    anchor: Option<fusuma_ui::Id>,
    on_dismiss: Option<M>,
    /// A hover card: the side of its anchor, how it lines up, and the wait in milliseconds.
    hover: (fusuma_ui::Side, fusuma_ui::Align, u16),
    /// A scroll container: what to show at rest.
    cue: fusuma_ui::Cue,
    /// A snapping scroll container: which part of a child it rests on.
    snap: fusuma_ui::SnapAlign,
    snap_more: (bool, u8),
}

/// A column that scrolls when its content is taller than it is (give it a height).
///
/// Give it a height. It scrolls with a drag, the wheel and the focus (a focused widget out of sight is brought in). Its scrollbar shows while it moves and fades after. For a row that scrolls sideways see [`scroll_x`]; for a very long list see [`virtual_list`](crate::virtual_list).
///
/// # Example
///
/// ```
/// use fusuma::{Length, button, column, scroll};
/// let view = column((scroll((button("One"), button("Two"), button("Three"))).height(Length::Fixed(96)),));
/// # fusuma::doc::picture::<(), _>("scroll", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["One", "Two", "Three"]);
/// ```
#[must_use]
pub const fn scroll<C, M>(children: C) -> Special<C, M> {
    Special {
        kind: Kind::Scroll,
        style: Style::DEFAULT,
        children,
        open: true,
        anchor: None,
        on_dismiss: None,
        hover: HOVER,
        cue: fusuma_ui::Cue::None,
        snap: fusuma_ui::SnapAlign::Start,
        snap_more: (false, 0),
    }
}

/// A row that scrolls sideways when its content is wider than it is (give it a width): a strip of cards, a wide table. It is
/// left to right; a drag that is mostly up or down goes to the column that holds it.
///
/// # Example
///
/// ```
/// use fusuma::{Length, button, column, scroll_x};
/// let view = column((scroll_x((button("One"), button("Two"), button("Three"))).width(Length::Fixed(200)),));
/// # fusuma::doc::picture::<(), _>("scroll_x", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["One", "Two", "Three"]);
/// ```
#[must_use]
pub const fn scroll_x<C, M>(children: C) -> Special<C, M> {
    Special {
        kind: Kind::ScrollX,
        style: Style::DEFAULT,
        children,
        open: true,
        anchor: None,
        on_dismiss: None,
        hover: HOVER,
        cue: fusuma_ui::Cue::None,
        snap: fusuma_ui::SnapAlign::Start,
        snap_more: (false, 0),
    }
}

/// A row that gives each of its tabs an equal share.
///
/// # Example
///
/// ```
/// use fusuma::{tab, tab_bar};
/// let view = tab_bar((tab("A", true).on_select(()), tab("B", false).on_select(())));
/// # fusuma::doc::picture::<(), _>("tab_bar", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["A", "B"]);
/// ```
#[must_use]
pub const fn tab_bar<C, M>(children: C) -> Special<C, M> {
    Special {
        kind: Kind::TabBar,
        style: Style::DEFAULT,
        children,
        open: true,
        anchor: None,
        on_dismiss: None,
        hover: HOVER,
        cue: fusuma_ui::Cue::None,
        snap: fusuma_ui::SnapAlign::Start,
        snap_more: (false, 0),
    }
}

/// A modal dialog, open or not.
///
/// While `open` it lies over the page, dims it, takes the focus and gives it back when it closes; Escape and a press outside send what `.on_dismiss(..)` says. Closed it takes no room, but it keeps its place in the tree, so what is in it keeps its state.
///
/// # Example
///
/// ```
/// use fusuma::{button, column, dialog, text};
/// let open = true;
/// let view = dialog(open, (column((text("Delete this file?"), button("Delete").danger())).gap(8).padding(16),)).on_dismiss(());
/// # fusuma::doc::picture::<(), _>("dialog", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Delete this file?", "Delete"]);
/// ```
#[must_use]
pub const fn dialog<C, M>(open: bool, children: C) -> Special<C, M> {
    Special {
        kind: Kind::Dialog,
        style: Style::DEFAULT,
        children,
        open,
        anchor: None,
        on_dismiss: None,
        hover: HOVER,
        cue: fusuma_ui::Cue::None,
        snap: fusuma_ui::SnapAlign::Start,
        snap_more: (false, 0),
    }
}

/// A bottom sheet, open or not: a modal panel on the bottom edge, as wide as the screen and as tall as its content.
///
/// # Example
///
/// ```
/// use fusuma::{bottom_sheet, button, column, text};
/// let view = bottom_sheet(true, (column((text("Share"), button("Copy link"))).gap(8).padding(16),)).on_dismiss(());
/// # fusuma::doc::picture::<(), _>("bottom_sheet", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Share", "Copy link"]);
/// ```
#[must_use]
pub const fn bottom_sheet<C, M>(open: bool, children: C) -> Special<C, M> {
    Special {
        kind: Kind::Sheet,
        style: Style::DEFAULT,
        children,
        open,
        anchor: None,
        on_dismiss: None,
        hover: HOVER,
        cue: fusuma_ui::Cue::None,
        snap: fusuma_ui::SnapAlign::Start,
        snap_more: (false, 0),
    }
}

/// A side sheet (a drawer): a panel on the left or, with `right`, the right edge, as tall as the screen and as wide as its content (at
/// most four fifths of it). Modal like [`dialog`]: the screen is dimmed behind it and a press outside sends `on_dismiss`.
///
/// # Example
///
/// ```
/// use fusuma::{button, column, side_sheet, text};
/// let view = side_sheet(true, false, (column((text("Menu"), button("Settings"))).gap(8).padding(16),)).on_dismiss(());
/// # fusuma::doc::picture::<(), _>("side_sheet", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Menu", "Settings"]);
/// ```
#[must_use]
pub const fn side_sheet<C, M>(open: bool, right: bool, children: C) -> Special<C, M> {
    Special {
        kind: Kind::Side(right),
        style: Style::DEFAULT,
        children,
        open,
        anchor: None,
        on_dismiss: None,
        hover: HOVER,
        cue: fusuma_ui::Cue::None,
        snap: fusuma_ui::SnapAlign::Start,
        snap_more: (false, 0),
    }
}

const HOVER: (fusuma_ui::Side, fusuma_ui::Align, u16) =
    (fusuma_ui::Side::Below, fusuma_ui::Align::Center, 500);

/// A hover card: a panel that opens by itself under the node called `anchor` when the pointer has rested on it for half a second,
/// and closes when it leaves the anchor and the card. It is not modal. Move it with `.side(..)` and `.after_ms(..)`.
///
/// `anchor` is a name given with [`named`](crate::named).
///
/// # Example
///
/// ```
/// use fusuma::{Id, button, column, hover_card, named, text};
/// const AVATAR: Id = Id::new(7);
/// let view = column((
///     named(AVATAR, button("Ada")),
///     hover_card(AVATAR, (text("Ada Lovelace"),)),
/// ));
/// # fusuma::doc::picture::<(), _>("hover_card", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Ada Lovelace"));
/// ```
#[must_use]
pub const fn hover_card<C, M>(anchor: fusuma_ui::Id, children: C) -> Special<C, M> {
    Special {
        kind: Kind::Hover,
        style: Style::DEFAULT,
        children,
        open: false,
        anchor: Some(anchor),
        on_dismiss: None,
        hover: HOVER,
        cue: fusuma_ui::Cue::None,
        snap: fusuma_ui::SnapAlign::Start,
        snap_more: (false, 0),
    }
}

/// A menu that hangs from the node called `anchor` while it is open.
///
/// A press on a row closes it; Escape and a press outside send `.on_dismiss(..)`.
///
/// # Example
///
/// ```
/// use fusuma::{Id, button, column, menu};
/// const MORE: Id = Id::new(1);
/// let view = column((
///     fusuma::named(MORE, button("More")),
///     menu(true, MORE, (button("Rename").on_press(()), button("Delete").on_press(()))).on_dismiss(()),
/// ));
/// # fusuma::doc::picture::<(), _>("menu", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.texts().contains(&"Rename"));
/// ```
#[must_use]
pub const fn menu<C, M>(open: bool, anchor: fusuma_ui::Id, children: C) -> Special<C, M> {
    Special {
        kind: Kind::Menu,
        style: Style::DEFAULT,
        children,
        open,
        anchor: Some(anchor),
        on_dismiss: None,
        hover: HOVER,
        cue: fusuma_ui::Cue::None,
        snap: fusuma_ui::SnapAlign::Start,
        snap_more: (false, 0),
    }
}

impl<C, M> Special<C, M> {
    /// Name a tab bar for assistive technology. Apply after its layout modifiers.
    /// On other special containers the name is ignored.
    #[must_use]
    pub fn accessible_label(self, label: &str) -> LabelledTabBar<C, M> {
        LabelledTabBar {
            inner: self,
            label: fusuma_ui::SmallText::new(label),
        }
    }

    /// A scroll container shows a [`Cue`](fusuma_ui::Cue) at rest when there is more than shows (a faint bar, a fade at the cut ends, or both), so
    /// it says that it scrolls; by default the bar shows while the content moves and then fades. Does nothing for the other kinds.
    ///
    /// # Example
    ///
    /// ```
    /// use fusuma::{Length, button, column, scroll};
    /// let view = column((scroll((button("One"), button("Two"))).height(Length::Fixed(30)).cue(fusuma::Cue::Bar),));
    /// let built = fusuma::doc::built::<(), _>(&view);
    /// assert_eq!(built.texts(), ["One", "Two"]);
    /// ```
    #[must_use]
    pub const fn cue(mut self, on: fusuma_ui::Cue) -> Self {
        self.cue = on;
        self
    }

    /// A snapping scroll container (see `Style::snap`) rests with the middle or the end of a child at the middle or the end of its
    /// window instead of the start (CSS `scroll-snap-align`). Does nothing for the other kinds.
    ///
    /// # Example
    ///
    /// ```
    /// use fusuma::{Length, button, column, scroll};
    /// let view = column((scroll((button("One"), button("Two"))).height(Length::Fixed(30)).snap_align(fusuma::SnapAlign::Center),));
    /// let built = fusuma::doc::built::<(), _>(&view);
    /// assert_eq!(built.texts(), ["One", "Two"]);
    /// ```
    #[must_use]
    pub const fn snap_align(mut self, how: fusuma_ui::SnapAlign) -> Self {
        self.snap = how;
        self
    }

    /// Makes a snapping container snap only when a rest place is near where it would stop (CSS `proximity`), and keeps `pad`
    /// pixels of room at the window's edge a child rests against (CSS `scroll-padding`).
    ///
    /// # Example
    ///
    /// ```
    /// use fusuma::{Length, button, column, scroll};
    /// let view = column((scroll((button("One"), button("Two"))).height(Length::Fixed(30)).snap_loosely(8),));
    /// let built = fusuma::doc::built::<(), _>(&view);
    /// assert_eq!(built.texts(), ["One", "Two"]);
    /// ```
    #[must_use]
    pub const fn snap_loosely(mut self, pad: u8) -> Self {
        self.snap_more = (true, pad);
        self
    }

    /// Room around the children.
    #[must_use]
    pub fn padding(mut self, px: u32) -> Self {
        self.style = self.style.padding(px);
        self
    }

    /// Room between the children.
    #[must_use]
    pub fn gap(mut self, px: u32) -> Self {
        self.style = self.style.gap(px);
        self
    }

    /// The width.
    #[must_use]
    pub fn width(mut self, length: Length) -> Self {
        self.style = self.style.width(length);
        self
    }

    /// The height.
    #[must_use]
    pub fn height(mut self, length: Length) -> Self {
        self.style = self.style.height(length);
        self
    }

    /// How the children line up across the axis.
    #[must_use]
    pub fn align(mut self, align: CrossAlign) -> Self {
        self.style = self.style.align(align);
        self
    }

    /// The surface it is painted on.
    #[must_use]
    pub fn background(mut self, surface: fusuma_ui::Surface) -> Self {
        self.style = self.style.background(surface);
        self
    }

    /// How round its corners are.
    #[must_use]
    pub fn round(mut self, round: fusuma_ui::Round) -> Self {
        self.style = self.style.round(round);
        self
    }

    /// Which side of its anchor a hover card sits on, and how it lines up with it.
    #[must_use]
    pub const fn side(mut self, side: fusuma_ui::Side, align: fusuma_ui::Align) -> Self {
        self.hover.0 = side;
        self.hover.1 = align;
        self
    }

    /// How long the pointer rests on the anchor before a hover card opens.
    #[must_use]
    pub const fn after_ms(mut self, ms: u16) -> Self {
        self.hover.2 = ms;
        self
    }

    /// Sends `message` when a dialog or menu is dismissed (a press outside, Escape).
    #[must_use]
    pub fn on_dismiss(mut self, message: M) -> Self {
        self.on_dismiss = Some(message);
        self
    }
}

impl<M: Clone, C: Children<M>> Special<C, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        // A menu's rows and a tab bar's tabs stretch across it, as the tree builds them.
        let style = match self.kind {
            Kind::Menu | Kind::TabBar => self.style.align(CrossAlign::Stretch),
            _ => self.style,
        };
        cx.tree.set_style(node, style);
        match self.kind {
            Kind::Dialog | Kind::Sheet | Kind::Side(_) => {
                if self.open != cx.tree.is_dialog_open(node) {
                    if self.open {
                        cx.tree.open_dialog(node);
                    } else {
                        cx.tree.close_dialog(node);
                    }
                }
            }
            Kind::Menu => {
                if self.open != cx.tree.is_menu_open(node) {
                    if self.open {
                        if let Some(anchor) = self.anchor.and_then(|id| cx.tree.find(id)) {
                            cx.tree.open_menu(node, anchor);
                        }
                    } else {
                        cx.tree.close_menu(node);
                    }
                }
            }
            Kind::Hover => {
                cx.tree.set_popover_side(node, self.hover.0, self.hover.1);
                if let Some(anchor) = self.anchor.and_then(|id| cx.tree.find(id)) {
                    cx.tree.open_on_hover(node, anchor, self.hover.2);
                }
            }
            Kind::Scroll | Kind::ScrollX => {
                cx.tree.set_scroll_cue(node, self.cue);
                cx.tree.set_snap_align(node, self.snap);
                cx.tree.set_snap_proximity(node, self.snap_more.0);
                cx.tree.set_scroll_padding(node, self.snap_more.1);
            }
            Kind::TabBar => {}
        }
        if let Some(m) = &self.on_dismiss {
            cx.msgs.on(node, Handler::Dismiss(m.clone()));
        }
    }
}

impl<M: Clone, C: Children<M>> View<M> for Special<C, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = match self.kind {
            Kind::Scroll => cx.tree.scroll(parent, self.style)?,
            Kind::ScrollX => cx.tree.scroll_x(parent, self.style)?,
            Kind::TabBar => cx.tree.tab_bar(parent, self.style)?,
            Kind::Dialog => cx.tree.dialog(parent, self.style)?,
            Kind::Sheet => cx.tree.bottom_sheet(parent, self.style)?,
            Kind::Side(right) => cx.tree.side_sheet(parent, right, self.style)?,
            Kind::Menu => cx.tree.menu(parent, self.style)?,
            Kind::Hover => cx
                .tree
                .popover(parent, self.hover.0, self.hover.1, self.style)?,
        };
        self.children.build_all(cx, node)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.children.rebuild_all(cx, node);
        self.sync(cx, node);
    }
}

impl<C, M> ViewMarker for Special<C, M> {}

/// A tab bar with an accessible name, without adding storage to other special containers.
#[derive(Clone, Copy, Debug)]
pub struct LabelledTabBar<C, M> {
    inner: Special<C, M>,
    label: fusuma_ui::SmallText,
}

impl<M: Clone, C: Children<M>> View<M> for LabelledTabBar<C, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.inner.build(cx, parent)?;
        cx.tree.set_tab_bar_label(node, self.label.as_str());
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.inner.rebuild(cx, node);
        cx.tree.set_tab_bar_label(node, self.label.as_str());
    }
}

impl<C, M> ViewMarker for LabelledTabBar<C, M> {}

/// The axes a swipe is listened for on, and what it sends.
type SwipeHandler<M> = (Swipe, fn(SwipeDir) -> M);

/// A view that listens for a long press and a swipe on its node.
#[derive(Clone, Copy, Debug)]
pub struct Gestures<V, M> {
    view: V,
    long_press: Option<M>,
    swipe: Option<SwipeHandler<M>>,
}

/// `view`, listening for gestures: add `.on_long_press(..)` and `.on_swipe(..)`.
///
/// # Example
///
/// ```
/// use fusuma::{button, gestures};
/// let view = gestures(button("Photo").on_press(())).on_long_press(());
/// # fusuma::doc::picture::<(), _>("gestures", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Photo"]);
/// ```
#[must_use]
pub const fn gestures<V, M>(view: V) -> Gestures<V, M> {
    Gestures {
        view,
        long_press: None,
        swipe: None,
    }
}

impl<V, M> Gestures<V, M> {
    /// Sends `message` when the node is pressed and held.
    #[must_use]
    pub fn on_long_press(mut self, message: M) -> Self {
        self.long_press = Some(message);
        self
    }

    /// Sends a message made from the direction when a press travels far enough along `axes`.
    #[must_use]
    pub const fn on_swipe(mut self, axes: Swipe, f: fn(SwipeDir) -> M) -> Self {
        self.swipe = Some((axes, f));
        self
    }
}

impl<M: Clone, V: View<M>> Gestures<V, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_long_press(node, self.long_press.is_some());
        cx.tree
            .set_swipe(node, self.swipe.map_or(Swipe::Off, |(axes, _)| axes));
        if let Some(m) = &self.long_press {
            cx.msgs.on(node, Handler::LongPress(m.clone()));
        }
        if let Some((_, f)) = self.swipe {
            cx.msgs.on(node, Handler::Swipe(f));
        }
    }
}

impl<M: Clone, V: View<M>> View<M> for Gestures<V, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let now = cx.rebuild(&self.view, node);
        self.sync(cx, now);
        cx.publish(node, now);
    }
}

impl<V, M> ViewMarker for Gestures<V, M> {}

/// A button that is primary or not, by a condition (a small convenience for a toggle that looks different when on).
///
/// Shorthand for choosing between `ButtonVariant::Primary` and `Secondary` from a condition.
///
/// # Example
///
/// ```
/// use fusuma::{ButtonVariant, variant};
/// assert_eq!(variant(true), ButtonVariant::Primary);
/// assert_eq!(variant(false), ButtonVariant::Secondary);
/// ```
#[must_use]
pub const fn variant(primary: bool) -> ButtonVariant {
    if primary {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Secondary
    }
}

/// A view that can be picked up and dragged, or that takes what is dropped on it (see [`draggable`] and [`drop_target`]).
#[derive(Clone, Copy, Debug)]
pub struct Dnd<V, M> {
    view: V,
    on_start: Option<M>,
    on_cancel: Option<M>,
    on_drop: Option<M>,
}

/// `view`, which can be picked up when a press on it travels: `on_start` is what picking it up sends (the app remembers
/// what is being carried), and [`Dnd::on_cancel`] what ending the drag over nothing sends. A press that does not travel is
/// still a click.
///
/// # Example
///
/// ```
/// use fusuma::{button, draggable};
/// let view = draggable(button("Card"), ());
/// # fusuma::doc::picture::<(), _>("draggable", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Card"]);
/// ```
#[must_use]
pub const fn draggable<V, M>(view: V, on_start: M) -> Dnd<V, M> {
    Dnd {
        view,
        on_start: Some(on_start),
        on_cancel: None,
        on_drop: None,
    }
}

/// `view`, which takes what is dropped on it: `on_drop` is what a drop sends (the app moves what it was carrying, which it
/// remembered when the drag started). It is outlined while a drag is over it.
///
/// # Example
///
/// ```
/// use fusuma::{drop_target, text};
/// let view = drop_target(text("Drop here"), ());
/// # fusuma::doc::picture::<(), _>("drop_target", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Drop here"]);
/// ```
#[must_use]
pub const fn drop_target<V, M>(view: V, on_drop: M) -> Dnd<V, M> {
    Dnd {
        view,
        on_start: None,
        on_cancel: None,
        on_drop: Some(on_drop),
    }
}

impl<V, M> Dnd<V, M> {
    /// Sends `message` when a drag from this view ends without a drop.
    #[must_use]
    pub fn on_cancel(mut self, message: M) -> Self {
        self.on_cancel = Some(message);
        self
    }

    /// Also takes drops, sending `message` (a view that can be carried and also be dropped on).
    #[must_use]
    pub fn on_drop(mut self, message: M) -> Self {
        self.on_drop = Some(message);
        self
    }
}

impl<M: Clone, V: View<M>> Dnd<V, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_draggable(node, self.on_start.is_some());
        cx.tree.set_drop_target(node, self.on_drop.is_some());
        if let Some(m) = &self.on_start {
            cx.msgs.on(node, Handler::DragStart(m.clone()));
        }
        if let Some(m) = &self.on_cancel {
            cx.msgs.on(node, Handler::DragCancel(m.clone()));
        }
        if let Some(m) = &self.on_drop {
            cx.msgs.on(node, Handler::Drop(m.clone()));
        }
    }
}

impl<M: Clone, V: View<M>> View<M> for Dnd<V, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let now = cx.rebuild(&self.view, node);
        self.sync(cx, now);
        cx.publish(node, now);
    }
}

impl<V, M> ViewMarker for Dnd<V, M> {}
