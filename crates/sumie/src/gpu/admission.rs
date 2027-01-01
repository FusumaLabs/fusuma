//! Experimental bounded second-observation admission filter. Fingerprints are hints only: cached entries still
//! compare the complete path and stroke. False positives may admit an unrelated path, never return its geometry.

use alloc::vec;
use alloc::vec::Vec;

/// Four-way set-associative recent fingerprints. Total logical storage is bounded independently of path size.
const SETS: usize = 256;
const WAYS: usize = 4;
// A full set replaces one probation slot for this many misses before rotating.
// This gives other candidates time to repeat, while bounding stale-slot lifetime.
// A non-power-of-two window avoids locking rotation to common power-of-two cycles.
const PROBATION_WINDOW: u8 = 61;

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
    /// Currently occupied slots in this set (at most four). Repeat observations
    /// consume a slot, so this value may decrease between snapshots.
    pub occupied: u8,
}

#[derive(Debug)]
pub(super) struct Admission {
    slots: Vec<Option<u64>>,
    // Counts full-set misses modulo WAYS * PROBATION_WINDOW.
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
    /// Consume a fingerprint observed previously and return whether it was seen.
    /// A positive answer is only an admission hint, never a cache identity check.
    pub fn repeat(&mut self, fingerprint: u64) -> bool {
        let set = fingerprint as usize % SETS;
        let first = set * WAYS;
        let slots = &mut self.slots[first..first + WAYS];
        #[cfg(feature = "gpu-profile")]
        {
            let trace = &mut self.trace[set];
            trace.observations = trace.observations.saturating_add(1);
        }
        if let Some(slot) = slots.iter_mut().find(|slot| **slot == Some(fingerprint)) {
            // Once admitted, the retained path cache takes over. Releasing this
            // probation slot lets other candidates in an overloaded set progress.
            *slot = None;
            #[cfg(feature = "gpu-profile")]
            {
                let trace = &mut self.trace[set];
                trace.repeats = trace.repeats.saturating_add(1);
                trace.occupied -= 1;
            }
            return true;
        }
        let empty = slots.iter().position(Option::is_none);
        let index = empty.unwrap_or_else(|| {
            let next = &mut self.next[set];
            let index = usize::from(*next / PROBATION_WINDOW);
            *next = (*next + 1) % (WAYS as u8 * PROBATION_WINDOW);
            index
        });
        #[cfg(feature = "gpu-profile")]
        {
            let trace = &mut self.trace[set];
            if trace.occupied != 0 {
                trace.collisions = trace.collisions.saturating_add(1);
            }
            if empty.is_some() {
                trace.occupied += 1;
            } else {
                trace.evictions = trace.evictions.saturating_add(1);
            }
        }
        slots[index] = Some(fingerprint);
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
    fn overloaded_cycle_eventually_admits_every_fingerprint() {
        let mut a = Admission::default();
        let mut admitted = [false; 10];
        for _ in 0..12 {
            for (i, accepted) in admitted.iter_mut().enumerate() {
                // The caller only invokes the filter on path-cache misses.
                if !*accepted && a.repeat(i as u64 * SETS as u64) {
                    *accepted = true;
                }
            }
        }
        assert_eq!(admitted, [true; 10]);
    }

    #[test]
    fn cycling_candidates_progress_with_interleaved_one_shots() {
        let mut a = Admission::default();
        let mut admitted = [false; 10];
        let mut next_stream = 1000;
        for _ in 0..256 {
            for (i, accepted) in admitted.iter_mut().enumerate() {
                // A stream candidate maps to the same set as each cycle item.
                assert!(!a.repeat(next_stream * SETS as u64));
                next_stream += 1;
                if !*accepted && a.repeat(i as u64 * SETS as u64) {
                    *accepted = true;
                }
            }
        }
        assert_eq!(admitted, [true; 10]);
    }

    #[test]
    fn stale_stream_entries_cannot_pin_the_filter_forever() {
        let mut a = Admission::default();
        for i in 0..1000 {
            assert!(!a.repeat(i * SETS as u64));
        }
        assert!(
            a.slots[..WAYS]
                .iter()
                .flatten()
                .all(|fingerprint| *fingerprint >= 4 * SETS as u64)
        );
        let newer = 1001 * SETS as u64;
        assert!(!a.repeat(newer));
        assert!(a.repeat(newer));
    }

    #[test]
    fn set_collisions_are_bounded_and_do_not_confuse_distinct_fingerprints() {
        let mut a = Admission::default();
        for k in [0, 256, 512, 768] {
            assert!(!a.repeat(k));
        }
        // The repeat consumes its slot; another fingerprint can use it without
        // being mistaken for the original.
        assert!(a.repeat(0));
        assert!(!a.repeat(1024));
        assert!(a.repeat(1024));
        assert!(!a.repeat(0));
        assert_eq!(a.slots.len(), SETS * WAYS);
    }

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn per_set_cycle_counts_distinguish_reuse_and_replacement() {
        let mut a = Admission::default();
        for k in [0, 256, 512, 768] {
            assert!(!a.repeat(k));
        }
        assert!(!a.repeat(1024)); // full: replace slot zero
        assert!(a.repeat(1024)); // admitted and slot released
        assert!(!a.repeat(1280)); // the empty slot, not an eviction
        assert_eq!(
            a.set_trace(0),
            Some(AdmissionSetTrace {
                observations: 7,
                repeats: 1,
                collisions: 5,
                evictions: 1,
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
        for k in [256, 512, 768, 1024, 1280] {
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
