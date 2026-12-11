//! Smooth filled paths and strokes in integer maths, with no allocation.
//!
//! A path is flattened into straight edges in 1/16 px. A stroke is built from those same edges: a quad for each
//! segment, a join where two segments meet (miter up to Vello's limit of 4, else bevel) and a round cap at each open
//! end, every piece wound the same way so that a non-zero fill gives their union. The filler takes four samples a
//! pixel row (the middle of each quarter) and measures the horizontal coverage of each exactly to 1/16 px, which is
//! enough to hold a tick or a chevron to Vello's picture.

use fusuma_render::{PathCmd, Point};

/// Units of a pixel: coordinates are 1/16 px.
const SUB: i64 = 16;
/// Most edges a path or stroke may hold.
pub(crate) const MAX_EDGES: usize = 160;
/// Samples taken in each pixel row.
const SAMPLES: i64 = 4;
/// Most places one sample line may cross edges.
const MAX_CROSSINGS: usize = 64;
/// Columns worked at once.
const CHUNK: usize = 256;
/// Segments a quadratic and a cubic curve are cut into, finely, and when that is too many edges, coarsely.
const FINE: (i64, i64) = (12, 16);
const COARSE: (i64, i64) = (6, 8);
/// Fewest pieces a curve of an icon is cut into, for one with very many curves.
#[cfg(feature = "icons")]
const COARSEST: (i64, i64) = (2, 3);
/// The sharpest turn that is mitred, as 1000 x its cosine: Vello's miter limit of 4 means `1 + cos >= 1/8`.
const MITER_COS: i64 = -875;
/// A turn of a round-joined stroke gentler than this cosine (in 1/1000, about 20 degrees) is left without a join.
const ROUND_GENTLE: i64 = 940;
/// A turn gentler than this cosine (in 1/1000) needs only a bevel: its miter tip is a hair from the edge.
const GENTLE: i64 = 900;

/// The path or stroke has more edges, or crosses a sample line more often, than fixed storage allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TooComplex;

/// A point in 1/16 px.
type P = (i64, i64);

/// How overlapping or nested outlines count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    /// Inside when crossed an odd number of times.
    EvenOdd,
    /// Inside when the outlines wind around it at all (a stroke's overlapping pieces).
    NonZero,
}

#[derive(Clone, Copy, Debug, Default)]
struct Seg {
    ax: i32,
    ay: i32,
    bx: i32,
    by: i32,
}

/// A set of straight edges in 1/16 px, in device pixels.
pub(crate) struct Outline {
    list: [Seg; MAX_EDGES],
    len: usize,
}

fn clamp32(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// One step of a flattened path.
enum Ev {
    Move(P),
    Line(P),
    Close,
}

/// Walks `path` as straight steps (curves cut into pieces), moved by `(tx, ty)` and `shift` (1/16 px). A point is
/// `unit` sixteenths of a pixel to the unit: `SUB` for pixels, 1 for a path already in sixteenths (an icon's).
fn walk(
    path: impl Iterator<Item = PathCmd>,
    (tx, ty): (i64, i64),
    shift: i64,
    (quad_steps, cubic_steps): (i64, i64),
    unit: i64,
    f: &mut impl FnMut(Ev) -> Result<(), TooComplex>,
) -> Result<(), TooComplex> {
    let pt = |p: Point| {
        (
            (i64::from(p.x) + tx) * unit + shift,
            (i64::from(p.y) + ty) * unit + shift,
        )
    };
    let mut cur = pt(Point::new(0, 0));
    let mut start = cur;
    let mut open = false;
    for cmd in path {
        if !open && !matches!(cmd, PathCmd::MoveTo(_) | PathCmd::Close) {
            f(Ev::Move(cur))?;
            open = true;
        }
        match cmd {
            PathCmd::MoveTo(p) => {
                cur = pt(p);
                start = cur;
                open = true;
                f(Ev::Move(cur))?;
            }
            PathCmd::LineTo(p) => {
                cur = pt(p);
                f(Ev::Line(cur))?;
            }
            PathCmd::QuadTo(c, p) => {
                let (a, b, e) = (cur, pt(c), pt(p));
                let den = quad_steps * quad_steps;
                for i in 1..=quad_steps {
                    let (s, t) = (quad_steps - i, i);
                    let q = |u: i64, v: i64, w: i64| {
                        (s * s * u + 2 * s * t * v + t * t * w + den / 2).div_euclid(den)
                    };
                    f(Ev::Line((q(a.0, b.0, e.0), q(a.1, b.1, e.1))))?;
                }
                cur = e;
            }
            PathCmd::CubicTo(c1, c2, p) => {
                let (a, b, c, e) = (cur, pt(c1), pt(c2), pt(p));
                let den = cubic_steps * cubic_steps * cubic_steps;
                for i in 1..=cubic_steps {
                    let (s, t) = (cubic_steps - i, i);
                    let q = |u: i64, v: i64, w: i64, z: i64| {
                        (s * s * s * u
                            + 3 * s * s * t * v
                            + 3 * s * t * t * w
                            + t * t * t * z
                            + den / 2)
                            .div_euclid(den)
                    };
                    f(Ev::Line((q(a.0, b.0, c.0, e.0), q(a.1, b.1, c.1, e.1))))?;
                }
                cur = e;
            }
            PathCmd::Close => {
                f(Ev::Close)?;
                cur = start;
                open = false;
            }
        }
    }
    Ok(())
}

impl Outline {
    fn new() -> Self {
        Self {
            list: [Seg::default(); MAX_EDGES],
            len: 0,
        }
    }

    /// Whether it holds no edge.
    pub(crate) const fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn edge(&mut self, a: P, b: P) -> Result<(), TooComplex> {
        if a == b {
            return Ok(());
        }
        *self.list.get_mut(self.len).ok_or(TooComplex)? = Seg {
            ax: clamp32(a.0),
            ay: clamp32(a.1),
            bx: clamp32(b.0),
            by: clamp32(b.1),
        };
        self.len += 1;
        Ok(())
    }

    /// A closed polygon, wound the same way whatever order it came in, so that pieces add up under a non-zero fill.
    fn polygon(&mut self, pts: &[P]) -> Result<(), TooComplex> {
        let n = pts.len();
        let area: i128 = (0..n)
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)
            })
            .sum();
        if area == 0 {
            return Ok(());
        }
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            if area > 0 {
                self.edge(a, b)?;
            } else {
                self.edge(b, a)?;
            }
        }
        Ok(())
    }

    /// The outline of filling `path` moved by `(tx, ty)` pixels: every sub-path closed.
    pub(crate) fn fill(path: &[PathCmd], t: (i64, i64)) -> Result<Self, TooComplex> {
        let p = || path.iter().copied();
        Self::fill_with(p(), t, FINE, SUB).or_else(|_| Self::fill_with(p(), t, COARSE, SUB))
    }

    /// The outline of filling a path of an icon: its points are in 1/16 px, moved by `t` (1/16 px), curves cut into
    /// `steps` pieces, or fewer when that is too many edges.
    #[cfg(feature = "icons")]
    pub(crate) fn fill_icon(
        path: impl Iterator<Item = PathCmd> + Clone,
        t: (i64, i64),
        steps: (i64, i64),
    ) -> Result<Self, TooComplex> {
        Self::fill_with(path.clone(), t, steps, 1)
            .or_else(|_| Self::fill_with(path.clone(), t, COARSE, 1))
            .or_else(|_| Self::fill_with(path, t, COARSEST, 1))
    }

    fn fill_with(
        path: impl Iterator<Item = PathCmd>,
        t: (i64, i64),
        steps: (i64, i64),
        unit: i64,
    ) -> Result<Self, TooComplex> {
        let mut o = Self::new();
        let (mut start, mut cur, mut open) = ((0, 0), (0, 0), false);
        walk(path, t, 0, steps, unit, &mut |ev| {
            match ev {
                Ev::Move(p) => {
                    if open {
                        o.edge(cur, start)?;
                    }
                    (start, cur, open) = (p, p, true);
                }
                Ev::Line(p) => {
                    o.edge(cur, p)?;
                    cur = p;
                }
                Ev::Close => {
                    o.edge(cur, start)?;
                    cur = start;
                    open = false;
                }
            }
            Ok(())
        })?;
        if open {
            o.edge(cur, start)?;
        }
        Ok(o)
    }

    /// The outline of stroking `path` `width` px wide, moved by `(tx, ty)` pixels, through pixel centres (as Vello
    /// does): miter joins, round caps.
    pub(crate) fn stroke(path: &[PathCmd], width: u32, t: (i64, i64)) -> Result<Self, TooComplex> {
        let p = || path.iter().copied();
        let hw = i64::from(width) * SUB / 2;
        let at = Place {
            t,
            shift: SUB / 2,
            unit: SUB,
        };
        Self::stroke_with(p(), hw, at, (10, 14), false)
            .or_else(|_| Self::stroke_with(p(), hw, at, COARSE, false))
    }

    /// The outline of stroking a path of an icon `width` sixteenths of a pixel wide: its points are in 1/16 px, moved by
    /// `t` (1/16 px) exactly (no half pixel), the joins round. Curves are cut into `steps` pieces, or fewer when that
    /// is too many edges.
    #[cfg(feature = "icons")]
    pub(crate) fn stroke_icon(
        path: impl Iterator<Item = PathCmd> + Clone,
        width: i64,
        t: (i64, i64),
        steps: (i64, i64),
    ) -> Result<Self, TooComplex> {
        let at = Place {
            t,
            shift: 0,
            unit: 1,
        };
        Self::stroke_with(path.clone(), width / 2, at, steps, true)
            .or_else(|_| Self::stroke_with(path, width / 2, at, COARSE, true))
    }

    fn stroke_with(
        path: impl Iterator<Item = PathCmd>,
        hw: i64,
        at: Place,
        steps: (i64, i64),
        round: bool,
    ) -> Result<Self, TooComplex> {
        let mut s = Stroker {
            o: Self::new(),
            round,
            dot: false,
            hw,
            start: (0, 0),
            prev: (0, 0),
            first: None,
            last: None,
            closed: false,
        };
        walk(path, at.t, at.shift, steps, at.unit, &mut |ev| match ev {
            Ev::Move(p) => {
                s.finish()?;
                (s.start, s.prev) = (p, p);
                (s.first, s.last, s.closed) = (None, None, false);
                s.dot = false;
                Ok(())
            }
            Ev::Line(p) => s.line(p),
            Ev::Close => s.close(),
        })?;
        s.finish()?;
        Ok(s.o)
    }
}

/// Where a path lands: moved by `t`, shifted by `shift` (1/16 px), at `unit` sixteenths of a pixel to its unit.
#[derive(Clone, Copy)]
struct Place {
    t: (i64, i64),
    shift: i64,
    unit: i64,
}

struct Stroker {
    o: Outline,
    /// Round joins (an icon's), else mitred ones up to Vello's limit.
    round: bool,
    /// The sub-path so far went nowhere (a dot: `M12 20h.01`), which a round cap still draws.
    dot: bool,
    /// Half the width, in 1/16 px.
    hw: i64,
    start: P,
    prev: P,
    /// The left normals (length `hw`) of the first and the last segment of this sub-path.
    first: Option<P>,
    last: Option<P>,
    closed: bool,
}

/// The sine and cosine (x1024) of -90 to 90 degrees in steps of 30: a half circle.
const HALF: [(i64, i64); 7] = [
    (-1024, 0),
    (-887, 512),
    (-512, 887),
    (0, 1024),
    (512, 887),
    (887, 512),
    (1024, 0),
];

impl Stroker {
    /// The left normal of `a -> b`, of length `hw`.
    fn normal(&self, a: P, b: P) -> P {
        let (dx, dy) = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
        let len = isqrt((dx * dx + dy * dy) as u128) as i128;
        let hw = i128::from(self.hw);
        let round = |n: i128| (2 * n + len).div_euclid(2 * len);
        (round(-dy * hw) as i64, round(dx * hw) as i64)
    }

    fn line(&mut self, p: P) -> Result<(), TooComplex> {
        if p == self.prev || self.closed {
            self.dot |= self.first.is_none() && !self.closed;
            return Ok(());
        }
        let (a, b) = (self.prev, p);
        let n = self.normal(a, b);
        let add = |u: P, v: P| (u.0 + v.0, u.1 + v.1);
        let sub = |u: P, v: P| (u.0 - v.0, u.1 - v.1);
        self.o
            .polygon(&[add(a, n), add(b, n), sub(b, n), sub(a, n)])?;
        if let Some(prev) = self.last {
            self.join(a, prev, n)?;
        } else {
            self.first = Some(n);
        }
        self.last = Some(n);
        self.prev = b;
        Ok(())
    }

    /// The outer side of a turn at `p` from normal `n0` to `n1`.
    fn join(&mut self, p: P, n0: P, n1: P) -> Result<(), TooComplex> {
        let cross = i128::from(n0.0) * i128::from(n1.1) - i128::from(n0.1) * i128::from(n1.0);
        let dot = i128::from(n0.0) * i128::from(n1.0) + i128::from(n0.1) * i128::from(n1.1);
        let hw2 = i128::from(self.hw) * i128::from(self.hw);
        if cross == 0 {
            if dot < 0 {
                // Straight back on itself: a round end.
                self.cap(p, n0)?;
            }
            return Ok(());
        }
        if self.round {
            // A turn too slight to show is a flattened curve's: no join. A sharper one gets a disc.
            let cos = (dot * 1000 / hw2.max(1)) as i64;
            return if cos >= ROUND_GENTLE {
                Ok(())
            } else {
                self.disc(p)
            };
        }
        let s: i64 = if cross > 0 { -1 } else { 1 };
        let at = |n: P| (p.0 + s * n.0, p.1 + s * n.1);
        let (a, b) = (at(n0), at(n1));
        if a == b {
            return Ok(());
        }
        // 1000 * cos of the turn, and 1000 * (1 + cos).
        let cos = (dot * 1000 / hw2.max(1)) as i64;
        if (MITER_COS..GENTLE).contains(&cos) {
            // The miter tip: (n0 + n1) / (1 + cos), outward.
            let den = hw2 + dot;
            if den > 0 {
                let tip = (
                    p.0 + (i128::from(s) * i128::from(n0.0 + n1.0) * hw2 / den) as i64,
                    p.1 + (i128::from(s) * i128::from(n0.1 + n1.1) * hw2 / den) as i64,
                );
                return self.o.polygon(&[p, a, tip, b]);
            }
        }
        self.o.polygon(&[p, a, b])
    }

    /// A disc of radius `hw` at `p`: a round join.
    fn disc(&mut self, p: P) -> Result<(), TooComplex> {
        let mut pts = [(0i64, 0i64); 12];
        for (i, &(sin, cos)) in HALF.iter().enumerate() {
            pts[i] = (p.0 + self.hw * cos / 1024, p.1 + self.hw * sin / 1024);
        }
        for (i, &(sin, cos)) in HALF[1..6].iter().rev().enumerate() {
            pts[7 + i] = (p.0 - self.hw * cos / 1024, p.1 + self.hw * sin / 1024);
        }
        self.o.polygon(&pts)
    }

    /// A half circle at `p` bulging along the direction that `n` (a left normal) turns into: `(n.y, -n.x)`.
    fn cap(&mut self, p: P, n: P) -> Result<(), TooComplex> {
        // Direction (n.y, -n.x), at length hw; rotated through -90..90 degrees.
        let (ux, uy) = (n.1, -n.0);
        let mut pts = [(0i64, 0i64); 7];
        for (slot, &(sin, cos)) in pts.iter_mut().zip(&HALF) {
            // Rotate by the angle whose sine is `sin / 1024` and cosine `cos / 1024`.
            let x = (ux * cos - uy * sin) / 1024;
            let y = (ux * sin + uy * cos) / 1024;
            *slot = (p.0 + x, p.1 + y);
        }
        self.o.polygon(&pts)
    }

    fn close(&mut self) -> Result<(), TooComplex> {
        if self.last.is_some() {
            self.line(self.start)?;
            if let (Some(a), Some(b)) = (self.last, self.first) {
                self.join(self.start, a, b)?;
            }
        }
        self.closed = true;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), TooComplex> {
        if self.closed {
            return Ok(());
        }
        if self.dot && self.round && self.first.is_none() {
            self.disc(self.start)?;
        }
        self.dot = false;
        if let (Some(f), Some(l)) = (self.first, self.last) {
            // The start's cap bulges backwards: the direction of the first segment, reversed.
            self.cap(self.start, (-f.0, -f.1))?;
            self.cap(self.prev, l)?;
        }
        (self.first, self.last) = (None, None);
        Ok(())
    }
}

/// Adds the part of `[xa, xb)` (1/16 px) inside the columns `acc` stands for, which start at column `cx`, in 1/16 px of
/// coverage.
fn add_span(acc: &mut [u8], cx: i64, xa: i64, xb: i64) {
    let lo = (xa - cx * SUB).max(0);
    let hi = (xb - cx * SUB).min(acc.len() as i64 * SUB);
    if hi <= lo {
        return;
    }
    let (pa, pb) = ((lo / SUB) as usize, (hi / SUB) as usize);
    if pa == pb {
        acc[pa] += (hi - lo) as u8;
        return;
    }
    acc[pa] += (SUB - lo % SUB) as u8;
    for v in &mut acc[pa + 1..pb] {
        *v += SUB as u8;
    }
    if pb < acc.len() {
        acc[pb] += (hi % SUB) as u8;
    }
}

/// The x where the edge from `(ax, ay)` to `(bx, by)` crosses the scanline `sy` (which is between `ay` and `by`), rounded to the
/// nearest unit. Coordinates are in 1/16 pixels and may be anywhere in `i32` (a path with a point 2^27 pixels away is allowed), so
/// the product of two differences can leave `i64`: it is then done in `i128`, and the result, which lies between `ax` and `bx`,
/// fits again.
fn crossing(ax: i64, ay: i64, bx: i64, by: i64, sy: i64) -> i64 {
    let (dy, den) = if by > ay {
        (sy - ay, by - ay)
    } else {
        (ay - sy, ay - by)
    };
    let dx = bx - ax;
    if let Some(num) = dy.checked_mul(dx)
        && let Some(top) = num.checked_mul(2).and_then(|n| n.checked_add(den))
        && let Some(bottom) = den.checked_mul(2)
    {
        return ax + top.div_euclid(bottom);
    }
    let num = i128::from(dy) * i128::from(dx);
    let step = (2 * num + i128::from(den)).div_euclid(2 * i128::from(den));
    // Between ax and bx, so it fits; the clamp only keeps a wrong input from wrapping.
    (i128::from(ax) + step).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

/// A run of pixels on one row that a filled outline covers, the way sparse strips keep a shape: only its edges have a
/// coverage for each pixel, and the inside is a length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Run<'a> {
    /// Pixels covered partly: the alpha of each, 0 to 255.
    Edge(&'a [u8]),
    /// This many pixels covered wholly.
    Solid(usize),
}

/// A run of whole or of empty pixels shorter than this stays in the edge it lies in: a call for a few pixels costs more
/// than mixing them.
const MIN_STRIP: usize = 8;

/// What every sample of every pixel covered comes to.
const FULL: u8 = (SAMPLES * SUB) as u8;

/// The alpha of a pixel for each coverage it can have (in 1/16 px over the samples), so a row is looked up, not divided.
const ALPHA: [u8; FULL as usize + 1] = {
    let mut t = [0u8; FULL as usize + 1];
    let mut a = 0;
    while a < t.len() {
        let v = (a as u32 * 255 + 32) / FULL as u32;
        t[a] = if v > 255 { 255 } else { v as u8 };
        a += 1;
    }
    t
};

/// How many values at the start of `acc` are `v`.
fn run_of(acc: &[u8], v: u8) -> usize {
    acc.iter().position(|&a| a != v).unwrap_or(acc.len())
}

/// Cuts the coverage of a row (`acc`, from column `x0`) into runs: nothing for what is empty, a length for what is whole, the
/// alphas (written into `out`) for the rest.
fn strips(
    acc: &[u8],
    out: &mut [u8; CHUNK],
    x0: i64,
    y: i64,
    emit: &mut impl FnMut(i64, i64, Run<'_>),
) {
    let n = acc.len();
    let mut i = 0;
    while i < n {
        let empty = run_of(&acc[i..], 0);
        i += empty;
        if i >= n {
            break;
        }
        let whole = run_of(&acc[i..], FULL);
        if whole >= MIN_STRIP {
            emit(y, x0 + i as i64, Run::Solid(whole));
            i += whole;
            continue;
        }
        // An edge: up to the next long run of whole or of empty pixels.
        let start = i;
        i += whole.max(1);
        while i < n {
            let v = acc[i];
            if v == 0 || v == FULL {
                let same = run_of(&acc[i..], v);
                if same >= MIN_STRIP || i + same == n && v == 0 {
                    break;
                }
                i += same;
            } else {
                i += 1;
            }
        }
        for (o, &a) in out[..i - start].iter_mut().zip(&acc[start..i]) {
            *o = ALPHA[usize::from(a.min(FULL))];
        }
        emit(y, x0 + start as i64, Run::Edge(&out[..i - start]));
    }
}

/// Fills `outline` inside `[cx0, cx1) x [cy0, cy1)` (device pixels): calls `emit(y, x, run)` for each [`Run`] of pixels
/// with some coverage, from column `x` of row `y`. Nothing is emitted for what the outline does not cover.
///
/// # Errors
/// [`TooComplex`] when a sample line crosses more edges than fixed storage holds.
pub(crate) fn rasterize(
    outline: &Outline,
    rule: Rule,
    bounds: (i64, i64, i64, i64),
    emit: impl FnMut(i64, i64, Run<'_>),
) -> Result<(), TooComplex> {
    rasterize_with(outline, rule, bounds, true, emit)
}

/// [`rasterize`], with the short way for a row with one stretch (`sparse`) or without it: the tests hold the two to the same
/// picture.
fn rasterize_with(
    outline: &Outline,
    rule: Rule,
    (cx0, cy0, cx1, cy1): (i64, i64, i64, i64),
    sparse: bool,
    mut emit: impl FnMut(i64, i64, Run<'_>),
) -> Result<(), TooComplex> {
    let list = &outline.list[..outline.len];
    if list.is_empty() || cx1 <= cx0 || cy1 <= cy0 {
        return Ok(());
    }
    let (mut x_lo, mut x_hi, mut y_lo, mut y_hi) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
    for e in list {
        x_lo = x_lo.min(i64::from(e.ax.min(e.bx)));
        x_hi = x_hi.max(i64::from(e.ax.max(e.bx)));
        y_lo = y_lo.min(i64::from(e.ay.min(e.by)));
        y_hi = y_hi.max(i64::from(e.ay.max(e.by)));
    }
    let (bx0, bx1) = (
        x_lo.div_euclid(SUB).max(cx0),
        (x_hi + SUB - 1).div_euclid(SUB).min(cx1),
    );
    let (by0, by1) = (
        y_lo.div_euclid(SUB).max(cy0),
        (y_hi + SUB - 1).div_euclid(SUB).min(cy1),
    );
    let mut out = [0u8; CHUNK];
    let mut acc = [0u8; CHUNK];
    // Where each sample line of the row crosses the edges, in order, with the way the edge runs. Worked out once a row,
    // whatever the number of chunks; an x lies between the ends of its edge, so it fits `i32`.
    let mut xs = [[(0i32, 0i8); MAX_CROSSINGS]; SAMPLES as usize];
    let mut counts = [0usize; SAMPLES as usize];
    // The edges that reach into the row, so the four sample lines look at those only.
    let mut active = [0u8; MAX_EDGES];
    for y in by0..by1 {
        let (top, bottom) = (y * SUB, (y + 1) * SUB);
        let mut live = 0;
        for (i, e) in list.iter().enumerate() {
            let (ay, by) = (i64::from(e.ay), i64::from(e.by));
            if ay.min(by) < bottom && ay.max(by) > top {
                active[live] = i as u8;
                live += 1;
            }
        }
        if live == 0 {
            continue;
        }
        // The columns the row has anything in.
        let (mut lo, mut hi) = (i64::MAX, i64::MIN);
        for k in 0..SAMPLES as usize {
            let sy = top + SUB / (2 * SAMPLES) + k as i64 * SUB / SAMPLES;
            let row = &mut xs[k];
            let mut n = 0;
            for &i in &active[..live] {
                let e = &list[usize::from(i)];
                let (ay, by) = (i64::from(e.ay), i64::from(e.by));
                if sy < ay.min(by) || sy >= ay.max(by) {
                    continue;
                }
                let x = crossing(i64::from(e.ax), ay, i64::from(e.bx), by, sy);
                *row.get_mut(n).ok_or(TooComplex)? = (clamp32(x), if by > ay { 1 } else { -1 });
                n += 1;
            }
            row[..n].sort_unstable_by_key(|c| c.0);
            counts[k] = n;
            if n > 0 {
                lo = lo.min(i64::from(row[0].0));
                hi = hi.max(i64::from(row[n - 1].0));
            }
        }
        if hi <= lo {
            continue;
        }
        let (row0, row1) = (
            lo.div_euclid(SUB).max(bx0),
            (hi + SUB - 1).div_euclid(SUB).min(bx1),
        );
        // All of it past the clip.
        if row1 <= row0 {
            continue;
        }
        let lines = Lines {
            xs: &xs,
            counts: &counts,
            rule,
        };
        // The common row has one stretch on every sample line. Then what lies between the latest start and the earliest end
        // is whole, and only the two edges need their coverage worked out: the shape is kept as sparse strips.
        if sparse && counts.iter().all(|&n| n == 2) {
            let start = xs.iter().map(|r| i64::from(r[0].0)).max().unwrap_or(0);
            let end = xs.iter().map(|r| i64::from(r[1].0)).min().unwrap_or(0);
            let whole0 = (start + SUB - 1).div_euclid(SUB).clamp(row0, row1);
            let whole1 = end.div_euclid(SUB).clamp(whole0, row1);
            if whole1 - whole0 >= MIN_STRIP as i64 {
                lines.cover(&mut acc, &mut out, (row0, whole0), y, &mut emit);
                emit(y, whole0, Run::Solid((whole1 - whole0) as usize));
                lines.cover(&mut acc, &mut out, (whole1, row1), y, &mut emit);
                continue;
            }
        }
        lines.cover(&mut acc, &mut out, (row0, row1), y, &mut emit);
    }
    Ok(())
}

/// Where the sample lines of one pixel row cross the outline.
struct Lines<'a> {
    xs: &'a [[(i32, i8); MAX_CROSSINGS]; SAMPLES as usize],
    counts: &'a [usize; SAMPLES as usize],
    rule: Rule,
}

impl Lines<'_> {
    /// Works out the coverage of the columns `from..to` of row `y`, a chunk at a time, and emits it as runs.
    fn cover(
        &self,
        acc: &mut [u8; CHUNK],
        out: &mut [u8; CHUNK],
        (from, to): (i64, i64),
        y: i64,
        emit: &mut impl FnMut(i64, i64, Run<'_>),
    ) {
        let mut chunk = from;
        while chunk < to {
            let len = (to - chunk).min(CHUNK as i64) as usize;
            let acc = &mut acc[..len];
            acc.fill(0);
            let mut any = false;
            for (row, &n) in self.xs.iter().zip(self.counts) {
                let row = &row[..n];
                let mut wind = 0i32;
                for i in 0..row.len() {
                    let before = wind;
                    wind = match self.rule {
                        Rule::NonZero => wind + i32::from(row[i].1),
                        Rule::EvenOdd => 1 - wind,
                    };
                    if before != 0 && i > 0 {
                        any = true;
                        add_span(acc, chunk, i64::from(row[i - 1].0), i64::from(row[i].0));
                    }
                }
            }
            if any {
                strips(acc, out, chunk, y, emit);
            }
            chunk += CHUNK as i64;
        }
    }
}

#[cfg(test)]
mod strip_tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    /// The runs of a row of coverages, as `(column, whole pixels)` or `(column, alphas)`.
    fn cut(acc: &[u8]) -> Vec<(i64, Result<usize, Vec<u8>>)> {
        let mut got = Vec::new();
        let mut out = [0u8; CHUNK];
        strips(acc, &mut out, 100, 7, &mut |y, x, run| {
            assert_eq!(y, 7);
            got.push((
                x,
                match run {
                    Run::Solid(n) => Ok(n),
                    Run::Edge(a) => Err(a.to_vec()),
                },
            ));
        });
        got
    }

    #[test]
    fn a_row_is_cut_into_edges_and_a_whole_inside_and_nothing_where_it_is_empty() {
        let mut acc = [0u8; 40];
        acc[5] = 16;
        acc[6] = 48;
        acc[7..30].fill(FULL);
        acc[30] = 32;
        assert_eq!(
            cut(&acc),
            [
                (105, Err(Vec::from([64, 191]))),
                (107, Ok(23)),
                (130, Err(Vec::from([128]))),
            ]
        );
        assert_eq!(cut(&[0; 40]), []);
        assert_eq!(cut(&[FULL; 40]), [(100, Ok(40))]);
    }

    #[test]
    fn a_few_whole_or_empty_pixels_stay_in_the_edge_they_lie_in() {
        // Two thin strokes side by side: one edge run, the gap of three and the four whole pixels in it.
        let mut acc = [0u8; 24];
        acc[2] = 20;
        acc[3..7].fill(FULL);
        acc[7] = 20;
        acc[11] = 30;
        let got = cut(&acc);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, 102);
        let alphas = got[0].1.clone().unwrap_err();
        assert_eq!(alphas.len(), 10);
        assert_eq!(&alphas[1..5], &[255; 4]);
        assert_eq!(&alphas[6..9], &[0; 3]);
    }

    #[test]
    fn every_pixel_with_coverage_is_in_exactly_one_run_with_the_alpha_of_the_table() {
        // Random rows: putting the runs back together gives the row.
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % n
        };
        for _ in 0..2000 {
            let len = 1 + next(CHUNK as u64) as usize;
            let mut acc = std::vec![0u8; len];
            let mut i = 0;
            while i < len {
                let run = 1 + next(20) as usize;
                let v = match next(3) {
                    0 => 0,
                    1 => FULL,
                    _ => 1 + next(u64::from(FULL) - 1) as u8,
                };
                for a in acc.iter_mut().skip(i).take(run) {
                    *a = v;
                }
                i += run;
            }
            let mut back = std::vec![0u8; len];
            for (x, run) in cut(&acc) {
                let at = (x - 100) as usize;
                match run {
                    Ok(n) => {
                        assert!(n >= MIN_STRIP);
                        back[at..at + n].iter_mut().for_each(|b| {
                            assert_eq!(*b, 0, "a pixel in two runs");
                            *b = 255;
                        });
                    }
                    Err(a) => back[at..at + a.len()]
                        .iter_mut()
                        .zip(&a)
                        .for_each(|(b, &a)| {
                            assert_eq!(*b, 0, "a pixel in two runs");
                            *b = a;
                        }),
                }
            }
            let want: Vec<u8> = acc.iter().map(|&a| ALPHA[usize::from(a)]).collect();
            assert_eq!(back, want);
        }
    }
}

#[cfg(test)]
mod sparse_tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    /// The alpha of every pixel of a 96 x 96 picture of `outline`, with the short way or without.
    fn picture(
        outline: &Outline,
        rule: Rule,
        sparse: bool,
        clip: (i64, i64, i64, i64),
    ) -> (Vec<u8>, usize) {
        let mut px = std::vec![0u8; 96 * 96];
        let mut solid = 0;
        rasterize_with(outline, rule, clip, sparse, |y, x, run| {
            let at = (y * 96 + x) as usize;
            match run {
                Run::Solid(n) => {
                    solid += n;
                    px[at..at + n].iter_mut().for_each(|p| {
                        assert_eq!(*p, 0, "a pixel emitted twice");
                        *p = 255;
                    });
                }
                Run::Edge(a) => px[at..at + a.len()].iter_mut().zip(a).for_each(|(p, &a)| {
                    assert_eq!(*p, 0, "a pixel emitted twice");
                    *p = a;
                }),
            }
        })
        .unwrap();
        (px, solid)
    }

    #[test]
    fn the_short_way_for_a_row_with_one_stretch_gives_the_same_picture() {
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let mut next = |n: i64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((seed >> 33) % n as u64) as i64
        };
        let mut whole = 0;
        for round in 0..400 {
            // A polygon of three to seven corners, some of them outside the picture; every other round a convex-ish fan
            // around the middle, which is what has rows with one stretch.
            let n = 3 + next(5);
            let pts: Vec<P> = (0..n)
                .map(|k| {
                    if round % 2 == 0 {
                        (next(120 * SUB) - 12 * SUB, next(120 * SUB) - 12 * SUB)
                    } else {
                        // Around a circle, in order.
                        let (cx, cy, r) = (48 * SUB, 48 * SUB, 20 * SUB + next(30 * SUB));
                        let (dx, dy) =
                            [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1)]
                                [k as usize];
                        (cx + dx * r + next(SUB * 4), cy + dy * r + next(SUB * 4))
                    }
                })
                .collect();
            let mut o = Outline::new();
            o.polygon(&pts).unwrap();
            let clip = if round % 3 == 0 {
                (10, 5, 70, 90)
            } else {
                (0, 0, 96, 96)
            };
            for rule in [Rule::NonZero, Rule::EvenOdd] {
                let (a, _) = picture(&o, rule, false, clip);
                let (b, solid) = picture(&o, rule, true, clip);
                assert_eq!(a, b, "round {round} {rule:?}: {pts:?}");
                whole += solid;
            }
        }
        // The short way was taken: most of what was filled came as whole runs.
        assert!(whole > 400_000, "{whole}");
    }
}

#[cfg(test)]
mod crossing_tests {
    use super::crossing;

    #[test]
    fn a_crossing_is_exact_for_small_and_enormous_coordinates_and_never_overflows() {
        // Small: the same as the plain formula.
        for (ax, ay, bx, by, sy) in [
            (0, 0, 160, 160, 80),
            (10, 0, -50, 48, 7),
            (5, 20, 5, 0, 3),
            (0, 0, 33, 7, 3),
        ] {
            let (dy, den): (i64, i64) = if by > ay {
                (sy - ay, by - ay)
            } else {
                (ay - sy, ay - by)
            };
            let want = ax + (2 * dy * (bx - ax) + den).div_euclid(2 * den);
            assert_eq!(crossing(ax, ay, bx, by, sy), want);
        }
        // Enormous: against the same sum in i128. The fuzzer found a product of two 32 bit differences leaving i64.
        let m = i64::from(i32::MAX);
        for (ax, ay, bx, by) in [
            (-m, -m, m, m),
            (m, -m, -m, m),
            (-m, m, m, -m),
            (0, -m, m, m),
            (-m, 0, m, 1),
        ] {
            for sy in [ay.min(by), (ay + by) / 2, ay.max(by) - 1] {
                let (dy, den) = if by > ay {
                    (sy - ay, by - ay)
                } else {
                    (ay - sy, ay - by)
                };
                let num = i128::from(dy) * i128::from(bx - ax);
                let want =
                    i128::from(ax) + (2 * num + i128::from(den)).div_euclid(2 * i128::from(den));
                assert_eq!(
                    i128::from(crossing(ax, ay, bx, by, sy)),
                    want,
                    "{ax} {ay} {bx} {by} at {sy}"
                );
            }
        }
    }
}
