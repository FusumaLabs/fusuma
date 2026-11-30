//! The words a layout is described in: direction, length, alignment, justification.

/// The direction a container lays its children out in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Axis {
    /// Top to bottom.
    #[default]
    Column,
    /// Left to right.
    Row,
}

/// How much room a node takes along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Length {
    /// What its content needs.
    #[default]
    Content,
    /// Exactly this many pixels.
    Fixed(u32),
    /// A share of the room that is left, in proportion to the weight (0 counts as 1).
    Fill(u16),
}

/// Where a container puts a child across its own direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CrossAlign {
    /// At the start.
    #[default]
    Start,
    /// In the middle.
    Center,
    /// At the end.
    End,
    /// Stretched to the full width (or height); a fixed size stays as it is.
    Stretch,
}

/// How a container spreads its children along its own direction when there is room left over and no child takes it (no `Fill`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Justify {
    /// Packed at the start.
    #[default]
    Start,
    /// Packed in the middle.
    Center,
    /// Packed at the end.
    End,
    /// The first at the start, the last at the end, the room shared between.
    SpaceBetween,
    /// The room shared around each child: half of a share at the edges.
    SpaceAround,
    /// The room shared evenly, the edges included.
    SpaceEvenly,
}

/// Where one child sits across its container's direction, overriding the container's [`CrossAlign`] (CSS `align-self`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SelfAlign {
    /// As the container says.
    #[default]
    Auto,
    /// At the start.
    Start,
    /// In the middle.
    Center,
    /// At the end.
    End,
    /// Stretched.
    Stretch,
}

impl Justify {
    /// How far into the room that is `left` over this pushes the child at `index` of `count`, before it.
    ///
    /// The shares are cumulative (`left * k / n`), so they add up to `left` exactly and rounding never drifts along a row.
    #[must_use]
    pub fn before(self, left: u32, count: u32, index: u32) -> i64 {
        let (left, count, index) = (u64::from(left), u64::from(count), u64::from(index));
        let v = match self {
            Self::Start => 0,
            Self::Center => left / 2,
            Self::End => left,
            Self::SpaceBetween if count > 1 => left * index / (count - 1),
            Self::SpaceBetween => 0,
            Self::SpaceAround => left * (2 * index + 1) / (2 * count.max(1)),
            Self::SpaceEvenly => left * (index + 1) / (count + 1),
        };
        v as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn justify_spreads_the_room_exactly() {
        // 3 children, 30 px left.
        let at = |j: Justify| [0, 1, 2].map(|i| j.before(30, 3, i));
        assert_eq!(at(Justify::Start), [0, 0, 0]);
        assert_eq!(at(Justify::Center), [15, 15, 15]);
        assert_eq!(at(Justify::End), [30, 30, 30]);
        assert_eq!(at(Justify::SpaceBetween), [0, 15, 30]);
        assert_eq!(at(Justify::SpaceAround), [5, 15, 25]);
        assert_eq!(at(Justify::SpaceEvenly), [7, 15, 22]);
        assert_eq!(Justify::SpaceBetween.before(30, 1, 0), 0);
    }
}
