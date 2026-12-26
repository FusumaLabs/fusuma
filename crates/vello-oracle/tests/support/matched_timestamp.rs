//! Host-side accounting for the optional Charts queue timestamp diagnostic.

/// Four engine/mode pairs, with two marker queries for each observation.
pub fn query_count(frames: usize) -> Option<u32> {
    if !(1..=512).contains(&frames) {
        return None;
    }
    u32::try_from(frames.checked_mul(8)?).ok()
}

/// Reject invalid or wrapped readings instead of presenting a bogus duration.
pub fn duration(begin: u64, end: u64, period: f32) -> Option<(u64, f64)> {
    if !period.is_finite() || period <= 0.0 {
        return None;
    }
    if begin == 0 || end <= begin {
        return None;
    }
    let ticks = end - begin;
    let nanoseconds = ticks as f64 * f64::from(period);
    nanoseconds.is_finite().then_some((ticks, nanoseconds))
}

/// The whole set must be usable; partial or flat results cannot certify a run.
pub fn valid_set(values: &[(u64, u64)], period: f32, markers_ok: bool) -> bool {
    markers_ok
        && !values.is_empty()
        && values
            .iter()
            .all(|&(begin, end)| duration(begin, end, period).is_some())
        && values.windows(2).all(|pair| pair[0].1 <= pair[1].0)
}

#[cfg(test)]
mod tests {
    use super::{duration, query_count, valid_set};

    #[test]
    fn bounds_query_set_and_allocates_two_markers_for_each_pair() {
        assert_eq!(query_count(0), None);
        assert_eq!(query_count(1), Some(8));
        assert_eq!(query_count(512), Some(4096));
        assert_eq!(query_count(513), None);
        assert_eq!(query_count(usize::MAX), None);
    }

    #[test]
    fn conversion_rejects_bad_periods_and_backwards_timestamps() {
        assert_eq!(duration(10, 14, 2.5), Some((4, 10.0)));
        assert_eq!(duration(14, 10, 2.5), None);
        assert_eq!(duration(0, 0, 2.5), None);
        assert_eq!(duration(10, 10, 2.5), None);
        for period in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(duration(10, 14, period), None);
        }
    }

    #[test]
    fn set_rejects_flat_zero_partial_and_missing_marker_work() {
        assert!(!valid_set(&[], 1.0, true));
        assert!(!valid_set(&[(0, 0), (0, 0)], 1.0, true));
        assert!(!valid_set(&[(10, 11), (10, 11)], 1.0, true));
        assert!(!valid_set(&[(10, 11), (0, 12)], 1.0, true));
        assert!(!valid_set(&[(10, 11), (12, 13)], 1.0, false));
        assert!(!valid_set(&[(20, 21), (10, 11)], 1.0, true));
        assert!(valid_set(&[(10, 11), (12, 13)], 1.0, true));
    }
}
