//! Named grid areas (CSS `grid-template-areas`) on top of the grid's own placement: a grid puts its children in the first free
//! run of columns, row by row, and a child may cover several columns and rows. An area template says which cells belong to
//! which name; [`Areas::place`] works out the columns and rows a name covers and fills the empty cells (`.`) before it with
//! spacers, so the children land where the template says. Nothing here is allocated: a template is at most 8 by 8 cells.
//!
//! ```text
//! header header header
//! nav    main   aside
//! nav    footer footer
//! ```
//!
//! Rows are written one after the other, separated by `/`: `"header header header / nav main aside / nav footer footer"`.
//! Areas are placed in the order their first cell comes in (left to right, top to bottom), as a grid fills.

use crate::tree::{BuildError, NodeId, Style, Tree};

/// The most columns and rows a template has (a grid spans down in its first 8 columns).
pub const MAX_AREAS: usize = 8;

/// How many columns of at least `min` pixels, with `gap` between them, fit in `width` (CSS `repeat(auto-fill, minmax(min, 1fr))`):
/// at least 1 and at most `max` (a grid has 8 columns to span down). Call it with the width the page has now (in `Env`, or the
/// screen's) and build the grid with that many columns; the columns share the room evenly.
#[must_use]
pub const fn auto_fill(width: u32, min: u32, gap: u32, max: u8) -> u8 {
    // n columns need n * min + (n - 1) * gap, so n <= (width + gap) / (min + gap).
    let each = min.saturating_add(gap);
    let n = match width.saturating_add(gap).checked_div(each) {
        Some(n) => n,
        None => max as u32,
    };
    let n = if n < 1 { 1 } else { n };
    if n > max as u32 { max } else { n as u8 }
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
    /// The tree refused a node.
    Build(BuildError),
}

impl From<BuildError> for AreaError {
    fn from(e: BuildError) -> Self {
        Self::Build(e)
    }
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

    /// How many columns the template has (what the grid needs: `Tree::grid(.., cols, ..)`).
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

    /// Adds `name` to `grid`: puts spacers in the empty cells before it, and returns the style (columns and rows covered) to
    /// build its node with, e.g. `tree.column(Some(grid), areas.place(&mut tree, grid, "main")?.padding(8))`.
    ///
    /// # Errors
    /// [`AreaError::Unknown`] for a name the template lacks, [`AreaError::OutOfOrder`] when an area that comes earlier in the
    /// template has not been placed or this one was placed already, [`AreaError::Build`] when the tree refuses a spacer.
    pub fn place<const N: usize>(
        &mut self,
        tree: &mut Tree<N>,
        grid: NodeId,
        name: &str,
    ) -> Result<Style, AreaError> {
        let (r0, c0, r1, c1, _) = self
            .rect(name)
            .filter(|_| name != ".")
            .ok_or(AreaError::Unknown)?;
        let (span, rows) = ((c1 - c0 + 1) as u8, (r1 - r0 + 1) as u8);
        loop {
            let at = self.next_run(span).ok_or(AreaError::OutOfOrder)?;
            if (usize::from(at.0), usize::from(at.1)) == (r0, c0) {
                self.take(at, span, rows);
                return Ok(Style::new().span(span).row_span(rows));
            }
            self.hole(tree, grid)?;
        }
    }

    /// Fills the cell the grid would use next with a spacer, if no area owns it.
    fn hole<const N: usize>(&mut self, tree: &mut Tree<N>, grid: NodeId) -> Result<(), AreaError> {
        let at = self.next_run(1).ok_or(AreaError::OutOfOrder)?;
        if self.cells[usize::from(at.0)][usize::from(at.1)] != "." {
            // The cell belongs to an area that has not been placed yet.
            return Err(AreaError::OutOfOrder);
        }
        tree.spacer(Some(grid), Style::new())?;
        self.take(at, 1, 1);
        Ok(())
    }

    /// Fills the cells after the last area with spacers, so that the grid has every row of the template.
    ///
    /// # Errors
    /// [`AreaError::OutOfOrder`] when an area has not been placed, [`AreaError::Build`] when the tree refuses a spacer.
    pub fn finish<const N: usize>(
        &mut self,
        tree: &mut Tree<N>,
        grid: NodeId,
    ) -> Result<(), AreaError> {
        while self.next_run(1).is_some() {
            self.hole(tree, grid)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::Rect;

    use crate::{Length, Theme};

    const PAGE: &str = "header header header / nav main aside / nav footer footer";

    fn screen() -> impl fusuma_render::Renderer {
        fusuma_render_vello_cpu::new(8, 8).unwrap()
    }

    fn rect<const N: usize>(t: &Tree<N>, id: NodeId) -> Rect {
        t.rect(id).unwrap()
    }

    #[test]
    fn a_template_reads_its_columns_and_rows() {
        let a = Areas::new(PAGE).unwrap();
        assert_eq!((a.columns(), a.rows()), (3, 3));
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
    fn areas_land_where_the_template_puts_them() {
        let mut t = Tree::<32>::new();
        let mut areas = Areas::new(PAGE).unwrap();
        let grid = t
            .grid(
                None,
                areas.columns(),
                Style::new().gap(10).width(Length::Fixed(320)),
            )
            .unwrap();
        let mut add = |t: &mut Tree<32>, name: &str, h: u32| {
            let style = areas.place(t, grid, name).unwrap();
            t.spacer(Some(grid), style.height(Length::Fixed(h)))
                .unwrap()
        };
        let header = add(&mut t, "header", 20);
        let nav = add(&mut t, "nav", 100);
        let main = add(&mut t, "main", 50);
        let aside = add(&mut t, "aside", 50);
        let footer = add(&mut t, "footer", 30);
        areas.finish(&mut t, grid).unwrap();
        t.update(&screen(), &Theme::CYBERDECK, Rect::new(0, 0, 320, 400));
        // 3 columns of (320 - 20) / 3 = 100.
        let (h, n, m, a, f) = (
            rect(&t, header),
            rect(&t, nav),
            rect(&t, main),
            rect(&t, aside),
            rect(&t, footer),
        );
        assert_eq!(
            (h.x, h.y, h.w),
            (0, 0, 320),
            "the header covers every column"
        );
        assert_eq!((n.x, n.w), (0, 100), "the nav is the first column");
        assert!(
            n.y > h.y && n.h > 50,
            "and lies over the two rows under the header: {n:?}"
        );
        assert_eq!((m.x, m.w), (110, 100));
        assert_eq!((a.x, a.w), (220, 100));
        assert_eq!(
            (f.x, f.w),
            (110, 210),
            "the footer covers the two columns right of the nav"
        );
        assert_eq!(m.y, a.y, "main and aside share a row");
        assert!(f.y >= m.y + m.h as i32, "the footer is under main");
    }

    #[test]
    fn empty_cells_get_spacers_so_the_rest_keeps_its_place() {
        let mut t = Tree::<32>::new();
        let mut areas = Areas::new("a . b / . c .").unwrap();
        let grid = t
            .grid(None, 3, Style::new().gap(0).width(Length::Fixed(300)))
            .unwrap();
        let mut add = |t: &mut Tree<32>, name: &str| {
            let style = areas.place(t, grid, name).unwrap();
            t.spacer(Some(grid), style.height(Length::Fixed(10)))
                .unwrap()
        };
        let (a, b, c) = (add(&mut t, "a"), add(&mut t, "b"), add(&mut t, "c"));
        t.update(&screen(), &Theme::CYBERDECK, Rect::new(0, 0, 300, 100));
        assert_eq!(rect(&t, a).x, 0);
        assert_eq!(rect(&t, b).x, 200, "the hole between a and b is kept");
        assert_eq!(
            (rect(&t, c).x, rect(&t, c).y),
            (100, 10),
            "c is in the middle of the second row"
        );
    }

    #[test]
    fn placing_out_of_order_or_twice_or_unknown_is_refused() {
        let mut t = Tree::<32>::new();
        let mut areas = Areas::new(PAGE).unwrap();
        let grid = t.grid(None, 3, Style::new()).unwrap();
        assert_eq!(
            areas.place(&mut t, grid, "main").unwrap_err(),
            AreaError::OutOfOrder,
            "nav comes first"
        );
        assert_eq!(
            areas.place(&mut t, grid, "nope").unwrap_err(),
            AreaError::Unknown
        );
        assert_eq!(
            areas.place(&mut t, grid, ".").unwrap_err(),
            AreaError::Unknown
        );
        areas.place(&mut t, grid, "header").unwrap();
        assert_eq!(
            areas.place(&mut t, grid, "header").unwrap_err(),
            AreaError::OutOfOrder,
            "twice"
        );
    }

    /// Random templates (rectangles packed in reading order, holes between) placed in order land in the columns they name.
    #[test]
    fn random_templates_put_every_area_in_its_columns() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for _ in 0..500 {
            let (cols, rows) = (1 + rnd(8) as usize, 1 + rnd(6) as usize);
            // Names a, b, c, ... for rectangles; None is a hole.
            let mut map = vec![vec![None::<u8>; cols]; rows];
            let mut next = 0u8;
            let mut shapes = Vec::new();
            for r in 0..rows {
                for c in 0..cols {
                    if map[r][c].is_some() || rnd(4) == 0 {
                        continue;
                    }
                    let mut w = 1;
                    while c + w < cols && map[r][c + w].is_none() && rnd(2) == 0 {
                        w += 1;
                    }
                    let mut h = 1;
                    while r + h < rows && (c..c + w).all(|k| map[r + h][k].is_none()) && rnd(2) == 0
                    {
                        h += 1;
                    }
                    for row in &mut map[r..r + h] {
                        row[c..c + w].fill(Some(next));
                    }
                    shapes.push((next, r, c, w, h));
                    next += 1;
                }
            }
            let name = |k: u8| char::from(b'a' + k).to_string();
            let template = map
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|&k| k.map_or(".".to_string(), name))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect::<Vec<_>>()
                .join(" / ");
            let mut areas = Areas::new(&template).unwrap_or_else(|e| panic!("{template}: {e:?}"));
            let mut t = Tree::<256>::new();
            let grid = t
                .grid(
                    None,
                    cols as u8,
                    Style::new().width(Length::Fixed(100 * cols as u32)),
                )
                .unwrap();
            let mut ids = Vec::new();
            for &(k, ..) in &shapes {
                let style = areas
                    .place(&mut t, grid, &name(k))
                    .unwrap_or_else(|e| panic!("{template}: {e:?}"));
                ids.push(
                    t.spacer(Some(grid), style.height(Length::Fixed(10)))
                        .unwrap(),
                );
            }
            areas.finish(&mut t, grid).unwrap();
            t.update(
                &screen(),
                &Theme::CYBERDECK,
                Rect::new(0, 0, 100 * cols as u32, 1000),
            );
            let mut last_row_y = vec![None::<i32>; rows];
            for (&(_, r, c, w, _), &id) in shapes.iter().zip(&ids) {
                let at = rect(&t, id);
                assert_eq!((at.x, at.w), (100 * c as i32, 100 * w as u32), "{template}");
                last_row_y[r] = Some(at.y);
            }
            let ys: Vec<i32> = last_row_y.into_iter().flatten().collect();
            assert!(
                ys.windows(2).all(|p| p[0] <= p[1]),
                "{template}: rows run downwards {ys:?}"
            );
        }
    }

    #[test]
    fn auto_fill_counts_the_columns_that_fit() {
        assert_eq!(auto_fill(100, 100, 10, 8), 1);
        assert_eq!(auto_fill(210, 100, 10, 8), 2, "2 * 100 + 10");
        assert_eq!(auto_fill(209, 100, 10, 8), 1);
        assert_eq!(
            auto_fill(10_000, 100, 10, 8),
            8,
            "no more than the grid can span"
        );
        assert_eq!(auto_fill(0, 100, 10, 8), 1, "never none");
        assert_eq!(auto_fill(500, 0, 0, 8), 8);
        assert_eq!(auto_fill(u32::MAX, u32::MAX, u32::MAX, 8), 1);
    }

    #[test]
    fn the_size_of_an_area_is_what_it_covers() {
        let a = Areas::new("head head head / nav main main / nav foot foot").unwrap();
        assert_eq!(a.size_of("head"), Some((3, 1)));
        assert_eq!(a.size_of("nav"), Some((1, 2)));
        assert_eq!(a.size_of("foot"), Some((2, 1)));
        assert_eq!(a.size_of("none"), None);
    }
}
