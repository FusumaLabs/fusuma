//! Arithmetic preflight for an isolated text shader compute dispatch.

/// Validated bounds and storage for a tightly packed 8×8-workgroup dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Dispatch {
    pub groups: [u32; 2],
    pub bytes: u64,
}

pub(super) fn dispatch(
    frame: [u32; 2],
    origin: [u32; 2],
    size: [u32; 2],
    max_groups: u32,
    max_bytes: u64,
) -> Option<Dispatch> {
    if frame.contains(&0) || size.contains(&0) {
        return None;
    }
    for i in 0..2 {
        if origin[i].checked_add(size[i])? > frame[i] {
            return None;
        }
    }
    let groups = [size[0].div_ceil(8), size[1].div_ceil(8)];
    if groups.iter().any(|&v| v > max_groups) {
        return None;
    }
    // The WGSL wrapper addresses its output using u32 arithmetic.
    let words = size[0].checked_mul(size[1])?;
    let bytes = u64::from(words) * 4;
    (bytes <= max_bytes).then_some(Dispatch { groups, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_bounds_and_workgroup_edges() {
        assert_eq!(
            dispatch([19, 17], [3, 5], [16, 12], 2, 768),
            Some(Dispatch {
                groups: [2, 2],
                bytes: 768
            })
        );
        assert!(dispatch([19, 17], [3, 5], [16, 12], 1, 768).is_none());
        assert!(dispatch([19, 17], [3, 5], [16, 12], 2, 767).is_none());
        assert!(dispatch([19, 17], [4, 5], [16, 12], 2, 768).is_none());
        assert!(dispatch([19, 17], [3, 6], [16, 12], 2, 768).is_none());
    }

    #[test]
    fn rejects_empty_and_overflow_without_wrapping() {
        assert!(dispatch([0, 5], [0, 0], [1, 1], 10, 100).is_none());
        assert!(dispatch([5, 5], [0, 0], [0, 1], 10, 100).is_none());
        assert!(dispatch([u32::MAX, 1], [u32::MAX, 0], [1, 1], u32::MAX, u64::MAX).is_none());
        assert!(
            dispatch(
                [u32::MAX, u32::MAX],
                [0, 0],
                [65536, 65536],
                u32::MAX,
                u64::MAX
            )
            .is_none()
        );
    }
}
