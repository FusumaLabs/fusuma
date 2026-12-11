//! Icons: Lucide's shapes (`fusuma-icons`), stroked at any size in the same integer maths as any other path.
//!
//! An icon is drawn into a square of its size: the 24-unit grid scaled to it, strokes 2 units wide with round caps and
//! joins, as Lucide draws them (and as Vello draws the icon font, whose glyphs are those strokes).

use embedded_graphics::{draw_target::DrawTarget, pixelcolor::Rgb565};
use fusuma_icons::{Cmd, GRID, Icon, Part, STROKE, Shape};
use fusuma_render::{Color, Error, PathCmd, Point, Size, TextStyle, left_edge};

use super::{Blend, Embedded, in_band};
use crate::raster::fill;

/// A path point of the icon in sixteenths of a pixel at `size` pixels: the grid is `GRID` units across.
fn sixteenths(v: i16, size: i64) -> i32 {
    // `v * size * 16 / GRID`, rounded; `size` is at most 2^24, so the product fits.
    let n = i64::from(v) * size * 16;
    let d = i64::from(GRID);
    (n * 2 + d).div_euclid(2 * d) as i32
}

/// The shape's commands as path commands in sixteenths of a pixel.
fn commands(shape: Shape<'static>, size: i64) -> impl Iterator<Item = PathCmd> + Clone {
    let pt = move |p: fusuma_icons::Pt| Point::new(sixteenths(p.x, size), sixteenths(p.y, size));
    shape.map(move |c| match c {
        Cmd::Move(p) => PathCmd::MoveTo(pt(p)),
        Cmd::Line(p) => PathCmd::LineTo(pt(p)),
        Cmd::Cubic(a, b, c) => PathCmd::CubicTo(pt(a), pt(b), pt(c)),
        Cmd::Close => PathCmd::Close,
    })
}

/// The pieces a curve is cut into at `size`: a quarter turn needs more of them the bigger it is.
fn steps(size: u32) -> (i64, i64) {
    let cubic = match size {
        0..=16 => 4,
        17..=32 => 6,
        _ => 8,
    };
    (cubic, cubic)
}

impl<T: DrawTarget<Color = Rgb565> + Blend, L> Embedded<T, L> {
    /// The width and height of `text` as icons: a square of `size` for each character.
    pub(crate) fn icons_size(text: &str, size: u32) -> Size {
        let n = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
        Size::new(n.saturating_mul(size), if n == 0 { 0 } else { size })
    }

    /// Draws each character of `text` that is an icon of the font, a square of `style.size` after the last.
    pub(crate) fn draw_icons(
        &mut self,
        text: &str,
        at: Point,
        style: &TextStyle,
    ) -> Result<(), Error<T::Error>> {
        let size = style.size;
        let left = left_edge(at.x, Self::icons_size(text, size).w, style.align);
        let (mut x, step) = (i64::from(left), i64::from(size));
        for c in text.chars() {
            if let Some(icon) = Icon::from_glyph(c) {
                let filled = Icon::is_filled_glyph(c);
                let fill = filled.then_some(style.knockout);
                self.draw_icon(icon, fill, x, i64::from(at.y), size, style.color)?;
            }
            x += step;
        }
        Ok(())
    }

    /// Draws `icon` with its top left at `(x, y)`, `size` pixels square, in `color`. With a `fill` (`Some`) its closed shapes
    /// are filled in as well as stroked, and the details inside them cut out in the colour inside `fill`; with none of
    /// that colour (`Some(None)`) a shape with details is not filled in.
    pub(crate) fn draw_icon(
        &mut self,
        icon: Icon,
        fill: Option<Option<Color>>,
        x: i64,
        y: i64,
        size: u32,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        let Some(shapes) = icon.shapes() else {
            return Ok(());
        };
        let (tx, ty) = self.offset();
        let (px, py) = (x + tx, y + ty);
        if size == 0
            || color.a == 0
            || !(in_band(px)
                && in_band(py)
                && in_band(px + i64::from(size))
                && in_band(py + i64::from(size)))
        {
            return Ok(());
        }
        let n = i64::from(size);
        let origin = (px * 16, py * 16);
        let width =
            (i64::from(STROKE) * n * 16 * 2 + i64::from(GRID)).div_euclid(2 * i64::from(GRID));
        // The solid shapes and outlines first, the details cut out of them after.
        for pass in [false, true] {
            for (shape, part) in shapes.parts() {
                if (part == Part::Detail) != pass {
                    continue;
                }
                let (fills, ink) = match (fill, part) {
                    (None, _) => (shape.filled, color),
                    (Some(_), Part::Outline) => (shape.filled, color),
                    (Some(knock), Part::Solid { holes }) => (!holes || knock.is_some(), color),
                    (Some(knock), Part::Detail) => (shape.is_closed(), knock.unwrap_or(color)),
                };
                if fills
                    && let Ok(o) =
                        fill::Outline::fill_icon(commands(shape.clone(), n), origin, steps(size))
                {
                    self.cover_outline(&o, ink)?;
                }
                let whole = fill::Outline::stroke_icon(
                    commands(shape.clone(), n),
                    width,
                    origin,
                    steps(size),
                )
                .ok();
                // Too many edges (or crossings of a line) for one outline: stroke it a command at a time, the round
                // caps joining the pieces.
                if !whole.is_some_and(|o| self.cover_outline(&o, ink).unwrap_or(true)) {
                    self.stroke_pieces(shape, n, width, origin, size, ink)?;
                }
            }
        }
        Ok(())
    }

    /// Paints an outline; `false` when it was too complex to (nothing, or part of it, is painted).
    fn cover_outline(&mut self, o: &fill::Outline, color: Color) -> Result<bool, Error<T::Error>> {
        match self.coverage(o, fill::Rule::NonZero, color) {
            Ok(()) => Ok(true),
            Err(Error::TooComplex) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Strokes a shape piece by piece, each line or curve its own outline.
    fn stroke_pieces(
        &mut self,
        shape: Shape<'static>,
        n: i64,
        width: i64,
        origin: (i64, i64),
        size: u32,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        let mut at = Point::new(0, 0);
        let mut first = at;
        for cmd in commands(shape, n) {
            let piece = match cmd {
                PathCmd::MoveTo(p) => {
                    (at, first) = (p, p);
                    continue;
                }
                PathCmd::Close => {
                    let p = [PathCmd::MoveTo(at), PathCmd::LineTo(first)];
                    at = first;
                    p
                }
                PathCmd::LineTo(p) | PathCmd::QuadTo(_, p) | PathCmd::CubicTo(_, _, p) => {
                    let piece = [PathCmd::MoveTo(at), cmd];
                    at = p;
                    piece
                }
            };
            if let Ok(o) =
                fill::Outline::stroke_icon(piece.iter().copied(), width, origin, steps(size))
            {
                self.cover_outline(&o, color)?;
            }
        }
        Ok(())
    }
}
