//! Rows and columns over any tree: the whole layout, for a caller that has nodes of its own.
//!
//! Implement [`Nodes`] for your tree (who the parent and the children of a node are, what a leaf's content asks for, where to
//! keep a size and a rectangle) and call [`layout`]. Two walks, as in Fusuma: every node is measured after its children, then
//! every node is placed before its children. Nothing is allocated and nothing recurses: the walks go from a node to its child,
//! its next sibling or its parent, so a tree of any depth needs the same few hundred bytes of stack.
//!
//! This is CSS flexbox, in whole pixels: fixed, content, fill (`flex-grow` with a basis) and percent lengths,
//! padding, gap, margins and auto margins, least and most sizes, `flex-shrink`, `aspect-ratio`, `justify-content`,
//! `align-items` and `align-self` with baselines, and reversed directions. It is checked against Taffy in `tests/taffy_oracle.rs`.
//!
//! A box can also be a row that wraps ([`Style::wrap`]) or a grid ([`Style::cols`], see [`crate::wrap`]). Their children are
//! as wide as they measure (in a grid: as their cell) and nothing in them fills along the line. A wrapping row with a width of
//! its own breaks its lines there; one that takes its width from its parent (a fill, a percent, stretched across a column) is
//! first measured as one line, and measured again at the width it was given, so that what is under it moves down.
//!
//! The content of a leaf can do the same ([`Nodes::content_at`]): a text that wraps is as tall as the width it is given makes
//! it, measured first at its widest and again once it is placed.
//!
//! A child can be out of the flow, at a corner of its parent ([`Style::pin`], see [`crate::pin`]), and a grid can place its
//! children dense ([`Style::dense`], see [`crate::dense`]; the tree lends the bytes: [`Nodes::scratch`]).
//!
//! # Only what changed
//!
//! A tree that keeps a [`Dirty`] per node ([`Nodes::dirty`], [`Nodes::set_dirty`]) is laid out again at the cost of what
//! changed. Call [`mark`] for a node whose style, content or children changed (a new child too), and [`layout`] measures only
//! those nodes and the ones above them, places only the children of a box that changed or whose child came out another size,
//! moves what is inside a box that only moved without looking at it, and clears the marks. A tree nothing was marked in, at the
//! bounds it had, is not looked at. Without the two methods everything is laid out each time.
//!
//! The result is the one a layout from scratch gives. A wrapping row or content whose width follows from the styles above it
//! alone (stretched or filling down columns from a fixed width or from the bounds, or filling a row beside boxes with widths
//! of their own) is measured at that width straight away, and again only when one of those styles or the bounds change ([`Dirty::FLOWS`] says where they are). Any other one that
//! takes its width from its parent is measured again whenever anything is ([`Dirty::SOFT`] stays on it and on what is above
//! it to find it).

use crate::dense::Packer;
use crate::extended_grid::{
    self, Axis as GridAxis, BatchError, Extent as GridExtent, Scratch, Track as GridTrack,
};
use crate::flex::{Child, Cross, Extent, Item, Line, Stick, Sums, by_ratio};
use crate::wrap::{
    AdaptivePair, Cell, Cells, ColumnCells, Cursor, GridView, WideCursor, WideSpanSlot, Wrap,
    in_cell, in_line,
};
use crate::{Axis, CrossAlign, Justify, Length, Pin, Rect, SelfAlign, Size, Track};
use core::cell::Cell as Slot;

/// How one box is sized, and how it lays its children out if it has any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// The direction its children follow.
    pub axis: Axis,
    /// Width.
    pub width: Length,
    /// Height.
    pub height: Length,
    /// Room between its edge and its children: left, top, right, bottom.
    pub padding: [u32; 4],
    /// Room between two children.
    pub gap: u32,
    /// Where its children sit across its direction.
    pub align: CrossAlign,
    /// How its children spread along its direction when room is left over.
    pub justify: Justify,
    /// Whether its children run from the far end (`row-reverse`, `column-reverse`). A wrapping row reverses each line;
    /// grids and column-wrapping flows do not use this flag.
    pub reverse: bool,
    /// Whether `Center` and `End` across its direction start at the edge when a child does not fit.
    pub safe: bool,
    /// Where this box sits across its parent's direction, if not where the parent puts its children.
    pub align_self: SelfAlign,
    /// Room around the box: left, top, right, bottom.
    pub margin: [u32; 4],
    /// Which margins are `auto`: left, top, right, bottom. Grid inline auto margins take free space before `justify_self`.
    /// Block auto margins apply before `align_self` for single-row items and tracked row spans within the first 16 columns.
    /// Distributed alignment for row-spanning auto margins requires uniform non-degenerate fixed rows with no special first row.
    pub auto_margin: [bool; 4],
    /// The least width and height.
    pub min: Size,
    /// The most width and height (`u32::MAX`: none).
    pub max: Size,
    /// How much it gives up when the children of its parent do not fit (0: nothing; CSS starts at 1).
    pub shrink: u32,
    /// What a fill starts from before it takes its share.
    pub basis: u32,
    /// Width over height times 1024 (0: none).
    pub ratio: u16,
    /// Whether it is a row that wraps: a child that does not fit the line starts the next one (`axis` is not looked at).
    pub wrap: bool,
    /// Opt in to wrapping top-to-bottom, then left-to-right, when `wrap` is true,
    /// `cols` is zero and `height` is fixed. Otherwise the legacy row wrap is used.
    /// The column mode requires a fixed height; intrinsic height is not supported.
    pub column_wrap: bool,
    /// Lay wrapping flow lines from cross-end to cross-start, without changing
    /// sibling order (`flex-wrap: wrap-reverse`). This does not affect grids.
    pub wrap_reverse: bool,
    /// How many columns, if it is a grid (0: not a grid; at most 8 with `tracks`).
    pub cols: u8,
    /// The width of each column of a grid; all [`Track::EQUAL`] for equal columns.
    pub tracks: [Track; 8],
    /// How tall the rows of a grid are: [`Track::AUTO`] (as their cells ask), fixed, or equal shares of its height (a fill).
    pub rows: Track,
    /// The height of the first row of a grid, when it is fixed.
    pub first_row: Track,
    /// Room between the lines of a wrapping row or a grid, if not `gap`.
    pub row_gap: Option<u32>,
    /// How the lines of a wrapping row spread down its height when room is left over (`align-content`).
    pub align_content: Justify,
    /// The most lines a wrapping row shows (0: all); the children after them get no room (`line-clamp`).
    pub max_lines: u8,
    /// Where the children of a grid sit in their cells, along the row (`justify-items`).
    pub justify_items: SelfAlign,
    /// Where this box sits in its cell of a grid, if not where the grid puts its children (`justify-self`).
    pub justify_self: SelfAlign,
    /// How many columns of its parent grid it covers (0 and 1: one).
    pub span: u8,
    /// How many rows of its parent grid it covers (0 and 1: one). The compact
    /// cursor reduces a child extending into column 16 or later to one row;
    /// the opt-in [`layout_extended_wide`] uses caller-owned wider state.
    pub row_span: u8,
    /// Whether it is a grid whose children each take the first free place from the top left (CSS `grid-auto-flow: row dense`).
    /// It needs 2 to 16 columns and bytes from the tree ([`Nodes::scratch`], [`Nodes::set_cell`]); else it places in order.
    pub dense: bool,
    /// Whether it is out of its parent's flow, at a corner of the parent's inside ([`Pin::Flow`]: in the flow).
    pub pin: Pin,
    /// How far a pinned box is from its corner, inwards: across and down.
    pub at: (i32, i32),
}

impl Style {
    /// A column as big as its content, with nothing around it.
    pub const DEFAULT: Self = Self {
        axis: Axis::Column,
        width: Length::Content,
        height: Length::Content,
        padding: [0; 4],
        gap: 0,
        align: CrossAlign::Start,
        justify: Justify::Start,
        reverse: false,
        safe: false,
        align_self: SelfAlign::Auto,
        margin: [0; 4],
        auto_margin: [false; 4],
        min: Size::new(0, 0),
        max: Size::new(u32::MAX, u32::MAX),
        shrink: 0,
        basis: 0,
        ratio: 0,
        wrap: false,
        column_wrap: false,
        wrap_reverse: false,
        cols: 0,
        tracks: [Track::EQUAL; 8],
        rows: Track::AUTO,
        first_row: Track::AUTO,
        row_gap: None,
        align_content: Justify::Start,
        max_lines: 0,
        justify_items: SelfAlign::Auto,
        justify_self: SelfAlign::Auto,
        span: 1,
        row_span: 1,
        dense: false,
        pin: Pin::Flow,
        at: (0, 0),
    };

    /// `size` held between the least and the most; the least wins, as in CSS.
    #[must_use]
    pub fn clamp(&self, size: Size) -> Size {
        Size::new(
            size.w.min(self.max.w).max(self.min.w),
            size.h.min(self.max.h).max(self.min.h),
        )
    }

    /// The inside of `rect`: without the padding.
    #[must_use]
    pub fn inner(&self, rect: Rect) -> Rect {
        // Each side on its own: a box whose padding takes all of its height still has an inside with a width, at its place.
        let [l, t, r, b] = self.padding;
        let near = |at: i32, by: u32| at.saturating_add(i32::try_from(by).unwrap_or(i32::MAX));
        Rect::new(
            near(rect.x, l),
            near(rect.y, t),
            rect.w.saturating_sub(l.saturating_add(r)),
            rect.h.saturating_sub(t.saturating_add(b)),
        )
    }

    /// Whether the children go on lines that wrap or in a grid, rather than on one line.
    const fn wraps(&self) -> bool {
        self.wrap || self.cols > 0
    }

    /// A column flow stays vertical even without a definite wrapping limit.
    const fn wraps_column(&self) -> bool {
        self.wrap && self.column_wrap && self.cols == 0
    }

    /// Whether it is a row that wraps at a width its parent gives it: its height is known only once it is placed.
    const fn soft(&self) -> bool {
        self.wrap
            && !self.wraps_column()
            && self.cols == 0
            && !matches!(self.width, Length::Fixed(_))
    }

    /// Whether it asks for dense placement and has the columns for it.
    const fn packs(&self) -> bool {
        self.dense && self.cols >= 2 && self.cols <= Packer::MAX_COLS
    }

    /// How its children are set out when it wraps or is a grid; `dense` when their places have been worked out.
    fn wrapping(&self, dense: bool) -> Wrap {
        Wrap {
            cols: self.cols,
            tracks: self.tracks,
            gap: self.gap,
            row_gap: match self.row_gap {
                Some(g) => g,
                None => self.gap,
            },
            rows: self.rows.size(),
            first_row: self.first_row.size(),
            own_height: !matches!(self.height, Length::Content),
            dense,
            max_lines: self.max_lines,
        }
    }

    const fn bounds(&self, axis: Axis) -> (u32, u32) {
        match axis {
            Axis::Row => (self.min.w, self.max.w),
            Axis::Column => (self.min.h, self.max.h),
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// What a layout still has to do for a node: the marks [`mark`] sets and [`layout`] clears. A tree keeps one per node (a byte:
/// [`Dirty::bits`], [`Dirty::from_bits`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Dirty(u8);

impl Dirty {
    /// Nothing to do.
    pub const CLEAN: Self = Self(0);
    /// Its style, its content or its children changed.
    pub const OWN: Self = Self(1);
    /// Something under it has a mark.
    pub const BELOW: Self = Self(2);
    /// Its children are to be placed (again).
    pub const PLACE: Self = Self(4);
    /// It is a wrapping row that takes its width from its parent, or one is under it. A layout leaves this one set.
    pub const SOFT: Self = Self(8);
    /// A wrapping row met under it by the measuring that is going on.
    const SOFT_NOW: Self = Self(16);
    /// It wraps at a width that the styles above it give whatever is in them ([`width_given`]), or such a one is or was
    /// under it. A layout leaves this one set, and a node that is moved to another parent may keep it.
    pub const FLOWS: Self = Self(32);
    /// A percentage-height column flow is under this node. Retained as a
    /// subtree summary to skip unrelated definiteness invalidation walks.
    const PERCENT_COLUMN: Self = Self(64);
    /// Everything: what a tree that keeps no marks says of every node.
    pub const ALL: Self = Self(15);

    /// The marks as a byte, to keep.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// The marks a byte holds.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 127)
    }

    /// Whether any mark of `other` is set.
    #[must_use]
    pub const fn any(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// With the marks of `other`.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Without the marks of `other`.
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// What a layout has to do: every mark but [`SOFT`](Self::SOFT) and [`FLOWS`](Self::FLOWS), which only say where the
    /// wrapping rows are.
    const WORK: Self = Self(1 | 2 | 4);
    /// Whether nothing is marked but where a wrapping row with a known width is: nothing to do here or under it.
    const fn idle(self) -> bool {
        self.0 & !(Self::FLOWS.0 | Self::PERCENT_COLUMN.0) == 0
    }
    /// What sends the measuring walk into a node.
    const MEASURE: Self = Self(1 | 2 | 8);
}

/// A dense-grid child's row, column and ID, for the optional caller-owned reading-order index.
pub type DenseEntry<Id> = ((u32, u32), Id);

/// A tree that [`layout`] can lay out.
pub trait Nodes {
    /// What names a node.
    type Id: Copy + PartialEq;

    /// The style of `id`.
    fn style(&self, id: Self::Id) -> Style;
    /// The node `id` is a child of; none for the root. The walks climb with it, so that they need no stack.
    fn parent(&self, id: Self::Id) -> Option<Self::Id>;
    /// The first child of `id`.
    fn first_child(&self, id: Self::Id) -> Option<Self::Id>;
    /// The child after `id` under the same parent.
    fn next_sibling(&self, id: Self::Id) -> Option<Self::Id>;
    /// The two direct in-flow children of an adaptive wrapping row, in label,
    /// target order. Return `None` for an ordinary node (the default).
    ///
    /// The container must have `wrap = true`, `cols = 0`, and exactly these
    /// two in-flow children in this order. The label's measured width sets the
    /// target's preferred basis when it has content or fill width. Fixed and
    /// percentage widths and both children's width constraints are preserved.
    /// If this contract is not met, the ordinary wrapping-row policy is used.
    /// The tree must call [`mark`] when the association changes, just as when
    /// children or style change. Semantic relationships remain caller-owned.
    fn adaptive_pair(&self, id: Self::Id) -> Option<(Self::Id, Self::Id)> {
        let _ = id;
        None
    }
    /// What the content of a node without children asks for (a text, a picture); nothing by default.
    fn content(&self, id: Self::Id) -> Size {
        let _ = id;
        Size::new(0, 0)
    }
    /// What the content of `id`, a node without children, asks for when it is given `width` for it, where the height of
    /// that content hangs on its width (a text that wraps): no wider than `width`, and as tall as it then is. `None`, the
    /// default, for content that is [`content`](Self::content) at any width.
    ///
    /// A node with a fixed width is asked at that width (less its padding), and one whose width the styles above it give
    /// ([`width_given`]) at that one. Any other is asked first at the widest it may be ([`Style::max`]; `u32::MAX` when it
    /// has none), and again at the width it was given once its parent has placed it, as a wrapping row is. It must answer
    /// `Some` at every width or at none.
    fn content_at(&self, id: Self::Id, width: u32) -> Option<Size> {
        let _ = (id, width);
        None
    }
    /// How far under its top the first line of text of `id` stands, if it has text.
    fn baseline(&self, id: Self::Id) -> Option<u32> {
        let _ = id;
        None
    }
    /// The size [`set_measured`](Self::set_measured) kept for `id`.
    fn measured(&self, id: Self::Id) -> Size;
    /// Keeps the size `id` asks for.
    fn set_measured(&mut self, id: Self::Id, size: Size);
    /// The rectangle [`set_rect`](Self::set_rect) kept for `id`.
    fn rect(&self, id: Self::Id) -> Rect;
    /// Puts `id` at `rect`.
    fn set_rect(&mut self, id: Self::Id, rect: Rect);
    /// What is left to do for `id` (see the module's *Only what changed*). Everything, for a tree that keeps no marks.
    fn dirty(&self, id: Self::Id) -> Dirty {
        let _ = id;
        Dirty::ALL
    }
    /// Keeps the marks [`dirty`](Self::dirty) reads.
    fn set_dirty(&mut self, id: Self::Id, dirty: Dirty) {
        let _ = (id, dirty);
    }
    /// The row and the column [`set_cell`](Self::set_cell) kept for `id`, a child of a dense grid.
    fn cell(&self, id: Self::Id) -> Option<(u32, u32)> {
        let _ = id;
        None
    }
    /// Keeps where `id` goes in its dense grid. A tree without dense grids keeps nothing.
    fn set_cell(&mut self, id: Self::Id, cell: Option<(u32, u32)>) {
        let _ = (id, cell);
    }
    /// Bytes a dense grid's placement may use while it is worked out: one per row up to eight columns, two above eight.
    /// A grid has at most its children's row spans added up in rows. None by default, and a grid that needs more places its children in order and
    /// clears every in-flow child's stored cell. If the caller changes scratch capacity, it must [`mark`] each affected grid
    /// before the next layout; a clean retained tree otherwise keeps its previous layout and cells.
    fn scratch(&mut self) -> &mut [u8] {
        &mut []
    }
    /// Optional per-grid reading-order storage. Both index methods must expose the same storage for `id`, independently of
    /// other grids, and it must remain intact between measurement and placement. Supply at least one entry per in-flow child;
    /// otherwise the engine clears it and uses its allocation-free fallback. The engine owns its contents between layouts.
    fn dense_index(&self, _id: Self::Id) -> &[Option<DenseEntry<Self::Id>>] {
        &[]
    }
    /// Mutable access to the same per-grid storage as [`dense_index`](Self::dense_index). Empty by default.
    fn dense_index_mut(&mut self, _id: Self::Id) -> &mut [Option<DenseEntry<Self::Id>>] {
        &mut []
    }
}

const fn main_of(axis: Axis, s: Size) -> u32 {
    match axis {
        Axis::Column => s.h,
        Axis::Row => s.w,
    }
}

const fn cross_of(axis: Axis, s: Size) -> u32 {
    match axis {
        Axis::Column => s.w,
        Axis::Row => s.h,
    }
}

const fn across(axis: Axis) -> Axis {
    match axis {
        Axis::Column => Axis::Row,
        Axis::Row => Axis::Column,
    }
}

/// The first child at or after `c` that is in the flow (not pinned).
fn in_flow<T: Nodes>(tree: &T, mut c: Option<T::Id>) -> Option<T::Id> {
    while let Some(ci) = c {
        if tree.style(ci).pin == Pin::Flow {
            break;
        }
        c = tree.next_sibling(ci);
    }
    c
}

fn first_in<T: Nodes>(tree: &T, id: T::Id) -> Option<T::Id> {
    in_flow(tree, tree.first_child(id))
}

fn next_in<T: Nodes>(tree: &T, id: T::Id) -> Option<T::Id> {
    in_flow(tree, tree.next_sibling(id))
}

/// The node after the whole subtree of `id` in the order parents before children, inside `top`.
fn after_subtree<T: Nodes>(tree: &T, mut id: T::Id, top: T::Id) -> Option<T::Id> {
    loop {
        if id == top {
            return None;
        }
        if let Some(next) = tree.next_sibling(id) {
            return Some(next);
        }
        id = tree.parent(id)?;
    }
}

/// A child of a dense grid: its row and column, and which it is.
type Found<Id> = DenseEntry<Id>;

/// How many children of a dense grid are found in one look at all of them.
const BATCH: usize = 16;

/// How this grid's reading order is found for the lifetime of a walk.
#[derive(Clone, Copy)]
enum DenseMode {
    Unknown,
    Source,
    Indexed,
    Batched,
}

/// Keeps the next dense children in reading order when neither source order nor a caller index can be used.
struct Batch<Id> {
    mode: Slot<DenseMode>,
    at: [Slot<Option<Found<Id>>>; BATCH],
    len: Slot<usize>,
    /// Which of them was handed out last.
    pos: Slot<usize>,
}

impl<Id: Copy + PartialEq> Batch<Id> {
    fn new() -> Self {
        Self {
            mode: Slot::new(DenseMode::Unknown),
            at: core::array::from_fn(|_| Slot::new(None)),
            len: Slot::new(0),
            pos: Slot::new(0),
        }
    }

    /// The child at `i`, and that it is the one handed out last.
    fn hand(&self, i: usize) -> Option<Id> {
        self.pos.set(i);
        self.at[i].get().map(|(_, id)| id)
    }

    /// Where `id` is among them: mostly the one handed out last.
    fn find(&self, id: Id) -> Option<usize> {
        let is = |i: usize| self.at[i].get().is_some_and(|(_, k)| k == id);
        let (pos, len) = (self.pos.get(), self.len.get());
        if pos < len && is(pos) {
            return Some(pos);
        }
        (0..len).find(|&i| is(i))
    }
}

/// The children of a wrapping box or a grid, for [`Wrap`]: in the order of the tree, or in reading order where their places in
/// a dense grid have been worked out.
struct Kids<'a, T: Nodes> {
    tree: &'a T,
    parent: T::Id,
    dense: bool,
    batch: &'a Batch<T::Id>,
}

/// Whether the places of the children of `parent` were worked out when it was measured: a grid the tree had no bytes for
/// sets them out in order.
fn packed<T: Nodes>(tree: &T, parent: T::Id, st: &Style) -> bool {
    st.packs() && first_in(tree, parent).is_some_and(|c| tree.cell(c).is_some())
}

impl<T: Nodes> Kids<'_, T> {
    fn adaptive_pair(&self, id: T::Id, line: &Line) -> Option<(AdaptivePair, bool)> {
        let style = self.tree.style(self.parent);
        if !style.wrap || style.cols != 0 || style.wraps_column() {
            return None;
        }
        let (label, target) = self.tree.adaptive_pair(self.parent)?;
        if first_in(self.tree, self.parent) != Some(label)
            || next_in(self.tree, label) != Some(target)
            || next_in(self.tree, target).is_some()
        {
            return None;
        }
        let is_label = id == label;
        if !is_label && id != target {
            return None;
        }
        let target_style = self.tree.style(target);
        let label_child = child_of(self.tree, label, &style, line)?;
        let target_child = child_of(self.tree, target, &style, line)?;
        Some((
            AdaptivePair::new(
                line.main,
                &self.cell(label),
                &self.cell(target),
                style.gap,
                &label_child,
                &target_child,
                target_style.width,
            ),
            is_label,
        ))
    }

    /// Detect source-order placement once per walk when no index is available.
    fn dense_mode(&self) -> DenseMode {
        if !matches!(self.batch.mode.get(), DenseMode::Unknown) {
            return self.batch.mode.get();
        }
        let mode = if self
            .tree
            .dense_index(self.parent)
            .first()
            .is_some_and(Option::is_some)
        {
            DenseMode::Indexed
        } else {
            let mut at = first_in(self.tree, self.parent);
            let mut previous = None;
            let mut ordered = true;
            while let Some(id) = at {
                let cell = self.tree.cell(id);
                if cell.is_none() || previous.is_some_and(|p| cell <= Some(p)) {
                    ordered = false;
                    break;
                }
                previous = cell;
                at = next_in(self.tree, id);
            }
            if ordered {
                DenseMode::Source
            } else {
                DenseMode::Batched
            }
        };
        self.batch.mode.set(mode);
        mode
    }

    /// Finds the children with the first places after `above` in reading order, and gives the first of them.
    fn fill(&self, above: Option<(u32, u32)>) -> Option<T::Id> {
        let b = self.batch;
        let mut len = 0;
        let mut c = first_in(self.tree, self.parent);
        while let Some(ci) = c {
            c = next_in(self.tree, ci);
            let Some(at) = self.tree.cell(ci) else {
                continue;
            };
            let last = (len == BATCH).then(|| b.at[BATCH - 1].get()).flatten();
            if above.is_some_and(|a| at <= a) || last.is_some_and(|(l, _)| at >= l) {
                continue;
            }
            // In its place among those kept, which are in order; the last falls out when they are full.
            let mut i = len.min(BATCH - 1);
            while i > 0 && b.at[i - 1].get().is_some_and(|(k, _)| at < k) {
                b.at[i].set(b.at[i - 1].get());
                i -= 1;
            }
            b.at[i].set(Some((at, ci)));
            len = (len + 1).min(BATCH);
        }
        b.len.set(len);
        (len > 0).then(|| b.hand(0)).flatten()
    }
}

impl<T: Nodes> Cells for Kids<'_, T> {
    type Id = T::Id;

    fn first(&self) -> Option<T::Id> {
        if !self.dense {
            return first_in(self.tree, self.parent);
        }
        match self.dense_mode() {
            DenseMode::Source => first_in(self.tree, self.parent),
            DenseMode::Indexed => self
                .tree
                .dense_index(self.parent)
                .first()
                .copied()
                .flatten()
                .map(|(_, id)| id),
            DenseMode::Batched | DenseMode::Unknown => self.fill(None),
        }
    }

    fn after(&self, id: T::Id) -> Option<T::Id> {
        if !self.dense {
            return next_in(self.tree, id);
        }
        match self.dense_mode() {
            DenseMode::Source => next_in(self.tree, id),
            DenseMode::Indexed => {
                let index = self.tree.dense_index(self.parent);
                let len = index.partition_point(Option::is_some);
                let cell = self.tree.cell(id)?;
                let i = index[..len]
                    .binary_search_by_key(&Some(cell), |entry| entry.map(|(at, _)| at))
                    .ok()?;
                index.get(i + 1).copied().flatten().map(|(_, next)| next)
            }
            DenseMode::Batched | DenseMode::Unknown => {
                let b = self.batch;
                match b.find(id) {
                    Some(i) if i + 1 < b.len.get() => b.hand(i + 1),
                    // The last of a look that found fewer than it could: there are no more.
                    Some(_) if b.len.get() < BATCH => None,
                    _ => self.fill(Some(self.tree.cell(id)?)),
                }
            }
        }
    }

    fn cell(&self, id: T::Id) -> Cell {
        let st = self.tree.style(id);
        let size = self.tree.measured(id);
        Cell {
            size,
            margin: st.margin,
            span: (st.span as u32).max(1),
            rows: (st.row_span as u32).max(1),
        }
    }

    fn column_width(&self, id: Self::Id, natural: u32, room: u32) -> u32 {
        let st = self.tree.style(id);
        if !st.width.is_percent() {
            return natural;
        }
        let [l, _, r, _] = st.padding;
        crate::wrap::column_cross_width(
            st.width,
            natural,
            Some(room),
            st.bounds(Axis::Row),
            l.saturating_add(r),
        )
    }

    fn column_height(&self, id: Self::Id, natural: u32, room: u32) -> u32 {
        let st = self.tree.style(id);
        let [_, t, _, b] = st.padding;
        crate::wrap::column_cross_width(
            st.height,
            natural,
            Some(room),
            st.bounds(Axis::Column),
            t.saturating_add(b),
        )
    }

    fn column_height_fraction(&self, id: Self::Id, room: u32) -> Option<u64> {
        let st = self.tree.style(id);
        let [_, t, _, b] = st.padding;
        crate::wrap::column_height_fraction(
            st.height,
            room,
            st.bounds(Axis::Column),
            t.saturating_add(b),
        )
    }

    fn flow_child(&self, id: T::Id, cell: &Cell, line: &Line) -> Child {
        let style = self.tree.style(self.parent);
        let parent = Style {
            // Reversed wrapping rows reverse their physical main-axis margins. Grids
            // and column wrapping retain their existing placement semantics.
            reverse: style.reverse && style.cols == 0 && line.axis == Axis::Row,
            ..style
        };
        let mut child = child_of(self.tree, id, &parent, line).unwrap_or_default();
        let style = self.tree.style(id);
        let main = if line.axis == Axis::Column {
            style.height
        } else {
            style.width
        };
        let adaptive = self.adaptive_pair(id, line);
        if main.is_percent() && adaptive.is_none() {
            child.item.natural = cell.size.w;
        }
        if let Some((pair, is_label)) = adaptive {
            child = pair.child(child, is_label);
        }
        child
    }

    fn flow_hint(&self, id: T::Id, cell: &Cell, line: &Line) -> (u32, bool, bool) {
        let style = self.tree.style(id);
        if self.adaptive_pair(id, line).is_some() {
            let child = self.flow_child(id, cell, line);
            let item = child.item;
            let base = item.base().min(item.hi).max(item.lo);
            (
                base,
                item.fill.is_some()
                    || child.auto_main.0
                    || child.auto_main.1
                    || base != cell.size.w,
                item.shrink > 0,
            )
        } else if matches!(style.width, Length::Fill(_)) {
            let item = self.flow_child(id, cell, line).item;
            (item.base().min(item.hi).max(item.lo), true, false)
        } else {
            (
                cell.size.w,
                style.auto_margin[0] || style.auto_margin[2],
                style.shrink > 0,
            )
        }
    }

    fn placed(&self, id: T::Id) -> Option<(u32, u32)> {
        self.tree.cell(id)
    }
}

/// Works out where the children of dense grid `id` go ([`Nodes::set_cell`]), with the bytes the tree lends. When those do not
/// hold every row, no child keeps a place and the grid sets them out in order.
fn pack<T: Nodes>(tree: &mut T, id: T::Id, cols: u8) {
    let mut packer = Packer::new(cols, tree.scratch());
    let mut fits = true;
    let mut index_ok = !tree.dense_index_mut(id).is_empty();
    tree.dense_index_mut(id).fill(None);
    let (mut count, mut previous, mut ordered) = (0, None, true);
    let mut c = first_in(tree, id);
    while let Some(ci) = c {
        let cs = tree.style(ci);
        let cell = if fits {
            packer.place(tree.scratch(), u32::from(cs.span), u32::from(cs.row_span))
        } else {
            None
        };
        fits = cell.is_some();
        tree.set_cell(ci, cell);
        if let Some(at) = cell {
            ordered &= previous.is_none_or(|last| last < at);
            previous = Some(at);
        }
        if index_ok {
            if let (Some(at), Some(slot)) = (cell, tree.dense_index_mut(id).get_mut(count)) {
                *slot = Some((at, ci));
                count += 1;
            } else {
                index_ok = false;
            }
        }
        c = next_in(tree, ci);
    }
    if fits && index_ok && !ordered {
        tree.dense_index_mut(id)[..count].sort_unstable_by_key(|entry| entry.map(|(at, _)| at));
    } else {
        tree.dense_index_mut(id).fill(None);
    }
    if !fits {
        // The first cell is the fallback sentinel, but the caller can observe every cell. Discard the whole partial pack.
        let mut c = first_in(tree, id);
        while let Some(ci) = c {
            c = next_in(tree, ci);
            tree.set_cell(ci, None);
        }
    }
}

/// Says that the style, the content or the children of `id` changed, for the next [`layout`]: [`Dirty::OWN`] on it and
/// [`Dirty::BELOW`] on every node above it. **Every new node is marked** (a tree that starts with [`Dirty::CLEAN`] everywhere is
/// taken as laid out); when one is taken out, its parent is.
pub fn mark<T: Nodes>(tree: &mut T, id: T::Id) {
    let was = tree.dirty(id);
    tree.set_dirty(id, was.with(Dirty::OWN));
    let mut up = tree.parent(id);
    while let Some(u) = up {
        let d = tree.dirty(u);
        // Marked already: so is everything above it.
        if d.any(Dirty::BELOW) {
            break;
        }
        tree.set_dirty(u, d.with(Dirty::BELOW));
        up = tree.parent(u);
    }
}

fn add<T: Nodes>(tree: &mut T, id: T::Id, marks: Dirty) {
    let d = tree.dirty(id);
    if d.with(marks) != d {
        tree.set_dirty(id, d.with(marks));
    }
}

/// What a walk that measures met.
#[derive(Clone, Copy, Default)]
struct Met {
    /// A wrapping row that takes its width from its parent.
    soft: bool,
    /// A node whose size is not the one it had.
    resized: bool,
    /// It wraps at a width known before it is placed.
    flows: bool,
}

/// How many boxes up the width of a wrapping row is followed; under more it is measured once it is placed.
const CHAIN: usize = 8;

/// A width held to the least and the most of the style `cs`, and never under its padding.
fn held(cs: &Style, w: u32) -> u32 {
    let [pl, _, pr, _] = cs.padding;
    let (lo, hi) = cs.bounds(Axis::Row);
    let lo = lo.max(pl.saturating_add(pr).min(hi));
    w.min(hi).max(lo)
}

/// The width the child `id` (style `cs`) is given in its parent (style `ps`) that is `inner` wide inside, where that is so
/// whatever is in either. In a column: a child that fills, is stretched, or has a width or a percent of its own. In a row
/// of one line: a child with a width of its own that gives nothing up, and the only child that fills, beside up to 8
/// others that all have widths of their own and fit. Without `inner` only the styles of the two are looked at, and the
/// width given is that of a child with a width of its own.
fn width_in<T: Nodes>(
    tree: &T,
    id: T::Id,
    cs: &Style,
    ps: &Style,
    inner: Option<u32>,
) -> Option<u32> {
    if ps.wraps() || cs.pin != Pin::Flow {
        return None;
    }
    let [ml, _, mr, _] = cs.margin;
    let [auto_l, _, auto_r, _] = cs.auto_margin;
    if ps.axis == Axis::Row {
        return match cs.width {
            Length::Fixed(w) if cs.shrink == 0 => Some(held(cs, w)),
            Length::Fill(_) => {
                let Some(inner) = inner else {
                    return Some(0);
                };
                // What the others take: each has a width of its own, and with the gaps they leave room.
                let (mut taken, mut count) = (ml.saturating_add(mr), 0u32);
                let mut c = tree.first_child(tree.parent(id)?);
                while let Some(ci) = c {
                    c = tree.next_sibling(ci);
                    let os = tree.style(ci);
                    if os.pin != Pin::Flow {
                        continue;
                    }
                    count += 1;
                    if ci == id {
                        continue;
                    }
                    let Length::Fixed(w) = os.width else {
                        return None;
                    };
                    if count as usize > CHAIN {
                        return None;
                    }
                    let [l, _, r, _] = os.margin;
                    taken = taken
                        .saturating_add(held(&os, w))
                        .saturating_add(l)
                        .saturating_add(r);
                }
                taken = taken.saturating_add(ps.gap.saturating_mul(count.saturating_sub(1)));
                let room = inner.checked_sub(taken)?;
                let w = held(cs, room);
                // Held wider than the room there is, or starting from more: the others would have to give.
                (w <= room && cs.basis <= room).then_some(w)
            }
            _ => None,
        };
    }
    let inner = inner.unwrap_or(0);
    let room = inner.saturating_sub(ml.saturating_add(mr));
    let w = match cs.width {
        Length::Fixed(w) => w,
        Length::Fill(_) => room,
        p @ (Length::Percent(_) | Length::PercentBasisPoints(_)) => {
            p.percent_of(inner).unwrap_or(0)
        }
        // A content-sized grid may exceed its stretch room to keep its track minimum.
        Length::Content
            if (cs.cols == 0 || cs.dense)
                && cs.ratio == 0
                && !auto_l
                && !auto_r
                && align_of(cs.align_self, ps.align) == CrossAlign::Stretch =>
        {
            room
        }
        Length::Content => return None,
    };
    Some(held(cs, w))
}

/// The width [`layout`] places `id` at, where the styles from it up to `top` say so whatever is in the boxes: down columns,
/// through boxes that fill, are stretched or have a width or a percent of their own, and through rows of one line where it
/// is the only box that fills beside up to 8 that have widths of their own and leave it room. `room` is the width of the bounds
/// `top` is laid out in, if that is known. `None` where the width hangs on what is in a box, or on more than 8 boxes.
///
/// A wrapping row or content with such a width is measured at it straight away ([`Dirty::FLOWS`]).
pub fn width_given<T: Nodes>(tree: &T, id: T::Id, top: T::Id, room: Option<u32>) -> Option<u32> {
    // Up to the first box with a width of its own, or to the top; the boxes passed are kept for the way down.
    let mut passed = [id; CHAIN];
    let mut depth = 0usize;
    let mut at = id;
    let mut width = loop {
        let st = tree.style(at);
        if at == top {
            let [l, _, r, _] = st.padding;
            let w = match st.width {
                Length::Fixed(w) => w.max(l.saturating_add(r)),
                Length::Fill(_) => room?,
                p @ (Length::Percent(_) | Length::PercentBasisPoints(_)) => p.percent_of(room?)?,
                Length::Content => return None,
            };
            break st.clamp(Size::new(w, 0)).w;
        }
        let parent = tree.parent(at)?;
        let fixed = matches!(st.width, Length::Fixed(_));
        let own = width_in(tree, at, &st, &tree.style(parent), None)?;
        if fixed {
            break own;
        }
        *passed.get_mut(depth)? = at;
        depth += 1;
        at = parent;
    };
    // And down again, box by box: `at` is the box above the next one.
    for &child in passed[..depth].iter().rev() {
        let ps = tree.style(at);
        let [l, _, r, _] = ps.padding;
        let inner = width.saturating_sub(l.saturating_add(r));
        width = width_in(tree, child, &tree.style(child), &ps, Some(inner))?;
        at = child;
    }
    Some(width)
}

/// The width `top` is placed at in bounds `room` wide, where its style says so whatever is in it.
fn top_width<T: Nodes>(tree: &T, top: T::Id, room: u32) -> Option<u32> {
    width_given(tree, top, top, Some(room))
}

/// The rectangle of the root in `bounds`: all of them where it fills or asks for a percent, its own size otherwise.
fn root_rect<T: Nodes>(tree: &T, root: T::Id, bounds: Rect) -> Rect {
    let (st, size) = (tree.style(root), tree.measured(root));
    let side = |len: Length, own: u32, room: u32| match len {
        Length::Fixed(_) | Length::Content => own,
        Length::Fill(_) => room,
        p @ (Length::Percent(_) | Length::PercentBasisPoints(_)) => p.percent_of(room).unwrap_or(0),
    };
    let held = st.clamp(Size::new(
        side(st.width, size.w, bounds.w),
        side(st.height, size.h, bounds.h),
    ));
    Rect::new(bounds.x, bounds.y, held.w, held.h)
}

/// Measures the tree under `root` and places it: `root` gets `bounds` where it fills or asks for a percent, its own size
/// otherwise, at the corner of `bounds`. Only what changed is looked at, in a tree that says what did ([`mark`]).
/// A percent- or fill-height subtree root uses these bounds as its independent
/// basis. If the root's rectangle changes, or its independent height basis may
/// differ, a retained tree keeps the placement path to its parent dirty so a
/// later whole-tree layout restores the parent-derived geometry.
pub fn layout<T: Nodes>(tree: &mut T, root: T::Id, bounds: Rect) {
    layout_with_resolved(tree, root, bounds, None);
}

/// Why an opt-in definite root-grid layout could not begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtendedLayoutError {
    /// This initial API requires a fixed-width and fixed-height root grid whose
    /// column count matches the template, without dense rows.
    UnsupportedRoot,
    /// Axis validation or caller-owned workspace capacity failed.
    Workspace(BatchError),
    /// A wide grid has no template, a template does not name one node of this tree,
    /// or the same node was supplied twice.
    InvalidTemplate,
    /// A grid item exceeds the supported columns or rows, or its multi-row
    /// span extends beyond the first sixteen columns.
    InvalidSpan,
    /// A caller-owned wide cursor or look-ahead slice is too short.
    WideWorkspace,
}

/// Borrowed track templates for an opt-in root grid.
#[derive(Clone, Copy, Debug)]
pub struct ExtendedTracks<'a> {
    /// Column tracks; their count must equal the root style's `cols`.
    pub columns: &'a [GridTrack],
    /// Explicit row tracks; at least one is required.
    pub rows: &'a [GridTrack],
}

/// The minimum caller-owned storage for an extended-grid layout, in slice entries.
///
/// This is only a capacity calculation. It does not validate the tree, tracks,
/// spans, or template mappings, so sufficient storage does not imply layout succeeds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExtendedRequirements {
    /// Number of `u32` output entries.
    pub output: usize,
    /// Number of [`Scratch`] entries.
    pub scratch: usize,
    /// Number of [`ExtendedIndexSlot`] entries for the indexed multi-template API.
    /// The single-root and unindexed APIs do not need an index.
    pub index: usize,
}

impl ExtendedRequirements {
    fn add_tracks(&mut self, tracks: ExtendedTracks<'_>) -> Result<(), BatchError> {
        let count = self
            .output
            .checked_add(tracks.columns.len())
            .and_then(|n| n.checked_add(tracks.rows.len()))
            .ok_or(BatchError::CountOverflow)?;
        self.output = count;
        self.scratch = count;
        Ok(())
    }
}

impl ExtendedTracks<'_> {
    /// Minimum output and scratch entries for the single-root API. No index is needed.
    ///
    /// # Errors
    /// Returns [`BatchError::CountOverflow`] if the combined track count does not fit `usize`.
    pub fn requirements(self) -> Result<ExtendedRequirements, BatchError> {
        let mut result = ExtendedRequirements::default();
        result.add_tracks(self)?;
        Ok(result)
    }
}

/// Minimum workspace and index entries for the multi-template APIs, in template order.
/// The result describes capacity only; it does not validate template IDs or tree geometry.
///
/// # Errors
/// Returns [`BatchError::CountOverflow`] if the total track count does not fit `usize`.
pub fn extended_requirements<Id>(
    templates: &[ExtendedTemplate<'_, Id>],
) -> Result<ExtendedRequirements, BatchError> {
    let mut result = ExtendedRequirements {
        index: templates.len(),
        ..ExtendedRequirements::default()
    };
    for template in templates {
        result.add_tracks(template.tracks)?;
    }
    Ok(result)
}

/// Caller-owned sizing storage; each slice needs one entry per track. Use
/// [`ExtendedTracks::requirements`] or [`extended_requirements`] to size it.
#[derive(Debug)]
pub struct ExtendedWorkspace<'a> {
    /// Column widths followed by row heights.
    pub output: &'a mut [u32],
    /// Scratch slots used to resolve the track descriptions.
    pub scratch: &'a mut [Scratch],
}

/// Caller-owned row-span state for the root and a simultaneous look-ahead.
/// Each slice needs at least the root's column count entries. Extra entries
/// are left untouched. Contents of the active entries are scratch.
#[derive(Debug)]
pub struct WideWorkspace<'a, Id> {
    /// State of the active root walk.
    pub columns: &'a mut [WideSpanSlot<Id>],
    /// Ended children in the active walk.
    pub ended: &'a mut [Option<(Id, u32)>],
    /// State of the look-ahead walk.
    pub ahead_columns: &'a mut [WideSpanSlot<Id>],
    /// Ended children in the look-ahead walk.
    pub ahead_ended: &'a mut [Option<(Id, u32)>],
}

#[derive(Clone, Copy)]
struct ResolvedRoot<'a> {
    columns: &'a [u32],
    rows: &'a [u32],
}

/// Lay out a definite root grid using borrowed track templates and workspace.
///
/// This first tree integration accepts one root grid with fixed width and
/// height, a nonempty explicit row template, source-order placement, and
/// start-aligned rows. Column spans and row spans wholly within the first
/// sixteen columns and nested compact layouts are supported. A multi-row span
/// extending beyond column 15 is rejected rather than reduced to one row;
/// single-row items may use wider columns. Extended templates on descendants
/// are not supported.
/// It recomputes the whole subtree on each call (including text settling), so
/// template changes need no extra dirty marking. Compact [`layout`] is unchanged.
///
/// Every root/child constraint, axis and buffer capacity is validated before
/// any node's measured size, rectangle or dirty marks are modified. A failure
/// from the axis batch also leaves `output` and `scratch` untouched. The
/// output holds the column widths followed by row heights; extra slots are not
/// changed. `bounds` supplies the root's position, not its fixed dimensions.
///
/// # Errors
/// Returns [`ExtendedLayoutError`] before modifying tree geometry. Axis or
/// storage preflight failures leave the workspace untouched; an invalid-span
/// error may overwrite workspace with resolved tracks.
pub fn layout_extended<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    tracks: ExtendedTracks<'_>,
    workspace: ExtendedWorkspace<'_>,
) -> Result<(), ExtendedLayoutError> {
    layout_extended_impl(tree, root, bounds, tracks, workspace, None)
}

/// Lay out one definite source-order root grid with caller-owned row-span
/// state beyond column 16. All items must end within the explicit rows.
/// Nested grids continue to use the compact cursor. This does not change the
/// multi-template or toolkit APIs.
///
/// # Errors
/// Returns before any tree geometry is written when validation fails. A short
/// wide workspace is rejected before resolving the track workspace.
pub fn layout_extended_wide<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    tracks: ExtendedTracks<'_>,
    workspace: ExtendedWorkspace<'_>,
    wide: WideWorkspace<'_, T::Id>,
) -> Result<(), ExtendedLayoutError> {
    layout_extended_impl(tree, root, bounds, tracks, workspace, Some(wide))
}

fn layout_extended_impl<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    tracks: ExtendedTracks<'_>,
    workspace: ExtendedWorkspace<'_>,
    mut wide: Option<WideWorkspace<'_, T::Id>>,
) -> Result<(), ExtendedLayoutError> {
    let ExtendedTracks { columns, rows } = tracks;
    let ExtendedWorkspace { output, scratch } = workspace;
    if let Some(wide) = wide.as_ref() {
        let count = columns.len();
        if wide.columns.len() < count
            || wide.ended.len() < count
            || wide.ahead_columns.len() < count
            || wide.ahead_ended.len() < count
        {
            return Err(ExtendedLayoutError::WideWorkspace);
        }
    }
    let st = tree.style(root);
    let (Length::Fixed(w), Length::Fixed(h)) = (st.width, st.height) else {
        return Err(ExtendedLayoutError::UnsupportedRoot);
    };
    if st.cols == 0
        || columns.len() != usize::from(st.cols)
        || rows.is_empty()
        || st.dense
        || st.align_content != Justify::Start
    {
        return Err(ExtendedLayoutError::UnsupportedRoot);
    }
    let [l, t, r, b] = st.padding;
    let size = st.clamp(Size::new(
        w.max(l.saturating_add(r)),
        h.max(t.saturating_add(b)),
    ));
    let inner = st.inner(Rect::new(bounds.x, bounds.y, size.w, size.h));
    let axes = [
        GridAxis {
            tracks: columns,
            available: inner.w,
            gap: st.gap,
        },
        GridAxis {
            tracks: rows,
            available: inner.h,
            gap: st.row_gap.unwrap_or(st.gap),
        },
    ];
    let mut extents = [GridExtent {
        occupied: 0,
        unused: 0,
    }; 2];
    extended_grid::size_axes(&axes, output, scratch, &mut extents)
        .map_err(ExtendedLayoutError::Workspace)?;
    let (columns, rest) = output.split_at(columns.len());
    let rows = &rest[..rows.len()];
    if let Some(wide) = wide.as_mut() {
        preflight_wide_grid_spans(tree, root, st, inner, columns, rows, wide)?;
    } else {
        preflight_grid_spans(tree, root, st, inner, columns, rows, false)?;
    }
    let mut node = Some(root);
    while let Some(id) = node {
        tree.set_dirty(id, tree.dirty(id).with(Dirty::ALL));
        node = tree
            .first_child(id)
            .or_else(|| after_subtree(tree, id, root));
    }
    layout_with_resolved_inner(
        tree,
        root,
        bounds,
        Some(ResolvedRoot { columns, rows }),
        &[],
        &[],
        None,
        wide.as_mut(),
    );
    Ok(())
}

/// A caller-owned mapping from one node to its definite grid template.
#[derive(Clone, Copy, Debug)]
pub struct ExtendedTemplate<'a, Id> {
    /// The grid node within the requested subtree.
    pub node: Id,
    /// The node's column and row tracks.
    pub tracks: ExtendedTracks<'a>,
}

/// Failure of the indexed extended-grid entry point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexedExtendedLayoutError {
    /// The caller-owned template index has too few slots.
    IndexTooShort,
    /// The same tree, track, span or sizing error returned by the unindexed API.
    Layout(ExtendedLayoutError),
}

impl From<ExtendedLayoutError> for IndexedExtendedLayoutError {
    fn from(error: ExtendedLayoutError) -> Self {
        Self::Layout(error)
    }
}

/// A caller-owned slot for indexing one extended template. Its contents are
/// scratch and may be changed even if layout fails.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExtendedIndexSlot {
    template: usize,
    offset: usize,
    seen: bool,
}

#[derive(Clone, Copy)]
struct ExtendedIndex<'a, Id> {
    slots: &'a [ExtendedIndexSlot],
    compare: fn(&Id, &Id) -> core::cmp::Ordering,
}

impl<Id: Copy + PartialEq> ExtendedIndex<'_, Id> {
    fn find(&self, templates: &[ExtendedTemplate<'_, Id>], id: Id) -> Option<(usize, usize)> {
        self.slots
            .binary_search_by(|slot| (self.compare)(&templates[slot.template].node, &id))
            .ok()
            .map(|pos| {
                let slot = self.slots[pos];
                (slot.template, slot.offset)
            })
    }
}

/// Indexed variant of [`layout_extended_many`] for trees with ordered node IDs.
///
/// `index` needs at least one slot per template. It is overwritten and sorted
/// on every call; extra slots are unchanged. This builds and validates the index
/// from the actual subtree, not from caller assertions. Tree geometry remains
/// unchanged on any error; as with the unindexed API, sizing workspace may be
/// modified on invalid spans. Index contents may change on any error. When more
/// than one input is invalid, the reported error may differ from the unindexed
/// API. Node IDs must have an `Ord` consistent with their `PartialEq`.
///
/// # Errors
/// Returns the same classes of errors as [`layout_extended_many`], and
/// `IndexTooShort` when the caller's index has fewer slots than templates.
pub fn layout_extended_many_indexed<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    templates: &[ExtendedTemplate<'_, T::Id>],
    workspace: ExtendedWorkspace<'_>,
    index: &mut [ExtendedIndexSlot],
) -> Result<(), IndexedExtendedLayoutError>
where
    T::Id: Ord,
{
    if index.len() < templates.len() {
        return Err(IndexedExtendedLayoutError::IndexTooShort);
    }
    let index = &mut index[..templates.len()];
    let mut offset = 0usize;
    for (i, entry) in templates.iter().enumerate() {
        index[i] = ExtendedIndexSlot {
            template: i,
            offset,
            seen: false,
        };
        offset = offset
            .checked_add(entry.tracks.columns.len())
            .and_then(|n| n.checked_add(entry.tracks.rows.len()))
            .ok_or(ExtendedLayoutError::Workspace(BatchError::CountOverflow))?;
    }
    index.sort_unstable_by(|a, b| templates[a.template].node.cmp(&templates[b.template].node));
    if index
        .windows(2)
        .any(|p| templates[p[0].template].node == templates[p[1].template].node)
    {
        return Err(ExtendedLayoutError::InvalidTemplate.into());
    }
    let mut node = Some(root);
    while let Some(id) = node {
        match index.binary_search_by(|slot| templates[slot.template].node.cmp(&id)) {
            Ok(pos) => index[pos].seen = true,
            Err(_) if tree.style(id).cols > 8 => {
                return Err(ExtendedLayoutError::InvalidTemplate.into());
            }
            Err(_) => {}
        }
        node = tree
            .first_child(id)
            .or_else(|| after_subtree(tree, id, root));
    }
    if index.iter().any(|slot| !slot.seen) {
        return Err(ExtendedLayoutError::InvalidTemplate.into());
    }
    layout_extended_many_inner(
        tree,
        root,
        bounds,
        templates,
        workspace,
        Some(ExtendedIndex {
            slots: index,
            compare: T::Id::cmp,
        }),
    )
    .map_err(IndexedExtendedLayoutError::Layout)
}

/// Lay out a subtree with caller-supplied templates for any number of its grids.
///
/// Every template must name a distinct node in the subtree and have fixed width
/// and height, non-dense source-order placement and start-aligned rows. A grid
/// with more than eight columns must have a template. Other grids use compact
/// tracks unless explicitly listed. Multi-row spans must fit within the first
/// sixteen columns; single-row items may use wider columns. Each listed grid's
/// in-flow items must fit its explicit rows and columns; implicit rows are
/// rejected rather than silently substituted.
///
/// Output and scratch each need the sum of all template column and row counts,
/// in template order. The number of templates is bounded only by these caller
/// slices and the tree. The entire tree is preflighted before measurement,
/// placement or dirty marking; failures never change tree geometry. Buffer
/// contents can change on an invalid-span error. This performs a full subtree
/// recomputation and does not change the compact node representation.
///
/// # Errors
/// Returns an error before tree writes for unsupported templates, missing or
/// duplicate mappings, invalid spans, axes, or insufficient workspace.
pub fn layout_extended_many<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    templates: &[ExtendedTemplate<'_, T::Id>],
    workspace: ExtendedWorkspace<'_>,
) -> Result<(), ExtendedLayoutError> {
    layout_extended_many_inner(tree, root, bounds, templates, workspace, None)
}

fn layout_extended_many_inner<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    templates: &[ExtendedTemplate<'_, T::Id>],
    workspace: ExtendedWorkspace<'_>,
    index: Option<ExtendedIndex<'_, T::Id>>,
) -> Result<(), ExtendedLayoutError> {
    let ExtendedWorkspace { output, scratch } = workspace;
    let mut total = 0usize;
    for (i, entry) in templates.iter().enumerate() {
        if index.is_none() && templates[..i].iter().any(|other| other.node == entry.node) {
            return Err(ExtendedLayoutError::InvalidTemplate);
        }
        let mut found = index.is_some();
        let mut node = if found { None } else { Some(root) };
        while let Some(id) = node {
            if id == entry.node {
                found = true;
                break;
            }
            node = tree
                .first_child(id)
                .or_else(|| after_subtree(tree, id, root));
        }
        if !found {
            return Err(ExtendedLayoutError::InvalidTemplate);
        }
        let st = tree.style(entry.node);
        let (Length::Fixed(w), Length::Fixed(h)) = (st.width, st.height) else {
            return Err(ExtendedLayoutError::UnsupportedRoot);
        };
        if st.cols == 0
            || st.dense
            || st.align_content != Justify::Start
            || st.max_lines != 0
            || entry.tracks.columns.len() != usize::from(st.cols)
            || entry.tracks.rows.is_empty()
            || (entry.node != root && st.shrink != 0)
        {
            return Err(ExtendedLayoutError::UnsupportedRoot);
        }
        let [l, t, r, b] = st.padding;
        let size = st.clamp(Size::new(
            w.max(l.saturating_add(r)),
            h.max(t.saturating_add(b)),
        ));
        let inner = st.inner(Rect::new(0, 0, size.w, size.h));
        let axes = [
            GridAxis {
                tracks: entry.tracks.columns,
                available: inner.w,
                gap: st.gap,
            },
            GridAxis {
                tracks: entry.tracks.rows,
                available: inner.h,
                gap: st.row_gap.unwrap_or(st.gap),
            },
        ];
        extended_grid::preflight_axes(&axes, usize::MAX, usize::MAX, 2)
            .map_err(ExtendedLayoutError::Workspace)?;
        total = total
            .checked_add(entry.tracks.columns.len())
            .and_then(|n| n.checked_add(entry.tracks.rows.len()))
            .ok_or(ExtendedLayoutError::Workspace(BatchError::CountOverflow))?;
    }
    if output.len() < total {
        return Err(ExtendedLayoutError::Workspace(BatchError::OutputTooShort));
    }
    if scratch.len() < total {
        return Err(ExtendedLayoutError::Workspace(BatchError::ScratchTooShort));
    }
    let mut node = if index.is_some() { None } else { Some(root) };
    while let Some(id) = node {
        if tree.style(id).cols > 8 && !templates.iter().any(|entry| entry.node == id) {
            return Err(ExtendedLayoutError::InvalidTemplate);
        }
        node = tree
            .first_child(id)
            .or_else(|| after_subtree(tree, id, root));
    }
    let mut offset = 0;
    for entry in templates {
        let st = tree.style(entry.node);
        let (Length::Fixed(w), Length::Fixed(h)) = (st.width, st.height) else {
            unreachable!()
        };
        let [l, t, r, b] = st.padding;
        let size = st.clamp(Size::new(
            w.max(l.saturating_add(r)),
            h.max(t.saturating_add(b)),
        ));
        let inner = st.inner(Rect::new(0, 0, size.w, size.h));
        let axes = [
            GridAxis {
                tracks: entry.tracks.columns,
                available: inner.w,
                gap: st.gap,
            },
            GridAxis {
                tracks: entry.tracks.rows,
                available: inner.h,
                gap: st.row_gap.unwrap_or(st.gap),
            },
        ];
        let count = entry.tracks.columns.len() + entry.tracks.rows.len();
        let mut extents = [GridExtent {
            occupied: 0,
            unused: 0,
        }; 2];
        extended_grid::size_axes(
            &axes,
            &mut output[offset..offset + count],
            &mut scratch[offset..offset + count],
            &mut extents,
        )
        .expect("preflighted axes");
        let (widths, rows) = output[offset..offset + count].split_at(entry.tracks.columns.len());
        preflight_grid_spans(tree, entry.node, st, inner, widths, rows, true)?;
        offset += count;
    }
    let mut node = Some(root);
    while let Some(id) = node {
        tree.set_dirty(id, tree.dirty(id).with(Dirty::ALL));
        node = tree
            .first_child(id)
            .or_else(|| after_subtree(tree, id, root));
    }
    layout_with_resolved_many(tree, root, bounds, templates, output, index);
    Ok(())
}

// Use the production placement cursor so validation follows the same occupied
// columns as layout. The compact cursor only tracks multi-row occupancy in the
// first 16 columns; a one-row item outside that range needs no such state.
fn preflight_grid_spans<T: Nodes>(
    tree: &T,
    node: T::Id,
    st: Style,
    inner: Rect,
    widths: &[u32],
    rows: &[u32],
    require_explicit_rows: bool,
) -> Result<(), ExtendedLayoutError> {
    let batch = Batch::new();
    let kids = Kids {
        tree,
        parent: node,
        dense: false,
        batch: &batch,
    };
    let wrap = st.wrapping(false);
    let cols = wrap.cols(&kids, inner.w, false, Some(inner.h));
    let view = GridView::borrowed(&cols, widths)
        .expect("preflighted columns")
        .with_rows(rows);
    let mut cursor = Cursor::new();
    while let Some(slot) = wrap.next_in(&kids, inner.w, view, &mut cursor) {
        let item = tree.style(slot.id);
        let first = cursor.lines().saturating_sub(1);
        if u32::from(item.span.max(1)) > u32::from(st.cols)
            || (require_explicit_rows
                && first
                    .checked_add(u32::from(item.row_span.max(1)))
                    .is_none_or(|end| end > rows.len() as u32))
            || (item.row_span > 1 && !cursor.tracked_grid_span())
        {
            return Err(ExtendedLayoutError::InvalidSpan);
        }
    }
    Ok(())
}

fn preflight_wide_grid_spans<T: Nodes>(
    tree: &T,
    node: T::Id,
    st: Style,
    inner: Rect,
    widths: &[u32],
    rows: &[u32],
    wide: &mut WideWorkspace<'_, T::Id>,
) -> Result<(), ExtendedLayoutError> {
    let batch = Batch::new();
    let kids = Kids {
        tree,
        parent: node,
        dense: false,
        batch: &batch,
    };
    let wrap = st.wrapping(false);
    let grid = wrap.cols(&kids, inner.w, false, Some(inner.h));
    let view = GridView::borrowed(&grid, widths)
        .expect("preflighted columns")
        .with_rows(rows);
    let mut cursor =
        WideCursor::new(st.cols, wide.columns, wide.ended).expect("preflighted wide storage");
    while let Some(slot) = cursor.next(&wrap, &kids, inner.w, view) {
        while cursor.take_ended().is_some() {}
        let item = tree.style(slot.id);
        let first = cursor.cursor.lines().saturating_sub(1);
        if u32::from(item.span.max(1)) > u32::from(st.cols)
            || first
                .checked_add(u32::from(item.row_span.max(1)))
                .is_none_or(|end| end > rows.len() as u32)
        {
            return Err(ExtendedLayoutError::InvalidSpan);
        }
    }
    Ok(())
}

fn layout_with_resolved<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    resolved: Option<ResolvedRoot<'_>>,
) {
    layout_with_resolved_inner(tree, root, bounds, resolved, &[], &[], None, None);
}

fn layout_with_resolved_many<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    templates: &[ExtendedTemplate<'_, T::Id>],
    output: &[u32],
    index: Option<ExtendedIndex<'_, T::Id>>,
) {
    layout_with_resolved_inner(tree, root, bounds, None, templates, output, index, None);
}

#[allow(clippy::too_many_arguments)] // Separate slices let compact monomorphizations drop unused inputs.
fn layout_with_resolved_inner<T: Nodes>(
    tree: &mut T,
    root: T::Id,
    bounds: Rect,
    resolved: Option<ResolvedRoot<'_>>,
    templates: &[ExtendedTemplate<'_, T::Id>],
    output: &[u32],
    index: Option<ExtendedIndex<'_, T::Id>>,
    mut wide: Option<&mut WideWorkspace<'_, T::Id>>,
) {
    // A subtree root resolves percentages and fill against these bounds,
    // independently of its real parent. Revisit that context even when its
    // rectangle happens to match the preceding whole-tree placement.
    let has_parent = tree.parent(root).is_some();
    let original_rect = tree.rect(root);
    let subtree_context = has_parent
        && (tree.style(root).height.is_percent()
            || matches!(tree.style(root).height, Length::Fill(_)));
    if subtree_context {
        add(tree, root, Dirty::PLACE);
        if tree.dirty(root).any(Dirty::PERCENT_COLUMN) {
            invalidate_percent_height_descendants(tree, root);
        }
    }
    // Nothing marked and the same bounds: everything is where it was put.
    if !tree.dirty(root).any(Dirty::WORK) && root_rect(tree, root, bounds) == tree.rect(root) {
        return;
    }
    // A root that follows the bounds and is not as wide as it was: what wraps at a width that hangs on it is measured again.
    let turned = top_width(tree, root, bounds.w).is_some_and(|w| w != tree.rect(root).w);
    let met = measure_walk(tree, root, false, Some(bounds.w), turned);
    put(tree, root, root_rect(tree, root, bounds));
    // With no wrapping row waiting for its width, this is the last walk: it clears the marks as it goes.
    place_walk_resolved(
        tree,
        root,
        !met.soft,
        resolved,
        templates,
        output,
        index,
        wide.as_deref_mut(),
    );
    if !met.soft {
        if subtree_context || (has_parent && tree.rect(root) != original_rect) {
            mark_subtree_context(tree, root);
        }
        return;
    }
    // A wrapping row was measured as one line. Now that it has a width, it is measured again at that, and what its new height
    // moves is placed again. Once settles every tree the tests know; a second round is there for a row whose width hangs on
    // its own height through a box with a ratio. More would chase a layout that does not settle.
    for _ in 0..2 {
        if !measure_walk(tree, root, true, Some(bounds.w), false).resized {
            break;
        }
        put(tree, root, root_rect(tree, root, bounds));
        place_walk_resolved(
            tree,
            root,
            false,
            resolved,
            templates,
            output,
            index,
            wide.as_deref_mut(),
        );
    }
    clear(tree, root);
    if subtree_context || (has_parent && tree.rect(root) != original_rect) {
        mark_subtree_context(tree, root);
    }
}

// A later whole-tree layout must restore the parent-derived basis after a
// subtree was laid out with independent bounds. Keep only the necessary
// placement path dirty; the subtree's geometry remains the requested result.
fn mark_subtree_context<T: Nodes>(tree: &mut T, root: T::Id) {
    add(tree, root, Dirty::PLACE);
    let mut parent = tree.parent(root);
    if let Some(id) = parent {
        // The child's own rectangle may differ from its whole-tree placement;
        // only its immediate parent can recompute that rectangle.
        add(tree, id, Dirty::PLACE.with(Dirty::BELOW));
        parent = tree.parent(id);
    }
    while let Some(id) = parent {
        add(tree, id, Dirty::BELOW);
        parent = tree.parent(id);
    }
}

/// `r` moved by `(dx, dy)`, or `None` when that is not surely where a placing puts it: positions are held to what an `i32`
/// holds, so a box with an edge at that limit, before or after, has lost how far out it really was.
fn moved(r: Rect, dx: i32, dy: i32) -> Option<Rect> {
    let limit = i64::from(i32::MAX);
    let within = |at: i32, len: u32| at > i32::MIN && i64::from(at) + i64::from(len) < limit;
    let (x, y) = (r.x.checked_add(dx)?, r.y.checked_add(dy)?);
    (within(r.x, r.w) && within(r.y, r.h) && within(x, r.w) && within(y, r.h))
        .then_some(Rect::new(x, y, r.w, r.h))
}

/// Whether the inside of box `id`, which is at `at`, moves by `(dx, dy)` when the box does: not when its padding carries an
/// edge of it to the limit of an `i32`, where it is held.
fn inside_moves<T: Nodes>(tree: &T, id: T::Id, at: Rect, dx: i32, dy: i32) -> bool {
    let st = tree.style(id);
    let Some(to) = moved(at, dx, dy) else {
        return false;
    };
    let was = st.inner(at);
    moved(was, dx, dy) == Some(st.inner(to))
}

/// Moves everything under `id` (which was at `old`) by `(dx, dy)`, if all of it can be ([`moved`]); else nothing is touched.
fn carry<T: Nodes>(tree: &mut T, id: T::Id, old: Rect, dx: i32, dy: i32) -> bool {
    let first = tree.first_child(id);
    if first.is_some() && !inside_moves(tree, id, old, dx, dy) {
        return false;
    }
    let mut cur = first;
    while let Some(c) = cur {
        let at = tree.rect(c);
        if moved(at, dx, dy).is_none() {
            return false;
        }
        cur = match tree.first_child(c) {
            Some(k) => {
                if !inside_moves(tree, c, at, dx, dy) {
                    return false;
                }
                Some(k)
            }
            None => after_subtree(tree, c, id),
        };
    }
    let mut cur = first;
    while let Some(c) = cur {
        if let Some(to) = moved(tree.rect(c), dx, dy) {
            tree.set_rect(c, to);
        }
        cur = match tree.first_child(c) {
            Some(k) => Some(k),
            None => after_subtree(tree, c, id),
        };
    }
    true
}

/// Puts `id` at `rect`. A box that only moved, with nothing marked in it, takes what is in it along; any other box that is
/// not where or what it was has its children placed again.
fn put<T: Nodes>(tree: &mut T, id: T::Id, rect: Rect) {
    let old = tree.rect(id);
    if old == rect {
        return;
    }
    tree.set_rect(id, rect);
    let d = tree.dirty(id);
    if d.any(Dirty::PLACE) {
        return;
    }
    if !d.any(Dirty::WORK)
        && (old.w, old.h) == (rect.w, rect.h)
        && let (Some(dx), Some(dy)) = (rect.x.checked_sub(old.x), rect.y.checked_sub(old.y))
        && moved(old, dx, dy).is_some()
        && carry(tree, id, old, dx, dy)
    {
        return;
    }
    tree.set_dirty(id, d.with(Dirty::PLACE));
}

/// Clears the marks of what was laid out; where the wrapping rows are stays.
fn clear<T: Nodes>(tree: &mut T, root: T::Id) {
    let mut cur = Some(root);
    while let Some(id) = cur {
        let d = tree.dirty(id);
        if d.idle() {
            cur = after_subtree(tree, id, root);
            continue;
        }
        if d.any(Dirty::WORK) {
            tree.set_dirty(id, d.without(Dirty::WORK));
        }
        cur = match tree.first_child(id) {
            Some(c) => Some(c),
            None => after_subtree(tree, id, root),
        };
    }
}

/// Measures `id` and what is under it, every node after its children, and keeps the sizes ([`Nodes::set_measured`]); gives the
/// size of `id`. A fill and a percent count as their content here: what they come to is known when their parent is placed. A
/// wrapping row without a width of its own is measured as one line ([`layout`] measures it again once it has one).
pub fn measure<T: Nodes>(tree: &mut T, id: T::Id) -> Size {
    measure_walk(tree, id, false, None, false);
    tree.measured(id)
}

/// Whether the measuring walk goes into a node with the marks `d`: `under` says a style above it changed (or the bounds
/// did). Width-following flows are measured again; column summaries also travel to a changed parent after reparenting.
const fn enters(d: Dirty, under: bool) -> bool {
    d.any(Dirty::MEASURE) || (under && d.any(Dirty::FLOWS.with(Dirty::PERCENT_COLUMN)))
}

/// Whether what wraps under the row `id` (marks `d`) is measured again for a change of one of its children: in a row
/// the width of one child hangs on the styles of the others.
fn shares_again<T: Nodes>(tree: &T, id: T::Id, d: Dirty) -> bool {
    if !(d.any(Dirty::BELOW) && d.any(Dirty::FLOWS)) || tree.style(id).axis != Axis::Row {
        return false;
    }
    let mut c = tree.first_child(id);
    while let Some(ci) = c {
        if tree.dirty(ci).any(Dirty::OWN) {
            return true;
        }
        c = tree.next_sibling(ci);
    }
    false
}

/// The first node to measure under `id`: down through first children, as far as something is marked. `under` is the
/// topmost node on the way whose own style changed, and is set by the first such node met.
fn first_leaf<T: Nodes>(tree: &T, mut id: T::Id, under: &mut Option<T::Id>) -> T::Id {
    loop {
        let d = tree.dirty(id);
        if !enters(d, under.is_some()) {
            return id;
        }
        if under.is_none() && (d.any(Dirty::OWN) || shares_again(tree, id, d)) {
            *under = Some(id);
        }
        match tree.first_child(id) {
            Some(c) => id = c,
            None => return id,
        }
    }
}

/// Measures what is marked under `top`, children before parents, and marks what its new sizes ask to be placed. `placed`
/// says the nodes have rectangles from a placing of this same layout, so a wrapping row can be measured at the width it was
/// given. `room` is the width of the bounds `top` is laid out in, if that is known, and `turned` says `top` is given
/// another width than it had.
fn measure_walk<T: Nodes>(
    tree: &mut T,
    top: T::Id,
    placed: bool,
    room: Option<u32>,
    turned: bool,
) -> Met {
    let mut met = Met::default();
    let mut under = turned.then_some(top);
    let mut id = first_leaf(tree, top, &mut under);
    loop {
        let d = tree.dirty(id);
        // A node that is only above something that changed, and that no child asked to place its children again, has children
        // of the sizes and the styles it was measured from: it comes to the size it has, and so does what is above it that
        // nothing else was changed under. (A child that changed, or came out another size, asks its parent to place.)
        let settled = d.without(Dirty::BELOW).idle();
        // Under a style that changed, what wraps at a width the styles give is measured again, and the boxes down to it.
        let again = under.is_some() && d.any(Dirty::FLOWS);
        if (d.any(Dirty::MEASURE) && !settled) || again {
            let one = measure_one(tree, id, placed, top, room);
            met.soft |= one.soft;
            met.resized |= one.resized;
            let parent = if id == top { None } else { tree.parent(id) };
            // Where the wrapping rows are is found again each time: the mark is kept by a row and by what has one under it.
            let soft = one.soft || d.any(Dirty::SOFT_NOW);
            let mut now = d.without(Dirty::SOFT).without(Dirty::SOFT_NOW);
            if soft {
                now = now.with(Dirty::SOFT);
            }
            // Where those with a known width are stays marked above them once it is; a leaf says it of itself alone.
            if one.flows {
                now = now.with(Dirty::FLOWS);
            } else if tree.first_child(id).is_none() {
                now = now.without(Dirty::FLOWS);
            }
            let style = tree.style(id);
            if style.wraps_column() && style.height.is_percent() {
                now = now.with(Dirty::PERCENT_COLUMN);
            }
            // A node that changed has its children placed. So has its parent: the length of a child is the parent's to share
            // out, and a child of another size moves the ones next to it.
            if d.any(Dirty::OWN) {
                now = now.with(Dirty::PLACE);
            }
            if now != d {
                tree.set_dirty(id, now);
            }
            if let Some(p) = parent {
                let mut marks = Dirty::CLEAN;
                if soft {
                    marks = marks.with(Dirty::SOFT_NOW);
                }
                // A source-order content grid can contribute a minimum cross width
                // directly from its tracks and children during its parent's placement
                // (see `child_of`). That minimum may change even if the grid's
                // measured size does not, for example when a ratio fixes its width.
                let grid_min_changed = d.any(Dirty::PLACE)
                    && style.cols > 0
                    && !style.dense
                    && style.width == Length::Content
                    && tree.style(p).axis == Axis::Column;
                if one.resized || d.any(Dirty::OWN) || grid_min_changed {
                    marks = marks.with(Dirty::PLACE);
                }
                add(tree, p, marks);
                // Where it is, for a later change of a style above it. Asked of every one that has the mark, not only of one
                // that just got it: a box moved under another parent brings its mark along.
                // (A tree that keeps no marks has none to bring.)
                for summary in [Dirty::FLOWS, Dirty::PERCENT_COLUMN] {
                    if now.any(summary) && tree.dirty(id).any(summary) {
                        let mut up = Some(p);
                        while let Some(u) = up {
                            let du = tree.dirty(u);
                            if du.any(summary) {
                                break;
                            }
                            tree.set_dirty(u, du.with(summary));
                            up = if u == top { None } else { tree.parent(u) };
                        }
                    }
                }
            }
        }
        // Refresh summaries bottom-up along the changed path. In particular,
        // a removed or restyled last flow must stop marking its ancestors.
        let mut current = tree.dirty(id);
        if current.any(Dirty::PERCENT_COLUMN) && (d.any(Dirty::MEASURE) || under.is_some()) {
            let style = tree.style(id);
            let mut found = style.wraps_column() && style.height.is_percent();
            let mut child = tree.first_child(id);
            while !found {
                let Some(c) = child else { break };
                found = tree.dirty(c).any(Dirty::PERCENT_COLUMN);
                child = tree.next_sibling(c);
            }
            if !found {
                current = current.without(Dirty::PERCENT_COLUMN);
                tree.set_dirty(id, current);
            }
        }
        // A reparented clean subtree carries its summary bit. Propagate it
        // to the new ancestors without remeasuring its unchanged contents.
        if current.any(Dirty::PERCENT_COLUMN)
            && id != top
            && let Some(p) = tree.parent(id)
        {
            add(tree, p, Dirty::PERCENT_COLUMN);
        }
        if under == Some(id) {
            under = None;
        }
        if id == top {
            return met;
        }
        id = match tree.next_sibling(id) {
            Some(next) => first_leaf(tree, next, &mut under),
            None => match tree.parent(id) {
                Some(p) => p,
                None => return met,
            },
        };
    }
}

/// Measures `id` from the sizes of its children.
fn measure_one<T: Nodes>(
    tree: &mut T,
    id: T::Id,
    placed: bool,
    top: T::Id,
    room: Option<u32>,
) -> Met {
    let st = tree.style(id);
    let first = first_in(tree, id);
    let mut soft = st.soft() && first.is_some();
    let mut flows = false;
    // The width it will be given, where the styles above say so: then it is measured at that, once.
    let given = if soft {
        width_given(tree, id, top, room)
    } else {
        None
    };
    if given.is_some() {
        (soft, flows) = (false, true);
    }
    let content = if first.is_none() {
        let [l, _, r, _] = st.padding;
        let inside = |w: u32| w.saturating_sub(l.saturating_add(r));
        // As a wrapping row: its own width if that is fixed, else the one the styles above give it or the one it was given,
        // else the most it may be.
        let fixed = matches!(st.width, Length::Fixed(_));
        // Most leaves do not wrap, and those are not asked where their width comes from: one that did the last time is.
        let did = !fixed && tree.dirty(id).any(Dirty::FLOWS);
        let mut given = if did {
            width_given(tree, id, top, room)
        } else {
            None
        };
        let width = match (st.width, given) {
            (Length::Fixed(w), _) | (_, Some(w)) => w,
            _ if placed => tree.rect(id).w,
            _ => st.max.w,
        };
        match tree.content_at(id, inside(width)) {
            Some(flowed) => {
                if !fixed && !did {
                    given = width_given(tree, id, top, room);
                }
                (soft, flows) = (!fixed && given.is_none(), given.is_some());
                match given {
                    Some(w) if w != width => tree.content_at(id, inside(w)).unwrap_or(flowed),
                    _ => flowed,
                }
            }
            None => tree.content(id),
        }
    } else if st.wraps() {
        if st.packs() {
            pack(tree, id, st.cols);
        }
        let [l, _, r, _] = st.padding;
        // Its own width if that is fixed, else the one it was given, else one line, held to the most it may be.
        let (avail, natural) = match st.width {
            Length::Fixed(w) => (w, false),
            _ if soft && placed => (tree.rect(id).w, false),
            _ => match given {
                Some(w) => (w, false),
                None => (st.max.w, true),
            },
        };
        let avail = avail.saturating_sub(l.saturating_add(r));
        let batch = Batch::new();
        let kids = Kids {
            tree: &*tree,
            parent: id,
            dense: packed(&*tree, id, &st),
            batch: &batch,
        };
        if st.wraps_column() {
            // Both the wrap height and any definite cross width are imposed by the style;
            // only an indefinite cross width contributes to the measured container size.
            let height =
                crate::wrap::column_wrap_limit(st.height, st.min.h, st.max.h).unwrap_or(u32::MAX);
            let [_, t, _, b] = st.padding;
            let padding = t.saturating_add(b);
            let height = st.clamp(Size::new(0, height.max(padding))).h;
            let size = st.wrapping(false).size(
                &ColumnCells::new(&kids, None)
                    .with_height(
                        matches!(st.height, Length::Fixed(_))
                            .then_some(height.saturating_sub(padding)),
                    )
                    .with_fractional(st.justify == Justify::Start),
                height.saturating_sub(padding),
                false,
            );
            Size::new(size.h, size.w)
        } else {
            st.wrapping(kids.dense).size(&kids, avail, natural)
        }
    } else {
        let mut all = Extent::default();
        let mut c = first;
        while let Some(ci) = c {
            c = tree.next_sibling(ci);
            let cs = tree.style(ci);
            if cs.pin != Pin::Flow {
                continue;
            }
            let row = st.axis == Axis::Row;
            // Across a row: the top and bottom margins (only a row lines up).
            let across = (cs.auto_margin[1], cs.auto_margin[3]);
            let lined = crate::flex::lined(row, align_of(cs.align_self, st.align), across);
            let size = tree.measured(ci);
            // Without text its bottom edge is its baseline, as where it is placed.
            let base = lined.then(|| tree.baseline(ci).unwrap_or(size.h));
            all.add(st.axis, size, cs.margin, base);
        }
        all.size(st.axis, st.gap)
    };
    let [l, t, r, b] = st.padding;
    let mut w = match st.width {
        // A box is never smaller than its own padding.
        Length::Fixed(w) => w.max(l.saturating_add(r)),
        _ => content.w.saturating_add(l).saturating_add(r),
    };
    let mut h = match st.height {
        Length::Fixed(h) => h.max(t.saturating_add(b)),
        _ => content.h.saturating_add(t).saturating_add(b),
    };
    // One side with a length and the other without: the ratio says what the other is.
    match (st.width, st.height) {
        // (And that side too is never under its padding: it is placed so, and what is above it counts on that.)
        (Length::Fixed(_), Length::Content) => {
            h = by_ratio(st.ratio, w, true).map_or(h, |h| h.max(t.saturating_add(b)));
        }
        (Length::Content, Length::Fixed(_)) => {
            w = by_ratio(st.ratio, h, false).map_or(w, |w| w.max(l.saturating_add(r)));
        }
        _ => {}
    }
    let size = st.clamp(Size::new(w, h));
    let resized = tree.measured(id) != size;
    tree.set_measured(id, size);
    Met {
        soft,
        resized,
        flows,
    }
}

/// Puts `id` at `rect` and what is under it inside it, every node before its children. The tree must have been measured
/// ([`measure`]). The marks of what is placed are cleared.
pub fn place<T: Nodes>(tree: &mut T, id: T::Id, rect: Rect) {
    put(tree, id, rect);
    place_walk(tree, id, true);
}

/// Places the children of every box under `top` (which has its rectangle) that is marked for it, parents before children.
/// `last` clears the marks on the way.
fn place_walk<T: Nodes>(tree: &mut T, top: T::Id, last: bool) {
    place_walk_resolved(tree, top, last, None, &[], &[], None, None);
}

// A changed ancestor can alter percentage definiteness even when its rectangle
// stays the same. Revisit only percentage-height chains, not unrelated subtrees.
fn invalidate_percent_height_descendants<T: Nodes>(tree: &mut T, top: T::Id) {
    let mut cur = tree.first_child(top);
    while let Some(id) = cur {
        let dirty = tree.dirty(id);
        if dirty.any(Dirty::PERCENT_COLUMN) && tree.style(id).height.is_percent() {
            let own = dirty.any(Dirty::OWN);
            add(tree, id, Dirty::PLACE);
            // An independently changed child will propagate when visited.
            // Avoid repeatedly traversing the same chain on an all-dirty tree.
            cur = if own {
                after_subtree(tree, id, top)
            } else {
                tree.first_child(id)
                    .or_else(|| after_subtree(tree, id, top))
            };
        } else {
            cur = after_subtree(tree, id, top);
        }
    }
}

#[allow(clippy::too_many_arguments)] // See layout_with_resolved_inner.
fn place_walk_resolved<T: Nodes>(
    tree: &mut T,
    top: T::Id,
    last: bool,
    resolved: Option<ResolvedRoot<'_>>,
    templates: &[ExtendedTemplate<'_, T::Id>],
    output: &[u32],
    index: Option<ExtendedIndex<'_, T::Id>>,
    mut wide: Option<&mut WideWorkspace<'_, T::Id>>,
) {
    let mut cur = Some(top);
    while let Some(id) = cur {
        let d = tree.dirty(id);
        if d.idle() {
            // Nothing is marked in it and it is where it was: so is everything under it.
            cur = after_subtree(tree, id, top);
            continue;
        }
        if d.any(Dirty::OWN) && d.any(Dirty::PERCENT_COLUMN) {
            invalidate_percent_height_descendants(tree, id);
        }
        if d.any(Dirty::PLACE) {
            let mut offset = 0;
            let mut selected = if id == top { resolved } else { None };
            if let Some(index) = index {
                if let Some((i, offset)) = index.find(templates, id) {
                    let entry = &templates[i];
                    let c = entry.tracks.columns.len();
                    let n = c + entry.tracks.rows.len();
                    selected = Some(ResolvedRoot {
                        columns: &output[offset..offset + c],
                        rows: &output[offset + c..offset + n],
                    });
                }
            } else {
                for entry in templates {
                    let c = entry.tracks.columns.len();
                    let n = c + entry.tracks.rows.len();
                    if entry.node == id {
                        selected = Some(ResolvedRoot {
                            columns: &output[offset..offset + c],
                            rows: &output[offset + c..offset + n],
                        });
                        break;
                    }
                    offset += n;
                }
            }
            place_children_resolved(
                tree,
                id,
                top,
                selected,
                if id == top { wide.as_deref_mut() } else { None },
            );
        }
        if last && d.any(Dirty::WORK) {
            tree.set_dirty(id, d.without(Dirty::WORK));
        }
        cur = match tree.first_child(id) {
            Some(c) => Some(c),
            None => after_subtree(tree, id, top),
        };
    }
}

/// Gives every child of `id` its rectangle inside the one `id` has: those in the flow, then those pinned to a corner.
fn place_children_resolved<T: Nodes>(
    tree: &mut T,
    id: T::Id,
    top: T::Id,
    resolved: Option<ResolvedRoot<'_>>,
    wide: Option<&mut WideWorkspace<'_, T::Id>>,
) {
    if tree.first_child(id).is_none() {
        return;
    }
    let st = tree.style(id);
    let inner = st.inner(tree.rect(id));
    if let Some(first) = first_in(tree, id) {
        if st.wraps_column() {
            place_column_wrap(tree, id, top, &st, inner);
        } else if st.wraps() {
            place_wrapped_resolved(tree, id, &st, inner, resolved, wide);
        } else {
            place_line(tree, first, &st, inner);
        }
    }
    let mut c = tree.first_child(id);
    while let Some(ci) = c {
        let cs = tree.style(ci);
        if cs.pin != Pin::Flow {
            let size = crate::pin::size(
                cs.pin,
                cs.width,
                cs.height,
                tree.measured(ci),
                Size::new(inner.w, inner.h),
                cs.at,
            );
            put(
                tree,
                ci,
                crate::pin::rect(cs.pin, cs.at, inner, cs.clamp(size)),
            );
        }
        c = tree.next_sibling(ci);
    }
}

/// How many children of a row or a column are kept while it is placed (about 100 bytes of stack each). A longer line reads
/// its children again for each of the three passes, as every line did.
const KEPT: usize = 8;

/// Puts the children of a row or a column, from `first` on, inside `inner`.
fn place_line<T: Nodes>(tree: &mut T, first: T::Id, st: &Style, inner: Rect) {
    let axis = st.axis;
    let (main, cross) = (
        main_of(axis, Size::new(inner.w, inner.h)),
        cross_of(axis, Size::new(inner.w, inner.h)),
    );
    let line = Line {
        axis,
        main,
        cross,
        gap: st.gap,
        justify: st.justify,
        safe: st.safe,
        scrolls: false,
    };
    // The pinned children are passed over as their styles are read: no second look at each child to find that out.
    // What the first children ask is kept, so a short line (most are) reads each style once and not three times.
    let mut sums = Sums::default();
    let mut kept = [None::<(T::Id, Child)>; KEPT];
    let mut count = 0usize;
    let mut needs_final_baseline = false;
    let mut c = Some(first);
    while let Some(ci) = c {
        if let Some(child) = child_of(tree, ci, st, &line) {
            // An intrinsic cross size was measured before flexing; defer that separate measurement problem.
            needs_final_baseline |=
                matches!(st.height, Length::Fixed(_)) && child.needs_final_baseline(axis);
            sums.add(&line, &child);
            if let Some(slot) = kept.get_mut(count) {
                *slot = Some((ci, child));
            }
            count += 1;
        }
        c = tree.next_sibling(ci);
    }
    if count <= KEPT {
        let each = |f: &mut dyn FnMut(&Item)| {
            for (_, child) in kept.iter().flatten() {
                f(&child.item);
            }
        };
        let mut run = line.run(&sums, &each, 0);
        if needs_final_baseline {
            let each_child = |f: &mut dyn FnMut(&Child)| {
                for (_, child) in kept.iter().flatten() {
                    f(child);
                }
            };
            run.resolve_final_baselines(&each_child);
        }
        for (ci, child) in kept.iter().flatten() {
            let at = run.place(child).rect(inner, axis, st.reverse);
            put(tree, *ci, at);
        }
        return;
    }
    let mut run = {
        let tree = &*tree;
        let each = |f: &mut dyn FnMut(&Item)| {
            let mut c = Some(first);
            while let Some(ci) = c {
                if let Some(child) = child_of(tree, ci, st, &line) {
                    f(&child.item);
                }
                c = tree.next_sibling(ci);
            }
        };
        line.run(&sums, &each, 0)
    };
    if needs_final_baseline {
        let each_child = |f: &mut dyn FnMut(&Child)| {
            let mut c = Some(first);
            while let Some(ci) = c {
                if let Some(child) = child_of(tree, ci, st, &line) {
                    f(&child);
                }
                c = tree.next_sibling(ci);
            }
        };
        run.resolve_final_baselines(&each_child);
    }
    let mut c = Some(first);
    while let Some(ci) = c {
        let next = tree.next_sibling(ci);
        if let Some(child) = child_of(tree, ci, st, &line) {
            let at = run.place(&child).rect(inner, axis, st.reverse);
            put(tree, ci, at);
        }
        c = next;
    }
}

/// Percentages need a chain of definite ancestor heights, not merely a
/// finite maximum or a rectangle produced by intrinsic measurement.
fn column_height_is_definite<T: Nodes>(tree: &T, mut id: T::Id, top: T::Id) -> bool {
    loop {
        let height = tree.style(id).height;
        if matches!(height, Length::Fixed(_)) {
            return true;
        }
        // A layout root's percent/fill height is resolved against the supplied
        // bounds, even when it has a parent outside this layout subtree.
        if id == top {
            return height.is_percent() || matches!(height, Length::Fill(_));
        }
        if !height.is_percent() {
            return false;
        }
        let Some(parent) = tree.parent(id) else {
            return false;
        };
        id = parent;
    }
}

/// Places columns using the same wrapping cursor and flex line solver as rows.
fn place_column_wrap<T: Nodes>(tree: &mut T, id: T::Id, top: T::Id, st: &Style, inner: Rect) {
    let batch = Batch::new();
    let wrap = st.wrapping(false);
    let cross = (!matches!(st.width, Length::Content)).then_some(inner.w);
    let height = column_height_is_definite(tree, id, top).then_some(inner.h);
    let (grid, lines) = {
        let kids = Kids {
            tree: &*tree,
            parent: id,
            dense: false,
            batch: &batch,
        };
        let columns = ColumnCells::new(&kids, cross)
            .with_height(height)
            .with_fractional(st.justify == Justify::Start);
        let grid = wrap.cols(&columns, inner.h, false, None);
        let lines = wrap.shifts(&columns, (inner.h, inner.w), &grid, st.align_content);
        (grid, lines)
    };
    let mut cur = Cursor::new();
    let mut flow = None;
    let mut flow_row = 0;
    loop {
        let kids = Kids {
            tree: &*tree,
            parent: id,
            dense: false,
            batch: &batch,
        };
        let columns = ColumnCells::new(&kids, cross)
            .with_height(height)
            .with_fractional(st.justify == Justify::Start);
        let Some(slot) = wrap.next(&columns, inner.h, &grid, &mut cur) else {
            break;
        };
        let (cs, size) = (tree.style(slot.id), tree.measured(slot.id));
        let cell = columns.cell(slot.id);
        let cross_width = cell.size.h;
        let [ml, mt, mr, mb] = cs.margin;
        let (height, y) = if st.justify == Justify::Start && !cur.flexible() {
            (
                if cur.zero_fill() {
                    0
                } else if cur.fractional()
                    && cs.height.is_percent()
                    && slot.x.saturating_add(slot.w) < u32::MAX
                {
                    slot.w.saturating_sub(mt).saturating_sub(mb)
                } else {
                    cell.size.w
                },
                i64::from(slot.x.saturating_add(mt)),
            )
        } else {
            let line = Line {
                axis: Axis::Column,
                main: inner.h,
                cross: slot.line_h,
                gap: wrap.gap,
                justify: st.justify,
                safe: false,
                scrolls: false,
            };
            if cur.lines() != flow_row {
                flow = None;
                flow_row = cur.lines();
            }
            let run = flow.get_or_insert_with(|| {
                wrap.flow_run(&columns, slot.id, cur.remaining() + 1, &line)
            });
            let placed = run.place(&columns.flow_child(slot.id, &columns.cell(slot.id), &line));
            (placed.main, placed.at)
        };
        let fixed = match cs.width {
            Length::Fixed(_) => Some(size.w),
            p if p.is_percent() && cross.is_some() => Some(cross_width),
            _ => None,
        };
        let (width, dx) = in_line(
            align_of(cs.align_self, st.align),
            fixed,
            cross_width,
            slot.line_h,
            ml.saturating_add(mr),
        );
        let x = slot
            .y
            .saturating_add(lines.shift(cur.lines().saturating_sub(1)))
            .saturating_add(if st.wrap_reverse { mr } else { ml })
            .saturating_add(dx);
        let cross = reverse_cross(st.wrap_reverse, inner.w, i64::from(x), width);
        let x = (i64::from(inner.x) + cross).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let y = (i64::from(inner.y) + y).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        put(tree, slot.id, Rect::new(x, y, width, height));
    }
    let mut left = cur.left_out();
    while let Some(k) = left {
        put(tree, k, Rect::new(inner.x, inner.y, 0, 0));
        left = tree.next_sibling(k);
    }
}

/// Width and inline offset of a grid item, including auto margins in the grid's
/// inline direction. Auto margins take the free room before `justify-self` and
/// prevent an intrinsically sized item from stretching. `auto` is (start, end),
/// not physical left and right; the caller maps it through the writing direction.
#[must_use]
pub fn grid_cell_with_auto(
    place: SelfAlign,
    sized: bool,
    own: u32,
    area: u32,
    margins: u32,
    auto: (bool, bool),
) -> (u32, u32) {
    if !auto.0 && !auto.1 {
        return in_cell(place, sized, own, area, margins);
    }
    let (width, _) = in_cell(SelfAlign::Start, sized, own, area, margins);
    let free = area.saturating_sub(margins).saturating_sub(width);
    let offset = match auto {
        (true, true) => free / 2,
        (true, false) => free,
        (false, _) => 0,
    };
    (width, offset)
}

/// Width and inline offset for a grid item with an explicit fixed or percentage
/// width. An explicit width can overflow its grid area; auto margins only consume
/// positive free space. Signed offsets from inline-start allow center and end
/// alignment to place overflowing items before the track.
#[must_use]
pub fn grid_explicit_cell_with_auto(
    place: SelfAlign,
    width: u32,
    area: u32,
    margins: u32,
    auto: (bool, bool),
) -> (u32, i64) {
    let free = i64::from(area) - i64::from(margins) - i64::from(width);
    let offset = match auto {
        (true, true) => free.max(0) / 2,
        (true, false) => free.max(0),
        (false, true) => 0,
        (false, false) => match place {
            SelfAlign::Center => free / 2,
            SelfAlign::End => free,
            _ => 0,
        },
    };
    (width, offset)
}

type AheadStorage<'a, Id> = Option<(&'a mut [WideSpanSlot<Id>], &'a mut [Option<(Id, u32)>])>;

// Keep the compact and lent-wide walkers monomorphized separately: an enum
// holds the larger variant even when an ordinary layout never uses it.
trait GridWalk<Id: Copy> {
    fn cursor(&self) -> &Cursor<Id>;
    fn next<K: Cells<Id = Id>>(
        &mut self,
        wrap: &Wrap,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
    ) -> Option<crate::wrap::Slot<Id>>;
    fn take_ended(&mut self) -> Option<(Id, u32)>;
    fn tracked(&self) -> bool;
    fn stretch_bottom<K: Cells<Id = Id>>(
        &self,
        wrap: &Wrap,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
        id: Id,
        storage: &mut AheadStorage<'_, Id>,
    ) -> Option<u32>
    where
        Id: PartialEq;
}

fn find_span_bottom<Id: Copy + PartialEq, K: Cells<Id = Id>, W: GridWalk<Id>>(
    mut walk: W,
    wrap: &Wrap,
    kids: &K,
    avail: u32,
    view: GridView<'_>,
    id: Id,
) -> Option<u32> {
    loop {
        let more = walk.next(wrap, kids, avail, view).is_some();
        while let Some((kid, bottom)) = walk.take_ended() {
            if kid == id {
                return Some(bottom);
            }
        }
        if !more {
            return None;
        }
    }
}

impl<Id: Copy> GridWalk<Id> for Cursor<Id> {
    fn cursor(&self) -> &Cursor<Id> {
        self
    }
    fn next<K: Cells<Id = Id>>(
        &mut self,
        wrap: &Wrap,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
    ) -> Option<crate::wrap::Slot<Id>> {
        wrap.next_in(kids, avail, view, self)
    }
    fn take_ended(&mut self) -> Option<(Id, u32)> {
        Cursor::take_ended(self)
    }
    fn tracked(&self) -> bool {
        self.tracked_grid_span()
    }
    fn stretch_bottom<K: Cells<Id = Id>>(
        &self,
        wrap: &Wrap,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
        id: Id,
        _storage: &mut AheadStorage<'_, Id>,
    ) -> Option<u32>
    where
        Id: PartialEq,
    {
        find_span_bottom(*self, wrap, kids, avail, view, id)
    }
}

impl<Id: Copy> GridWalk<Id> for WideCursor<'_, Id> {
    fn cursor(&self) -> &Cursor<Id> {
        &self.cursor
    }
    fn next<K: Cells<Id = Id>>(
        &mut self,
        wrap: &Wrap,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
    ) -> Option<crate::wrap::Slot<Id>> {
        WideCursor::next(self, wrap, kids, avail, view)
    }
    fn take_ended(&mut self) -> Option<(Id, u32)> {
        WideCursor::take_ended(self)
    }
    fn tracked(&self) -> bool {
        true
    }
    fn stretch_bottom<K: Cells<Id = Id>>(
        &self,
        wrap: &Wrap,
        kids: &K,
        avail: u32,
        view: GridView<'_>,
        id: Id,
        storage: &mut AheadStorage<'_, Id>,
    ) -> Option<u32>
    where
        Id: PartialEq,
    {
        let (columns, ended) = storage.as_mut().expect("wide look-ahead storage");
        let ahead = self
            .copy_into(columns, ended)
            .expect("preflighted wide storage");
        find_span_bottom(ahead, wrap, kids, avail, view, id)
    }
}

/// Puts the children of a wrapping row or a grid inside `inner`, line by line.
#[cfg(test)]
fn place_wrapped<T: Nodes>(tree: &mut T, id: T::Id, st: &Style, inner: Rect) {
    place_wrapped_resolved(tree, id, st, inner, None, None);
}

fn place_wrapped_resolved<T: Nodes>(
    tree: &mut T,
    id: T::Id,
    st: &Style,
    inner: Rect,
    resolved: Option<ResolvedRoot<'_>>,
    wide: Option<&mut WideWorkspace<'_, T::Id>>,
) {
    match wide {
        Some(wide) => {
            let cur = WideCursor::new(st.cols, wide.columns, wide.ended)
                .expect("preflighted wide storage");
            let ahead = Some((&mut *wide.ahead_columns, &mut *wide.ahead_ended));
            place_wrapped_walk(tree, id, st, inner, resolved, cur, ahead);
        }
        None => place_wrapped_walk(tree, id, st, inner, resolved, Cursor::new(), None),
    }
}

fn place_wrapped_walk<T: Nodes, W: GridWalk<T::Id>>(
    tree: &mut T,
    id: T::Id,
    st: &Style,
    inner: Rect,
    resolved: Option<ResolvedRoot<'_>>,
    mut cur: W,
    mut ahead_storage: AheadStorage<'_, T::Id>,
) {
    let dense = packed(&*tree, id, st);
    let batch = Batch::new();
    let wrap = st.wrapping(dense);
    let (grid, lines) = {
        let kids = Kids {
            tree: &*tree,
            parent: id,
            dense,
            batch: &batch,
        };
        // Auto rows share the room left over only when `align-content` is the default; any other value keeps them as tall
        // as they are and moves them (CSS: `stretch` is what stretches).
        let room = (st.align_content == Justify::Start).then_some(inner.h);
        let grid = wrap.cols(&kids, inner.w, false, room);
        let view = match resolved {
            Some(r) => GridView::borrowed(&grid, r.columns)
                .expect("preflighted columns")
                .with_rows(r.rows),
            None => GridView::compact(&grid),
        };
        let lines = wrap.shifts_in(&kids, (inner.w, inner.h), view, st.align_content);
        (grid, lines)
    };
    let view = match resolved {
        Some(r) => GridView::borrowed(&grid, r.columns)
            .expect("preflighted columns")
            .with_rows(r.rows),
        None => GridView::compact(&grid),
    };
    let mut flow = None;
    let mut flow_row = 0;
    loop {
        let next = {
            let kids = Kids {
                tree: &*tree,
                parent: id,
                dense,
                batch: &batch,
            };
            cur.next(&wrap, &kids, inner.w, view)
        };
        while let Some((kid, bottom)) = cur.take_ended() {
            if let Some(shift) = lines.span_end_shift(&grid, bottom, wrap.row_gap) {
                let style = tree.style(kid);
                let auto = (style.auto_margin[1], style.auto_margin[3]);
                if auto.0 || auto.1 {
                    let rect = tree.rect(kid);
                    let bottom = i64::from(inner.y) + i64::from(bottom) + i64::from(shift);
                    let y = crate::wrap::grid_span_auto_top(
                        rect.y,
                        rect.h,
                        bottom,
                        style.margin[3],
                        auto,
                    );
                    put(tree, kid, Rect::new(rect.x, y, rect.w, rect.h));
                }
            }
        }
        let Some(slot) = next else {
            break;
        };
        let kids = Kids {
            tree: &*tree,
            parent: id,
            dense,
            batch: &batch,
        };
        let (cs, size) = (tree.style(slot.id), tree.measured(slot.id));
        let [ml, mt, mr, mb] = cs.margin;
        let flip = grid.count() == 0 && st.reverse;
        let start_margin = if flip { mr } else { ml };
        let (m2w, m2h) = (ml.saturating_add(mr), mt.saturating_add(mb));
        let (w, x) = if grid.count() > 0 {
            let place = match cs.justify_self {
                SelfAlign::Auto => st.justify_items,
                other => other,
            };
            let (sized, own) = match cs.width {
                Length::Fixed(_) => (true, size.w),
                p @ (Length::Percent(_) | Length::PercentBasisPoints(_)) => {
                    (true, p.percent_of(slot.w).unwrap_or(0))
                }
                _ => (false, size.w),
            };
            let auto = (cs.auto_margin[0], cs.auto_margin[2]);
            let (w, dx) = if sized {
                grid_explicit_cell_with_auto(place, own, slot.w, m2w, auto)
            } else {
                let (w, dx) = grid_cell_with_auto(place, false, own, slot.w, m2w, auto);
                (w, i64::from(dx))
            };
            (w, i64::from(slot.x) + i64::from(ml) + dx)
        } else if st.justify == Justify::Start && !cur.cursor().flexible() {
            (size.w, i64::from(slot.x.saturating_add(start_margin)))
        } else {
            let line = Line {
                axis: Axis::Row,
                main: inner.w,
                cross: slot.line_h,
                gap: wrap.gap,
                justify: st.justify,
                safe: false,
                scrolls: false,
            };
            if cur.cursor().lines() != flow_row {
                flow = None;
                flow_row = cur.cursor().lines();
            }
            let run = flow.get_or_insert_with(|| {
                wrap.flow_run(&kids, slot.id, cur.cursor().remaining() + 1, &line)
            });
            let placed = run.place(&kids.flow_child(slot.id, &kids.cell(slot.id), &line));
            (placed.main, placed.at)
        };
        // A child over several explicit rows sits across all of them: its percentage height and
        // its alignment both use the whole spanned area, not the row it starts in.
        let explicit_span = if cs.row_span > 1 && grid.count() > 0 && cur.tracked() {
            view.explicit_row_span(
                cur.cursor().lines().saturating_sub(1),
                u32::from(cs.row_span),
                wrap.row_gap,
            )
        } else {
            None
        };
        // A first-row fallback is not a definite percentage basis for an implicit span.
        let cross_span = explicit_span.unwrap_or(slot.line_h);
        let fixed = match cs.height {
            Length::Fixed(f) => Some(f),
            height @ (Length::Percent(_) | Length::PercentBasisPoints(_))
                if grid.count() > 0 && (cs.row_span <= 1 || explicit_span.is_some()) =>
            {
                crate::wrap::grid_percent_height(
                    height,
                    cross_span,
                    cs.bounds(Axis::Column),
                    cs.padding[1].saturating_add(cs.padding[3]),
                )
            }
            _ => None,
        };
        let align = align_of(cs.align_self, st.align);
        let auto = (cs.auto_margin[1], cs.auto_margin[3]);
        let span_auto = grid.count() > 0
            && cs.row_span > 1
            && cur.tracked()
            && (auto.0 || auto.1)
            && lines.span_start_safe(
                &grid,
                cur.cursor().lines().saturating_sub(1),
                u32::from(cs.row_span),
                wrap.row_gap,
            );
        let (mut h, dy) = if span_auto {
            in_line(CrossAlign::Start, fixed, size.h, cross_span, m2h)
        } else if grid.count() > 0 && cs.row_span <= 1 {
            crate::wrap::grid_block_with_auto(
                align,
                fixed,
                size.h,
                cross_span,
                m2h,
                (cs.auto_margin[1], cs.auto_margin[3]),
            )
        } else {
            in_line(align, fixed, size.h, cross_span, m2h)
        };
        // A stretched child over several rows reaches down to the bottom of its last one: a copy of the walk goes on until
        // that row is known.
        if cs.row_span > 1
            && grid.count() > 0
            && cur.tracked()
            && !span_auto
            && align == CrossAlign::Stretch
            && cs.height == Length::Content
            && let Some(bottom) =
                cur.stretch_bottom(&wrap, &kids, inner.w, view, slot.id, &mut ahead_storage)
        {
            h = h.max(bottom.saturating_sub(slot.y).saturating_sub(m2h));
        }
        let y = slot
            .y
            .saturating_add(lines.shift(cur.cursor().lines().saturating_sub(1)));
        let left = if flip {
            i64::from(inner.x) + i64::from(inner.w) - x - i64::from(w)
        } else {
            i64::from(inner.x) + x
        };
        let reverse_cross_axis = st.wrap_reverse && grid.count() == 0;
        let near_margin = if reverse_cross_axis { mb } else { mt };
        let cross = reverse_cross(
            reverse_cross_axis,
            inner.h,
            i64::from(y.saturating_add(near_margin).saturating_add(dy)),
            h,
        );
        let rect = Rect::new(
            left.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            (i64::from(inner.y) + cross).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            w,
            h,
        );
        put(tree, slot.id, rect);
    }
    // The lines a clamp cut off have no room: their children are given none.
    let mut left = cur.cursor().left_out();
    while let Some(k) = left {
        put(tree, k, Rect::new(inner.x, inner.y, 0, 0));
        left = tree.next_sibling(k);
    }
}

/// Mirrors an already-placed flow item across its container without reordering
/// siblings. Signed results preserve overflow past the new cross-start edge.
#[must_use]
pub fn reverse_cross(reverse: bool, extent: u32, at: i64, size: u32) -> i64 {
    if reverse {
        i64::from(extent)
            .saturating_sub(at)
            .saturating_sub(i64::from(size))
    } else {
        at
    }
}

/// How a child sits across its line: its own `align_self`, or what the parent says.
pub const fn align_of(own: SelfAlign, parent: CrossAlign) -> CrossAlign {
    match own {
        SelfAlign::Auto => parent,
        SelfAlign::Start => CrossAlign::Start,
        SelfAlign::Center => CrossAlign::Center,
        SelfAlign::End => CrossAlign::End,
        SelfAlign::Stretch => CrossAlign::Stretch,
        SelfAlign::Baseline => CrossAlign::Baseline,
    }
}

/// What the child `id` of a container with the style `parent` asks of its `line`; nothing if it is pinned, out of the line.
fn child_of<T: Nodes>(tree: &T, id: T::Id, parent: &Style, line: &Line) -> Option<Child> {
    let st = tree.style(id);
    if st.pin != Pin::Flow {
        return None;
    }
    let size = tree.measured(id);
    let axis = line.axis;
    let (main_len, cross_len) = match axis {
        Axis::Row => (st.width, st.height),
        Axis::Column => (st.height, st.width),
    };
    let [l, t, r, b] = st.auto_margin;
    let (auto_main, auto_cross) = match (axis, parent.reverse) {
        (Axis::Row, false) => ((l, r), (t, b)),
        (Axis::Row, true) => ((r, l), (t, b)),
        (Axis::Column, false) => ((t, b), (l, r)),
        (Axis::Column, true) => ((b, t), (l, r)),
    };
    let [ml, mt, mr, mb] = st.margin;
    let (main_m, cross_m) = match (axis, parent.reverse) {
        (Axis::Row, false) => ((ml, mr), (mt, mb)),
        (Axis::Row, true) => ((mr, ml), (mt, mb)),
        (Axis::Column, false) => ((mt, mb), (ml, mr)),
        (Axis::Column, true) => ((mb, mt), (ml, mr)),
    };
    let (lo, hi) = st.bounds(axis);
    // A box is never smaller than its own padding, so a fill starts from at least that (CSS: the flex base size is a content
    // size floored at nothing, with the padding around it).
    let [pl, pt, pr, pb] = st.padding;
    let (pad, pad_across) = match axis {
        Axis::Row => (pl.saturating_add(pr), pt.saturating_add(pb)),
        Axis::Column => (pt.saturating_add(pb), pl.saturating_add(pr)),
    };
    let (cross_lo, cross_hi) = st.bounds(across(axis));
    // A source-order grid's track minimum can exceed the parent's cross room.
    // Dense grids must retain their existing bound: their placement index can
    // change between measuring and placing, so it cannot determine this minimum.
    let grid_min =
        if axis == Axis::Column && st.cols > 0 && !st.dense && st.width == Length::Content {
            let batch = Batch::new();
            let kids = Kids {
                tree,
                parent: id,
                dense: false,
                batch: &batch,
            };
            st.wrapping(false)
                .minimum_grid_width(&kids)
                .saturating_add(pad_across)
        } else {
            0
        };
    let cross_lo = cross_lo.max(grid_min.min(cross_hi));
    let lo = lo.max(pad.min(hi));
    Some(Child {
        item: Item {
            fill: match main_len {
                Length::Fill(w) => Some(if w == 0 { 1 } else { w as u32 }),
                _ => None,
            },
            natural: match main_len {
                p @ (Length::Percent(_) | Length::PercentBasisPoints(_)) => {
                    p.percent_of(line.main).unwrap_or(0).max(pad)
                }
                _ => main_of(axis, size),
            },
            lo,
            hi,
            basis: st.basis.max(pad),
            shrink: st.shrink,
            rigid: pad,
        },
        main_margin: main_m,
        cross_margin: cross_m,
        auto_main,
        auto_cross,
        align: align_of(st.align_self, parent.align),
        cross: match cross_len {
            Length::Fill(_) => Cross::Fill,
            Length::Fixed(f) => Cross::Fixed(f),
            p @ (Length::Percent(_) | Length::PercentBasisPoints(_)) => {
                Cross::Fixed(p.percent_of(line.cross).unwrap_or(0))
            }
            Length::Content => Cross::Content {
                stretches: true,
                uncut: false,
            },
        },
        cross_natural: cross_of(axis, size),
        ratio: st.ratio,
        main_bounds: (lo, hi),
        cross_bounds: (cross_lo.max(pad_across.min(cross_hi)), cross_hi),
        baseline: tree.baseline(id),
        stick: Stick::No,
    })
}

#[cfg(test)]
mod grid_explicit_overflow_tests {
    use super::{Nodes, Style, grid_cell_with_auto, grid_explicit_cell_with_auto, layout};
    use crate::{Axis, CrossAlign, Length, Rect, SelfAlign, Size, Track};

    struct Seed42Grid {
        styles: [Style; 6],
        content: [Size; 6],
        measured: [Size; 6],
        rects: [Rect; 6],
        cells: [Option<(u32, u32)>; 6],
        scratch: [u8; 64],
    }
    impl Nodes for Seed42Grid {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            (id > 0).then_some(0)
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            (id == 0).then_some(1)
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id > 0 && id < 5).then_some(id + 1)
        }
        fn content(&self, id: usize) -> Size {
            self.content[id]
        }
        fn measured(&self, id: usize) -> Size {
            self.measured[id]
        }
        fn set_measured(&mut self, id: usize, size: Size) {
            self.measured[id] = size;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, rect: Rect) {
            self.rects[id] = rect;
        }
        fn cell(&self, id: usize) -> Option<(u32, u32)> {
            self.cells[id]
        }
        fn set_cell(&mut self, id: usize, cell: Option<(u32, u32)>) {
            self.cells[id] = cell;
        }
        fn scratch(&mut self) -> &mut [u8] {
            &mut self.scratch
        }
    }

    #[test]
    fn grid_seed42_17849_stretched_span_tracks_browser_boundaries() {
        let mut tracks = [Track::EQUAL; 8];
        tracks[..5].copy_from_slice(&[
            Track::AUTO,
            Track::AUTO,
            Track::AUTO,
            Track::fixed(37),
            Track::AUTO,
        ]);
        let mut tree = Seed42Grid {
            styles: [
                Style {
                    cols: 5,
                    tracks,
                    width: Length::Fixed(620),
                    gap: 7,
                    row_gap: Some(0),
                    align: CrossAlign::Center,
                    justify_items: SelfAlign::Stretch,
                    dense: true,
                    ..Style::DEFAULT
                },
                Style {
                    width: Length::Fixed(26),
                    height: Length::Fixed(49),
                    span: 2,
                    ..Style::DEFAULT
                },
                Style {
                    height: Length::Fixed(57),
                    span: 2,
                    ..Style::DEFAULT
                },
                Style {
                    height: Length::Fixed(59),
                    margin: [1, 4, 3, 2],
                    ..Style::DEFAULT
                },
                Style {
                    height: Length::Fixed(63),
                    ..Style::DEFAULT
                },
                Style {
                    width: Length::Fixed(41),
                    height: Length::Fixed(38),
                    span: 2,
                    margin: [3, 4, 5, 3],
                    ..Style::DEFAULT
                },
            ],
            content: [
                Size::new(0, 0),
                Size::new(26, 0),
                Size::new(47, 0),
                Size::new(13, 0),
                Size::new(85, 0),
                Size::new(41, 0),
            ],
            measured: [Size::new(0, 0); 6],
            rects: [Rect::new(0, 0, 0, 0); 6],
            cells: [None; 6],
            scratch: [0; 64],
        };
        layout(&mut tree, 0, Rect::new(0, 0, 4000, 4000));
        assert_eq!(
            &tree.rects[1..],
            &[
                Rect::new(0, 8, 26, 49),
                Rect::new(325, 4, 168, 57),
                Rect::new(501, 4, 116, 59),
                Rect::new(0, 65, 188, 63),
                Rect::new(198, 78, 41, 38),
            ]
        );
    }

    struct OffsetGrid {
        styles: [Style; 4],
        sizes: [Size; 4],
        rects: [Rect; 4],
    }
    impl Nodes for OffsetGrid {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            match id {
                1 => Some(0),
                2 | 3 => Some(1),
                _ => None,
            }
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            match id {
                0 => Some(1),
                1 => Some(2),
                _ => None,
            }
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id == 2).then_some(3)
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, size: Size) {
            self.sizes[id] = size;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, rect: Rect) {
            self.rects[id] = rect;
        }
    }

    #[test]
    fn ancestor_percent_column_preserves_fractional_half_edges() {
        let root = Style {
            width: Length::Fixed(100),
            height: Length::Fixed(202),
            ..Style::DEFAULT
        };
        let flow = Style {
            width: Length::Fixed(100),
            height: Length::Percent(50),
            wrap: true,
            column_wrap: true,
            ..Style::DEFAULT
        };
        let child = Style {
            width: Length::Fixed(20),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        let mut tree = OffsetGrid {
            styles: [root, flow, child, child],
            sizes: [Size::default(); 4],
            rects: [Rect::default(); 4],
        };
        layout(&mut tree, 0, Rect::new(0, 0, 100, 202));
        assert_eq!(tree.rects[1], Rect::new(0, 0, 100, 101));
        assert_eq!(tree.rects[2], Rect::new(0, 0, 20, 51));
        assert_eq!(tree.rects[3], Rect::new(0, 51, 20, 50));
    }

    #[test]
    fn grid_walk_keeps_explicit_width_beside_offset_span() {
        let mut tracks = [Track::EQUAL; 8];
        tracks[..3].copy_from_slice(&[Track::fixed(20), Track::fill(2), Track::fill(1)]);
        let mut tree = OffsetGrid {
            styles: [
                Style {
                    axis: Axis::Column,
                    width: Length::Fixed(200),
                    height: Length::Fixed(100),
                    align: CrossAlign::Start,
                    ..Style::DEFAULT
                },
                Style {
                    wrap: true,
                    cols: 3,
                    tracks,
                    gap: 2,
                    ..Style::DEFAULT
                },
                Style {
                    width: Length::Fixed(30),
                    height: Length::Fixed(10),
                    ..Style::DEFAULT
                },
                Style {
                    width: Length::Fixed(90),
                    height: Length::Fixed(10),
                    span: 2,
                    margin: [2, 0, 1, 0],
                    ..Style::DEFAULT
                },
            ],
            sizes: [Size::default(); 4],
            rects: [Rect::default(); 4],
        };
        layout(&mut tree, 0, Rect::new(0, 0, 200, 100));
        assert_eq!(
            tree.rects,
            [
                Rect::new(0, 0, 200, 100),
                Rect::new(0, 0, 115, 10),
                Rect::new(0, 0, 30, 10),
                Rect::new(24, 0, 90, 10)
            ]
        );
    }

    struct Pair {
        styles: [Style; 2],
        sizes: [Size; 2],
        rects: [Rect; 2],
    }
    impl Nodes for Pair {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            (id == 1).then_some(0)
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            (id == 0).then_some(1)
        }
        fn next_sibling(&self, _: usize) -> Option<usize> {
            None
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, size: Size) {
            self.sizes[id] = size;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, rect: Rect) {
            self.rects[id] = rect;
        }
    }

    #[test]
    fn grid_walk_preserves_explicit_oversized_fixed_and_percent_widths() {
        for (width, expected) in [(Length::Fixed(120), 120), (Length::Percent(150), 150)] {
            let mut tree = Pair {
                styles: [
                    Style {
                        wrap: true,
                        cols: 1,
                        width: Length::Fixed(100),
                        height: Length::Fixed(30),
                        ..Style::DEFAULT
                    },
                    Style {
                        width,
                        height: Length::Fixed(10),
                        auto_margin: [true, false, false, false],
                        ..Style::DEFAULT
                    },
                ],
                sizes: [Size::default(); 2],
                rects: [Rect::default(); 2],
            };
            layout(&mut tree, 0, Rect::new(0, 0, 100, 30));
            assert_eq!((tree.rects[1].x, tree.rects[1].w), (0, expected));
        }
    }

    #[test]
    fn explicit_width_can_overflow_without_changing_legacy_helper() {
        for align in [
            SelfAlign::Auto,
            SelfAlign::Start,
            SelfAlign::Center,
            SelfAlign::End,
            SelfAlign::Stretch,
        ] {
            for auto in [(false, false), (true, false), (false, true), (true, true)] {
                assert_eq!(
                    grid_explicit_cell_with_auto(align, 120, 100, 10, auto),
                    (
                        120,
                        match (auto, align) {
                            ((false, false), SelfAlign::Center) => -15,
                            ((false, false), SelfAlign::End) => -30,
                            _ => 0,
                        }
                    )
                );
            }
        }
        assert_eq!(
            grid_cell_with_auto(SelfAlign::Start, true, 120, 100, 10, (true, false)),
            (90, 0)
        );
        assert_eq!(
            grid_explicit_cell_with_auto(SelfAlign::Center, 20, 100, 10, (false, false)),
            (20, 35)
        );
        assert_eq!(
            grid_explicit_cell_with_auto(SelfAlign::End, 20, 100, 10, (false, false)),
            (20, 70)
        );
        assert_eq!(
            grid_explicit_cell_with_auto(SelfAlign::End, 20, 100, 10, (true, false)),
            (20, 70)
        );
        assert_eq!(
            grid_explicit_cell_with_auto(SelfAlign::End, 20, 100, 10, (false, true)),
            (20, 0)
        );
    }
}

#[cfg(test)]
mod dirty_tests {
    use super::{
        Axis, Batch, Dirty, Length, Nodes, Rect, Size, Style, enters, measure_one, measure_walk,
        moved, place_walk, shares_again,
    };

    struct Tiny {
        styles: [Style; 3],
        marks: [Dirty; 3],
        sizes: [Size; 3],
        rects: [Rect; 3],
        flowing: bool,
        content_calls: core::cell::Cell<u32>,
        untracked: bool,
        root_flow_writes: u32,
    }

    impl Tiny {
        fn new() -> Self {
            Self {
                styles: [Style::DEFAULT; 3],
                marks: [Dirty::CLEAN; 3],
                sizes: [Size::default(); 3],
                rects: [Rect::default(); 3],
                flowing: false,
                content_calls: core::cell::Cell::new(0),
                untracked: false,
                root_flow_writes: 0,
            }
        }
    }

    impl Nodes for Tiny {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            (id > 0).then_some(0)
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            (id == 0).then_some(1)
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id == 1).then_some(2)
        }
        fn content_at(&self, _id: usize, width: u32) -> Option<Size> {
            self.content_calls.set(self.content_calls.get() + 1);
            self.flowing.then_some(Size::new(width, 10))
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, size: Size) {
            self.sizes[id] = size;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, rect: Rect) {
            self.rects[id] = rect;
        }
        fn dirty(&self, id: usize) -> Dirty {
            if self.untracked {
                Dirty::ALL
            } else {
                self.marks[id]
            }
        }
        fn set_dirty(&mut self, id: usize, dirty: Dirty) {
            if self.untracked {
                if id == 0 && dirty.any(Dirty::FLOWS) {
                    self.root_flow_writes += 1;
                }
            } else {
                self.marks[id] = dirty;
            }
        }
    }

    struct ReviewThree {
        styles: [Style; 4],
        sizes: [Size; 4],
        rects: [Rect; 4],
    }
    impl Nodes for ReviewThree {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            (id > 0).then_some(0)
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            (id == 0).then_some(1)
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id > 0 && id < 3).then_some(id + 1)
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, size: Size) {
            self.sizes[id] = size;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, rect: Rect) {
            self.rects[id] = rect;
        }
    }
    #[test]
    fn regression_zero_fill_after_full_max_height_line() {
        let root = Style {
            width: Length::Fixed(100),
            height: Length::Fixed(u32::MAX),
            wrap: true,
            column_wrap: true,
            ..Style::DEFAULT
        };
        let pct = Style {
            width: Length::Fixed(20),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        let fill = Style {
            width: Length::Fixed(20),
            height: Length::Fill(1),
            ..Style::DEFAULT
        };
        let mut tree = ReviewThree {
            styles: [root, pct, pct, fill],
            sizes: [
                Size::new(0, 0),
                Size::new(20, 0),
                Size::new(20, 0),
                Size::new(20, 20),
            ],
            rects: [Rect::new(0, 0, 0, 0); 4],
        };
        super::place_column_wrap(&mut tree, 0, 0, &root, Rect::new(0, 0, 100, u32::MAX));
        assert_eq!(tree.rects[3].h, 0);
    }

    #[test]
    fn review_root_percent_column_uses_layout_bounds_for_child_percentages() {
        let mut tree = Tiny::new();
        tree.untracked = true;
        tree.styles[0] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        for style in &mut tree.styles[1..=2] {
            style.width = Length::Fixed(20);
            style.height = Length::Percent(50);
        }
        super::layout(&mut tree, 0, Rect::new(0, 0, 100, 200));
        assert_eq!(tree.rects[0], Rect::new(0, 0, 100, 100));
        assert_eq!(tree.rects[1], Rect::new(0, 0, 20, 50));
        assert_eq!(tree.rects[2], Rect::new(0, 50, 20, 50));
    }

    #[test]
    fn review_root_fill_column_uses_layout_bounds_for_child_percentages() {
        let mut tree = Tiny::new();
        tree.untracked = true;
        tree.styles[0] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Fill(1),
            ..Style::DEFAULT
        };
        for style in &mut tree.styles[1..=2] {
            style.width = Length::Fixed(20);
            style.height = Length::Percent(50);
        }
        super::layout(&mut tree, 0, Rect::new(0, 0, 100, 200));
        assert_eq!(tree.rects[0], Rect::new(0, 0, 100, 200));
        assert_eq!(tree.rects[1], Rect::new(0, 0, 20, 100));
        assert_eq!(tree.rects[2], Rect::new(0, 100, 20, 100));
    }

    #[test]
    fn regression_intrinsic_column_wrap_respects_finite_maximum() {
        let mut tree = Tiny::new();
        let root = Style {
            wrap: true,
            column_wrap: true,
            max: Size::new(u32::MAX, 50),
            gap: 7,
            row_gap: Some(11),
            ..Style::DEFAULT
        };
        tree.styles[0] = root;
        tree.styles[1].width = Length::Fixed(10);
        tree.styles[1].height = Length::Fixed(30);
        tree.styles[2].width = Length::Fixed(20);
        tree.styles[2].height = Length::Fixed(40);
        tree.sizes[1] = Size::new(10, 30);
        tree.sizes[2] = Size::new(20, 40);
        measure_one(&mut tree, 0, false, 0, None);
        assert_eq!(tree.sizes[0], Size::new(41, 40));
        super::place_column_wrap(&mut tree, 0, 0, &root, Rect::new(0, 0, 41, 40));
        assert_eq!(tree.rects[1], Rect::new(0, 0, 10, 30));
        assert_eq!(tree.rects[2], Rect::new(21, 0, 20, 40));
        tree.styles[0].max.h = u32::MAX;
        assert!(tree.styles[0].wraps_column());
        measure_one(&mut tree, 0, false, 0, None);
        assert_eq!(tree.sizes[0], Size::new(20, 77));
        let unbounded = tree.styles[0];
        super::place_column_wrap(&mut tree, 0, 0, &unbounded, Rect::new(0, 0, 20, 77));
        assert_eq!(tree.rects[1], Rect::new(0, 0, 10, 30));
        assert_eq!(tree.rects[2], Rect::new(0, 37, 20, 40));
        tree.styles[0].height = Length::Percent(50);
        tree.styles[0].max.h = 50;
        assert!(tree.styles[0].wraps_column());
        assert!(super::column_height_is_definite(&tree, 0, 0));
    }

    #[test]
    fn wrap_reverse_reflects_flow_lines_without_reordering_siblings() {
        let mut tree = Tiny::new();
        let root = Style {
            wrap: true,
            wrap_reverse: true,
            gap: 7,
            row_gap: Some(11),
            ..Style::DEFAULT
        };
        tree.styles[0] = root;
        tree.styles[1].width = Length::Fixed(30);
        tree.styles[1].height = Length::Fixed(10);
        tree.styles[2].width = Length::Fixed(40);
        tree.styles[2].height = Length::Fixed(20);
        tree.sizes[1] = Size::new(30, 10);
        tree.sizes[2] = Size::new(40, 20);
        super::place_wrapped(&mut tree, 0, &root, Rect::new(3, 5, 50, 100));
        assert_eq!(tree.rects[1], Rect::new(3, 95, 30, 10));
        assert_eq!(tree.rects[2], Rect::new(3, 64, 40, 20));
        assert_eq!(tree.next_sibling(1), Some(2));

        let plain = Style {
            wrap_reverse: false,
            ..root
        };
        super::place_wrapped(&mut tree, 0, &plain, Rect::new(3, 5, 50, 100));
        assert_eq!(tree.rects[1], Rect::new(3, 5, 30, 10));
        assert_eq!(tree.rects[2], Rect::new(3, 26, 40, 20));

        // align-content end refers to the reversed cross-end, not physical bottom.
        let end = Style {
            align_content: crate::Justify::End,
            ..root
        };
        super::place_wrapped(&mut tree, 0, &end, Rect::new(3, 5, 50, 100));
        assert_eq!(tree.rects[1], Rect::new(3, 36, 30, 10));
        assert_eq!(tree.rects[2], Rect::new(3, 5, 40, 20));
    }

    #[test]
    fn wrap_reverse_reflects_item_alignment_and_asymmetric_margins() {
        let mut tree = Tiny::new();
        let root = Style {
            wrap: true,
            wrap_reverse: true,
            gap: 7,
            ..Style::DEFAULT
        };
        tree.styles[0] = root;
        tree.styles[1].width = Length::Fixed(30);
        tree.styles[1].height = Length::Fixed(10);
        tree.styles[1].margin = [0, 3, 0, 5];
        tree.styles[2].width = Length::Fixed(40);
        tree.styles[2].height = Length::Fixed(20);
        tree.sizes[1] = Size::new(30, 10);
        tree.sizes[2] = Size::new(40, 20);
        super::place_wrapped(&mut tree, 0, &root, Rect::new(0, 0, 100, 100));
        assert_eq!(tree.rects[1], Rect::new(0, 85, 30, 10));
        assert_eq!(tree.rects[2], Rect::new(37, 80, 40, 20));
    }

    #[test]
    fn regression_column_percentage_halves_keep_odd_height() {
        let mut tree = Tiny::new();
        let mut root = Style {
            width: Length::Fixed(100),
            height: Length::Fixed(101),
            wrap: true,
            column_wrap: true,
            ..Style::DEFAULT
        };
        tree.styles[1].width = Length::Fixed(20);
        tree.styles[1].height = Length::Percent(50);
        tree.styles[2] = tree.styles[1];
        tree.sizes[1] = Size::new(20, 0);
        tree.sizes[2] = Size::new(20, 0);
        for (height, reverse) in [(101, false), (100, false), (101, true)] {
            root.height = Length::Fixed(height);
            root.wrap_reverse = reverse;
            tree.styles[0] = root;
            super::place_column_wrap(&mut tree, 0, 0, &root, Rect::new(0, 0, 100, height));
            let x = if reverse { 80 } else { 0 };
            assert_eq!(tree.rects[1], Rect::new(x, 0, 20, height.div_ceil(2)));
            assert_eq!(
                tree.rects[2],
                Rect::new(x, height.div_ceil(2) as i32, 20, height / 2)
            );
        }
    }

    #[test]
    fn wrap_reverse_reflects_fixed_height_columns_and_overflow() {
        let mut tree = Tiny::new();
        let root = Style {
            width: Length::Fixed(100),
            height: Length::Fixed(50),
            wrap: true,
            column_wrap: true,
            wrap_reverse: true,
            gap: 7,
            row_gap: Some(11),
            ..Style::DEFAULT
        };
        tree.styles[0] = root;
        tree.styles[1].width = Length::Fixed(10);
        tree.styles[1].height = Length::Fixed(30);
        tree.styles[2].width = Length::Fixed(20);
        tree.styles[2].height = Length::Fixed(40);
        tree.sizes[1] = Size::new(10, 30);
        tree.sizes[2] = Size::new(20, 40);
        super::place_column_wrap(&mut tree, 0, 0, &root, Rect::new(3, 5, 100, 50));
        assert_eq!(tree.rects[1], Rect::new(93, 5, 10, 30));
        assert_eq!(tree.rects[2], Rect::new(62, 5, 20, 40));
        assert_eq!(super::reverse_cross(true, 10, 7, 8), -5);
        assert_eq!(super::reverse_cross(false, 10, 7, 8), 7);
    }

    #[test]
    fn regression_flowing_leaf_only_remeasures_when_given_width_changed() {
        let mut tree = Tiny::new();
        tree.flowing = true;
        tree.styles[0].width = Length::Fixed(100);
        tree.styles[1].width = Length::Fill(1);
        tree.marks[1] = Dirty::FLOWS;
        let met = measure_one(&mut tree, 1, false, 0, Some(100));
        assert!(met.flows);
        assert_eq!(tree.sizes[1], Size::new(100, 10));
        assert_eq!(tree.content_calls.get(), 1);
        tree.content_calls.set(0);
        tree.styles[1].width = Length::Fixed(20);
        let met = measure_one(&mut tree, 1, false, 0, Some(100));
        assert!(!met.flows);
        assert_eq!(tree.content_calls.get(), 1);
    }

    #[test]
    fn regression_soft_flow_remeasures_at_its_placed_width() {
        let mut tree = Tiny::new();
        tree.styles[0].wrap = true;
        tree.rects[0] = Rect::new(0, 0, 25, 30);
        tree.sizes[1] = Size::new(20, 5);
        tree.sizes[2] = Size::new(20, 5);
        let met = measure_one(&mut tree, 0, true, 0, Some(100));
        assert!(met.soft);
        assert_eq!(tree.sizes[0], Size::new(20, 10));
    }

    #[test]
    fn regression_intermediate_placement_does_not_clear_dirty_marks() {
        let mut tree = Tiny::new();
        tree.marks[0] = Dirty::OWN;
        tree.marks[1] = Dirty::OWN;
        place_walk(&mut tree, 0, false);
        assert_eq!(tree.marks[0], Dirty::OWN);
        assert_eq!(tree.marks[1], Dirty::OWN);
        place_walk(&mut tree, 0, true);
        assert_eq!(tree.marks[0], Dirty::CLEAN);
        assert_eq!(tree.marks[1], Dirty::CLEAN);
    }

    #[test]
    fn regression_untracked_tree_does_not_propagate_unstored_flow_marks() {
        let mut tree = Tiny::new();
        tree.untracked = true;
        tree.flowing = true;
        tree.styles[0].width = Length::Fixed(100);
        tree.styles[1].width = Length::Fill(1);
        measure_walk(&mut tree, 0, false, Some(100), false);
        assert_eq!(tree.root_flow_writes, 0);
    }

    #[test]
    fn regression_row_remeasures_flows_only_when_both_marks_and_child_change() {
        let mut tree = Tiny::new();
        tree.styles[0].axis = Axis::Row;
        tree.marks[1] = Dirty::OWN;
        for (marks, expected) in [
            (Dirty::CLEAN, false),
            (Dirty::BELOW, false),
            (Dirty::FLOWS, false),
            (Dirty::BELOW.with(Dirty::FLOWS), true),
        ] {
            assert_eq!(shares_again(&tree, 0, marks), expected);
        }
        tree.marks[1] = Dirty::CLEAN;
        assert!(!shares_again(&tree, 0, Dirty::BELOW.with(Dirty::FLOWS)));
        tree.marks[2] = Dirty::OWN;
        assert!(shares_again(&tree, 0, Dirty::BELOW.with(Dirty::FLOWS)));
        tree.styles[0].axis = Axis::Column;
        assert!(!shares_again(&tree, 0, Dirty::BELOW.with(Dirty::FLOWS)));
    }

    #[test]
    fn regression_wide_dense_pack_clears_all_cells_on_short_scratch() {
        struct DenseTree {
            cells: [Option<(u32, u32)>; 4],
            scratch: [u8; 4],
            len: usize,
        }
        impl Nodes for DenseTree {
            type Id = usize;
            fn style(&self, id: usize) -> Style {
                let mut style = Style::DEFAULT;
                style.span = if id == 2 { 12 } else { 1 };
                style
            }
            fn parent(&self, id: usize) -> Option<usize> {
                (id > 0).then_some(0)
            }
            fn first_child(&self, id: usize) -> Option<usize> {
                (id == 0).then_some(1)
            }
            fn next_sibling(&self, id: usize) -> Option<usize> {
                (id < 3).then_some(id + 1)
            }
            fn measured(&self, _: usize) -> Size {
                Size::default()
            }
            fn set_measured(&mut self, _: usize, _: Size) {}
            fn rect(&self, _: usize) -> Rect {
                Rect::default()
            }
            fn set_rect(&mut self, _: usize, _: Rect) {}
            fn cell(&self, id: usize) -> Option<(u32, u32)> {
                self.cells[id]
            }
            fn set_cell(&mut self, id: usize, cell: Option<(u32, u32)>) {
                self.cells[id] = cell;
            }
            fn scratch(&mut self) -> &mut [u8] {
                &mut self.scratch[..self.len]
            }
        }
        let mut tree = DenseTree {
            cells: [Some((9, 9)); 4],
            scratch: [255; 4],
            len: 4,
        };
        super::pack(&mut tree, 0, 12);
        assert_eq!(
            &tree.cells[1..],
            &[Some((0, 0)), Some((1, 0)), Some((0, 1))]
        );
        tree.len = 3; // fewer than two complete wide rows
        super::pack(&mut tree, 0, 12);
        assert_eq!(&tree.cells[1..], &[None, None, None]);
    }

    #[test]
    fn regression_dense_batch_find_ignores_stale_entries_outside_its_length() {
        let batch = Batch::new();
        batch.at[0].set(Some(((0, 0), 10)));
        batch.at[1].set(Some(((0, 1), 11)));
        batch.at[2].set(Some(((0, 2), 12)));
        batch.len.set(1);
        for position in 0..=2 {
            batch.pos.set(position);
            assert_eq!(batch.find(10), Some(0));
            assert_eq!(batch.find(11), None);
            assert_eq!(batch.find(12), None);
        }
        batch.len.set(3);
        batch.pos.set(0);
        assert_eq!(batch.find(12), Some(2));
        batch.pos.set(2);
        assert_eq!(batch.find(12), Some(2));
        assert_eq!(batch.find(99), None);
    }

    #[test]
    fn regression_dense_walk_finishes_a_short_batch_without_rescanning() {
        use super::{Cells, Kids};
        struct DenseTiny {
            tree: Tiny,
            reads: core::cell::Cell<u32>,
            index: [Option<super::DenseEntry<usize>>; 2],
        }
        impl Nodes for DenseTiny {
            type Id = usize;
            fn style(&self, id: usize) -> Style {
                self.tree.style(id)
            }
            fn parent(&self, id: usize) -> Option<usize> {
                self.tree.parent(id)
            }
            fn first_child(&self, id: usize) -> Option<usize> {
                self.tree.first_child(id)
            }
            fn next_sibling(&self, id: usize) -> Option<usize> {
                self.tree.next_sibling(id)
            }
            fn measured(&self, id: usize) -> Size {
                self.tree.measured(id)
            }
            fn set_measured(&mut self, id: usize, size: Size) {
                self.tree.set_measured(id, size);
            }
            fn rect(&self, id: usize) -> Rect {
                self.tree.rect(id)
            }
            fn set_rect(&mut self, id: usize, rect: Rect) {
                self.tree.set_rect(id, rect);
            }
            fn cell(&self, id: usize) -> Option<(u32, u32)> {
                self.reads.set(self.reads.get() + 1);
                match id {
                    1 => Some((0, 1)),
                    2 => Some((0, 0)),
                    _ => None,
                }
            }
            fn dense_index(&self, _: usize) -> &[Option<super::DenseEntry<usize>>] {
                &self.index
            }
        }
        let tree = DenseTiny {
            tree: Tiny::new(),
            reads: core::cell::Cell::new(0),
            index: [None; 2],
        };
        let batch = Batch::new();
        let kids = Kids {
            tree: &tree,
            parent: 0,
            dense: true,
            batch: &batch,
        };
        assert_eq!(kids.first(), Some(2));
        assert_eq!(kids.after(2), Some(1));
        assert_eq!(kids.placed(1), Some((0, 1)));
        let reads = tree.reads.get();
        assert_eq!(kids.after(1), None);
        assert_eq!(tree.reads.get(), reads);

        let indexed = DenseTiny {
            tree: Tiny::new(),
            reads: core::cell::Cell::new(0),
            index: [Some(((0, 0), 2)), Some(((0, 1), 1))],
        };
        let batch = Batch::new();
        let kids = Kids {
            tree: &indexed,
            parent: 0,
            dense: true,
            batch: &batch,
        };
        assert_eq!(kids.first(), Some(2));
        assert_eq!(kids.after(2), Some(1));
        assert_eq!(kids.after(1), None);
    }

    // Each caller supplies one size, so mutation triage can isolate an iteration.
    fn check_scratchless_reverse_walk(n: usize) {
        use super::{BATCH, Cells, Kids};
        use core::cell::Cell;

        struct Reverse {
            n: usize,
            visits: Cell<usize>,
            reads: Cell<usize>,
        }
        impl Nodes for Reverse {
            type Id = usize;
            fn style(&self, _: usize) -> Style {
                Style::DEFAULT
            }
            fn parent(&self, id: usize) -> Option<usize> {
                (id > 0).then_some(0)
            }
            fn first_child(&self, id: usize) -> Option<usize> {
                (id == 0 && self.n > 0).then_some(1)
            }
            fn next_sibling(&self, id: usize) -> Option<usize> {
                self.visits.set(self.visits.get() + 1);
                (id < self.n).then_some(id + 1)
            }
            fn measured(&self, _: usize) -> Size {
                Size::default()
            }
            fn set_measured(&mut self, _: usize, _: Size) {}
            fn rect(&self, _: usize) -> Rect {
                Rect::default()
            }
            fn set_rect(&mut self, _: usize, _: Rect) {}
            fn cell(&self, id: usize) -> Option<(u32, u32)> {
                self.reads.set(self.reads.get() + 1);
                (id > 0).then_some(((self.n - id) as u32, 0))
            }
        }
        assert_eq!(
            BATCH, 16,
            "update the documented visit bound if the batch size changes"
        );
        let tree = Reverse {
            n,
            visits: Cell::new(0),
            reads: Cell::new(0),
        };
        let batch = Batch::new();
        let kids = Kids {
            tree: &tree,
            parent: 0,
            dense: true,
            batch: &batch,
        };
        let mut next = kids.first();
        for id in (1..=n).rev() {
            assert_eq!(next, Some(id), "n={n}");
            next = kids.after(id);
        }
        assert_eq!(next, None);
        // Every full batch triggers a following scan, even if it is empty;
        // dense_mode discovers the reversal after one sibling visit and two cell reads.
        let scans = n / BATCH + 1;
        assert_eq!(tree.visits.get(), 1 + scans * n, "sibling visits for n={n}");
        assert_eq!(
            tree.reads.get(),
            2 + scans * n + scans - 1,
            "cell reads for n={n}"
        );
    }

    #[test]
    fn regression_scratchless_dense_walk_has_bounded_batch_rescans() {
        for n in [15, 16, 17, 31, 32, 33, 64, 65, 1600, 3200, 6400] {
            check_scratchless_reverse_walk(n);
        }
    }

    #[test]
    fn lay05_reverse_2() {
        check_scratchless_reverse_walk(2);
    }

    #[test]
    fn lay05_reverse_17() {
        check_scratchless_reverse_walk(17);
    }

    #[test]
    fn lay05_reverse_32() {
        check_scratchless_reverse_walk(32);
    }

    #[test]
    fn regression_grid_row_sharing_depends_on_owned_height() {
        let style = Style::DEFAULT;
        assert!(!style.wrapping(false).own_height);
        for height in [Length::Fixed(10), Length::Fill(1), Length::Percent(50)] {
            assert!(Style { height, ..style }.wrapping(false).own_height);
        }
    }

    #[test]
    fn regression_default_cell_is_absent_and_ignores_set_cell() {
        let mut tree = Tiny::new();
        assert_eq!(tree.cell(1), None);
        tree.set_cell(1, Some((4, 5)));
        assert_eq!(tree.cell(1), None);
    }

    #[test]
    fn regression_movement_rejects_each_saturated_edge_before_and_after() {
        let lo = i32::MIN;
        let hi = i32::MAX;
        assert_eq!(
            moved(Rect::new(10, -20, 7, 9), 3, 5),
            Some(Rect::new(13, -15, 7, 9))
        );
        for (r, dx, dy) in [
            (Rect::new(lo, 10, 1, 1), 1, 0),
            (Rect::new(10, lo, 1, 1), 0, 1),
            (Rect::new(lo + 1, 10, 1, 1), -1, 0),
            (Rect::new(10, lo + 1, 1, 1), 0, -1),
            (Rect::new(hi - 5, 10, 5, 1), -1, 0),
            (Rect::new(10, hi - 5, 1, 5), 0, -1),
            (Rect::new(hi - 6, 10, 5, 1), 1, 0),
            (Rect::new(10, hi - 6, 1, 5), 0, 1),
            (Rect::new(1, 10, 1, 1), hi, 0),
            (Rect::new(10, 1, 1, 1), 0, hi),
        ] {
            assert_eq!(moved(r, dx, dy), None, "{r:?} by {dx},{dy}");
        }
        assert_eq!(
            moved(Rect::new(hi - 7, 10, 5, 1), 1, 0),
            Some(Rect::new(hi - 6, 10, 5, 1))
        );
        assert_eq!(
            moved(Rect::new(lo + 2, 10, 1, 1), -1, 0),
            Some(Rect::new(lo + 1, 10, 1, 1))
        );
    }

    #[test]
    fn regression_measure_walk_enters_only_for_marks_or_affected_flows() {
        for bits in 0..128 {
            for under in [false, true] {
                let expected = bits & (1 | 2 | 8) != 0 || (under && bits & (32 | 64) != 0);
                assert_eq!(
                    enters(Dirty::from_bits(bits), under),
                    expected,
                    "bits={bits} under={under}"
                );
            }
        }
    }

    #[test]
    fn a_mark_byte_keeps_seven_bits_and_round_trips() {
        for b in 0..=u8::MAX {
            assert_eq!(Dirty::from_bits(b).bits(), b & 127);
        }
        assert!(Dirty::ALL.any(Dirty::OWN) && Dirty::ALL.any(Dirty::PLACE));
        assert!(!Dirty::CLEAN.any(Dirty::OWN));
    }
}

#[cfg(test)]
mod extended_tree_tests {
    use super::{
        Dirty, ExtendedLayoutError, ExtendedTracks, ExtendedWorkspace, Nodes, Style,
        layout_extended,
    };
    use crate::extended_grid::{BatchError, Scratch, Track};
    use crate::{CrossAlign, Length, Rect, Size};

    #[derive(Clone)]
    struct Example {
        styles: [Style; 14],
        sizes: [Size; 14],
        rects: [Rect; 14],
        marks: [Dirty; 14],
    }
    impl Example {
        fn new() -> Self {
            let mut styles = [Style::DEFAULT; 14];
            styles[0] = Style {
                width: Length::Fixed(1202),
                height: Length::Fixed(300),
                cols: 12,
                gap: 10,
                row_gap: Some(8),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            };
            styles[1].span = 2;
            styles[1].align = CrossAlign::Stretch;
            Self {
                styles,
                sizes: [Size::new(0, 0); 14],
                rects: [Rect::new(0, 0, 0, 0); 14],
                marks: [Dirty::CLEAN; 14],
            }
        }
    }
    impl Nodes for Example {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            match id {
                0 => None,
                13 => Some(1),
                _ => Some(0),
            }
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            match id {
                0 => Some(1),
                1 => Some(13),
                _ => None,
            }
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            if (1..12).contains(&id) {
                Some(id + 1)
            } else {
                None
            }
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, s: Size) {
            self.sizes[id] = s;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, r: Rect) {
            self.rects[id] = r;
        }
        fn dirty(&self, id: usize) -> Dirty {
            self.marks[id]
        }
        fn set_dirty(&mut self, id: usize, d: Dirty) {
            self.marks[id] = d;
        }
        fn content_at(&self, id: usize, width: u32) -> Option<Size> {
            (id == 13).then_some(Size::new(width, if width < 180 { 20 } else { 10 }))
        }
    }

    #[derive(Clone)]
    struct Wide {
        styles: [Style; 22],
        sizes: [Size; 22],
        rects: [Rect; 22],
        dirty: [Dirty; 22],
    }
    impl Wide {
        fn new() -> Self {
            let mut styles = [Style::DEFAULT; 22];
            styles[0] = Style {
                width: Length::Fixed(200),
                height: Length::Fixed(30),
                cols: 20,
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            };
            Self {
                styles,
                sizes: [Size::new(1, 2); 22],
                rects: [Rect::new(7, 8, 9, 10); 22],
                dirty: [Dirty::CLEAN; 22],
            }
        }
    }
    impl Nodes for Wide {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            (id != 0).then_some(0)
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            (id == 0).then_some(1)
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id > 0 && id < 21).then_some(id + 1)
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, s: Size) {
            self.sizes[id] = s;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, r: Rect) {
            self.rects[id] = r;
        }
        fn dirty(&self, id: usize) -> Dirty {
            self.dirty[id]
        }
        fn set_dirty(&mut self, id: usize, d: Dirty) {
            self.dirty[id] = d;
        }
    }

    // A longer flat grid, to expose how a crossing span affects the *next* row.
    #[derive(Clone)]
    struct WideLong {
        styles: [Style; 38],
        sizes: [Size; 38],
        rects: [Rect; 38],
        dirty: [Dirty; 38],
    }

    impl Nodes for WideLong {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            (id != 0).then_some(0)
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            (id == 0).then_some(1)
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id > 0 && id < 37).then_some(id + 1)
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, s: Size) {
            self.sizes[id] = s;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, r: Rect) {
            self.rects[id] = r;
        }
        fn dirty(&self, id: usize) -> Dirty {
            self.dirty[id]
        }
        fn set_dirty(&mut self, id: usize, d: Dirty) {
            self.dirty[id] = d;
        }
    }

    fn wide_long_crossing_span() -> WideLong {
        let mut styles = [Style::DEFAULT; 38];
        styles[0] = Style {
            width: Length::Fixed(200),
            height: Length::Fixed(30),
            cols: 20,
            align: CrossAlign::Stretch,
            ..Style::DEFAULT
        };
        styles[16].span = 2;
        styles[16].row_span = 2;
        WideLong {
            styles,
            sizes: [Size::new(1, 2); 38],
            rects: [Rect::new(7, 8, 9, 10); 38],
            dirty: [Dirty::ALL; 38],
        }
    }

    #[test]
    fn wide_long_crossing_span_is_rejected_without_tree_writes() {
        let mut tree = wide_long_crossing_span();
        let before = tree.clone();
        let columns = [Track::Fixed(10); 20];
        let rows = [Track::Fixed(10); 3];
        let mut output = [0; 23];
        let mut scratch = [Scratch::default(); 23];
        assert_eq!(
            layout_extended(
                &mut tree,
                0,
                Rect::new(0, 0, 200, 30),
                ExtendedTracks {
                    columns: &columns,
                    rows: &rows
                },
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                }
            ),
            Err(ExtendedLayoutError::InvalidSpan)
        );
        assert_eq!(tree.rects, before.rects);
        assert_eq!(tree.sizes, before.sizes);
        assert_eq!(tree.dirty, before.dirty);
    }

    #[test]
    fn wide_cursor_predicts_and_places_the_existing_root_fixture() {
        use crate::wrap::{GridView, WideCursor, WideSpanSlot};
        let tree = wide_long_crossing_span();
        let batch = super::Batch::new();
        let kids = super::Kids {
            tree: &tree,
            parent: 0,
            dense: false,
            batch: &batch,
        };
        let wrap = tree.styles[0].wrapping(false);
        let grid = wrap.cols(&kids, 200, false, Some(30));
        let widths = [10; 20];
        let rows = [10; 3];
        let view = GridView::borrowed(&grid, &widths).unwrap().with_rows(&rows);
        let mut columns = [WideSpanSlot::EMPTY; 20];
        let mut ended = [None; 20];
        let mut ahead_columns = [WideSpanSlot::EMPTY; 20];
        let mut ahead_ended = [None; 20];
        let mut cur = WideCursor::new(20, &mut columns, &mut ended).unwrap();
        let mut crossing = None;
        let mut follower = None;
        while let Some(slot) = cur.next(&wrap, &kids, 200, view) {
            while cur.take_ended().is_some() {}
            if slot.id == 16 {
                crossing = Some((slot.x, slot.y, slot.w));
                let mut storage = Some((&mut ahead_columns[..], &mut ahead_ended[..]));
                assert_eq!(
                    super::GridWalk::stretch_bottom(
                        &cur,
                        &wrap,
                        &kids,
                        200,
                        view,
                        16,
                        &mut storage
                    ),
                    Some(20)
                );
                assert_eq!(
                    super::GridWalk::stretch_bottom(
                        &cur,
                        &wrap,
                        &kids,
                        200,
                        view,
                        99,
                        &mut storage
                    ),
                    None
                );
                let mut ahead = cur.copy_into(&mut ahead_columns, &mut ahead_ended).unwrap();
                let mut bottom = None;
                while ahead.next(&wrap, &kids, 200, view).is_some() {
                    while let Some((id, y)) = ahead.take_ended() {
                        if id == 16 {
                            bottom = Some(y);
                        }
                    }
                }
                while let Some((id, y)) = ahead.take_ended() {
                    if id == 16 {
                        bottom = Some(y);
                    }
                }
                assert_eq!(bottom, Some(20));
            }
            if slot.id == 35 {
                follower = Some((slot.x, slot.y, slot.w));
            }
        }
        assert_eq!(crossing, Some((150, 0, 20)));
        assert_eq!(follower, Some((170, 10, 10)));
    }

    #[test]
    fn compact_span_lookahead_finds_only_the_requested_child() {
        use crate::wrap::{Cursor, GridView};
        let mut tree = wide_long_crossing_span();
        tree.styles[0].cols = 16;
        tree.styles[16].span = 1;
        let batch = super::Batch::new();
        let kids = super::Kids {
            tree: &tree,
            parent: 0,
            dense: false,
            batch: &batch,
        };
        let wrap = tree.styles[0].wrapping(false);
        let grid = wrap.cols(&kids, 160, false, Some(30));
        let widths = [10; 16];
        let rows = [10; 3];
        let view = GridView::borrowed(&grid, &widths).unwrap().with_rows(&rows);
        let mut cur = Cursor::new();
        while let Some(slot) = wrap.next_in(&kids, 160, view, &mut cur) {
            while cur.take_ended().is_some() {}
            if slot.id == 16 {
                assert_eq!(
                    super::GridWalk::stretch_bottom(&cur, &wrap, &kids, 160, view, 16, &mut None),
                    Some(20)
                );
                assert_eq!(
                    super::GridWalk::stretch_bottom(&cur, &wrap, &kids, 160, view, 99, &mut None),
                    None
                );
                return;
            }
        }
        panic!("spanning child was not visited");
    }

    #[test]
    fn wide_workspace_short_or_rows_exceeded_rejects_before_tree_writes() {
        use crate::wrap::WideSpanSlot;
        let columns = [Track::Fixed(10); 20];
        let rows = [Track::Fixed(10); 3];
        for short in 0..5 {
            let mut tree = wide_long_crossing_span();
            if short == 4 {
                tree.styles[16].row_span = 4;
            }
            let before = tree.clone();
            let mut output = [77; 23];
            let mut scratch = [Scratch::default(); 23];
            let mut spans = [WideSpanSlot::EMPTY; 20];
            let mut ended = [None; 20];
            let mut ahead_spans = [WideSpanSlot::EMPTY; 20];
            let mut ahead_ended = [None; 20];
            let result = super::layout_extended_wide(
                &mut tree,
                0,
                Rect::new(0, 0, 200, 30),
                ExtendedTracks {
                    columns: &columns,
                    rows: &rows,
                },
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch,
                },
                super::WideWorkspace {
                    columns: &mut spans[..if short == 0 { 19 } else { 20 }],
                    ended: &mut ended[..if short == 1 { 19 } else { 20 }],
                    ahead_columns: &mut ahead_spans[..if short == 2 { 19 } else { 20 }],
                    ahead_ended: &mut ahead_ended[..if short == 3 { 19 } else { 20 }],
                },
            );
            assert_eq!(
                result,
                Err(if short == 4 {
                    ExtendedLayoutError::InvalidSpan
                } else {
                    ExtendedLayoutError::WideWorkspace
                })
            );
            assert_eq!(tree.rects, before.rects);
            assert_eq!(tree.sizes, before.sizes);
            assert_eq!(tree.dirty, before.dirty);
            if short < 4 {
                assert_eq!(output, [77; 23]);
            }
        }
    }

    #[test]
    fn wide_track_workspace_short_after_success_is_atomic() {
        use crate::wrap::WideSpanSlot;

        let mut tree = wide_long_crossing_span();
        let columns = [Track::Fixed(10); 20];
        let rows = [Track::Fixed(10); 3];
        let tracks = ExtendedTracks {
            columns: &columns,
            rows: &rows,
        };
        let mut output = [77; 24];
        let mut scratch = [Scratch::default(); 24];
        let mut spans = [WideSpanSlot::EMPTY; 21];
        let mut ended = [None; 21];
        let mut ahead_spans = [WideSpanSlot::EMPTY; 21];
        let mut ahead_ended = [None; 21];
        let bounds = Rect::new(0, 0, 200, 30);
        super::layout_extended_wide(
            &mut tree,
            0,
            bounds,
            tracks,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
            super::WideWorkspace {
                columns: &mut spans,
                ended: &mut ended,
                ahead_columns: &mut ahead_spans,
                ahead_ended: &mut ahead_ended,
            },
        )
        .unwrap();
        assert_eq!(tree.rects[16], Rect::new(150, 0, 20, 20));
        assert_eq!(output[23], 77, "output tail is not track storage");

        // Deliberately keep nonempty state from the successful call. A rejected
        // request must not clear either the active ended queue or its lookahead.
        ended.fill(Some((usize::MAX, 81)));
        ahead_ended.fill(Some((usize::MAX - 1, 82)));
        let before = tree.clone();
        let expected_output = output;
        let expected_scratch = scratch;
        let expected_ended = ended;
        let expected_ahead_ended = ahead_ended;
        for short_output in [true, false] {
            let result = super::layout_extended_wide(
                &mut tree,
                0,
                bounds,
                tracks,
                ExtendedWorkspace {
                    output: &mut output[..if short_output { 22 } else { 24 }],
                    scratch: &mut scratch[..if short_output { 24 } else { 22 }],
                },
                super::WideWorkspace {
                    columns: &mut spans,
                    ended: &mut ended,
                    ahead_columns: &mut ahead_spans,
                    ahead_ended: &mut ahead_ended,
                },
            );
            assert_eq!(
                result,
                Err(ExtendedLayoutError::Workspace(if short_output {
                    BatchError::OutputTooShort
                } else {
                    BatchError::ScratchTooShort
                }))
            );
            assert_eq!(tree.rects, before.rects);
            assert_eq!(tree.sizes, before.sizes);
            assert_eq!(tree.dirty, before.dirty);
            assert_eq!(output, expected_output);
            assert_eq!(scratch, expected_scratch);
            assert_eq!(ended, expected_ended);
            assert_eq!(ahead_ended, expected_ahead_ended);
        }
    }

    #[test]
    fn regression_wide_row_span_needs_state_in_every_walk() {
        use crate::wrap::WideSpanSlot;
        let mut tree = wide_long_crossing_span();
        let columns = [Track::Fixed(10); 20];
        let rows = [Track::Fixed(10); 3];
        let mut output = [0; 23];
        let mut scratch = [Scratch::default(); 23];
        let mut spans = [WideSpanSlot::EMPTY; 20];
        let mut ended = [None; 20];
        let mut ahead_spans = [WideSpanSlot::EMPTY; 20];
        let mut ahead_ended = [None; 20];
        for (row_span, expected_height, follower_x) in [(2, 20, 170), (1, 10, 150), (2, 20, 170)] {
            tree.styles[16].row_span = row_span;
            super::layout_extended_wide(
                &mut tree,
                0,
                Rect::new(0, 0, 200, 30),
                ExtendedTracks {
                    columns: &columns,
                    rows: &rows,
                },
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch,
                },
                super::WideWorkspace {
                    columns: &mut spans,
                    ended: &mut ended,
                    ahead_columns: &mut ahead_spans,
                    ahead_ended: &mut ahead_ended,
                },
            )
            .unwrap();
            assert_eq!(
                (tree.rects[16], tree.rects[35]),
                (
                    Rect::new(150, 0, 20, expected_height),
                    Rect::new(follower_x, 10, 10, 10)
                ),
                "crossing span and the next row survive state reuse"
            );
        }
    }

    #[test]
    fn wide_fixed_gap_multiple_spans_match_independent_cell_oracle() {
        use crate::wrap::WideSpanSlot;

        // This reference uses a literal cell matrix rather than the engine's
        // cursor, span slots, row lookahead, or sizing helpers. The placement
        // cursor advances in sibling order and never backfills earlier holes.
        fn expected(tree: &WideLong, columns: usize) -> [Rect; 38] {
            let mut cells = [[false; 20]; 6];
            let mut rects = [Rect::new(0, 0, 0, 0); 38];
            rects[0] = Rect::new(11, 13, (columns as u32) * 10 + (columns as u32 - 1) * 3, 70);
            let (mut row, mut col) = (0, 0);
            for (id, rect) in rects.iter_mut().enumerate().skip(1) {
                let width = usize::from(tree.styles[id].span.max(1));
                let height = usize::from(tree.styles[id].row_span.max(1));
                loop {
                    assert!(row + height <= cells.len(), "fixture exceeds declared rows");
                    if col + width > columns {
                        row += 1;
                        col = 0;
                        continue;
                    }
                    let free = cells[row..row + height]
                        .iter()
                        .all(|r| r[col..col + width].iter().all(|occupied| !occupied));
                    if free {
                        break;
                    }
                    col += 1;
                }
                for r in &mut cells[row..row + height] {
                    r[col..col + width].fill(true);
                }
                *rect = Rect::new(
                    11 + (col as i32) * 13,
                    13 + (row as i32) * 12,
                    width as u32 * 10 + (width as u32 - 1) * 3,
                    height as u32 * 10 + (height as u32 - 1) * 2,
                );
                col += width;
            }
            rects
        }

        let mut tree = wide_long_crossing_span();
        let mut output = [0; 26];
        let mut scratch = [Scratch::default(); 26];
        let mut spans = [WideSpanSlot::EMPTY; 20];
        let mut ended = [None; 20];
        let mut ahead_spans = [WideSpanSlot::EMPTY; 20];
        let mut ahead_ended = [None; 20];
        let columns = [Track::Fixed(10); 20];
        let rows = [Track::Fixed(10); 6];
        for (count, pattern) in [(17, 0), (20, 1), (17, 2), (20, 0)] {
            let width = count as u32 * 10 + (count as u32 - 1) * 3;
            tree.styles[0] = Style {
                width: Length::Fixed(width),
                height: Length::Fixed(70),
                cols: count as u8,
                gap: 3,
                row_gap: Some(2),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            };
            for (id, style) in tree.styles.iter_mut().enumerate().skip(1) {
                style.span = if (id + pattern) % 9 == 0 { 2 } else { 1 };
                style.row_span = if (id + pattern * 3) % 11 == 0 { 2 } else { 1 };
            }
            // Exercise the first wide-only columns, not just row spans in
            // the compact prefix. Other spans are simultaneously live.
            tree.styles[16].span = 2;
            tree.styles[16].row_span = 2;
            let oracle = expected(&tree, count);
            if (count, pattern) == (20, 1) {
                // A wide-only occupied cell forces this follower to column 18.
                assert_eq!(oracle[31], Rect::new(245, 25, 10, 10));
            }
            super::layout_extended_wide(
                &mut tree,
                0,
                Rect::new(11, 13, width, 70),
                ExtendedTracks {
                    columns: &columns[..count],
                    rows: &rows,
                },
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch,
                },
                super::WideWorkspace {
                    columns: &mut spans,
                    ended: &mut ended,
                    ahead_columns: &mut ahead_spans,
                    ahead_ended: &mut ahead_ended,
                },
            )
            .unwrap();
            for (id, expected) in oracle.iter().enumerate() {
                assert_eq!(
                    &tree.rects[id], expected,
                    "columns={count} pattern={pattern} child={id}"
                );
            }
        }
    }

    #[test]
    fn wide_root_with_nested_compact_grid_reuses_state_like_fresh() {
        use crate::wrap::WideSpanSlot;

        // The root has 37 children. Child 16 crosses column 15 and contains
        // four children of its own, which use the compact grid cursor.
        #[derive(Clone)]
        struct NestedWide {
            styles: [Style; 42],
            sizes: [Size; 42],
            rects: [Rect; 42],
            dirty: [Dirty; 42],
        }
        impl Nodes for NestedWide {
            type Id = usize;
            fn style(&self, id: usize) -> Style {
                self.styles[id]
            }
            fn parent(&self, id: usize) -> Option<usize> {
                match id {
                    0 => None,
                    1..=37 => Some(0),
                    _ => Some(16),
                }
            }
            fn first_child(&self, id: usize) -> Option<usize> {
                match id {
                    0 => Some(1),
                    16 => Some(38),
                    _ => None,
                }
            }
            fn next_sibling(&self, id: usize) -> Option<usize> {
                match id {
                    1..=36 | 38..=40 => Some(id + 1),
                    _ => None,
                }
            }
            fn measured(&self, id: usize) -> Size {
                self.sizes[id]
            }
            fn set_measured(&mut self, id: usize, size: Size) {
                self.sizes[id] = size;
            }
            fn rect(&self, id: usize) -> Rect {
                self.rects[id]
            }
            fn set_rect(&mut self, id: usize, rect: Rect) {
                self.rects[id] = rect;
            }
            fn dirty(&self, id: usize) -> Dirty {
                self.dirty[id]
            }
            fn set_dirty(&mut self, id: usize, dirty: Dirty) {
                self.dirty[id] = dirty;
            }
        }
        fn tree(row_span: u8) -> NestedWide {
            let mut styles = [Style::DEFAULT; 42];
            styles[0] = Style {
                width: Length::Fixed(200),
                height: Length::Fixed(30),
                cols: 20,
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            };
            styles[16] = Style {
                cols: 2,
                span: 2,
                row_span,
                rows: crate::style::Track::fixed(10),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            };
            styles[38].row_span = 2;
            NestedWide {
                styles,
                sizes: [Size::new(1, 2); 42],
                rects: [Rect::new(7, 8, 9, 10); 42],
                dirty: [Dirty::ALL; 42],
            }
        }
        struct Storage {
            output: [u32; 23],
            scratch: [Scratch; 23],
            spans: [WideSpanSlot<usize>; 20],
            ended: [Option<(usize, u32)>; 20],
            ahead_spans: [WideSpanSlot<usize>; 20],
            ahead_ended: [Option<(usize, u32)>; 20],
        }
        impl Storage {
            fn new() -> Self {
                Self {
                    output: [0; 23],
                    scratch: [Scratch::default(); 23],
                    spans: [WideSpanSlot::EMPTY; 20],
                    ended: [None; 20],
                    ahead_spans: [WideSpanSlot::EMPTY; 20],
                    ahead_ended: [None; 20],
                }
            }
        }
        fn run(tree: &mut NestedWide, storage: &mut Storage) {
            let columns = [Track::Fixed(10); 20];
            let rows = [Track::Fixed(10); 3];
            super::layout_extended_wide(
                tree,
                0,
                Rect::new(11, 13, 200, 30),
                ExtendedTracks {
                    columns: &columns,
                    rows: &rows,
                },
                ExtendedWorkspace {
                    output: &mut storage.output,
                    scratch: &mut storage.scratch,
                },
                super::WideWorkspace {
                    columns: &mut storage.spans,
                    ended: &mut storage.ended,
                    ahead_columns: &mut storage.ahead_spans,
                    ahead_ended: &mut storage.ahead_ended,
                },
            )
            .unwrap();
        }
        let mut reused = tree(2);
        let mut storage = Storage::new();
        for (row_span, expected_height, follower_x) in [(2, 20, 181), (1, 10, 161), (2, 20, 181)] {
            reused.styles[16].row_span = row_span;
            run(&mut reused, &mut storage);
            let mut fresh = tree(row_span);
            run(&mut fresh, &mut Storage::new());
            assert_eq!(reused.rects, fresh.rects, "row span {row_span}");
            assert_eq!(reused.sizes, fresh.sizes, "row span {row_span}");
            assert_eq!(reused.rects[16], Rect::new(161, 13, 20, expected_height));
            assert_eq!(reused.rects[35], Rect::new(follower_x, 23, 10, 10));
            assert_eq!(
                &reused.rects[38..42],
                &[
                    Rect::new(161, 13, 10, 20),
                    Rect::new(171, 13, 10, 10),
                    Rect::new(171, 23, 10, 10),
                    Rect::new(161, 33, 10, 10),
                ]
            );
        }
    }

    #[test]
    fn extended_workspace_requirements_match_all_entry_points() {
        use super::{
            ExtendedIndexSlot, ExtendedRequirements, ExtendedTemplate, IndexedExtendedLayoutError,
            extended_requirements, layout_extended_many, layout_extended_many_indexed,
        };
        let cols = [Track::Fixed(10); 20];
        let rows = [Track::Fixed(10); 3];
        let tracks = ExtendedTracks {
            columns: &cols,
            rows: &rows,
        };
        let templates = [ExtendedTemplate { node: 0, tracks }];
        let root_req = tracks.requirements().unwrap();
        let req = extended_requirements(&templates).unwrap();
        assert_eq!(
            root_req,
            ExtendedRequirements {
                output: 23,
                scratch: 23,
                index: 0
            }
        );
        assert_eq!(
            req,
            ExtendedRequirements {
                output: 23,
                scratch: 23,
                index: 1
            }
        );
        assert_eq!(
            extended_requirements::<usize>(&[]).unwrap(),
            ExtendedRequirements::default()
        );
        assert_eq!(
            extended_requirements(&[templates[0], templates[0]]).unwrap(),
            ExtendedRequirements {
                output: 46,
                scratch: 46,
                index: 2
            }
        );
        // Counts do not assert valid mappings, including duplicate node IDs.
        let mut overflow = ExtendedRequirements {
            output: usize::MAX,
            ..ExtendedRequirements::default()
        };
        assert_eq!(overflow.add_tracks(tracks), Err(BatchError::CountOverflow));
        assert_eq!(overflow.output, usize::MAX);
        assert_eq!(overflow.scratch, 0);

        let bounds = Rect::new(0, 0, 200, 30);
        let mut output = [0; 23];
        let mut scratch = [Scratch::default(); 23];
        let mut index = [ExtendedIndexSlot::default(); 1];
        let mut a = Wide::new();
        let mut b = a.clone();
        let mut c = a.clone();
        layout_extended(
            &mut a,
            0,
            bounds,
            tracks,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        layout_extended_many(
            &mut b,
            0,
            bounds,
            &templates,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        layout_extended_many_indexed(
            &mut c,
            0,
            bounds,
            &templates,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
            &mut index,
        )
        .unwrap();
        assert_eq!(a.rects, b.rects);
        assert_eq!(a.rects, c.rects);
        let mut short = Wide::new();
        let before = short.clone();
        output.fill(77);
        assert_eq!(
            layout_extended(
                &mut short,
                0,
                bounds,
                tracks,
                ExtendedWorkspace {
                    output: &mut output[..root_req.output - 1],
                    scratch: &mut scratch
                }
            ),
            Err(ExtendedLayoutError::Workspace(BatchError::OutputTooShort))
        );
        assert_eq!(
            layout_extended_many(
                &mut short,
                0,
                bounds,
                &templates,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch[..req.scratch - 1]
                }
            ),
            Err(ExtendedLayoutError::Workspace(BatchError::ScratchTooShort))
        );
        assert_eq!(
            layout_extended_many_indexed(
                &mut short,
                0,
                bounds,
                &templates,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                },
                &mut index[..req.index - 1]
            ),
            Err(IndexedExtendedLayoutError::IndexTooShort)
        );
        assert_eq!(short.rects, before.rects);
        assert_eq!(short.sizes, before.sizes);
        assert_eq!(short.dirty, before.dirty);
        assert_eq!(output, [77; 23]);
    }

    #[test]
    fn regression_extended_wide_span_preflight_agrees_and_rejects_atomically() {
        use super::{
            ExtendedIndexSlot, ExtendedTemplate, IndexedExtendedLayoutError, layout_extended_many,
            layout_extended_many_indexed,
        };
        let cols = [Track::Fixed(10); 20];
        let rows = [Track::Fixed(10); 3];
        let tracks = ExtendedTracks {
            columns: &cols,
            rows: &rows,
        };
        let templates = [ExtendedTemplate { node: 0, tracks }];
        let bounds = Rect::new(0, 0, 200, 30);
        // A span ending at column 16 is tracked; ordinary children beyond it are valid.
        let mut a = Wide::new();
        a.styles[15].span = 2;
        a.styles[15].row_span = 2;
        let mut b = a.clone();
        let mut c = a.clone();
        let mut output = [0; 23];
        let mut scratch = [Scratch::default(); 23];
        layout_extended(
            &mut a,
            0,
            bounds,
            tracks,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        layout_extended_many(
            &mut b,
            0,
            bounds,
            &templates,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        let mut index = [ExtendedIndexSlot::default(); 1];
        layout_extended_many_indexed(
            &mut c,
            0,
            bounds,
            &templates,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
            &mut index,
        )
        .unwrap();
        assert_eq!(a.rects, b.rects);
        assert_eq!(a.rects, c.rects);
        assert_eq!(a.rects[15], Rect::new(140, 0, 20, 20));
        assert_eq!(a.rects[16].x, 160);
        // A span crossing the bookkeeping boundary is not silently shortened.
        let mut bad = Wide::new();
        bad.styles[16].span = 2;
        bad.styles[16].row_span = 2;
        let before = bad.clone();
        assert_eq!(
            layout_extended(
                &mut bad,
                0,
                bounds,
                tracks,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                }
            ),
            Err(ExtendedLayoutError::InvalidSpan)
        );
        assert_eq!(
            layout_extended_many(
                &mut bad,
                0,
                bounds,
                &templates,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                }
            ),
            Err(ExtendedLayoutError::InvalidSpan)
        );
        assert_eq!(
            layout_extended_many_indexed(
                &mut bad,
                0,
                bounds,
                &templates,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                },
                &mut index
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::InvalidSpan
            ))
        );
        assert_eq!(bad.rects, before.rects);
        assert_eq!(bad.sizes, before.sizes);
        assert_eq!(bad.dirty, before.dirty);
        // A one-column span starting immediately beyond the boundary is also rejected.
        bad.styles[16] = Style::DEFAULT;
        bad.styles[17].row_span = 2;
        assert_eq!(
            layout_extended(
                &mut bad,
                0,
                bounds,
                tracks,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                }
            ),
            Err(ExtendedLayoutError::InvalidSpan)
        );
        assert_eq!(
            layout_extended_many(
                &mut bad,
                0,
                bounds,
                &templates,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                }
            ),
            Err(ExtendedLayoutError::InvalidSpan)
        );
        assert_eq!(
            layout_extended_many_indexed(
                &mut bad,
                0,
                bounds,
                &templates,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                },
                &mut index
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::InvalidSpan
            ))
        );
        assert_eq!(
            layout_extended(
                &mut bad,
                0,
                bounds,
                tracks,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch[..22]
                }
            ),
            Err(ExtendedLayoutError::Workspace(BatchError::ScratchTooShort))
        );
        assert_eq!(
            layout_extended_many(
                &mut bad,
                0,
                bounds,
                &templates,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch[..22]
                }
            ),
            Err(ExtendedLayoutError::Workspace(BatchError::ScratchTooShort))
        );
        assert_eq!(
            layout_extended_many_indexed(
                &mut bad,
                0,
                bounds,
                &templates,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch[..22]
                },
                &mut index
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::Workspace(BatchError::ScratchTooShort)
            ))
        );
        assert_eq!(bad.rects, before.rects);
        assert_eq!(bad.sizes, before.sizes);
        assert_eq!(bad.dirty, before.dirty);
    }

    #[derive(Clone)]
    struct Nested {
        styles: [Style; 14],
        sizes: [Size; 14],
        rects: [Rect; 14],
        dirty: [Dirty; 14],
    }
    impl Nested {
        fn new() -> Self {
            let mut styles = [Style::DEFAULT; 14];
            styles[0] = Style {
                width: Length::Fixed(1202),
                height: Length::Fixed(300),
                ..Style::DEFAULT
            };
            styles[1] = Style {
                width: Length::Fixed(1202),
                height: Length::Fixed(300),
                cols: 12,
                gap: 10,
                row_gap: Some(8),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            };
            styles[2].row_span = 2;
            Self {
                styles,
                sizes: [Size::new(0, 0); 14],
                rects: [Rect::new(71, 72, 73, 74); 14],
                dirty: [Dirty::ALL; 14],
            }
        }
    }
    impl Nodes for Nested {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            match id {
                0 => None,
                1 => Some(0),
                _ => Some(1),
            }
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            match id {
                0 => Some(1),
                1 => Some(2),
                _ => None,
            }
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (2..13).contains(&id).then_some(id + 1)
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, s: Size) {
            self.sizes[id] = s;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, r: Rect) {
            self.rects[id] = r;
        }
        fn dirty(&self, id: usize) -> Dirty {
            self.dirty[id]
        }
        fn set_dirty(&mut self, id: usize, d: Dirty) {
            self.dirty[id] = d;
        }
    }

    #[test]
    fn review_subtree_percent_column_uses_supplied_layout_bounds() {
        let mut tree = Nested::new();
        tree.styles[0].height = Length::Content;
        tree.styles[1] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        for style in &mut tree.styles[2..14] {
            *style = Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..Style::DEFAULT
            };
        }
        super::layout(&mut tree, 1, crate::Rect::new(0, 0, 100, 200));
        assert_eq!(tree.rects[1], crate::Rect::new(0, 0, 100, 100));
        assert_eq!(tree.rects[2], crate::Rect::new(0, 0, 20, 50));
    }

    #[test]
    fn review_switching_between_whole_tree_and_subtree_rechecks_basis() {
        let mut tree = Nested::new();
        tree.styles[0] = Style {
            width: Length::Fixed(100),
            height: Length::Content,
            min: Size::new(0, 200),
            ..Style::DEFAULT
        };
        tree.styles[1] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        for style in &mut tree.styles[2..14] {
            *style = Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..Style::DEFAULT
            };
        }
        let bounds = Rect::new(0, 0, 100, 200);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[1].h, 100);
        assert_eq!(tree.rects[2].h, 0);
        super::layout(&mut tree, 1, bounds);
        assert_eq!(tree.rects[1].h, 100);
        assert_eq!(tree.rects[2].h, 50);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[1].h, 100);
        assert_eq!(tree.rects[2].h, 0);
    }

    #[test]
    fn review_context_switch_restores_changed_subtree_rect() {
        let mut tree = Nested::new();
        tree.styles[0] = Style {
            width: Length::Fixed(100),
            height: Length::Fixed(200),
            ..Style::DEFAULT
        };
        tree.styles[1] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        for style in &mut tree.styles[2..14] {
            *style = Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..Style::DEFAULT
            };
        }
        let bounds = Rect::new(0, 0, 100, 200);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[1].h, 100);
        super::layout(&mut tree, 1, Rect::new(0, 0, 100, 300));
        assert_eq!(tree.rects[1].h, 150);
        let mut fresh = tree.clone();
        fresh.dirty = [Dirty::ALL; 14];
        super::layout(&mut tree, 0, bounds);
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(tree.rects[1], fresh.rects[1]);
        assert_eq!(tree.rects[2], fresh.rects[2]);
    }

    #[test]
    fn review_fixed_subtree_context_move_restores_parent_geometry() {
        let mut tree = Nested::new();
        tree.styles[0] = Style {
            width: Length::Fixed(100),
            height: Length::Fixed(200),
            ..Style::DEFAULT
        };
        tree.styles[1] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Fixed(100),
            ..Style::DEFAULT
        };
        for style in &mut tree.styles[2..14] {
            *style = Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..Style::DEFAULT
            };
        }
        let bounds = Rect::new(0, 0, 100, 200);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[1].x, 0);
        super::layout(&mut tree, 1, Rect::new(0, 0, 100, 300));
        assert!(tree.dirty.iter().all(|d| d.idle()));
        for (x, y) in [(30, 0), (0, 35), (-20, 15)] {
            let subtree_bounds = Rect::new(x, y, 100, 300);
            super::layout(&mut tree, 1, subtree_bounds);
            assert_eq!((tree.rects[1].x, tree.rects[1].y), (x, y));
            // Repeating the same subtree call must not lose the dirty path.
            super::layout(&mut tree, 1, subtree_bounds);
            let mut fresh = tree.clone();
            fresh.dirty = [Dirty::ALL; 14];
            super::layout(&mut tree, 0, bounds);
            super::layout(&mut fresh, 0, bounds);
            assert_eq!(tree.rects, fresh.rects);
        }
    }

    #[test]
    fn review_ancestor_definiteness_change_invalidates_clean_flow() {
        let mut tree = Nested::new();
        tree.styles[0] = Style {
            width: Length::Fixed(100),
            height: Length::Fixed(200),
            ..Style::DEFAULT
        };
        tree.styles[1] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        for style in &mut tree.styles[2..14] {
            *style = Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..Style::DEFAULT
            };
        }
        let bounds = crate::Rect::new(0, 0, 100, 200);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[2].h, 50);
        tree.styles[0].height = Length::Content;
        tree.styles[0].min.h = 200;
        let mut fresh = tree.clone();
        fresh.dirty = [Dirty::ALL; 14];
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(tree.rects[0], fresh.rects[0]);
        assert_eq!(tree.rects[1], fresh.rects[1]);
        assert_eq!(tree.rects[2], fresh.rects[2]);
    }

    #[test]
    fn review_ancestor_becomes_definite_without_resizing() {
        let mut tree = Nested::new();
        tree.styles[0] = Style {
            width: Length::Fixed(100),
            height: Length::Content,
            min: Size::new(0, 200),
            ..Style::DEFAULT
        };
        tree.styles[1] = Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Percent(50),
            ..Style::DEFAULT
        };
        for style in &mut tree.styles[2..14] {
            *style = Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..Style::DEFAULT
            };
        }
        let bounds = crate::Rect::new(0, 0, 100, 200);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[2].h, 0);
        tree.styles[0].height = Length::Fixed(200);
        let mut fresh = tree.clone();
        fresh.dirty = [Dirty::ALL; 14];
        super::mark(&mut tree, 0);
        super::layout(&mut tree, 0, bounds);
        super::layout(&mut fresh, 0, bounds);
        assert_eq!(tree.rects[0], fresh.rects[0]);
        assert_eq!(tree.rects[1], fresh.rects[1]);
        assert_eq!(tree.rects[2], fresh.rects[2]);
    }

    #[test]
    fn nested_extended_grid_matches_the_same_root_grid() {
        use super::{ExtendedTemplate, layout_extended_many};
        let columns = [Track::Fixed(91); 12];
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let tracks = ExtendedTracks {
            columns: &columns,
            rows: &rows,
        };
        let entries = [ExtendedTemplate { node: 1, tracks }];
        let mut nested = Nested::new();
        let mut output = [0; 15];
        let mut scratch = [Scratch::default(); 15];
        layout_extended_many(
            &mut nested,
            0,
            Rect::new(0, 0, 1202, 300),
            &entries,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        let mut root = Nested::new();
        layout_extended(
            &mut root,
            1,
            Rect::new(0, 0, 1202, 300),
            tracks,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        assert_eq!(&nested.rects[1..], &root.rects[1..]);
        assert_eq!(nested.rects[2], Rect::new(0, 0, 91, 228));
    }

    #[test]
    fn missing_template_and_short_nested_buffers_leave_the_tree_untouched() {
        use super::{ExtendedTemplate, layout_extended_many};
        let columns = [Track::Fixed(91); 12];
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let tracks = ExtendedTracks {
            columns: &columns,
            rows: &rows,
        };
        let entries = [ExtendedTemplate { node: 1, tracks }];
        let mut tree = Nested::new();
        let original = tree.clone();
        let mut output = [0; 15];
        let mut scratch = [Scratch::default(); 15];
        assert_eq!(
            layout_extended_many(
                &mut tree,
                0,
                Rect::new(0, 0, 1202, 300),
                &[],
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                }
            ),
            Err(ExtendedLayoutError::InvalidTemplate)
        );
        assert_eq!(
            layout_extended_many(
                &mut tree,
                0,
                Rect::new(0, 0, 1202, 300),
                &entries,
                ExtendedWorkspace {
                    output: &mut output[..14],
                    scratch: &mut scratch
                }
            ),
            Err(ExtendedLayoutError::Workspace(BatchError::OutputTooShort))
        );
        assert_eq!(
            layout_extended_many(
                &mut tree,
                0,
                Rect::new(0, 0, 1202, 300),
                &entries,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch[..14]
                }
            ),
            Err(ExtendedLayoutError::Workspace(BatchError::ScratchTooShort))
        );
        assert_eq!(tree.rects, original.rects);
        assert_eq!(tree.sizes, original.sizes);
        assert_eq!(tree.dirty, original.dirty);
    }

    #[test]
    fn indexed_extended_grid_matches_unordered_templates_and_rejects_atomically() {
        use super::{
            ExtendedIndexSlot, ExtendedTemplate, IndexedExtendedLayoutError, layout_extended_many,
            layout_extended_many_indexed,
        };
        let root_columns = [Track::Fixed(1202)];
        let root_rows = [Track::Fixed(300)];
        let columns = [Track::Fixed(91); 12];
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let tracks = ExtendedTracks {
            columns: &columns,
            rows: &rows,
        };
        let root_tracks = ExtendedTracks {
            columns: &root_columns,
            rows: &root_rows,
        };
        // Node order differs from template order, and the two outputs have different lengths.
        let entries = [
            ExtendedTemplate { node: 1, tracks },
            ExtendedTemplate {
                node: 0,
                tracks: root_tracks,
            },
        ];
        assert_eq!(
            super::extended_requirements(&entries).unwrap(),
            super::ExtendedRequirements {
                output: 17,
                scratch: 17,
                index: 2,
            }
        );
        let mut baseline = Nested::new();
        baseline.styles[0].cols = 1;
        let mut indexed = baseline.clone();
        let mut a = [0; 17];
        let mut b = [0; 17];
        let mut sa = [Scratch::default(); 17];
        let mut sb = [Scratch::default(); 17];
        let mut index = [ExtendedIndexSlot::default(); 3];
        index[2] = ExtendedIndexSlot {
            template: 19,
            offset: 23,
            seen: true,
        };
        let bounds = Rect::new(0, 0, 1202, 300);
        layout_extended_many(
            &mut baseline,
            0,
            bounds,
            &entries,
            ExtendedWorkspace {
                output: &mut a,
                scratch: &mut sa,
            },
        )
        .unwrap();
        layout_extended_many_indexed(
            &mut indexed,
            0,
            bounds,
            &entries,
            ExtendedWorkspace {
                output: &mut b,
                scratch: &mut sb,
            },
            &mut index,
        )
        .unwrap();
        assert_eq!(a, b);
        assert_eq!(baseline.rects, indexed.rects);
        assert_eq!(baseline.sizes, indexed.sizes);
        assert_eq!(baseline.dirty, indexed.dirty);
        assert_eq!(index[2].template, 19); // caller's unused tail stays untouched
        assert_eq!(index[2].offset, 23);
        assert!(index[2].seen);

        let original = indexed.clone();
        let duplicate = [entries[0], entries[0]];
        let outside = [entries[0], ExtendedTemplate { node: 99, tracks }];
        let missing = [entries[1]];
        for (templates, index_len, expected) in [
            (&entries[..], 1, IndexedExtendedLayoutError::IndexTooShort),
            (
                &duplicate[..],
                2,
                IndexedExtendedLayoutError::Layout(ExtendedLayoutError::InvalidTemplate),
            ),
            (
                &outside[..],
                2,
                IndexedExtendedLayoutError::Layout(ExtendedLayoutError::InvalidTemplate),
            ),
            (
                &missing[..],
                2,
                IndexedExtendedLayoutError::Layout(ExtendedLayoutError::InvalidTemplate),
            ),
        ] {
            assert_eq!(
                layout_extended_many_indexed(
                    &mut indexed,
                    0,
                    bounds,
                    templates,
                    ExtendedWorkspace {
                        output: &mut b,
                        scratch: &mut sb
                    },
                    &mut index[..index_len]
                ),
                Err(expected)
            );
            assert_eq!(indexed.rects, original.rects);
            assert_eq!(indexed.sizes, original.sizes);
            assert_eq!(indexed.dirty, original.dirty);
        }
        // An invalid axis and short scratch must be rejected before sizing writes.
        let bad_columns = [Track::Fraction { min: 0, weight: 0 }; 12];
        let bad_entries = [
            ExtendedTemplate {
                node: 1,
                tracks: ExtendedTracks {
                    columns: &bad_columns,
                    rows: &rows,
                },
            },
            entries[1],
        ];
        let before_output = b;
        let before_scratch = sb;
        let bad = layout_extended_many_indexed(
            &mut indexed,
            0,
            bounds,
            &bad_entries,
            ExtendedWorkspace {
                output: &mut b,
                scratch: &mut sb,
            },
            &mut index,
        );
        assert_eq!(
            bad,
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::Workspace(BatchError::InvalidAxis {
                    index: 0,
                    error: crate::extended_grid::Error::ZeroWeight
                })
            ))
        );
        assert_eq!(b, before_output);
        assert_eq!(sb, before_scratch);
        assert_eq!(
            layout_extended_many_indexed(
                &mut indexed,
                0,
                bounds,
                &entries,
                ExtendedWorkspace {
                    output: &mut b,
                    scratch: &mut sb[..16]
                },
                &mut index
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::Workspace(BatchError::ScratchTooShort)
            ))
        );
        assert_eq!(b, before_output);
        assert_eq!(sb, before_scratch);
        assert_eq!(indexed.rects, original.rects);
        assert_eq!(indexed.sizes, original.sizes);
        assert_eq!(indexed.dirty, original.dirty);

        indexed.styles[2].row_span = 9;
        let original = indexed.clone();
        assert_eq!(
            layout_extended_many_indexed(
                &mut indexed,
                0,
                bounds,
                &entries,
                ExtendedWorkspace {
                    output: &mut b,
                    scratch: &mut sb
                },
                &mut index
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::InvalidSpan
            ))
        );
        assert_eq!(indexed.rects, original.rects);
        assert_eq!(indexed.sizes, original.sizes);
        assert_eq!(indexed.dirty, original.dirty);
        assert_eq!(
            layout_extended_many_indexed(
                &mut indexed,
                0,
                bounds,
                &entries,
                ExtendedWorkspace {
                    output: &mut b[..16],
                    scratch: &mut sb
                },
                &mut index
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::Workspace(BatchError::OutputTooShort)
            ))
        );
    }

    /// Template sorting must retain the original output offsets, even across a
    /// short-workspace rejection and a later call with the templates reversed.
    #[test]
    fn indexed_batch_reorders_offsets_after_atomic_short_scratch() {
        use super::{
            ExtendedIndexSlot, ExtendedTemplate, IndexedExtendedLayoutError,
            layout_extended_many_indexed,
        };
        let root_columns = [Track::Fixed(1202)];
        let root_rows = [Track::Fixed(300)];
        let nested_columns = [Track::Fixed(91); 12];
        let nested_rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let root = ExtendedTemplate {
            node: 0,
            tracks: ExtendedTracks {
                columns: &root_columns,
                rows: &root_rows,
            },
        };
        let nested = ExtendedTemplate {
            node: 1,
            tracks: ExtendedTracks {
                columns: &nested_columns,
                rows: &nested_rows,
            },
        };
        let mut tree = Nested::new();
        tree.styles[0].cols = 1;
        let mut output = [0; 17];
        let mut scratch = [Scratch::default(); 17];
        let mut index = [ExtendedIndexSlot::default(); 2];
        let bounds = Rect::new(13, 17, 1202, 300);
        let entries = [nested, root];
        layout_extended_many_indexed(
            &mut tree,
            0,
            bounds,
            &entries,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
            &mut index,
        )
        .unwrap();
        assert_eq!(&output[..12], &[91; 12]);
        assert_eq!(&output[12..15], &[40, 180, 64]);
        assert_eq!(&output[15..], &[1202, 300]);
        assert_eq!(tree.rects[0], bounds);
        assert_eq!(tree.rects[1], bounds);
        // Independent grid arithmetic: row gap 8, column gap 10, origin (13,17).
        assert_eq!(tree.rects[2], Rect::new(13, 17, 91, 228));
        for col in 1..12 {
            assert_eq!(
                tree.rects[col + 2],
                Rect::new(13 + col as i32 * 101, 17, 91, 40)
            );
        }
        let before = tree.clone();
        let before_output = output;
        let before_scratch = scratch;
        let reversed = [root, nested];
        assert_eq!(
            layout_extended_many_indexed(
                &mut tree,
                0,
                bounds,
                &reversed,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch[..16]
                },
                &mut index
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::Workspace(BatchError::ScratchTooShort)
            ))
        );
        assert_eq!(tree.rects, before.rects);
        assert_eq!(tree.sizes, before.sizes);
        assert_eq!(tree.dirty, before.dirty);
        assert_eq!(output, before_output);
        assert_eq!(scratch, before_scratch);
        // Re-run from fresh geometry with the same index and workspaces, but the
        // opposite template order, proving offsets follow entries, not IDs.
        let mut next = Nested::new();
        next.styles[0].cols = 1;
        layout_extended_many_indexed(
            &mut next,
            0,
            bounds,
            &reversed,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
            &mut index,
        )
        .unwrap();
        assert_eq!(&output[..2], &[1202, 300]);
        assert_eq!(&output[2..14], &[91; 12]);
        assert_eq!(&output[14..], &[40, 180, 64]);
        assert_eq!(next.rects, before.rects);
        assert_eq!(next.sizes, before.sizes);
        let before = next.clone();
        let before_output = output;
        let before_scratch = scratch;
        // Both IDs were marked seen on the preceding call, but root 0 is not
        // in node 1's subtree. Reusing the index must clear its seen bits.
        assert_eq!(
            layout_extended_many_indexed(
                &mut next,
                1,
                bounds,
                &reversed,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                },
                &mut index,
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::InvalidTemplate
            ))
        );
        assert_eq!(next.rects, before.rects);
        assert_eq!(next.sizes, before.sizes);
        assert_eq!(next.dirty, before.dirty);
        assert_eq!(output, before_output);
        assert_eq!(scratch, before_scratch);
    }

    /// Reused indexed buffers follow new wide template dimensions, not stale
    /// offsets, even after an atomic short-scratch failure.
    #[test]
    fn indexed_nested_wide_template_changes_after_short_scratch() {
        use super::{
            ExtendedIndexSlot, ExtendedTemplate, IndexedExtendedLayoutError,
            layout_extended_many_indexed,
        };
        let root_cols = [Track::Fixed(500)];
        let root_rows = [Track::Fixed(100)];
        let root = ExtendedTemplate {
            node: 0,
            tracks: ExtendedTracks {
                columns: &root_cols,
                rows: &root_rows,
            },
        };
        let first_cols =
            core::array::from_fn::<_, 20, _>(|i| Track::Fixed(if i % 2 == 0 { 10 } else { 20 }));
        let second_cols = [Track::Fixed(20); 17];
        let first_rows = [Track::Fixed(20), Track::Fixed(30)];
        let second_rows = [Track::Fixed(14), Track::Fixed(23)];
        let first = ExtendedTemplate {
            node: 1,
            tracks: ExtendedTracks {
                columns: &first_cols,
                rows: &first_rows,
            },
        };
        let second = ExtendedTemplate {
            node: 1,
            tracks: ExtendedTracks {
                columns: &second_cols,
                rows: &second_rows,
            },
        };
        let mut tree = Nested::new();
        tree.styles[0] = Style {
            width: Length::Fixed(500),
            height: Length::Fixed(100),
            cols: 1,
            ..Style::DEFAULT
        };
        tree.styles[1] = Style {
            width: Length::Fixed(500),
            height: Length::Fixed(100),
            cols: 20,
            gap: 2,
            row_gap: Some(3),
            align: CrossAlign::Stretch,
            ..Style::DEFAULT
        };
        let bounds = Rect::new(13, 17, 500, 100);
        let mut output = [77; 25];
        let mut scratch = [Scratch::default(); 25];
        let mut index = [ExtendedIndexSlot::default(); 2];
        layout_extended_many_indexed(
            &mut tree,
            0,
            bounds,
            &[first, root],
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
            &mut index,
        )
        .unwrap();
        assert_eq!(tree.rects[0], bounds);
        assert_eq!(tree.rects[1], bounds);
        for (id, rect) in tree.rects.iter().enumerate().skip(2) {
            let col = id - 2;
            // Every pair occupies 10 + gap + 20 + gap = 34 pixels.
            let x = 13 + (col / 2) as i32 * 34 + if col % 2 == 0 { 0 } else { 12 };
            let width = if col % 2 == 0 { 10 } else { 20 };
            assert_eq!(
                *rect,
                Rect::new(x, 17, width, if id == 2 { 53 } else { 20 })
            );
        }
        assert_eq!(&output[20..24], &[20, 30, 500, 100]);
        assert_eq!(output[24], 77);

        // The rejected request uses different count and order. The sizing
        // slices and every tree write remain untouched; index is scratch.
        tree.styles[1].cols = 17;
        let before = tree.clone();
        let before_output = output;
        let before_scratch = scratch;
        for short_output in [false, true] {
            assert_eq!(
                layout_extended_many_indexed(
                    &mut tree,
                    0,
                    bounds,
                    &[root, second],
                    ExtendedWorkspace {
                        output: &mut output[..if short_output { 20 } else { 25 }],
                        scratch: &mut scratch[..if short_output { 25 } else { 20 }],
                    },
                    &mut index,
                ),
                Err(IndexedExtendedLayoutError::Layout(
                    ExtendedLayoutError::Workspace(if short_output {
                        BatchError::OutputTooShort
                    } else {
                        BatchError::ScratchTooShort
                    })
                ))
            );
            assert_eq!(tree.rects, before.rects);
            assert_eq!(tree.sizes, before.sizes);
            assert_eq!(tree.dirty, before.dirty);
            assert_eq!(output, before_output);
            assert_eq!(scratch, before_scratch);
        }

        layout_extended_many_indexed(
            &mut tree,
            0,
            bounds,
            &[root, second],
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
            &mut index,
        )
        .unwrap();
        assert_eq!(&output[..2], &[500, 100]);
        assert_eq!(&output[2..19], &[20; 17]);
        assert_eq!(&output[19..21], &[14, 23]);
        for (id, rect) in tree.rects.iter().enumerate().skip(2) {
            assert_eq!(
                *rect,
                Rect::new(
                    13 + (id as i32 - 2) * 22,
                    17,
                    20,
                    if id == 2 { 40 } else { 14 }
                )
            );
        }
    }

    #[test]
    fn indexed_reused_slots_reject_template_from_a_previous_larger_subtree() {
        use super::{
            ExtendedIndexSlot, ExtendedTemplate, IndexedExtendedLayoutError,
            layout_extended_many_indexed,
        };
        let root_columns = [Track::Fixed(1202)];
        let root_rows = [Track::Fixed(300)];
        let nested_columns = [Track::Fixed(91); 12];
        let nested_rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let entries = [
            ExtendedTemplate {
                node: 1,
                tracks: ExtendedTracks {
                    columns: &nested_columns,
                    rows: &nested_rows,
                },
            },
            ExtendedTemplate {
                node: 0,
                tracks: ExtendedTracks {
                    columns: &root_columns,
                    rows: &root_rows,
                },
            },
        ];
        let bounds = Rect::new(0, 0, 1202, 300);
        let mut tree = Nested::new();
        tree.styles[0].cols = 1;
        let mut output = [0; 17];
        let mut scratch = [Scratch::default(); 17];
        let mut index = [ExtendedIndexSlot::default(); 2];
        // Both template IDs are in the first subtree and mark both index slots seen.
        layout_extended_many_indexed(
            &mut tree,
            0,
            bounds,
            &entries,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
            &mut index,
        )
        .unwrap();
        let before = tree.clone();
        let before_output = output;
        let before_scratch = scratch;
        // Node 0 exists in the tree but is not in the subtree rooted at node 1.
        // Reusing the index must not retain its earlier "seen" state.
        assert_eq!(
            layout_extended_many_indexed(
                &mut tree,
                1,
                bounds,
                &entries,
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch
                },
                &mut index,
            ),
            Err(IndexedExtendedLayoutError::Layout(
                ExtendedLayoutError::InvalidTemplate
            ))
        );
        assert_eq!(tree.rects, before.rects);
        assert_eq!(tree.sizes, before.sizes);
        assert_eq!(tree.dirty, before.dirty);
        assert_eq!(output, before_output);
        assert_eq!(scratch, before_scratch);
    }

    #[test]
    fn root_extended_grid_places_nested_span_and_reflows_on_template_change() {
        let mut tree = Example::new();
        let mut columns = [Track::Fixed(91); 12];
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let mut output = [0; 15];
        let mut scratch = [Scratch::default(); 15];
        let bounds = Rect::new(3, 5, 1202, 300);
        layout_extended(
            &mut tree,
            0,
            bounds,
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        assert_eq!(tree.rects[1], Rect::new(3, 5, 192, 40));
        assert_eq!(tree.rects[2], Rect::new(205, 5, 91, 40));
        assert_eq!(tree.rects[12], Rect::new(3, 53, 91, 180));
        assert_eq!(tree.rects[13].w, 192);
        assert_eq!(tree.sizes[13].h, 10);
        columns[0] = Track::Fixed(50);
        layout_extended(
            &mut tree,
            0,
            bounds,
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        assert_eq!(tree.rects[1].w, 151);
        assert_eq!(tree.rects[13].w, 151);
        assert_eq!(tree.sizes[13].h, 20);
        let mut fresh = Example::new();
        layout_extended(
            &mut fresh,
            0,
            bounds,
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        assert_eq!(tree.rects, fresh.rects);
        assert_eq!(tree.sizes, fresh.sizes);
    }

    #[test]
    fn extended_rows_size_a_stretched_row_span_to_its_explicit_tracks() {
        let mut tree = Example::new();
        let columns = [Track::Fixed(91); 12];
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let mut output = [0; 15];
        let mut scratch = [Scratch::default(); 15];
        tree.styles[2].row_span = 2;
        tree.styles[2].align = CrossAlign::Stretch;
        layout_extended(
            &mut tree,
            0,
            Rect::new(0, 0, 1202, 300),
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        // The third column of row 0 reaches down through the 180 px second row.
        assert_eq!(tree.rects[2], Rect::new(202, 0, 91, 228));
        assert_eq!(tree.rects[3], Rect::new(303, 0, 91, 40));
        // Child 12 is the first that fits beside the span, in row 1.
        assert_eq!(tree.rects[12], Rect::new(0, 48, 91, 180));
    }

    #[test]
    fn regression_implicit_row_span_has_no_percentage_basis() {
        let mut tree = Example::new();
        tree.styles[2].row_span = 2;
        tree.styles[2].height = Length::Percent(50);
        tree.styles[2].align_self = crate::SelfAlign::Start;
        let columns = [Track::Fixed(91); 12];
        let rows = [Track::Fixed(40)];
        let mut output = [0; 13];
        let mut scratch = [Scratch::default(); 13];
        layout_extended(
            &mut tree,
            0,
            Rect::new(0, 0, 1202, 300),
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        assert_eq!(
            tree.rects[2].h, 0,
            "an implicit second row does not make a definite basis"
        );
    }

    #[test]
    fn a_row_span_uses_every_explicit_row_it_lies_over() {
        let columns = [Track::Fixed(91); 12];
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let span = |tree: &mut Example| {
            let mut output = [0; 15];
            let mut scratch = [Scratch::default(); 15];
            layout_extended(
                tree,
                0,
                Rect::new(0, 0, 1202, 300),
                ExtendedTracks {
                    columns: &columns,
                    rows: &rows,
                },
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch,
                },
            )
            .unwrap();
        };

        // Two rows of 40 and 180 with an 8 px gap: a span over both is 228 px tall.
        let mut half = Example::new();
        half.styles[2].row_span = 2;
        half.styles[2].height = Length::Percent(50);
        span(&mut half);
        assert_eq!(
            half.rects[2].h, 114,
            "half of the spanned 228 px, not of row 0"
        );

        let mut centre = Example::new();
        centre.styles[2].row_span = 2;
        centre.styles[2].align_self = crate::SelfAlign::Center;
        centre.styles[2].height = Length::Fixed(20);
        span(&mut centre);
        assert_eq!(centre.rects[2], Rect::new(202, 104, 91, 20));

        let mut end = Example::new();
        end.styles[2].row_span = 2;
        end.styles[2].align_self = crate::SelfAlign::End;
        end.styles[2].height = Length::Fixed(20);
        span(&mut end);
        assert_eq!(end.rects[2], Rect::new(202, 208, 91, 20));

        // A single-row child still takes its percentage of the row it sits in.
        let mut single = Example::new();
        single.styles[2].height = Length::Percent(50);
        span(&mut single);
        assert_eq!(single.rects[2].h, 20);
    }

    #[test]
    fn fractional_tracks_use_the_fixed_roots_inner_size() {
        let mut tree = Example::new();
        tree.styles[0].padding = [10, 5, 10, 5];
        let mut columns = [Track::Fixed(91); 12];
        columns[0] = Track::Fraction { min: 20, weight: 1 };
        let rows = [
            Track::Fixed(40),
            Track::Fraction { min: 0, weight: 1 },
            Track::Fixed(64),
        ];
        let mut output = [0; 17];
        output[15..].fill(123);
        let mut scratch = [Scratch::default(); 17];
        layout_extended(
            &mut tree,
            0,
            Rect::new(3, 5, 3, 3),
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        assert_eq!(output[0], 71);
        assert_eq!(output[13], 170);
        assert_eq!(&output[15..], &[123, 123]);
        assert_eq!(tree.rects[1], Rect::new(13, 10, 172, 40));
        assert_eq!(tree.rects[12], Rect::new(13, 58, 71, 170));
    }

    #[test]
    fn preflight_failure_does_not_change_tree_or_buffers() {
        let mut tree = Example::new();
        let snapshot = tree.clone();
        let columns = [Track::Fixed(91); 12];
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let mut output = [77; 14];
        let mut scratch = [Scratch::default(); 15];
        let before = scratch;
        let error = layout_extended(
            &mut tree,
            0,
            Rect::new(0, 0, 1202, 300),
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap_err();
        assert_eq!(
            error,
            ExtendedLayoutError::Workspace(BatchError::OutputTooShort)
        );
        assert_eq!(output, [77; 14]);
        assert_eq!(scratch, before);
        assert_eq!(tree.sizes, snapshot.sizes);
        assert_eq!(tree.rects, snapshot.rects);
        assert_eq!(tree.marks, snapshot.marks);
    }

    #[test]
    fn invalid_second_axis_and_short_scratch_are_atomic() {
        let mut tree = Example::new();
        let snapshot = tree.clone();
        let columns = [Track::Fixed(91); 12];
        let mut rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let mut output = [77; 15];
        let mut scratch = [Scratch::default(); 15];
        let before = scratch;
        let bounds = Rect::new(0, 0, 1202, 300);
        rows[1] = Track::Fraction { min: 0, weight: 0 };
        let err = layout_extended(
            &mut tree,
            0,
            bounds,
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap_err();
        assert!(matches!(
            err,
            ExtendedLayoutError::Workspace(BatchError::InvalidAxis { index: 1, .. })
        ));
        assert_eq!(output, [77; 15]);
        assert_eq!(scratch, before);
        rows[1] = Track::Fixed(180);
        let err = layout_extended(
            &mut tree,
            0,
            bounds,
            ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch[..14],
            },
        )
        .unwrap_err();
        assert_eq!(
            err,
            ExtendedLayoutError::Workspace(BatchError::ScratchTooShort)
        );
        assert_eq!(output, [77; 15]);
        assert_eq!(scratch, before);
        assert_eq!(tree.rects, snapshot.rects);
        assert_eq!(tree.sizes, snapshot.sizes);
        assert_eq!(tree.marks, snapshot.marks);
    }

    // Chromium 154 stress corpus: a content-sized grid in a 200px flex column.
    struct IntrinsicGrid {
        styles: [Style; 4],
        sizes: [Size; 4],
        rects: [Rect; 4],
    }
    impl Nodes for IntrinsicGrid {
        type Id = usize;
        fn style(&self, id: usize) -> Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            match id {
                1 => Some(0),
                2 | 3 => Some(1),
                _ => None,
            }
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            match id {
                0 => Some(1),
                1 => Some(2),
                _ => None,
            }
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id == 2).then_some(3)
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, size: Size) {
            self.sizes[id] = size;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, rect: Rect) {
            self.rects[id] = rect;
        }
    }
    fn intrinsic_grid(
        fixed: u16,
        weights: [u16; 2],
        children: [(u32, u8, u32, u32); 2],
    ) -> [Rect; 4] {
        use crate::{Axis, Track};
        let mut tracks = [Track::EQUAL; 8];
        tracks[..3].copy_from_slice(&[Track::fixed(fixed), Track::fill(weights[0]), Track::AUTO]);
        let child = |(width, span, left, right)| Style {
            width: Length::Fixed(width),
            height: Length::Fixed(10),
            span,
            margin: [left, 0, right, 0],
            ..Style::DEFAULT
        };
        let mut tree = IntrinsicGrid {
            styles: [
                Style {
                    axis: Axis::Column,
                    width: Length::Fixed(200),
                    height: Length::Fixed(100),
                    align: CrossAlign::Start,
                    ..Style::DEFAULT
                },
                Style {
                    cols: 3,
                    wrap: true,
                    tracks,
                    gap: 9,
                    ..Style::DEFAULT
                },
                child(children[0]),
                child(children[1]),
            ],
            sizes: [Size::new(0, 0); 4],
            rects: [Rect::new(0, 0, 0, 0); 4],
        };
        let bounds = Rect::new(0, 0, 200, 100);
        super::layout(&mut tree, 0, bounds);
        let start = tree.rects;
        tree.styles[0].align = CrossAlign::Stretch;
        assert_eq!(super::width_given(&tree, 1, 0, Some(bounds.w)), None);
        super::layout(&mut tree, 0, bounds);
        assert_eq!(tree.rects[1].w, start[1].w.max(bounds.w));
        start
    }

    #[test]
    fn intrinsic_grid_auto_track_minimum_overflows_flex_cross_room() {
        assert_eq!(
            intrinsic_grid(25, [4, 3], [(227, 2, 7, 4), (213, 1, 0, 1)]),
            [
                Rect::new(0, 0, 200, 100),
                Rect::new(0, 0, 257, 10),
                Rect::new(7, 0, 227, 10),
                Rect::new(43, 0, 213, 10),
            ]
        );
        assert_eq!(
            intrinsic_grid(45, [4, 4], [(40, 2, 9, 2), (133, 1, 4, 3)]),
            [
                Rect::new(0, 0, 200, 100),
                Rect::new(0, 0, 203, 10),
                Rect::new(9, 0, 40, 10),
                Rect::new(67, 0, 133, 10),
            ]
        );
    }

    #[test]
    fn intrinsic_grid_flexible_spans_still_shrink_to_cross_room() {
        assert_eq!(
            intrinsic_grid(11, [4, 4], [(218, 3, 3, 4), (93, 2, 8, 5)]),
            [
                Rect::new(0, 0, 200, 100),
                Rect::new(0, 0, 200, 29),
                Rect::new(3, 0, 218, 10),
                Rect::new(8, 19, 93, 10),
            ]
        );
    }
}

include!("review_ancestor_counts.rs");

include!("review_ancestor_retained.rs");
