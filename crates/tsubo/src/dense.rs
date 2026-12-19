//! Dense grid placement (CSS `grid-auto-flow: row dense`): a child goes in the first place from the top left where it fits, so a
//! small one fills a hole an earlier row left, even though it comes later.
//!
//! The usual walk of a grid places each child once, in order, and never looks back, so it keeps a few bytes. Dense has to
//! remember which cells of every row above are taken: one byte per row (a bit per column, so at most 8 columns). Nothing is
//! allocated here: the caller lends the bytes, and a [`Packer`] says where each child goes. A grid never has more rows than its
//! children cover between them (the sum of their row spans), so that many bytes are always enough.
//!
//! The places go to the walk through [`Cells::placed`](crate::wrap::Cells::placed), with [`Wrap::dense`](crate::wrap::Wrap::dense)
//! set and the children handed out in reading order (row by row, left to right).

/// Where the search for a free place stands in a dense grid.
#[derive(Clone, Copy, Debug)]
pub struct Packer {
    cols: u8,
    /// Every row before this one is full: where the search starts, so a long grid is not searched from the top each time.
    from: usize,
}

impl Packer {
    /// The most columns a dense grid has (a bit of a byte each).
    pub const MAX_COLS: u8 = 8;

    /// A packer for an empty grid of `cols` columns (1 to 8), with `taken` cleared: one byte for every row the grid may have.
    #[must_use]
    pub fn new(cols: u8, taken: &mut [u8]) -> Self {
        taken.fill(0);
        Self {
            cols: cols.clamp(1, Self::MAX_COLS),
            from: 0,
        }
    }

    /// The row and the column of the next child, `span` columns wide and `rows` rows tall: the first place from the top left
    /// where every cell it covers is free. `None` when `taken` (the bytes given to [`new`](Self::new)) has too few rows.
    pub fn place(&mut self, taken: &mut [u8], span: u32, rows: u32) -> Option<(u32, u32)> {
        let cols = usize::from(self.cols);
        let span = (span.max(1) as usize).min(cols);
        let rows = rows.max(1) as usize;
        let full = ((1u16 << cols) - 1) as u8;
        let mask = ((1u16 << span) - 1) as u8;
        let mut r = self.from;
        let (row, col) = 'found: loop {
            let lines = taken.get(r..r.checked_add(rows)?)?;
            for col in 0..=cols - span {
                let bits = mask << col;
                if lines.iter().all(|t| t & bits == 0) {
                    break 'found (r, col);
                }
            }
            r += 1;
        };
        for t in &mut taken[row..row + rows] {
            *t |= mask << col;
        }
        while taken.get(self.from) == Some(&full) {
            self.from += 1;
        }
        Some((u32::try_from(row).ok()?, col as u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_child_fills_the_hole_an_earlier_row_left() {
        let mut taken = [0u8; 8];
        let mut p = Packer::new(3, &mut taken);
        // Two columns, then two again (no room next to the first: the next row), then one: it goes back up.
        assert_eq!(p.place(&mut taken, 2, 1), Some((0, 0)));
        assert_eq!(p.place(&mut taken, 2, 1), Some((1, 0)));
        assert_eq!(p.place(&mut taken, 1, 1), Some((0, 2)));
        assert_eq!(p.place(&mut taken, 1, 1), Some((1, 2)));
        assert_eq!(p.place(&mut taken, 3, 1), Some((2, 0)));
    }

    #[test]
    fn a_child_over_rows_keeps_its_columns_in_each() {
        let mut taken = [0u8; 8];
        let mut p = Packer::new(2, &mut taken);
        assert_eq!(p.place(&mut taken, 1, 3), Some((0, 0)));
        assert_eq!(p.place(&mut taken, 2, 1), Some((3, 0)));
        assert_eq!(p.place(&mut taken, 1, 1), Some((0, 1)));
        assert_eq!(p.place(&mut taken, 1, 2), Some((1, 1)));
    }

    #[test]
    fn regression_dense_packer_matches_independent_first_fit_with_holes() {
        fn reference(
            occupied: &mut [[bool; 8]; 24],
            cols: usize,
            span: usize,
            rows: usize,
        ) -> Option<(u32, u32)> {
            for row in 0..=occupied.len().saturating_sub(rows) {
                for col in 0..=cols - span {
                    if occupied[row..row + rows]
                        .iter()
                        .all(|line| line[col..col + span].iter().all(|&used| !used))
                    {
                        for line in &mut occupied[row..row + rows] {
                            line[col..col + span].fill(true);
                        }
                        return Some((row as u32, col as u32));
                    }
                }
            }
            None
        }
        let mut seed = 31337u64;
        let mut next = |limit: u32| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) as u32) % limit
        };
        for cols in 2..=8 {
            for case in 0..200 {
                let mut taken = [0u8; 24];
                let mut occupied = [[false; 8]; 24];
                let mut packer = Packer::new(cols as u8, &mut taken);
                for step in 0..48 {
                    // Alternating wide and narrow children leaves persistent holes;
                    // random heights make a placement depend on several rows.
                    let span = if step % 4 < 2 {
                        cols - 1
                    } else {
                        1 + next(cols as u32) as usize
                    };
                    let rows = 1 + next(4) as usize;
                    let expected = reference(&mut occupied, cols, span, rows);
                    let actual = packer.place(&mut taken, span as u32, rows as u32);
                    assert_eq!(
                        actual, expected,
                        "cols={cols}, case={case}, step={step}, span={span}, rows={rows}"
                    );
                    for (bits, line) in taken.iter().zip(occupied.iter()) {
                        for (col, &used) in line[..cols].iter().enumerate() {
                            assert_eq!(
                                (*bits & (1 << col)) != 0,
                                used,
                                "cols={cols}, case={case}, step={step}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn too_few_rows_is_said_not_overrun() {
        let mut taken = [0u8; 2];
        let mut p = Packer::new(2, &mut taken);
        assert_eq!(p.place(&mut taken, 2, 2), Some((0, 0)));
        assert_eq!(p.place(&mut taken, 1, 1), None);
        assert_eq!(p.place(&mut taken, 1, u32::MAX), None);
        // A span wider than the grid is the whole row; no columns is one.
        let mut taken = [0xffu8; 2];
        let mut p = Packer::new(0, &mut taken);
        assert_eq!(p.place(&mut taken, 9, 1), Some((0, 0)));
        assert_eq!(p.place(&mut taken, 0, 0), Some((1, 0)));
    }

    #[test]
    fn the_rows_children_cover_between_them_are_always_enough() {
        let mut seed = 9u64;
        let mut next = |n: u32| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) as u32) % n
        };
        for _ in 0..2_000 {
            let cols = 1 + next(8) as u8;
            let mut kids = [(0u32, 0u32); 12];
            let n = 1 + next(12) as usize;
            let mut sum = 0usize;
            for k in &mut kids[..n] {
                *k = (1 + next(4), 1 + next(4));
                sum += k.1 as usize;
            }
            let mut taken = [0u8; 48];
            let mut p = Packer::new(cols, &mut taken[..sum]);
            let mut seen = [[false; 8]; 48];
            for &(span, rows) in &kids[..n] {
                let (row, col) = p.place(&mut taken[..sum], span, rows).unwrap();
                let span = span.min(u32::from(cols));
                for r in row..row + rows {
                    for c in col..col + span {
                        assert!(!seen[r as usize][c as usize], "two children in one cell");
                        seen[r as usize][c as usize] = true;
                    }
                }
            }
        }
    }
}
