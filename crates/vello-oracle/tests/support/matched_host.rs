//! Checked host-clock intervals for the matched external-copy diagnostic.

use std::time::Duration;

/// Adjacent nanosecond intervals; backwards points and u64 overflow are rejected.
pub(super) fn host_intervals(points: [Duration; 6]) -> Option<[u64; 5]> {
    let mut result = [0; 5];
    for (i, pair) in points.windows(2).enumerate() {
        result[i] = pair[1].checked_sub(pair[0])?.as_nanos().try_into().ok()?;
    }
    Some(result)
}

/// Smoke is exactly four balanced cycles; measurements require at least 1,000.
pub(super) fn host_sample_count_valid(samples: usize, smoke: bool) -> bool {
    samples.is_multiple_of(4) && if smoke { samples == 4 } else { samples >= 1000 }
}

/// Smoke is a functional check, not a percentile measurement.
pub(super) fn host_report_stats(smoke: bool) -> bool {
    !smoke
}

#[cfg(test)]
mod tests {
    use super::{Duration, host_intervals, host_report_stats, host_sample_count_valid};

    #[test]
    fn intervals_check_order_and_conversion() {
        let ns = Duration::from_nanos;
        assert_eq!(
            host_intervals([ns(0), ns(1), ns(3), ns(6), ns(10), ns(15)]),
            Some([1, 2, 3, 4, 5])
        );
        assert_eq!(
            host_intervals([ns(0), ns(1), ns(1), ns(2), ns(2), ns(3)]),
            Some([1, 0, 1, 0, 1])
        );
        assert_eq!(
            host_intervals([ns(0), ns(2), ns(1), ns(3), ns(4), ns(5)]),
            None
        );
        assert_eq!(
            host_intervals([
                ns(0),
                Duration::from_secs(u64::MAX),
                Duration::from_secs(u64::MAX),
                Duration::from_secs(u64::MAX),
                Duration::from_secs(u64::MAX),
                Duration::from_secs(u64::MAX)
            ]),
            None
        );
    }

    #[test]
    fn rejects_small_or_unbalanced_measurements() {
        assert!(host_sample_count_valid(4, true));
        assert!(!host_sample_count_valid(8, true));
        assert!(!host_sample_count_valid(4, false));
        assert!(!host_sample_count_valid(1001, false));
        assert!(host_sample_count_valid(1000, false));
        assert!(!host_report_stats(true));
        assert!(host_report_stats(false));
    }
}
