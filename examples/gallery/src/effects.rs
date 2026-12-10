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
    /// The same curve, unbroken, to compare with.
    Solid,
    /// Dots: a dash as long as the line is wide.
    Dots,
    /// Long dashes with long gaps.
    Long,
    /// A thick dashed line.
    Thick,
    /// A box with round corners, outlined in dashes (a drop zone, a placeholder).
    Frame,
}

impl Effect {
    /// The name under the swatch.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Linear => "Linear gradient",
            Self::Stops => "Three stops, rounded",
            Self::Radial => "Radial gradient",
            Self::Dashes => "Dashed",
            Self::Solid => "Solid",
            Self::Dots => "Dotted",
            Self::Long => "Long dashes",
            Self::Thick => "Thick",
            Self::Frame => "Dashed outline",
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
            n => {
                let (x1, x2, y) = (4, w as i32 - 4, h as i32 / 2);
                let curve = [
                    PathCmd::MoveTo(Point::new(x1, y)),
                    PathCmd::CubicTo(
                        Point::new(x1 + (x2 - x1) / 3, y - 40),
                        Point::new(x1 + (x2 - x1) * 2 / 3, y + 40),
                        Point::new(x2, y),
                    ),
                ];
                match n {
                    3 => canvas.stroke_path_dashed(&curve, 3, Dash::new(8, 5), INK),
                    4 => canvas.stroke_path(&curve, 3, INK),
                    5 => canvas.stroke_path_dashed(&curve, 3, Dash::new(3, 7), INK),
                    6 => canvas.stroke_path_dashed(&curve, 3, Dash::new(18, 10), INK),
                    7 => canvas.stroke_path_dashed(&curve, 6, Dash::new(12, 8), INK),
                    _ => {
                        // A rectangle with corners cut by quadratic curves.
                        let (l, t, r, b, c) = (4, 4, w as i32 - 4, h as i32 - 4, 12);
                        let frame = [
                            PathCmd::MoveTo(Point::new(l + c, t)),
                            PathCmd::LineTo(Point::new(r - c, t)),
                            PathCmd::QuadTo(Point::new(r, t), Point::new(r, t + c)),
                            PathCmd::LineTo(Point::new(r, b - c)),
                            PathCmd::QuadTo(Point::new(r, b), Point::new(r - c, b)),
                            PathCmd::LineTo(Point::new(l + c, b)),
                            PathCmd::QuadTo(Point::new(l, b), Point::new(l, b - c)),
                            PathCmd::LineTo(Point::new(l, t + c)),
                            PathCmd::QuadTo(Point::new(l, t), Point::new(l + c, t)),
                            PathCmd::Close,
                        ];
                        canvas.stroke_path_dashed(&frame, 2, Dash::new(6, 4), INK);
                    }
                }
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

/// Width of [`PICTURE`].
pub const PICTURE_W: u32 = 32;
/// Height of [`PICTURE`].
pub const PICTURE_H: u32 = 20;

/// A small picture made at build time (no file, so it is the same on a chip): a sky that fades into a sea, a sun in the
/// top left corner and a red frame, so what a fit or an anchor cuts off can be seen.
pub static PICTURE: [u8; (PICTURE_W * PICTURE_H * 4) as usize] = make_picture();

const fn make_picture() -> [u8; (PICTURE_W * PICTURE_H * 4) as usize] {
    let mut out = [0u8; (PICTURE_W * PICTURE_H * 4) as usize];
    let mut y = 0;
    while y < PICTURE_H {
        let mut x = 0;
        while x < PICTURE_W {
            let i = ((y * PICTURE_W + x) * 4) as usize;
            let t = (y * 255 / (PICTURE_H - 1)) as u8;
            // Sky above the middle, sea below it.
            let (mut r, mut g, mut b) = if y < PICTURE_H / 2 {
                (60 + t / 2, 120 + t / 2, 230)
            } else {
                (20, 90 - t / 4, 140 + t / 4)
            };
            // The sun.
            let (dx, dy) = (x as i32 - 6, y as i32 - 5);
            if dx * dx + dy * dy <= 12 {
                (r, g, b) = (255, 210, 70);
            }
            // The frame.
            if x == 0 || y == 0 || x == PICTURE_W - 1 || y == PICTURE_H - 1 {
                (r, g, b) = (230, 60, 70);
            }
            out[i] = r;
            out[i + 1] = g;
            out[i + 2] = b;
            out[i + 3] = 255;
            x += 1;
        }
        y += 1;
    }
    out
}

/// A dot in one colour (its props are the colour as `0xRRGGBB`): what a palette looks like in the theme dropdown.
pub struct Dot;

/// The one [`Dot`] every row points at.
pub static DOT: Dot = Dot;

impl Widget for Dot {
    type Props = u32;
    type State = ();

    fn measure(&self, _: &MeasureCx<'_>, _: &u32, (): &()) -> Size {
        Size::new(16, 16)
    }

    fn paint(&self, cx: &PaintCx<'_, u32, ()>, canvas: &mut dyn Canvas) {
        let r = cx.size.w.min(cx.size.h) / 2;
        canvas.fill_circle(
            Point::new(r as i32, r as i32),
            r,
            Color::rgb(
                (*cx.props >> 16) as u8,
                (*cx.props >> 8) as u8,
                *cx.props as u8,
            ),
        );
    }
}
