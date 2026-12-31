//! Checked geometry and tightly packed image storage for a future capture target.
//!
//! This arithmetic seam neither allocates nor renders. Callers must derive complete
//! ink and filter-output bounds independently; it does not calculate filter reach.

/// A nonempty, half-open rectangle in signed global coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Left edge in global pixels.
    pub x: i32,
    /// Top edge in global pixels.
    pub y: i32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Caller-supplied working rectangle and independent output restrictions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    /// Complete scratch working area, including every pixel the filter reads or writes.
    pub work: Rect,
    /// Complete foreground ink, before destination clipping.
    pub ink: Rect,
    /// Conservative affected output, before destination clipping.
    pub output: Rect,
    /// Caller-provided output clip in global coordinates (not an input clip).
    pub clip: Rect,
    /// Actual origin-zero destination dimensions.
    pub surface: (u32, u32),
}

/// Hard caller limits for tightly packed, equal-sized image planes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum working width in pixels.
    pub width: u32,
    /// Maximum working height in pixels.
    pub height: u32,
    /// Bytes in one pixel of one plane; zero is invalid.
    pub bytes_per_pixel: usize,
    /// Number of simultaneously live equal-sized planes; zero is invalid.
    pub planes: usize,
    /// Maximum combined bytes of those planes.
    pub bytes: usize,
}

/// Validated allocation-free description, not a reservation or rendering operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capture {
    /// Global scratch area, retained even when its ink is outside the surface.
    pub work: Rect,
    /// Affected output intersected with both the output clip and the destination.
    pub visible: Rect,
    /// The visible output's nonnegative origin in the scratch working area.
    pub visible_in_work: (u32, u32),
    /// Exact bytes per tightly packed row of one plane.
    pub row_bytes: usize,
    /// Exact combined bytes for the requested equal-sized planes.
    pub total_bytes: usize,
}

// Internal wide edges avoid signed subtraction/addition overflow.
#[derive(Clone, Copy)]
struct Edges {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

fn edges(rect: Rect) -> Option<Edges> {
    if rect.width == 0 || rect.height == 0 {
        return None;
    }
    let left = i64::from(rect.x);
    let top = i64::from(rect.y);
    let right = left + i64::from(rect.width);
    let bottom = top + i64::from(rect.height);
    // Future integer target APIs must represent the exclusive right/bottom too.
    if right > i64::from(i32::MAX) || bottom > i64::from(i32::MAX) {
        return None;
    }
    Some(Edges {
        left,
        top,
        right,
        bottom,
    })
}

fn contains(outer: Edges, inner: Edges) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

/// Checks caller-derived bounds and exact storage for tightly packed image planes.
///
/// `work` must contain the complete foreground and the *visible* output; neither
/// the surface nor the output clip truncates captured input. Returns `None` for
/// an empty visible output, invalid or unrepresentable edges, an insufficient work
/// area, or any exceeded/overflowing limit. It does not account for row padding,
/// allocator metadata, filter-specific auxiliary storage, target readback, or
/// overlapping planes: callers must separately budget those. No filter support,
/// clip semantics, capture correctness, or actual renderer integration is implied.
#[must_use]
pub fn plan(geometry: Geometry, limits: Limits) -> Option<Capture> {
    let work = edges(geometry.work)?;
    let ink = edges(geometry.ink)?;
    let output = edges(geometry.output)?;
    let clip = edges(geometry.clip)?;
    if geometry.surface.0 == 0
        || geometry.surface.1 == 0
        || geometry.surface.0 > i32::MAX as u32
        || geometry.surface.1 > i32::MAX as u32
        || geometry.work.width > limits.width
        || geometry.work.height > limits.height
        || limits.bytes_per_pixel == 0
        || limits.planes == 0
        || !contains(work, ink)
    {
        return None;
    }
    let visible = Edges {
        left: output.left.max(clip.left).max(0),
        top: output.top.max(clip.top).max(0),
        right: output
            .right
            .min(clip.right)
            .min(i64::from(geometry.surface.0)),
        bottom: output
            .bottom
            .min(clip.bottom)
            .min(i64::from(geometry.surface.1)),
    };
    if visible.left >= visible.right || visible.top >= visible.bottom || !contains(work, visible) {
        return None;
    }
    let row_bytes = usize::try_from(geometry.work.width)
        .ok()?
        .checked_mul(limits.bytes_per_pixel)?;
    let plane_bytes = row_bytes.checked_mul(usize::try_from(geometry.work.height).ok()?)?;
    // One Rust slice/allocation cannot address more than isize::MAX bytes.
    if plane_bytes > isize::MAX as usize {
        return None;
    }
    let total_bytes = plane_bytes.checked_mul(limits.planes)?;
    if total_bytes > limits.bytes {
        return None;
    }
    Some(Capture {
        work: geometry.work,
        visible: Rect {
            x: i32::try_from(visible.left).ok()?,
            y: i32::try_from(visible.top).ok()?,
            width: u32::try_from(visible.right - visible.left).ok()?,
            height: u32::try_from(visible.bottom - visible.top).ok()?,
        },
        visible_in_work: (
            u32::try_from(visible.left - work.left).ok()?,
            u32::try_from(visible.top - work.top).ok()?,
        ),
        row_bytes,
        total_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const fn r(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }
    fn example() -> (Geometry, Limits) {
        (
            Geometry {
                work: r(-4, -3, 14, 12),
                ink: r(-4, -3, 2, 2),
                output: r(-1, -1, 10, 9),
                clip: r(2, 1, 5, 6),
                surface: (8, 6),
            },
            Limits {
                width: 14,
                height: 12,
                bytes_per_pixel: 4,
                planes: 2,
                bytes: 1344,
            },
        )
    }
    #[test]
    fn outside_ink_remains_captured_and_output_clip_is_independent() {
        let (g, limits) = example();
        let p = plan(g, limits).unwrap();
        assert_eq!(p.work, g.work);
        assert_eq!(p.visible, r(2, 1, 5, 5));
        assert_eq!(p.visible_in_work, (6, 4));
        assert_eq!((p.row_bytes, p.total_bytes), (56, 1344));
        let p = plan(
            Geometry {
                clip: r(-8, -8, 40, 40),
                ..g
            },
            limits,
        )
        .unwrap();
        assert_eq!(p.visible, r(0, 0, 8, 6));
        assert_eq!(p.visible_in_work, (4, 3));
        let p = plan(
            Geometry {
                clip: r(1, 1, 6, 3),
                ..g
            },
            limits,
        )
        .unwrap();
        assert_eq!(p.visible, r(1, 1, 6, 3));
        assert_eq!(p.visible_in_work, (5, 4));
    }
    #[test]
    fn work_must_contain_ink_and_visible_on_every_edge() {
        let (g, limits) = example();
        for ink in [
            r(-5, -3, 1, 1),
            r(-4, -4, 1, 1),
            r(9, 0, 2, 1),
            r(0, 8, 1, 2),
        ] {
            assert_eq!(plan(Geometry { ink, ..g }, limits), None);
        }
        for work in [
            r(3, -3, 7, 12),
            r(-4, 2, 14, 7),
            r(-4, -3, 10, 12),
            r(-4, -3, 14, 8),
        ] {
            // Use inside ink for the first two, so visible containment alone rejects.
            let ink = r(work.x, work.y, 1, 1);
            assert_eq!(plan(Geometry { work, ink, ..g }, limits), None);
        }
    }
    #[test]
    fn caller_limits_empty_overflow_and_coordinate_edges_fail_closed() {
        let (g, l) = example();
        for limits in [
            Limits { width: 13, ..l },
            Limits { height: 11, ..l },
            Limits { bytes: 1343, ..l },
            Limits {
                bytes_per_pixel: 0,
                ..l
            },
            Limits { planes: 0, ..l },
            Limits {
                bytes_per_pixel: usize::MAX,
                ..l
            },
            Limits {
                planes: usize::MAX,
                ..l
            },
        ] {
            assert_eq!(plan(g, limits), None);
        }
        for invalid in [
            Geometry {
                work: r(0, 0, 0, 1),
                ..g
            },
            Geometry {
                ink: r(0, 0, 1, 0),
                ..g
            },
            Geometry {
                output: r(i32::MAX, 0, 1, 1),
                ..g
            },
            Geometry {
                clip: r(0, i32::MAX, 1, 1),
                ..g
            },
            Geometry {
                clip: r(40, 40, 1, 1),
                ..g
            },
            Geometry {
                surface: (0, 1),
                ..g
            },
            Geometry {
                surface: (i32::MAX as u32 + 1, 1),
                ..g
            },
        ] {
            assert_eq!(plan(invalid, l), None);
        }
        let extreme = Geometry {
            work: r(i32::MIN, 0, u32::MAX, 1),
            ink: r(i32::MIN, 0, 1, 1),
            output: r(0, 0, 1, 1),
            clip: r(0, 0, 1, 1),
            surface: (1, 1),
        };
        let big = Limits {
            width: u32::MAX,
            height: 1,
            bytes_per_pixel: 1,
            planes: 1,
            bytes: usize::MAX,
        };
        if usize::BITS > 32 {
            let p = plan(extreme, big).unwrap();
            assert_eq!(p.visible_in_work, (1 << 31, 0));
        } else {
            assert_eq!(plan(extreme, big), None);
        }
        let unit = Geometry {
            work: r(0, 0, 1, 1),
            ink: r(0, 0, 1, 1),
            output: r(0, 0, 1, 1),
            clip: r(0, 0, 1, 1),
            surface: (1, 1),
        };
        let too_large_plane = Limits {
            bytes_per_pixel: isize::MAX as usize + 1,
            planes: 1,
            bytes: usize::MAX,
            ..l
        };
        assert_eq!(plan(unit, too_large_plane), None);
    }
}
