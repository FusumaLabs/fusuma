//! CPU-only validation of the per-set admission snapshot seam.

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
    if [s.observations, s.repeats, s.collisions, s.evictions].contains(&u64::MAX) || s.occupied > 4
    {
        return false;
    }
    let Some(first) = s.observations.checked_sub(s.repeats) else {
        return false;
    };
    let empty_to_occupied = u64::from(s.occupied != 0);
    u64::from(s.occupied).checked_add(s.evictions) == Some(first)
        && s.collisions.checked_add(empty_to_occupied) == Some(first)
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
    let growth = after.occupied.checked_sub(before.occupied)?;
    let first = observations.checked_sub(repeats)?;
    let empty_to_occupied = u64::from(before.occupied == 0 && growth != 0);
    if u64::from(growth).checked_add(evictions) != Some(first)
        || collisions.checked_add(empty_to_occupied) != Some(first)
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

    #[test]
    fn four_and_five_way_cycles_have_distinct_window_counts() {
        let empty = Snapshot::default();
        let four = Snapshot {
            observations: 8,
            repeats: 4,
            collisions: 3,
            evictions: 0,
            occupied: 4,
        };
        let five = Snapshot {
            observations: 10,
            repeats: 0,
            collisions: 9,
            evictions: 6,
            occupied: 4,
        };
        assert_eq!(window(empty, four).unwrap().repeats, 4);
        assert_eq!(window(empty, five).unwrap().evictions, 6);
        let more = Snapshot {
            observations: 13,
            repeats: 4,
            collisions: 8,
            evictions: 5,
            occupied: 4,
        };
        assert_eq!(window(four, more).unwrap().collisions, 5);
        assert_eq!(window(four, four).unwrap().occupied_before, 4);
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
                    occupied: 5,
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
