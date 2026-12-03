//! The Effects page: what the renderer draws beyond boxes and text, each in a box of its own (gradients, a dashed stroke, a
//! shader), painted by two small widgets that need no state of the app.

use fusuma::render::effects::Gradient;
use fusuma::render::{Color, Dash, PathCmd, Point, Rect, ShaderCx, Size};
use fusuma::ui::{Canvas, MeasureCx, PaintCx, ShaderBox, Widget};

/// Which effect a [`Swatch`] paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Two colours down the box.
    Linear,
    /// Four colours across, with rounded corners.
    Stops,
    /// From the middle outwards, in a disc.
    Radial,
    /// A curve stroked in dashes.
    Dashes,
}

impl Effect {
    /// The name under the swatch.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Linear => "Linear gradient",
            Self::Stops => "Three stops, rounded",
            Self::Radial => "Radial gradient",
            Self::Dashes => "Dashed stroke",
        }
    }
}

const SKY: Color = Color::rgb(30, 90, 200);
const SUN: Color = Color::rgb(255, 190, 60);
const ROSE: Color = Color::rgb(220, 60, 100);
const INK: Color = Color::rgb(120, 220, 170);

/// A box that paints one [`Effect`].
pub struct Swatch;

/// The one [`Swatch`] every page view points at.
pub static SWATCH: Swatch = Swatch;

impl Widget for Swatch {
    type Props = u32;
    type State = ();

    fn measure(&self, _: &MeasureCx<'_>, _: &u32, _: &()) -> Size {
        Size::new(120, 64)
    }

    fn paint(&self, cx: &PaintCx<'_, u32, ()>, canvas: &mut dyn Canvas) {
        let (w, h) = (cx.size.w, cx.size.h);
        let all = Rect::new(0, 0, w, h);
        match *cx.props {
            0 => canvas.fill_gradient(all, 0, Gradient::vertical(SKY, SUN)),
            1 => canvas.fill_gradient(
                all,
                16,
                Gradient::horizontal(SKY, SUN)
                    .stop(400, ROSE)
                    .stop(700, INK),
            ),
            2 => canvas.fill_gradient(all, w.min(h) / 2, Gradient::radial(SUN, SKY)),
            _ => {
                let (x1, x2, y) = (4, w as i32 - 4, h as i32 / 2);
                let path = [
                    PathCmd::MoveTo(Point::new(x1, y)),
                    PathCmd::CubicTo(
                        Point::new(x1 + (x2 - x1) / 3, y - 40),
                        Point::new(x1 + (x2 - x1) * 2 / 3, y + 40),
                        Point::new(x2, y),
                    ),
                ];
                canvas.stroke_path_dashed(&path, 3, Dash::new(8, 5), INK);
            }
        }
    }
}

/// A moving pattern: bands that travel with the time, `params[0]` a hue shift.
pub fn bands(x: u32, y: u32, f: &ShaderCx) -> Color {
    let t = f.time_ms / 12;
    let v = ((x + y + t) % 48) as u8 * 5;
    Color::rgb(v, 60u8.wrapping_add(f.params[0] as u8), 255 - v)
}

/// The shader the page shows.
pub static BANDS: ShaderBox<fn(u32, u32, &ShaderCx) -> Color> = ShaderBox::new(bands);
