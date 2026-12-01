//! Rows and columns over any tree: the whole layout, for a caller that has nodes of its own.
//!
//! Implement [`Nodes`] for your tree (who the children of a node are, what a leaf's content asks for, where to keep a size and
//! a rectangle) and call [`layout`]. Two walks, as in Fusuma: every node is measured after its children, then every node is
//! placed before its children. Nothing is allocated; the walks recurse, so the stack they need grows with the depth of the tree.
//!
//! This is CSS flexbox without wrapping, in whole pixels: fixed, content, fill (`flex-grow` with a basis) and percent lengths,
//! padding, gap, margins and auto margins, least and most sizes, `flex-shrink`, `aspect-ratio`, `justify-content`,
//! `align-items` and `align-self` with baselines, and reversed directions. It is checked against Taffy in `tests/taffy_oracle.rs`.

use crate::flex::{Child, Cross, Item, Line, Stick, Sums, by_ratio};
use crate::{Axis, CrossAlign, Justify, Length, Rect, SelfAlign, Size};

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
    type Id: Copy;

    /// The style of `id`.
    fn style(&self, id: Self::Id) -> Style;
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
    /// Puts `id` at `rect`.
    fn set_rect(&mut self, id: Self::Id, rect: Rect);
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

/// Measures the tree under `root` and places it: `root` gets `bounds` where it fills or asks for a percent, its own size
/// otherwise, at the corner of `bounds`.
pub fn layout<T: Nodes>(tree: &mut T, root: T::Id, bounds: Rect) {
    let size = measure(tree, root);
    let st = tree.style(root);
    let side = |len: Length, own: u32, room: u32| match len {
        Length::Fixed(_) | Length::Content => own,
        Length::Fill(_) => room,
        Length::Percent(p) => percent(room, p),
    };
    let held = st.clamp(Size::new(
        side(st.width, size.w, bounds.w),
        side(st.height, size.h, bounds.h),
    ));
    place(tree, root, Rect::new(bounds.x, bounds.y, held.w, held.h));
}

/// Measures `id` after its children and keeps the sizes ([`Nodes::set_measured`]). A fill and a percent count as their content
/// here: what they come to is known when their parent is placed.
pub fn measure<T: Nodes>(tree: &mut T, id: T::Id) -> Size {
    let st = tree.style(id);
    let mut c = tree.first_child(id);
    let content = if c.is_none() {
        tree.content(id)
    } else {
        let (mut main, mut cross, mut count) = (0u32, 0u32, 0u32);
        // Children lined up by baseline take what is above it and what is below it, not the tallest of them.
        let (mut above, mut below) = (0u32, 0u32);
        while let Some(ci) = c {
            let size = measure(tree, ci);
            let cs = tree.style(ci);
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
            c = tree.next_sibling(ci);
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
    tree.set_measured(id, size);
    size
}

/// Puts `id` at `rect` and its children inside it, down to the leaves. The tree must have been measured ([`measure`]).
pub fn place<T: Nodes>(tree: &mut T, id: T::Id, rect: Rect) {
    tree.set_rect(id, rect);
    let Some(first) = tree.first_child(id) else {
        return;
    };
    let st = tree.style(id);
    let inner = st.inner(rect);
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
    let mut sums = Sums::default();
    let mut c = Some(first);
    while let Some(ci) = c {
        sums.add(&line, &child_of(tree, ci, &st, &line));
        c = tree.next_sibling(ci);
    }
    let mut run = {
        let tree = &*tree;
        let each = |f: &mut dyn FnMut(&Item)| {
            let mut c = Some(first);
            while let Some(ci) = c {
                f(&child_of(tree, ci, &st, &line).item);
                c = tree.next_sibling(ci);
            }
        };
        line.run(&sums, &each, 0)
    };
    let mut c = Some(first);
    while let Some(ci) = c {
        let next = tree.next_sibling(ci);
        let at = run
            .place(&child_of(tree, ci, &st, &line))
            .rect(inner, axis, st.reverse);
        place(tree, ci, at);
        c = next;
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

/// What the child `id` of a container with the style `parent` asks of its `line`.
fn child_of<T: Nodes>(tree: &T, id: T::Id, parent: &Style, line: &Line) -> Child {
    let (st, size) = (tree.style(id), tree.measured(id));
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
    Child {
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
    }
}
