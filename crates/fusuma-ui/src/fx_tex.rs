//! The painting behind [`Fx`](crate::fx::Fx): surface textures (hatch, grid, dots, stripes, checker, hazard tape, static), edge
//! lights (inner shadow, corner brackets, a lit rim, a glitch) and the border path the chase runs along. Adapted from Dodai's
//! `dodai-fx` in integer form: every count is kept inside a budget so a big surface never costs more than a few hundred shapes.

use fusuma_render::{Color, PathCmd, Point, Rect, Size};

use crate::custom::Canvas;

/// The most shapes one texture may draw.
const BUDGET: i32 = 900;

/// A deterministic hash of two numbers, 0 to 999.
#[must_use]
pub(crate) const fn noise(a: i32, b: i32) -> u32 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h % 1000
}

/// `a` mixed with `b`, `permille` thousandths of the way (opaque if both are).
#[must_use]
pub(crate) fn mix(a: Color, b: Color, permille: u32) -> Color {
    let m =
        |x: u8, y: u8| ((u32::from(x) * (1000 - permille) + u32::from(y) * permille) / 1000) as u8;
    Color::rgba(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
}

fn alpha(c: Color, a: u32) -> Color {
    c.with_alpha(a.min(255) as u8)
}

/// `cell` made larger until `per_row * per_col` cells fit the budget.
fn fit(mut cell: i32, w: i32, h: i32) -> i32 {
    cell = cell.max(2);
    while (w / cell + 1) * (h / cell + 1) > BUDGET {
        cell += cell / 4 + 1;
    }
    cell
}

/// A line count kept inside a budget: the spacing grows until `(w + h) / spacing` is small enough.
fn fit_lines(mut p: i32, w: i32, h: i32) -> i32 {
    p = p.max(3);
    while (w + h) / p > BUDGET / 4 {
        p += p / 4 + 1;
    }
    p
}

fn line(canvas: &mut dyn Canvas, from: (i32, i32), to: (i32, i32), color: Color) {
    let path = [
        PathCmd::MoveTo(Point::new(from.0, from.1)),
        PathCmd::LineTo(Point::new(to.0, to.1)),
    ];
    canvas.stroke_path(&path, 1, color);
}

/// Diagonal lines every `p` pixels, going up to the right (`rising`) or down.
fn hatch(canvas: &mut dyn Canvas, w: i32, h: i32, p: i32, rising: bool, color: Color) {
    let p = fit_lines(p, w, h);
    let mut k = -h;
    while k < w {
        if rising {
            line(canvas, (k, h), (k + h, 0), color);
        } else {
            line(canvas, (k, 0), (k + h, h), color);
        }
        k += p;
    }
}

/// Slanted stripes `p` wide, a stripe then a gap.
fn stripes(canvas: &mut dyn Canvas, w: i32, h: i32, p: i32, color: Color) {
    let p = fit_lines(p, w, h);
    let mut k = -h;
    while k < w {
        let half = p / 2;
        let path = [
            PathCmd::MoveTo(Point::new(k, h)),
            PathCmd::LineTo(Point::new(k + half, h)),
            PathCmd::LineTo(Point::new(k + half + h, 0)),
            PathCmd::LineTo(Point::new(k + h, 0)),
            PathCmd::Close,
        ];
        canvas.fill_path(&path, color);
        k += p;
    }
}

/// The kinds of texture [`texture`] knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tex {
    Hatch,
    Crosshatch,
    Grid,
    Dots,
    Stripes,
    Checker,
    Hazard,
    Static,
}

/// Paints `tex` over a `w` by `h` block with cells of `cell` pixels in `ink` at `a` of 255. `frame` re-seeds the static.
pub(crate) fn texture(
    canvas: &mut dyn Canvas,
    tex: Tex,
    size: Size,
    cell: u32,
    ink: Color,
    a: u32,
    frame: i32,
) {
    let (w, h) = (size.w, size.h);
    let (wi, hi, cell) = (w as i32, h as i32, cell.max(2) as i32);
    match tex {
        Tex::Hatch => hatch(canvas, wi, hi, cell, true, alpha(ink, a * 3 / 4)),
        Tex::Crosshatch => {
            hatch(canvas, wi, hi, cell, true, alpha(ink, a / 2));
            hatch(canvas, wi, hi, cell, false, alpha(ink, a / 2));
        }
        Tex::Grid => {
            let p = fit(cell, wi, hi);
            let (mut x, mut i) = (0, 0);
            while x < wi {
                let major = i % 5 == 0;
                canvas.vertical_rule(
                    Point::new(x, 0),
                    h,
                    1,
                    alpha(ink, if major { a } else { a / 3 }),
                );
                x += p;
                i += 1;
            }
            let (mut y, mut i) = (0, 0);
            while y < hi {
                let major = i % 5 == 0;
                canvas.horizontal_rule(
                    Point::new(0, y),
                    w,
                    1,
                    alpha(ink, if major { a } else { a / 3 }),
                );
                y += p;
                i += 1;
            }
        }
        Tex::Dots => {
            let p = fit(cell, wi, hi);
            let r = if p > 10 { 2 } else { 1 };
            let mut y = p / 2;
            while y < hi {
                let mut x = p / 2;
                while x < wi {
                    canvas.fill_circle(Point::new(x, y), r, alpha(ink, a));
                    x += p;
                }
                y += p;
            }
        }
        Tex::Stripes => stripes(canvas, wi, hi, cell * 2, alpha(ink, a / 2)),
        Tex::Checker => {
            let p = fit(cell, wi, hi);
            let mut iy = 0;
            let mut y = 0;
            while y < hi {
                let mut x = 0;
                let mut ix = 0;
                while x < wi {
                    if (ix + iy) % 2 == 0 {
                        canvas.fill_rect(Rect::new(x, y, p as u32, p as u32), 0, alpha(ink, a / 2));
                    }
                    x += p;
                    ix += 1;
                }
                y += p;
                iy += 1;
            }
        }
        Tex::Hazard => {
            // Warning tape along the top and the bottom edge, so the middle stays clean.
            let band = (hi / 5).clamp(4, 9);
            for y0 in [0, hi - band] {
                canvas.save();
                canvas.clip(Rect::new(0, y0, w, band as u32));
                let path = |k: i32| {
                    [
                        PathCmd::MoveTo(Point::new(k, y0 + band)),
                        PathCmd::LineTo(Point::new(k + cell, y0 + band)),
                        PathCmd::LineTo(Point::new(k + cell + band, y0)),
                        PathCmd::LineTo(Point::new(k + band, y0)),
                        PathCmd::Close,
                    ]
                };
                let mut k = -band;
                while k < wi {
                    canvas.fill_path(&path(k), alpha(ink, a));
                    k += cell * 2;
                }
                canvas.restore();
            }
        }
        Tex::Static => {
            let p = fit(cell.min(3), wi, hi);
            let mut y = 0;
            while y < hi {
                let mut x = 0;
                while x < wi {
                    let n = noise(x / p + frame * 7, y / p + frame * 13);
                    canvas.fill_rect(
                        Rect::new(x, y, p as u32, p as u32),
                        0,
                        alpha(ink, a * n / 1000),
                    );
                    x += p;
                }
                y += p;
            }
        }
    }
}

/// An inner shadow: dark rings pulled in from the edge, fading inward.
pub(crate) fn depth(canvas: &mut dyn Canvas, w: u32, h: u32, round: u32, a: u32) {
    for k in 0..6u32 {
        let f = 6 - k;
        let at = 1 + 2 * k;
        let (rw, rh) = (w.saturating_sub(2 * at), h.saturating_sub(2 * at));
        if rw < 4 || rh < 4 {
            break;
        }
        canvas.stroke_rect(
            Rect::new(at as i32, at as i32, rw, rh),
            round.saturating_sub(at),
            2,
            alpha(Color::BLACK, a * f * f * 55 / (36 * 100)),
        );
    }
}

/// Bracket marks in the four corners.
pub(crate) fn brackets(canvas: &mut dyn Canvas, w: u32, h: u32, round: u32, color: Color) {
    let (wi, hi) = (w as i32, h as i32);
    let arm = (wi.min(hi) * 22 / 100).clamp(5, 12);
    let m = 3 + (round / 3) as i32;
    let t = 2;
    for (x, y, sx, sy) in [
        (m, m, 1, 1),
        (wi - m, m, -1, 1),
        (m, hi - m, 1, -1),
        (wi - m, hi - m, -1, -1),
    ] {
        let hx = if sx > 0 { x } else { x - arm };
        let hy = if sy > 0 { y } else { y - t };
        canvas.fill_rect(Rect::new(hx, hy, arm as u32, t as u32), 0, color);
        let vx = if sx > 0 { x } else { x - t };
        let vy = if sy > 0 { y } else { y - arm };
        canvas.fill_rect(Rect::new(vx, vy, t as u32, arm as u32), 0, color);
    }
}

/// A hairline rim lit from the top left: a soft line just inside, the outline, and the top and left edges brighter.
pub(crate) fn rim(canvas: &mut dyn Canvas, w: u32, h: u32, round: u32, color: Color, a: u32) {
    if w < 6 || h < 6 {
        return;
    }
    canvas.stroke_rect(Rect::new(0, 0, w, h), round, 1, alpha(color, a / 3));
    canvas.stroke_rect(
        Rect::new(2, 2, w - 4, h - 4),
        round.saturating_sub(2),
        1,
        alpha(color, a / 9),
    );
    let r = round as i32;
    let (wi, hi) = (w as i32, h as i32);
    let lit = alpha(color, a);
    canvas.fill_rect(Rect::new(r, 0, (wi / 2 - r).max(1) as u32, 1), 0, lit);
    canvas.fill_rect(Rect::new(0, r, 1, (hi / 2 - r).max(1) as u32), 0, lit);
}

/// A glitch burst: the outline split into two colours, and slices of the block pushed sideways. `frame` changes 24 times a
/// second and `g` (0 to 255) is how hard it is.
pub(crate) fn glitch(
    canvas: &mut dyn Canvas,
    size: Size,
    round: u32,
    [a, b, light]: [Color; 3],
    g: u32,
    frame: i32,
) {
    let (w, h) = (size.w, size.h);
    let dx = 1 + (3 * g / 255) as i32;
    canvas.stroke_rect(Rect::new(-dx, 0, w, h), round, 1, alpha(a, 180));
    canvas.stroke_rect(Rect::new(dx, 0, w, h), round, 1, alpha(b, 180));
    let slices = 2 + (g * 2 / 255) as i32;
    for i in 0..slices {
        let y = (noise(frame, i) as i32 * (h as i32 - 4).max(1)) / 1000;
        let th = 2 + (noise(i, frame) * (4 + 6 * g / 255) / 1000) as i32;
        let off = (noise(frame + 1, i) as i32 - 500) * 2 * (4 + (12 * g / 255) as i32) / 1000;
        let c = if i % 2 == 0 { a } else { b };
        canvas.fill_rect(Rect::new(off, y, w, th as u32), 0, alpha(c, 90));
        canvas.fill_rect(Rect::new(-off, y + th, w * 2 / 5, 1), 0, alpha(light, 100));
    }
}

/// Sine of `k` of 16 steps of a quarter turn, in thousandths.
const SIN: [i32; 17] = [
    0, 98, 195, 290, 383, 471, 556, 634, 707, 773, 831, 882, 924, 957, 981, 995, 1000,
];

/// A point on a quarter circle of radius `r`: `(sin, cos)` of the angle `at` of `len` of the way through, scaled to `r`.
fn quarter(r: i32, at: i32, len: i32) -> (i32, i32) {
    let scaled = at.max(0) * 16 * 1000 / len.max(1);
    let (k, rest) = if scaled >= 16_000 {
        (15, 1000)
    } else {
        ((scaled / 1000) as usize, scaled % 1000)
    };
    let lerp = |a: i32, b: i32| a + (b - a) * rest / 1000;
    let sin = lerp(SIN[k], SIN[k + 1]);
    let cos = lerp(SIN[16 - k], SIN[15 - k]);
    (r * sin / 1000, r * cos / 1000)
}

/// The lengths of the eight pieces of the border of a `w` by `h` block with corners of radius `r`, clockwise from the top.
fn pieces(w: i32, h: i32, r: i32) -> ([i32; 8], i32) {
    let (iw, ih) = (w - 2, h - 2);
    let r = r.clamp(0, (iw / 2).min(ih / 2).max(0));
    let arc = r * 1571 / 1000;
    let p = [
        iw - 2 * r,
        arc,
        ih - 2 * r,
        arc,
        iw - 2 * r,
        arc,
        ih - 2 * r,
        arc,
    ];
    (p, r)
}

/// How long the border of a `w` by `h` block with round corners of radius `r` is, in pixels.
#[must_use]
pub(crate) fn border_len(w: i32, h: i32, r: i32) -> i32 {
    pieces(w, h, r).0.iter().sum::<i32>().max(4)
}

/// The point `at` pixels along the border (one pixel in), clockwise from the top, following the round corners.
#[must_use]
pub(crate) fn border_point(at: i32, w: i32, h: i32, r: i32) -> (i32, i32) {
    let (p, r) = pieces(w, h, r);
    let (x0, y0, x1, y1) = (1, 1, w - 1, h - 1);
    let mut at = at.rem_euclid(border_len(w, h, r).max(1));
    for (i, len) in p.iter().enumerate() {
        if at <= *len && (*len > 0 || i == 7) || i == 7 {
            let (s, c) = quarter(r, at, *len);
            return match i {
                0 => (x0 + r + at, y0),
                1 => (x1 - r + s, y0 + r - c),
                2 => (x1, y0 + r + at),
                3 => (x1 - r + c, y1 - r + s),
                4 => (x1 - r - at, y1),
                5 => (x0 + r - s, y1 - r + c),
                6 => (x0, y1 - r - at),
                _ => (x0 + r - c, y0 + r - s),
            };
        }
        at -= len;
    }
    (x0, y0)
}
