//! Dense grid placement (CSS `grid-auto-flow: row dense`): a child goes in the first place from the top left where it fits, so a
//! small one fills a hole an earlier row left, even though it comes later.
//!
//! The usual walk of a grid places each child once, in order, and never looks back, so it keeps a few bytes. Dense has to
//! remember which cells of every row above are taken: one byte per row for up to eight columns and two for nine to sixteen.
//! Nothing is allocated here: the caller lends the bytes, and a [`Packer`] says where each child goes. A grid never has more rows
//! than its children cover between them (the sum of their row spans), so that many rows of scratch are always enough.
//!
//! The places go to the walk through [`Cells::placed`](crate::wrap::Cells::placed), with [`Wrap::dense`](crate::wrap::Wrap::dense)
//! set and the children handed out in reading order (row by row, left to right).

/// Where the search for a free place stands in a dense grid.
#[derive(Clone, Copy, Debug)]
pub struct Packer {
    cols: u8,
    #[cfg(test)]
    visited: usize,
    /// Every row before this one is full: where the search starts, so a long grid is not searched from the top each time.
    from: usize,
    /// A width-specific prefix whose rows have no contiguous opening of that width even for a one-row child.
    blocked: [u32; 8],
    // A placed footprint could not fit before its row. Since occupancy only
    // grows, no footprint containing it can fit before that row either. This
    // single bounded hint may be stale or inapplicable; that only costs scans.
    floor: (u32, u32, u32),
    // Two exact footprints retain first-fit lower bounds. Eviction loses only a hint.
    older: (u32, u32, u32),
    // Occupancy only grows: no identical footprint can start before its previous first-fit row.
    previous: (u32, u32, u32),
}

impl Packer {
    /// The most columns a dense grid has (one bit per column).
    pub const MAX_COLS: u8 = 16;

    /// A packer for an empty grid of `cols` columns (1 to 16), with `taken` cleared.
    /// Supply one byte per possible row for at most eight columns, two above eight.
    #[must_use]
    pub fn new(cols: u8, taken: &mut [u8]) -> Self {
        taken.fill(0);
        Self {
            cols: cols.clamp(1, Self::MAX_COLS),
            #[cfg(test)]
            visited: 0,
            from: 0,
            blocked: [0; 8],
            floor: (0, 0, 0),
            older: (0, 0, 0),
            previous: (0, 0, 0),
        }
    }

    /// The row and the column of the next child, `span` columns wide and `rows` rows tall: the first place from the top left
    /// where every cell it covers is free. `None` when `taken` (the bytes given to [`new`](Self::new)) has too few rows.
    /// Preserve the occupancy written by this packer between calls; clearing occupied cells invalidates its search cursors.
    pub fn place(&mut self, taken: &mut [u8], span: u32, rows: u32) -> Option<(u32, u32)> {
        if self.cols > 8 {
            return self.place_wide(taken, span, rows);
        }
        let cols = usize::from(self.cols);
        let span = (span.max(1) as usize).min(cols);
        let rows = rows.max(1) as usize;
        let full = ((1u16 << cols) - 1) as u8;
        let mask = ((1u16 << span) - 1) as u8;
        let mut r = self.from.max(self.blocked[span - 1] as usize);
        let mut blocked = r;
        if rows > 1 && (self.previous.0, self.previous.1) == (span as u32, rows as u32) {
            r = r.max(self.previous.2 as usize);
        } else if rows > 1 && (self.older.0, self.older.1) == (span as u32, rows as u32) {
            r = r.max(self.older.2 as usize);
        } else if rows > 1 && self.floor.0 <= span as u32 && self.floor.1 <= rows as u32 {
            r = r.max(self.floor.2 as usize);
        }
        let (row, col) = 'found: loop {
            #[cfg(test)]
            {
                self.visited += 1;
            }
            let (top, below) = taken.get(r..r.checked_add(rows)?)?.split_first()?;
            let mut opening = false;
            for col in 0..=cols - span {
                let bits = mask << col;
                if top & bits != 0 {
                    continue;
                }
                opening = true;
                if below.iter().all(|t| t & bits == 0) {
                    break 'found (r, col);
                }
            }
            // Occupancy only grows. Skip this row for this width forever only if even a one-row child
            // could not fit. A tall child's failure says nothing about a shorter child's first fit.
            if !opening && blocked == r {
                blocked += 1;
            }
            r += 1;
        };
        let placed_row = u32::try_from(row).ok()?;
        // `blocked` advances only through rejected rows before `row`, whose
        // checked conversion above proves that this conversion also fits.
        self.blocked[span - 1] = blocked as u32;
        if rows > 1 {
            self.remember(span as u32, rows as u32, placed_row);
        }
        for t in &mut taken[row..row + rows] {
            *t |= mask << col;
        }
        while taken.get(self.from) == Some(&full) {
            self.from += 1;
        }
        Some((placed_row, col as u32))
    }

    // Matching rows may be retried, not skipped: there can be another opening
    // to the right in that row. Occupancy must not be cleared between calls.
    fn remember(&mut self, span: u32, rows: u32, row: u32) {
        if (self.previous.0, self.previous.1) != (span, rows) {
            self.older = self.previous;
        }
        self.previous = (span, rows, row);
        // Rejecting a smaller footprint also excludes every containing one.
        if self.floor.0 == 0 || (span <= self.floor.0 && rows <= self.floor.1) {
            self.floor = self.previous;
        }
    }

    // Two bytes per row, low byte first; no alignment requirement or allocation.
    fn place_wide(&mut self, taken: &mut [u8], span: u32, rows: u32) -> Option<(u32, u32)> {
        let cols = usize::from(self.cols);
        let span = (span.max(1) as usize).min(cols);
        let rows = rows.max(1) as usize;
        let full = ((1u32 << cols) - 1) as u16;
        let mask = ((1u32 << span) - 1) as u16;
        let mut row = self.from;
        if (self.previous.0, self.previous.1) == (span as u32, rows as u32) {
            row = row.max(self.previous.2 as usize);
        } else if (self.older.0, self.older.1) == (span as u32, rows as u32) {
            row = row.max(self.older.2 as usize);
        } else if self.floor.0 <= span as u32 && self.floor.1 <= rows as u32 {
            row = row.max(self.floor.2 as usize);
        }
        let col = loop {
            #[cfg(test)]
            {
                self.visited += 1;
            }
            let start = row.checked_mul(2)?;
            let end = row.checked_add(rows)?.checked_mul(2)?;
            let lines = taken.get(start..end)?;
            let mut found = None;
            for col in 0..=cols - span {
                let bits = mask << col;
                if lines
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|pair| u16::from_le_bytes(*pair) & bits == 0)
                {
                    found = Some(col);
                    break;
                }
            }
            if let Some(col) = found {
                break col;
            }
            row = row.checked_add(1)?;
        };
        let result = (u32::try_from(row).ok()?, u32::try_from(col).ok()?);
        self.remember(span as u32, rows as u32, result.0);
        let start = row.checked_mul(2)?;
        let end = row.checked_add(rows)?.checked_mul(2)?;
        for pair in taken.get_mut(start..end)?.as_chunks_mut::<2>().0 {
            let bits = u16::from_le_bytes(*pair) | (mask << col);
            *pair = bits.to_le_bytes();
        }
        while let Some(pair) = self
            .from
            .checked_mul(2)
            .and_then(|i| i.checked_add(2).and_then(|end| taken.get(i..end)))
        {
            if u16::from_le_bytes([pair[0], pair[1]]) != full {
                break;
            }
            self.from += 1;
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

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
    fn regression_wide_dense_backfills_and_fails_atomically() {
        for cols in [9u8, 12, 16] {
            let mut taken = [0u8; 8];
            let mut packer = Packer::new(cols, &mut taken);
            for span in [1, 2, 1, 1] {
                assert!(packer.place(&mut taken, span, 1).is_some());
            }
            // A whole row cannot fit after the first five occupied cells.
            assert_eq!(packer.place(&mut taken, u32::from(cols), 1), Some((1, 0)));
            assert_eq!(packer.place(&mut taken, 1, 1), Some((0, 5)));
            assert_eq!(packer.place(&mut taken, 2, 1), Some((0, 6)));
            assert_eq!(packer.place(&mut taken, 1, 1), Some((0, 8)));
            let before = taken;
            assert_eq!(packer.place(&mut taken, 1, 9), None);
            assert_eq!(taken, before);
        }
    }

    #[test]
    fn packer_matches_independent_two_dimensional_first_fit() {
        let mut seed = 7123u64;
        for cols in 1usize..=16 {
            let stride = if cols > 8 { 2 } else { 1 };
            for shape in 0..100 {
                let mut taken = [0u8; 48];
                let mut occupied = [[false; 16]; 24];
                let taken = &mut taken[..24 * stride];
                let mut packer = Packer::new(cols as u8, taken);
                for step in 0..48 {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let span = 1 + ((seed >> 32) as usize % cols);
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let rows = 1 + ((seed >> 32) as usize % 4);
                    let (span, rows) = match shape {
                        0 => (cols.saturating_sub(1).max(1), 2),
                        1 => [(cols, 2), (1, 1), (cols, 2), (1, 3)][step % 4],
                        2 => [(1, 2), (1, 3)][step % 2],
                        3 => [(1, 2), (1, 3), (1, 4)][step % 3],
                        4 => [
                            (cols, 1),
                            (cols.saturating_sub(1).max(1), 1),
                            (1, 2),
                            (1, 1),
                        ][step % 4],
                        _ => (span, rows),
                    };
                    let mut expected = None;
                    'rows: for row in 0..=occupied.len() - rows {
                        for col in 0..=cols - span {
                            if occupied[row..row + rows]
                                .iter()
                                .all(|line| line[col..col + span].iter().all(|used| !used))
                            {
                                for line in &mut occupied[row..row + rows] {
                                    line[col..col + span].fill(true);
                                }
                                expected = Some((row as u32, col as u32));
                                break 'rows;
                            }
                        }
                    }
                    let mut before = [0; 48];
                    before[..taken.len()].copy_from_slice(taken);
                    let snapshot = packer;
                    assert_eq!(packer.place(taken, span as u32, rows as u32), expected);
                    if expected.is_none() {
                        assert_eq!(taken, &before[..taken.len()]);
                        assert_eq!(packer.previous, snapshot.previous);
                        assert_eq!(packer.older, snapshot.older);
                        assert_eq!(packer.floor, snapshot.floor);
                        assert_eq!(packer.blocked, snapshot.blocked);
                        assert_eq!(packer.from, snapshot.from);
                    }
                    for (row, line) in occupied.iter().enumerate() {
                        let bits = if stride == 2 {
                            u16::from_le_bytes([taken[2 * row], taken[2 * row + 1]])
                        } else {
                            u16::from(taken[row])
                        };
                        for (col, used) in line[..cols].iter().enumerate() {
                            assert_eq!((bits & (1 << col)) != 0, *used);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn shared_floor_matches_first_fit_with_changing_short_scratch() {
        const ROWS: usize = 24;
        let mut seed = 0x754d_2b19_u64;
        for cols in 1usize..=16 {
            let stride = if cols > 8 { 2 } else { 1 };
            for case in 0..80 {
                let mut bytes = [0u8; ROWS * 2];
                let mut occupied = [[false; 16]; ROWS];
                let mut p = Packer::new(cols as u8, &mut bytes);
                for step in 0..96 {
                    let mut next = || {
                        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                        (seed >> 32) as usize
                    };
                    // Retain occupancy outside the temporarily shortened slice.
                    // Wide odd byte counts must not expose a partial last row.
                    let size = next() % (ROWS * stride + 1);
                    let width = next() % (cols + 3);
                    let height = next() % 6;
                    let span = width.max(1).min(cols);
                    let rows = height.max(1);
                    let capacity = size / stride;
                    let mut expected = None;
                    if rows <= capacity {
                        'search: for row in 0..=capacity - rows {
                            for col in 0..=cols - span {
                                if occupied[row..row + rows]
                                    .iter()
                                    .all(|line| line[col..col + span].iter().all(|&used| !used))
                                {
                                    for line in &mut occupied[row..row + rows] {
                                        line[col..col + span].fill(true);
                                    }
                                    expected = Some((row as u32, col as u32));
                                    break 'search;
                                }
                            }
                        }
                    }
                    let before = bytes;
                    let snapshot = p;
                    assert_eq!(
                        p.place(&mut bytes[..size], width as u32, height as u32),
                        expected,
                        "cols={cols}, case={case}, step={step}, size={size}, span={width}, rows={height}"
                    );
                    if expected.is_none() {
                        assert_eq!(bytes, before);
                        assert_eq!(p.from, snapshot.from);
                        assert_eq!(p.blocked, snapshot.blocked);
                        assert_eq!(p.previous, snapshot.previous);
                        assert_eq!(p.older, snapshot.older);
                        assert_eq!(p.floor, snapshot.floor);
                    }
                    for (row, line) in occupied.iter().enumerate() {
                        let mask = if stride == 1 {
                            u16::from(bytes[row])
                        } else {
                            u16::from_le_bytes([bytes[2 * row], bytes[2 * row + 1]])
                        };
                        for (col, &used) in line[..cols].iter().enumerate() {
                            assert_eq!((mask & (1 << col)) != 0, used);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn odd_and_short_wide_scratch_do_not_get_partially_written() {
        for size in 0..4 {
            let mut taken = [0xff; 4];
            let mut packer = Packer::new(9, &mut taken[..size]);
            let before = taken;
            assert_eq!(packer.place(&mut taken[..size], 9, 2), None);
            assert_eq!(taken, before);
        }
    }

    #[test]
    fn repeated_wide_items_do_not_rescan_old_narrow_holes() {
        let mut taken = [0; 6400];
        let mut packer = Packer::new(3, &mut taken);
        for row in 0..6400 {
            assert_eq!(packer.place(&mut taken, 2, 1), Some((row, 0)));
            // Each search starts no further than one row behind its answer; the global full-row prefix is still empty.
            assert_eq!(packer.blocked[1], row);
            assert_eq!(packer.from, 0);
        }
        assert_eq!(packer.place(&mut taken, 1, 1), Some((0, 2)));
    }

    #[test]
    fn a_tall_miss_does_not_skip_an_open_row_for_a_short_child() {
        let mut taken = [0; 6];
        let mut packer = Packer::new(3, &mut taken);
        // Seed a monotonic occupancy prefix: row zero has room, but the row beneath cannot extend that opening.
        taken[..2].copy_from_slice(&[0b001, 0b010]);
        assert_eq!(packer.place(&mut taken, 2, 2), Some((2, 0)));
        assert_eq!(packer.blocked[1], 0);
        assert_eq!(packer.place(&mut taken, 2, 1), Some((0, 1)));
    }

    #[test]
    fn alternating_two_footprints_keep_both_search_hints() {
        for cols in [3u8, 9] {
            let mut taken = [0; 3200];
            let mut p = Packer::new(cols, &mut taken);
            let mut visited = 0usize;
            if cols == 3 {
                taken[0] = 0b011;
                taken[1] = 0b100;
            }
            for i in 0..400 {
                let (span, rows) = if cols == 3 {
                    (1, if i % 2 == 0 { 2 } else { 3 })
                } else {
                    (if i % 2 == 0 { 8 } else { 7 }, 1)
                };
                let before = p.visited;
                p.place(&mut taken, span, rows).unwrap();
                visited += p.visited - before;
            }
            std::println!("{cols} columns: {visited} row visits / 400 placements");
            assert!(visited < 2000, "{cols} columns visited {visited} rows");
            if cols == 3 {
                assert_eq!(p.place(&mut taken, 1, 1), Some((0, 2)));
            } else {
                assert_eq!(p.place(&mut taken, 1, 1), Some((0, 8)));
            }
        }
    }

    #[test]
    fn three_containing_footprints_do_not_rescan_old_holes() {
        const ITEMS: usize = 1600;
        for cols in [3u8, 9] {
            let mut taken = [0; ITEMS * 5 + 8];
            let mut p = Packer::new(cols, &mut taken);
            if cols == 3 {
                assert_eq!(p.place(&mut taken, 2, 1), Some((0, 0)));
                assert_eq!(p.place(&mut taken, 3, 1), Some((1, 0)));
            }
            let before = p.visited;
            for i in 0..ITEMS {
                let k = (i % 3) as u32;
                let (span, rows) = if cols == 3 { (1, 2 + k) } else { (8 - k, 1) };
                assert!(p.place(&mut taken, span, rows).is_some());
            }
            let visits = p.visited - before;
            assert!(visits < ITEMS * 6, "{cols} columns: {visits} visits");
            let hole = if cols == 3 { (0, 2) } else { (0, 8) };
            assert_eq!(p.place(&mut taken, 1, 1), Some(hole));
        }
    }

    #[test]
    fn profile_three_incomparable_footprints_and_backfill() {
        const ITEMS: usize = 1600;
        for cols in [4u8, 9] {
            let mut taken = [0; ITEMS * 10 + 16];
            let mut p = Packer::new(cols, &mut taken);
            assert_eq!(p.place(&mut taken, u32::from(cols) - 1, 1), Some((0, 0)));
            assert_eq!(p.place(&mut taken, u32::from(cols), 1), Some((1, 0)));
            assert!(p.place(&mut taken, 1, 5).is_some());
            let before = p.visited;
            for i in 0..ITEMS {
                let (span, rows) = match i % 3 {
                    0 => (3, 2),
                    1 => (2, 3),
                    _ => (1, 4),
                };
                assert!(p.place(&mut taken, span, rows).is_some());
            }
            let visits = p.visited - before;
            std::println!("{cols} columns: {visits} visits for {ITEMS} incomparable items");
            assert!(visits >= ITEMS);
            assert_eq!(p.place(&mut taken, 1, 1), Some((0, u32::from(cols) - 1)));
        }
    }

    #[test]
    fn profile_four_incomparable_footprints_and_backfill() {
        const ITEMS: usize = 1600;
        for cols in [5u8, 9] {
            let mut taken = [0; ITEMS * 12 + 16];
            let mut p = Packer::new(cols, &mut taken);
            assert_eq!(p.place(&mut taken, u32::from(cols) - 1, 1), Some((0, 0)));
            assert_eq!(p.place(&mut taken, u32::from(cols), 1), Some((1, 0)));
            assert!(p.place(&mut taken, 1, 6).is_some());
            let before = p.visited;
            for i in 0..ITEMS {
                let (span, rows) = [(4, 2), (3, 3), (2, 4), (1, 5)][i % 4];
                assert!(p.place(&mut taken, span, rows).is_some());
            }
            let visits = p.visited - before;
            std::println!("{cols} columns: {visits} visits for {ITEMS} incomparable items");
            assert!(visits >= ITEMS);
            assert_eq!(p.place(&mut taken, 1, 1), Some((0, u32::from(cols) - 1)));
        }
    }

    #[test]
    fn incomparable_floor_evictions_match_independent_oracle_with_short_scratch() {
        const ROWS: usize = 512;
        let mut seed = 0x4ee1_308a_d931_u64;
        for cols in [4usize, 5, 8, 9, 12, 16] {
            let stride = if cols > 8 { 2 } else { 1 };
            for case in 0..12 {
                let mut bytes = [0u8; ROWS * 2];
                let mut occupied = [[false; 16]; ROWS];
                let mut p = Packer::new(cols as u8, &mut bytes);
                for step in 0..240 {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let k = ((seed >> 32) as usize) % 6;
                    let (span, height) = [(1, 7), (2, 6), (3, 5), (4, 4), (5, 3), (6, 2)][k];
                    let span = span.min(cols);
                    let size = if step % 7 == 0 {
                        ((seed >> 16) as usize) % (ROWS * stride + 1)
                    } else {
                        ROWS * stride
                    };
                    let cap = size / stride;
                    let mut expected = None;
                    if height <= cap {
                        'search: for row in 0..=cap - height {
                            for col in 0..=cols - span {
                                if occupied[row..row + height]
                                    .iter()
                                    .all(|line| line[col..col + span].iter().all(|&b| !b))
                                {
                                    for line in &mut occupied[row..row + height] {
                                        line[col..col + span].fill(true);
                                    }
                                    expected = Some((row as u32, col as u32));
                                    break 'search;
                                }
                            }
                        }
                    }
                    let before = bytes;
                    let snapshot = p;
                    assert_eq!(
                        p.place(&mut bytes[..size], span as u32, height as u32),
                        expected,
                        "cols={cols}, case={case}, step={step}, size={size}"
                    );
                    if expected.is_none() {
                        assert_eq!(bytes, before);
                        assert_eq!(p.floor, snapshot.floor);
                        assert_eq!(p.previous, snapshot.previous);
                        assert_eq!(p.older, snapshot.older);
                        assert_eq!(p.blocked, snapshot.blocked);
                        assert_eq!(p.from, snapshot.from);
                    }
                    for (row, line) in occupied.iter().enumerate() {
                        let mask = if stride == 1 {
                            u16::from(bytes[row])
                        } else {
                            u16::from_le_bytes([bytes[2 * row], bytes[2 * row + 1]])
                        };
                        for (col, &used) in line[..cols].iter().enumerate() {
                            assert_eq!(
                                (mask & (1 << col)) != 0,
                                used,
                                "cols={cols}, case={case}, step={step}, row={row}, col={col}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_third_footprint_evicts_only_a_hint() {
        for cols in [3u8, 9] {
            let mut taken = [0; 128];
            let mut p = Packer::new(cols, &mut taken);
            for rows in [2, 3, 4, 2, 3, 4] {
                assert!(p.place(&mut taken, 1, rows).is_some());
                assert_eq!((p.previous.0, p.previous.1), (1, rows));
                assert_ne!((p.older.0, p.older.1), (1, rows));
            }
            // Eviction does not prevent backfilling an earlier one-row hole.
            let mut taken = [0; 128];
            let mut p = Packer::new(cols, &mut taken);
            taken[0] = 0b011;
            if cols == 3 {
                taken[1] = 0b100;
            } else {
                taken[2] = 0b100;
            }
            for rows in [2, 3, 4] {
                assert!(p.place(&mut taken, 1, rows).is_some());
            }
            assert_eq!(p.place(&mut taken, 1, 1), Some((0, 2)));
        }
    }

    // Keep this a unit test: the production mutation profile runs `--lib`.
    #[test]
    fn regression_dense_footprint_hint_matches_both_dimensions_after_eviction() {
        const ROWS: usize = 8;
        for cols in [3usize, 9] {
            let second_width = if cols > 8 { 8 } else { 2 };
            let shapes = [(1, 2), (1, 3), (second_width, 2), (second_width, 3)];
            let stride = if cols > 8 { 2 } else { 1 };
            let mut older_hit = false;
            let mut width_only_collision = false;
            let mut height_only_collision = false;
            let mut eviction_then_revisit = false;
            // Every six-step word over four footprints, including A/B/A and A/B/C/A.
            for mut word in 0..4usize.pow(6) {
                let mut occupancy = [[false; 16]; ROWS];
                let mut bytes = [0u8; ROWS * 2];
                let taken = &mut bytes[..ROWS * stride];
                let mut p = Packer::new(cols as u8, taken);
                let mut evicted = None;
                for _ in 0..6 {
                    let (span, height) = shapes[word % shapes.len()];
                    word /= shapes.len();
                    let mut expected = None;
                    'search: for row in 0..=ROWS - height {
                        for col in 0..=cols - span {
                            if occupancy[row..row + height]
                                .iter()
                                .all(|line| line[col..col + span].iter().all(|&used| !used))
                            {
                                expected = Some((row as u32, col as u32));
                                for line in &mut occupancy[row..row + height] {
                                    line[col..col + span].fill(true);
                                }
                                break 'search;
                            }
                        }
                    }
                    let current = (span as u32, height as u32);
                    let previous = (p.previous.0, p.previous.1);
                    let older = (p.older.0, p.older.1);
                    let before = p;
                    let mut bytes_before = [0; ROWS * 2];
                    bytes_before[..taken.len()].copy_from_slice(taken);
                    assert_eq!(p.place(taken, current.0, current.1), expected);
                    if expected.is_some() {
                        older_hit |= older == current && previous != current;
                        width_only_collision |= previous.0 == current.0 && previous.1 != current.1;
                        height_only_collision |= previous.1 == current.1 && previous.0 != current.0;
                        eviction_then_revisit |= evicted == Some(current);
                        if previous != current && older != current && older.0 != 0 {
                            evicted = Some(older);
                        }
                    } else {
                        assert_eq!(p.previous, before.previous);
                        assert_eq!(p.older, before.older);
                        assert_eq!(p.floor, before.floor);
                        assert_eq!(p.blocked, before.blocked);
                        assert_eq!(p.from, before.from);
                        assert_eq!(taken, &bytes_before[..ROWS * stride]);
                    }
                    for (r, line) in occupancy.iter().enumerate() {
                        let mask = if stride == 1 {
                            u16::from(taken[r])
                        } else {
                            u16::from_le_bytes([taken[2 * r], taken[2 * r + 1]])
                        };
                        for (c, &used) in line[..cols].iter().enumerate() {
                            assert_eq!((mask & (1 << c)) != 0, used);
                        }
                    }
                }
            }
            assert!(older_hit, "older footprint reached: {cols} columns");
            assert!(
                width_only_collision,
                "same width, different height: {cols} columns"
            );
            assert!(
                height_only_collision,
                "same height, different width: {cols} columns"
            );
            assert!(
                eviction_then_revisit,
                "evicted footprint revisited: {cols} columns"
            );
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
