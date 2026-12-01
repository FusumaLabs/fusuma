//! Anchored boxes: a panel that sits next to another box (its anchor), on a side of it, and keeps inside the screen: a menu, a
//! tooltip, a hover card.
//!
//! The place is CSS anchor positioning's `position-area` with `position-try-fallbacks: flip-block, flip-inline`: the panel goes
//! on the [`Side`] of the anchor, lined up by [`Align`] along it; when it does not fit there it goes on the opposite side if that
//! fits, and in the end it is shifted until it lies inside.

use crate::{Rect, Size};

/// Which side of its anchor a panel sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Side {
    /// Under it.
    #[default]
    Below,
    /// Over it.
    Above,
    /// To its right.
    Right,
    /// To its left.
    Left,
}

impl Side {
    /// The opposite side.
    #[must_use]
    pub const fn flipped(self) -> Self {
        match self {
            Self::Below => Self::Above,
            Self::Above => Self::Below,
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }
}

/// How a panel lines up with its anchor along the side it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    /// Its start edge on the anchor's (left for a panel above or below, top beside).
    #[default]
    Start,
    /// Centred on the anchor.
    Center,
    /// Its end edge on the anchor's.
    End,
}

/// The rectangle of a `size` panel on `side` of `anchor`, `gap` pixels from it and lined up by `align`: flipped to the other
/// side when it does not fit and fits there, and then held inside `inner`.
#[must_use]
pub fn place(anchor: Rect, size: Size, inner: Rect, side: Side, align: Align, gap: u32) -> Rect {
    let off = i64::from(gap);
    let (aw, ah) = (i64::from(anchor.w), i64::from(anchor.h));
    let (w, h) = (i64::from(size.w), i64::from(size.h));
    let (ax, ay) = (i64::from(anchor.x), i64::from(anchor.y));
    let (il, it) = (i64::from(inner.x), i64::from(inner.y));
    let (ir, ib) = (i64::from(inner.right()), i64::from(inner.bottom()));
    // The start of the panel along `own` for an anchor spanning `at..at + len`.
    let along = |at: i64, len: i64, own: i64| match align {
        Align::Start => at,
        Align::Center => at + (len - own) / 2,
        Align::End => at + len - own,
    };
    // Where the panel's main-axis start is on `s`, and whether it lies inside.
    let main = |s: Side| match s {
        Side::Below => (ay + ah + off, ay + ah + off + h <= ib),
        Side::Above => (ay - off - h, ay - off - h >= it),
        Side::Right => (ax + aw + off, ax + aw + off + w <= ir),
        Side::Left => (ax - off - w, ax - off - w >= il),
    };
    let (first, fits) = main(side);
    let (other, other_fits) = main(side.flipped());
    let at = if fits || !other_fits { first } else { other };
    let clamp = |v: i64, lo: i64, hi: i64| v.clamp(lo, hi.max(lo));
    let (x, y) = if matches!(side, Side::Below | Side::Above) {
        (clamp(along(ax, aw, w), il, ir - w), clamp(at, it, ib - h))
    } else {
        (clamp(at, il, ir - w), clamp(along(ay, ah, h), it, ib - h))
    };
    Rect::new(x as i32, y as i32, size.w, size.h)
}
