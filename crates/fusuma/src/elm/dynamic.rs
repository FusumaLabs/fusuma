//! A screen described as data: [`Ui`], a tree of widgets made at run time (a form read from a file, a layout the server
//! sends, a screen a user designed). Needs an allocator (the `alloc` feature); the typed views never do.
//!
//! A `Ui` is a [`View`](super::View) like any other: it goes in the children of a `column` or is what a program's `view`
//! returns, and each time it is given again the nodes it made are changed to match (the ones whose kind did not change keep
//! their text, focus and scroll; the ones whose kind did are replaced). A widget that answers the user carries a number of
//! its own (`id`), so that one function makes the message for every field of a form.

use alloc::string::String;
use alloc::vec::Vec;

use fusuma_ui::{BuildError, NodeId};

use super::{
    Cx, Handler, View, ViewMarker, button, card, checkbox, column, divider, progress, row, slider,
    spacer, switch, text, text_field,
};

/// A widget, or a box of widgets, described as data.
#[derive(Clone, Debug)]
pub enum Ui<M> {
    /// Body text.
    Text(String),
    /// A title.
    Title(String),
    /// Small, quiet text.
    Caption(String),
    /// A button; `primary` for the main action of a screen.
    Button {
        /// Its text.
        label: String,
        /// Whether it is the main action.
        primary: bool,
        /// What it sends.
        on_press: Option<M>,
    },
    /// A checkbox. `on_toggle` makes the message from `id` and the new state.
    Checkbox {
        /// Its text.
        label: String,
        /// Whether it is checked.
        checked: bool,
        /// Which field it is.
        id: u16,
        /// The message from the field's `id` and the new state.
        on_toggle: fn(u16, bool) -> M,
    },
    /// A switch. `on_toggle` makes the message from `id` and the new state.
    Switch {
        /// Its text.
        label: String,
        /// Whether it is on.
        on: bool,
        /// Which field it is.
        id: u16,
        /// The message from the field's `id` and the new state.
        on_toggle: fn(u16, bool) -> M,
    },
    /// A slider, in thousandths.
    Slider {
        /// Where the knob is, 0 to 1000.
        permille: u16,
        /// Which field it is.
        id: u16,
        /// The message from the field's `id` and the new value.
        on_change: fn(u16, u16) -> M,
    },
    /// A text field.
    TextField {
        /// What it holds.
        value: String,
        /// Which field it is.
        id: u16,
        /// The message from the field's `id` and its text.
        on_input: fn(u16, &str) -> M,
    },
    /// A progress bar, in thousandths.
    Progress(u16),
    /// A line between parts.
    Divider,
    /// Room that takes what is left.
    Spacer,
    /// Children one under the other.
    Column {
        /// Pixels between children.
        gap: u32,
        /// The children.
        children: Vec<Ui<M>>,
    },
    /// Children side by side.
    Row {
        /// Pixels between children.
        gap: u32,
        /// The children.
        children: Vec<Ui<M>>,
    },
    /// Children on a card.
    Card {
        /// Pixels between children.
        gap: u32,
        /// The children.
        children: Vec<Ui<M>>,
    },
}

impl<M> Ui<M> {
    /// Body text.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// A title.
    pub fn title(text: impl Into<String>) -> Self {
        Self::Title(text.into())
    }

    /// Small, quiet text.
    pub fn caption(text: impl Into<String>) -> Self {
        Self::Caption(text.into())
    }

    /// A button that sends `on_press`.
    pub fn button(label: impl Into<String>, on_press: M) -> Self {
        Self::Button {
            label: label.into(),
            primary: false,
            on_press: Some(on_press),
        }
    }

    /// The same button as the main action of the screen (no effect on other nodes).
    #[must_use]
    pub fn primary(mut self) -> Self {
        if let Self::Button { primary, .. } = &mut self {
            *primary = true;
        }
        self
    }

    /// A checkbox.
    pub fn checkbox(
        label: impl Into<String>,
        checked: bool,
        id: u16,
        on_toggle: fn(u16, bool) -> M,
    ) -> Self {
        Self::Checkbox {
            label: label.into(),
            checked,
            id,
            on_toggle,
        }
    }

    /// A switch.
    pub fn switch(
        label: impl Into<String>,
        on: bool,
        id: u16,
        on_toggle: fn(u16, bool) -> M,
    ) -> Self {
        Self::Switch {
            label: label.into(),
            on,
            id,
            on_toggle,
        }
    }

    /// A slider.
    pub const fn slider(permille: u16, id: u16, on_change: fn(u16, u16) -> M) -> Self {
        Self::Slider {
            permille,
            id,
            on_change,
        }
    }

    /// A text field.
    pub fn text_field(value: impl Into<String>, id: u16, on_input: fn(u16, &str) -> M) -> Self {
        Self::TextField {
            value: value.into(),
            id,
            on_input,
        }
    }

    /// Children one under the other.
    pub const fn column(children: Vec<Self>) -> Self {
        Self::Column { gap: 0, children }
    }

    /// Children side by side.
    pub const fn row(children: Vec<Self>) -> Self {
        Self::Row { gap: 0, children }
    }

    /// Children on a card.
    pub const fn card(children: Vec<Self>) -> Self {
        Self::Card { gap: 0, children }
    }

    /// Pixels between the children of a column, row or card (no effect on other nodes).
    #[must_use]
    pub fn gap(mut self, px: u32) -> Self {
        if let Self::Column { gap, .. } | Self::Row { gap, .. } | Self::Card { gap, .. } = &mut self
        {
            *gap = px;
        }
        self
    }

    /// The number written on the node this builds.
    const fn tag(&self) -> u8 {
        match self {
            Self::Text(_) => 1,
            Self::Title(_) => 2,
            Self::Caption(_) => 3,
            Self::Button { .. } => 4,
            Self::Checkbox { .. } => 5,
            Self::Switch { .. } => 6,
            Self::Slider { .. } => 7,
            Self::TextField { .. } => 8,
            Self::Progress(_) => 9,
            Self::Divider => 10,
            Self::Spacer => 11,
            Self::Column { .. } => 12,
            Self::Row { .. } => 13,
            Self::Card { .. } => 14,
        }
    }
}

impl<M> Ui<M> {
    /// Calls `f` on this node and then on every node under it: to put the app's current values into a screen read from a file
    /// (the file gives its shape and first values; the state has the rest).
    pub fn walk_mut(&mut self, f: &mut impl FnMut(&mut Self)) {
        f(self);
        if let Self::Column { children, .. }
        | Self::Row { children, .. }
        | Self::Card { children, .. } = self
        {
            for c in children {
                c.walk_mut(f);
            }
        }
    }
}

impl<M: Clone> Ui<M> {
    /// Builds the node of this kind under `parent`, with the handler of a widget that answers the user.
    fn make<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = match self {
            Self::Text(s) => View::<M>::build(&text(s), cx, parent)?,
            Self::Title(s) => View::<M>::build(&text(s).title(), cx, parent)?,
            Self::Caption(s) => View::<M>::build(&text(s).caption(), cx, parent)?,
            Self::Button {
                label,
                primary,
                on_press,
            } => {
                let b = button(label);
                let b = if *primary { b.primary() } else { b };
                let b = match on_press {
                    Some(m) => b.on_press(m.clone()),
                    None => b,
                };
                b.build(cx, parent)?
            }
            Self::Checkbox { label, checked, .. } => {
                View::<M>::build(&checkbox(label, *checked), cx, parent)?
            }
            Self::Switch { label, on, .. } => View::<M>::build(&switch(label, *on), cx, parent)?,
            Self::Slider { permille, .. } => View::<M>::build(&slider(*permille), cx, parent)?,
            Self::TextField { value, .. } => View::<M>::build(&text_field(value), cx, parent)?,
            Self::Progress(p) => View::<M>::build(&progress(*p), cx, parent)?,
            Self::Divider => View::<M>::build(&divider(), cx, parent)?,
            Self::Spacer => View::<M>::build(&spacer(), cx, parent)?,
            Self::Column { gap, children } => {
                column(children.as_slice()).gap(*gap).build(cx, parent)?
            }
            Self::Row { gap, children } => row(children.as_slice()).gap(*gap).build(cx, parent)?,
            Self::Card { gap, children } => {
                card(children.as_slice()).gap(*gap).build(cx, parent)?
            }
        };
        self.handle(cx, node);
        Ok(node)
    }

    /// Changes `node`, which was made from this kind, to match; returns the node (another one if a view in it replaced it).
    fn change<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        node: NodeId,
    ) -> NodeId {
        let now = match self {
            Self::Text(s) => cx.rebuild(&text(s), node),
            Self::Title(s) => cx.rebuild(&text(s).title(), node),
            Self::Caption(s) => cx.rebuild(&text(s).caption(), node),
            Self::Button {
                label,
                primary,
                on_press,
            } => {
                let b = button(label);
                let b = if *primary { b.primary() } else { b };
                let b = match on_press {
                    Some(m) => b.on_press(m.clone()),
                    None => b,
                };
                cx.rebuild(&b, node)
            }
            Self::Checkbox { label, checked, .. } => {
                cx.rebuild(&checkbox::<M>(label, *checked), node)
            }
            Self::Switch { label, on, .. } => cx.rebuild(&switch::<M>(label, *on), node),
            Self::Slider { permille, .. } => cx.rebuild(&slider::<M>(*permille), node),
            Self::TextField { value, .. } => cx.rebuild(&text_field::<M>(value), node),
            Self::Progress(p) => cx.rebuild(&progress(*p), node),
            Self::Divider => cx.rebuild(&divider(), node),
            Self::Spacer => cx.rebuild(&spacer(), node),
            Self::Column { gap, children } => {
                cx.rebuild(&column(children.as_slice()).gap(*gap), node)
            }
            Self::Row { gap, children } => cx.rebuild(&row(children.as_slice()).gap(*gap), node),
            Self::Card { gap, children } => cx.rebuild(&card(children.as_slice()).gap(*gap), node),
        };
        self.handle(cx, now);
        now
    }

    /// Registers what the widget sends (its handler lives in the table, which is emptied at each pass).
    fn handle<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        match self {
            Self::Checkbox { id, on_toggle, .. } | Self::Switch { id, on_toggle, .. } => {
                cx.msgs.on(node, Handler::ToggleOf(*id, *on_toggle));
            }
            Self::Slider { id, on_change, .. } => {
                cx.msgs.on(node, Handler::ValueOf(*id, *on_change))
            }
            Self::TextField { id, on_input, .. } => {
                cx.msgs.on(node, Handler::TextOf(*id, *on_input))
            }
            _ => {}
        }
    }
}

impl<M: Clone> View<M> for Ui<M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.make(cx, parent)?;
        cx.tree.set_shape(node, self.tag());
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if cx.tree.shape_of(node) == self.tag() {
            let now = self.change(cx, node);
            if now != node {
                cx.tree.set_shape(now, self.tag());
            }
            cx.publish(node, now);
            return;
        }
        // Another kind of node: what was there is removed and the new one built in the same place among its siblings.
        let parent = cx.tree.parent_of(node);
        let next = cx.tree.next_sibling(node);
        cx.tree.remove(node);
        if let Ok(new) = self.build(cx, parent) {
            cx.tree.move_before(new, next);
            cx.publish(node, new);
        }
    }
}

impl<M> ViewMarker for Ui<M> {}
