#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

pub use fusuma_fonts::{Face, FontSet};
use fusuma_render::{Font, Size, default_text_line_height};
use parley::editing::{Cursor, Selection};
use parley::fontique::Blob;
use parley::layout::Affinity;
use parley::{
    FontContext, FontFamily, FontFamilyName, FontWeight, LayoutContext, LineHeight,
    PositionedLayoutItem, StyleProperty,
};

pub use parley::FontData;

/// How many measurements and layouts are remembered. Layout and painting ask for the same strings every frame: a
/// gallery page has a few hundred (48 made every page lay all of its text out again each frame). It forgets the oldest
/// first.
const CACHE: usize = 1024;

/// FNV-1a, for the cache's index: no seed, no allocation.
struct Fnv(u64);

impl core::hash::Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// What the cache files `text` in `font` with these metrics under.
fn key_hash(text: &str, font: Font, metrics: Request) -> u64 {
    use core::hash::{Hash, Hasher};
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    text.hash(&mut h);
    font.hash(&mut h);
    metrics.hash(&mut h);
    h.finish()
}

/// A glyph, placed relative to the top left of its text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// The glyph's index in its font.
    pub id: u32,
    /// Distance from the left of the text, in pixels.
    pub x: f32,
    /// Distance of the baseline from the top of the text, in pixels.
    pub y: f32,
}

/// A run of glyphs in one font at one size.
#[derive(Clone, Debug)]
pub struct Run {
    /// The font data.
    pub font: FontData,
    /// The font size in pixels per em.
    pub size: f32,
    /// The glyphs.
    pub glyphs: Vec<Glyph>,
}

/// Text laid out into lines: its measured size and what to draw.
#[derive(Clone, Debug)]
pub struct Laid {
    /// The width and total line-box height, in whole pixels.
    pub size: Size,
    /// The glyph runs.
    pub runs: Vec<Run>,
}

/// One run's actual face and glyph counts, for opt-in font diagnostics.
///
/// This is not a classification of why a face was selected. In particular, a face
/// different from a reference face can be a different weight or script face, not
/// necessarily an added fallback. Glyph zero is usually `.notdef`, but its presence
/// is not a count of missing Unicode characters or proof that visible ink is absent.
#[derive(Clone, Copy, Debug)]
pub struct FontRunDiagnostic<'a> {
    /// Actual font bytes and collection-face index used to shape this run.
    pub font: &'a FontData,
    /// Whether the actual font's blob id and collection index both match the supplied reference.
    pub matches_reference: bool,
    /// Number of shaped glyphs, not characters or graphemes.
    pub glyphs: usize,
    /// Number of shaped glyphs with id zero.
    pub notdef_glyphs: usize,
}

impl Laid {
    /// Reports each already-shaped glyph run, in the same visual/line order as `runs`.
    ///
    /// `reference` can be a face obtained from a representative run in this engine;
    /// callers decide what comparison is meaningful. Equality uses both blob identity
    /// and collection-face index, not a family name or a byte-content hash. Blob IDs
    /// are process-local resource identities: independently registered copies of the
    /// same file may have different IDs. This does not explain the reason for font
    /// choice, identify variable-font instances, or provide source-byte ranges. It performs
    /// no shaping or allocation, and does not change the layout cache. Empty layouts
    /// yield no reports.
    pub fn font_diagnostics<'a>(
        &'a self,
        reference: &FontData,
    ) -> impl Iterator<Item = FontRunDiagnostic<'a>> + 'a {
        let identity = (reference.data.id(), reference.index);
        self.runs.iter().map(move |run| FontRunDiagnostic {
            font: &run.font,
            matches_reference: (run.font.data.id(), run.font.index) == identity,
            glyphs: run.glyphs.len(),
            notdef_glyphs: run.glyphs.iter().filter(|glyph| glyph.id == 0).count(),
        })
    }
}

/// `v` rounded up to a whole pixel, at least 0. `f32::ceil` is not in `core`, so this does it by hand.
fn ceil_px(v: f32) -> u32 {
    if v.is_nan() || v <= 0.0 {
        return 0;
    }
    let whole = v as u32;
    if (whole as f32) < v {
        whole.saturating_add(1)
    } else {
        whole
    }
}

/// Explicit text sizing in logical pixels: the font's em and a separate line height.
///
/// Both values must be nonzero. Parley positions the baseline using the font metrics and
/// distributes leading above and below the text; with a short line, glyphs may overflow the box.
/// This is for vector text, not the bitmap or icon fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextMetrics {
    /// Font size in pixels per em.
    pub font_size: u32,
    /// Requested line height in pixels.
    pub line_height: u32,
}

impl TextMetrics {
    /// Explicit font size and line height, in logical pixels.
    #[must_use]
    pub const fn new(font_size: u32, line_height: u32) -> Self {
        Self {
            font_size,
            line_height,
        }
    }
}

/// Explicit vector-text metrics with additional nonnegative letter spacing.
///
/// `tracking_64` is in 1/64 logical pixels; 64 means one pixel. Parley applies spacing
/// in visual order to shaped atoms and disables optional ligatures for nonzero spacing.
/// Quantized layout can round fractional values. Negative tracking is not supported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextSpacing {
    /// Explicit font size and line height.
    pub metrics: TextMetrics,
    /// Additional spacing in 1/64 logical pixels.
    pub tracking_64: u16,
}

impl TextSpacing {
    /// Add nonnegative tracking, in 1/64 logical pixels, to explicit metrics.
    #[must_use]
    pub const fn new(metrics: TextMetrics, tracking_64: u16) -> Self {
        Self {
            metrics,
            tracking_64,
        }
    }

    const fn request(self) -> Request {
        if self.tracking_64 == 0 {
            Request::Explicit(self.metrics)
        } else {
            Request::Spaced(self)
        }
    }
}

/// The paths are kept distinct even when their numeric sizes coincide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Request {
    Default(u32),
    Explicit(TextMetrics),
    Spaced(TextSpacing),
}

impl Request {
    fn valid(self, font: Font) -> bool {
        match self {
            Self::Default(size) => size != 0,
            Self::Explicit(metrics) | Self::Spaced(TextSpacing { metrics, .. }) => {
                font != Font::Icons && metrics.font_size != 0 && metrics.line_height != 0
            }
        }
    }

    fn em(self) -> f32 {
        match self {
            Self::Default(size) => size as f32,
            Self::Explicit(metrics) | Self::Spaced(TextSpacing { metrics, .. }) => {
                metrics.font_size as f32
            }
        }
    }

    fn height(self, icons: bool) -> u32 {
        match self {
            Self::Default(size) if icons => size,
            Self::Default(size) => default_text_line_height(size),
            Self::Explicit(metrics) | Self::Spaced(TextSpacing { metrics, .. }) => {
                metrics.line_height
            }
        }
    }
}

/// What a cache entry is the answer to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    text: String,
    font: Font,
    metrics: Request,
}

/// Fonts registered, text laid out and measured, with a cache. One per renderer (it is not shared).
pub struct TextEngine {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    /// Which linked family fills each role.
    set: FontSet,
    /// The families of the fonts added with [`add_fallback`](Self::add_fallback), in order: what a character the role's
    /// family has not (an emoji, another script) is drawn with.
    fallbacks: Vec<String>,
    cache: Vec<(Key, Option<Laid>)>,
    /// Where each entry of `cache` is, by [`key_hash`] (two keys with one hash: the later one is found, the other made
    /// again), and the entry replaced next once it is full.
    index: BTreeMap<u64, usize>,
    next: usize,
}

impl core::fmt::Debug for TextEngine {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TextEngine")
            .field("set", &self.set)
            .field("cached", &self.cache.len())
            .finish_non_exhaustive()
    }
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// The face a font role asks for; the bitmap font is not this engine's, and the icons are `fusuma-icons`'.
const fn face(font: Font) -> Option<Face> {
    match font {
        Font::Sans => Some(Face::Sans),
        Font::SansMedium => Some(Face::SansMedium),
        Font::SansSemibold => Some(Face::SansSemibold),
        Font::SansBold => Some(Face::SansBold),
        Font::Mono => Some(Face::Mono),
        Font::Icons | Font::Bitmap => None,
    }
}

impl TextEngine {
    /// An engine with every font file the build linked registered, drawing the default set
    /// ([`FontSet::default_set`]). The font data is used where it is (it is `'static`), not copied.
    #[must_use]
    pub fn new() -> Self {
        let mut fonts = FontContext::new();
        for f in fusuma_fonts::files() {
            let blob: Blob<u8> = Blob::new(Arc::new(f.data));
            fonts.collection.register_fonts(blob, None);
        }
        #[cfg(feature = "icons")]
        fonts
            .collection
            .register_fonts(Blob::new(Arc::new(fusuma_icons::FONT)), None);
        Self {
            fonts,
            layouts: LayoutContext::new(),
            set: FontSet::default_set(),
            fallbacks: Vec::new(),
            cache: Vec::new(),
            index: BTreeMap::new(),
            next: 0,
        }
    }

    /// Draws the roles with `set`'s families from now on.
    pub fn set_fonts(&mut self, set: FontSet) {
        if set != self.set {
            self.set = set;
            self.cache.clear();
            self.index.clear();
            self.next = 0;
        }
    }

    /// Adds the font file `data` (a font or a collection) behind every role: a character the role's family has not is
    /// looked for in it, the fonts added first first. What an app does for emoji: a colour font (COLR) added here
    /// draws them in colour where the renderer can. False when the data holds no font.
    pub fn add_fallback(&mut self, data: &'static [u8]) -> bool {
        let added = self
            .fonts
            .collection
            .register_fonts(Blob::new(Arc::new(data)), None);
        let mut any = false;
        for (family, _) in added {
            if let Some(name) = self.fonts.collection.family_name(family) {
                if !self.fallbacks.iter().any(|f| f == name) {
                    self.fallbacks.push(name.into());
                }
                any = true;
            }
        }
        // What was laid out before may now find its characters.
        self.cache.clear();
        self.index.clear();
        self.next = 0;
        any
    }

    /// The families the roles are drawn with.
    #[must_use]
    pub const fn fonts(&self) -> &FontSet {
        &self.set
    }

    /// The family name and weight that draw `font`, if a family fills its role.
    fn spec(&self, font: Font) -> Option<(&'static str, f32)> {
        #[cfg(feature = "icons")]
        if font == Font::Icons {
            return Some((fusuma_icons::FONT_FAMILY, 400.0));
        }
        let (_, file) = self.set.file(face(font)?)?;
        Some((file.family, f32::from(file.weight)))
    }

    /// Whether `font` can be laid out here: a bitmap font never can (a backend draws that itself), and a
    /// vector font only when its cargo feature bundled it.
    #[must_use]
    pub fn has(&self, font: Font) -> bool {
        self.spec(font).is_some()
    }

    /// Lays out `text` with em `size` and the default 125% vector line height.
    /// Icons retain their square size. Returns `None` when the requested font is
    /// unavailable, for the caller to use its bitmap font. Cached.
    pub fn layout(&mut self, text: &str, font: Font, size: u32) -> Option<&Laid> {
        self.layout_request(text, font, Request::Default(size))
    }

    /// Lays out vector text using an explicit em size and absolute line height.
    ///
    /// Returns `None` for zero metrics, unavailable fonts, bitmap fonts and icons. Each
    /// Parley line uses the requested height and its metric-derived baseline, with leading
    /// divided above and below the text (and quantized by Parley). Mixed fallback runs may
    /// enlarge a line. Ink can extend outside the line box, particularly for a short line;
    /// this method does not clip it. Newlines may produce several lines. Cached separately
    /// from [`layout`](Self::layout).
    pub fn layout_with_metrics(
        &mut self,
        text: &str,
        font: Font,
        metrics: TextMetrics,
    ) -> Option<&Laid> {
        self.layout_request(text, font, Request::Explicit(metrics))
    }

    /// Lays out vector text with explicit metrics and nonnegative letter spacing.
    ///
    /// Zero spacing is exactly the existing [`layout_with_metrics`](Self::layout_with_metrics)
    /// request. Otherwise Parley shapes and spaces atoms in visual order, including for
    /// bidirectional text; it may disable optional ligatures. The line box and unsupported
    /// font rules are the same as for explicit metrics.
    pub fn layout_with_spacing(
        &mut self,
        text: &str,
        font: Font,
        spacing: TextSpacing,
    ) -> Option<&Laid> {
        self.layout_request(text, font, spacing.request())
    }

    fn layout_request(&mut self, text: &str, font: Font, metrics: Request) -> Option<&Laid> {
        let (family, weight) = self.spec(font)?;
        if !metrics.valid(font) {
            return None;
        }
        // Found by its hash without making a key (a hit asks the allocator for nothing); made only for a new layout.
        let hash = key_hash(text, font, metrics);
        let found = self.index.get(&hash).copied().filter(|&i| {
            let k = &self.cache[i].0;
            k.font == font && k.metrics == metrics && k.text == text
        });
        let at = match found {
            Some(i) => i,
            None => {
                let laid = self.build(text, family, weight, metrics, font == Font::Icons);
                let key = Key {
                    text: text.into(),
                    font,
                    metrics,
                };
                let at = if self.cache.len() < CACHE {
                    self.cache.push((key, laid));
                    self.cache.len() - 1
                } else {
                    // The oldest goes, and its place in the index (if it is still its own).
                    let at = self.next;
                    self.next = (self.next + 1) % CACHE;
                    let old = &self.cache[at].0;
                    let old = key_hash(&old.text, old.font, old.metrics);
                    if self.index.get(&old) == Some(&at) {
                        self.index.remove(&old);
                    }
                    self.cache[at] = (key, laid);
                    at
                };
                self.index.insert(hash, at);
                at
            }
        };
        self.cache[at].1.as_ref()
    }

    /// The size of `text` in `font` at em `size`; `None` as for [`layout`](Self::layout).
    pub fn measure(&mut self, text: &str, font: Font, size: u32) -> Option<Size> {
        self.layout(text, font, size).map(|l| l.size)
    }

    /// Measures vector text with explicit metrics, as in [`layout_with_metrics`](Self::layout_with_metrics).
    pub fn measure_with_metrics(
        &mut self,
        text: &str,
        font: Font,
        metrics: TextMetrics,
    ) -> Option<Size> {
        self.layout_with_metrics(text, font, metrics)
            .map(|l| l.size)
    }

    /// Measures the same layout as [`layout_with_spacing`](Self::layout_with_spacing).
    pub fn measure_with_spacing(
        &mut self,
        text: &str,
        font: Font,
        spacing: TextSpacing,
    ) -> Option<Size> {
        self.layout_with_spacing(text, font, spacing)
            .map(|l| l.size)
    }

    /// Shapes `text` on one line: bidirectional text is put in visual order and clusters are shaped by the font.
    fn shape(
        &mut self,
        text: &str,
        family: &'static str,
        weight: f32,
        metrics: Request,
        icons: bool,
    ) -> parley::Layout<()> {
        let em = metrics.em();
        let mut b = self
            .layouts
            .ranged_builder(&mut self.fonts, text, 1.0, true);
        b.push_default(StyleProperty::FontSize(em));
        let line_height = match metrics {
            Request::Default(_) if icons => None,
            Request::Default(size) => Some(default_text_line_height(size)),
            Request::Explicit(metrics) | Request::Spaced(TextSpacing { metrics, .. }) => {
                Some(metrics.line_height)
            }
        };
        if let Some(line_height) = line_height {
            b.push_default(StyleProperty::LineHeight(LineHeight::Absolute(
                line_height as f32,
            )));
        }
        if let Request::Spaced(spacing) = metrics {
            b.push_default(StyleProperty::LetterSpacing(
                f32::from(spacing.tracking_64) / 64.0,
            ));
        }
        if self.fallbacks.is_empty() {
            b.push_default(StyleProperty::FontFamily(FontFamily::named(family)));
        } else {
            let stack: Vec<FontFamilyName<'_>> = core::iter::once(family)
                .chain(self.fallbacks.iter().map(String::as_str))
                .map(FontFamilyName::named)
                .collect();
            b.push_default(StyleProperty::FontFamily(FontFamily::List(stack.into())));
        }
        b.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
        let mut layout = b.build(text);
        layout.break_all_lines(None);
        layout
    }

    /// The layout the caret and selection are asked of: `None` for an icon font, a bitmap font or an empty size.
    fn shaped(&mut self, text: &str, font: Font, metrics: Request) -> Option<parley::Layout<()>> {
        if font == Font::Icons || !metrics.valid(font) {
            return None;
        }
        let (family, weight) = self.spec(font)?;
        Some(self.shape(text, family, weight, metrics, false))
    }

    /// Where a caret at byte `at` of `text` stands, in pixels from the left of the text. It follows the clusters the text was
    /// shaped into: inside a right-to-left stretch the caret sits at the right edge of the letter that comes after it, and
    /// a ligature is one stop. `at` is moved down to the start of its cluster. `None` as for [`layout`](Self::layout).
    pub fn caret_x(&mut self, text: &str, font: Font, size: u32, at: usize) -> Option<f32> {
        self.caret_x_request(text, font, Request::Default(size), at)
    }

    /// Caret x for the same explicit metrics used to paint the text.
    pub fn caret_x_with_metrics(
        &mut self,
        text: &str,
        font: Font,
        metrics: TextMetrics,
        at: usize,
    ) -> Option<f32> {
        self.caret_x_request(text, font, Request::Explicit(metrics), at)
    }

    /// Caret x for the same text and spacing used for layout and paint.
    pub fn caret_x_with_spacing(
        &mut self,
        text: &str,
        font: Font,
        spacing: TextSpacing,
        at: usize,
    ) -> Option<f32> {
        self.caret_x_request(text, font, spacing.request(), at)
    }

    fn caret_x_request(
        &mut self,
        text: &str,
        font: Font,
        metrics: Request,
        at: usize,
    ) -> Option<f32> {
        let layout = self.shaped(text, font, metrics)?;
        let cursor = Cursor::from_byte_index(&layout, at, Affinity::Downstream);
        Some(cursor.geometry(&layout, 1.0).x0 as f32)
    }

    /// The byte of `text` whose caret stands nearest to `x` pixels from the left of the text (a press on the field).
    pub fn index_at(&mut self, text: &str, font: Font, size: u32, x: f32) -> Option<usize> {
        self.index_at_request(text, font, Request::Default(size), x)
    }

    /// Byte nearest `x` for text laid out with explicit metrics, as in [`index_at`](Self::index_at).
    pub fn index_at_with_metrics(
        &mut self,
        text: &str,
        font: Font,
        metrics: TextMetrics,
        x: f32,
    ) -> Option<usize> {
        self.index_at_request(text, font, Request::Explicit(metrics), x)
    }

    /// The byte nearest `x` using the same spacing as layout.
    pub fn index_at_with_spacing(
        &mut self,
        text: &str,
        font: Font,
        spacing: TextSpacing,
        x: f32,
    ) -> Option<usize> {
        self.index_at_request(text, font, spacing.request(), x)
    }

    fn index_at_request(
        &mut self,
        text: &str,
        font: Font,
        metrics: Request,
        x: f32,
    ) -> Option<usize> {
        let layout = self.shaped(text, font, metrics)?;
        Some(Cursor::from_point(&layout, x, 0.0).index())
    }

    /// The stretches (left, right, in pixels from the left of the text) that bytes `lo..hi` cover: one for a plain
    /// selection, several where the selection crosses between left-to-right and right-to-left text.
    pub fn selection_spans(
        &mut self,
        text: &str,
        font: Font,
        size: u32,
        lo: usize,
        hi: usize,
    ) -> Option<Vec<(f32, f32)>> {
        self.selection_spans_request(text, font, Request::Default(size), lo, hi)
    }

    /// Selection spans for text laid out with explicit metrics, as in [`selection_spans`](Self::selection_spans).
    pub fn selection_spans_with_metrics(
        &mut self,
        text: &str,
        font: Font,
        metrics: TextMetrics,
        lo: usize,
        hi: usize,
    ) -> Option<Vec<(f32, f32)>> {
        self.selection_spans_request(text, font, Request::Explicit(metrics), lo, hi)
    }

    /// Selection spans for the same shaped, spaced text.
    pub fn selection_spans_with_spacing(
        &mut self,
        text: &str,
        font: Font,
        spacing: TextSpacing,
        lo: usize,
        hi: usize,
    ) -> Option<Vec<(f32, f32)>> {
        self.selection_spans_request(text, font, spacing.request(), lo, hi)
    }

    fn selection_spans_request(
        &mut self,
        text: &str,
        font: Font,
        metrics: Request,
        lo: usize,
        hi: usize,
    ) -> Option<Vec<(f32, f32)>> {
        let layout = self.shaped(text, font, metrics)?;
        let (lo, hi) = (lo.min(text.len()), hi.min(text.len()));
        let sel = Selection::new(
            Cursor::from_byte_index(&layout, lo, Affinity::Downstream),
            Cursor::from_byte_index(&layout, hi, Affinity::Downstream),
        );
        let spans: Vec<(f32, f32)> = sel
            .geometry(&layout)
            .into_iter()
            .map(|(b, _)| (b.x0 as f32, b.x1 as f32))
            .collect();
        Some(spans)
    }

    /// Lays `text` out. Icons (`icons`) fill a square as high as the line: their em is the line and their baseline
    /// its bottom, as their font draws them (Lucide stands on the baseline, one em high).
    fn build(
        &mut self,
        text: &str,
        family: &'static str,
        weight: f32,
        metrics: Request,
        icons: bool,
    ) -> Option<Laid> {
        // A filled icon's character is not in the font: it is the icon's, which the renderer fills in afterwards.
        #[cfg(feature = "icons")]
        let plain: alloc::string::String = if icons {
            text.chars()
                .map(fusuma_icons::Icon::unfilled_glyph)
                .collect()
        } else {
            text.into()
        };
        #[cfg(feature = "icons")]
        let text = plain.as_str();
        let layout = self.shape(text, family, weight, metrics, icons);
        let mut runs = Vec::new();
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let mut x = run.offset();
                let y = if icons {
                    metrics.height(icons) as f32
                } else {
                    run.baseline()
                };
                let glyphs = run
                    .glyphs()
                    .map(|g| {
                        let at = Glyph {
                            id: g.id,
                            x: x + g.x,
                            y: y - g.y,
                        };
                        x += g.advance;
                        at
                    })
                    .collect();
                runs.push(Run {
                    font: run.run().font().clone(),
                    size: run.run().font_size(),
                    glyphs,
                });
            }
        }
        // Round the layout to whole pixels and keep at least the requested line height.
        // Glyph ink can extend outside the line boxes, especially with short explicit lines.
        let width = ceil_px(layout.width());
        // An icon's line is its square, whatever the font's ascent and descent say.
        let height = if icons {
            metrics.height(icons)
        } else {
            ceil_px(layout.height()).max(metrics.height(icons))
        };
        Some(Laid {
            size: Size::new(width, height),
            runs,
        })
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn engine() -> TextEngine {
        TextEngine::new()
    }

    #[test]
    fn runtime_weights_select_the_actual_inter_files_and_cache_separately() {
        let mut e = engine();
        let set = *e.fonts();
        let text = "Settings 123";
        for (font, face, expected) in [
            (Font::Sans, Face::Sans, 400),
            (Font::SansMedium, Face::SansMedium, 500),
            (Font::SansSemibold, Face::SansSemibold, 600),
            (Font::SansBold, Face::SansBold, 700),
        ] {
            let file = set.file(face).unwrap().1;
            assert_eq!(file.weight, expected);
            let laid = e.layout(text, font, 32).unwrap();
            assert_eq!(laid.runs.len(), 1);
            assert_eq!(laid.runs[0].font.data.data(), file.data, "{font:?}");
            let size = laid.size;
            assert_eq!(e.measure(text, font, 32), Some(size));
            let metrics = TextMetrics::new(32, 40);
            let spacing = TextSpacing::new(metrics, 64);
            assert_eq!(
                e.layout_with_metrics(text, font, metrics).unwrap().runs[0]
                    .font
                    .data
                    .data(),
                file.data
            );
            assert_eq!(
                e.layout_with_spacing(text, font, spacing).unwrap().runs[0]
                    .font
                    .data
                    .data(),
                file.data
            );
            let end = e
                .caret_x_with_spacing(text, font, spacing, text.len())
                .unwrap();
            assert_eq!(
                e.index_at_with_spacing(text, font, spacing, end),
                Some(text.len())
            );
            assert!(
                !e.selection_spans_with_spacing(text, font, spacing, 0, text.len())
                    .unwrap()
                    .is_empty()
            );
        }
        let medium = e.layout(text, Font::SansMedium, 32).unwrap().runs[0]
            .font
            .data
            .data()
            .to_vec();
        let semi = e.layout(text, Font::SansSemibold, 32).unwrap().runs[0]
            .font
            .data
            .data()
            .to_vec();
        assert_ne!(medium, semi);
        let set = FontSet::choose(None, Some("roboto"), None).unwrap();
        e.set_fonts(set);
        for (font, face) in [
            (Font::SansMedium, Face::SansMedium),
            (Font::SansSemibold, Face::SansSemibold),
        ] {
            assert_eq!(
                e.layout(text, font, 32).unwrap().runs[0].font.data.data(),
                set.file(face).unwrap().1.data
            );
        }
    }

    #[test]
    fn a_character_the_role_has_not_is_found_in_a_fallback_font() {
        static COLR: &[u8] = include_bytes!("../../sumie/tests/fonts/colr_1.ttf");
        let mut e = engine();
        let text = "a\u{F0100}b";
        let before = e.layout(text, Font::Sans, 40).unwrap().runs.len();
        assert_eq!(before, 1, "one run, the missing glyph in the sans");
        assert!(e.add_fallback(COLR));
        assert!(!e.add_fallback(b"not a font"));
        let laid = e.layout(text, Font::Sans, 40).unwrap();
        assert_eq!(laid.runs.len(), 3, "sans, the fallback, sans");
        assert_eq!(laid.runs[1].font.data.data(), COLR);
        assert_ne!(laid.runs[1].glyphs[0].id, 0, "found, not the missing glyph");
        assert_ne!(laid.runs[0].font.data.data(), COLR);
    }

    #[test]
    fn the_bundled_fonts_are_available_and_the_bitmap_font_is_not_this_engines_business() {
        let e = engine();
        assert!(e.has(Font::Sans) && e.has(Font::SansBold) && e.has(Font::Mono));
        assert!(!e.has(Font::Bitmap));
    }

    #[test]
    fn text_is_proportional_and_wider_when_there_is_more_of_it() {
        let mut e = engine();
        let w = |e: &mut TextEngine, s: &str| e.measure(s, Font::Sans, 20).unwrap().w;
        assert!(
            w(&mut e, "iiii") < w(&mut e, "WWWW"),
            "an i is narrower than a W"
        );
        assert!(w(&mut e, "abcdef") > w(&mut e, "abc"));
        assert_eq!(w(&mut e, ""), 0);
    }

    #[test]
    fn the_line_is_at_least_as_high_as_asked_and_grows_with_the_size() {
        let mut e = engine();
        for size in [12, 20, 40] {
            let h = e.measure("Hxg", Font::Sans, size).unwrap().h;
            assert!(
                h >= size && h <= size + size / 4 + 2,
                "size {size}: height {h}"
            );
        }
        let (small, big) = (
            e.measure("Hello", Font::Sans, 20).unwrap(),
            e.measure("Hello", Font::Sans, 40).unwrap(),
        );
        assert!(
            big.w > small.w * 3 / 2 && big.w < small.w * 5 / 2,
            "{small:?} {big:?}"
        );
    }

    #[test]
    fn romanian_letters_become_real_glyphs_not_the_missing_glyph() {
        let mut e = engine();
        let laid = e.layout("ăâîșț ĂÂÎȘȚ", Font::Sans, 24).unwrap().clone();
        let glyphs: Vec<u32> = laid
            .runs
            .iter()
            .flat_map(|r| r.glyphs.iter().map(|g| g.id))
            .collect();
        assert!(glyphs.len() >= 10, "{} glyphs", glyphs.len());
        assert!(
            !glyphs.contains(&0),
            "glyph 0 is .notdef, the missing glyph: {glyphs:?}"
        );
    }

    #[test]
    fn bold_is_a_different_face_and_wider_than_regular() {
        let mut e = engine();
        let reg = e.measure("Settings", Font::Sans, 24).unwrap().w;
        let bold = e.measure("Settings", Font::SansBold, 24).unwrap().w;
        assert!(bold > reg, "{bold} against {reg}");
        let r = e.layout("Settings", Font::Sans, 24).unwrap().runs[0]
            .font
            .clone();
        let b = e.layout("Settings", Font::SansBold, 24).unwrap().runs[0]
            .font
            .clone();
        assert_ne!(r.data.id(), b.data.id(), "two font files");
    }

    #[test]
    fn the_mono_font_gives_every_character_the_same_width() {
        let mut e = engine();
        let w = |e: &mut TextEngine, s: &str| e.measure(s, Font::Mono, 20).unwrap().w;
        assert_eq!(w(&mut e, "iiii"), w(&mut e, "WWWW"));
        assert_eq!(w(&mut e, "abcdefgh"), 2 * w(&mut e, "abcd"));
    }

    #[test]
    fn a_role_without_a_family_is_refused_so_the_caller_uses_the_bitmap_font() {
        let mut e = engine();
        e.set_fonts(FontSet {
            mono: None,
            ..FontSet::default_set()
        });
        assert!(e.layout("x", Font::Mono, 20).is_none());
        assert!(e.measure("x", Font::Mono, 20).is_none());
        assert!(e.measure("x", Font::Sans, 20).is_some());
    }

    #[test]
    fn another_family_lays_text_out_in_its_own_glyphs_and_widths() {
        let mut e = engine();
        let inter = e.measure("Settings and more", Font::Sans, 24).unwrap();
        let font_of = |e: &mut TextEngine| {
            e.layout("Settings", Font::Sans, 24).unwrap().runs[0]
                .font
                .data
                .id()
        };
        let inter_file = font_of(&mut e);
        e.set_fonts(FontSet::choose(None, Some("roboto"), None).unwrap());
        let roboto = e.measure("Settings and more", Font::Sans, 24).unwrap();
        assert_ne!(font_of(&mut e), inter_file, "another file");
        assert_ne!(
            roboto.w, inter.w,
            "another width: Roboto is narrower than Inter"
        );
        assert_eq!(e.fonts().sans.unwrap().name, "Roboto");
    }

    #[test]
    fn pixels_round_up_and_odd_numbers_are_harmless() {
        assert_eq!(ceil_px(0.0), 0);
        assert_eq!(ceil_px(0.2), 1);
        assert_eq!(ceil_px(3.0), 3);
        assert_eq!(ceil_px(3.01), 4);
        assert_eq!(ceil_px(-5.0), 0);
        assert_eq!(ceil_px(f32::NAN), 0);
        assert_eq!(ceil_px(f32::INFINITY), u32::MAX);
    }

    #[test]
    fn a_bitmap_request_and_a_size_of_zero_are_refused() {
        let mut e = engine();
        assert!(e.layout("x", Font::Bitmap, 20).is_none());
        assert!(e.layout("x", Font::Sans, 0).is_none());
    }

    #[test]
    fn a_repeated_request_is_answered_from_the_cache_and_the_cache_is_bounded() {
        let mut e = engine();
        let a = e.layout("same", Font::Sans, 20).unwrap().size;
        let again = e.layout("same", Font::Sans, 20).unwrap().size;
        assert_eq!(a, again);
        assert_eq!(e.cache.len(), 1);
        for i in 0..(CACHE * 3) {
            let s = std::format!("text {i}");
            assert!(e.layout(&s, Font::Sans, 20).is_some());
        }
        assert_eq!(e.cache.len(), CACHE, "the oldest are forgotten");
        assert_eq!(e.index.len(), CACHE, "one place in the index for each");
        // The newest are found, the oldest made again.
        let at = e.cache.len();
        e.layout(&std::format!("text {}", CACHE * 3 - 1), Font::Sans, 20)
            .unwrap();
        assert_eq!(e.cache.len(), at);
        let before = e.next;
        e.layout("text 0", Font::Sans, 20).unwrap();
        assert_ne!(
            e.next, before,
            "forgotten: made again in the oldest's place"
        );
        // A different size or font is a different entry.
        e.layout("same", Font::Sans, 21).unwrap();
        assert_eq!(e.cache.len(), CACHE);
    }

    #[test]
    fn glyph_positions_run_left_to_right_from_the_origin_on_a_common_baseline() {
        let mut e = engine();
        let laid = e.layout("Hello", Font::Sans, 30).unwrap().clone();
        let g = &laid.runs[0].glyphs;
        assert_eq!(g.len(), 5);
        assert!(g.windows(2).all(|w| w[0].x < w[1].x), "{g:?}");
        assert!(
            g.iter()
                .all(|p| p.y == g[0].y && p.y > 0.0 && p.y < laid.size.h as f32)
        );
        assert!(g[0].x >= 0.0 && g[4].x < laid.size.w as f32);
    }

    #[test]
    fn spaces_control_characters_and_long_text_do_not_break_the_engine() {
        let mut e = engine();
        assert!(e.measure("   ", Font::Sans, 20).is_some());
        assert!(e.measure("a\tb\u{0}c\n", Font::Sans, 20).is_some());
        let long = "w".repeat(2000);
        let size = e.measure(&long, Font::Sans, 20).unwrap();
        assert!(size.w > 10_000);
    }

    const HEB: &str = "\u{5d0}\u{5d1}\u{5d2}";

    #[test]
    fn a_caret_in_left_to_right_text_stands_where_the_letters_before_it_end() {
        let mut e = engine();
        let text = "Hello world";
        let at = |e: &mut TextEngine, i| e.caret_x(text, Font::Sans, 20, i).unwrap();
        assert_eq!(at(&mut e, 0), 0.0);
        let whole = e.measure(text, Font::Sans, 20).unwrap().w as f32;
        assert!(
            (at(&mut e, text.len()) - whole).abs() < 1.0,
            "{} {whole}",
            at(&mut e, text.len())
        );
        let mut last = -1.0;
        for i in 0..=text.len() {
            let x = at(&mut e, i);
            assert!(x > last, "grows: {i} {x} {last}");
            last = x;
        }
        let w5 = e.measure("Hello", Font::Sans, 20).unwrap().w as f32;
        assert!((at(&mut e, 5) - w5).abs() < 1.5, "{} {w5}", at(&mut e, 5));
        // Past the end is the end, and a missing font is no answer.
        assert_eq!(at(&mut e, 999), at(&mut e, text.len()));
        assert_eq!(e.caret_x(text, Font::Bitmap, 20, 1), None);
        assert_eq!(e.caret_x(text, Font::Sans, 0, 1), None);
    }

    #[test]
    fn the_caret_goes_the_other_way_through_right_to_left_text() {
        let mut e = engine();
        let text = alloc::format!("abc {HEB}");
        let split = 4;
        let whole = e.measure(&text, Font::Sans, 20).unwrap().w as f32;
        let x = |e: &mut TextEngine, i| e.caret_x(&text, Font::Sans, 20, i).unwrap();
        let start_of_hebrew = x(&mut e, split);
        let end = x(&mut e, text.len());
        // The Hebrew starts at its right edge, which is the right edge of the text; its end is where it begins.
        assert!(
            (start_of_hebrew - whole).abs() < 1.5,
            "{start_of_hebrew} {whole}"
        );
        assert!(end < start_of_hebrew - 5.0, "{end} {start_of_hebrew}");
        let lead = e.measure("abc ", Font::Sans, 20).unwrap().w as f32;
        assert!((end - lead).abs() < 1.5, "{end} {lead}");
        // Through the three letters the caret walks left.
        let xs: Vec<f32> = (0..=3).map(|k| x(&mut e, split + 2 * k)).collect();
        assert!(xs.windows(2).all(|w| w[1] < w[0]), "{xs:?}");
    }

    #[test]
    fn a_press_finds_the_byte_it_is_nearest_to_also_in_right_to_left_text() {
        let mut e = engine();
        let text = alloc::format!("abc {HEB}");
        for i in [0, 2, 4, 6, 8, text.len()] {
            let x = e.caret_x(&text, Font::Sans, 20, i).unwrap();
            let back = e.index_at(&text, Font::Sans, 20, x).unwrap();
            // At a change of direction two bytes share one spot (the end of the text and the start of the Hebrew's
            // far side); the press may say either, and both stand where it was pressed.
            if i == text.len() {
                assert!([4, text.len()].contains(&back), "{back}");
                continue;
            }
            assert_eq!(back, i, "caret at {i} is at {x}");
        }
        assert_eq!(e.index_at("abc", Font::Sans, 20, -50.0), Some(0));
        assert_eq!(e.index_at("abc", Font::Sans, 20, 5000.0), Some(3));
        assert_eq!(e.index_at("", Font::Sans, 20, 3.0), Some(0));
        assert_eq!(e.index_at("abc", Font::Bitmap, 20, 3.0), None);
    }

    #[test]
    fn a_selection_is_one_stretch_in_plain_text_and_two_across_a_change_of_direction() {
        let mut e = engine();
        let one = e
            .selection_spans("Hello world", Font::Sans, 20, 2, 7)
            .unwrap();
        assert_eq!(one.len(), 1);
        let (a, b) = (
            e.caret_x("Hello world", Font::Sans, 20, 2).unwrap(),
            e.caret_x("Hello world", Font::Sans, 20, 7).unwrap(),
        );
        assert!(
            (one[0].0 - a).abs() < 1.0 && (one[0].1 - b).abs() < 1.0,
            "{one:?} {a} {b}"
        );
        let text = alloc::format!("abc {HEB} def");
        // From the middle of "abc" to the middle of the Hebrew: the bytes are one run, the pixels are not.
        let two = e.selection_spans(&text, Font::Sans, 20, 1, 6).unwrap();
        assert_eq!(two.len(), 2, "{two:?}");
        assert!(two[0].1 <= two[1].0 + 0.01, "ordered, apart: {two:?}");
        assert!(
            e.selection_spans("abc", Font::Sans, 20, 2, 2)
                .unwrap()
                .is_empty()
        );
        assert_eq!(e.selection_spans("abc", Font::Icons, 20, 0, 2), None);
    }
    #[test]
    fn explicit_metrics_keep_em_line_box_cache_and_editing_in_step() {
        let mut e = engine();
        let text = "Hello world";
        let tight = TextMetrics::new(16, 20);
        let loose = TextMetrics::new(16, 28);
        let big = TextMetrics::new(24, 28);

        // The default request must survive explicit cache entries without changing pixels or editing.
        let legacy = e.layout(text, Font::Sans, 20).unwrap().clone();
        let legacy_caret = e.caret_x(text, Font::Sans, 20, 5).unwrap();
        let a = e
            .layout_with_metrics(text, Font::Sans, tight)
            .unwrap()
            .clone();
        let b = e
            .layout_with_metrics(text, Font::Sans, loose)
            .unwrap()
            .clone();
        assert_eq!((a.size.h, b.size.h), (20, 28));
        assert_eq!(a.size.w, b.size.w);
        assert_eq!(a.runs[0].size, 16.0);
        assert_eq!(b.runs[0].size, 16.0);
        assert_eq!(a.runs[0].glyphs.len(), b.runs[0].glyphs.len());
        for (x, y) in a.runs[0].glyphs.iter().zip(&b.runs[0].glyphs) {
            assert_eq!((x.id, x.x), (y.id, y.x));
            // Four pixels of the eight-pixel leading difference go above the baseline.
            assert_eq!(y.y - x.y, 4.0);
        }
        let larger = e
            .layout_with_metrics(text, Font::Sans, big)
            .unwrap()
            .clone();
        assert_eq!(larger.runs[0].size, 24.0);
        assert!(larger.size.w > a.size.w);
        assert_eq!(
            e.measure_with_metrics(text, Font::Sans, tight),
            Some(a.size)
        );
        assert_eq!(
            e.cache.len(),
            4,
            "default and each explicit pair are distinct"
        );
        e.layout_with_metrics(text, Font::Sans, tight).unwrap();
        assert_eq!(e.cache.len(), 4, "the explicit pair is cached");
        let short = e
            .layout_with_metrics(text, Font::Sans, TextMetrics::new(16, 8))
            .unwrap()
            .clone();
        assert_eq!(short.size.h, 8);
        assert_eq!(short.runs[0].glyphs[0].y, a.runs[0].glyphs[0].y - 6.0);
        let after = e.layout(text, Font::Sans, 20).unwrap();
        assert_eq!(after.size, legacy.size);
        assert_eq!(after.runs[0].size, legacy.runs[0].size);
        assert_eq!(after.runs[0].glyphs, legacy.runs[0].glyphs);
        assert_eq!(e.caret_x(text, Font::Sans, 20, 5), Some(legacy_caret));

        let x = e.caret_x_with_metrics(text, Font::Sans, tight, 5).unwrap();
        assert_eq!(e.caret_x_with_metrics(text, Font::Sans, loose, 5), Some(x));
        assert_eq!(e.index_at_with_metrics(text, Font::Sans, tight, x), Some(5));
        let selected = e
            .selection_spans_with_metrics(text, Font::Sans, tight, 0, 5)
            .unwrap();
        assert_eq!(selected.len(), 1);
        assert!((selected[0].1 - x).abs() < 1.0, "{selected:?} {x}");
        assert_ne!(e.caret_x_with_metrics(text, Font::Sans, big, 5), Some(x));

        for metrics in [TextMetrics::new(0, 20), TextMetrics::new(16, 0)] {
            assert!(e.layout_with_metrics(text, Font::Sans, metrics).is_none());
            assert!(e.measure_with_metrics(text, Font::Sans, metrics).is_none());
            assert!(
                e.caret_x_with_metrics(text, Font::Sans, metrics, 1)
                    .is_none()
            );
            assert!(
                e.index_at_with_metrics(text, Font::Sans, metrics, 1.0)
                    .is_none()
            );
            assert!(
                e.selection_spans_with_metrics(text, Font::Sans, metrics, 0, 1)
                    .is_none()
            );
        }
        assert!(e.layout_with_metrics(text, Font::Bitmap, tight).is_none());
        assert!(e.layout_with_metrics(text, Font::Icons, tight).is_none());
        e.set_fonts(FontSet {
            mono: None,
            ..FontSet::default_set()
        });
        assert!(e.layout_with_metrics(text, Font::Mono, tight).is_none());
    }

    #[test]
    fn explicit_metrics_line_breaks_and_bidi_use_the_same_shaping() {
        let mut e = engine();
        let m = TextMetrics::new(16, 24);
        let lines = e
            .layout_with_metrics("H\nH", Font::Sans, m)
            .unwrap()
            .clone();
        assert_eq!(lines.size.h, 48);
        let glyphs: Vec<_> = lines
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .collect();
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[1].y - glyphs[0].y, 24.0);

        let text = alloc::format!("abc {HEB}");
        let start = e.caret_x_with_metrics(&text, Font::Sans, m, 4).unwrap();
        let end = e
            .caret_x_with_metrics(&text, Font::Sans, m, text.len())
            .unwrap();
        assert!(end < start - 5.0);
        let x = e.caret_x_with_metrics(&text, Font::Sans, m, 6).unwrap();
        assert_eq!(e.index_at_with_metrics(&text, Font::Sans, m, x), Some(6));
        let mixed = alloc::format!("abc {HEB} def");
        assert_eq!(
            e.selection_spans_with_metrics(&mixed, Font::Sans, m, 1, 6)
                .unwrap()
                .len(),
            2
        );
    }
    #[test]
    fn default_layout_and_caret_match_em_and_125_percent_line_height() {
        let mut e = engine();
        let text = "Hello world";
        let size = 20;
        let (family, weight) = e.spec(Font::Sans).unwrap();
        // Independently spell the new default recipe, including absolute line height.
        let mut builder = e.layouts.ranged_builder(&mut e.fonts, text, 1.0, true);
        builder.push_default(StyleProperty::FontSize(size as f32));
        builder.push_default(StyleProperty::LineHeight(LineHeight::Absolute(25.0)));
        builder.push_default(StyleProperty::FontFamily(FontFamily::named(family)));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
        let mut expected = builder.build(text);
        expected.break_all_lines(None);
        let cursor = Cursor::from_byte_index(&expected, 5, Affinity::Downstream);
        let expected_caret = cursor.geometry(&expected, 1.0).x0 as f32;
        let line = expected.lines().next().unwrap();
        let PositionedLayoutItem::GlyphRun(run) = line.items().next().unwrap() else {
            panic!("expected a glyph run")
        };
        let mut x = run.offset();
        let expected_glyphs: Vec<_> = run
            .glyphs()
            .map(|g| {
                let glyph = Glyph {
                    id: g.id,
                    x: x + g.x,
                    y: run.baseline() - g.y,
                };
                x += g.advance;
                glyph
            })
            .collect();
        let measured = Size::new(
            ceil_px(expected.width()),
            ceil_px(expected.height()).max(25),
        );
        let actual = e.layout(text, Font::Sans, size).unwrap();
        assert_eq!(actual.size, measured);
        assert_eq!(actual.runs[0].size, size as f32);
        assert_eq!(actual.runs[0].glyphs, expected_glyphs);
        assert_eq!(e.caret_x(text, Font::Sans, size, 5), Some(expected_caret));
    }

    #[cfg(feature = "icons")]
    #[test]
    fn explicit_metrics_do_not_replace_legacy_icon_square() {
        let mut e = engine();
        let icon = fusuma_icons::Icon::ALL[0].glyph();
        let mut buf = [0; 4];
        let text = icon.encode_utf8(&mut buf);
        let (family, weight) = e.spec(Font::Icons).unwrap();
        let expected = e.shape(text, family, weight, Request::Default(24), true);
        let line = expected.lines().next().unwrap();
        let PositionedLayoutItem::GlyphRun(run) = line.items().next().unwrap() else {
            panic!("expected an icon glyph run")
        };
        let glyph_y = run.glyphs().next().unwrap().y;
        let laid = e.layout(text, Font::Icons, 24).unwrap();
        assert_eq!(laid.size.h, 24);
        assert_eq!(laid.runs[0].size, 24.0);
        assert_eq!(laid.runs[0].glyphs[0].y, 24.0 - glyph_y);
        assert!(
            e.layout_with_metrics(text, Font::Icons, TextMetrics::new(16, 24))
                .is_none()
        );
    }
    #[test]
    fn explicit_metrics_cache_is_invalidated_by_font_and_fallback_changes() {
        static COLR: &[u8] = include_bytes!("../../sumie/tests/fonts/colr_1.ttf");
        let mut e = engine();
        let metrics = TextMetrics::new(16, 24);
        let text = "a\u{F0100}b";
        let first = e
            .layout_with_metrics(text, Font::Sans, metrics)
            .unwrap()
            .clone();
        assert_eq!(first.runs.len(), 1);
        assert_eq!(e.cache.len(), 1);
        assert!(e.add_fallback(COLR));
        assert!(e.cache.is_empty());
        let with_fallback = e
            .layout_with_metrics(text, Font::Sans, metrics)
            .unwrap()
            .clone();
        assert_eq!(with_fallback.runs.len(), 3);
        assert_eq!(with_fallback.runs[1].font.data.data(), COLR);
        assert!(with_fallback.runs.iter().all(|run| run.size == 16.0));
        e.set_fonts(FontSet::choose(None, Some("roboto"), None).unwrap());
        assert!(e.cache.is_empty());
        let after = e.layout_with_metrics(text, Font::Sans, metrics).unwrap();
        assert_ne!(after.runs[0].font.data.id(), first.runs[0].font.data.id());
        assert_eq!(after.runs[1].font.data.data(), COLR);
    }
    #[test]
    fn spacing_zero_reuses_explicit_and_nonzero_changes_cache_and_advances() {
        let mut e = engine();
        let text = "HHH";
        let metrics = TextMetrics::new(16, 24);
        let zero = TextSpacing::new(metrics, 0);
        let one = TextSpacing::new(metrics, 64);
        let two = TextSpacing::new(metrics, 128);
        let legacy = e.layout(text, Font::Sans, 20).unwrap().clone();
        let old_caret = e.caret_x(text, Font::Sans, 20, 1);
        let explicit = e
            .layout_with_metrics(text, Font::Sans, metrics)
            .unwrap()
            .clone();
        let zero_laid = e
            .layout_with_spacing(text, Font::Sans, zero)
            .unwrap()
            .clone();
        assert_eq!(explicit.size, zero_laid.size);
        assert_eq!(explicit.runs[0].glyphs, zero_laid.runs[0].glyphs);
        assert_eq!(
            e.cache.len(),
            2,
            "zero spacing uses the existing explicit cache key"
        );
        assert_eq!(
            e.caret_x_with_spacing(text, Font::Sans, zero, 1),
            e.caret_x_with_metrics(text, Font::Sans, metrics, 1)
        );
        assert_eq!(
            e.index_at_with_spacing(text, Font::Sans, zero, 9.0),
            e.index_at_with_metrics(text, Font::Sans, metrics, 9.0)
        );
        assert_eq!(
            e.selection_spans_with_spacing(text, Font::Sans, zero, 0, 2),
            e.selection_spans_with_metrics(text, Font::Sans, metrics, 0, 2)
        );
        let spaced = e
            .layout_with_spacing(text, Font::Sans, two)
            .unwrap()
            .clone();
        assert!(spaced.size.w > explicit.size.w);
        assert_eq!(spaced.size.h, explicit.size.h);
        assert_eq!(spaced.runs[0].size, explicit.runs[0].size);
        assert!(spaced.runs[0].glyphs[1].x > explicit.runs[0].glyphs[1].x);
        assert_eq!(spaced.runs[0].glyphs[0].y, explicit.runs[0].glyphs[0].y);
        assert!(
            e.caret_x_with_spacing(text, Font::Sans, two, 1).unwrap()
                > e.caret_x_with_spacing(text, Font::Sans, zero, 1).unwrap()
        );
        assert_eq!(
            e.measure_with_spacing(text, Font::Sans, two),
            Some(spaced.size)
        );
        e.layout_with_spacing(text, Font::Sans, one).unwrap();
        assert_eq!(
            e.cache.len(),
            4,
            "distinct nonzero tracking has distinct cache entries"
        );
        e.layout_with_spacing(text, Font::Sans, two).unwrap();
        assert_eq!(e.cache.len(), 4, "the same tracking is cached");
        let after = e.layout(text, Font::Sans, 20).unwrap();
        assert_eq!(legacy.size, after.size);
        assert_eq!(legacy.runs[0].glyphs, after.runs[0].glyphs);
        assert_eq!(e.caret_x(text, Font::Sans, 20, 1), old_caret);
        e.set_fonts(FontSet {
            mono: None,
            ..FontSet::default_set()
        });
        assert!(e.cache.is_empty());
        assert!(e.layout_with_spacing(text, Font::Mono, two).is_none());
        assert!(e.layout_with_spacing(text, Font::Bitmap, two).is_none());
        assert!(e.layout_with_spacing(text, Font::Icons, two).is_none());
        let invalid = TextSpacing::new(TextMetrics::new(0, 24), 64);
        assert!(e.layout_with_spacing(text, Font::Sans, invalid).is_none());
        assert!(e.measure_with_spacing(text, Font::Sans, invalid).is_none());
        assert!(
            e.caret_x_with_spacing(text, Font::Sans, invalid, 1)
                .is_none()
        );
        assert!(
            e.index_at_with_spacing(text, Font::Sans, invalid, 1.0)
                .is_none()
        );
        assert!(
            e.selection_spans_with_spacing(text, Font::Sans, invalid, 0, 1)
                .is_none()
        );
    }

    #[test]
    fn spacing_layout_and_editing_match_independent_parley_shapes() {
        let mut e = engine();
        let metrics = TextMetrics::new(18, 26);
        let spacing = TextSpacing::new(metrics, 96);
        let text_cases = [
            "office",
            "a\u{301}b",
            "abc אבג def",
            "H\nH",
            "",
            " \u{200d} ",
        ];
        for text in text_cases {
            let (family, weight) = e.spec(Font::Sans).unwrap();
            // Construct a separate Parley layout, not through TextEngine::shape.
            let mut b = e.layouts.ranged_builder(&mut e.fonts, text, 1.0, true);
            b.push_default(StyleProperty::FontSize(18.0));
            b.push_default(StyleProperty::LineHeight(LineHeight::Absolute(26.0)));
            b.push_default(StyleProperty::LetterSpacing(1.5));
            b.push_default(StyleProperty::FontFamily(FontFamily::named(family)));
            b.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
            let mut expected = b.build(text);
            expected.break_all_lines(None);
            let expected_size = Size::new(
                ceil_px(expected.width()),
                ceil_px(expected.height()).max(26),
            );
            let mut glyphs = Vec::new();
            for line in expected.lines() {
                for item in line.items() {
                    if let PositionedLayoutItem::GlyphRun(run) = item {
                        let mut x = run.offset();
                        for g in run.glyphs() {
                            glyphs.push(Glyph {
                                id: g.id,
                                x: x + g.x,
                                y: run.baseline() - g.y,
                            });
                            x += g.advance;
                        }
                    }
                }
            }
            let laid = e.layout_with_spacing(text, Font::Sans, spacing).unwrap();
            assert_eq!(laid.size, expected_size, "{text:?}");
            let actual: Vec<_> = laid
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter().copied())
                .collect();
            assert_eq!(actual, glyphs, "glyph positions for {text:?}");
            for at in 0..=text.len() {
                let cursor = Cursor::from_byte_index(&expected, at, Affinity::Downstream);
                let x = cursor.geometry(&expected, 1.0).x0 as f32;
                assert_eq!(
                    e.caret_x_with_spacing(text, Font::Sans, spacing, at),
                    Some(x),
                    "caret {text:?} {at}"
                );
            }
            for x in [0.0, 3.25, 20.0, 200.0] {
                assert_eq!(
                    e.index_at_with_spacing(text, Font::Sans, spacing, x),
                    Some(Cursor::from_point(&expected, x, 0.0).index()),
                    "hit {text:?} {x}"
                );
            }
            for (lo, hi) in [
                (0, text.len()),
                (1.min(text.len()), text.len().saturating_sub(1)),
            ] {
                let selection = Selection::new(
                    Cursor::from_byte_index(&expected, lo, Affinity::Downstream),
                    Cursor::from_byte_index(&expected, hi, Affinity::Downstream),
                );
                let spans: Vec<(f32, f32)> = selection
                    .geometry(&expected)
                    .into_iter()
                    .map(|(r, _)| (r.x0 as f32, r.x1 as f32))
                    .collect();
                assert_eq!(
                    e.selection_spans_with_spacing(text, Font::Sans, spacing, lo, hi),
                    Some(spans),
                    "selection {text:?} {lo}..{hi}"
                );
            }
        }
    }
    #[test]
    fn spacing_fallback_changes_invalidate_the_layout_cache() {
        static COLR: &[u8] = include_bytes!("../../sumie/tests/fonts/colr_1.ttf");
        let mut e = engine();
        let spacing = TextSpacing::new(TextMetrics::new(16, 24), 64);
        let text = "a\u{F0100}b";
        let before = e.layout_with_spacing(text, Font::Sans, spacing).unwrap();
        assert_eq!(before.runs.len(), 1);
        assert_eq!(e.cache.len(), 1);
        assert!(e.add_fallback(COLR));
        assert!(e.cache.is_empty());
        let after = e.layout_with_spacing(text, Font::Sans, spacing).unwrap();
        assert_eq!(after.runs.len(), 3);
        assert_eq!(after.runs[1].font.data.data(), COLR);
        assert_ne!(after.runs[1].glyphs[0].id, 0);
        assert!(
            e.caret_x_with_spacing(text, Font::Sans, spacing, text.len())
                .is_some()
        );
    }
    #[test]
    fn font_diagnostics_report_actual_run_faces_without_changing_cached_layouts() {
        static COLR: &[u8] = include_bytes!("../../sumie/tests/fonts/colr_1.ttf");
        let mut engine = engine();
        let primary = engine.layout("a", Font::Sans, 24).unwrap().runs[0]
            .font
            .clone();
        let metrics = TextMetrics::new(16, 24);
        let spacing = TextSpacing::new(metrics, 64);
        let text = "a\u{F0100}b";
        let legacy = engine.layout(text, Font::Sans, 24).unwrap().clone();
        let explicit = engine
            .layout_with_metrics(text, Font::Sans, metrics)
            .unwrap()
            .clone();
        let spaced = engine
            .layout_with_spacing(text, Font::Sans, spacing)
            .unwrap()
            .clone();
        assert_eq!(engine.cache.len(), 4);
        for laid in [&legacy, &explicit, &spaced] {
            let reports: Vec<_> = laid.font_diagnostics(&primary).collect();
            assert_eq!(reports.len(), 1);
            assert!(reports[0].matches_reference);
            assert!(core::ptr::eq(reports[0].font, &laid.runs[0].font));
            assert_eq!(reports[0].glyphs, laid.runs[0].glyphs.len());
            assert_eq!(
                reports[0].notdef_glyphs,
                laid.runs[0].glyphs.iter().filter(|g| g.id == 0).count()
            );
            assert!(
                reports[0].notdef_glyphs > 0,
                "the primary face lacks the test character"
            );
            let other_face = FontData::new(primary.data.clone(), primary.index ^ 1);
            assert!(
                !laid
                    .font_diagnostics(&other_face)
                    .next()
                    .unwrap()
                    .matches_reference,
                "face index is part of identity"
            );
        }
        let same_bytes_new_blob = FontData::new(
            Blob::new(Arc::new(primary.data.data().to_vec())),
            primary.index,
        );
        assert_eq!(same_bytes_new_blob.data.data(), primary.data.data());
        assert_ne!(same_bytes_new_blob.data.id(), primary.data.id());
        assert!(
            !legacy
                .font_diagnostics(&same_bytes_new_blob)
                .next()
                .unwrap()
                .matches_reference,
            "independently registered identical bytes have a different resource identity"
        );
        let fingerprint = |laid: &Laid| {
            laid.font_diagnostics(&primary)
                .map(|report| {
                    (
                        report.font.data.id(),
                        report.font.index,
                        report.matches_reference,
                        report.glyphs,
                        report.notdef_glyphs,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            fingerprint(engine.layout(text, Font::Sans, 24).unwrap()),
            fingerprint(&legacy)
        );
        assert_eq!(
            fingerprint(
                engine
                    .layout_with_metrics(text, Font::Sans, metrics)
                    .unwrap()
            ),
            fingerprint(&explicit)
        );
        assert_eq!(
            fingerprint(
                engine
                    .layout_with_spacing(text, Font::Sans, spacing)
                    .unwrap()
            ),
            fingerprint(&spaced)
        );
        assert_eq!(
            engine.cache.len(),
            4,
            "diagnostics did not add or evict cached requests"
        );
        for (now, before) in [
            (
                engine.layout(text, Font::Sans, 24).unwrap().clone(),
                &legacy,
            ),
            (
                engine
                    .layout_with_metrics(text, Font::Sans, metrics)
                    .unwrap()
                    .clone(),
                &explicit,
            ),
            (
                engine
                    .layout_with_spacing(text, Font::Sans, spacing)
                    .unwrap()
                    .clone(),
                &spaced,
            ),
        ] {
            assert_eq!(now.size, before.size);
            assert_eq!(now.runs.len(), before.runs.len());
            for (a, b) in now.runs.iter().zip(&before.runs) {
                assert_eq!(a.font, b.font);
                assert_eq!(a.size, b.size);
                assert_eq!(a.glyphs, b.glyphs);
            }
        }
        assert_eq!(engine.cache.len(), 4);
        let empty = Laid {
            size: Size::new(0, 0),
            runs: Vec::new(),
        };
        assert_eq!(empty.font_diagnostics(&primary).count(), 0);

        assert!(engine.add_fallback(COLR));
        assert!(engine.cache.is_empty());
        let after = [
            engine.layout(text, Font::Sans, 24).unwrap().clone(),
            engine
                .layout_with_metrics(text, Font::Sans, metrics)
                .unwrap()
                .clone(),
            engine
                .layout_with_spacing(text, Font::Sans, spacing)
                .unwrap()
                .clone(),
        ];
        assert_eq!(
            engine.cache.len(),
            3,
            "default, explicit and spaced remain separate"
        );
        for laid in &after {
            let reports: Vec<_> = laid.font_diagnostics(&primary).collect();
            assert_eq!(reports.len(), 3);
            assert_eq!(
                reports
                    .iter()
                    .map(|r| r.matches_reference)
                    .collect::<Vec<_>>(),
                [true, false, true]
            );
            assert_eq!(
                reports[1].font.data.data(),
                COLR,
                "the actual fallback bytes, not a role label"
            );
            assert!(reports.iter().all(|r| r.notdef_glyphs == 0));
            for (report, run) in reports.iter().zip(&laid.runs) {
                assert!(core::ptr::eq(report.font, &run.font));
                assert_eq!(report.font.index, run.font.index);
                assert_eq!(report.glyphs, run.glyphs.len());
                assert_eq!(
                    report.notdef_glyphs,
                    run.glyphs.iter().filter(|g| g.id == 0).count()
                );
            }
        }
        assert_eq!(engine.cache.len(), 3);
        engine.set_fonts(FontSet::choose(None, Some("roboto"), None).unwrap());
        assert!(engine.cache.is_empty());
        let changed = engine
            .layout_with_spacing(text, Font::Sans, spacing)
            .unwrap();
        let reports: Vec<_> = changed.font_diagnostics(&primary).collect();
        assert!(
            !reports[0].matches_reference,
            "a different primary face is not the old resource"
        );
        assert_eq!(reports[1].font.data.data(), COLR);
        assert_ne!(reports[0].font.data.id(), primary.data.id());
    }
    #[test]
    fn default_metrics_are_authoritative_for_layout_and_all_editing() {
        let mut e = engine();
        let text = "Hello world";
        let size = 15;
        let metrics = TextMetrics::new(size, 19);
        let default = e.layout(text, Font::Sans, size).unwrap().clone();
        let explicit = e
            .layout_with_metrics(text, Font::Sans, metrics)
            .unwrap()
            .clone();
        assert_eq!(default.size, explicit.size);
        assert_eq!(default.runs[0].size, 15.0);
        assert_eq!(default.runs[0].glyphs, explicit.runs[0].glyphs);
        assert_eq!(e.measure(text, Font::Sans, size), Some(default.size));
        assert_eq!(
            e.caret_x(text, Font::Sans, size, 5),
            e.caret_x_with_metrics(text, Font::Sans, metrics, 5)
        );
        assert_eq!(
            e.index_at(text, Font::Sans, size, 20.0),
            e.index_at_with_metrics(text, Font::Sans, metrics, 20.0)
        );
        assert_eq!(
            e.selection_spans(text, Font::Sans, size, 1, 8),
            e.selection_spans_with_metrics(text, Font::Sans, metrics, 1, 8)
        );
        let lines = e.layout("H\nH", Font::Sans, size).unwrap().clone();
        assert_eq!(lines.size.h, 38);
        let glyphs: Vec<_> = lines
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .collect();
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[1].y - glyphs[0].y, 19.0);
        assert!(e.layout("x", Font::Sans, 0).is_none());
        assert!(e.layout("x", Font::Bitmap, size).is_none());
    }
}
