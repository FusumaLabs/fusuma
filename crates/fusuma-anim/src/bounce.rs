//! Gravity and a floor: a thing dropped or thrown that bounces and comes to rest.

use crate::Fx;

const STEP_US: u32 = 4167;
/// One step in seconds, Q16.16 (4.167 ms).
const STEP_FX: i64 = 273;
const MAX_FRAME_MS: u32 = 100;
/// A bounce slower than this (units per second) is not a bounce: the thing lies on the floor.
const STOP_VEL: i64 = 8 << 16;
const MAX_VEL: i64 = 1_000_000 << 16;

/// A value pulled toward the floor by gravity, bouncing off it with some of its speed kept. Positions grow downward, like
/// screen coordinates: gravity is positive, and the floor is the largest value the thing reaches.
#[derive(Clone, Copy, Debug)]
pub struct Bounce {
    pos: i64,
    vel: i64,
    gravity: i64,
    floor: i64,
    keep: i64,
    rest: bool,
    carry_us: u32,
    bounces: u16,
}

impl Bounce {
    /// A thing at `start` thrown with `velocity` (units per second, positive is down), falling with `gravity` (units per
    /// second squared; 2 000 is a heavy drop on a phone) onto a floor at `floor`. `restitution` is the share of the speed kept at
    /// each bounce, from 0 (it lands and stays) to 1 (it bounces forever, which the rest rule does not allow: it is cut at 0.98).
    #[must_use]
    pub fn new(start: Fx, velocity: Fx, gravity: Fx, floor: Fx, restitution: Fx) -> Self {
        let floor = i64::from(floor.raw());
        let pos = i64::from(start.raw()).min(floor);
        let keep = i64::from(restitution.clamp(Fx::ZERO, Fx::from_ratio(98, 100)).raw());
        let mut b = Self {
            pos,
            vel: i64::from(velocity.raw()).clamp(-MAX_VEL, MAX_VEL),
            gravity: i64::from(gravity.max(Fx::ZERO).raw()),
            floor,
            keep,
            rest: false,
            carry_us: 0,
            bounces: 0,
        };
        b.settle();
        b
    }

    /// On the floor and too slow to leave it.
    fn settle(&mut self) {
        if self.pos >= self.floor && self.vel.abs() < STOP_VEL {
            self.pos = self.floor;
            self.vel = 0;
            self.rest = true;
        }
    }

    /// The current value.
    #[must_use]
    pub fn position(&self) -> Fx {
        Fx::from_raw(self.pos.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }

    /// The current speed in units per second (positive is down).
    #[must_use]
    pub fn velocity(&self) -> Fx {
        Fx::from_raw(self.vel.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }

    /// How many times it has hit the floor.
    #[must_use]
    pub const fn bounces(&self) -> u16 {
        self.bounces
    }

    /// Whether it lies still on the floor.
    #[must_use]
    pub const fn is_at_rest(&self) -> bool {
        self.rest
    }

    /// Moves the floor (a keyboard opens, a sheet rises); a thing resting on it falls again if the floor went down.
    pub fn set_floor(&mut self, floor: Fx) {
        self.floor = i64::from(floor.raw());
        if self.pos > self.floor {
            self.pos = self.floor;
        } else if self.pos < self.floor {
            self.rest = false;
        }
    }

    /// Advances by `dt_ms` milliseconds (at most 100 per call). Returns true while still moving.
    pub fn step(&mut self, dt_ms: u32) -> bool {
        if self.rest {
            return false;
        }
        let mut us = self.carry_us + dt_ms.min(MAX_FRAME_MS) * 1000;
        while us >= STEP_US && !self.rest {
            self.vel = (self.vel + ((self.gravity * STEP_FX) >> 16)).clamp(-MAX_VEL, MAX_VEL);
            self.pos += (self.vel * STEP_FX) >> 16;
            if self.pos >= self.floor {
                self.pos = self.floor;
                if self.vel > 0 {
                    self.bounces = self.bounces.saturating_add(1);
                    self.vel = -((self.vel * self.keep) >> 16);
                }
                // A bounce too small to see is the end of the motion: gravity would take it right back.
                if self.vel.abs() < STOP_VEL + ((self.gravity * STEP_FX) >> 16) {
                    self.vel = 0;
                }
                self.settle();
            }
            us -= STEP_US;
        }
        self.carry_us = if self.rest { 0 } else { us };
        !self.rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop_from(restitution: Fx) -> Bounce {
        Bounce::new(
            Fx::ZERO,
            Fx::ZERO,
            Fx::from_int(2000),
            core::hint::black_box(Fx::from_int(400)),
            core::hint::black_box(restitution),
        )
    }

    fn run(b: &mut Bounce, frame_ms: u32) -> u32 {
        let frame_ms = core::hint::black_box(frame_ms);
        let mut t = 0;
        while b.step(frame_ms) {
            t += frame_ms;
            assert!(t < 60_000, "never stops");
        }
        t
    }

    #[test]
    fn a_dropped_thing_falls_as_gravity_says_and_lands_when_it_reaches_the_floor() {
        let mut b = drop_from(Fx::HALF);
        // d = g t^2 / 2: 400 = 1000 t^2, t = 0.632 s; it has not landed at 0.5 s and has by 0.7 s.
        for _ in 0..31 {
            b.step(16);
        }
        assert_eq!(b.bounces(), 0);
        let y = b.position().to_f32();
        assert!((y - 250.0).abs() < 12.0, "after half a second: {y}");
        for _ in 0..12 {
            b.step(16);
        }
        assert!(b.bounces() >= 1);
    }

    #[test]
    fn it_rises_after_a_bounce_by_the_square_of_what_it_keeps_and_never_through_the_floor() {
        let mut b = drop_from(Fx::HALF);
        let mut top = f32::MAX;
        let mut landed = false;
        for _ in 0..400 {
            b.step(8);
            let y = b.position().to_f32();
            assert!(y <= 400.0, "through the floor: {y}");
            if b.bounces() == 1 {
                landed = true;
                top = top.min(y);
            }
        }
        // Half the speed is a quarter of the height: 400 falls to 400 - 100.
        assert!(landed && (top - 300.0).abs() < 12.0, "top {top}");
    }

    #[test]
    fn more_spring_means_more_bounces_and_none_means_it_stays() {
        let mut dead = drop_from(Fx::ZERO);
        run(&mut dead, 16);
        assert_eq!((dead.bounces(), dead.position()), (1, Fx::from_int(400)));
        let mut soft = drop_from(Fx::from_ratio(3, 10));
        let mut lively = drop_from(Fx::from_ratio(8, 10));
        let (ts, tl) = (run(&mut soft, 16), run(&mut lively, 16));
        assert!(
            lively.bounces() > soft.bounces() + 2,
            "{} {}",
            lively.bounces(),
            soft.bounces()
        );
        assert!(tl > ts);
        for b in [soft, lively] {
            assert!(b.is_at_rest());
            assert_eq!((b.position(), b.velocity()), (Fx::from_int(400), Fx::ZERO));
        }
    }

    #[test]
    fn a_perfect_spring_is_cut_short_of_one_and_still_stops() {
        let mut one = drop_from(Fx::ONE);
        let mut most = drop_from(Fx::from_ratio(98, 100));
        run(&mut one, 16);
        run(&mut most, 16);
        assert_eq!(one.bounces(), most.bounces());
        assert!(one.bounces() > 20);
    }

    #[test]
    fn negative_gravity_is_none() {
        let mut up = Bounce::new(
            Fx::from_int(100),
            Fx::from_int(-100),
            core::hint::black_box(Fx::from_int(-5000)),
            Fx::from_int(400),
            Fx::HALF,
        );
        for _ in 0..30 {
            up.step(core::hint::black_box(16));
        }
        assert!(
            (up.position().to_f32() - 52.0).abs() < 4.0,
            "{}",
            up.position().to_f32()
        );
    }

    #[test]
    fn the_last_hops_are_not_counted_forever() {
        let mut b = drop_from(Fx::from_ratio(8, 10));
        run(&mut b, 4);
        let n = b.bounces();
        assert!((12..=20).contains(&n), "{n}");
    }

    #[test]
    fn the_frame_length_hardly_changes_the_motion_and_a_long_frame_is_cut() {
        let at = |frame| {
            let mut b = drop_from(Fx::HALF);
            for _ in 0..(1000 / frame) {
                b.step(frame);
            }
            b.position().to_f32()
        };
        assert!((at(4) - at(33)).abs() < 15.0, "{} {}", at(4), at(33));
        // A pause of ten seconds counts as a tenth of one.
        let mut b = drop_from(Fx::HALF);
        b.step(10_000);
        assert!(b.position().to_f32() < 400.0 && b.bounces() <= 1);
    }

    #[test]
    fn a_throw_up_goes_up_first_a_start_below_the_floor_is_put_on_it_and_the_floor_can_move() {
        let mut b = Bounce::new(
            Fx::from_int(400),
            Fx::from_int(-1000),
            Fx::from_int(2000),
            Fx::from_int(400),
            Fx::HALF,
        );
        assert!(!b.is_at_rest());
        b.step(100);
        assert!(b.position().to_f32() < 350.0);
        let b = Bounce::new(
            Fx::from_int(900),
            Fx::ZERO,
            Fx::from_int(2000),
            Fx::from_int(400),
            Fx::HALF,
        );
        assert!(b.is_at_rest() && b.position() == Fx::from_int(400));
        // Resting, and the floor goes down: it falls to the new floor.
        let mut b = b;
        b.set_floor(Fx::from_int(600));
        assert!(!b.is_at_rest());
        run(&mut b, 16);
        assert_eq!(b.position(), Fx::from_int(600));
        // And up: it is lifted to it.
        b.set_floor(Fx::from_int(500));
        assert_eq!(b.position(), Fx::from_int(500));
    }

    #[test]
    fn no_gravity_no_bounce_and_absurd_numbers_do_not_panic() {
        let mut b = Bounce::new(
            Fx::ZERO,
            Fx::from_int(100),
            Fx::ZERO,
            Fx::from_int(1000),
            Fx::HALF,
        );
        for _ in 0..50 {
            b.step(16);
        }
        assert!(
            (b.position().to_f32() - 80.0).abs() < 2.0,
            "{}",
            b.position().to_f32()
        );
        assert_eq!(b.bounces(), 0);
        let mut b = Bounce::new(
            core::hint::black_box(Fx::MIN),
            Fx::MAX,
            Fx::MAX,
            Fx::MAX,
            Fx::MAX,
        );
        for _ in 0..200 {
            b.step(100);
        }
        let mut b = Bounce::new(
            Fx::MAX,
            Fx::MIN,
            Fx::from_int(-5),
            Fx::MIN,
            Fx::from_int(-3),
        );
        for _ in 0..200 {
            b.step(100);
        }
    }
}
