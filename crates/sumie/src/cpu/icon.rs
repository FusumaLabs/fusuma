//! Icons: Lucide's shapes (`fusuma-icons`), stroked at any size in the same integer maths as any other path.
//!
//! An icon is drawn into a square of its size: the 24-unit grid scaled to it, strokes 2 units wide with round caps and
//! joins, as Lucide draws them (and as Vello draws the icon font, whose glyphs are those strokes).

use embedded_graphics::draw_target::DrawTarget;
use fusuma_icons::{Cmd, GRID, Icon, Part, STROKE, Shape};
use fusuma_render::{Color, Error, PathCmd, Point, Size, TextStyle, left_edge};

use super::{Blend, Embedded, Pixel, in_band};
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

impl<P: Pixel, T: DrawTarget<Color = P> + Blend<P>, L> Embedded<T, L> {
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
                // A plain stroked icon from its mask, made once and kept (with run-time text, where the heap may be
                // asked); a filled one with nothing closed to fill is the same icon.
                #[cfg(feature = "text")]
                if self.run_time_text
                    && size <= 512
                    && (!filled || !icon.shapes().is_some_and(|mut s| s.any(|s| s.is_closed())))
                {
                    self.draw_icon_mask(icon, c, x, i64::from(at.y), size, style.color)?;
                    x += step;
                    continue;
                }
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

    /// Draws plain stroked `icon` (character `c`) from its mask with its top left at `(x, y)`.
    #[cfg(feature = "text")]
    fn draw_icon_mask(
        &mut self,
        icon: Icon,
        c: char,
        x: i64,
        y: i64,
        size: u32,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        let (tx, ty) = self.offset();
        let (px, py) = (x + tx, y + ty);
        if size == 0 || color.a == 0 || !(in_band(px) && in_band(py)) || self.state.clip.is_empty()
        {
            return Ok(());
        }
        let mut glyphs = core::mem::take(&mut self.glyphs);
        let mask = glyphs.icon(c, size, || icon_mask(icon, size));
        let result = self.blend_mask(mask, (px, py), color);
        self.glyphs = glyphs;
        result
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

/// Coverage `a` over coverage `d` (`a + d (1 - a)`), rounded to the nearest: white mixed over the alpha so far.
#[cfg(feature = "text")]
fn over(a: u8, d: u8) -> u8 {
    let v = 255 * u32::from(a) + u32::from(d) * (255 - u32::from(a)) + 128;
    ((v + (v >> 8)) >> 8).min(255) as u8
}

/// The coverage of plain stroked `icon` at `size`, its square's top left at (0, 0): each shape filled where it is filled
/// and stroked, put together as one (an overlap covers once, as the icon font's glyph does).
#[cfg(feature = "text")]
fn icon_mask(icon: Icon, size: u32) -> super::text::Mask {
    let Some(shapes) = icon.shapes() else {
        return super::text::Mask::default();
    };
    // Round caps reach half a stroke past the grid's edge: room for them.
    let m = (size / 8 + 1) as i32;
    let side = size + 2 * m as u32;
    let mut alpha = alloc::vec![0u8; side as usize * side as usize];
    let n = i64::from(size);
    let origin = (i64::from(m) * 16, i64::from(m) * 16);
    let width = (i64::from(STROKE) * n * 16 * 2 + i64::from(GRID)).div_euclid(2 * i64::from(GRID));
    let bounds = (0, 0, i64::from(side), i64::from(side));
    let mut put = |o: &fill::Outline| {
        let _ = fill::rasterize(o, fill::Rule::NonZero, bounds, |y, x, run| {
            let at = y as usize * side as usize + x as usize;
            let mut add = |i: usize, a: u8| {
                let d = &mut alpha[at + i];
                *d = over(a, *d);
            };
            match run {
                fill::Run::Solid(k) => (0..k).for_each(|i| add(i, 255)),
                fill::Run::Edge(a) => a.iter().enumerate().for_each(|(i, &v)| add(i, v)),
            }
        });
    };
    // In `draw_icon`'s order: the solid shapes and outlines, then the details.
    let ordered = shapes
        .parts()
        .filter(|(_, p)| *p != Part::Detail)
        .chain(shapes.parts().filter(|(_, p)| *p == Part::Detail));
    for (shape, _) in ordered {
        if shape.filled
            && let Ok(o) = fill::Outline::fill_icon(commands(shape.clone(), n), origin, steps(size))
        {
            put(&o);
        }
        match fill::Outline::stroke_icon(commands(shape.clone(), n), width, origin, steps(size)) {
            Ok(o) => put(&o),
            Err(_) => {
                // Too many edges for one outline: a command at a time.
                let (mut at, mut first) = (Point::new(0, 0), Point::new(0, 0));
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
                    if let Ok(o) = fill::Outline::stroke_icon(
                        piece.iter().copied(),
                        width,
                        origin,
                        steps(size),
                    ) {
                        put(&o);
                    }
                }
            }
        }
    }
    super::text::Mask {
        left: -m,
        top: -m,
        w: side,
        h: side,
        alpha,
        colors: alloc::vec::Vec::new(),
        serial: 0,
    }
}

#[cfg(all(test, feature = "text"))]
mod tests {
    #[test]
    fn coverage_over_coverage_is_rounded_to_the_nearest() {
        for a in 0..=255u8 {
            for d in 0..=255u8 {
                let want = (255.0 * f64::from(a) + f64::from(d) * (255.0 - f64::from(a))) / 255.0;
                assert_eq!(f64::from(super::over(a, d)), want.round(), "{a} over {d}");
            }
        }
    }
}
