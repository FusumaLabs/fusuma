//! Nearest-rank percentiles for independently measured frames, in nanoseconds.

/// Returns p50, p95 and p99 only when at least ten observations lie in the
/// top one percent. Never sort or otherwise destroy the separately emitted raw order.
pub fn percentiles(samples: &[u64]) -> Option<[u64; 3]> {
    if samples.len() < 1000 {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    Some([50, 95, 99].map(|p| sorted[(sorted.len() * p).div_ceil(100) - 1]))
}

/// ABBA ordering gives each engine equal first/second position per four cycles.
pub fn engine_order(i: usize) -> [usize; 2] {
    if i % 4 == 0 || i % 4 == 3 {
        [0, 1]
    } else {
        [1, 0]
    }
}

#[cfg(test)]
mod tests {
    use super::{engine_order, percentiles};

    #[test]
    fn order_is_balanced() {
        assert_eq!(
            (0..4).map(engine_order).collect::<Vec<_>>(),
            [[0, 1], [1, 0], [1, 0], [0, 1]]
        );
    }

    #[test]
    fn requires_a_thousand_frames_and_uses_nearest_rank() {
        assert_eq!(percentiles(&vec![1; 999]), None);
        let values: Vec<_> = (1..=1000).rev().collect();
        assert_eq!(percentiles(&values), Some([500, 950, 990]));
        assert_eq!(values[0], 1000, "raw order must be preserved");
    }
}
