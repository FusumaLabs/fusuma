//! Numbers on an axis: a range widened to round numbers, and the way a number is written next to it.

/// An axis from `lo` to `hi`, with a tick every `step`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// The first tick (a multiple of `step`).
    pub lo: f32,
    /// The last tick (a multiple of `step`).
    pub hi: f32,
    /// The distance between ticks: 1, 2 or 5 times a power of ten.
    pub step: f32,
}

/// The most ticks an axis has.
pub const MAX_TICKS: usize = 256;

/// The largest number an axis is made for; data beyond it (either way) is held here, so the span of an axis is a number that
/// can be divided.
pub const LIMIT: f32 = 1e30;

impl Axis {
    /// Where `v` lies on the axis: 0 at `lo`, 1 at `hi`.
    #[must_use]
    pub fn unit(&self, v: f32) -> f32 {
        let span = self.hi - self.lo;
        if span > 0.0 {
            (v - self.lo) / span
        } else {
            0.5
        }
    }

    /// How many ticks there are: never more than [`MAX_TICKS`], whatever the fields hold (they are public, so an axis made by
    /// hand can have a span without end or a step next to nothing).
    #[must_use]
    pub fn ticks(&self) -> usize {
        if self.step > 0.0 {
            // A float as `usize` is held at the ends of `usize` (and not a number is 0), so only the `+ 1` could overflow.
            let intervals = ((self.hi - self.lo) / self.step).round() as usize;
            intervals.min(MAX_TICKS - 1) + 1
        } else {
            1
        }
    }

    /// The `i`-th tick.
    #[must_use]
    pub fn tick(&self, i: usize) -> f32 {
        self.lo + self.step * i as f32
    }
}

/// A step that is 1, 2 or 5 times a power of ten and gives about `target` intervals over `range`.
#[must_use]
pub fn nice_step(range: f32, target: u32) -> f32 {
    if !range.is_finite() || range <= 0.0 || target == 0 {
        return 1.0;
    }
    let raw = range / target as f32;
    let mag = 10f32.powi(raw.log10().floor() as i32);
    let n = raw / mag;
    let m = if n < 1.5 {
        1.0
    } else if n < 3.0 {
        2.0
    } else if n < 7.0 {
        5.0
    } else {
        10.0
    };
    let step = m * mag;
    // A range next to nothing cut into many parts is less than the smallest `f32`: one interval then, the range itself.
    if step > 0.0 && step.is_finite() {
        step
    } else {
        range
    }
}

/// An axis that holds `lo..=hi` with round ticks, about `target` intervals. A range that is empty, or not a number, gets one
/// that can be drawn; one beyond [`LIMIT`] is held at it.
///
/// ```
/// let a = fusuma_charts::axis(3.0, 97.0, 4);
/// assert_eq!((a.lo, a.hi, a.step), (0.0, 100.0, 20.0));
/// ```
#[must_use]
pub fn axis(lo: f32, hi: f32, target: u32) -> Axis {
    let (mut lo, mut hi) = if lo.is_finite() && hi.is_finite() && lo <= hi {
        (lo.clamp(-LIMIT, LIMIT), hi.clamp(-LIMIT, LIMIT))
    } else {
        (0.0, 1.0)
    };
    if (hi - lo).abs() < f32::EPSILON {
        // One value: room on both sides (and the zero line when it is 0).
        if lo == 0.0 {
            hi = 1.0;
        } else {
            let pad = lo.abs() * 0.5;
            lo -= pad;
            hi += pad;
        }
    }
    let step = nice_step(hi - lo, target);
    let round = Axis {
        lo: (lo / step).floor() * step,
        hi: (hi / step).ceil() * step,
        step,
    };
    if round.lo.is_finite() && round.hi.is_finite() && round.lo < round.hi {
        round
    } else if lo < hi {
        // Too close together, that far from zero, to be rounded: the range as it is, in one interval.
        Axis {
            lo,
            hi,
            step: hi - lo,
        }
    } else {
        Axis {
            lo: 0.0,
            hi: 1.0,
            step: 1.0,
        }
    }
}

/// A number as short as it can be on an axis whose ticks are `step` apart: no decimals for whole steps, and `k` for thousands.
///
/// ```
/// assert_eq!(fusuma_charts::format_value(1500.0, 500.0), "1500");
/// assert_eq!(fusuma_charts::format_value(0.25, 0.05), "0.25");
/// assert_eq!(fusuma_charts::format_value(12_000.0, 2_000.0), "12k");
/// ```
#[must_use]
pub fn format_value(v: f32, step: f32) -> String {
    if !v.is_finite() {
        return String::from("-");
    }
    let a = v.abs();
    if a >= 10_000.0 {
        let k = v / 1000.0;
        let s = if (k - k.round()).abs() < 0.05 {
            format!("{}", k.round() as i64)
        } else {
            format!("{k:.1}")
        };
        return format!("{s}k");
    }
    let decimals = if step >= 1.0 || step <= 0.0 || !step.is_finite() {
        0
    } else {
        ((-step.log10()).ceil() as usize).min(3)
    };
    let s = format!("{v:.decimals$}");
    if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') {
        s[1..].to_string()
    } else {
        s
    }
}

/// A number as it is read in a tooltip: whole numbers as they are, others with one or two decimals, no trailing zeros.
///
/// ```
/// assert_eq!(fusuma_charts::format_exact(42.0), "42");
/// assert_eq!(fusuma_charts::format_exact(3.3456), "3.35");
/// assert_eq!(fusuma_charts::format_exact(12.5), "12.5");
/// ```
#[must_use]
pub fn format_exact(v: f32) -> String {
    if !v.is_finite() {
        return String::from("-");
    }
    let d = if v.abs() >= 100.0 {
        0
    } else if v.abs() >= 10.0 {
        1
    } else {
        2
    };
    let mut s = format!("{v:.d$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { String::from("0") } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_one_two_or_five_times_a_power_of_ten() {
        for (range, want) in [
            (100.0, 20.0),
            (97.0, 20.0),
            (10.0, 2.0),
            (1.0, 0.2),
            (0.3, 0.05),
            (1000.0, 200.0),
            (7.0, 1.0),
            (40.0, 10.0),
        ] {
            let got = nice_step(range, 5);
            assert!((got - want).abs() < want * 1e-4, "{range}: {got}");
        }
        assert_eq!(nice_step(0.0, 4), 1.0);
        assert_eq!(nice_step(f32::NAN, 4), 1.0);
        assert_eq!(nice_step(10.0, 0), 1.0);
        // The smallest `f32` cannot be cut: the step is the range itself.
        let least = f32::from_bits(1);
        assert_eq!(nice_step(least, 1000), least, "too small to cut");
        let small = nice_step(2e-40, 1000);
        assert!(small > 0.0 && small <= 2e-40, "{small:e}");
    }

    #[test]
    fn an_axis_holds_the_data_and_ends_on_ticks() {
        for (lo, hi) in [(3.0, 97.0), (-4.2, 8.8), (0.01, 0.4), (120.0, 135.0)] {
            let a = axis(lo, hi, 4);
            assert!(a.lo <= lo && a.hi >= hi, "{a:?} must hold {lo}..{hi}");
            assert!(((a.lo / a.step).round() * a.step - a.lo).abs() < a.step * 1e-3);
            assert_eq!(a.tick(0), a.lo);
            assert!((a.tick(a.ticks() - 1) - a.hi).abs() < a.step * 1e-3);
        }
    }

    #[test]
    fn an_empty_or_broken_range_still_makes_an_axis() {
        let a = axis(5.0, 5.0, 4);
        assert!(a.lo < 5.0 && a.hi > 5.0);
        let z = axis(0.0, 0.0, 4);
        assert!(z.hi > z.lo);
        let n = axis(f32::NAN, 1.0, 4);
        assert_eq!((n.lo, n.hi), (0.0, 1.0));
        let r = axis(9.0, 2.0, 4);
        assert_eq!((r.lo, r.hi), (0.0, 1.0));
    }

    /// Found by drawing every kind of chart with `f32::MAX` and `-f32::MAX` in its data: the span was infinite, the count of
    /// ticks the largest `usize`, and `+ 1` overflowed.
    #[test]
    fn numbers_at_the_ends_of_f32_still_make_an_axis_with_a_few_ticks() {
        for (lo, hi) in [
            (-f32::MAX, f32::MAX),
            (0.0, f32::MAX),
            (-f32::MAX, 0.0),
            (3e38, 3.2e38),
            (1e30, 1.000_001e30),
            (1e-40, 3e-40),
            (f32::MIN_POSITIVE / 4.0, f32::MIN_POSITIVE / 4.0),
            (1e30, 1.000_000_1e30),
            (16_777_216.0, 16_777_218.0),
        ] {
            for target in [1, 4, 5, 1000] {
                let a = axis(lo, hi, target);
                assert!(
                    a.lo.is_finite() && a.hi.is_finite() && a.step > 0.0,
                    "{a:?}"
                );
                assert!(a.lo < a.hi, "{a:?}");
                assert!((1..=MAX_TICKS).contains(&a.ticks()), "{a:?}");
                assert!(a.tick(a.ticks() - 1).is_finite());
                assert!(
                    a.lo.abs() <= LIMIT * 4.0 && a.hi.abs() <= LIMIT * 4.0,
                    "{a:?}"
                );
            }
        }
        assert_eq!(axis(-f32::MAX, f32::MAX, 4).ticks(), 5);
        // Next to each other and far from zero: rounding to a step puts both on one number, so the range is kept as it is.
        for (lo, hi, target) in [
            (-1.010_438_3e3_f32, -1.010_438_23e3_f32, 1),
            (-7.148_145e27, -7.148_144_6e27, 4),
            (1.501_565_7e9, 1.501_565_8e9, 5),
        ] {
            assert!(lo < hi);
            let a = axis(lo, hi, target);
            assert_eq!((a.lo, a.hi, a.ticks()), (lo, hi, 2), "{a:?}");
        }
        // An axis made by hand.
        let by_hand = |lo, hi, step| Axis { lo, hi, step }.ticks();
        assert_eq!(by_hand(-f32::MAX, f32::MAX, 1.0), MAX_TICKS);
        assert_eq!(by_hand(0.0, f32::INFINITY, 1.0), MAX_TICKS);
        assert_eq!(by_hand(0.0, 1.0, f32::MIN_POSITIVE), MAX_TICKS);
        assert_eq!(by_hand(0.0, 255.0, 1.0), MAX_TICKS);
        assert_eq!(by_hand(0.0, 254.0, 1.0), 255);
        assert_eq!(by_hand(0.0, f32::NAN, 1.0), 1);
        assert_eq!(by_hand(0.0, 1.0, 0.0), 1);
    }

    #[test]
    fn unit_maps_the_axis_onto_zero_to_one() {
        let a = axis(0.0, 100.0, 5);
        assert_eq!(a.unit(0.0), 0.0);
        assert_eq!(a.unit(100.0), 1.0);
        assert!((a.unit(25.0) - 0.25).abs() < 1e-6);
        let flat = Axis {
            lo: 1.0,
            hi: 1.0,
            step: 1.0,
        };
        assert_eq!(flat.unit(1.0), 0.5);
    }

    #[test]
    fn a_tooltip_number_has_no_trailing_zeros() {
        for (v, want) in [
            (42.0, "42"),
            (3.3456, "3.35"),
            (12.5, "12.5"),
            (12.04, "12"),
            (1234.6, "1235"),
            (-0.001, "0"),
            (0.5, "0.5"),
            (100.0, "100"),
        ] {
            assert_eq!(format_exact(v), want, "{v}");
        }
        assert_eq!(format_exact(f32::INFINITY), "-");
    }

    #[test]
    fn numbers_are_written_short() {
        assert_eq!(format_value(0.0, 20.0), "0");
        assert_eq!(format_value(40.0, 20.0), "40");
        assert_eq!(format_value(0.5, 0.1), "0.5");
        assert_eq!(format_value(0.25, 0.05), "0.25");
        assert_eq!(format_value(-0.0, 0.1), "0.0");
        assert_eq!(format_value(-0.001, 1.0), "0");
        assert_eq!(format_value(12_000.0, 2_000.0), "12k");
        assert_eq!(format_value(12_500.0, 2_500.0), "12.5k");
        assert_eq!(format_value(f32::NAN, 1.0), "-");
    }
}
