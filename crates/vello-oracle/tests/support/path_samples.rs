//! Offline center-sample occupancy for closed integer line contours; not AA coverage.
use super::path_work::{self, Command};

#[derive(Debug, PartialEq, Eq)]
pub struct Samples {
    pub path_hits: u64,
    pub unique_hits: u64,
    pub path_sample_tiles: u64,
    pub unique_sample_tiles: u64,
}

// A ray to the right; half-open in y and strict at a crossing on the sample.
fn contains(path: &[Command], x: u32, y: u32) -> bool {
    let (Command::Move(sx, sy), rest) = (&path[0], &path[1..]) else {
        unreachable!("classifier validated the path")
    };
    let (sx, sy) = (i128::from(*sx) * 2, i128::from(*sy) * 2);
    let (px, py) = (i128::from(x) * 2 + 1, i128::from(y) * 2 + 1);
    let (mut ax, mut ay) = (sx, sy);
    let mut inside = false;
    for cmd in rest {
        let (bx, by) = match *cmd {
            Command::Line(x, y) => (i128::from(x) * 2, i128::from(y) * 2),
            Command::Close => (sx, sy),
            Command::Move(..) => unreachable!("classifier validated the path"),
        };
        if (ay > py) != (by > py) {
            let cross = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
            if (by > ay && cross > 0) || (by < ay && cross < 0) {
                inside = !inside;
            }
        }
        (ax, ay) = (bx, by);
    }
    inside
}

/// Count pixel centers and their 16-by-16-style tile memberships using an even-odd rule.
/// Invalid paths and excessive storage or edge/sample checks return `None`.
pub fn sample(paths: &[Vec<Command>], width: u32, height: u32, tile: u32) -> Option<Samples> {
    path_work::classify(paths, width, height, tile)?;
    let pixels = u64::from(width).checked_mul(u64::from(height))?;
    let edges = paths.iter().try_fold(0u64, |sum, path| {
        sum.checked_add(u64::try_from(path.len()).ok()?.checked_sub(1)?)
    })?;
    if pixels > 1_000_000 || pixels.checked_mul(edges)? > 100_000_000 {
        return None;
    }
    let across = u64::from(width).div_ceil(u64::from(tile));
    let down = u64::from(height).div_ceil(u64::from(tile));
    let mut pixels_seen = vec![false; usize::try_from(pixels).ok()?];
    let mut tiles_seen = vec![false; usize::try_from(across.checked_mul(down)?).ok()?];
    let mut out = Samples {
        path_hits: 0,
        unique_hits: 0,
        path_sample_tiles: 0,
        unique_sample_tiles: 0,
    };
    for path in paths {
        let mut path_tiles = vec![false; tiles_seen.len()];
        for y in 0..height {
            for x in 0..width {
                if !contains(path, x, y) {
                    continue;
                }
                out.path_hits = out.path_hits.checked_add(1)?;
                let pi = usize::try_from(u64::from(y) * u64::from(width) + u64::from(x)).ok()?;
                if !pixels_seen[pi] {
                    pixels_seen[pi] = true;
                    out.unique_hits += 1;
                }
                let ti =
                    usize::try_from(u64::from(y / tile) * across + u64::from(x / tile)).ok()?;
                if !path_tiles[ti] {
                    path_tiles[ti] = true;
                    out.path_sample_tiles += 1;
                }
                if !tiles_seen[ti] {
                    tiles_seen[ti] = true;
                    out.unique_sample_tiles += 1;
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent winding-number implementation, not a ray parity toggle. Cross products
    // use a different orientation and traversal; winding parity also covers self-intersections.
    fn reference(points: &[(i32, i32)], x: u32, y: u32) -> bool {
        let (px, py) = (i64::from(x) * 2 + 1, i64::from(y) * 2 + 1);
        let mut winding = 0i32;
        for (&a, &b) in points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .take(points.len())
        {
            let (ax, ay, bx, by) = (
                i64::from(a.0) * 2,
                i64::from(a.1) * 2,
                i64::from(b.0) * 2,
                i64::from(b.1) * 2,
            );
            let side = (px - ax) * (by - ay) - (py - ay) * (bx - ax);
            if ay <= py && by > py && side < 0 {
                winding += 1;
            }
            if by <= py && ay > py && side > 0 {
                winding -= 1;
            }
        }
        winding % 2 != 0
    }

    fn polygon(p: &[(i32, i32)]) -> Vec<Command> {
        let mut out = vec![Command::Move(p[0].0, p[0].1)];
        out.extend(p[1..].iter().map(|&(x, y)| Command::Line(x, y)));
        out.push(Command::Close);
        out
    }

    #[test]
    fn exhaustive_small_triangles_match_independent_winding() {
        let pts: Vec<_> = (-1..=3)
            .flat_map(|y| (-1..=3).map(move |x| (x, y)))
            .collect();
        for &a in &pts {
            for &b in &pts {
                for &c in &pts {
                    let p = [a, b, c];
                    let path = polygon(&p);
                    for y in 0..4 {
                        for x in 0..4 {
                            assert_eq!(
                                contains(&path, x, y),
                                reference(&p, x, y),
                                "{p:?} at {x},{y}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn overlapping_clipped_and_degenerate_sample_counts() {
        let rectangle = polygon(&[(-2, -2), (3, -2), (3, 3), (-2, 3)]);
        let overlap = polygon(&[(2, 2), (4, 2), (4, 4), (2, 4)]);
        let empty = polygon(&[(1, 1), (1, 1), (1, 1)]);
        assert_eq!(
            sample(&[rectangle, overlap, empty], 4, 4, 2),
            Some(Samples {
                path_hits: 13,
                unique_hits: 12,
                path_sample_tiles: 5,
                unique_sample_tiles: 4,
            })
        );
    }

    #[test]
    fn bounds_and_invalid_paths_fail_closed() {
        assert_eq!(sample(&[], 0, 4, 2), None);
        assert_eq!(sample(&[], 4, 4, 0), None);
        assert_eq!(sample(&[], 1_000_001, 1, 2), None);
        let triangle = polygon(&[(0, 0), (2, 0), (0, 2)]);
        assert_eq!(sample(&vec![triangle; 34], 1000, 1000, 1), None);
        assert_eq!(
            sample(&[vec![Command::Line(1, 1), Command::Close]], 4, 4, 2),
            None
        );
        assert_eq!(
            sample(&[polygon(&[(i32::MAX, 0), (0, 0), (0, 1)])], 4, 4, 2),
            None
        );
        assert_eq!(
            sample(&[polygon(&[(0, 0), (2, 0), (0, 2)])], 1000, 1000, 1),
            Some(Samples {
                path_hits: 1,
                unique_hits: 1,
                path_sample_tiles: 1,
                unique_sample_tiles: 1
            })
        );
    }
}
