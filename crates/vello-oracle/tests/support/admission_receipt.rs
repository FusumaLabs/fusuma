//! CPU-only validation of the per-set admission snapshot seam.

/// Table bytes stated for the admission filter in `docs/plans/PATH-CACHE-ADMISSION-TRIAL.md`.
/// Checked against the filter's own report so a shape change cannot leave the prose behind.
pub(super) const STATED_TABLE_BYTES: usize = 15_104;

/// One set's cumulative counters, copied before and after the profiled window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Snapshot {
    pub observations: u64,
    pub repeats: u64,
    pub collisions: u64,
    pub evictions: u64,
    pub occupied: u8,
}

/// Validated window counters. Occupancy is an endpoint, not a window maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Window {
    pub observations: u64,
    pub repeats: u64,
    pub collisions: u64,
    pub evictions: u64,
    pub occupied_before: u8,
    pub occupied_after: u8,
}

fn valid(s: Snapshot) -> bool {
    // Saturation destroys exact deltas, even when both endpoint values match.
    if [s.observations, s.repeats, s.collisions, s.evictions].contains(&u64::MAX) || s.occupied > 7
    {
        return false;
    }
    let Some(first) = s.observations.checked_sub(s.repeats) else {
        return false;
    };
    // Each first observation adds one slot except on eviction. Each repeat
    // consumes its slot when the retained cache takes over.
    feasible_misses(0, first, s.repeats, s.collisions, s.evictions)
        && u64::from(s.occupied)
            .checked_add(s.evictions)
            .and_then(|n| n.checked_add(s.repeats))
            == Some(first)
}

// A collision requires a nonempty set. Every insertion into an empty set
// after the first requires consuming the preceding entry. Eviction requires
// reaching seven occupied slots at least once, even in a short window.
fn feasible_misses(start: u8, first: u64, repeats: u64, collisions: u64, evictions: u64) -> bool {
    let Some(starts) = first.checked_sub(collisions) else {
        return false;
    };
    if starts == 0 && start == 0 && first != 0 {
        return false;
    }
    let initial = u64::from(start);
    (starts == 0 || u128::from(repeats) + 1 >= u128::from(starts) + u128::from(initial))
        && evictions <= collisions
        && (evictions == 0 || first - evictions >= 7 - initial)
}

/// Reject resets, saturated counters, and impossible event/occupancy deltas.
pub(super) fn window(before: Snapshot, after: Snapshot) -> Option<Window> {
    if !valid(before) || !valid(after) {
        return None;
    }
    let observations = after.observations.checked_sub(before.observations)?;
    let repeats = after.repeats.checked_sub(before.repeats)?;
    let collisions = after.collisions.checked_sub(before.collisions)?;
    let evictions = after.evictions.checked_sub(before.evictions)?;
    let first = observations.checked_sub(repeats)?;
    if !feasible_misses(before.occupied, first, repeats, collisions, evictions)
        || u64::from(before.occupied).checked_add(first)
            != u64::from(after.occupied)
                .checked_add(evictions)
                .and_then(|n| n.checked_add(repeats))
    {
        return None;
    }
    Some(Window {
        observations,
        repeats,
        collisions,
        evictions,
        occupied_before: before.occupied,
        occupied_after: after.occupied,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // The prose figure must follow the filter's own dimensions; this runs without an adapter.
    #[test]
    fn stated_table_bytes_match_the_admission_filter() {
        assert_eq!(
            sumie::gpu::Gpu::path_cache_admission_table_bytes(),
            STATED_TABLE_BYTES
        );
    }

    #[test]
    fn windows_allow_consumed_and_reused_slots() {
        let empty = Snapshot::default();
        let warm = Snapshot {
            observations: 4,
            repeats: 0,
            collisions: 3,
            evictions: 0,
            occupied: 4,
        };
        let after = Snapshot {
            observations: 10,
            repeats: 4,
            collisions: 5,
            evictions: 0,
            occupied: 2,
        };
        let row = window(warm, after).unwrap();
        assert_eq!(
            (row.repeats, row.occupied_before, row.occupied_after),
            (4, 4, 2)
        );
        assert!(window(empty, after).is_some());
        assert!(window(warm, warm).is_some());
        // Two empty-to-occupied transitions are possible in one window.
        let after_more = Snapshot {
            observations: 14,
            repeats: 6,
            collisions: 6,
            evictions: 0,
            occupied: 2,
        };
        assert!(window(after, after_more).is_some());
    }

    #[test]
    fn seven_way_boundary_accepts_full_set_and_real_eviction() {
        let empty = Snapshot::default();
        let full = Snapshot {
            observations: 7,
            collisions: 6,
            occupied: 7,
            ..empty
        };
        let evicted = Snapshot {
            observations: 8,
            collisions: 7,
            evictions: 1,
            ..full
        };
        assert!(window(empty, full).is_some());
        assert!(window(full, evicted).is_some());
        assert!(window(empty, evicted).is_some());
        let too_early = Snapshot {
            observations: 7,
            collisions: 6,
            evictions: 1,
            occupied: 6,
            ..empty
        };
        assert!(window(empty, too_early).is_none());
    }

    #[test]
    fn rejects_collisions_before_first_insert_and_eviction_before_saturation() {
        let first = Snapshot {
            observations: 1,
            occupied: 1,
            ..Snapshot::default()
        };
        assert!(window(Snapshot::default(), first).is_some());
        assert!(
            window(
                Snapshot::default(),
                Snapshot {
                    collisions: 1,
                    ..first
                }
            )
            .is_none()
        );
        assert!(
            window(
                first,
                Snapshot {
                    observations: 2,
                    collisions: 1,
                    evictions: 1,
                    ..first
                }
            )
            .is_none()
        );
        assert!(
            window(
                first,
                Snapshot {
                    observations: 2,
                    occupied: 2,
                    ..first
                }
            )
            .is_none()
        );
    }

    #[test]
    fn rejects_reset_saturation_and_impossible_counters() {
        let warm = Snapshot {
            observations: 4,
            repeats: 0,
            collisions: 3,
            evictions: 0,
            occupied: 4,
        };
        assert_eq!(window(warm, Snapshot::default()), None);
        assert_eq!(
            window(
                Snapshot::default(),
                Snapshot {
                    observations: u64::MAX,
                    repeats: u64::MAX - 4,
                    ..warm
                }
            ),
            None
        );
        assert_eq!(
            window(
                Snapshot::default(),
                Snapshot {
                    occupied: 8,
                    ..warm
                }
            ),
            None
        );
        assert_eq!(
            window(Snapshot::default(), Snapshot { repeats: 5, ..warm }),
            None
        );
        assert_eq!(
            window(
                Snapshot::default(),
                Snapshot {
                    collisions: 5,
                    ..warm
                }
            ),
            None
        );
        assert_eq!(
            window(
                Snapshot::default(),
                Snapshot {
                    evictions: 4,
                    ..warm
                }
            ),
            None
        );
        assert_eq!(
            window(
                warm,
                Snapshot {
                    observations: 5,
                    repeats: 0,
                    collisions: 5,
                    ..warm
                }
            ),
            None
        );
        assert_eq!(
            window(
                warm,
                Snapshot {
                    observations: 5,
                    repeats: 0,
                    collisions: 4,
                    evictions: 2,
                    ..warm
                }
            ),
            None
        );
        assert_eq!(
            window(
                Snapshot::default(),
                Snapshot {
                    observations: 1,
                    repeats: 0,
                    collisions: 0,
                    evictions: 0,
                    occupied: 2
                }
            ),
            None
        );
    }
}
