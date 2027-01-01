//! Named grid areas (CSS `grid-template-areas`) on top of a grid's own placement: a grid puts its children in the first free
//! run of columns, row by row, and a child may cover several columns and rows. An area template says which cells belong to
//! which name; [`Areas::step`] works out the columns and rows a name covers and says which empty cells (`.`) before it need a
//! filler, so the children land where the template says. Nothing here is allocated: a template is at most 8 by 8 cells.
//!
//! ```text
//! header header header
//! nav    main   aside
//! nav    footer footer
//! ```
//!
//! Rows are written one after the other, separated by `/`: `"header header header / nav main aside / nav footer footer"`.
//! Areas are placed in the order their first cell comes in (left to right, top to bottom), as a grid fills.
//!
//! ```
//! use tsubo::areas::{Areas, Step};
//!
//! let mut areas = Areas::new("a . b").unwrap();
//! assert_eq!(areas.step("a"), Ok(Step::Area { span: 1, rows: 1 }));
//! // Before `b` the grid needs an empty child for the hole; then `b` is next.
//! assert_eq!(areas.step("b"), Ok(Step::Hole));
//! assert_eq!(areas.step("b"), Ok(Step::Area { span: 1, rows: 1 }));
//! ```

/// The most columns and rows a template has (a grid spans down in its first 8 columns).
pub const MAX_AREAS: usize = 8;

/// How many columns of at least `min` pixels, with `gap` between them, fit in `width` (CSS `repeat(auto-fill, minmax(min, 1fr))`):
/// at least 1 and at most `max` (a grid has 8 columns to span down). Call it with the width the page has now (in `Env`, or the
/// screen's) and build the grid with that many columns; the columns share the room evenly.
#[must_use]
pub const fn auto_fill(width: u32, min: u32, gap: u32, max: u8) -> u8 {
    // n columns need n * min + (n - 1) * gap, so n <= (width + gap) / (min + gap).
    // Widen before either sum: saturation can otherwise lose a fitting column
    // when width + gap exceeds u32::MAX. No product can overflow u64 here.
    let each = min as u64 + gap as u64;
    let n = match (width as u64 + gap as u64).checked_div(each) {
        Some(n) => n,
        None => max as u64,
    };
    let n = if n < 1 { 1 } else { n };
    if n > max as u64 { max } else { n as u8 }
}

/// Count the non-collapsed columns of an auto-fit grid with uniform
/// `minmax(min, 1fr)` tracks and ordinary, single-track auto-placed children.
///
/// Empty repeated tracks and their adjacent gaps collapse. `children` is the
/// number of grid items, not their highest explicit line: this helper does not
/// model explicit placement, spans, implicit columns, or indefinite widths.
/// With no children (or `max == 0`) it returns zero; callers must handle an
/// empty grid rather than passing zero to an API that requires a column.
/// For nonempty grids it keeps the same width, gap, cap and zero-minimum policy
/// as [`auto_fill`]. Callers make that many equal flexible columns.
#[must_use]
pub const fn auto_fit(width: u32, min: u32, gap: u32, max: u8, children: u32) -> u8 {
    let columns = auto_fill(width, min, gap, max);
    if children < columns as u32 {
        children as u8
    } else {
        columns
    }
}

/// Why a template or a placement was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaError {
    /// The template has no cells, or more than 8 rows or 8 columns, or its rows differ in length.
    BadShape,
    /// A name covers cells that do not make a rectangle.
    NotARectangle,
    /// No cell of the template has this name.
    Unknown,
    /// This area is placed twice, or after one that comes later in the template.
    OutOfOrder,
}

/// What the grid needs next for an area to land in its cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// An empty child of one cell, for a cell no area owns; then ask again.
    Hole,
    /// The area itself: a child over this many columns and rows.
    Area {
        /// How many columns it covers.
        span: u8,
        /// How many rows it covers.
        rows: u8,
    },
}

/// A grid template of named areas, and how far the children have filled it.
#[derive(Clone, Debug)]
pub struct Areas<'a> {
    cells: [[&'a str; MAX_AREAS]; MAX_AREAS],
    cols: u8,
    rows: u8,
    /// The columns taken in each row, by a placed area or a spacer.
    taken: [u8; MAX_AREAS],
    /// Where the next child goes: the row and column the grid will put it at.
    row: u8,
    col: u8,
}

impl<'a> Areas<'a> {
    /// Reads a template: rows separated by `/`, cells by spaces, `.` for a cell no area owns.
    ///
    /// # Errors
    /// [`AreaError::BadShape`] for an empty template, more than 8 rows or columns, or rows of different lengths;
    /// [`AreaError::NotARectangle`] when a name's cells are not one rectangle.
    pub fn new(template: &'a str) -> Result<Self, AreaError> {
        let mut cells = [[""; MAX_AREAS]; MAX_AREAS];
        let (mut rows, mut cols) = (0usize, 0usize);
        for line in template.split('/') {
            let mut n = 0;
            for name in line.split_whitespace() {
                if rows >= MAX_AREAS || n >= MAX_AREAS {
                    return Err(AreaError::BadShape);
                }
                cells[rows][n] = name;
                n += 1;
            }
            if n == 0 || (rows > 0 && n != cols) {
                return Err(AreaError::BadShape);
            }
            cols = n;
            rows += 1;
        }
        let areas = Self {
            cells,
            cols: cols as u8,
            rows: rows as u8,
            taken: [0; MAX_AREAS],
            row: 0,
            col: 0,
        };
        for (r, row) in areas.cells.iter().enumerate().take(rows) {
            for (c, &name) in row.iter().enumerate().take(cols) {
                if name != "."
                    && areas.first_cell(name) == Some((r, c))
                    && areas.rect(name) != Some(areas.measure(name))
                {
                    return Err(AreaError::NotARectangle);
                }
            }
        }
        Ok(areas)
    }

    /// How many columns the template has (what the grid needs: its number of columns).
    #[must_use]
    pub const fn columns(&self) -> u8 {
        self.cols
    }

    /// How many rows the template has.
    #[must_use]
    pub const fn rows(&self) -> u8 {
        self.rows
    }

    /// How many columns and rows the area `name` covers, if the template has it.
    #[must_use]
    pub fn size_of(&self, name: &str) -> Option<(u8, u8)> {
        let (r0, c0, r1, c1, _) = self.rect(name)?;
        Some(((c1 - c0 + 1) as u8, (r1 - r0 + 1) as u8))
    }

    /// The first cell, in reading order, that `name` owns.
    fn first_cell(&self, name: &str) -> Option<(usize, usize)> {
        (0..usize::from(self.rows))
            .flat_map(|r| (0..usize::from(self.cols)).map(move |c| (r, c)))
            .find(|&(r, c)| self.cells[r][c] == name)
    }

    /// The columns and rows from the first cell of `name` to the last one in each direction, and how many cells it owns.
    fn measure(&self, name: &str) -> (usize, usize, usize, usize, usize) {
        let mut b = (usize::MAX, usize::MAX, 0, 0, 0);
        for (r, row) in self.cells.iter().enumerate().take(usize::from(self.rows)) {
            for (c, &cell) in row.iter().enumerate().take(usize::from(self.cols)) {
                if cell == name {
                    b = (b.0.min(r), b.1.min(c), b.2.max(r), b.3.max(c), b.4 + 1);
                }
            }
        }
        b
    }

    /// The same shape as `measure` if the cells of `name` make a full rectangle: its bounds and the cells that fill them.
    fn rect(&self, name: &str) -> Option<(usize, usize, usize, usize, usize)> {
        let (r0, c0, r1, c1, _) = self.measure(name);
        (r0 != usize::MAX).then(|| (r0, c0, r1, c1, (r1 - r0 + 1) * (c1 - c0 + 1)))
    }

    /// Where a child `span` columns wide goes next, as the grid will put it: the first run of free columns from the cursor in
    /// this row, else the start of a later row.
    fn next_run(&self, span: u8) -> Option<(u8, u8)> {
        let (mut row, mut col) = (self.row, self.col);
        while row < self.rows {
            let free = |c: u8| (c..c + span).all(|k| self.taken[usize::from(row)] >> k & 1 == 0);
            if let Some(c) = (col..=self.cols.checked_sub(span)?).find(|&c| free(c)) {
                return Some((row, c));
            }
            row += 1;
            col = 0;
        }
        None
    }

    /// Records a child of `span` columns and `rows` rows at the cursor `(row, col)` and moves the cursor past it.
    fn take(&mut self, (row, col): (u8, u8), span: u8, rows: u8) {
        for r in row..(row + rows).min(self.rows) {
            for c in col..col + span {
                self.taken[usize::from(r)] |= 1 << c;
            }
        }
        (self.row, self.col) = (row, col + span);
    }

    /// What the grid needs next so that `name` lands where the template says: [`Step::Hole`] for an empty cell before it (add a
    /// child of one cell and call again), then [`Step::Area`] with the columns and rows the child of `name` covers.
    ///
    /// # Errors
    /// [`AreaError::Unknown`] for a name the template lacks, [`AreaError::OutOfOrder`] when an area that comes earlier in the
    /// template has not been placed or this one was placed already.
    pub fn step(&mut self, name: &str) -> Result<Step, AreaError> {
        let (r0, c0, r1, c1, _) = self
            .rect(name)
            .filter(|_| name != ".")
            .ok_or(AreaError::Unknown)?;
        let (span, rows) = ((c1 - c0 + 1) as u8, (r1 - r0 + 1) as u8);
        let at = self.next_run(span).ok_or(AreaError::OutOfOrder)?;
        if (usize::from(at.0), usize::from(at.1)) == (r0, c0) {
            self.take(at, span, rows);
            return Ok(Step::Area { span, rows });
        }
        self.hole().map(|()| Step::Hole)
    }

    /// Takes the cell the grid would use next for a filler, if no area owns it.
    fn hole(&mut self) -> Result<(), AreaError> {
        let at = self.next_run(1).ok_or(AreaError::OutOfOrder)?;
        if self.cells[usize::from(at.0)][usize::from(at.1)] != "." {
            // The cell belongs to an area that has not been placed yet.
            return Err(AreaError::OutOfOrder);
        }
        self.take(at, 1, 1);
        Ok(())
    }

    /// After the last area: whether the grid needs one more empty child of one cell, so that it has every row of the template.
    /// Add one and call again while this is true.
    ///
    /// # Errors
    /// [`AreaError::OutOfOrder`] when an area has not been placed.
    pub fn fill(&mut self) -> Result<bool, AreaError> {
        if self.next_run(1).is_none() {
            return Ok(false);
        }
        self.hole().map(|()| true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "header header header / nav main aside / nav footer footer";

    #[test]
    fn a_template_reads_its_columns_and_rows() {
        let a = Areas::new(PAGE).unwrap();
        assert_eq!((a.columns(), a.rows()), (3, 3));
        assert_eq!(a.size_of("nav"), Some((1, 2)));
        assert_eq!(a.size_of("footer"), Some((2, 1)));
        assert_eq!(a.size_of("nope"), None);
    }

    #[test]
    fn bad_templates_are_refused() {
        assert_eq!(Areas::new("").unwrap_err(), AreaError::BadShape);
        assert_eq!(Areas::new("a b / a").unwrap_err(), AreaError::BadShape);
        assert_eq!(Areas::new("a b a").unwrap_err(), AreaError::NotARectangle);
        assert_eq!(
            Areas::new("a b / b a").unwrap_err(),
            AreaError::NotARectangle
        );
        assert_eq!(
            Areas::new("a a / a .").unwrap_err(),
            AreaError::NotARectangle
        );
        assert_eq!(
            Areas::new("a b c d e f g h i").unwrap_err(),
            AreaError::BadShape
        );
    }

    #[test]
    fn holes_are_asked_for_before_the_area_after_them_and_at_the_end() {
        let mut a = Areas::new("a . b / . c .").unwrap();
        assert_eq!(a.step("a"), Ok(Step::Area { span: 1, rows: 1 }));
        assert_eq!(a.step("b"), Ok(Step::Hole));
        assert_eq!(a.step("b"), Ok(Step::Area { span: 1, rows: 1 }));
        assert_eq!(a.step("c"), Ok(Step::Hole));
        assert_eq!(a.step("c"), Ok(Step::Area { span: 1, rows: 1 }));
        assert_eq!(a.fill(), Ok(true));
        assert_eq!(a.fill(), Ok(false));
    }

    #[test]
    fn placing_out_of_order_or_twice_or_unknown_is_refused() {
        let mut a = Areas::new(PAGE).unwrap();
        assert_eq!(a.step("main"), Err(AreaError::OutOfOrder));
        assert_eq!(a.step("nope"), Err(AreaError::Unknown));
        assert_eq!(a.step("."), Err(AreaError::Unknown));
        assert_eq!(a.step("header"), Ok(Step::Area { span: 3, rows: 1 }));
        assert_eq!(a.step("header"), Err(AreaError::OutOfOrder));
        assert_eq!(a.fill(), Err(AreaError::OutOfOrder));
    }

    #[test]
    fn auto_fill_counts_the_columns_that_fit() {
        assert_eq!(auto_fill(u32::MAX, 0, u32::MAX / 2, 8), 3);
        assert_eq!(auto_fill(320, 100, 10, 8), 3);
        assert_eq!(auto_fill(50, 100, 10, 8), 1);
        assert_eq!(auto_fill(10_000, 100, 10, 8), 8);
        assert_eq!(auto_fill(100, 0, 0, 6), 6);
    }

    #[test]
    fn auto_fit_collapses_only_empty_auto_placed_columns() {
        assert_eq!(auto_fit(320, 100, 10, 8, 0), 0);
        assert_eq!(auto_fit(320, 100, 10, 8, 1), 1);
        assert_eq!(auto_fit(320, 100, 10, 8, 2), 2);
        assert_eq!(auto_fit(320, 100, 10, 8, 3), 3);
        assert_eq!(auto_fit(320, 100, 10, 8, 20), 3);
        assert_eq!(auto_fit(320, 100, 10, 0, 20), 0);
        assert_eq!(auto_fit(50, 100, 10, 8, 2), 1);
        assert_eq!(auto_fit(u32::MAX, 0, u32::MAX / 2, 8, 3), 3);
    }

    #[test]
    fn auto_fit_matches_independent_checked_footprint_count() {
        for width in 0..=30_u32 {
            for min in 1..=8_u32 {
                for gap in 0..=8_u32 {
                    for max in 1..=8_u8 {
                        for children in 0..=10_u32 {
                            let mut fitting = 1_u8;
                            for n in 2..=max {
                                if u64::from(n) * u64::from(min) + u64::from(n - 1) * u64::from(gap)
                                    <= u64::from(width)
                                {
                                    fitting = n;
                                }
                            }
                            let expected = u32::from(fitting).min(children) as u8;
                            assert_eq!(auto_fit(width, min, gap, max, children), expected);
                        }
                    }
                }
            }
        }
    }
}
