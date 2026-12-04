//! Points, transforms and paths in floating point, and how they become the integer commands of the renderers.

use fusuma_render::{PathCmd, Point};

/// An affine transform: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    /// x scale / cos.
    pub a: f32,
    /// y skew / sin.
    pub b: f32,
    /// x skew / -sin.
    pub c: f32,
    /// y scale / cos.
    pub d: f32,
    /// x translation.
    pub e: f32,
    /// y translation.
    pub f: f32,
}

impl Affine {
    /// Leaves everything where it is.
    pub const IDENTITY: Self = Self::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

    /// From the six numbers of an SVG `matrix(a b c d e f)`.
    #[must_use]
    pub const fn new(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32) -> Self {
        Self { a, b, c, d, e, f }
    }

    /// Moves by `(x, y)`.
    #[must_use]
    pub const fn translate(x: f32, y: f32) -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, x, y)
    }

    /// Scales by `(x, y)` about the origin.
    #[must_use]
    pub const fn scale(x: f32, y: f32) -> Self {
        Self::new(x, 0.0, 0.0, y, 0.0, 0.0)
    }

    /// Turns by `degrees` (clockwise on a screen whose y grows downward) about the origin.
    #[must_use]
    pub fn rotate(degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self::new(c, s, -s, c, 0.0, 0.0)
    }

    /// Skews along x by `degrees`.
    #[must_use]
    pub fn skew_x(degrees: f32) -> Self {
        Self::new(1.0, 0.0, degrees.to_radians().tan(), 1.0, 0.0, 0.0)
    }

    /// Skews along y by `degrees`.
    #[must_use]
    pub fn skew_y(degrees: f32) -> Self {
        Self::new(1.0, degrees.to_radians().tan(), 0.0, 1.0, 0.0, 0.0)
    }

    /// `self` applied after `rhs` (a point goes through `rhs` first).
    #[must_use]
    pub fn then_after(self, rhs: Self) -> Self {
        Self::new(
            self.a * rhs.a + self.c * rhs.b,
            self.b * rhs.a + self.d * rhs.b,
            self.a * rhs.c + self.c * rhs.d,
            self.b * rhs.c + self.d * rhs.d,
            self.a * rhs.e + self.c * rhs.f + self.e,
            self.b * rhs.e + self.d * rhs.f + self.f,
        )
    }

    /// Where `(x, y)` goes.
    #[must_use]
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// How much lengths are scaled on average (the square root of the area scale).
    #[must_use]
    pub fn mean_scale(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }
}

/// One segment of a path, in floating point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    /// Starts a sub-path.
    Move(f32, f32),
    /// A line to the point.
    Line(f32, f32),
    /// A quadratic curve: control, end.
    Quad(f32, f32, f32, f32),
    /// A cubic curve: two controls, end.
    Cubic(f32, f32, f32, f32, f32, f32),
    /// Closes the sub-path.
    Close,
}

/// A path as the integer commands of a renderer, moved by `at`, with every number rounded to a pixel.
#[must_use]
pub fn to_cmds(path: &[Seg], at: &Affine) -> Vec<PathCmd> {
    let p = |x: f32, y: f32| {
        let (x, y) = at.apply(x, y);
        Point::new(round(x), round(y))
    };
    path.iter()
        .map(|s| match *s {
            Seg::Move(x, y) => PathCmd::MoveTo(p(x, y)),
            Seg::Line(x, y) => PathCmd::LineTo(p(x, y)),
            Seg::Quad(a, b, x, y) => PathCmd::QuadTo(p(a, b), p(x, y)),
            Seg::Cubic(a, b, c, d, x, y) => PathCmd::CubicTo(p(a, b), p(c, d), p(x, y)),
            Seg::Close => PathCmd::Close,
        })
        .collect()
}

/// A number rounded to the nearest whole one, and kept where a pixel can be (no NaN, no overflow).
#[must_use]
pub fn round(v: f32) -> i32 {
    if v.is_nan() {
        0
    } else {
        v.round().clamp(-1.0e6, 1.0e6) as i32
    }
}

/// An ellipse as four cubic curves.
#[must_use]
pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Seg> {
    const K: f32 = 0.552_284_8;
    let (kx, ky) = (rx * K, ry * K);
    vec![
        Seg::Move(cx + rx, cy),
        Seg::Cubic(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry),
        Seg::Cubic(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy),
        Seg::Cubic(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry),
        Seg::Cubic(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy),
        Seg::Close,
    ]
}

/// A rectangle with corners rounded by `rx`, `ry` (cut to half the sides), as lines and cubic curves.
#[must_use]
pub fn rounded_rect(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> Vec<Seg> {
    let (rx, ry) = (rx.clamp(0.0, w / 2.0), ry.clamp(0.0, h / 2.0));
    if rx <= 0.0 || ry <= 0.0 {
        return vec![
            Seg::Move(x, y),
            Seg::Line(x + w, y),
            Seg::Line(x + w, y + h),
            Seg::Line(x, y + h),
            Seg::Close,
        ];
    }
    const K: f32 = 0.552_284_8;
    let (kx, ky) = (rx * K, ry * K);
    vec![
        Seg::Move(x + rx, y),
        Seg::Line(x + w - rx, y),
        Seg::Cubic(x + w - rx + kx, y, x + w, y + ry - ky, x + w, y + ry),
        Seg::Line(x + w, y + h - ry),
        Seg::Cubic(
            x + w,
            y + h - ry + ky,
            x + w - rx + kx,
            y + h,
            x + w - rx,
            y + h,
        ),
        Seg::Line(x + rx, y + h),
        Seg::Cubic(x + rx - kx, y + h, x, y + h - ry + ky, x, y + h - ry),
        Seg::Line(x, y + ry),
        Seg::Cubic(x, y + ry - ky, x + rx - kx, y, x + rx, y),
        Seg::Close,
    ]
}

/// What an SVG `A` command says: the radii, the turn of the ellipse, which of the two arcs and its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcTo {
    /// x radius.
    pub rx: f32,
    /// y radius.
    pub ry: f32,
    /// Turn of the ellipse in degrees.
    pub rotation: f32,
    /// The larger of the two arcs.
    pub large: bool,
    /// Drawn in the direction of growing angle.
    pub sweep: bool,
    /// End x.
    pub x: f32,
    /// End y.
    pub y: f32,
}

/// An SVG elliptical arc from `(x0, y0)` as cubic curves (the endpoint-to-centre conversion of the SVG notes).
#[must_use]
pub fn arc(x0: f32, y0: f32, to: ArcTo) -> Vec<Seg> {
    let ArcTo {
        rx,
        ry,
        rotation,
        large,
        sweep,
        x,
        y,
    } = to;
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if (x0 == x && y0 == y) || rx == 0.0 || ry == 0.0 {
        return vec![Seg::Line(x, y)];
    }
    let (sin, cos) = rotation.to_radians().sin_cos();
    let (dx, dy) = ((x0 - x) / 2.0, (y0 - y) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = (num / den).max(0.0).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cxp, cyp) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let (cx, cy) = (
        cos * cxp - sin * cyp + (x0 + x) / 2.0,
        sin * cxp + cos * cyp + (y0 + y) / 2.0,
    );
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let theta = angle(1.0, 0.0, (x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut delta = angle(
        (x1 - cxp) / rx,
        (y1 - cyp) / ry,
        (-x1 - cxp) / rx,
        (-y1 - cyp) / ry,
    );
    if !sweep && delta > 0.0 {
        delta -= core::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += core::f32::consts::TAU;
    }
    let parts = (delta.abs() / (core::f32::consts::FRAC_PI_2))
        .ceil()
        .max(1.0) as usize;
    let step = delta / parts as f32;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    let mut out = Vec::with_capacity(parts);
    let mut a = theta;
    for _ in 0..parts {
        let (s1, c1) = a.sin_cos();
        let (s2, c2) = (a + step).sin_cos();
        let point = |px: f32, py: f32| {
            let (ex, ey) = (px * rx, py * ry);
            (cos * ex - sin * ey + cx, sin * ex + cos * ey + cy)
        };
        let p1 = point(c1 - t * s1, s1 + t * c1);
        let p2 = point(c2 + t * s2, s2 - t * c2);
        let p3 = point(c2, s2);
        out.push(Seg::Cubic(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1));
        a += step;
    }
    // The last point is the one asked for, whatever the rounding says.
    if let Some(Seg::Cubic(_, _, _, _, ex, ey)) = out.last_mut() {
        *ex = x;
        *ey = y;
    }
    out
}

/// The box a path's points lie in: `(x0, y0, x1, y1)`, or `None` for an empty path. Control points count (a loose bound).
#[must_use]
pub fn bounds(path: &[Seg]) -> Option<(f32, f32, f32, f32)> {
    let mut b: Option<(f32, f32, f32, f32)> = None;
    let mut add = |x: f32, y: f32| {
        b = Some(match b {
            None => (x, y, x, y),
            Some((a, c, d, e)) => (a.min(x), c.min(y), d.max(x), e.max(y)),
        });
    };
    for s in path {
        match *s {
            Seg::Move(x, y) | Seg::Line(x, y) => add(x, y),
            Seg::Quad(a, c, x, y) => {
                add(a, c);
                add(x, y);
            }
            Seg::Cubic(a, c, d, e, x, y) => {
                add(a, c);
                add(d, e);
                add(x, y);
            }
            Seg::Close => {}
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composing_moves_the_inner_one_first() {
        let t = Affine::translate(10.0, 0.0).then_after(Affine::scale(2.0, 3.0));
        assert_eq!(t.apply(1.0, 1.0), (12.0, 3.0));
        let r = Affine::rotate(90.0).then_after(Affine::translate(1.0, 0.0));
        let (x, y) = r.apply(0.0, 0.0);
        assert!((x - 0.0).abs() < 1e-5 && (y - 1.0).abs() < 1e-5, "{x} {y}");
        assert!((Affine::scale(2.0, 8.0).mean_scale() - 4.0).abs() < 1e-5);
        assert_eq!(Affine::translate(5.0, 5.0).mean_scale(), 1.0);
    }

    #[test]
    fn numbers_become_pixels_without_overflow_or_nan() {
        assert_eq!(round(1.4), 1);
        assert_eq!(round(1.6), 2);
        assert_eq!(round(-1.6), -2);
        assert_eq!(round(f32::NAN), 0);
        assert_eq!(round(1.0e30), 1_000_000);
        assert_eq!(round(f32::NEG_INFINITY), -1_000_000);
    }

    #[test]
    fn shapes_have_their_corners_and_bounds() {
        let b = bounds(&ellipse(10.0, 20.0, 4.0, 2.0)).unwrap();
        assert_eq!(
            b,
            (6.0, 18.0, 14.0, 22.0),
            "the curve controls lie on the box"
        );
        let r = rounded_rect(0.0, 0.0, 10.0, 6.0, 20.0, 20.0);
        let b = bounds(&r).unwrap();
        assert_eq!(
            (b.0, b.1, b.2, b.3),
            (0.0, 0.0, 10.0, 6.0),
            "the radius is cut to half the sides"
        );
        assert_eq!(
            r,
            rounded_rect(0.0, 0.0, 10.0, 6.0, 5.0, 3.0),
            "cut to half of each side"
        );
        assert_eq!(
            rounded_rect(0.0, 0.0, 4.0, 4.0, 0.0, 2.0).len(),
            5,
            "no radius is a plain rectangle"
        );
        assert_eq!(bounds(&[]), None);
        assert_eq!(bounds(&[Seg::Close]), None);
        let q = bounds(&[Seg::Move(0.0, 0.0), Seg::Quad(-3.0, 9.0, 1.0, 1.0)]).unwrap();
        assert_eq!(q, (-3.0, 0.0, 1.0, 9.0));
    }

    #[test]
    fn a_path_becomes_integer_commands_after_the_transform() {
        let p = [Seg::Move(1.4, 1.6), Seg::Line(2.0, 2.0), Seg::Close];
        let c = to_cmds(&p, &Affine::translate(10.0, 0.0));
        assert_eq!(
            c,
            vec![
                PathCmd::MoveTo(Point::new(11, 2)),
                PathCmd::LineTo(Point::new(12, 2)),
                PathCmd::Close
            ]
        );
        let c = to_cmds(
            &[
                Seg::Quad(0.0, 0.0, 1.0, 1.0),
                Seg::Cubic(0.0, 0.0, 1.0, 1.0, 2.0, 2.0),
            ],
            &Affine::scale(2.0, 2.0),
        );
        assert_eq!(c[0], PathCmd::QuadTo(Point::new(0, 0), Point::new(2, 2)));
        assert_eq!(
            c[1],
            PathCmd::CubicTo(Point::new(0, 0), Point::new(2, 2), Point::new(4, 4))
        );
    }

    #[test]
    fn radii_too_small_to_reach_are_grown_until_they_do() {
        // A chord of 10 with radii 4 would not reach: the radius becomes 5, a half circle whose top is 5 above.
        let p = [Seg::Move(0.0, 0.0)]
            .into_iter()
            .chain(arc(
                0.0,
                0.0,
                ArcTo {
                    rx: 4.0,
                    ry: 4.0,
                    rotation: 0.0,
                    large: false,
                    sweep: true,
                    x: 10.0,
                    y: 0.0,
                },
            ))
            .collect::<Vec<_>>();
        let b = bounds(&p).unwrap();
        assert!((b.1 + 5.0).abs() < 0.3, "{b:?}");
    }

    #[test]
    fn an_arc_is_a_curve_per_quarter_turn_or_less() {
        let to = |x: f32, y: f32, large: bool| ArcTo {
            rx: 5.0,
            ry: 5.0,
            rotation: 0.0,
            large,
            sweep: true,
            x,
            y,
        };
        assert_eq!(
            arc(0.0, 0.0, to(10.0, 0.0, false)).len(),
            2,
            "a half turn is two curves"
        );
        assert_eq!(
            arc(0.0, 0.0, to(5.0, 5.0, false)).len(),
            1,
            "a quarter turn is one"
        );
        assert_eq!(
            arc(0.0, 0.0, to(5.0, 5.0, true)).len(),
            3,
            "three quarters are three"
        );
    }
}
