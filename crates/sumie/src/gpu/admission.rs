//! Experimental bounded second-observation admission filter. Fingerprints are hints only: cached entries still
//! compare the complete path and stroke. False positives may admit an unrelated path, never return its geometry.

use alloc::vec;
use alloc::vec::Vec;

/// Two-choice seven-way recent fingerprints. Total logical storage is bounded independently of path size.
const SETS: usize = 256;
const WAYS: usize = 7;
/// Logical bytes of the table: `SETS * WAYS` complete fingerprints, plus the occupancy,
/// rotation-turn and probation-position bytes kept per set. Excludes allocator overhead and the
/// profiling counters. The figure is also stated in `docs/plans/PATH-CACHE-ADMISSION-TRIAL.md`;
/// update both when the shape changes.
pub(super) const LOGICAL_BYTES: usize = SETS * WAYS * core::mem::size_of::<u64>() + SETS * 3;
// A full set replaces one probation slot for this many misses before rotating.
// This gives other candidates time to repeat, while bounding stale-slot lifetime.
// A non-power-of-two window avoids locking rotation to common power-of-two cycles.
const PROBATION_WINDOW: u8 = 31;

/// Admission-filter activity in one set, not path-cache hit/miss counts.
/// Counts saturate rather than wrapping. A collision is a distinct fingerprint observed while
/// at least one slot is occupied; an eviction is a replacement of an occupied slot.
#[cfg(feature = "gpu-profile")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AdmissionSetTrace {
    /// Observations assigned to this set, either the primary or alternate choice.
    pub observations: u64,
    /// Observations whose fingerprint was already present.
    pub repeats: u64,
    /// First observations that encountered an occupied set.
    pub collisions: u64,
    /// First observations that replaced an occupied slot.
    pub evictions: u64,
    /// Currently occupied slots in this set (at most seven). Repeat observations
    /// consume a slot, so this value may decrease between snapshots.
    pub occupied: u8,
}

// The two choices are distinct. The independent high bits of the mixed key
// spread keys sharing a primary set, without adding stored hash bytes.
fn sets(key: u64) -> [usize; 2] {
    let primary = key as usize % SETS;
    let mixed = mix(key);
    let distance = 1 + (mixed % (SETS as u64 - 1)) as usize;
    [primary, (primary + distance) % SETS]
}

fn mix(key: u64) -> u64 {
    let mut mixed = key ^ (key >> 30);
    mixed = mixed.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed ^= mixed >> 27;
    mixed = mixed.wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^= mixed >> 31;
    mixed
}

#[derive(Debug)]
pub(super) struct Admission {
    slots: Vec<u64>,
    occupied: [u8; SETS],
    // Alternate eviction between equally-full choices, even for adversarial keys.
    full_turn: [bool; SETS],
    // Counts full-set misses modulo WAYS * PROBATION_WINDOW.
    next: [u8; SETS],
    #[cfg(feature = "gpu-profile")]
    trace: [AdmissionSetTrace; SETS],
}

impl Default for Admission {
    fn default() -> Self {
        Self {
            slots: vec![0; SETS * WAYS],
            occupied: [0; SETS],
            full_turn: [false; SETS],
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
        let [primary, alternate] = sets(fingerprint);
        // Both candidate sets retain the complete 64-bit fingerprint. Masks
        // distinguish an unused slot from the valid fingerprint zero.
        for set in [primary, alternate] {
            let first = set * WAYS;
            if let Some(slot) = (0..WAYS).find(|&slot| {
                self.occupied[set] & (1 << slot) != 0 && self.slots[first + slot] == fingerprint
            }) {
                self.occupied[set] &= !(1 << slot);
                #[cfg(feature = "gpu-profile")]
                {
                    let trace = &mut self.trace[set];
                    trace.observations = trace.observations.saturating_add(1);
                    trace.repeats = trace.repeats.saturating_add(1);
                    trace.occupied -= 1;
                }
                return true;
            }
        }
        let p_count = self.occupied[primary].count_ones();
        let a_count = self.occupied[alternate].count_ones();
        let set = if p_count < a_count {
            primary
        } else if a_count < p_count {
            alternate
        } else if p_count < WAYS as u32 {
            primary
        } else {
            let alternate_turn = self.full_turn[primary];
            self.full_turn[primary] = !alternate_turn;
            if alternate_turn { alternate } else { primary }
        };
        let empty = (0..WAYS).find(|&slot| self.occupied[set] & (1 << slot) == 0);
        let index = empty.unwrap_or_else(|| {
            let next = &mut self.next[set];
            let index = usize::from(*next / PROBATION_WINDOW);
            *next = (*next + 1) % (WAYS as u8 * PROBATION_WINDOW);
            index
        });
        #[cfg(feature = "gpu-profile")]
        {
            let trace = &mut self.trace[set];
            trace.observations = trace.observations.saturating_add(1);
            if self.occupied[set] != 0 {
                trace.collisions = trace.collisions.saturating_add(1);
            }
            if empty.is_some() {
                trace.occupied += 1;
            } else {
                trace.evictions = trace.evictions.saturating_add(1);
            }
        }
        self.slots[set * WAYS + index] = fingerprint;
        self.occupied[set] |= 1 << index;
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

    // Deliberately adversarial keys with the same two choices.
    fn collision_keys(count: usize) -> Vec<u64> {
        let mut keys = Vec::new();
        let pair = sets(0);
        for k in (0u64..).step_by(SETS) {
            if sets(k) == pair {
                keys.push(k);
                if keys.len() == count {
                    return keys;
                }
            }
        }
        unreachable!()
    }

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
    fn independent_cycle_sets_promote_on_second_lap_without_evictions() {
        for seed in [7u64, 42, 2026, 1234567] {
            let keys: Vec<u64> = (0..1024).map(|i| mix(i + seed * 1024)).collect();
            let mut a = Admission::default();
            for &key in &keys {
                assert!(!a.repeat(key), "seed {seed}");
            }
            for &key in &keys {
                assert!(a.repeat(key), "seed {seed}");
            }
            #[cfg(feature = "gpu-profile")]
            assert_eq!(a.trace.iter().map(|t| t.evictions).sum::<u64>(), 0);
        }
    }

    #[test]
    fn all_unique_stream_is_never_promoted_even_when_full() {
        let mut a = Admission::default();
        for key in 0..20_000 {
            assert!(!a.repeat(mix(key)));
        }
        #[cfg(feature = "gpu-profile")]
        assert_eq!(a.trace.iter().map(|t| t.repeats).sum::<u64>(), 0);
    }

    #[test]
    fn overloaded_cycle_eventually_admits_every_fingerprint() {
        let keys = collision_keys(20);
        let mut a = Admission::default();
        let mut admitted = [false; 20];
        for _ in 0..24 {
            for (i, accepted) in admitted.iter_mut().enumerate() {
                if !*accepted && a.repeat(keys[i]) {
                    *accepted = true;
                }
            }
        }
        assert_eq!(admitted, [true; 20]);
    }

    #[test]
    fn cycling_candidates_progress_with_interleaved_one_shots() {
        let keys = collision_keys(6000);
        let mut a = Admission::default();
        let mut admitted = [false; 10];
        let mut next_stream = 10;
        for _ in 0..256 {
            for (i, accepted) in admitted.iter_mut().enumerate() {
                assert!(!a.repeat(keys[next_stream]));
                next_stream += 1;
                if !*accepted && a.repeat(keys[i]) {
                    *accepted = true;
                }
            }
        }
        assert_eq!(admitted, [true; 10]);
    }

    #[test]
    fn stale_stream_entries_cannot_pin_the_filter_forever() {
        let keys = collision_keys(1002);
        let mut a = Admission::default();
        for &key in &keys[..1000] {
            assert!(!a.repeat(key));
        }
        let [a_set, b_set] = sets(keys[0]);
        for set in [a_set, b_set] {
            for slot in 0..WAYS {
                assert!(a.slots[set * WAYS + slot] >= keys[4]);
            }
        }
        assert!(!a.repeat(keys[1001]));
        assert!(a.repeat(keys[1001]));
    }

    #[test]
    fn set_collisions_are_bounded_and_do_not_confuse_distinct_fingerprints() {
        let keys = collision_keys(WAYS * 2 + 1);
        let mut a = Admission::default();
        for &key in &keys[..WAYS * 2] {
            assert!(!a.repeat(key));
        }
        assert!(a.repeat(keys[0]));
        assert!(!a.repeat(keys[WAYS * 2]));
        assert!(a.repeat(keys[WAYS * 2]));
        assert!(!a.repeat(keys[0]));
        assert_eq!(a.slots.len(), SETS * WAYS);
        // Vec logical payload, masks and rotation counters do not exceed the
        // previous 1024 Option<u64> entries and 256 counters.
        assert!(
            a.slots.capacity() * core::mem::size_of::<u64>()
                + a.occupied.len()
                + a.next.len()
                + a.full_turn.len()
                <= SETS * 4 * core::mem::size_of::<Option<u64>>() + SETS
        );
    }

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn per_set_cycle_counts_distinguish_reuse_and_replacement() {
        let keys = collision_keys(WAYS * 2 + 2);
        let [primary, alternate] = sets(keys[0]);
        let mut a = Admission::default();
        for &key in &keys[..WAYS * 2] {
            assert!(!a.repeat(key));
        }
        assert!(!a.repeat(keys[WAYS * 2]));
        assert!(a.repeat(keys[WAYS * 2]));
        assert!(!a.repeat(keys[WAYS * 2 + 1]));
        let victim = primary;
        let other = if victim == primary {
            alternate
        } else {
            primary
        };
        assert_eq!(
            a.set_trace(victim),
            Some(AdmissionSetTrace {
                observations: 10,
                repeats: 1,
                collisions: 8,
                evictions: 1,
                occupied: 7,
            })
        );
        assert_eq!(
            a.set_trace(other),
            Some(AdmissionSetTrace {
                observations: 7,
                repeats: 0,
                collisions: 6,
                evictions: 0,
                occupied: 7,
            })
        );
        assert_eq!(a.set_trace(SETS), None);
        assert_eq!(
            Admission::default().set_trace(primary),
            Some(AdmissionSetTrace::default())
        );
    }

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn counters_saturate_without_wrapping() {
        let keys = collision_keys(WAYS * 2 + 2);
        let primary = sets(keys[0])[0];
        let mut a = Admission::default();
        assert!(!a.repeat(keys[0]));
        a.trace[primary].observations = u64::MAX;
        a.trace[primary].repeats = u64::MAX;
        a.trace[primary].collisions = u64::MAX;
        a.trace[primary].evictions = u64::MAX;
        assert!(a.repeat(keys[0]));
        for &key in &keys[1..] {
            assert!(!a.repeat(key));
        }
        let t = a.set_trace(primary).unwrap();
        assert_eq!(
            (t.observations, t.repeats, t.collisions, t.evictions),
            (u64::MAX, u64::MAX, u64::MAX, u64::MAX)
        );
        assert_eq!(t.occupied, 7);
    }

    #[test]
    fn zero_is_a_valid_fingerprint_and_fresh_policy_forgets() {
        let mut a = Admission::default();
        assert!(!a.repeat(0));
        assert!(a.repeat(0));
        assert!(!Admission::default().repeat(0));
    }
}
