//! Icons: Lucide's shapes (`fusuma-icons`), stroked at any size in the same integer maths as any other path.
//!
//! An icon is drawn into a square of its size: the 24-unit grid scaled to it, strokes 2 units wide with round caps and
//! joins, as Lucide draws them (and as Vello draws the icon font, whose glyphs are those strokes).

use embedded_graphics::draw_target::DrawTarget;
use fusuma_icons::{Cmd, GRID, Icon, Part, Pt, STROKE, Shape, UNIT};
use fusuma_render::{Color, Error, PathCmd, Point, Rect, Size, TextStyle, left_edge};

use super::{Blend, Embedded, Pixel, in_band, px};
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

/// Preflight one outline without holding it alongside another. A second construction
/// of the same immutable commands is deterministic; it is checked again when painted.
#[inline(never)]
fn plus_outline_available(
    shape: Shape<'static>,
    n: i64,
    width: i64,
    origin: (i64, i64),
    size: u32,
) -> bool {
    fill::Outline::stroke_icon(commands(shape, n), width, origin, steps(size)).is_ok()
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
                // A Plus glyph has two intersecting same-colour strokes, not two
                // independently translucent paints. Leave all other icon semantics alone.
                if icon == Icon::Plus
                    && style.color.a < 255
                    && self.draw_plus_once(x, i64::from(at.y), size, style.color)?
                {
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

    /// Draw a translucent Plus glyph once at its crossing, keeping its ordinary stroked caps and edges.
    /// `false` means that no pixel has been painted and the ordinary icon path must be used.
    fn draw_plus_once(
        &mut self,
        x: i64,
        y: i64,
        size: u32,
        color: Color,
    ) -> Result<bool, Error<T::Error>> {
        if size < 24 || color.a == 0 || self.state.clip.is_empty() {
            return Ok(false);
        }
        let Some(mut shapes) = Icon::Plus.shapes() else {
            return Ok(false);
        };
        let (Some(h), Some(v)) = (shapes.next(), shapes.next()) else {
            return Ok(false);
        };
        let p = |x, y| Pt {
            x: x * UNIT,
            y: y * UNIT,
        };
        if shapes.next().is_some()
            || h.filled
            || v.filled
            || !h.clone().eq([Cmd::Move(p(5, 12)), Cmd::Line(p(19, 12))])
            || !v.clone().eq([Cmd::Move(p(12, 5)), Cmd::Line(p(12, 19))])
        {
            return Ok(false);
        }
        let (tx, ty) = self.offset();
        let (x, y) = (x + tx, y + ty);
        if !(in_band(x)
            && in_band(y)
            && in_band(x + i64::from(size))
            && in_band(y + i64::from(size)))
        {
            return Ok(false);
        }
        let n = i64::from(size);
        let width =
            (i64::from(STROKE) * n * 16 * 2 + i64::from(GRID)).div_euclid(2 * i64::from(GRID));
        let half = width * 8; // stroke_icon uses width in sixteenths, then halves in 24.8.
        let coord = |origin: i64, v: i16| (origin * 16 + i64::from(sixteenths(v, n))) * 16;
        let (hx0, hx1, cx) = (coord(x, 5 * UNIT), coord(x, 19 * UNIT), coord(x, 12 * UNIT));
        let (vy0, vy1, cy) = (coord(y, 5 * UNIT), coord(y, 19 * UNIT), coord(y, 12 * UNIT));
        // The stroker stores 24.8 coordinates in i32; avoid changing its saturation behavior.
        if [
            hx0 - half,
            hx1 + half,
            cx - half,
            cx + half,
            vy0 - half,
            vy1 + half,
            cy - half,
            cy + half,
        ]
        .into_iter()
        .any(|q| i32::try_from(q).is_err())
        {
            return Ok(false);
        }
        let (lx, rx, ly, ry) = (cx - half, cx + half, cy - half, cy + half);
        let (jx0, jx1, jy0, jy1) = (
            lx.div_euclid(256),
            (rx + 255).div_euclid(256),
            ly.div_euclid(256),
            (ry + 255).div_euclid(256),
        );
        // The entire junction pixel box lies along both straight bodies, away from their caps.
        if jx0 * 256 < hx0 + half
            || jx1 * 256 > hx1 - half
            || jy0 * 256 < vy0 + half
            || jy1 * 256 > vy1 - half
        {
            return Ok(false);
        }
        let original = self.state.clip;
        let (x0, y0) = (i64::from(original.x), i64::from(original.y));
        let (x1, y1) = (x0 + i64::from(original.w), y0 + i64::from(original.h));
        if i32::try_from(x1).is_err() || i32::try_from(y1).is_err() {
            return Ok(false);
        }
        let (ax, bx, ay, by) = (jx0.max(x0), jx1.min(x1), jy0.max(y0), jy1.min(y1));
        if ax >= bx || ay >= by {
            return Ok(false);
        }
        // Preflight both before painting. Build them one at a time to avoid retaining
        // two fixed-capacity outlines on small no-alloc task stacks.
        let origin = (x * 16, y * 16);
        if !plus_outline_available(h.clone(), n, width, origin, size)
            || !plus_outline_available(v.clone(), n, width, origin, size)
        {
            return Ok(false);
        }
        let rect = |x0: i64, y0: i64, x1: i64, y1: i64| {
            Rect::new(x0 as i32, y0 as i32, (x1 - x0) as u32, (y1 - y0) as u32)
        };
        // These four rectangles partition the original clip outside the junction.
        let outside = [
            rect(x0, y0, x1, ay),
            rect(x0, by, x1, y1),
            rect(x0, ay, ax, by),
            rect(bx, ay, x1, by),
        ];
        for shape in [h, v] {
            let outline =
                match fill::Outline::stroke_icon(commands(shape, n), width, origin, steps(size)) {
                    Ok(outline) => outline,
                    // Preflight succeeded; do not fall back and repaint if reconstruction ever fails.
                    Err(_) => {
                        self.state.clip = original;
                        return Err(Error::TooComplex);
                    }
                };
            for clip in outside {
                self.state.clip = clip;
                if let Err(error) = self.coverage(&outline, fill::Rule::NonZero, color) {
                    self.state.clip = original;
                    return Err(error);
                }
            }
        }
        self.state.clip = original;
        let value: P = px(color);
        let alpha = |x: i64, y: i64| {
            let xshare = ((x * 256 + 256).min(rx) - (x * 256).max(lx)).clamp(0, 256) as u32;
            let yshare = ((y * 256 + 256).min(ry) - (y * 256).max(ly)).clamp(0, 256) as u32;
            let area = 256 * (xshare + yshare) - xshare * yshare;
            let coverage = (area * 255 + 32768) / 65536;
            (coverage * u32::from(color.a) / 255) as u8
        };
        for row in ay..by {
            // Interior pixels are fully covered by the vertical stroke. Only the two
            // edge pixels may have fractional union coverage, regardless of icon size.
            self.blend(ax as i32, row as i32, &[alpha(ax, row)], value)?;
            if bx - ax > 1 {
                self.span(row, ax + 1, bx - 1, value, color.a)?;
                self.blend((bx - 1) as i32, row as i32, &[alpha(bx - 1, row)], value)?;
            }
        }
        Ok(true)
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

#[cfg(test)]
#[cfg(feature = "text")]
mod tests {
    extern crate std;
    use std::vec;
    use std::vec::Vec;

    use fusuma_icons::{GRID, Icon};
    use fusuma_render::{Color, Font, Point, Probe, Rect, Renderer, TextStyle};

    use super::*;
    use crate::cpu::Frame32;
    use crate::cpu::text::Mask;

    type Wide = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

    /// A `w x h` RGBA8 picture of black, drawing icons from their masks when `run_time_text`.
    fn wide(w: u16, h: u16, run_time_text: bool) -> Wide {
        let frame = Frame32::new(w, h, vec![0u32; usize::from(w) * usize::from(h)]).unwrap();
        let mut r = Embedded::with_layers(frame, Vec::new());
        r.set_run_time_text(run_time_text);
        r.clear(Color::BLACK).unwrap();
        r
    }

    fn at(r: &Wide, x: i32, y: i32) -> Color {
        r.pixel(x, y).unwrap()
    }

    /// `text` in the icon font at `size`, white unless `color`, its top left at `(2, 2)`.
    fn icons(r: &mut Wide, text: &str, size: u32, color: Color) {
        let style = TextStyle::new(size, color).font(Font::Icons);
        r.draw_text(text, Point::new(2, 2), &style).unwrap();
    }

    fn glyph(icon: Icon) -> std::string::String {
        std::string::String::from(icon.glyph())
    }

    #[test]
    fn a_point_of_an_icon_lands_on_the_nearest_sixteenth_of_a_pixel() {
        // `v` is in sixtyfourths of a grid unit: the point is at `v / GRID` of the size, that is `v * size * 16 / GRID`
        // sixteenths of a pixel, rounded to the nearest, a half up.
        for v in (-100i16..=1700).step_by(7) {
            for size in 1i64..=64 {
                let exact = f64::from(v) * size as f64 * 16.0 / f64::from(GRID);
                assert_eq!(
                    i64::from(sixteenths(v, size)),
                    (exact + 0.5).floor() as i64,
                    "{v} at {size} px"
                );
            }
        }
        // The whole grid is the size, in sixteenths.
        assert_eq!(sixteenths(GRID, 10), 160);
        // At 1 px a sixteenth is 96 of `v`: 47 is a little under a half of it, 48 a half, -48 minus a half.
        assert_eq!(sixteenths(47, 1), 0);
        assert_eq!(sixteenths(48, 1), 1);
        assert_eq!(sixteenths(-48, 1), 0);
        assert_eq!(sixteenths(-49, 1), -1);
        assert_eq!(sixteenths(32, 3), 1);
    }

    #[test]
    fn a_curve_is_cut_into_more_pieces_the_bigger_the_icon() {
        for (size, pieces) in [
            (0, 4),
            (1, 4),
            (16, 4),
            (17, 6),
            (32, 6),
            (33, 8),
            (512, 8),
            (u32::MAX, 8),
        ] {
            assert_eq!(steps(size), (pieces, pieces), "at {size} px");
        }
    }

    #[test]
    fn every_character_takes_a_square_of_the_size_after_the_last_icon_or_not() {
        // Three characters of 24 px from x = 2: an icon, a letter that draws nothing, an icon. A minus is a line across
        // the middle of its square, units 5 to 19, rows 11 to 13.
        let text = std::format!("{}a{}", glyph(Icon::Minus), glyph(Icon::Minus));
        for run_time_text in [true, false] {
            let mut r = wide(80, 30, run_time_text);
            icons(&mut r, &text, 24, Color::WHITE);
            for (x, y, want) in [
                (14, 13, Color::WHITE),
                (14, 14, Color::WHITE),
                (38, 13, Color::BLACK),
                (38, 14, Color::BLACK),
                (62, 13, Color::WHITE),
                (62, 14, Color::WHITE),
                (62, 12, Color::BLACK),
                (62, 15, Color::BLACK),
            ] {
                assert_eq!(
                    at(&r, x, y),
                    want,
                    "({x}, {y}), run-time text {run_time_text}"
                );
            }
        }
    }

    #[test]
    fn from_its_mask_two_strokes_crossing_are_covered_once_and_a_translucent_icon_is_as_light_there()
     {
        // A plus: two lines crossing in units 11 to 13, so at 24 px from (2, 2) the pixels 13 and 14. In half-clear white on
        // black every pixel of ink is 255 * 128 / 255 = 128, crossing or not, when the icon is one coverage.
        let half = Color::rgba(255, 255, 255, 128);
        let mut r = wide(32, 32, true);
        icons(&mut r, &glyph(Icon::Plus), 24, half);
        let (arm, cross) = (at(&r, 9, 13), at(&r, 13, 13));
        assert!((127..=129).contains(&arm.r), "{arm:?}");
        assert_eq!(
            (cross.r, cross.g, cross.b),
            (arm.r, arm.g, arm.b),
            "{cross:?}"
        );
    }

    #[test]
    fn translucent_plus_glyph_crossing_is_composited_once() {
        // The Plus glyph is one translucent object, including its crossing.
        let half = Color::rgba(255, 255, 255, 128);
        let mut r = wide(32, 32, false);
        icons(&mut r, &glyph(Icon::Plus), 24, half);
        let (arm, cross) = (at(&r, 9, 13), at(&r, 13, 13));
        assert!((127..=129).contains(&arm.r), "{arm:?}");
        assert_eq!(cross.r, 128, "{cross:?}");
    }

    #[test]
    fn plus_union_keeps_original_stroke_pixels_outside_its_junction() {
        let ink = Color::rgba(255, 255, 255, 128);
        for size in [24u32, 25, 33, 48, 56] {
            let mut result = wide(64, 64, false);
            let mut paths = wide(64, 64, false);
            icons(&mut result, &glyph(Icon::Plus), size, ink);
            paths.draw_icon(Icon::Plus, None, 2, 2, size, ink).unwrap();
            let n = i64::from(size);
            let center = (2 * 16 + i64::from(sixteenths(12 * UNIT, n))) * 16;
            let width =
                (i64::from(STROKE) * n * 16 * 2 + i64::from(GRID)).div_euclid(2 * i64::from(GRID));
            let low = (center - width * 8).div_euclid(256);
            let high = (center + width * 8 + 255).div_euclid(256);
            for y in 0..64i32 {
                for x in 0..64i32 {
                    if !(low..high).contains(&i64::from(x)) || !(low..high).contains(&i64::from(y))
                    {
                        assert_eq!(
                            result.pixel(x, y),
                            paths.pixel(x, y),
                            "size={size}, ({x},{y})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_filled_icon_is_filled_in_whatever_draws_it_and_a_plain_one_is_not() {
        // A circle of radius 10 units: at 24 px from (2, 2) its centre is the pixel (14, 14), the stroke 9 to 11 units out.
        for run_time_text in [true, false] {
            let mut r = wide(32, 32, run_time_text);
            icons(&mut r, &glyph(Icon::Circle), 24, Color::WHITE);
            assert_eq!(at(&r, 14, 14), Color::BLACK, "plain, {run_time_text}");
            assert_eq!(at(&r, 14, 4), Color::WHITE, "its stroke, {run_time_text}");
            let mut r = wide(32, 32, run_time_text);
            let filled = std::string::String::from(Icon::Circle.glyph_filled());
            icons(&mut r, &filled, 24, Color::WHITE);
            assert_eq!(at(&r, 14, 14), Color::WHITE, "filled, {run_time_text}");
        }
    }

    #[test]
    fn an_icon_is_drawn_where_the_translation_puts_it() {
        // A minus at 24 px from (2, 2) has ink in the rows 13 and 14 and the middle at the pixel 14; moved by (10, 4)
        // the rows are 17 and 18 and the middle 24.
        for run_time_text in [true, false] {
            let mut r = wide(48, 32, run_time_text);
            r.translate(10, 4).unwrap();
            icons(&mut r, &glyph(Icon::Minus), 24, Color::WHITE);
            for (x, y, want) in [
                (24, 17, Color::WHITE),
                (24, 18, Color::WHITE),
                (24, 16, Color::BLACK),
                (24, 19, Color::BLACK),
                (14, 13, Color::BLACK),
                (14, 17, Color::BLACK),
                (24, 13, Color::BLACK),
            ] {
                assert_eq!(
                    at(&r, x, y),
                    want,
                    "({x}, {y}), run-time text {run_time_text}"
                );
            }
        }
    }

    #[test]
    fn a_filled_icon_has_its_details_cut_out_in_the_knockout_colour() {
        // Info at 48 px from (4, 4): a circle of radius 20 px round (28, 28), a line below its middle (x 26 to 30, y 28 to 36)
        // and a dot above it (round (28, 20)). The details are cut out of the fill in the knockout colour, or, with none,
        // drawn in the icon's colour and the circle not filled (it has details inside).
        let (bg, ink, knock) = (Color::BLACK, Color::WHITE, Color::rgb(200, 0, 0));
        let mut r = wide(64, 64, false);
        r.draw_icon(Icon::Info, Some(Some(knock)), 4, 4, 48, ink)
            .unwrap();
        assert_eq!(at(&r, 38, 28), ink, "the fill");
        assert_eq!(at(&r, 28, 32), knock, "the line, cut out");
        assert_eq!(at(&r, 28, 19), knock, "the dot, cut out");
        assert_eq!(at(&r, 6, 6), bg, "outside the circle");
        let mut r = wide(64, 64, false);
        r.draw_icon(Icon::Info, Some(None), 4, 4, 48, ink).unwrap();
        assert_eq!(at(&r, 38, 28), bg, "a circle with details is not filled");
        assert_eq!(at(&r, 28, 32), ink, "the line");
        assert_eq!(at(&r, 47, 28), ink, "the circle's stroke");
        // A closed shape with nothing inside it is filled, knockout or not.
        let mut r = wide(64, 64, false);
        r.draw_icon(Icon::Circle, Some(None), 4, 4, 48, ink)
            .unwrap();
        assert_eq!(at(&r, 28, 28), ink);
        let mut r = wide(64, 64, false);
        r.draw_icon(Icon::Circle, None, 4, 4, 48, ink).unwrap();
        assert_eq!(at(&r, 28, 28), bg, "not asked to fill");
    }

    #[test]
    fn a_clear_icon_draws_nothing_not_even_the_details_it_would_cut_out() {
        let mut r = wide(64, 64, false);
        let clear = Color::rgba(255, 255, 255, 0);
        r.draw_icon(
            Icon::Info,
            Some(Some(Color::rgb(200, 0, 0))),
            4,
            4,
            48,
            clear,
        )
        .unwrap();
        for y in 0..64 {
            for x in 0..64 {
                assert_eq!(at(&r, x, y), Color::BLACK, "({x}, {y})");
            }
        }
    }

    #[test]
    fn an_icon_of_no_size_draws_nothing() {
        let mut r = wide(16, 16, false);
        r.draw_icon(Icon::Plus, Some(Some(Color::WHITE)), 4, 4, 0, Color::WHITE)
            .unwrap();
        r.draw_icon(Icon::Info, Some(Some(Color::WHITE)), 4, 4, 0, Color::WHITE)
            .unwrap();
        for y in 0..16 {
            for x in 0..16 {
                assert_eq!(at(&r, x, y), Color::BLACK, "({x}, {y})");
            }
        }
    }

    #[test]
    fn an_icon_is_drawn_while_its_box_lies_in_the_band_and_not_when_it_leaves_it() {
        let band = 1i64 << 24;
        let everywhere = |r: &Wide, want: Color| {
            for y in 0..8 {
                for x in 0..8 {
                    assert_eq!(at(r, x, y), want, "({x}, {y})");
                }
            }
        };
        // A plus 12 million px across with its middle at the pixel (0, 0): its strokes, a million px wide, cover the
        // corner of the picture. Its box, from -6 million to 6 million, is in the band.
        let mut r = wide(8, 8, false);
        r.draw_icon(
            Icon::Plus,
            None,
            -6_000_000,
            -6_000_000,
            12_000_000,
            Color::WHITE,
        )
        .unwrap();
        everywhere(&r, Color::WHITE);
        // The box from -band to band (twice the band across) is in it, edges included; the middle is at (0, 0) again.
        let mut r = wide(8, 8, false);
        r.draw_icon(Icon::Plus, None, -band, -band, 1 << 25, Color::WHITE)
            .unwrap();
        everywhere(&r, Color::WHITE);
        // One pixel more to the left, or one more across, or one pixel higher: past the band, nothing is drawn.
        for (x, y, size) in [
            (-band - 1, -band, 1u32 << 25),
            (-band, -band, (1 << 25) + 2),
            (-band, -band - 1, 1 << 25),
        ] {
            let mut r = wide(8, 8, false);
            r.draw_icon(Icon::Plus, None, x, y, size, Color::WHITE)
                .unwrap();
            everywhere(&r, Color::BLACK);
        }
    }

    #[test]
    fn an_icon_that_cannot_be_seen_makes_no_mask() {
        let (icon, c, size) = (Icon::Plus, Icon::Plus.glyph(), 24);
        let band = 1i64 << 24;
        // Whether the mask of the icon is kept after drawing it so.
        let kept = |draw: &dyn Fn(&mut Wide)| {
            let mut r = wide(32, 32, true);
            draw(&mut r);
            let mut made = false;
            r.glyphs.icon(c, size, || {
                made = true;
                Mask::default()
            });
            !made
        };
        let white = Color::WHITE;
        let seen = |r: &mut Wide| r.draw_icon_mask(icon, c, 2, 2, size, white).unwrap();
        assert!(kept(&seen), "an icon in view is made");
        type Case<'a> = (&'a str, &'a dyn Fn(&mut Wide));
        let nothing: [Case; 6] = [
            ("no size", &|r| {
                r.draw_icon_mask(icon, c, 2, 2, 0, white).unwrap();
                // The mask looked for is the one of this size.
                r.glyphs.icon(c, 0, Mask::default);
            }),
            ("clear", &|r| {
                r.draw_icon_mask(icon, c, 2, 2, size, Color::rgba(255, 255, 255, 0))
                    .unwrap();
            }),
            ("too far across", &|r| {
                r.draw_icon_mask(icon, c, band + 1, 2, size, white).unwrap();
            }),
            ("too far down", &|r| {
                r.draw_icon_mask(icon, c, 2, band + 1, size, white).unwrap();
            }),
            ("too far left", &|r| {
                r.draw_icon_mask(icon, c, -band - 1, 2, size, white)
                    .unwrap();
            }),
            ("no clip", &|r| {
                r.clip(Rect::new(0, 0, 0, 0)).unwrap();
                r.draw_icon_mask(icon, c, 2, 2, size, white).unwrap();
            }),
        ];
        for (what, draw) in nothing {
            assert!(!kept(draw), "{what}: a mask was made");
        }
    }

    #[test]
    fn a_shape_stroked_piece_by_piece_is_what_stroked_whole_is() {
        // The way out for a stroke too complex for one outline. A plus is two single lines: the same pixels exactly. An
        // arrow's head has a join: inside the stroke and outside it the same, only the edge differs.
        let size = 24u32;
        let n = i64::from(size);
        let width =
            (i64::from(STROKE) * n * 16 * 2 + i64::from(GRID)).div_euclid(2 * i64::from(GRID));
        for (icon, exact) in [(Icon::Plus, true), (Icon::ArrowRight, false)] {
            let mut whole = wide(32, 32, false);
            whole
                .draw_icon(icon, None, 2, 2, size, Color::WHITE)
                .unwrap();
            let mut pieces = wide(32, 32, false);
            for shape in icon.shapes().unwrap() {
                pieces
                    .stroke_pieces(shape, n, width, (2 * 16, 2 * 16), size, Color::WHITE)
                    .unwrap();
            }
            let mut ink = 0;
            for y in 0..32 {
                for x in 0..32 {
                    let (a, b) = (at(&whole, x, y).g, at(&pieces, x, y).g);
                    ink += u32::from(a);
                    if exact || a == 0 || a == 255 {
                        assert_eq!(a, b, "{icon:?} at ({x}, {y})");
                    }
                }
            }
            assert!(ink > 255 * 20, "{icon:?}: {ink}");
        }
    }

    #[test]
    fn the_mask_of_an_icon_has_a_margin_of_an_eighth_of_its_size_and_a_pixel() {
        // Room for the round caps, which reach a unit (size / 24) past the grid; the mask starts that far before it.
        for size in [1u32, 7, 8, 16, 24, 100] {
            let m = (size / 8 + 1) as i32;
            let mask = icon_mask(Icon::Plus, size);
            assert_eq!((mask.left, mask.top), (-m, -m), "at {size}");
            assert_eq!((mask.w, mask.h), (size + 2 * m as u32, size + 2 * m as u32));
            assert_eq!(mask.alpha.len(), (mask.w * mask.h) as usize);
        }
    }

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
