//! A chain of springs, each pulled towards the one before it: a tail, a row of beads, a trail of dots behind a finger.

use crate::{Fx, Spring, SpringConfig};

/// `N` values on springs: the first is pulled to the target, every other one to where the one before it is *now*, so they trail
/// in order and settle one after another. The links can be stiff (a rope) or slack (a wobbling tail) by the spring's config.
#[derive(Clone, Copy, Debug)]
pub struct Chain<const N: usize> {
    links: [Spring; N],
}

impl<const N: usize> Chain<N> {
    /// All links at rest at `start`, each on a spring of `cfg`.
    #[must_use]
    pub fn new(cfg: SpringConfig, start: Fx) -> Self {
        Self {
            links: [Spring::new(cfg, start); N],
        }
    }

    /// How many links there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        N
    }

    /// Whether there are no links.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        N == 0
    }

    /// The value of link `i` (0 is the head), or `None` past the end.
    #[must_use]
    pub fn position(&self, i: usize) -> Option<Fx> {
        self.links.get(i).map(Spring::position)
    }

    /// Where the head is pulled to.
    #[must_use]
    pub fn target(&self) -> Option<Fx> {
        self.links.first().map(Spring::target)
    }

    /// Pulls the head to `target`; the rest follow. Positions and speeds are kept, so nothing jumps.
    pub fn to(&mut self, target: Fx) {
        if let Some(head) = self.links.first_mut() {
            head.set_target(target);
        }
    }

    /// Changes every link's spring (stiffness, damping and mass), keeping positions and speeds.
    pub fn set_config(&mut self, cfg: SpringConfig) {
        for l in &mut self.links {
            l.set_config(cfg);
        }
    }

    /// Jumps every link to `value` and stops.
    pub fn snap_to(&mut self, value: Fx) {
        for l in &mut self.links {
            l.snap_to(value);
        }
    }

    /// Flicks the head with `velocity` (units per second); the others are dragged after it.
    pub fn impulse(&mut self, velocity: Fx) {
        if let Some(head) = self.links.first_mut() {
            head.impulse(velocity);
        }
    }

    /// Whether every link has settled.
    #[must_use]
    pub fn is_at_rest(&self) -> bool {
        self.links.iter().all(Spring::is_at_rest)
    }

    /// Advances by `dt_ms` milliseconds (at most 100 per call), the head first and each link after the one before it. Returns true
    /// while any link is still moving.
    pub fn step(&mut self, dt_ms: u32) -> bool {
        let mut moving = false;
        let mut before: Option<Fx> = None;
        for l in &mut self.links {
            if let Some(p) = before
                && l.target() != p
            {
                l.set_target(p);
            }
            moving |= l.step(dt_ms);
            before = Some(l.position());
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> SpringConfig {
        SpringConfig::from_response(250, Fx::from_f32(0.8))
    }

    fn settle<const N: usize>(c: &mut Chain<N>) -> u32 {
        let mut t = 0;
        while c.step(16) {
            t += 16;
            assert!(t < 20_000, "still moving");
        }
        t
    }

    #[test]
    fn the_links_trail_in_order_and_all_arrive() {
        let mut c = Chain::<4>::new(cfg(), Fx::ZERO);
        c.to(Fx::from_int(100));
        for _ in 0..8 {
            c.step(16);
        }
        let p: [i32; 4] = core::array::from_fn(|i| c.position(i).unwrap().round());
        assert!(
            p[0] > p[1] && p[1] > p[2] && p[2] > p[3] && p[3] >= 0,
            "{p:?}"
        );
        settle(&mut c);
        for i in 0..4 {
            assert_eq!(c.position(i), Some(Fx::from_int(100)), "link {i}");
        }
        assert!(c.is_at_rest());
        assert!(!c.step(16), "a settled chain costs nothing");
    }

    #[test]
    fn a_longer_chain_takes_longer_to_settle() {
        let (mut a, mut b) = (
            Chain::<1>::new(cfg(), Fx::ZERO),
            Chain::<6>::new(cfg(), Fx::ZERO),
        );
        a.to(Fx::from_int(50));
        b.to(Fx::from_int(50));
        assert!(settle(&mut b) > settle(&mut a));
    }

    #[test]
    fn a_new_target_mid_flight_bends_without_a_jump() {
        let mut c = Chain::<3>::new(cfg(), Fx::ZERO);
        c.to(Fx::from_int(100));
        for _ in 0..10 {
            c.step(16);
        }
        let before = c.position(2).unwrap();
        c.to(Fx::from_int(-50));
        assert_eq!(
            c.position(2),
            Some(before),
            "setting a target moves nothing yet"
        );
        assert_eq!(c.target(), Some(Fx::from_int(-50)));
        settle(&mut c);
        assert_eq!(c.position(2), Some(Fx::from_int(-50)));
    }

    #[test]
    fn snap_stops_everything_and_an_impulse_drags_the_tail() {
        let mut c = Chain::<3>::new(cfg(), Fx::ZERO);
        c.impulse(Fx::from_int(400));
        assert!(!c.is_at_rest());
        for _ in 0..6 {
            c.step(16);
        }
        assert!(c.position(2).unwrap() > Fx::ZERO, "the tail was dragged");
        c.snap_to(Fx::from_int(7));
        assert!(c.is_at_rest());
        assert!((0..3).all(|i| c.position(i) == Some(Fx::from_int(7))));
    }

    #[test]
    fn a_stiffer_config_settles_sooner() {
        let (mut slow, mut fast) = (
            Chain::<3>::new(cfg(), Fx::ZERO),
            Chain::<3>::new(cfg(), Fx::ZERO),
        );
        fast.set_config(SpringConfig::from_response(80, Fx::from_f32(0.9)));
        slow.to(Fx::from_int(60));
        fast.to(Fx::from_int(60));
        assert!(settle(&mut fast) < settle(&mut slow));
    }

    #[test]
    fn no_links_is_harmless() {
        let mut c = Chain::<0>::new(cfg(), Fx::ZERO);
        assert!(c.is_empty() && c.target().is_none() && c.position(0).is_none());
        c.to(Fx::ONE);
        c.impulse(Fx::ONE);
        assert!(!c.step(16) && c.is_at_rest());
        assert_eq!(Chain::<3>::new(cfg(), Fx::ZERO).len(), 3);
    }
}
