//! Test-only compute coverage for bounded integer convex polygons.
//!
//! This is not Sumie's general path rasterizer or a production route. It returns one
//! u32 coverage value per pixel, before blending, for a bounded fixture: a convex
//! polygon of three to eight corners on the integer pixel grid, clipped to the
//! surface. One compute shader walks a row of that polygon the way Sumie's CPU filler
//! does (its cells: the winding and the area each edge leaves in a pixel, then the
//! fill rule), and every pixel is compared with the CPU's.
//!
//! The class is what the shader has a proof for, and [`Polygon::checked`] refuses
//! everything else: no curves, no self-intersection, no concave corner, and only the
//! edge slopes whose exact rational cut equals Sumie's 32.32 fixed-point one.
#![cfg(feature = "gpu")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use fusuma_render::{Color, PathCmd, Point, Probe, Rect, Renderer};
use sumie::gpu::{Gpu, wgpu};

const W: u32 = 64;
const H: u32 = 48;
const PIXELS: usize = (W * H) as usize;
/// The filler's units to a pixel: Sumie fills in 1/256 px.
const SUB: i32 = 256;
/// The leftmost column the walk starts from. A row's clipped end lies on its edge, so
/// no column left of the band holds one.
const K0: i32 = -LIMIT;
/// A whole pixel at a winding of one, twice the filler's: `2 * SUB * SUB`.
const ONE: i32 = 2 * SUB * SUB;
/// How far a corner or a clip edge may sit from the origin, in pixels.
const LIMIT: i32 = 128;
const MAX_VERTS: usize = 8;
const MAX_V: i32 = MAX_VERTS as i32;
/// Cases one dispatch may hold: the scratch buffers are this big and reused.
const MAX_CASES: usize = 96;
/// Words of one case in the input buffer: `n`, the clip, the corners, the slopes, a tail.
const WORDS: usize = 40;
const VERTEX_WORD: usize = 5;
const SLOPE_WORD: usize = 21;

// The products the shader takes stay well inside i32, so the shader needs no wide
// arithmetic: `2 * (a cut's offset, in units) * (a reduced slope)` and the whole row's
// winding and area at once.
const _: () = assert!(2 * (2 * LIMIT * SUB) * (2 * LIMIT) < i32::MAX);
const _: () = assert!(2 * SUB * (2 * MAX_V * SUB) + MAX_V * SUB * 2 * SUB < i32::MAX);
const _: () = assert!(ONE * 255 + ONE / 2 < i32::MAX);

/// A closed convex polygon on the integer pixel grid, and the clip it is drawn in.
#[derive(Clone, Copy, Debug)]
struct Polygon {
    n: usize,
    verts: [(i32, i32); MAX_VERTS],
    /// Each edge's `(dx, dy)` reduced, with `dy >= 0`; `dy == 0` marks a level edge.
    slopes: [(i32, i32); MAX_VERTS],
    /// Left, top, right, bottom; the right and the bottom are exclusive.
    clip: [i32; 4],
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn in_band(v: i32) -> bool {
    (-LIMIT..=LIMIT).contains(&v)
}

impl Polygon {
    /// The polygon of `verts`, closed and clipped to `clip`, or `None` where this
    /// specialization has no proof: a corner or clip edge out of band, an inverted
    /// clip, fewer than three or more than [`MAX_VERTS`] corners, a repeated corner, a
    /// concave or self-intersecting outline, or an edge slope whose cut this shader
    /// cannot reproduce exactly.
    fn checked(verts: &[(i32, i32)], clip: [i32; 4]) -> Option<Self> {
        let n = verts.len();
        if !(3..=MAX_VERTS).contains(&n) {
            return None;
        }
        if verts.iter().any(|&(x, y)| !in_band(x) || !in_band(y))
            || clip.iter().any(|&v| !in_band(v))
            || clip[0] > clip[2]
            || clip[1] > clip[3]
        {
            return None;
        }
        let mut out = Self {
            n,
            verts: [(0, 0); MAX_VERTS],
            slopes: [(0, 0); MAX_VERTS],
            clip,
        };
        out.verts[..n].copy_from_slice(verts);
        let mut turn = 0i64;
        for i in 0..n {
            let (ax, ay) = verts[i];
            let (bx, by) = verts[(i + 1) % n];
            let (dx, dy) = (bx - ax, by - ay);
            if dx == 0 && dy == 0 {
                return None; // a corner twice: no edge, so no outline
            }
            let g = gcd(dx.unsigned_abs(), dy.unsigned_abs());
            let (mut rx, mut ry) = (dx / (g as i32), dy / (g as i32));
            // The shader cuts an edge at an exact rational `num / rx`, Sumie at
            // `fixed(num, trunc(ry << 32 / rx))`. Its slope is short of the true one by
            // under 2^-32, which moves a rounded cut only at a tie, and a tie needs an
            // odd multiple of `rx` from `2 * num * ry` with `num` free: impossible while
            // `|rx|` is odd (the left side is even), and exact while `|rx|` is a power of
            // two (then the fixed-point slope holds it exactly and ties round up, as the
            // shader's does). Any other `|rx|` is refused rather than hoped for.
            let den = rx.unsigned_abs();
            if rx != 0 && den % 2 == 0 && !den.is_power_of_two() {
                return None;
            }
            let (px, py) = verts[(i + n - 1) % n];
            let cross = i64::from(ax - px) * i64::from(dy) - i64::from(ay - py) * i64::from(dx);
            if cross == 0 || (i > 0 && cross.signum() != turn) {
                return None; // a doubled-back or concave corner: the winding is not one
            }
            turn = cross.signum();
            if ry < 0 {
                (rx, ry) = (-rx, -ry);
            }
            out.slopes[i] = (rx, ry);
        }
        Some(out)
    }

    /// The clip cut to the surface, as `[left, top, right, bottom]`; `right == left` when
    /// it covers nothing.
    fn surface_clip(self) -> [i32; 4] {
        let [l, t, r, b] = self.clip;
        let (l, t) = (l.max(0), t.max(0));
        let (r, b) = (r.min(W as i32), b.min(H as i32));
        if r < l || b < t {
            [0, 0, 0, 0]
        } else {
            [l, t, r, b]
        }
    }

    /// Its words in the input buffer.
    fn words(self) -> [i32; WORDS] {
        let mut words = [0i32; WORDS];
        let [l, t, r, b] = self.surface_clip();
        words[0] = self.n as i32;
        words[1..5].copy_from_slice(&[l, t, r, b]);
        for i in 0..self.n {
            words[VERTEX_WORD + i * 2] = self.verts[i].0;
            words[VERTEX_WORD + i * 2 + 1] = self.verts[i].1;
            words[SLOPE_WORD + i * 2] = self.slopes[i].0;
            words[SLOPE_WORD + i * 2 + 1] = self.slopes[i].1;
        }
        words
    }
}

/// `num / den` rounded to the nearest whole, a tie going up, `den` positive: what
/// Sumie's `fixed` slope gives for every slope [`Polygon::checked`] accepts.
fn round_up_half(num: i32, den: i32) -> i32 {
    (2 * num + den).div_euclid(2 * den)
}

/// One end of an edge inside a row, in filler units: `x` in surface units, `y` from the
/// row's top, as Sumie's `piece` clips it.
fn row_end(x: i32, y: i32, slope: (i32, i32), top: i32, bottom: i32) -> (i32, i32) {
    if y < top || y > bottom {
        let v = y.clamp(top, bottom);
        (x + round_up_half((v - y) * slope.0, slope.1), v - top)
    } else {
        (x, y - top)
    }
}

/// The shader's row walk, written out in Rust: Sumie's cells for one row of `poly`, from
/// `acc` on the left of the surface to its last column, then the even-odd fill rule.
/// Writes one alpha per pixel, nothing outside the clip.
fn twin_row(poly: &Polygon, y: i32, out: &mut [u8]) {
    let [cl, ct, cr, cb] = poly.surface_clip();
    let (top, bottom) = (y * SUB, y * SUB + SUB);
    let mut acc = 0;
    for k in K0..W as i32 {
        let (mut cover, mut area) = (0i32, 0i32);
        for e in 0..poly.n {
            let (dxr, dyr) = poly.slopes[e];
            if dyr == 0 {
                continue; // level: it leaves no winding and no area
            }
            let (ax, ay) = poly.verts[e];
            let (bx, by) = poly.verts[(e + 1) % poly.n];
            let (x0, y0) = row_end(ax * SUB, ay * SUB, (dxr, dyr), top, bottom);
            let (x1, y1) = row_end(bx * SUB, by * SUB, (dxr, dyr), top, bottom);
            let (ks, ke) = (x0.div_euclid(SUB), x1.div_euclid(SUB));
            if k < ks.min(ke) || k > ks.max(ke) {
                continue;
            }
            let (ylo, yhi) = (y0.min(y1), y0.max(y1));
            let cut = |at: i32| {
                let v = (at - x0) * dyr;
                let y = if dxr > 0 {
                    y0 + round_up_half(v, dxr)
                } else {
                    y0 + round_up_half(-v, -dxr)
                };
                y.clamp(ylo, yhi)
            };
            let (entry_x, exit_x) = if ks <= ke {
                (
                    if k == ks { x0 } else { k * SUB },
                    if k == ke { x1 } else { (k + 1) * SUB },
                )
            } else {
                (
                    if k == ks { x0 } else { (k + 1) * SUB },
                    if k == ke { x1 } else { k * SUB },
                )
            };
            let entry_y = if k == ks { y0 } else { cut(entry_x) };
            let exit_y = if k == ke { y1 } else { cut(exit_x) };
            let dy = exit_y - entry_y;
            cover += dy;
            area += dy * ((entry_x - k * SUB) + (exit_x - k * SUB));
        }
        let w = 2 * SUB * (acc + cover) - area;
        let near = w.abs() % (2 * ONE);
        // The CPU's even-odd rule, the distance to the nearest even winding. A convex
        // outline winds once, so this is `near` on every case below; the fold stays
        // because a cut rounded outward can carry `w` a hair past a whole pixel.
        let a = near.min(2 * ONE - near);
        if k >= cl && k < cr && y >= ct && y < cb {
            out[y as usize * W as usize + k as usize] = ((a * 255 + ONE / 2) >> 17) as u8;
        }
        acc += cover;
    }
}

fn twin(poly: &Polygon, out: &mut [u8]) {
    out.fill(0);
    let [_, ct, _, cb] = poly.surface_clip();
    for y in ct..cb {
        twin_row(poly, y, out);
    }
}

// Mirrors the constants above (W, H as 48u/64u/3072u, SUB, ONE, LIMIT, K0, WORDS and
// MAX_CASES), a drift that the pixel comparison fails rather than passes.
const SHADER: &str = r#"
@group(0) @binding(0) var<storage, read_write> output: array<u32>;
@group(0) @binding(1) var<storage, read> input: array<i32>;

const W: i32 = 64;
const SUB: i32 = 256;
const ONE: i32 = 131072;
const LIMIT: i32 = 128;
const WORDS: i32 = 40;
const K0: i32 = -128;
const MAX_CASES: u32 = 96u;

fn floor_div(a: i32, b: i32) -> i32 {
    var q = a / b;
    if ((a % b) != 0) && (a < 0) { q -= 1; }
    return q;
}

// num / den to the nearest whole, a tie up, den > 0.
fn round_up_half(num: i32, den: i32) -> i32 {
    return floor_div(2 * num + den, 2 * den);
}

// The y where the edge through (x0, y0) is at `at`, kept within the piece.
fn cut_y(x0: i32, y0: i32, dxr: i32, dyr: i32, at: i32, ylo: i32, yhi: i32) -> i32 {
    let v = (at - x0) * dyr;
    var y: i32;
    if dxr > 0 { y = y0 + round_up_half(v, dxr); }
    else { y = y0 + round_up_half(-v, -dxr); }
    return clamp(y, ylo, yhi);
}

@compute @workgroup_size(1, 1, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.y >= 48u || id.z >= MAX_CASES { return; }
    let base = i32(id.z) * WORDS;
    let n = clamp(input[base], 0, 8);
    let cl = input[base + 1];
    let ct = input[base + 2];
    let cr = input[base + 3];
    let cb = input[base + 4];
    var vx: array<i32, 8>;
    var vy: array<i32, 8>;
    var dxr: array<i32, 8>;
    var dyr: array<i32, 8>;
    for (var i: i32 = 0; i < n; i += 1) {
        vx[i] = input[base + 5 + i * 2] * SUB;
        vy[i] = input[base + 5 + i * 2 + 1] * SUB;
        dxr[i] = input[base + 21 + i * 2];
        dyr[i] = input[base + 21 + i * 2 + 1];
    }
    let y = i32(id.y);
    let top = y * SUB;
    let bottom = top + SUB;
    var acc = 0;
    var k = K0;
    loop {
        if k >= W { break; }
        var cover = 0;
        var area = 0;
        for (var e: i32 = 0; e < n; e += 1) {
            if dyr[e] == 0 { continue; }
            let j = (e + 1) % n;
            var x0 = vx[e];
            var y0 = vy[e] - top;
            if vy[e] < top || vy[e] > bottom {
                let v = clamp(vy[e], top, bottom);
                x0 = vx[e] + round_up_half((v - vy[e]) * dxr[e], dyr[e]);
                y0 = v - top;
            }
            var x1 = vx[j];
            var y1 = vy[j] - top;
            if vy[j] < top || vy[j] > bottom {
                let v = clamp(vy[j], top, bottom);
                x1 = vx[j] + round_up_half((v - vy[j]) * dxr[e], dyr[e]);
                y1 = v - top;
            }
            let ks = floor_div(x0, SUB);
            let ke = floor_div(x1, SUB);
            if k < min(ks, ke) || k > max(ks, ke) { continue; }
            let ylo = min(y0, y1);
            let yhi = max(y0, y1);
            var entry_x = 0;
            var exit_x = 0;
            if ks <= ke {
                entry_x = select(k * SUB, x0, k == ks);
                exit_x = select((k + 1) * SUB, x1, k == ke);
            } else {
                entry_x = select((k + 1) * SUB, x0, k == ks);
                exit_x = select(k * SUB, x1, k == ke);
            }
            var entry_y = y0;
            var exit_y = y1;
            if k != ks { entry_y = cut_y(x0, y0, dxr[e], dyr[e], entry_x, ylo, yhi); }
            if k != ke { exit_y = cut_y(x0, y0, dxr[e], dyr[e], exit_x, ylo, yhi); }
            let dy = exit_y - entry_y;
            cover += dy;
            area += dy * ((entry_x - k * SUB) + (exit_x - k * SUB));
        }
        let w = 2 * SUB * (acc + cover) - area;
        let near = abs(w) % (2 * ONE);
        // The CPU's even-odd rule: the distance to the nearest even winding.
        let a = min(near, 2 * ONE - near);
        var alpha = 0u;
        if k >= cl && k < cr && y >= ct && y < cb {
            alpha = u32((a * 255 + ONE / 2) >> 17);
        }
        if k >= 0 { output[id.z * 3072u + id.y * 64u + u32(k)] = alpha; }
        acc += cover;
        k += 1;
    }
}
"#;

/// The coverage Sumie's CPU filler gives `poly`: white on black inside the clip, one
/// `u32` per pixel of the surface. The renderer and its buffer are made once and reused.
struct Oracle {
    r: sumie::Rgba,
    pixels: [u32; PIXELS],
}

impl Oracle {
    fn new() -> Self {
        Self {
            r: sumie::new(W, H).unwrap(),
            pixels: [0; PIXELS],
        }
    }

    fn coverage(&mut self, poly: &Polygon) -> &[u32] {
        self.r.clear(Color::BLACK).unwrap();
        self.r.save().unwrap();
        let [l, t, r, b] = poly.clip;
        self.r
            .clip(Rect::new(
                l,
                t,
                (r - l).max(0) as u32,
                (b - t).max(0) as u32,
            ))
            .unwrap();
        let mut path = [PathCmd::Close; MAX_VERTS + 1];
        for i in 0..poly.n {
            let (x, y) = poly.verts[i];
            path[i] = if i == 0 {
                PathCmd::MoveTo(Point::new(x, y))
            } else {
                PathCmd::LineTo(Point::new(x, y))
            };
        }
        path[poly.n] = PathCmd::Close;
        self.r.fill_path(&path[..poly.n + 1], Color::WHITE).unwrap();
        for y in 0..H as i32 {
            for x in 0..W as i32 {
                self.pixels[y as usize * W as usize + x as usize] =
                    u32::from(self.r.pixel(x, y).unwrap().r);
            }
        }
        self.r.restore().unwrap();
        &self.pixels
    }
}

const ALL: [i32; 4] = [0, 0, W as i32, H as i32];

fn case(verts: &[(i32, i32)], clip: [i32; 4]) -> Polygon {
    Polygon::checked(verts, clip).unwrap()
}

/// The fixture: the right triangles the control began with, then polygons whose sides
/// carry other slopes (halves, thirds, quarters, fifths, sevenths, eighths, ninths, and
/// steep and shallow ones), other windings, corners off every side of the surface, and
/// clips that cut through.
fn cases() -> Vec<Polygon> {
    let mut cases = vec![
        // The 45-degree right triangles, as a polygon.
        case(&[(-20, -8), (25, -8), (-20, 37)], ALL),
        case(&[(3, 5), (30, 5), (3, 32)], [7, 9, 19, 21]),
        case(&[(1, 1), (2, 1), (1, 2)], ALL),
        case(&[(2, 2), (42, 2), (2, 42)], [9, 9, 9, 9]),
    ];
    for i in 0..64 {
        let (x, y) = (i % 41 - 20, i % 23 - 10);
        let leg = i * 7 % 80 + 1;
        cases.push(case(
            &[(x, y), (x + leg, y), (x, y + leg)],
            [i % 7 - 3, i % 9 - 4, 50, 42],
        ));
    }
    cases.extend([
        // 45-degree diamonds, both windings, and a hexagon.
        case(&[(12, 2), (30, 20), (12, 38), (-6, 20)], ALL),
        case(&[(-6, 20), (12, 38), (30, 20), (12, 2)], ALL),
        case(
            &[(4, 4), (36, 4), (52, 20), (36, 36), (4, 36), (-12, 20)],
            ALL,
        ),
        case(
            &[(-12, 20), (4, 36), (36, 36), (52, 20), (36, 4), (4, 4)],
            ALL,
        ),
        // An octagon, and the same shape wholly above the surface.
        case(
            &[
                (20, 0),
                (44, 0),
                (56, 12),
                (56, 36),
                (44, 48),
                (20, 48),
                (8, 36),
                (8, 12),
            ],
            ALL,
        ),
        case(
            &[
                (20, -20),
                (44, -20),
                (56, -8),
                (56, 16),
                (44, 28),
                (20, 28),
                (8, 16),
                (8, -8),
            ],
            ALL,
        ),
        // Sides at other slopes: a half, a third, two thirds, three halves, five quarters,
        // a fifth, a seventh, five eighths, a ninth, two and six.
        case(&[(0, 0), (40, 20), (40, 40), (0, 20)], ALL),
        case(&[(2, 2), (50, 18), (50, 34), (2, 18)], ALL),
        case(&[(0, 6), (45, 36), (45, 42), (0, 12)], ALL),
        case(&[(0, 0), (20, 30), (30, 30), (10, 0)], ALL),
        case(&[(0, 0), (20, 25), (30, 25), (10, 0)], ALL),
        case(&[(0, 0), (50, 10), (50, 20), (0, 10)], ALL),
        case(&[(0, 0), (56, 8), (56, 16), (0, 8)], ALL),
        case(&[(0, 0), (12, 24), (24, 24), (12, 0)], ALL),
        case(&[(0, 30), (20, 0), (30, 0), (10, 30)], ALL),
        case(&[(0, 20), (60, 40), (60, 44), (0, 24)], ALL),
        // A steep sliver, and a triangle reaching out of the surface on every side.
        case(&[(10, 0), (11, 40), (12, 0)], ALL),
        case(&[(-30, 30), (50, -20), (60, 40)], ALL),
        // Squares and triangles past the surface's edges.
        case(&[(-100, -100), (100, -100), (100, 100), (-100, 100)], ALL),
        case(&[(-128, -128), (128, -128), (128, 128), (-128, 128)], ALL),
        case(&[(-50, 10), (120, 10), (120, 40), (-50, 40)], ALL),
        case(&[(-70, -20), (-20, -20), (-70, 30)], ALL),
        case(&[(10, 60), (40, 60), (10, 90)], ALL),
        // Clips that cut through, cover nothing, or hold one corner.
        case(&[(12, 2), (30, 20), (12, 38), (-6, 20)], [20, 0, 44, 48]),
        case(
            &[
                (20, 0),
                (44, 0),
                (56, 12),
                (56, 36),
                (44, 48),
                (20, 48),
                (8, 36),
                (8, 12),
            ],
            [30, 20, 64, 48],
        ),
        case(
            &[(4, 4), (36, 4), (52, 20), (36, 36), (4, 36), (-12, 20)],
            [7, 7, 7, 30],
        ),
    ]);
    cases
}

#[test]
fn polygon_preflight_refuses_unproven_geometry_and_slopes() {
    // The slopes it holds: the fixed-point cut is exact on these.
    assert!(
        Polygon::checked(&[(0, 0), (30, 20), (30, 40), (0, 20)], ALL).is_some(),
        "1/2"
    );
    assert!(
        Polygon::checked(&[(0, 0), (48, 16), (48, 32), (0, 16)], ALL).is_some(),
        "1/3"
    );
    assert!(
        Polygon::checked(&[(0, 0), (45, 30), (45, 36), (0, 6)], ALL).is_some(),
        "2/3"
    );
    assert!(
        Polygon::checked(&[(0, 0), (16, 20), (32, 20), (16, 0)], ALL).is_some(),
        "5/4"
    );
    assert!(
        Polygon::checked(&[(0, 0), (50, 10), (50, 20), (0, 10)], ALL).is_some(),
        "1/5"
    );
    assert!(
        Polygon::checked(&[(0, 0), (12, 24), (24, 24), (12, 0)], ALL).is_some(),
        "2"
    );
    // A sixth or a tenth: Sumie's 32.32 slope sits a hair below the true one, so on a tie
    // it rounds down where the exact rational rounds up, and the shader says no.
    assert!(
        Polygon::checked(&[(0, 0), (60, 10), (60, 20), (0, 10)], ALL).is_none(),
        "1/6"
    );
    assert!(
        Polygon::checked(&[(0, 0), (50, 5), (50, 10), (0, 5)], ALL).is_none(),
        "1/10"
    );
    // Everything else out of the class.
    assert!(
        Polygon::checked(&[(0, 0), (10, 0)], ALL).is_none(),
        "two corners"
    );
    assert!(
        Polygon::checked(
            &[
                (0, 0),
                (10, 0),
                (20, 0),
                (20, 10),
                (20, 20),
                (10, 20),
                (0, 20),
                (0, 10),
                (0, 5),
            ],
            ALL
        )
        .is_none(),
        "nine corners"
    );
    assert!(
        Polygon::checked(&[(0, 0), (10, 0), (10, 10), (0, 10), (0, 0)], ALL).is_none(),
        "five with a repeat"
    );
    assert!(
        Polygon::checked(&[(0, 0), (i32::MIN, 0), (10, 10)], ALL).is_none(),
        "a corner out of band"
    );
    assert!(
        Polygon::checked(&[(0, 0), (129, 0), (10, 10)], ALL).is_none(),
        "a corner past the band"
    );
    assert!(
        Polygon::checked(&[(0, 0), (10, 0), (10, 10)], [1, 0, 0, 1]).is_none(),
        "an inverted clip"
    );
    assert!(
        Polygon::checked(&[(0, 0), (10, 0), (10, 10)], [0, 0, i32::MAX, 1]).is_none(),
        "a clip out of band"
    );
    assert!(
        Polygon::checked(&[(0, 0), (0, 0), (10, 10)], ALL).is_none(),
        "a corner twice"
    );
    assert!(
        Polygon::checked(&[(0, 0), (20, 0), (10, 10), (20, 20), (0, 20)], ALL).is_none(),
        "concave"
    );
    assert!(
        Polygon::checked(&[(0, 0), (20, 0), (10, 0), (10, 20)], ALL).is_none(),
        "collinear"
    );
    assert!(
        Polygon::checked(&[(0, 0), (20, 0), (20, 20), (0, 20), (10, 10)], ALL).is_none(),
        "a reflex corner"
    );
    // The empty clip is a member: it draws nothing, and both sides say so.
    let empty = Polygon::checked(&[(2, 2), (42, 2), (2, 42)], [9, 9, 9, 9]).unwrap();
    assert_eq!(empty.surface_clip(), [9, 9, 9, 9]);
    let words = empty.words();
    assert_eq!((words[1], words[3]), (9, 9));
    // The fixture itself is inside the class.
    for (i, poly) in cases().iter().enumerate() {
        assert!(poly.n >= 3 && poly.n <= MAX_VERTS, "case {i}: {poly:?}");
        for e in 0..poly.n {
            let (dxr, dyr) = poly.slopes[e];
            assert!(
                dyr >= 0 && dyr.abs() <= 2 * LIMIT,
                "case {i} edge {e}: {poly:?}"
            );
            assert!(dxr.abs() <= 2 * LIMIT, "case {i} edge {e}: {poly:?}");
            assert!(dyr != 0 || dxr != 0, "case {i} edge {e}: {poly:?}");
        }
    }
}

#[test]
fn integer_twin_matches_sumie_cpu_for_dynamic_clipped_polygons() {
    let cases = cases();
    let mut oracle = Oracle::new();
    let mut alphas = [0u8; PIXELS];
    let (mut solid, mut part, mut other) = (0usize, 0usize, 0usize);
    for (i, poly) in cases.iter().enumerate() {
        twin(poly, &mut alphas);
        for &a in &alphas {
            solid += usize::from(a == 255);
            part += usize::from(a > 0 && a < 255);
            other += usize::from(a > 0 && a != 128 && a != 255);
        }
        let cpu = oracle.coverage(poly);
        if let Some(at) = cpu
            .iter()
            .zip(&alphas)
            .position(|(c, a)| *c != u32::from(*a))
        {
            let (x, y) = (at % W as usize, at / W as usize);
            panic!(
                "case {i} at ({x}, {y}): cpu {} twin {}: {poly:?}",
                cpu[at], alphas[at]
            );
        }
    }
    // The fixture is worth comparing: full pixels, partly covered ones, and areas that
    // a 45-degree coincidence would never give (0, 128 or 255 only).
    eprintln!(
        "{solid} whole, {part} partial ({other} not 0/128/255) in {} cases",
        cases.len()
    );
    assert!(
        solid > 1_000 && part > 1_000 && other > 1_000,
        "the fixture must hold whole pixels, partly covered ones, and areas that only a \
         real slope gives"
    );
}

#[test]
fn compute_triangle_coverage_matches_sumie_cpu_for_dynamic_clipped_cases() {
    let mut cases = cases();
    let gpu = match Gpu::new(W, H) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU required: {error}")
        }
        Err(error) => {
            eprintln!("no GPU adapter: {error}");
            return;
        }
    };
    eprintln!("compute polygon adapter: {:?}", gpu.device().adapter_info());
    assert!(
        cases.len() <= MAX_CASES,
        "the scratch holds {MAX_CASES} cases"
    );
    let size = (MAX_CASES * WORDS * 4) as u64;
    let out_size = (MAX_CASES * PIXELS * 4) as u64;
    let device = gpu.device();
    let input = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("polygon input"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("polygon coverage"),
        size: out_size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("polygon readback"),
        size: out_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    // A shader that does not build draws nothing, which the pixel comparison could only
    // report as a vast difference; the scope says why instead.
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("polygon compute"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("polygon compute"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    if let Some(error) = pollster::block_on(scope.pop()) {
        panic!("the polygon shader does not build: {error}");
    }
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("polygon buffers"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: output.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: input.as_entire_binding(),
            },
        ],
    });
    let mut oracle = Oracle::new();
    let mut frame_words = vec![0i32; cases.len() * WORDS];
    let bytes = (cases.len() * PIXELS * 4) as u64;
    // Reuse the same buffers and pipeline across changing frames. Rotating fixtures
    // ensures the same output slot must overwrite prior coverage.
    for frame in 0..3 {
        if frame > 0 {
            cases.rotate_left(17);
        }
        for (slot, poly) in frame_words.chunks_mut(WORDS).zip(&cases) {
            slot.copy_from_slice(&poly.words());
        }
        let packed: Vec<u8> = frame_words.iter().flat_map(|n| n.to_le_bytes()).collect();
        gpu.queue().write_buffer(&input, 0, &packed);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("polygon dispatch"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("polygon compute"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(1, H, cases.len() as u32);
        }
        encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, bytes);
        gpu.queue().submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let mapped = readback.slice(..).get_mapped_range().unwrap();
        let words: Vec<u32> = mapped
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect();
        assert!(
            words.iter().any(|&w| w != 0),
            "frame {frame}: the shader covered nothing, so it may not have run"
        );
        for (i, poly) in cases.iter().enumerate() {
            assert_eq!(
                &words[i * PIXELS..(i + 1) * PIXELS],
                oracle.coverage(poly),
                "frame {frame} case {i}: {poly:?}"
            );
        }
        drop(mapped);
        readback.unmap();
    }
    eprintln!(
        "{} cases over three frames, every pixel equal to sumie on the CPU",
        cases.len()
    );
}
