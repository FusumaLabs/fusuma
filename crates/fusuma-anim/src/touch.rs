//! The velocity of a finger, from where it has been: what a fling or a throw starts with.

use crate::Fx;

/// How many samples are kept.
const KEPT: usize = 8;
/// Samples older than this (ms) before the newest do not count: the finger may have stopped.
const WINDOW_MS: u32 = 100;
/// A pause this long (ms) before the release means the finger was holding still.
const STILL_MS: u32 = 60;

/// A short history of where a finger was and when, and the speed it was going at the end.
#[derive(Clone, Copy, Debug, Default)]
pub struct Touch {
    at: [(u32, i32); KEPT],
    len: usize,
}

impl Touch {
    /// An empty history.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            at: [(0, 0); KEPT],
            len: 0,
        }
    }

    /// Forgets everything (a new touch begins).
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// The finger is at `position` at `time_ms` (any clock that only grows). A sample that is not later than the last one
    /// replaces it.
    pub fn push(&mut self, time_ms: u32, position: i32) {
        if self.len > 0 && time_ms <= self.at[self.len - 1].0 {
            self.at[self.len - 1] = (self.at[self.len - 1].0, position);
            return;
        }
        if self.len == KEPT {
            self.at.copy_within(1.., 0);
            self.len -= 1;
        }
        self.at[self.len] = (time_ms, position);
        self.len += 1;
    }

    /// The speed in units per second at `now_ms` (when the finger lifted): a straight line through the samples of the last
    /// 100 ms (least squares), or 0 if there are fewer than two, or the finger had been still for 60 ms.
    #[must_use]
    pub fn velocity(&self, now_ms: u32) -> Fx {
        if self.len < 2 {
            return Fx::ZERO;
        }
        let (newest, _) = self.at[self.len - 1];
        if now_ms.saturating_sub(newest) >= STILL_MS {
            return Fx::ZERO;
        }
        let from = self.at[..self.len]
            .iter()
            .position(|&(t, _)| newest - t <= WINDOW_MS)
            .unwrap_or(self.len - 1);
        let s = &self.at[from..self.len];
        if s.len() < 2 {
            return Fx::ZERO;
        }
        // Slope of position over time, with the time taken from the newest sample (so the numbers stay small).
        let n = s.len() as i64;
        let (mut st, mut sp, mut stt, mut stp) = (0i64, 0i64, 0i64, 0i64);
        for &(t, p) in s {
            let (t, p) = (i64::from(t) - i64::from(newest), i64::from(p));
            st += t;
            sp += p;
            stt += t * t;
            stp += t * p;
        }
        let den = n * stt - st * st;
        // The samples have different times (`push` sees to that), so this is above zero.
        // Units per millisecond times 1000, in Q16.16.
        let v = (((n * stp - st * sp) * 1000) << 16) / den;
        Fx::from_raw(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(speed: i32, count: u32, every: u32) -> Touch {
        let mut t = Touch::new();
        for i in 0..count {
            t.push(1000 + i * every, 50 + speed * (i * every) as i32 / 1000);
        }
        t
    }

    #[test]
    fn a_steady_finger_has_its_speed_either_way() {
        let t = line(500, 6, 16);
        assert!(
            (t.velocity(1080).to_f32() - 500.0).abs() < 2.0,
            "{}",
            t.velocity(1080).to_f32()
        );
        let t = line(-800, 6, 16);
        assert!(
            (t.velocity(1080).to_f32() + 800.0).abs() < 6.0,
            "{}",
            t.velocity(1080).to_f32()
        );
    }

    #[test]
    fn only_the_last_hundred_milliseconds_count() {
        // Slow for a second, then fast: the fast end is the speed.
        let mut t = Touch::new();
        for i in 0..4 {
            t.push(i * 100, i as i32 * 10);
        }
        for i in 0..5 {
            t.push(400 + i * 16, 30 + i as i32 * 16);
        }
        let v = t.velocity(464).to_f32();
        assert!((v - 1000.0).abs() < 80.0, "{v}");
    }

    #[test]
    fn a_finger_that_stopped_or_has_one_sample_has_no_speed() {
        let t = line(500, 6, 16);
        assert_eq!(t.velocity(1080 + 60), Fx::ZERO);
        assert!(t.velocity(1080 + 59) != Fx::ZERO);
        let mut one = Touch::new();
        one.push(5, 5);
        assert_eq!(one.velocity(6), Fx::ZERO);
        assert_eq!(Touch::new().velocity(0), Fx::ZERO);
        let mut two_far = Touch::new();
        two_far.push(0, 0);
        two_far.push(500, 500);
        assert_eq!(
            two_far.velocity(500),
            Fx::ZERO,
            "the first is out of the window"
        );
    }

    #[test]
    fn it_keeps_the_last_eight_clears_and_replaces_a_sample_at_the_same_time() {
        let mut t = Touch::new();
        for i in 0..20 {
            t.push(i * 10, i as i32 * 5);
        }
        assert!((t.velocity(190).to_f32() - 500.0).abs() < 2.0);
        t.push(190, 95 + 10);
        assert!(t.velocity(190).to_f32() > 500.0, "the newest was replaced");
        t.clear();
        assert_eq!(t.velocity(190), Fx::ZERO);
        // Same time twice: the second is the position then, not a third sample.
        let mut t = Touch::new();
        t.push(0, 0);
        t.push(0, 100);
        t.push(10, 0);
        assert_eq!(t.velocity(10).to_f32(), -10_000.0);
    }

    #[test]
    fn a_wrap_of_the_clock_and_huge_positions_do_not_panic() {
        let mut t = Touch::new();
        t.push(u32::MAX - 10, i32::MIN);
        t.push(u32::MAX - 5, i32::MAX);
        t.push(3, 0);
        let _ = t.velocity(5);
        let mut t = Touch::new();
        t.push(0, i32::MIN);
        t.push(1, i32::MAX);
        let _ = t.velocity(1);
    }
}
