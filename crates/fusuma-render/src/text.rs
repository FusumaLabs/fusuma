//! Text style. A vector backend picks the font; `size` is its em size in logical pixels.

use crate::color::Color;
use crate::geometry::Size;

/// The half-open bounds of nonzero glyph-mask coverage in device pixels.
///
/// Coordinates are signed, so ink to the left of or above a text anchor is representable.
/// These bounds are not clipped to the surface or the renderer's clip, and do not account for
/// compositing or opacity rounding. They are not necessarily the set of pixels that change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextInkBounds {
    /// Inclusive left edge.
    pub left: i64,
    /// Inclusive top edge.
    pub top: i64,
    /// Exclusive right edge.
    pub right: i64,
    /// Exclusive bottom edge.
    pub bottom: i64,
}

/// A text run's layout advance and, when there is ink, its mask-coverage bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextInkMetrics {
    /// Layout width and line height, the same quantity as [`crate::Renderer::measure_text`].
    pub advance: Size,
    /// Bounds of nonzero glyph-mask coverage; `None` means the supported run has no ink.
    pub ink: Option<TextInkBounds>,
}

/// Horizontal alignment relative to the anchor point of `draw_text`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// The anchor is the left edge.
    #[default]
    Left,
    /// The anchor is the center.
    Center,
    /// The anchor is the right edge.
    Right,
}

/// Which font a run of text asks for. A backend that has no vector fonts (or not this one) draws its built-in
/// bitmap font instead, so asking is always safe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Font {
    /// The UI font (Inter when the `inter` font is bundled).
    #[default]
    Sans,
    /// The medium UI face; unsupported families use their real regular face.
    SansMedium,
    /// The semibold UI face; unsupported families use their real bold face.
    SansSemibold,
    /// The bold face of the UI font.
    SansBold,
    /// The fixed-width font (JetBrains Mono when bundled), for logs and code.
    Mono,
    /// The built-in bitmap font, on every backend and with no font data: three monospace sizes.
    Bitmap,
    /// The icon font (Lucide, from `fusuma-icons`, when linked): each character is an icon that fills a square as high as the
    /// line. A backend without it draws the characters with the bitmap font.
    Icons,
}

/// Default vector-text line height for an em size, in logical pixels: 125%, rounded up.
///
/// This saturates at `u32::MAX`. Fallback runs may make a line taller. Bitmap and atlas
/// backends use their available discrete sizes instead; icon fonts use their square size.
#[must_use]
pub const fn default_text_line_height(font_size: u32) -> u32 {
    font_size.saturating_add(font_size.div_ceil(4))
}

/// How to draw a run of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStyle {
    /// Font em in logical pixels for runtime vector text; its default line height is
    /// [`default_text_line_height`]. Bitmap and atlas backends choose a discrete size;
    /// icons use this value for the side of their square.
    pub size: u32,
    /// Text color.
    pub color: Color,
    /// Alignment around the anchor.
    pub align: Align,
    /// Which font.
    pub font: Font,
    /// For an icon asked to be filled: the colour of the details cut out of the fill (the inside of a house's door, an
    /// info icon's `i`), which is the colour behind it. Without one an icon with such details is not filled in.
    pub knockout: Option<Color>,
}

impl TextStyle {
    /// Left-aligned text with an em of `size` pixels in `color`.
    #[must_use]
    pub const fn new(size: u32, color: Color) -> Self {
        Self {
            size,
            color,
            align: Align::Left,
            font: Font::Sans,
            knockout: None,
        }
    }

    /// The same style in another font.
    #[must_use]
    pub const fn font(self, font: Font) -> Self {
        Self { font, ..self }
    }

    /// The same style with the colour behind it, for the details of a filled icon (see [`knockout`](Self::knockout)).
    #[must_use]
    pub const fn knockout(self, knockout: Color) -> Self {
        Self {
            knockout: Some(knockout),
            ..self
        }
    }

    /// The same style with another alignment.
    #[must_use]
    pub const fn aligned(self, align: Align) -> Self {
        Self { align, ..self }
    }
}

/// The left edge of a run `width` pixels wide for an anchor at `x`.
#[must_use]
pub fn left_edge(x: i32, width: u32, align: Align) -> i32 {
    let w = i64::from(width);
    let dx = match align {
        Align::Left => 0,
        Align::Center => w / 2,
        Align::Right => w,
    };
    (i64::from(x) - dx).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_line_height_rounds_up_and_saturates() {
        assert_eq!(default_text_line_height(0), 0);
        assert_eq!(default_text_line_height(1), 2);
        assert_eq!(default_text_line_height(15), 19);
        assert_eq!(default_text_line_height(16), 20);
        assert_eq!(default_text_line_height(20), 25);
        assert_eq!(default_text_line_height(u32::MAX), u32::MAX);
    }

    #[test]
    fn alignment_moves_the_left_edge() {
        assert_eq!(left_edge(100, 40, Align::Left), 100);
        assert_eq!(left_edge(100, 40, Align::Center), 80);
        assert_eq!(left_edge(100, 40, Align::Right), 60);
        assert_eq!(left_edge(i32::MIN, 40, Align::Right), i32::MIN);
    }

    #[test]
    fn style_builders() {
        let s = TextStyle::new(16, Color::WHITE).aligned(Align::Center);
        assert_eq!((s.size, s.align), (16, Align::Center));
        assert_eq!(TextStyle::new(8, Color::BLACK).align, Align::Left);
    }

    #[test]
    fn a_style_defaults_to_the_sans_font_and_can_change_it() {
        let s = TextStyle::new(20, Color::WHITE);
        assert_eq!(s.font, Font::Sans);
        assert_eq!(s.font(Font::Mono).font, Font::Mono);
        assert_eq!(s.font(Font::Bitmap).size, 20, "the rest is kept");
        assert_eq!(Font::default(), Font::Sans);
    }
}
