//! Dense grid placement (CSS `grid-auto-flow: row dense`): a child goes in the first place from the top left where it fits, so a
//! small one fills a hole an earlier row left, even though it comes later in the view.
//!
//! The normal walk of a grid places each child once, in order, and never looks back, so it keeps no more than a few bytes. Dense
//! has to remember which cells of every row above are taken: one byte per row up to eight columns, two above eight. It needs
//! `alloc` here (the search itself is `tsubo::dense::Packer`, over bytes it is lent). It
//! is worked out as a table, from the spans alone, before a grid is walked: where each child goes (row and column) and which child
//! comes after which in reading order (row by row, left to right). The walk then takes the children in that order and the
//! columns from the table; everything else (row heights, spans, stretching) is the walk it always was.
//!
//! A grid of more than 16 columns is not dense, and neither is one without `alloc`.

#[cfg(all(feature = "alloc", feature = "box-model"))]
use crate::tree::Kind;
use crate::tree::Tree;

/// No child.
#[cfg(all(feature = "alloc", feature = "box-model"))]
const NONE: u16 = u16::MAX;

/// Where a child of a dense grid goes, and which comes next; for the grid itself, which comes first.
#[cfg(all(feature = "alloc", feature = "box-model"))]
#[derive(Clone, Copy, Debug)]
struct Cell {
    next: u16,
    first: u16,
    row: u32,
    col: u8,
}

#[cfg(all(feature = "alloc", feature = "box-model"))]
const EMPTY: Cell = Cell {
    next: NONE,
    first: NONE,
    row: 0,
    col: 0,
};

/// The places of the children of the dense grids of a tree, indexed by node slot. Worked out again each time a grid is walked,
/// through `&self` (layout measures through shared references), so a cell is never out of date.
#[cfg(all(feature = "alloc", feature = "box-model"))]
#[derive(Clone, Debug, Default)]
pub(crate) struct Table {
    cells: core::cell::RefCell<alloc::vec::Vec<Cell>>,
}

#[cfg(all(feature = "alloc", feature = "box-model"))]
impl Table {
    pub(crate) const fn new() -> Self {
        Self {
            cells: core::cell::RefCell::new(alloc::vec::Vec::new()),
        }
    }
}

/// If scratch is unexpectedly short, append occupied rows instead of placing a child at the origin.
/// A tree has at most 65,535 nodes with row spans at most 15, so even one append per child fits u32.
#[cfg(all(feature = "alloc", feature = "box-model"))]
fn place(
    packer: &mut tsubo::dense::Packer,
    taken: &mut alloc::vec::Vec<u8>,
    cols: u8,
    span: u32,
    rows: u32,
) -> (u32, u32) {
    if let Some(at) = packer.place(taken, span, rows) {
        return at;
    }
    let stride = if cols > 8 { 2 } else { 1 };
    let row = taken.len() / stride;
    let width = span.clamp(1, u32::from(cols));
    let occupied = ((1u32 << width) - 1) as u16;
    let [lo, hi] = occupied.to_le_bytes();
    for _ in 0..rows.max(1) {
        taken.push(lo);
        if stride == 2 {
            taken.push(hi);
        }
    }
    (row as u32, 0)
}

impl<const N: usize> Tree<N> {
    /// Whether grid `i` places its children dense (and can: `alloc`, and 2 to 16 columns).
    #[cfg(all(feature = "alloc", feature = "box-model"))]
    pub(crate) fn dense_grid(&self, i: usize) -> bool {
        let n = &self.nodes[i];
        n.style.is_dense() && matches!(n.kind, Kind::Flow { cols: 2..=16, .. })
    }

    #[cfg(not(all(feature = "alloc", feature = "box-model")))]
    pub(crate) const fn dense_grid(&self, _: usize) -> bool {
        false
    }

    /// The first live child of `i` in the order a walk takes them: the view's, or a dense grid's reading order.
    pub(crate) fn first_in(&self, i: usize) -> Option<u16> {
        #[cfg(all(feature = "alloc", feature = "box-model"))]
        if self.dense_grid(i) {
            self.dense_work(i);
            return self
                .dense_cell(i)
                .and_then(|c| (c.first != NONE).then_some(c.first));
        }
        self.live(self.nodes[i].first)
    }

    /// The live child of `i` after `c` in the order a walk takes them.
    // The grid is only asked about when there is a dense layout to look up.
    #[cfg_attr(
        not(all(feature = "alloc", feature = "box-model")),
        allow(unused_variables)
    )]
    pub(crate) fn after(&self, i: usize, c: u16) -> Option<u16> {
        #[cfg(all(feature = "alloc", feature = "box-model"))]
        if self.dense_grid(i) {
            return self
                .dense_cell(usize::from(c))
                .and_then(|c| (c.next != NONE).then_some(c.next));
        }
        self.live(self.nodes[usize::from(c)].next)
    }

    /// The row and column child `c` of dense grid `i` goes in.
    pub(crate) fn dense_place(&self, c: u16) -> Option<(u32, u32)> {
        #[cfg(all(feature = "alloc", feature = "box-model"))]
        {
            self.dense_cell(usize::from(c))
                .map(|c| (c.row, u32::from(c.col)))
        }
        #[cfg(not(all(feature = "alloc", feature = "box-model")))]
        {
            let _ = c;
            None
        }
    }

    #[cfg(all(feature = "alloc", feature = "box-model"))]
    fn dense_cell(&self, slot: usize) -> Option<Cell> {
        self.dense.cells.borrow().get(slot).copied()
    }

    /// Works out where the children of dense grid `i` go: each, in the order of the view, takes the first place from the top left
    /// where all the cells it covers are free.
    #[cfg(all(feature = "alloc", feature = "box-model"))]
    fn dense_work(&self, i: usize) {
        use alloc::vec::Vec;
        let Kind::Flow { cols, .. } = self.nodes[i].kind else {
            return;
        };
        // A grid never has more rows than its children cover between them.
        // Nine to sixteen columns need two occupancy bytes per row.
        let mut rows = 0usize;
        let mut c = self.live(self.nodes[i].first);
        while let Some(ci) = c {
            let n = &self.nodes[usize::from(ci)];
            rows = rows.saturating_add((n.style.rspan_of() as usize).max(1));
            c = self.live(n.next);
        }
        let stride = if cols > 8 { 2 } else { 1 };
        let mut taken: Vec<u8> = alloc::vec![0; rows.saturating_mul(stride)];
        let mut packer = tsubo::dense::Packer::new(cols, &mut taken);
        let mut placed: Vec<(u32, u8, u16)> = Vec::new();
        let mut c = self.live(self.nodes[i].first);
        while let Some(ci) = c {
            let n = &self.nodes[usize::from(ci)];
            let (row, col) = place(
                &mut packer,
                &mut taken,
                cols,
                n.style.span_of(),
                n.style.rspan_of(),
            );
            placed.push((row, col as u8, ci));
            c = self.live(n.next);
        }
        placed.sort_unstable();
        let mut cells = self.dense.cells.borrow_mut();
        if cells.len() < self.nodes.len() {
            cells.resize(self.nodes.len(), EMPTY);
        }
        cells[i].first = placed.first().map_or(NONE, |p| p.2);
        for (k, &(row, col, ci)) in placed.iter().enumerate() {
            cells[usize::from(ci)] = Cell {
                next: placed.get(k + 1).map_or(NONE, |p| p.2),
                first: NONE,
                row,
                col,
            };
        }
    }
}

#[cfg(all(test, feature = "alloc", feature = "box-model"))]
mod tests {
    use super::*;

    #[test]
    fn regression_dense_table_reports_cells_before_layout_walk() {
        use crate::tree::Style;
        let mut tree = Tree::<0>::new();
        let grid = tree.grid(None, 3, Style::new().dense(true)).unwrap();
        let a = tree.spacer(Some(grid), Style::new().span(2)).unwrap();
        let b = tree.spacer(Some(grid), Style::new().span(2)).unwrap();
        let c = tree.spacer(Some(grid), Style::new().span(1)).unwrap();
        assert_eq!(tree.first_in(usize::from(grid.index)), Some(a.index));
        assert_eq!(tree.dense_place(a.index), Some((0, 0)));
        assert_eq!(tree.dense_place(c.index), Some((0, 2)));
        assert_eq!(tree.dense_place(b.index), Some((1, 0)));
        assert_eq!(tree.after(usize::from(grid.index), a.index), Some(c.index));
        assert_eq!(tree.after(usize::from(grid.index), c.index), Some(b.index));
    }

    #[test]
    fn regression_wide_dense_table_backfills_after_a_full_row() {
        use crate::tree::Style;
        assert_eq!(Style::new().span(16).span_of(), 15);
        for cols in [9u8, 12, 16] {
            let mut tree = Tree::<0>::new();
            let grid = tree.grid(None, cols, Style::new().dense(true)).unwrap();
            let a = tree.spacer(Some(grid), Style::new().span(1)).unwrap();
            let b = tree.spacer(Some(grid), Style::new().span(2)).unwrap();
            let c = tree.spacer(Some(grid), Style::new().span(1)).unwrap();
            let d = tree.spacer(Some(grid), Style::new().span(1)).unwrap();
            // A 15-span is representable by the toolkit, including for a
            // 16-column grid; Style deliberately does not represent span 16.
            let wide = tree
                .spacer(Some(grid), Style::new().span(cols.min(15)))
                .unwrap();
            let later = tree.spacer(Some(grid), Style::new().span(1)).unwrap();
            let _ = tree.first_in(usize::from(grid.index));
            for (id, expected) in [
                (a, (0, 0)),
                (b, (0, 1)),
                (c, (0, 3)),
                (d, (0, 4)),
                (wide, (1, 0)),
                (later, (0, 5)),
            ] {
                assert_eq!(tree.dense_place(id.index), Some(expected));
            }
        }
    }

    #[test]
    fn regression_short_dense_scratch_never_reuses_the_origin() {
        let mut taken = alloc::vec![0; 1];
        let mut packer = tsubo::dense::Packer::new(2, &mut taken);
        assert_eq!(place(&mut packer, &mut taken, 2, 2, 1), (0, 0));
        assert_eq!(place(&mut packer, &mut taken, 2, 1, 3), (1, 0));
        assert_eq!(place(&mut packer, &mut taken, 2, 1, 3), (1, 1));
        assert_eq!(taken, [3, 3, 3, 3]);

        let mut taken = alloc::vec![];
        let mut packer = tsubo::dense::Packer::new(3, &mut taken);
        assert_eq!(place(&mut packer, &mut taken, 3, 9, 0), (0, 0));
        assert_eq!(taken, [7]);
        assert_eq!(place(&mut packer, &mut taken, 3, 0, 2), (1, 0));
        assert_eq!(taken, [7, 1, 1]);
        assert_eq!(place(&mut packer, &mut taken, 3, 1, 2), (1, 1));

        let mut wide = alloc::vec![0; 2];
        let mut packer = tsubo::dense::Packer::new(12, &mut wide);
        assert_eq!(place(&mut packer, &mut wide, 12, 12, 1), (0, 0));
        assert_eq!(place(&mut packer, &mut wide, 12, 9, 2), (1, 0));
        assert_eq!(wide, [255, 15, 255, 1, 255, 1]);
        assert_eq!(place(&mut packer, &mut wide, 12, 1, 2), (1, 9));
    }
}
