//! A path's coverage split for the GPU: the runs it covers wholly as rectangles (rows with the same run merged
//! downwards), drawn as plain quads, and its edges in narrow boxes, the only part that goes up as a mask. A large
//! panel is then four thin strips of coverage and one rectangle, not its whole box of bytes.

use alloc::vec::Vec;

/// How far apart (pixels) an edge run may be from the last one of a box and still join it.
const NEAR: i32 = 4;

/// How many rectangles and boxes may grow at once (rows out of order would keep them all open).
const OPEN: usize = 32;

/// The pieces of one coverage: wholly covered rectangles, boxes of edges, and which box each edge run is in.
#[derive(Debug, Default)]
pub(super) struct Split {
    /// `x0, y0, x1, y1`, device pixels.
    pub solids: Vec<[i32; 4]>,
    /// Each box: `x0, y0, x1, y1`, and how many pixels its runs cover (for how tight it is).
    pub boxes: Vec<([i32; 4], u32)>,
    /// For each run of the coverage, its box (`u32::MAX` for a run covered wholly).
    pub owner: Vec<u32>,
    /// The edge runs in order of their box: those of box `k` are `order[first[k]..first[k + 1]]`.
    pub order: Vec<u32>,
    pub first: Vec<u32>,
    /// Counting-sort write cursors, retained across paths to reuse their allocation.
    next: Vec<u32>,
    /// Rectangles and boxes still growing: their index, and the last row and run they took.
    open_solids: Vec<u32>,
    open_boxes: Vec<(u32, i32, i32, i32)>,
}

impl Split {
    /// Splits `runs` (row, first column, length, and `u32::MAX` for a run covered wholly), rows in any order.
    pub fn of(&mut self, runs: &[(i32, i32, u32, u32)]) {
        self.solids.clear();
        self.boxes.clear();
        self.owner.clear();
        self.open_solids.clear();
        self.open_boxes.clear();
        for &(y, x, n, from) in runs {
            let n = n as i32;
            if from == u32::MAX {
                self.owner.push(u32::MAX);
                self.solid(y, x, n);
            } else {
                let b = self.edge(y, x, n);
                self.owner.push(b);
            }
        }
        // The edge runs, box by box (a counting sort).
        self.first.clear();
        self.first.resize(self.boxes.len() + 1, 0);
        for &b in &self.owner {
            if b != u32::MAX {
                self.first[b as usize + 1] += 1;
            }
        }
        for k in 1..self.first.len() {
            self.first[k] += self.first[k - 1];
        }
        self.order.clear();
        self.order.resize(self.first[self.boxes.len()] as usize, 0);
        self.next.clear();
        self.next.extend_from_slice(&self.first);
        for (i, &b) in self.owner.iter().enumerate() {
            if b != u32::MAX {
                self.order[self.next[b as usize] as usize] = i as u32;
                self.next[b as usize] += 1;
            }
        }
    }

    /// A run covered wholly: the rectangle above it grows down when it is the same run, else one starts.
    fn solid(&mut self, y: i32, x: i32, n: i32) {
        self.open_solids
            .retain(|&k| self.solids[k as usize][3] >= y);
        for &k in &self.open_solids {
            let r = &mut self.solids[k as usize];
            if r[3] == y && r[0] == x && r[2] == x + n {
                r[3] = y + 1;
                return;
            }
        }
        if self.open_solids.len() == OPEN {
            self.open_solids.remove(0);
        }
        self.open_solids.push(self.solids.len() as u32);
        self.solids.push([x, y, x + n, y + 1]);
    }

    /// An edge run: it joins a box whose last run was on the row above and near it, while the box stays tight (no
    /// more than four times the pixels its runs cover, and a little); else a box starts. Its box.
    fn edge(&mut self, y: i32, x: i32, n: i32) -> u32 {
        self.open_boxes.retain(|&(_, last, ..)| last >= y - 1);
        for o in &mut self.open_boxes {
            let (k, last, lx, ln) = *o;
            let near = x <= lx + ln + NEAR && lx <= x + n + NEAR;
            if last != y - 1 || !near {
                continue;
            }
            let (b, filled) = &mut self.boxes[k as usize];
            let grown = [b[0].min(x), b[1], b[2].max(x + n), y + 1];
            let area = i64::from(grown[2] - grown[0]) * i64::from(grown[3] - grown[1]);
            let covered = i64::from(*filled) + i64::from(n);
            if area > 4 * covered + 1024 {
                continue;
            }
            *b = grown;
            *filled += n as u32;
            *o = (k, y, x, n);
            return k;
        }
        let k = self.boxes.len() as u32;
        self.boxes.push(([x, y, x + n, y + 1], n as u32));
        if self.open_boxes.len() == OPEN {
            self.open_boxes.remove(0);
        }
        self.open_boxes.push((k, y, x, n));
        k
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel with cut corners as the rasterizer gives it: edges one or two pixels wide down both sides, whole runs
    /// between, edge rows along the top and the bottom.
    fn panel() -> Vec<(i32, i32, u32, u32)> {
        let mut runs = Vec::new();
        let mut at = 0;
        let mut edge = |runs: &mut Vec<_>, y, x, n| {
            runs.push((y, x, n, at));
            at += n;
        };
        edge(&mut runs, 10, 30, 200);
        for y in 11..200 {
            let cut = (20 - (y - 11)).max(0);
            edge(&mut runs, y, 10 + cut, 2);
            runs.push((y, 12 + cut, (216 - 2 * cut) as u32, u32::MAX));
            edge(&mut runs, y, 228 - cut, 2);
        }
        edge(&mut runs, 200, 12, 216);
        runs
    }

    fn inside(b: [i32; 4], (y, x, n, _): (i32, i32, u32, u32)) -> bool {
        b[0] <= x && x + n as i32 <= b[2] && b[1] <= y && y < b[3]
    }

    #[test]
    fn every_run_is_in_one_piece_that_holds_it() {
        let runs = panel();
        let mut s = Split::default();
        s.of(&runs);
        assert_eq!(s.owner.len(), runs.len());
        // Each edge run once in the order, in its box's stretch, inside its box.
        let mut seen = alloc::vec![0u32; runs.len()];
        for k in 0..s.boxes.len() {
            for &i in &s.order[s.first[k] as usize..s.first[k + 1] as usize] {
                assert_eq!(s.owner[i as usize], k as u32);
                assert!(inside(s.boxes[k].0, runs[i as usize]));
                seen[i as usize] += 1;
            }
        }
        for (i, r) in runs.iter().enumerate() {
            if r.3 == u32::MAX {
                assert_eq!(s.owner[i], u32::MAX);
                // Its pixels in exactly one rectangle.
                for x in r.1..r.1 + r.2 as i32 {
                    let n = s
                        .solids
                        .iter()
                        .filter(|b| inside(**b, (r.0, x, 1, 0)))
                        .count();
                    assert_eq!(n, 1, "{r:?}");
                }
            } else {
                assert_eq!(seen[i], 1, "{r:?}");
            }
        }
        // And no rectangle covers more than the runs.
        let solid: i64 = runs
            .iter()
            .filter(|r| r.3 == u32::MAX)
            .map(|r| i64::from(r.2))
            .sum();
        let rects: i64 = s
            .solids
            .iter()
            .map(|b| i64::from(b[2] - b[0]) * i64::from(b[3] - b[1]))
            .sum();
        assert_eq!(solid, rects);
    }

    #[test]
    fn a_panel_goes_up_as_thin_strips_and_a_few_rectangles() {
        let runs = panel();
        let mut s = Split::default();
        s.of(&runs);
        let bytes: i64 = s
            .boxes
            .iter()
            .map(|(b, _)| i64::from(b[2] - b[0]) * i64::from(b[3] - b[1]))
            .sum();
        // The box of the panel is 220 by 191; its edges cover about 1 200 pixels.
        assert!(bytes < 8_000, "{bytes} in {} boxes", s.boxes.len());
        assert!(s.boxes.len() <= 8, "{}", s.boxes.len());
        // The straight middle is one rectangle; the cut corners a rectangle a row.
        assert!(s.solids.len() <= 22, "{}", s.solids.len());
    }

    #[test]
    fn the_two_sides_of_a_narrow_shape_go_up_apart() {
        // A bar 30 wide: its two edges, a pixel each, a box each, not one box across the bar; below row 30 only the
        // right edge goes on, which must not join the left edge's box.
        let runs: Vec<_> = (0..60u32)
            .flat_map(|y| {
                let y = y as i32;
                let left = [(y, 0, 1, 2 * y as u32), (y, 1, 28, u32::MAX)];
                let keep = if y < 30 { 2 } else { 0 };
                left.into_iter()
                    .take(keep)
                    .chain([(y, 29, 1, 2 * y as u32 + 1)])
            })
            .collect();
        let mut s = Split::default();
        s.of(&runs);
        assert_eq!(s.boxes.len(), 2, "{:?}", s.boxes);
        assert!(s.boxes.iter().all(|(b, _)| b[2] - b[0] == 1));
    }

    #[test]
    fn reused_sort_cursors_preserve_stable_groups_across_paths() {
        let mixed = panel();
        let many: Vec<_> = (0..40).map(|x| (0, x * 10, 1, x as u32)).collect();
        let solids = [(0, 0, 3, u32::MAX), (1, 0, 3, u32::MAX)];
        let mut s = Split::default();
        s.of(&many);
        let capacity = s.next.capacity();
        let pointer = s.next.as_ptr();
        assert!(capacity >= 41);
        for runs in [&mixed[..], &[][..], &solids[..], &many[..], &mixed[..]] {
            s.of(runs);
            let mut reference = Vec::new();
            let mut first = alloc::vec![0];
            for k in 0..s.boxes.len() {
                reference.extend(
                    s.owner
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &b)| (b == k as u32).then_some(i as u32)),
                );
                first.push(reference.len() as u32);
            }
            assert_eq!(s.first, first);
            assert_eq!(s.order, reference);
            assert_eq!(s.next.capacity(), capacity);
            assert_eq!(s.next.as_ptr(), pointer);
        }
    }

    #[test]
    fn rows_out_of_order_still_land_in_pieces() {
        let mut runs = panel();
        runs.reverse();
        let mut s = Split::default();
        s.of(&runs);
        for (i, r) in runs.iter().enumerate() {
            if r.3 != u32::MAX {
                assert!(inside(s.boxes[s.owner[i] as usize].0, *r));
            }
        }
    }
}
