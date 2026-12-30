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
    /// This whole percent (0 to 255) of the room inside its parent, along a row or column; values above 100 may overflow the
    /// parent. Resolution rounds to the nearest pixel with half pixels rounded up, saturating at `u32::MAX`. An indefinite
    /// size counts as `Content` during measurement. Scroll and wrapped-flow placement also use content; a single-row grid
    /// item resolves its percentage height against the row once the row has been sized.
    Percent(u8),
    /// A percentage in hundredths of one percent: 1,250 means 12.50%.
    /// Resolution rounds to the nearest pixel, with exact half pixels rounded up;
    /// results larger than `u32::MAX` saturate. Indefinite sizes behave as `Percent`.
    PercentBasisPoints(u16),
}

impl Length {
    /// Whether this length is a percentage, including fractional percentages.
    #[must_use]
    pub const fn is_percent(self) -> bool {
        matches!(self, Self::Percent(_) | Self::PercentBasisPoints(_))
    }

    /// Resolve a percentage against a definite pixel size, or return `None` for other lengths.
    #[must_use]
    pub const fn percent_of(self, room: u32) -> Option<u32> {
        let pixels = match self {
            Self::Percent(p) => (room as u64 * p as u64 + 50) / 100,
            Self::PercentBasisPoints(p) => (room as u64 * p as u64 + 5_000) / 10_000,
            _ => return None,
        };
        Some(if pixels > u32::MAX as u64 {
            u32::MAX
        } else {
            pixels as u32
        })
    }
}

/// How wide a child that wraps its content (a paragraph, a flow) is when it has no width of its own: CSS `min-content`,
/// `max-content` and `fit-content()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Intrinsic {
    /// What the room it is given says: it wraps there.
    #[default]
    Auto,
    /// As narrow as it can go: wrapped at every break (a paragraph is as wide as its longest word).
    MinContent,
    /// As wide as it can go: not wrapped at all (a paragraph is its text on one line).
    MaxContent,
    /// Wrapped at the limit (the most width) or at the room it is given, whichever is less, and as wide as its widest line.
    FitContent,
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
    /// Lined up on the first line of text (along a row; a column treats it as `Start`).
    Baseline,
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
    /// Lined up with the others on the first line of text.
    Baseline,
}

/// Where a child that is out of the flow is pinned in its container, and from which corner, edge or middle its offset is
/// counted (CSS `position: absolute` with `top`/`left`/`right`/`bottom`, or `inset` with `margin: auto`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Pin {
    /// Not pinned: the child is in the flow.
    #[default]
    Flow,
    /// From the top left corner.
    TopLeft,
    /// From the top right corner.
    TopRight,
    /// From the bottom left corner.
    BottomLeft,
    /// From the bottom right corner.
    BottomRight,
    /// In the middle of the container, across and down (CSS `inset: 0; margin: auto`, `place-self: center`). Its offset is
    /// not a way to go: a child that fills keeps it free on both sides (CSS `inset`).
    Center,
    /// In the middle across, from the top edge.
    Top,
    /// In the middle across, from the bottom edge.
    Bottom,
    /// In the middle down, from the left edge.
    Left,
    /// In the middle down, from the right edge.
    Right,
}

impl Pin {
    /// Whether the child sits in the middle across (`.0`) and in the middle down (`.1`).
    #[must_use]
    pub const fn centred(self) -> (bool, bool) {
        match self {
            Self::Center => (true, true),
            Self::Top | Self::Bottom => (true, false),
            Self::Left | Self::Right => (false, true),
            Self::Flow | Self::TopLeft | Self::TopRight | Self::BottomLeft | Self::BottomRight => {
                (false, false)
            }
        }
    }
}

/// How wide one column of a grid is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Track(u16);

/// What a [`Track`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackSize {
    /// No track of its own: every column of the grid is as wide as the others.
    Equal,
    /// As wide as the widest cell in the column.
    Auto,
    /// This many pixels (up to 16 383).
    Fixed(u16),
    /// A fixed lower and upper bound in pixels, used for grid columns.
    MinMax(u16, u16),
    /// A share of the room left once the others have theirs, in proportion to this weight.
    Fill(u16),
}

impl Track {
    /// As wide as the widest cell in the column.
    pub const AUTO: Self = Self(1);
    /// Every column as wide as the others (what a grid with no tracks does).
    pub const EQUAL: Self = Self(0);

    /// `px` pixels wide (at most 16 383).
    #[must_use]
    pub const fn fixed(px: u16) -> Self {
        Self(0x4000 | if px > 0x3FFF { 0x3FFF } else { px })
    }

    /// A fixed/fixed `minmax` column. Each bound must be at most 127 pixels; larger values return `None` rather than truncating.
    /// If `min` exceeds `max`, the minimum wins. Column growth uses the available width in definite grids and intrinsic grids
    /// without fill tracks. Intrinsic grids consisting only of fixed, fixed/fixed minmax, and fill columns grow minmax columns
    /// to their fixed maximum before resolving fill contributions. Auto/fill mixtures and row tracks remain unsupported.
    #[must_use]
    pub const fn minmax(min: u16, max: u16) -> Option<Self> {
        if min > 127 || max > 127 {
            return None;
        }
        let max = if max < min { min } else { max };
        let packed = (min << 7) | max;
        // 0 and 1 already denote EQUAL and AUTO. These two otherwise-invalid
        // min > max encodings retain (0,0) and (0,1) without enlarging Track.
        Some(Self(match packed {
            0 => 128,
            1 => 256,
            v => v,
        }))
    }

    /// A share of the room left, in proportion to `weight` (1 to 32 767).
    #[must_use]
    pub const fn fill(weight: u16) -> Self {
        let w = if weight == 0 {
            1
        } else if weight > 0x7FFF {
            0x7FFF
        } else {
            weight
        };
        Self(0x8000 | w)
    }

    /// What this track is.
    #[must_use]
    pub const fn size(self) -> TrackSize {
        match self.0 {
            0 => TrackSize::Equal,
            1 => TrackSize::Auto,
            128 => TrackSize::MinMax(0, 0),
            256 => TrackSize::MinMax(0, 1),
            v if v < 0x4000 => TrackSize::MinMax(v >> 7, v & 0x7F),
            v if v & 0x8000 != 0 => TrackSize::Fill(v & 0x7FFF),
            v => TrackSize::Fixed(v & 0x3FFF),
        }
    }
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
    fn a_track_keeps_its_kind_and_clamps_its_number() {
        assert_eq!(Track::EQUAL.size(), TrackSize::Equal);
        assert_eq!(Track::AUTO.size(), TrackSize::Auto);
        assert_eq!(Track::fixed(90).size(), TrackSize::Fixed(90));
        assert_eq!(Track::fixed(u16::MAX).size(), TrackSize::Fixed(0x3FFF));
        assert_eq!(Track::fixed(0).size(), TrackSize::Fixed(0));
        assert_eq!(Track::fill(3).size(), TrackSize::Fill(3));
        assert_eq!(Track::fill(0).size(), TrackSize::Fill(1));
        assert_eq!(Track::fill(u16::MAX).size(), TrackSize::Fill(0x7FFF));
    }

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

#[cfg(test)]
mod fractional_percent_tests {
    use super::Length;

    #[test]
    fn regression_integer_percentage_rounds_and_saturates_like_wide_reference() {
        // Independent wide-integer reference, including 200% at both sides of the u32 limit.
        for p in 0..=u8::MAX {
            for room in [
                0,
                1,
                49,
                50,
                100,
                2_147_483_647,
                2_147_483_648,
                3_000_000_000,
                u32::MAX,
            ] {
                let expected =
                    ((u64::from(room) * u64::from(p) + 50) / 100).min(u64::from(u32::MAX)) as u32;
                assert_eq!(
                    Length::Percent(p).percent_of(room),
                    Some(expected),
                    "{p}% of {room}"
                );
                assert_eq!(
                    Length::PercentBasisPoints(u16::from(p) * 100).percent_of(room),
                    Some(expected),
                    "basis points {p}% of {room}"
                );
            }
        }
        assert_eq!(
            Length::Percent(200).percent_of(3_000_000_000),
            Some(u32::MAX)
        );
    }

    #[test]
    fn regression_fractional_percentage_rounding_and_saturation() {
        assert_eq!(Length::PercentBasisPoints(1250).percent_of(200), Some(25));
        assert_eq!(Length::PercentBasisPoints(5000).percent_of(1), Some(1));
        assert_eq!(Length::PercentBasisPoints(4999).percent_of(1), Some(0));
        assert_eq!(
            Length::PercentBasisPoints(10_000).percent_of(u32::MAX),
            Some(u32::MAX)
        );
        assert_eq!(
            Length::PercentBasisPoints(u16::MAX).percent_of(u32::MAX),
            Some(u32::MAX)
        );
        assert_eq!(Length::Fixed(1).percent_of(100), None);
        assert!(Length::PercentBasisPoints(1).is_percent());
        assert!(!Length::Content.is_percent());
        assert_eq!(Length::Percent(50).percent_of(1), Some(1));
    }
}
