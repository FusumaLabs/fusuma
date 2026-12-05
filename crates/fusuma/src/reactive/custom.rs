//! A widget of your own, as a view: `widget(&MY_WIDGET, props)`. The widget is a type that implements
//! [`fusuma_ui::Widget`] in a `static`; this is how a program puts one on the screen, sizes it and listens to what it says.
//!
//! The props are re-read on every rebuild (nothing happens when they are what the widget already has), the widget's own
//! state stays in the tree, and what it reports ([`EventCx::click`](fusuma_ui::EventCx::click),
//! [`changed`](fusuma_ui::EventCx::changed), [`toggled`](fusuma_ui::EventCx::toggled)) becomes the message of the matching
//! `on_*` below.

use fusuma_ui::{BuildError, Length, NodeId, Style, Widget};

use super::{Cx, Handler, View, ViewMarker};

/// A view of a [`Widget`] of your own. Made by [`widget`].
#[derive(Debug)]
pub struct Hosted<W: Widget, M> {
    widget: &'static W,
    props: W::Props,
    style: Style,
    enabled: bool,
    on_press: Option<M>,
    on_change: Option<fn(u16) -> M>,
    on_toggle: Option<fn(bool) -> M>,
}

impl<W: Widget, M: Clone> Clone for Hosted<W, M> {
    fn clone(&self) -> Self {
        Self {
            widget: self.widget,
            props: self.props,
            style: self.style,
            enabled: self.enabled,
            on_press: self.on_press.clone(),
            on_change: self.on_change,
            on_toggle: self.on_toggle,
        }
    }
}

impl<W: Widget, M: Copy> Copy for Hosted<W, M> {}

/// A widget of your own with `props`: `widget(&METER, 10)`.
///
/// The widget is a type that implements [`Widget`](fusuma_ui::Widget), kept in a `static`. Its props are read again on every view (nothing happens when they are what it has), its own state stays in the tree, and what it reports becomes the message of `.on_press(..)`, `.on_change(..)` or `.on_toggle(..)`.
///
/// # Example
///
/// ```
/// use fusuma::ui::{Canvas, MeasureCx, PaintCx, Widget};
/// use fusuma::render::{Rect, Size};
/// use fusuma::{column, widget};
///
/// /// A bar that is filled to a number of tenths.
/// struct Meter;
/// static METER: Meter = Meter;
///
/// impl Widget for Meter {
///     type Props = u16;
///     type State = ();
///
///     fn measure(&self, _: &MeasureCx<'_>, _: &u16, (): &()) -> Size {
///         Size::new(10, 1)
///     }
///
///     fn paint(&self, cx: &PaintCx<'_, u16, ()>, canvas: &mut dyn Canvas) {
///         let size = canvas.size();
///         canvas.fill_rect(Rect::new(0, 0, size.w * u32::from(*cx.props) / 10, size.h), 0, cx.theme.colors.primary);
///     }
/// }
///
/// let view = column((widget::<Meter, ()>(&METER, 7),));
/// # fusuma::doc::picture::<(), _>("widget", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.nodes(), 2);
/// ```
#[must_use]
pub const fn widget<W: Widget, M>(widget: &'static W, props: W::Props) -> Hosted<W, M> {
    Hosted {
        widget,
        props,
        style: Style::DEFAULT,
        enabled: true,
        on_press: None,
        on_change: None,
        on_toggle: None,
    }
}

impl<W: Widget, M> Hosted<W, M> {
    /// The size and look of its node; without it the widget's own [`measure`](Widget::measure) decides.
    #[must_use]
    pub const fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// A width.
    #[must_use]
    pub const fn width(mut self, width: Length) -> Self {
        self.style = self.style.width(width);
        self
    }

    /// A height.
    #[must_use]
    pub const fn height(mut self, height: Length) -> Self {
        self.style = self.style.height(height);
        self
    }

    /// Whether it can be used (it is by default). A disabled widget gets no events.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Sends `message` when the widget says it was pressed or chosen.
    #[must_use]
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }

    /// Sends a message made from the value the widget reports when it changes.
    #[must_use]
    pub const fn on_change(mut self, f: fn(u16) -> M) -> Self {
        self.on_change = Some(f);
        self
    }

    /// Sends a message made from the state the widget reports when it is switched.
    #[must_use]
    pub const fn on_toggle(mut self, f: fn(bool) -> M) -> Self {
        self.on_toggle = Some(f);
        self
    }
}

impl<W: Widget, M: Clone> Hosted<W, M> {
    fn sync<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_custom_props(node, self.widget, self.props);
        cx.tree.set_style(node, self.style);
        cx.tree.set_enabled(node, self.enabled);
        if let Some(m) = &self.on_press {
            cx.msgs.on(node, Handler::Press(m.clone()));
        }
        if let Some(f) = self.on_change {
            cx.msgs.on(node, Handler::Value(f));
        }
        if let Some(f) = self.on_toggle {
            cx.msgs.on(node, Handler::Toggle(f));
        }
    }
}

impl<W: Widget, M: Clone> View<M> for Hosted<W, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx
            .tree
            .custom(parent, self.widget, self.props, self.style)?;
        self.sync(cx, node);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.sync(cx, node);
    }
}

impl<W: Widget, M> ViewMarker for Hosted<W, M> {}
