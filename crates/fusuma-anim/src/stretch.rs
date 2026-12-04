//! A span whose edges lead and trail: it stretches across the gap, then catches up.

use crate::{Fx, Spring, SpringConfig};

/// A span `(x, width)` following a target span on two springs: the edge in the direction of travel runs ahead of the other.
/// For a tab indicator or a selection that should look like it is pulled along.
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    lead: SpringConfig,
    trail: SpringConfig,
    left: Spring,
    right: Spring,
}

impl Stretch {
    /// At rest on `(x, width)`; the leading edge on `lead`, the trailing one on `trail`.
    #[must_use]
    pub fn new(lead: SpringConfig, trail: SpringConfig, x: Fx, width: Fx) -> Self {
        Self {
            lead,
            trail,
            left: Spring::new(trail, x),
            right: Spring::new(trail, x + width),
        }
    }

    /// Springs that take about `response_ms` (see [`SpringConfig::from_response`]): the leading edge 1.6 times as fast,
    /// the trailing one a little slower.
    #[must_use]
    pub fn from_response(response_ms: u32, damping_ratio: Fx, x: Fx, width: Fx) -> Self {
        Self::new(
            SpringConfig::from_response(response_ms * 10 / 16, damping_ratio),
            SpringConfig::from_response(response_ms * 115 / 100, damping_ratio),
            x,
            width,
        )
    }

    /// Heads for `(x, width)`. Both edges keep their position and speed; which of them leads is decided by the direction.
    pub fn to(&mut self, x: Fx, width: Fx) {
        let right = x + width;
        if x == self.left.target() && right == self.right.target() {
            return;
        }
        let rightward = right > self.right.target();
        let (l, r) = if rightward {
            (self.trail, self.lead)
        } else {
            (self.lead, self.trail)
        };
        self.left.set_config(l);
        self.right.set_config(r);
        self.left.set_target(x);
        self.right.set_target(right);
    }

    /// Jumps to `(x, width)` and stops.
    pub fn snap_to(&mut self, x: Fx, width: Fx) {
        self.left.snap_to(x);
        self.right.snap_to(x + width);
    }

    /// `(x, width)` now; the width is never negative.
    #[must_use]
    pub fn value(&self) -> (Fx, Fx) {
        let l = self.left.position();
        (l, (self.right.position() - l).max(Fx::ZERO))
    }

    /// Advances by `dt_ms`; true while either edge moves.
    pub fn step(&mut self, dt_ms: u32) -> bool {
        let a = self.left.step(dt_ms);
        let b = self.right.step(dt_ms);
        a || b
    }

    #[cfg(test)]
    fn right_edge(&self) -> Fx {
        self.right.position()
    }

    /// Both edges are at rest.
    #[must_use]
    pub const fn is_at_rest(&self) -> bool {
        self.left.is_at_rest() && self.right.is_at_rest()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make() -> Stretch {
        Stretch::from_response(300, Fx::ONE, Fx::from_int(10), Fx::from_int(40))
    }

    fn go(s: &mut Stretch, x: i32, w: i32) -> (Fx, u32) {
        s.to(Fx::from_int(x), Fx::from_int(w));
        let (mut widest, mut t) = (s.value().1, 0);
        while s.step(8) {
            t += 8;
            widest = widest.max(s.value().1);
            assert!(t < 5000);
        }
        (widest, t)
    }

    #[test]
    fn it_starts_at_rest_and_ends_exactly_on_the_target() {
        let mut s = make();
        assert!(s.is_at_rest() && !s.step(16));
        assert_eq!(s.value(), (Fx::from_int(10), Fx::from_int(40)));
        go(&mut s, 200, 60);
        assert_eq!(s.value(), (Fx::from_int(200), Fx::from_int(60)));
        assert!(s.is_at_rest());
    }

    #[test]
    fn the_span_stretches_on_the_way_in_either_direction() {
        let mut s = make();
        let (widest, _) = go(&mut s, 200, 40);
        assert!(widest > Fx::from_int(70), "right: {}", widest.to_f32());
        let (widest, _) = go(&mut s, 10, 40);
        assert!(widest > Fx::from_int(70), "left: {}", widest.to_f32());
        let mut same = make();
        let (w, _) = go(&mut same, 10, 40);
        assert_eq!(w, Fx::from_int(40), "no move, no stretch");
    }

    #[test]
    fn the_leading_edge_is_ahead_and_the_width_never_goes_negative() {
        let mut s = make();
        s.to(Fx::from_int(300), Fx::from_int(40));
        for _ in 0..5 {
            s.step(8);
        }
        let (x, w) = s.value();
        let (moved_left, moved_right) = (x - Fx::from_int(10), x + w - Fx::from_int(50));
        assert!(
            moved_right > moved_left,
            "{} {}",
            moved_right.to_f32(),
            moved_left.to_f32()
        );
        let mut n = make();
        n.to(Fx::from_int(500), Fx::ZERO);
        while n.step(4) {
            assert!(n.value().1 >= Fx::ZERO);
        }
    }

    #[test]
    fn the_same_target_again_does_nothing_and_a_span_that_shrinks_past_its_edge_stays_whole() {
        let mut s = make();
        s.to(Fx::from_int(10), Fx::from_int(40));
        assert!(s.is_at_rest());
        let mut c = Stretch::from_response(
            300,
            Fx::from_ratio(3, 10),
            Fx::from_int(100),
            Fx::from_int(4),
        );
        c.to(Fx::ZERO, Fx::ZERO);
        let mut crossed = false;
        while c.step(4) {
            let (x, w) = c.value();
            crossed |= c.right_edge() < x;
            assert!(w >= Fx::ZERO);
        }
        assert!(crossed, "the trailing edge does overtake the leading one");
        assert_eq!(c.value(), (Fx::ZERO, Fx::ZERO));
        let mut back = make();
        go(&mut back, 300, 40);
        go(&mut back, 10, 40);
        assert!(back.is_at_rest());
        assert_eq!(back.value(), (Fx::from_int(10), Fx::from_int(40)));
    }

    #[test]
    fn a_new_target_mid_flight_bends_without_a_jump_and_snap_stops() {
        let mut s = make();
        s.to(Fx::from_int(300), Fx::from_int(40));
        for _ in 0..8 {
            s.step(8);
        }
        let before = s.value();
        s.to(Fx::from_int(0), Fx::from_int(40));
        assert_eq!(s.value(), before);
        s.step(8);
        assert!((s.value().0 - before.0).abs() < Fx::from_int(40));
        s.snap_to(Fx::from_int(5), Fx::from_int(6));
        assert!(s.is_at_rest());
        assert_eq!(s.value(), (Fx::from_int(5), Fx::from_int(6)));
    }
}
