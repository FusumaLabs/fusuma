//! A soft shadow of a rounded box, pixel by pixel: the alpha of a pixel follows from how far its middle is from the edge of
//! the box, so the shadow is drawn in one pass and fades smoothly, where stacked translucent boxes fade in steps and mix every
//! pixel a dozen times.
//!
//! Lengths are in half pixels (the middle of a pixel is then a whole number), and the fall-off is the smooth step from half
//! the blur outside an edge (nothing) to half the blur inside it (all of the colour), half at the edge: a shadow reaches
//! `blur / 2` past its box, which is what the toolkit keeps room for and redraws. A blurred box is the
//! product of that along x and along y (a blur is separable), which has no crease where two edges are equally near; round
//! corners take the distance from the corner's circle where that leaves less. Near enough to a blur, without one.

use fusuma_render::effects::Shadow;

/// The box of a shadow, in half pixels, and how soft its edge is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Soft {
    /// The middle of the box.
    cx: i64,
    cy: i64,
    /// Half its width and height.
    hw: i64,
    hh: i64,
    /// The radius of its corners.
    rad: i64,
    /// Half the blur: how far each side of an edge the fall-off reaches (0: a hard edge).
    blur: i64,
}

/// `alpha` scaled by `share` (0 to 256).
pub(crate) const fn scaled(share: u32, alpha: u8) -> u8 {
    ((share * alpha as u32 + 128) >> 8) as u8
}

impl Soft {
    /// The shadow of a box of `size` with its top left corner at `at` (device pixels, the shadow's offset counted in) and
    /// corners of `radius`; none when the spread leaves nothing of it.
    pub(crate) fn new(at: (i64, i64), size: (u32, u32), radius: u32, s: &Shadow) -> Option<Self> {
        let spread = i64::from(s.spread);
        let (w, h) = (
            i64::from(size.0) + 2 * spread,
            i64::from(size.1) + 2 * spread,
        );
        if w <= 0 || h <= 0 {
            return None;
        }
        // No shadow is softer than this: far past any screen, and it keeps the squares below small.
        let blur = i64::from(s.blur.min(4096));
        let rad = (i64::from(radius) + spread).clamp(0, w.min(h) / 2);
        Some(Self {
            cx: 2 * (at.0 - spread) + w,
            cy: 2 * (at.1 - spread) + h,
            hw: w,
            hh: h,
            rad: 2 * rad,
            // Half of it, in half pixels.
            blur,
        })
    }

    /// The pixels the shadow can reach: `(x0, y0, x1, y1)`.
    pub(crate) const fn reach(&self) -> (i64, i64, i64, i64) {
        (
            (self.cx - self.hw - self.blur).div_euclid(2),
            (self.cy - self.hh - self.blur).div_euclid(2),
            (self.cx + self.hw + self.blur + 1).div_euclid(2),
            (self.cy + self.hh + self.blur + 1).div_euclid(2),
        )
    }

    /// How far outside the circle of a corner a point is that lies `qx` and `qy` (both more than 0) past the straight parts.
    fn distance(&self, qx: i64, qy: i64) -> i64 {
        // Farther out along one side than the shadow reaches: nothing there, and no squares to take (a box may be anywhere an
        // `i32` can say, and a square of that leaves `i64`; the fuzzer found it).
        let far = self.rad + self.blur;
        if qx > far || qy > far {
            return self.blur;
        }
        let (qx, qy) = (qx as u64, qy as u64);
        let d = if far < 1 << 31 {
            (qx * qx + qy * qy).isqrt()
        } else {
            (u128::from(qx) * u128::from(qx) + u128::from(qy) * u128::from(qy)).isqrt() as u64
        };
        d as i64 - self.rad
    }

    /// The share of the colour (0 to 256) at a distance `d` outside one straight edge.
    fn share(&self, d: i64) -> u32 {
        if self.blur == 0 {
            return if d < 0 { 256 } else { 0 };
        }
        // 0 half the blur outside, 256 half the blur inside, then the smooth step of it.
        let t = ((self.blur - d) * 128 / self.blur).clamp(0, 256) as u32;
        (t * t * (768 - 2 * t)) >> 16
    }

    /// The share between two edges `half` each side of the middle, `off` from the middle: what the one edge lets through
    /// less what the other holds back.
    fn between(&self, off: i64, half: i64) -> u32 {
        (self.share(off - half) + self.share(-off - half)).saturating_sub(256)
    }

    /// How far row `y` is past the straight part of the box.
    const fn past_y(&self, y: i64) -> i64 {
        (2 * y + 1 - self.cy).abs() - (self.hh - self.rad)
    }

    /// The share of the colour that row `y` has where the sides count for nothing.
    fn down(&self, y: i64) -> u32 {
        self.between(2 * y + 1 - self.cy, self.hh)
    }

    /// What every pixel of row `y` shares: its share down the box, and how far it is past the straight part.
    pub(crate) fn row(&self, y: i64) -> (u32, i64) {
        (self.down(y), self.past_y(y))
    }

    /// The alpha of pixel `(x, y)` for a colour with `alpha`.
    #[cfg(test)]
    pub(crate) fn alpha(&self, x: i64, y: i64, alpha: u8) -> u8 {
        self.alpha_in(x, self.row(y), alpha)
    }

    /// The alpha of the pixel in column `x` of a `row` ([`row`](Self::row)) for a colour with `alpha`.
    pub(crate) fn alpha_in(&self, x: i64, (down, qy): (u32, i64), alpha: u8) -> u8 {
        let off = 2 * x + 1 - self.cx;
        let boxed = (self.between(off, self.hw) * down) >> 8;
        // Past the straight parts both ways: the corner, by its circle.
        let qx = off.abs() - (self.hw - self.rad);
        let share = if qx > 0 && qy > 0 {
            boxed.min(self.share(self.distance(qx, qy)))
        } else {
            boxed
        };
        scaled(share, alpha)
    }

    /// The columns `[a, b)` of row `y` that all have the same share of the colour, and that share: where the sides are half
    /// the blur away or more and no corner is near, only how far down the row is counts.
    pub(crate) fn flat(&self, y: i64) -> (i64, i64, u32) {
        let half = (self.hw - self.blur).min(self.hw - self.rad);
        if half <= 0 {
            return (0, 0, 0);
        }
        // The pixels whose middle is within `half` of the middle of the box.
        let a = (self.cx - half).div_euclid(2);
        let b = (self.cx + half + 1).div_euclid(2);
        (a, b.max(a), self.down(y))
    }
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
        Soft::new((20, 20), (40, 30), 6, &s).unwrap()
    }

    #[test]
    fn it_is_whole_deep_inside_half_at_the_edge_and_gone_half_the_blur_out() {
        let s = soft(16, 0);
        assert_eq!(s.alpha(40, 35, 255), 255);
        // The pixels on each side of the top edge are a little over and a little under half.
        let (inside, outside) = (s.alpha(40, 20, 255), s.alpha(40, 19, 255));
        assert!(
            (128..150).contains(&inside) && (105..128).contains(&outside),
            "{inside} {outside}"
        );
        // Half the blur past the box and no farther: what the toolkit redraws when the box goes.
        assert_eq!(s.alpha(40, 11, 255), 0);
        assert_eq!(s.alpha(40, 58, 255), 0);
        assert!(s.alpha(40, 13, 255) > 0 && s.alpha(40, 56, 255) > 0);
        assert_eq!(s.reach(), (12, 12, 68, 58));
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
        let round = Soft::new((20, 20), (40, 40), 14, &shadow).unwrap();
        let square = Soft::new((20, 20), (40, 40), 0, &shadow).unwrap();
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
            let Some(s) = Soft::new(at, size, radius, &shadow) else {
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
        assert_eq!(Soft::new((20, 20), (40, 30), 6, &none), None);
    }

    #[test]
    fn the_flat_part_of_a_row_has_the_alpha_of_every_pixel_in_it() {
        for (blur, spread) in [(0, 0), (4, 0), (12, 2), (60, -3), (3, 9), (7, 0)] {
            let s = soft(blur, spread);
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
                        "blur {blur} at {x}, {y}"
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
