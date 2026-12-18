//! Typed options for path strokes.

/// The shape of an open stroke's ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum StrokeCap {
    /// Stop at the endpoint.
    Butt,
    /// A semicircle of radius half the width.
    #[default]
    Round,
    /// Extend by half the width, with a square end.
    Square,
}

/// How the outside of a corner joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StrokeJoin {
    /// A pointed join up to `limit` thousandths of the half-width, then a bevel.
    Miter {
        /// Maximum ratio of miter length to half-width, in thousandths (4000 means 4).
        limit: u32,
    },
    /// A circular join.
    Round,
    /// A straight cut between the outside edges.
    Bevel,
}

impl Default for StrokeJoin {
    fn default() -> Self {
        Self::Miter { limit: 4000 }
    }
}

/// Stroke width, ends, joins, and a repeating sequence of dash and gap lengths in pixels.
///
/// An empty or all-zero dash array is solid. Zero-length entries are skipped; a pattern with
/// no positive gaps is solid, and one with no positive dashes draws nothing. An odd-length array
/// repeats twice before its pattern repeats. `phase` advances into the pattern and restarts on
/// each subpath. Backends may limit complexity; sumie returns `TooComplex` past 4096 pattern
/// transitions and clamps widths to 1024 pixels. The default matches the legacy
/// [`Renderer::stroke_path`](crate::Renderer::stroke_path):
/// width 1, round caps, miter joins with limit 4, and no dashes. Sumie retains the legacy
/// no-op for zero-length segments under that solid style; its other styles use the chosen cap
/// on open subpaths. A closed zero-length subpath has no ends and draws nothing.
///
/// # Example
/// ```
/// use fusuma_render::{StrokeCap, StrokeJoin, StrokeStyle};
/// let ink = StrokeStyle::new(4).with_cap(StrokeCap::Butt)
///     .with_join(StrokeJoin::Miter { limit: 2000 }).with_dash(&[6, 3], 2);
/// assert_eq!(ink.width, 4);
/// assert!(!ink.is_solid());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StrokeStyle<'a> {
    /// Width in pixels.
    pub width: u32,
    /// End shape on open subpaths and dashes.
    pub cap: StrokeCap,
    /// Corner shape.
    pub join: StrokeJoin,
    /// Alternating dash and gap lengths in pixels.
    pub dash: &'a [u32],
    /// Distance in pixels into the repeating dash pattern.
    pub phase: u32,
}

impl<'a> StrokeStyle<'a> {
    /// The legacy stroke with the given width.
    #[must_use]
    pub const fn new(width: u32) -> Self {
        Self {
            width,
            cap: StrokeCap::Round,
            join: StrokeJoin::Miter { limit: 4000 },
            dash: &[],
            phase: 0,
        }
    }

    /// Whether this pattern is equivalent to an undashed stroke.
    #[must_use]
    pub fn is_solid(&self) -> bool {
        self.dash.iter().all(|&length| length == 0)
            || (self.dash.len().is_multiple_of(2)
                && self.dash.as_chunks::<2>().0.iter().all(|pair| pair[1] == 0))
    }

    /// Selects the ends of open strokes and dashes.
    #[must_use]
    pub const fn with_cap(mut self, cap: StrokeCap) -> Self {
        self.cap = cap;
        self
    }

    /// Selects the corner join.
    #[must_use]
    pub const fn with_join(mut self, join: StrokeJoin) -> Self {
        self.join = join;
        self
    }

    /// Sets the alternating dash and gap lengths and their phase, in pixels.
    #[must_use]
    pub const fn with_dash(mut self, dash: &'a [u32], phase: u32) -> Self {
        self.dash = dash;
        self.phase = phase;
        self
    }
}

impl Default for StrokeStyle<'_> {
    fn default() -> Self {
        Self::new(1)
    }
}
