//! Smooth filled paths and strokes in integer maths; with `alloc` any number of edges, without it fixed storage.
//!
//! A path is flattened into straight edges in 1/256 px (curves to within 1/16 px, Wang's formula, with `alloc`). A
//! stroke is one outline round the path, as kurbo strokes it: the left side forward, the right side back, at each turn
//! the corner on the outer side (a miter up to Vello's limit of 4, else a bevel; round inside a curve and for an icon)
//! and the inner side straight across, round caps at the open ends; a curve's joins and caps follow its true
//! tangents. Nothing of a stroke lies over another part of it, which matters because the filler adds up area.
//!
//! The filler gives each pixel the exact area the outline covers in it (FreeType's and Vello's cells: the winding each
//! edge adds to a pixel and the area it leaves to its right), then the fill rule on that winding. It only works out the
//! pixels edges touch; the stretches between them are one alpha each, emitted as a length when whole.

use fusuma_render::{PathCmd, Point, StrokeCap, StrokeJoin, StrokeStyle};

/// Units of a pixel: coordinates are 1/256 px, so a stroke's sides are placed as finely as the filler measures.
pub(crate) const SUB: i64 = 256;
/// Units of the outline to a sixteenth of a pixel, the unit an icon's path comes in.
#[cfg(feature = "icons")]
const ICON: i64 = SUB / 16;
/// Most edges a path or stroke holds in place: all it may hold without `alloc`, and with it the most before it asks the
/// heap for room. A microcontroller keeps 160 in place either way: its task stack is small, and with a heap a bigger
/// path takes its room there.
#[cfg(any(
    not(feature = "alloc"),
    target_arch = "xtensa",
    target_arch = "riscv32",
    target_arch = "arm"
))]
pub(crate) const MAX_EDGES: usize = 160;
/// With `alloc` on a computer: a path of up to this many edges (a big squircle, curves cut to 1/16 px, a stroked icon:
/// the gallery's biggest has 634) asks the heap for nothing, which a running program must not; about 44 KB of stack
/// while a path is filled.
#[cfg(all(
    feature = "alloc",
    not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
))]
pub(crate) const MAX_EDGES: usize = 1024;
/// Columns worked at once.
const CHUNK: usize = 256;
/// Segments a quadratic and a cubic curve are cut into, finely, and when that is too many edges, coarsely.
#[cfg(not(feature = "alloc"))]
const FINE: (i64, i64) = (12, 16);
#[cfg(any(not(feature = "alloc"), feature = "icons"))]
const COARSE: (i64, i64) = (6, 8);
/// Curves cut into as many pieces as keep them within [`TOLERANCE`] of the true curve (Wang's formula), not a fixed
/// count: what a filler with no limit on edges uses.
#[cfg(feature = "alloc")]
const ADAPTIVE: (i64, i64) = (0, 0);
/// How far a flattened curve may stray from the true one: 1/16 px (Vello's is 1/4). At that a curved stroke is nearer
/// the true one than Vello's in every case `tests/vello_oracle.rs` measures, a cusp included (whose largest error moves
/// with where the pieces fall: 16, 32 and 68 255ths at 1/8, 1/16 and 1/32 px, Vello's 54).
const TOLERANCE: i64 = SUB / 16;
/// Most pieces a curve is cut into.
const MOST_PIECES: i64 = 256;
/// Fewest pieces a curve of an icon is cut into, for one with very many curves.
#[cfg(feature = "icons")]
const COARSEST: (i64, i64) = (2, 3);
/// The sharpest turn that is mitred, as 1000 x its cosine: Vello's miter limit of 4 means `1 + cos >= 1/8`.
const MITER_COS: i64 = -875;
/// A turn gentler than this cosine (in 1/1000) needs only a bevel: its miter tip is a hair from the edge.
const GENTLE: i64 = 900;

/// The path or stroke has more edges, or crosses a sample line more often, than fixed storage allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TooComplex;

/// A point in units of [`SUB`].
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

/// Up to `N` items in place, and with `alloc` as many more as it takes on the heap: a path or a row of the usual size
/// asks the allocator for nothing (a running program must not), a big one still draws where there is a heap.
pub(crate) struct Store<T: Copy + Default, const N: usize> {
    fixed: [T; N],
    n: usize,
    /// Every item, once there are more than `N` (they move here all together).
    #[cfg(feature = "alloc")]
    spill: alloc::vec::Vec<T>,
}

impl<T: Copy + Default, const N: usize> Store<T, N> {
    fn new() -> Self {
        Self {
            fixed: [T::default(); N],
            n: 0,
            #[cfg(feature = "alloc")]
            spill: alloc::vec::Vec::new(),
        }
    }

    fn push(&mut self, v: T) -> Result<(), TooComplex> {
        #[cfg(feature = "alloc")]
        if !self.spill.is_empty() {
            self.spill.push(v);
            return Ok(());
        }
        if let Some(slot) = self.fixed.get_mut(self.n) {
            *slot = v;
            self.n += 1;
            return Ok(());
        }
        #[cfg(feature = "alloc")]
        {
            self.spill.reserve(2 * N);
            self.spill.extend_from_slice(&self.fixed[..self.n]);
            self.spill.push(v);
            return Ok(());
        }
        #[allow(unreachable_code)]
        Err(TooComplex)
    }

    fn as_slice(&self) -> &[T] {
        #[cfg(feature = "alloc")]
        if !self.spill.is_empty() {
            return &self.spill;
        }
        &self.fixed[..self.n]
    }

    fn as_mut_slice(&mut self) -> &mut [T] {
        #[cfg(feature = "alloc")]
        if !self.spill.is_empty() {
            return &mut self.spill;
        }
        &mut self.fixed[..self.n]
    }

    /// Empties it, keeping its room.
    fn clear(&mut self) {
        self.n = 0;
        #[cfg(feature = "alloc")]
        self.spill.clear();
    }

    /// Keeps the first `n` items.
    fn truncate(&mut self, n: usize) {
        #[cfg(feature = "alloc")]
        if !self.spill.is_empty() {
            self.spill.truncate(n.max(1));
            if n == 0 {
                self.spill.clear();
                self.n = 0;
            }
            return;
        }
        self.n = self.n.min(n);
    }
}

/// A set of straight edges in units of [`SUB`], in device pixels: [`MAX_EDGES`] in place, more on the heap with `alloc`.
pub(crate) struct Outline {
    list: Store<Seg, MAX_EDGES>,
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
    /// A straight step to the point; `true` when the point is inside a curve (a piece of it ends there, another
    /// begins), where a stroke turns smoothly rather than at a corner.
    Line(P, bool),
    /// A curve begins, going the way of `P` (a direction, not a point): its true tangent there, which a stroke's join
    /// or cap before it follows rather than the first piece's. (At its end the last piece's direction is as good:
    /// measured, `tests/vello_oracle.rs`.)
    Begin(P),
    Close,
}

/// The first of `ds` that is not zero, else zero: a curve's tangent where control points may coincide with an end.
fn heading(ds: &[P]) -> P {
    ds.iter().copied().find(|&d| d != (0, 0)).unwrap_or((0, 0))
}

/// How many pieces a curve whose largest second difference is `l` (units of [`SUB`]) and of `degree` 2 or 3 needs to stay within
/// [`TOLERANCE`]: Wang's formula, `sqrt(d (d - 1) / 8 * l / tol)`, rounded up.
fn pieces(l: i64, degree: i64) -> i64 {
    let num = i128::from(degree * (degree - 1)) * i128::from(l);
    let den = 8 * i128::from(TOLERANCE);
    let x = ((num + den - 1) / den).max(0) as u128;
    let mut n = isqrt(x);
    if n * n < x {
        n += 1;
    }
    (n as i64).clamp(1, MOST_PIECES)
}

/// Walks `path` as straight steps (curves cut into pieces), moved by `(tx, ty)` and `shift` (units of [`SUB`]). A
/// point is `unit` of those to its unit: `SUB` for pixels, `SUB / 16` for a path already in sixteenths (an icon's).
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
                f(Ev::Line(cur, false))?;
            }
            PathCmd::QuadTo(c, p) => {
                let (a, b, e) = (cur, pt(c), pt(p));
                let quad_steps = if quad_steps > 0 {
                    quad_steps
                } else {
                    let d = |u: i64, v: i64, w: i64| (u - 2 * v + w).unsigned_abs();
                    pieces(
                        d(a.0, b.0, e.0).max(d(a.1, b.1, e.1)).min(1 << 40) as i64,
                        2,
                    )
                };
                let den = quad_steps * quad_steps;
                let d = |u: P, v: P| (v.0 - u.0, v.1 - u.1);
                f(Ev::Begin(heading(&[d(a, b), d(a, e)])))?;
                for i in 1..=quad_steps {
                    let (s, t) = (quad_steps - i, i);
                    let q = |u: i64, v: i64, w: i64| {
                        (s * s * u + 2 * s * t * v + t * t * w + den / 2).div_euclid(den)
                    };
                    f(Ev::Line(
                        (q(a.0, b.0, e.0), q(a.1, b.1, e.1)),
                        i < quad_steps,
                    ))?;
                }
                cur = e;
            }
            PathCmd::CubicTo(c1, c2, p) => {
                let (a, b, c, e) = (cur, pt(c1), pt(c2), pt(p));
                let cubic_steps = if cubic_steps > 0 {
                    cubic_steps
                } else {
                    let d = |u: i64, v: i64, w: i64| (u - 2 * v + w).unsigned_abs();
                    let l = d(a.0, b.0, c.0)
                        .max(d(a.1, b.1, c.1))
                        .max(d(b.0, c.0, e.0))
                        .max(d(b.1, c.1, e.1));
                    pieces(l.min(1 << 40) as i64, 3)
                };
                let den = cubic_steps * cubic_steps * cubic_steps;
                let d = |u: P, v: P| (v.0 - u.0, v.1 - u.1);
                f(Ev::Begin(heading(&[d(a, b), d(a, c), d(a, e)])))?;
                for i in 1..=cubic_steps {
                    let (s, t) = (cubic_steps - i, i);
                    // In `i128`: up to 256 steps cubed times a point anywhere an `i32` can say, in 1/256 px.
                    let (s, t, den) = (i128::from(s), i128::from(t), i128::from(den));
                    let q = |u: i64, v: i64, w: i64, z: i64| {
                        let (u, v, w, z) =
                            (i128::from(u), i128::from(v), i128::from(w), i128::from(z));
                        (s * s * s * u
                            + 3 * s * s * t * v
                            + 3 * s * t * t * w
                            + t * t * t * z
                            + den / 2)
                            .div_euclid(den) as i64
                    };
                    f(Ev::Line(
                        (q(a.0, b.0, c.0, e.0), q(a.1, b.1, c.1, e.1)),
                        i < cubic_steps,
                    ))?;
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
    pub(crate) fn new() -> Self {
        Self { list: Store::new() }
    }

    /// Empties it, keeping its room (to be filled again in place: an outline is too big to make for every path).
    pub(crate) fn clear(&mut self) {
        self.list.clear();
    }

    /// Moves every point by `f` (units of [`SUB`]).
    #[cfg(feature = "alloc")]
    pub(crate) fn map(&mut self, f: impl Fn((i64, i64)) -> (i64, i64)) {
        for e in self.list.as_mut_slice() {
            let (a, b) = (
                f((i64::from(e.ax), i64::from(e.ay))),
                f((i64::from(e.bx), i64::from(e.by))),
            );
            *e = Seg {
                ax: clamp32(a.0),
                ay: clamp32(a.1),
                bx: clamp32(b.0),
                by: clamp32(b.1),
            };
        }
    }

    /// Whether it holds no edge.
    pub(crate) fn is_empty(&self) -> bool {
        self.segs().is_empty()
    }

    /// Whether every edge fits in the supplied pixel bounds, for caching a complete GPU path.
    #[cfg(feature = "gpu")]
    pub(crate) fn within(&self, (x0, y0, x1, y1): (i64, i64, i64, i64)) -> bool {
        let x = (x0 * SUB)..=(x1 * SUB);
        let y = (y0 * SUB)..=(y1 * SUB);
        self.segs().iter().all(|e| {
            x.contains(&i64::from(e.ax))
                && x.contains(&i64::from(e.bx))
                && y.contains(&i64::from(e.ay))
                && y.contains(&i64::from(e.by))
        })
    }

    /// Number of nonzero segments in the flattened fill or stroke outline.
    #[cfg(feature = "gpu-profile")]
    pub(crate) fn segment_count(&self) -> usize {
        self.segs().len()
    }

    /// Its edges.
    fn segs(&self) -> &[Seg] {
        self.list.as_slice()
    }

    fn edge(&mut self, a: P, b: P) -> Result<(), TooComplex> {
        if a == b {
            return Ok(());
        }
        let seg = Seg {
            ax: clamp32(a.0),
            ay: clamp32(a.1),
            bx: clamp32(b.0),
            by: clamp32(b.1),
        };
        self.list.push(seg)
    }

    /// The outline of filling `path` moved by `(tx, ty)` pixels: every sub-path closed.
    #[cfg(any(not(feature = "alloc"), test))]
    pub(crate) fn fill(path: &[PathCmd], t: (i64, i64)) -> Result<Self, TooComplex> {
        let mut o = Self::new();
        o.fill_in(path, t)?;
        Ok(o)
    }

    /// [`fill`](Self::fill) into this outline, in place of what it held.
    pub(crate) fn fill_in(&mut self, path: &[PathCmd], t: (i64, i64)) -> Result<(), TooComplex> {
        let p = || path.iter().copied();
        #[cfg(feature = "alloc")]
        return self.fill_with(p(), t, ADAPTIVE, SUB);
        #[cfg(not(feature = "alloc"))]
        self.fill_with(p(), t, FINE, SUB)
            .or_else(|_| self.fill_with(p(), t, COARSE, SUB))
    }

    /// The outline of filling `path`, whose points are already in units of [`SUB`] and placed.
    #[cfg(any(feature = "text", test))]
    pub(crate) fn fill_units(path: &[PathCmd]) -> Result<Self, TooComplex> {
        let mut o = Self::new();
        o.fill_units_in(path)?;
        Ok(o)
    }

    /// Fills an existing outline from points already in subpixel units.
    pub(crate) fn fill_units_in(&mut self, path: &[PathCmd]) -> Result<(), TooComplex> {
        let p = || path.iter().copied();
        #[cfg(feature = "alloc")]
        return self.fill_with(p(), (0, 0), ADAPTIVE, 1);
        #[cfg(not(feature = "alloc"))]
        self.fill_with(p(), (0, 0), FINE, 1)
            .or_else(|_| self.fill_with(p(), (0, 0), COARSE, 1))
    }

    /// The outline of filling a path of an icon: its points are in 1/16 px, moved by `t` (1/16 px), curves cut into
    /// `steps` pieces, or fewer when that is too many edges.
    #[cfg(feature = "icons")]
    pub(crate) fn fill_icon(
        path: impl Iterator<Item = PathCmd> + Clone,
        t: (i64, i64),
        steps: (i64, i64),
    ) -> Result<Self, TooComplex> {
        let mut o = Self::new();
        o.fill_with(path.clone(), t, steps, ICON)
            .or_else(|_| o.fill_with(path.clone(), t, COARSE, ICON))
            .or_else(|_| o.fill_with(path, t, COARSEST, ICON))?;
        Ok(o)
    }

    fn fill_with(
        &mut self,
        path: impl Iterator<Item = PathCmd>,
        t: (i64, i64),
        steps: (i64, i64),
        unit: i64,
    ) -> Result<(), TooComplex> {
        self.clear();
        let o = self;
        let (mut start, mut cur, mut open) = ((0, 0), (0, 0), false);
        walk(path, t, 0, steps, unit, &mut |ev| {
            match ev {
                Ev::Move(p) => {
                    if open {
                        o.edge(cur, start)?;
                    }
                    (start, cur, open) = (p, p, true);
                }
                Ev::Line(p, _) => {
                    o.edge(cur, p)?;
                    cur = p;
                }
                Ev::Begin(_) => {}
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
        Ok(())
    }

    /// The outline of stroking `path` `width` px wide, moved by `(tx, ty)` pixels, through pixel centres (as Vello
    /// does): miter joins, round caps.
    #[cfg(any(not(feature = "alloc"), test))]
    pub(crate) fn stroke(path: &[PathCmd], width: u32, t: (i64, i64)) -> Result<Self, TooComplex> {
        let mut o = Self::new();
        o.stroke_in(path, width, t)?;
        Ok(o)
    }

    /// [`stroke`](Self::stroke) into this outline, in place of what it held.
    pub(crate) fn stroke_in(
        &mut self,
        path: &[PathCmd],
        width: u32,
        t: (i64, i64),
    ) -> Result<(), TooComplex> {
        let p = || path.iter().copied();
        let hw = i64::from(width) * SUB / 2;
        let at = Place {
            t,
            shift: SUB / 2,
            unit: SUB,
        };
        #[cfg(feature = "alloc")]
        return self.stroke_with(p(), hw, at, ADAPTIVE, false, None);
        #[cfg(not(feature = "alloc"))]
        self.stroke_with(p(), hw, at, (10, 14), false, None)
            .or_else(|_| self.stroke_with(p(), hw, at, COARSE, false, None))
    }

    /// Builds a styled, solid stroke into the retained outline.
    pub(crate) fn stroke_style_in(
        &mut self,
        path: &[PathCmd],
        style: &StrokeStyle<'_>,
        t: (i64, i64),
    ) -> Result<(), TooComplex> {
        let p = || path.iter().copied();
        let hw = i64::from(style.width) * SUB / 2;
        let at = Place {
            t,
            shift: SUB / 2,
            unit: SUB,
        };
        #[cfg(feature = "alloc")]
        return self.styled_with(p(), hw, at, ADAPTIVE, style);
        #[cfg(not(feature = "alloc"))]
        self.styled_with(p(), hw, at, (10, 14), style)
            .or_else(|_| self.styled_with(p(), hw, at, COARSE, style))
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
            unit: ICON,
        };
        let hw = width * ICON / 2;
        let mut o = Self::new();
        o.stroke_with(path.clone(), hw, at, steps, true, None)
            .or_else(|_| o.stroke_with(path, hw, at, COARSE, true, None))?;
        Ok(o)
    }

    /// A single, non-overlapping boundary around two crossing orthogonal icon strokes.
    /// Points and origin are in sixteenths of a pixel; caps use the ordinary stroker.
    /// `None` rejects degenerate geometry, clipped internal coordinates, and an outline
    /// too large for the fixed raster row stores, before any pixels have been painted.
    #[cfg(feature = "icons")]
    pub(crate) fn cross_icon(
        h0: Point,
        h1: Point,
        v0: Point,
        v1: Point,
        width: i64,
        origin: (i64, i64),
    ) -> Option<Self> {
        let point = |p: Point| {
            (
                (i64::from(p.x) + origin.0) * ICON,
                (i64::from(p.y) + origin.1) * ICON,
            )
        };
        let (h0, h1, v0, v1) = (point(h0), point(h1), point(v0), point(v1));
        let hw = width * ICON / 2;
        let (lx, rx, cy, cx, ty, by) = (h0.0, h1.0, h0.1, v0.0, v0.1, v1.1);
        if hw <= 0
            || h1.1 != cy
            || v1.0 != cx
            || lx >= cx - hw
            || rx <= cx + hw
            || ty >= cy - hw
            || by <= cy + hw
            || [
                lx - hw,
                rx + hw,
                cx - hw,
                cx + hw,
                cy - hw,
                cy + hw,
                ty - hw,
                by + hw,
            ]
            .into_iter()
            .any(|v| i32::try_from(v).is_err())
        {
            return None;
        }
        let mut o = Self::new();
        let mut s = Stroker::new(&mut o, hw, true, None);
        // Follow the outer boundary in the same orientation as the ordinary stroke.
        s.o.edge((lx, cy + hw), (cx - hw, cy + hw)).ok()?;
        s.o.edge((cx - hw, cy + hw), (cx - hw, by)).ok()?;
        s.cap((cx, by), (-hw, 0), true).ok()?;
        s.o.edge((cx + hw, by), (cx + hw, cy + hw)).ok()?;
        s.o.edge((cx + hw, cy + hw), (rx, cy + hw)).ok()?;
        s.cap((rx, cy), (0, hw), true).ok()?;
        s.o.edge((rx, cy - hw), (cx + hw, cy - hw)).ok()?;
        s.o.edge((cx + hw, cy - hw), (cx + hw, ty)).ok()?;
        s.cap((cx, ty), (-hw, 0), false).ok()?;
        s.o.edge((cx - hw, ty), (cx - hw, cy - hw)).ok()?;
        s.o.edge((cx - hw, cy - hw), (lx, cy - hw)).ok()?;
        s.cap((lx, cy), (0, hw), false).ok()?;
        // Raster rows use the same fixed capacity as the outline. Reject spills so
        // order and active rows cannot become TooComplex after emitting pixels.
        if o.segs().len() > MAX_EDGES {
            return None;
        }
        Some(o)
    }

    fn styled_with(
        &mut self,
        path: impl Iterator<Item = PathCmd>,
        hw: i64,
        at: Place,
        steps: (i64, i64),
        style: &StrokeStyle<'_>,
    ) -> Result<(), TooComplex> {
        if style.is_solid() {
            return self.stroke_with(path, hw, at, steps, false, Some((style.cap, style.join)));
        }
        self.clear();
        if style.dash.len().is_multiple_of(2)
            && style
                .dash
                .as_chunks::<2>()
                .0
                .iter()
                .all(|pair| pair[0] == 0)
        {
            return Ok(());
        }
        let mut s = Stroker::new(self, hw, false, Some((style.cap, style.join)));
        let mut dash = DashStroke::new(&mut s, style.dash, style.phase)?;
        walk(path, at.t, at.shift, steps, at.unit, &mut |event| {
            dash.event(event)
        })?;
        dash.end(false)
    }

    fn stroke_with(
        &mut self,
        path: impl Iterator<Item = PathCmd>,
        hw: i64,
        at: Place,
        steps: (i64, i64),
        round: bool,
        style: Option<(StrokeCap, StrokeJoin)>,
    ) -> Result<(), TooComplex> {
        self.clear();
        let mut s = Stroker::new(self, hw, round, style);
        walk(path, at.t, at.shift, steps, at.unit, &mut |ev| match ev {
            Ev::Move(p) => {
                s.finish()?;
                (s.start, s.prev) = (p, p);
                (s.first, s.last, s.closed) = (None, None, false);
                s.dot = false;
                Ok(())
            }
            Ev::Line(p, inner) => s.line(p, inner),
            Ev::Begin(d) => {
                s.begin = s.heading(d);
                Ok(())
            }
            Ev::Close => s.close(),
        })?;
        s.finish()?;
        Ok(())
    }
}

/// Where a path lands: moved by `t`, shifted by `shift` (units of [`SUB`]), at `unit` of those to its unit.
#[derive(Clone, Copy)]
struct Place {
    t: (i64, i64),
    shift: i64,
    unit: i64,
}

struct Stroker<'o> {
    o: &'o mut Outline,
    /// Round joins (an icon's), else mitred ones up to Vello's limit.
    round: bool,
    /// User-selected end and corner geometry; `None` keeps legacy and icon behavior.
    style: Option<(StrokeCap, StrokeJoin)>,
    /// The sub-path so far went nowhere (a dot: `M12 20h.01`), which a round cap still draws.
    dot: bool,
    /// Half the width, in units of [`SUB`].
    hw: i64,
    start: P,
    prev: P,
    /// `prev` is inside a curve: the turn there is the curve's, smooth.
    inner: bool,
    /// The normal of the true tangent where a curve just began, for the join or cap before its first piece.
    begin: Option<P>,
    /// The left normals (length `hw`) the sub-path starts with and goes on with now.
    first: Option<P>,
    last: Option<P>,
    closed: bool,
}

/// A repeating pattern in subpixel units. Odd-length arrays repeat twice, flipping on/off the second time.
struct DashPattern<'a> {
    values: &'a [u32],
    count: usize,
    index: usize,
    left: u64,
    phase: u32,
}

impl<'a> DashPattern<'a> {
    fn new(values: &'a [u32], phase: u32) -> Result<Self, TooComplex> {
        let count = if values.len().is_multiple_of(2) {
            values.len()
        } else {
            values.len() * 2
        };
        let mut p = Self {
            values,
            count,
            index: 0,
            left: 0,
            phase,
        };
        p.reset()?;
        Ok(p)
    }

    fn length(&self) -> u64 {
        u64::from(self.values[self.index % self.values.len()]) * SUB as u64
    }

    fn on(&self) -> bool {
        self.index.is_multiple_of(2)
    }

    fn phase_in_period(&self, period: u128) -> u128 {
        (u128::from(self.phase) * SUB as u128) % period
    }

    fn next(&mut self) -> Result<(), TooComplex> {
        for _ in 0..self.count {
            self.index = (self.index + 1) % self.count;
            self.left = self.length();
            if self.left != 0 {
                return Ok(());
            }
        }
        Err(TooComplex)
    }

    fn reset(&mut self) -> Result<(), TooComplex> {
        let sum: u128 = self
            .values
            .iter()
            .map(|&v| u128::from(v) * SUB as u128)
            .sum();
        let period = if self.values.len().is_multiple_of(2) {
            sum
        } else {
            sum * 2
        };
        if period == 0 {
            return Err(TooComplex);
        }
        let mut phase = self.phase_in_period(period);
        self.index = 0;
        self.left = self.length();
        // A phase smaller than one period reaches its containing entry in at most one cycle.
        for _ in 0..self.count {
            if self.left != 0 && phase < u128::from(self.left) {
                self.left -= phase as u64;
                return Ok(());
            }
            phase = phase.saturating_sub(u128::from(self.left));
            self.next()?;
        }
        Err(TooComplex)
    }
}

/// One outline for all dashes: defer the first cap until a closed subpath's seam is known.
struct DashStroke<'s, 'o, 'a> {
    s: &'s mut Stroker<'o>,
    pattern: DashPattern<'a>,
    cur: P,
    start: P,
    open: bool,
    initial_on: bool,
    first_dash: bool,
    first_normal: Option<P>,
    /// A finite budget, like the renderer's legacy dashed-path helper.
    remaining: u32,
}

impl<'s, 'o, 'a> DashStroke<'s, 'o, 'a> {
    fn new(s: &'s mut Stroker<'o>, values: &'a [u32], phase: u32) -> Result<Self, TooComplex> {
        Ok(Self {
            s,
            pattern: DashPattern::new(values, phase)?,
            cur: (0, 0),
            start: (0, 0),
            open: false,
            initial_on: false,
            first_dash: false,
            first_normal: None,
            remaining: 4096,
        })
    }

    fn start_dash(&mut self, p: P) {
        self.s.start = p;
        self.s.prev = p;
        self.s.first = None;
        self.s.last = None;
        self.s.begin = None;
        self.s.inner = false;
        self.s.closed = false;
        self.s.dot = false;
    }

    fn begin(&mut self, p: P) -> Result<(), TooComplex> {
        self.end(false)?;
        self.pattern.reset()?;
        self.cur = p;
        self.start = p;
        self.open = true;
        self.initial_on = self.pattern.on();
        self.first_dash = self.initial_on;
        self.first_normal = None;
        if self.initial_on {
            self.start_dash(p);
        }
        Ok(())
    }

    /// Ends a dash, optionally deferring the starting cap for a possible closed seam.
    fn finish_dash(&mut self, end_cap: bool) -> Result<(), TooComplex> {
        if self.s.first.is_none() {
            if end_cap {
                self.s.finish()?;
            }
            return Ok(());
        }
        if let Some(first) = self.s.first.take() {
            if self.first_dash && self.initial_on {
                self.first_normal = Some(first);
            } else {
                self.s.cap(self.s.start, first, false)?;
            }
        }
        if let Some(last) = self.s.last.take()
            && end_cap
        {
            self.s.cap(self.s.prev, last, true)?;
        }
        self.s.begin = None;
        self.first_dash = false;
        Ok(())
    }

    fn line(&mut self, p: P, inner: bool) -> Result<(), TooComplex> {
        let a = self.cur;
        let dx = i128::from(p.0 - a.0);
        let dy = i128::from(p.1 - a.1);
        let length = isqrt((dx * dx + dy * dy) as u128) as u64;
        if length == 0 {
            if self.pattern.on() {
                self.s.line(p, inner)?;
            }
            self.cur = p;
            return Ok(());
        }
        let mut at = 0;
        while at < length {
            if self.pattern.left == 0 {
                if self.remaining == 0 {
                    return Err(TooComplex);
                }
                self.remaining -= 1;
                let before = self.pattern.on();
                self.pattern.next()?;
                if before && !self.pattern.on() {
                    self.finish_dash(true)?;
                } else if !before && self.pattern.on() {
                    self.first_dash = false;
                    // While in a gap the stroker does not advance, so interpolate the gap's current endpoint.
                    let coord = |v: i64, d: i128| {
                        v + ((2 * d * i128::from(at) + i128::from(length))
                            .div_euclid(2 * i128::from(length))) as i64
                    };
                    let q = (coord(a.0, dx), coord(a.1, dy));
                    self.start_dash(q);
                }
            }
            let step = self.pattern.left.min(length - at);
            if step == 0 {
                return Err(TooComplex);
            }
            at += step;
            self.pattern.left -= step;
            let q = if at == length {
                p
            } else {
                let coord = |v: i64, d: i128| {
                    v + ((2 * d * i128::from(at) + i128::from(length))
                        .div_euclid(2 * i128::from(length))) as i64
                };
                (coord(a.0, dx), coord(a.1, dy))
            };
            if self.pattern.on() {
                self.s.line(q, inner)?;
            }
        }
        self.cur = p;
        Ok(())
    }

    fn end(&mut self, closed: bool) -> Result<(), TooComplex> {
        if !self.open {
            return Ok(());
        }
        if self.pattern.on() {
            if closed && self.initial_on && self.first_dash {
                self.s.close()?;
            } else if closed
                && self.initial_on
                && self.first_normal.is_some()
                && self.s.last.is_some()
            {
                let first = self.first_normal.take().unwrap_or((0, 0));
                let last = self.s.last.unwrap_or((0, 0));
                self.finish_dash(false)?;
                let kind = if self.s.style.is_some_and(|s| s.1 == StrokeJoin::Round) {
                    Turn::Round
                } else {
                    Turn::Corner
                };
                self.s.turn(self.start, last, first, kind)?;
            } else {
                self.finish_dash(true)?;
            }
        }
        if let Some(first) = self.first_normal.take() {
            self.s.cap(self.start, first, false)?;
        }
        self.open = false;
        Ok(())
    }

    fn event(&mut self, event: Ev) -> Result<(), TooComplex> {
        match event {
            Ev::Move(p) => self.begin(p),
            Ev::Line(p, inner) => self.line(p, inner),
            Ev::Begin(d) => {
                if self.pattern.on() {
                    self.s.begin = self.s.heading(d);
                }
                Ok(())
            }
            Ev::Close => {
                self.line(self.start, false)?;
                self.end(true)
            }
        }
    }
}

/// The sine and cosine (x1024) of -90 to 90 degrees in steps of 3.75: a half circle, taken a [stride](Stroker::stride)
/// at a time (1, 2, 4 or 8 steps).
const ARC: [(i64, i64); 49] = ARC_TABLE;

/// The strides an arc may take through [`ARC`], finest first: 3.75, 7.5, 15 and 30 degrees.
const ARC_STRIDES: [usize; 4] = [1, 2, 4, 8];

/// How a turn of the stroke is drawn on its outer side.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// A corner of the path: mitred up to Vello's limit, else bevelled.
    Corner,
    /// Round: a corner of an icon, or a turn inside a curve.
    Round,
}

const fn cross(a: P, b: P) -> i128 {
    a.0 as i128 * b.1 as i128 - a.1 as i128 * b.0 as i128
}

const fn dot(a: P, b: P) -> i128 {
    a.0 as i128 * b.0 as i128 + a.1 as i128 * b.1 as i128
}

const fn add(a: P, b: P) -> P {
    (a.0 + b.0, a.1 + b.1)
}

const fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}

/// The offsets of one side of a turn, from the first normal to the last: a few points, kept without a heap.
struct Offsets {
    v: [P; 52],
    n: usize,
}

impl Offsets {
    const fn new() -> Self {
        Self {
            v: [(0, 0); 52],
            n: 0,
        }
    }

    fn push(&mut self, p: P) {
        if let Some(slot) = self.v.get_mut(self.n) {
            *slot = p;
            self.n += 1;
        }
    }

    fn as_slice(&self) -> &[P] {
        &self.v[..self.n]
    }
}

impl<'o> Stroker<'o> {
    fn new(
        o: &'o mut Outline,
        hw: i64,
        round: bool,
        style: Option<(StrokeCap, StrokeJoin)>,
    ) -> Self {
        Self {
            o,
            hw,
            round,
            style,
            dot: false,
            start: (0, 0),
            prev: (0, 0),
            inner: false,
            begin: None,
            first: None,
            last: None,
            closed: false,
        }
    }

    /// The left normal of `a -> b`, of length `hw`.
    fn normal(&self, a: P, b: P) -> P {
        let (dx, dy) = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
        let len = isqrt((dx * dx + dy * dy) as u128) as i128;
        let hw = i128::from(self.hw);
        let round = |n: i128| (2 * n + len).div_euclid(2 * len);
        (round(-dy * hw) as i64, round(dx * hw) as i64)
    }

    /// The left normal, of length `hw`, of the direction `d` (none for no direction).
    fn heading(&self, d: P) -> Option<P> {
        (d != (0, 0)).then(|| self.normal((0, 0), d))
    }

    /// The stroke's sides along `a -> b`: the left one forward, the right one back, so that with the joins and caps they
    /// make one ring round the stroke, wound one way, and no piece lies over another (an area filler adds up what
    /// overlaps).
    fn line(&mut self, p: P, inner: bool) -> Result<(), TooComplex> {
        if p == self.prev || self.closed {
            self.dot |= self.first.is_none() && !self.closed;
            return Ok(());
        }
        let (a, b) = (self.prev, p);
        let n = self.normal(a, b);
        // A curve's first piece: the join (or cap) goes by the curve's tangent, and a smooth turn from it to the piece.
        let to = self.begin.take().unwrap_or(n);
        match self.last {
            Some(prev) => {
                let kind = if self.inner
                    || self.round
                    || self.style.is_some_and(|s| s.1 == StrokeJoin::Round)
                {
                    Turn::Round
                } else {
                    Turn::Corner
                };
                self.turn(a, prev, to, kind)?;
            }
            None => self.first = Some(to),
        }
        if to != n {
            self.turn(a, to, n, Turn::Round)?;
        }
        self.o.edge(add(a, n), add(b, n))?;
        self.o.edge(sub(b, n), sub(a, n))?;
        self.last = Some(n);
        self.prev = b;
        self.inner = inner;
        Ok(())
    }

    /// Joins the sides at `p` where the normal turns from `n0` to `n1`: on the outer side the corner (a miter, a bevel or
    /// an arc), on the inner side straight across from one side to the other. (Through `p`, as kurbo goes, adds the
    /// triangle between the inner sides once more where they cross, which overfills every tight bend: measured against
    /// the true stroke in `tests/vello_oracle.rs`.)
    fn turn(&mut self, p: P, n0: P, n1: P, kind: Turn) -> Result<(), TooComplex> {
        if n0 == n1 {
            return Ok(());
        }
        let (c, d) = (cross(n0, n1), dot(n0, n1));
        let mut out = Offsets::new();
        out.push(n0);
        let hw2 = i128::from(self.hw) * i128::from(self.hw);
        if c == 0 {
            // Straight back: round round the end it came to, on the left, for a round join; a corner's miter is past
            // any limit there and its bevel is nothing, which leaves the end square, as Vello draws it.
            if kind == Turn::Round {
                let ahead = (n0.1, -n0.0);
                self.arc(&mut out, n0, ahead, -1);
                out.push(ahead);
                self.arc(&mut out, ahead, n1, -1);
            }
        } else {
            match kind {
                Turn::Round => self.arc(&mut out, n0, n1, if c > 0 { 1 } else { -1 }),
                Turn::Corner => {
                    // 1000 * cos of the turn.
                    let cos = (d * 1000 / hw2.max(1)) as i64;
                    let den = hw2 + d;
                    let miter = match self.style.map(|s| s.1) {
                        None => (MITER_COS..GENTLE).contains(&cos),
                        Some(StrokeJoin::Miter { limit }) => {
                            2 * hw2 * 1_000_000 <= den * i128::from(limit) * i128::from(limit)
                        }
                        _ => false,
                    };
                    // Both miter tests imply a positive denominator; zero normals returned above.
                    if miter {
                        // The miter tip: (n0 + n1) hw^2 / (hw^2 + n0.n1).
                        out.push((
                            (i128::from(n0.0 + n1.0) * hw2 / den) as i64,
                            (i128::from(n0.1 + n1.1) * hw2 / den) as i64,
                        ));
                    }
                }
            }
        }
        out.push(n1);
        let v = out.as_slice();
        // Turning toward the left normal (`c > 0`) puts the left side inside the turn; straight back, the round end is
        // drawn on the left.
        let left_outer = c <= 0;
        if left_outer {
            for w in v.windows(2) {
                self.o.edge(add(p, w[0]), add(p, w[1]))?;
            }
            self.o.edge(sub(p, n1), sub(p, n0))?;
        } else {
            self.o.edge(add(p, n0), add(p, n1))?;
            for w in v.windows(2).rev() {
                self.o.edge(sub(p, w[1]), sub(p, w[0]))?;
            }
        }
        Ok(())
    }

    /// How many of [`ARC`]'s steps an arc of radius `hw` takes at once: the fewer sides it gets, the farther they stray
    /// from the circle, `hw (1 - cos(step / 2))`, which is kept within [`TOLERANCE`].
    fn stride(&self) -> usize {
        #[cfg(not(feature = "alloc"))]
        return ARC_STRIDES[ARC_STRIDES.len() - 1];
        #[cfg(feature = "alloc")]
        {
            // 1 - cos(half a step) for each stride, in 1/1000000.
            const SAG: [i64; 4] = [535, 2141, 8555, 34074];
            // The coarsest whose sides stay within the tolerance.
            ARC_STRIDES
                .iter()
                .zip(SAG)
                .rev()
                .find(|&(_, sag)| self.hw * sag <= TOLERANCE * 1_000_000)
                .map_or(1, |(&stride, _)| stride)
        }
    }

    /// The offsets strictly between `from` and `to` (both of length `hw`, less than a half turn apart) on an arc turning
    /// `dir` (1 toward the left normal, -1 the other way), a stride at a time.
    fn arc(&self, out: &mut Offsets, from: P, to: P, dir: i64) {
        let (sin, cos) = ARC[24 + self.stride()];
        let mut cur = from;
        for _ in 0..48 {
            let r = |v: i64| (v + 512).div_euclid(1024);
            let next = (
                r(cur.0 * cos - dir * cur.1 * sin),
                r(dir * cur.0 * sin + cur.1 * cos),
            );
            // Reached or passed `to`: the rest is the last side.
            if cross(next, to) * i128::from(dir) <= 0 {
                break;
            }
            out.push(next);
            cur = next;
        }
    }

    /// The round end at `p` from the side `-n` round to `n` (ahead of `p` when `ahead`): a half circle.
    fn cap(&mut self, p: P, n: P, ahead: bool) -> Result<(), TooComplex> {
        // Ahead is the direction (n.y, -n.x); the arc goes from -n through it to n, or from n through it to -n.
        let d = (n.1, -n.0);
        let (from, mid, to) = if ahead {
            (n, d, (-n.0, -n.1))
        } else {
            ((-n.0, -n.1), (-d.0, -d.1), n)
        };
        if let Some((cap, _)) = self.style {
            if cap == StrokeCap::Butt {
                return self.o.edge(add(p, from), add(p, to));
            }
            if cap == StrokeCap::Square {
                self.o.edge(add(p, from), add(add(p, from), mid))?;
                self.o.edge(add(add(p, from), mid), add(add(p, to), mid))?;
                return self.o.edge(add(add(p, to), mid), add(p, to));
            }
        }
        let dir = if cross(from, mid) > 0 { 1 } else { -1 };
        let mut out = Offsets::new();
        out.push(from);
        self.arc(&mut out, from, mid, dir);
        out.push(mid);
        self.arc(&mut out, mid, to, dir);
        out.push(to);
        for w in out.as_slice().windows(2) {
            self.o.edge(add(p, w[0]), add(p, w[1]))?;
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), TooComplex> {
        if self.last.is_some() {
            self.line(self.start, false)?;
            if let (Some(a), Some(b)) = (self.last, self.first) {
                let kind = if self.round || self.style.is_some_and(|s| s.1 == StrokeJoin::Round) {
                    Turn::Round
                } else {
                    Turn::Corner
                };
                self.turn(self.start, a, b, kind)?;
            }
        }
        self.closed = true;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), TooComplex> {
        if self.closed {
            return Ok(());
        }
        if self.dot
            && self.first.is_none()
            && (self.round || self.style.is_some_and(|s| s.0 != StrokeCap::Butt))
        {
            // A dot: both ends of a stroke of no length, a disc.
            let n = (0, self.hw);
            self.cap(self.start, n, true)?;
            self.cap(self.start, n, false)?;
        }
        self.dot = false;
        if let (Some(f), Some(l)) = (self.first, self.last) {
            self.cap(self.start, f, false)?;
            self.cap(self.prev, l, true)?;
        }
        (self.first, self.last) = (None, None);
        Ok(())
    }
}

/// The table behind [`ARC`].
const ARC_TABLE: [(i64, i64); 49] = [
    (-1024, 0),
    (-1022, 67),
    (-1015, 134),
    (-1004, 200),
    (-989, 265),
    (-970, 329),
    (-946, 392),
    (-918, 453),
    (-887, 512),
    (-851, 569),
    (-812, 623),
    (-770, 675),
    (-724, 724),
    (-675, 770),
    (-623, 812),
    (-569, 851),
    (-512, 887),
    (-453, 918),
    (-392, 946),
    (-329, 970),
    (-265, 989),
    (-200, 1004),
    (-134, 1015),
    (-67, 1022),
    (0, 1024),
    (67, 1022),
    (134, 1015),
    (200, 1004),
    (265, 989),
    (329, 970),
    (392, 946),
    (453, 918),
    (512, 887),
    (569, 851),
    (623, 812),
    (675, 770),
    (724, 724),
    (770, 675),
    (812, 623),
    (851, 569),
    (887, 512),
    (918, 453),
    (946, 392),
    (970, 329),
    (989, 265),
    (1004, 200),
    (1015, 134),
    (1022, 67),
    (1024, 0),
];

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

/// What a pixel covered wholly comes to.
const FULL: u8 = 255;

/// Units of a pixel the filler works in: 1/256 px, the outline's own, so a point of it is exact and a crossing of a
/// pixel's side is within 1/512 px.
const FX: i64 = 256;
/// The doubled area of a whole pixel at a winding of one, in filler units.
const ONE: i64 = 2 * FX * FX;
const _: () = assert!(ONE == 1 << 17);

/// The runs of one chunk of a row as its stretches of one alpha come: like stretches next to each other are one, a
/// long one of whole or of empty pixels is a length or nothing, the rest is gathered into a run of alphas.
struct Gather {
    c0: i64,
    y: i64,
    /// The alphas gathered so far: `buf[start..end]`, from column `start`.
    start: usize,
    end: usize,
    /// The stretch not yet placed: from, length and alpha.
    pending: (usize, usize, u8),
}

impl Gather {
    fn stretch(
        &mut self,
        at: usize,
        n: usize,
        v: u8,
        buf: &mut [u8; CHUNK],
        emit: &mut impl FnMut(i64, i64, Run<'_>),
    ) {
        if n == 0 {
            return;
        }
        let (ps, pn, pv) = self.pending;
        if pn > 0 && pv == v && ps + pn == at {
            self.pending.1 += n;
            return;
        }
        self.place(buf, emit);
        self.pending = (at, n, v);
    }

    /// Places the pending stretch.
    fn place(&mut self, buf: &mut [u8; CHUNK], emit: &mut impl FnMut(i64, i64, Run<'_>)) {
        let (at, n, v) = self.pending;
        self.pending.1 = 0;
        if n == 0 {
            return;
        }
        if (v == 0 || v == FULL) && n >= MIN_STRIP {
            self.flush(buf, emit);
            if v == FULL {
                emit(self.y, self.c0 + at as i64, Run::Solid(n));
            }
            (self.start, self.end) = (at + n, at + n);
        } else if v == 0 && self.end == self.start {
            // Empty before anything is gathered: nothing to keep.
            (self.start, self.end) = (at + n, at + n);
        } else {
            buf[at..at + n].fill(v);
            self.end = at + n;
        }
    }

    /// Emits what is gathered, without the empty pixels at its end.
    fn flush(&mut self, buf: &[u8; CHUNK], emit: &mut impl FnMut(i64, i64, Run<'_>)) {
        while self.end > self.start && buf[self.end - 1] == 0 {
            self.end -= 1;
        }
        if self.end > self.start {
            emit(
                self.y,
                self.c0 + self.start as i64,
                Run::Edge(&buf[self.start..self.end]),
            );
        }
        self.start = self.end;
    }

    fn finish(&mut self, buf: &mut [u8; CHUNK], emit: &mut impl FnMut(i64, i64, Run<'_>)) {
        self.place(buf, emit);
        self.flush(buf, emit);
    }
}

/// `u` where the line from `(au, av)` to `(bu, bv)` is at `v == at` (`av != bv`), rounded to the nearest unit. In
/// `i128`, so the product of two differences anywhere in `i64` does not overflow.
fn along(au: i64, av: i64, bu: i64, bv: i64, at: i64) -> i64 {
    // The common case in `i64`, which is several times faster than dividing in `i128`.
    if let Some(num) = (at - av).checked_mul(bu - au)
        && let Some(two) = num.checked_mul(2)
    {
        let (num, den) = if bv > av {
            (two, bv - av)
        } else {
            (-two, av - bv)
        };
        if let Some(top) = num.checked_add(den) {
            return au + top.div_euclid(2 * den);
        }
    }
    let (mut num, mut den) = (
        i128::from(at - av) * i128::from(bu - au),
        i128::from(bv - av),
    );
    if den < 0 {
        (num, den) = (-num, -den);
    }
    let step = (2 * num + den).div_euclid(2 * den);
    (i128::from(au) + step).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

/// The cells of one chunk of a pixel row: for each pixel the winding its edges add (`cover`, in filler units of height)
/// and twice the area they leave to their right inside it (`area`), as FreeType's and Vello's rasterisers keep them; and
/// the winding of the edges left of the chunk (`carry`), which reaches every pixel of it.
struct Cells {
    cover: [i32; CHUNK],
    area: [i32; CHUNK],
    /// The cells an edge touched, in the order touched, and which they are: the rest of the row lies between them, one
    /// coverage from one to the next.
    touched: [u16; CHUNK],
    count: usize,
    marked: [bool; CHUNK],
    carry: i64,
    /// The first column, and how many there are.
    c0: i64,
    len: usize,
}

impl Cells {
    /// A piece of edge inside column `k` from `fa` to `fb` across it (0 to [`FX`]), `dy` high.
    fn piece(&mut self, k: i64, fa: i64, fb: i64, dy: i64) {
        let i = k - self.c0;
        if i < 0 {
            self.carry += dy;
        } else if (i as usize) < self.len {
            let i = i as usize;
            if !self.marked[i] {
                self.marked[i] = true;
                self.touched[self.count] = i as u16;
                self.count += 1;
            }
            self.cover[i] = self.cover[i].saturating_add(dy as i32);
            self.area[i] = self.area[i].saturating_add((dy * (fa + fb)) as i32);
        }
    }

    /// An edge from `(x0, y0)` to `(x1, y1)` within the row (filler units, `y` from the row's top, 0 to [`FX`]).
    fn line(&mut self, (mut x0, mut y0): (i64, i64), (mut x1, mut y1): (i64, i64), slope: Slope) {
        if y0 == y1 {
            return;
        }
        let (lo, hi) = (self.c0 * FX, (self.c0 + self.len as i64) * FX);
        // What lies left of the chunk only adds to the carry, what lies right of it adds nothing: the walk below stays
        // inside the chunk, however far the edge reaches.
        if x0.max(x1) <= lo {
            self.carry += y1 - y0;
            return;
        }
        if x0.min(x1) >= hi {
            return;
        }
        let (p, q) = ((x0, y0), (x1, y1));
        let (ylo, yhi) = (y0.min(y1), y0.max(y1));
        // `y` where the edge is at `at`: by the slope from the piece's start, kept within the piece.
        let cut = |at: i64| match slope.dydx {
            STEEP => along(p.1, p.0, q.1, q.0, at),
            m => (p.1 + fixed(at - p.0, m)).clamp(ylo, yhi),
        };
        if x0 < lo {
            let y = cut(lo);
            self.carry += y - y0;
            (x0, y0) = (lo, y);
        } else if x1 < lo {
            let y = cut(lo);
            self.carry += y1 - y;
            (x1, y1) = (lo, y);
        }
        if x0 > hi {
            (x0, y0) = (hi, cut(hi));
        } else if x1 > hi {
            (x1, y1) = (hi, cut(hi));
        }
        let (k0, k1) = (x0.div_euclid(FX), x1.div_euclid(FX));
        let (mut x, mut y) = (x0, y0);
        if k1 > k0 {
            for k in k0..k1 {
                let bx = (k + 1) * FX;
                let by = cut(bx);
                self.piece(k, x - k * FX, FX, by - y);
                (x, y) = (bx, by);
            }
        } else if k1 < k0 {
            for k in (k1 + 1..=k0).rev() {
                let bx = k * FX;
                let by = cut(bx);
                self.piece(k, x - k * FX, 0, by - y);
                (x, y) = (bx, by);
            }
        }
        self.piece(k1, x - k1 * FX, x1 - k1 * FX, y1 - y);
    }

    /// Starts a chunk of `len` columns from `c0`, with nothing in it.
    fn begin(&mut self, c0: i64, len: usize) {
        (self.carry, self.c0, self.len, self.count) = (0, c0, len, 0);
    }

    /// Emits the runs of row `y` of the chunk under `rule`, and leaves the cells empty. Only the cells an edge touched
    /// are worked out; between two of them every pixel has the same alpha, so a long stretch of whole or of empty
    /// pixels is a length or nothing, and the rest is gathered (in `buf`) into runs of alphas.
    fn sweep(
        &mut self,
        rule: Rule,
        buf: &mut [u8; CHUNK],
        y: i64,
        emit: &mut impl FnMut(i64, i64, Run<'_>),
    ) {
        let alpha = |w: i64| {
            let a = match rule {
                Rule::NonZero => w.abs().min(ONE),
                Rule::EvenOdd => {
                    let v = w.abs() % (2 * ONE);
                    if v > ONE { 2 * ONE - v } else { v }
                }
            };
            ((a * 255 + ONE / 2) >> 17) as u8
        };
        let mut out = Gather {
            c0: self.c0,
            y,
            start: 0,
            end: 0,
            pending: (0, 0, 0),
        };
        let touched = &mut self.touched[..self.count];
        // Many cells (a row crossed by many edges) are in no order: the library's sort for many (it needs no heap).
        if touched.len() > 24 {
            touched.sort_unstable();
        } else {
            insertion_sort(touched, |&t| i64::from(t));
        }
        let (mut acc, mut at) = (self.carry, 0usize);
        for &t in touched.iter() {
            let i = usize::from(t);
            out.stretch(at, i - at, alpha(2 * FX * acc), buf, emit);
            let cover = i64::from(self.cover[i]);
            out.stretch(
                i,
                1,
                alpha(2 * FX * (acc + cover) - i64::from(self.area[i])),
                buf,
                emit,
            );
            acc += cover;
            (self.cover[i], self.area[i], self.marked[i]) = (0, 0, false);
            at = i + 1;
        }
        out.stretch(at, self.len - at, alpha(2 * FX * acc), buf, emit);
        out.finish(buf, emit);
    }
}

/// Fills `outline` inside `[cx0, cx1) x [cy0, cy1)` (device pixels): calls `emit(y, x, run)` for each [`Run`] of pixels
/// with some coverage, from column `x` of row `y`. Nothing is emitted for what the outline does not cover.
///
/// Each pixel's coverage is the exact area the outline covers in it (to 1/512 px at a crossing), the winding summed as
/// signed area and then put through `rule` the way Vello does: under non-zero the area of the winding up to one, under
/// even-odd its distance from the nearest even winding.
///
/// # Errors
/// None today; kept for a filler with fixed storage.
#[cfg(any(feature = "text", test))]
pub(crate) fn rasterize(
    outline: &Outline,
    rule: Rule,
    bounds: (i64, i64, i64, i64),
    emit: impl FnMut(i64, i64, Run<'_>),
) -> Result<(), TooComplex> {
    let list = outline.segs();
    if list.is_empty() || bounds.2 <= bounds.0 || bounds.3 <= bounds.1 {
        return Ok(());
    }
    rasterize_in(&mut Rows::new(), outline, rule, bounds, emit)
}

/// The room [`rasterize`] works in: the edges in the order they begin and those a row reaches. Kept and given again
/// ([`rasterize_in`]), it is not made (zeroed) for every path.
pub(crate) struct Rows {
    order: Indices,
    active: Live,
}

impl Rows {
    pub(crate) fn new() -> Self {
        Self {
            order: Indices::new(),
            active: Live::new(),
        }
    }
}

/// An outline and the room to fill it, kept by a renderer with a heap and used again for every path.
#[cfg(feature = "alloc")]
pub(crate) struct Scratch {
    pub(crate) outline: Outline,
    pub(crate) rows: Rows,
}

#[cfg(feature = "alloc")]
impl core::fmt::Debug for Scratch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Scratch")
    }
}

#[cfg(feature = "alloc")]
impl Scratch {
    pub(crate) fn new() -> Self {
        Self {
            outline: Outline::new(),
            rows: Rows::new(),
        }
    }
}

// The A/B switch and row counts exist only in the library test binary. Thread-local
// state keeps parallel tests independent and never changes production rendering.
#[cfg(all(
    test,
    feature = "alloc",
    not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
))]
mod cache_test {
    extern crate std;
    use core::cell::Cell;

    std::thread_local! {
        static ENABLED: Cell<bool> = const { Cell::new(true) };
        // 34 is the overflow bucket; preserve exact counts at the 32/33 boundary.
        static ROWS: Cell<[usize; 35]> = const { Cell::new([0; 35]) };
        static MODES: Cell<u8> = const { Cell::new(0) };
    }

    pub(super) fn enabled() -> bool {
        ENABLED.get()
    }

    pub(super) fn row(edges: usize, cached: bool) {
        MODES.set(MODES.get() | if cached { 1 } else { 2 });
        let mut rows = ROWS.get();
        rows[edges.min(34)] += 1;
        ROWS.set(rows);
    }

    pub(super) fn with_cache<T>(enabled: bool, draw: impl FnOnce() -> T) -> (T, [usize; 35], u8) {
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                ENABLED.set(self.0);
            }
        }
        let restore = Restore(ENABLED.replace(enabled));
        ROWS.set([0; 35]);
        MODES.set(0);
        let frame = draw();
        let rows = ROWS.get();
        drop(restore);
        (frame, rows, MODES.get())
    }
}

/// [`rasterize`] in the room `rows`, whatever it held.
pub(crate) fn rasterize_in(
    rows: &mut Rows,
    outline: &Outline,
    rule: Rule,
    bounds: (i64, i64, i64, i64),
    emit: impl FnMut(i64, i64, Run<'_>),
) -> Result<(), TooComplex> {
    #[cfg(all(
        test,
        feature = "alloc",
        not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
    ))]
    if !cache_test::enabled() {
        return rasterize_rows::<false>(rows, outline, rule, bounds, emit);
    }
    rasterize_rows::<true>(rows, outline, rule, bounds, emit)
}

/// The uncached instantiation is retained for differential tests.
fn rasterize_rows<const CACHE: bool>(
    rows: &mut Rows,
    outline: &Outline,
    rule: Rule,
    (cx0, cy0, cx1, cy1): (i64, i64, i64, i64),
    mut emit: impl FnMut(i64, i64, Run<'_>),
) -> Result<(), TooComplex> {
    let list = outline.segs();
    if list.is_empty() || cx1 <= cx0 || cy1 <= cy0 {
        return Ok(());
    }
    let top_of = |e: &Seg| i64::from(e.ay.min(e.by));
    let bottom_of = |e: &Seg| i64::from(e.ay.max(e.by));
    // The edges by where they begin, and those the row at hand reaches.
    let Rows { order, active } = rows;
    order.v.clear();
    active.v.clear();
    for i in 0..list.len() {
        order.push(i)?;
    }
    order.sort_by_key(|i| top_of(&list[i]));
    let mut next = 0;
    let y_hi = list.iter().map(bottom_of).max().unwrap_or(0);
    let y_lo = top_of(&list[order.get(0)]);
    let (by0, by1) = (
        y_lo.div_euclid(SUB).max(cy0),
        (y_hi + SUB - 1).div_euclid(SUB).min(cy1),
    );
    let mut cells = Cells {
        cover: [0; CHUNK],
        area: [0; CHUNK],
        touched: [0; CHUNK],
        count: 0,
        marked: [false; CHUNK],
        carry: 0,
        c0: 0,
        len: 0,
    };
    let mut out = [0u8; CHUNK];
    // Cache the exact clipped endpoints already computed for the row bounds.
    // Desktop alloc builds can afford this small scratch; leave the chip stack unchanged.
    #[cfg(all(
        feature = "alloc",
        not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
    ))]
    let mut pieces = [((0i64, 0i64), (0i64, 0i64)); 32];
    // The runs of the last row whose edges were all upright and crossed it whole: the next such row with the same
    // edges has the same runs, sent again without the cells (the sides of a box, a ring, a panel).
    let mut kept = Kept::new();
    // Edge `e` within the row from `t` to `b`: its two ends, `y` from the row's top.
    let piece = |e: &Seg, slope: Slope, t: i64, b: i64| {
        let (ax, ay, bx, by) = (
            i64::from(e.ax),
            i64::from(e.ay),
            i64::from(e.bx),
            i64::from(e.by),
        );
        let end = |x: i64, y: i64| {
            if y < t || y > b {
                let v = y.clamp(t, b);
                let x = match slope.dxdy {
                    STEEP => along(ax, ay, bx, by, v),
                    m => ax + fixed(v - ay, m),
                };
                (x, v - t)
            } else {
                (x, y - t)
            }
        };
        (end(ax, ay), end(bx, by))
    };
    for y in by0..by1 {
        let (top, bottom) = (y * SUB, (y + 1) * SUB);
        while next < order.len() && top_of(&list[order.get(next)]) < bottom {
            let i = order.get(next);
            active.push(i, Slope::of(&list[i]))?;
            next += 1;
        }
        active.retain(|i| bottom_of(&list[i]) > top);
        if active.len() == 0 {
            kept.forget();
            continue;
        }
        // Every edge upright and crossing the whole row: the same as the row kept, or kept now.
        let upright = active.as_slice().iter().all(|&(i, _)| {
            let e = &list[i as usize];
            e.ax == e.bx && top_of(e) <= top && bottom_of(e) >= bottom
        });
        if upright && kept.is_for(active.as_slice()) {
            kept.replay(y, &mut emit);
            continue;
        }
        if upright {
            kept.start(active.as_slice());
        } else {
            kept.forget();
        }
        // The columns the row's edges reach.
        let (mut lo, mut hi) = (i64::MAX, i64::MIN);
        #[cfg(all(
            feature = "alloc",
            not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
        ))]
        let cache = CACHE && active.len() <= pieces.len();
        #[cfg(all(
            test,
            feature = "alloc",
            not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
        ))]
        cache_test::row(active.len(), CACHE);
        for (index, &(i, slope)) in active.as_slice().iter().enumerate() {
            let endpoints @ ((xa, _), (xb, _)) = piece(&list[i as usize], slope, top, bottom);
            #[cfg(all(
                feature = "alloc",
                not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
            ))]
            if cache {
                pieces[index] = endpoints;
            }
            #[cfg(not(all(
                feature = "alloc",
                not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
            )))]
            let _ = (index, endpoints);
            lo = lo.min(xa.min(xb));
            hi = hi.max(xa.max(xb));
        }
        let (row0, row1) = (
            lo.div_euclid(SUB).max(cx0),
            (hi.div_euclid(SUB) + 1).min(cx1),
        );
        let mut c0 = row0;
        while c0 < row1 {
            let len = (row1 - c0).min(CHUNK as i64) as usize;
            cells.begin(c0, len);
            #[cfg(all(
                feature = "alloc",
                not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
            ))]
            if cache {
                for (&(_, slope), &(p, q)) in active.as_slice().iter().zip(&pieces) {
                    cells.line(p, q, slope);
                }
            } else {
                for &(i, slope) in active.as_slice() {
                    let (p, q) = piece(&list[i as usize], slope, top, bottom);
                    cells.line(p, q, slope);
                }
            }
            #[cfg(not(all(
                feature = "alloc",
                not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
            )))]
            for &(i, slope) in active.as_slice() {
                let (p, q) = piece(&list[i as usize], slope, top, bottom);
                cells.line(p, q, slope);
            }
            if kept.recording() {
                cells.sweep(rule, &mut out, y, &mut |y, x, run| {
                    kept.record(x, &run);
                    emit(y, x, run);
                });
            } else {
                cells.sweep(rule, &mut out, y, &mut emit);
            }
            c0 += len as i64;
        }
        kept.close();
    }
    Ok(())
}

/// The runs of one row, kept to send again for the rows after it that have the same upright edges ([`rasterize`]).
/// Fixed storage: a row with more runs or edge pixels than it holds is not kept.
struct Kept {
    /// The edges (their indices) the runs are of; `edges == usize::MAX` when nothing is kept.
    of: [u32; 16],
    edges: usize,
    /// Each run: where it starts, and either a whole run of that many pixels or the alphas `from..to` in `alphas`.
    runs: [(i64, bool, u32, u32); 32],
    count: usize,
    alphas: [u8; 64],
    used: usize,
    /// Whether the row being worked out is being kept, and whether it all fitted.
    open: bool,
}

impl Kept {
    fn new() -> Self {
        Self {
            of: [0; 16],
            edges: usize::MAX,
            runs: [(0, false, 0, 0); 32],
            count: 0,
            alphas: [0; 64],
            used: 0,
            open: false,
        }
    }

    fn forget(&mut self) {
        (self.edges, self.open) = (usize::MAX, false);
    }

    /// Whether the runs kept are of these edges.
    fn is_for(&self, active: &[(u32, Slope)]) -> bool {
        !self.open
            && self.edges == active.len()
            && active.iter().zip(&self.of).all(|(&(i, _), &k)| i == k)
    }

    /// Begins keeping the runs of a row of these edges (when there are few enough).
    fn start(&mut self, active: &[(u32, Slope)]) {
        self.forget();
        if active.len() > self.of.len() {
            return;
        }
        for (k, &(i, _)) in self.of.iter_mut().zip(active) {
            *k = i;
        }
        (self.edges, self.count, self.used, self.open) = (active.len(), 0, 0, true);
    }

    /// Ends keeping the row being worked out: what it kept (if it all fitted) is for the rows after it.
    fn close(&mut self) {
        self.open = false;
    }

    fn recording(&self) -> bool {
        self.open
    }

    fn record(&mut self, x: i64, run: &Run<'_>) {
        if !self.open {
            return;
        }
        if self.count == self.runs.len() {
            self.forget();
            return;
        }
        match *run {
            Run::Solid(n) => self.runs[self.count] = (x, true, n as u32, 0),
            Run::Edge(a) => {
                if self.used + a.len() > self.alphas.len() {
                    self.forget();
                    return;
                }
                self.alphas[self.used..self.used + a.len()].copy_from_slice(a);
                self.runs[self.count] = (x, false, self.used as u32, (self.used + a.len()) as u32);
                self.used += a.len();
            }
        }
        self.count += 1;
    }

    /// Sends the runs kept again, for row `y`; the row is closed for keeping (it is the one kept).
    fn replay(&self, y: i64, emit: &mut impl FnMut(i64, i64, Run<'_>)) {
        for &(x, solid, a, b) in &self.runs[..self.count] {
            if solid {
                emit(y, x, Run::Solid(a as usize));
            } else {
                emit(y, x, Run::Edge(&self.alphas[a as usize..b as usize]));
            }
        }
    }
}

/// Sorts `v` by `key`, moving each into place: the lists here are short and mostly in order already (a path's edges by
/// where they begin, a row's cells by column), and the code is a fraction of a general sort's, which a chip pays for in
/// flash.
fn insertion_sort<T: Copy>(v: &mut [T], key: impl Fn(&T) -> i64) {
    for i in 1..v.len() {
        let x = v[i];
        let k = key(&x);
        let mut j = i;
        while j > 0 && key(&v[j - 1]) > k {
            v[j] = v[j - 1];
            j -= 1;
        }
        v[j] = x;
    }
}

/// `v * m` for a slope `m` in 32.32 fixed point, rounded to the nearest unit.
fn fixed(v: i64, m: i64) -> i64 {
    ((i128::from(v) * i128::from(m) + (1 << 31)) >> 32) as i64
}

/// An edge's slopes, `dx / dy` and `dy / dx`, in 32.32 fixed point, [`STEEP`] where the slope is too steep for that
/// (then the exact division is used), so a row costs a multiplication an edge, not a division.
#[derive(Clone, Copy)]
struct Slope {
    dxdy: i64,
    dydx: i64,
}

/// A slope too steep for 32.32 fixed point.
const STEEP: i64 = i64::MIN;

impl Default for Slope {
    fn default() -> Self {
        Self {
            dxdy: STEEP,
            dydx: STEEP,
        }
    }
}

impl Slope {
    fn of(e: &Seg) -> Self {
        let (dx, dy) = (
            i128::from(e.bx) - i128::from(e.ax),
            i128::from(e.by) - i128::from(e.ay),
        );
        let m = |num: i128, den: i128| {
            if den == 0 {
                return STEEP;
            }
            i64::try_from((num << 32) / den)
                .ok()
                .filter(|&m| m != STEEP)
                .unwrap_or(STEEP)
        };
        Self {
            dxdy: m(dx, dy),
            dydx: m(dy, dx),
        }
    }
}

/// The edges a row reaches, with their slopes: [`MAX_EDGES`] in place, more on the heap with `alloc`.
struct Live {
    v: Store<(u32, Slope), MAX_EDGES>,
}

impl Live {
    fn new() -> Self {
        Self { v: Store::new() }
    }

    fn push(&mut self, i: usize, s: Slope) -> Result<(), TooComplex> {
        self.v.push((u32::try_from(i).map_err(|_| TooComplex)?, s))
    }

    fn as_slice(&self) -> &[(u32, Slope)] {
        self.v.as_slice()
    }

    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn retain(&mut self, keep: impl Fn(usize) -> bool) {
        let items = self.v.as_mut_slice();
        let mut n = 0;
        for k in 0..items.len() {
            if keep(items[k].0 as usize) {
                items[n] = items[k];
                n += 1;
            }
        }
        self.v.truncate(n);
    }
}

/// A list of edge numbers: [`MAX_EDGES`] in place, more on the heap with `alloc`.
struct Indices {
    v: Store<u32, MAX_EDGES>,
}

impl Indices {
    fn new() -> Self {
        Self { v: Store::new() }
    }

    fn push(&mut self, i: usize) -> Result<(), TooComplex> {
        self.v.push(u32::try_from(i).map_err(|_| TooComplex)?)
    }

    fn slice(&mut self) -> &mut [u32] {
        self.v.as_mut_slice()
    }

    fn len(&self) -> usize {
        self.v.as_slice().len()
    }

    fn get(&self, k: usize) -> usize {
        self.v.as_slice()[k] as usize
    }

    fn sort_by_key(&mut self, key: impl Fn(usize) -> i64) {
        // A path of many sub-paths (a hatch, a chart's bars) has edges that start near the top again and again, where an
        // insertion sort is quadratic: the library's sort for many, which needs no heap.
        let v = self.slice();
        if v.len() > 32 {
            v.sort_unstable_by_key(|&i| key(i as usize));
        } else {
            insertion_sort(v, |&i| key(i as usize));
        }
    }
}

#[cfg(test)]
mod area_tests {
    extern crate std;
    use super::*;

    #[cfg(feature = "icons")]
    #[test]
    fn regression_plus_513_compound_winding_known_union_discrepancy() {
        // Independent geometry: at origin (-235,-235), both near edges lie at 1/8 pixel.
        // Each bar covers 7/8 of (0,0), and their union is 1-(1/8)^2=63/64. Round the
        // union once to 8 bits: (63*255/64) rounds to 251. Each bar separately rounds to
        // 223. The other 15 pixels in the crop are completely covered by at least one bar.
        // Positions and width below are exact sixteenths for a size-513 Plus. This
        // characterizes the current discrepancy; it does not implement a union.
        let h = [
            PathCmd::MoveTo(Point::new(1710, 4104)),
            PathCmd::LineTo(Point::new(6498, 4104)),
        ];
        let v = [
            PathCmd::MoveTo(Point::new(4104, 1710)),
            PathCmd::LineTo(Point::new(4104, 6498)),
        ];
        let all = [h[0], h[1], v[0], v[1]];
        let origin = (-235 * 16, -235 * 16);
        let outline =
            |p: &[PathCmd]| Outline::stroke_icon(p.iter().copied(), 684, origin, (8, 8)).unwrap();
        fn draw(o: &Outline, bounds: (i64, i64, i64, i64), out: &mut [[u8; 4]; 4]) {
            rasterize(o, Rule::NonZero, bounds, |y, x, run| {
                let row = &mut out[y as usize];
                match run {
                    Run::Solid(n) => row[x as usize..x as usize + n].fill(255),
                    Run::Edge(a) => row[x as usize..x as usize + a.len()].copy_from_slice(a),
                }
            })
            .unwrap();
        }
        let horizontal = outline(&h);
        let vertical = outline(&v);
        let compound = outline(&all);
        let mut a = [[0; 4]; 4];
        let mut b = a;
        let mut joined = a;
        draw(&horizontal, (0, 0, 4, 4), &mut a);
        draw(&vertical, (0, 0, 4, 4), &mut b);
        draw(&compound, (0, 0, 4, 4), &mut joined);
        assert_eq!(a[0], [223; 4]);
        assert_eq!(b.map(|row| row[0]), [223; 4]);
        assert_eq!(a[1], [255; 4]);
        assert_eq!(b[1], [223, 255, 255, 255]);
        let exact_union = ((63u32 * 255 + 32) / 64) as u8;
        assert_eq!(exact_union, 251);
        assert_eq!(
            joined[0][0], 255,
            "current integrated winding clamps before representing the union"
        );
        assert_ne!(
            joined[0][0], exact_union,
            "compound winding is not exact area union"
        );
        assert_eq!(joined, [[255; 4]; 4]);
        for vertical in [true, false] {
            let mut strips = [[0; 4]; 4];
            for i in 0..4 {
                let bounds = if vertical {
                    (i, 0, i + 1, 4)
                } else {
                    (0, i, 4, i + 1)
                };
                draw(&compound, bounds, &mut strips);
            }
            assert_eq!(strips, joined, "vertical={vertical}");
        }
    }

    #[cfg(all(
        feature = "alloc",
        not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
    ))]
    #[test]
    fn full_cpu_frames_match_with_and_without_clipped_endpoint_cache() {
        use crate::{Embedded, Frame, Frame32};
        use alloc::vec::Vec;
        use fusuma_render::{Affine, Color, Rect, Renderer};

        const W: usize = 544; // Wider than the 256-pixel raster chunk.
        const H: usize = 80;

        fn scene(r: &mut impl Renderer, wide_clip: bool) {
            r.clear(Color::rgb(20, 40, 60)).unwrap();
            r.save().unwrap();
            let clip = if wide_clip {
                Rect::new(4, 3, 532, 72)
            } else {
                Rect::new(93, 7, 85, 60)
            };
            r.clip(clip).unwrap();
            // A true non-rectangular clip intersects diagonal strokes, not just a bounding box.
            let clip_path = [
                PathCmd::MoveTo(Point::new(0, 0)),
                PathCmd::LineTo(Point::new(530, 4)),
                PathCmd::LineTo(Point::new(510, 75)),
                PathCmd::LineTo(Point::new(12, 72)),
                PathCmd::Close,
            ];
            assert!(r.clip_path(&clip_path).unwrap());
            for count in [1, 8, 16, 24] {
                let mut hatch = Vec::new();
                for i in 0..count {
                    let x = i * 22 - 60;
                    hatch.push(PathCmd::MoveTo(Point::new(x, -25)));
                    hatch.push(PathCmd::LineTo(Point::new(x + 115, 105)));
                }
                r.stroke_path(&hatch, 3, Color::rgba(232, 117, 41, 143))
                    .unwrap();
            }
            // 16 slanted quadrilaterals have exactly 32 active edges across middle rows.
            let mut quads = Vec::new();
            for i in 0..16 {
                let x = i * 31 + 4;
                quads.extend_from_slice(&[
                    PathCmd::MoveTo(Point::new(x, -12)),
                    PathCmd::LineTo(Point::new(x + 9, -12)),
                    PathCmd::LineTo(Point::new(x + 33, 95)),
                    PathCmd::LineTo(Point::new(x + 24, 95)),
                    PathCmd::Close,
                ]);
            }
            r.fill_path(&quads, Color::rgba(60, 170, 239, 119)).unwrap();
            // Subpixel translation puts the triangle's vertex inside a row: 30 quad
            // edges plus its 3 edges force the first uncached 33-edge case.
            r.save().unwrap();
            assert!(r.transform(Affine::translate(0.0, 0.5)).unwrap());
            quads.truncate(15 * 5);
            quads.extend_from_slice(&[
                PathCmd::MoveTo(Point::new(485, -12)),
                PathCmd::LineTo(Point::new(500, 20)),
                PathCmd::LineTo(Point::new(480, 95)),
                PathCmd::Close,
            ]);
            r.fill_path(&quads, Color::rgba(201, 60, 164, 173)).unwrap();
            r.restore().unwrap();
            r.restore().unwrap();
        }

        for wide in [false, true] {
            let rgba = |enabled| {
                cache_test::with_cache(enabled, || {
                    let frame = Frame32::new(W as u16, H as u16, alloc::vec![0; W * H]).unwrap();
                    let mut r = Embedded::new(frame);
                    scene(&mut r, wide);
                    r.target().pixels().to_vec()
                })
            };
            let rgb565 = |enabled| {
                cache_test::with_cache(enabled, || {
                    let frame = Frame::new(W as u16, H as u16, alloc::vec![0; W * H]).unwrap();
                    let mut r = Embedded::new(frame);
                    scene(&mut r, wide);
                    r.target().pixels().to_vec()
                })
            };
            let (on, counts, mode) = rgba(true);
            assert_eq!(mode, 1, "cached rasterization was not selected");
            let (off, off_counts, mode) = rgba(false);
            assert_eq!(mode, 2, "uncached rasterization was not selected");
            assert_eq!(on, off, "RGBA8 full frame, wide_clip={wide}");
            assert!(on.iter().filter(|&&p| p != 0xff14_283c).count() > 100);
            assert!(
                on[0..W].iter().all(|&p| p == 0xff14_283c),
                "clip leaked above"
            );
            assert_eq!(counts, off_counts, "same RGBA8 rows on both paths");
            assert!(
                counts[32] > 0,
                "32-edge cached threshold not reached: {counts:?}"
            );
            assert!(counts[33] > 0, "33-edge fallback not reached: {counts:?}");
            assert!(counts[34] > 0, "larger fallback not reached: {counts:?}");
            assert!(
                counts[1..32].iter().sum::<usize>() > 0,
                "small cached rows missing"
            );
            let (on, counts, mode) = rgb565(true);
            assert_eq!(mode, 1, "cached rasterization was not selected");
            let (off, off_counts, mode) = rgb565(false);
            assert_eq!(mode, 2, "uncached rasterization was not selected");
            assert_eq!(on, off, "RGB565 full frame, wide_clip={wide}");
            let background = ((20u16 / 8) << 11) | ((40u16 / 4) << 5) | (60u16 / 8);
            assert!(on.iter().filter(|&&p| p != background).count() > 100);
            assert!(
                on[0..W].iter().all(|&p| p == background),
                "clip leaked above"
            );
            assert_eq!(counts, off_counts, "same RGB565 rows on both paths");
            assert!(
                counts[32] > 0 && counts[33] > 0,
                "RGB565 threshold/fallback not reached"
            );
        }
    }

    #[cfg(all(
        feature = "alloc",
        not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
    ))]
    #[test]
    fn full_cpu_frames_keep_true_clips_and_antialiasing_in_both_cache_modes() {
        use crate::{Embedded, Frame, Frame32};
        use fusuma_render::{Color, Rect, Renderer};

        const W: usize = 96;
        const H: usize = 48;
        fn scene(r: &mut impl Renderer) {
            r.clear(Color::BLACK).unwrap();
            let triangle = [
                PathCmd::MoveTo(Point::new(3, 5)),
                PathCmd::LineTo(Point::new(89, 8)),
                PathCmd::LineTo(Point::new(14, 42)),
                PathCmd::Close,
            ];
            assert!(r.clip_path(&triangle).unwrap());
            r.fill_rect(Rect::new(0, 0, W as u32, H as u32), 0, Color::WHITE)
                .unwrap();
        }
        let rgba = |enabled| {
            cache_test::with_cache(enabled, || {
                let mut r =
                    Embedded::new(Frame32::new(W as u16, H as u16, alloc::vec![0; W * H]).unwrap());
                scene(&mut r);
                r.target().pixels().to_vec()
            })
        };
        let rgb565 = |enabled| {
            cache_test::with_cache(enabled, || {
                let mut r =
                    Embedded::new(Frame::new(W as u16, H as u16, alloc::vec![0; W * H]).unwrap());
                scene(&mut r);
                r.target().pixels().to_vec()
            })
        };
        let (on, _, mode_on) = rgba(true);
        let (off, _, mode_off) = rgba(false);
        assert_eq!((mode_on, mode_off), (1, 2));
        assert_eq!(on, off, "RGBA8 full frame");
        assert_eq!(on[20 * W + 20], 0xffff_ffff, "interior");
        assert_eq!(on[35 * W + 70], 0xff00_0000, "outside triangle");
        assert!(
            on.iter().any(|&p| p != 0xff00_0000 && p != 0xffff_ffff),
            "smoothed edge"
        );
        let (on, _, mode_on) = rgb565(true);
        let (off, _, mode_off) = rgb565(false);
        assert_eq!((mode_on, mode_off), (1, 2));
        assert_eq!(on, off, "RGB565 full frame");
        assert_eq!(on[20 * W + 20], 0xffff, "interior");
        assert_eq!(on[35 * W + 70], 0, "outside triangle");
        assert!(on.iter().any(|&p| p != 0 && p != 0xffff), "smoothed edge");
    }

    #[cfg(all(
        feature = "alloc",
        not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
    ))]
    #[test]
    #[ignore = "manual release-mode endpoint-cache A/B benchmark"]
    fn clipped_endpoint_cache_cost() {
        use alloc::vec::Vec;
        use core::hint::black_box;
        use std::time::Instant;

        fn time<const CACHE: bool>(
            rows: &mut Rows,
            outline: &Outline,
            bounds: (i64, i64, i64, i64),
        ) -> u128 {
            let start = Instant::now();
            rasterize_rows::<CACHE>(rows, outline, Rule::NonZero, bounds, |y, x, run| {
                black_box((y, x, run));
            })
            .unwrap();
            start.elapsed().as_nanos()
        }

        for lines in [1, 16, 128] {
            let path: Vec<_> = (0..lines)
                .flat_map(|i| {
                    let x = i * 36;
                    [
                        PathCmd::MoveTo(Point::new(x, -10)),
                        PathCmd::LineTo(Point::new(x + 287, 60)),
                    ]
                })
                .collect();
            let outline = Outline::stroke(&path, 1, (0, 0)).unwrap();
            for (clip, bounds) in [("narrow", (80, 5, 120, 35)), ("wide", (0, 5, 1024, 35))] {
                let mut rows = [Rows::new(), Rows::new()];
                let mut samples = [Vec::new(), Vec::new()];
                for i in 0..1100 {
                    for engine in if i % 2 == 0 { [0, 1] } else { [1, 0] } {
                        let elapsed = if engine == 0 {
                            time::<false>(&mut rows[engine], &outline, bounds)
                        } else {
                            time::<true>(&mut rows[engine], &outline, bounds)
                        };
                        if i >= 100 {
                            samples[engine].push(elapsed);
                        }
                    }
                }
                for (cache, sample) in samples.iter_mut().enumerate() {
                    sample.sort_unstable();
                    std::println!(
                        "endpoint_cache lines={lines} clip={clip} cache={cache} p50_ns={} p95_ns={}",
                        sample[499],
                        sample[949]
                    );
                }
            }
        }
    }

    #[cfg(all(
        feature = "alloc",
        not(any(target_arch = "xtensa", target_arch = "riscv32", target_arch = "arm"))
    ))]
    #[test]
    fn cached_row_endpoints_emit_the_same_runs_as_recomputed_endpoints() {
        use alloc::vec::Vec;

        fn runs<const CACHE: bool>(
            outline: &Outline,
            rule: Rule,
            bounds: (i64, i64, i64, i64),
        ) -> Vec<(i64, i64, bool, Vec<u8>)> {
            let mut out = Vec::new();
            rasterize_rows::<CACHE>(
                &mut Rows::new(),
                outline,
                rule,
                bounds,
                |y, x, run| match run {
                    Run::Solid(n) => out.push((y, x, true, alloc::vec![255; n])),
                    Run::Edge(a) => out.push((y, x, false, a.to_vec())),
                },
            )
            .unwrap();
            out
        }

        // Exercise both sides of the 32-edge limit and a much larger fallback.
        // The wide clip crosses CHUNK boundaries; the narrow one cuts edges.
        for (lines, split_edge) in [
            (1, false),
            (8, false),
            (16, false),
            (16, true),
            (128, false),
        ] {
            let mut path = Vec::new();
            for k in 0..lines {
                let x = k * 12 - 30;
                path.push(PathCmd::MoveTo(Point::new(x, -10)));
                let dx = match k % 4 {
                    0 => 70,
                    1 => 0,
                    2 => 3,
                    _ => 140,
                };
                path.push(PathCmd::LineTo(Point::new(x - dx, 60)));
            }
            let mut outline = Outline::stroke(&path, 1, (0, 0)).unwrap();
            if split_edge {
                // Split one edge inside row 20 so both pieces remain active there.
                let mut split = Outline::new();
                let mut done = false;
                for e in outline.segs() {
                    let a = (i64::from(e.ax), i64::from(e.ay));
                    let b = (i64::from(e.bx), i64::from(e.by));
                    if !done && a.0 == b.0 && a.1.min(b.1) <= 20 * SUB && a.1.max(b.1) >= 21 * SUB {
                        let mid = (a.0, 20 * SUB + SUB / 2);
                        split.edge(a, mid).unwrap();
                        split.edge(mid, b).unwrap();
                        done = true;
                    } else {
                        split.edge(a, b).unwrap();
                    }
                }
                assert!(done);
                outline = split;
            }
            let active = outline
                .segs()
                .iter()
                .filter(|e| {
                    i64::from(e.ay.min(e.by)) < 21 * SUB && i64::from(e.ay.max(e.by)) > 20 * SUB
                })
                .count();
            assert_eq!(active, 2 * lines as usize + usize::from(split_edge));
            for rule in [Rule::EvenOdd, Rule::NonZero] {
                for bounds in [(-100, -15, 500, 70), (-25, 5, 37, 37)] {
                    assert_eq!(
                        runs::<true>(&outline, rule, bounds),
                        runs::<false>(&outline, rule, bounds),
                        "lines={lines} rule={rule:?} bounds={bounds:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn regression_dash_pattern_handles_zeros_phase_and_odd_repetition() {
        let mut p = DashPattern::new(&[2, 3, 4], 9).unwrap();
        assert_eq!((p.index, p.left, p.on()), (3, 2 * SUB as u64, false));
        assert_eq!(p.length(), 2 * SUB as u64);
        p.next().unwrap();
        assert_eq!((p.index, p.left, p.on()), (4, 3 * SUB as u64, true));
        p.phase = u32::MAX;
        assert_eq!(p.phase_in_period(18 * SUB as u128), 3 * SUB as u128);
        let mut gap = DashPattern::new(&[0, 5], 0).unwrap();
        assert_eq!((gap.index, gap.left), (1, 5 * SUB as u64));
        gap.next().unwrap();
        assert_eq!((gap.index, gap.left), (1, 5 * SUB as u64));
        assert!(DashPattern::new(&[0, 0], 0).is_err());
        assert!(DashPattern::new(&[], 0).is_err());
        let mut invalid = DashPattern {
            values: &[0, 0],
            count: 2,
            index: 0,
            left: 0,
            phase: 0,
        };
        assert!(invalid.next().is_err());
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn regression_complete_outline_checks_each_endpoint_and_bound() {
        let bounds = (0, 0, 10, 10);
        let mut o = Outline::new();
        o.edge((0, 0), (10 * SUB, 10 * SUB)).unwrap();
        assert!(o.within(bounds));
        for outside in [
            (-1, SUB),
            (10 * SUB + 1, SUB),
            (SUB, -1),
            (SUB, 10 * SUB + 1),
        ] {
            for (a, b) in [(outside, (SUB, SUB)), ((SUB, SUB), outside)] {
                o.clear();
                o.edge(a, b).unwrap();
                assert!(!o.within(bounds), "{a:?} {b:?}");
            }
        }
        o.clear();
        assert!(o.within(bounds));
    }

    #[test]
    fn a_row_where_an_upright_edge_ends_is_not_the_row_above_again() {
        // A box from x = 2.5 to 9.5 down to y = 5.5, whose sides run through pixels: rows 0 to 4 are half, whole, half;
        // row 5 a quarter, a half, a quarter; nothing below (the kept runs of the rows above must not be sent again for
        // row 5, where the sides end).
        let half = SUB / 2;
        let p = |x: i64, y: i64| Point::new(x as i32, y as i32);
        let path = [
            PathCmd::MoveTo(p(2 * SUB + half, 0)),
            PathCmd::LineTo(p(9 * SUB + half, 0)),
            PathCmd::LineTo(p(9 * SUB + half, 5 * SUB + half)),
            PathCmd::LineTo(p(2 * SUB + half, 5 * SUB + half)),
            PathCmd::Close,
        ];
        let o = Outline::fill_units(&path).unwrap();
        let mut rows = [[0u8; 12]; 8];
        rasterize(&o, Rule::NonZero, (0, 0, 12, 8), |y, x, run| {
            let row = &mut rows[y as usize];
            match run {
                Run::Solid(n) => row[x as usize..x as usize + n].fill(255),
                Run::Edge(a) => row[x as usize..x as usize + a.len()].copy_from_slice(a),
            }
        })
        .unwrap();
        for (y, row) in rows.iter().enumerate() {
            let depth = match y {
                0..=4 => 1.0,
                5 => 0.5,
                _ => 0.0,
            };
            for (x, &v) in row.iter().enumerate() {
                let across = match x {
                    2 | 9 => 0.5,
                    3..=8 => 1.0,
                    _ => 0.0,
                };
                let w = (255.0f64 * across * depth).round() as u8;
                assert!(v.abs_diff(w) <= 1, "({x}, {y}): {v}, want {w}");
            }
        }
    }

    use std::vec::Vec;

    /// The alpha of every pixel of a `w` by `h` picture of `outline`, each pixel in one run at most.
    fn picture(outline: &Outline, rule: Rule, w: i64, h: i64) -> (Vec<u8>, usize) {
        let mut px = std::vec![0u8; (w * h) as usize];
        let mut solid = 0;
        rasterize(outline, rule, (0, 0, w, h), |y, x, run| {
            let at = (y * w + x) as usize;
            let mut put = |i: usize, a: u8| {
                assert_eq!(px[at + i], 0, "a pixel in two runs");
                assert!(a > 0 || matches!(run, Run::Edge(_)));
                px[at + i] = a;
            };
            match run {
                Run::Solid(n) => {
                    solid += n;
                    (0..n).for_each(|i| put(i, 255));
                }
                Run::Edge(a) => {
                    // A run of alphas starts and ends on a pixel with some, and holds no long stretch of whole or of
                    // empty pixels: those are a length, or nothing.
                    assert!(a[0] > 0 && a[a.len() - 1] > 0, "{a:?}");
                    for v in [0, 255] {
                        assert!(
                            !a.windows(MIN_STRIP).any(|w| w.iter().all(|&x| x == v)),
                            "{a:?}"
                        );
                    }
                    a.iter().enumerate().for_each(|(i, &a)| put(i, a));
                }
            }
        })
        .unwrap();
        (px, solid)
    }

    /// The area of the part of polygon `pts` (pixels) inside the pixel at `(x, y)`, clipped side by side.
    fn area_in(pts: &[(f64, f64)], x: f64, y: f64) -> f64 {
        let mut poly: Vec<(f64, f64)> = pts.to_vec();
        let sides: [(usize, f64, bool); 4] = [
            (0, x, true),
            (0, x + 1.0, false),
            (1, y, true),
            (1, y + 1.0, false),
        ];
        for (axis, at, keep_above) in sides {
            let get = |p: (f64, f64)| if axis == 0 { p.0 } else { p.1 };
            let inside = |p: (f64, f64)| {
                if keep_above {
                    get(p) >= at
                } else {
                    get(p) <= at
                }
            };
            let mut out = Vec::new();
            for k in 0..poly.len() {
                let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                if inside(a) {
                    out.push(a);
                }
                if inside(a) != inside(b) {
                    let t = (at - get(a)) / (get(b) - get(a));
                    out.push((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)));
                }
            }
            poly = out;
            if poly.is_empty() {
                return 0.0;
            }
        }
        let n = poly.len();
        ((0..n)
            .map(|k| poly[k].0 * poly[(k + 1) % n].1 - poly[(k + 1) % n].0 * poly[k].1)
            .sum::<f64>()
            / 2.0)
            .abs()
    }

    #[test]
    fn each_pixel_is_the_exact_area_the_outline_covers_in_it() {
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let mut next = |n: i64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((seed >> 33) % n as u64) as i64
        };
        let (w, h) = (48i64, 40i64);
        let mut solid = 0;
        for round in 0..300 {
            // Convex polygons in order round a middle (no crossings, so both rules agree with the area), some of them
            // past the picture, at any 1/256 px.
            let n = 3 + next(6);
            let (cx, cy) = (next(60 * SUB) - 6 * SUB, next(52 * SUB) - 6 * SUB);
            let r = 2 * SUB + next(30 * SUB);
            let pts: Vec<P> = (0..n)
                .map(|k| {
                    let a =
                        core::f64::consts::TAU * (k as f64 + next(100) as f64 / 150.0) / n as f64;
                    let (s, c) = (a.sin(), a.cos());
                    (cx + (c * r as f64) as i64, cy + (s * r as f64) as i64)
                })
                .collect();
            let mut o = Outline::new();
            for k in 0..pts.len() {
                o.edge(pts[k], pts[(k + 1) % pts.len()]).unwrap();
            }
            let f: Vec<(f64, f64)> = pts
                .iter()
                .map(|&(x, y)| (x as f64 / SUB as f64, y as f64 / SUB as f64))
                .collect();
            for rule in [Rule::NonZero, Rule::EvenOdd] {
                let (px, s) = picture(&o, rule, w, h);
                solid += s;
                for y in 0..h {
                    for x in 0..w {
                        let want = (area_in(&f, x as f64, y as f64) * 255.0).round() as i64;
                        let got = i64::from(px[(y * w + x) as usize]);
                        assert!(
                            (got - want).abs() <= 1,
                            "round {round} {rule:?} at {x},{y}: {got} for {want}"
                        );
                    }
                }
            }
        }
        // Most of what was filled came as whole runs, not pixel by pixel.
        assert!(solid > 50_000, "{solid}");
    }

    #[test]
    fn overlapping_windings_follow_the_rule() {
        // Two squares over each other, wound the same way: non-zero fills where they overlap, even-odd leaves it empty.
        let mut o = Outline::new();
        for (x0, y0) in [(2, 2), (6, 6)] {
            let s = |v: i64| v * SUB;
            let c = [
                (s(x0), s(y0)),
                (s(x0 + 8), s(y0)),
                (s(x0 + 8), s(y0 + 8)),
                (s(x0), s(y0 + 8)),
            ];
            for k in 0..4 {
                o.edge(c[k], c[(k + 1) % 4]).unwrap();
            }
        }
        let (nz, _) = picture(&o, Rule::NonZero, 20, 20);
        let (eo, _) = picture(&o, Rule::EvenOdd, 20, 20);
        assert_eq!((nz[8 * 20 + 8], eo[8 * 20 + 8]), (255, 0), "the overlap");
        assert_eq!(
            (nz[3 * 20 + 3], eo[3 * 20 + 3]),
            (255, 255),
            "one square only"
        );
        assert_eq!((nz[0], eo[0]), (0, 0), "outside");
    }

    #[test]
    #[cfg(feature = "icons")]
    fn an_icon_stroke_turning_straight_back_has_a_round_end_ahead() {
        // An icon's path in sixteenths of a pixel: right 20 px, then back 12. Its round join bulges ahead of the turn.
        let px = |v: i32| Point::new(v * 16, 10 * 16);
        let path = [
            PathCmd::MoveTo(px(4)),
            PathCmd::LineTo(px(24)),
            PathCmd::LineTo(px(12)),
        ];
        let o = Outline::stroke_icon(path.iter().copied(), 6 * 16, (0, 0), (8, 8)).unwrap();
        let (img, _) = picture(&o, Rule::NonZero, 32, 20);
        let at = |x: usize, y: usize| img[y * 32 + x];
        assert!(
            at(25, 10) > 200 && at(26, 10) > 100,
            "round past the turn: {}, {}",
            at(25, 10),
            at(26, 10)
        );
        // The path runs along y = 10 (a pixel's edge here, no half pixel added), the end round about (24, 10).
        assert!(at(26, 7) < 40, "rounded, not square: {}", at(26, 7));
        assert_eq!(at(28, 10), 0);
    }

    #[test]
    fn a_curve_at_the_ends_of_the_coordinates_does_not_overflow() {
        // Found by the fuzzer: the most pieces a curve is cut into, cubed, times a point near `i32::MAX` pixels.
        for (a, b) in [
            (i32::MIN, i32::MAX),
            (i32::MAX, i32::MIN),
            (i32::MIN, i32::MIN),
        ] {
            let path = [
                PathCmd::MoveTo(Point::new(a, a)),
                PathCmd::CubicTo(Point::new(b, b), Point::new(a, b), Point::new(b, a)),
                PathCmd::Close,
            ];
            for t in [(0, 0), (-128, -128), (127, 127)] {
                let _ = Outline::fill(&path, t);
                let _ = Outline::stroke(&path, 9, t);
            }
        }
    }

    #[test]
    fn a_row_every_edge_crosses_is_filled() {
        // A comb of thin teeth, all crossing the middle row: as many edges as an outline holds without `alloc`.
        let mut o = Outline::new();
        let teeth = 39;
        for k in 0..teeth {
            let x = k * SUB + SUB / 4;
            let c = [
                (x, SUB),
                (x + SUB / 2, SUB),
                (x + SUB / 2, 9 * SUB),
                (x, 9 * SUB),
            ];
            for i in 0..4 {
                o.edge(c[i], c[(i + 1) % 4]).unwrap();
            }
        }
        let (px, _) = picture(&o, Rule::NonZero, 48, 10);
        assert!(
            (0..teeth as usize).all(|k| px[5 * 48 + k] == 128),
            "{:?}",
            &px[5 * 48..6 * 48]
        );
    }

    #[test]
    fn a_long_gap_between_two_shapes_is_nothing_not_a_run_of_zeros() {
        let mut o = Outline::new();
        for x0 in [2, 30] {
            let c = [
                (x0 * SUB + 64, 2 * SUB),
                (x0 * SUB + 6 * SUB, 3 * SUB),
                (x0 * SUB + 64, 9 * SUB),
            ];
            for k in 0..3 {
                o.edge(c[k], c[(k + 1) % 3]).unwrap();
            }
        }
        // `picture` holds each run of alphas to having no long stretch of empty pixels.
        let (px, _) = picture(&o, Rule::NonZero, 48, 12);
        assert!(px[5 * 48 + 3] > 0 && px[5 * 48 + 31] > 0);
    }

    #[test]
    fn a_winding_over_one_in_part_of_a_pixel_folds_back_under_even_odd() {
        // Two squares, the second half a pixel right of the first: where both cover a pixel wholly the winding is 2,
        // where one covers half of it 1.5, which even-odd shows as half and non-zero as whole.
        let mut o = Outline::new();
        for x0 in [2 * SUB, 2 * SUB + SUB / 2] {
            let c = [
                (x0, 2 * SUB),
                (x0 + 8 * SUB, 2 * SUB),
                (x0 + 8 * SUB, 10 * SUB),
                (x0, 10 * SUB),
            ];
            for k in 0..4 {
                o.edge(c[k], c[(k + 1) % 4]).unwrap();
            }
        }
        let (nz, _) = picture(&o, Rule::NonZero, 20, 20);
        let (eo, _) = picture(&o, Rule::EvenOdd, 20, 20);
        let at = |x: usize| 5 * 20 + x;
        assert_eq!(
            (nz[at(2)], eo[at(2)]),
            (255, 128),
            "winding 1.5 in the first column"
        );
        assert_eq!((nz[at(5)], eo[at(5)]), (255, 0), "winding 2");
        assert_eq!(
            (nz[at(10)], eo[at(10)]),
            (128, 128),
            "half a pixel of the second square"
        );
    }
}

#[cfg(test)]
mod crossing_tests {
    use super::along as crossing;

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
