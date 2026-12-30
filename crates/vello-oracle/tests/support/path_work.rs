//! Offline upper-bound work accounting for the matched, integer polygon workload.
//!
//! This deliberately accepts only a single explicitly closed line-only contour per path.
//! Tile counts cover each clipped path bounding box, not measured raster coverage, GPU
//! tiles, or the sum of edge bounding boxes. Curves and other path forms must be rejected
//! by the caller rather than silently treated as a line.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Move(i32, i32),
    Line(i32, i32),
    Close,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Work {
    pub paths: u64,
    pub segments: u64,
    pub path_bbox_tiles: u64,
    pub unique_bbox_tiles: u64,
}

/// Count nonzero line segments (including the closing edge) and conservative tile
/// candidates. Surface and tile dimensions are pixels; coordinates are signed pixels.
/// Invalid paths, arithmetic failure, and unreasonable diagnostic allocations reject.
pub fn classify(paths: &[Vec<Command>], width: u32, height: u32, tile: u32) -> Option<Work> {
    if width == 0 || height == 0 || tile == 0 {
        return None;
    }
    let across = u64::from(width).div_ceil(u64::from(tile));
    let down = u64::from(height).div_ceil(u64::from(tile));
    let cells = across.checked_mul(down)?;
    if cells > 1_000_000 {
        return None;
    }
    let mut occupied = vec![false; usize::try_from(cells).ok()?];
    let mut result = Work {
        paths: u64::try_from(paths.len()).ok()?,
        segments: 0,
        path_bbox_tiles: 0,
        unique_bbox_tiles: 0,
    };
    for path in paths {
        let Some((&Command::Move(sx, sy), rest)) = path.split_first() else {
            return None;
        };
        // Sumie's outline stores subpixel coordinates in i32; reject coordinates
        // that would be clamped there, rather than miscounting collapsed edges.
        let representable = |x: i32, y: i32| {
            [x, y].into_iter().all(|v| {
                let sub = i64::from(v) * 256;
                i64::from(i32::MIN) <= sub && sub <= i64::from(i32::MAX)
            })
        };
        if !representable(sx, sy) {
            return None;
        }
        let (mut current, start) = ((sx, sy), (sx, sy));
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (sx, sx, sy, sy);
        let mut closed = false;
        for (i, cmd) in rest.iter().enumerate() {
            let end = match *cmd {
                Command::Line(x, y) if !closed => (x, y),
                Command::Close if !closed && i + 1 == rest.len() => {
                    closed = true;
                    start
                }
                _ => return None,
            };
            if !representable(end.0, end.1) {
                return None;
            }
            if end != current {
                result.segments = result.segments.checked_add(1)?;
            }
            min_x = min_x.min(end.0);
            max_x = max_x.max(end.0);
            min_y = min_y.min(end.1);
            max_y = max_y.max(end.1);
            current = end;
        }
        if !closed {
            return None;
        }
        // Pixel boundary coordinates: half-open bounding rectangle. This is conservative
        // for the fixture's filled polygons, but is not a measurement of actual coverage.
        let x0 = i64::from(min_x).clamp(0, i64::from(width)) as u64;
        let x1 = i64::from(max_x).clamp(0, i64::from(width)) as u64;
        let y0 = i64::from(min_y).clamp(0, i64::from(height)) as u64;
        let y1 = i64::from(max_y).clamp(0, i64::from(height)) as u64;
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let t = u64::from(tile);
        let (tx0, tx1, ty0, ty1) = (x0 / t, (x1 - 1) / t, y0 / t, (y1 - 1) / t);
        let count = (tx1 - tx0 + 1).checked_mul(ty1 - ty0 + 1)?;
        result.path_bbox_tiles = result.path_bbox_tiles.checked_add(count)?;
        for y in ty0..=ty1 {
            for x in tx0..=tx1 {
                let index = usize::try_from(y.checked_mul(across)?.checked_add(x)?).ok()?;
                let cell = occupied.get_mut(index)?;
                if !*cell {
                    *cell = true;
                    result.unique_bbox_tiles = result.unique_bbox_tiles.checked_add(1)?;
                }
            }
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Command> {
        vec![
            Command::Move(x0, y0),
            Command::Line(x1, y0),
            Command::Line(x1, y1),
            Command::Line(x0, y1),
            Command::Close,
        ]
    }

    #[test]
    fn edges_and_union_distinguish_path_work_from_unique_tiles() {
        let paths = vec![rect(0, 0, 16, 16), rect(8, 8, 24, 24)];
        assert_eq!(
            classify(&paths, 32, 32, 16),
            Some(Work {
                paths: 2,
                segments: 8,
                path_bbox_tiles: 5,
                unique_bbox_tiles: 4
            })
        );
    }

    #[test]
    fn clipped_and_degenerate_shapes_are_not_misattributed() {
        let paths = vec![rect(-9, -9, 1, 1), rect(32, 0, 40, 4), rect(3, 3, 3, 3)];
        assert_eq!(
            classify(&paths, 32, 32, 16),
            Some(Work {
                paths: 3,
                segments: 8,
                path_bbox_tiles: 1,
                unique_bbox_tiles: 1
            })
        );
        assert_eq!(
            classify(&[rect(-1000, -1000, 1000, 1000)], 32, 32, 16)
                .unwrap()
                .unique_bbox_tiles,
            4
        );
        assert_eq!(
            classify(&[rect(i32::MIN, 0, i32::MAX, 1)], 32, 32, 16),
            None
        );
    }

    #[test]
    fn reject_invalid_or_unbounded_geometry() {
        assert_eq!(classify(&[], 0, 10, 4), None);
        assert_eq!(classify(&[], 10, 10, 0), None);
        assert_eq!(classify(&[], u32::MAX, u32::MAX, 1), None);
        assert_eq!(
            classify(&[vec![Command::Line(1, 1), Command::Close]], 32, 32, 16),
            None
        );
        assert_eq!(
            classify(
                &[vec![Command::Move(0, 0), Command::Line(1, 1)]],
                32,
                32,
                16
            ),
            None
        );
        assert_eq!(
            classify(
                &[vec![Command::Move(0, 0), Command::Close, Command::Close]],
                32,
                32,
                16
            ),
            None
        );
    }
}
