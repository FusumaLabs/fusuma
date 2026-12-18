//! The outline of a [`Shape`] in 1/256 px, for the filler: round corners as one cubic each, a squircle's as two (split
//! at 45 degrees), so the edge lands where the shape says, not on whole pixels as a [`PathCmd`] path would.

use fusuma_render::{PathCmd, Point, Rect, Shape};

use super::fill::{Outline, TooComplex};

/// Units of a pixel the outline is built in (the filler's own).
const U: i64 = 256;

/// For a squircle's corner of power `p` (tenths): the control lengths of the cubic from the side to the 45-degree point
/// and of the cubic on from it, and how far along each side that point is, all in ten-thousandths of the radius. Fitted
/// to `|x|^n + |y|^n = 1` (within 0.07 % of the radius at every power).
const SQUIRCLE: [(u8, i64, i64, i64); 17] = [
    (20, 2652, 2652, 7071),
    (25, 1778, 3400, 7579),
    (30, 2603, 2960, 7937),
    (35, 3272, 2638, 8203),
    (40, 3800, 2390, 8409),
    (45, 4405, 2162, 8572),
    (50, 4812, 1992, 8706),
    (55, 5215, 1842, 8816),
    (60, 5605, 1710, 8909),
    (65, 5895, 1602, 8989),
    (70, 6180, 1505, 9057),
    (75, 6505, 1408, 9117),
    (80, 6645, 1345, 9170),
    (85, 6632, 1295, 9217),
    (90, 7100, 1208, 9259),
    (95, 7225, 1158, 9296),
    (100, 7378, 1108, 9330),
];

/// The share of a round corner's radius its control points lie from the ends, in ten-thousandths.
const KAPPA: i64 = 5523;

/// The two control lengths and the 45-degree point of a squircle of `power`, between the rows it falls between.
fn squircle(power: u8) -> (i64, i64, i64) {
    let p = i64::from(power.clamp(20, 100));
    let i = ((p - 20) / 5).min(15) as usize;
    let f = p - 20 - 5 * i as i64;
    let lerp = |a: i64, b: i64| a + (b - a) * f / 5;
    let (r0, r1) = (SQUIRCLE[i], SQUIRCLE[i + 1]);
    (lerp(r0.1, r1.1), lerp(r0.2, r1.2), lerp(r0.3, r1.3))
}

/// The commands of the outline of `shape` in `rect` moved by `t` (device pixels), drawn `inset` units of 1/256 px in
/// (a ring's inner edge), in 1/256 px, clockwise from the top left, closed. `None` for a box with nothing left.
pub(crate) fn commands(
    rect: Rect,
    shape: Shape,
    t: (i64, i64),
    inset: i64,
    out: &mut impl FnMut(PathCmd),
) -> Option<()> {
    let b = shape.bounds(rect);
    let (x0, y0) = (
        (i64::from(b.x) + t.0) * U + inset,
        (i64::from(b.y) + t.1) * U + inset,
    );
    let (x1, y1) = (
        x0 + i64::from(b.w) * U - 2 * inset,
        y0 + i64::from(b.h) * U - 2 * inset,
    );
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let half = (x1 - x0).min(y1 - y0) / 2;
    let radii = shape
        .radii(rect)
        .map(|r| (i64::from(r) * U - inset).clamp(0, half));
    let sq = match shape {
        Shape::Squircle { power, .. } => Some(squircle(power)),
        _ => None,
    };
    let c = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let pt = |x: i64, y: i64| Point::new(c(x), c(y));
    // Each corner: the point, the direction arriving at it and leaving it (clockwise).
    let corners = [
        ((x0, y0), (0, -1), (1, 0)),
        ((x1, y0), (1, 0), (0, 1)),
        ((x1, y1), (0, 1), (-1, 0)),
        ((x0, y1), (-1, 0), (0, -1)),
    ];
    for (n, ((p, u, v), s)) in corners.into_iter().zip(radii).enumerate() {
        let a = (p.0 - u.0 * s, p.1 - u.1 * s);
        out(if n == 0 {
            PathCmd::MoveTo(pt(a.0, a.1))
        } else {
            PathCmd::LineTo(pt(a.0, a.1))
        });
        if s == 0 {
            continue;
        }
        let e = (p.0 + v.0 * s, p.1 + v.1 * s);
        match sq {
            None => {
                let k = s * KAPPA / 10_000;
                out(PathCmd::CubicTo(
                    pt(a.0 + u.0 * k, a.1 + u.1 * k),
                    pt(e.0 - v.0 * k, e.1 - v.1 * k),
                    pt(e.0, e.1),
                ));
            }
            Some((ka, kb, m)) => {
                // The corner's middle `o` is `s` in from both sides; the curve runs from `a` on the side arrived by
                // to `e` on the side left by, through the 45-degree point, which lies from `o` toward the corner
                // (along `u - v`).
                let o = (p.0 - u.0 * s + v.0 * s, p.1 - u.1 * s + v.1 * s);
                let q = s * m / 10_000;
                let mid = (o.0 + (u.0 - v.0) * q, o.1 + (u.1 - v.1) * q);
                // The first piece leaves `a` along `u`; the curve crosses the 45-degree point along `u + v`.
                let (la, lb) = (s * ka / 10_000, s * kb * 7071 / 100_000_000);
                out(PathCmd::CubicTo(
                    pt(a.0 + u.0 * la, a.1 + u.1 * la),
                    pt(mid.0 - (u.0 + v.0) * lb, mid.1 - (u.1 + v.1) * lb),
                    pt(mid.0, mid.1),
                ));
                out(PathCmd::CubicTo(
                    pt(mid.0 + (u.0 + v.0) * lb, mid.1 + (u.1 + v.1) * lb),
                    pt(e.0 - v.0 * la, e.1 - v.1 * la),
                    pt(e.0, e.1),
                ));
            }
        }
    }
    out(PathCmd::Close);
    Some(())
}

/// The outline of filling `shape` in `rect` moved by `t`, or the ring `width` pixels wide inside its edge.
#[cfg(not(feature = "alloc"))]
pub(crate) fn outline(
    rect: Rect,
    shape: Shape,
    t: (i64, i64),
    ring: Option<u32>,
) -> Result<Outline, TooComplex> {
    let mut outline = Outline::new();
    outline_in(&mut outline, rect, shape, t, ring)?;
    Ok(outline)
}

/// The same shape built into a retained outline.
pub(crate) fn outline_in(
    outline: &mut Outline,
    rect: Rect,
    shape: Shape,
    t: (i64, i64),
    ring: Option<u32>,
) -> Result<(), TooComplex> {
    let mut cmds = [PathCmd::Close; 2 * 14];
    let mut n = 0;
    let mut push = |c: PathCmd| {
        if let Some(slot) = cmds.get_mut(n) {
            *slot = c;
            n += 1;
        }
    };
    if commands(rect, shape, t, 0, &mut push).is_none() {
        outline.clear();
        return Ok(());
    }
    if let Some(w) = ring {
        let _ = commands(rect, shape, t, i64::from(w) * U, &mut push);
    }
    outline.fill_units_in(&cmds[..n])
}
