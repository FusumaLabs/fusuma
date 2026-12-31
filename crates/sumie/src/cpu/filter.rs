//! The filters of a layer ([`Filter`]) on a group drawn alone: a blur, a drop shadow, the colour functions of CSS.
//! On premultiplied pixels of eight bits a channel (RGBA8); a target of other pixels gets no filter layer.

use alloc::vec::Vec;

use fusuma_render::Filter;

use super::{BOX_MOST, Pixel, box_blur, sin_cos};

/// The box blurs that make a Gaussian of deviation `sigma` (Kovesi's way): `passes` of them, the first `narrow` of half
/// width `r`, the rest `r + 1`, chosen so their variances (`r (r + 1) / 3` each) add up to nearest `sigma^2`. Four
/// passes at least (three leave a small blur 8/255 off Vello's Gaussian, four 4/255); more only where one box would be
/// wider than [`BOX_MOST`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Boxes {
    pub passes: u32,
    pub r: u32,
    pub narrow: u32,
}

impl Boxes {
    pub(super) fn of(sigma: u32) -> Self {
        // A wider blur than this is a flat wash on any screen.
        let sigma = sigma.min(1024);
        let var12 = 12 * u64::from(sigma) * u64::from(sigma);
        // Enough passes that the widest box fits.
        let top = 2 * BOX_MOST as u64 + 1;
        let passes = var12.div_ceil(top * top - 1).clamp(4, 64);
        let ideal = var12 / passes + 1;
        let mut wl = ideal.isqrt().max(1);
        if wl % 2 == 0 {
            wl -= 1;
        }
        let (n, wl) = (passes as i64, wl as i64);
        // How many of the narrow width make the variance nearest.
        let num = var12 as i64 - n * wl * wl - 4 * n * wl - 3 * n;
        let den = -4 * wl - 4;
        let narrow = ((2 * num + den.signum() * den.abs()) / (2 * den)).clamp(0, n);
        let r = ((wl - 1) / 2).min(BOX_MOST as i64 - 1).max(0);
        Self {
            passes: passes as u32,
            r: r as u32,
            narrow: narrow as u32,
        }
    }

    /// How far all the passes reach.
    pub(super) fn reach(&self) -> u32 {
        self.passes * (self.r + 1) - self.narrow
    }

    /// The half width of pass `k`.
    fn half(&self, k: u32) -> usize {
        (if k < self.narrow { self.r } else { self.r + 1 }) as usize
    }
}

/// How far past its group a filter reaches, in pixels: a blur's passes, a shadow's blur and its move.
pub(super) fn reach(filter: Filter) -> u32 {
    let blur = |sigma: u32| {
        if sigma == 0 {
            0
        } else {
            Boxes::of(sigma).reach()
        }
    };
    match filter {
        Filter::Blur(sigma) => blur(sigma),
        Filter::DropShadow { offset, sigma, .. } => {
            blur(sigma).saturating_add(offset.0.unsigned_abs().max(offset.1.unsigned_abs()))
        }
        _ => 0,
    }
}

/// Blurs `w` by `h` pixels by `sigma`, in place: the box passes of [`gauss_boxes`], rows then columns.
pub(super) fn blur<P: Pixel>(pixels: &mut [P::Stored], w: usize, h: usize, sigma: u32) {
    if sigma == 0 {
        return;
    }
    let boxes = Boxes::of(sigma);
    for k in 0..boxes.passes {
        let half = boxes.half(k);
        for row in 0..h {
            box_blur::<P>(pixels, row * w, 1, w, half);
        }
        for col in 0..w {
            box_blur::<P>(pixels, col, w, h, half);
        }
    }
}

/// Puts `filter` on the group in place. A drop shadow fills `shadow` and returns true; its room is reused.
pub(super) fn apply<P: Pixel>(
    group: &mut [P::Stored],
    shadow: &mut Vec<P::Stored>,
    w: usize,
    h: usize,
    filter: Filter,
) -> bool {
    if P::BITS != [8, 8, 8, 8] {
        return false;
    }
    match filter {
        Filter::Blur(sigma) => blur::<P>(group, w, h, sigma),
        Filter::DropShadow {
            offset,
            sigma,
            color,
        } => {
            // The group's alpha, moved, in the shadow's colour (premultiplied), then blurred: blurring a colour times an
            // alpha is the colour times the blurred alpha.
            let ca = u32::from(color.a);
            let tint = |c: u8| u32::from(c) * ca;
            let (cr, cg, cb) = (tint(color.r), tint(color.g), tint(color.b));
            shadow.clear();
            shadow.resize(w * h, P::Stored::default());
            let (ox, oy) = (i64::from(offset.0), i64::from(offset.1));
            for y in 0..h {
                let sy = y as i64 - oy;
                if sy < 0 || sy >= h as i64 {
                    continue;
                }
                for x in 0..w {
                    let sx = x as i64 - ox;
                    if sx < 0 || sx >= w as i64 {
                        continue;
                    }
                    let a = P::parts(group[sy as usize * w + sx as usize])[3];
                    if a == 0 {
                        continue;
                    }
                    let k = |c: u32| (c * a + 255 * 127) / (255 * 255);
                    shadow[y * w + x] = P::join([k(cr), k(cg), k(cb), k(ca * 255)]);
                }
            }
            blur::<P>(shadow, w, h, sigma);
            return true;
        }
        _ => {
            let Some(m) = Matrix::of(filter) else {
                return false;
            };
            for p in group.iter_mut() {
                *p = P::join(m.apply(P::parts(*p)));
            }
        }
    }
    false
}

/// A colour filter as an affine map of the straight colours and a scale of the alpha, in 65536ths: each new channel is
/// `m[c][0] r + m[c][1] g + m[c][2] b + m[c][3]` (the last in 255ths times 65536).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Matrix {
    m: [[i64; 4]; 3],
    alpha: i64,
}

/// For the GPU engine: the rows of a colour filter's matrix in `i32`, when it keeps the alpha and every sum
/// [`Matrix::apply`] makes fits (`None` for a blur, a shadow, opacity, or one that does not fit; every amount fits,
/// `every_colour_filter_fits_the_gpu`).
#[cfg(feature = "gpu")]
pub(crate) fn gpu_matrix(filter: Filter) -> Option<[[i32; 4]; 3]> {
    let m = Matrix::of(filter)?;
    if m.alpha != 1 << 16 {
        return None;
    }
    let mut out = [[0i32; 4]; 3];
    for (row, from) in out.iter_mut().zip(m.m) {
        // The largest a row's sum can be: each colour at 255, the constant and the rounding.
        let most = from[..3].iter().map(|v| v.abs() * 255).sum::<i64>() + from[3].abs() + 32_768;
        if most > i64::from(i32::MAX) {
            return None;
        }
        *row = from.map(|v| v as i32);
    }
    Some(out)
}

impl Matrix {
    /// The matrix of a colour filter (the Filter Effects specification's shorthands); `None` for a blur or a shadow.
    pub(super) fn of(filter: Filter) -> Option<Self> {
        let amount = |v: u16| f32::from(v) / 1000.0;
        let one = |v: u16| amount(v.min(1000));
        let diag = |k: f32, off: f32| [[k, 0.0, 0.0, off], [0.0, k, 0.0, off], [0.0, 0.0, k, off]];
        // Luminance weights, and the saturate matrix of `s`.
        let (lr, lg, lb) = (0.2126f32, 0.7152f32, 0.0722f32);
        let saturate = |s: f32| {
            [
                [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0.0],
                [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0.0],
                [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0.0],
            ]
        };
        let mut alpha = 1.0f32;
        let m: [[f32; 4]; 3] = match filter {
            Filter::Blur(_) | Filter::DropShadow { .. } => return None,
            Filter::Brightness(b) => diag(amount(b), 0.0),
            Filter::Contrast(c) => {
                let c = amount(c);
                diag(c, 0.5 - 0.5 * c)
            }
            Filter::Grayscale(a) => {
                let g = 1.0 - one(a);
                [
                    [lr + (1.0 - lr) * g, lg - lg * g, lb - lb * g, 0.0],
                    [lr - lr * g, lg + (1.0 - lg) * g, lb - lb * g, 0.0],
                    [lr - lr * g, lg - lg * g, lb + (1.0 - lb) * g, 0.0],
                ]
            }
            Filter::Sepia(a) => {
                let g = 1.0 - one(a);
                [
                    [0.393 + 0.607 * g, 0.769 - 0.769 * g, 0.189 - 0.189 * g, 0.0],
                    [0.349 - 0.349 * g, 0.686 + 0.314 * g, 0.168 - 0.168 * g, 0.0],
                    [0.272 - 0.272 * g, 0.534 - 0.534 * g, 0.131 + 0.869 * g, 0.0],
                ]
            }
            Filter::Saturate(s) => saturate(amount(s)),
            Filter::HueRotate(deg) => {
                let (sin, cos) = sin_cos(deg % 360);
                [
                    [
                        0.213 + 0.787 * cos - 0.213 * sin,
                        0.715 - 0.715 * cos - 0.715 * sin,
                        0.072 - 0.072 * cos + 0.928 * sin,
                        0.0,
                    ],
                    [
                        0.213 - 0.213 * cos + 0.143 * sin,
                        0.715 + 0.285 * cos + 0.140 * sin,
                        0.072 - 0.072 * cos - 0.283 * sin,
                        0.0,
                    ],
                    [
                        0.213 - 0.213 * cos - 0.787 * sin,
                        0.715 - 0.715 * cos + 0.715 * sin,
                        0.072 + 0.928 * cos + 0.072 * sin,
                        0.0,
                    ],
                ]
            }
            Filter::Invert(a) => {
                let a = one(a);
                diag(1.0 - 2.0 * a, a)
            }
            Filter::Opacity(a) => {
                alpha = one(a);
                diag(1.0, 0.0)
            }
        };
        let fix = |v: f32| {
            let v = v * 65536.0;
            (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i64
        };
        Some(Self {
            m: m.map(|row| [fix(row[0]), fix(row[1]), fix(row[2]), fix(row[3] * 255.0)]),
            alpha: fix(alpha),
        })
    }

    /// A premultiplied pixel `[r, g, b, a]` (eight bits each) through the matrix.
    pub(super) fn apply(&self, [r, g, b, a]: [u32; 4]) -> [u32; 4] {
        if a == 0 {
            return [0; 4];
        }
        // Straight colours, in 255ths.
        let a64 = i64::from(a);
        let straight = |c: u32| ((i64::from(c) * 255 + a64 / 2) / a64).min(255);
        let (r, g, b) = (straight(r), straight(g), straight(b));
        let na = ((a64 * self.alpha + 32_768) >> 16).clamp(0, 255);
        let mut out = [0u32; 4];
        for (c, row) in self.m.iter().enumerate() {
            let v = ((row[0] * r + row[1] * g + row[2] * b + row[3] + 32_768) >> 16).clamp(0, 255);
            // Premultiplied again by the new alpha.
            out[c] = ((v * na + 127) / 255) as u32;
        }
        out[3] = na as u32;
        out
    }
}

/// For the GPU engine: the half widths of the box passes of a blur of `sigma`, in order (each a pass along the rows,
/// then one down the columns, as [`blur`] makes them). Each is at most [`super::BOX_MOST`]; at `sigma` 0 all are 0,
/// which leave the picture as it is.
#[cfg(feature = "gpu")]
pub(crate) fn gpu_boxes(sigma: u32) -> Vec<u32> {
    let boxes = Boxes::of(sigma);
    (0..boxes.passes).map(|k| boxes.half(k) as u32).collect()
}

/// For the GPU engine: how far a filter reaches past its group ([`reach`]).
#[cfg(feature = "gpu")]
pub(crate) fn gpu_reach(filter: Filter) -> u32 {
    reach(filter)
}

#[cfg(all(test, feature = "gpu"))]
mod gpu_tests {
    use super::*;

    #[test]
    fn every_colour_filter_fits_the_gpu() {
        let amounts = (0..=u16::MAX)
            .step_by(97)
            .chain([999, 1000, 1001, u16::MAX]);
        for v in amounts {
            let all = [
                Filter::Brightness(v),
                Filter::Contrast(v),
                Filter::Grayscale(v),
                Filter::HueRotate(v),
                Filter::Invert(v),
                Filter::Saturate(v),
                Filter::Sepia(v),
            ];
            for f in all {
                assert!(gpu_matrix(f).is_some(), "{f:?}");
            }
            assert_eq!(gpu_matrix(Filter::Opacity(v)).is_some(), v >= 1000);
        }
        assert!(gpu_matrix(Filter::Blur(3)).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::Color;

    /// The filter on one straight colour in `f64`, by the specification's matrices written out again.
    fn truth(filter: Filter, [r, g, b]: [f64; 3]) -> [f64; 3] {
        let amt = |v: u16| f64::from(v) / 1000.0;
        let clamp = |v: f64| v.clamp(0.0, 1.0);
        let mul =
            |m: [[f64; 3]; 3]| [0, 1, 2].map(|i| clamp(m[i][0] * r + m[i][1] * g + m[i][2] * b));
        match filter {
            Filter::Brightness(v) => [r, g, b].map(|c| clamp(c * amt(v))),
            Filter::Contrast(v) => [r, g, b].map(|c| clamp((c - 0.5) * amt(v) + 0.5)),
            Filter::Invert(v) => {
                let a = amt(v).min(1.0);
                [r, g, b].map(|c| clamp(a + c * (1.0 - 2.0 * a)))
            }
            Filter::Grayscale(v) => {
                let a = 1.0 - amt(v).min(1.0);
                mul([
                    [
                        0.2126 + 0.7874 * a,
                        0.7152 - 0.7152 * a,
                        0.0722 - 0.0722 * a,
                    ],
                    [
                        0.2126 - 0.2126 * a,
                        0.7152 + 0.2848 * a,
                        0.0722 - 0.0722 * a,
                    ],
                    [
                        0.2126 - 0.2126 * a,
                        0.7152 - 0.7152 * a,
                        0.0722 + 0.9278 * a,
                    ],
                ])
            }
            Filter::Sepia(v) => {
                let a = 1.0 - amt(v).min(1.0);
                mul([
                    [0.393 + 0.607 * a, 0.769 - 0.769 * a, 0.189 - 0.189 * a],
                    [0.349 - 0.349 * a, 0.686 + 0.314 * a, 0.168 - 0.168 * a],
                    [0.272 - 0.272 * a, 0.534 - 0.534 * a, 0.131 + 0.869 * a],
                ])
            }
            Filter::Saturate(v) => {
                let s = amt(v);
                mul([
                    [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
                    [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
                    [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
                ])
            }
            Filter::HueRotate(d) => {
                let (s, c) = f64::from(d).to_radians().sin_cos();
                let base = [[0.213, 0.715, 0.072]; 3];
                let cm = [
                    [0.787, -0.715, -0.072],
                    [-0.213, 0.285, -0.072],
                    [-0.213, -0.715, 0.928],
                ];
                let sm = [
                    [-0.213, -0.715, 0.928],
                    [0.143, 0.140, -0.283],
                    [-0.787, 0.715, 0.072],
                ];
                let mut m = [[0.0; 3]; 3];
                for i in 0..3 {
                    for j in 0..3 {
                        m[i][j] = base[i][j] + c * cm[i][j] + s * sm[i][j];
                    }
                }
                mul(m)
            }
            _ => [r, g, b],
        }
    }

    #[test]
    fn every_colour_filter_is_the_specifications_matrix() {
        let filters = [
            Filter::Brightness(0),
            Filter::Brightness(1700),
            Filter::Contrast(300),
            Filter::Contrast(2500),
            Filter::Grayscale(1000),
            Filter::Grayscale(400),
            Filter::Sepia(1000),
            Filter::Sepia(650),
            Filter::Saturate(0),
            Filter::Saturate(3000),
            Filter::HueRotate(90),
            Filter::HueRotate(217),
            Filter::Invert(1000),
            Filter::Invert(250),
            Filter::Invert(500),
        ];
        let mut seed = 0x9e37_79b9u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for f in filters {
            let m = Matrix::of(f).unwrap();
            for _ in 0..400 {
                let c = [next() as u8, next() as u8, next() as u8];
                let out = m.apply([u32::from(c[0]), u32::from(c[1]), u32::from(c[2]), 255]);
                let want = truth(f, c.map(|v| f64::from(v) / 255.0));
                for k in 0..3 {
                    let w = (want[k] * 255.0).round();
                    assert!(
                        (f64::from(out[k]) - w).abs() <= 1.0,
                        "{f:?} {c:?}: {out:?} want {want:?}"
                    );
                }
                assert_eq!(out[3], 255);
            }
        }
    }

    #[test]
    fn a_colour_filter_keeps_premultiplied_pixels_premultiplied() {
        let m = Matrix::of(Filter::Invert(1000)).unwrap();
        // Half-clear red: straight (255, 0, 0) inverted is (0, 255, 255), at half.
        assert_eq!(m.apply([128, 0, 0, 128]), [0, 128, 128, 128]);
        assert_eq!(m.apply([0, 0, 0, 0]), [0; 4], "clear stays clear");
        let o = Matrix::of(Filter::Opacity(500)).unwrap();
        assert_eq!(o.apply([200, 100, 0, 200]), [100, 50, 0, 100]);
        assert!(Matrix::of(Filter::Blur(3)).is_none());
        let _ = Color::BLACK;
    }

    #[test]
    fn the_boxes_have_the_variance_of_the_gaussian() {
        for sigma in [1u32, 2, 3, 4, 5, 7, 9, 13, 20, 33, 64, 150, 400] {
            let b = Boxes::of(sigma);
            let var: f64 = (0..b.passes)
                .map(|k| {
                    let r = b.half(k) as f64;
                    r * (r + 1.0) / 3.0
                })
                .sum();
            let want = f64::from(sigma).powi(2);
            // Within one step of width: the nearest the mix of two widths can come.
            let step = 2.0 * (f64::from(b.r) + 1.0) / 3.0;
            assert!(
                (var - want).abs() <= step.max(0.5),
                "{sigma}: {b:?} {var} for {want}"
            );
            assert!(b.passes >= 4 && (b.r as usize) < BOX_MOST);
        }
    }

    #[test]
    fn a_blur_reaches_as_far_as_it_spreads() {
        // One opaque pixel blurred in a row long enough: it is clear past `reach`.
        type P = super::super::Rgba8;
        for sigma in [1u32, 2, 3, 6, 11, 40] {
            let reach = Boxes::of(sigma).reach() as usize;
            let n = 2 * reach + 41;
            let mut row = alloc::vec![<P as Pixel>::Stored::default(); n];
            row[n / 2] = <P as Pixel>::pack(Color::WHITE);
            blur::<P>(&mut row, n, 1, sigma);
            let a = |i: usize| <P as Pixel>::parts(row[i])[3];
            assert!(
                (0..n / 2 - reach).all(|i| a(i) == 0),
                "{sigma}: past the reach"
            );
            // Each pass spreads by its half width: the reach is their sum (its far end may round to nothing in eight
            // bits), and from a step nothing lands past it.
            let b = Boxes::of(sigma);
            assert_eq!(
                reach,
                (0..b.passes).map(|k| b.half(k)).sum::<usize>(),
                "{sigma}"
            );
            let mut wide = alloc::vec![<P as Pixel>::Stored::default(); n];
            for p in wide.iter_mut().skip(n / 2) {
                *p = <P as Pixel>::pack(Color::WHITE);
            }
            blur::<P>(&mut wide, n, 1, sigma);
            let past = <P as Pixel>::parts(wide[n / 2 - reach - 1])[3];
            assert_eq!(past, 0, "{sigma}: the one past it is clear");
        }
    }

    #[test]
    fn a_filter_reaches_as_far_as_its_blur_and_its_move() {
        assert_eq!(reach(Filter::Invert(1)), 0);
        assert_eq!(reach(Filter::Blur(0)), 0);
        let b = Boxes::of(5);
        assert_eq!(reach(Filter::Blur(5)), b.reach());
        let s = Filter::DropShadow {
            offset: (-9, 4),
            sigma: 5,
            color: Color::BLACK,
        };
        assert_eq!(reach(s), b.reach() + 9);
        let far = Filter::DropShadow {
            offset: (i32::MIN, 0),
            sigma: u32::MAX,
            color: Color::BLACK,
        };
        assert_eq!(reach(far), Boxes::of(1024).reach().saturating_add(1 << 31));
        assert_eq!(Boxes::of(u32::MAX), Boxes::of(1024));
    }
}
