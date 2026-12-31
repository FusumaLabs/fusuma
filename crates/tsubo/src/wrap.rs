//! Rows that wrap, and grids: children go one after the other and start a new line when the line is full (a flow) or when the
//! columns are used up (a grid).
//!
//! The walk is over any list of children ([`Cells`]): a [`Wrap`] says how the container is set out, [`Wrap::cols`] works out how
//! wide the columns of a grid are, and a [`Cursor`] hands out the children one by one with their place ([`Wrap::next`]). Nothing is
//! allocated: the compact cursor tracks row spans only in the first 16 columns. A child extending past those columns spans one
//! row in the compact walk; [`crate::tree::layout_extended_wide`] lends separate wider cursor state.
//!
//! A grid follows CSS grid with automatic placement in rows: equal columns, or up to eight tracks (fixed, fixed/fixed minmax in
//! definite-width grids, as wide as the widest cell, or a share of what is left), children over several columns and rows, rows
//! that are fixed, equal, or as tall as their tallest cell, and a first row of its own. `fusuma-ui` checks it against Taffy
//! (`grid_oracle.rs`).

use crate::flex::{Child, Item, Line, Placed, Run, Sums};
use crate::{Axis, CrossAlign, Justify, Length, SelfAlign, Size, Track, TrackSize};

/// A definite outer block limit for a column flow, including min-height precedence.
///
/// An intrinsic height without a finite maximum has no resolved wrapping limit.
/// Percent and fill heights remain unresolved here.
#[must_use]
pub const fn column_wrap_limit(height: Length, min: u32, max: u32) -> Option<u32> {
    match height {
        Length::Fixed(h) => {
            let capped = if h < max { h } else { max };
            Some(if capped > min { capped } else { min })
        }
        Length::Content if max != u32::MAX => Some(if min > max { min } else { max }),
        _ => None,
    }
}

/// What a flow or a grid needs to know of one child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// The size it asks for, without its margin.
    pub size: Size,
    /// Room around it: left, top, right, bottom.
    pub margin: [u32; 4],
    /// How many columns of a grid it covers (at least one).
    pub span: u32,
    /// How many rows of a grid it covers (at least one). In the compact walk a
    /// cell extending past column 15 spans one row.
    pub rows: u32,
}

impl Cell {
    /// A child of this size that covers one cell and has no margin.
    #[must_use]
    pub const fn new(size: Size) -> Self {
        Self {
            size,
            margin: [0; 4],
            span: 1,
            rows: 1,
        }
    }

    const fn outer_w(&self) -> u32 {
        self.size
            .w
            .saturating_add(self.margin[0])
            .saturating_add(self.margin[2])
    }

    const fn outer_h(&self) -> u32 {
        self.size
            .h
            .saturating_add(self.margin[1])
            .saturating_add(self.margin[3])
    }
}

/// Allocation policy for a labelled pair in a wrapping row.
///
/// Content and fill targets fill the space, using the measured label width as
/// their preferred basis. Fixed and percentage target widths retain their
/// requested width. The pair stacks if the label, gap, margins, and the target's
/// constrained basis do not fit. Both children's minimum, maximum and padding
/// bounds remain in force; an oversized minimum may overflow. A stacked label
/// and a content/fill target are made shrinkable, while explicit target widths
/// keep their own shrink behavior. The owner supplies exactly two in-flow
/// children and remeasures on resize.
#[derive(Clone, Copy, Debug)]
pub struct AdaptivePair {
    label_width: u32,
    width: u32,
    target_basis: u32,
    target_explicit: bool,
    stacked: bool,
}

impl AdaptivePair {
    /// Constructs the policy at the container's allocated inner `width`.
    /// `label_child` and `target_child` are the ordinary, width-resolved flow
    /// children at this width. Padding wins over a smaller maximum.
    #[must_use]
    pub fn new(
        width: u32,
        label: &Cell,
        target: &Cell,
        gap: u32,
        label_child: &Child,
        target_child: &Child,
        target_length: Length,
    ) -> Self {
        let explicit = matches!(
            target_length,
            Length::Fixed(_) | Length::Percent(_) | Length::PercentBasisPoints(_)
        );
        let label_width = label.size.w.max(label_child.item.rigid);
        let basis = if explicit {
            target_child.item.natural
        } else {
            label_width.max(target_child.item.basis)
        };
        let pad = target_child.item.rigid;
        let basis = basis
            .min(target_child.item.hi.max(pad))
            .max(target_child.item.lo.max(pad));
        let threshold = u64::from(label_width)
            + u64::from(basis)
            + u64::from(gap)
            + u64::from(label.margin[0])
            + u64::from(label.margin[2])
            + u64::from(target.margin[0])
            + u64::from(target.margin[2]);
        Self {
            label_width,
            width,
            target_basis: basis,
            target_explicit: explicit,
            stacked: u64::from(width) < threshold,
        }
    }

    /// Applies this policy to one of the two flow children.
    #[must_use]
    pub fn child(self, mut child: Child, is_label: bool) -> Child {
        let pad = child.item.rigid;
        child.item.lo = child.item.lo.max(pad);
        child.item.hi = child.item.hi.max(pad);
        child.main_bounds = (child.main_bounds.0.max(pad), child.main_bounds.1.max(pad));
        if is_label && !self.stacked {
            child.item.fill = None;
            child.item.natural = self.label_width;
        } else if is_label {
            child.item.fill = Some(1);
            child.item.basis = self.label_width.min(self.width);
            child.item.shrink = child.item.shrink.max(1);
        } else if !self.target_explicit {
            child.item.fill = Some(1);
            child.item.basis = self.target_basis;
            child.item.shrink = child.item.shrink.max(1);
        }
        child
    }
}

/// The children of a flow or a grid, in the order they are set out.
pub trait Cells {
    /// What names a child.
    type Id: Copy;

    /// The first child.
    fn first(&self) -> Option<Self::Id>;
    /// The child after `id`.
    fn after(&self, id: Self::Id) -> Option<Self::Id>;
    /// What `id` asks for.
    fn cell(&self, id: Self::Id) -> Cell;
    /// Cross width for a column flow with a definite inner width `room`.
    fn column_width(&self, _id: Self::Id, natural: u32, _room: u32) -> u32 {
        natural
    }
    /// Main height for a column flow with a definite inner height `room`.
    fn column_height(&self, _id: Self::Id, natural: u32, _room: u32) -> u32 {
        natural
    }
    /// A resolved column-flow height in ten-thousandths of a pixel, if available.
    fn column_height_fraction(&self, _id: Self::Id, _room: u32) -> Option<u64> {
        None
    }
    /// Whether this flow can supply fractional main sizes.
    fn fractional_flow(&self) -> bool {
        false
    }
    /// An exact flow basis in ten-thousandths of a pixel, if available.
    fn flow_fraction(&self, _id: Self::Id, _cell: &Cell, _line: &Line) -> Option<u64> {
        None
    }
    /// What a child of a wrapping row asks along its line. The default keeps its measured width.
    fn flow_child(&self, _id: Self::Id, cell: &Cell, _line: &Line) -> Child {
        Child {
            item: Item {
                natural: cell.size.w,
                hi: u32::MAX,
                ..Item::default()
            },
            main_margin: (cell.margin[0], cell.margin[2]),
            ..Child::default()
        }
    }
    /// Width used to break a wrapping line, whether it grows or has an auto main margin, and whether it can shrink.
    /// A caller may override this lightweight first look; it must agree with [`Cells::flow_child`].
    fn flow_hint(&self, id: Self::Id, cell: &Cell, line: &Line) -> (u32, bool, bool) {
        let child = self.flow_child(id, cell, line);
        let item = child.item;
        let base = item.base().min(item.hi).max(item.lo);
        (
            base,
            base != cell.size.w || item.fill.is_some() || child.auto_main.0 || child.auto_main.1,
            item.shrink > 0,
        )
    }
    /// The row and the column `id` goes in, where the caller has worked the places out itself ([`Wrap::dense`]).
    fn placed(&self, _id: Self::Id) -> Option<(u32, u32)> {
        None
    }
}

/// Resolves a percentage cross size against a definite column-flow width.
/// When the width is indefinite the measured content width is retained.
#[must_use]
pub fn column_cross_width(
    length: Length,
    natural: u32,
    room: Option<u32>,
    bounds: (u32, u32),
    padding: u32,
) -> u32 {
    match (length.percent_of(room.unwrap_or(0)), room) {
        (Some(width), Some(_)) => width.min(bounds.1).max(bounds.0.max(padding.min(bounds.1))),
        _ => natural,
    }
}

/// Resolve a percent height before pixel rounding while preserving the same bounds.
#[must_use]
pub fn column_height_fraction(
    length: Length,
    room: u32,
    bounds: (u32, u32),
    padding: u32,
) -> Option<u64> {
    let weight = match length {
        Length::Percent(p) => u64::from(p) * 100,
        Length::PercentBasisPoints(p) => u64::from(p),
        _ => return None,
    };
    let min = bounds.0.max(padding.min(bounds.1));
    let raw = (u64::from(room) * weight).min(u64::from(u32::MAX) * 10_000);
    Some(
        raw.min(u64::from(bounds.1) * 10_000)
            .max(u64::from(min) * 10_000),
    )
}

/// Presents children to the row-oriented wrapping cursor with their axes exchanged.
///
/// The wrapped-line flex solver still receives `Axis::Column`, so ratios and main/cross
/// margins are interpreted in the original coordinate system. The wrapped `Cells`
/// implementation receives a transposed `Cell` and a column-oriented `Line` in
/// `flow_child`. Grid placement is not transposed by this adapter.
#[derive(Debug)]
pub struct ColumnCells<'a, K> {
    kids: &'a K,
    room: Option<u32>,
    height: Option<u32>,
    fractional: bool,
}

impl<'a, K> ColumnCells<'a, K> {
    /// Adapts the children with the column flow's definite inner width, if known.
    #[must_use]
    pub const fn new(kids: &'a K, room: Option<u32>) -> Self {
        Self {
            kids,
            room,
            height: None,
            fractional: true,
        }
    }

    /// Supplies a definite inner height, not merely a maximum or available room.
    #[must_use]
    pub const fn with_height(mut self, height: Option<u32>) -> Self {
        self.height = height;
        self
    }

    /// Permit exact rounding for start-justified column placement.
    #[must_use]
    pub const fn with_fractional(mut self, enabled: bool) -> Self {
        self.fractional = enabled;
        self
    }
}

impl<K: Cells> Cells for ColumnCells<'_, K> {
    type Id = K::Id;

    fn first(&self) -> Option<Self::Id> {
        self.kids.first()
    }
    fn after(&self, id: Self::Id) -> Option<Self::Id> {
        self.kids.after(id)
    }
    fn cell(&self, id: Self::Id) -> Cell {
        let mut cell = self.kids.cell(id);
        let width = self.room.map_or(cell.size.w, |room| {
            self.kids.column_width(id, cell.size.w, room)
        });
        let height = self.height.map_or(cell.size.h, |room| {
            self.kids.column_height(id, cell.size.h, room)
        });
        cell.size = Size::new(height, width);
        let [l, t, r, b] = cell.margin;
        cell.margin = [t, l, b, r];
        cell
    }
    fn flow_child(&self, id: Self::Id, cell: &Cell, line: &Line) -> Child {
        self.kids.flow_child(
            id,
            cell,
            &Line {
                axis: Axis::Column,
                ..*line
            },
        )
    }
    fn flow_hint(&self, id: Self::Id, cell: &Cell, line: &Line) -> (u32, bool, bool) {
        let child = self.flow_child(id, cell, line);
        let item = child.item;
        let base = item.base().min(item.hi).max(item.lo);
        (
            base,
            base != cell.size.w || item.fill.is_some() || child.auto_main.0 || child.auto_main.1,
            item.shrink > 0,
        )
    }
    fn fractional_flow(&self) -> bool {
        self.height.is_some() && self.fractional
    }
    fn flow_fraction(&self, id: Self::Id, cell: &Cell, _line: &Line) -> Option<u64> {
        let exact = self.kids.column_height_fraction(id, self.height?)?;
        // The line scan checks the flex hint before using this value; guard
        // against a caller's rounded cell differing for any other reason.
        ((exact + 5_000) / 10_000 == u64::from(cell.size.w)).then_some(exact)
    }
}

/// How a flow or a grid sets its children out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wrap {
    /// How many columns (0: a row that wraps, not a grid).
    pub cols: u8,
    /// The width of each of the first eight columns; all [`Track::EQUAL`] for equal columns.
    pub tracks: [Track; 8],
    /// Room between two children on a line.
    pub gap: u32,
    /// Room between two lines.
    pub row_gap: u32,
    /// How tall the rows of a grid are: fixed, equal shares of its height ([`TrackSize::Fill`]), or as their cells ask.
    pub rows: TrackSize,
    /// How tall the first row is, when it has a height of its own ([`TrackSize::Fixed`]).
    pub first_row: TrackSize,
    /// Whether the container has a height of its own, which its rows may share (not one it takes from them).
    pub own_height: bool,
    /// Whether the children's places come from [`Cells::placed`] (CSS `grid-auto-flow: dense`, worked out by the caller).
    pub dense: bool,
    /// The most lines a wrapping row shows (0: all); the children after them are left out, as in CSS `line-clamp`. A grid ignores it.
    pub max_lines: u8,
}

impl Wrap {
    /// The number of columns for which row spans are tracked, not a limit on the grid's column count.
    pub const MAX_COLS: u8 = 16;

    /// A row that wraps, with `gap` between children and between lines.
    #[must_use]
    pub const fn flow(gap: u32) -> Self {
        Self {
            cols: 0,
            tracks: [Track::EQUAL; 8],
            gap,
            row_gap: gap,
            rows: TrackSize::Auto,
            first_row: TrackSize::Auto,
            own_height: false,
            dense: false,
            max_lines: 0,
        }
    }

    /// A grid of `cols` equal columns, with `gap` between cells. Row spans extending past the first 16 columns are one row.
    #[must_use]
    pub const fn grid(cols: u8, gap: u32) -> Self {
        Self {
            cols,
            ..Self::flow(gap)
        }
    }
}

/// How `align-content` moves the lines of a wrapping flow: `free` is the room under them, `lines` how many there are.
#[derive(Clone, Copy, Debug)]
pub struct LineShifts {
    how: Justify,
    free: u32,
    lines: u32,
}

impl LineShifts {
    /// Nothing moves.
    pub const NONE: Self = Self {
        how: Justify::Start,
        free: 0,
        lines: 0,
    };

    /// Whether a spanning item's last row will have a safely recoverable end shift without another cursor walk.
    #[must_use]
    pub fn span_start_safe(self, grid: &Cols, first: u32, rows: u32, row_gap: u32) -> bool {
        match self.how {
            Justify::Start | Justify::Center | Justify::End => true,
            _ => grid
                .fixed_row_end(first.saturating_add(rows.saturating_sub(1)), row_gap)
                .is_some(),
        }
    }

    /// Shift for a span-end event: constant for Start/Center/End, or recovered from a non-degenerate uniform fixed row.
    #[must_use]
    pub fn span_end_shift(self, grid: &Cols, bottom: u32, row_gap: u32) -> Option<u32> {
        match self.how {
            Justify::Start | Justify::Center | Justify::End => Some(self.shift(0)),
            _ => grid
                .fixed_row_at_end(bottom, row_gap)
                .map(|row| self.shift(row)),
        }
    }

    /// How far line `k` (from 0) moves down.
    #[must_use]
    pub fn shift(self, k: u32) -> u32 {
        let (free, n) = (u64::from(self.free), u64::from(self.lines));
        let k = u64::from(k);
        let moved = match self.how {
            Justify::Start => 0,
            Justify::Center => free / 2,
            Justify::End => free,
            Justify::SpaceBetween if n > 1 => free * k / (n - 1),
            Justify::SpaceBetween => 0,
            Justify::SpaceAround => free * (2 * k + 1) / (2 * n.max(1)),
            Justify::SpaceEvenly => free * (k + 1) / (n + 1),
        };
        moved as u32
    }
}

/// Read-only widths on one grid axis, without owning or allocating track storage.
///
/// `Borrowed` may reference the output of [`crate::extended_grid::size_axis`],
/// including more than eight tracks. It does not configure a tree or cursor.
/// A borrowed width beyond the slice is zero, matching compact tracked grids;
/// a uniform width is the same at every index, matching compact equal grids.
/// Callers must validate track counts and workspace before using this view for
/// placement; the zero fallback is not a workspace check. Starts and spans
/// saturate and visit only borrowed widths inside the requested range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackGeometry<'a> {
    /// A width shared by every track.
    Uniform(u32),
    /// Per-track widths supplied by the caller.
    Borrowed(&'a [u32]),
}

impl TrackGeometry<'_> {
    /// Width at `index`; borrowed out-of-range indices have zero width.
    #[must_use]
    pub fn width(self, index: u32) -> u32 {
        match self {
            Self::Uniform(width) => width,
            Self::Borrowed(widths) => widths.get(index as usize).copied().unwrap_or(0),
        }
    }

    /// Distance from the axis start to track `index`, including its leading gaps.
    #[must_use]
    pub fn start(self, index: u32, gap: u32) -> u32 {
        self.width_sum(0, index)
            .saturating_add(gap.saturating_mul(index))
    }

    /// Extent of `count` tracks from `index`, including gaps between tracks.
    #[must_use]
    pub fn span(self, index: u32, count: u32, gap: u32) -> u32 {
        self.width_sum(index, index.saturating_add(count))
            .saturating_add(gap.saturating_mul(count.saturating_sub(1)))
    }

    fn width_sum(self, start: u32, end: u32) -> u32 {
        match self {
            Self::Uniform(width) => width.saturating_mul(end - start),
            Self::Borrowed(widths) => widths
                .iter()
                .skip(start as usize)
                .take((end - start) as usize)
                .copied()
                .fold(0, u32::saturating_add),
        }
    }
}

/// How wide the columns of a grid are: all the same, or one width for each of the first eight; and how tall its rows are, where
/// the grid says.
#[derive(Clone, Copy, Debug)]
pub struct Cols {
    /// How many columns (0: not a grid).
    n: u8,
    cell: u32,
    w: [u32; 8],
    tracks: bool,
    /// How tall every row is, where the grid says (fixed rows).
    row_h: Option<u32>,
    /// Or the room that `rows` equal rows share (the heights add up to it exactly).
    share: Option<(u32, u32)>,
    /// Or the room a grid with a height of its own has left over, which `rows` auto rows share (CSS `align-content: stretch`).
    extra: Option<(u32, u32)>,
    /// The height of a first row of its own.
    head: Option<u32>,
}

impl Cols {
    /// Not a grid.
    pub const NONE: Self = Self {
        n: 0,
        cell: 0,
        w: [0; 8],
        tracks: false,
        row_h: None,
        share: None,
        extra: None,
        head: None,
    };

    /// How many columns (0: not a grid).
    #[must_use]
    pub const fn count(&self) -> u32 {
        self.n as u32
    }

    /// The unsaturated end of a uniform fixed-height row with no distinct first row. `None` for zero row step,
    /// unsupported row types, or an end that could collide with the cursor's saturated coordinate.
    #[must_use]
    pub fn fixed_row_end(&self, row: u32, row_gap: u32) -> Option<u32> {
        let height = self.row_h.filter(|_| self.head.is_none())?;
        let step = u128::from(height) + u128::from(row_gap);
        if step == 0 {
            return None;
        }
        let end = u128::from(height) + u128::from(row) * step;
        (end < u128::from(u32::MAX)).then_some(end as u32)
    }

    /// Inverse of [`fixed_row_end`](Self::fixed_row_end), for a raw row-end event. Rejects saturated or ambiguous ends.
    #[must_use]
    pub fn fixed_row_at_end(&self, bottom: u32, row_gap: u32) -> Option<u32> {
        let height = self.row_h.filter(|_| self.head.is_none())?;
        let step = u64::from(height) + u64::from(row_gap);
        if step == 0 || bottom == u32::MAX {
            return None;
        }
        let delta = u64::from(bottom.checked_sub(height)?);
        delta.is_multiple_of(step).then_some((delta / step) as u32)
    }

    /// Borrow the compact column widths as shared track geometry.
    #[must_use]
    pub fn geometry(&self) -> TrackGeometry<'_> {
        if self.tracks {
            TrackGeometry::Borrowed(&self.w)
        } else {
            TrackGeometry::Uniform(self.cell)
        }
    }

    /// How wide column `col` is.
    #[must_use]
    pub fn width(&self, col: u32) -> u32 {
        self.geometry().width(col)
    }

    /// Where column `col` starts, across the grid.
    #[must_use]
    pub fn start(&self, col: u32, gap: u32) -> u32 {
        self.geometry().start(col, gap)
    }

    /// How wide `span` columns from `col` are with the gaps between them.
    #[must_use]
    pub fn span(&self, col: u32, span: u32, gap: u32) -> u32 {
        self.geometry().span(col, span, gap)
    }
}

/// A grid's resolved row metadata and column widths borrowed for one cursor walk.
///
/// This is an axis-placement primitive, not a tree layout API. Use the same
/// view for every call made with a cursor. The cursor and compact [`Cols`]
/// retain their existing fixed storage; widths are not copied into either.
#[derive(Clone, Copy, Debug)]
pub struct GridView<'a> {
    cols: &'a Cols,
    widths: TrackGeometry<'a>,
    rows: &'a [u32],
}

/// Why definite equal-column widths could not be written to caller storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EqualColumnsError {
    /// A flow with zero columns is not a grid.
    NotGrid,
    /// The first compact track does not select equal-column mode.
    NotEqual,
    /// The caller did not provide one output slot for every column.
    ShortWidths,
}

/// The supplied track widths cannot represent the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridViewError {
    /// A flow with zero columns cannot use a borrowed grid.
    NotGrid,
    /// There is no width for every declared column.
    ShortWidths,
}

impl<'a> GridView<'a> {
    /// A compact grid or flow, using its original inline geometry.
    #[must_use]
    pub fn compact(cols: &'a Cols) -> Self {
        Self {
            cols,
            widths: cols.geometry(),
            rows: &[],
        }
    }

    /// Use caller-resolved column widths. Validate before beginning a cursor
    /// walk, so a short buffer cannot advance it or silently supply zeros.
    /// Extra entries are ignored. Row sizing remains that of `cols`.
    pub fn borrowed(cols: &'a Cols, widths: &'a [u32]) -> Result<Self, GridViewError> {
        if cols.n == 0 {
            return Err(GridViewError::NotGrid);
        }
        if widths.len() < usize::from(cols.n) {
            return Err(GridViewError::ShortWidths);
        }
        Ok(Self {
            cols,
            widths: TrackGeometry::Borrowed(widths),
            rows: &[],
        })
    }

    /// Use independently resolved heights for the explicit rows. Later rows
    /// are implicit and use their content height, not the compact row policy.
    /// An empty slice leaves the compact row policy intact.
    #[must_use]
    pub fn with_rows(mut self, heights: &'a [u32]) -> Self {
        if self.cols.n != 0 {
            self.rows = heights;
        }
        self
    }

    /// Combined height of a span wholly inside the explicit row template.
    /// The caller can use the implicit-row path when the span crosses its end.
    #[must_use]
    pub fn explicit_row_span(self, first: u32, count: u32, gap: u32) -> Option<u32> {
        let first = usize::try_from(first).ok()?;
        let end = first.checked_add(usize::try_from(count).ok()?)?;
        let rows = self.rows.get(first..end)?;
        if rows.is_empty() {
            return None;
        }
        Some(
            rows.iter()
                .fold(gap.saturating_mul(count - 1), |sum, &row| {
                    sum.saturating_add(row)
                }),
        )
    }
}

/// Finds the first contiguous run using the occupancy supplied by the caller.
fn free_run_by(col: u32, span: u32, cols: u32, occupied: impl Fn(u32) -> bool) -> Option<u32> {
    (col..=cols.checked_sub(span)?).find(|&c| (c..c + span).all(|k| !occupied(k)))
}

/// The first column at or after `col` where `span` columns in a row of `cols` are all free (`occ` has a bit set for each column
/// a child from a row above still lies over), or none if the rest of the row has no such place.
fn free_run(col: u32, span: u32, cols: u32, occ: u16) -> Option<u32> {
    free_run_by(col, span, cols, |k| {
        k < u32::from(Wrap::MAX_COLS) && occ & (1u16 << k) != 0
    })
}

/// Caller-owned occupancy for a source-order grid walk, including columns past 16.
///
/// This is an occupancy primitive, **not** an extended-tree layout API: it does
/// not compute row heights, retain child identities, stretch ended children, or
/// replace the existing layout preflight. The ordinary tree entry points continue
/// to reject unsupported wide row spans; the separate opt-in wide root walk
/// needs additional identity and row-height state. Supply one `u16` per column, initialize before a
/// walk, and call [`begin_row`](Self::begin_row) exactly once between rows.
/// Reservations include the current row. A failed operation does not alter storage.
#[derive(Debug)]
pub struct WideRowOccupancy<'a> {
    columns: &'a mut [u16],
}

impl<'a> WideRowOccupancy<'a> {
    const OCCUPIED: u16 = 1 << 8;

    /// Initializes exactly `cols` entries. Zero columns or short storage returns
    /// `None` without writing any entry; any excess storage is left untouched.
    pub fn new(cols: u8, storage: &'a mut [u16]) -> Option<Self> {
        if cols == 0 || storage.len() < usize::from(cols) {
            return None;
        }
        let columns = &mut storage[..usize::from(cols)];
        columns.fill(0);
        Some(Self { columns })
    }

    /// Clears the active columns so the backing storage can be reused for a new walk.
    pub fn reset(&mut self) {
        self.columns.fill(0);
    }

    /// Advances to the next row, carrying reservations that extend into it.
    pub fn begin_row(&mut self) {
        for column in &mut *self.columns {
            let left = *column & 0xff;
            *column = if left == 0 {
                0
            } else {
                Self::OCCUPIED | (left - 1)
            };
        }
    }

    /// First contiguous free run at or after `col`; zero-width runs are invalid.
    #[must_use]
    pub fn first_fit(&self, col: u32, span: u32) -> Option<u32> {
        if span == 0 {
            return None;
        }
        free_run_by(col, span, self.columns.len() as u32, |k| {
            self.columns[k as usize] & Self::OCCUPIED != 0
        })
    }

    /// Reserves `span` columns beginning at `col` for `rows` rows, including
    /// the current row. Invalid, out-of-bounds, or overlapping requests leave
    /// all entries unchanged; zero spans and zero rows are invalid.
    pub fn reserve(&mut self, col: u32, span: u32, rows: u8) -> bool {
        if rows == 0 || self.first_fit(col, span) != Some(col) {
            return false;
        }
        let start = col as usize;
        let end = start + span as usize;
        self.columns[start..end].fill(Self::OCCUPIED | u16::from(rows - 1));
        true
    }
}

/// A child that lies over rows below the one it starts in, in one column.
#[derive(Clone, Copy, Debug)]
struct Over<Id> {
    /// The rows it still lies over after the current one.
    left: u8,
    /// Whether this is the first of the columns it covers (the one that reports it).
    lead: bool,
    kid: Option<Id>,
    /// Where its row started and how tall it asks to be.
    y: u32,
    need: u32,
}

/// What a grid walk remembers of the children that span rows: small, on the stack, nothing to allocate.
#[derive(Clone, Copy, Debug)]
struct Spans<Id> {
    over: [Over<Id>; 16],
    /// The spanning children whose last row is done, and the bottom of that row (0: not known yet).
    ended: [(Option<Id>, u32); 16],
    ended_n: u8,
    /// The highest column used, exclusive, to avoid scanning unused entries.
    used: u8,
    /// The columns the current row has taken by children from above.
    occ: u16,
    /// How far down the current row must reach for a child that ends in it.
    floor: u32,
}

impl<Id: Copy> Spans<Id> {
    const NEW: Self = Self {
        over: [Over {
            left: 0,
            lead: false,
            kid: None,
            y: 0,
            need: 0,
        }; 16],
        ended: [(None, 0); 16],
        ended_n: 0,
        used: 0,
        occ: 0,
        floor: 0,
    };

    fn pending(&self) -> bool {
        self.over[..usize::from(self.used)]
            .iter()
            .any(|o| o.left > 0)
    }

    /// A new row begins: note which columns are taken, which children end here, then use up a row of each.
    fn begin_row(&mut self) {
        self.occ = 0;
        self.floor = 0;
        for (k, o) in self.over[..usize::from(self.used)].iter_mut().enumerate() {
            if o.left == 0 {
                continue;
            }
            self.occ |= 1u16 << k;
            if o.left == 1 {
                self.floor = self.floor.max(o.y.saturating_add(o.need));
                if o.lead && usize::from(self.ended_n) < self.ended.len() {
                    self.ended[usize::from(self.ended_n)] = (o.kid, 0);
                    self.ended_n += 1;
                }
            }
            o.left -= 1;
        }
    }

    /// The row is as tall as it will be: the children that end in it reach down to `bottom`.
    fn end_row(&mut self, bottom: u32) {
        for e in &mut self.ended[..usize::from(self.ended_n)] {
            if e.1 == 0 {
                e.1 = bottom;
            }
        }
    }

    fn lie_over(&mut self, col: u32, span: u32, rows: u32, kid: Id, y: u32, need: u32) {
        let left = rows.saturating_sub(1).min(255) as u8;
        // A child of one row lies over nothing; what was there has run out, or the place would not be free.
        if left == 0 {
            return;
        }
        let end = col.saturating_add(span);
        if end > u32::from(Wrap::MAX_COLS) {
            return;
        }
        self.used = self.used.max(end as u8);
        for k in col..end {
            self.over[k as usize] = Over {
                left,
                lead: k == col,
                kid: Some(kid),
                y,
                need,
            };
        }
    }
}

/// One caller-owned column of row-span state for an extended grid walk.
///
/// Its contents are initialized by the walk and must not be shared by two
/// concurrent walks. It includes the spanning child's identity and height,
/// not only the occupancy bit.
#[derive(Clone, Copy, Debug)]
pub struct WideSpanSlot<Id> {
    over: Over<Id>,
    occupied: bool,
}

impl<Id: Copy> WideSpanSlot<Id> {
    /// A slot that may be supplied as scratch to a wide cursor.
    pub const EMPTY: Self = Self {
        over: Over {
            left: 0,
            lead: false,
            kid: None,
            y: 0,
            need: 0,
        },
        occupied: false,
    };
}

/// The row-span state used by an extended grid walk. Storage is lent by the
/// caller and can be copied into a second cursor for a look-ahead walk.
struct WideSpans<'a, Id> {
    columns: &'a mut [WideSpanSlot<Id>],
    ended: &'a mut [Option<(Id, u32)>],
    ended_n: usize,
    floor: u32,
}

impl<Id: Copy> WideSpans<'_, Id> {
    fn pending(&self) -> bool {
        self.columns.iter().any(|slot| slot.over.left > 0)
    }

    fn begin_row(&mut self) {
        self.floor = 0;
        for slot in &mut *self.columns {
            let o = &mut slot.over;
            slot.occupied = o.left > 0;
            if !slot.occupied {
                continue;
            }
            if o.left == 1 {
                self.floor = self.floor.max(o.y.saturating_add(o.need));
                if o.lead
                    && self.ended_n < self.ended.len()
                    && let Some(kid) = o.kid
                {
                    self.ended[self.ended_n] = Some((kid, 0));
                    self.ended_n += 1;
                }
            }
            o.left -= 1;
        }
    }

    fn first_fit(&self, col: u32, span: u32, cols: u32) -> Option<u32> {
        free_run_by(col, span, cols, |k| self.columns[k as usize].occupied)
    }

    fn end_row(&mut self, bottom: u32) {
        for (_, end) in self.ended[..self.ended_n].iter_mut().flatten() {
            if *end == 0 {
                *end = bottom;
            }
        }
    }

    fn lie_over(&mut self, col: u32, span: u32, rows: u32, kid: Id, y: u32, need: u32) {
        let left = rows.saturating_sub(1).min(255) as u8;
        if left == 0 {
            return;
        }
        for k in col..col + span {
            self.columns[k as usize].over = Over {
                left,
                lead: k == col,
                kid: Some(kid),
                y,
                need,
            };
        }
    }

    fn take_ended(&mut self) -> Option<(Id, u32)> {
        self.ended_n = self.ended_n.checked_sub(1)?;
        self.ended[self.ended_n].take()
    }
}

/// Where a walk over the lines of a flow or a grid is.
#[derive(Clone, Copy, Debug)]
pub struct Cursor<Id> {
    spans: Spans<Id>,
    started: bool,
    flow: bool,
    left: u32,
    /// The column the next child of a grid goes in.
    col: u32,
    next: Option<Id>,
    after: Option<Id>,
    x: u32,
    y: u32,
    line_h: u32,
    widest: u32,
    /// How many lines have been started.
    row: u32,
}

impl<Id: Copy> Default for Cursor<Id> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Id: Copy> Cursor<Id> {
    /// Before the first child.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            spans: Spans::NEW,
            started: false,
            flow: false,
            left: 0,
            col: 0,
            next: None,
            after: None,
            x: 0,
            y: 0,
            line_h: 0,
            widest: 0,
            row: 0,
        }
    }

    /// The first child no line has been given to: after the end of a clamped row (`Wrap::max_lines`), the ones left out.
    #[must_use]
    pub const fn left_out(&self) -> Option<Id> {
        if self.left == 0 { self.after } else { None }
    }

    /// How many lines have been started.
    #[must_use]
    pub const fn lines(&self) -> u32 {
        self.row
    }

    /// How many children of this line remain after the most recent slot.
    #[must_use]
    pub const fn remaining(&self) -> u32 {
        self.left
    }

    /// Whether this flow line has growth, auto margins, or an oversized shrinking child.
    #[must_use]
    pub const fn flexible(&self) -> bool {
        self.col & 1 != 0
    }

    /// Whether a flow slot's main extent was rounded from fractional boundaries.
    #[must_use]
    pub const fn fractional(&self) -> bool {
        self.col & 2 != 0
    }

    /// Whether the last slot is a zero-basis fill on a full fractional flow line.
    /// Returns false before the first slot and for grid slots.
    #[must_use]
    pub const fn zero_fill(&self) -> bool {
        self.flow && self.col & 4 != 0
    }

    /// After a grid slot, whether all its columns fit the row-span bookkeeping.
    #[must_use]
    pub const fn tracked_grid_span(&self) -> bool {
        self.col <= Wrap::MAX_COLS as u32
    }

    /// The size of what has been walked: the widest line, and down to the bottom of the last one.
    #[must_use]
    pub const fn size(&self) -> Size {
        let h = if self.started {
            self.y.saturating_add(self.line_h)
        } else {
            0
        };
        Size::new(self.widest, h)
    }

    /// A child that lies over several rows whose last row is now known, and how far down that row reaches (from the top of the
    /// grid): a caller that stretches such a child makes it end there. Ask until there is none, after every [`Wrap::next`].
    pub fn take_ended(&mut self) -> Option<(Id, u32)> {
        loop {
            self.spans.ended_n = self.spans.ended_n.checked_sub(1)?;
            if let (Some(kid), bottom) = self.spans.ended[usize::from(self.spans.ended_n)] {
                return Some((kid, bottom));
            }
        }
    }
}

/// A cursor backed by caller-owned row-span and ended-child slots.
/// Both slices must have at least one entry per column. A separate pair is
/// required for look-ahead: copying only the compact cursor loses occupancy.
pub(crate) struct WideCursor<'a, Id> {
    pub(crate) cursor: Cursor<Id>,
    spans: WideSpans<'a, Id>,
}

impl<'a, Id: Copy> WideCursor<'a, Id> {
    pub(crate) fn new(
        cols: u8,
        columns: &'a mut [WideSpanSlot<Id>],
        ended: &'a mut [Option<(Id, u32)>],
    ) -> Option<Self> {
        let n = usize::from(cols);
        if n == 0 || columns.len() < n || ended.len() < n {
            return None;
        }
        let columns = &mut columns[..n];
        let ended = &mut ended[..n];
        columns.fill(WideSpanSlot::EMPTY);
        ended.fill(None);
        Some(Self {
            cursor: Cursor::new(),
            spans: WideSpans {
                columns,
                ended,
                ended_n: 0,
                floor: 0,
            },
        })
    }

    pub(crate) fn next<K: Cells<Id = Id>>(
        &mut self,
        wrap: &Wrap,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
    ) -> Option<Slot<Id>> {
        debug_assert_eq!(usize::from(view.cols.n), self.spans.columns.len());
        wrap.next_shared(kids, avail, view, &mut self.cursor, Some(&mut self.spans))
    }

    pub(crate) fn take_ended(&mut self) -> Option<(Id, u32)> {
        self.spans.take_ended()
    }

    pub(crate) fn copy_into<'b>(
        &self,
        columns: &'b mut [WideSpanSlot<Id>],
        ended: &'b mut [Option<(Id, u32)>],
    ) -> Option<WideCursor<'b, Id>> {
        let n = self.spans.columns.len();
        if columns.len() < n || ended.len() < n {
            return None;
        }
        columns[..n].copy_from_slice(self.spans.columns);
        ended[..n].copy_from_slice(self.spans.ended);
        Some(WideCursor {
            cursor: self.cursor,
            spans: WideSpans {
                columns: &mut columns[..n],
                ended: &mut ended[..n],
                ended_n: self.spans.ended_n,
                floor: self.spans.floor,
            },
        })
    }
}

/// A child and where it goes, from [`Wrap::next`]. The place and the width are of the child with its margins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot<Id> {
    /// The child.
    pub id: Id,
    /// How far from the start of the line.
    pub x: u32,
    /// How far down its line starts.
    pub y: u32,
    /// How tall its line is.
    pub line_h: u32,
    /// The width it has: its own in a flow, the columns it covers in a grid.
    pub w: u32,
}

/// A fractional growth level for a line with bounds. The ordinary solver keeps its historical integer freeze rule;
/// a wrapped line needs the unrounded CSS level before it rounds the final edges.
#[derive(Clone, Copy, Debug)]
struct FlowGrow {
    level: u128,
    room: u32,
    weights: u64,
}

impl FlowGrow {
    const SCALE: u128 = 1u128 << 32;

    fn frozen(self, item: &Item) -> Option<u32> {
        let weight = u128::from(item.fill?);
        let value = u128::from(item.basis) * Self::SCALE + self.level * weight;
        let lo = u128::from(item.lo) * Self::SCALE;
        let hi = u128::from(item.hi.max(item.lo)) * Self::SCALE;
        if value < lo {
            Some(item.lo)
        } else if value > hi {
            Some(item.hi.max(item.lo))
        } else {
            None
        }
    }

    fn solve(line: &Line, count: u32, each: &impl Fn(&mut dyn FnMut(&Child))) -> Option<Self> {
        let gap = line.gap.saturating_mul(count.saturating_sub(1));
        let used = |level: u128| {
            let mut used = u128::from(gap) * Self::SCALE;
            each(&mut |child| {
                let item = &child.item;
                let base = u128::from(item.base()) * Self::SCALE;
                let value = item.fill.map_or(base, |w| {
                    (base + level * u128::from(w))
                        .min(u128::from(item.hi.max(item.lo)) * Self::SCALE)
                        .max(u128::from(item.lo) * Self::SCALE)
                });
                used = used.saturating_add(value).saturating_add(
                    u128::from(child.main_margin.0.saturating_add(child.main_margin.1))
                        * Self::SCALE,
                );
            });
            used
        };
        let total = u128::from(line.main) * Self::SCALE;
        if used(0) > total {
            return None;
        }
        let (mut lo, mut hi) = (0, total);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if used(mid) <= total {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let mut result = Self {
            level: lo,
            room: 0,
            weights: 0,
        };
        let mut base = gap;
        each(&mut |child| {
            let item = &child.item;
            base = base
                .saturating_add(child.main_margin.0)
                .saturating_add(child.main_margin.1);
            if let Some(weight) = item.fill {
                if let Some(frozen) = result.frozen(item) {
                    base = base.saturating_add(frozen);
                } else {
                    base = base.saturating_add(item.basis);
                    result.weights = result.weights.saturating_add(u64::from(weight));
                }
            } else {
                base = base.saturating_add(item.base());
            }
        });
        result.room = line.main.saturating_sub(base);
        (result.weights > 0).then_some(result)
    }
}

/// The flex solver for one wrapped line, with fractional shares rounded at cumulative child edges.
#[derive(Clone, Copy, Debug)]
pub struct FlowRun {
    run: Run,
    justify: Justify,
    count: u32,
    index: u32,
    weight: u64,
    allocated: u32,
    correction: i64,
    overflow: i64,
    grow: Option<FlowGrow>,
    auto_slots: u32,
    auto_slot: u32,
}

impl FlowRun {
    /// Gives the next child its place along the line.
    pub fn place(&mut self, child: &Child) -> Placed {
        let plan = *self.run.plan();
        let mut placed = self.run.place(child);
        placed.at += self.correction;
        let item = &child.item;
        let frozen = self.grow.and_then(|grow| grow.frozen(item));
        let weight = if self.grow.is_some() {
            if frozen.is_none() {
                u64::from(item.fill.unwrap_or(0))
            } else {
                0
            }
        } else if plan.shrinks && plan.frozen_shrink(item).is_none() {
            u64::from(item.shrink) * u64::from(item.soft())
        } else if !plan.shrinks && plan.frozen_grow(item).is_none() {
            u64::from(item.fill.unwrap_or(0))
        } else {
            0
        };
        let weights = self.grow.map_or(plan.weights, |grow| grow.weights);
        let total = self
            .grow
            .map_or(if plan.shrinks { plan.cut } else { plan.room }, |grow| {
                grow.room
            });
        let main = if let Some(frozen) = frozen {
            Some(frozen)
        } else if weight > 0 && weights > 0 {
            self.weight = self.weight.saturating_add(weight);
            let cumulative = ((u128::from(total) * u128::from(self.weight)
                + u128::from(weights) / 2)
                / u128::from(weights)) as u32;
            let share = cumulative.saturating_sub(self.allocated);
            self.allocated = cumulative;
            let raw = if plan.shrinks {
                item.base().saturating_sub(share)
            } else {
                item.base().saturating_add(share)
            };
            Some(raw.min(child.main_bounds.1).max(child.main_bounds.0))
        } else {
            None
        };
        if let Some(main) = main {
            self.correction += i64::from(main) - i64::from(placed.main);
            placed.main = main;
        }
        let left = u128::from(plan.left);
        let count = u128::from(self.count);
        let index = u128::from(self.index);
        let (num, den) = match self.justify {
            Justify::Start => (0, 1),
            Justify::Center => (left, 2),
            Justify::End => (left, 1),
            Justify::SpaceBetween if count > 1 => (left * index, count - 1),
            Justify::SpaceBetween => (0, 1),
            Justify::SpaceAround => (left * (2 * index + 1), 2 * count.max(1)),
            Justify::SpaceEvenly => (left * (index + 1), count + 1),
        };
        let rounded = ((num + den / 2) / den) as i64;
        placed.at += rounded - self.justify.before(plan.left, self.count, self.index);
        self.auto_slot += u32::from(child.auto_main.0);
        if self.auto_slots > 0 {
            let numerator = u128::from(plan.left) * u128::from(self.auto_slot);
            let denominator = u128::from(self.auto_slots);
            placed.at +=
                ((numerator + denominator / 2) / denominator - numerator / denominator) as i64;
        }
        self.auto_slot += u32::from(child.auto_main.1);
        placed.at += match self.justify {
            Justify::End => -self.overflow,
            Justify::Center => -self.overflow / 2,
            _ => 0,
        };
        self.index += 1;
        placed
    }
}

impl Wrap {
    /// Visits the children of a grid with the column each starts in, how many it covers and its row (a child that does not fit
    /// the rest of the row starts the next one), the way [`next`](Self::next) sets them out. The supplied cell's `rows` is
    /// reduced to one if any of its columns lie outside the tracked range.
    pub fn each<K: Cells>(&self, kids: &K, mut f: impl FnMut(&Cell, u32, u32, u32)) {
        let cols = u32::from(self.cols.max(1));
        let mut walk = Spans::<K::Id>::NEW;
        let (mut col, mut row) = (0, 0);
        let mut c = kids.first();
        while let Some(ci) = c {
            let mut n = kids.cell(ci);
            let span = n.span.clamp(1, cols);
            if self.dense {
                let (row, col) = kids.placed(ci).unwrap_or_default();
                if col.saturating_add(span) > u32::from(Self::MAX_COLS) {
                    n.rows = 1;
                }
                f(&n, col, span, row);
                c = kids.after(ci);
                continue;
            }
            // Past the end of the row, or no free place in it: the next row (children lying over it keep their columns).
            let at = loop {
                if let Some(at) = free_run(col, span, cols, walk.occ) {
                    break at;
                }
                walk.begin_row();
                row += 1;
                col = 0;
            };
            if at + span > u32::from(Self::MAX_COLS) {
                n.rows = 1;
            }
            f(&n, at, span, row);
            walk.lie_over(at, span, n.rows, ci, 0, 0);
            col = at + span;
            if col >= cols {
                walk.begin_row();
                row += 1;
                col = 0;
            }
            c = kids.after(ci);
        }
    }

    /// How wide a grid's columns are at `avail`: each track as it says, or, with no tracks, equal columns that share the width.
    /// With no width of its own yet (`natural`) a column is as wide as its widest cell. `avail_h` is the height the grid has,
    /// when it is being placed: rows that share a height need it.
    pub fn cols<K: Cells>(
        &self,
        kids: &K,
        avail: u32,
        natural: bool,
        avail_h: Option<u32>,
    ) -> Cols {
        let cols = self.widths(kids, avail, natural);
        self.heights(kids, cols, avail, avail_h)
    }

    /// Write definite equal-column widths into caller-owned storage.
    ///
    /// This opt-in primitive uses the grid's column count and gap and rounds
    /// cumulative boundaries to the nearest pixel. As in [`Self::cols`], the
    /// first track selects equal-column mode. It supports the full `u8`
    /// column range without increasing [`Cols`]. `avail` must be a definite
    /// inner width; intrinsic sizing is not represented. If gaps exceed that
    /// width, each column is zero and the gaps overflow it, as in [`Self::cols`].
    /// The unused tail of `widths` is never changed. The caller can construct
    /// a [`GridView::borrowed`] from the result and use it consistently with
    /// [`Self::size_in`], [`Self::shifts_in`], and [`Self::next_in`]. This does
    /// not configure either whole-tree layout API or enable dense packing.
    ///
    /// # Errors
    ///
    /// Returns an error before writing any slot if this is a flow, the first
    /// track is not equal, or the output has fewer slots than columns.
    ///
    /// # Example
    ///
    /// ```
    /// use tsubo::wrap::Wrap;
    /// let wrap = Wrap::grid(12, 0);
    /// let mut widths = [0; 12];
    /// wrap.equal_columns_into(79, &mut widths).unwrap();
    /// assert_eq!(widths.iter().sum::<u32>(), 79);
    /// ```
    pub fn equal_columns_into(
        &self,
        avail: u32,
        widths: &mut [u32],
    ) -> Result<(), EqualColumnsError> {
        let count = usize::from(self.cols);
        if count == 0 {
            return Err(EqualColumnsError::NotGrid);
        }
        if self.tracks[0] != Track::EQUAL {
            return Err(EqualColumnsError::NotEqual);
        }
        if widths.len() < count {
            return Err(EqualColumnsError::ShortWidths);
        }
        let gaps = self.gap.saturating_mul(u32::from(self.cols) - 1);
        let shared = avail.saturating_sub(gaps);
        let count = u64::from(self.cols);
        let mut start = 0;
        for (i, width) in widths.iter_mut().take(usize::from(self.cols)).enumerate() {
            // `shared <= u32::MAX` and `i + 1 <= u8::MAX`, so this
            // product and the rounding term always fit in u64.
            let end = ((u64::from(shared) * (i as u64 + 1) + count / 2) / count) as u32;
            *width = end - start;
            start = end;
        }
        Ok(())
    }

    /// How many rows the grid has.
    fn row_count<K: Cells>(&self, kids: &K) -> u32 {
        let mut rows = 0u32;
        self.each(kids, |n, _, _, row| {
            rows = rows.max(row.saturating_add(n.rows.max(1)));
        });
        rows
    }

    /// Adds how tall the rows are, where the grid says: all of one length, or equal shares of the height the grid has.
    fn heights<K: Cells>(
        &self,
        kids: &K,
        mut cols: Cols,
        avail: u32,
        avail_h: Option<u32>,
    ) -> Cols {
        if cols.n == 0 {
            return cols;
        }
        if let TrackSize::Fixed(px) = self.first_row {
            cols.head = Some(u32::from(px));
        }
        let (head, head_rows) = (cols.head.unwrap_or(0), u32::from(cols.head.is_some()));
        match (self.rows, avail_h) {
            (TrackSize::Fixed(px), _) => cols.row_h = Some(u32::from(px)),
            // Equal rows share a height the grid has of its own (not one it takes from its rows).
            (TrackSize::Fill(_), Some(h)) if self.own_height => {
                let rows = self.row_count(kids);
                let gaps = self.row_gap.saturating_mul(rows.saturating_sub(1));
                let room = h.saturating_sub(gaps).saturating_sub(head);
                cols.share = Some((room, rows.saturating_sub(head_rows)));
            }
            // Auto rows in a grid taller than they are: they grow by an equal share each, as CSS does.
            (TrackSize::Auto, Some(h)) if self.own_height => {
                let used = self.size(kids, avail, false).h;
                let rows = self.row_count(kids);
                cols.extra = Some((h.saturating_sub(used), rows.saturating_sub(head_rows)));
            }
            _ => {}
        }
        cols
    }

    /// How wide the columns are (see [`cols`](Self::cols)).
    fn widths<K: Cells>(&self, kids: &K, avail: u32, natural: bool) -> Cols {
        let (cols, tracks) = (self.cols, self.tracks);
        if cols == 0 {
            return Cols::NONE;
        }
        let gap = self.gap;
        let gaps = gap.saturating_mul(u32::from(cols).saturating_sub(1));
        let shared = avail.saturating_sub(gaps);
        if tracks[0] == Track::EQUAL {
            let each = shared / u32::from(cols);
            // Share the remainder at cumulative boundaries, rather than
            // discarding it from every column. Intrinsic grids and the
            // compact >8-column fallback retain their existing policy.
            if !natural && cols <= 8 && !shared.is_multiple_of(u32::from(cols)) {
                let mut w = [0; 8];
                let count = u64::from(cols);
                let mut start = 0;
                for (i, width) in w.iter_mut().take(usize::from(cols)).enumerate() {
                    let end = ((u64::from(shared) * (i as u64 + 1) + count / 2) / count) as u32;
                    *width = end - start;
                    start = end;
                }
                return Cols {
                    n: cols,
                    cell: each,
                    tracks: true,
                    w,
                    ..Cols::NONE
                };
            }
            let cell = if natural {
                let mut widest = 0;
                self.each(kids, |n, _, span, _| {
                    // Every track has the same integral width. Round up so their
                    // combined width and internal gaps can contain the child.
                    let w = n
                        .outer_w()
                        .saturating_sub(gap.saturating_mul(span - 1))
                        .div_ceil(span);
                    widest = widest.max(w);
                });
                widest.min(each)
            } else {
                each
            };
            return Cols {
                n: cols,
                cell,
                ..Cols::NONE
            };
        }
        // A natural fixed/flexible grid uses the largest hypothetical flex
        // fraction required by any item, including partial and offset spans.
        // Keep the fraction exact until cumulative track boundaries are rounded:
        // rounding each track's contribution independently changes the total.
        // A fixed/fixed minmax track reaches its fixed growth limit in a
        // max-content grid, before the flexible tracks resolve. Auto tracks
        // have separate intrinsic growth rules and remain on the general path.
        if natural && (1..=8).contains(&cols) {
            let active = &tracks[..usize::from(cols)];
            if active.iter().all(|track| {
                matches!(
                    track.size(),
                    TrackSize::Fixed(_) | TrackSize::MinMax(_, _) | TrackSize::Fill(_)
                )
            }) && active
                .iter()
                .any(|track| matches!(track.size(), TrackSize::Fill(_)))
            {
                let (mut numerator, mut denominator) = (0u64, 1u64);
                self.each(kids, |n, col, span, _| {
                    if col >= u32::from(cols) || span > u32::from(cols) - col {
                        return;
                    }
                    let mut fixed = gap.saturating_mul(span - 1);
                    let mut weight = 0u64;
                    for track in &active[col as usize..(col + span) as usize] {
                        match track.size() {
                            TrackSize::Fixed(px) | TrackSize::MinMax(_, px) => {
                                fixed = fixed.saturating_add(u32::from(px));
                            }
                            TrackSize::Fill(fr) => weight += u64::from(fr),
                            _ => unreachable!(),
                        }
                    }
                    let need = u64::from(n.outer_w().saturating_sub(fixed));
                    if weight > 0 && need * denominator > numerator * weight {
                        numerator = need;
                        denominator = weight;
                    }
                });
                // The maximum numerator is u32::MAX and at most eight
                // 32767-weight tracks exist, so all products fit in u64.
                let (mut cumulative, mut previous) = (0u64, 0u64);
                let mut w = [0u32; 8];
                for (width, track) in w.iter_mut().zip(active) {
                    match track.size() {
                        TrackSize::Fixed(px) | TrackSize::MinMax(_, px) => *width = u32::from(px),
                        TrackSize::Fill(fr) => {
                            cumulative += u64::from(fr);
                            let boundary = (numerator * cumulative + denominator / 2) / denominator;
                            *width =
                                boundary.saturating_sub(previous).min(u64::from(u32::MAX)) as u32;
                            previous = boundary;
                        }
                        _ => unreachable!(),
                    }
                }
                return Cols {
                    n: cols,
                    w,
                    tracks: true,
                    ..Cols::NONE
                };
            }
        }
        let (mut widest, mut limited) = ([0u32; 8], [false; 8]);
        let mut separate_items = true;
        self.each(kids, |n, col, span, _| {
            separate_items &= span == 1;
            if span == 1 && col < 8 {
                widest[col as usize] = widest[col as usize].max(n.outer_w());
                // A column that nothing asks for anything of (a percent, an empty box) has no limit to how far it may grow.
                limited[col as usize] |= n.outer_w() > 0;
            }
        });
        // Auto tracks are resolved from single-track contributions only.
        // Spans exclusively over flexible tracks can then contribute their
        // hypothetical fraction without distributing intrinsic sizes to auto
        // tracks. All other spans retain the general path below.
        if natural && (1..=8).contains(&cols) {
            let active = &tracks[..usize::from(cols)];
            // One isolated span over auto + fixed-minmax has exactly one
            // intrinsic track that can absorb its minimum contribution. Keep
            // all other spans on the existing path: distributing over several
            // intrinsic tracks requires the full CSS sizing algorithm.
            let mut mixed_span_count = 0u32;
            let mut mixed_span_need = 0u32;
            let mut mixed_span_eligible = active.len() == 4
                && active[0].size() == TrackSize::Auto
                && matches!(active[1].size(), TrackSize::MinMax(_, _))
                && active[2..]
                    .iter()
                    .all(|t| matches!(t.size(), TrackSize::Fill(_)));
            if mixed_span_eligible && !separate_items {
                self.each(kids, |n, col, span, _| {
                    if span > 1 {
                        mixed_span_count = mixed_span_count.saturating_add(1);
                        if col != 0 || span != 2 {
                            mixed_span_eligible = false;
                        } else if let TrackSize::MinMax(min, _) = active[1].size() {
                            mixed_span_need = n
                                .outer_w()
                                .saturating_sub(u32::from(min).saturating_add(gap));
                        }
                    }
                });
            }
            let mixed_span = mixed_span_eligible && mixed_span_count == 1;
            if mixed_span {
                widest[0] = widest[0].max(mixed_span_need);
            }
            let mut flex_only_spans = true;
            if !separate_items {
                self.each(kids, |_, col, span, _| {
                    if span > 1 {
                        flex_only_spans &= col < u32::from(cols)
                            && span <= u32::from(cols) - col
                            && active[col as usize..(col + span) as usize]
                                .iter()
                                .all(|track| matches!(track.size(), TrackSize::Fill(_)));
                    }
                });
            }
            if active.iter().all(|track| {
                matches!(
                    track.size(),
                    TrackSize::Auto
                        | TrackSize::Fixed(_)
                        | TrackSize::MinMax(_, _)
                        | TrackSize::Fill(_)
                )
            }) && (flex_only_spans || mixed_span)
                && (separate_items
                    || (active.iter().any(|track| track.size() == TrackSize::Auto)
                        && active
                            .iter()
                            .any(|track| matches!(track.size(), TrackSize::MinMax(_, _)))))
                && active
                    .iter()
                    .filter(|track| matches!(track.size(), TrackSize::Fill(_)))
                    .count()
                    > 1
            {
                let (mut numerator, mut denominator) = (0u64, 1u64);
                if separate_items {
                    for (i, track) in active.iter().enumerate() {
                        if let TrackSize::Fill(fr) = track.size() {
                            let (need, weight) = (u64::from(widest[i]), u64::from(fr));
                            if need * denominator > numerator * weight {
                                (numerator, denominator) = (need, weight);
                            }
                        }
                    }
                } else {
                    self.each(kids, |n, col, span, _| {
                        if col >= u32::from(cols) || span > u32::from(cols) - col {
                            return;
                        }
                        let weight = active[col as usize..(col + span) as usize]
                            .iter()
                            .map(|track| match track.size() {
                                TrackSize::Fill(fr) => u64::from(fr),
                                _ => 0,
                            })
                            .sum::<u64>();
                        let need =
                            u64::from(n.outer_w().saturating_sub(gap.saturating_mul(span - 1)));
                        if weight > 0 && need * denominator > numerator * weight {
                            (numerator, denominator) = (need, weight);
                        }
                    });
                }
                let (mut cumulative, mut previous) = (0u64, 0u64);
                let mut w = [0u32; 8];
                for (i, track) in active.iter().enumerate() {
                    match track.size() {
                        TrackSize::Auto => w[i] = widest[i],
                        TrackSize::Fixed(px) | TrackSize::MinMax(_, px) => w[i] = u32::from(px),
                        TrackSize::Fill(fr) => {
                            cumulative += u64::from(fr);
                            let boundary = (numerator * cumulative + denominator / 2) / denominator;
                            w[i] =
                                boundary.saturating_sub(previous).min(u64::from(u32::MAX)) as u32;
                            previous = boundary;
                        }
                        _ => unreachable!(),
                    }
                }
                return Cols {
                    n: cols,
                    w,
                    tracks: true,
                    ..Cols::NONE
                };
            }
        }
        // On the general Auto/MinMax path only a single Fill currently has an
        // intrinsic span contribution; multiple Fill tracks retain the fallback.
        let single_fill = if natural {
            let mut fills = (0..usize::from(cols.min(8)))
                .filter(|&k| matches!(tracks[k].size(), TrackSize::Fill(_)));
            let first = fills.next();
            if fills.next().is_none() { first } else { None }
        } else {
            None
        };
        // A child over several columns asks the auto ones it covers for what the columns it covers do not already give it, equally;
        // the shortest spans first, as CSS does. A column whose children ask for something is as wide as they ask and is only
        // widened when every column the spanning child covers is like that: the others take the need first.
        for sp in 2..=u32::from(cols.min(8)) {
            self.each(kids, |n, col, span, _| {
                if span != sp || col + span > 8 {
                    return;
                }
                let range = col as usize..(col + span) as usize;
                let have = range
                    .clone()
                    .fold(0u32, |a, k| {
                        a.saturating_add(match tracks[k].size() {
                            TrackSize::Fixed(px) | TrackSize::MinMax(px, _) => u32::from(px),
                            _ => widest[k],
                        })
                    })
                    .saturating_add(gap.saturating_mul(span - 1));
                // At a definite width the fill is assigned later. For an intrinsic
                // grid with exactly one fill, retain the span's unmet contribution
                // there; otherwise the measured grid clips the child on placement.
                if range
                    .clone()
                    .any(|k| matches!(tracks[k].size(), TrackSize::Fill(_)))
                {
                    if let Some(k) = single_fill.filter(|k| range.contains(k)) {
                        widest[k] = widest[k].saturating_add(n.outer_w().saturating_sub(have));
                    }
                    return;
                }
                let auto = |k: usize| tracks[k].size() == TrackSize::Auto;
                let free = |k: usize| auto(k) && !limited[k];
                let only_free = range.clone().any(free);
                let takes = |k: usize| if only_free { free(k) } else { auto(k) };
                let autos = range.clone().filter(|&k| takes(k)).count() as u32;
                let need = n.outer_w().saturating_sub(have);
                if autos == 0 || need == 0 {
                    return;
                }
                let (each, mut extra) = (need / autos, need % autos);
                for k in range {
                    if takes(k) {
                        widest[k] = widest[k]
                            .saturating_add(each)
                            .saturating_add(u32::from(extra > 0));
                        extra = extra.saturating_sub(1);
                    }
                }
            });
        }
        // With only single-track items, an auto track's max-content growth
        // limit is already in `widest`. On this narrow path, finite minmax
        // growth limits are reached before the single flexible track expands.
        // Spanning items require a separate intrinsic contribution algorithm.
        let grow_separate = separate_items && single_fill.is_some();
        let mut w = [0u32; 8];
        let (mut taken, mut weights, mut bounded, mut intrinsic_fill) = (0u32, 0u32, false, false);
        for k in 0..usize::from(cols.min(8)) {
            match tracks[k].size() {
                TrackSize::Fixed(px) => w[k] = u32::from(px),
                TrackSize::MinMax(px, max) => {
                    w[k] = u32::from(if grow_separate { max } else { px });
                    bounded = true;
                }
                TrackSize::Fill(f) if !natural => {
                    weights = weights.saturating_add(u32::from(f));
                    continue;
                }
                TrackSize::Fill(_) => {
                    intrinsic_fill = true;
                    w[k] = widest[k];
                }
                _ => w[k] = widest[k],
            }
            taken = taken.saturating_add(w[k]);
        }
        let mut room = shared.saturating_sub(taken);
        if bounded && (!natural || !intrinsic_fill) {
            // With no fill tracks, intrinsic grids grow bounded tracks within
            // the available room too. Intrinsic fill tracks retain their old
            // behavior until their interaction with minmax is solved.
            // Redistribute a capped track's unused share among the others.
            loop {
                let eligible = (0..usize::from(cols.min(8)))
                    .filter(|&k| matches!(tracks[k].size(), TrackSize::MinMax(_, max) if w[k] < u32::from(max)))
                    .count() as u32;
                if room == 0 || eligible == 0 {
                    break;
                }
                let (each, mut extra) = (room / eligible, room % eligible);
                for k in 0..usize::from(cols.min(8)) {
                    if let TrackSize::MinMax(_, max) = tracks[k].size() {
                        let cap = u32::from(max).saturating_sub(w[k]);
                        if cap == 0 {
                            continue;
                        }
                        let share = each + u32::from(extra > 0);
                        extra = extra.saturating_sub(1);
                        let add = share.min(cap);
                        w[k] += add;
                        room -= add;
                    }
                }
            }
        }
        if !natural && weights > 0 {
            let count = usize::from(cols.min(8));
            // Fixed, bounded and auto tracks already have their widths; only fill tracks share the remainder.
            let flexible = tracks[..count].iter().zip(&mut w[..count]).filter_map(
                |(track, width)| match track.size() {
                    TrackSize::Fill(weight) => Some((u32::from(weight), width)),
                    _ => None,
                },
            );
            room = distribute_definite_fill(room, weights, flexible);
        }
        // With nothing to fill, what is left goes to the auto tracks, equally (CSS stretches them, `justify-content: normal`).
        if weights == 0 && !natural {
            let autos = (0..usize::from(cols.min(8)))
                .filter(|&k| tracks[k].size() == TrackSize::Auto)
                .count() as u32;
            if autos > 0 {
                // Round cumulative shares, not each track or the first remainders.
                // This keeps the integer edges close to the fractional CSS edges
                // even when a later item spans multiple stretched auto tracks.
                let (mut count, mut previous) = (0u64, 0u64);
                for k in 0..usize::from(cols.min(8)) {
                    if tracks[k].size() == TrackSize::Auto {
                        count += 1;
                        let boundary =
                            (u64::from(room) * count + u64::from(autos) / 2) / u64::from(autos);
                        w[k] = w[k].saturating_add((boundary - previous) as u32);
                        previous = boundary;
                    }
                }
            }
        }
        Cols {
            w,
            tracks: true,
            n: cols,
            ..Cols::NONE
        }
    }

    /// Begins the next line: how many children fit it and how tall it is, with the cursor left before its first child. False
    /// when there are no more lines. A line that no child fits (columns taken by children from above) is empty, and the next
    /// one begins.
    fn line<K: Cells>(
        &self,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
        cur: &mut Cursor<K::Id>,
        mut wide: Option<&mut WideSpans<'_, K::Id>>,
    ) -> bool {
        let grid = view.cols;
        let gap = self.gap;
        let cols = u32::from(grid.n);
        let dense = self.dense;
        loop {
            let at = if cur.started { cur.after } else { kids.first() };
            if at.is_none()
                && !wide
                    .as_ref()
                    .map_or_else(|| cur.spans.pending(), |s| s.pending())
            {
                return false;
            }
            if cols == 0 && self.max_lines > 0 && cur.row >= u32::from(self.max_lines) {
                return false;
            }
            if cur.started {
                cur.y = cur
                    .y
                    .saturating_add(cur.line_h)
                    .saturating_add(self.row_gap);
            }
            cur.started = true;
            cur.flow = cols == 0;
            if cols > 0 {
                if let Some(s) = wide.as_deref_mut() {
                    s.begin_row();
                } else {
                    cur.spans.begin_row();
                }
            }
            let (mut width, mut height, mut count, mut end) = (0u32, 0u32, 0u32, 0u32);
            // Preserve an oversized first child's full width for the next comparison.
            let mut exact_width = 0u64;
            let mut fractional = cols == 0 && kids.fractional_flow();
            let mut flexible = false;
            let mut d = at;
            while let Some(di) = d {
                let n = kids.cell(di);
                let mut row_span = n.rows;
                if cols > 0 {
                    let span = n.span.clamp(1, cols);
                    let place = if dense {
                        // Where the table put it, if that is this row.
                        kids.placed(di)
                            .filter(|&(row, _)| row == cur.row)
                            .map(|(_, col)| col)
                    } else {
                        wide.as_ref().map_or_else(
                            || free_run(end, span, cols, cur.spans.occ),
                            |s| s.first_fit(end, span, cols),
                        )
                    };
                    let Some(at) = place else {
                        break;
                    };
                    end = end.max(at.saturating_add(span));
                    if wide.is_none() && at.saturating_add(span) > u32::from(Self::MAX_COLS) {
                        row_span = 1;
                    }
                } else {
                    let line = Line {
                        axis: Axis::Row,
                        main: avail,
                        cross: 0,
                        gap,
                        justify: Justify::Start,
                        safe: false,
                        scrolls: false,
                    };
                    let (base, grows, shrinks) = kids.flow_hint(di, &n, &line);
                    let zero_fill = if fractional
                        && grows
                        && !shrinks
                        && count > 0
                        && exact_width == u64::from(avail) * 10_000
                        && base == 0
                        && gap == 0
                        && n.margin[0] == 0
                        && n.margin[2] == 0
                    {
                        let child = kids.flow_child(di, &n, &line);
                        child.item.fill.is_some()
                            && child.item.rigid == 0
                            && !child.auto_main.0
                            && !child.auto_main.1
                            && child.main_bounds.0 == 0
                    } else {
                        false
                    };
                    if fractional && (grows || shrinks) && !zero_fill {
                        let outer =
                            u64::from(base) + u64::from(n.margin[0]) + u64::from(n.margin[2]);
                        let extra = if count > 0 { u64::from(gap) } else { 0 };
                        let total =
                            exact_width.saturating_add(outer.saturating_add(extra) * 10_000);
                        // A flex child that cannot join this exact line must not
                        // discard its already-settled fractional boundaries.
                        if count > 0 && total > u64::from(avail) * 10_000 {
                            break;
                        }
                        // The flex solver is integral. Keep its old behavior for
                        // the whole line instead of mixing fractional fit with
                        // integral flex placement.
                        fractional = false;
                        (width, height, count, end) = (0, 0, 0, 0);
                        exact_width = 0;
                        flexible = false;
                        d = at;
                        continue;
                    }
                    // Compare in a wider type: saturation at u32::MAX would
                    // make an overfull line appear to fit at u32::MAX.
                    if fractional {
                        let outer = kids
                            .flow_fraction(di, &n, &line)
                            .unwrap_or(u64::from(base) * 10_000)
                            .saturating_add(u64::from(n.margin[0]) * 10_000)
                            .saturating_add(u64::from(n.margin[2]) * 10_000);
                        let add = outer.saturating_add(if count > 0 {
                            u64::from(gap) * 10_000
                        } else {
                            0
                        });
                        let total = exact_width.saturating_add(add);
                        if count > 0 && total > u64::from(avail) * 10_000 {
                            break;
                        }
                        exact_width = total;
                        width =
                            (total.saturating_add(5_000) / 10_000).min(u64::from(u32::MAX)) as u32;
                        flexible |=
                            (grows && !zero_fill) || (shrinks && outer > u64::from(avail) * 10_000);
                    } else {
                        let outer =
                            u64::from(base) + u64::from(n.margin[0]) + u64::from(n.margin[2]);
                        let add = outer + if count > 0 { u64::from(gap) } else { 0 };
                        let total = exact_width + add;
                        if count > 0 && total > u64::from(avail) {
                            break;
                        }
                        exact_width = total;
                        width = total.min(u64::from(u32::MAX)) as u32;
                        flexible |= grows || (shrinks && outer > u64::from(avail));
                    }
                }
                // A child that lies over rows below is as tall as them all: it does not set this row's height.
                if cols == 0 || row_span <= 1 {
                    height = height.max(n.outer_h());
                }
                count += 1;
                d = kids.after(di);
            }
            if cols > 0 {
                width = view.widths.span(0, end, gap);
            }
            // The row reaches down to the bottom of any child that ends in it.
            let floor = wide.as_ref().map_or(cur.spans.floor, |s| s.floor);
            height = height.max(floor.saturating_sub(cur.y));
            cur.left = count;
            // A first row of its own is what it says; the rows after it count from there.
            let k = cur.row.saturating_sub(u32::from(grid.head.is_some()));
            let slice = |room: u32, n: u32| {
                let at = |k: u32| (u64::from(room) * u64::from(k) / u64::from(n.max(1))) as u32;
                at(k + 1) - at(k)
            };
            cur.line_h = match (grid.head, grid.row_h, grid.share) {
                _ if !view.rows.is_empty() => {
                    view.rows.get(cur.row as usize).copied().unwrap_or(height)
                }
                (Some(h), ..) if cur.row == 0 => h,
                (_, Some(h), _) => h,
                // Equal rows: the cumulative share, so they add up to the room exactly.
                (_, None, Some((room, n))) => slice(room, n),
                _ => height.saturating_add(grid.extra.map_or(0, |(room, n)| slice(room, n))),
            };
            cur.row += 1;
            if cols > 0 {
                let bottom = cur.y.saturating_add(cur.line_h);
                if let Some(s) = wide.as_deref_mut() {
                    s.end_row(bottom);
                } else {
                    cur.spans.end_row(bottom);
                }
            }
            cur.x = 0;
            // Flows hold flex in bit 0, fractional mode in bit 1, the last
            // zero-fill result in bit 2 and the fractional remainder above it;
            // grids use a column number.
            cur.col = u32::from(cols == 0 && flexible) | (u32::from(fractional) << 1);
            cur.next = at;
            cur.after = d;
            cur.widest = cur.widest.max(width);
            if count > 0 {
                break;
            }
        }
        true
    }

    /// Settles one wrapping line, starting at `first` and containing `count` children, using the same flex solver as a row.
    #[must_use]
    pub fn flow_run<K: Cells>(&self, kids: &K, first: K::Id, count: u32, line: &Line) -> FlowRun {
        let each_child = |f: &mut dyn FnMut(&Child)| {
            let mut id = Some(first);
            for _ in 0..count {
                let Some(k) = id else { break };
                f(&kids.flow_child(k, &kids.cell(k), line));
                id = kids.after(k);
            }
        };
        let mut sums = Sums::default();
        let mut auto_slots = 0u32;
        each_child(&mut |child| {
            sums.add(line, child);
            auto_slots += u32::from(child.auto_main.0) + u32::from(child.auto_main.1);
        });
        let each = |f: &mut dyn FnMut(&Item)| each_child(&mut |child| f(&child.item));
        let run = line.run(&sums, &each, 0);
        let grow = if run.plan().bounded && !run.plan().shrinks {
            FlowGrow::solve(line, count, &each_child)
        } else {
            None
        };
        let mut trial = run;
        let mut used = line.gap.saturating_mul(count.saturating_sub(1));
        each_child(&mut |child| {
            let placed = trial.place(child);
            used = used
                .saturating_add(child.main_margin.0)
                .saturating_add(child.main_margin.1)
                .saturating_add(placed.main);
        });
        let overflow = used.saturating_sub(line.main);
        FlowRun {
            run,
            justify: if auto_slots > 0 && overflow == 0 {
                Justify::Start
            } else {
                line.justify
            },
            count,
            index: 0,
            weight: 0,
            allocated: 0,
            correction: 0,
            overflow: i64::from(overflow),
            grow,
            auto_slots,
            auto_slot: 0,
        }
    }

    /// Walks every line without handing out the children, leaving the cursor at the end. A grid has to see its children (the ones
    /// that lie over rows below take columns from the lines after), so it goes through them one by one.
    pub fn lines<K: Cells>(&self, kids: &K, avail: u32, grid: &Cols, cur: &mut Cursor<K::Id>) {
        self.lines_in(kids, avail, GridView::compact(grid), cur);
    }

    /// Walks every line using validated borrowed or compact column geometry.
    pub fn lines_in<K: Cells>(
        &self,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
        cur: &mut Cursor<K::Id>,
    ) {
        if view.cols.n > 0 {
            while self.next_in(kids, avail, view, cur).is_some() {}
        } else {
            while self.line(kids, avail, view, cur, None) {
                cur.left = 0;
            }
        }
    }

    /// The next child and where it goes, breaking lines at `avail` (a child wider than that has a line of its own) or, in a grid,
    /// when the columns are used up. `None` at the end. Nothing is allocated, so a layout walks the children once.
    pub fn next<K: Cells>(
        &self,
        kids: &K,
        avail: u32,
        grid: &Cols,
        cur: &mut Cursor<K::Id>,
    ) -> Option<Slot<K::Id>> {
        self.next_in(kids, avail, GridView::compact(grid), cur)
    }

    /// The next slot using resolved column widths. Keep `view`, `kids`, and
    /// this `Wrap` unchanged until the cursor has finished. Row-span tracking
    /// retains the existing 16-column limit; spans crossing it occupy one row.
    pub fn next_in<K: Cells>(
        &self,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
        cur: &mut Cursor<K::Id>,
    ) -> Option<Slot<K::Id>> {
        self.next_shared(kids, avail, view, cur, None)
    }

    fn next_shared<K: Cells>(
        &self,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
        cur: &mut Cursor<K::Id>,
        mut wide: Option<&mut WideSpans<'_, K::Id>>,
    ) -> Option<Slot<K::Id>> {
        let gap = self.gap;
        let cols = u32::from(view.cols.n);
        if cur.left == 0 && !self.line(kids, avail, view, cur, wide.as_deref_mut()) {
            return None;
        }
        let ci = cur.next?;
        let n = kids.cell(ci);
        let (x, w) = if cols > 0 {
            let span = n.span.clamp(1, cols);
            // The line was worked out with this same walk, so there is a place.
            let col = if self.dense {
                kids.placed(ci).map_or(cur.col, |(_, col)| col)
            } else {
                wide.as_ref()
                    .map_or_else(
                        || free_run(cur.col, span, cols, cur.spans.occ),
                        |s| s.first_fit(cur.col, span, cols),
                    )
                    .unwrap_or(cur.col)
            };
            if let Some(s) = wide {
                s.lie_over(col, span, n.rows, ci, cur.y, n.outer_h());
            } else {
                cur.spans
                    .lie_over(col, span, n.rows, ci, cur.y, n.outer_h());
            }
            cur.col = col.saturating_add(span);
            (
                view.widths.start(col, gap),
                view.widths.span(col, span, gap),
            )
        } else if cur.col & 2 != 0 {
            let line = Line {
                axis: Axis::Row,
                main: avail,
                cross: 0,
                gap,
                justify: Justify::Start,
                safe: false,
                scrolls: false,
            };
            let position = u64::from(cur.x) * 10_000 + u64::from(cur.col >> 3);
            let zero_fill = position == u64::from(avail) * 10_000 && {
                let (base, grows, _) = kids.flow_hint(ci, &n, &line);
                grows && base == 0
            };
            let basis = if zero_fill {
                0
            } else {
                kids.flow_fraction(ci, &n, &line)
                    .unwrap_or(u64::from(n.size.w) * 10_000)
            };
            let end = position
                .saturating_add(basis)
                .saturating_add(u64::from(n.margin[0]) * 10_000)
                .saturating_add(u64::from(n.margin[2]) * 10_000);
            let round = |value: u64| {
                ((value.saturating_add(5_000) / 10_000).min(u64::from(u32::MAX))) as u32
            };
            let start = round(position);
            let width = round(end).saturating_sub(start);
            let next = end
                .saturating_add(u64::from(gap) * 10_000)
                .min(u64::from(u32::MAX) * 10_000);
            cur.x = (next / 10_000) as u32;
            cur.col = (cur.col & 3) | (u32::from(zero_fill) << 2) | (((next % 10_000) as u32) << 3);
            (start, width)
        } else {
            (cur.x, n.outer_w())
        };
        let out = Slot {
            id: ci,
            x,
            y: cur.y,
            line_h: cur.line_h,
            w,
        };
        if cols > 0 || cur.col & 2 == 0 {
            cur.x = cur.x.saturating_add(w).saturating_add(gap);
        }
        cur.next = kids.after(ci);
        cur.left -= 1;
        Some(out)
    }

    /// The compact grid's minimum track width, including gaps, before flexible
    /// tracks receive space. Returns zero for a flow or an empty grid.
    ///
    /// Auto tracks keep their measured contributions while flexible tracks can
    /// shrink to zero. This uses the same placement and compact-track limits as
    /// `cols`; it is not an extended-template or complete CSS min-content solver.
    pub fn minimum_grid_width<K: Cells>(&self, kids: &K) -> u32 {
        // Fixed tracks and gaps are present even before the first child is inserted.
        let cols = self.cols(kids, 0, false, None);
        cols.span(0, cols.count(), self.gap)
    }

    /// The size of the flow or grid wrapped at `avail`: the widest line and the height of all lines. A grid is as wide as all
    /// its columns with the gaps between them, also the ones nothing is in when something is in another (as in CSS): else, placed at that width, its
    /// columns would be narrower than the ones it was measured with.
    pub fn size<K: Cells>(&self, kids: &K, avail: u32, natural: bool) -> Size {
        let grid = self.cols(kids, avail, natural, None);
        self.size_in(kids, avail, GridView::compact(&grid))
    }

    /// Measures with the same resolved track view used for slot placement.
    /// A nonempty grid includes all declared columns, even unused ones.
    pub fn size_in<K: Cells>(&self, kids: &K, avail: u32, view: GridView<'_>) -> Size {
        let mut cur = Cursor::new();
        self.lines_in(kids, avail, view, &mut cur);
        let size = cur.size();
        if view.cols.count() == 0 || !cur.started {
            return size;
        }
        Size::new(
            view.widths.span(0, view.cols.count(), self.gap),
            self.grid_height(view, size.h),
        )
    }

    fn grid_height(&self, view: GridView<'_>, used: u32) -> u32 {
        let explicit = view
            .rows
            .iter()
            .fold(0u32, |sum, &row| sum.saturating_add(row));
        let gaps = u32::try_from(view.rows.len().saturating_sub(1)).unwrap_or(u32::MAX);
        used.max(explicit.saturating_add(self.row_gap.saturating_mul(gaps)))
    }

    /// How far down each line of a wrapping flow is moved by `how` (its `align-content`): the room it has left under the lines
    /// in `height`, handed out as `how` says (for a grid, its rows). Nothing for lines packed at the start.
    pub fn shifts<K: Cells>(
        &self,
        kids: &K,
        (width, height): (u32, u32),
        grid: &Cols,
        how: Justify,
    ) -> LineShifts {
        self.shifts_in(kids, (width, height), GridView::compact(grid), how)
    }

    /// Computes line alignment using the same resolved tracks as measurement and placement.
    pub fn shifts_in<K: Cells>(
        &self,
        kids: &K,
        (width, height): (u32, u32),
        view: GridView<'_>,
        how: Justify,
    ) -> LineShifts {
        if how == Justify::Start {
            return LineShifts::NONE;
        }
        let mut cur = Cursor::new();
        self.lines_in(kids, width, view, &mut cur);
        LineShifts {
            how,
            free: height.saturating_sub(self.grid_height(view, cur.size().h)),
            lines: cur
                .row
                .max(u32::try_from(view.rows.len()).unwrap_or(u32::MAX)),
        }
    }
}

/// How wide a child of a grid is in its cell and how far from the start of the cell it begins. A child with a width of its own
/// (`sized`: fixed, or a percent) keeps it, and one without fills the cell, as in CSS. `place` (its `justify-self`, else the
/// grid's `justify-items`) changes that: `Start`, `Center` and `End` give any child its own width at that place in the cell.
/// `own` is the width the child asks for; `area` is the width of the cell with the margins of the child, and `margins` both of them.
#[must_use]
pub fn in_cell(place: SelfAlign, sized: bool, own: u32, area: u32, margins: u32) -> (u32, u32) {
    let cell = area.saturating_sub(margins);
    let width = match place {
        SelfAlign::Stretch | SelfAlign::Auto if !sized => cell,
        _ => own.min(cell),
    };
    let spare = cell - width;
    let dx = match place {
        SelfAlign::Center => spare / 2,
        SelfAlign::End => spare,
        _ => 0,
    };
    (width, dx)
}

/// Resolve an item's percentage height once its single-row grid area has a height. The intrinsic row measurement uses the
/// content size first; the resulting area is then definite, even when it is zero. Padding cannot be clipped by a bound.
#[must_use]
pub fn grid_percent_height(
    length: Length,
    area: u32,
    bounds: (u32, u32),
    padding: u32,
) -> Option<u32> {
    length
        .percent_of(area)
        .map(|height| height.min(bounds.1).max(bounds.0).max(padding))
}

/// Height and block-start offset of a single-row grid item. Block auto margins consume free space before alignment and
/// prevent content-sized items from stretching; the booleans are physical top and bottom. Overflow leaves auto margins zero.
#[inline]
#[must_use]
pub fn grid_block_with_auto(
    align: CrossAlign,
    fixed: Option<u32>,
    own: u32,
    area: u32,
    margins: u32,
    auto: (bool, bool),
) -> (u32, u32) {
    if !auto.0 && !auto.1 {
        return in_line(align, fixed, own, area, margins);
    }
    let (height, _) = in_line(CrossAlign::Start, fixed, own, area, margins);
    let free = area.saturating_sub(margins).saturating_sub(height);
    let offset = match auto {
        (true, true) => free / 2,
        (true, false) => free,
        (false, _) => 0,
    };
    (height, offset)
}

/// Final top of a spanning grid item provisionally placed at its area's top plus its fixed top margin. `bottom` is the
/// area's absolute bottom (including any constant row shift), `margin_bottom` its fixed bottom margin. Auto margins consume
/// only positive free space. The caller must pass the same visual translation for the provisional top and the bottom.
#[must_use]
pub fn grid_span_auto_top(
    top: i32,
    height: u32,
    bottom: i64,
    margin_bottom: u32,
    auto: (bool, bool),
) -> i32 {
    let free = bottom
        .saturating_sub(i64::from(top))
        .saturating_sub(i64::from(height))
        .saturating_sub(i64::from(margin_bottom))
        .max(0);
    let offset = match auto {
        (true, true) => free / 2,
        (true, false) => free,
        (false, _) => 0,
    };
    i64::from(top)
        .saturating_add(offset)
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// How tall a child is in its line and how far from the top of the line it begins. A child with a height of its own (`fixed`)
/// keeps it, a stretched one is as tall as the line, any other as tall as it asks for (`own`); `Center` and `End` move it down.
/// `line` is the height of the line and `margins` both margins of the child.
#[must_use]
pub fn in_line(
    align: CrossAlign,
    fixed: Option<u32>,
    own: u32,
    line: u32,
    margins: u32,
) -> (u32, u32) {
    let height = match (fixed, align) {
        (Some(f), _) => f,
        (None, CrossAlign::Stretch) => line.saturating_sub(margins),
        _ => own,
    };
    let spare = line.saturating_sub(height.saturating_add(margins));
    let dy = match align {
        CrossAlign::Start | CrossAlign::Stretch | CrossAlign::Baseline => 0,
        CrossAlign::Center => spare / 2,
        CrossAlign::End => spare,
    };
    (height, dy)
}

/// Assign flexible tracks in axis order, rounding each remaining share to the
/// nearest pixel. The iterator must cover every track counted in `weights`.
pub(crate) fn distribute_definite_fill<'a>(
    mut room: u32,
    mut weights: u32,
    tracks: impl Iterator<Item = (u32, &'a mut u32)>,
) -> u32 {
    for (weight, width) in tracks {
        let share = ((u64::from(room) * u64::from(weight) + u64::from(weights) / 2)
            .checked_div(u64::from(weights))
            .unwrap_or(0) as u32)
            .min(room);
        *width = share;
        room -= share;
        weights = weights.saturating_sub(weight);
    }
    room
}

// Kani is a separate verification tool, not a production or Cargo dependency.
#[allow(
    unexpected_cfgs,
    reason = "Kani supplies this cfg only to its verifier"
)]
#[cfg(kani)]
#[path = "kani_definite_fill.rs"]
mod kani_definite_fill;

#[cfg(test)]
mod tests {
    #[test]
    fn compact_first_fit_matches_previous_search_for_all_eight_bit_masks() {
        for cols in 1..=12u32 {
            for occ in 0..=255u16 {
                for col in 0..=cols {
                    for span in 1..=cols {
                        let expected = (col..=cols - span).find(|&at| {
                            (at..at + span).all(|k| {
                                k >= u32::from(super::Wrap::MAX_COLS) || occ & (1u16 << k) == 0
                            })
                        });
                        assert_eq!(super::free_run(col, span, cols, occ), expected);
                    }
                }
            }
        }
    }

    #[test]
    fn wide_occupancy_first_fit_crossing_and_wide_spans() {
        let mut storage = [91; 22];
        let mut rows = super::WideRowOccupancy::new(20, &mut storage).unwrap();
        assert_eq!(rows.first_fit(14, 4), Some(14));
        assert!(rows.reserve(14, 4, 3));
        assert!(rows.reserve(18, 2, 2));
        assert_eq!(rows.first_fit(13, 3), None);
        assert!(!rows.reserve(13, 3, 2));
        rows.begin_row();
        assert_eq!(rows.first_fit(13, 3), None);
        rows.begin_row();
        assert_eq!(rows.first_fit(18, 2), Some(18));
        assert_eq!(rows.first_fit(14, 4), None);
        rows.begin_row();
        assert_eq!(rows.first_fit(14, 6), Some(14));
        assert_eq!(&storage[20..], &[91, 91]);
    }

    #[test]
    fn wide_occupancy_short_reset_and_invalid_are_atomic() {
        let mut short = [7; 19];
        assert!(super::WideRowOccupancy::new(0, &mut short).is_none());
        assert!(super::WideRowOccupancy::new(20, &mut short).is_none());
        assert_eq!(short, [7; 19]);
        let mut storage = [7; 20];
        let mut rows = super::WideRowOccupancy::new(20, &mut storage).unwrap();
        assert!(!rows.reserve(19, 2, 2));
        assert!(!rows.reserve(0, 0, 2));
        assert!(!rows.reserve(0, 1, 0));
        assert!(rows.reserve(15, 2, 255));
        let mut before = [0; 20];
        before.copy_from_slice(rows.columns);
        assert!(!rows.reserve(16, 1, 1));
        assert_eq!(rows.columns, &before);
        for _ in 0..254 {
            rows.begin_row();
        }
        assert_eq!(rows.first_fit(15, 2), Some(17));
        rows.begin_row();
        assert_eq!(rows.first_fit(15, 2), Some(15));
        rows.reset();
        assert_eq!(rows.first_fit(0, 20), Some(0));
        assert!(rows.reserve(0, 20, 1));
        rows.begin_row();
        assert_eq!(rows.first_fit(0, 20), Some(0));
    }

    #[test]
    fn borrowed_track_geometry_uses_all_twelve_sized_columns() {
        use super::TrackGeometry;
        use crate::extended_grid::{Scratch, Track, size_axis};

        let tracks = [Track::Fraction { min: 0, weight: 1 }; 12];
        let mut widths = [0; 12];
        let mut scratch = [Scratch::default(); 12];
        let extent = size_axis(&tracks, 1202, 10, &mut widths, &mut scratch)
            .expect("twelve caller-owned tracks fit");
        let geometry = TrackGeometry::Borrowed(&widths);
        assert_eq!(widths, [91; 12]);
        assert_eq!(geometry.width(8), 91);
        assert_eq!(geometry.start(11, 10), 1111);
        assert_eq!(geometry.span(9, 3, 10), 293);
        assert_eq!(geometry.span(0, 12, 10), extent.occupied);
        assert_eq!(geometry.width(12), 0);
    }

    #[test]
    fn compact_track_geometry_preserves_width_start_span_semantics() {
        use super::{Cols, TrackGeometry};

        let tracked = Cols {
            n: 3,
            w: [2, 5, 9, 0, 0, 0, 0, 0],
            tracks: true,
            ..Cols::NONE
        };
        let uniform = Cols {
            n: 3,
            cell: 4,
            ..Cols::NONE
        };
        for (columns, widths) in [
            (&tracked, [2, 5, 9, 0, 0, 0, 0, 0, 0, 0]),
            (&uniform, [4; 10]),
        ] {
            for index in 0..10u32 {
                assert_eq!(columns.width(index), widths[index as usize]);
                let expected = (0..index).fold(0u32, |at, k| {
                    at.saturating_add(widths[k as usize]).saturating_add(3)
                });
                assert_eq!(columns.start(index, 3), expected);
                for count in 0..=10 - index {
                    let sum = (index..index + count)
                        .fold(0u32, |at, k| at.saturating_add(widths[k as usize]));
                    assert_eq!(
                        columns.span(index, count, 3),
                        sum.saturating_add(3 * count.saturating_sub(1))
                    );
                }
            }
        }
        let overflow = [u32::MAX, 1];
        let view = TrackGeometry::Borrowed(&overflow);
        assert_eq!(view.start(2, 1), u32::MAX);
        assert_eq!(view.span(0, 2, 1), u32::MAX);
        assert_eq!(view.span(u32::MAX, 1, 0), 0);
        assert_eq!(view.span(0, 0, u32::MAX), 0);
    }
    #[test]
    fn definite_fill_rounds_in_order_and_is_not_limited_to_eight_slots() {
        use super::distribute_definite_fill;

        let mut short = [0; 3];
        assert_eq!(
            distribute_definite_fill(2, 3, (1..=3).map(|_| 1).zip(&mut short)),
            0
        );
        assert_eq!(short, [1, 1, 0]);

        let mut long = [0; 12];
        assert_eq!(
            distribute_definite_fill(1092, 12, [1; 12].into_iter().zip(&mut long)),
            0
        );
        assert_eq!(long, [91; 12]);
    }
    use super::*;

    #[test]
    fn auto_track_stretch_rounds_cumulative_boundaries() {
        struct Fixture;
        impl Cells for Fixture {
            type Id = usize;
            fn first(&self) -> Option<usize> {
                Some(0)
            }
            fn after(&self, id: usize) -> Option<usize> {
                (id < 4).then_some(id + 1)
            }
            fn cell(&self, id: usize) -> Cell {
                let (width, height, margin, span) = [
                    (26, 49, [0, 0, 0, 0], 2),
                    (47, 57, [0, 0, 0, 0], 2),
                    (13, 59, [1, 4, 3, 2], 1),
                    (85, 63, [0, 0, 0, 0], 1),
                    (41, 38, [3, 4, 5, 3], 2),
                ][id];
                Cell {
                    size: Size::new(width, height),
                    margin,
                    span,
                    rows: 1,
                }
            }
            fn placed(&self, id: usize) -> Option<(u32, u32)> {
                Some([(0, 0), (0, 2), (0, 4), (1, 0), (1, 1)][id])
            }
        }
        let mut grid = Wrap::grid(5, 7);
        grid.dense = true;
        grid.tracks[..5].copy_from_slice(&[
            Track::AUTO,
            Track::AUTO,
            Track::AUTO,
            Track::fixed(37),
            Track::AUTO,
        ]);
        let columns = grid.cols(&Fixture, 620, false, None);
        assert_eq!(
            [
                columns.width(0),
                columns.width(1),
                columns.width(2),
                columns.width(3),
                columns.width(4)
            ],
            [188, 123, 124, 37, 120]
        );
        assert_eq!(columns.start(2, 7), 325);
        assert_eq!(columns.span(2, 2, 7), 168);
    }

    #[test]
    fn auto_track_stretch_spreads_small_remainders_and_preserves_fixed_tracks() {
        struct Empty;
        impl Cells for Empty {
            type Id = usize;
            fn first(&self) -> Option<usize> {
                None
            }
            fn after(&self, _: usize) -> Option<usize> {
                None
            }
            fn cell(&self, _: usize) -> Cell {
                unreachable!()
            }
        }
        let mut grid = Wrap::grid(4, 0);
        grid.tracks[..4].copy_from_slice(&[Track::AUTO, Track::fixed(3), Track::AUTO, Track::AUTO]);
        let result = grid.cols(&Empty, 5, false, None);
        assert_eq!(
            [
                result.width(0),
                result.width(1),
                result.width(2),
                result.width(3)
            ],
            [1, 3, 0, 1]
        );
        let no_room = grid.cols(&Empty, 2, false, None);
        assert_eq!(
            [
                no_room.width(0),
                no_room.width(1),
                no_room.width(2),
                no_room.width(3)
            ],
            [0, 3, 0, 0]
        );
        let large = grid.cols(&Empty, u32::MAX, false, None);
        assert_eq!(
            (0..4).map(|k| u64::from(large.width(k))).sum::<u64>(),
            u64::from(u32::MAX)
        );
    }

    #[test]
    fn grid_percent_height_honors_bounds_padding_and_saturation() {
        assert_eq!(
            grid_percent_height(Length::Percent(50), 40, (25, 30), 0),
            Some(25)
        );
        assert_eq!(
            grid_percent_height(Length::Percent(100), 40, (0, 30), 0),
            Some(30)
        );
        assert_eq!(
            grid_percent_height(Length::Percent(25), 40, (0, 12), 16),
            Some(16)
        );
        assert_eq!(
            grid_percent_height(Length::Percent(200), u32::MAX, (0, u32::MAX), 0),
            Some(u32::MAX)
        );
        assert_eq!(
            grid_percent_height(Length::Content, 40, (0, u32::MAX), 0),
            None
        );
    }

    #[test]
    fn overflowing_width_sum_does_not_fit_u32_max() {
        struct Pair;
        impl Cells for Pair {
            type Id = usize;
            fn first(&self) -> Option<usize> {
                Some(0)
            }
            fn after(&self, id: usize) -> Option<usize> {
                (id == 0).then_some(1)
            }
            fn cell(&self, _: usize) -> Cell {
                Cell::new(Size::new(0x8000_0000, 1))
            }
        }
        assert_eq!(Wrap::flow(1).size(&Pair, u32::MAX, false).h, 3);
    }

    #[test]
    fn overflowing_first_child_is_not_forgotten_before_zero_width_child() {
        struct Pair;
        impl Cells for Pair {
            type Id = usize;
            fn first(&self) -> Option<usize> {
                Some(0)
            }
            fn after(&self, id: usize) -> Option<usize> {
                (id == 0).then_some(1)
            }
            fn cell(&self, id: usize) -> Cell {
                let mut cell = Cell::new(Size::new(if id == 0 { u32::MAX } else { 0 }, 1));
                if id == 0 {
                    cell.margin[0] = 1;
                }
                cell
            }
        }
        assert_eq!(Wrap::flow(0).size(&Pair, u32::MAX, false).h, 2);
    }

    #[test]
    fn lay05_free_run_clear_one() {
        assert_eq!(free_run(0, 1, 1, 0), Some(0));
    }

    #[test]
    fn lay05_free_run_skips_occupied() {
        assert_eq!(free_run(0, 1, 2, 1), Some(1));
    }

    #[test]
    fn lay05_free_run_untracked_column() {
        assert_eq!(free_run(16, 1, 17, u16::MAX), Some(16));
    }

    #[test]
    fn lay05_spans_pending_empty() {
        let spans = Spans::<usize>::NEW;
        assert!(!spans.pending());
    }

    #[test]
    fn lay05_spans_pending_active() {
        let mut spans = Spans::<usize>::NEW;
        spans.lie_over(1, 1, 3, 42, 5, 15);
        assert!(spans.pending());
    }

    #[test]
    fn lay05_spans_pending_exhausted() {
        let mut spans = Spans::<usize>::NEW;
        spans.lie_over(1, 1, 2, 42, 5, 15);
        spans.begin_row();
        assert!(!spans.pending());
    }

    #[test]
    fn lay05_spans_begin_active() {
        let mut spans = Spans::<usize>::NEW;
        spans.lie_over(0, 1, 3, 42, 5, 15);
        spans.begin_row();
        assert_eq!(spans.occ, 1);
        assert_eq!(spans.over[0].left, 1);
        assert_eq!(spans.floor, 0);
        assert_eq!(spans.ended_n, 0);
    }

    #[test]
    fn lay05_spans_begin_gap() {
        let mut spans = Spans::<usize>::NEW;
        spans.lie_over(1, 1, 2, 42, 5, 15);
        spans.begin_row();
        assert_eq!(spans.occ, 2);
        assert_eq!(spans.over[0].left, 0);
        assert_eq!(spans.over[1].left, 0);
        assert_eq!(spans.ended_n, 1);
    }

    #[test]
    fn lay05_spans_begin_last() {
        let mut spans = Spans::<usize>::NEW;
        spans.lie_over(0, 1, 2, 42, 5, 15);
        spans.begin_row();
        assert_eq!(spans.occ, 1);
        assert_eq!(spans.over[0].left, 0);
        assert_eq!(spans.floor, 20);
        assert_eq!(spans.ended_n, 1);
        assert_eq!(spans.ended[0], (Some(42), 0));
    }

    fn lay05_growth_line() -> Line {
        Line {
            axis: Axis::Row,
            main: 100,
            cross: 10,
            gap: 0,
            justify: Justify::Start,
            safe: false,
            scrolls: false,
        }
    }

    fn lay05_growth_child(basis: u32) -> Child {
        Child {
            item: Item {
                fill: Some(1),
                basis,
                hi: 200,
                ..Item::default()
            },
            ..Child::default()
        }
    }

    #[test]
    fn lay05_growth_overfull() {
        let children = [lay05_growth_child(120)];
        assert!(
            FlowGrow::solve(&lay05_growth_line(), 1, &|f| children.iter().for_each(f)).is_none()
        );
    }

    #[test]
    fn lay05_growth_exact_fit() {
        let children = [lay05_growth_child(100)];
        let result =
            FlowGrow::solve(&lay05_growth_line(), 1, &|f| children.iter().for_each(f)).unwrap();
        assert_eq!((result.level, result.room, result.weights), (0, 0, 1));
    }

    #[test]
    fn lay05_growth_shared_room() {
        let children = [lay05_growth_child(0), lay05_growth_child(0)];
        let result =
            FlowGrow::solve(&lay05_growth_line(), 2, &|f| children.iter().for_each(f)).unwrap();
        assert_eq!(
            (result.level, result.room, result.weights),
            (50 * FlowGrow::SCALE, 100, 2)
        );
    }

    #[test]
    fn regression_fractional_growth_freezes_only_past_a_bound() {
        let at = FlowGrow {
            level: 3 * FlowGrow::SCALE,
            room: 0,
            weights: 1,
        };
        let lower = Item {
            fill: Some(1),
            basis: 22,
            lo: 25,
            hi: 50,
            ..Item::default()
        };
        let upper = Item {
            fill: Some(1),
            basis: 22,
            lo: 0,
            hi: 25,
            ..Item::default()
        };
        assert_eq!(at.frozen(&lower), None);
        assert_eq!(at.frozen(&upper), None);
        assert_eq!(
            FlowGrow {
                level: at.level - 1,
                ..at
            }
            .frozen(&lower),
            Some(25)
        );
        assert_eq!(
            FlowGrow {
                level: at.level + 1,
                ..at
            }
            .frozen(&upper),
            Some(25)
        );
    }

    #[test]
    fn a_child_is_as_tall_as_it_asks_or_as_its_line_and_sits_where_the_line_says() {
        assert_eq!(in_line(CrossAlign::Start, None, 10, 40, 4), (10, 0));
        assert_eq!(in_line(CrossAlign::Stretch, None, 10, 40, 4), (36, 0));
        assert_eq!(in_line(CrossAlign::Stretch, Some(12), 10, 40, 4), (12, 0));
        assert_eq!(in_line(CrossAlign::Center, None, 10, 40, 4), (10, 13));
        assert_eq!(in_line(CrossAlign::End, Some(50), 10, 40, 4), (50, 0));
        assert_eq!(in_line(CrossAlign::End, None, 10, 40, 4), (10, 26));
    }

    /// Children in an array, named by their index.
    struct Kids<'a>(&'a [Cell]);

    impl Cells for Kids<'_> {
        type Id = usize;
        fn first(&self) -> Option<usize> {
            (!self.0.is_empty()).then_some(0)
        }
        fn after(&self, id: usize) -> Option<usize> {
            (id + 1 < self.0.len()).then_some(id + 1)
        }
        fn cell(&self, id: usize) -> Cell {
            self.0[id]
        }
    }

    #[test]
    fn wide_cursor_matches_compact_and_retains_implicit_row_floor() {
        let mut cells = [cell(1, 4); 30];
        cells[3].span = 2;
        cells[3].rows = 2;
        cells[3].size.h = 30;
        cells[8].rows = 3;
        cells[8].size.h = 21;
        let kids = Kids(&cells);
        let wrap = Wrap::grid(12, 0);
        let grid = wrap.cols(&kids, 120, false, None);
        let widths = [10; 12];
        let view = GridView::borrowed(&grid, &widths).unwrap();
        let mut slots = [super::WideSpanSlot::EMPTY; 12];
        let mut ended = [None; 12];
        let mut wide = super::WideCursor::new(12, &mut slots, &mut ended).unwrap();
        let mut compact = Cursor::new();
        let mut bottoms = [0; 2];
        loop {
            let a = wrap.next_in(&kids, 120, view, &mut compact);
            let b = wide.next(&wrap, &kids, 120, view);
            assert_eq!(a, b);
            loop {
                let a = compact.take_ended();
                let b = wide.take_ended();
                assert_eq!(a, b);
                match a {
                    Some((3, y)) => bottoms[0] = y,
                    Some((8, y)) => bottoms[1] = y,
                    None => break,
                    _ => (),
                }
            }
            if a.is_none() {
                break;
            }
        }
        assert_eq!(bottoms, [30, 34]);
        assert_eq!(wide.cursor.size(), compact.size());
    }

    #[test]
    fn wide_cursor_reports_all_255_simultaneous_endings_after_empty_row() {
        let mut cells = [cell(1, 1); 255];
        for cell in &mut cells {
            cell.rows = 2;
        }
        let kids = Kids(&cells);
        let wrap = Wrap::grid(255, 0);
        let grid = wrap.cols(&kids, 255, false, None);
        let widths = [1; 255];
        let rows = [10, 10];
        let view = GridView::borrowed(&grid, &widths).unwrap().with_rows(&rows);
        let mut slots = [super::WideSpanSlot::EMPTY; 255];
        let mut ended = [None; 255];
        let mut cur = super::WideCursor::new(255, &mut slots, &mut ended).unwrap();
        for id in 0..255 {
            assert_eq!(cur.next(&wrap, &kids, 255, view).unwrap().id, id);
            assert_eq!(cur.take_ended(), None);
        }
        assert_eq!(cur.next(&wrap, &kids, 255, view), None);
        for id in (0..255).rev() {
            assert_eq!(cur.take_ended(), Some((id, 20)));
        }
        assert_eq!(cur.take_ended(), None);
    }

    #[test]
    fn borrowed_cursor_uses_twelve_widths_and_preflights_short_slices() {
        let cells = [cell(1, 10); 12];
        let kids = Kids(&cells);
        let wrap = Wrap::grid(12, 2);
        let grid = wrap.cols(&kids, 100, false, None);
        let widths = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let mut cur = Cursor::new();
        assert_eq!(
            GridView::borrowed(&grid, &widths[..11]).unwrap_err(),
            GridViewError::ShortWidths
        );
        assert_eq!(
            GridView::borrowed(&Cols::NONE, &widths).unwrap_err(),
            GridViewError::NotGrid
        );
        assert_eq!(cur.lines(), 0);
        let view = GridView::borrowed(&grid, &widths).unwrap();
        for (i, &width) in widths.iter().enumerate() {
            let slot = wrap.next_in(&kids, 100, view, &mut cur).unwrap();
            assert_eq!(slot.id, i);
            assert_eq!(slot.x, widths[..i].iter().sum::<u32>() + 2 * i as u32);
            assert_eq!(slot.w, width);
            assert_eq!(slot.y, 0);
        }
        assert!(wrap.next_in(&kids, 100, view, &mut cur).is_none());
        assert_eq!(cur.size(), Size::new(100, 10));
        let partial = Kids(&cells[..2]);
        assert_eq!(wrap.size_in(&partial, 100, view), Size::new(100, 10));
        assert_eq!(wrap.size_in(&Kids(&[]), 100, view), Size::new(0, 0));
    }

    #[test]
    fn borrowed_grid_measures_and_places_independent_explicit_rows() {
        let cells = [cell(10, 12); 4];
        let kids = Kids(&cells);
        let wrap = Wrap::grid(1, 8);
        let grid = wrap.cols(&kids, 100, false, None);
        let view = GridView::borrowed(&grid, &[100])
            .unwrap()
            .with_rows(&[40, 180, 64]);
        assert_eq!(view.explicit_row_span(0, 3, 8), Some(300));
        assert_eq!(view.explicit_row_span(1, 2, 8), Some(252));
        assert_eq!(view.explicit_row_span(2, 2, 8), None);
        assert_eq!(
            wrap.size_in(&Kids(&cells[..1]), 100, view),
            Size::new(100, 300)
        );
        assert_eq!(wrap.size_in(&kids, 100, view), Size::new(100, 320));
        let shifts = wrap.shifts_in(&Kids(&cells[..1]), (100, 350), view, Justify::End);
        assert_eq!((shifts.free, shifts.lines), (50, 3));
        let mut cur = Cursor::new();
        for (y, line_h) in [(0, 40), (48, 180), (236, 64), (308, 12)] {
            let slot = wrap.next_in(&kids, 100, view, &mut cur).unwrap();
            assert_eq!((slot.y, slot.line_h), (y, line_h));
        }
        assert!(wrap.next_in(&kids, 100, view, &mut cur).is_none());
    }

    #[test]
    fn borrowed_cursor_retains_sixteen_column_row_span_boundary() {
        let mut cells = [cell(1, 10); 36];
        cells[15].rows = 2;
        cells[15].size.h = 20;
        cells[16].rows = 2;
        let kids = Kids(&cells);
        let wrap = Wrap::grid(18, 1);
        let grid = wrap.cols(&kids, 500, false, None);
        let widths = [10; 18];
        let view = GridView::borrowed(&grid, &widths).unwrap();
        let mut cursor = Cursor::new();
        for i in 0..18 {
            let slot = wrap.next_in(&kids, 500, view, &mut cursor).unwrap();
            assert_eq!((slot.id, slot.x, slot.y), (i, i as u32 * 11, 0));
            if i == 15 {
                assert!(cursor.tracked_grid_span());
            }
            if i == 16 {
                assert!(!cursor.tracked_grid_span());
            }
        }
        for i in 18..33 {
            let slot = wrap.next_in(&kids, 500, view, &mut cursor).unwrap();
            assert_eq!((slot.id, slot.x, slot.y), (i, (i as u32 - 18) * 11, 11));
        }
        let slot = wrap.next_in(&kids, 500, view, &mut cursor).unwrap();
        assert_eq!((slot.id, slot.x, slot.y), (33, 176, 11));
    }

    #[test]
    fn borrowed_cursor_matches_compact_with_row_spans_and_line_measurement() {
        let mut cells = [cell(3, 10); 10];
        cells[0].rows = 2;
        cells[0].size.h = 20;
        cells[1].span = 2;
        let kids = Kids(&cells);
        let wrap = Wrap::grid(3, 2);
        let grid = wrap.cols(&kids, 100, false, None);
        let widths = [grid.width(0), grid.width(1), grid.width(2)];
        let view = GridView::borrowed(&grid, &widths).unwrap();
        let (mut original, mut borrowed) = (Cursor::new(), Cursor::new());
        loop {
            let a = wrap.next(&kids, 100, &grid, &mut original);
            let b = wrap.next_in(&kids, 100, view, &mut borrowed);
            assert_eq!(a, b);
            assert_eq!(original.take_ended(), borrowed.take_ended());
            if a.is_none() {
                break;
            }
        }
        let mut all = Cursor::new();
        wrap.lines_in(&kids, 100, view, &mut all);
        assert_eq!(all.size(), original.size());
        assert_eq!(all.lines(), original.lines());
    }

    #[test]
    fn lay05_line_empty() {
        let mut cur = Cursor::new();
        assert!(!Wrap::flow(0).line(
            &Kids(&[]),
            100,
            GridView::compact(&Cols::NONE),
            &mut cur,
            None
        ));
        assert_eq!(cur.row, 0);
    }

    #[test]
    fn lay05_line_pair() {
        let cells = [cell(30, 10), cell(30, 20)];
        let mut cur = Cursor::new();
        assert!(Wrap::flow(0).line(
            &Kids(&cells),
            100,
            GridView::compact(&Cols::NONE),
            &mut cur,
            None
        ));
        assert_eq!(
            (
                cur.left, cur.next, cur.after, cur.widest, cur.line_h, cur.row
            ),
            (2, Some(0), None, 60, 20, 1)
        );
    }

    #[test]
    fn lay05_line_oversize() {
        let cells = [cell(120, 10)];
        let mut cur = Cursor::new();
        assert!(Wrap::flow(0).line(
            &Kids(&cells),
            100,
            GridView::compact(&Cols::NONE),
            &mut cur,
            None
        ));
        assert_eq!((cur.left, cur.next, cur.widest), (1, Some(0), 120));
    }

    #[test]
    fn lay05_line_pending_without_children() {
        let wrap = Wrap::grid(2, 0);
        let kids = Kids(&[]);
        let grid = wrap.cols(&kids, 100, false, None);
        let mut cur = Cursor::new();
        cur.spans.lie_over(0, 1, 2, 42, 0, 10);
        assert!(!wrap.line(&kids, 100, GridView::compact(&grid), &mut cur, None));
        assert_eq!(
            (cur.row, cur.spans.over[0].left, cur.spans.ended_n),
            (1, 0, 1)
        );
    }

    #[test]
    fn lay05_line_grid_pending_with_child() {
        let cells = [cell(10, 5)];
        let kids = Kids(&cells);
        let wrap = Wrap::grid(2, 0);
        let grid = wrap.cols(&kids, 100, false, None);
        let mut cur = Cursor::new();
        cur.spans.lie_over(0, 1, 2, 42, 0, 10);
        assert!(wrap.line(&kids, 100, GridView::compact(&grid), &mut cur, None));
        assert_eq!(
            (
                cur.left,
                cur.spans.over[0].left,
                cur.spans.occ,
                cur.spans.ended_n
            ),
            (1, 0, 1, 1)
        );
    }

    #[test]
    fn regression_column_cells_swap_dimensions_margins_and_line_axis() {
        let cells = [Cell {
            size: Size::new(20, 40),
            margin: [3, 2, 4, 1],
            span: 1,
            rows: 1,
        }];
        let kids = Kids(&cells);
        let columns = ColumnCells::new(&kids, None);
        let cell = columns.cell(0);
        assert_eq!(cell.size, Size::new(40, 20));
        assert_eq!(
            ColumnCells::new(&kids, Some(100)).cell(0).size,
            Size::new(40, 20)
        );
        assert_eq!(cell.margin, [2, 3, 1, 4]);
        let line = Line {
            axis: Axis::Row,
            main: 100,
            cross: 20,
            gap: 0,
            justify: Justify::Start,
            safe: false,
            scrolls: false,
        };
        let child = columns.flow_child(0, &cell, &line);
        assert_eq!(child.item.natural, 40);
        assert_eq!(child.main_margin, (2, 1));
        assert_eq!(columns.flow_hint(0, &cell, &line), (40, false, false));
    }

    #[test]
    fn distributed_span_row_recovery_rejects_ambiguous_coordinates() {
        let fixed = Cols {
            row_h: Some(40),
            ..Cols::NONE
        };
        assert_eq!(fixed.fixed_row_end(0, 10), Some(40));
        assert_eq!(fixed.fixed_row_end(1, 10), Some(90));
        assert_eq!(fixed.fixed_row_end(7, 10), Some(390));
        assert_eq!(fixed.fixed_row_at_end(390, 10), Some(7));
        assert_eq!(fixed.fixed_row_at_end(391, 10), None);
        assert_eq!(fixed.fixed_row_at_end(u32::MAX, 10), None);
        assert_eq!(fixed.fixed_row_end(u32::MAX, 10), None);
        let zero = Cols {
            row_h: Some(0),
            ..Cols::NONE
        };
        assert_eq!(zero.fixed_row_end(2, 0), None);
        assert_eq!(zero.fixed_row_at_end(0, 0), None);
        assert_eq!(zero.fixed_row_end(2, 10), Some(20));
        assert_eq!(zero.fixed_row_at_end(20, 10), Some(2));
        let header = Cols {
            row_h: Some(40),
            head: Some(10),
            ..Cols::NONE
        };
        assert_eq!(header.fixed_row_end(1, 10), None);
        assert_eq!(header.fixed_row_at_end(60, 10), None);
        assert_eq!(Cols::NONE.fixed_row_end(0, 10), None);
        let shifts = LineShifts {
            how: Justify::SpaceBetween,
            free: 20,
            lines: 2,
        };
        assert!(shifts.span_start_safe(&fixed, 0, 2, 10));
        assert_eq!(shifts.span_end_shift(&fixed, 90, 10), Some(20));
        assert!(!shifts.span_start_safe(&header, 0, 2, 10));
        assert_eq!(shifts.span_end_shift(&header, 90, 10), None);
    }

    #[test]
    fn grid_span_auto_top_uses_bottom_and_fixed_margin_without_wrapping() {
        assert_eq!(grid_span_auto_top(5, 10, 95, 7, (true, false)), 78);
        assert_eq!(grid_span_auto_top(5, 10, 95, 7, (true, true)), 41);
        assert_eq!(grid_span_auto_top(5, 100, 95, 0, (true, false)), 5);
        assert_eq!(grid_span_auto_top(-20, 10, 70, 0, (true, false)), 60);
        assert_eq!(
            grid_span_auto_top(0, 0, i64::MAX, 0, (true, false)),
            i32::MAX
        );
        assert_eq!(grid_span_auto_top(0, 0, i64::MIN, 0, (true, false)), 0);
    }

    fn cell(w: u32, h: u32) -> Cell {
        Cell::new(Size::new(w, h))
    }

    struct ReviewMixed(u32);
    impl Cells for ReviewMixed {
        type Id = u8;
        fn first(&self) -> Option<u8> {
            Some(0)
        }
        fn after(&self, id: u8) -> Option<u8> {
            (id < 3).then_some(id + 1)
        }
        fn cell(&self, id: u8) -> Cell {
            cell(20, if id == 2 { 20 } else { 0 })
        }
        fn column_height(&self, id: u8, natural: u32, room: u32) -> u32 {
            if id < 2 {
                Length::Percent(50).percent_of(room).unwrap()
            } else {
                natural
            }
        }
        fn column_height_fraction(&self, id: u8, room: u32) -> Option<u64> {
            if id < 2 {
                column_height_fraction(Length::Percent(50), room, (0, u32::MAX), 0)
            } else {
                None
            }
        }
        fn flow_child(&self, id: u8, cell: &Cell, _: &Line) -> Child {
            Child {
                item: Item {
                    natural: cell.size.w,
                    hi: u32::MAX,
                    fill: (id == 2).then_some(1),
                    basis: if id == 2 { self.0 } else { 0 },
                    ..Item::default()
                },
                ..Child::default()
            }
        }
    }
    #[test]
    fn review_later_flex_child_does_not_change_fully_occupied_rigid_column() {
        let kids = ColumnCells::new(&ReviewMixed(0), None).with_height(Some(101));
        let wrap = Wrap::flow(0);
        let grid = wrap.cols(&kids, 101, false, None);
        let mut cur = Cursor::new();
        let a = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert!(!cur.zero_fill());
        let b = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert!(!cur.zero_fill());
        assert_eq!((a.x, a.y, a.w, b.x, b.y, b.w), (0, 0, 51, 51, 0, 50));
        let c = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert_eq!((c.x, c.y, c.w), (101, 0, 0));
        assert!(cur.zero_fill());
        let fixed_zero = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert_eq!((fixed_zero.x, fixed_zero.y, fixed_zero.w), (101, 0, 0));
        assert!(!cur.zero_fill());
    }

    #[test]
    fn zero_fill_signal_is_false_for_every_grid_slot() {
        let cells = [cell(10, 10); 16];
        let kids = Kids(&cells);
        let wrap = Wrap::grid(16, 0);
        let grid = wrap.cols(&kids, 160, false, None);
        let mut cur = Cursor::new();
        assert!(!cur.zero_fill());
        for i in 0..16 {
            let slot = wrap.next(&kids, 160, &grid, &mut cur).unwrap();
            assert_eq!(slot.id, i);
            assert!(!cur.zero_fill(), "grid slot {i}");
        }
        assert!(wrap.next(&kids, 160, &grid, &mut cur).is_none());
        assert!(!cur.zero_fill());
    }

    #[test]
    fn regression_nonfitting_grow_basis_preserves_previous_fractional_line() {
        let kids = ColumnCells::new(&ReviewMixed(20), None).with_height(Some(101));
        let wrap = Wrap::flow(0);
        let grid = wrap.cols(&kids, 101, false, None);
        let mut cur = Cursor::new();
        let a = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        let b = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert_eq!((a.x, a.y, a.w, b.x, b.y, b.w), (0, 0, 51, 51, 0, 50));
        let c = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert_eq!((c.x, c.y, c.w), (0, 20, 20));
        assert!(cur.flexible());
    }

    struct ReviewCalls(core::cell::Cell<u32>);
    impl Cells for ReviewCalls {
        type Id = u8;
        fn first(&self) -> Option<u8> {
            Some(0)
        }
        fn after(&self, id: u8) -> Option<u8> {
            (id < 19).then_some(id + 1)
        }
        fn cell(&self, _: u8) -> Cell {
            cell(20, 10)
        }
        fn flow_child(&self, _: u8, cell: &Cell, _: &Line) -> Child {
            self.0.set(self.0.get() + 1);
            Child {
                item: Item {
                    natural: cell.size.w,
                    hi: u32::MAX,
                    ..Item::default()
                },
                ..Child::default()
            }
        }
    }
    #[test]
    fn review_fixed_columns_extra_flow_child_calls() {
        let count = |fractional| {
            let raw = ReviewCalls(core::cell::Cell::new(0));
            let kids = ColumnCells::new(&raw, None)
                .with_height(Some(1000))
                .with_fractional(fractional);
            let wrap = Wrap::flow(0);
            let cols = wrap.cols(&kids, 1000, false, None);
            let mut cursor = Cursor::new();
            while wrap.next(&kids, 1000, &cols, &mut cursor).is_some() {}
            raw.0.get()
        };
        assert_eq!((count(false), count(true)), (20, 20));
    }

    struct PercentColumns;

    impl Cells for PercentColumns {
        type Id = u8;
        fn first(&self) -> Option<u8> {
            Some(0)
        }
        fn after(&self, id: u8) -> Option<u8> {
            (id == 0).then_some(1)
        }
        fn cell(&self, _: u8) -> Cell {
            cell(20, 0)
        }
        fn column_height(&self, _: u8, _: u32, room: u32) -> u32 {
            Length::Percent(50).percent_of(room).unwrap()
        }
        fn column_height_fraction(&self, _: u8, room: u32) -> Option<u64> {
            column_height_fraction(Length::Percent(50), room, (0, u32::MAX), 0)
        }
    }

    #[test]
    fn fractional_column_height_respects_bounds_padding_and_overflow() {
        assert_eq!(
            column_height_fraction(Length::Percent(50), 101, (0, u32::MAX), 0),
            Some(505_000)
        );
        assert_eq!(
            column_height_fraction(Length::PercentBasisPoints(5000), 101, (0, u32::MAX), 0),
            Some(505_000)
        );
        assert_eq!(
            column_height_fraction(Length::Percent(50), 101, (52, 200), 0),
            Some(520_000)
        );
        assert_eq!(
            column_height_fraction(Length::Percent(50), 101, (0, 50), 0),
            Some(500_000)
        );
        assert_eq!(
            column_height_fraction(Length::Percent(50), 101, (0, 200), 60),
            Some(600_000)
        );
        assert_eq!(
            column_height_fraction(Length::Fixed(50), 101, (0, 200), 0),
            None
        );
        assert_eq!(
            column_height_fraction(Length::Percent(255), u32::MAX, (0, u32::MAX), 0),
            Some(u64::from(u32::MAX) * 10_000)
        );
    }

    #[test]
    fn fractional_column_halves_with_gap_really_wrap() {
        let kids = ColumnCells::new(&PercentColumns, None).with_height(Some(101));
        let wrap = Wrap::flow(1);
        let grid = wrap.cols(&kids, 101, false, None);
        let mut cur = Cursor::new();
        let a = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        let b = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert_eq!((a.x, a.y, a.w), (0, 0, 51));
        assert_eq!((b.x, b.y, b.w), (0, 21, 51));
    }

    struct PercentColumnsWithGrow;
    impl Cells for PercentColumnsWithGrow {
        type Id = u8;
        fn first(&self) -> Option<u8> {
            Some(0)
        }
        fn after(&self, id: u8) -> Option<u8> {
            (id == 0).then_some(1)
        }
        fn cell(&self, _: u8) -> Cell {
            cell(20, 0)
        }
        fn column_height(&self, _: u8, _: u32, room: u32) -> u32 {
            Length::Percent(50).percent_of(room).unwrap()
        }
        fn column_height_fraction(&self, _: u8, room: u32) -> Option<u64> {
            column_height_fraction(Length::Percent(50), room, (0, u32::MAX), 0)
        }
        fn flow_child(&self, id: u8, cell: &Cell, _: &Line) -> Child {
            Child {
                item: Item {
                    natural: cell.size.w,
                    hi: u32::MAX,
                    fill: (id == 1).then_some(1),
                    ..Item::default()
                },
                ..Child::default()
            }
        }
    }

    #[test]
    fn fractional_column_falls_back_when_a_child_can_grow() {
        let kids = ColumnCells::new(&PercentColumnsWithGrow, None).with_height(Some(101));
        let wrap = Wrap::flow(0);
        let grid = wrap.cols(&kids, 101, false, None);
        let mut cur = Cursor::new();
        let first = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        let second = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert_eq!((first.x, first.y, first.w), (0, 0, 51));
        assert_eq!((second.x, second.y, second.w), (51, 0, 51));
        assert!(cur.flexible());
    }

    #[test]
    fn regression_column_percent_halves_share_odd_height() {
        let kids = ColumnCells::new(&PercentColumns, None).with_height(Some(101));
        let wrap = Wrap::flow(0);
        let grid = wrap.cols(&kids, 101, false, None);
        let mut cur = Cursor::new();
        let a = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        let b = wrap.next(&kids, 101, &grid, &mut cur).unwrap();
        assert_eq!((a.x, a.y, a.w), (0, 0, 51));
        assert_eq!((b.x, b.y, b.w), (51, 0, 50));
    }

    struct FlexKids<'a>(&'a [Child]);

    impl Cells for FlexKids<'_> {
        type Id = usize;
        fn first(&self) -> Option<usize> {
            (!self.0.is_empty()).then_some(0)
        }
        fn after(&self, id: usize) -> Option<usize> {
            (id + 1 < self.0.len()).then_some(id + 1)
        }
        fn cell(&self, id: usize) -> Cell {
            let child = self.0[id];
            Cell {
                size: Size::new(child.item.natural, 10),
                margin: [child.main_margin.0, 0, child.main_margin.1, 0],
                span: 1,
                rows: 1,
            }
        }
        fn flow_child(&self, id: usize, _: &Cell, _: &Line) -> Child {
            self.0[id]
        }
    }

    #[test]
    fn regression_column_flow_hint_detects_each_flex_cause() {
        let fixed = Child {
            item: Item {
                natural: 10,
                hi: u32::MAX,
                ..Item::default()
            },
            ..Child::default()
        };
        let mut bounded = fixed;
        bounded.item.lo = 20;
        let mut grow = fixed;
        grow.item.fill = Some(1);
        let mut auto_start = fixed;
        auto_start.auto_main.0 = true;
        let mut auto_end = fixed;
        auto_end.auto_main.1 = true;
        let mut shrink = fixed;
        shrink.item.shrink = 1;
        let values = [fixed, bounded, grow, auto_start, auto_end, shrink];
        let kids = FlexKids(&values);
        let columns = ColumnCells::new(&kids, None);
        let line = Line {
            axis: Axis::Row,
            main: 100,
            cross: 20,
            gap: 0,
            justify: Justify::Start,
            safe: false,
            scrolls: false,
        };
        let cell = Cell::new(Size::new(10, 10));
        for (i, expected) in [
            (0, (10, false, false)),
            (1, (20, true, false)),
            (2, (0, true, false)),
            (3, (10, true, false)),
            (4, (10, true, false)),
            (5, (10, false, true)),
        ] {
            assert_eq!(columns.flow_hint(i, &cell, &line), expected);
        }
    }

    #[test]
    fn regression_flow_marks_only_lines_that_need_flex_work() {
        let fixed = |width| Child {
            item: Item {
                natural: width,
                hi: u32::MAX,
                ..Item::default()
            },
            ..Child::default()
        };
        let mut grow = fixed(0);
        grow.item.fill = Some(1);
        grow.item.basis = 30;
        let mut shrink = fixed(120);
        shrink.item.shrink = 1;
        let mut auto = fixed(20);
        auto.auto_main = (true, false);
        let children = [fixed(80), grow, shrink, auto];
        let kids = FlexKids(&children);
        let wrap = Wrap::flow(0);
        let mut cur = Cursor::new();
        let grid = wrap.cols(&kids, 100, false, None);
        for (id, flexible) in [(0, false), (1, true), (2, true), (3, true)] {
            assert_eq!(
                wrap.next(&kids, 100, &grid, &mut cur).map(|s| s.id),
                Some(id)
            );
            assert_eq!(cur.flexible(), flexible, "child {id}");
        }
        let mut bounded = fixed(20);
        bounded.item.lo = 40;
        bounded.main_bounds = (40, u32::MAX);
        let children = [bounded];
        let kids = FlexKids(&children);
        let mut cur = Cursor::new();
        assert!(wrap.next(&kids, 100, &grid, &mut cur).is_some());
        assert!(
            cur.flexible(),
            "a base clamped differently from its measured width needs the solver"
        );
    }

    #[test]
    fn regression_flow_run_keeps_default_cell_margins_and_overflow_auto_margins() {
        let mut one = cell(20, 10);
        one.margin = [3, 0, 4, 0];
        let cells = [one];
        let kids = Kids(&cells);
        let line = Line {
            axis: Axis::Row,
            main: 100,
            cross: 10,
            gap: 0,
            justify: Justify::End,
            safe: false,
            scrolls: false,
        };
        let mut run = Wrap::flow(0).flow_run(&kids, 0, 1, &line);
        assert_eq!(run.place(&kids.flow_child(0, &one, &line)).at, 76);

        let child = Child {
            item: Item {
                natural: 140,
                hi: u32::MAX,
                ..Item::default()
            },
            auto_main: (true, false),
            ..Child::default()
        };
        let children = [child];
        let kids = FlexKids(&children);
        let line = Line {
            justify: Justify::Center,
            ..line
        };
        let mut run = Wrap::flow(0).flow_run(&kids, 0, 1, &line);
        assert_eq!(run.place(&child).at, -20);

        let mut a = Child {
            item: Item {
                natural: 20,
                hi: u32::MAX,
                ..Item::default()
            },
            ..Child::default()
        };
        a.auto_main = (false, true);
        let mut b = a;
        b.auto_main = (true, false);
        let children = [a, b];
        let kids = FlexKids(&children);
        let mut run = Wrap::flow(0).flow_run(&kids, 0, 2, &line);
        assert_eq!((run.place(&a).at, run.place(&b).at), (0, 80));
    }

    #[test]
    fn regression_fractional_growth_rejects_an_overfull_base_but_accepts_an_exact_fit() {
        let line = Line {
            axis: Axis::Row,
            main: 100,
            cross: 10,
            gap: 0,
            justify: Justify::Start,
            safe: false,
            scrolls: false,
        };
        let child = |basis| Child {
            item: Item {
                fill: Some(1),
                basis,
                hi: 200,
                ..Item::default()
            },
            ..Child::default()
        };
        let over = [child(120)];
        let exact = [child(100)];
        assert!(FlowGrow::solve(&line, 1, &|f| over.iter().for_each(f)).is_none());
        assert!(FlowGrow::solve(&line, 1, &|f| exact.iter().for_each(f)).is_some());
    }

    #[test]
    fn regression_all_bounded_growing_items_leave_no_fractional_shares() {
        let children = [
            Child {
                item: Item {
                    fill: Some(1),
                    hi: 10,
                    ..Item::default()
                },
                ..Child::default()
            },
            Child {
                item: Item {
                    fill: Some(1),
                    hi: 20,
                    ..Item::default()
                },
                ..Child::default()
            },
        ];
        let line = Line {
            axis: Axis::Row,
            main: 100,
            cross: 10,
            gap: 0,
            justify: Justify::Start,
            safe: false,
            scrolls: false,
        };
        let each = |f: &mut dyn FnMut(&Child)| children.iter().for_each(f);
        assert!(FlowGrow::solve(&line, 2, &each).is_none());
    }

    #[test]
    fn regression_flow_does_not_regrow_a_fill_frozen_while_shrinking() {
        let child = |basis, lo| Child {
            item: Item {
                fill: Some(1),
                basis,
                shrink: 1,
                lo,
                hi: u32::MAX,
                ..Item::default()
            },
            main_bounds: (lo, u32::MAX),
            ..Child::default()
        };
        let children = [child(50, 40), child(100, 0)];
        let kids = FlexKids(&children);
        let line = Line {
            axis: Axis::Row,
            main: 100,
            cross: 10,
            gap: 0,
            justify: Justify::Start,
            safe: false,
            scrolls: false,
        };
        let mut run = Wrap::flow(0).flow_run(&kids, 0, 2, &line);
        let a = run.place(&children[0]);
        let b = run.place(&children[1]);
        assert_eq!((a.at, a.main, b.at, b.main), (0, 40, 40, 60));
    }

    #[test]
    fn regression_flow_shares_an_overfull_line_by_shrink_weight() {
        let child = |width| Child {
            item: Item {
                natural: width,
                shrink: 1,
                hi: u32::MAX,
                ..Item::default()
            },
            ..Child::default()
        };
        let children = [child(60), child(90)];
        let kids = FlexKids(&children);
        let line = Line {
            axis: Axis::Row,
            main: 100,
            cross: 10,
            gap: 0,
            justify: Justify::Start,
            safe: false,
            scrolls: false,
        };
        let mut run = Wrap::flow(0).flow_run(&kids, 0, 2, &line);
        let first = run.place(&children[0]);
        let second = run.place(&children[1]);
        assert_eq!(
            (first.at, first.main, second.at, second.main),
            (0, 40, 40, 60)
        );
        let mut children = children;
        children[1].item.shrink = 2;
        let kids = FlexKids(&children);
        let mut run = Wrap::flow(0).flow_run(&kids, 0, 2, &line);
        let first = run.place(&children[0]);
        let second = run.place(&children[1]);
        assert_eq!(
            (first.at, first.main, second.at, second.main),
            (0, 47, 47, 53)
        );
    }

    /// Every child with its place: `(x, y, line height, width)`.
    fn walk(
        wrap: &Wrap,
        kids: &[Cell],
        avail: u32,
        avail_h: Option<u32>,
    ) -> [(u32, u32, u32, u32); 8] {
        let kids = Kids(kids);
        let grid = wrap.cols(&kids, avail, false, avail_h);
        let mut cur = Cursor::new();
        let mut out = [(0, 0, 0, 0); 8];
        while let Some(s) = wrap.next(&kids, avail, &grid, &mut cur) {
            out[s.id] = (s.x, s.y, s.line_h, s.w);
        }
        out
    }

    #[test]
    fn definite_equal_grid_tracks_preserve_rounded_boundaries_and_spans() {
        let kids = Kids(&[]);
        for cols in 2u8..=8 {
            for gap in [0u32, 3, 10] {
                for width in [0u32, 11, 79, 137, 200, u32::MAX] {
                    let grid = Wrap::grid(cols, gap).cols(&kids, width, false, None);
                    let shared = width.saturating_sub(gap * (u32::from(cols) - 1));
                    let boundary = |i: u32| {
                        ((u64::from(shared) * u64::from(i) + u64::from(cols) / 2) / u64::from(cols))
                            as u32
                    };
                    for i in 0..u32::from(cols) {
                        assert_eq!(grid.start(i, gap), boundary(i).saturating_add(gap * i));
                        assert_eq!(grid.width(i), boundary(i + 1) - boundary(i));
                        assert_eq!(
                            grid.span(i, u32::from(cols) - i, gap),
                            (shared - boundary(i)).saturating_add(gap * (u32::from(cols) - i - 1))
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn caller_owned_equal_widths_cover_wide_grids_without_changing_compact_state() {
        let kids = Kids(&[]);
        for cols in [1u8, 2, 3, 8, 9, 12, 16, 17, 255] {
            for gap in [0u32, 3, 10, u32::MAX] {
                for avail in [0u32, 79, 137, 200, u32::MAX] {
                    let wrap = Wrap::grid(cols, gap);
                    let compact = wrap.cols(&kids, avail, false, None);
                    let mut widths = [0xfeed_beef; 256];
                    wrap.equal_columns_into(avail, &mut widths).unwrap();
                    let count = u32::from(cols);
                    let shared = avail.saturating_sub(gap.saturating_mul(count - 1));
                    let (whole, rem) = (shared / count, shared % count);
                    let reference = |i: u32| whole * i + (rem * i + count / 2) / count;
                    let view = GridView::borrowed(&compact, &widths).unwrap();
                    for i in 0..count {
                        assert_eq!(view.widths.width(i), reference(i + 1) - reference(i));
                        assert_eq!(
                            view.widths.start(i, gap),
                            reference(i).saturating_add(i.saturating_mul(gap))
                        );
                        assert_eq!(
                            view.widths.span(i, count - i, gap),
                            (shared - reference(i))
                                .saturating_add(gap.saturating_mul(count - i - 1))
                        );
                    }
                    assert!(
                        widths[usize::from(cols)..]
                            .iter()
                            .all(|w| *w == 0xfeed_beef)
                    );
                    // Compact calls retain their existing policy; supported
                    // inline tracks agree with the explicit view.
                    if cols > 8 {
                        assert_eq!(compact.width(0), shared / count);
                    } else {
                        for i in 0..count {
                            assert_eq!(compact.width(i), widths[i as usize]);
                        }
                    }
                }
            }
        }
        #[cfg(target_pointer_width = "64")]
        assert_eq!(core::mem::size_of::<Cols>(), 80);
        assert_eq!(core::mem::size_of::<crate::Track>(), 2);
    }

    #[test]
    fn equal_widths_match_reference_for_every_u8_column_count() {
        let mut widths = [u32::MAX; 255];
        for cols in 1u8..=u8::MAX {
            for gap in [0u32, 7] {
                for avail in [0u32, 79, u32::MAX] {
                    let n = u32::from(cols);
                    let shared = avail.saturating_sub(gap.saturating_mul(n - 1));
                    let (whole, rem) = (shared / n, shared % n);
                    let at = |i: u32| whole * i + (rem * i + n / 2) / n;
                    Wrap::grid(cols, gap)
                        .equal_columns_into(avail, &mut widths)
                        .unwrap();
                    for i in 0..n {
                        assert_eq!(widths[i as usize], at(i + 1) - at(i));
                    }
                }
            }
        }
    }

    #[test]
    fn equal_widths_validate_before_any_output_and_preserve_intrinsic_geometry() {
        let mut output = [0xa5a5_a5a5; 16];
        let unchanged = output;
        assert_eq!(
            Wrap::flow(0).equal_columns_into(79, &mut output),
            Err(EqualColumnsError::NotGrid)
        );
        assert_eq!(output, unchanged);
        let mut unequal = Wrap::grid(12, 0);
        unequal.tracks[0] = Track::fixed(3);
        assert_eq!(
            unequal.equal_columns_into(79, &mut output),
            Err(EqualColumnsError::NotEqual)
        );
        assert_eq!(output, unchanged);
        assert_eq!(
            Wrap::grid(12, 0).equal_columns_into(79, &mut output[..11]),
            Err(EqualColumnsError::ShortWidths)
        );
        assert_eq!(output, unchanged);
        let kids = Kids(&[cell(7, 10)]);
        let natural = Wrap::grid(12, 0).cols(&kids, 79, true, None);
        assert_eq!(natural.width(0), 6);
        assert_eq!(natural.width(11), 6);
    }

    #[test]
    fn borrowed_equal_widths_drive_grid_measurement_and_slot_spans() {
        let mut cells = [cell(1, 10); 12];
        cells[8].span = 3;
        let kids = Kids(&cells);
        let wrap = Wrap::grid(12, 0);
        let cols = wrap.cols(&kids, 79, false, None);
        let mut widths = [0; 12];
        wrap.equal_columns_into(79, &mut widths).unwrap();
        let view = GridView::borrowed(&cols, &widths).unwrap();
        assert_eq!(wrap.size_in(&kids, 79, view).w, 79);
        let mut cursor = Cursor::new();
        let mut slots = [None; 12];
        while let Some(slot) = wrap.next_in(&kids, 79, view, &mut cursor) {
            slots[slot.id] = Some((slot.x, slot.y, slot.w));
        }
        assert_eq!(slots[7], Some((46, 0, 7)));
        assert_eq!(slots[8], Some((53, 0, 19)));
        assert_eq!(slots[9], Some((72, 0, 7)));
        assert_eq!(slots[10], Some((0, 10, 7)));
    }

    #[test]
    fn wider_equal_grids_keep_exact_divisible_track_geometry() {
        let kids = Kids(&[]);
        for cols in [9u8, 12, 16, 255] {
            let width = u32::from(cols) * 7;
            let grid = Wrap::grid(cols, 0).cols(&kids, width, false, None);
            for i in 0..u32::from(cols) {
                assert_eq!(grid.start(i, 0), i * 7);
                assert_eq!(grid.width(i), 7);
            }
            assert_eq!(grid.span(0, u32::from(cols), 0), width);
        }
    }

    #[test]
    fn a_flow_breaks_where_the_next_child_does_not_fit_and_a_line_is_as_tall_as_its_tallest() {
        let kids = [cell(40, 10), cell(40, 30), cell(40, 10), cell(200, 5)];
        let wrap = Wrap::flow(10);
        let p = walk(&wrap, &kids, 100, None);
        assert_eq!(p[0], (0, 0, 30, 40));
        assert_eq!(p[1], (50, 0, 30, 40));
        // The third does not fit after the gap; the fourth is wider than the flow and has a line of its own.
        assert_eq!(p[2], (0, 40, 10, 40));
        assert_eq!(p[3], (0, 60, 5, 200));
        assert_eq!(wrap.size(&Kids(&kids), 100, false), Size::new(200, 65));
    }

    #[test]
    fn a_clamp_stops_a_flow_after_its_lines_and_names_the_children_left_out() {
        let kids = [
            cell(40, 10),
            cell(40, 10),
            cell(40, 10),
            cell(40, 10),
            cell(40, 10),
        ];
        let all = Wrap::flow(10);
        let one = Wrap {
            max_lines: 1,
            ..all
        };
        let k = Kids(&kids);
        // 100 wide: two to a line, three lines.
        assert_eq!(all.size(&k, 100, false), Size::new(90, 50));
        assert_eq!(one.size(&k, 100, false), Size::new(90, 10));
        let mut lines = Cursor::new();
        all.lines(&k, 100, &Cols::NONE, &mut lines);
        assert_eq!(lines.lines(), 3);
        let mut cur = Cursor::new();
        let grid = one.cols(&k, 100, false, None);
        let mut placed = 0;
        while one.next(&k, 100, &grid, &mut cur).is_some() {
            placed += 1;
        }
        assert_eq!((placed, cur.left_out()), (2, Some(2)));
        // Nothing is left out when the lines are all shown, and a grid ignores the clamp.
        let mut cur = Cursor::new();
        while all.next(&k, 100, &grid, &mut cur).is_some() {}
        assert_eq!(cur.left_out(), None);
        let g = Wrap {
            max_lines: 1,
            ..Wrap::grid(2, 10)
        };
        assert_eq!(
            g.size(&k, 100, false),
            Wrap::grid(2, 10).size(&k, 100, false)
        );
    }

    #[test]
    fn a_margin_counts_in_what_a_child_takes() {
        let wide = Cell {
            margin: [6; 4],
            ..cell(40, 10)
        };
        // 52 + 10 + 40 = 102 does not fit 100.
        let p = walk(&Wrap::flow(10), &[wide, cell(40, 10)], 100, None);
        assert_eq!((p[1].0, p[1].1), (0, 32));
    }

    #[test]
    fn equal_columns_share_the_width_and_a_row_is_as_tall_as_its_tallest_cell() {
        let kids = [cell(1, 10), cell(1, 25), cell(1, 5), cell(1, 8)];
        let p = walk(&Wrap::grid(3, 10), &kids, 320, None);
        assert_eq!(p[0], (0, 0, 25, 100));
        assert_eq!(p[2], (220, 0, 25, 100));
        assert_eq!(p[3], (0, 35, 8, 100));
    }

    #[test]
    fn tracks_are_fixed_as_wide_as_their_cells_or_share_what_is_left() {
        let wrap = Wrap {
            tracks: {
                let mut t = [Track::AUTO; 8];
                t[0] = Track::fixed(50);
                t[2] = Track::fill(1);
                t[3] = Track::fill(3);
                t
            },
            ..Wrap::grid(4, 0)
        };
        let kids = [cell(9, 9), cell(70, 9), cell(9, 9), cell(9, 9)];
        let p = walk(&wrap, &kids, 320, None);
        assert_eq!([p[0].3, p[1].3, p[2].3, p[3].3], [50, 70, 50, 150]);
        assert_eq!([p[0].0, p[1].0, p[2].0, p[3].0], [0, 50, 120, 170]);
    }

    /// It was as wide as the widest row of children, so one child in three columns gave a grid one column wide, and that
    /// placed at its own width had columns a third of the child.
    #[test]
    fn regression_a_grid_is_as_wide_as_all_its_columns_also_the_ones_with_nothing_in_them() {
        let kids = [cell(124, 10)];
        let wrap = Wrap::grid(3, 5);
        let natural = wrap.size(&Kids(&kids), u32::MAX, true);
        assert_eq!(natural, Size::new(3 * 124 + 2 * 5, 10));
        // And placed at that width its columns are the ones it was measured with.
        assert_eq!(wrap.size(&Kids(&kids), natural.w, false), natural);
        assert_eq!(walk(&wrap, &kids, natural.w, None)[0].3, 124);
        // With tracks too: the fixed one counts though nothing is in it.
        let tracks = Wrap {
            tracks: {
                let mut t = [Track::AUTO; 8];
                t[1] = Track::fixed(50);
                t
            },
            ..Wrap::grid(2, 5)
        };
        assert_eq!(tracks.size(&Kids(&kids), u32::MAX, true).w, 124 + 5 + 50);
        // One with nothing in it has no size.
        assert_eq!(wrap.size(&Kids(&[]), u32::MAX, true), Size::new(0, 0));
    }

    #[test]
    fn a_child_over_columns_and_rows_keeps_its_place_and_the_others_go_around_it() {
        let big = Cell {
            span: 2,
            rows: 2,
            ..cell(1, 50)
        };
        let kids = [big, cell(1, 10), cell(1, 10), cell(1, 10)];
        let wrap = Wrap::grid(3, 0);
        let p = walk(&wrap, &kids, 300, None);
        assert_eq!(p[0], (0, 0, 10, 200));
        assert_eq!((p[1].0, p[1].1), (200, 0));
        // The second row has only the third column free; it reaches down to the bottom of the big child.
        assert_eq!(p[2], (200, 10, 40, 100));
        assert_eq!((p[3].0, p[3].1), (0, 50));
        // The walk reports the big child when its last row is known.
        let kids = Kids(&kids);
        let grid = wrap.cols(&kids, 300, false, None);
        let mut cur = Cursor::new();
        let mut ended = None;
        while wrap.next(&kids, 300, &grid, &mut cur).is_some() {
            if let Some(e) = cur.take_ended() {
                ended = Some(e);
            }
        }
        assert_eq!(ended, Some((0, 50)));
    }

    #[test]
    fn regression_row_span_past_eight_columns_does_not_overlap() {
        let mut kids = [cell(1, 10); 20];
        kids[8].rows = 2;
        let kids = Kids(&kids);
        let wrap = Wrap::grid(10, 0);
        let grid = wrap.cols(&kids, 100, false, None);
        let mut cur = Cursor::new();
        let mut slots = [(0, 0); 20];
        while let Some(s) = wrap.next(&kids, 100, &grid, &mut cur) {
            slots[s.id] = (s.x, s.y);
        }
        assert_eq!(slots[8], (80, 0));
        assert_eq!(slots[18], (90, 10));
        assert_eq!(slots[19], (0, 20));
    }

    #[test]
    fn cursor_is_at_most_twice_the_original_64_bit_host_budget() {
        // A1's 16-column cursor on a 64-bit host; do not grow it to track more columns.
        let small = core::mem::size_of::<Cursor<u16>>();
        let native = core::mem::size_of::<Cursor<usize>>();
        assert!(small <= 432, "Cursor<u16> is {small} bytes, budget 432");
        assert!(native <= 968, "Cursor<usize> is {native} bytes, budget 968");
    }

    #[test]
    fn row_spans_cover_16_columns() {
        let mut cells = [cell(1, 10); 32];
        for c in &mut cells[..16] {
            c.rows = 2;
        }
        let kids = Kids(&cells);
        for wrap in [
            Wrap::grid(16, 0),
            Wrap {
                cols: 16,
                ..Wrap::flow(0)
            },
        ] {
            let grid = wrap.cols(&kids, 16, false, None);
            assert_eq!(grid.count(), 16);
            let mut cur = Cursor::new();
            for i in 0..16 {
                let s = wrap.next(&kids, 16, &grid, &mut cur).unwrap();
                assert_eq!((s.id, s.x, s.y), (i, i as u32, 0));
            }
            let first = wrap.next(&kids, 16, &grid, &mut cur).unwrap();
            assert_eq!((first.id, first.x, first.y), (16, 0, 10));
            let mut seen = [false; 16];
            while let Some((id, bottom)) = cur.take_ended() {
                assert_eq!(bottom, 10);
                seen[id] = true;
            }
            assert!(seen.into_iter().all(|v| v));
            for i in 17..32 {
                let s = wrap.next(&kids, 16, &grid, &mut cur).unwrap();
                assert_eq!((s.id, s.x, s.y), (i, (i - 16) as u32, 10));
            }
            let mut last = (0, 0);
            wrap.each(&kids, |_, col, _, row| last = (col, row));
            assert_eq!(last, (15, 2));
        }
    }

    #[test]
    fn regression_row_span_boundary_and_crossing_affect_height_and_row_count() {
        // A span must fit entirely inside the tracked columns, not just start there.
        for (start, width, tracked) in [
            (15, 1, true),
            (16, 1, false),
            (17, 1, false),
            (15, 2, false),
        ] {
            let mut cells = [cell(10, 10); 40];
            cells[start].span = width;
            cells[start].rows = 2;
            let kids = Kids(&cells);
            let wrap = Wrap::grid(20, 0);
            let mut visited = [(0, 0, 0, 0); 40];
            let mut index = 0;
            wrap.each(&kids, |n, col, span, row| {
                visited[index] = (col, span, row, n.rows);
                index += 1;
            });
            assert_eq!(
                visited[start],
                (start as u32, width, 0, if tracked { 2 } else { 1 })
            );
            let grid = wrap.cols(&kids, 200, false, None);
            let mut cur = Cursor::new();
            let mut slots = [None; 40];
            while let Some(slot) = wrap.next(&kids, 200, &grid, &mut cur) {
                slots[slot.id] = Some(slot);
            }
            assert_eq!(slots[start].unwrap().x, start as u32 * 10);
            assert_eq!(slots[start].unwrap().line_h, 10);
            for i in 0..slots.len() {
                for b in &slots[i + 1..] {
                    let a = slots[i].unwrap();
                    let b = b.unwrap();
                    let h = if a.id == start && tracked { 20 } else { 10 };
                    assert!(
                        a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + h <= b.y || b.y + 10 <= a.y
                    );
                }
            }
        }
        // Even when it is the only child in its last row, an untracked span does not add a row.
        let mut cells = [cell(10, 10); 17];
        cells[16].rows = 4;
        let wrap = Wrap {
            rows: TrackSize::Fill(1),
            own_height: true,
            ..Wrap::grid(20, 0)
        };
        assert_eq!(wrap.row_count(&Kids(&cells)), 1);
        assert_eq!(
            wrap.cols(&Kids(&cells), 200, false, Some(40)).share,
            Some((40, 1))
        );
        assert_eq!(wrap.size(&Kids(&cells), 200, false).h, 10);
    }

    #[test]
    fn regression_row_height_uses_effective_span_at_boundary() {
        for (start, width, tracked) in [
            (15, 1, true),
            (16, 1, false),
            (17, 1, false),
            (15, 2, false),
        ] {
            let mut cells = [cell(10, 0); 20];
            cells[start] = Cell {
                span: width,
                rows: 2,
                ..cell(10, 10)
            };
            let kids = Kids(&cells);
            let wrap = Wrap::grid(20, 0);
            let grid = wrap.cols(&kids, 200, false, None);
            let slot = wrap.next(&kids, 200, &grid, &mut Cursor::new()).unwrap();
            assert_eq!(
                slot.line_h,
                if tracked { 0 } else { 10 },
                "start {start}, width {width}"
            );
        }
    }

    #[test]
    fn regression_dense_each_uses_effective_span_at_boundary() {
        struct Placed {
            col: u32,
            width: u32,
        }
        impl Cells for Placed {
            type Id = ();
            fn first(&self) -> Option<()> {
                Some(())
            }
            fn after(&self, _: ()) -> Option<()> {
                None
            }
            fn cell(&self, _: ()) -> Cell {
                Cell {
                    span: self.width,
                    rows: 3,
                    ..cell(10, 10)
                }
            }
            fn placed(&self, _: ()) -> Option<(u32, u32)> {
                Some((0, self.col))
            }
        }
        let wrap = Wrap {
            dense: true,
            ..Wrap::grid(20, 0)
        };
        for (col, width, rows) in [(15, 1, 3), (16, 1, 1), (17, 1, 1), (15, 2, 1)] {
            let kids = Placed { col, width };
            wrap.each(&kids, |n, c, s, row| {
                assert_eq!((n.rows, c, s, row), (rows, col, width, 0))
            });
            assert_eq!(wrap.row_count(&kids), rows);
        }
    }

    #[test]
    fn regression_full_u8_column_range_and_struct_literal() {
        let cells = [cell(1, 1); 255];
        let kids = Kids(&cells);
        for wrap in [
            Wrap::grid(255, 0),
            Wrap {
                cols: 255,
                ..Wrap::flow(0)
            },
        ] {
            let grid = wrap.cols(&kids, 255, false, None);
            assert_eq!(grid.count(), 255);
            let mut cur = Cursor::new();
            for i in 0..255 {
                let slot = wrap.next(&kids, 255, &grid, &mut cur).unwrap();
                assert_eq!((slot.x, slot.y), (i, 0));
            }
        }
    }

    #[test]
    fn only_a_spanning_childs_leading_column_reports_its_end() {
        let mut spans = Spans::<usize>::NEW;
        spans.lie_over(0, 3, 2, 42, 0, 10);
        spans.begin_row();
        assert_eq!(spans.ended_n, 1);
        assert_eq!(spans.ended[0].0, Some(42));
        // If a caller does not drain reported ends, there is no write beyond the fixed queue.
        spans.ended_n = 16;
        spans.lie_over(0, 1, 2, 7, 0, 10);
        spans.begin_row();
        assert_eq!(spans.ended_n, 16);
    }

    #[test]
    fn a_flow_does_not_consume_grid_span_state() {
        let cells = [cell(1, 10)];
        let kids = Kids(&cells);
        let mut cur = Cursor::new();
        cur.spans.lie_over(0, 1, 2, 0, 0, 10);
        cur.spans.ended[0] = (Some(0), 0);
        cur.spans.ended_n = 1;
        assert!(Wrap::flow(0).line(&kids, 100, GridView::compact(&Cols::NONE), &mut cur, None));
        assert_eq!(cur.spans.over[0].left, 1);
        assert_eq!(cur.spans.ended_n, 1);
        assert_eq!(cur.spans.ended[0].1, 0);
    }

    #[test]
    fn row_span_reaches_the_last_bitmap_bit() {
        let mut cells = [cell(1, 10); 31];
        cells[14].span = 2;
        cells[14].rows = 2;
        let kids = Kids(&cells);
        let wrap = Wrap::grid(16, 0);
        let mut found = (0, 0);
        wrap.each(&kids, |_, col, _, row| found = (col, row));
        assert_eq!(found, (1, 2));
        let grid = wrap.cols(&kids, 16, false, None);
        let mut cur = Cursor::new();
        let mut slot = None;
        while let Some(s) = wrap.next(&kids, 16, &grid, &mut cur) {
            slot = Some(s);
        }
        assert_eq!((slot.unwrap().x, slot.unwrap().y), (1, 20));
    }

    #[test]
    fn rows_are_fixed_or_share_the_height_and_a_first_row_is_its_own() {
        let kids = [cell(1, 10), cell(1, 10), cell(1, 10)];
        let fixed = Wrap {
            rows: TrackSize::Fixed(40),
            ..Wrap::grid(1, 0)
        };
        let p = walk(&fixed, &kids, 100, None);
        assert_eq!([p[0].1, p[1].1, p[2].1], [0, 40, 80]);
        let shared = Wrap {
            rows: TrackSize::Fill(1),
            first_row: TrackSize::Fixed(20),
            own_height: true,
            ..Wrap::grid(1, 0)
        };
        // 20 for the head, and 101 shared by two rows: 50 and 51, adding up exactly.
        let p = walk(&shared, &kids, 100, Some(121));
        assert_eq!([p[0].2, p[1].2, p[2].2], [20, 50, 51]);
    }

    #[test]
    fn grid_lines_report_the_width_used_by_their_cells() {
        let cells = [cell(1, 10)];
        let kids = Kids(&cells);
        let wrap = Wrap::grid(3, 0);
        let grid = wrap.cols(&kids, 300, false, None);
        let mut cur = Cursor::new();
        wrap.lines(&kids, 300, &grid, &mut cur);
        assert_eq!(cur.size(), Size::new(100, 10));
    }

    #[test]
    fn flow_lines_measure_without_reading_every_child_twice() {
        struct Counting<'a> {
            kids: &'a [Cell],
            reads: core::cell::Cell<u32>,
        }
        impl Cells for Counting<'_> {
            type Id = usize;
            fn first(&self) -> Option<usize> {
                Some(0)
            }
            fn after(&self, id: usize) -> Option<usize> {
                (id + 1 < self.kids.len()).then_some(id + 1)
            }
            fn cell(&self, id: usize) -> Cell {
                self.reads.set(self.reads.get() + 1);
                self.kids[id]
            }
        }
        let cells = [cell(10, 10); 3];
        let kids = Counting {
            kids: &cells,
            reads: core::cell::Cell::new(0),
        };
        let mut cur = Cursor::new();
        Wrap::flow(0).lines(&kids, 100, &Cols::NONE, &mut cur);
        assert_eq!(kids.reads.get(), 3);
    }

    #[test]
    fn auto_and_fill_rows_only_share_an_owned_height() {
        let cells = [cell(1, 10), cell(1, 10)];
        for rows in [TrackSize::Auto, TrackSize::Fill(1)] {
            let natural = Wrap {
                rows,
                own_height: false,
                ..Wrap::grid(1, 0)
            };
            let owned = Wrap {
                own_height: true,
                ..natural
            };
            assert_eq!(walk(&natural, &cells, 100, Some(100))[0].2, 10);
            assert_eq!(walk(&owned, &cells, 100, Some(100))[0].2, 50);
        }
    }

    /// Natural equal tracks must be wide enough for a spanning child's outer width,
    /// with internal gaps counted once. All expectations are integer arithmetic.
    #[test]
    fn regression_natural_equal_tracks_round_spans_up() {
        for (columns, span, gap, width, track, grid_width) in [
            (2, 2, 0, 5, 3, 6),
            (3, 3, 0, 1, 1, 3),
            (3, 2, 1, 6, 3, 11),
            (2, 2, 0, 4, 2, 4),
            (2, 2, 2, 1, 0, 2),
        ] {
            let wrap = Wrap::grid(columns, gap);
            let child = Cell {
                span,
                ..cell(width, 10)
            };
            let cells = [child];
            let kids = Kids(&cells);
            let cols = wrap.cols(&kids, 100, true, None);
            assert_eq!(
                cols.width(0),
                track,
                "{columns} cols, span {span}, gap {gap}, width {width}"
            );
            assert_eq!(cols.span(0, u32::from(columns), gap), grid_width);
            assert_eq!(wrap.size(&kids, 100, true).w, grid_width);
            assert!(cols.span(0, span, gap) >= width);
        }
        // Physical margins contribute to the width required by the spanned tracks.
        let wrap = Wrap::grid(2, 0);
        let with_margin = Cell {
            span: 2,
            margin: [1, 0, 2, 0],
            ..cell(4, 10)
        };
        assert_eq!(
            wrap.cols(&Kids(&[with_margin]), 100, true, None).width(0),
            4
        );
        // A definite smaller constraint still caps every track; the fix must not overflow it.
        let child = Cell {
            span: 2,
            ..cell(5, 10)
        };
        let cells = [child];
        let kids = Kids(&cells);
        assert_eq!(wrap.cols(&kids, 4, true, None).width(0), 2);
        // An unrepresentable total is bounded without overflow or division by zero.
        let child = Cell {
            span: 2,
            ..cell(u32::MAX, 10)
        };
        let cols = wrap.cols(&Kids(&[child]), u32::MAX, true, None);
        assert_eq!(cols.width(0), u32::MAX / 2);
    }

    #[test]
    fn regression_intrinsic_auto_minmax_and_fill_separate_items() {
        let mut tracks = [Track::AUTO; 8];
        tracks[..3].copy_from_slice(&[
            Track::AUTO,
            Track::minmax(20, 100).unwrap(),
            Track::fill(1),
        ]);
        let wrap = Wrap {
            tracks,
            ..Wrap::grid(3, 0)
        };
        let cells = [cell(80, 10), cell(0, 10), cell(10, 10)];
        let cols = wrap.cols(&Kids(&cells), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [80, 100, 10]);
        let cols = wrap.cols(&Kids(&cells), 110, false, None);
        assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [80, 30, 0]);

        // The growth limit follows the bounded track in any position; gaps do
        // not become part of the track and an empty flexible track stays zero.
        for i in 0..3 {
            let mut tracks = [Track::AUTO; 8];
            tracks[..3].copy_from_slice(&[Track::AUTO, Track::AUTO, Track::fill(1)]);
            tracks.swap(i, 1);
            tracks[i] = Track::minmax(20, 100).unwrap();
            let wrap = Wrap {
                tracks,
                ..Wrap::grid(3, 5)
            };
            let cols = wrap.cols(&Kids(&[]), 1000, true, None);
            assert_eq!(cols.width(i as u32), 100);
            assert_eq!((0..3).map(|k| cols.width(k)).sum::<u32>(), 100);
        }
        // Spanning items are deliberately excluded until their intrinsic
        // contribution to auto and flex tracks has an independent oracle.
        let spanning = [
            Cell {
                span: 2,
                ..cell(150, 10)
            },
            cell(10, 10),
        ];
        let cols = wrap.cols(&Kids(&spanning), 1000, true, None);
        assert_eq!(cols.width(1), 20);
        // Multiple separate flexible tracks use the maximal fraction.
        let mut tracks = [Track::AUTO; 8];
        tracks[..4].copy_from_slice(&[
            Track::AUTO,
            Track::minmax(20, 100).unwrap(),
            Track::fill(1),
            Track::fill(2),
        ]);
        let multiple = Wrap {
            tracks,
            ..Wrap::grid(4, 0)
        };
        let cols = multiple.cols(&Kids(&[]), 1000, true, None);
        assert_eq!(cols.width(1), 100);
        let cells = [cell(80, 10), cell(0, 10), cell(10, 10), cell(30, 10)];
        let cols = multiple.cols(&Kids(&cells), 1000, true, None);
        assert_eq!(
            [cols.width(0), cols.width(1), cols.width(2), cols.width(3)],
            [80, 100, 15, 30]
        );
        // A different item sets the common fraction; gaps do not enter a
        // single-track contribution and remain outside the track widths.
        let with_gap = Wrap { gap: 7, ..multiple };
        let other = [cell(80, 10), cell(0, 10), cell(20, 10), cell(10, 10)];
        let cols = with_gap.cols(&Kids(&other), 5, true, None);
        assert_eq!(
            [cols.width(0), cols.width(1), cols.width(2), cols.width(3)],
            [80, 100, 20, 40]
        );
        let huge = [cell(0, 10), cell(0, 10), cell(u32::MAX, 10), cell(0, 10)];
        let cols = multiple.cols(&Kids(&huge), u32::MAX, true, None);
        assert_eq!(cols.width(2), u32::MAX);
        assert_eq!(cols.width(3), u32::MAX);
        let definite = multiple.cols(&Kids(&cells), 110, false, None);
        assert_eq!(
            [
                definite.width(0),
                definite.width(1),
                definite.width(2),
                definite.width(3)
            ],
            [80, 30, 0, 0]
        );
        // A span crossing minmax and flex remains on the general path.
        let spanning = [
            cell(0, 10),
            Cell {
                span: 2,
                ..cell(150, 10)
            },
            cell(10, 10),
        ];
        let cols = multiple.cols(&Kids(&spanning), 1000, true, None);
        assert_eq!(cols.width(1), 20);
    }

    #[test]
    fn regression_intrinsic_auto_with_span_only_over_flex_tracks() {
        let mut tracks = [Track::AUTO; 8];
        tracks[..4].copy_from_slice(&[
            Track::AUTO,
            Track::minmax(20, 100).unwrap(),
            Track::fill(1),
            Track::fill(2),
        ]);
        let wrap = Wrap {
            tracks,
            ..Wrap::grid(4, 0)
        };
        let span = |width| Cell {
            span: 2,
            ..cell(width, 10)
        };
        let cells = [cell(80, 10), cell(0, 10), span(90)];
        let widths = |wrap: &Wrap, cells: &[Cell], natural, avail| {
            let cols = wrap.cols(&Kids(cells), avail, natural, None);
            [cols.width(0), cols.width(1), cols.width(2), cols.width(3)]
        };
        // Auto contributes 80, the bounded track maximizes to 100, and the
        // 90-wide span over weights 1:2 requires fraction 30.
        assert_eq!(widths(&wrap, &cells, true, 1000), [80, 100, 30, 60]);
        assert_eq!(
            widths(&wrap, &[cell(80, 10), cell(0, 10), span(91)], true, 1000),
            [80, 100, 30, 61]
        );
        assert_eq!(
            widths(
                &wrap,
                &[cell(0, 10), cell(0, 10), span(u32::MAX)],
                true,
                u32::MAX
            ),
            [0, 100, 1_431_655_765, 2_863_311_530]
        );
        let gap_wrap = Wrap { gap: 6, ..wrap };
        let mut with_margin = span(86);
        with_margin.margin = [5, 0, 5, 0];
        assert_eq!(
            widths(
                &gap_wrap,
                &[cell(80, 10), cell(0, 10), with_margin],
                true,
                1000
            ),
            [80, 100, 30, 60]
        );
        // Individual flex contributions may dominate a later spanning item.
        let competing = [
            cell(80, 10),
            cell(0, 10),
            cell(40, 10),
            cell(0, 10),
            cell(0, 10),
            cell(0, 10),
            span(90),
        ];
        assert_eq!(widths(&wrap, &competing, true, 1000), [80, 100, 40, 80]);
        // A span crossing the bounded track and flex remains on the existing
        // general path. Definite-basis sizing also remains unchanged.
        let unsupported = [
            cell(0, 10),
            Cell {
                span: 2,
                ..cell(150, 10)
            },
            cell(10, 10),
        ];
        assert_eq!(widths(&wrap, &unsupported, true, 1000)[1], 20);
        assert_eq!(widths(&wrap, &cells, false, 110), [80, 30, 0, 0]);
    }

    #[test]
    fn regression_intrinsic_auto_minmax_span_with_separate_flex_items() {
        let mut tracks = [Track::AUTO; 8];
        tracks[..4].copy_from_slice(&[
            Track::AUTO,
            Track::minmax(20, 100).unwrap(),
            Track::fill(1),
            Track::fill(2),
        ]);
        let wrap = Wrap {
            tracks,
            ..Wrap::grid(4, 0)
        };
        let spanning = Cell {
            span: 2,
            ..cell(150, 10)
        };
        let cells = [
            cell(80, 10),
            cell(0, 10),
            cell(10, 10),
            cell(30, 10),
            spanning,
        ];
        let c = wrap.cols(&Kids(&cells), 1000, true, None);
        assert_eq!(
            [c.width(0), c.width(1), c.width(2), c.width(3)],
            [130, 100, 15, 30]
        );
        let gapped = Wrap { gap: 5, ..wrap };
        let mut margin_span = spanning;
        margin_span.size.w = 145;
        margin_span.margin = [5, 0, 5, 0];
        let gapped_cells = [
            cell(80, 10),
            cell(0, 10),
            cell(10, 10),
            cell(30, 10),
            margin_span,
        ];
        let c = gapped.cols(&Kids(&gapped_cells), 1000, true, None);
        assert_eq!(
            [c.width(0), c.width(1), c.width(2), c.width(3)],
            [130, 100, 15, 30]
        );
        let smaller = [
            cell(150, 10),
            cell(0, 10),
            cell(10, 10),
            cell(30, 10),
            spanning,
        ];
        let c = wrap.cols(&Kids(&smaller), 1000, true, None);
        assert_eq!(c.width(0), 150);
        let c = wrap.cols(&Kids(&cells), 110, false, None);
        assert_eq!(
            [c.width(0), c.width(1), c.width(2), c.width(3)],
            [130, 20, 0, 0]
        );
        // Two spanning items are deliberately excluded.
        let twice = [
            cell(80, 10),
            cell(0, 10),
            cell(10, 10),
            cell(30, 10),
            spanning,
            cell(0, 10),
            cell(0, 10),
            spanning,
        ];
        let c = wrap.cols(&Kids(&twice), 1000, true, None);
        assert_eq!(c.width(1), 20);
    }

    #[test]
    fn regression_intrinsic_fixed_minmax_and_fill_max_content() {
        let spanning = |width, span, margin| Cell {
            span,
            margin: [margin, 0, 0, 0],
            ..cell(width, 10)
        };
        let mut tracks = [Track::AUTO; 8];
        tracks[..2].copy_from_slice(&[Track::minmax(20, 100).unwrap(), Track::fill(1)]);
        let wrap = Wrap {
            tracks,
            ..Wrap::grid(2, 0)
        };
        let separate = [cell(80, 10), cell(10, 10)];
        let cols = wrap.cols(&Kids(&separate), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(1)], [100, 10]);
        let cols = wrap.cols(&Kids(&[spanning(150, 2, 0)]), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(1)], [100, 50]);
        let empty = wrap.cols(&Kids(&[]), 1000, true, None);
        assert_eq!([empty.width(0), empty.width(1)], [100, 0]);
        // A definite width still uses the normal min-to-max growth algorithm.
        let definite = wrap.cols(&Kids(&separate), 70, false, None);
        assert_eq!([definite.width(0), definite.width(1)], [70, 0]);

        // The fixed growth limit is equivalent to a fixed track for this
        // intrinsic subset, including competing spans, gaps, margins and ratios.
        let inputs = [cell(0, 10), spanning(74, 2, 3), spanning(125, 3, 5)];
        for (min, max) in [(0, 1), (20, 100), (90, 10)] {
            for i in 0..3 {
                let mut bounded = [Track::fill(2), Track::fill(3), Track::fill(1)];
                bounded[i] = Track::minmax(min, max).unwrap();
                let mut fixed = bounded;
                fixed[i] = Track::fixed(min.max(max));
                let mut bounded_tracks = [Track::AUTO; 8];
                let mut fixed_tracks = [Track::AUTO; 8];
                bounded_tracks[..3].copy_from_slice(&bounded);
                fixed_tracks[..3].copy_from_slice(&fixed);
                let b = Wrap {
                    tracks: bounded_tracks,
                    ..Wrap::grid(3, 4)
                };
                let f = Wrap {
                    tracks: fixed_tracks,
                    ..Wrap::grid(3, 4)
                };
                let bc = b.cols(&Kids(&inputs), 1000, true, None);
                let fc = f.cols(&Kids(&inputs), 1000, true, None);
                assert_eq!(
                    [bc.width(0), bc.width(1), bc.width(2)],
                    [fc.width(0), fc.width(1), fc.width(2)],
                    "min={min} max={max} track={i}"
                );
            }
        }
    }

    #[test]
    fn regression_fractional_intrinsic_fixed_fill_spans_and_competing_items() {
        let spanning = |width, span, margin| Cell {
            span,
            margin: [margin, 0, 0, 0],
            ..cell(width, 10)
        };
        let mut tracks = [Track::AUTO; 8];
        tracks[..3].copy_from_slice(&[Track::fixed(20), Track::fill(3), Track::fill(2)]);
        let grid = Wrap {
            tracks,
            ..Wrap::grid(3, 1)
        };
        // 65 outer pixels minus the fixed track and internal gap: 44 / 3 px per fr.
        let fractional = [spanning(64, 2, 1)];
        let cols = grid.cols(&Kids(&fractional), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 44, 29]);
        assert_eq!(grid.size(&Kids(&fractional), 1000, true).w, 95);
        // A second row with a stronger fractional full-span constraint wins.
        let competing = [spanning(64, 2, 1), cell(0, 10), spanning(100, 3, 0)];
        let cols = grid.cols(&Kids(&competing), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 47, 31]);
        assert_eq!(grid.size(&Kids(&competing), 1000, true).w, 100);
        // A later contribution with a larger numerator but a smaller ratio must not win:
        // 78 / 5 < 48 / 3. This also distinguishes multiplication from addition or division
        // when comparing the accumulated ratio to a new one.
        let weaker_later = [spanning(69, 2, 0), cell(0, 10), spanning(100, 3, 0)];
        let cols = grid.cols(&Kids(&weaker_later), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 48, 32]);
        // A nonzero-start span also determines the global flex fraction.
        let later = [cell(0, 10), spanning(71, 2, 0)];
        let cols = grid.cols(&Kids(&later), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 42, 28]);
        assert_eq!(grid.size(&Kids(&later), 1000, true).w, 92);
    }

    #[test]
    fn regression_reported_full_spans_count_gaps_and_margins() {
        let cases = [
            // fixed, weights, gap, width, left, right, expected grid
            (20, 1, 1, 0, 100, 0, 0, 100),
            (20, 2, 1, 4, 101, 2, 1, 104),
            (20, 2, 1, 3, 70, 2, 9, 81),
        ];
        for (fixed, first, second, gap, width, left, right, expected) in cases {
            let mut tracks = [Track::AUTO; 8];
            tracks[..3].copy_from_slice(&[
                Track::fixed(fixed),
                Track::fill(first),
                Track::fill(second),
            ]);
            let grid = Wrap {
                tracks,
                ..Wrap::grid(3, gap)
            };
            let child = Cell {
                span: 3,
                margin: [left, 0, right, 0],
                ..cell(width, 10)
            };
            assert_eq!(grid.size(&Kids(&[child]), 1000, true).w, expected);
        }
    }

    #[test]
    fn regression_intrinsic_fill_ratios_do_not_overflow() {
        let mut tracks = [Track::AUTO; 8];
        tracks[..2].copy_from_slice(&[Track::fill(32_767), Track::fill(32_767)]);
        let grid = Wrap {
            tracks,
            ..Wrap::grid(2, 0)
        };
        let child = Cell {
            span: 2,
            ..cell(u32::MAX, 1)
        };
        let widths = grid.cols(&Kids(&[child]), u32::MAX, true, None);
        assert_eq!(
            u64::from(widths.width(0)) + u64::from(widths.width(1)),
            u64::from(u32::MAX)
        );
        tracks[..2].copy_from_slice(&[Track::fill(1), Track::fill(32_767)]);
        let grid = Wrap {
            tracks,
            ..Wrap::grid(2, 0)
        };
        let widths = grid.cols(&Kids(&[cell(u32::MAX, 1)]), u32::MAX, true, None);
        assert_eq!([widths.width(0), widths.width(1)], [u32::MAX, u32::MAX]);
    }

    /// A fill track keeps intrinsic span contributions; fixed/fill spans share a flex fraction.
    #[test]
    fn regression_natural_span_with_one_fill_track_keeps_its_contribution() {
        let spanning = |width| Cell {
            span: 2,
            ..cell(width, 10)
        };
        let cases = [
            ([Track::fixed(20), Track::fill(1)], 0, 50, [20, 30]),
            ([Track::fill(2), Track::fixed(20)], 0, 50, [30, 20]),
            ([Track::fixed(20), Track::fill(1)], 4, 50, [20, 26]),
            ([Track::AUTO, Track::fill(1)], 0, 50, [0, 50]),
            ([Track::fixed(20), Track::fill(1)], 0, 10, [20, 0]),
        ];
        for (pair, gap, width, expected) in cases {
            let mut tracks = [Track::AUTO; 8];
            tracks[..2].copy_from_slice(&pair);
            let wrap = Wrap {
                tracks,
                ..Wrap::grid(2, gap)
            };
            let cells = [spanning(width)];
            let kids = Kids(&cells);
            let natural = wrap.cols(&kids, 100, true, None);
            assert_eq!(
                [natural.width(0), natural.width(1)],
                expected,
                "pair={pair:?}, gap={gap}, width={width}"
            );
            let intrinsic = expected[0] + expected[1] + gap;
            assert_eq!(wrap.size(&kids, 100, true).w, intrinsic);
            let placed = wrap.cols(&kids, intrinsic, false, None);
            assert!(placed.span(0, 2, gap) >= width);
        }
        let mut tracks = [Track::AUTO; 8];
        tracks[0] = Track::fixed(20);
        tracks[1] = Track::fill(1);
        let wrap = Wrap {
            tracks,
            ..Wrap::grid(2, 0)
        };
        let margin = Cell {
            margin: [2, 0, 3, 0],
            ..spanning(50)
        };
        let cols = wrap.cols(&Kids(&[margin]), 100, true, None);
        assert_eq!([cols.width(0), cols.width(1)], [20, 35]);
        let cols = wrap.cols(&Kids(&[spanning(50)]), 100, false, None);
        assert_eq!(
            [cols.width(0), cols.width(1)],
            [20, 80],
            "definite width unchanged"
        );
        let cols = wrap.cols(&Kids(&[spanning(50), spanning(70)]), 100, true, None);
        assert_eq!(
            [cols.width(0), cols.width(1)],
            [20, 50],
            "larger spanning row wins"
        );
        let mut elsewhere_tracks = [Track::AUTO; 8];
        elsewhere_tracks[2] = Track::fill(1);
        let elsewhere = Wrap {
            tracks: elsewhere_tracks,
            ..Wrap::grid(3, 0)
        };
        let cols = elsewhere.cols(&Kids(&[spanning(50)]), 100, true, None);
        assert_eq!(
            [cols.width(0), cols.width(1), cols.width(2)],
            [25, 25, 0],
            "a fill outside the span must not consume its width"
        );
        tracks[0] = Track::fill(1);
        let multiple = Wrap {
            tracks,
            ..Wrap::grid(2, 0)
        };
        let cols = multiple.cols(&Kids(&[spanning(50)]), 100, true, None);
        assert_eq!(
            [cols.width(0), cols.width(1)],
            [25, 25],
            "a full span over two Fill tracks contributes to both"
        );
        let partial_mixed = Wrap {
            tracks,
            ..Wrap::grid(3, 0)
        };
        let cols = partial_mixed.cols(&Kids(&[spanning(50)]), 100, true, None);
        assert_eq!(
            [cols.width(0), cols.width(1), cols.width(2)],
            [0, 0, 0],
            "a partial span over mixed Fill and Auto tracks retains its fallback"
        );
        tracks[2] = Track::fill(1);
        let partial_fill = Wrap {
            tracks,
            ..Wrap::grid(3, 0)
        };
        let cols = partial_fill.cols(&Kids(&[spanning(50)]), 100, true, None);
        assert_eq!(
            [cols.width(0), cols.width(1), cols.width(2)],
            [25, 25, 25],
            "a partial span determines the grid's shared fill fraction"
        );
    }

    #[test]
    fn natural_columns_respect_spans_and_auto_growth_limits() {
        let spanning = Cell {
            span: 2,
            ..cell(100, 10)
        };
        let equal = Wrap::grid(2, 0);
        assert_eq!(
            equal.cols(&Kids(&[spanning]), 1000, true, None).width(0),
            50
        );
        let auto = Wrap {
            tracks: [Track::AUTO; 8],
            ..equal
        };
        let cells = [cell(0, 10), cell(30, 10), spanning];
        let cols = auto.cols(&Kids(&cells), 1000, true, None);
        assert_eq!((cols.width(0), cols.width(1)), (70, 30));
        // Shorter spans grow tracks first, even when a wider span occurs earlier.
        let wide = Cell {
            span: 3,
            ..cell(90, 10)
        };
        let three = Wrap { cols: 3, ..auto };
        let cols = three.cols(&Kids(&[wide, spanning]), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [50, 50, 0]);
        let eight = Wrap { cols: 8, ..auto };
        let full = Cell {
            span: 8,
            ..cell(80, 10)
        };
        let cols = eight.cols(&Kids(&[full]), 1000, true, None);
        assert_eq!([cols.width(0), cols.width(7)], [10, 10]);
        let mut later = [cell(0, 10); 6];
        later[5] = Cell {
            span: 2,
            ..cell(20, 10)
        };
        let cols = eight.cols(&Kids(&later), 1000, true, None);
        assert_eq!([cols.width(5), cols.width(6)], [10, 10]);
        // Explicit tracks end at eight, even if a caller asks for a wider grid.
        let nine = Wrap { cols: 9, ..auto };
        let cells = [cell(1, 10); 9];
        assert_eq!(nine.cols(&Kids(&cells), 1000, true, None).width(8), 0);
        let mut cells = [cell(0, 10); 8];
        cells[7] = spanning;
        assert_eq!(nine.cols(&Kids(&cells), 1000, true, None).width(7), 0);
        let odd = Cell {
            span: 2,
            ..cell(5, 10)
        };
        let cols = auto.cols(&Kids(&[odd]), 1000, true, None);
        assert_eq!((cols.width(0), cols.width(1)), (3, 2));
        let mut tracks = [Track::AUTO; 8];
        tracks[0] = Track::fixed(1);
        tracks[1] = Track::fixed(1);
        let fixed = Wrap { tracks, ..equal };
        let cols = fixed.cols(&Kids(&[spanning]), 1000, true, None);
        assert_eq!((cols.width(0), cols.width(1)), (1, 1));
        tracks[0] = Track::fill(1);
        tracks[1] = Track::fill(1);
        let fill = Wrap { tracks, ..equal };
        let cols = fill.cols(&Kids(&[cell(13, 10), cell(7, 10)]), 1000, true, None);
        assert_eq!(
            (cols.width(0), cols.width(1)),
            (13, 13),
            "indefinite equal flex tracks share the largest item contribution"
        );
        let cols = fill.cols(&Kids(&[]), 3, false, None);
        assert_eq!((cols.width(0), cols.width(1)), (2, 1));
    }

    #[test]
    fn align_content_hands_out_the_room_under_the_lines() {
        let kids = [cell(60, 10), cell(60, 10), cell(60, 10)];
        let (wrap, kids) = (Wrap::flow(0), Kids(&kids));
        // Three lines of 10 in 90: 60 left.
        let at = |how| {
            let s = wrap.shifts(&kids, (100, 90), &Cols::NONE, how);
            [s.shift(0), s.shift(1), s.shift(2)]
        };
        assert_eq!(at(Justify::Start), [0, 0, 0]);
        assert_eq!(at(Justify::Center), [30, 30, 30]);
        assert_eq!(at(Justify::End), [60, 60, 60]);
        assert_eq!(at(Justify::SpaceBetween), [0, 30, 60]);
        assert_eq!(at(Justify::SpaceAround), [10, 30, 50]);
        assert_eq!(at(Justify::SpaceEvenly), [15, 30, 45]);
        let one = LineShifts {
            how: Justify::SpaceBetween,
            free: 60,
            lines: 1,
        };
        assert_eq!(one.shift(0), 0);
        assert_eq!(kids.placed(0), None);
    }

    #[test]
    fn a_child_fills_its_cell_unless_it_has_a_width_or_a_place_of_its_own() {
        assert_eq!(in_cell(SelfAlign::Auto, false, 30, 100, 10), (90, 0));
        assert_eq!(in_cell(SelfAlign::Auto, true, 30, 100, 10), (30, 0));
        assert_eq!(in_cell(SelfAlign::Center, false, 30, 100, 10), (30, 30));
        assert_eq!(in_cell(SelfAlign::End, true, 30, 100, 10), (30, 60));
        // Never wider than the cell.
        assert_eq!(in_cell(SelfAlign::Start, true, 300, 100, 10), (90, 0));
    }
}
