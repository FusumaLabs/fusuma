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
    let ticks = end.checked_sub(begin)?;
    Some((ticks, ticks as f64 * f64::from(period)))
}

#[cfg(test)]
mod tests {
    use super::{duration, query_count};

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
        for period in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(duration(10, 14, period), None);
        }
    }
}
