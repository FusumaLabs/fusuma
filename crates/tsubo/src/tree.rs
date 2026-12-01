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
//! A child can be out of the flow, at a corner of its parent ([`Style::pin`], see [`crate::pin`]), and a grid can place its
//! children dense ([`Style::dense`], see [`crate::dense`]; the tree lends the bytes: [`Nodes::scratch`]).
//!
//! # Only what changed
//!
//! A tree that keeps a flag per node ([`Nodes::changed`], [`Nodes::set_changed`]) is laid out again at the cost of what
//! changed: set the flag on a node whose style, content or children changed **and on every node above it**, and [`layout`]
//! measures only those, places only what moved or changed, and clears the flags. A subtree whose flag is clear and whose
//! rectangle came out the same is not looked at. Without the two methods everything is laid out each time.

use crate::dense::Packer;
use crate::flex::{Child, Cross, Item, Line, Stick, Sums, by_ratio};
use crate::wrap::{Cell, Cells, Cursor, Wrap, in_cell};
use crate::{Axis, CrossAlign, Justify, Length, Pin, Rect, SelfAlign, Size, Track};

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
    /// Whether its children run from the far end (`row-reverse`, `column-reverse`).
    pub reverse: bool,
    /// Whether `Center` and `End` across its direction start at the edge when a child does not fit.
    pub safe: bool,
    /// Where this box sits across its parent's direction, if not where the parent puts its children.
    pub align_self: SelfAlign,
    /// Room around the box, on all sides.
    pub margin: u32,
    /// Which margins are `auto`: left, top, right, bottom.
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
    /// Where the children of a grid sit in their cells, along the row (`justify-items`).
    pub justify_items: SelfAlign,
    /// Where this box sits in its cell of a grid, if not where the grid puts its children (`justify-self`).
    pub justify_self: SelfAlign,
    /// How many columns of its parent grid it covers (0 and 1: one).
    pub span: u8,
    /// How many rows of its parent grid it covers (0 and 1: one).
    pub row_span: u8,
    /// Whether it is a grid whose children each take the first free place from the top left (CSS `grid-auto-flow: row dense`).
    /// It needs 2 to 8 columns and bytes from the tree ([`Nodes::scratch`], [`Nodes::set_cell`]); else it places in order.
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
        margin: 0,
        auto_margin: [false; 4],
        min: Size::new(0, 0),
        max: Size::new(u32::MAX, u32::MAX),
        shrink: 0,
        basis: 0,
        ratio: 0,
        wrap: false,
        cols: 0,
        tracks: [Track::EQUAL; 8],
        rows: Track::AUTO,
        first_row: Track::AUTO,
        row_gap: None,
        align_content: Justify::Start,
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

    /// Whether it is a row that wraps at a width its parent gives it: its height is known only once it is placed.
    const fn soft(&self) -> bool {
        self.wrap && self.cols == 0 && !matches!(self.width, Length::Fixed(_))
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
    /// What the content of a node without children asks for (a text, a picture); nothing by default.
    fn content(&self, id: Self::Id) -> Size {
        let _ = id;
        Size::new(0, 0)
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
    /// Whether `id` or something under it changed since it was laid out (see the module's *Only what changed*). Always, for a
    /// tree that keeps no flag.
    fn changed(&self, id: Self::Id) -> bool {
        let _ = id;
        true
    }
    /// Keeps the flag [`changed`](Self::changed) reads. A layout clears it on what it has laid out and sets it on a box it moved
    /// until that is placed; a wrapping row that takes its width from its parent keeps it, with every node above it.
    fn set_changed(&mut self, id: Self::Id, changed: bool) {
        let _ = (id, changed);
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
    /// Bytes a dense grid's placement may use while it is worked out: one for every row of the tallest dense grid (never more
    /// than its children's row spans added up). None by default, and a grid that needs more places its children in order.
    fn scratch(&mut self) -> &mut [u8] {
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

const fn percent(of: u32, p: u8) -> u32 {
    ((of as u64 * p as u64 + 50) / 100) as u32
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

/// The children of a wrapping box or a grid, for [`Wrap`]: in the order of the tree, or in reading order where their places in
/// a dense grid have been worked out.
struct Kids<'a, T: Nodes> {
    tree: &'a T,
    parent: T::Id,
    dense: bool,
}

impl<'a, T: Nodes> Kids<'a, T> {
    fn new(tree: &'a T, parent: T::Id, st: &Style) -> Self {
        // Dense when the places were worked out when it was measured: a grid the tree had no bytes for is not.
        let dense = st.packs() && first_in(tree, parent).is_some_and(|c| tree.cell(c).is_some());
        Self {
            tree,
            parent,
            dense,
        }
    }

    /// The child with the first place after `above` in reading order. A look at every child: no list of them is kept.
    fn least(&self, above: Option<(u32, u32)>) -> Option<T::Id> {
        let mut best: Option<((u32, u32), T::Id)> = None;
        let mut c = first_in(self.tree, self.parent);
        while let Some(ci) = c {
            if let Some(at) = self.tree.cell(ci)
                && above.is_none_or(|a| at > a)
                && best.is_none_or(|(b, _)| at < b)
            {
                best = Some((at, ci));
            }
            c = next_in(self.tree, ci);
        }
        best.map(|(_, id)| id)
    }
}

impl<T: Nodes> Cells for Kids<'_, T> {
    type Id = T::Id;

    fn first(&self) -> Option<T::Id> {
        if self.dense {
            self.least(None)
        } else {
            first_in(self.tree, self.parent)
        }
    }

    fn after(&self, id: T::Id) -> Option<T::Id> {
        if self.dense {
            self.least(Some(self.tree.cell(id)?))
        } else {
            next_in(self.tree, id)
        }
    }

    fn cell(&self, id: T::Id) -> Cell {
        let st = self.tree.style(id);
        Cell {
            size: self.tree.measured(id),
            margin: st.margin,
            span: (st.span as u32).max(1),
            rows: (st.row_span as u32).max(1),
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
        c = next_in(tree, ci);
    }
    if !fits && let Some(first) = first_in(tree, id) {
        tree.set_cell(first, None);
    }
}

/// What a walk that measures met.
#[derive(Clone, Copy, Default)]
struct Met {
    /// A wrapping row that takes its width from its parent.
    soft: bool,
    /// A node whose size is not the one it had.
    resized: bool,
}

/// Measures the tree under `root` and places it: `root` gets `bounds` where it fills or asks for a percent, its own size
/// otherwise, at the corner of `bounds`. Only what changed is looked at, in a tree that says what did ([`Nodes::changed`]).
pub fn layout<T: Nodes>(tree: &mut T, root: T::Id, bounds: Rect) {
    let met = measure_walk(tree, root, false);
    place_root(tree, root, bounds);
    // With no wrapping row waiting for its width, this is the last walk: it clears the flags as it goes.
    place_walk(tree, root, !met.soft);
    if !met.soft {
        return;
    }
    // A wrapping row was measured as one line. Now that it has a width, it is measured again at that, and what its new height
    // moves is placed again. Once settles every tree the tests know; a second round is there for a row whose width hangs on
    // its own height through a box with a ratio. More would chase a layout that does not settle.
    for _ in 0..2 {
        if !measure_walk(tree, root, true).resized {
            break;
        }
        place_root(tree, root, bounds);
        place_walk(tree, root, false);
    }
    clear(tree, root);
}

/// Puts `id` at `rect`; a box that moved or changed size has what is in it placed again.
fn put<T: Nodes>(tree: &mut T, id: T::Id, rect: Rect) {
    if tree.rect(id) != rect {
        tree.set_rect(id, rect);
        tree.set_changed(id, true);
    }
}

fn place_root<T: Nodes>(tree: &mut T, root: T::Id, bounds: Rect) {
    let (st, size) = (tree.style(root), tree.measured(root));
    let side = |len: Length, own: u32, room: u32| match len {
        Length::Fixed(_) | Length::Content => own,
        Length::Fill(_) => room,
        Length::Percent(p) => percent(room, p),
    };
    let held = st.clamp(Size::new(
        side(st.width, size.w, bounds.w),
        side(st.height, size.h, bounds.h),
    ));
    put(tree, root, Rect::new(bounds.x, bounds.y, held.w, held.h));
}

/// Clears the flags of what was laid out. A wrapping row that takes its width from its parent keeps its flag, and so does
/// every node above it: what it comes to depends on where it is put, so it is measured each time.
fn clear<T: Nodes>(tree: &mut T, root: T::Id) {
    let mut cur = Some(root);
    while let Some(id) = cur {
        if !tree.changed(id) {
            cur = after_subtree(tree, id, root);
            continue;
        }
        tree.set_changed(id, false);
        if tree.style(id).soft() && first_in(tree, id).is_some() {
            // Everything above was cleared before this node was reached, so a set flag on the way up is one set here already.
            let mut up = Some(id);
            while let Some(u) = up {
                if tree.changed(u) {
                    break;
                }
                tree.set_changed(u, true);
                up = if u == root { None } else { tree.parent(u) };
            }
        }
        // What is under it has its flags to clear too.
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
    measure_walk(tree, id, false);
    tree.measured(id)
}

/// The first node to measure under `id`: down through first children, as far as something changed.
fn first_leaf<T: Nodes>(tree: &T, mut id: T::Id) -> T::Id {
    while tree.changed(id)
        && let Some(c) = tree.first_child(id)
    {
        id = c;
    }
    id
}

/// Measures what changed under `top`, children before parents. `placed` says the nodes have rectangles from a placing of this
/// same layout, so a wrapping row can be measured at the width it was given.
fn measure_walk<T: Nodes>(tree: &mut T, top: T::Id, placed: bool) -> Met {
    let mut met = Met::default();
    let mut id = first_leaf(tree, top);
    loop {
        if tree.changed(id) {
            let one = measure_one(tree, id, placed);
            met.soft |= one.soft;
            met.resized |= one.resized;
        }
        if id == top {
            return met;
        }
        id = match tree.next_sibling(id) {
            Some(next) => first_leaf(tree, next),
            None => match tree.parent(id) {
                Some(p) => p,
                None => return met,
            },
        };
    }
}

/// Measures `id` from the sizes of its children.
fn measure_one<T: Nodes>(tree: &mut T, id: T::Id, placed: bool) -> Met {
    let st = tree.style(id);
    let first = first_in(tree, id);
    let soft = st.soft() && first.is_some();
    let content = if first.is_none() {
        tree.content(id)
    } else if st.wraps() {
        if st.packs() {
            pack(tree, id, st.cols);
        }
        let [l, _, r, _] = st.padding;
        // Its own width if that is fixed, else the one it was given, else one line, held to the most it may be.
        let (avail, natural) = match st.width {
            Length::Fixed(w) => (w, false),
            _ if soft && placed => (tree.rect(id).w, false),
            _ => (st.max.w, true),
        };
        let avail = avail.saturating_sub(l.saturating_add(r));
        let kids = Kids::new(&*tree, id, &st);
        st.wrapping(kids.dense).size(&kids, avail, natural)
    } else {
        let (mut main, mut cross, mut count) = (0u32, 0u32, 0u32);
        // Children lined up by baseline take what is above it and what is below it, not the tallest of them.
        let (mut above, mut below) = (0u32, 0u32);
        let mut c = first;
        while let Some(ci) = c {
            c = tree.next_sibling(ci);
            let cs = tree.style(ci);
            if cs.pin != Pin::Flow {
                continue;
            }
            let size = tree.measured(ci);
            let m2 = cs.margin.saturating_mul(2);
            main = main.saturating_add(main_of(st.axis, size).saturating_add(m2));
            match tree.baseline(ci) {
                Some(base)
                    if st.axis == Axis::Row && align_of(&cs, st.align) == CrossAlign::Baseline =>
                {
                    let up = cs.margin.saturating_add(base);
                    above = above.max(up);
                    below = below.max(size.h.saturating_add(m2).saturating_sub(up));
                }
                _ => cross = cross.max(cross_of(st.axis, size).saturating_add(m2)),
            }
            count += 1;
        }
        cross = cross.max(above.saturating_add(below));
        main = main.saturating_add(st.gap.saturating_mul(count.saturating_sub(1)));
        match st.axis {
            Axis::Row => Size::new(main, cross),
            Axis::Column => Size::new(cross, main),
        }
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
        (Length::Fixed(_), Length::Content) => h = by_ratio(st.ratio, w, true).unwrap_or(h),
        (Length::Content, Length::Fixed(_)) => w = by_ratio(st.ratio, h, false).unwrap_or(w),
        _ => {}
    }
    let size = st.clamp(Size::new(w, h));
    let resized = tree.measured(id) != size;
    tree.set_measured(id, size);
    Met { soft, resized }
}

/// Puts `id` at `rect` and what is under it inside it, every node before its children. The tree must have been measured
/// ([`measure`]). The flags of what is placed are cleared.
pub fn place<T: Nodes>(tree: &mut T, id: T::Id, rect: Rect) {
    put(tree, id, rect);
    place_walk(tree, id, true);
}

/// Places what changed or moved under `top` (which has its rectangle), parents before children. `last` clears the flags on
/// the way.
fn place_walk<T: Nodes>(tree: &mut T, top: T::Id, last: bool) {
    let mut cur = Some(top);
    while let Some(id) = cur {
        if !tree.changed(id) {
            // Nothing changed in it and it is where it was: so is everything under it.
            cur = after_subtree(tree, id, top);
            continue;
        }
        place_children(tree, id);
        if last {
            tree.set_changed(id, false);
        }
        cur = match tree.first_child(id) {
            Some(c) => Some(c),
            None => after_subtree(tree, id, top),
        };
    }
}

/// Gives every child of `id` its rectangle inside the one `id` has: those in the flow, then those pinned to a corner.
fn place_children<T: Nodes>(tree: &mut T, id: T::Id) {
    if tree.first_child(id).is_none() {
        return;
    }
    let st = tree.style(id);
    let inner = st.inner(tree.rect(id));
    if let Some(first) = first_in(tree, id) {
        if st.wraps() {
            place_wrapped(tree, id, &st, inner);
        } else {
            place_line(tree, first, &st, inner);
        }
    }
    let mut c = tree.first_child(id);
    while let Some(ci) = c {
        let cs = tree.style(ci);
        if cs.pin != Pin::Flow {
            let size = crate::pin::size(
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
    let mut sums = Sums::default();
    let mut c = Some(first);
    while let Some(ci) = c {
        if let Some(child) = child_of(tree, ci, st, &line) {
            sums.add(&line, &child);
        }
        c = tree.next_sibling(ci);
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

/// Puts the children of a wrapping row or a grid inside `inner`, line by line.
fn place_wrapped<T: Nodes>(tree: &mut T, id: T::Id, st: &Style, inner: Rect) {
    let dense = Kids::new(&*tree, id, st).dense;
    let wrap = st.wrapping(dense);
    let (grid, lines) = {
        let kids = Kids {
            tree: &*tree,
            parent: id,
            dense,
        };
        let grid = wrap.cols(&kids, inner.w, false, Some(inner.h));
        let lines = wrap.shifts(&kids, (inner.w, inner.h), &grid, st.align_content);
        (grid, lines)
    };
    let mut cur = Cursor::new();
    loop {
        let kids = Kids {
            tree: &*tree,
            parent: id,
            dense,
        };
        let Some(slot) = wrap.next(&kids, inner.w, &grid, &mut cur) else {
            break;
        };
        // The walk tells when a child over several rows has ended; here that is asked for when the child is met (below).
        while cur.take_ended().is_some() {}
        let (cs, size) = (tree.style(slot.id), tree.measured(slot.id));
        let (m, m2) = (cs.margin, cs.margin.saturating_mul(2));
        let (w, dx) = if grid.count() > 0 {
            let place = match cs.justify_self {
                SelfAlign::Auto => st.justify_items,
                other => other,
            };
            let (sized, own) = match cs.width {
                Length::Fixed(_) => (true, size.w),
                Length::Percent(p) => (true, percent(slot.w, p)),
                _ => (false, size.w),
            };
            in_cell(place, sized, own, slot.w, m2)
        } else {
            (size.w, 0)
        };
        let mut h = match (cs.height, st.align) {
            (Length::Fixed(f), _) => f,
            (_, CrossAlign::Stretch) => slot.line_h.saturating_sub(m2),
            _ => size.h,
        };
        // A stretched child over several rows reaches down to the bottom of its last one: a copy of the walk goes on until
        // that row is known.
        if cs.row_span > 1 && st.align == CrossAlign::Stretch && cs.height == Length::Content {
            let mut ahead = cur;
            'ahead: loop {
                let more = wrap.next(&kids, inner.w, &grid, &mut ahead).is_some();
                while let Some((kid, bottom)) = ahead.take_ended() {
                    if kid == slot.id {
                        h = h.max(bottom.saturating_sub(slot.y).saturating_sub(m2));
                        break 'ahead;
                    }
                }
                if !more {
                    break;
                }
            }
        }
        let free = slot.line_h.saturating_sub(h.saturating_add(m2));
        let dy = match st.align {
            CrossAlign::Start | CrossAlign::Stretch | CrossAlign::Baseline => 0,
            CrossAlign::Center => free / 2,
            CrossAlign::End => free,
        };
        let y = slot
            .y
            .saturating_add(lines.shift(cur.lines().saturating_sub(1)));
        let far = |base: i32, by: u32| {
            (i64::from(base) + i64::from(by)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        };
        let rect = Rect::new(
            far(inner.x, slot.x.saturating_add(m).saturating_add(dx)),
            far(inner.y, y.saturating_add(m).saturating_add(dy)),
            w,
            h,
        );
        put(tree, slot.id, rect);
    }
}

const fn align_of(child: &Style, parent: CrossAlign) -> CrossAlign {
    match child.align_self {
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
    let (lo, hi) = st.bounds(axis);
    // A box is never smaller than its own padding, so a fill starts from at least that (CSS: the flex base size is a content
    // size floored at nothing, with the padding around it).
    let [pl, pt, pr, pb] = st.padding;
    let (pad, pad_across) = match axis {
        Axis::Row => (pl.saturating_add(pr), pt.saturating_add(pb)),
        Axis::Column => (pt.saturating_add(pb), pl.saturating_add(pr)),
    };
    let (cross_lo, cross_hi) = st.bounds(across(axis));
    let lo = lo.max(pad.min(hi));
    Some(Child {
        item: Item {
            fill: match main_len {
                Length::Fill(w) => Some(if w == 0 { 1 } else { w as u32 }),
                _ => None,
            },
            natural: match main_len {
                Length::Percent(p) => percent(line.main, p).max(pad),
                _ => main_of(axis, size),
            },
            lo,
            hi,
            basis: st.basis.max(pad),
            shrink: st.shrink,
            rigid: pad,
        },
        margin: st.margin,
        auto_main,
        auto_cross,
        align: align_of(&st, parent.align),
        cross: match cross_len {
            Length::Fill(_) => Cross::Fill,
            Length::Fixed(f) => Cross::Fixed(f),
            Length::Percent(p) => Cross::Fixed(percent(line.cross, p)),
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
