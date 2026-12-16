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

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 200, 100);
    const PANEL: Size = Size::new(40, 20);

    fn put(anchor: Rect, side: Side, align: Align) -> Rect {
        place(anchor, PANEL, SCREEN, side, align, 4)
    }

    #[test]
    fn a_panel_sits_on_its_side_a_gap_away() {
        let a = Rect::new(80, 40, 20, 10);
        assert_eq!(put(a, Side::Below, Align::Start), Rect::new(80, 54, 40, 20));
        assert_eq!(put(a, Side::Above, Align::Start), Rect::new(80, 16, 40, 20));
        assert_eq!(
            put(a, Side::Right, Align::Start),
            Rect::new(104, 40, 40, 20)
        );
        assert_eq!(put(a, Side::Left, Align::Start), Rect::new(36, 40, 40, 20));
    }

    #[test]
    fn a_panel_lines_up_with_its_anchor_by_align() {
        let a = Rect::new(80, 40, 20, 10);
        assert_eq!(put(a, Side::Below, Align::Center).x, 70);
        assert_eq!(put(a, Side::Below, Align::End).x, 60);
        assert_eq!(put(a, Side::Right, Align::Center).y, 35);
        assert_eq!(put(a, Side::Right, Align::End).y, 30);
    }

    #[test]
    fn a_panel_that_does_not_fit_flips_when_the_other_side_does() {
        // Close to the bottom: below would end at 114, above fits.
        let low = Rect::new(80, 80, 20, 10);
        assert_eq!(put(low, Side::Below, Align::Start).y, 56);
        // Close to the right edge: it goes to the left.
        let right = Rect::new(170, 40, 20, 10);
        assert_eq!(put(right, Side::Right, Align::Start).x, 126);
        // Fitting where it was asked stays there.
        let mid = Rect::new(80, 40, 20, 10);
        assert_eq!(put(mid, Side::Above, Align::Start).y, 16);
        assert_eq!(Side::Below.flipped().flipped(), Side::Below);
        assert_eq!(Side::Left.flipped(), Side::Right);
        assert_eq!(Side::Right.flipped(), Side::Left);
        assert_eq!(Side::Above.flipped(), Side::Below);
    }

    #[test]
    fn a_panel_that_fits_exactly_does_not_flip() {
        // Its far edge lands on the screen's edge: that is inside.
        assert_eq!(
            put(Rect::new(80, 66, 20, 10), Side::Below, Align::Start).y,
            80
        );
        assert_eq!(
            put(Rect::new(80, 24, 20, 10), Side::Above, Align::Start).y,
            0
        );
        assert_eq!(
            put(Rect::new(136, 40, 20, 10), Side::Right, Align::Start).x,
            160
        );
        assert_eq!(
            put(Rect::new(44, 40, 20, 10), Side::Left, Align::Start).x,
            0
        );
    }

    #[test]
    fn the_gap_counts_in_whether_a_panel_fits() {
        // One pixel too far over with its gap: it flips to the other side, which fits. (Without the gap it would fit.)
        assert_eq!(
            put(Rect::new(80, 67, 20, 10), Side::Below, Align::Start).y,
            43
        );
        assert_eq!(
            put(Rect::new(80, 23, 20, 10), Side::Above, Align::Start).y,
            37
        );
        assert_eq!(
            put(Rect::new(137, 40, 20, 10), Side::Right, Align::Start).x,
            93
        );
        assert_eq!(
            put(Rect::new(43, 40, 20, 10), Side::Left, Align::Start).x,
            67
        );
    }

    #[test]
    fn a_panel_beside_its_anchor_is_held_inside_on_both_axes() {
        // A screen 60 wide: neither side of the anchor has room for 40 and a gap, so the panel stays on its side and is
        // pushed back from the right edge, or from the left one.
        let narrow = Rect::new(0, 0, 60, 100);
        let anchor = Rect::new(20, 40, 20, 10);
        let on = |side| place(anchor, PANEL, narrow, side, Align::Start, 4);
        assert_eq!(on(Side::Right).x, 20);
        assert_eq!(on(Side::Left).x, 0);
        // Along the side it is pushed up from the bottom edge, and down from the top one.
        let low = Rect::new(80, 90, 20, 10);
        assert_eq!(put(low, Side::Right, Align::Start).y, 80);
        assert_eq!(put(low, Side::Left, Align::Center).y, 80);
        let high = Rect::new(80, -30, 20, 10);
        assert_eq!(put(high, Side::Right, Align::Start).y, 0);
    }

    #[test]
    fn a_panel_that_fits_on_neither_side_stays_and_is_held_inside() {
        // 100 px tall screen, a 90 px panel: neither side of a mid anchor fits.
        let tall = place(
            Rect::new(80, 45, 20, 10),
            Size::new(40, 90),
            SCREEN,
            Side::Below,
            Align::Start,
            4,
        );
        assert_eq!(tall.y, 10, "held inside: the bottom edge is the screen's");
        // Along the side it is shifted back from the right edge.
        let edge = put(Rect::new(190, 40, 10, 10), Side::Below, Align::Start);
        assert_eq!(edge.x, 160);
        // And from the left edge.
        let left = put(Rect::new(-30, 40, 10, 10), Side::Below, Align::Start);
        assert_eq!(left.x, 0);
    }

    #[test]
    fn a_panel_larger_than_the_screen_starts_at_its_edge() {
        let r = place(
            Rect::new(10, 10, 10, 10),
            Size::new(500, 500),
            SCREEN,
            Side::Below,
            Align::Center,
            0,
        );
        assert_eq!((r.x, r.y), (0, 0));
    }

    #[test]
    fn extreme_numbers_do_not_overflow() {
        let all = Rect::new(i32::MIN, i32::MIN, u32::MAX, u32::MAX);
        for side in [Side::Below, Side::Above, Side::Right, Side::Left] {
            let _ = place(
                all,
                Size::new(u32::MAX, u32::MAX),
                all,
                side,
                Align::Center,
                u32::MAX,
            );
        }
    }
}
