//! The retained widget tree: a fixed-size arena whose nodes keep their own state between frames.

use fusuma_anim::Fx;
use fusuma_icons::Icon;
use fusuma_render::{Point, Rect, Size};
#[cfg_attr(not(feature = "box-model"), allow(unused_imports))]
pub use tsubo::{Axis, CrossAlign, Intrinsic, Justify, Length, Pin, SelfAlign, Track};

use crate::elevation::Elevation;
use crate::scrollbar::Cue;
use crate::theme::{ButtonVariant, Round, Surface, TextRole};

use crate::textinput::InputText;

/// How many bytes of text a label or a button keeps.
pub const TEXT_CAP: usize = 64;

/// A short piece of text stored inline, so a widget owns its text and needs no allocator. Longer
/// text is cut at a character boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SmallText {
    len: u8,
    buf: [u8; TEXT_CAP],
}

impl SmallText {
    /// No text.
    pub const EMPTY: Self = Self {
        len: 0,
        buf: [0; TEXT_CAP],
    };

    /// Text from `s`, cut to [`TEXT_CAP`] bytes.
    #[must_use]
    pub fn new(s: &str) -> Self {
        let mut t = Self::EMPTY;
        t.set(s);
        t
    }

    /// Replaces the text, cutting it at a character boundary if it is too long.
    pub fn set(&mut self, s: &str) {
        let mut end = s.len().min(TEXT_CAP);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.buf[..end].copy_from_slice(&s.as_bytes()[..end]);
        self.len = end as u8;
    }

    /// Adds `s` at the end, cutting it at a character boundary where the room runs out.
    pub fn push_str(&mut self, s: &str) {
        let at = usize::from(self.len);
        let mut end = s.len().min(TEXT_CAP - at);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.buf[at..at + end].copy_from_slice(&s.as_bytes()[..end]);
        self.len += end as u8;
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..usize::from(self.len)]).unwrap_or("")
    }
}

/// Text can be formatted into it (`write!`); what does not fit is cut, never an error.
impl core::fmt::Write for SmallText {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push_str(s);
        Ok(())
    }
}

/// A handle to a node. It goes stale when the node is removed: its slot may be reused, but the old
/// handle then finds nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    pub(crate) index: u16,
    pub(crate) generation: u16,
}

impl NodeId {
    /// This handle as one number (the generation above the index), for a bridge that must name nodes with an integer: an
    /// accessibility tree, a script. [`from_raw`](Self::from_raw) gives it back; the number means nothing else.
    #[must_use]
    pub const fn to_raw(self) -> u32 {
        (self.generation as u32) << 16 | self.index as u32
    }

    /// The handle for a number from [`to_raw`](Self::to_raw). A number that names nothing (a stale or invented one) gives a
    /// handle that finds nothing.
    #[must_use]
    pub const fn from_raw(raw: u32) -> Self {
        Self {
            index: (raw & 0xFFFF) as u16,
            generation: (raw >> 16) as u16,
        }
    }
}

/// How many samples a chart holds.
pub const CHART_MAX: usize = 32;

/// How a chart draws its samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ChartStyle {
    /// A line through the samples.
    #[default]
    Line,
    /// The area under the line, filled.
    Area,
    /// One bar for each sample.
    Bars,
}

/// How a node is sized and drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// Width.
    pub width: Length,
    /// Height.
    pub height: Length,
    /// Space between the edge and the content, on all sides.
    pub padding: u32,
    /// Space between children, in pixels (up to 65 535: a wider gap is that).
    pub gap: u16,
    /// Where children sit across the container's direction.
    pub align: CrossAlign,
    /// The container's background.
    pub background: Surface,
    /// The container's corner rounding.
    pub round: Round,
    /// How far the container lifts off what is under it (see [`Elevation`]): it keeps room for the shadow, inside its place.
    pub elevation: Elevation,
    #[cfg(feature = "box-model")]
    /// The least width and height (0: no least), in pixels up to 32 767, or a percent of the room in the parent (see
    /// [`Style::min_percent`]).
    pub min: (u16, u16),
    #[cfg(feature = "box-model")]
    /// The most width and height (0: no most), in pixels up to 32 767, or a percent of the room in the parent (see
    /// [`Style::max_percent`]).
    pub max: (u16, u16),
    #[cfg(feature = "box-model")]
    /// Room around the node, outside its box: left, top, right, bottom (up to 255 each).
    pub margin: [u8; 4],
    #[cfg(feature = "box-model")]
    /// How the children are spread along the direction when there is room left over.
    pub justify: Justify,
    #[cfg(feature = "box-model")]
    /// Four small settings in one word (a node pays for every byte): bits 0 to 2 `align_self` (where this node sits across
    /// its container's direction, if not where the container puts its children), 3 to 5 `justify_self` (the same across its
    /// grid cell, CSS `justify-self`), 6 to 8 `justify_items` (where the children of this grid sit in their cells, CSS
    /// `justify-items`), and 9 to 15 `shrink` (how much this child gives up when the children of its container do not fit,
    /// CSS `flex-shrink`, up to 127, 0: nothing). Read them with [`align_self_of`](Self::align_self_of) and the like.
    pub places: u16,
    #[cfg(feature = "box-model")]
    /// Width over height times 1024 (0: none, up to 64:1): the side that has no length of its own follows the other.
    pub ratio: u16,
    #[cfg(feature = "box-model")]
    /// The size along the container's direction a fill starts from before it takes its share (CSS `flex-basis`, 0: none).
    pub basis: u16,
    #[cfg(feature = "box-model")]
    /// How many columns (low four bits, 0 and 1: one) and how many rows (high four bits, 0 and 1: one) of a grid this child
    /// covers. Spans are at most 15; row-span bookkeeping covers the first 16 columns.
    pub spans: u8,
    #[cfg(feature = "box-model")]
    /// Whether this child is out of the flow, pinned to a corner of its container (see [`Pin`]).
    pub pin: Pin,
    #[cfg(feature = "box-model")]
    /// How far in from the corner a pinned child sits, across and down (up to 32 767).
    pub at: (i16, i16),
    #[cfg(feature = "box-model")]
    /// Padding added on the left, top, right and bottom to [`padding`](Self::padding), up to 255 each.
    pub edges: [u8; 4],
    #[cfg(feature = "box-model")]
    /// The gap between the lines of a wrap or the rows of a grid (`u16::MAX`: the same as `gap`).
    pub row_gap: u16,
    #[cfg(feature = "box-model")]
    /// Which margins are `auto` (take the room that is left): bit 0 left, 1 top, 2 right, 3 bottom.
    pub auto: u8,
    #[cfg(feature = "box-model")]
    /// How tall the rows of a grid are: `Track::AUTO` (as tall as the tallest child), `Track::fixed(px)`, or `Track::fill(_)` (all
    /// the same, sharing the grid's height when it has one of its own).
    pub rows: Track,
    #[cfg(feature = "box-model")]
    /// A first row of its own (a header): `Track::fixed(px)`, or `Track::EQUAL` (the default) for no special first row.
    pub first_row: Track,
    #[cfg(feature = "box-model")]
    /// Small switches: [`Style::MIN_CONTENT`] and [`Style::SAFE`].
    pub flags: u8,
}

/// The top bit of a least or most size says it is a percent of the room in the parent, not pixels.
#[cfg(feature = "box-model")]
const PERCENT: u16 = 0x8000;

/// A pixel bound, held under the percent bit.
#[cfg(feature = "box-model")]
const fn px_bound(v: u16) -> u16 {
    if v >= PERCENT { PERCENT - 1 } else { v }
}

/// A percent bound of `p` (0: the bound that was).
#[cfg(feature = "box-model")]
const fn percent_bound(p: u8, was: u16) -> u16 {
    if p == 0 {
        was
    } else {
        PERCENT | (if p > 100 { 100 } else { p } as u16)
    }
}

/// A least in pixels (a percent holds nothing until it is turned into pixels).
#[cfg(feature = "box-model")]
const fn least_px(v: u16) -> u32 {
    if v & PERCENT != 0 { 0 } else { v as u32 }
}

/// A most in pixels (0 and a percent hold nothing).
#[cfg(feature = "box-model")]
const fn most_px(v: u16) -> u32 {
    if v == 0 || v & PERCENT != 0 {
        u32::MAX
    } else {
        v as u32
    }
}

/// A bound as pixels of `room` (`floor` is the least it comes to: a most of nothing is none, so a most is at least 1).
#[cfg(feature = "box-model")]
const fn bound_in(v: u16, room: Option<u32>, floor: u32) -> u16 {
    if v & PERCENT == 0 {
        return v;
    }
    let Some(room) = room else {
        return 0;
    };
    let px = (room as u64 * (v & !PERCENT) as u64 + 50) / 100;
    let px = if px < floor as u64 { floor as u64 } else { px };
    if px >= PERCENT as u64 {
        PERCENT - 1
    } else {
        px as u16
    }
}

impl Style {
    /// The least size of this child along the flow of its container is what its content asks for (CSS `min-width: auto`): it
    /// gives way to its siblings only down to that, not to nothing. Set with [`min_content`](Self::min_content).
    #[cfg(feature = "box-model")]
    pub const MIN_CONTENT: u8 = 1;
    /// The children of this container are never aligned (`Center`, `End`) past its start edge across the flow: what does not
    /// fit starts at the edge, as in CSS `safe center`. Set with [`safe`](Self::safe).
    #[cfg(feature = "box-model")]
    pub const SAFE: u8 = 2;
    /// The children run from the end (CSS `flex-direction: row-reverse` / `column-reverse`).
    #[cfg(feature = "box-model")]
    const REVERSE: u8 = 128;
    /// Three bits (16, 32 and 64) hold where the lines of a wrapping flow sit when the flow is taller than they are: a [`Justify`].
    #[cfg(feature = "box-model")]
    const CONTENT_ALIGN: u8 = 0x70;
    /// Two bits (4 and 8) hold how a wrapping child is as wide as its text: an [`Intrinsic`].
    #[cfg(feature = "box-model")]
    const INTRINSIC: u8 = 12;

    /// Content-sized, no padding, transparent.
    pub const DEFAULT: Self = Self {
        width: Length::Content,
        height: Length::Content,
        padding: 0,
        gap: 0,
        align: CrossAlign::Start,
        background: Surface::None,
        round: Round::None,
        elevation: Elevation::Flat,
        #[cfg(feature = "box-model")]
        min: (0, 0),
        #[cfg(feature = "box-model")]
        max: (0, 0),
        #[cfg(feature = "box-model")]
        margin: [0; 4],
        #[cfg(feature = "box-model")]
        justify: Justify::Start,
        #[cfg(feature = "box-model")]
        places: 0,
        #[cfg(feature = "box-model")]
        ratio: 0,
        #[cfg(feature = "box-model")]
        basis: 0,
        #[cfg(feature = "box-model")]
        spans: 0,
        #[cfg(feature = "box-model")]
        pin: Pin::Flow,
        #[cfg(feature = "box-model")]
        at: (0, 0),
        #[cfg(feature = "box-model")]
        edges: [0; 4],
        #[cfg(feature = "box-model")]
        row_gap: u16::MAX,
        #[cfg(feature = "box-model")]
        auto: 0,
        #[cfg(feature = "box-model")]
        rows: Track::AUTO,
        #[cfg(feature = "box-model")]
        first_row: Track::EQUAL,
        #[cfg(feature = "box-model")]
        flags: 0,
    };

    /// The default style.
    #[must_use]
    pub const fn new() -> Self {
        Self::DEFAULT
    }

    /// With a width.
    #[must_use]
    pub const fn width(self, width: Length) -> Self {
        Self { width, ..self }
    }

    /// With a height.
    #[must_use]
    pub const fn height(self, height: Length) -> Self {
        Self { height, ..self }
    }

    /// With padding.
    #[must_use]
    pub const fn padding(self, padding: u32) -> Self {
        Self { padding, ..self }
    }

    /// With a gap between children.
    #[must_use]
    pub const fn gap(self, gap: u32) -> Self {
        let gap = if gap > u16::MAX as u32 {
            u16::MAX
        } else {
            gap as u16
        };
        Self { gap, ..self }
    }

    /// With `auto` margins on the sides that are true (left, top, right, bottom): along the flow they take the room left over
    /// (so `auto` on the left of the last child of a row pushes it to the right edge); across it they put the child in the middle
    /// (both sides) or at the far edge (the near side). A child with one does not stretch. In a grid the left and right auto
    /// margins take inline space before `justify-self`, remain physical in RTL, and apply to both sized and content-sized items.
    /// Top and bottom auto margins take block space before `align-self` for single-row items and tracked row spans in the first
    /// 16 columns. Distributed alignment of row-spanning auto margins requires uniform non-degenerate fixed rows with no special first row.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn margin_auto(self, left: bool, top: bool, right: bool, bottom: bool) -> Self {
        let auto = (left as u8) | (top as u8) << 1 | (right as u8) << 2 | (bottom as u8) << 3;
        // The high bits of the byte are not margins (see `sticky`).
        Self {
            auto: auto | (self.auto & (Self::STICKY | Self::SNAP | Self::DENSE | Self::STICKY_END)),
            ..self
        }
    }

    /// In `auto`, above the four margin bits: the child stays in view at the top of the scroll container it is in.
    #[cfg(feature = "box-model")]
    const STICKY: u8 = 16;

    /// A child of a scrolling column that stays at the top edge of the window once the content scrolls past it (CSS `position:
    /// sticky; top: 0`) until the end of the content pushes it out. It is drawn, and hit, over the other children. A scroll
    /// container with one is redrawn whole when it scrolls, not shifted.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn sticky(self, on: bool) -> Self {
        let auto = if on {
            self.auto | Self::STICKY
        } else {
            self.auto & !Self::STICKY
        };
        Self { auto, ..self }
    }

    /// In `auto`: a scroll container whose rest places are the tops of its children.
    #[cfg(feature = "box-model")]
    const SNAP: u8 = 32;

    /// A scroll container that comes to rest with the top of a child at the top of the window (CSS `scroll-snap-type: y mandatory`,
    /// `scroll-snap-align: start`): a flick is carried to the nearest one and the finger's lift to the one it is closest to.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn snap(self, on: bool) -> Self {
        let auto = if on {
            self.auto | Self::SNAP
        } else {
            self.auto & !Self::SNAP
        };
        Self { auto, ..self }
    }

    /// In `auto`: a grid that fills the holes of earlier rows.
    #[cfg(feature = "box-model")]
    const DENSE: u8 = 64;

    /// A grid whose children each take the first place from the top left where they fit, so a small one fills a hole an earlier row
    /// left (CSS `grid-auto-flow: row dense`). The children are then laid out out of the order of the view. It needs the `alloc`
    /// feature and 2 to 16 columns; otherwise the grid is as it was.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn dense(self, on: bool) -> Self {
        let auto = if on {
            self.auto | Self::DENSE
        } else {
            self.auto & !Self::DENSE
        };
        Self { auto, ..self }
    }

    /// Whether the grid asks to fill holes (false without the box model).
    #[must_use]
    pub const fn is_dense(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            self.auto & Self::DENSE != 0
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// Whether the scroll container rests on its children's tops (false without the box model).
    #[must_use]
    pub const fn snaps(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            self.auto & Self::SNAP != 0
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// In `auto`: sticks to the bottom of the window instead of the top.
    #[cfg(feature = "box-model")]
    const STICKY_END: u8 = 128;

    /// Like [`sticky`](Self::sticky), at the bottom edge of the window (`position: sticky; bottom: 0`): a footer or a total that stays
    /// in view while the content above it is scrolled, until the start of the content pulls it back down.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn sticky_bottom(self, on: bool) -> Self {
        let auto = if on {
            self.auto | Self::STICKY_END
        } else {
            self.auto & !Self::STICKY_END
        };
        Self { auto, ..self }
    }

    /// Whether the child sticks to the bottom of its scroll container (false without the box model).
    #[must_use]
    pub const fn sticks_to_bottom(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            self.auto & Self::STICKY_END != 0
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// Whether the child sticks to the top or the bottom of its scroll container (false without the box model).
    #[must_use]
    pub const fn is_sticky(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            self.auto & (Self::STICKY | Self::STICKY_END) != 0
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// Which margins are `auto` along the flow of `axis` (start, end) and across it (start, end), left to right in a row; `flipped` when
    /// the flow runs from the right (a row, right to left) or from the bottom (a column, reversed).
    #[must_use]
    pub const fn autos(&self, row: bool, flipped: bool) -> ((bool, bool), (bool, bool)) {
        #[cfg(feature = "box-model")]
        {
            let a = self.auto;
            let (l, t, r, b) = (a & 1 == 1, a & 2 == 2, a & 4 == 4, a & 8 == 8);
            if row {
                let main = if flipped { (r, l) } else { (l, r) };
                (main, (t, b))
            } else {
                let main = if flipped { (b, t) } else { (t, b) };
                (main, (l, r))
            }
        }
        #[cfg(not(feature = "box-model"))]
        {
            let _ = (row, flipped);
            ((false, false), (false, false))
        }
    }

    /// With rows of a grid that are all `rows` tall: fixed, or filling the height of the grid equally.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn rows(self, rows: Track) -> Self {
        Self { rows, ..self }
    }

    /// With a first row of its own, `px` tall (a header); the rows after it follow `rows`.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn first_row(self, first_row: Track) -> Self {
        Self { first_row, ..self }
    }

    /// Sets or clears [`MIN_CONTENT`](Self::MIN_CONTENT): this child does not shrink below what its content asks for.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn min_content(self, on: bool) -> Self {
        self.with_flag(Self::MIN_CONTENT, on)
    }

    /// Sets or clears [`SAFE`](Self::SAFE): `Center` and `End` across the flow never go past the start edge.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn safe(self, on: bool) -> Self {
        self.with_flag(Self::SAFE, on)
    }

    #[cfg(feature = "box-model")]
    const fn with_flag(self, flag: u8, on: bool) -> Self {
        let flags = if on {
            self.flags | flag
        } else {
            self.flags & !flag
        };
        Self { flags, ..self }
    }

    /// How a paragraph or flow with no width of its own is as wide as its text (CSS `min-content`, `max-content`; see
    /// [`fit_content`](Self::fit_content) for `fit-content()`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn wrap_to(self, how: Intrinsic) -> Self {
        let bits = match how {
            Intrinsic::Auto => 0,
            Intrinsic::MinContent => 4,
            Intrinsic::MaxContent => 8,
            Intrinsic::FitContent => 12,
        };
        Self {
            flags: (self.flags & !Self::INTRINSIC) | bits,
            ..self
        }
    }

    /// CSS `fit-content(limit)` for the width: it wraps at `limit` pixels or at the room it is given, whichever is less, and is
    /// as wide as its widest line (so it is also held to `limit` as its most width).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn fit_content(self, limit: u16) -> Self {
        let held = Self {
            max: (px_bound(limit), self.max.1),
            ..self
        };
        held.wrap_to(Intrinsic::FitContent)
    }

    /// How a paragraph or flow with no width of its own is as wide as its text ([`Intrinsic::Auto`] without the box model).
    #[must_use]
    pub const fn wrapping(&self) -> Intrinsic {
        #[cfg(feature = "box-model")]
        {
            match self.flags & Self::INTRINSIC {
                4 => Intrinsic::MinContent,
                8 => Intrinsic::MaxContent,
                12 => Intrinsic::FitContent,
                _ => Intrinsic::Auto,
            }
        }
        #[cfg(not(feature = "box-model"))]
        {
            Intrinsic::Auto
        }
    }

    /// Where the lines of a wrapping flow sit when the flow is taller than the lines are (CSS `align-content`): packed at the start
    /// (the default), in the middle, at the end, or with the spare room shared between, around or evenly. In a grid it places the auto rows (they stretch only for the default).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn align_content(self, how: Justify) -> Self {
        let bits = (how as u8) << 4;
        Self {
            flags: (self.flags & !Self::CONTENT_ALIGN) | bits,
            ..self
        }
    }

    /// Where the lines of a wrapping flow sit ([`Justify::Start`] without the box model).
    #[must_use]
    pub const fn content_align(&self) -> Justify {
        #[cfg(feature = "box-model")]
        {
            match (self.flags & Self::CONTENT_ALIGN) >> 4 {
                1 => Justify::Center,
                2 => Justify::End,
                3 => Justify::SpaceBetween,
                4 => Justify::SpaceAround,
                5 => Justify::SpaceEvenly,
                _ => Justify::Start,
            }
        }
        #[cfg(not(feature = "box-model"))]
        {
            Justify::Start
        }
    }

    /// The children of this row or column run from the end (CSS `row-reverse`, `column-reverse`): the first is last along the
    /// flow, `Start` packs at the far end, and the shares and auto margins follow. A wrapping row reverses each line; RTL and
    /// reverse cancel. Not in a scroll container, grid or column-wrapping flow.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn reverse(self, on: bool) -> Self {
        self.with_flag(Self::REVERSE, on)
    }

    /// Whether the children run from the end (false without the box model).
    #[must_use]
    pub const fn is_reverse(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            self.flags & Self::REVERSE != 0
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// Whether [`MIN_CONTENT`](Self::MIN_CONTENT) is set.
    #[must_use]
    pub const fn floors_at_content(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            self.flags & Self::MIN_CONTENT != 0
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// Whether [`SAFE`](Self::SAFE) is set.
    #[must_use]
    pub const fn is_safe(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            self.flags & Self::SAFE != 0
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// With a gap between the lines of a wrap or the rows of a grid that differs from the one between the children in a line.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn row_gap(self, gap: u32) -> Self {
        let row_gap = if gap >= u16::MAX as u32 {
            u16::MAX - 1
        } else {
            gap as u16
        };
        Self { row_gap, ..self }
    }

    /// The gap between lines or rows.
    #[must_use]
    pub const fn row_gap_px(&self) -> u32 {
        #[cfg(feature = "box-model")]
        {
            if self.row_gap == u16::MAX {
                self.gap as u32
            } else {
                self.row_gap as u32
            }
        }
        #[cfg(not(feature = "box-model"))]
        {
            self.gap as u32
        }
    }

    /// With a cross-axis alignment.
    #[must_use]
    pub const fn align(self, align: CrossAlign) -> Self {
        Self { align, ..self }
    }

    /// With a background.
    #[must_use]
    pub const fn background(self, background: Surface) -> Self {
        Self { background, ..self }
    }

    /// With rounded corners.
    #[must_use]
    pub const fn round(self, round: Round) -> Self {
        Self { round, ..self }
    }

    #[cfg(feature = "box-model")]
    /// With a least width and height (0 for none).
    #[must_use]
    pub const fn min_size(self, w: u16, h: u16) -> Self {
        Self {
            min: (px_bound(w), px_bound(h)),
            ..self
        }
    }

    #[cfg(feature = "box-model")]
    /// With a least width and height that are a percent (1 to 100) of the room inside the parent (0 leaves that side as it is):
    /// `width: Fill` with `min_percent(30, 0)` is CSS `min-width: 30%`. A parent that is as big as its content is
    /// measured without the bound (CSS does the same); where it scrolls there is no room and the bound holds nothing.
    #[must_use]
    pub const fn min_percent(self, w: u8, h: u8) -> Self {
        Self {
            min: (percent_bound(w, self.min.0), percent_bound(h, self.min.1)),
            ..self
        }
    }

    #[cfg(feature = "box-model")]
    /// With a most width and height that are a percent (1 to 100) of the room inside the parent (0 leaves that side as it is):
    /// `max_percent(80, 0)` is CSS `max-width: 80%`, and with `Length::Percent` and [`min_size`](Self::min_size) it is
    /// `clamp()`. A parent that is as big as its content is measured without the bound.
    #[must_use]
    pub const fn max_percent(self, w: u8, h: u8) -> Self {
        Self {
            max: (percent_bound(w, self.max.0), percent_bound(h, self.max.1)),
            ..self
        }
    }

    #[cfg(feature = "box-model")]
    /// With a most width and height (0 for none).
    #[must_use]
    pub const fn max_size(self, w: u16, h: u16) -> Self {
        Self {
            max: (px_bound(w), px_bound(h)),
            ..self
        }
    }

    #[cfg(feature = "box-model")]
    /// With the same room on every side of the node.
    #[must_use]
    pub const fn margin(self, margin: u8) -> Self {
        Self {
            margin: [margin; 4],
            ..self
        }
    }

    #[cfg(feature = "box-model")]
    /// With a different room on each side of the node (CSS `margin-left` and the rest); the last of this and
    /// [`margin`](Self::margin) wins.
    #[must_use]
    pub const fn margin_sides(self, left: u8, top: u8, right: u8, bottom: u8) -> Self {
        Self {
            margin: [left, top, right, bottom],
            ..self
        }
    }

    #[cfg(feature = "box-model")]
    /// With the way the children spread along the direction.
    #[must_use]
    pub const fn justify(self, justify: Justify) -> Self {
        Self { justify, ..self }
    }

    #[cfg(feature = "box-model")]
    /// With its own cross-axis place.
    #[must_use]
    pub const fn align_self(self, align_self: SelfAlign) -> Self {
        self.with_place(0, align_self)
    }

    /// Puts `place` in the three bits of [`places`](Self::places) that start at `at`.
    #[cfg(feature = "box-model")]
    const fn with_place(self, at: u32, place: SelfAlign) -> Self {
        let bits = match place {
            SelfAlign::Auto => 0,
            SelfAlign::Start => 1,
            SelfAlign::Center => 2,
            SelfAlign::End => 3,
            SelfAlign::Stretch => 4,
            SelfAlign::Baseline => 5,
        };
        Self {
            places: (self.places & !(7 << at)) | (bits << at),
            ..self
        }
    }

    /// The place in the three bits of [`places`](Self::places) that start at `at` (a value that is none gives `Auto`).
    #[cfg(feature = "box-model")]
    const fn place_at(&self, at: u32) -> SelfAlign {
        match (self.places >> at) & 7 {
            1 => SelfAlign::Start,
            2 => SelfAlign::Center,
            3 => SelfAlign::End,
            4 => SelfAlign::Stretch,
            5 => SelfAlign::Baseline,
            _ => SelfAlign::Auto,
        }
    }

    /// Where this node sits across its container's direction, if not where the container puts its children (`Auto` without
    /// `box-model`).
    #[must_use]
    pub const fn align_self_of(&self) -> SelfAlign {
        #[cfg(feature = "box-model")]
        {
            self.place_at(0)
        }
        #[cfg(not(feature = "box-model"))]
        {
            SelfAlign::Auto
        }
    }

    /// Where this node sits across its grid cell, if not where the grid puts its children (`Auto` without `box-model`).
    #[must_use]
    pub const fn justify_self_of(&self) -> SelfAlign {
        #[cfg(feature = "box-model")]
        {
            self.place_at(3)
        }
        #[cfg(not(feature = "box-model"))]
        {
            SelfAlign::Auto
        }
    }

    /// Where the children of this grid sit in their cells (`Auto` without `box-model`).
    #[must_use]
    pub const fn justify_items_of(&self) -> SelfAlign {
        #[cfg(feature = "box-model")]
        {
            self.place_at(6)
        }
        #[cfg(not(feature = "box-model"))]
        {
            SelfAlign::Auto
        }
    }

    /// With its own place across its grid cell (CSS `justify-self`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn justify_self(self, justify_self: SelfAlign) -> Self {
        self.with_place(3, justify_self)
    }

    /// With the children of a grid placed in their cells as `justify_items` says (CSS `justify-items`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn justify_items(self, justify_items: SelfAlign) -> Self {
        self.with_place(6, justify_items)
    }

    /// The style of a text field: it gives way when the children do not fit (with `box-model`; without it nothing shrinks).
    #[must_use]
    pub(crate) const fn field_shrink(self) -> Self {
        #[cfg(feature = "box-model")]
        {
            self.shrink(1)
        }
        #[cfg(not(feature = "box-model"))]
        {
            self
        }
    }

    /// With a share in what gives way when the children do not fit.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn shrink(self, shrink: u8) -> Self {
        let shrink = if shrink > 127 { 127 } else { shrink } as u16;
        Self {
            places: (self.places & 0x1FF) | (shrink << 9),
            ..self
        }
    }

    /// With a width-to-height ratio (`w` and `h` in any unit): the side without a length of its own follows the other.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn aspect(self, w: u16, h: u16) -> Self {
        let ratio = if h == 0 {
            0
        } else {
            {
                let r = (w as u32 * 1024 + h as u32 / 2) / h as u32;
                if r > 65_535 { 65_535 } else { r as u16 }
            }
        };
        Self { ratio, ..self }
    }

    /// The least and the most along `axis` (0 and `u32::MAX` for none).
    #[must_use]
    pub const fn bounds(&self, axis: Axis) -> (u32, u32) {
        #[cfg(feature = "box-model")]
        {
            let (lo, hi) = match axis {
                Axis::Row => (self.min.0, self.max.0),
                Axis::Column => (self.min.1, self.max.1),
            };
            (least_px(lo), most_px(hi))
        }
        #[cfg(not(feature = "box-model"))]
        {
            let _ = axis;
            (0, u32::MAX)
        }
    }

    /// Its share in what gives way (0 without `box-model`).
    #[must_use]
    pub const fn shrink_of(&self) -> u32 {
        #[cfg(feature = "box-model")]
        {
            (self.places >> 9) as u32
        }
        #[cfg(not(feature = "box-model"))]
        {
            0
        }
    }

    /// Width over height times 1024 (0: none, and without `box-model`).
    #[must_use]
    pub const fn ratio_of(&self) -> u16 {
        #[cfg(feature = "box-model")]
        {
            self.ratio
        }
        #[cfg(not(feature = "box-model"))]
        {
            0
        }
    }

    /// The other side by the ratio, if there is one: `from_width` says which side is `known`.
    #[must_use]
    pub const fn by_ratio(&self, known: u32, from_width: bool) -> Option<u32> {
        tsubo::flex::by_ratio(self.ratio_of(), known, from_width)
    }

    /// Padding on each side instead of the same on all: left, top, right and bottom, up to 255 each (a [`padding`](Self::padding) set
    /// as well is added to each).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn padding_sides(self, left: u8, top: u8, right: u8, bottom: u8) -> Self {
        Self {
            edges: [left, top, right, bottom],
            ..self
        }
    }

    /// A fill's size before it takes its share of the room that is left (CSS `flex-basis`); 0 is none.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn basis(self, basis: u16) -> Self {
        Self { basis, ..self }
    }

    /// How many columns of a grid this child covers, clamped to 15.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn span(self, span: u8) -> Self {
        let span = if span > 15 { 15 } else { span };
        Self {
            spans: (self.spans & 0xF0) | span,
            ..self
        }
    }

    /// How many rows of a grid this child covers. It lies over the rows below its own: later children go round it, and it
    /// is as tall as those rows together (the last of them grows if it needs more). A child extending into zero-based column
    /// 16 or later instead spans one row; an explicitly taller child may still overflow that row.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn row_span(self, rspan: u8) -> Self {
        let rspan = if rspan > 15 { 15 } else { rspan };
        Self {
            spans: (self.spans & 0x0F) | (rspan << 4),
            ..self
        }
    }

    /// Takes this child out of the flow and pins it `x` across and `y` down from `corner` of its container's padding box.
    /// `corner` may also be an edge or the middle ([`Pin::Center`], [`Pin::Top`], ...): the child is centred that way, and
    /// where it fills it keeps `x` or `y` free on both sides (CSS `inset`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn pin(self, corner: Pin, x: i16, y: i16) -> Self {
        Self {
            pin: corner,
            at: (x, y),
            ..self
        }
    }

    /// `size` held between the least and the most the style asks for (as it is without `box-model`).
    #[must_use]
    #[cfg(not(feature = "box-model"))]
    pub const fn clamp(&self, size: Size) -> Size {
        size
    }

    /// Room around the node on the left, top, right and bottom: [`margin`](Self::margin) or
    /// [`margin_sides`](Self::margin_sides) (all 0 without `box-model`).
    #[must_use]
    #[cfg(not(feature = "box-model"))]
    pub const fn margins(&self) -> [u32; 4] {
        [0; 4]
    }

    /// Room around the node on the left, top, right and bottom: [`margin`](Self::margin) or
    /// [`margin_sides`](Self::margin_sides) (all 0 without `box-model`).
    #[must_use]
    #[cfg(feature = "box-model")]
    pub const fn margins(&self) -> [u32; 4] {
        let m = self.margin;
        [m[0] as u32, m[1] as u32, m[2] as u32, m[3] as u32]
    }

    /// The margins along the flow of a line and across it (before, after each), as [`autos`](Self::autos) gives the `auto`
    /// ones: `flipped` when the flow runs from the right or the bottom.
    #[must_use]
    pub const fn margins_in(&self, row: bool, flipped: bool) -> ((u32, u32), (u32, u32)) {
        let [l, t, r, b] = self.margins();
        if row {
            (if flipped { (r, l) } else { (l, r) }, (t, b))
        } else {
            (if flipped { (b, t) } else { (t, b) }, (l, r))
        }
    }

    /// How the children spread along the direction ([`Justify::Start`] without `box-model`).
    #[must_use]
    pub const fn justify_of(&self) -> Justify {
        #[cfg(feature = "box-model")]
        {
            self.justify
        }
        #[cfg(not(feature = "box-model"))]
        {
            Justify::Start
        }
    }

    /// The cross-axis place of this node under a container that aligns by `parent`.
    #[must_use]
    pub const fn align_in(&self, parent: CrossAlign) -> CrossAlign {
        #[cfg(feature = "box-model")]
        {
            match self.place_at(0) {
                SelfAlign::Auto => parent,
                SelfAlign::Start => CrossAlign::Start,
                SelfAlign::Center => CrossAlign::Center,
                SelfAlign::End => CrossAlign::End,
                SelfAlign::Stretch => CrossAlign::Stretch,
                SelfAlign::Baseline => CrossAlign::Baseline,
            }
        }
        #[cfg(not(feature = "box-model"))]
        {
            parent
        }
    }

    /// `size` held between the least and the most the style asks for.
    #[must_use]
    #[cfg(feature = "box-model")]
    pub const fn clamp(&self, size: Size) -> Size {
        let (lo_w, hi_w) = self.bounds(Axis::Row);
        let (lo_h, hi_h) = self.bounds(Axis::Column);
        // The most first, then the least: a least above the most wins, as in CSS.
        let w = if size.w > hi_w { hi_w } else { size.w };
        let h = if size.h > hi_h { hi_h } else { size.h };
        Size {
            w: if w < lo_w { lo_w } else { w },
            h: if h < lo_h { lo_h } else { h },
        }
    }

    /// This style with the percent bounds (see [`min_percent`](Self::min_percent)) turned into pixels of `room` (the room inside
    /// the parent across and down; `None` where there is none to measure against, and the bound holds nothing then).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub const fn with_bounds_in(self, (w, h): (Option<u32>, Option<u32>)) -> Self {
        Self {
            min: (bound_in(self.min.0, w, 0), bound_in(self.min.1, h, 0)),
            max: (bound_in(self.max.0, w, 1), bound_in(self.max.1, h, 1)),
            ..self
        }
    }

    /// Whether a least or most is a percent, which needs the room in the parent to be pixels.
    #[must_use]
    pub const fn has_percent_bounds(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            self.min.0 & PERCENT != 0
                || self.min.1 & PERCENT != 0
                || self.max.0 & PERCENT != 0
                || self.max.1 & PERCENT != 0
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// With an elevation.
    #[must_use]
    pub const fn elevation(self, elevation: Elevation) -> Self {
        Self { elevation, ..self }
    }

    /// A temporary effective style; the requested elevation on the node is never changed.
    pub(crate) const fn resolved_elevation(mut self, flat_cards: bool, floating: bool) -> Self {
        self.elevation = crate::Theme::resolve_elevation(self.elevation, floating, flat_cards);
        self
    }

    /// The room between the edge and the content on all sides: the padding and what the elevation keeps for its shadow (the
    /// padding of each side is [`pads`](Self::pads)).
    #[must_use]
    pub const fn pad(&self) -> u32 {
        self.padding.saturating_add(self.elevation.margin())
    }

    /// The room on the left, top, right and bottom: [`pad`](Self::pad) and what [`padding_sides`](Self::padding_sides) adds.
    #[must_use]
    pub const fn pads(&self) -> [u32; 4] {
        let p = self.pad();
        #[cfg(feature = "box-model")]
        let e = self.edges;
        #[cfg(not(feature = "box-model"))]
        let e = [0u8; 4];
        [
            p.saturating_add(e[0] as u32),
            p.saturating_add(e[1] as u32),
            p.saturating_add(e[2] as u32),
            p.saturating_add(e[3] as u32),
        ]
    }

    /// The padding on the left and the right together.
    #[must_use]
    pub const fn pad_w(&self) -> u32 {
        let p = self.pads();
        p[0].saturating_add(p[2])
    }

    /// The padding at the top and the bottom together.
    #[must_use]
    pub const fn pad_h(&self) -> u32 {
        let p = self.pads();
        p[1].saturating_add(p[3])
    }

    /// `rect` less the padding of every side.
    #[must_use]
    pub fn inner(&self, rect: Rect) -> Rect {
        // Each side on its own, as `tsubo::tree` has it: a box whose padding takes all of its height (or that has none) still
        // has an inside with a width, at its place, and its children are as wide as that.
        let [l, t, r, b] = self.pads();
        let near = |at: i32, by: u32| at.saturating_add(i32::try_from(by).unwrap_or(i32::MAX));
        Rect::new(
            near(rect.x, l),
            near(rect.y, t),
            rect.w.saturating_sub(l.saturating_add(r)),
            rect.h.saturating_sub(t.saturating_add(b)),
        )
    }

    /// Whether this node is pinned to a corner of its container, out of the flow.
    #[must_use]
    pub const fn pinned(&self) -> bool {
        #[cfg(feature = "box-model")]
        {
            !matches!(self.pin, Pin::Flow)
        }
        #[cfg(not(feature = "box-model"))]
        {
            false
        }
    }

    /// How many rows a grid gives this child (at least one).
    #[must_use]
    pub const fn rspan_of(&self) -> u32 {
        #[cfg(feature = "box-model")]
        {
            let n = (self.spans >> 4) as u32;
            if n > 1 { n } else { 1 }
        }
        #[cfg(not(feature = "box-model"))]
        {
            1
        }
    }

    /// How many columns a grid gives this child (at least one).
    #[must_use]
    pub const fn span_of(&self) -> u32 {
        #[cfg(feature = "box-model")]
        {
            let n = (self.spans & 15) as u32;
            if n > 1 { n } else { 1 }
        }
        #[cfg(not(feature = "box-model"))]
        {
            1
        }
    }

    /// The size a fill starts from (0: none).
    #[must_use]
    pub const fn basis_of(&self) -> u32 {
        #[cfg(feature = "box-model")]
        {
            self.basis as u32
        }
        #[cfg(not(feature = "box-model"))]
        {
            0
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Why a node could not be added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildError {
    /// The tree has no free slot.
    Full,
    /// The parent handle is stale or was never valid.
    NoSuchParent,
    /// The parent is a label, a button or a spacer: only rows and columns have children.
    NotContainer,
    /// The tree already has a root.
    SecondRoot,
    /// An image whose bytes are not `width * height * 4`, or that is wider or taller than 65 535 pixels.
    BadImage,
}

/// Why an opt-in auto-fit grid could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoFitError {
    /// Its style is dense, lacks an unpadded fixed width, or can change that width.
    UnsupportedStyle,
    /// A single column's minimum exceeds the available fixed width.
    MinimumExceedsWidth,
    /// The normal grid builder refused the node.
    Build(BuildError),
}

/// Where a dialog that is not in the middle of the screen sits (see [`Tree::bottom_sheet`], [`Tree::side_sheet`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sheet {
    /// A dialog: in the middle.
    No,
    /// On the bottom edge, as wide as the screen.
    Bottom,
    /// On the left edge, as tall as the screen.
    Left,
    /// On the right edge, as tall as the screen.
    Right,
}

/// The width a paragraph or a wrapping row was last placed at, before it was placed at all. (Not 0: one squeezed until
/// nothing is left inside is placed at 0, and that is a width like any other.)
pub(crate) const NOT_PLACED: u32 = u32::MAX;

/// Accessible purpose and inline name of a stack; ordinary layout stacks remain unnamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StackRole {
    Ordinary,
    Hierarchy(SmallText),
    TabList(SmallText),
}

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Stack(Axis, StackRole),
    /// A stack that owns an exact direct label and target.
    LabelledStack {
        axis: Axis,
        label: Option<NodeId>,
        target: Option<NodeId>,
        error: Option<NodeId>,
        /// The last allocated inner width for an adaptive pair, or None for a fixed-axis stack.
        adaptive: Option<u32>,
    },
    /// A row that wraps: children go left to right and a child that does not fit starts the next line. `wrap_w` is the width
    /// it was last laid out at ([`NOT_PLACED`] until the first pass), which a line's breaks depend on.
    Flow {
        wrap_w: u32,
        /// 0 for a row that wraps; else a grid: this many equal columns, each row as tall as its tallest cell.
        cols: u8,
        /// Opt-in vertical flow (only active with a fixed height and no grid columns).
        column_wrap: bool,
        /// Reverse the cross axis of a wrapping flow, without reversing children.
        wrap_reverse: bool,
        /// The width of each of the first eight columns of a grid; all [`Track::EQUAL`] for equal columns.
        tracks: [Track; 8],
        /// The most lines a wrapping row shows (0: all; a grid ignores it): [`Tree::set_flow_lines`].
        max_lines: u8,
    },
    Label {
        text: SmallText,
        role: TextRole,
    },
    Button {
        text: SmallText,
        variant: ButtonVariant,
        /// 0 at rest, 1 fully hovered or pressed; moves over time in the animation pass.
        blend: Fx,
        /// An icon (a character of the icon font) before the text.
        icon: Option<Icon>,
        /// Whether the icon is filled in (see [`Icon::glyph_filled`]) rather than an outline.
        filled: bool,
    },
    Spacer,
    /// A place the host fills (a video, a camera, a native view): it takes room like a spacer and draws nothing. The
    /// number is the app's name for it (see `Tree::surface` and `LayerPlan`).
    Surface {
        id: u32,
    },
    /// A widget from outside this crate (see [`crate::Widget`]): the widget, what the view said and what it remembers.
    Custom {
        handle: crate::custom::Handle,
        props: [u32; crate::custom::PROPS_WORDS],
        state: [u32; crate::custom::STATE_WORDS],
    },
    /// Text that wraps to the width it is given, over as many lines as it needs.
    Paragraph {
        text: crate::paragraph::Para,
        role: TextRole,
        /// The width the text was last wrapped to, in pixels ([`NOT_PLACED`] before the first layout): what the layout measured
        /// with, and what it checks against the width the parent finally gives.
        wrap_w: u32,
        /// The most lines it shows (0: all); the last one ends in an ellipsis when there is more ([`Tree::set_max_lines`]).
        max_lines: u8,
    },
    Checkbox {
        text: SmallText,
        checked: bool,
    },
    Radio {
        text: SmallText,
        checked: bool,
    },
    ListItem {
        text: SmallText,
        selected: bool,
        /// An action row activates repeatedly without joining the selection group.
        action: bool,
        /// An icon before the text.
        icon: Option<Icon>,
        /// Hierarchy metadata, present only for a native tree row.
        hierarchy: Option<crate::hierarchy::RowMeta>,
    },
    /// One tab of a tab bar: the tabs that share a parent are one group with at most one selected, like list items.
    Tab {
        text: SmallText,
        selected: bool,
        /// An icon before the text.
        icon: Option<Icon>,
    },
    /// Progress in thousandths, 0 to 1000.
    Progress {
        permille: u16,
    },
    /// A bar of separate ticks lit to `permille`: a level that reads as a count (context used, signal, steps of a job).
    /// `count` ticks, or 0 for as many as fit at the theme's tick width.
    Segments {
        permille: u16,
        count: u8,
    },
    /// Pixel art that takes the theme's colours: `art` is one ASCII string per row, and each character is a pixel, `#` text colour,
    /// `o` the main action's colour, `i` `s` `w` `d` the four tones, `b` the strong border, any other character empty. It is drawn
    /// as large a whole number of times as fits its box.
    Sprite {
        art: &'static [&'static str],
    },
    /// A chart of up to [`CHART_MAX`] samples, each 0 to 255 of the chart's height: a line, bars, or an area under a line.
    Chart {
        data: [u8; CHART_MAX],
        len: u8,
        style: ChartStyle,
    },
    /// A picture of `w` x `h` pixels, RGBA, row by row, that lives for the whole program (flash on a chip, `include_bytes!` on a
    /// computer). `fit` says how it fills a box that is not its own size; it is always cut to the box.
    Image {
        rgba: &'static [u8],
        w: u16,
        h: u16,
        fit: fusuma_render::Fit,
        /// Where it sits in the box (the middle by default).
        at: fusuma_render::Anchor,
        /// Smoothed (bilinear) when it is scaled ([`Tree::set_image_smooth`]); pixel for pixel by default.
        smooth: bool,
    },
    /// A divider between two panes that the user drags: `permille` is where it is along its parent (a row: from the left; a
    /// column: from the top), and a drag or the arrow keys change it and send [`ActionKind::Changed`]. It does not move the panes
    /// itself: the app gives them `Length::Fill` weights from the value.
    Splitter {
        permille: u16,
    },
    /// A spinner: a quarter of a ring that goes round while something is happening (a load of unknown length). `phase` is
    /// where it is, in tenths of a degree; it stands still where the theme has no motion (an e-paper panel).
    Spinner {
        phase: u16,
    },
    /// A gauge: an arc that fills to `permille` thousandths, with `text` in the middle (a speed, a heart rate).
    Gauge {
        permille: u16,
        text: SmallText,
    },
    Switch {
        text: SmallText,
        on: bool,
    },
    /// A value from 0 to 1000 thousandths, dragged with the pointer or moved with the keys.
    Slider {
        permille: u16,
    },
    /// A single-line text field: `text` is at most [`crate::INPUT_CAP`] bytes; the cursor and the other end of the
    /// selection are byte offsets on character boundaries.
    TextInput {
        text: InputText,
        cursor: u8,
        anchor: u8,
        /// Shown, muted, while the field is empty (empty: none).
        placeholder: &'static str,
        /// 0 for a one-line field; else a text area that shows this many lines (Enter starts a new one).
        rows: u8,
    },
    /// A modal panel centred over the screen and drawn on top of everything: a column of its own, out of the flow of
    /// its parent. Closed until [`Tree::open_dialog`].
    Dialog {
        open: bool,
        /// What had the focus when it opened, to give it back on close.
        prev: Option<NodeId>,
        /// A menu: a popover that sits next to this widget, has no dimming layer and closes itself when something
        /// in it is pressed or the user presses outside. `None` for an ordinary dialog.
        popover: Option<Popover>,
        /// How far in it is, in thousandths: it fades and slides in while it opens and out while it closes (the
        /// animation pass moves it). A menu has no animation.
        shown: u16,
        /// Where it sits instead of the middle: a bottom sheet is as wide as the screen on its bottom edge, a side sheet as tall
        /// as the screen on its left or right edge.
        sheet: Sheet,
    },
    /// A message that shows for a while at the bottom of the screen, out of the flow, drawn over everything: it
    /// fades and slides in, stays, then fades out ([`Tree::show_toast`]).
    Toast {
        text: SmallText,
        phase: crate::toast::Phase,
        /// Milliseconds into the phase.
        t: u32,
        /// How long it stays once in, in milliseconds.
        hold: u32,
    },
    /// A column that shows a window onto content taller than itself: `offset` pixels scrolled, of
    /// `content` pixels of children.
    Scroll {
        /// Whether it runs along a row, scrolled sideways ([`Tree::scroll_x`]), and not along a column.
        x: bool,
        offset: i32,
        content: u32,
        /// How far the content is pulled past an end (negative above the top), by a drag or a bounce. 0 at rest.
        over: i32,
        /// Milliseconds since the content last moved, for the scrollbar that shows while it moves and then fades;
        /// [`BAR_HIDDEN`] once it has faded (and before the first move).
        bar: u16,
        /// What shows at rest to say there is more than fits ([`Tree::set_scroll_cue`]).
        cue: Cue,
        /// Which part of a child it rests on when it snaps ([`Tree::set_snap_align`]).
        snap: crate::scrollbar::SnapAlign,
        /// Whether it snaps only when a rest place is near (`proximity`) rather than always (`mandatory`), and how much room it
        /// keeps at each end of the window for snapping (CSS `scroll-padding`, in pixels).
        proximity: bool,
        snap_pad: u8,
    },
}

/// How a menu is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Popover {
    /// The widget the menu hangs from; `None` until it is opened.
    pub anchor: Option<NodeId>,
    /// Which side of the anchor it sits on (flipped to the other when it does not fit).
    pub side: crate::anchor::Side,
    /// How it lines up with the anchor along that side.
    pub align: crate::anchor::Align,
    /// A menu is modal (it takes the focus, closes on a press outside); a tooltip or a hover card is not.
    pub modal: bool,
}

impl Popover {
    /// A menu: below its widget, as wide as it, modal.
    pub(crate) const MENU: Self = Self {
        anchor: None,
        side: crate::anchor::Side::Below,
        align: crate::anchor::Align::Start,
        modal: true,
    };
}

/// [`Kind::Scroll`]'s `bar` when the scrollbar is not shown.
pub(crate) const BAR_HIDDEN: u16 = u16::MAX;

/// A press that may turn into a scroll: where it began and how far it has been dragged.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drag {
    pub scroll: NodeId,
    /// Where the press began.
    pub start: Point,
    pub offset0: i32,
    pub moving: bool,
    /// Where the finger would have the content, unclamped, in pixels.
    pub raw: i32,
    /// `raw` at the last frame, and the speed of the content in pixels a second, to start a fling with.
    pub last_raw: i32,
    pub vel: i32,
}

impl Kind {
    /// Whether the node is a scroll container that snaps only when a rest place is near.
    pub(crate) const fn proximity(&self) -> bool {
        matches!(
            self,
            Self::Scroll {
                proximity: true,
                ..
            }
        )
    }

    /// Whether the node is a scroll container that runs along a row.
    pub(crate) const fn scrolls_x(&self) -> bool {
        matches!(self, Self::Scroll { x: true, .. })
    }

    /// Whether the node sits outside the flow of its parent (a dialog, a menu, a toast): it takes no room there and is
    /// drawn on top of everything after the rest.
    pub(crate) const fn out_of_flow(&self) -> bool {
        matches!(self, Self::Dialog { .. } | Self::Toast { .. })
    }

    /// Whether the widget reacts to the pointer and the keyboard (it can be pressed and focused).
    pub(crate) fn pressable(&self) -> bool {
        match self {
            Self::Custom { handle, .. } => handle.interactive(),
            _ => matches!(
                self,
                Self::Button { .. }
                    | Self::Checkbox { .. }
                    | Self::Radio { .. }
                    | Self::ListItem { .. }
                    | Self::Tab { .. }
                    | Self::Switch { .. }
                    | Self::Slider { .. }
                    | Self::Splitter { .. }
                    | Self::TextInput { .. }
            ),
        }
    }

    pub(crate) const fn text(&self) -> Option<&SmallText> {
        match self {
            Self::Label { text, .. }
            | Self::Button { text, .. }
            | Self::Checkbox { text, .. }
            | Self::Radio { text, .. }
            | Self::Switch { text, .. }
            | Self::Tab { text, .. }
            | Self::Gauge { text, .. }
            | Self::ListItem { text, .. } => Some(text),
            _ => None,
        }
    }

    pub(crate) const fn text_mut(&mut self) -> Option<&mut SmallText> {
        match self {
            Self::Label { text, .. }
            | Self::Button { text, .. }
            | Self::Checkbox { text, .. }
            | Self::Radio { text, .. }
            | Self::Switch { text, .. }
            | Self::Tab { text, .. }
            | Self::Gauge { text, .. }
            | Self::ListItem { text, .. } => Some(text),
            _ => None,
        }
    }

    /// The on/off state of a checkbox, a radio button or a list item.
    pub(crate) const fn flag_mut(&mut self) -> Option<&mut bool> {
        match self {
            Self::Checkbox { checked, .. } | Self::Radio { checked, .. } => Some(checked),
            Self::Switch { on, .. } => Some(on),
            Self::ListItem {
                selected,
                action: false,
                ..
            }
            | Self::Tab { selected, .. } => Some(selected),
            _ => None,
        }
    }
}

/// Which passes have work, as a small bit set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Flags(u8);

impl Flags {
    pub(crate) const LAYOUT: u8 = 1;
    pub(crate) const PAINT: u8 = 2;
    pub(crate) const ANIM: u8 = 4;
    /// Only the placing of children is stale (a scroll moved, a node slid), not any size: no measuring is needed.
    pub(crate) const PLACE: u8 = 8;
    /// Set for the length of one placing: the node came out the size it was and nothing under it changed, so it was moved
    /// as it was (see `Tree::put_child`) and its children are not placed again.
    pub(crate) const KEPT: u8 = 16;

    pub(crate) const fn has(self, f: u8) -> bool {
        self.0 & f != 0
    }

    pub(crate) fn insert(&mut self, f: u8) {
        self.0 |= f;
    }

    pub(crate) fn remove(&mut self, f: u8) {
        self.0 &= !f;
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    /// Alive, hidden, disabled by itself and under the pointer, one bit each in the low nibble (see `Node::alive`), and in the high nibble which kind of a run-time screen the node was made from (`Tree::set_shape`): a byte, so the node keeps its size.
    pub(crate) bits: u8,
    pub(crate) generation: u16,
    pub(crate) kind: Kind,
    pub(crate) style: Style,
    pub(crate) parent: Option<u16>,
    pub(crate) first: Option<u16>,
    pub(crate) last: Option<u16>,
    pub(crate) next: Option<u16>,
    pub(crate) prev: Option<u16>,
    /// The size the node wants, from the layout pass.
    pub(crate) size: Size,
    /// Where the node is, in tree coordinates, from the layout pass.
    pub(crate) rect: Rect,
    /// Passes this node asked for.
    pub(crate) own: Flags,
    /// Passes this node or one of its descendants asked for.
    pub(crate) sub: Flags,
    pub(crate) active: bool,
    /// Disabled itself or through an ancestor.
    pub(crate) disabled_eff: bool,
    /// Which gestures the node listens for (see `gesture`).
    pub(crate) gestures: u8,
    /// How far the node is moved from where its parent puts it, in pixels (a slide in progress, see `transition`).
    pub(crate) shift: (i16, i16),
    /// Alive but not on the screen: no room in its parent, no drawing, no focus, no presses (see `Tree::set_hidden`).
    /// What a keyed list calls this row, so a rebuilt list finds it again (see `Tree::set_key`).
    pub(crate) key: u32,
    /// What a memoised subtree was last made from (see `Tree::set_memo`).
    pub(crate) memo: u32,
    /// Which branch of a view with variants this node was built from (see `Tree::set_branch`); 0 for none.
    pub(crate) branch: u16,
    /// Which optional part of its parent's children this node is (see `Tree::set_part`); 0 for a part that is always there.
    pub(crate) part: u8,
    /// The style class a design system's hooks map to a look (see `Theme::button_in`); 0 is the default.
    pub(crate) class: u8,
    /// How far down from the top of the node the first line of text sits, from the measure pass (see `CrossAlign::Baseline`).
    #[cfg(feature = "box-model")]
    pub(crate) baseline: u16,
}

impl Node {
    const EMPTY: Self = Self {
        bits: 0,
        generation: 0,
        kind: Kind::Spacer,
        style: Style::DEFAULT,
        parent: None,
        first: None,
        last: None,
        next: None,
        prev: None,
        size: Size { w: 0, h: 0 },
        rect: Rect {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        },
        own: Flags(0),
        sub: Flags(0),
        active: false,
        disabled_eff: false,
        gestures: 0,
        shift: (0, 0),
        key: 0,
        memo: 0,
        branch: 0,
        part: 0,
        class: 0,
        #[cfg(feature = "box-model")]
        baseline: 0,
    };

    pub(crate) const ALIVE: u8 = 1;
    pub(crate) const HIDDEN: u8 = 2;
    pub(crate) const DISABLED: u8 = 4;
    pub(crate) const HOVERED: u8 = 8;

    /// The node is in use (not a free slot).
    pub(crate) const fn alive(&self) -> bool {
        self.bits & Self::ALIVE != 0
    }

    /// Alive but not on the screen (see `Tree::set_hidden`).
    pub(crate) const fn hidden(&self) -> bool {
        self.bits & Self::HIDDEN != 0
    }

    /// The pointer is over the node.
    pub(crate) const fn hovered(&self) -> bool {
        self.bits & Self::HOVERED != 0
    }

    /// Disabled by itself (`disabled_eff` also counts an ancestor).
    pub(crate) const fn disabled(&self) -> bool {
        self.bits & Self::DISABLED != 0
    }

    pub(crate) fn set_bit(&mut self, bit: u8, on: bool) {
        if on {
            self.bits |= bit;
        } else {
            self.bits &= !bit;
        }
    }

    /// How far down from its top the first line of text sits, for lining up by baseline (the bottom edge when it has none).
    pub(crate) const fn base(&self) -> u32 {
        #[cfg(feature = "box-model")]
        {
            self.baseline as u32
        }
        #[cfg(not(feature = "box-model"))]
        {
            self.size.h
        }
    }

    /// Whether the parent leaves this node out of its flow: a dialog or toast (placed on their own) or a hidden node.
    pub(crate) const fn skipped(&self) -> bool {
        self.hidden() || self.kind.out_of_flow() || self.style.pinned()
    }
}

/// What a widget reports to the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    /// A button was pressed and released on itself (or activated from the keyboard).
    Clicked,
    /// The text of a text field was changed by the user (typing, deleting, pasting, an input method). Read it
    /// with [`Tree::text`]. Not sent for [`Tree::set_text`].
    TextChanged,
    /// The user asked to close the open dialog: pressed outside it, or pressed Cancel (Escape). The app decides whether
    /// to [`close_dialog`](Tree::close_dialog); nothing closes by itself.
    Dismissed,
    /// A checkbox or a switch was switched by the user; carries the new state.
    Toggled(bool),
    /// A slider was moved by the user; carries the new value in thousandths. Not sent for changes made
    /// with [`Tree::set_slider`].
    Changed(u16),
    /// A radio button or a list item was chosen by the user. It is not sent when the one already
    /// chosen is activated again, nor for changes made with [`Tree::set_checked`].
    Selected,
    /// A press stayed where it was for the long-press time on a widget that asked for it
    /// ([`Tree::set_long_press`]). The press is then over: its release is not a click.
    LongPressed,
    /// A node finished sliding out ([`Tree::slide_out`]): it is off its place now, and the app can remove it.
    Exited,
    /// A press travelled far enough along one axis on a widget that asked for it ([`Tree::set_swipe`]). The press is
    /// then over: its release is not a click, and a scroll container under it stops following the finger.
    Swiped(crate::gesture::SwipeDir),
    /// A press on a draggable node ([`Tree::set_draggable`]) travelled far enough to pick it up. The press is then the drag's: its
    /// release is not a click.
    DragStarted,
    /// A drag was let go over a drop target ([`Tree::set_drop_target`]): the action's source is the dragged node, this is the
    /// target. The app moves the data.
    Dropped(NodeId),
    /// A drag ended without a drop: it was let go over nothing that takes it, Escape was pressed, or the pointer left.
    DragCancelled,
    /// A press on a splitter ended (the finger or the button was let go), or an arrow key moved it: the bar has stopped being
    /// moved by hand. An app that lets the bar go on a spring (a navigation pane) starts it here.
    Released,
}

/// Something that happened in the tree, for the application to handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    /// The widget it came from.
    pub source: NodeId,
    /// What happened.
    pub kind: ActionKind,
}

const ACTION_QUEUE: usize = 8;

/// A retained widget tree of at most `N` nodes.
///
/// Nodes keep their state (text, hover, pressed, animation) between frames, and the application
/// changes them through methods that mark what needs redoing. The passes that follow are
/// [`pointer`](Self::pointer) (events), [`update`](Self::update) (state and layout),
/// [`advance`](Self::advance) (animation) and [`paint`](Self::paint).
#[derive(Clone, Debug)]
pub struct Tree<const N: usize> {
    pub(crate) nodes: Slots<N>,
    /// How many nodes were asked for when every one of the `N` was in use.
    pub(crate) refused: u32,
    /// What a spinner has turned that is less than a tenth of a degree, in tenths of that (so a frame of 8 ms is not 28 tenths
    /// but 28.8: dropped fractions would make it slow and its speed from frame to frame uneven).
    pub(crate) spin_rest: u8,
    /// Every slot before this one is in use: where the search for a free slot starts, so building many nodes is not quadratic.
    pub(crate) free_from: usize,
    pub(crate) root: Option<u16>,
    /// Optional host-selected scene behind the page.
    pub(crate) backdrop: crate::Backdrop,
    /// The last place the pointer was, if it is over the tree.
    pub(crate) pointer: Option<Point>,
    /// The widget that gets the release of a press.
    pub(crate) captured: Option<NodeId>,
    /// The hierarchy disclosure slot that received the current pointer press, if any.
    pub(crate) hierarchy_pressed: Option<NodeId>,
    /// A press inside a scroll container, which becomes a scroll when dragged far enough.
    pub(crate) drag: Option<Drag>,
    /// What a scroll container is doing after a finger let go: a fling, or a bounce back from an end.
    pub(crate) motion: Option<crate::scrollphys::Motion>,
    /// A press stopped a moving scroll: the lift after it is not a click.
    pub(crate) caught: bool,
    /// A focus request to apply after disabled state has been updated.
    pub(crate) pending_focus: Option<NodeId>,
    /// A widget to scroll into view at the next layout.
    pub(crate) pending_reveal: Option<NodeId>,
    /// Changes on each focus acquisition to reject native edits from an earlier focus session.
    pub(crate) editor_epoch: u64,
    /// Never wraps; exhaustion permanently refuses guarded editor snapshots.
    pub(crate) editor_generation: Option<u64>,
    /// Where the next character of the focused text field will appear, as of the last layout.
    pub(crate) caret: Option<Rect>,
    /// What an input method is composing, shown at the cursor of the focused text field.
    pub(crate) preedit: InputText,
    /// Marked active and fixed offsets (bounded by INPUT_CAP).
    pub(crate) preedit_selection: (u8, u8),
    /// Bounded last-layout marked selection rectangles and completeness flag.
    pub(crate) preedit_rects: [Rect; 4],
    pub(crate) preedit_rect_count: Option<u8>,
    /// A press on a text field, to put its cursor at the next layout (which has a renderer to measure with).
    pub(crate) pending_click: Option<(NodeId, i32, crate::textedit::Click)>,
    /// The y of that press, for a text area (which line it landed on).
    pub(crate) pending_y: i32,
    /// Right-to-left layout: rows, wrapping rows and grids start at the right.
    pub(crate) rtl: bool,
    /// The popovers that open when their anchor is hovered (see `anchor`).
    pub(crate) hovers: [Option<crate::anchor::HoverLink>; crate::anchor::MAX_HOVERS],
    /// Where the children of dense grids go (see `dense`).
    #[cfg(all(feature = "alloc", feature = "box-model"))]
    pub(crate) dense: crate::dense::Table,
    /// Set while only what changed is placed: a child of a subtree that was placed again that did not change is moved, not
    /// placed again (see `Tree::put_child`).
    pub(crate) reuse: bool,
    /// The edits of the text fields that can be undone and redone.
    pub(crate) history: crate::textedit::History,
    /// Milliseconds the animation clock has run, to tell a double click from two clicks.
    pub(crate) clock: u32,
    /// The last press on a field: which, where and when, to see a double click.
    pub(crate) last_press: Option<(NodeId, i32, u32)>,
    /// How far the shadow of a floating panel reaches past it, from the theme last laid out with: what a toast's damage adds.
    pub(crate) shadow_reach: u32,
    /// The current design's minimum interactive target, outside the paint rectangle.
    pub(crate) hit_min: u32,
    /// The last layout's card policy, not the resolved levels; nodes retain the requested levels.
    pub(crate) flat_cards: bool,
    /// The drag in progress (see `dnd`).
    pub(crate) dragging: Option<crate::dnd::DragState>,
    /// The press that may become a long press or a swipe.
    pub(crate) track: Option<crate::gesture::Track>,
    /// The slides in progress (see `transition`).
    pub(crate) moves: [Option<crate::transition::Slide>; crate::transition::MAX_SLIDES],
    /// The nodes on a spring (see `springs`).
    pub(crate) springs: [Option<crate::springs::NodeSpring>; crate::springs::MAX_SPRINGS],
    /// A layout animation waiting for the next layout (see `Tree::flip_arm`).
    pub(crate) flip_pending: Option<(crate::springs::Flip, fusuma_anim::SpringConfig)>,
    /// The nodes that fade (see `fade`).
    pub(crate) fades: [Option<crate::fade::NodeFade>; crate::fade::MAX_FADES],
    /// The bursts of effect on items just chosen, and the effect the theme last seen asks for (`Decor::select_fx`).
    pub(crate) bursts: [Option<crate::select_fx::Burst>; crate::select_fx::MAX_BURSTS],
    pub(crate) select_fx: crate::select_fx::SelectFx,
    /// Containers that chose the effect for what is chosen inside them.
    pub(crate) says: [Option<(NodeId, crate::select_fx::SelectFx)>; crate::select_fx::MAX_SAYS],
    /// The virtual lists (see `virtual_list`).
    pub(crate) virts: [Option<crate::virtual_list::Virt>; crate::virtual_list::MAX_LISTS],
    /// The names the app gave to nodes (see `ids`).
    pub(crate) names: crate::ids::Names<N>,
    pub(crate) hovered: Option<NodeId>,
    /// The widget the keyboard acts on.
    pub(crate) focus: Option<NodeId>,
    /// Whether to draw the focus ring: after a key, not after a touch or a click.
    pub(crate) focus_visible: bool,
    pub(crate) bounds: Option<Rect>,
    pub(crate) disabled_dirty: bool,
    /// Measure every node again at the next layout, not only the ones that changed (a theme or font change).
    pub(crate) measure_all: bool,
    /// How many dialogs and toasts are alive: they are placed on their own, so layout looks for them only when there are some.
    pub(crate) overlays: u16,
    /// How many paragraphs and flows are alive: their width settles after placing, so layout looks at them only when there are some.
    pub(crate) wrapped: u16,
    /// How many scroll containers there are: with none, no rectangle is cut to a viewport.
    pub(crate) scrolls: u16,
    /// The area that needs painting again: everything that changed, as one bounding rectangle.
    pub(crate) damage: Option<Rect>,
    /// Expanded label coverage from the last successful hosted frame and the current attempt.
    /// The full generation is retained so slot reuse cannot associate ink with another label.
    #[cfg(feature = "alloc")]
    pub(crate) label_ink_painted: alloc::vec::Vec<(NodeId, Rect)>,
    #[cfg(feature = "alloc")]
    pub(crate) label_ink_candidate: alloc::vec::Vec<(NodeId, Rect)>,
    #[cfg(feature = "alloc")]
    pub(crate) label_ink_active: bool,
    /// The same damage as a few separate rectangles (see `pieces`), so a frame can skip what lies between them.
    pub(crate) pieces: crate::pieces::Pieces,
    /// The rectangles the last frame drew, cut to the screen.
    pub(crate) drawn: crate::pieces::Pieces,
    /// Whether a host fills the surfaces and then calls `paint_over` and `paint_overlays`: the children of a surface are then left out of the
    /// normal pass and drawn over what the host put there. Off (the default) they are drawn in tree order like any others.
    pub(crate) host_surfaces: bool,
    /// What really changed in the last frame, cut to the screen: the rectangle a renderer that draws everything each
    /// frame (the GPU) needs to read back and show, though it drew it all.
    pub(crate) changed: Option<Rect>,
    /// The part of the damage that is a change and not the move of a scroll (see `scrollshift`).
    pub(crate) rest: Option<Rect>,
    /// A scroll container whose pixels are moved instead of redrawn.
    pub(crate) shift: Option<crate::scrollshift::ShiftState>,
    /// Whether the layout has run since the shift began: damage after that is in the positions the rows will be drawn.
    pub(crate) shift_laid: bool,
    /// Whether some scrollbar is showing or fading, so the animation pass looks for them.
    pub(crate) bars_awake: bool,
    actions: [Option<Action>; ACTION_QUEUE],
    action_head: usize,
    action_len: usize,
    pub(crate) dropped_actions: u32,
}

impl<const N: usize> Default for Tree<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Where the nodes are: an array of `N`, or with `alloc` a vector that starts at `N` and grows.
#[cfg(not(feature = "alloc"))]
pub(crate) type Slots<const N: usize> = [Node; N];
/// Where the nodes are: an array of `N`, or with `alloc` a vector that starts at `N` and grows.
#[cfg(feature = "alloc")]
pub(crate) type Slots<const N: usize> = alloc::vec::Vec<Node>;

impl<const N: usize> Tree<N> {
    /// Resolves a node's requested elevation using the policy of the last layout.
    pub(crate) fn effective_style(&self, n: &Node) -> Style {
        n.style.resolved_elevation(
            self.flat_cards,
            matches!(n.kind, Kind::Dialog { .. } | Kind::Toast { .. }),
        )
    }

    #[cfg(not(feature = "alloc"))]
    fn slots() -> Slots<N> {
        [Node::EMPTY; N]
    }

    #[cfg(feature = "alloc")]
    fn slots() -> Slots<N> {
        let mut v = alloc::vec::Vec::with_capacity(N);
        v.resize_with(N, || Node::EMPTY);
        v
    }

    /// Room for more nodes when every slot is in use: the number of the first new slot, or `None` when the tree
    /// cannot grow (no `alloc`, or 65 535 nodes already).
    #[cfg(feature = "alloc")]
    fn grow(&mut self) -> Option<usize> {
        let old = self.nodes.len();
        let max = usize::from(u16::MAX);
        if old >= max {
            return None;
        }
        let new = (old * 2).max(16).min(max);
        self.nodes.resize_with(new, || Node::EMPTY);
        Some(old)
    }

    #[cfg(not(feature = "alloc"))]
    #[allow(clippy::unused_self)]
    const fn grow(&mut self) -> Option<usize> {
        None
    }

    /// How many nodes were asked for when the tree was full: each is a widget missing from the page. Never reset.
    #[must_use]
    pub const fn refused(&self) -> u32 {
        self.refused
    }

    /// An empty tree.
    #[must_use]
    pub fn new() -> Self {
        const { assert!(N <= u16::MAX as usize, "a tree holds at most 65535 nodes") };
        Self {
            nodes: Self::slots(),
            refused: 0,
            spin_rest: 0,
            free_from: 0,
            root: None,
            backdrop: crate::Backdrop::None,
            pointer: None,
            captured: None,
            hierarchy_pressed: None,
            drag: None,
            motion: None,
            caught: false,
            pending_focus: None,
            pending_reveal: None,
            editor_epoch: 0,
            editor_generation: Some(0),
            caret: None,
            preedit: InputText::EMPTY,
            preedit_selection: (0, 0),
            preedit_rects: [Rect::new(0, 0, 0, 0); 4],
            preedit_rect_count: None,
            pending_click: None,
            pending_y: 0,
            dragging: None,
            shadow_reach: 0,
            hit_min: 0,
            flat_cards: false,
            rtl: false,
            hovers: [None; crate::anchor::MAX_HOVERS],
            #[cfg(all(feature = "alloc", feature = "box-model"))]
            dense: crate::dense::Table::new(),
            reuse: false,
            history: crate::textedit::History::new(),
            clock: 0,
            last_press: None,
            track: None,
            moves: [None; crate::transition::MAX_SLIDES],
            springs: [None; crate::springs::MAX_SPRINGS],
            fades: [None; crate::fade::MAX_FADES],
            bursts: [None; crate::select_fx::MAX_BURSTS],
            select_fx: crate::select_fx::SelectFx::None,
            says: [None; crate::select_fx::MAX_SAYS],
            flip_pending: None,
            virts: [None; crate::virtual_list::MAX_LISTS],
            names: crate::ids::Names::new(),
            hovered: None,
            focus: None,
            focus_visible: false,
            bounds: None,
            disabled_dirty: false,
            measure_all: false,
            overlays: 0,
            wrapped: 0,
            scrolls: 0,
            damage: None,
            #[cfg(feature = "alloc")]
            label_ink_painted: alloc::vec::Vec::new(),
            #[cfg(feature = "alloc")]
            label_ink_candidate: alloc::vec::Vec::new(),
            #[cfg(feature = "alloc")]
            label_ink_active: false,
            pieces: crate::pieces::Pieces::new(),
            drawn: crate::pieces::Pieces::new(),
            changed: None,
            host_surfaces: false,
            rest: None,
            shift: None,
            shift_laid: false,
            bars_awake: false,
            actions: [None; ACTION_QUEUE],
            action_head: 0,
            action_len: 0,
            dropped_actions: 0,
        }
    }

    /// Removes every node.
    pub fn clear(&mut self) {
        // Every handle to a node of the old tree goes stale for good: a new node in the same slot has a new generation, so
        // an old handle (in a message table, say) can never name it by accident.
        let mut generations = [0u16; N];
        for (g, n) in generations.iter_mut().zip(&self.nodes) {
            *g = n.generation.wrapping_add(1);
        }
        // Clearing must not reset editor revisions and resurrect a prior guard.
        let editor_generation = self.editor_generation.and_then(|n| n.checked_add(1));
        #[cfg(feature = "alloc")]
        let old_damage = self.damage;
        #[cfg(feature = "alloc")]
        let old_ink = core::mem::take(&mut self.label_ink_painted);
        #[cfg(feature = "alloc")]
        let attempted_ink = core::mem::take(&mut self.label_ink_candidate);
        *self = Self::new();
        self.editor_generation = editor_generation;
        #[cfg(feature = "alloc")]
        {
            self.label_ink_painted = old_ink;
            self.label_ink_candidate = attempted_ink;
            if !self.label_ink_painted.is_empty() || !self.label_ink_candidate.is_empty() {
                if let Some(rect) = old_damage {
                    self.add_damage(rect);
                }
                self.retire_label_ink();
            }
        }
        for (g, n) in generations.iter().zip(&mut self.nodes) {
            n.generation = *g;
        }
    }

    /// The index of `id` if it still names a node.
    pub(crate) fn slot(&self, id: NodeId) -> Option<usize> {
        let i = usize::from(id.index);
        let n = self.nodes.get(i)?;
        (n.alive() && n.generation == id.generation).then_some(i)
    }

    pub(crate) fn id_of(&self, i: usize) -> NodeId {
        NodeId {
            index: i as u16,
            generation: self.nodes[i].generation,
        }
    }

    /// The root, if there is one.
    #[must_use]
    pub fn root(&self) -> Option<NodeId> {
        self.root.map(|i| self.id_of(usize::from(i)))
    }

    /// How many nodes there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.iter().filter(|n| n.alive()).count()
    }

    /// Whether the tree has no nodes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    /// Marks that a pass has work for node `i`, and for every ancestor, so a pass can tell from the
    /// root whether anything below needs it.
    /// Like [`request`](Self::request) for a paint, but only `part` of the node needs redrawing (a slider thumb that
    /// moved a little): the damage is that part, cut to the scroll windows the node is in.
    pub(crate) fn request_part(&mut self, i: usize, flag: u8, part: Rect) {
        let part = self.clip_to_viewports(i, part.intersect(&self.nodes[i].rect));
        self.add_damage(part);
        self.nodes[i].own.insert(flag);
        let mut cur = Some(i);
        while let Some(c) = cur {
            self.nodes[c].sub.insert(flag);
            cur = self.nodes[c].parent.map(usize::from);
        }
    }

    /// Invalidate all earlier editor snapshots, including after an ABA change.
    pub(crate) fn invalidate_editor(&mut self) {
        self.editor_generation = self.editor_generation.and_then(|n| n.checked_add(1));
    }

    pub(crate) fn request(&mut self, i: usize, flag: u8) {
        if flag & Flags::PAINT != 0 {
            let rect = self.visible_rect(i);
            self.add_damage(rect);
        }
        self.nodes[i].own.insert(flag);
        let mut cur = Some(i);
        while let Some(c) = cur {
            self.nodes[c].sub.insert(flag);
            cur = self.nodes[c].parent.map(usize::from);
        }
    }

    /// The part of node `i` that can be seen: its rectangle cut to the viewports of the scroll containers
    /// it is in.
    pub(crate) fn visible_rect(&self, i: usize) -> Rect {
        self.clip_to_viewports(i, self.nodes[i].rect)
    }

    /// `rect` cut to the viewports of the scroll containers above node `i`.
    pub(crate) fn clip_to_viewports(&self, i: usize, mut rect: Rect) -> Rect {
        if self.scrolls == 0 {
            return rect;
        }
        let mut cur = self.nodes[i].parent.map(usize::from);
        while let Some(p) = cur {
            if matches!(self.nodes[p].kind, Kind::Scroll { .. }) {
                rect = rect.intersect(&self.nodes[p].rect);
            }
            cur = self.nodes[p].parent.map(usize::from);
        }
        rect
    }

    /// Adds `rect` to the area that needs painting.
    pub(crate) fn add_damage(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        // A change that reaches into a shifting window means its moved pixels cannot be trusted: redraw all of it.
        let hits = self
            .shift
            .and_then(|s| self.slot(s.scroll))
            .is_some_and(|i| {
                let o = self.nodes[i].rect.intersect(&rect);
                o.w > 0 && o.h > 0
            });
        if hits && !self.shift_laid {
            self.cancel_shift();
        }
        // A layout that moves everything puts most rects inside what is already damaged (the pieces and the part that needs drawing),
        // and then adding them changes nothing.
        let in_rest = self.rest.is_some_and(|r| {
            r.x <= rect.x
                && r.y <= rect.y
                && r.right() >= rect.right()
                && r.bottom() >= rect.bottom()
        });
        if in_rest && self.pieces.covers(&rect) {
            return;
        }
        self.damage = Some(self.damage.map_or(rect, |d| d.union(&rect)));
        self.pieces.add(rect);
        self.rest = Some(self.rest.map_or(rect, |d| d.union(&rect)));
    }

    /// Damage that the screen has to be sent but that needs no drawing: pixels that were moved.
    pub(crate) fn add_present_damage(&mut self, rect: Rect) {
        if !rect.is_empty() {
            self.damage = Some(self.damage.map_or(rect, |d| d.union(&rect)));
            self.pieces.add(rect);
        }
    }

    /// Moves a node to `rect`; if that changes where it is, both the old and the new place need
    /// painting again.
    pub(crate) fn set_rect(&mut self, i: usize, rect: Rect) {
        let old = self.nodes[i].rect;
        if old != rect {
            let (old_seen, new_seen) = (
                self.clip_to_viewports(i, old),
                self.clip_to_viewports(i, rect),
            );
            // Rows moved by a scroll are not changes: the shift accounts for them.
            if !self.in_shift(i) {
                self.add_damage(old_seen);
                self.add_damage(new_seen);
            }
            self.nodes[i].rect = rect;
            // Where a node is is no longer where its children were put by the move that kept them.
            self.nodes[i].own.remove(Flags::KEPT);
        }
    }

    /// Keeps the counts of the kinds layout looks for ([`overlays`](Self::overlays), [`wrapped`](Self::wrapped)).
    fn count_kind(&mut self, kind: &Kind, added: bool) {
        let count = match kind {
            Kind::Dialog { .. } | Kind::Toast { .. } => &mut self.overlays,
            Kind::Paragraph { .. }
            | Kind::Flow { .. }
            | Kind::LabelledStack {
                adaptive: Some(_), ..
            } => &mut self.wrapped,
            Kind::Scroll { .. } => &mut self.scrolls,
            _ => return,
        };
        *count = if added {
            count.saturating_add(1)
        } else {
            count.saturating_sub(1)
        };
    }

    /// Takes `flag` off every node, looking only where it was asked for: a request marks the node and every ancestor, so a
    /// subtree whose root does not carry it holds none. Cost follows what was changed, not the size of the tree.
    pub(crate) fn clear_requests(&mut self, flag: u8) {
        let Some(root) = self.root.map(usize::from) else {
            return;
        };
        let mut cur = Some(root);
        while let Some(i) = cur {
            if self.nodes[i].sub.has(flag) {
                self.nodes[i].own.remove(flag);
                self.nodes[i].sub.remove(flag);
                cur = self.preorder_next(i, root);
            } else {
                cur = self.after_subtree(i, root);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn clear_flag(&mut self, flag: u8) {
        for n in &mut self.nodes {
            n.own.remove(flag);
            n.sub.remove(flag);
        }
    }

    /// Adds a node under `parent` (or as the root when `parent` is `None`).
    pub(crate) fn add(
        &mut self,
        parent: Option<NodeId>,
        kind: Kind,
        style: Style,
    ) -> Result<NodeId, BuildError> {
        let parent_slot = match parent {
            None => {
                if self.root.is_some() {
                    return Err(BuildError::SecondRoot);
                }
                None
            }
            Some(p) => {
                let i = self.slot(p).ok_or(BuildError::NoSuchParent)?;
                if !matches!(
                    self.nodes[i].kind,
                    Kind::Stack(_, _)
                        | Kind::LabelledStack { .. }
                        | Kind::Flow { .. }
                        | Kind::Scroll { .. }
                        | Kind::Dialog { .. }
                        | Kind::Surface { .. }
                ) {
                    return Err(BuildError::NotContainer);
                }
                Some(i)
            }
        };
        let from = self.free_from.min(self.nodes.len());
        let free = match self.nodes[from..].iter().position(|n| !n.alive()) {
            Some(free) => {
                self.free_from = from + free + 1;
                from + free
            }
            None => match self.grow() {
                Some(free) => {
                    self.free_from = free + 1;
                    free
                }
                None => {
                    self.refused = self.refused.saturating_add(1);
                    return Err(BuildError::Full);
                }
            },
        };
        let generation = self.nodes[free].generation;
        let prev = parent_slot.and_then(|p| self.nodes[p].last);
        self.count_kind(&kind, true);
        self.nodes[free] = Node {
            bits: Node::ALIVE,
            generation,
            kind,
            style,
            parent: parent_slot.map(|p| p as u16),
            prev,
            disabled_eff: parent_slot.is_some_and(|p| self.nodes[p].disabled_eff),
            ..Node::EMPTY
        };
        if let Some(p) = parent_slot {
            match prev {
                Some(l) => self.nodes[usize::from(l)].next = Some(free as u16),
                None => self.nodes[p].first = Some(free as u16),
            }
            self.nodes[p].last = Some(free as u16);
        } else {
            self.root = Some(free as u16);
        }
        self.request(free, Flags::LAYOUT | Flags::PAINT);
        Ok(self.id_of(free))
    }

    /// Sets the reading direction: `true` lays rows, wrapping rows and grids out from the right (the first child is the
    /// rightmost, a column's children keep their order). The page is laid out again. This mirrors the **layout**: the text itself
    /// is drawn by the renderer left to right (shaping and reordering of right-to-left scripts is not done here), and the slider
    /// and splitter keys keep their meaning.
    pub fn set_rtl(&mut self, rtl: bool) {
        if self.rtl != rtl {
            self.rtl = rtl;
            self.measure_all = true;
            if let Some(root) = self.root.map(usize::from) {
                self.request(root, Flags::LAYOUT | Flags::PAINT);
                let r = self.nodes[root].rect;
                self.add_damage(r);
            }
        }
    }

    /// Whether the layout is right to left.
    #[must_use]
    pub const fn is_rtl(&self) -> bool {
        self.rtl
    }

    /// Adds a column.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn column(&mut self, parent: Option<NodeId>, style: Style) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Stack(Axis::Column, StackRole::Ordinary),
            style,
        )
    }

    /// Adds a row.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn row(&mut self, parent: Option<NodeId>, style: Style) -> Result<NodeId, BuildError> {
        self.add(parent, Kind::Stack(Axis::Row, StackRole::Ordinary), style)
    }

    /// Adds a row that wraps onto more lines when its children do not fit its width: `gap` is between children and between
    /// lines. Give it `Length::Fill(1)` (or a fixed width) so there is a width to wrap at; else it wraps at what is left of the
    /// parent's.
    ///
    /// In a row, a wrapping row gives way when the children of that row do not fit (`shrink` 1 unless the style says more, as
    /// a flex item does in CSS, and as Compose and SwiftUI do): it wraps at the room it has and does not stand past its
    /// parent. To let it stand as wide as its children ask, give it [`Intrinsic::MaxContent`]. In a column nothing is
    /// changed: there `shrink` would take from its height.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn flow(&mut self, parent: Option<NodeId>, style: Style) -> Result<NodeId, BuildError> {
        #[cfg(feature = "box-model")]
        let style = {
            let in_row = parent.and_then(|p| self.slot(p)).is_some_and(|p| {
                matches!(
                    self.nodes[p].kind,
                    Kind::Stack(Axis::Row, _)
                        | Kind::LabelledStack {
                            axis: Axis::Row,
                            ..
                        }
                )
            });
            let gives_way =
                in_row && style.shrink_of() == 0 && style.wrapping() != Intrinsic::MaxContent;
            if gives_way { style.shrink(1) } else { style }
        };
        self.add(
            parent,
            Kind::Flow {
                wrap_w: NOT_PLACED,
                cols: 0,
                column_wrap: false,
                wrap_reverse: false,
                tracks: [Track::EQUAL; 8],
                max_lines: 0,
            },
            style,
        )
    }

    /// Adds a wrapping column. Children run top to bottom, then form another
    /// column at a fixed height or an intrinsic height with a finite `max_size`
    /// (`box-model`). Unresolved heights fall back to a row flow.
    /// Use [`set_wrap_reverse`](Self::set_wrap_reverse)
    /// to place columns from the opposite cross edge without changing child order.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn column_flow(
        &mut self,
        parent: Option<NodeId>,
        style: Style,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Flow {
                wrap_w: NOT_PLACED,
                cols: 0,
                column_wrap: true,
                wrap_reverse: false,
                tracks: [Track::EQUAL; 8],
                max_lines: 0,
            },
            style,
        )
    }

    /// Adds a grid: `cols` columns of equal width (the width of the grid shared out), each row as tall as its tallest cell; `gap` is
    /// between cells and between rows. Cells keep their own height unless the grid aligns with [`CrossAlign::Stretch`]. Give it
    /// `Length::Fill(1)` or a fixed width; else the columns are as wide as the widest cell. Up to 255 columns are supported
    /// (0 means 1). A child's row span is treated as one if its column span extends into zero-based column 16 or later;
    /// explicit heights can still overflow a row. Dense packing is limited to sixteen columns;
    /// the toolkit's per-child column span remains limited to fifteen.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn grid(
        &mut self,
        parent: Option<NodeId>,
        cols: u8,
        style: Style,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Flow {
                wrap_w: NOT_PLACED,
                cols: cols.max(1),
                column_wrap: false,
                wrap_reverse: false,
                tracks: [Track::EQUAL; 8],
                max_lines: 0,
            },
            style,
        )
    }

    /// Adds an opt-in snapshot grid of equal flexible columns, collapsing empty columns.
    ///
    /// `items` must be the number of ordinary, visible, auto-placed single-cell
    /// children that will be added. The style must have a fixed width, no padding,
    /// and no width-changing box constraints. The caller must rebuild the grid if
    /// that width, its gap, or its children change, and must ensure its parent
    /// leaves the fixed width intact. Spans, pins, dense packing, and explicit
    /// placement are outside this snapshot's contract. This is not a dynamic CSS
    /// repeat implementation. `min == 0` uses Tsubo's documented zero-minimum policy.
    ///
    /// Returns `Ok(None)` and adds nothing if `items` or `max_columns` is zero;
    /// in that case no parent is checked. Otherwise, the created grid uses the
    /// existing equal-column layout and the style's gap. Existing `grid` behavior
    /// is unchanged.
    ///
    /// # Errors
    /// [`AutoFitError::UnsupportedStyle`] if the style's width or constraints are
    /// not supported; [`AutoFitError::MinimumExceedsWidth`] if even one minimum
    /// track would overflow; [`AutoFitError::Build`] if the usual builder fails.
    pub fn grid_auto_fit(
        &mut self,
        parent: Option<NodeId>,
        min: u32,
        max_columns: u8,
        items: u32,
        style: Style,
    ) -> Result<Option<NodeId>, AutoFitError> {
        let Length::Fixed(width) = style.width else {
            return Err(AutoFitError::UnsupportedStyle);
        };
        if style.padding != 0 || style.is_dense() {
            return Err(AutoFitError::UnsupportedStyle);
        }
        #[cfg(feature = "box-model")]
        if style.edges != [0; 4]
            || style.min.0 != 0
            || style.max.0 != 0
            || style.shrink_of() != 0
            || style.basis != 0
        {
            return Err(AutoFitError::UnsupportedStyle);
        }
        if width < min && items != 0 && max_columns != 0 {
            return Err(AutoFitError::MinimumExceedsWidth);
        }
        let cols = tsubo::areas::auto_fit(width, min, u32::from(style.gap), max_columns, items);
        if cols == 0 {
            return Ok(None);
        }
        self.grid(parent, cols, style)
            .map(Some)
            .map_err(AutoFitError::Build)
    }

    /// Adds a grid with columns of the widths given (the first eight count): [`Track::fixed`], [`Track::AUTO`] (as wide as the
    /// widest cell), [`Track::minmax`] (bounded fixed pixels in a definite-width grid), or [`Track::fill`] (a share of what is
    /// left). A child with [`Style::span`] covers more than one column. Each
    /// row is as tall as its tallest cell; a cell covers rows of its own only (a child can span rows too: see `Style::row_span`).
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn grid_tracks(
        &mut self,
        parent: Option<NodeId>,
        tracks: &[Track],
        style: Style,
    ) -> Result<NodeId, BuildError> {
        let mut t = [Track::EQUAL; 8];
        let n = tracks.len().clamp(1, 8);
        for (slot, track) in t.iter_mut().zip(tracks) {
            // A track of equal columns inside a list of tracks is an automatic one.
            *slot = if *track == Track::EQUAL {
                Track::AUTO
            } else {
                *track
            };
        }
        self.add(
            parent,
            Kind::Flow {
                wrap_w: NOT_PLACED,
                cols: n as u8,
                column_wrap: false,
                wrap_reverse: false,
                tracks: t,
                max_lines: 0,
            },
            style,
        )
    }

    /// Adds an icon, drawn in a square of the theme's icon size. A renderer without the icon font shows its bitmap
    /// glyph.
    ///
    /// # Errors
    /// [`BuildError`] as for [`label`](Self::label).
    pub fn icon(&mut self, parent: Option<NodeId>, icon: Icon) -> Result<NodeId, BuildError> {
        self.icon_filled(parent, icon, false)
    }

    /// Adds an icon that is `filled` in (its closed shapes as well as its outline) or just an outline.
    ///
    /// # Errors
    /// [`BuildError`] as for [`label`](Self::label).
    pub fn icon_filled(
        &mut self,
        parent: Option<NodeId>,
        icon: Icon,
        filled: bool,
    ) -> Result<NodeId, BuildError> {
        let mut buf = [0u8; 4];
        let c = if filled {
            icon.glyph_filled()
        } else {
            icon.glyph()
        };
        self.label(parent, c.encode_utf8(&mut buf), TextRole::Icon)
    }

    /// Adds a label.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn label(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
        role: TextRole,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Label {
                text: SmallText::new(text),
                role,
            },
            Style::DEFAULT,
        )
    }

    /// Adds a button.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn button(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
        variant: ButtonVariant,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Button {
                text: SmallText::new(text),
                variant,
                blend: Fx::ZERO,
                icon: None,
                filled: false,
            },
            Style::DEFAULT,
        )
    }

    /// Adds a checkbox. Switching it by the user sends [`ActionKind::Toggled`].
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn checkbox(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
        checked: bool,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Checkbox {
                text: SmallText::new(text),
                checked,
            },
            Style::DEFAULT,
        )
    }

    /// Adds a radio button. The radio buttons that share a parent are one group: choosing one
    /// clears the others, so put each group in its own container. Choosing sends
    /// [`ActionKind::Selected`].
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn radio(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
        checked: bool,
    ) -> Result<NodeId, BuildError> {
        let id = self.add(
            parent,
            Kind::Radio {
                text: SmallText::new(text),
                checked: false,
            },
            Style::DEFAULT,
        )?;
        if checked {
            self.set_checked(id, true);
        }
        Ok(id)
    }

    /// Adds a row of a list that can be chosen from. The list items that share a parent are one
    /// list with at most one chosen; choosing sends [`ActionKind::Selected`].
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn list_item(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
        selected: bool,
    ) -> Result<NodeId, BuildError> {
        let id = self.add(
            parent,
            Kind::ListItem {
                text: SmallText::new(text),
                selected: false,
                action: false,
                icon: None,
                hierarchy: None,
            },
            Style::DEFAULT,
        )?;
        if selected {
            self.set_checked(id, true);
        }
        Ok(id)
    }

    /// Adds a list-styled action that sends [`ActionKind::Clicked`] on every activation.
    ///
    /// Unlike [`Self::list_item`], this does not select itself or clear sibling selections.
    /// Its accessible role is a button, and it has no selected state.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn list_action(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::ListItem {
                text: SmallText::new(text),
                selected: false,
                action: true,
                icon: None,
                hierarchy: None,
            },
            Style::DEFAULT,
        )
    }

    /// Adds a scroll container: a column that clips its children to itself and scrolls them when they are
    /// taller than it. Give it a height (`Length::Fixed` or `Length::Fill`); with `Length::Content` it grows
    /// to its content and never scrolls. Children with a `Length::Fill` height take their natural size.
    /// Dragging, the mouse wheel and moving the focus to a hidden widget scroll it.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn scroll(&mut self, parent: Option<NodeId>, style: Style) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Scroll {
                x: false,
                offset: 0,
                content: 0,
                over: 0,
                bar: BAR_HIDDEN,
                cue: Cue::None,
                snap: crate::scrollbar::SnapAlign::Start,
                proximity: false,
                snap_pad: 0,
            },
            style,
        )
    }

    /// Adds a scroll container that runs along a row: it clips its children to itself and scrolls them sideways when they are
    /// wider than it (CSS `overflow-x: auto`). Give it a width (`Length::Fixed` or `Length::Fill`); with `Length::Content` it
    /// grows to its content and never scrolls. Dragging sideways, the wheel (when no column under the pointer takes it), the
    /// keyboard and moving the focus to a hidden widget scroll it; a drag that is mostly up or down goes to the column that holds
    /// it, if there is one. It is left to right: a right-to-left tree does not mirror it. Its pixels are redrawn whole as it
    /// moves, not shifted. A sticky child is not held.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn scroll_x(&mut self, parent: Option<NodeId>, style: Style) -> Result<NodeId, BuildError> {
        let id = self.scroll(parent, style)?;
        if let Some(i) = self.slot(id)
            && let Kind::Scroll { x, .. } = &mut self.nodes[i].kind
        {
            *x = true;
        }
        Ok(id)
    }

    /// Adds a text field holding `text` (cut to [`crate::INPUT_CAP`] bytes), with the cursor at the end. It is
    /// focusable; typing, the edit commands and an input method change it and send
    /// [`ActionKind::TextChanged`]; Enter sends [`ActionKind::Clicked`] ("submit"). It is as wide as six
    /// controls are high unless the style says otherwise.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn text_input(&mut self, parent: Option<NodeId>, text: &str) -> Result<NodeId, BuildError> {
        let text = InputText::new(text);
        let end = text.as_str().len() as u8;
        self.add(
            parent,
            Kind::TextInput {
                text,
                cursor: end,
                anchor: end,
                placeholder: "",
                rows: 0,
            },
            // A field gives way when its row is too narrow (a phone), rather than push what follows off the screen.
            Style::DEFAULT.field_shrink(),
        )
    }

    /// Adds a text area: a text field of `rows` lines (at least 2). Enter starts a new line, Up and Down move between lines, and
    /// the text is kept like a field's (at most [`crate::INPUT_CAP`] bytes, so line breaks count). It does not wrap: a long line
    /// is cut at the edge.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn text_area(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
        rows: u8,
    ) -> Result<NodeId, BuildError> {
        let text = InputText::new(text);
        let end = text.as_str().len() as u8;
        self.add(
            parent,
            Kind::TextInput {
                text,
                cursor: end,
                anchor: end,
                placeholder: "",
                rows: rows.max(2),
            },
            Style::DEFAULT,
        )
    }

    /// Adds a switch (a toggle). Switching it by the user sends [`ActionKind::Toggled`].
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn switch(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
        on: bool,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Switch {
                text: SmallText::new(text),
                on,
            },
            Style::DEFAULT,
        )
    }

    /// Adds a slider, `permille` thousandths along (0 to 1000, more is 1000). Dragging it, or the Left and
    /// Right keys while it has the focus, send [`ActionKind::Changed`]. It wants a width: use
    /// [`CrossAlign::Stretch`] in a column or a [`Length::Fill`] width.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn slider(&mut self, parent: Option<NodeId>, permille: u16) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Slider {
                permille: permille.min(1000),
            },
            Style::DEFAULT,
        )
    }

    /// Adds a chart of `samples` (each 0 to 255 of the height; the first [`CHART_MAX`] are kept): a line, an area or bars. It is
    /// sized by the style, or the theme's if the style has none.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn chart(
        &mut self,
        parent: Option<NodeId>,
        style: ChartStyle,
        samples: &[u8],
    ) -> Result<NodeId, BuildError> {
        let mut data = [0u8; CHART_MAX];
        let len = samples.len().min(CHART_MAX);
        data[..len].copy_from_slice(&samples[..len]);
        self.add(
            parent,
            Kind::Chart {
                data,
                len: len as u8,
                style,
            },
            Style::DEFAULT,
        )
    }

    /// Replaces the samples of chart `id` (and its style); redraws only if something changed.
    pub fn set_chart(&mut self, id: NodeId, style: ChartStyle, samples: &[u8]) {
        let Some(i) = self.slot(id) else { return };
        let len = samples.len().min(CHART_MAX);
        if let Kind::Chart {
            data,
            len: l,
            style: st,
        } = &mut self.nodes[i].kind
            && (usize::from(*l) != len || data[..len] != samples[..len] || *st != style)
        {
            data[..len].copy_from_slice(&samples[..len]);
            *l = len as u8;
            *st = style;
            self.request(i, Flags::PAINT);
        }
    }

    /// The samples of chart `id`.
    #[must_use]
    pub fn chart_samples(&self, id: NodeId) -> Option<&[u8]> {
        match &self.nodes[self.slot(id)?].kind {
            Kind::Chart { data, len, .. } => Some(&data[..usize::from(*len)]),
            _ => None,
        }
    }

    /// Adds an image: `width` x `height` pixels of straight RGBA, row by row. It is as big as the picture unless the style gives
    /// it a size, in which case the picture sits in the middle of that box and is cut to it, or fills it as
    /// [`Tree::set_image_fit`] says.
    ///
    /// # Errors
    /// [`BuildError::BadImage`] when `rgba` is not exactly `width * height * 4` bytes or a side is over 65 535;
    /// [`BuildError`] when the node cannot be added there.
    pub fn image(
        &mut self,
        parent: Option<NodeId>,
        width: u32,
        height: u32,
        rgba: &'static [u8],
    ) -> Result<NodeId, BuildError> {
        fusuma_render::Image::new(width, height, rgba).ok_or(BuildError::BadImage)?;
        let (w, h) = (
            u16::try_from(width).map_err(|_| BuildError::BadImage)?,
            u16::try_from(height).map_err(|_| BuildError::BadImage)?,
        );
        let fit = fusuma_render::Fit::Own;
        self.add(
            parent,
            Kind::Image {
                rgba,
                w,
                h,
                fit,
                at: fusuma_render::Anchor::CENTER,
                smooth: false,
            },
            Style::DEFAULT,
        )
    }

    /// How an image fills a box that is not its own size: stretched, as big as goes in, or covering it (see
    /// [`fusuma_render::Fit`]). The box is what the style says; the fit does not change it.
    pub fn set_image_fit(&mut self, id: NodeId, fit: fusuma_render::Fit) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Image { fit: f, .. } = &mut self.nodes[i].kind
            && *f != fit
        {
            *f = fit;
            self.request(i, Flags::PAINT);
        }
    }

    /// Where an image sits in its box when it does not fill it, or which part shows when it reaches outside (the middle
    /// by default). Asks for a paint, not a layout.
    pub fn set_image_anchor(&mut self, id: NodeId, at: fusuma_render::Anchor) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Image { at: a, .. } = &mut self.nodes[i].kind
            && *a != at
        {
            *a = at;
            self.request(i, Flags::PAINT);
        }
    }

    /// Draws image `id` smoothed (bilinear) where it is scaled, instead of pixel for pixel (the default; pixel art wants that). At
    /// its own size it makes no difference; a backend that cannot smooth draws it as it is.
    pub fn set_image_smooth(&mut self, id: NodeId, on: bool) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Image { smooth, .. } = &mut self.nodes[i].kind
            && *smooth != on
        {
            *smooth = on;
            self.request(i, Flags::PAINT);
        }
    }

    /// Whether an image is drawn smoothed when scaled; `None` for another kind of node.
    #[must_use]
    pub fn image_smooth(&self, id: NodeId) -> Option<bool> {
        match self.nodes[self.slot(id)?].kind {
            Kind::Image { smooth, .. } => Some(smooth),
            _ => None,
        }
    }

    /// Where an image sits in its box.
    #[must_use]
    pub fn image_anchor(&self, id: NodeId) -> Option<fusuma_render::Anchor> {
        match self.nodes[self.slot(id)?].kind {
            Kind::Image { at, .. } => Some(at),
            _ => None,
        }
    }

    /// How an image fills its box.
    #[must_use]
    pub fn image_fit(&self, id: NodeId) -> Option<fusuma_render::Fit> {
        match self.nodes[self.slot(id)?].kind {
            Kind::Image { fit, .. } => Some(fit),
            _ => None,
        }
    }

    /// Adds a splitter: the thin bar between two panes in a row (or a column), dragged to share the room between them.
    /// Put it between the panes and give them `Length::Fill` weights of `permille` and `1000 - permille` thousandths; it takes
    /// the full height of a row (width of a column) by itself.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn splitter(
        &mut self,
        parent: Option<NodeId>,
        permille: u16,
    ) -> Result<NodeId, BuildError> {
        // It takes the whole of the other side: the height of a row, the width of a column.
        let in_column = parent.and_then(|p| self.slot(p)).is_some_and(|i| {
            matches!(
                self.nodes[i].kind,
                Kind::Stack(Axis::Column, _)
                    | Kind::LabelledStack {
                        axis: Axis::Column,
                        ..
                    }
            )
        });
        let style = if in_column {
            Style::DEFAULT.width(Length::Fill(1))
        } else {
            Style::DEFAULT.height(Length::Fill(1))
        };
        self.add(
            parent,
            Kind::Splitter {
                permille: permille.min(1000),
            },
            style,
        )
    }

    /// Adds a progress bar, `permille` thousandths full (0 to 1000, more is 1000). It takes the width
    /// its parent gives it: use [`CrossAlign::Stretch`] in a column or a [`Length::Fill`] width.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn progress_bar(
        &mut self,
        parent: Option<NodeId>,
        permille: u16,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Progress {
                permille: permille.min(1000),
            },
            Style::DEFAULT,
        )
    }

    /// Adds a segmented bar lit to `permille` thousandths: `count` ticks, or 0 for as many as fit. It takes the width its
    /// parent gives it, like [`progress_bar`](Self::progress_bar).
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn segments(
        &mut self,
        parent: Option<NodeId>,
        permille: u16,
        count: u8,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Segments {
                permille: permille.min(1000),
                count,
            },
            Style::DEFAULT.width(Length::Fill(1)),
        )
    }

    /// Adds pixel art: `art` rows of equal length, each character a pixel. Its box is 3 pixels per
    /// art pixel unless the style gives one.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn sprite(
        &mut self,
        parent: Option<NodeId>,
        art: &'static [&'static str],
    ) -> Result<NodeId, BuildError> {
        self.add(parent, Kind::Sprite { art }, Style::DEFAULT)
    }

    /// Adds a spinner: a quarter ring that turns while it is shown. Its size is square and from the theme (give it a fixed width
    /// and height in a style to change that).
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn spinner(&mut self, parent: Option<NodeId>) -> Result<NodeId, BuildError> {
        self.add(parent, Kind::Spinner { phase: 0 }, Style::DEFAULT)
    }

    /// Adds a gauge: an arc of 270 degrees filled to `permille` thousandths with `text` in the middle. Its size is square
    /// and from the theme (give it a `Fixed` width and height in a style to change that).
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn gauge(
        &mut self,
        parent: Option<NodeId>,
        permille: u16,
        text: &str,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Gauge {
                permille: permille.min(1000),
                text: SmallText::new(text),
            },
            Style::DEFAULT,
        )
    }

    /// Adds empty space, usually with a [`Length::Fill`] size.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn spacer(&mut self, parent: Option<NodeId>, style: Style) -> Result<NodeId, BuildError> {
        self.add(parent, Kind::Spacer, style)
    }

    /// Removes a node and everything below it. Handles to them go stale. Returns false for a stale
    /// handle.
    pub fn remove(&mut self, id: NodeId) -> bool {
        let Some(top) = self.slot(id) else {
            return false;
        };
        // Unlink from the parent first; the subtree keeps its own links while it is walked.
        let (parent, prev, next) = {
            let n = &self.nodes[top];
            (n.parent.map(usize::from), n.prev, n.next)
        };
        if let Some(p) = prev {
            self.nodes[usize::from(p)].next = next;
        } else if let Some(p) = parent {
            self.nodes[p].first = next;
        }
        if let Some(nx) = next {
            self.nodes[usize::from(nx)].prev = prev;
        } else if let Some(p) = parent {
            self.nodes[p].last = prev;
        }
        let mut cur = Some(top);
        while let Some(c) = cur {
            let following = self.preorder_next(c, top);
            let id = self.id_of(c);
            if self.captured == Some(id) {
                self.captured = None;
            }
            if self.hovered == Some(id) {
                self.hovered = None;
            }
            if self.focus == Some(id) {
                self.focus = None;
            }
            let gone = self.nodes[c].rect;
            self.add_damage(gone);
            let kind = self.nodes[c].kind;
            self.count_kind(&kind, false);
            let n = &mut self.nodes[c];
            n.set_bit(Node::ALIVE, false);
            self.free_from = self.free_from.min(c);
            let n = &mut self.nodes[c];
            n.generation = n.generation.wrapping_add(1);
            n.own = Flags::default();
            n.sub = Flags::default();
            cur = following;
        }
        match parent {
            Some(p) => self.request(p, Flags::LAYOUT | Flags::PAINT),
            None => {
                self.root = None;
                self.bounds = None;
            }
        }
        true
    }

    /// The next node in depth-first order after `i`, staying inside the subtree of `top`.
    pub(crate) fn preorder_next(&self, i: usize, top: usize) -> Option<usize> {
        if let Some(c) = self.nodes[i].first {
            return Some(usize::from(c));
        }
        let mut cur = i;
        while cur != top {
            if let Some(n) = self.nodes[cur].next {
                return Some(usize::from(n));
            }
            cur = usize::from(self.nodes[cur].parent?);
        }
        None
    }

    pub(crate) fn leftmost_leaf(&self, mut i: usize) -> usize {
        while let Some(c) = self.nodes[i].first {
            i = usize::from(c);
        }
        i
    }

    /// The next node with all of its descendants already visited, after `i`.
    pub(crate) fn post_next(&self, i: usize) -> Option<usize> {
        match self.nodes[i].next {
            Some(n) => Some(self.leftmost_leaf(usize::from(n))),
            None => self.nodes[i].parent.map(usize::from),
        }
    }

    /// The root node, if there is one.
    #[must_use]
    pub fn root_id(&self) -> Option<NodeId> {
        self.root.map(|r| self.id_of(usize::from(r)))
    }

    /// Whether `id` still names a node of this tree.
    #[must_use]
    pub fn contains(&self, id: NodeId) -> bool {
        self.slot(id).is_some()
    }

    /// The sibling before `id`, if there is one.
    #[must_use]
    pub fn nodes_prev(&self, id: NodeId) -> Option<NodeId> {
        let i = self.slot(id)?;
        self.nodes[i].prev.map(|c| self.id_of(usize::from(c)))
    }

    /// The parent of `id`, if it has one.
    #[must_use]
    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        let i = self.slot(id)?;
        self.nodes[i].parent.map(|p| self.id_of(usize::from(p)))
    }

    /// The first child of `id`, if it has any.
    #[must_use]
    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        let i = self.slot(id)?;
        self.nodes[i].first.map(|c| self.id_of(usize::from(c)))
    }

    /// The sibling after `id`, if there is one.
    #[must_use]
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let i = self.slot(id)?;
        self.nodes[i].next.map(|c| self.id_of(usize::from(c)))
    }

    /// The children of `id`, first to last.
    pub fn children(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut next = self.slot(id).and_then(|i| self.nodes[i].first);
        core::iter::from_fn(move || {
            let i = usize::from(next?);
            next = self.nodes[i].next;
            Some(self.id_of(i))
        })
    }

    /// The parent of `id`.
    #[must_use]
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        let p = self.nodes[self.slot(id)?].parent?;
        Some(self.id_of(usize::from(p)))
    }

    /// Where `id` is, as of the last layout pass.
    #[must_use]
    pub fn rect(&self, id: NodeId) -> Option<Rect> {
        Some(self.nodes[self.slot(id)?].rect)
    }

    /// The text of a label, a button, a checkbox, a radio button or a list item.
    #[must_use]
    pub fn text(&self, id: NodeId) -> Option<&str> {
        let kind = &self.nodes[self.slot(id)?].kind;
        match kind {
            Kind::TextInput { text, .. } => Some(text.as_str()),
            Kind::Paragraph { text, .. } => Some(text.as_str()),
            _ => kind.text().map(SmallText::as_str),
        }
    }

    /// The first node under `root`, in drawing order, whose text is `text`.
    #[must_use]
    pub fn find_text(&self, root: NodeId, text: &str) -> Option<NodeId> {
        let mut at = root;
        loop {
            if self.text(at) == Some(text) {
                return Some(at);
            }
            // The next node in drawing order: the first child, else the next sibling, else one of an ancestor's.
            at = match self.first_child(at) {
                Some(c) => c,
                None => {
                    let mut up = at;
                    loop {
                        if up == root {
                            return None;
                        }
                        if let Some(n) = self.next_sibling(up) {
                            break n;
                        }
                        up = self.parent_of(up)?;
                    }
                }
            };
        }
    }

    /// Whether the pointer is over `id`.
    #[must_use]
    pub fn is_hovered(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|i| self.nodes[i].hovered())
    }

    /// Whether `id` is being pressed.
    #[must_use]
    pub fn is_active(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|i| self.nodes[i].active)
    }

    /// Whether `id` cannot be used, itself or through an ancestor (as of the last update pass).
    #[must_use]
    pub fn is_disabled(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|i| self.nodes[i].disabled_eff)
    }

    /// Changes the text of a label, a button, a checkbox, a radio button, a list item or an inline paragraph; the
    /// layout is redone. Inline paragraphs retain only whole graphemes within [`TEXT_CAP`]. Static paragraphs are
    /// unchanged; use [`set_paragraph_static`](Self::set_paragraph_static) for them.
    pub fn set_text(&mut self, id: NodeId, text: &str) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::TextInput {
            text: t,
            cursor,
            anchor,
            ..
        } = &mut self.nodes[i].kind
        {
            if t.as_str() != InputText::new(text).as_str() {
                t.set(text);
                self.history.forget(id);
                // The cursor goes to the end, like a field filled in by the program.
                let end = t.as_str().len() as u8;
                (*cursor, *anchor) = (end, end);
                if self.focus == Some(id) {
                    self.invalidate_editor();
                }
                self.request(i, Flags::LAYOUT | Flags::PAINT);
            }
            return;
        }
        if let Kind::Paragraph {
            text: crate::paragraph::Para::Inline(t),
            ..
        } = &mut self.nodes[i].kind
        {
            let next = crate::paragraph::Para::inline_text(text);
            if t.as_str() != next.as_str() {
                *t = next;
                self.request(i, Flags::LAYOUT | Flags::PAINT);
            }
            return;
        }
        if let Some(t) = self.nodes[i].kind.text_mut()
            && t.as_str() != SmallText::new(text).as_str()
        {
            t.set(text);
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// Makes a stack with an explicitly reconciled direct label and direct target.
    /// Only that direct child receives the accessible name; descendants are never implicitly named.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn labelled_stack(
        &mut self,
        parent: Option<NodeId>,
        axis: Axis,
        style: Style,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::LabelledStack {
                axis,
                label: None,
                target: None,
                error: None,
                adaptive: None,
            },
            style,
        )
    }

    /// Adds an adaptive labelled pair whose editor stacks below its label when needed.
    ///
    /// A content- or fill-width editor fills the remaining width, using the
    /// measured label width as its preferred basis. A fixed or percentage editor
    /// retains its width. The pair stacks when the two constrained bases and
    /// their gap and margins no longer fit; at equality it stays side by side.
    /// The children's min/max and padding bounds are honored. A too-large bound
    /// or unbreakable child content may overflow the container.
    ///
    /// Associate exactly two direct children, both in flow and in label-then-editor
    /// order, using [`Self::set_labelled_stack`] with [`Axis::Row`]. If those
    /// associations no longer match the visible in-flow children, layout falls
    /// back to ordinary wrapping until the pair is restored.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn adaptive_labelled_stack(
        &mut self,
        parent: Option<NodeId>,
        style: Style,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::LabelledStack {
                axis: Axis::Row,
                label: None,
                target: None,
                error: None,
                adaptive: Some(NOT_PLACED),
            },
            style,
        )
    }

    /// Whether this live node is a labelled stack.
    #[must_use]
    pub fn is_labelled_stack(&self, id: NodeId) -> bool {
        self.slot(id)
            .is_some_and(|i| matches!(self.nodes[i].kind, Kind::LabelledStack { .. }))
    }

    /// Whether this live node is an adaptive labelled stack.
    #[must_use]
    pub fn is_adaptive_labelled_stack(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|i| {
            matches!(
                self.nodes[i].kind,
                Kind::LabelledStack {
                    adaptive: Some(_),
                    ..
                }
            )
        })
    }

    /// Reconciles the exact live label and editor owned by this stack and changes its axis.
    /// The label must be a label node, and both nodes must be direct children.
    /// A stale, moved or removed child is never redirected. An adaptive stack requires
    /// [`Axis::Row`]; its arrangement is selected during layout.
    pub fn set_labelled_stack(
        &mut self,
        id: NodeId,
        axis: Axis,
        label: NodeId,
        target: NodeId,
    ) -> bool {
        let Some(i) = self.slot(id) else {
            return false;
        };
        let valid = label != target
            && self.parent_of(label) == Some(id)
            && self.parent_of(target) == Some(id)
            && self
                .slot(label)
                .is_some_and(|label_i| matches!(self.nodes[label_i].kind, Kind::Label { .. }));
        if !valid {
            return false;
        }
        if self.is_adaptive_labelled_stack(id)
            && (axis != Axis::Row
                || self.first_child(id) != Some(label)
                || self.next_sibling(label) != Some(target)
                || self.next_sibling(target).is_some())
        {
            return false;
        }
        if let Kind::LabelledStack {
            axis: old,
            label: old_label,
            target: old_target,
            error,
            adaptive,
        } = &mut self.nodes[i].kind
        {
            let changed = *old_label != Some(label) || *old_target != Some(target);
            let layout = *old != axis || (adaptive.is_some() && changed);
            *old = axis;
            *old_label = Some(label);
            *old_target = Some(target);
            if changed {
                *error = None;
            }
            if layout {
                self.request(i, Flags::LAYOUT | Flags::PAINT);
            } else if changed {
                // The accessibility host needs a frame even though geometry is unchanged.
                self.request(i, Flags::PAINT);
            }
            return true;
        }
        false
    }

    /// Changes the size and look of a node; the layout is redone.
    pub fn set_style(&mut self, id: NodeId, style: Style) {
        let Some(i) = self.slot(id) else { return };
        if self.nodes[i].style != style {
            let definite_before = self.column_height_is_definite(i);
            self.nodes[i].style = style;
            let definite_after = self.column_height_is_definite(i);
            self.request(i, Flags::LAYOUT | Flags::PAINT);
            if definite_before != definite_after {
                self.invalidate_percent_height_columns(i);
            }
        }
    }

    /// Changes the gap between a node's children, preserving all other style settings.
    ///
    /// Like [`Style::gap`], the value is held to `u16::MAX`. A separately specified row gap
    /// is unchanged; the default row gap continues to follow this gap.
    pub fn set_gap(&mut self, id: NodeId, gap: u32) {
        let Some(i) = self.slot(id) else { return };
        let style = self.nodes[i].style.gap(gap);
        if self.nodes[i].style != style {
            self.nodes[i].style = style;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// Changes the look of a button.
    pub fn set_variant(&mut self, id: NodeId, variant: ButtonVariant) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Button { variant: v, .. } = &mut self.nodes[i].kind
            && *v != variant
        {
            *v = variant;
            self.request(i, Flags::PAINT);
        }
    }

    /// Associates an error label with the text input of a labelled stack, or clears it.
    ///
    /// The error must be a live label directly beside the stack, with a shared parent;
    /// the editor must be its exact labelled direct child and an actual text input.
    /// Stale, hidden, removed or moved nodes do not remain associated.
    /// Returns false without changing the relationship if the structure is invalid.
    pub fn set_labelled_stack_error(&mut self, id: NodeId, error: Option<NodeId>) -> bool {
        let Some(i) = self.slot(id) else { return false };
        let Kind::LabelledStack {
            target: Some(target),
            ..
        } = self.nodes[i].kind
        else {
            return false;
        };
        let Some(t) = self.slot(target) else {
            return false;
        };
        if self.nodes[t].parent != Some(i as u16)
            || !matches!(self.nodes[t].kind, Kind::TextInput { .. })
        {
            return false;
        }
        if let Some(error) = error {
            let Some(e) = self.slot(error) else {
                return false;
            };
            if self.nodes[i].parent.is_none()
                || self.nodes[e].parent != self.nodes[i].parent
                || !matches!(self.nodes[e].kind, Kind::Label { .. })
            {
                return false;
            }
        }
        if let Kind::LabelledStack { error: old, .. } = &mut self.nodes[i].kind {
            if *old != error {
                *old = error;
                self.request(i, Flags::PAINT);
            }
            return true;
        }
        false
    }

    /// Enables or disables a node and everything below it.
    pub fn set_enabled(&mut self, id: NodeId, enabled: bool) {
        let Some(i) = self.slot(id) else { return };
        if self.nodes[i].disabled() == enabled {
            self.nodes[i].set_bit(Node::DISABLED, !enabled);
            self.disabled_dirty = true;
            self.request(i, Flags::PAINT);
        }
    }

    pub(crate) fn push_action(&mut self, action: Action) {
        if self.action_len == ACTION_QUEUE {
            self.dropped_actions = self.dropped_actions.saturating_add(1);
            return;
        }
        let at = (self.action_head + self.action_len) % ACTION_QUEUE;
        self.actions[at] = Some(action);
        self.action_len += 1;
    }

    /// The next action the widgets produced, oldest first.
    pub fn pop_action(&mut self) -> Option<Action> {
        if self.action_len == 0 {
            return None;
        }
        let a = self.actions[self.action_head].take();
        self.action_head = (self.action_head + 1) % ACTION_QUEUE;
        self.action_len -= 1;
        a
    }

    /// How many actions were lost because the queue (8 deep) was full.
    #[must_use]
    pub const fn dropped_actions(&self) -> u32 {
        self.dropped_actions
    }

    /// The area that needs painting again, if any: the bounding rectangle of everything that changed
    /// since the last paint, in tree coordinates. Taking it clears it; pair it with
    /// [`paint_region`](Self::paint_region) to redraw only that part of the screen.
    pub fn take_damage(&mut self) -> Option<Rect> {
        #[cfg(feature = "alloc")]
        if self.damage.is_some() || self.shift.is_some() {
            self.retire_label_ink();
        }
        self.cancel_shift();
        self.rest = None;
        self.pieces.clear();
        self.damage.take()
    }

    /// The separate rectangles the last [`paint_frame`](Self::paint_frame) drew, cut to the screen. One rectangle
    /// when the changes were close together or a scroll moved pixels (then it is the rectangle to show).
    #[must_use]
    pub fn frame_rects(&self) -> &[Rect] {
        self.drawn.as_slice()
    }

    /// What changed in the last [`paint_frame`](Self::paint_frame), cut to the screen, or `None` when nothing did. For a renderer that
    /// keeps its picture it is the rectangle the frame returned; for one that draws everything each frame (the GPU) it is
    /// smaller than what was drawn, and is all a host has to read back and present.
    #[must_use]
    pub const fn changed(&self) -> Option<Rect> {
        self.changed
    }

    /// Like [`take_damage`](Self::take_damage), limited to `limit` (the surface or the screen), so a
    /// node bigger than the screen does not make the area bigger than the screen. Damage entirely
    /// outside `limit` is no damage.
    pub fn take_damage_in(&mut self, limit: Rect) -> Option<Rect> {
        #[cfg(feature = "alloc")]
        if self.damage.is_some() || self.shift.is_some() {
            self.retire_label_ink();
        }
        self.cancel_shift();
        self.rest = None;
        self.pieces.clear();
        let clipped = self.damage.take()?.intersect(&limit);
        (!clipped.is_empty()).then_some(clipped)
    }

    /// Chooses the optional scene behind the page. A new tree has no backdrop; a host can use
    /// `theme.decor.backdrop` to opt into the scene suggested by its design. Use a transparent root background
    /// to show it. A change redraws the page.
    pub fn set_backdrop(&mut self, backdrop: crate::Backdrop) {
        if self.backdrop != backdrop {
            self.backdrop = backdrop;
            self.invalidate();
        }
    }

    /// The host-selected scene behind the page.
    #[must_use]
    pub const fn backdrop(&self) -> crate::Backdrop {
        self.backdrop
    }

    /// Asks for everything to be painted again, for a change the tree cannot see: another theme.
    pub fn invalidate(&mut self) {
        let Some(root) = self.root.map(usize::from) else {
            return;
        };
        self.add_damage(self.nodes[root].rect);
        // A new theme or font can change every size, so everything is measured again.
        self.measure_all = true;
        self.request(root, Flags::PAINT | Flags::LAYOUT);
    }

    /// Whether anything needs a new frame: a redraw, a layout or a running animation.
    #[must_use]
    pub fn needs_frame(&self) -> bool {
        self.root.is_some_and(|r| {
            let f = self.nodes[usize::from(r)].sub;
            f.has(Flags::LAYOUT) || f.has(Flags::PAINT) || f.has(Flags::ANIM)
        }) || self.disabled_dirty
            || self.bursting()
            || self.moves.iter().any(Option::is_some)
            || self.springs.iter().any(Option::is_some)
            || self
                .fades
                .iter()
                .flatten()
                .any(crate::fade::NodeFade::moving)
    }

    /// Milliseconds until time has to pass for something that is not moving: a toast that is holding hides, a press
    /// becomes a long press. `None` when nothing waits on the clock. A platform sleeps until then (see
    /// [`Wake`](crate::Wake)) and runs a frame, which advances the time.
    #[must_use]
    pub fn deadline(&self) -> Option<u32> {
        [
            self.toast_deadline(),
            self.gesture_deadline(),
            self.hover_deadline(),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_gap_changes_only_the_gap_and_ignores_stale_handles() {
        let mut tree = Tree::<8>::new();
        let row = tree.row(None, Style::new()).unwrap();
        let flow = tree
            .flow(Some(row), Style::new().gap(4).padding(7))
            .unwrap();
        let i = tree.slot(flow).unwrap();
        let before = tree.nodes[i].style;
        #[cfg(feature = "box-model")]
        assert_eq!(before.shrink_of(), 1, "row flows receive automatic shrink");
        tree.update(
            &crate::CellMeasure,
            &crate::Theme::FUSUMA,
            fusuma_render::Rect::new(0, 0, 100, 100),
        );
        assert!(!tree.nodes[i].own.has(Flags::LAYOUT));
        tree.set_gap(flow, 4);
        assert!(
            !tree.nodes[i].own.has(Flags::LAYOUT),
            "unchanged gap does not request layout"
        );
        tree.set_gap(flow, 17);
        assert!(tree.nodes[i].own.has(Flags::LAYOUT));
        assert_eq!(tree.nodes[i].style, before.gap(17));
        tree.set_gap(flow, u32::MAX);
        assert_eq!(tree.nodes[i].style, before.gap(u32::MAX));
        assert_eq!(tree.nodes[i].style.gap, u16::MAX);
        assert!(tree.remove(flow));
        let replacement = tree.row(Some(row), Style::new().gap(9)).unwrap();
        let replacement_slot = tree.slot(replacement).unwrap();
        let replacement_style = tree.nodes[replacement_slot].style;
        tree.set_gap(flow, 1);
        assert_eq!(tree.nodes[replacement_slot].style, replacement_style);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn set_gap_keeps_explicit_row_gap_and_automatic_flow_shrink() {
        let mut tree = Tree::<8>::new();
        let row = tree.row(None, Style::new()).unwrap();
        let flow = tree
            .flow(Some(row), Style::new().gap(4).row_gap(12))
            .unwrap();
        let i = tree.slot(flow).unwrap();
        let before = tree.nodes[i].style;
        assert_eq!(before.shrink_of(), 1);
        tree.set_gap(flow, 7);
        assert_eq!(tree.nodes[i].style, before.gap(7));
        assert_eq!(tree.nodes[i].style.shrink_of(), 1);
        assert_eq!(tree.nodes[i].style.row_gap_px(), 12);
        let col = tree.column(Some(row), Style::new()).unwrap();
        let under_col = tree.flow(Some(col), Style::new().gap(4)).unwrap();
        let ci = tree.slot(under_col).unwrap();
        assert_eq!(tree.nodes[ci].style.shrink_of(), 0);
        tree.set_gap(under_col, 9);
        assert_eq!(tree.nodes[ci].style.shrink_of(), 0);
        assert_eq!(tree.nodes[ci].style.row_gap_px(), 9);
    }

    #[test]
    fn small_text_cuts_on_a_character_boundary_and_keeps_short_text() {
        assert_eq!(SmallText::new("hello").as_str(), "hello");
        assert_eq!(SmallText::EMPTY.as_str(), "");
        let long = "é".repeat(40);
        let t = SmallText::new(&long);
        assert!(t.as_str().len() <= TEXT_CAP && t.as_str().chars().all(|c| c == 'é'));
        let mut t = SmallText::new("abc");
        t.set("");
        assert_eq!(t.as_str(), "");
        assert_eq!(SmallText::new(&"x".repeat(100)).as_str().len(), TEXT_CAP);
    }

    #[test]
    fn an_icon_is_a_label_of_one_icon_character_in_the_icon_role() {
        let mut t = Tree::<4>::new();
        let root = t.row(None, Style::new()).unwrap();
        let gear = t.icon(Some(root), Icon::Settings).unwrap();
        assert_eq!(
            t.text(gear),
            Some(Icon::Settings.glyph().encode_utf8(&mut [0; 4]) as &str)
        );
        assert!(matches!(
            t.nodes[usize::from(gear.index)].kind,
            Kind::Label {
                role: TextRole::Icon,
                ..
            }
        ));
        let style = crate::Theme::DARK.text_style(TextRole::Icon);
        assert_eq!(
            (style.size, style.font),
            (crate::Theme::DARK.text.icon, fusuma_render::Font::Icons)
        );
        t.remove(root);
        assert_eq!(
            t.icon(Some(root), Icon::X),
            Err(BuildError::NoSuchParent),
            "a stale parent"
        );
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn a_full_tree_grows_up_to_the_most_a_node_id_can_name() {
        let mut t = Tree::<2>::new();
        let root = t.column(None, Style::new()).unwrap();
        for _ in 0..1000 {
            t.spacer(Some(root), Style::new()).unwrap();
        }
        assert_eq!(t.len(), 1001);
        assert!(t.nodes.len() >= 1001 && t.nodes.len() < 4096);
        let first = t.first_child(root).unwrap();
        assert!(t.contains(first));
        // The last place there is.
        while t.spacer(Some(root), Style::new()).is_ok() {}
        assert_eq!(t.refused(), 1);
        assert_eq!(t.len(), usize::from(u16::MAX));
        assert_eq!(t.spacer(Some(root), Style::new()), Err(BuildError::Full));
        assert_eq!(t.refused(), 2);
    }

    #[test]
    fn building_rules_are_enforced() {
        let mut t = Tree::<3>::new();
        assert!(t.is_empty() && t.root().is_none());
        assert_eq!(t.len(), 0);
        let root = t.column(None, Style::new()).unwrap();
        assert_eq!(t.column(None, Style::new()), Err(BuildError::SecondRoot));
        let label = t.label(Some(root), "a", TextRole::Body).unwrap();
        assert_eq!(
            t.label(Some(label), "b", TextRole::Body),
            Err(BuildError::NotContainer)
        );
        t.button(Some(root), "ok", ButtonVariant::Primary).unwrap();
        #[cfg(not(feature = "alloc"))]
        {
            assert_eq!(t.spacer(Some(root), Style::new()), Err(BuildError::Full));
            assert_eq!(t.len(), 3);
        }
        #[cfg(feature = "alloc")]
        {
            // Full means a bigger tree, not a refusal.
            t.spacer(Some(root), Style::new()).unwrap();
            assert_eq!(t.len(), 4);
            assert_eq!(t.refused(), 0);
        }
        let stale = NodeId {
            index: 2,
            generation: 9,
        };
        assert_eq!(
            t.spacer(Some(stale), Style::new()),
            Err(BuildError::NoSuchParent)
        );
        let outside = NodeId {
            index: 500,
            generation: 0,
        };
        assert!(t.rect(outside).is_none() && t.text(outside).is_none() && !t.is_hovered(outside));
    }

    #[test]
    fn children_come_in_order_and_know_their_parent() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new()).unwrap();
        let a = t.label(Some(root), "a", TextRole::Body).unwrap();
        let b = t.label(Some(root), "b", TextRole::Body).unwrap();
        let c = t.label(Some(root), "c", TextRole::Body).unwrap();
        assert!(t.children(root).eq([a, b, c]));
        assert_eq!(t.parent(b), Some(root));
        assert_eq!(t.parent(root), None);
        assert_eq!(t.children(a).count(), 0);
        assert_eq!(t.text(b), Some("b"));
        assert_eq!(t.text(root), None);
    }

    #[test]
    fn removing_a_subtree_unlinks_it_and_stales_its_handles() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let a = t.label(Some(root), "a", TextRole::Body).unwrap();
        let group = t.row(Some(root), Style::new()).unwrap();
        let g1 = t.label(Some(group), "g1", TextRole::Body).unwrap();
        let g2 = t
            .button(Some(group), "g2", ButtonVariant::Secondary)
            .unwrap();
        let z = t.label(Some(root), "z", TextRole::Body).unwrap();
        assert_eq!(t.len(), 6);
        assert!(t.remove(group));
        assert_eq!(t.len(), 3);
        assert!(t.children(root).eq([a, z]), "siblings are joined up");
        for gone in [group, g1, g2] {
            assert!(t.rect(gone).is_none() && !t.remove(gone));
        }
        // The freed slots are reused, and the old handles stay stale.
        let again = t.label(Some(root), "new", TextRole::Body).unwrap();
        assert!(t.rect(group).is_none() && t.rect(g1).is_none());
        assert_eq!(t.text(again), Some("new"));
        assert!(t.children(root).eq([a, z, again]));
        // Removing the first and the last child.
        assert!(t.remove(a) && t.remove(again));
        assert!(t.children(root).eq([z]));
        assert!(t.remove(root));
        assert!(t.is_empty());
        assert!(
            t.column(None, Style::new()).is_ok(),
            "a new root can follow"
        );
    }

    #[test]
    fn requests_travel_up_so_the_root_knows() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let row = t.row(Some(root), Style::new()).unwrap();
        let leaf = t.label(Some(row), "x", TextRole::Body).unwrap();
        t.clear_flag(Flags::LAYOUT | Flags::PAINT | Flags::ANIM);
        assert!(!t.needs_frame());
        t.set_text(leaf, "y");
        let (r, m, l) = (
            t.slot(root).unwrap(),
            t.slot(row).unwrap(),
            t.slot(leaf).unwrap(),
        );
        for i in [r, m, l] {
            assert!(
                t.nodes[i].sub.has(Flags::LAYOUT) && t.nodes[i].sub.has(Flags::PAINT),
                "node {i}"
            );
        }
        assert!(t.nodes[l].own.has(Flags::LAYOUT) && !t.nodes[r].own.has(Flags::LAYOUT));
        assert!(t.needs_frame());
    }

    #[test]
    fn labelled_stack_noop_does_not_dirty_or_damage() {
        let mut t = Tree::<8>::new();
        let row = t.labelled_stack(None, Axis::Row, Style::new()).unwrap();
        let label = t.label(Some(row), "Width", TextRole::Body).unwrap();
        let editor = t.text_input(Some(row), "1").unwrap();
        assert!(t.set_labelled_stack(row, Axis::Row, label, editor));
        t.clear_flag(Flags::LAYOUT | Flags::PAINT | Flags::ANIM);
        t.take_damage();
        assert!(t.set_labelled_stack(row, Axis::Row, label, editor));
        assert!(!t.needs_frame());
        assert_eq!(t.take_damage(), None);
        assert!(t.set_labelled_stack(row, Axis::Column, label, editor));
        assert!(t.needs_frame());
    }

    #[test]
    fn setters_change_things_only_when_they_change_and_ignore_stale_handles() {
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        let b = t.button(Some(root), "go", ButtonVariant::Primary).unwrap();
        t.clear_flag(Flags::LAYOUT | Flags::PAINT);
        t.set_text(b, "go");
        t.set_style(b, Style::new());
        t.set_variant(b, ButtonVariant::Primary);
        assert!(!t.needs_frame(), "setting the same value is a no-op");
        t.set_variant(b, ButtonVariant::Secondary);
        assert!(t.needs_frame());
        t.set_text(root, "not text");
        assert_eq!(t.text(root), None);
        t.remove(b);
        t.set_text(b, "x");
        t.set_enabled(b, false);
        t.set_style(b, Style::new().padding(3));
        t.set_variant(b, ButtonVariant::Primary);
    }

    #[test]
    fn the_action_queue_is_first_in_first_out_and_bounded() {
        let mut t = Tree::<2>::new();
        let id = t.button(None, "x", ButtonVariant::Primary).unwrap();
        assert_eq!(t.pop_action(), None);
        for _ in 0..12 {
            t.push_action(Action {
                source: id,
                kind: ActionKind::Clicked,
            });
        }
        assert_eq!(t.dropped_actions(), 4);
        let mut n = 0;
        while t.pop_action().is_some() {
            n += 1;
        }
        assert_eq!(n, 8);
        t.push_action(Action {
            source: id,
            kind: ActionKind::Clicked,
        });
        assert!(t.pop_action().is_some() && t.pop_action().is_none());
    }

    #[test]
    fn depth_first_walks_visit_every_node_once_in_the_right_order() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let a = t.row(Some(root), Style::new()).unwrap();
        let a1 = t.label(Some(a), "a1", TextRole::Body).unwrap();
        let a2 = t.label(Some(a), "a2", TextRole::Body).unwrap();
        let b = t.label(Some(root), "b", TextRole::Body).unwrap();
        let top = t.slot(root).unwrap();
        let mut pre = [usize::MAX; 8];
        let (mut n, mut cur) = (0, Some(top));
        while let Some(c) = cur {
            pre[n] = c;
            n += 1;
            cur = t.preorder_next(c, top);
        }
        let order = [root, a, a1, a2, b].map(|id| t.slot(id).unwrap());
        assert_eq!(&pre[..n], &order);
        // Post-order: children before parents, ending at the root.
        let mut post = [usize::MAX; 8];
        let (mut n, mut cur) = (0, Some(t.leftmost_leaf(top)));
        while let Some(c) = cur {
            post[n] = c;
            n += 1;
            cur = if c == top { None } else { t.post_next(c) };
        }
        let want = [a1, a2, a, b, root].map(|id| t.slot(id).unwrap());
        assert_eq!(&post[..n], &want);
    }
}

/// What a node costs, which is what a chip pays for every widget of every page. It must not grow; it should shrink
/// (the aim is 128 bytes, with the text out of the node).
#[cfg(test)]
mod clear_tests {
    use super::*;
    use crate::theme::ButtonVariant;

    /// A handle from before `clear` never names a node made after it, even in the same slot.
    #[test]
    fn a_handle_from_before_clear_goes_stale_for_good() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let old = t.button(Some(root), "a", ButtonVariant::Primary).unwrap();
        t.clear();
        let root2 = t.column(None, Style::new()).unwrap();
        let new = t.button(Some(root2), "b", ButtonVariant::Primary).unwrap();
        assert_ne!(old, new, "the same slot, another generation");
        assert!(!t.contains(old) && t.contains(new));
        assert_eq!(t.text(old), None);
        assert_eq!(t.text(new), Some("b"));
        // And after many clears: a one-byte generation would come round to the old handle after 256 of them, and a
        // stale handle would name a new node.
        for _ in 0..1000 {
            t.clear();
            t.column(None, Style::new()).unwrap();
            assert!(!t.contains(old), "a handle must not come back to life");
        }
    }
}

#[cfg(test)]
mod size_budget {
    use super::{Kind, Node, SmallText, Style};

    /// The size now, in bytes, and the size a node must reach.
    /// With `long-text` a text field keeps 250 bytes and every node grows with it (a host with room turns it on).
    /// With `box-model` a style keeps 32 more bytes (40 in a node).
    const NODE_NOW: usize = 184
        + if cfg!(feature = "long-text") { 184 } else { 0 }
        + if cfg!(feature = "box-model") { 40 } else { 0 };
    const NODE_AIM: usize = 128;

    #[test]
    fn a_node_does_not_grow() {
        let (node, kind) = (size_of::<Node>(), size_of::<Kind>());
        std::eprintln!(
            "Node {node} (aim {NODE_AIM}), Kind {kind}, Style {}, SmallText {}",
            size_of::<Style>(),
            size_of::<SmallText>()
        );
        #[cfg(target_pointer_width = "64")]
        assert_eq!(node, NODE_NOW, "the labelled stack must not grow Node");
        assert!(
            node <= NODE_NOW,
            "a node is {node} bytes, over its budget of {NODE_NOW}: a chip pays this for every widget"
        );
    }
}
