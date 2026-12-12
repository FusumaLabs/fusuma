//! A soft shadow of a rounded box, pixel by pixel: the alpha of a pixel follows from how far its middle is from the edge of
//! the box, so the shadow is drawn in one pass and fades smoothly, where stacked translucent boxes fade in steps and mix every
//! pixel a dozen times.
//!
//! Lengths are in sixteenths of a pixel ([`UNIT`]; the middle of a pixel is then a whole number), and the fall-off is that of a Gaussian blur
//! (a table of `erf`) from the blur outside an edge (nothing) to the blur inside it (all of the colour), half at the edge:
//! a shadow reaches `blur` past its box, which is what the toolkit keeps room for and redraws. A blurred box is the
//! product of that along x and along y (a blur is separable), which has no crease where two edges are equally near; round
//! corners take the distance from the corner's circle where that leaves less. Near enough to a blur, without one.

use fusuma_render::effects::Shadow;

/// The parts of a pixel lengths are counted in: fine enough that a corner a pixel wide is smooth.
const UNIT: i64 = 16;
/// Half a pixel, the middle of one.
const HALF: i64 = UNIT / 2;

/// The box of a shadow, in sixteenths of a pixel, and how soft its edge is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Soft {
    /// The middle of the box.
    cx: i64,
    cy: i64,
    /// Half its width and height.
    hw: i64,
    hh: i64,
    /// Half its width and height as the fall-off counts them: a box narrow against its blur is drawn a little narrower
    /// along its longer side (Vello's `delta`).
    fw: i64,
    fh: i64,
    /// Its shorter side, what the far edge takes back from the near one's share.
    side: i64,
    /// Its corners as the blur rounds them, top left then clockwise: the radius of each and the lengths of its
    /// superellipse ([`norm_row`]), whose exponent is in 256ths from 2 to 3.5.
    corners: [Corner; 4],
    /// The largest radius of the corners of the top half and of the bottom half: where a row stops being straight.
    top: i64,
    bottom: i64,
    /// 128 / blur, in 65536ths and rounded up (0 for no blur).
    per: i64,
    /// How far each side of an edge the fall-off reaches: the blur (0: a hard edge).
    blur: i64,
    /// What a box small against its blur keeps of the colour even in its middle (0 to 256).
    most: u32,
}

/// `exp(-v * v)` for `v` from 0 to 4 by sixteenths, times 65536.
const GAUSS: [u32; 65] = [
    65536, 65280, 64520, 63272, 61565, 59439, 56939, 54119, 51039, 47760, 44344, 40851, 37341,
    33867, 30477, 27213, 24109, 21193, 18485, 15998, 13737, 11704, 9894, 8299, 6907, 5704, 4674,
    3800, 3065, 2453, 1948, 1535, 1200, 931, 717, 547, 415, 312, 233, 172, 127, 92, 67, 48, 34, 24,
    17, 12, 8, 6, 4, 3, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// `exp(-v * v)` times 65536 for `v` given in 4096ths.
fn gauss(v: u64) -> u64 {
    let (k, f) = ((v >> 8) as usize, v & 255);
    if k >= 64 {
        return 0;
    }
    (u64::from(GAUSS[k]) * (256 - f) + u64::from(GAUSS[k + 1]) * f) >> 8
}

/// The share of the colour (0 to 256) at step `t` of 256 across a blurred straight edge, from the blur outside it to the
/// blur inside: `256 * erfc(x) / 2` for `x` from 8/3 to -8/3, the edge of a box blurred as Vello blurs it
/// (`fill_blurred_rounded_rect`, whose fall-off is `erfc(d / std_dev) / 2`) with a deviation of 3/8 of the blur. That is as
/// steep in the middle as the smooth step over the blur was, and leaves under 1/255 at the blur, where the table ends at
/// nothing: the shadow keeps to the reach the toolkit redraws ([`shadow_reach`](fusuma_render::effects::shadow_reach)).
const EDGE: [u16; 257] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 7, 7,
    8, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 24, 25, 26, 28, 29, 31,
    32, 34, 35, 37, 39, 41, 42, 44, 46, 48, 50, 52, 55, 57, 59, 61, 64, 66, 69, 71, 74, 76, 79, 82,
    84, 87, 90, 93, 95, 98, 101, 104, 107, 110, 113, 116, 119, 122, 125, 128, 131, 134, 137, 140,
    143, 146, 149, 152, 155, 158, 161, 163, 166, 169, 172, 174, 177, 180, 182, 185, 187, 190, 192,
    195, 197, 199, 201, 204, 206, 208, 210, 212, 214, 215, 217, 219, 221, 222, 224, 225, 227, 228,
    230, 231, 232, 234, 235, 236, 237, 238, 239, 240, 241, 242, 243, 243, 244, 245, 245, 246, 247,
    247, 248, 248, 249, 249, 250, 250, 251, 251, 251, 252, 252, 252, 253, 253, 253, 253, 253, 254,
    254, 254, 254, 254, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 256, 256,
    256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256,
    256, 256, 256, 256, 256, 256, 256, 256, 256, 256,
];

/// The length of `(1, u)` in the norm of exponent `e`, `(1 + u^e)^(1/e)`, times 4096: a row for each `e` from 2 to 3.5
/// by quarters, a column for each `u` from 0 to 1 by 32nds. The corner of a blurred rounded box is a superellipse of such
/// an exponent (Vello's `fill_blurred_rounded_rect`, after Raph Levien's blurrr): rounder than its circle where the blur
/// is wide against the radius.
const NORM: [[u16; 33]; 7] = [
    [
        4096, 4098, 4104, 4114, 4128, 4146, 4167, 4193, 4222, 4255, 4291, 4331, 4375, 4421, 4471,
        4524, 4579, 4638, 4700, 4764, 4830, 4899, 4971, 5044, 5120, 5198, 5278, 5359, 5443, 5528,
        5615, 5703, 5793,
    ],
    [
        4096, 4097, 4100, 4105, 4113, 4124, 4138, 4155, 4175, 4199, 4226, 4257, 4291, 4328, 4368,
        4412, 4459, 4508, 4561, 4617, 4676, 4738, 4802, 4869, 4939, 5011, 5085, 5161, 5240, 5321,
        5403, 5488, 5574,
    ],
    [
        4096, 4096, 4098, 4100, 4105, 4112, 4121, 4132, 4147, 4164, 4184, 4207, 4234, 4263, 4296,
        4332, 4372, 4414, 4460, 4509, 4562, 4617, 4675, 4737, 4801, 4868, 4937, 5009, 5084, 5161,
        5240, 5321, 5405,
    ],
    [
        4096, 4096, 4097, 4098, 4101, 4105, 4111, 4119, 4129, 4141, 4156, 4174, 4194, 4218, 4245,
        4275, 4308, 4344, 4384, 4427, 4474, 4524, 4577, 4633, 4692, 4755, 4820, 4889, 4960, 5034,
        5110, 5189, 5270,
    ],
    [
        4096, 4096, 4096, 4097, 4099, 4101, 4105, 4110, 4117, 4126, 4137, 4151, 4167, 4186, 4207,
        4232, 4260, 4291, 4326, 4364, 4405, 4450, 4499, 4551, 4606, 4664, 4726, 4791, 4860, 4931,
        5005, 5081, 5161,
    ],
    [
        4096, 4096, 4096, 4097, 4097, 4099, 4101, 4105, 4110, 4116, 4125, 4135, 4147, 4162, 4180,
        4200, 4224, 4251, 4281, 4314, 4351, 4392, 4436, 4484, 4535, 4590, 4649, 4711, 4777, 4845,
        4917, 4992, 5070,
    ],
    [
        4096, 4096, 4096, 4096, 4097, 4098, 4099, 4102, 4105, 4110, 4116, 4124, 4133, 4145, 4160,
        4177, 4196, 4219, 4245, 4275, 4308, 4345, 4385, 4429, 4477, 4529, 4585, 4644, 4707, 4773,
        4843, 4917, 4993,
    ],
];

/// The row of [`NORM`] for exponent `e` (256ths, 512 to 896), between the two rows it falls between.
fn norm_row(e: u32) -> [u32; 33] {
    let k = e.clamp(512, 896) - 512;
    let (j, fj) = (
        (k >> 6).min(5) as usize,
        if k >> 6 >= 6 { 64 } else { k & 63 },
    );
    core::array::from_fn(|i| {
        (u32::from(NORM[j][i]) * (64 - fj) + u32::from(NORM[j + 1][i]) * fj) / 64
    })
}

/// The length of `(a, b)`, both over 0 and under 2^40, in the norm of a `row` ([`norm_row`]).
fn norm(a: u64, b: u64, row: &[u32; 33]) -> u64 {
    let (m, n) = (a.max(b), a.min(b));
    // Where `n / m` falls among the columns, with what is left over (256ths).
    let u = n * (32 * 256) / m;
    let (i, fi) = (
        (u >> 8).min(31) as usize,
        if u >> 8 >= 32 { 256 } else { u & 255 },
    );
    let f = u64::from(row[i]) * (256 - fi) + u64::from(row[i + 1]) * fi;
    // `f` is 4096 * 256 for a length of `m`.
    (m * f) >> 20
}

/// `alpha` scaled by `share` (0 to 256).
pub(crate) const fn scaled(share: u32, alpha: u8) -> u8 {
    ((share * alpha as u32 + 128) >> 8) as u8
}

/// One corner of a shadow: its radius as the blur rounds it, and its superellipse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Corner {
    rad: i64,
    norm: [u32; 33],
}

/// A row of a shadow ([`Soft::row`]): the share of its straight middle, how far it is past where its corners begin
/// (the larger of the two, over 0 where it is not straight), and whether it is in the bottom half.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) share: u32,
    pub(crate) past: i64,
    /// The corners left and right of the middle in this row's half, and how far the row is past where each begins.
    sides: [(u8, i64); 2],
}

impl Soft {
    /// The shadow of a box of `size` with its top left corner at `at` (device pixels, the shadow's offset counted in) and
    /// corners of `radii` (top left, then clockwise); none when the spread leaves nothing of it.
    pub(crate) fn new(
        at: (i64, i64),
        size: (u32, u32),
        radii: [u32; 4],
        s: &Shadow,
    ) -> Option<Self> {
        let spread = i64::from(s.spread);
        let (w, h) = (
            i64::from(size.0) + 2 * spread,
            i64::from(size.1) + 2 * spread,
        );
        if w <= 0 || h <= 0 {
            return None;
        }
        // No shadow is softer than this: far past any screen, and it keeps the products below small.
        let blur = i64::from(s.blur.min(4096));
        let (width, height) = (UNIT * w, UNIT * h);
        let side = width.min(height);
        let rads = radii.map(|r| (UNIT * (i64::from(r) + spread)).clamp(0, side / 2));
        let rad = rads.into_iter().max().unwrap_or(0);
        // The deviation, 3/8 of the blur.
        let dev = 6 * blur;
        // A corner as Vello rounds it: a superellipse of radius `r1` and exponent `2 r1 / r0`, the corner's radius
        // grown by twice and by 1.15 times the deviation.
        let hyp = |a: i64, b: i64| {
            (u128::from(a.unsigned_abs()).pow(2) + u128::from(b.unsigned_abs()).pow(2)).isqrt()
                as i64
        };
        let corner = |rad: i64| {
            let r0 = hyp(rad, dev * 23 / 20).min(side / 2);
            let r1 = hyp(rad, dev * 2).min(side / 2);
            let e = if r0 == 0 {
                512
            } else {
                (512 * r1 / r0).clamp(512, 896) as u32
            };
            Corner {
                rad: r1,
                norm: norm_row(e),
            }
        };
        // Most boxes have one radius: its corner is worked out once.
        let first = corner(rads[0]);
        let corners = rads.map(|r| if r == rads[0] { first } else { corner(r) });
        // A box narrow against its blur: the longer side is drawn in by `1.25 dev (exp(-(w/2dev)^2) - exp(-(h/2dev)^2))`.
        let (fw, fh, most) = if dev == 0 {
            (width / 2, height / 2, 256)
        } else {
            let g = |len: i64| gauss((len as u64).saturating_mul(2048) / dev as u64) as i64;
            let delta = 5 * dev * (g(width) - g(height)) / (4 * 65536);
            let (fw, fh) = (width + delta.min(0), height - delta.max(0));
            // `erf((max(w, h) - r / 2) / 2dev)`, from the table of the edge.
            let x = (fw.max(fh) - rad / 2) * 4096 / (2 * dev);
            (fw / 2, fh / 2, erf(x))
        };
        Some(Self {
            cx: UNIT * (at.0 - spread) + width / 2,
            cy: UNIT * (at.1 - spread) + height / 2,
            hw: width / 2,
            hh: height / 2,
            fw,
            fh,
            side,
            corners,
            top: corners[0].rad.max(corners[1].rad),
            bottom: corners[2].rad.max(corners[3].rad),
            per: if blur == 0 {
                0
            } else {
                // Rounded up, so the blur inside comes to all of the colour, not a step short of it.
                ((128 << 16) + UNIT * blur - 1) / (UNIT * blur)
            },
            blur: UNIT * blur,
            most,
        })
    }

    /// The pixels the shadow can reach: `(x0, y0, x1, y1)`.
    pub(crate) const fn reach(&self) -> (i64, i64, i64, i64) {
        (
            (self.cx - self.hw - self.blur).div_euclid(UNIT),
            (self.cy - self.hh - self.blur).div_euclid(UNIT),
            (self.cx + self.hw + self.blur + UNIT - 1).div_euclid(UNIT),
            (self.cy + self.hh + self.blur + UNIT - 1).div_euclid(UNIT),
        )
    }

    /// The share of the colour (0 to 256) at a distance `d` outside one straight edge.
    fn share(&self, d: i64) -> u32 {
        if self.blur == 0 {
            return if d < 0 { 256 } else { 0 };
        }
        // 0 the blur outside, 256 the blur inside, then the fall-off of a blurred edge.
        let d = d.max(-self.blur).min(self.blur);
        let t = (((self.blur - d) * self.per) >> 16).clamp(0, 256);
        u32::from(EDGE[t as usize])
    }

    /// The share at a point `px` and `py` past where the corners begin (less than 0 short of it), Vello's closed form:
    /// how far the point is outside the box with its rounded corners, through the fall-off of the near edge less that of
    /// the far one.
    fn at(&self, c: &Corner, px: i64, py: i64) -> u32 {
        let far = c.rad + self.blur;
        let d = match (px > 0, py > 0) {
            // Beyond the reach along either: nothing (and no products of a far point).
            _ if px > far || py > far => return 0,
            (true, true) => norm(px as u64, py as u64, &c.norm) as i64 - c.rad,
            // Beside a side or inside: the nearer edge.
            _ => px.max(py) - c.rad,
        };
        let near = self.share(d).saturating_sub(self.share(d + self.side));
        (near * self.most + 128) >> 8
    }

    /// Row `y`: the share where the sides count for nothing, how far it is past where its corners begin.
    pub(crate) fn row(&self, y: i64) -> Row {
        let dy = UNIT * y + HALF - self.cy;
        let low = dy >= 0;
        let most = if low { self.bottom } else { self.top };
        // Down from the middle `|dy| - fh`, the same for every corner: the share of the straight middle.
        let past = dy.abs() - (self.fh - most);
        let share = self.at(
            &self.corners[0],
            i64::MIN / 4,
            dy.abs() - self.fh + self.corners[0].rad,
        );
        let (l, r) = if low { (3, 2) } else { (0, 1) };
        let py = |i: u8| dy.abs() - (self.fh - self.corners[usize::from(i)].rad);
        Row {
            share,
            past,
            sides: [(l, py(l)), (r, py(r))],
        }
    }

    /// The alpha of pixel `(x, y)` for a colour with `alpha`.
    #[cfg(test)]
    pub(crate) fn alpha(&self, x: i64, y: i64, alpha: u8) -> u8 {
        self.alpha_in(x, &self.row(y), alpha)
    }

    /// The alpha of the pixel in column `x` of a `row` ([`row`](Self::row)) for a colour with `alpha`.
    pub(crate) fn alpha_in(&self, x: i64, row: &Row, alpha: u8) -> u8 {
        let dx = UNIT * x + HALF - self.cx;
        let (i, py) = row.sides[usize::from(dx >= 0)];
        let c = &self.corners[usize::from(i)];
        scaled(self.at(c, dx.abs() - (self.fw - c.rad), py), alpha)
    }

    /// The alphas of the pixels of a `row` from column `x` on, into `out`, for a colour with `alpha`: the same as
    /// [`alpha_in`](Self::alpha_in) for each, the corner and the row's place worked out once for each half of the box.
    pub(crate) fn alphas_in(&self, x: i64, row: &Row, alpha: u8, out: &mut [u8]) {
        // The columns left of the middle, then the rest.
        let mid = (self.cx - HALF).div_euclid(UNIT) + 1;
        let split = (mid - x).clamp(0, out.len() as i64) as usize;
        let (left, right) = out.split_at_mut(split);
        for (side, (part, from)) in [(left, x), (right, x + split as i64)]
            .into_iter()
            .enumerate()
        {
            let (i, py) = row.sides[side];
            let c = &self.corners[usize::from(i)];
            let mut dx = UNIT * from + HALF - self.cx;
            let reach = self.fw - c.rad;
            for v in part.iter_mut() {
                *v = scaled(self.at(c, dx.abs() - reach, py), alpha);
                dx += UNIT;
            }
        }
    }

    /// The alpha of column `x` on a straight row (one past no corner, [`Row::past`] not over 0), where the row is not
    /// flat ([`flat`](Self::flat)): it is the column's alone, the same on every such row.
    pub(crate) fn side_alpha(&self, x: i64, alpha: u8) -> u8 {
        let dx = UNIT * x + HALF - self.cx;
        let c = &self.corners[if dx < 0 { 0 } else { 1 }];
        let px = dx.abs() - (self.fw - c.rad);
        scaled(self.at(c, px, i64::MIN / 4), alpha)
    }

    /// The columns `[a, b)` of row `y` that all have the same share of the colour, and that share: where a pixel is no
    /// nearer a side than the row is to the top or bottom, and no corner is near, only how far down the row is counts.
    pub(crate) fn flat(&self, y: i64) -> (i64, i64, u32) {
        let row = self.row(y);
        // Each side as far as its corner leaves it: `fw - rad` where the row passes a corner, less how far the row is
        // inside the straight part.
        let reach = |(i, py): (u8, i64)| self.fw - self.corners[usize::from(i)].rad + py.min(0);
        let (left, right) = (reach(row.sides[0]), reach(row.sides[1]));
        if left <= 0 || right <= 0 {
            return (0, 0, 0);
        }
        // The pixels whose middle is from `left` before the middle of the box to `right` after it.
        let a = (self.cx - left - HALF + UNIT - 1).div_euclid(UNIT);
        let b = (self.cx + right - HALF).div_euclid(UNIT) + 1;
        (a, b.max(a), row.share)
    }
}

/// `erf(x)` times 256 for `x` given in 4096ths and at least 0, from the table of the edge.
fn erf(x: i64) -> u32 {
    // The edge's share is `256 erfc(v) / 2` at step `128 - 48 v`.
    let t = 128 - x.clamp(0, 4096 * 8 / 3) * 48 / 4096;
    256 - 2 * u32::from(EDGE[t as usize]).min(128)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use fusuma_render::Color;

    fn soft(blur: u32, spread: i32) -> Soft {
        let s = Shadow {
            offset: (0, 0),
            blur,
            spread,
            color: Color::rgba(0, 0, 0, 255),
        };
        Soft::new((20, 20), (40, 30), [6; 4], &s).unwrap()
    }

    #[test]
    fn it_is_whole_deep_inside_half_at_the_edge_and_gone_the_blur_out() {
        let s = soft(16, 0);
        assert_eq!(s.alpha(40, 35, 255), 255);
        // The pixels on each side of the top edge are a little over and a little under half.
        let (inside, outside) = (s.alpha(40, 20, 255), s.alpha(40, 19, 255));
        assert!(
            (128..150).contains(&inside) && (105..128).contains(&outside),
            "{inside} {outside}"
        );
        // The blur past the box and no farther: what the toolkit redraws when the box goes. The Gaussian's tail is under
        // 1/255 some way before that.
        assert_eq!(s.alpha(40, 3, 255), 0);
        assert_eq!(s.alpha(40, 66, 255), 0);
        assert!(s.alpha(40, 10, 255) > 0 && s.alpha(40, 59, 255) > 0);
        assert_eq!(s.reach(), (4, 4, 76, 66));
        // It only fades going out, and by small steps.
        let mut last = 255;
        for y in (8..36).rev() {
            let a = s.alpha(40, y, 255);
            assert!(a <= last && last - a < 40, "{a} after {last} at {y}");
            last = a;
        }
        // A fainter colour is fainter all over.
        assert_eq!(s.alpha(40, 35, 100), 100);
    }

    #[test]
    fn the_four_sides_and_the_four_corners_are_alike_and_a_corner_is_fainter_than_a_side() {
        let s = soft(20, 0);
        for k in 0..12 {
            assert_eq!(
                s.alpha(20 - k, 35, 255),
                s.alpha(59 + k, 35, 255),
                "left and right at {k}"
            );
            assert_eq!(
                s.alpha(40, 20 - k, 255),
                s.alpha(40, 49 + k, 255),
                "top and bottom at {k}"
            );
            assert_eq!(
                s.alpha(20 - k, 20 - k, 255),
                s.alpha(59 + k, 49 + k, 255),
                "corners at {k}"
            );
        }
        assert!(s.alpha(18, 18, 255) < s.alpha(18, 35, 255));
    }

    #[test]
    fn a_big_blur_on_a_small_box_has_no_crease_along_the_diagonals() {
        // Where the left and the top edge are equally near, a distance to the nearest edge has a ridge. Across the diagonal
        // of the box the alpha must change evenly: the second difference stays small.
        let s = soft(60, 0);
        for y in 22..34 {
            let row: std::vec::Vec<i32> = (20..60).map(|x| i32::from(s.alpha(x, y, 255))).collect();
            for w in row.windows(3) {
                let bend = (w[0] - 2 * w[1] + w[2]).abs();
                assert!(bend <= 3, "a crease in row {y}: {w:?}");
            }
        }
        // Fainter than the colour even in the middle: the box is smaller than its blur.
        let mid = s.alpha(40, 35, 255);
        assert!((90..230).contains(&mid), "{mid}");
    }

    #[test]
    fn a_round_corner_is_rounder_than_a_square_one() {
        let shadow = Shadow {
            offset: (0, 0),
            blur: 4,
            spread: 0,
            color: Color::rgba(0, 0, 0, 255),
        };
        let round = Soft::new((20, 20), (40, 40), [14; 4], &shadow).unwrap();
        let square = Soft::new((20, 20), (40, 40), [0; 4], &shadow).unwrap();
        // Just inside the corner of the box: under the square one, outside the round one's circle.
        assert!(square.alpha(22, 22, 255) > 200);
        assert!(round.alpha(22, 22, 255) < 30);
        // Along the middle of a side they are the same.
        assert_eq!(round.alpha(40, 21, 255), square.alpha(40, 21, 255));
    }

    #[test]
    fn regression_a_box_anywhere_an_i32_can_say_does_not_overflow() {
        // Found by the fuzzer: a corner of a box far off the screen squared the distance to it. In a debug build an overflow
        // panics, which is where this test counts.
        for (at, size, radius, blur, spread) in [
            (
                (i64::from(i32::MIN), i64::from(i32::MIN)),
                (u32::MAX, u32::MAX),
                u32::MAX,
                u32::MAX,
                i32::MAX,
            ),
            ((i64::from(i32::MAX), 0), (1, 1), 0, 7, i32::MIN),
            (
                (-5_000_000_000, 4_000_000_000),
                (90, u32::MAX),
                u32::MAX,
                0,
                0,
            ),
            ((0, 0), (u32::MAX, 3), 9, 4096, -1),
            ((i64::from(i32::MIN) * 2, 0), (40, 40), 10, 30, 3),
        ] {
            let shadow = Shadow {
                offset: (0, 0),
                blur,
                spread,
                color: Color::rgba(0, 0, 0, 255),
            };
            let Some(s) = Soft::new(at, size, [radius; 4], &shadow) else {
                continue;
            };
            let _ = s.reach();
            for (x, y) in [
                (0, 0),
                (47, 39),
                (-1, 40),
                (i64::from(i32::MAX), i64::from(i32::MIN)),
            ] {
                let _ = (s.alpha(x, y, 200), s.flat(y));
            }
        }
    }

    #[test]
    fn no_blur_is_a_hard_edge_and_the_spread_moves_it() {
        let s = soft(0, 0);
        assert_eq!((s.alpha(20, 35, 255), s.alpha(19, 35, 255)), (255, 0));
        assert_eq!(s.reach(), (20, 20, 60, 50));
        let s = soft(0, 3);
        assert_eq!((s.alpha(17, 35, 255), s.alpha(16, 35, 255)), (255, 0));
        // Shrunk to nothing.
        let none = Shadow {
            offset: (0, 0),
            blur: 4,
            spread: -15,
            color: Color::rgba(0, 0, 0, 255),
        };
        assert_eq!(Soft::new((20, 20), (40, 30), [6; 4], &none), None);
    }

    #[test]
    fn the_flat_part_of_a_row_has_the_alpha_of_every_pixel_in_it() {
        let square = |blur| {
            let s = Shadow {
                offset: (0, 0),
                blur,
                spread: 0,
                color: Color::rgba(0, 0, 0, 255),
            };
            // Square corners on a tall box: the sides' fall-off reaches nearest the rows' flat part.
            Soft::new((20, 20), (40, 90), [0; 4], &s).unwrap()
        };
        let cases = [(0, 0), (4, 0), (12, 2), (60, -3), (3, 9), (7, 0)]
            .map(|(blur, spread)| (blur, soft(blur, spread)));
        for (blur, s) in cases.into_iter().chain([3, 8, 20].map(|b| (b, square(b)))) {
            let (x0, y0, x1, y1) = s.reach();
            // Nothing outside what it says it reaches.
            for x in x0 - 3..x1 + 3 {
                assert_eq!(s.alpha(x, y0 - 1, 255), 0);
                assert_eq!(s.alpha(x, y1, 255), 0);
            }
            for y in y0 - 2..y1 + 2 {
                assert_eq!((s.alpha(x0 - 1, y, 255), s.alpha(x1, y, 255)), (0, 0));
                let (a, b, share) = s.flat(y);
                for x in a..b {
                    assert_eq!(
                        s.alpha(x, y, 255),
                        scaled(share, 255),
                        "blur {blur} at {x}, {y}: {s:?}"
                    );
                }
            }
            // And the rows have one where the box is wider than its blur: most of a wide shadow is spans.
            let (a, b, _) = s.flat(35);
            if blur <= 12 {
                assert!(b - a >= 10, "blur {blur}: {a}..{b}");
            }
        }
    }
}
