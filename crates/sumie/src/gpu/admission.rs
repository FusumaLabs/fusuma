//! Experimental bounded second-observation admission filter. Fingerprints are hints only: cached entries still
//! compare the complete path and stroke. False positives may admit an unrelated path, never return its geometry.

use alloc::vec;
use alloc::vec::Vec;

/// Four-way set-associative recent fingerprints. Total logical storage is bounded independently of path size.
const SETS: usize = 256;
const WAYS: usize = 4;

#[derive(Debug)]
pub(super) struct Admission {
    slots: Vec<Option<u64>>,
    next: [u8; SETS],
}

impl Default for Admission {
    fn default() -> Self {
        Self {
            slots: vec![None; SETS * WAYS],
            next: [0; SETS],
        }
    }
}

impl Admission {
    /// Whether this fingerprint has been seen since its set last replaced it. Seeing it again is only a hint.
    pub fn repeat(&mut self, fingerprint: u64) -> bool {
        let set = fingerprint as usize % SETS;
        let first = set * WAYS;
        let slots = &mut self.slots[first..first + WAYS];
        if slots.contains(&Some(fingerprint)) {
            return true;
        }
        let next = &mut self.next[set];
        slots[usize::from(*next)] = Some(fingerprint);
        *next = (*next + 1) % WAYS as u8;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_shots_are_not_admitted_and_cycling_entries_are() {
        let mut a = Admission::default();
        for k in 0..256 {
            assert!(!a.repeat(k));
        }
        for k in 0..256 {
            assert!(a.repeat(k));
        }
    }

    #[test]
    fn set_collisions_are_bounded_and_do_not_confuse_distinct_fingerprints() {
        let mut a = Admission::default();
        for k in [0, 256, 512, 768] {
            assert!(!a.repeat(k));
        }
        assert!(a.repeat(0));
        assert!(!a.repeat(1024));
        assert!(!a.repeat(0));
        assert_eq!(a.slots.len(), SETS * WAYS);
    }

    #[test]
    fn zero_is_a_valid_fingerprint_and_fresh_policy_forgets() {
        let mut a = Admission::default();
        assert!(!a.repeat(0));
        assert!(a.repeat(0));
        assert!(!Admission::default().repeat(0));
    }
}
