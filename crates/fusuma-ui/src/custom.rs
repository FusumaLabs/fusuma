//! Widgets of your own. The built-in widgets are a closed set the tree knows how to measure, draw, press and describe; this
//! is how anything else joins them, from any crate, without touching `fusuma-ui`.
//!
//! A widget is a **type that implements [`Widget`]**, kept in a `static`. There is no base class and nothing to inherit: it
//! says how big it wants to be ([`measure`](Widget::measure)), how it looks ([`paint`](Widget::paint) for pixels,
//! [`paint_cells`](Widget::paint_cells) for a text UI), what it does with a press or a key
//! ([`pointer`](Widget::pointer), [`key`](Widget::key)), how it moves ([`tick`](Widget::tick)) and what it is for someone who
//! cannot see it ([`describe`](Widget::describe)). Widgets compose by containing other widgets' logic and calling it, the
//! way any Rust code does.
//!
//! ```
//! use fusuma_render::{Rect, Size};
//! use fusuma_ui::{Canvas, Description, EventCx, MeasureCx, PaintCx, PointerEvent, Role, Style, Tree, Widget};
//!
//! /// A box that fills up the more it is pressed.
//! struct Meter;
//! static METER: Meter = Meter;
//!
//! impl Widget for Meter {
//!     type Props = u16;          // the maximum, from the view
//!     type State = u16;          // how many presses so far, kept by the tree
//!     const INTERACTIVE: bool = true;
//!
//!     fn measure(&self, _: &MeasureCx<'_>, _: &u16, _: &u16) -> Size { Size::new(60, 12) }
//!
//!     fn paint(&self, cx: &PaintCx<'_, u16, u16>, canvas: &mut dyn Canvas) {
//!         let full = canvas.size();
//!         canvas.fill_rect(Rect::new(0, 0, full.w, full.h), 2, cx.theme.colors.surface);
//!         let w = full.w * u32::from(*cx.state) / u32::from((*cx.props).max(1));
//!         canvas.fill_rect(Rect::new(0, 0, w, full.h), 2, cx.theme.colors.primary);
//!     }
//!
//!     fn pointer(&self, cx: &mut EventCx<'_, u16, u16>, event: PointerEvent) {
//!         if let PointerEvent::Up { inside: true, .. } = event {
//!             *cx.state = (*cx.state + 1).min(*cx.props);
//!             cx.changed(*cx.state);
//!         }
//!     }
//!
//!     fn describe(&self, _: &u16, state: &u16) -> Description {
//!         Description::new(Role::Progress).value(i32::from(*state))
//!     }
//! }
//!
//! let mut tree = Tree::<4>::new();
//! let root = tree.column(None, Style::new()).unwrap();
//! let meter = tree.custom(Some(root), &METER, 10, Style::new()).unwrap();
//! assert_eq!(tree.custom_state(meter, &METER), Some(0));
//! ```
//!
//! # What a widget keeps
//!
//! Nothing here allocates, so the tree cannot hold a `Box<dyn Any>`. A widget's two kinds of data live **in its node**, as a
//! few machine words each: [`Widget::Props`] (what the view says: from the program's state, set on every rebuild) and
//! [`Widget::State`] (what the widget remembers between frames: a pressed-down position, an animation phase). Both are
//! any [`Pack`] type: integers, `bool`, `char`, tuples and arrays of them, and your own structs through [`pack_struct!`](crate::pack_struct).
//! There is room for [`PROPS_WORDS`] and [`STATE_WORDS`] words; a type that is bigger does not compile (the check is made when
//! the widget is first used, at build time of your crate, not at run time).
//!
//! # Reliable by construction
//!
//! * A widget draws through a [`Canvas`] that is **cut to its own rectangle** and has its origin at the widget's corner: it
//!   cannot paint over a neighbour, and it does not know where on the screen it is.
//! * A renderer error is kept and returned once; a widget never has to handle one.
//! * A change of state repaints the widget by itself. A change that alters the size must ask ([`EventCx::relayout`]).
//! * A press that turns into a scroll, a node that is hidden or removed: the widget gets [`PointerEvent::Cancel`], so it
//!   never waits for a release that will not come.
//! * Disabled widgets get no events. A widget with [`Widget::INTERACTIVE`] `false` is never hit, so it is purely visual.

use core::any::{Any, TypeId};
use core::fmt;

use fusuma_cells::Attrs;
use fusuma_render::{
    Color, Gradient, Image, Measure, PathCmd, Point, Rect, Renderer, Size, TextStyle,
};

use crate::cells::{CellTheme, Glyphs};
use crate::focus::Key;
use crate::semantic::Role;
use crate::theme::{TextRole, Theme};
use crate::tree::{ActionKind, BuildError, Flags, Kind, NodeId, Style, Tree};

/// Words of a widget's [`Props`](Widget::Props) a node has room for (4 bytes each).
pub const PROPS_WORDS: usize = 4;
/// Words of a widget's [`State`](Widget::State) a node has room for (4 bytes each).
pub const STATE_WORDS: usize = 4;

// ---------------------------------------------------------------------------------------------------------------------
// Pack: data that lives in a node
// ---------------------------------------------------------------------------------------------------------------------

/// A value that is stored in a node as a few 32-bit words. Implemented for the integers, `bool`, `char`, `()`, tuples of up to
/// four packable values and arrays of them; implement it for your own struct with [`pack_struct!`](crate::pack_struct).
///
/// `unpack(pack(x))` must give back `x`, and two values must pack to the same words only if they are equal (so a changed
/// value is noticed by comparing words). That rules out floating point numbers, which have two zeros and many NaNs: use
/// [`Fx`](fusuma_anim::Fx) (a fixed-point number; pack its `raw()`) or integers.
pub trait Pack: Copy {
    /// How many words it takes.
    const WORDS: usize;
    /// Writes the value into `out`, which is exactly [`WORDS`](Self::WORDS) long.
    fn pack(&self, out: &mut [u32]);
    /// Reads the value back from `words`, exactly [`WORDS`](Self::WORDS) long.
    fn unpack(words: &[u32]) -> Self;
}

macro_rules! pack_int {
    ($($t:ty),*) => {$(
        impl Pack for $t {
            const WORDS: usize = 1;
            fn pack(&self, out: &mut [u32]) { out[0] = *self as u32; }
            fn unpack(words: &[u32]) -> Self { words[0] as $t }
        }
    )*};
}
pack_int!(u8, u16, u32, i8, i16, i32);

macro_rules! pack_wide {
    ($($t:ty),*) => {$(
        impl Pack for $t {
            const WORDS: usize = 2;
            fn pack(&self, out: &mut [u32]) {
                out[0] = *self as u32;
                out[1] = (*self >> 32) as u32;
            }
            fn unpack(words: &[u32]) -> Self {
                (u64::from(words[0]) | (u64::from(words[1]) << 32)) as $t
            }
        }
    )*};
}
pack_wide!(u64, i64);

impl Pack for bool {
    const WORDS: usize = 1;
    fn pack(&self, out: &mut [u32]) {
        out[0] = u32::from(*self);
    }
    fn unpack(words: &[u32]) -> Self {
        words[0] != 0
    }
}

impl Pack for char {
    const WORDS: usize = 1;
    fn pack(&self, out: &mut [u32]) {
        out[0] = u32::from(*self);
    }
    fn unpack(words: &[u32]) -> Self {
        char::from_u32(words[0]).unwrap_or('\u{fffd}')
    }
}

impl Pack for () {
    const WORDS: usize = 0;
    fn pack(&self, _: &mut [u32]) {}
    fn unpack(_: &[u32]) -> Self {}
}

impl<T: Pack, const K: usize> Pack for [T; K] {
    const WORDS: usize = T::WORDS * K;
    fn pack(&self, out: &mut [u32]) {
        for (item, chunk) in self.iter().zip(out.chunks_mut(T::WORDS.max(1))) {
            item.pack(chunk);
        }
    }
    fn unpack(words: &[u32]) -> Self {
        core::array::from_fn(|k| T::unpack(&words[k * T::WORDS..(k + 1) * T::WORDS]))
    }
}

macro_rules! pack_tuple {
    ($(($($name:ident $at:tt),+)),*) => {$(
        impl<$($name: Pack),+> Pack for ($($name,)+) {
            const WORDS: usize = 0 $(+ $name::WORDS)+;
            fn pack(&self, out: &mut [u32]) {
                let mut at = 0;
                $(
                    self.$at.pack(&mut out[at..at + $name::WORDS]);
                    at += $name::WORDS;
                )+
                let _ = at;
            }
            #[allow(unused_assignments)]
            fn unpack(words: &[u32]) -> Self {
                let mut at = 0;
                ($(
                    {
                        let v = $name::unpack(&words[at..at + $name::WORDS]);
                        at += $name::WORDS;
                        v
                    },
                )+)
            }
        }
    )*};
}
pack_tuple!(
    (A 0),
    (A 0, B 1),
    (A 0, B 1, C 2),
    (A 0, B 1, C 2, D 3)
);

/// Implements [`Pack`] for a struct whose fields are all [`Pack`]: `pack_struct!(Knob { angle: i16, held: bool });`.
#[macro_export]
macro_rules! pack_struct {
    ($t:ident { $($field:ident : $ft:ty),* $(,)? }) => {
        impl $crate::Pack for $t {
            const WORDS: usize = 0 $(+ <$ft as $crate::Pack>::WORDS)*;
            fn pack(&self, out: &mut [u32]) {
                let mut at = 0;
                $(
                    <$ft as $crate::Pack>::pack(
                        &self.$field,
                        &mut out[at..at + <$ft as $crate::Pack>::WORDS],
                    );
                    at += <$ft as $crate::Pack>::WORDS;
                )*
                let _ = at;
            }
            fn unpack(words: &[u32]) -> Self {
                let mut at = 0;
                $(
                    let $field = <$ft as $crate::Pack>::unpack(
                        &words[at..at + <$ft as $crate::Pack>::WORDS],
                    );
                    at += <$ft as $crate::Pack>::WORDS;
                )*
                let _ = at;
                Self { $($field),* }
            }
        }
    };
}

// ---------------------------------------------------------------------------------------------------------------------
// What a widget is handed
// ---------------------------------------------------------------------------------------------------------------------

/// What [`Widget::measure`] can ask about.
#[derive(Clone, Copy)]
pub struct MeasureCx<'a> {
    /// The theme (spacing, control height, text sizes).
    pub theme: &'a Theme,
    measure: &'a dyn Measure,
}

impl MeasureCx<'_> {
    /// Whether the size is wanted in character cells (a text UI) rather than pixels.
    #[must_use]
    pub const fn cells(&self) -> bool {
        self.theme.cells
    }

    /// The size `text` takes in the text style of `role`: pixels, or cells when [`cells`](Self::cells).
    #[must_use]
    pub fn text(&self, text: &str, role: TextRole) -> Size {
        self.measure
            .measure_text(text, &self.theme.text_style(role))
    }
}

impl fmt::Debug for MeasureCx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MeasureCx").finish_non_exhaustive()
    }
}

/// What [`Widget::paint`] and [`Widget::paint_cells`] can read.
#[derive(Debug)]
pub struct PaintCx<'a, P, S> {
    /// What the view said.
    pub props: &'a P,
    /// What the widget remembers.
    pub state: &'a S,
    /// The theme, for colours, radii and text styles.
    pub theme: &'a Theme,
    /// The widget's size; the canvas is exactly this big, with its origin at the top left.
    pub size: Size,
    /// The pointer is over it.
    pub hovered: bool,
    /// A press is on it.
    pub pressed: bool,
    /// It has the focus and the focus is shown (it was reached with the keyboard).
    pub focused: bool,
    /// It, or something it is inside, is disabled.
    pub disabled: bool,
}

/// What [`Widget::paint_cells`] draws with, besides [`PaintCx`].
#[derive(Clone, Copy, Debug)]
pub struct CellCx<'a> {
    /// The glyphs of the cell theme (the bar, the track, the corners), so a widget looks like its neighbours in Unicode and ASCII.
    pub glyphs: &'a Glyphs,
    /// The attributes the widget's state asks for (underline on hover, reverse when pressed, bold when focused, dim when disabled).
    pub attrs: Attrs,
    /// Whether the output has colours at all.
    pub colors: bool,
}

/// What a widget changes during an event: its [`State`](Widget::State) (a field of the context, edited in place), and the things
/// below, which are applied once the call returns.
#[derive(Debug)]
pub struct EventCx<'a, P, S> {
    /// What the view said.
    pub props: &'a P,
    /// What the widget remembers: edit it in place. A change repaints the widget.
    pub state: &'a mut S,
    /// The widget's size in the unit of the theme (pixels, or cells).
    pub size: Size,
    /// It has the focus.
    pub focused: bool,
    effects: Effects,
}

/// What an event asked the tree to do afterwards.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Effects {
    layout: bool,
    paint: bool,
    actions: [Option<ActionKind>; 2],
    dropped: bool,
}

impl<P, S> EventCx<'_, P, S> {
    /// Draws the widget again (a change of state already does).
    pub const fn repaint(&mut self) {
        self.effects.paint = true;
    }

    /// Measures the widget again (what it shows changed its size).
    pub const fn relayout(&mut self) {
        self.effects.layout = true;
        self.effects.paint = true;
    }

    fn send(&mut self, kind: ActionKind) {
        match self.effects.actions.iter_mut().find(|a| a.is_none()) {
            Some(slot) => *slot = Some(kind),
            None => self.effects.dropped = true,
        }
    }

    /// Tells the application the widget was pressed (a button's click).
    pub fn click(&mut self) {
        self.send(ActionKind::Clicked);
    }

    /// Tells the application the widget's value is now `value` (thousandths, a position, an index: it is yours).
    pub fn changed(&mut self, value: u16) {
        self.send(ActionKind::Changed(value));
    }

    /// Tells the application the widget was switched on or off.
    pub fn toggled(&mut self, on: bool) {
        self.send(ActionKind::Toggled(on));
    }

    /// Tells the application the widget was chosen.
    pub fn selected(&mut self) {
        self.send(ActionKind::Selected);
    }
}

/// A pointer event for a widget, in its own coordinates: `(0, 0)` is its top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerEvent {
    /// A press began on the widget. The widget holds the pointer from now on: it gets every move and the release, wherever the
    /// pointer goes.
    Down(Point),
    /// The pointer moved while the press is held.
    Move(Point),
    /// The press ended; `inside` is whether it ended over the widget (a click) or somewhere else (a press that was dragged off).
    Up {
        /// Where, in the widget's coordinates (can be outside it).
        at: Point,
        /// Whether that is over the widget.
        inside: bool,
    },
    /// The press was taken away without a release: it turned into a scroll, or the widget was hidden or disabled. Let go of anything held.
    Cancel,
}

/// What a widget is, for someone who cannot see it (a screen reader, a text UI's description).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Description {
    /// The role.
    pub role: Role,
    /// The name.
    pub label: &'static str,
    /// A value, if it has one (a position in thousandths for a slider or progress).
    pub value: Option<i32>,
    /// Checked or not, if it can be.
    pub checked: Option<bool>,
}

impl Description {
    /// A description with a role and nothing else.
    #[must_use]
    pub const fn new(role: Role) -> Self {
        Self {
            role,
            label: "",
            value: None,
            checked: None,
        }
    }

    /// With a name.
    #[must_use]
    pub const fn label(mut self, label: &'static str) -> Self {
        self.label = label;
        self
    }

    /// With a value.
    #[must_use]
    pub const fn value(mut self, value: i32) -> Self {
        self.value = Some(value);
        self
    }

    /// Checked or not.
    #[must_use]
    pub const fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The drawing surfaces
// ---------------------------------------------------------------------------------------------------------------------

/// What a widget draws pixels with: the drawing calls of a [`Renderer`], in the widget's own coordinates and cut to its
/// rectangle, with no error to handle (see the module's notes).
pub trait Canvas {
    /// The widget's size.
    fn size(&self) -> Size;
    /// Remembers the clip and translation.
    fn save(&mut self);
    /// Goes back to what [`save`](Self::save) remembered.
    fn restore(&mut self);
    /// Cuts drawing to `rect` (inside what is already cut).
    fn clip(&mut self, rect: Rect);
    /// Cuts drawing to the inside of `path` where the renderer can; returns false, and cuts to nothing, where it cannot (the
    /// caller can then cut to the path's bounding box with [`clip`](Self::clip)). Ends with the matching [`restore`](Self::restore).
    fn clip_path(&mut self, path: &[PathCmd]) -> bool {
        let _ = path;
        false
    }
    /// Moves the origin.
    fn translate(&mut self, dx: i32, dy: i32);
    /// A filled rectangle with rounded corners.
    fn fill_rect(&mut self, rect: Rect, radius: u32, color: Color);
    /// A square-ended horizontal rule starting at the top-left `at`, `length` pixels long and
    /// `thickness` pixels high. Its far edges are exclusive; a zero length or thickness paints
    /// nothing. This is a filled pixel area, not a centered vector stroke. The current clip and
    /// transform still apply: integer translation keeps its edges pixel-aligned, while scaling,
    /// rotation or fractional device transforms can move them between device pixels.
    fn horizontal_rule(&mut self, at: Point, length: u32, thickness: u32, color: Color) {
        if length != 0 && thickness != 0 {
            self.fill_rect(Rect::new(at.x, at.y, length, thickness), 0, color);
        }
    }
    /// A square-ended vertical rule starting at the top-left `at`, `length` pixels long and
    /// `thickness` pixels wide. Its far edges are exclusive. Zero sizes paint nothing; clipping
    /// and transforms work as for [`horizontal_rule`](Self::horizontal_rule).
    fn vertical_rule(&mut self, at: Point, length: u32, thickness: u32, color: Color) {
        if length != 0 && thickness != 0 {
            self.fill_rect(Rect::new(at.x, at.y, thickness, length), 0, color);
        }
    }
    /// An outlined rectangle.
    fn stroke_rect(&mut self, rect: Rect, radius: u32, width: u32, color: Color);
    /// A filled circle.
    fn fill_circle(&mut self, center: Point, radius: u32, color: Color);
    /// A filled path.
    fn fill_path(&mut self, path: &[PathCmd], color: Color);
    /// A stroked path.
    fn stroke_path(&mut self, path: &[PathCmd], width: u32, color: Color);
    /// A stroked path in dashes (see `fusuma_render::Dash`).
    fn stroke_path_dashed(
        &mut self,
        path: &[PathCmd],
        width: u32,
        dash: fusuma_render::Dash,
        color: Color,
    );
    /// A rectangle with a gradient.
    fn fill_gradient(&mut self, rect: Rect, radius: u32, gradient: Gradient);
    /// A rectangle filled by a shader (a colour for every pixel, see `fusuma_render::shader`).
    fn draw_shader(
        &mut self,
        rect: Rect,
        radius: u32,
        shader: &dyn fusuma_render::Shader,
        uniforms: fusuma_render::Uniforms,
    );
    /// Text with its top left at `at`.
    fn draw_text(&mut self, text: &str, at: Point, style: &TextStyle);
    /// The size `text` takes.
    fn measure_text(&self, text: &str, style: &TextStyle) -> Size;
    /// A picture with its top left at `at`.
    fn draw_image(&mut self, image: &Image<'_>, at: Point);
    /// A picture made bigger or smaller to fill `rect` (nearest neighbour).
    fn draw_image_in(&mut self, image: &Image<'_>, rect: Rect);
}

/// Internal orientation paint channel; ordinary custom widgets still see only [`Canvas`].
#[doc(hidden)]
pub trait StemCanvas {
    fn canvas(&mut self) -> &mut dyn Canvas;
    fn stem(&mut self, from: Point, to: Point, width: u32, color: Color);
}

/// A [`Canvas`] over a renderer: it moves and cuts the renderer to the widget, remembers the first error and ignores the
/// calls after it.
struct Brush<'a, R: Renderer> {
    r: &'a mut R,
    size: Size,
    error: Option<R::Error>,
}

impl<R: Renderer> Brush<'_, R> {
    fn run(&mut self, call: impl FnOnce(&mut R) -> Result<(), R::Error>) {
        if self.error.is_none()
            && let Err(e) = call(self.r)
        {
            self.error = Some(e);
        }
    }
}

impl<R: Renderer> StemCanvas for Brush<'_, R> {
    fn canvas(&mut self) -> &mut dyn Canvas {
        self
    }

    fn stem(&mut self, from: Point, to: Point, width: u32, color: Color) {
        self.run(|r| {
            if !r.try_stroke_axis_pixel_aligned(from, to, width, color)? {
                r.stroke_path(&[PathCmd::MoveTo(from), PathCmd::LineTo(to)], width, color)?;
            }
            Ok(())
        });
    }
}

impl<R: Renderer> Canvas for Brush<'_, R> {
    fn size(&self) -> Size {
        self.size
    }
    fn save(&mut self) {
        self.run(|r| r.save());
    }
    fn restore(&mut self) {
        self.run(|r| r.restore());
    }
    fn clip(&mut self, rect: Rect) {
        self.run(|r| r.clip(rect));
    }
    fn clip_path(&mut self, path: &[PathCmd]) -> bool {
        if self.error.is_some() {
            return false;
        }
        match self.r.clip_path(path) {
            Ok(done) => done,
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }
    fn translate(&mut self, dx: i32, dy: i32) {
        self.run(|r| r.translate(dx, dy));
    }
    fn fill_rect(&mut self, rect: Rect, radius: u32, color: Color) {
        self.run(|r| r.fill_rect(rect, radius, color));
    }
    fn stroke_rect(&mut self, rect: Rect, radius: u32, width: u32, color: Color) {
        self.run(|r| r.stroke_rect(rect, radius, width, color));
    }
    fn fill_circle(&mut self, center: Point, radius: u32, color: Color) {
        self.run(|r| r.fill_circle(center, radius, color));
    }
    fn fill_path(&mut self, path: &[PathCmd], color: Color) {
        self.run(|r| r.fill_path(path, color));
    }
    fn stroke_path(&mut self, path: &[PathCmd], width: u32, color: Color) {
        self.run(|r| r.stroke_path(path, width, color));
    }
    fn stroke_path_dashed(
        &mut self,
        path: &[PathCmd],
        width: u32,
        dash: fusuma_render::Dash,
        color: Color,
    ) {
        self.run(|r| r.stroke_path_dashed(path, width, dash, color));
    }
    fn fill_gradient(&mut self, rect: Rect, radius: u32, gradient: Gradient) {
        self.run(|r| r.fill_gradient(rect, radius, gradient));
    }
    fn draw_shader(
        &mut self,
        rect: Rect,
        radius: u32,
        shader: &dyn fusuma_render::Shader,
        uniforms: fusuma_render::Uniforms,
    ) {
        self.run(|r| r.draw_shader(rect, radius, shader, uniforms));
    }
    fn draw_text(&mut self, text: &str, at: Point, style: &TextStyle) {
        self.run(|r| r.draw_text(text, at, style));
    }
    fn measure_text(&self, text: &str, style: &TextStyle) -> Size {
        self.r.measure_text(text, style)
    }
    fn draw_image(&mut self, image: &Image<'_>, at: Point) {
        self.run(|r| r.draw_image(image, at));
    }
    fn draw_image_in(&mut self, image: &Image<'_>, rect: Rect) {
        self.run(|r| r.draw_image_in(image, rect));
    }
}

/// How a cell is drawn: a foreground, a background (none keeps what is there) and attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    /// The character's colour.
    pub fg: Color,
    /// The cell's colour; `None` leaves the background as it is.
    pub bg: Option<Color>,
    /// Bold, underline, reverse and so on.
    pub attrs: Attrs,
}

impl Ink {
    /// A foreground colour, no background, no attributes.
    #[must_use]
    pub const fn new(fg: Color) -> Self {
        Self {
            fg,
            bg: None,
            attrs: Attrs::NONE,
        }
    }

    /// With a background.
    #[must_use]
    pub const fn on(mut self, bg: Color) -> Self {
        self.bg = Some(bg);
        self
    }

    /// With attributes.
    #[must_use]
    pub const fn with(mut self, attrs: Attrs) -> Self {
        self.attrs = attrs;
        self
    }
}

/// What a widget draws characters with in a text UI: cells, in the widget's own coordinates and cut to its rectangle.
pub trait CellCanvas {
    /// The widget's size in cells.
    fn size(&self) -> Size;
    /// One character at column `x`, row `y`.
    fn put(&mut self, x: i32, y: i32, ch: char, ink: Ink);
    /// Text from column `x` of row `y`; returns the column after it.
    fn text(&mut self, x: i32, y: i32, text: &str, ink: Ink) -> i32;
    /// A rectangle of one character.
    fn fill(&mut self, rect: Rect, ch: char, ink: Ink);
}

// ---------------------------------------------------------------------------------------------------------------------
// The trait
// ---------------------------------------------------------------------------------------------------------------------

/// A widget. Put one in a `static`, give the tree its address ([`Tree::custom`], or `widget(&MY_WIDGET, props)` in a view),
/// and it is measured, drawn, pressed, focused, animated and described like a built-in one.
///
/// Every method but the first two has a do-nothing default, so a purely visual widget is two methods.
pub trait Widget: Sync + 'static {
    /// What the view says each time it is rebuilt.
    type Props: Pack + PartialEq;
    /// What the widget remembers between frames; it starts as [`Default`].
    type State: Pack + Default;

    /// Whether it takes presses and the focus. A widget that is not is never hit, so what is under it is.
    const INTERACTIVE: bool = false;
    /// Whether it wants [`tick`](Self::tick) every frame.
    const ANIMATED: bool = false;

    /// The size it wants (pixels, or cells when [`MeasureCx::cells`]); the style's `Fixed` and `Fill` override it.
    fn measure(&self, cx: &MeasureCx<'_>, props: &Self::Props, state: &Self::State) -> Size;

    /// Draws it, in pixels. The canvas is cut to the widget and its origin is the widget's corner.
    fn paint(&self, cx: &PaintCx<'_, Self::Props, Self::State>, canvas: &mut dyn Canvas);

    /// Draws it, in cells (a terminal, a serial console). The default draws nothing, which leaves the widget invisible in a
    /// text UI: give it a cell form (and a [`describe`](Self::describe)) to make it usable there.
    fn paint_cells(
        &self,
        cx: &PaintCx<'_, Self::Props, Self::State>,
        cells: &CellCx<'_>,
        canvas: &mut dyn CellCanvas,
    ) {
        let _ = (cx, cells, canvas);
    }

    /// Whether a point is in this widget's interactive shape. `at` is in widget-local coordinates and can be outside
    /// `size` when the theme enlarges a small target. The default accepts the tree's rectangular target unchanged.
    /// Called only for an enabled, visible, interactive candidate; returning false lets a widget behind it be hit.
    fn hit_test(&self, props: &Self::Props, state: &Self::State, at: Point, size: Size) -> bool {
        let _ = (props, state, at, size);
        true
    }

    /// The pointer: a press, its moves, its end. Only for an [`INTERACTIVE`](Self::INTERACTIVE) widget.
    fn pointer(&self, cx: &mut EventCx<'_, Self::Props, Self::State>, event: PointerEvent) {
        let _ = (cx, event);
    }

    /// A key, while the widget has the focus. Return whether it was used: when not, the tree uses it (Tab moves the focus on,
    /// Escape closes a dialog). Tab itself never reaches a widget, so one cannot trap the focus.
    /// [`Key::Activate`] is also what a screen reader's "click" is.
    fn key(&self, cx: &mut EventCx<'_, Self::Props, Self::State>, key: Key) -> bool {
        let _ = (cx, key);
        false
    }

    /// Steps an animation by `dt_ms`; return whether it needs another frame. Only called when [`ANIMATED`](Self::ANIMATED).
    fn tick(&self, cx: &mut EventCx<'_, Self::Props, Self::State>, dt_ms: u32) -> bool {
        let _ = (cx, dt_ms);
        false
    }

    /// What it is, for a screen reader.
    fn describe(&self, props: &Self::Props, state: &Self::State) -> Description {
        let _ = (props, state);
        Description::new(Role::Group)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The erased widget a node holds
// ---------------------------------------------------------------------------------------------------------------------

/// What the tree sees of a widget: the same calls with the data as words. Not implementable outside this crate: it is
/// there so a node can hold any [`Widget`] without being generic over it.
#[doc(hidden)]
pub trait Erased: Sync {
    fn widget_type(&self) -> TypeId;
    fn name(&self) -> &'static str;
    fn interactive(&self) -> bool;
    fn animated(&self) -> bool;
    fn initial(&self) -> [u32; STATE_WORDS];
    fn measure(
        &self,
        cx: &MeasureCx<'_>,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
    ) -> Size;
    fn paint(
        &self,
        canvas: &mut dyn StemCanvas,
        info: &Info<'_>,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
    );
    fn paint_cells(
        &self,
        canvas: &mut dyn CellCanvas,
        cells: &CellCx<'_>,
        info: &Info<'_>,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
    );
    fn hit_test(
        &self,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
        at: Point,
        size: Size,
    ) -> bool;
    fn pointer(&self, call: &mut Call<'_>, event: PointerEvent);
    fn key(&self, call: &mut Call<'_>, key: Key) -> bool;
    fn tick(&self, call: &mut Call<'_>, dt_ms: u32) -> bool;
    fn describe(&self, props: &Words<PROPS_WORDS>, state: &Words<STATE_WORDS>) -> Description;
}

/// A node's words.
#[doc(hidden)]
pub type Words<const K: usize> = [u32; K];

/// What a painting call knows besides the data.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Info<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) size: Size,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    pub(crate) focused: bool,
    pub(crate) disabled: bool,
}

/// What an event call works on: the data, and the effects it leaves.
#[doc(hidden)]
#[derive(Debug)]
pub struct Call<'a> {
    pub(crate) props: &'a Words<PROPS_WORDS>,
    pub(crate) state: &'a mut Words<STATE_WORDS>,
    pub(crate) size: Size,
    pub(crate) focused: bool,
    pub(crate) effects: Effects,
}

impl<W: Widget> Erased for W {
    fn widget_type(&self) -> TypeId {
        TypeId::of::<W>()
    }

    fn name(&self) -> &'static str {
        core::any::type_name::<W>()
    }

    fn interactive(&self) -> bool {
        W::INTERACTIVE
    }

    fn animated(&self) -> bool {
        W::ANIMATED
    }

    fn initial(&self) -> [u32; STATE_WORDS] {
        pack::<W::State, STATE_WORDS>(&W::State::default())
    }

    fn measure(
        &self,
        cx: &MeasureCx<'_>,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
    ) -> Size {
        W::measure(
            self,
            cx,
            &unpack::<W::Props, PROPS_WORDS>(props),
            &unpack::<W::State, STATE_WORDS>(state),
        )
    }

    fn paint(
        &self,
        canvas: &mut dyn StemCanvas,
        info: &Info<'_>,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
    ) {
        if let Some(orientation) =
            (self as &dyn Any).downcast_ref::<crate::orientation_widget::OrientationBox>()
        {
            let props = unpack::<crate::orientation_widget::Part, PROPS_WORDS>(props);
            let state = unpack::<crate::orientation_widget::State, STATE_WORDS>(state);
            orientation.paint_internal(&paint_cx(info, &props, &state), canvas);
            return;
        }
        let (props, state) = (
            unpack::<W::Props, PROPS_WORDS>(props),
            unpack::<W::State, STATE_WORDS>(state),
        );
        W::paint(self, &paint_cx(info, &props, &state), canvas.canvas());
    }

    fn paint_cells(
        &self,
        canvas: &mut dyn CellCanvas,
        cells: &CellCx<'_>,
        info: &Info<'_>,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
    ) {
        let (props, state) = (
            unpack::<W::Props, PROPS_WORDS>(props),
            unpack::<W::State, STATE_WORDS>(state),
        );
        W::paint_cells(self, &paint_cx(info, &props, &state), cells, canvas);
    }

    fn hit_test(
        &self,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
        at: Point,
        size: Size,
    ) -> bool {
        W::hit_test(
            self,
            &unpack::<W::Props, PROPS_WORDS>(props),
            &unpack::<W::State, STATE_WORDS>(state),
            at,
            size,
        )
    }

    fn pointer(&self, call: &mut Call<'_>, event: PointerEvent) {
        with_event::<W, ()>(call, |cx| W::pointer(self, cx, event));
    }

    fn key(&self, call: &mut Call<'_>, key: Key) -> bool {
        with_event::<W, bool>(call, |cx| W::key(self, cx, key))
    }

    fn tick(&self, call: &mut Call<'_>, dt_ms: u32) -> bool {
        with_event::<W, bool>(call, |cx| W::tick(self, cx, dt_ms))
    }

    fn describe(&self, props: &Words<PROPS_WORDS>, state: &Words<STATE_WORDS>) -> Description {
        W::describe(
            self,
            &unpack::<W::Props, PROPS_WORDS>(props),
            &unpack::<W::State, STATE_WORDS>(state),
        )
    }
}

fn paint_cx<'a, P, S>(info: &Info<'a>, props: &'a P, state: &'a S) -> PaintCx<'a, P, S> {
    PaintCx {
        props,
        state,
        theme: info.theme,
        size: info.size,
        hovered: info.hovered,
        pressed: info.pressed,
        focused: info.focused,
        disabled: info.disabled,
    }
}

/// Packs a value into `K` words, zero-filled; the size is checked at compile time.
fn pack<T: Pack, const K: usize>(value: &T) -> [u32; K] {
    const {
        assert!(
            T::WORDS <= K,
            "this type is too big for a widget's node: see PROPS_WORDS and STATE_WORDS"
        )
    };
    let mut words = [0; K];
    value.pack(&mut words[..T::WORDS]);
    words
}

fn unpack<T: Pack, const K: usize>(words: &[u32; K]) -> T {
    const {
        assert!(
            T::WORDS <= K,
            "this type is too big for a widget's node: see PROPS_WORDS and STATE_WORDS"
        )
    };
    T::unpack(&words[..T::WORDS])
}

/// Runs an event method of `W` over a call's words and writes the state and effects back.
fn with_event<W: Widget, R>(
    call: &mut Call<'_>,
    f: impl FnOnce(&mut EventCx<'_, W::Props, W::State>) -> R,
) -> R {
    let props = unpack::<W::Props, PROPS_WORDS>(call.props);
    let mut state = unpack::<W::State, STATE_WORDS>(call.state);
    let mut cx = EventCx {
        props: &props,
        state: &mut state,
        size: call.size,
        focused: call.focused,
        effects: Effects::default(),
    };
    let out = f(&mut cx);
    call.effects = cx.effects;
    *call.state = pack::<W::State, STATE_WORDS>(&state);
    out
}

/// A widget held by a node: a reference to a `static` that implements [`Widget`].
#[derive(Clone, Copy)]
pub struct Handle(&'static dyn Erased);

impl Handle {
    /// A handle to `widget`. The data sizes are checked here, at compile time.
    #[must_use]
    pub fn new<W: Widget>(widget: &'static W) -> Self {
        const {
            assert!(
                <W::Props as Pack>::WORDS <= PROPS_WORDS,
                "Props is too big: see PROPS_WORDS"
            )
        };
        const {
            assert!(
                <W::State as Pack>::WORDS <= STATE_WORDS,
                "State is too big: see STATE_WORDS"
            )
        };
        Self(widget)
    }

    pub(crate) fn is<W: Widget>(&self) -> bool {
        self.0.widget_type() == TypeId::of::<W>()
    }

    pub(crate) fn interactive(&self) -> bool {
        self.0.interactive()
    }

    pub(crate) fn hit_test(
        &self,
        props: &Words<PROPS_WORDS>,
        state: &Words<STATE_WORDS>,
        at: Point,
        size: Size,
    ) -> bool {
        self.0.hit_test(props, state, at, size)
    }
}

impl PartialEq for Handle {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::addr_eq(self.0, other.0) && self.0.widget_type() == other.0.widget_type()
    }
}

impl Eq for Handle {}

impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Handle").field(&self.0.name()).finish()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// In the tree
// ---------------------------------------------------------------------------------------------------------------------

impl<const N: usize> Tree<N> {
    /// Adds a custom widget with `props`; its state starts as [`Default`]. Its size is what [`Widget::measure`] says unless the
    /// style gives one.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn custom<W: Widget>(
        &mut self,
        parent: Option<NodeId>,
        widget: &'static W,
        props: W::Props,
        style: Style,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Custom {
                handle: Handle::new(widget),
                props: pack::<W::Props, PROPS_WORDS>(&props),
                state: widget.initial(),
            },
            style,
        )
    }

    /// Gives a custom widget new props. Nothing happens when they are what it already has; otherwise it is measured and
    /// drawn again. Does nothing if the node is not a `W`.
    pub fn set_custom_props<W: Widget>(
        &mut self,
        id: NodeId,
        _widget: &'static W,
        props: W::Props,
    ) {
        let Some(i) = self.slot(id) else { return };
        let new = pack::<W::Props, PROPS_WORDS>(&props);
        if let Kind::Custom {
            handle, props: old, ..
        } = &mut self.nodes[i].kind
            && handle.is::<W>()
            && *old != new
        {
            *old = new;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// What a custom widget remembers, if the node is a `W`.
    #[must_use]
    pub fn custom_state<W: Widget>(&self, id: NodeId, _widget: &'static W) -> Option<W::State> {
        let i = self.slot(id)?;
        match self.nodes[i].kind {
            Kind::Custom { handle, state, .. } if handle.is::<W>() => {
                Some(unpack::<W::State, STATE_WORDS>(&state))
            }
            _ => None,
        }
    }

    /// Replaces what a custom widget remembers, if the node is a `W`; it is drawn again if that changed it.
    pub fn set_custom_state<W: Widget>(
        &mut self,
        id: NodeId,
        _widget: &'static W,
        state: W::State,
    ) {
        let Some(i) = self.slot(id) else { return };
        let new = pack::<W::State, STATE_WORDS>(&state);
        if let Kind::Custom {
            handle, state: old, ..
        } = &mut self.nodes[i].kind
            && handle.is::<W>()
            && *old != new
        {
            *old = new;
            self.request(i, Flags::PAINT);
        }
    }

    /// The size a custom widget wants.
    pub(crate) fn measure_custom<M: Measure>(&self, i: usize, r: &M, theme: &Theme) -> Size {
        let Kind::Custom {
            handle,
            props,
            state,
        } = self.nodes[i].kind
        else {
            return Size::new(0, 0);
        };
        handle
            .0
            .measure(&MeasureCx { theme, measure: r }, &props, &state)
    }

    fn custom_info<'a>(&self, i: usize, theme: &'a Theme) -> Info<'a> {
        let n = &self.nodes[i];
        Info {
            theme,
            size: Size::new(n.rect.w, n.rect.h),
            hovered: n.hovered() && !n.disabled_eff,
            pressed: n.active,
            focused: self.focus_visible && self.focus == Some(self.id_of(i)),
            disabled: n.disabled_eff,
        }
    }

    /// Draws custom widget `i` in pixels, cut to its rectangle with the origin at its corner.
    pub(crate) fn paint_custom<R: Renderer>(
        &self,
        i: usize,
        r: &mut R,
        theme: &Theme,
    ) -> Result<(), R::Error> {
        let Kind::Custom {
            handle,
            props,
            state,
        } = self.nodes[i].kind
        else {
            return Ok(());
        };
        let info = self.custom_info(i, theme);
        let rect = self.nodes[i].rect;
        r.save()?;
        r.clip(rect)?;
        r.translate(rect.x, rect.y)?;
        let mut brush = Brush {
            r,
            size: info.size,
            error: None,
        };
        handle.0.paint(&mut brush, &info, &props, &state);
        let Brush { r, error, .. } = brush;
        // Always put the renderer back, even after an error, so the next widget draws where it should.
        let restored = r.restore();
        match error {
            Some(e) => Err(e),
            None => {
                restored?;
                if info.focused && handle.interactive() {
                    self.ring(i, r, theme, theme.radii.sm)?;
                }
                Ok(())
            }
        }
    }

    /// Draws custom widget `i` as cells; `pen` is the cell painter of [`Tree::paint_cells`].
    pub(crate) fn cells_custom(
        &self,
        i: usize,
        theme: &Theme,
        cells: &CellTheme,
        canvas: &mut dyn CellCanvas,
    ) {
        let Kind::Custom {
            handle,
            props,
            state,
        } = self.nodes[i].kind
        else {
            return;
        };
        let info = self.custom_info(i, theme);
        let look = CellCx {
            glyphs: &cells.glyphs,
            attrs: {
                let e = &cells.emphasis;
                let mut a = if info.disabled {
                    e.disabled
                } else if info.pressed {
                    e.pressed
                } else if info.hovered {
                    e.hover
                } else {
                    Attrs::NONE
                };
                if info.focused {
                    a = a.with(e.focus);
                }
                a
            },
            colors: cells.colors,
        };
        handle.0.paint_cells(canvas, &look, &info, &props, &state);
    }

    /// What a custom widget is.
    pub(crate) fn describe_custom(&self, i: usize) -> Option<Description> {
        match self.nodes[i].kind {
            Kind::Custom {
                handle,
                props,
                state,
            } => Some(handle.0.describe(&props, &state)),
            _ => None,
        }
    }

    /// Calls an event method of custom widget `i` and applies what it asked for. `None` for another kind of node.
    fn custom_call<R>(
        &mut self,
        i: usize,
        call: impl FnOnce(&dyn Erased, &mut Call<'_>) -> R,
    ) -> Option<R> {
        let Kind::Custom {
            handle,
            props,
            mut state,
        } = self.nodes[i].kind
        else {
            return None;
        };
        let before = state;
        let mut c = Call {
            props: &props,
            state: &mut state,
            size: Size::new(self.nodes[i].rect.w, self.nodes[i].rect.h),
            focused: self.focus == Some(self.id_of(i)),
            effects: Effects::default(),
        };
        let out = call(handle.0, &mut c);
        let effects = c.effects;
        // The node may have been changed by the call's side effects only through us, so write the state back by slot.
        if state != before
            && let Kind::Custom { state: s, .. } = &mut self.nodes[i].kind
        {
            *s = state;
            self.request(i, Flags::PAINT);
        }
        if effects.layout {
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        } else if effects.paint {
            self.request(i, Flags::PAINT);
        }
        let source = self.id_of(i);
        for kind in effects.actions.into_iter().flatten() {
            self.push_action(crate::tree::Action { source, kind });
        }
        if effects.dropped {
            self.dropped_actions = self.dropped_actions.saturating_add(1);
        }
        Some(out)
    }

    /// A pointer event for custom widget `i`; `at` is in tree coordinates.
    pub(crate) fn custom_pointer(&mut self, i: usize, event: PointerEvent) {
        let _ = self.custom_call(i, |h, c| h.pointer(c, event));
    }

    /// The pointer event `event`, whose points are in tree coordinates, in the widget's own.
    pub(crate) fn custom_pointer_at(&mut self, i: usize, event: PointerEvent) {
        let o = self.nodes[i].rect;
        let local = |p: Point| Point::new(p.x.saturating_sub(o.x), p.y.saturating_sub(o.y));
        let event = match event {
            PointerEvent::Down(p) => PointerEvent::Down(local(p)),
            PointerEvent::Move(p) => PointerEvent::Move(local(p)),
            PointerEvent::Up { at, inside } => PointerEvent::Up {
                at: local(at),
                inside,
            },
            PointerEvent::Cancel => PointerEvent::Cancel,
        };
        self.custom_pointer(i, event);
    }

    /// Tells custom widget `i` that a press it holds was taken away.
    pub(crate) fn cancel_custom_press(&mut self, i: usize) {
        if self.nodes[i].active && matches!(self.nodes[i].kind, Kind::Custom { .. }) {
            self.custom_pointer(i, PointerEvent::Cancel);
        }
    }

    /// A key for custom widget `i`; whether it was used.
    pub(crate) fn custom_key(&mut self, i: usize, key: Key) -> bool {
        self.custom_call(i, |h, c| h.key(c, key)).unwrap_or(false)
    }

    /// Steps every shown custom widget that animates; true while one wants another frame.
    pub(crate) fn advance_customs(&mut self, dt_ms: u32) -> bool {
        let mut any = false;
        for i in 0..self.nodes.len() {
            let n = &self.nodes[i];
            if !n.alive() || n.hidden() || n.rect.is_empty() {
                continue;
            }
            let Kind::Custom { handle, .. } = n.kind else {
                continue;
            };
            if handle.0.animated() {
                any |= self
                    .custom_call(i, |h, c| h.tick(c, dt_ms))
                    .unwrap_or(false);
            }
        }
        any
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::string::String;
    use std::sync::Mutex;
    use std::vec::Vec;

    use fusuma_cells::{Cell, Grid};
    use fusuma_render::Probe;
    use sumie::Rgba;

    use super::*;
    use crate::cells::CellMeasure;
    use crate::event::Pointer;
    use crate::tree::{Action, CrossAlign, Length};

    const RED: Color = Color::rgb(255, 0, 0);
    const GREEN: Color = Color::rgb(0, 255, 0);
    const THEME: Theme = Theme::DARK;

    fn screen() -> Rgba {
        sumie::new(120, 120).unwrap()
    }

    // Exercise the real Canvas adapter over fixed-storage RGB565 and RGBA8 targets.
    fn rules_cover_only_their_area<R: Renderer + Probe>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        for vertical in [false, true] {
            for thickness in [0, 1, 2, 3] {
                for length in [0, 1, 5] {
                    r.clear(Color::BLACK).unwrap();
                    let mut canvas = Brush {
                        r: &mut *r,
                        size: Size::new(12, 12),
                        error: None,
                    };
                    if vertical {
                        canvas.vertical_rule(Point::new(2, 3), length, thickness, Color::WHITE);
                    } else {
                        canvas.horizontal_rule(Point::new(2, 3), length, thickness, Color::WHITE);
                    }
                    assert!(canvas.error.is_none());
                    for y in 0..12 {
                        for x in 0..12 {
                            let (w, h) = if vertical {
                                (thickness, length)
                            } else {
                                (length, thickness)
                            };
                            let on = x >= 2 && y >= 3 && (x as u32) < 2 + w && (y as u32) < 3 + h;
                            assert_eq!(
                                r.pixel(x, y),
                                Some(if on { Color::WHITE } else { Color::BLACK }),
                                "vertical={vertical} width={thickness} length={length} at ({x},{y})"
                            );
                        }
                    }
                }
            }
        }

        r.clear(Color::BLACK).unwrap();
        let mut canvas = Brush {
            r: &mut *r,
            size: Size::new(12, 12),
            error: None,
        };
        canvas.save();
        canvas.translate(2, 1);
        canvas.clip(Rect::new(1, 1, 6, 6));
        canvas.horizontal_rule(Point::new(0, 2), 10, 2, RED);
        canvas.vertical_rule(Point::new(4, 0), 10, 2, GREEN);
        canvas.restore();
        assert!(canvas.error.is_none());
        for y in 0..12 {
            for x in 0..12 {
                let expected = if (6..8).contains(&x) && (2..8).contains(&y) {
                    GREEN
                } else if (3..9).contains(&x) && (3..5).contains(&y) {
                    RED
                } else {
                    Color::BLACK
                };
                assert_eq!(r.pixel(x, y), Some(expected), "translated clip ({x},{y})");
            }
        }
    }

    #[test]
    fn square_rules_obey_sizes_translation_and_clip_on_both_cpu_targets() {
        let mut rgba = sumie::new(12, 12).unwrap();
        rules_cover_only_their_area(&mut rgba);
        let frame = sumie::Frame::new(12, 12, [0u16; 144]).unwrap();
        let mut rgb565 = sumie::Embedded::new(frame);
        rules_cover_only_their_area(&mut rgb565);
    }

    #[test]
    fn square_rules_do_not_allocate_on_fixed_storage() {
        let frame = sumie::Frame::new(12, 12, [0u16; 144]).unwrap();
        let mut r = sumie::Embedded::new(frame);
        let allocations = allocation_counter::measure(|| {
            let mut canvas = Brush {
                r: &mut r,
                size: Size::new(12, 12),
                error: None,
            };
            canvas.horizontal_rule(Point::new(1, 2), 8, 2, Color::WHITE);
            canvas.vertical_rule(Point::new(4, 1), 8, 2, Color::WHITE);
            assert!(canvas.error.is_none());
        });
        assert_eq!(allocations.count_total, 0);
        assert_eq!(r.pixel(1, 2), Some(Color::WHITE));
        assert_eq!(r.pixel(4, 1), Some(Color::WHITE));
    }

    #[test]
    fn square_rules_scale_as_filled_areas() {
        use fusuma_render::Affine;
        let mut r = sumie::new(12, 12).unwrap();
        r.clear(Color::BLACK).unwrap();
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        let mut canvas = Brush {
            r: &mut r,
            size: Size::new(6, 6),
            error: None,
        };
        canvas.horizontal_rule(Point::new(1, 1), 3, 2, Color::WHITE);
        assert!(canvas.error.is_none());
        for y in 0..12 {
            for x in 0..12 {
                let expected = if (2..8).contains(&x) && (2..6).contains(&y) {
                    Color::WHITE
                } else {
                    Color::BLACK
                };
                assert_eq!(r.pixel(x, y), Some(expected), "scaled rule ({x},{y})");
            }
        }
    }

    /// A widget that logs what it is asked, in a log of its own (each test has its own static).
    struct Probe1 {
        log: Mutex<Vec<String>>,
        animate: bool,
    }

    impl Probe1 {
        const fn new(animate: bool) -> Self {
            Self {
                log: Mutex::new(Vec::new()),
                animate,
            }
        }

        fn log(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }

        fn note(&self, line: String) {
            self.log.lock().unwrap().push(line);
        }
    }

    /// Props: (width, height) of what it wants. State: how many events it has seen.
    impl Widget for Probe1 {
        type Props = (u16, u16);
        type State = (u16, bool);
        const INTERACTIVE: bool = true;
        const ANIMATED: bool = true;

        fn measure(&self, _: &MeasureCx<'_>, p: &(u16, u16), _: &(u16, bool)) -> Size {
            Size::new(u32::from(p.0), u32::from(p.1))
        }

        fn paint(&self, cx: &PaintCx<'_, (u16, u16), (u16, bool)>, canvas: &mut dyn Canvas) {
            // Far bigger than the widget: the canvas must cut it.
            canvas.fill_rect(Rect::new(-50, -50, 1000, 1000), 0, RED);
            canvas.fill_rect(Rect::new(0, 0, 4, 4), 0, GREEN);
            assert_eq!(canvas.size(), cx.size);
        }

        fn pointer(&self, cx: &mut EventCx<'_, (u16, u16), (u16, bool)>, e: PointerEvent) {
            self.note(std::format!("{e:?}"));
            cx.state.0 += 1;
            match e {
                PointerEvent::Down(_) => cx.state.1 = true,
                PointerEvent::Up { inside, .. } => {
                    cx.state.1 = false;
                    if inside {
                        cx.click();
                        cx.changed(cx.state.0);
                    }
                }
                PointerEvent::Cancel => cx.state.1 = false,
                PointerEvent::Move(_) => {}
            }
        }

        fn key(&self, cx: &mut EventCx<'_, (u16, u16), (u16, bool)>, key: Key) -> bool {
            self.note(std::format!("key {key:?}"));
            match key {
                Key::Left | Key::Right | Key::Activate => {
                    cx.changed(7);
                    cx.state.0 += 1;
                    true
                }
                _ => false,
            }
        }

        fn tick(&self, cx: &mut EventCx<'_, (u16, u16), (u16, bool)>, dt: u32) -> bool {
            if !self.animate {
                return false;
            }
            self.note(std::format!("tick {dt}"));
            cx.state.0 += 1;
            cx.state.0 < 3
        }

        fn describe(&self, _: &(u16, u16), s: &(u16, bool)) -> Description {
            Description::new(Role::Slider)
                .label("probe")
                .value(i32::from(s.0))
        }
    }

    struct Ui {
        t: Tree<16>,
        pad: NodeId,
    }

    fn ui(w: &'static Probe1) -> Ui {
        let mut t = Tree::<16>::new();
        let root = t
            .column(None, Style::new().gap(10).align(CrossAlign::Start))
            .unwrap();
        t.label(Some(root), "top", crate::TextRole::Body).unwrap();
        let pad = t.custom(Some(root), w, (60, 20), Style::new()).unwrap();
        t.label(Some(root), "bottom", crate::TextRole::Body)
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 120, 120));
        Ui { t, pad }
    }

    fn actions(t: &mut Tree<16>) -> Vec<Action> {
        core::iter::from_fn(|| t.pop_action()).collect()
    }

    fn centre(u: &Ui) -> Point {
        let r = u.t.rect(u.pad).unwrap();
        Point::new(r.x + 30, r.y + 10)
    }

    #[test]
    fn data_packs_into_words_and_back() {
        fn round<T: Pack + PartialEq + core::fmt::Debug>(v: T) {
            let mut w = [0u32; 8];
            v.pack(&mut w[..T::WORDS]);
            assert_eq!(T::unpack(&w[..T::WORDS]), v);
        }
        round(0u8);
        round(255u8);
        round(-1i8);
        round(i16::MIN);
        round(u32::MAX);
        round(i32::MIN);
        round(u64::MAX);
        round(i64::MIN);
        round(true);
        round('é');
        round(());
        round((1u8, -2i16, true));
        round([1u16, 2, 3]);
        round(((1u8, 2u8), [(3u8, false); 2]));
        assert_eq!(<(u8, u64, bool) as Pack>::WORDS, 4);

        #[derive(Clone, Copy, PartialEq, Debug)]
        struct Knob {
            angle: i16,
            held: bool,
            at: (u8, u8),
        }
        pack_struct!(Knob {
            angle: i16,
            held: bool,
            at: (u8, u8)
        });
        round(Knob {
            angle: -90,
            held: true,
            at: (3, 4),
        });
        assert_eq!(Knob::WORDS, 4);
    }

    #[test]
    fn it_is_measured_laid_out_and_drawn_in_its_own_corner_and_cut_to_itself() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        let r = u.t.rect(u.pad).unwrap();
        assert_eq!((r.w, r.h), (60, 20), "the size is what measure said");
        let top =
            u.t.rect(u.t.children(u.t.root_id().unwrap()).next().unwrap())
                .unwrap();
        assert!(r.y >= top.bottom(), "it takes its place in the flow");

        let mut screen = screen();
        u.t.paint(&mut screen, &THEME).unwrap();
        let at = |x: i32, y: i32| screen.pixel(x, y);
        assert_eq!(
            at(r.x + 1, r.y + 1),
            Some(GREEN),
            "its origin is its own corner"
        );
        assert_eq!(
            at(r.x + 30, r.y + 10),
            Some(RED),
            "and it paints inside itself"
        );
        // The oversized rectangle did not reach the neighbours or the page.
        for (x, y) in [
            (r.x - 3, r.y + 10),
            (r.right() + 3, r.y + 10),
            (r.x + 30, r.y - 3),
            (r.x + 30, r.bottom() + 3),
        ] {
            assert_ne!(at(x, y), Some(RED), "{x},{y} is outside it");
        }
    }

    #[test]
    fn a_press_arrives_in_its_own_coordinates_and_a_click_is_reported_once() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        let r = u.t.rect(u.pad).unwrap();
        let p = centre(&u);
        u.t.pointer(Pointer::Move(p));
        u.t.pointer(Pointer::Down(p));
        u.t.pointer(Pointer::Move(Point::new(p.x + 5, p.y)));
        u.t.pointer(Pointer::Up(Point::new(p.x + 5, p.y)));
        let local = |x: i32, y: i32| Point::new(x - r.x, y - r.y);
        assert_eq!(
            W.log(),
            [
                std::format!("{:?}", PointerEvent::Down(local(p.x, p.y))),
                std::format!("{:?}", PointerEvent::Move(local(p.x + 5, p.y))),
                std::format!(
                    "{:?}",
                    PointerEvent::Up {
                        at: local(p.x + 5, p.y),
                        inside: true
                    }
                ),
            ]
        );
        let a = actions(&mut u.t);
        assert_eq!(
            a.iter().map(|a| a.kind).collect::<Vec<_>>(),
            [ActionKind::Clicked, ActionKind::Changed(3)],
            "what it said, in order, and nothing the tree added"
        );
        assert!(a.iter().all(|a| a.source == u.pad));
        assert_eq!(u.t.custom_state(u.pad, &W), Some((3, false)));
    }

    #[test]
    fn a_press_let_go_elsewhere_is_not_inside_and_a_press_that_becomes_a_scroll_is_cancelled() {
        // Let go elsewhere.
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        let p = centre(&u);
        u.t.pointer(Pointer::Down(p));
        u.t.pointer(Pointer::Up(Point::new(p.x + 100, p.y + 90)));
        assert!(W.log().last().unwrap().contains("inside: false"));
        assert!(actions(&mut u.t).is_empty(), "no click");

        // A scroll container: the press moves far enough to scroll.
        static S: Probe1 = Probe1::new(false);
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let sc = t
            .scroll(Some(root), Style::new().height(Length::Fixed(60)))
            .unwrap();
        let pad = t.custom(Some(sc), &S, (60, 40), Style::new()).unwrap();
        for _ in 0..4 {
            t.list_item(Some(sc), "row", false).unwrap();
        }
        t.update(&screen(), &THEME, Rect::new(0, 0, 120, 120));
        let r = t.rect(pad).unwrap();
        let p = Point::new(r.x + 10, r.y + 10);
        t.pointer(Pointer::Down(p));
        t.pointer(Pointer::Move(Point::new(p.x, p.y - 30)));
        t.pointer(Pointer::Up(Point::new(p.x, p.y - 30)));
        let log = S.log();
        assert!(log[0].starts_with("Down"), "{log:?}");
        assert!(log.iter().any(|entry| entry == "Cancel"), "{log:?}");
        assert!(
            !log.iter().any(|l| l.starts_with("Up")),
            "a cancelled press has no release: {log:?}"
        );
        assert!(t.scroll_offset(sc).unwrap() > 0, "and the page did scroll");
    }

    #[test]
    fn a_disabled_widget_gets_no_press_and_loses_the_one_it_held() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        let p = centre(&u);
        u.t.pointer(Pointer::Down(p));
        u.t.set_enabled(u.pad, false);
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 120, 120));
        assert_eq!(W.log().last().map(String::as_str), Some("Cancel"));
        u.t.pointer(Pointer::Up(p));
        u.t.pointer(Pointer::Down(p));
        assert_eq!(
            W.log().len(),
            2,
            "Down, Cancel and nothing since: {:?}",
            W.log()
        );
    }

    #[test]
    fn keys_go_to_the_focused_widget_but_tab_never_does() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        assert!(u.t.focus(u.pad));
        u.t.key(Key::Right);
        u.t.key(Key::Next);
        u.t.key(Key::Prev);
        u.t.key(Key::Down);
        assert_eq!(
            W.log(),
            ["key Right", "key Down"],
            "Tab and Shift-Tab are the tree's, so a widget cannot trap the focus"
        );
        let a = actions(&mut u.t);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, ActionKind::Changed(7));
        // Enter reaches it once, through activate.
        u.t.key(Key::Activate);
        assert_eq!(W.log().iter().filter(|l| *l == "key Activate").count(), 1);
    }

    #[test]
    fn a_change_of_state_in_an_event_redraws_the_widget_without_being_asked() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        assert!(u.t.focus(u.pad));
        let mut screen = screen();
        u.t.update(&screen, &THEME, Rect::new(0, 0, 120, 120));
        u.t.paint(&mut screen, &THEME).unwrap();
        assert!(!u.t.needs_frame());
        u.t.key(Key::Left);
        assert!(u.t.needs_frame(), "the state changed, so it is drawn again");
    }

    #[test]
    fn enter_that_the_widget_declines_is_offered_once() {
        struct Decline;
        static D: Decline = Decline;
        static SEEN: Mutex<u32> = Mutex::new(0);
        impl Widget for Decline {
            type Props = ();
            type State = ();
            const INTERACTIVE: bool = true;
            fn measure(&self, _: &MeasureCx<'_>, (): &(), (): &()) -> Size {
                Size::new(10, 10)
            }
            fn paint(&self, _: &PaintCx<'_, (), ()>, _: &mut dyn Canvas) {}
            fn key(&self, _: &mut EventCx<'_, (), ()>, _: Key) -> bool {
                *SEEN.lock().unwrap() += 1;
                false
            }
        }
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        let d = t.custom(Some(root), &D, (), Style::new()).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 50, 50));
        assert!(t.focus(d));
        t.key(Key::Activate);
        assert_eq!(
            *SEEN.lock().unwrap(),
            1,
            "once, not once as a key and once as a press"
        );
    }

    #[test]
    fn a_key_it_does_not_use_goes_on_to_the_tree() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        // A second focusable thing, so Down has somewhere to go once the widget declines it.
        let root = u.t.root_id().unwrap();
        let b =
            u.t.button(Some(root), "after", crate::ButtonVariant::Primary)
                .unwrap();
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 120, 120));
        assert!(u.t.focus(u.pad));
        u.t.key(Key::Down);
        assert_eq!(
            u.t.focused(),
            Some(b),
            "declined, so the tree moved the focus"
        );
    }

    #[test]
    fn a_screen_reader_can_click_and_step_it() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        let s = u.t.semantic(u.pad).unwrap();
        assert_eq!((s.role, s.name, s.value), (Role::Slider, "probe", Some(0)));
        assert_eq!(
            u.t.assist(crate::Assist::Click(u.pad)),
            crate::Assisted::Done
        );
        assert_eq!(
            u.t.assist(crate::Assist::Step(u.pad, 1)),
            crate::Assisted::Done
        );
        assert_eq!(
            u.t.assist(crate::Assist::Step(u.pad, -1)),
            crate::Assisted::Done
        );
        assert_eq!(
            W.log(),
            ["key Activate", "key Right", "key Left"],
            "a click is Enter, a step is an arrow"
        );
    }

    #[test]
    fn what_it_changes_in_its_state_is_redrawn_and_nothing_else_is() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        let mut screen = screen();
        u.t.paint(&mut screen, &THEME).unwrap();
        assert!(
            !u.t.needs_frame(),
            "a painted tree has nothing left to draw"
        );
        u.t.set_custom_state(u.pad, &W, (0, false));
        assert!(!u.t.needs_frame(), "the same state is not a change");
        u.t.set_custom_state(u.pad, &W, (5, false));
        assert!(u.t.needs_frame(), "a different one is");
    }

    #[test]
    fn props_that_are_the_same_change_nothing_and_new_ones_measure_again() {
        static W: Probe1 = Probe1::new(false);
        let mut u = ui(&W);
        let mut screen = screen();
        u.t.paint(&mut screen, &THEME).unwrap();
        u.t.set_custom_props(u.pad, &W, (60, 20));
        assert!(!u.t.needs_frame());
        u.t.set_custom_props(u.pad, &W, (80, 30));
        u.t.update(&screen, &THEME, Rect::new(0, 0, 120, 120));
        let r = u.t.rect(u.pad).unwrap();
        assert_eq!((r.w, r.h), (80, 30));
    }

    #[test]
    fn a_node_of_another_widget_is_left_alone() {
        static A: Probe1 = Probe1::new(false);
        struct Other;
        static B: Other = Other;
        impl Widget for Other {
            type Props = u8;
            type State = ();
            fn measure(&self, _: &MeasureCx<'_>, _: &u8, _: &()) -> Size {
                Size::new(1, 1)
            }
            fn paint(&self, _: &PaintCx<'_, u8, ()>, _: &mut dyn Canvas) {}
        }
        let mut u = ui(&A);
        u.t.set_custom_props(u.pad, &B, 9);
        assert_eq!(u.t.custom_state(u.pad, &B), None);
        assert_eq!(u.t.custom_state(u.pad, &A), Some((0, false)));
        // And the same widget type in two places is two widgets.
        let root = u.t.root_id().unwrap();
        let second = u.t.custom(Some(root), &A, (1, 1), Style::new()).unwrap();
        assert_ne!(u.t.custom_state(second, &A), None);
    }

    #[test]
    fn an_animated_widget_is_stepped_until_it_says_it_is_done() {
        static W: Probe1 = Probe1::new(true);
        let mut u = ui(&W);
        assert!(u.t.advance(&THEME, 16), "it asked for another frame");
        assert!(u.t.advance(&THEME, 16));
        assert!(!u.t.advance(&THEME, 16), "the third says it is done");
        assert_eq!(W.log(), ["tick 16", "tick 16", "tick 16"]);
        assert_eq!(u.t.custom_state(u.pad, &W), Some((3, false)));
    }

    #[test]
    fn a_hidden_widget_is_neither_stepped_nor_hit() {
        static W: Probe1 = Probe1::new(true);
        let mut u = ui(&W);
        u.t.set_hidden(u.pad, true);
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 120, 120));
        let _ = u.t.advance(&THEME, 16);
        assert!(W.log().is_empty());
    }

    #[test]
    fn in_a_text_ui_it_is_measured_in_cells_and_draws_characters_cut_to_itself() {
        struct Bar;
        static BAR: Bar = Bar;
        impl Widget for Bar {
            type Props = u16;
            type State = ();
            fn measure(&self, cx: &MeasureCx<'_>, p: &u16, _: &()) -> Size {
                assert!(cx.cells(), "this test lays out in cells");
                Size::new(u32::from(*p), 1)
            }
            fn paint(&self, _: &PaintCx<'_, u16, ()>, _: &mut dyn Canvas) {
                unreachable!("a text UI draws cells");
            }
            fn paint_cells(
                &self,
                cx: &PaintCx<'_, u16, ()>,
                cells: &CellCx<'_>,
                out: &mut dyn CellCanvas,
            ) {
                let ink = Ink::new(cx.theme.colors.primary).with(cells.attrs);
                // Too wide on purpose: the canvas cuts it to the widget.
                out.fill(Rect::new(0, 0, 100, 1), cells.glyphs.bar_full, ink);
                let next = out.text(1, 0, "ab", Ink::new(cx.theme.colors.text));
                assert_eq!(next, 3);
            }
        }
        let theme = Theme::CELLS;
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let bar = t.custom(Some(root), &BAR, 6, Style::new()).unwrap();
        t.label(Some(root), "next", crate::TextRole::Body).unwrap();
        t.update(&CellMeasure, &theme, Rect::new(0, 0, 20, 4));
        assert_eq!(t.rect(bar).map(|r| (r.w, r.h)), Some((6, 1)));
        let mut g = Grid::new(20, 4, std::vec![Cell::BLANK; 80]).unwrap();
        t.paint_cells(&mut g, &theme, &CellTheme::UNICODE);
        let row: String = g.row(0).unwrap().iter().map(|c| c.ch).collect();
        assert_eq!(row, "█ab███              ", "{row:?}");
    }
}
