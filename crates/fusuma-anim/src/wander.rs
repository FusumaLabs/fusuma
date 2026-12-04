//! Smooth, endless, deterministic motion for idle screens and live demos: functions of time, so any clock drives them.

use crate::Fx;

/// Q16.16 in -1..1 for lattice point `n` of stream `key`.
fn lattice(n: i64, key: u32) -> i64 {
    let mut x = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ u64::from(key).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 29;
    ((x >> 40) as i64 >> 7) - 65_536
}

/// A wander in -1..1 at `t_ms`: it glides to a new random value about every two seconds and settles there for a moment; the
/// values change, they do not swing to and fro. Each `key` has a path of its own.
#[must_use]
pub fn wander(t_ms: u32, key: u32) -> Fx {
    // 0.4 to 0.6 lattice points a second, and a start that depends on the key.
    let rate = 26_214 + lattice(-1, key).abs() / 5;
    let x = i64::from(t_ms) * rate / 1000;
    let (n, f) = (x >> 16, x & 0xffff);
    // The quintic that has no slope at either end.
    let s =
        f * (f * (f * (f * 6 - (15 << 16)) / 65_536 + (10 << 16)) / 65_536) / 65_536 * f / 65_536;
    let (a, b) = (lattice(n, key), lattice(n + 1, key));
    Fx::from_raw((a + (b - a) * s / 65_536) as i32)
}

/// [`wander`] mapped onto `lo..=hi`.
#[must_use]
pub fn wander_between(t_ms: u32, key: u32, lo: Fx, hi: Fx) -> Fx {
    let unit = (i64::from(wander(t_ms, key).raw()) + 65_536) / 2;
    lo.lerp(hi, Fx::from_raw(unit as i32))
}

/// A live series shaped like `base`: each value glides within a fifth of the series' range around its own, on its own
/// schedule, so the shape stays recognisable while the numbers change. It never goes below 0 if `base` does not. Writes
/// as many values as fit in `out` and `base` both.
pub fn drift(base: &[Fx], t_ms: u32, key: u32, out: &mut [Fx]) {
    let lo = base.iter().copied().fold(Fx::MAX, Fx::min);
    let hi = base.iter().copied().fold(Fx::MIN, Fx::max);
    let span = if hi.raw() > lo.raw() {
        hi - lo
    } else {
        Fx::from_raw(hi.abs().raw() / 2).max(Fx::ONE)
    };
    let amp = Fx::from_raw(span.raw() / 5);
    let floor = if lo >= Fx::ZERO {
        (lo - amp).max(Fx::ZERO)
    } else {
        lo - amp
    };
    for (i, (o, &b)) in out.iter_mut().zip(base).enumerate() {
        let k = key
            .wrapping_mul(31)
            .wrapping_add((i as u32).wrapping_mul(1_618));
        let w = wander(t_ms, k);
        *o = (b + amp * w).max(floor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wanders_stay_in_range_differ_per_key_and_repeat() {
        for i in 0..400 {
            let t = i * 370;
            assert!(wander(t, 3).abs() <= Fx::ONE);
            let v = wander_between(t, 1, Fx::from_int(10), Fx::from_int(20));
            assert!(v >= Fx::from_int(10) && v <= Fx::from_int(20));
        }
        assert_ne!(wander(1000, 1), wander(1000, 2));
        assert_eq!(wander(1234, 9), wander(1234, 9));
    }

    #[test]
    fn a_wander_is_smooth_and_settles_on_many_values() {
        let vs: [f32; 4000] = core::array::from_fn(|i| wander(i as u32 * 5, 5).to_f32());
        assert!(vs.windows(2).all(|w| (w[1] - w[0]).abs() < 0.05), "smooth");
        let mut stops = [0.0f32; 64];
        let mut n = 0;
        for w in vs.windows(3) {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            if a * b <= 0.0
                && a.abs() + b.abs() > 0.0
                && n < 64
                && (n == 0 || (stops[n - 1] - w[1]).abs() >= 0.05)
            {
                stops[n] = w[1];
                n += 1;
            }
        }
        assert!(n >= 6, "{n}");
        let hi = stops[..n].iter().fold(f32::MIN, |m, &v| m.max(v));
        let lo = stops[..n].iter().fold(f32::MAX, |m, &v| m.min(v));
        assert!(hi - lo > 0.5);
        // It uses the range, and moves on within a few seconds.
        assert!(vs.iter().any(|&v| v > 0.5) && vs.iter().any(|&v| v < -0.5));
    }

    #[test]
    fn a_drift_keeps_its_shape_and_each_value_moves_on_its_own() {
        let base = [2, 8, 5, 3].map(Fx::from_int);
        let (mut a, mut b) = ([Fx::ZERO; 4], [Fx::ZERO; 4]);
        drift(&base, 0, 1, &mut a);
        drift(&base, 3000, 1, &mut b);
        for (v, o) in a.iter().zip(base) {
            assert!((*v - o).abs() <= Fx::from_ratio(12, 10) + Fx::from_raw(2) && *v >= Fx::ZERO);
        }
        assert_ne!(a, b);
        let d: [Fx; 4] = core::array::from_fn(|i| b[i] - a[i]);
        assert!(
            d.windows(2)
                .any(|w| (w[0] - w[1]).abs() > Fx::from_ratio(1, 20))
        );
        let mut one = [Fx::ZERO];
        drift(&[Fx::from_int(100)], 1000, 2, &mut one);
        assert!(one[0] > Fx::ZERO);
        let mut flat = [Fx::ZERO; 2];
        drift(&[Fx::ZERO; 2], 1000, 2, &mut flat);
        assert!(
            flat.iter()
                .all(|v| v.abs() <= Fx::from_ratio(1, 5) + Fx::from_raw(2))
                && flat.iter().all(|v| *v >= Fx::ZERO)
        );
        let mut big = [Fx::ZERO; 2];
        drift(&[Fx::from_int(100); 2], 5000, 4, &mut big);
        assert!(
            big.iter()
                .all(|v| (*v - Fx::from_int(100)).abs() <= Fx::from_int(10) + Fx::from_raw(2))
        );
        let low = [Fx::ZERO, Fx::from_int(100)];
        let mut out = [Fx::ZERO; 2];
        let mut dipped = false;
        for t in 0..200 {
            drift(&low, t * 700, 6, &mut out);
            assert!(out[0] >= Fx::ZERO);
            dipped |= out[0] == Fx::ZERO;
        }
        assert!(dipped, "it presses against the floor");
        drift(&[], 1, 1, &mut []);
        let mut short = [Fx::from_int(77); 1];
        drift(&base, 0, 1, &mut short);
        assert_eq!(short[0], a[0]);
        let mut neg = [Fx::ZERO; 2];
        drift(&[Fx::from_int(-10), Fx::from_int(-4)], 7000, 3, &mut neg);
        assert!(neg[0] < Fx::ZERO);
    }
}
