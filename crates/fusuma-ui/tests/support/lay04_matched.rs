//! Checked geometry and order for the retained LAY-04 comparison.

/// Each engine appears twice in each position in a six-batch block. Repeating
/// the block gives two observations for every ordered permutation.
pub const ORDER: [[usize; 3]; 12] = [
    [0, 1, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
    [1, 0, 2],
    [0, 2, 1],
    [0, 1, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
    [1, 0, 2],
    [0, 2, 1],
];

/// Reject fractional, non-finite or out-of-range Taffy geometry rather than
/// silently truncating/saturating it when comparing with integer rectangles.
pub fn exact_rect(x: f32, y: f32, w: f32, h: f32) -> Option<(i32, i32, u32, u32)> {
    fn signed(v: f32) -> Option<i32> {
        let v = f64::from(v);
        (v.is_finite() && v.fract() == 0.0 && v >= f64::from(i32::MIN) && v <= f64::from(i32::MAX))
            .then_some(v as i32)
    }
    fn unsigned(v: f32) -> Option<u32> {
        let v = f64::from(v);
        (v.is_finite() && v.fract() == 0.0 && v >= 0.0 && v <= f64::from(u32::MAX))
            .then_some(v as u32)
    }
    Some((signed(x)?, signed(y)?, unsigned(w)?, unsigned(h)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_permutations_and_positions_are_balanced() {
        let mut positions = [[0; 3]; 3];
        let mut unique = std::collections::BTreeMap::new();
        for order in ORDER {
            for (position, engine) in order.into_iter().enumerate() {
                positions[engine][position] += 1;
            }
            *unique.entry(order).or_insert(0) += 1;
        }
        assert_eq!(positions, [[4; 3]; 3]);
        assert_eq!(unique.len(), 6);
        assert!(unique.values().all(|count| *count == 2));
    }

    #[test]
    fn exact_geometry_rejects_truncation_saturation_and_nonfinite() {
        assert_eq!(exact_rect(-5.0, 0.0, 12.0, 25.0), Some((-5, 0, 12, 25)));
        for bad in [
            0.5,
            -0.5,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            4_294_967_296.0,
        ] {
            assert_eq!(exact_rect(bad, 0.0, 1.0, 1.0), None);
            assert_eq!(exact_rect(0.0, bad, 1.0, 1.0), None);
            assert_eq!(exact_rect(0.0, 0.0, bad, 1.0), None);
            assert_eq!(exact_rect(0.0, 0.0, 1.0, bad), None);
        }
        assert_eq!(exact_rect(2_147_483_648.0, 0.0, 1.0, 1.0), None);
        assert_eq!(exact_rect(0.0, 0.0, -1.0, 1.0), None);
    }
}
