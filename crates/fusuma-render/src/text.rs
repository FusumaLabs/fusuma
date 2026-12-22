//! Text style. A backend picks the font; `size` is the line height in pixels it should aim for.

use crate::color::Color;
use crate::geometry::Size;

/// The half-open bounds of nonzero glyph-mask coverage in the caller's coordinates.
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

/// How to draw a run of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStyle {
    /// Requested line height in pixels; backends use the closest font they have.
    pub size: u32,
    /// Requested vector font size in pixels per em, independently of [`size`](Self::size).
    /// `None` uses the backend's usual size for the requested line height. Bitmap and icon
    /// backends may use their closest available size instead.
    pub font_size: Option<u32>,
    /// Additional nonnegative letter spacing in 1/64 pixels; 64 is one pixel.
    /// Applied with an explicit [`font_size`](Self::font_size); ignored when it is `None`.
    /// Backends that cannot shape spaced text use the same fallback for measurement and paint.
    pub tracking_64: u16,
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
    /// Left-aligned text of `size` pixels in `color`.
    #[must_use]
    pub const fn new(size: u32, color: Color) -> Self {
        Self {
            size,
            font_size: None,
            tracking_64: 0,
            color,
            align: Align::Left,
            font: Font::Sans,
            knockout: None,
        }
    }

    /// Independent font em size and letter spacing, keeping the requested line height.
    /// `font_size` must be nonzero for vector text; tracking is in 1/64 pixels.
    #[must_use]
    pub const fn typography(self, font_size: u32, tracking_64: u16) -> Self {
        Self {
            font_size: Some(font_size),
            tracking_64,
            ..self
        }
    }

    /// The same style with another foreground colour.
    #[must_use]
    pub const fn colored(self, color: Color) -> Self {
        Self { color, ..self }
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

    #[test]
    fn explicit_typography_keeps_line_height_and_survives_style_changes() {
        let base = TextStyle::new(22, Color::BLACK);
        assert_eq!((base.font_size, base.tracking_64), (None, 0));
        let style = base
            .typography(17, 24)
            .font(Font::SansMedium)
            .colored(Color::WHITE);
        assert_eq!(
            (style.size, style.font_size, style.tracking_64),
            (22, Some(17), 24)
        );
        assert_eq!((style.font, style.color), (Font::SansMedium, Color::WHITE));
        assert_eq!(style.aligned(Align::Right).tracking_64, 24);
    }
}
