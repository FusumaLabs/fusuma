//! Experimental bounded second-observation admission filter. Fingerprints are hints only: cached entries still
//! compare the complete path and stroke. False positives may admit an unrelated path, never return its geometry.

use alloc::vec;
use alloc::vec::Vec;

/// Four-way set-associative recent fingerprints. Total logical storage is bounded independently of path size.
const SETS: usize = 256;
const WAYS: usize = 4;

/// Admission-filter activity in one set, not path-cache hit/miss counts.
/// Counts saturate rather than wrapping. A collision is a distinct fingerprint observed while
/// at least one slot is occupied; an eviction is a replacement of an occupied slot.
#[cfg(feature = "gpu-profile")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AdmissionSetTrace {
    /// Total observations of fingerprints mapping to this set.
    pub observations: u64,
    /// Observations whose fingerprint was already present.
    pub repeats: u64,
    /// First observations that encountered an occupied set.
    pub collisions: u64,
    /// First observations that replaced an occupied slot.
    pub evictions: u64,
    /// Currently occupied slots in this set (at most four).
    pub occupied: u8,
}

#[derive(Debug)]
pub(super) struct Admission {
    slots: Vec<Option<u64>>,
    next: [u8; SETS],
    #[cfg(feature = "gpu-profile")]
    trace: [AdmissionSetTrace; SETS],
}

impl Default for Admission {
    fn default() -> Self {
        Self {
            slots: vec![None; SETS * WAYS],
            next: [0; SETS],
            #[cfg(feature = "gpu-profile")]
            trace: [AdmissionSetTrace::default(); SETS],
        }
    }
}

impl Admission {
    /// Whether this fingerprint has been seen since its set last replaced it. Seeing it again is only a hint.
    pub fn repeat(&mut self, fingerprint: u64) -> bool {
        let set = fingerprint as usize % SETS;
        let first = set * WAYS;
        let slots = &mut self.slots[first..first + WAYS];
        #[cfg(feature = "gpu-profile")]
        {
            let trace = &mut self.trace[set];
            trace.observations = trace.observations.saturating_add(1);
        }
        if slots.contains(&Some(fingerprint)) {
            #[cfg(feature = "gpu-profile")]
            {
                let trace = &mut self.trace[set];
                trace.repeats = trace.repeats.saturating_add(1);
            }
            return true;
        }
        let next = &mut self.next[set];
        #[cfg(feature = "gpu-profile")]
        {
            let trace = &mut self.trace[set];
            if trace.occupied != 0 {
                trace.collisions = trace.collisions.saturating_add(1);
            }
            if slots[usize::from(*next)].is_some() {
                trace.evictions = trace.evictions.saturating_add(1);
            } else {
                trace.occupied += 1;
            }
        }
        slots[usize::from(*next)] = Some(fingerprint);
        *next = (*next + 1) % WAYS as u8;
        false
    }

    #[cfg(feature = "gpu-profile")]
    pub fn set_trace(&self, set: usize) -> Option<AdmissionSetTrace> {
        self.trace.get(set).copied()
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

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn per_set_cycle_counts_distinguish_reuse_and_replacement() {
        let mut a = Admission::default();
        // Four distinct fingerprints map to set 0. First pass fills, second repeats.
        for k in [0, 256, 512, 768] {
            assert!(!a.repeat(k));
        }
        for k in [0, 256, 512, 768] {
            assert!(a.repeat(k));
        }
        assert_eq!(
            a.set_trace(0),
            Some(AdmissionSetTrace {
                observations: 8,
                repeats: 4,
                collisions: 3,
                evictions: 0,
                occupied: 4,
            })
        );
        // A fifth fingerprint forces round-robin replacement; subsequent cyclic misses
        // each replace the fingerprint needed next. These are filter observations, not GPU hits.
        for k in [1024, 0, 256, 512, 768, 1024] {
            assert!(!a.repeat(k));
        }
        assert_eq!(
            a.set_trace(0),
            Some(AdmissionSetTrace {
                observations: 14,
                repeats: 4,
                collisions: 9,
                evictions: 6,
                occupied: 4,
            })
        );
        assert!(!a.repeat(1));
        assert_eq!(
            a.set_trace(1),
            Some(AdmissionSetTrace {
                observations: 1,
                repeats: 0,
                collisions: 0,
                evictions: 0,
                occupied: 1,
            })
        );
        assert_eq!(a.set_trace(SETS), None);
        assert_eq!(
            Admission::default().set_trace(0),
            Some(AdmissionSetTrace::default())
        );
    }

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn counters_saturate_without_wrapping() {
        let mut a = Admission::default();
        assert!(!a.repeat(0));
        a.trace[0].observations = u64::MAX;
        a.trace[0].repeats = u64::MAX;
        a.trace[0].collisions = u64::MAX;
        a.trace[0].evictions = u64::MAX;
        assert!(a.repeat(0));
        for k in [256, 512, 768, 1024] {
            assert!(!a.repeat(k));
        }
        let t = a.set_trace(0).unwrap();
        assert_eq!(
            (t.observations, t.repeats, t.collisions, t.evictions),
            (u64::MAX, u64::MAX, u64::MAX, u64::MAX)
        );
        assert_eq!(t.occupied, 4);
    }

    #[test]
    fn zero_is_a_valid_fingerprint_and_fresh_policy_forgets() {
        let mut a = Admission::default();
        assert!(!a.repeat(0));
        assert!(a.repeat(0));
        assert!(!Admission::default().repeat(0));
    }
}
