//! Vector pictures as widgets: a Lottie animation that plays with the frame clock (a view only says whether it loops or is
//! paused) and an SVG that is still.

use std::convert::Infallible;
use std::sync::OnceLock;

use fusuma_render::{Color, PathCmd, Size};
use fusuma_ui::{Canvas, Description, EventCx, MeasureCx, PaintCx, Role, Widget};
use fusuma_vector::{Lottie, Paths, Svg};

/// How a [`LottieBox`] plays: from the start, once or over and over, running or held where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Play {
    /// Starts again at the end; otherwise it stays on its last frame.
    pub looped: bool,
    /// Held where it is (the clock does not run, and no frames are asked for).
    pub paused: bool,
}

fusuma_ui::pack_struct!(Play {
    looped: bool,
    paused: bool
});

impl Play {
    /// Once, running.
    #[must_use]
    pub const fn once() -> Self {
        Self {
            looped: false,
            paused: false,
        }
    }

    /// Over and over, running.
    #[must_use]
    pub const fn looping() -> Self {
        Self {
            looped: true,
            paused: false,
        }
    }

    /// The same, held.
    #[must_use]
    pub const fn paused(mut self, paused: bool) -> Self {
        self.paused = paused;
        self
    }
}

/// A widget that plays the Lottie animation in `source` (JSON text) in its box, the whole composition centred and its proportions
/// kept. Keep it in a `static` and put it in a view with `widget(&PLAY, Play::looping())`.
///
/// The text is read the first time the widget is used; an animation that cannot be read is an empty box (and
/// [`is_readable`](Self::is_readable) says so). The clock is the box's own: it counts the milliseconds the box has been shown.
/// It is as big as the composition unless the style says otherwise. In a text UI it is not drawn.
///
/// ```
/// use fusuma::{LottieBox, Play, column, widget};
///
/// const JSON: &str = r#"{"w":20,"h":20,"fr":10,"ip":0,"op":10,"layers":[]}"#;
/// static SPIN: LottieBox = LottieBox::new(JSON);
///
/// assert!(SPIN.is_readable());
/// let view = column((widget::<LottieBox, ()>(&SPIN, Play::looping()),));
/// assert_eq!(fusuma::doc::built::<(), _>(&view).nodes(), 2);
/// ```
#[derive(Debug)]
pub struct LottieBox {
    source: &'static str,
    parsed: OnceLock<Option<Lottie>>,
}

impl LottieBox {
    /// A box that plays `source`.
    #[must_use]
    pub const fn new(source: &'static str) -> Self {
        Self {
            source,
            parsed: OnceLock::new(),
        }
    }

    fn lottie(&self) -> Option<&Lottie> {
        self.parsed
            .get_or_init(|| Lottie::parse(self.source).ok())
            .as_ref()
    }

    /// Whether the text is an animation this toolkit can read.
    #[must_use]
    pub fn is_readable(&self) -> bool {
        self.lottie().is_some()
    }
}

/// A [`Canvas`] that takes the paths of a picture.
struct OnCanvas<'a>(&'a mut dyn Canvas);

impl Paths for OnCanvas<'_> {
    type Error = Infallible;

    fn fill_path(&mut self, path: &[PathCmd], color: Color) -> Result<(), Infallible> {
        self.0.fill_path(path, color);
        Ok(())
    }

    fn stroke_path(
        &mut self,
        path: &[PathCmd],
        width: u32,
        color: Color,
    ) -> Result<(), Infallible> {
        self.0.stroke_path(path, width, color);
        Ok(())
    }
}

impl Widget for LottieBox {
    type Props = Play;
    /// The clock in milliseconds, at most the length of the animation unless it loops.
    type State = u32;
    const ANIMATED: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, _: &Play, _: &u32) -> Size {
        self.lottie().map_or(Size::new(64, 64), |l| {
            Size::new(l.width.ceil() as u32, l.height.ceil() as u32)
        })
    }

    fn paint(&self, cx: &PaintCx<'_, Play, u32>, canvas: &mut dyn Canvas) {
        let Some(l) = self.lottie() else { return };
        let frame = l.frame_at(*cx.state, cx.props.looped);
        let rect = fusuma_render::Rect::new(0, 0, cx.size.w, cx.size.h);
        // The canvas keeps the first error of a renderer itself; there is nothing to handle here.
        let _ = l.draw_paths(&mut OnCanvas(canvas), rect, frame);
    }

    fn tick(&self, cx: &mut EventCx<'_, Play, u32>, dt_ms: u32) -> bool {
        let Some(l) = self.lottie() else { return false };
        if cx.props.paused {
            return false;
        }
        let end = l.duration_ms();
        if cx.props.looped {
            // Never grows without end: it wraps at the length.
            *cx.state = (cx.state.saturating_add(dt_ms)) % end.max(1);
            true
        } else if *cx.state >= end {
            false
        } else {
            *cx.state = cx.state.saturating_add(dt_ms).min(end);
            true
        }
    }

    fn describe(&self, _: &Play, _: &u32) -> Description {
        Description::new(Role::Image)
    }
}

/// A widget that draws the SVG in `source` (text) in its box, the whole picture centred and its proportions kept; `currentColor` is
/// the theme's text colour, so an icon follows light and dark. Keep it in a `static`, and put it in a view with `widget(&LOGO, ())`.
///
/// The text is read the first time the widget is used; a picture that cannot be read is an empty box
/// ([`is_readable`](Self::is_readable) says so). It is as big as the picture says unless the style says otherwise. It is not
/// drawn in a text UI.
///
/// ```
/// use fusuma::{SvgBox, column, widget};
///
/// static DOT: SvgBox = SvgBox::new(r#"<svg viewBox="0 0 10 10"><circle cx="5" cy="5" r="4" fill="currentColor"/></svg>"#);
///
/// assert!(DOT.is_readable());
/// let view = column((widget::<SvgBox, ()>(&DOT, ()),));
/// assert_eq!(fusuma::doc::built::<(), _>(&view).nodes(), 2);
/// ```
#[derive(Debug)]
pub struct SvgBox {
    source: &'static str,
    parsed: OnceLock<Option<Svg>>,
}

impl SvgBox {
    /// A box that draws `source`.
    #[must_use]
    pub const fn new(source: &'static str) -> Self {
        Self {
            source,
            parsed: OnceLock::new(),
        }
    }

    fn svg(&self) -> Option<&Svg> {
        self.parsed
            .get_or_init(|| Svg::parse(self.source).ok())
            .as_ref()
    }

    /// Whether the text is a picture this toolkit can read.
    #[must_use]
    pub fn is_readable(&self) -> bool {
        self.svg().is_some()
    }
}

impl Widget for SvgBox {
    type Props = ();
    type State = ();

    fn measure(&self, _: &MeasureCx<'_>, (): &(), (): &()) -> Size {
        self.svg().map_or(Size::new(24, 24), |s| {
            Size::new(s.width.ceil() as u32, s.height.ceil() as u32)
        })
    }

    fn paint(&self, cx: &PaintCx<'_, (), ()>, canvas: &mut dyn Canvas) {
        let Some(s) = self.svg() else { return };
        let rect = fusuma_render::Rect::new(0, 0, cx.size.w, cx.size.h);
        let _ = s.draw_paths(&mut OnCanvas(canvas), rect, cx.theme.colors.text);
    }

    fn describe(&self, (): &(), (): &()) -> Description {
        Description::new(Role::Image)
    }
}
