//! The shape of a box, what fills it, the border around it and a transform of what is drawn: the words of
//! [`Renderer::fill_shape`], [`Renderer::stroke_shape`], [`Renderer::draw_elevation`] and [`Renderer::transform`].
//!
//! Every backend draws them: the trait's defaults lower a shape to [`Renderer::fill_rect`] with a radius where it is one, and
//! to a path where its corners differ. A backend that knows a shape (the `sumie` engine draws a squircle by its distance)
//! overrides the method and says so in its [`Capabilities`](crate::Capabilities).

use crate::color::Color;
use crate::corners::Outline;

/// The most commands an [`Outline`] holds.
pub(crate) const MAX_OUTLINE: usize = crate::corners::MAX;
use crate::effects::Gradient;
use crate::geometry::{Point, Rect};
use crate::path::PathCmd;
use crate::renderer::Renderer;

/// The shape of a box inside its rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Shape {
    /// Square corners.
    #[default]
    Rect,
    /// A quarter circle at each corner, of its own radius: top left, top right, bottom right, bottom left. Each is cut to
    /// half the shorter side of the box.
    Rounded([u16; 4]),
    /// Corners of a superellipse of `radius`, `power` its exponent in tenths (20 is a circle's corner, 40 the iOS look,
    /// higher is squarer). A backend that cannot draw one draws round corners of `radius`.
    Squircle {
        /// How far the corner reaches along each side.
        radius: u16,
        /// The exponent of `|x|^p + |y|^p = 1`, in tenths.
        power: u8,
    },
    /// The disc in the middle of the box, as wide as its shorter side.
    Circle,
    /// Ends rounded by half the shorter side: a capsule.
    Pill,
}

impl Shape {
    /// The same radius at every corner (0 is [`Shape::Rect`]).
    #[must_use]
    pub const fn rounded(radius: u16) -> Self {
        if radius == 0 {
            Self::Rect
        } else {
            Self::Rounded([radius; 4])
        }
    }

    /// The rectangle the shape fills in `rect`: the square in its middle for a circle, else `rect`.
    #[must_use]
    pub fn bounds(self, rect: Rect) -> Rect {
        if self != Self::Circle {
            return rect;
        }
        let side = rect.w.min(rect.h);
        Rect::new(
            rect.x.saturating_add(((rect.w - side) / 2) as i32),
            rect.y.saturating_add(((rect.h - side) / 2) as i32),
            side,
            side,
        )
    }

    /// The radius of each corner in `rect` (top left, then clockwise), cut to half the shorter side of
    /// [`bounds`](Self::bounds); a squircle's is its `radius`.
    #[must_use]
    pub fn radii(self, rect: Rect) -> [u32; 4] {
        let b = self.bounds(rect);
        let half = b.w.min(b.h) / 2;
        match self {
            Self::Rect => [0; 4],
            Self::Rounded(r) => r.map(|r| u32::from(r).min(half)),
            Self::Squircle { radius, .. } => [u32::from(radius).min(half); 4],
            Self::Circle | Self::Pill => [half; 4],
        }
    }

    /// The radius when all four corners are alike, which is what [`Renderer::fill_rect`] draws; `None` when they differ.
    #[must_use]
    pub fn uniform(self, rect: Rect) -> Option<u32> {
        let [a, b, c, d] = self.radii(rect);
        (a == b && b == c && c == d).then_some(a)
    }

    /// The largest radius of the four: the one a shadow, which knows one radius, is cast with.
    #[must_use]
    pub fn radius(self, rect: Rect) -> u32 {
        self.radii(rect).into_iter().max().unwrap_or(0)
    }

    /// The edge of the shape in `rect`, clockwise from the top left, closed.
    #[must_use]
    pub fn outline(self, rect: Rect) -> Outline {
        let b = self.bounds(rect);
        let mut o = Outline::new();
        edge(b, self.radii(rect), &mut o);
        o.push(PathCmd::Close);
        o
    }

    /// The ring `width` pixels wide inside the edge: the outline and, inside it, the edge of the box a `width` smaller with
    /// every radius that much less. Filled with the even-odd rule it is the border.
    #[must_use]
    pub fn ring(self, rect: Rect, width: u32) -> Outline {
        let mut o = self.outline(rect);
        let inner = self.bounds(rect).inset(width);
        let mut hole = Outline::new();
        edge(
            inner,
            self.radii(rect).map(|r| r.saturating_sub(width)),
            &mut hole,
        );
        // The hole goes the other way round, so the ring is the same by the non-zero rule (a clip on a backend that
        // knows only that one) as by even-odd.
        backwards(hole.as_slice(), &mut o);
        o.push(PathCmd::Close);
        o
    }
}

/// The share of a corner's radius that the control points of its quarter circle lie from the ends, in ten-thousandths.
const KAPPA: i64 = 5523;

/// Adds the edge of `rect` with corners of `radii` (top left, then clockwise) to `o`.
fn edge(rect: Rect, radii: [u32; 4], o: &mut Outline) {
    let half = rect.w.min(rect.h) / 2;
    let (x0, y0) = (i64::from(rect.x), i64::from(rect.y));
    let (x1, y1) = (x0 + i64::from(rect.w), y0 + i64::from(rect.h));
    // Each corner: the point, the direction of travel arriving at it and leaving it (clockwise).
    let corners = [
        ((x0, y0), (0, -1), (1, 0)),
        ((x1, y0), (1, 0), (0, 1)),
        ((x1, y1), (0, 1), (-1, 0)),
        ((x0, y1), (-1, 0), (0, -1)),
    ];
    // A box past the end of an `i32` is drawn up to it, not wrapped round to the other end.
    let clamp = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let pt = |x: i64, y: i64| Point::new(clamp(x), clamp(y));
    for (n, ((c, u, v), r)) in corners.into_iter().zip(radii).enumerate() {
        let s = i64::from(r.min(half));
        let a = (c.0 - u.0 * s, c.1 - u.1 * s);
        let to = pt(a.0, a.1);
        o.push(if n == 0 {
            PathCmd::MoveTo(to)
        } else {
            PathCmd::LineTo(to)
        });
        if s > 0 {
            let b = (c.0 + v.0 * s, c.1 + v.1 * s);
            let k = s * KAPPA / 10_000;
            o.push(PathCmd::CubicTo(
                pt(a.0 + u.0 * k, a.1 + u.1 * k),
                pt(b.0 - v.0 * k, b.1 - v.1 * k),
                pt(b.0, b.1),
            ));
        }
    }
}

/// Adds `path`, one sub-path from a `MoveTo` (without its `Close`), travelled the other way round, to `o`.
fn backwards(path: &[PathCmd], o: &mut Outline) {
    let end = |c: &PathCmd| match *c {
        PathCmd::MoveTo(p)
        | PathCmd::LineTo(p)
        | PathCmd::QuadTo(_, p)
        | PathCmd::CubicTo(_, _, p) => Some(p),
        PathCmd::Close => None,
    };
    let Some(last) = path.iter().rev().find_map(end) else {
        return;
    };
    let Some(first) = path.first().and_then(end) else {
        return;
    };
    // From where the edge started, back along its closing line to its last point, then each piece back to its start.
    o.push(PathCmd::MoveTo(first));
    o.push(PathCmd::LineTo(last));
    for (i, c) in path.iter().enumerate().skip(1).rev() {
        let Some(from) = end(&path[i - 1]) else {
            continue;
        };
        o.push(match *c {
            PathCmd::QuadTo(q, _) => PathCmd::QuadTo(q, from),
            PathCmd::CubicTo(a, b, _) => PathCmd::CubicTo(b, a, from),
            _ => PathCmd::LineTo(from),
        });
    }
}

/// What fills a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// One colour.
    Solid(Color),
    /// A [`Gradient`] across the shape's rectangle.
    Gradient(Gradient),
}

impl Paint {
    /// The one colour that stands in for this paint where it cannot be drawn: the colour itself, or a gradient's
    /// colour half way.
    #[must_use]
    pub fn flat(self) -> Color {
        match self {
            Self::Solid(c) => c,
            Self::Gradient(g) => g.at(1, 3),
        }
    }
}

impl From<Color> for Paint {
    fn from(c: Color) -> Self {
        Self::Solid(c)
    }
}

impl From<Gradient> for Paint {
    fn from(g: Gradient) -> Self {
        Self::Gradient(g)
    }
}

/// A border: a line `width` pixels wide just inside the edge of a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Border {
    /// How wide, in pixels.
    pub width: u32,
    /// What it is drawn in: a colour, or a gradient across the shape's whole rectangle (so a border from gold at the top
    /// to bronze at the bottom runs as the box's fill would).
    pub paint: Paint,
}

impl Border {
    /// A border `width` wide in `color`.
    #[must_use]
    pub const fn new(width: u32, color: Color) -> Self {
        Self {
            width,
            paint: Paint::Solid(color),
        }
    }

    /// A border `width` wide in `paint`.
    #[must_use]
    pub const fn painted(width: u32, paint: Paint) -> Self {
        Self { width, paint }
    }
}

/// An affine transform of the plane: a point `(x, y)` goes to `(a x + c y + e, b x + d y + f)`, the order of
/// `[a, b, c, d, e, f]` that kurbo and the canvas use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(pub [f32; 6]);

impl Affine {
    /// Leaves every point where it is.
    pub const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// Moves every point by `(dx, dy)`.
    #[must_use]
    pub const fn translate(dx: f32, dy: f32) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, dx, dy])
    }

    /// Scales by `sx` across and `sy` down, about the origin.
    #[must_use]
    pub const fn scale(sx: f32, sy: f32) -> Self {
        Self([sx, 0.0, 0.0, sy, 0.0, 0.0])
    }

    /// Turns about the origin by the angle whose sine and cosine are given (clockwise on a screen, where y grows down).
    #[must_use]
    pub const fn rotate(sin: f32, cos: f32) -> Self {
        Self([cos, sin, -sin, cos, 0.0, 0.0])
    }

    /// This transform and then `next`.
    #[must_use]
    pub fn then(self, next: Self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let [na, nb, nc, nd, ne, nf] = next.0;
        Self([
            na * a + nc * b,
            nb * a + nd * b,
            na * c + nc * d,
            nb * c + nd * d,
            na * e + nc * f + ne,
            nb * e + nd * f + nf,
        ])
    }

    /// `linear` applied about `center` instead of the origin: a scale or a turn of a box about its middle.
    #[must_use]
    pub fn about(linear: Self, center: Point) -> Self {
        let (x, y) = (center.x as f32, center.y as f32);
        Self::translate(-x, -y)
            .then(linear)
            .then(Self::translate(x, y))
    }

    /// Where `p` goes.
    #[must_use]
    pub fn apply(self, p: (f32, f32)) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (a * p.0 + c * p.1 + e, b * p.0 + d * p.1 + f)
    }

    /// The move in whole pixels when this transform is only that: what every backend can do with
    /// [`Renderer::translate`].
    #[must_use]
    pub fn as_translation(self) -> Option<(i32, i32)> {
        let [a, b, c, d, e, f] = self.0;
        let whole = |v: f32| {
            let t = v as i32;
            (t as f32 == v).then_some(t)
        };
        if a == 1.0 && b == 0.0 && c == 0.0 && d == 1.0 {
            Some((whole(e)?, whole(f)?))
        } else {
            None
        }
    }
}

/// The trait's default of [`Renderer::fill_shape`].
///
/// Public so a backend that draws some shapes itself can leave the rest to it.
pub fn fill<R: Renderer + ?Sized>(
    r: &mut R,
    rect: Rect,
    shape: Shape,
    paint: Paint,
) -> Result<(), R::Error> {
    let b = shape.bounds(rect);
    match (shape.uniform(rect), paint) {
        (Some(radius), Paint::Solid(c)) => r.fill_rect(b, radius, c),
        (Some(radius), Paint::Gradient(g)) => r.fill_gradient(b, radius, g),
        (None, Paint::Solid(c)) => r.fill_path(shape.outline(rect).as_slice(), c),
        (None, Paint::Gradient(g)) => {
            // Square, inside a clip of the shape; where no path can clip, inside the rounded box of the smallest radius.
            r.save()?;
            let drawn = (|| {
                if !r.clip_path(shape.outline(rect).as_slice())? {
                    let least = shape.radii(rect).into_iter().min().unwrap_or(0);
                    r.clip_rounded(b, least)?;
                }
                r.fill_gradient(b, 0, g)
            })();
            let back = r.restore();
            drawn?;
            back
        }
    }
}

/// The trait's default of [`Renderer::draw_inner_shadow`].
pub(crate) fn inner_shadow<R: Renderer + ?Sized>(
    r: &mut R,
    rect: Rect,
    shape: Shape,
    shadow: crate::effects::Shadow,
) -> Result<(), R::Error> {
    let b = shape.bounds(rect);
    if b.is_empty() {
        return Ok(());
    }
    // Slabs of page as deep as the shadow can reach, each grown by the spread toward the box.
    let deep = i64::from(shadow.blur)
        + i64::from(shadow.spread.unsigned_abs())
        + i64::from(
            shadow
                .offset
                .0
                .unsigned_abs()
                .max(shadow.offset.1.unsigned_abs()),
        )
        + 1;
    let deep = deep.min(1 << 20);
    let grow = i64::from(shadow.spread);
    let (x0, y0) = (i64::from(b.x), i64::from(b.y));
    let (x1, y1) = (x0 + i64::from(b.w), y0 + i64::from(b.h));
    // A slab from `(ax, ay)` to `(zx, zy)`, worked in `i64` and kept inside an `i32` (a box near the end of the
    // coordinates casts nothing past it).
    let slab = |ax: i64, ay: i64, zx: i64, zy: i64| {
        let c = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        let (ax, ay, zx, zy) = (c(ax), c(ay), c(zx), c(zy));
        let side = |a: i64, z: i64| u32::try_from((z - a).max(0)).unwrap_or(u32::MAX);
        Rect::new(ax as i32, ay as i32, side(ax, zx), side(ay, zy))
    };
    let slabs = [
        // Above and below run past the corners; beside fill between them.
        slab(x0 - deep, y0 - deep, x1 + deep, y0 + grow),
        slab(x0 - deep, y1 - grow, x1 + deep, y1 + deep),
        slab(x0 - deep, y0, x0 + grow, y1),
        slab(x1 - grow, y0, x1 + deep, y1),
    ];
    let cast = crate::effects::Shadow {
        spread: 0,
        ..shadow
    };
    r.save()?;
    let drawn = (|| {
        match shape.uniform(rect) {
            Some(radius) => r.clip_rounded(b, radius)?,
            None => {
                if !r.clip_path(shape.outline(rect).as_slice())? {
                    let least = shape.radii(rect).into_iter().min().unwrap_or(0);
                    r.clip_rounded(b, least)?;
                }
            }
        }
        for s in slabs {
            r.draw_shadow(s, 0, cast)?;
        }
        Ok(())
    })();
    let back = r.restore();
    drawn?;
    back
}

/// The trait's default of [`Renderer::stroke_shape`].
///
/// Public so a backend that draws some shapes itself can leave the rest to it.
pub fn stroke<R: Renderer + ?Sized>(
    r: &mut R,
    rect: Rect,
    shape: Shape,
    border: Border,
) -> Result<(), R::Error> {
    let g = match border.paint {
        Paint::Solid(c) => {
            return match shape.uniform(rect) {
                Some(radius) => r.stroke_rect(shape.bounds(rect), radius, border.width, c),
                None => r.fill_path(shape.ring(rect, border.width).as_slice(), c),
            };
        }
        Paint::Gradient(g) => g,
    };
    if border.width == 0 {
        return Ok(());
    }
    // The gradient over the whole box, inside a clip of the ring; where no path can clip, the ring in one colour.
    r.save()?;
    let drawn = (|| {
        if r.clip_path(shape.ring(rect, border.width).as_slice())? {
            r.fill_gradient(shape.bounds(rect), 0, g)
        } else {
            stroke(
                r,
                rect,
                shape,
                Border::new(border.width, border.paint.flat()),
            )
        }
    })();
    let back = r.restore();
    drawn?;
    back
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gradient_stands_in_as_its_colour_half_way() {
        let g = crate::effects::Gradient::vertical(Color::rgb(0, 0, 0), Color::rgb(200, 100, 50));
        assert_eq!(Paint::Gradient(g).flat(), Color::rgb(100, 50, 25));
        assert_eq!(Paint::Solid(Color::WHITE).flat(), Color::WHITE);
    }

    #[test]
    fn a_ring_is_a_ring_by_either_rule() {
        extern crate std;
        use std::{vec, vec::Vec};
        // The hole runs the other way round: by the non-zero rule the middle is out, as by even-odd.
        let o = Shape::rounded(10).ring(Rect::new(0, 0, 60, 40), 4);
        let cmds = o.as_slice();
        let mut winding = 0;
        let mut area2 = |pts: &[(i64, i64)]| {
            let mut a = 0;
            for k in 0..pts.len() {
                let (p, q) = (pts[k], pts[(k + 1) % pts.len()]);
                a += p.0 * q.1 - q.0 * p.1;
            }
            winding += a.signum();
            a
        };
        let mut subs: Vec<Vec<(i64, i64)>> = Vec::new();
        for c in cmds {
            match *c {
                PathCmd::MoveTo(p) => subs.push(vec![(p.x.into(), p.y.into())]),
                PathCmd::LineTo(p) | PathCmd::QuadTo(_, p) => {
                    subs.last_mut().unwrap().push((p.x.into(), p.y.into()))
                }
                PathCmd::CubicTo(a, b, p) => {
                    let s = subs.last_mut().unwrap();
                    s.extend([
                        (a.x.into(), a.y.into()),
                        (b.x.into(), b.y.into()),
                        (p.x.into(), p.y.into()),
                    ]);
                }
                PathCmd::Close => {}
            }
        }
        assert_eq!(subs.len(), 2);
        let (outer, inner) = (area2(&subs[0]), area2(&subs[1]));
        assert!(
            outer.signum() == -inner.signum() && outer.abs() > inner.abs(),
            "{outer} {inner}"
        );
        assert_eq!(winding, 0);
        // The hole's corner curves bulge outward from the middle (their control points sit nearer the corner than the
        // chord's middle).
        let hole = &subs[1];
        let corner = hole.iter().filter(|p| p.0 < 10 && p.1 < 10).count();
        assert!(corner >= 2, "{hole:?}");
    }

    #[test]
    fn radii_are_cut_to_half_the_shorter_side_and_a_circle_is_a_square() {
        let r = Rect::new(0, 0, 40, 20);
        assert_eq!(Shape::Rounded([4, 30, 0, 12]).radii(r), [4, 10, 0, 10]);
        assert_eq!(Shape::Pill.radii(r), [10; 4]);
        assert_eq!(Shape::Circle.bounds(r), Rect::new(10, 0, 20, 20));
        assert_eq!(Shape::Circle.radii(r), [10; 4]);
        assert_eq!(Shape::rounded(0), Shape::Rect);
        assert_eq!(
            Shape::Squircle {
                radius: 50,
                power: 40
            }
            .radii(r),
            [10; 4]
        );
        assert_eq!(Shape::Rounded([3, 3, 3, 3]).uniform(r), Some(3));
        assert_eq!(Shape::Rounded([3, 3, 3, 4]).uniform(r), None);
        assert_eq!(Shape::Rounded([3, 9, 3, 4]).radius(r), 9);
    }

    #[test]
    fn an_outline_has_a_curve_only_at_a_round_corner() {
        let o = Shape::Rounded([8, 0, 8, 0]).outline(Rect::new(0, 0, 40, 40));
        let curves = o
            .as_slice()
            .iter()
            .filter(|c| matches!(c, PathCmd::CubicTo(..)))
            .count();
        assert_eq!(curves, 2);
        assert_eq!(o.as_slice()[0], PathCmd::MoveTo(Point::new(0, 8)));
        assert_eq!(o.as_slice().last(), Some(&PathCmd::Close));
        // A ring is two closed outlines.
        let ring = Shape::Rounded([8, 0, 8, 0]).ring(Rect::new(0, 0, 40, 40), 2);
        let closes = ring
            .as_slice()
            .iter()
            .filter(|c| matches!(c, PathCmd::Close))
            .count();
        assert_eq!(closes, 2);
        // The inside edge's corners are smaller by the width: it starts below the inner top left corner by 8 - 2.
        let inner = ring
            .as_slice()
            .iter()
            .filter(|c| matches!(c, PathCmd::MoveTo(_)))
            .nth(1);
        assert_eq!(inner, Some(&PathCmd::MoveTo(Point::new(2, 8))));
    }

    #[test]
    fn an_outline_past_the_end_of_an_i32_stops_there() {
        let o = Shape::rounded(100).outline(Rect::new(i32::MAX - 50, i32::MIN, 400, 400));
        for c in o.as_slice() {
            let pts: &[Point] = match c {
                PathCmd::MoveTo(p) | PathCmd::LineTo(p) => core::slice::from_ref(p),
                PathCmd::CubicTo(a, b, c) => &[*a, *b, *c],
                _ => &[],
            };
            assert!(pts.iter().all(|p| p.x >= i32::MAX - 50 && p.y < 0), "{c:?}");
        }
    }

    #[test]
    fn transforms_compose_in_order_and_only_a_whole_move_is_a_translation() {
        let t = Affine::scale(2.0, 2.0).then(Affine::translate(3.0, 4.0));
        assert_eq!(t.apply((1.0, 1.0)), (5.0, 6.0));
        let t = Affine::translate(3.0, 4.0).then(Affine::scale(2.0, 2.0));
        assert_eq!(t.apply((1.0, 1.0)), (8.0, 10.0));
        assert_eq!(Affine::translate(3.0, -4.0).as_translation(), Some((3, -4)));
        assert_eq!(Affine::translate(0.5, 0.0).as_translation(), None);
        assert_eq!(Affine::scale(2.0, 1.0).as_translation(), None);
        assert_eq!(Affine::rotate(1.0, 0.0).as_translation(), None);
        // A shear either way is not a move.
        assert_eq!(
            Affine([1.0, 0.5, 0.0, 1.0, 0.0, 0.0]).as_translation(),
            None
        );
        assert_eq!(
            Affine([1.0, 0.0, 0.5, 1.0, 0.0, 0.0]).as_translation(),
            None
        );
        assert_eq!(Affine::IDENTITY.as_translation(), Some((0, 0)));
        // A quarter turn about the middle of a 10 x 10 box takes its top left corner to its top right one.
        let turn = Affine::about(Affine::rotate(1.0, 0.0), Point::new(5, 5));
        assert_eq!(turn.apply((0.0, 0.0)), (10.0, 0.0));
    }
}
