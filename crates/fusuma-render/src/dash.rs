//! Dashed strokes for every backend: the path is walked (curves cut into short lines) and each dash is stroked on its own
//! through [`Renderer::stroke_path`], so all backends draw the same dashes and none needs more than it has. No allocation.

use crate::color::Color;
use crate::geometry::Point;
use crate::path::PathCmd;
use crate::renderer::Renderer;

/// A pattern of dashes: `on` pixels drawn, `off` pixels left, over and over along each sub-path, starting `phase` pixels into
/// the pattern. Lengths are along the path's centre; the ends of a dash are the stroke's caps, so a dash looks a stroke
/// width longer than `on`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dash {
    /// The length of a dash.
    pub on: u32,
    /// The length of a gap.
    pub off: u32,
    /// How far into the pattern the path starts (taken modulo `on + off`).
    pub phase: u32,
}

impl Dash {
    /// A pattern of dashes `on` long and gaps `off` long, from its start.
    #[must_use]
    pub const fn new(on: u32, off: u32) -> Self {
        Self { on, off, phase: 0 }
    }

    /// The same pattern starting `phase` pixels in.
    #[must_use]
    pub const fn from(self, phase: u32) -> Self {
        Self { phase, ..self }
    }
}

/// Dashes drawn by one call at most; what a path has beyond is left out (the same on every backend), so a path across the
/// whole `i32` range with a pattern of a pixel cannot hold a frame for ever.
pub const MAX_DASHES: u32 = 2048;
/// Points one dash holds before (the integer renderer holds 160 edges in a stroke: a corner costs about eight) it goes on as a second stroke from where the first ended.
const HOLD: usize = 16;
/// Pieces a curve is cut into.
const QUAD_STEPS: i64 = 8;
const CUBIC_STEPS: i64 = 12;

struct Dasher<'r, R: ?Sized + Renderer> {
    r: &'r mut R,
    width: u32,
    color: Color,
    on: u64,
    off: u64,
    phase: u64,
    /// In a dash (true) or a gap, and what is left of it.
    drawing: bool,
    left: u64,
    pts: [Point; HOLD],
    n: usize,
    /// Phases still to walk (two for each dash allowed): runs out before a huge path can loop for ever.
    budget: u64,
    start: Point,
    cur: Point,
}

impl<R: ?Sized + Renderer> Dasher<'_, R> {
    fn begin(&mut self, p: Point) -> Result<(), R::Error> {
        self.flush()?;
        let ph = self.phase;
        (self.drawing, self.left) = if ph < self.on {
            (true, self.on - ph)
        } else {
            (false, self.on + self.off - ph)
        };
        self.n = 0;
        if self.drawing {
            self.push(p)?;
        }
        (self.start, self.cur) = (p, p);
        Ok(())
    }

    fn done(&self) -> bool {
        self.budget == 0
    }

    fn push(&mut self, p: Point) -> Result<(), R::Error> {
        if self.n > 0 && self.pts[self.n - 1] == p {
            return Ok(());
        }
        if self.n == HOLD {
            let last = self.pts[HOLD - 1];
            self.stroke()?;
            self.pts[0] = last;
            self.n = 1;
            if last == p {
                return Ok(());
            }
        }
        self.pts[self.n] = p;
        self.n += 1;
        Ok(())
    }

    fn stroke(&mut self) -> Result<(), R::Error> {
        let mut cmds = [PathCmd::Close; HOLD];
        let n = self.n;
        if n >= 2 {
            for (i, (c, &p)) in cmds.iter_mut().zip(&self.pts[..n]).enumerate() {
                *c = if i == 0 {
                    PathCmd::MoveTo(p)
                } else {
                    PathCmd::LineTo(p)
                };
            }
            self.r.stroke_path(&cmds[..n], self.width, self.color)?;
        }
        self.n = 0;
        Ok(())
    }

    /// Ends the dash in hand.
    fn flush(&mut self) -> Result<(), R::Error> {
        self.stroke()
    }

    /// Walks the straight line to `b`.
    fn line(&mut self, b: Point) -> Result<(), R::Error> {
        let a = self.cur;
        self.cur = b;
        let (dx, dy) = (
            i128::from(b.x) - i128::from(a.x),
            i128::from(b.y) - i128::from(a.y),
        );
        let len = ((dx * dx + dy * dy) as u128).isqrt() as u64;
        let mut at = 0u64;
        while at < len && !self.done() {
            let step = self.left.min(len - at);
            at += step;
            self.left -= step;
            let p = if at == len {
                b
            } else {
                // Rounded to the nearest pixel.
                let f = |from: i32, d: i128| {
                    (i128::from(from)
                        + (2 * d * i128::from(at) + i128::from(len))
                            .div_euclid(2 * i128::from(len))) as i32
                };
                Point::new(f(a.x, dx), f(a.y, dy))
            };
            if self.drawing {
                self.push(p)?;
            }
            if self.left == 0 {
                self.budget -= 1;
                if self.drawing {
                    self.flush()?;
                    (self.drawing, self.left) = (false, self.off);
                } else {
                    (self.drawing, self.left) = (true, self.on);
                    self.push(p)?;
                }
            }
        }
        Ok(())
    }
}

fn lerp(i: i64, steps: i64, p: &[Point]) -> Point {
    // Bernstein weights, as integers over `steps^degree`.
    let (s, t) = (steps - i, i);
    let f = |g: fn(&Point) -> i32| {
        let v = |k: usize| i128::from(g(&p[k]));
        let (s, t) = (i128::from(s), i128::from(t));
        let (num, den) = match p.len() {
            3 => (
                s * s * v(0) + 2 * s * t * v(1) + t * t * v(2),
                i128::from(steps).pow(2),
            ),
            _ => (
                s * s * s * v(0) + 3 * s * s * t * v(1) + 3 * s * t * t * v(2) + t * t * t * v(3),
                i128::from(steps).pow(3),
            ),
        };
        (num + den / 2).div_euclid(den) as i32
    };
    Point::new(f(|q| q.x), f(|q| q.y))
}

/// Strokes `path` as dashes (see [`Renderer::stroke_path_dashed`]).
///
/// # Errors
/// What the backend's [`stroke_path`](Renderer::stroke_path) returns.
pub fn stroke_dashed<R: ?Sized + Renderer>(
    r: &mut R,
    path: &[PathCmd],
    width: u32,
    dash: Dash,
    color: Color,
) -> Result<(), R::Error> {
    if dash.on == 0 || width == 0 || color.a == 0 {
        return Ok(());
    }
    if dash.off == 0 {
        return r.stroke_path(path, width, color);
    }
    let (on, off) = (u64::from(dash.on), u64::from(dash.off));
    let mut d = Dasher {
        r,
        width,
        color,
        on,
        off,
        phase: u64::from(dash.phase) % (on + off),
        drawing: false,
        left: 0,
        pts: [Point::default(); HOLD],
        n: 0,
        budget: u64::from(MAX_DASHES) * 2,
        start: Point::default(),
        cur: Point::default(),
    };
    let mut open = false;
    for cmd in path {
        if d.done() {
            break;
        }
        match *cmd {
            PathCmd::MoveTo(p) => {
                d.begin(p)?;
                open = true;
            }
            _ if !open => {
                // A path with no `MoveTo` starts at the origin.
                d.begin(Point::default())?;
                open = true;
                step(&mut d, *cmd)?;
            }
            c => step(&mut d, c)?,
        }
    }
    d.flush()
}

fn step<R: ?Sized + Renderer>(d: &mut Dasher<'_, R>, cmd: PathCmd) -> Result<(), R::Error> {
    let from = d.cur;
    match cmd {
        PathCmd::MoveTo(_) => Ok(()),
        PathCmd::LineTo(p) => d.line(p),
        PathCmd::QuadTo(c, p) => {
            for i in 1..=QUAD_STEPS {
                d.line(lerp(i, QUAD_STEPS, &[from, c, p]))?;
            }
            Ok(())
        }
        PathCmd::CubicTo(c1, c2, p) => {
            for i in 1..=CUBIC_STEPS {
                d.line(lerp(i, CUBIC_STEPS, &[from, c1, c2, p]))?;
            }
            Ok(())
        }
        PathCmd::Close => {
            let s = d.start;
            d.line(s)
        }
    }
}
