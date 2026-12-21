//! Picking a picture's colours where it is drawn bigger or smaller, and past its edge: the sampler of `vello_cpu`
//! (nearest, bilinear, Mitchell's bicubic; pad, repeat and reflect) in whole numbers.

use fusuma_render::{Extend, Image, Sampling};

/// One side of a picture placed over a run of device pixels: where it starts, how long it is drawn, how long it is.
#[derive(Clone, Copy)]
pub(crate) struct Axis {
    /// The device pixel the picture's first pixel starts at.
    pub start: i64,
    /// How many device pixels the picture is drawn over.
    pub shown: u32,
    /// How many pixels the picture has.
    pub len: u32,
    pub extend: Extend,
}

impl Axis {
    /// Where the middle of device pixel `d` falls in the picture, in 256ths of its pixels, less a half pixel: the whole
    /// part is the pixel before the middle, the rest how far on toward the next one.
    pub fn place(&self, d: i64) -> i64 {
        // Near the picture (all of it on a screen) in `i64`; far off in `i128`.
        let rel = d.wrapping_sub(self.start);
        if (-(1 << 30)..1 << 30).contains(&rel) && self.len < 1 << 20 {
            let num = (2 * rel + 1) * i64::from(self.len) * 256;
            return num.div_euclid(2 * i64::from(self.shown.max(1))) - 128;
        }
        let rel = i128::from(d) - i128::from(self.start);
        let num = (2 * rel + 1) * i128::from(self.len) * 256;
        let at = num.div_euclid(2 * i128::from(self.shown.max(1)));
        (at - 128).clamp(i128::from(i64::MIN / 2), i128::from(i64::MAX / 2)) as i64
    }

    /// The pixel under the middle of device pixel `d` (nearest neighbour).
    pub fn nearest(&self, d: i64) -> u32 {
        let rel = d.wrapping_sub(self.start);
        if (-(1 << 30)..1 << 30).contains(&rel) && self.len < 1 << 20 {
            let at =
                ((2 * rel + 1) * i64::from(self.len)).div_euclid(2 * i64::from(self.shown.max(1)));
            return self.extend.index(at, self.len);
        }
        let rel = i128::from(d) - i128::from(self.start);
        let at =
            ((2 * rel + 1) * i128::from(self.len)).div_euclid(2 * i128::from(self.shown.max(1)));
        self.extend.index(
            at.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
            self.len,
        )
    }

    /// The pixel at place `i`, carried on past the edge.
    pub fn index(&self, i: i64) -> u32 {
        self.extend.index(i, self.len)
    }
}

/// The weights of the four pixels round a point `f` 256ths of the way from the second to the third, by Mitchell's cubic
/// with B = C = 1/3 (`vello_cpu`'s `High`), in 65536ths: the polynomials in eighteenths.
pub(crate) fn cubic(f: u32) -> [i64; 4] {
    let t = i64::from(f);
    let (t2, t3) = (t * t, t * t * t);
    const S: i64 = 256;
    // Each `a t^3 + b t^2 + c t + d` over 18, with `t` in 256ths: in units of 1 / (18 * 256^3).
    let w = [
        -7 * t3 + 15 * t2 * S - 9 * t * S * S + S * S * S,
        21 * t3 - 36 * t2 * S + 16 * S * S * S,
        -21 * t3 + 27 * t2 * S + 9 * t * S * S + S * S * S,
        7 * t3 - 6 * t2 * S,
    ];
    // To 65536ths: over 18 * 256.
    w.map(|v| (v + 18 * 128).div_euclid(18 * 256))
}

/// The pixel `(x, y)` of `image` as premultiplied `[r, g, b, a]`.
fn premultiplied(image: &Image<'_>, x: u32, y: u32) -> [i64; 4] {
    let [r, g, b, a] = image.pixel(x, y).unwrap_or([0; 4]);
    let a64 = i64::from(a);
    let p = |c: u8| (i64::from(c) * a64 + 127) / 255;
    [p(r), p(g), p(b), a64]
}

/// One row's worth of the sampler: the picture's rows and their weights, worked out once for a row of device pixels.
#[derive(Clone, Copy)]
pub(crate) struct Rows {
    taps: [(u32, i64); 4],
    n: usize,
}

impl Rows {
    /// The rows that device row `y` reads, by `sampling`.
    pub fn new(ay: &Axis, y: i64, sampling: Sampling) -> Self {
        match sampling {
            Sampling::Nearest => Self {
                taps: [(ay.nearest(y), 65536), (0, 0), (0, 0), (0, 0)],
                n: 1,
            },
            Sampling::Bilinear => {
                let u = ay.place(y);
                let (i, f) = (u >> 8, i64::from((u & 255) as u32));
                Self {
                    taps: [
                        (ay.index(i), (256 - f) * 256),
                        (ay.index(i + 1), f * 256),
                        (0, 0),
                        (0, 0),
                    ],
                    n: 2,
                }
            }
            Sampling::Bicubic => {
                let u = ay.place(y);
                let (i, w) = (u >> 8, cubic((u & 255) as u32));
                Self {
                    taps: [
                        (ay.index(i - 1), w[0]),
                        (ay.index(i), w[1]),
                        (ay.index(i + 1), w[2]),
                        (ay.index(i + 2), w[3]),
                    ],
                    n: 4,
                }
            }
        }
    }
}

impl Rows {
    /// The first row read (the only one, nearest).
    pub fn first(&self) -> u32 {
        self.taps[0].0
    }
}

/// The two pixels of a row that device pixel `x` reads bilinear, and how far toward the second, in 256ths.
pub(crate) type Pair = (u32, u32, u32);

impl Axis {
    /// The two pixels device pixel `d` reads bilinear ([`Pair`]).
    pub fn linear(&self, d: i64) -> Pair {
        let u = self.place(d);
        let i = u >> 8;
        (self.index(i), self.index(i + 1), (u & 255) as u32)
    }
}

/// The straight colour and alpha, bilinear, of the pixel reading columns `(x0, x1, f)` on the rows of `rows`. As
/// `Image::smoothed`: colours weighted by their alpha, which is the same as mixing premultiplied ones.
pub(crate) fn bilinear(image: &Image<'_>, rows: &Rows, (x0, x1, f): Pair) -> [u8; 4] {
    let cols = [(x0, 256 - f), (x1, f)];
    let (mut sum, mut weight) = ([0u64; 3], 0u64);
    for &(sy, wy) in &rows.taps[..rows.n] {
        // Row weights are in 65536ths, 256 times the column ones: their product over 2^8 is in 65536ths.
        let wy = (wy >> 8) as u64;
        for &(sx, wx) in &cols {
            let Some(p) = image.pixel(sx, sy) else {
                continue;
            };
            let wa = wy * u64::from(wx) * u64::from(p[3]);
            for c in 0..3 {
                sum[c] += wa * u64::from(p[c]);
            }
            weight += wa;
        }
    }
    if weight == 0 {
        return [0; 4];
    }
    let rgb = |c: usize| ((sum[c] + weight / 2) / weight) as u8;
    // The weights are 65536ths: their sum times the alphas is the alpha in 65536ths.
    [rgb(0), rgb(1), rgb(2), ((weight + 32_768) >> 16) as u8]
}

/// The straight colour and alpha of device pixel `x` on the row `rows` was made for.
pub(crate) fn sample(
    image: &Image<'_>,
    ax: &Axis,
    rows: &Rows,
    x: i64,
    sampling: Sampling,
) -> [u8; 4] {
    match sampling {
        Sampling::Nearest => image.pixel(ax.nearest(x), rows.taps[0].0).unwrap_or([0; 4]),
        Sampling::Bilinear => bilinear(image, rows, ax.linear(x)),
        Sampling::Bicubic => {
            let u = ax.place(x);
            let (i, w) = (u >> 8, cubic((u & 255) as u32));
            let cols = [
                (ax.index(i - 1), w[0]),
                (ax.index(i), w[1]),
                (ax.index(i + 1), w[2]),
                (ax.index(i + 2), w[3]),
            ];
            let mut sum = [0i64; 4];
            for &(sy, wy) in &rows.taps[..rows.n] {
                for &(sx, wx) in &cols {
                    let p = premultiplied(image, sx, sy);
                    let w = wx * wy;
                    for c in 0..4 {
                        sum[c] += w * p[c];
                    }
                }
            }
            // Back from 2^32nds; the cubic can overshoot, so each colour stays within the alpha (premultiplied).
            let ch = |v: i64| ((v + (1 << 31)) >> 32).clamp(0, 255);
            let a = ch(sum[3]);
            if a == 0 {
                return [0; 4];
            }
            let straight = |c: usize| ((ch(sum[c]).min(a) * 255 + a / 2) / a) as u8;
            [straight(0), straight(1), straight(2), a as u8]
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn opaque_one_texel_is_constant_for_every_bilinear_and_bicubic_phase() {
        // 256 shown pixels map onto one source pixel, visiting every fractional
        // phase. Pad makes every clamped tap read the same only source texel.
        let axis = Axis {
            start: 0,
            shown: 256,
            len: 1,
            extend: Extend::Pad,
        };
        for rgba in [[0, 0, 0, 255], [1, 127, 254, 255], [255, 255, 255, 255]] {
            let image = Image::new(1, 1, &rgba).unwrap();
            for sampling in [Sampling::Bilinear, Sampling::Bicubic] {
                for y in 0..256 {
                    let rows = Rows::new(&axis, y, sampling);
                    for x in 0..256 {
                        assert_eq!(
                            sample(&image, &axis, &rows, x, sampling),
                            rgba,
                            "{sampling:?} ({x}, {y})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn opaque_uniform_four_texels_are_constant_for_every_bilinear_and_bicubic_phase() {
        // Both actual pixels and the padded taps are visited at every fractional phase.
        let rgba = [1u8, 127, 254, 255];
        let pixels = [
            1u8, 127, 254, 255, 1, 127, 254, 255, 1, 127, 254, 255, 1, 127, 254, 255,
        ];
        let image = Image::new(2, 2, &pixels).unwrap();
        let axis = Axis {
            start: 0,
            shown: 512,
            len: 2,
            extend: Extend::Pad,
        };
        for sampling in [Sampling::Bilinear, Sampling::Bicubic] {
            for y in 128..384 {
                let rows = Rows::new(&axis, y, sampling);
                for x in 128..384 {
                    assert_eq!(
                        sample(&image, &axis, &rows, x, sampling),
                        rgba,
                        "{sampling:?} ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn the_cubic_weights_sum_to_one_and_are_mitchells() {
        for f in 0..256 {
            let w = cubic(f);
            assert!((w.iter().sum::<i64>() - 65536).abs() <= 2, "{f}: {w:?}");
        }
        // At a pixel's middle: 1/18, 16/18, 1/18, 0.
        assert_eq!(cubic(0), [3641, 58254, 3641, 0]);
        // Half way: symmetric.
        let h = cubic(128);
        assert_eq!((h[0], h[1]), (h[3], h[2]));
        // Against the polynomials in `f64`.
        let (b, c) = (1.0 / 3.0, 1.0 / 3.0);
        let m = [
            [b / 6.0, -b / 2.0 - c, b / 2.0 + 2.0 * c, -b / 6.0 - c],
            [1.0 - b / 3.0, 0.0, -3.0 + 2.0 * b + c, 2.0 - 1.5 * b - c],
            [
                b / 6.0,
                b / 2.0 + c,
                3.0 - 2.5 * b - 2.0 * c,
                -2.0 + 1.5 * b + c,
            ],
            [0.0, 0.0, -c, b / 6.0 + c],
        ];
        for f in [0u32, 1, 77, 128, 200, 255] {
            let t = f64::from(f) / 256.0;
            for (k, row) in m.iter().enumerate() {
                let want = row[0] + t * (row[1] + t * (row[2] + t * row[3]));
                assert!(
                    (cubic(f)[k] as f64 / 65536.0 - want).abs() < 1e-4,
                    "{f} {k}"
                );
            }
        }
    }

    #[test]
    fn bilinear_alpha_is_the_mix_rounded() {
        // Opaque white beside clear: the alpha falls along the way, each the nearest whole number.
        let px = [255u8, 255, 255, 255, 255, 255, 255, 0];
        let image = Image::new(2, 1, &px).unwrap();
        let axis = |shown| Axis {
            start: 0,
            shown,
            len: 2,
            extend: Extend::Pad,
        };
        for shown in [3u32, 7, 11, 13] {
            let (ax, ay) = (
                axis(shown),
                Axis {
                    shown: 1,
                    len: 1,
                    ..axis(1)
                },
            );
            let rows = Rows::new(&ay, 0, Sampling::Bilinear);
            for d in 0..i64::from(shown) {
                let u = ax.place(d);
                let f = (u - (u >> 8 << 8)) as f64 / 256.0;
                let want = if u < 0 {
                    255.0
                } else if u >= 256 {
                    0.0
                } else {
                    255.0 * (1.0 - f)
                };
                let got = sample(&image, &ax, &rows, d, Sampling::Bilinear)[3];
                assert_eq!(f64::from(got), want.round(), "{shown} {d}");
            }
        }
    }

    #[test]
    fn a_side_carries_on_by_its_extend() {
        let at = |e: Extend, i| e.index(i, 3);
        let row = |e| (-4..7).map(|i| at(e, i)).collect::<std::vec::Vec<_>>();
        assert_eq!(row(Extend::Pad), [0, 0, 0, 0, 0, 1, 2, 2, 2, 2, 2]);
        assert_eq!(row(Extend::Repeat), [2, 0, 1, 2, 0, 1, 2, 0, 1, 2, 0]);
        assert_eq!(row(Extend::Reflect), [2, 2, 1, 0, 0, 1, 2, 2, 1, 0, 0]);
        assert_eq!(
            Extend::Repeat.index(i64::MIN, 7),
            (i64::MIN).rem_euclid(7) as u32
        );
        assert_eq!(Extend::Reflect.index(5, 0), 0);
    }

    #[test]
    fn a_place_is_the_middle_less_half_a_pixel() {
        // Twice the size: device pixel 0's middle is a quarter into pixel 0, a quarter before its middle.
        let a = Axis {
            start: 10,
            shown: 8,
            len: 4,
            extend: Extend::Pad,
        };
        assert_eq!(a.place(10), -64);
        assert_eq!(a.place(11), 64);
        assert_eq!(a.place(17), 3 * 256 + 64);
        assert_eq!(
            (a.nearest(10), a.nearest(11), a.nearest(12), a.nearest(17)),
            (0, 0, 1, 3)
        );
        // Past the end it goes on by the extend.
        assert_eq!(a.nearest(30), 3);
        let r = Axis {
            extend: Extend::Repeat,
            ..a
        };
        assert_eq!((r.nearest(18), r.nearest(9), r.nearest(2)), (0, 3, 0));
    }
}
