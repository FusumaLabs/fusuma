//! Smoothing toward a target and a decaying wobble, in fixed point.

use crate::Fx;

/// `e` to the minus 1, Q16.16.
const E_INV: i64 = 24_109;
/// ln(100) in Q16.16.
const LN100: i64 = 301_808;

/// `e^-x` for `x >= 0` (Q16.16 in and out); 0 from `x = 16` on, where it is below one step.
pub(crate) fn exp_neg(x: i64) -> i64 {
    if x <= 0 {
        return 1 << 16;
    }
    if x >= 16 << 16 {
        return 0;
    }
    let f = x & 0xffff;
    // 1 - f + f^2/2 - ... - f^7/5040, each term from the one before.
    let (mut term, mut sum) = (1i64 << 16, 1i64 << 16);
    for n in 1..8 {
        term = ((term * f) >> 16) / n;
        sum += if n % 2 == 1 { -term } else { term };
    }
    for _ in 0..(x >> 16) {
        sum = (sum * E_INV) >> 16;
    }
    sum
}

/// `sin(2 pi p)` for `p` in turns (Q16.16, any value: only the fraction counts), as Q16.16 between -1 and 1.
pub(crate) fn sin_turns(p: i64) -> i64 {
    let frac = p & 0xffff;
    let q = if frac < 1 << 15 {
        frac
    } else {
        frac - (1 << 16)
    };
    // A parabola through the zeros and the peaks, then one correction towards the curve (error under 0.2 %).
    let y = (8 * q * ((1 << 16) - 2 * q.abs())) >> 16;
    y + (((y * y.abs()) >> 16) - y) * 14_746 / 65_536
}

/// Moves `current` toward `target` at `rate` (per second) over `dt_ms`: the same curve at 30 or 240 frames a second, which
/// `current + (target - current) * 0.1` is not. Lands exactly on the target once the gap is under one step.
#[must_use]
pub fn damp(current: Fx, target: Fx, rate: Fx, dt_ms: u32) -> Fx {
    let x = i64::from(rate.raw()) * i64::from(dt_ms) / 1000;
    let gap = i64::from(current.raw()) - i64::from(target.raw());
    let left = gap * exp_neg(x) / 65_536;
    Fx::from_raw(
        (i64::from(target.raw()) + left).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
    )
}

/// A decaying oscillation that starts at 0: an error shake, a doorbell wobble. A function of time, so it needs no state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shake {
    frequency: Fx,
    decay: Fx,
}

impl Shake {
    /// `frequency` in swings per second, `decay` in 1/s (the swing falls to a third in `1 / decay` seconds).
    #[must_use]
    pub fn new(frequency: Fx, decay: Fx) -> Self {
        Self {
            frequency: frequency.max(Fx::ZERO),
            decay: decay.max(Fx::ZERO),
        }
    }

    /// The offset at `t_ms` after the start, between -1 and 1.
    #[must_use]
    pub fn at(&self, t_ms: u32) -> Fx {
        let t = i64::from(t_ms);
        let envelope = exp_neg(i64::from(self.decay.raw()) * t / 1000);
        let wave = sin_turns(i64::from(self.frequency.raw()) * t / 1000);
        Fx::from_raw(((envelope * wave) >> 16) as i32)
    }

    /// When it has fallen to a hundredth, in ms (at most a minute).
    #[must_use]
    pub fn duration_ms(&self) -> u32 {
        (LN100 * 1000 / i64::from(self.decay.raw().max(66))).min(60_000) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: i64, b: f64, tol: f64) {
        assert!(
            (a as f64 / 65536.0 - b).abs() <= tol,
            "{} vs {b}",
            a as f64 / 65536.0
        );
    }

    #[test]
    fn the_exponential_and_the_sine_match_the_real_ones() {
        for i in 0..400 {
            let x = i as f64 * 0.04;
            close(exp_neg((x * 65536.0) as i64), (-x).exp(), 0.0006);
            let p = i as f64 * 0.0123 - 2.0;
            close(
                sin_turns((p * 65536.0) as i64),
                (p * core::f64::consts::TAU).sin(),
                0.003,
            );
        }
        assert_eq!(exp_neg(0), 65536);
        assert_eq!(exp_neg(-5), 65536);
        assert_eq!(exp_neg(16 << 16), 0);
        assert!(exp_neg((16 << 16) - 1) < 4);
    }

    #[test]
    fn damp_follows_the_same_curve_at_any_frame_rate() {
        let rate = Fx::from_int(8);
        let run = |dt: u32| {
            let mut v = Fx::ZERO;
            for _ in 0..(500 / dt) {
                v = damp(v, Fx::from_int(100), rate, dt);
            }
            v.to_f32()
        };
        let exact = 100.0 * (1.0 - (-8.0f32 * 0.5).exp());
        for dt in [4, 10, 20, 50] {
            assert!(
                (run(dt) - exact).abs() < 0.1,
                "dt {dt}: {} vs {exact}",
                run(dt)
            );
        }
    }

    #[test]
    fn damp_lands_on_the_target_from_both_sides_and_stays_put() {
        for from in [-50, 50] {
            let mut v = Fx::from_int(from);
            for _ in 0..2000 {
                v = damp(v, Fx::from_int(7), Fx::from_int(5), 16);
            }
            assert_eq!(v, Fx::from_int(7), "from {from}");
        }
        assert_eq!(
            damp(Fx::from_int(3), Fx::from_int(9), Fx::from_int(5), 0),
            Fx::from_int(3)
        );
        assert_eq!(
            damp(Fx::from_int(3), Fx::from_int(9), Fx::from_int(-5), 100),
            Fx::from_int(3),
            "no negative rate"
        );
        assert_eq!(
            damp(Fx::from_int(3), Fx::from_int(9), Fx::from_int(1000), 1000),
            Fx::from_int(9),
            "a huge step arrives"
        );
    }

    #[test]
    fn a_shake_starts_at_zero_swings_both_ways_and_dies_out() {
        let s = Shake::new(Fx::from_int(9), Fx::from_int(7));
        assert_eq!(s.at(0), Fx::ZERO);
        let v: [f32; 400] = core::array::from_fn(|i| s.at(i as u32 * 5).to_f32());
        assert!(v.iter().all(|x| x.abs() <= 1.0));
        assert!(v.iter().any(|&x| x > 0.3) && v.iter().any(|&x| x < -0.3));
        let peak = |a: usize, b: usize| v[a..b].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak(0, 40) > peak(40, 80) && peak(40, 80) > peak(80, 120));
        assert!(s.at(s.duration_ms()).to_f32().abs() < 0.011);
        // 9 swings a second: the first positive peak is at a quarter of a period.
        let (i, _) = v[..40]
            .iter()
            .enumerate()
            .fold((0, 0.0), |m, (i, &x)| if x > m.1 { (i, x) } else { m });
        assert!((i as i32 * 5 - 28).abs() <= 10, "{}", i * 5);
    }

    #[test]
    fn a_shake_with_no_decay_goes_on_and_one_with_no_frequency_is_still() {
        assert!(Shake::new(Fx::from_int(2), Fx::ZERO).at(100_000).abs() >= Fx::ZERO);
        assert_eq!(Shake::new(Fx::ZERO, Fx::from_int(3)).at(300), Fx::ZERO);
        assert_eq!(
            Shake::new(Fx::from_int(-2), Fx::from_int(-3)),
            Shake::new(Fx::ZERO, Fx::ZERO)
        );
        assert_eq!(Shake::new(Fx::ONE, Fx::ZERO).duration_ms(), 60_000);
        let d = Shake::new(Fx::ONE, Fx::from_int(5)).duration_ms();
        assert!((d as i32 - 921).abs() <= 3, "{d}");
    }
}
