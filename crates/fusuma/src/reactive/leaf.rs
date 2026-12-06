//! The views that are one widget each: text, a button, a checkbox, a progress bar, a gap.

use core::fmt::{self, Write};

use fusuma_ui::{BuildError, ButtonVariant, Length, NodeId, SmallText, Style, TextRole};

use super::{Cx, Handler, View, ViewMarker};

/// A piece of text. Plain (`text`), or made with `.title()` or `.caption()`.
#[derive(Clone, Copy, Debug)]
pub struct Text<'a> {
    text: &'a str,
    role: TextRole,
}

/// Text in the body size.
///
/// The text is one line in the theme's body size; `.title()`, `.caption()` and `.code()` change its role.
///
/// # Example
///
/// ```
/// use fusuma::{column, text};
/// let view = column((text("Temperature"), text("21.5").title()));
/// # fusuma::doc::picture::<(), _>("text", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Temperature", "21.5"]);
/// ```
#[must_use]
pub const fn text(text: &str) -> Text<'_> {
    Text {
        text,
        role: TextRole::Body,
    }
}

impl Text<'_> {
    /// As a heading.
    #[must_use]
    pub const fn title(mut self) -> Self {
        self.role = TextRole::Title;
        self
    }

    /// Small and muted.
    #[must_use]
    pub const fn caption(mut self) -> Self {
        self.role = TextRole::Caption;
        self
    }

    /// Fixed-width, for code.
    #[must_use]
    pub const fn code(mut self) -> Self {
        self.role = TextRole::Code;
        self
    }
}

impl<M: Clone> View<M> for Text<'_> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        cx.tree.label(parent, self.text, self.role)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.tree.is_label(node) {
            cx.replace(self, node);
            return;
        }
        cx.tree.set_text_role(node, self.role);
        cx.tree.set_text(node, self.text);
    }
}

/// Text made by formatting, in a buffer on the stack (no allocation); longer than the widget keeps is cut.
#[derive(Clone, Copy, Debug)]
pub struct FmtText {
    buf: SmallText,
    role: TextRole,
}

/// Text from `format_args!`, in the body size.
///
/// It formats into the node's own buffer: no allocation, and the node keeps the last 64 bytes (250 with `long-text`).
///
/// # Example
///
/// ```
/// use fusuma::{column, text_fmt};
/// let steps = 8412;
/// let view = column((text_fmt(format_args!("{steps} steps")),));
/// # fusuma::doc::picture::<(), _>("text_fmt", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["8412 steps"]);
/// ```
#[must_use]
pub fn text_fmt(args: fmt::Arguments<'_>) -> FmtText {
    let mut buf = SmallText::EMPTY;
    let _ = buf.write_fmt(args);
    FmtText {
        buf,
        role: TextRole::Body,
    }
}

impl FmtText {
    /// As a heading.
    #[must_use]
    pub const fn title(mut self) -> Self {
        self.role = TextRole::Title;
        self
    }

    /// Small and muted.
    #[must_use]
    pub const fn caption(mut self) -> Self {
        self.role = TextRole::Caption;
        self
    }
}

impl<M: Clone> View<M> for FmtText {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        cx.tree.label(parent, self.buf.as_str(), self.role)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.tree.is_label(node) {
            cx.replace(self, node);
            return;
        }
        cx.tree.set_text_role(node, self.role);
        cx.tree.set_text(node, self.buf.as_str());
    }
}

/// A button.
#[derive(Clone, Debug)]
pub struct Button<'a, M> {
    text: &'a str,
    variant: ButtonVariant,
    on_press: Option<M>,
    enabled: bool,
    icon: Option<fusuma_icons::Icon>,
    filled: bool,
}

/// A button with `text`, secondary until [`Button::primary`].
///
/// Press it with a pointer, a finger, or Enter and Space on the focused button; `.on_press(message)` says what is sent. `.primary()`, `.ghost()`, `.danger()` and `.tonal()` change its variant, `.icon(..)` puts an icon before the text, `.enabled(false)` greys it out.
///
/// # Example
///
/// ```
/// use fusuma::{button, row};
/// #[derive(Clone)]
/// enum Msg { Save, Cancel }
/// let view = row((
///     button("Cancel").on_press(Msg::Cancel),
///     button("Save").primary().on_press(Msg::Save),
/// ));
/// # fusuma::doc::picture::<Msg, _>("button", &view);
/// let built = fusuma::doc::built::<Msg, _>(&view);
/// assert_eq!(built.texts(), ["Cancel", "Save"]);
/// ```
#[must_use]
pub const fn button<M>(text: &str) -> Button<'_, M> {
    Button {
        text,
        variant: ButtonVariant::Secondary,
        on_press: None,
        enabled: true,
        icon: None,
        filled: false,
    }
}

impl<'a, M> Button<'a, M> {
    /// The main action's look.
    #[must_use]
    pub fn primary(mut self) -> Self {
        self.variant = ButtonVariant::Primary;
        self
    }

    /// A quiet look: no fill and no outline until the pointer is over it.
    #[must_use]
    pub fn ghost(mut self) -> Self {
        self.variant = ButtonVariant::Ghost;
        self
    }

    /// For what cannot be taken back: filled with the danger colour.
    #[must_use]
    pub fn danger(mut self) -> Self {
        self.variant = ButtonVariant::Danger;
        self
    }

    /// A softer main action: the brand colour thinned out, with the brand colour for the label.
    #[must_use]
    pub fn tonal(mut self) -> Self {
        self.variant = ButtonVariant::Tonal;
        self
    }

    /// Sends `message` when pressed.
    #[must_use]
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }

    /// Whether it can be used (it is by default).
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Fills in the icon (its closed shapes as well as its outline): a chosen state, a liked heart. An outline when not.
    #[must_use]
    pub const fn icon_filled(mut self, filled: bool) -> Self {
        self.filled = filled;
        self
    }

    /// An icon before the text.
    #[must_use]
    pub const fn icon(mut self, icon: fusuma_icons::Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl<M: Clone> Button<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_text(node, self.text);
        cx.tree.set_variant(node, self.variant);
        cx.tree.set_enabled(node, self.enabled);
        cx.tree.set_icon(node, self.icon);
        cx.tree.set_icon_filled(node, self.filled);
        if let Some(m) = &self.on_press {
            cx.msgs.on(node, Handler::Press(m.clone()));
        }
    }
}

impl<M: Clone> View<M> for Button<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.button(parent, self.text, self.variant)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.tree.is_button(node) {
            cx.replace(self, node);
            return;
        }
        self.sync(cx, node);
    }
}

/// A checkbox.
#[derive(Clone, Copy, Debug)]
pub struct Checkbox<'a, M> {
    text: &'a str,
    checked: bool,
    enabled: bool,
    on_toggle: Option<fn(bool) -> M>,
}

/// A checkbox with `text`, ticked or not.
///
/// `.on_toggle(f)` sends what `f` makes of the new state; the app keeps the state and gives it back on the next view.
///
/// # Example
///
/// ```
/// use fusuma::{checkbox, column};
/// let view = column((checkbox("Remember me", true).on_toggle(|on| on), checkbox("Subscribe", false).on_toggle(|on| on)));
/// # fusuma::doc::picture::<bool, _>("checkbox", &view);
/// let built = fusuma::doc::built::<bool, _>(&view);
/// assert_eq!(built.texts(), ["Remember me", "Subscribe"]);
/// ```
#[must_use]
pub const fn checkbox<M>(text: &str, checked: bool) -> Checkbox<'_, M> {
    Checkbox {
        text,
        checked,
        enabled: true,
        on_toggle: None,
    }
}

impl<M> Checkbox<'_, M> {
    /// Whether it can be used (it can by default).
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Sends a message made from the new state (`fn(bool) -> M`, such as a variant of the message enum) when it is
    /// toggled.
    #[must_use]
    pub const fn on_toggle(mut self, f: fn(bool) -> M) -> Self {
        self.on_toggle = Some(f);
        self
    }
}

impl<M: Clone> Checkbox<'_, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_text(node, self.text);
        cx.tree.set_checked(node, self.checked);
        cx.tree.set_enabled(node, self.enabled);
        if let Some(f) = self.on_toggle {
            cx.msgs.on(node, Handler::Toggle(f));
        }
    }
}

impl<M: Clone> View<M> for Checkbox<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.checkbox(parent, self.text, self.checked)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.tree.is_checkbox(node) {
            cx.replace(self, node);
            return;
        }
        self.sync(cx, node);
    }
}

/// A progress bar, `permille` thousandths full, as wide as its parent gives it.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    permille: u16,
    height: Option<u32>,
}

/// A progress bar.
///
/// `permille` is thousandths: 0 is empty and 1000 is full. `.tall(px)` makes the bar thicker.
///
/// # Example
///
/// ```
/// use fusuma::{column, progress, Length};
/// let view = column((progress(250), progress(1000).tall(12))).gap(8).width(Length::Fill(1));
/// # fusuma::doc::picture::<(), _>("progress", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 3);
/// ```
#[must_use]
pub const fn progress(permille: u16) -> Progress {
    Progress {
        permille,
        height: None,
    }
}

impl Progress {
    /// `px` tall. A design that draws a box-shaped progress round its edge (cyberdeck) does so from here; others show a
    /// bar in the middle.
    #[must_use]
    pub const fn tall(self, px: u32) -> Self {
        Self {
            height: Some(px),
            ..self
        }
    }
}

impl<M: Clone> View<M> for Progress {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.progress_bar(parent, self.permille)?;
        let style = Style::new().width(Length::Fill(1));
        cx.tree.set_style(
            node,
            match self.height {
                Some(h) => style.height(Length::Fixed(h)),
                None => style,
            },
        );
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.tree.is_progress(node) {
            cx.replace(self, node);
            return;
        }
        cx.tree.set_progress(node, self.permille);
    }
}

/// Empty room that grows to fill what is left (a spring).
#[derive(Clone, Copy, Debug)]
pub struct Spacer;

/// A spring.
///
/// It takes the room that is left in a row or a column: put it between two children to push them apart.
///
/// # Example
///
/// ```
/// use fusuma::{button, row, spacer};
/// let view = row((button("Back"), spacer(), button("Next")));
/// # fusuma::doc::picture::<(), _>("spacer", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Back", "Next"]);
/// ```
#[must_use]
pub const fn spacer() -> Spacer {
    Spacer
}

impl<M: Clone> View<M> for Spacer {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        cx.tree.spacer(
            parent,
            Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
        )
    }

    fn rebuild<const N: usize, const K: usize>(&self, _: &mut Cx<'_, M, N, K>, _: NodeId) {}
}

impl ViewMarker for Text<'_> {}
impl ViewMarker for FmtText {}
impl<M> ViewMarker for Button<'_, M> {}
impl<M> ViewMarker for Checkbox<'_, M> {}
impl ViewMarker for Progress {}
impl ViewMarker for Spacer {}
impl<C> ViewMarker for HostSurface<C> {}

/// A message that shows for a while (see `Task::toast`), out of the flow. Give it a name with `named` so a task can find
/// it.
#[derive(Clone, Copy, Debug)]
pub struct Toast;

/// A toast, hidden until a task shows one.
///
/// A task shows it (`Task::toast`); it fades out by itself.
///
/// # Example
///
/// ```
/// use fusuma::{column, text, toast};
/// let view = column((text("Inbox"), toast()));
/// # fusuma::doc::picture::<(), _>("toast", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Inbox"]);
/// ```
#[must_use]
pub const fn toast() -> Toast {
    Toast
}

impl<M: Clone> View<M> for Toast {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        cx.tree.toast(parent)
    }

    fn rebuild<const N: usize, const K: usize>(&self, _: &mut Cx<'_, M, N, K>, _: NodeId) {}
}

impl ViewMarker for Toast {}

/// A place the host fills: a video, a camera, a map, a native view. It takes the room it is given and draws nothing itself; the
/// host finds where it is in `Shell::layers`. What is put inside it with [`over`](HostSurface::over) is laid out as a
/// column and drawn over what the host shows (the controls of a player, a caption).
#[derive(Clone, Copy, Debug)]
pub struct HostSurface<C = ()> {
    id: u32,
    style: Style,
    children: C,
}

/// A surface the host knows as `id`, filling its parent until `size` says otherwise.
///
/// The host draws into it (a video, a map, a 3D view) and the rest of the interface lies over it where `over` says.
///
/// # Example
///
/// ```
/// use fusuma::{Length, column, host_surface};
/// let view = column((host_surface(1).size(Length::Fixed(240), Length::Fixed(60)),));
/// # fusuma::doc::picture::<(), _>("host_surface", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 2);
/// ```
#[must_use]
pub const fn host_surface(id: u32) -> HostSurface {
    HostSurface {
        id,
        style: Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
        children: (),
    }
}

impl<C> HostSurface<C> {
    /// `width` by `height`.
    #[must_use]
    pub fn size(self, width: Length, height: Length) -> Self {
        Self {
            style: Style::new().width(width).height(height),
            ..self
        }
    }

    /// Puts `children` inside the surface, laid out as a column, over what the host shows. Use a `spacer` to push controls
    /// to the bottom.
    #[must_use]
    pub fn over<D>(self, children: D) -> HostSurface<D> {
        HostSurface {
            id: self.id,
            style: self.style,
            children,
        }
    }
}

impl<M: Clone, C: super::Children<M>> View<M> for HostSurface<C> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.surface(parent, self.id, self.style)?;
        self.children.build_all(cx, node)?;
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_style(node, self.style);
        self.children.rebuild_all(cx, node);
    }
}
