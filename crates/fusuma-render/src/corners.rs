//! The corners of a box: which of the four are shaped and how (rounded, cut off, scooped out), and the drawing that follows.
//!
//! A box with all four corners rounded is what [`Renderer::fill_rect`] draws with a radius, and that is what [`Corners`]
//! calls. Every other shape (a cut corner, a scoop, one rounded corner only) is a path, drawn with
//! [`fill_path`](Renderer::fill_path), so no backend needs to know about it.

use crate::Color;
use crate::geometry::{Point, Rect};
use crate::path::PathCmd;
use crate::renderer::Renderer;

/// How a corner is shaped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CornerKind {
    /// A quarter circle, bulging outward.
    #[default]
    Round,
    /// A straight cut across the corner, as on a cyberpunk panel.
    Chamfer,
    /// A quarter circle bitten out of the box: the corner of a ticket.
    Scoop,
}

/// Which of the four corners are shaped; the others stay square.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CornerSet(u8);

impl CornerSet {
    /// None: a plain rectangle.
    pub const NONE: Self = Self(0);
    /// The top left corner.
    pub const TOP_LEFT: Self = Self(1);
    /// The top right corner.
    pub const TOP_RIGHT: Self = Self(2);
    /// The bottom right corner.
    pub const BOTTOM_RIGHT: Self = Self(4);
    /// The bottom left corner.
    pub const BOTTOM_LEFT: Self = Self(8);
    /// All four.
    pub const ALL: Self = Self(15);
    /// The two on top.
    pub const TOP: Self = Self(3);
    /// The two at the bottom.
    pub const BOTTOM: Self = Self(12);
    /// The two on the left.
    pub const LEFT: Self = Self(9);
    /// The two on the right.
    pub const RIGHT: Self = Self(6);
    /// Top right and bottom left: the way a cyberpunk panel is cut.
    pub const DIAGONAL: Self = Self(10);
    /// Top left and bottom right.
    pub const ANTI_DIAGONAL: Self = Self(5);

    /// These corners and the ones of `other`.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// These corners without the ones of `other`.
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Whether every corner of `other` is in this set.
    #[must_use]
    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether no corner is in the set.
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }

    /// The set from its bits (bit 0 top left, then clockwise); other bits are dropped.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 15)
    }

    /// The bits of the set (bit 0 top left, then clockwise).
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

/// What the corners of a design look like: the kind of shaping and where it is applied. The size comes from the radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CornerStyle {
    /// Round, cut or scooped.
    pub kind: CornerKind,
    /// The corners that are shaped.
    pub set: CornerSet,
}

impl CornerStyle {
    /// Every corner rounded: what a radius means without a corner style.
    pub const ROUND: Self = Self {
        kind: CornerKind::Round,
        set: CornerSet::ALL,
    };
    /// Every corner cut off.
    pub const CUT: Self = Self {
        kind: CornerKind::Chamfer,
        set: CornerSet::ALL,
    };
    /// Top right and bottom left cut off, the others square: the cyberpunk panel.
    pub const CYBER: Self = Self {
        kind: CornerKind::Chamfer,
        set: CornerSet::DIAGONAL,
    };
    /// Every corner scooped out, like a ticket.
    pub const TICKET: Self = Self {
        kind: CornerKind::Scoop,
        set: CornerSet::ALL,
    };
    /// Square corners.
    pub const SQUARE: Self = Self {
        kind: CornerKind::Round,
        set: CornerSet::NONE,
    };

    /// The corners of a box with a `size` (a radius, or the length of a cut).
    #[must_use]
    pub const fn of(self, size: u32) -> Corners {
        Corners { style: self, size }
    }
}

/// The longest path of a box: a start, a line and a curve for each corner, and the close; twice that for an outline.
pub(crate) const MAX: usize = 22;

/// A path of at most 22 commands, on the stack.
#[derive(Clone, Copy, Debug)]
pub struct Outline {
    cmds: [PathCmd; MAX],
    len: usize,
}

impl Outline {
    pub(crate) fn new() -> Self {
        Self {
            cmds: [PathCmd::Close; MAX],
            len: 0,
        }
    }

    pub(crate) fn push(&mut self, c: PathCmd) {
        if self.len < MAX {
            self.cmds[self.len] = c;
            self.len += 1;
        }
    }

    /// The commands.
    #[must_use]
    pub fn as_slice(&self) -> &[PathCmd] {
        &self.cmds[..self.len]
    }
}

/// The share of a corner's size that the control points of its quarter circle lie from the ends, in ten-thousandths.
const KAPPA: i64 = 5523;

/// A box's corners: a [`CornerStyle`] and the size of its cuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corners {
    /// How the corners are shaped.
    pub style: CornerStyle,
    /// The radius of a round corner, the leg of a cut, the radius of a scoop; cut to half the shorter side of the box.
    pub size: u32,
}

impl Corners {
    /// Whether this is what [`Renderer::fill_rect`] draws with a radius: round corners all four, or none at all.
    #[must_use]
    pub const fn is_plain(&self) -> bool {
        self.size == 0
            || self.style.set.is_none()
            || (matches!(self.style.kind, CornerKind::Round) && self.style.set.has(CornerSet::ALL))
    }

    /// The radius to give [`Renderer::fill_rect`] when [`is_plain`](Self::is_plain): 0 for a square box.
    #[must_use]
    pub const fn radius(&self) -> u32 {
        if self.style.set.is_none() {
            0
        } else {
            self.size
        }
    }

    /// The outline of `rect`: the sub-path of its edge, clockwise from the top left.
    #[must_use]
    pub fn outline(&self, rect: Rect) -> Outline {
        let mut o = Outline::new();
        self.edge(rect, self.size, &mut o);
        o.push(PathCmd::Close);
        o
    }

    /// The ring of `width` pixels inside `rect`: the outline and, inside it, the outline of the box a `width` smaller. Filled
    /// with the even-odd rule that is the border.
    #[must_use]
    pub fn ring(&self, rect: Rect, width: u32) -> Outline {
        let mut o = self.outline(rect);
        let inner = rect.inset(width);
        // The edge moves in by `width`: a round corner's radius shrinks by as much, a cut's leg by 0.586 of it (the line is 45
        // degrees), a scoop's radius grows. A box with no room inside is a path of no area, and the even-odd rule leaves it out.
        let w = i64::from(width);
        let s = i64::from(self.size);
        let inner_size = match self.style.kind {
            CornerKind::Round => s - w,
            CornerKind::Chamfer => s - w * 586 / 1000,
            CornerKind::Scoop => s + w,
        }
        .max(0) as u32;
        self.edge(inner, inner_size, &mut o);
        o.push(PathCmd::Close);
        o
    }

    fn edge(&self, rect: Rect, size: u32, o: &mut Outline) {
        let s = i64::from(size.min(rect.w / 2).min(rect.h / 2));
        let (x0, y0) = (i64::from(rect.x), i64::from(rect.y));
        let (x1, y1) = (x0 + i64::from(rect.w), y0 + i64::from(rect.h));
        // Each corner: the point, the direction of travel arriving at it and leaving it (clockwise).
        let corners = [
            (CornerSet::TOP_LEFT, (x0, y0), (0, -1), (1, 0)),
            (CornerSet::TOP_RIGHT, (x1, y0), (1, 0), (0, 1)),
            (CornerSet::BOTTOM_RIGHT, (x1, y1), (0, 1), (-1, 0)),
            (CornerSet::BOTTOM_LEFT, (x0, y1), (-1, 0), (0, -1)),
        ];
        let pt = |x: i64, y: i64| Point::new(x as i32, y as i32);
        let k = s * KAPPA / 10_000;
        for (n, (flag, c, u, v)) in corners.into_iter().enumerate() {
            let shaped = self.style.set.has(flag);
            let a = (c.0 - u.0 * s, c.1 - u.1 * s);
            let b = (c.0 + v.0 * s, c.1 + v.1 * s);
            if !shaped {
                let p = pt(c.0, c.1);
                o.push(if n == 0 {
                    PathCmd::MoveTo(p)
                } else {
                    PathCmd::LineTo(p)
                });
                continue;
            }
            o.push(if n == 0 {
                PathCmd::MoveTo(pt(a.0, a.1))
            } else {
                PathCmd::LineTo(pt(a.0, a.1))
            });
            match self.style.kind {
                CornerKind::Chamfer => o.push(PathCmd::LineTo(pt(b.0, b.1))),
                CornerKind::Round => o.push(PathCmd::CubicTo(
                    pt(a.0 + u.0 * k, a.1 + u.1 * k),
                    pt(b.0 - v.0 * k, b.1 - v.1 * k),
                    pt(b.0, b.1),
                )),
                CornerKind::Scoop => o.push(PathCmd::CubicTo(
                    pt(a.0 + v.0 * k, a.1 + v.1 * k),
                    pt(b.0 - u.0 * k, b.1 - u.1 * k),
                    pt(b.0, b.1),
                )),
            }
        }
    }

    /// Fills `rect`.
    ///
    /// # Errors
    /// Returns the backend's error.
    pub fn fill<R: Renderer>(&self, r: &mut R, rect: Rect, color: Color) -> Result<(), R::Error> {
        if self.is_plain() {
            return r.fill_rect(rect, self.radius(), color);
        }
        r.fill_path(self.outline(rect).as_slice(), color)
    }

    /// Draws the border of `rect`, `width` pixels inside its edge.
    ///
    /// # Errors
    /// Returns the backend's error.
    pub fn stroke<R: Renderer>(
        &self,
        r: &mut R,
        rect: Rect,
        width: u32,
        color: Color,
    ) -> Result<(), R::Error> {
        if self.is_plain() {
            return r.stroke_rect(rect, self.radius(), width, color);
        }
        r.fill_path(self.ring(rect, width).as_slice(), color)
    }

    /// Limits drawing to `rect` with these corners, intersected with the current clip; ends with the matching
    /// [`restore`](Renderer::restore). A backend that cannot clip to a path clips to `rect`.
    ///
    /// # Errors
    /// Returns the backend's error.
    pub fn clip<R: Renderer>(&self, r: &mut R, rect: Rect) -> Result<(), R::Error> {
        if self.is_plain() {
            return r.clip_rounded(rect, self.radius());
        }
        if r.clip_path(self.outline(rect).as_slice())? {
            return Ok(());
        }
        r.clip(rect)
    }

    /// Runs `draw` for the box `rect`: with the radius of a plain box, or square and inside a clip of the shape. For what
    /// takes a radius and no path: a gradient, a blurred backdrop, a shader.
    ///
    /// # Errors
    /// Returns the backend's error.
    pub fn within<R: Renderer, T>(
        &self,
        r: &mut R,
        rect: Rect,
        draw: impl FnOnce(&mut R, u32) -> Result<T, R::Error>,
    ) -> Result<T, R::Error> {
        if self.is_plain() {
            return draw(r, self.radius());
        }
        r.save()?;
        let drawn = self.clip(r, rect).and_then(|()| draw(r, 0));
        let back = r.restore();
        let out = drawn?;
        back?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_plain_when_a_radius_draws_it() {
        assert!(CornerStyle::ROUND.of(5).is_plain());
        assert!(CornerStyle::ROUND.of(0).is_plain());
        assert!(CornerStyle::CYBER.of(0).is_plain(), "no size, no cut");
        assert!(CornerStyle::SQUARE.of(9).is_plain(), "no corner, no cut");
        assert!(!CornerStyle::CYBER.of(5).is_plain());
        assert!(!CornerStyle::TICKET.of(5).is_plain());
        let one = CornerStyle {
            set: CornerSet::TOP_LEFT,
            ..CornerStyle::ROUND
        };
        assert!(!one.of(5).is_plain(), "one round corner is a path");
        assert_eq!(CornerStyle::ROUND.of(5).radius(), 5);
        assert_eq!(CornerStyle::SQUARE.of(5).radius(), 0);
    }

    #[test]
    fn the_sets_add_and_take_away_and_keep_four_bits() {
        let s = CornerSet::TOP_LEFT.with(CornerSet::BOTTOM_RIGHT);
        assert_eq!(s, CornerSet::ANTI_DIAGONAL);
        assert_eq!(
            CornerSet::ALL.without(CornerSet::DIAGONAL),
            CornerSet::ANTI_DIAGONAL
        );
        assert!(CornerSet::ALL.has(CornerSet::TOP) && !CornerSet::TOP.has(CornerSet::ALL));
        assert!(CornerSet::NONE.is_none() && !CornerSet::TOP_LEFT.is_none());
        assert_eq!(CornerSet::from_bits(255), CornerSet::ALL);
        assert_eq!(CornerSet::from_bits(0b1010).bits(), 10);
        assert_eq!(CornerSet::TOP.with(CornerSet::BOTTOM), CornerSet::ALL);
        assert_eq!(CornerSet::LEFT.with(CornerSet::RIGHT), CornerSet::ALL);
    }

    #[test]
    fn the_outline_is_one_closed_path_and_the_ring_is_two() {
        let rect = Rect::new(0, 0, 40, 30);
        let closes = |o: Outline| {
            o.as_slice()
                .iter()
                .filter(|c| **c == PathCmd::Close)
                .count()
        };
        assert_eq!(closes(CornerStyle::CYBER.of(8).outline(rect)), 1);
        assert_eq!(closes(CornerStyle::CYBER.of(8).ring(rect, 2)), 2);
        // A start, a line and a curve for each corner but the first (a start and a curve), the close.
        let n = CornerStyle::ROUND.of(8).outline(rect).as_slice().len();
        assert_eq!(n, 9);
    }
}
