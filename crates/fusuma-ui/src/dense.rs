//! Dense grid placement (CSS `grid-auto-flow: row dense`): a child goes in the first place from the top left where it fits, so a
//! small one fills a hole an earlier row left, even though it comes later in the view.
//!
//! The normal walk of a grid places each child once, in order, and never looks back, so it keeps no more than a few bytes. Dense
//! has to remember which cells of every row above are taken, which is as many bytes as there are rows, so it needs `alloc`. It
//! is worked out as a table, from the spans alone, before a grid is walked: where each child goes (row and column) and which child
//! comes after which in reading order (row by row, left to right). The walk then takes the children in that order and the
//! columns from the table; everything else (row heights, spans, stretching) is the walk it always was.
//!
//! A grid of more than 8 columns is not dense (spans below the first row are only tracked for 8), and neither is one without `alloc`.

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
    row: u16,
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

impl<const N: usize> Tree<N> {
    /// Whether grid `i` places its children dense (and can: `alloc`, and 2 to 8 columns).
    #[cfg(all(feature = "alloc", feature = "box-model"))]
    pub(crate) fn dense_grid(&self, i: usize) -> bool {
        let n = &self.nodes[i];
        n.style.is_dense() && matches!(n.kind, Kind::Flow { cols: 2..=8, .. })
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
                .map(|c| (u32::from(c.row), u32::from(c.col)))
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
        let cols = usize::from(cols);
        let full: u16 = (1 << cols) - 1;
        // One bit per column, one byte per row.
        let mut taken: Vec<u8> = Vec::new();
        let mut placed: Vec<(u16, u8, u16)> = Vec::new();
        // Every row before this one is full: where the search for a place starts, so a long grid is not searched from the top each time.
        let mut from = 0usize;
        let mut c = self.live(self.nodes[i].first);
        while let Some(ci) = c {
            let n = &self.nodes[usize::from(ci)];
            let span = (n.style.span_of() as usize).min(cols);
            let rows = (n.style.rspan_of() as usize).max(1);
            let mask = (((1u16 << span) - 1) as u8, span);
            let (row, col) = 'found: {
                let mut r = from;
                loop {
                    if taken.len() < r + rows {
                        taken.resize(r + rows, 0);
                    }
                    for col in 0..=cols - mask.1 {
                        let bits = mask.0 << col;
                        if taken[r..r + rows].iter().all(|t| t & bits == 0) {
                            break 'found (r, col);
                        }
                    }
                    r += 1;
                }
            };
            for t in &mut taken[row..row + rows] {
                *t |= mask.0 << col;
            }
            while from < taken.len() && u16::from(taken[from]) == full {
                from += 1;
            }
            placed.push((u16::try_from(row).unwrap_or(u16::MAX), col as u8, ci));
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
