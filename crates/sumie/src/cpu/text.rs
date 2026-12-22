//! Text at run time (feature `text`): Parley lays it out (`fusuma-text`), `skrifa` gives each glyph's outline, hinted
//! up and down as `glifo` hints it for Vello, and sumie's own filler turns it into coverage, kept by font, glyph, size
//! and sixteenth of a pixel across (the baseline on a whole pixel). A colour glyph (COLR, an emoji) is worked out by
//! [`color`](super::color) and kept with its colours.

use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;
use core::cell::RefCell;

use fusuma_render::{PathCmd, Point};
use fusuma_text::{Laid, TextEngine, TextMetrics, TextSpacing};
use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size as Ppem};
use skrifa::outline::{DrawSettings, HintingInstance, HintingOptions, OutlinePen};

use crate::raster::fill;

#[cfg(feature = "bitmap-color")]
mod bitmap;

/// How many places a glyph is drawn at within a pixel, across: Vello places glyphs at their exact `x`, and a
/// sixteenth keeps every case of the oracle within its tolerance where a quarter (`glifo`'s atlas) does not.
const STEPS: f32 = 16.0;

/// The hinting `glifo` does for Vello: up and down only (the autohinter where the font has no hints of its own), the
/// advances kept.
const HINTING: HintingOptions = HintingOptions {
    engine: skrifa::outline::Engine::AutoFallback,
    target: skrifa::outline::Target::Smooth {
        mode: skrifa::outline::SmoothMode::Lcd,
        symmetric_rendering: false,
        preserve_linear_metrics: true,
    },
};

/// Target glyph-mask count; insertion may temporarily exceed this by one.
const KEPT: usize = 4096;
/// Bound eviction work for one insertion, even when every entry was recently used.
const EVICT_PROBES: usize = 8;
/// Feature-only limit on the combined owned capacities of cached bitmap color payloads.
#[cfg(feature = "bitmap-color")]
const BITMAP_PAYLOAD_BUDGET: usize = 8 * 1024 * 1024;

/// What a mask is the coverage of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    /// The font's data (its blob's id) and its index in it.
    font: (u64, u32),
    glyph: u32,
    /// Pixels per em, in 1/64.
    ppem: u32,
    /// The sixteenth of a pixel across it starts at.
    sub: u8,
    /// For a font with colour glyphs, the text's colour (a colour glyph may paint in it); 0 for others.
    fg: u32,
}

/// A glyph's coverage: `w` by `h` values row by row, its top left `left, top` pixels from where it is placed. A
/// colour glyph has a colour for each pixel too (straight, its alpha in `alpha`); a plain one none, it is drawn in the
/// text's colour.
#[derive(Clone, Debug, Default)]
pub(super) struct Mask {
    pub left: i32,
    pub top: i32,
    pub w: u32,
    pub h: u32,
    pub alpha: Vec<u8>,
    pub colors: Vec<fusuma_render::Color>,
    /// Identity from 1 up for masks sent to the GPU; 0 for masks not assigned one. Even a bitmap that does not fit
    /// the CPU cache gets a fresh identity, so GPU atlas entries cannot alias its successor before the counter wraps.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub serial: u64,
}

/// Snapshot of the runtime glyph-mask cache, available only with `text-profile`.
///
/// Counts are per renderer and saturate at `u64::MAX`. Resetting counts leaves
/// cached entries intact. Payload bytes are current vector capacities, not
/// total heap use or high-water marks; map, queue, hints, layout, icon masks,
/// transient bitmaps, and GPU atlases are excluded.
#[cfg(feature = "text-profile")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextCacheStats {
    /// Existing mask lookups.
    pub hits: u64,
    /// Lookups which rasterized a new mask, including transient bitmaps.
    pub misses: u64,
    /// Masks removed by the count limit's clock.
    pub count_evictions: u64,
    /// Bitmap masks removed to satisfy the bitmap payload budget.
    pub bitmap_evictions: u64,
    /// Bitmap masks not retained because their payload cannot fit.
    pub bitmap_transient: u64,
    /// Current number of cached masks.
    pub entries: usize,
    /// Current total alpha and colour vector capacity in bytes.
    pub payload_bytes: usize,
    /// Current cached bitmap payload capacity in bytes.
    pub bitmap_bytes: usize,
}

/// A bounded second-chance clock: the queue contains each live key exactly once.
#[derive(Debug, Default)]
struct MaskCache {
    entries: BTreeMap<Key, CachedMask>,
    order: VecDeque<Key>,
    #[cfg(feature = "bitmap-color")]
    bitmap_bytes: usize,
    #[cfg(feature = "text-profile")]
    stats: TextCacheStats,
}

#[derive(Debug)]
struct CachedMask {
    mask: Mask,
    recent: bool,
    #[cfg(feature = "bitmap-color")]
    bitmap_bytes: usize,
}

impl MaskCache {
    #[cfg(feature = "text-profile")]
    fn snapshot(&self) -> TextCacheStats {
        let mut stats = self.stats;
        stats.entries = self.entries.len();
        stats.payload_bytes = self.entries.values().fold(0usize, |total, entry| {
            total
                .saturating_add(entry.mask.alpha.capacity())
                .saturating_add(
                    entry
                        .mask
                        .colors
                        .capacity()
                        .saturating_mul(core::mem::size_of::<fusuma_render::Color>()),
                )
        });
        #[cfg(feature = "bitmap-color")]
        {
            stats.bitmap_bytes = self.bitmap_bytes;
        }
        stats
    }

    /// Keep the original count-only clock for all masks, including feature-off builds.
    fn trim_count(&mut self) -> usize {
        let mut probes = 0;
        // At most eight probes before the next glyph, including when it is a hit.
        // One insertion may temporarily take the cache to KEPT + 1 entries.
        if self.entries.len() > KEPT {
            for probe in 0..EVICT_PROBES {
                probes += 1;
                let oldest = self.order.pop_front().expect("each cached mask is queued");
                let entry = self.entries.get_mut(&oldest).expect("queued mask exists");
                if !entry.recent || probe + 1 == EVICT_PROBES {
                    let removed = self.entries.remove(&oldest).expect("queued mask exists");
                    #[cfg(feature = "text-profile")]
                    {
                        self.stats.count_evictions = self.stats.count_evictions.saturating_add(1);
                    }
                    #[cfg(feature = "bitmap-color")]
                    {
                        self.bitmap_bytes -= removed.bitmap_bytes;
                    }
                    #[cfg(not(feature = "bitmap-color"))]
                    let _ = removed;
                    break;
                }
                entry.recent = false;
                self.order.push_back(oldest);
            }
        }
        probes
    }

    fn get_or_insert(&mut self, key: Key, make: impl FnOnce() -> Mask) -> &Mask {
        self.trim_count();
        #[cfg(feature = "text-profile")]
        if self.entries.contains_key(&key) {
            self.stats.hits = self.stats.hits.saturating_add(1);
        } else {
            self.stats.misses = self.stats.misses.saturating_add(1);
        }
        let entry = self.entries.entry(key).or_insert_with(|| {
            self.order.push_back(key);
            CachedMask {
                mask: make(),
                recent: true,
                #[cfg(feature = "bitmap-color")]
                bitmap_bytes: 0,
            }
        });
        entry.recent = true;
        &entry.mask
    }

    /// Bitmap capacity only; ordinary/COLR masks retain their existing count-only policy.
    #[cfg(feature = "bitmap-color")]
    fn bitmap_payload_from_capacities(alpha: usize, colors: usize) -> Option<usize> {
        colors
            .checked_mul(core::mem::size_of::<fusuma_render::Color>())?
            .checked_add(alpha)
    }

    #[cfg(feature = "bitmap-color")]
    fn bitmap_payload(mask: &Mask) -> Option<usize> {
        Self::bitmap_payload_from_capacities(mask.alpha.capacity(), mask.colors.capacity())
    }

    /// Make room with at most eight clock probes; don't scan or evict ordinary masks to fit a bitmap.
    #[cfg(feature = "bitmap-color")]
    fn trim_bitmap(&mut self, bytes: usize, limit: usize, remaining_probes: usize) {
        for probe in 0..remaining_probes {
            if self.bitmap_bytes <= limit.saturating_sub(bytes) {
                break;
            }
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            let entry = self.entries.get_mut(&oldest).expect("queued mask exists");
            if entry.bitmap_bytes != 0 && (!entry.recent || probe + 1 == remaining_probes) {
                let removed = self.entries.remove(&oldest).expect("queued mask exists");
                self.bitmap_bytes -= removed.bitmap_bytes;
                #[cfg(feature = "text-profile")]
                {
                    self.stats.bitmap_evictions = self.stats.bitmap_evictions.saturating_add(1);
                }
            } else {
                if entry.bitmap_bytes != 0 {
                    entry.recent = false;
                }
                self.order.push_back(oldest);
            }
        }
    }

    /// A bitmap that does not fit is borrowed only until its caller's draw callback returns.
    #[cfg(feature = "bitmap-color")]
    fn get_or_insert_bitmap<'a>(
        &'a mut self,
        key: Key,
        make: impl FnOnce() -> (Mask, bool),
        transient: &'a mut Option<Mask>,
        limit: usize,
    ) -> &'a Mask {
        let probes = self.trim_count();
        if self.entries.contains_key(&key) {
            #[cfg(feature = "text-profile")]
            {
                self.stats.hits = self.stats.hits.saturating_add(1);
            }
            let entry = self.entries.get_mut(&key).expect("key exists");
            entry.recent = true;
            return &entry.mask;
        }
        let (mask, is_bitmap) = make();
        if !is_bitmap {
            return self.get_or_insert(key, || mask);
        }
        #[cfg(feature = "text-profile")]
        {
            self.stats.misses = self.stats.misses.saturating_add(1);
        }
        let Some(bytes) = Self::bitmap_payload(&mask) else {
            #[cfg(feature = "text-profile")]
            {
                self.stats.bitmap_transient = self.stats.bitmap_transient.saturating_add(1);
            }
            *transient = Some(mask);
            return transient.as_ref().expect("transient mask just set");
        };
        if bytes <= limit {
            self.trim_bitmap(bytes, limit, EVICT_PROBES - probes);
        }
        if bytes > limit || self.bitmap_bytes > limit - bytes {
            #[cfg(feature = "text-profile")]
            {
                self.stats.bitmap_transient = self.stats.bitmap_transient.saturating_add(1);
            }
            *transient = Some(mask);
            return transient.as_ref().expect("transient mask just set");
        }
        self.order.push_back(key);
        self.bitmap_bytes += bytes;
        self.entries.insert(
            key,
            CachedMask {
                mask,
                recent: true,
                bitmap_bytes: bytes,
            },
        );
        &self.entries.get(&key).expect("inserted mask").mask
    }
}

/// The layout engine and the glyph masks of one renderer.
#[derive(Default)]
pub(super) struct Glyphs {
    engine: RefCell<Option<TextEngine>>,
    fonts: fusuma_fonts::FontSet,
    masks: MaskCache,
    /// A hinting instance for each font and size (pixels per em in 1/64); `None` where the font cannot be hinted.
    hints: BTreeMap<((u64, u32), u32), Option<HintingInstance>>,
    /// Whether each font met has colour glyphs.
    colored: BTreeMap<(u64, u32), bool>,
    /// The fonts added behind every role ([`TextEngine::add_fallback`]), given to the engine when it is made.
    fallbacks: Vec<&'static [u8]>,
    /// The masks of plain stroked icons, by icon character and size.
    #[cfg(feature = "icons")]
    icons: BTreeMap<(char, u32), Mask>,
    /// The serial the last mask kept was given.
    serial: u64,
}

impl core::fmt::Debug for Glyphs {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Glyphs")
            .field("masks", &self.masks.entries.len())
            .finish_non_exhaustive()
    }
}

/// Selects the same legacy or explicit layout for measuring and painting.
#[derive(Clone, Copy)]
pub(super) enum LayoutSize {
    Legacy(u32),
    Explicit(TextMetrics),
    Spaced(TextSpacing),
}

impl LayoutSize {
    /// A legacy style retains its old line-height-derived em. Explicit styles use the
    /// same request for measuring, painting, ink and editing.
    pub(super) fn from_style(style: &fusuma_render::TextStyle) -> Self {
        match style.font_size {
            Some(em) => Self::Spaced(TextSpacing::new(
                TextMetrics::new(em, style.size),
                style.tracking_64,
            )),
            None => Self::Legacy(style.size),
        }
    }

    pub(super) fn measure(
        self,
        e: &mut TextEngine,
        text: &str,
        font: fusuma_render::Font,
    ) -> Option<fusuma_render::Size> {
        match self {
            Self::Legacy(size) => e.measure(text, font, size),
            Self::Explicit(metrics) => e.measure_with_metrics(text, font, metrics),
            Self::Spaced(spacing) => e.measure_with_spacing(text, font, spacing),
        }
    }

    pub(super) fn caret(
        self,
        e: &mut TextEngine,
        text: &str,
        font: fusuma_render::Font,
        at: usize,
    ) -> Option<f32> {
        match self {
            Self::Legacy(size) => e.caret_x(text, font, size, at),
            Self::Explicit(metrics) => e.caret_x_with_metrics(text, font, metrics, at),
            Self::Spaced(spacing) => e.caret_x_with_spacing(text, font, spacing, at),
        }
    }

    pub(super) fn index(
        self,
        e: &mut TextEngine,
        text: &str,
        font: fusuma_render::Font,
        x: f32,
    ) -> Option<usize> {
        match self {
            Self::Legacy(size) => e.index_at(text, font, size, x),
            Self::Explicit(metrics) => e.index_at_with_metrics(text, font, metrics, x),
            Self::Spaced(spacing) => e.index_at_with_spacing(text, font, spacing, x),
        }
    }

    pub(super) fn selection(
        self,
        e: &mut TextEngine,
        text: &str,
        font: fusuma_render::Font,
        lo: usize,
        hi: usize,
    ) -> Option<Vec<(f32, f32)>> {
        match self {
            Self::Legacy(size) => e.selection_spans(text, font, size, lo, hi),
            Self::Explicit(metrics) => e.selection_spans_with_metrics(text, font, metrics, lo, hi),
            Self::Spaced(spacing) => e.selection_spans_with_spacing(text, font, spacing, lo, hi),
        }
    }
}

/// A glyph to draw: its mask, and the device pixel its place starts at.
pub(super) struct Placed<'a> {
    pub at: (i64, i64),
    pub mask: &'a Mask,
}

impl Glyphs {
    #[cfg(feature = "text-profile")]
    pub(super) fn cache_stats(&self) -> TextCacheStats {
        self.masks.snapshot()
    }

    #[cfg(feature = "text-profile")]
    pub(super) fn reset_cache_stats(&mut self) {
        self.masks.stats = TextCacheStats::default();
    }

    pub(super) fn new(fonts: fusuma_fonts::FontSet) -> Self {
        Self {
            engine: RefCell::new(None),
            fonts,
            masks: MaskCache::default(),
            hints: BTreeMap::new(),
            colored: BTreeMap::new(),
            fallbacks: Vec::new(),
            #[cfg(feature = "icons")]
            icons: BTreeMap::new(),
            serial: 0,
        }
    }

    /// Uses `fonts` from now on.
    pub(super) fn set_fonts(&mut self, fonts: fusuma_fonts::FontSet) {
        self.fonts = fonts;
        if let Some(e) = self.engine.get_mut() {
            e.set_fonts(fonts);
        }
    }

    /// Adds a font behind every role (see [`TextEngine::add_fallback`]); false when `data` holds no font.
    pub(super) fn add_fallback(&mut self, data: &'static [u8]) -> bool {
        let added = self.with(|e| e.add_fallback(data));
        if added {
            self.fallbacks.push(data);
        }
        added
    }

    /// The engine, made on first use with the fonts and fallbacks given so far.
    fn make(fonts: fusuma_fonts::FontSet, fallbacks: &[&'static [u8]]) -> TextEngine {
        let mut e = TextEngine::new();
        e.set_fonts(fonts);
        for f in fallbacks {
            e.add_fallback(f);
        }
        e
    }

    /// What the engine answers, made on first use.
    pub(super) fn with<R>(&self, ask: impl FnOnce(&mut TextEngine) -> R) -> R {
        let mut slot = self.engine.borrow_mut();
        let engine = slot.get_or_insert_with(|| Self::make(self.fonts, &self.fallbacks));
        ask(engine)
    }

    /// The mask of icon `c` at `size`, made by `make` the first time.
    #[cfg(feature = "icons")]
    pub(super) fn icon(&mut self, c: char, size: u32, make: impl FnOnce() -> Mask) -> &Mask {
        if self.icons.len() > KEPT {
            self.icons.clear();
        }
        let serial = &mut self.serial;
        self.icons.entry((c, size)).or_insert_with(|| {
            *serial += 1;
            Mask {
                serial: *serial,
                ..make()
            }
        })
    }

    /// `text` laid out in `font` at `size` (from the engine's cache, not copied), when the engine has that font: `origin`
    /// gives where its top left goes from the layout (device pixels), and `each` is called with each glyph placed.
    #[cfg(test)]
    pub(super) fn draw_layout(
        &mut self,
        text: &str,
        font: fusuma_render::Font,
        size: u32,
        fg: fusuma_render::Color,
        origin: impl FnOnce(&Laid) -> Option<(f32, f32)>,
        each: impl FnMut(Placed<'_>),
    ) -> bool {
        self.draw_layout_kind(text, font, LayoutSize::Legacy(size), fg, origin, each)
    }

    /// Place the selected layout without changing the existing legacy call sites.
    pub(super) fn draw_layout_kind(
        &mut self,
        text: &str,
        font: fusuma_render::Font,
        size: LayoutSize,
        fg: fusuma_render::Color,
        origin: impl FnOnce(&Laid) -> Option<(f32, f32)>,
        each: impl FnMut(Placed<'_>),
    ) -> bool {
        let mut slot = self.engine.borrow_mut();
        let engine = slot.get_or_insert_with(|| Self::make(self.fonts, &self.fallbacks));
        let laid = match size {
            LayoutSize::Legacy(size) => engine.layout(text, font, size),
            LayoutSize::Explicit(metrics) => engine.layout_with_metrics(text, font, metrics),
            LayoutSize::Spaced(spacing) => engine.layout_with_spacing(text, font, spacing),
        };
        let Some(laid) = laid else {
            return false;
        };
        if let Some(at) = origin(laid) {
            let kept = Kept {
                masks: &mut self.masks,
                hints: &mut self.hints,
                colored: &mut self.colored,
                serial: &mut self.serial,
            };
            Self::place(kept, laid, at, fg, each);
        }
        true
    }

    /// The nonzero coverage of the same placed masks `draw_layout` would draw, before clipping.
    pub(super) fn ink_metrics(
        &mut self,
        text: &str,
        at: fusuma_render::Point,
        style: &fusuma_render::TextStyle,
        offset: (i64, i64),
    ) -> Option<fusuma_render::TextInkMetrics> {
        let advance = core::cell::Cell::new(None);
        let valid = core::cell::Cell::new(true);
        let mut ink = None;
        let mut overflow = false;
        let found = self.draw_layout_kind(
            text,
            style.font,
            LayoutSize::from_style(style),
            style.color,
            |laid| {
                advance.set(Some(laid.size));
                // draw_text returns without painting in these cases.
                if text.is_empty() || style.color.a == 0 {
                    return None;
                }
                let left = fusuma_render::left_edge(at.x, laid.size.w, style.align);
                let x = i64::from(left) + offset.0;
                let y = i64::from(at.y) + offset.1;
                // Match draw_laid's precision boundary; do not report an invented bound.
                if x.abs() > 1 << 22 || y.abs() > 1 << 22 {
                    valid.set(false);
                    return None;
                }
                Some((x as f32, y as f32))
            },
            |placed| {
                if add_mask_ink(&mut ink, placed).is_none() {
                    overflow = true;
                }
            },
        );
        if !found || !valid.get() || overflow {
            return None;
        }
        Some(fusuma_render::TextInkMetrics {
            advance: advance.get()?,
            ink,
        })
    }

    /// Each glyph of `laid` placed with its text's top left at `origin` (device pixels), in order: its mask (made
    /// when it is not kept yet) and where it goes.
    fn place(
        kept: Kept<'_>,
        laid: &Laid,
        origin: (f32, f32),
        fg: fusuma_render::Color,
        mut each: impl FnMut(Placed<'_>),
    ) {
        let Kept {
            masks,
            hints,
            colored,
            serial,
        } = kept;
        for run in &laid.runs {
            let font = (run.font.data.id(), run.font.index);
            let ppem = (run.size * 64.0 + 0.5) as u32;
            let color = *colored.entry(font).or_insert_with(|| {
                skrifa::FontRef::from_index(run.font.data.data(), run.font.index)
                    .is_ok_and(|f| skrifa::raw::TableProvider::colr(&f).is_ok())
            });
            let fg = if color {
                u32::from_be_bytes([fg.r, fg.g, fg.b, fg.a])
            } else {
                0
            };
            for g in &run.glyphs {
                let (x, y) = (origin.0 + g.x, origin.1 + g.y);
                let (px, sub, py) = snap(x, y);
                let key = Key {
                    font,
                    glyph: g.id,
                    ppem,
                    sub,
                    fg,
                };
                let make = || {
                    *serial += 1;
                    let made = if color {
                        paint_color(&run.font, g.id, run.size, sub, fg)
                    } else {
                        None
                    };
                    #[cfg(feature = "bitmap-color")]
                    let (made, is_bitmap) = if made.is_some() {
                        (made, false)
                    } else {
                        let bitmap = bitmap::paint(&run.font, g.id, run.size, sub);
                        let is_bitmap = bitmap.is_some();
                        (bitmap, is_bitmap)
                    };
                    let made = if let Some(m) = made {
                        m
                    } else {
                        let hint_key = (font, ppem);
                        if hints.len() >= KEPT && !hints.contains_key(&hint_key) {
                            hints.pop_first();
                        }
                        let hint = hints
                            .entry(hint_key)
                            .or_insert_with(|| hinting(&run.font, run.size));
                        rasterize(&run.font, g.id, run.size, sub, hint.as_ref()).unwrap_or_default()
                    };
                    let mask = Mask {
                        serial: *serial,
                        ..made
                    };
                    #[cfg(feature = "bitmap-color")]
                    {
                        (mask, is_bitmap)
                    }
                    #[cfg(not(feature = "bitmap-color"))]
                    {
                        mask
                    }
                };
                #[cfg(feature = "bitmap-color")]
                let mut transient = None;
                #[cfg(feature = "bitmap-color")]
                let mask =
                    masks.get_or_insert_bitmap(key, make, &mut transient, BITMAP_PAYLOAD_BUDGET);
                #[cfg(not(feature = "bitmap-color"))]
                let mask = masks.get_or_insert(key, make);
                if mask.w > 0 {
                    each(Placed { at: (px, py), mask });
                }
            }
        }
    }
}

/// Accumulates the actual nonzero mask samples, not the font outline or a padded mask box.
fn add_mask_ink(ink: &mut Option<fusuma_render::TextInkBounds>, placed: Placed<'_>) -> Option<()> {
    let mask = placed.mask;
    let width = usize::try_from(mask.w).ok()?;
    if width == 0 {
        return Some(());
    }
    let mut bounds: Option<(usize, usize, usize, usize)> = None;
    for (i, &alpha) in mask.alpha.iter().enumerate() {
        if alpha == 0 {
            continue;
        }
        let (x, y) = (i % width, i / width);
        bounds = Some(match bounds {
            None => (x, y, x, y),
            Some((left, top, right, bottom)) => {
                (left.min(x), top.min(y), right.max(x), bottom.max(y))
            }
        });
    }
    let Some((left, top, right, bottom)) = bounds else {
        return Some(());
    };
    let x = placed.at.0.checked_add(i64::from(mask.left))?;
    let y = placed.at.1.checked_add(i64::from(mask.top))?;
    let part = fusuma_render::TextInkBounds {
        left: x.checked_add(i64::try_from(left).ok()?)?,
        top: y.checked_add(i64::try_from(top).ok()?)?,
        right: x.checked_add(i64::try_from(right).ok()?)?.checked_add(1)?,
        bottom: y.checked_add(i64::try_from(bottom).ok()?)?.checked_add(1)?,
    };
    *ink = Some(match *ink {
        None => part,
        Some(old) => fusuma_render::TextInkBounds {
            left: old.left.min(part.left),
            top: old.top.min(part.top),
            right: old.right.max(part.right),
            bottom: old.bottom.max(part.bottom),
        },
    });
    Some(())
}

/// What [`Glyphs::place`] keeps and adds to.
struct Kept<'a> {
    masks: &'a mut MaskCache,
    hints: &'a mut BTreeMap<((u64, u32), u32), Option<HintingInstance>>,
    colored: &'a mut BTreeMap<(u64, u32), bool>,
    serial: &'a mut u64,
}

/// Colour glyph `id` of `font` (see [`color::paint`](super::color::paint)), its foreground `fg` (`0xRRGGBBAA`).
fn paint_color(font: &fusuma_text::FontData, id: u32, size: f32, sub: u8, fg: u32) -> Option<Mask> {
    let face = skrifa::FontRef::from_index(font.data.data(), font.index).ok()?;
    let [r, g, b, a] = fg.to_be_bytes();
    super::color::paint(
        &face,
        id,
        size,
        f32::from(sub) / STEPS,
        fusuma_render::Color::rgba(r, g, b, a),
    )
}

/// Where a glyph placed at `(x, y)` goes: across, the nearest sixteenth (its whole pixel and the step after it); the
/// baseline on the nearest whole pixel.
fn snap(x: f32, y: f32) -> (i64, u8, i64) {
    let steps = floor(x * STEPS + 0.5);
    (
        steps.div_euclid(STEPS as i64),
        steps.rem_euclid(STEPS as i64) as u8,
        floor(y + 0.5),
    )
}

/// `v` rounded down to a whole number (no `libm` here), within `i64`.
fn floor(v: f32) -> i64 {
    if v.is_nan() {
        return 0;
    }
    let t = v as i64;
    if (t as f32) > v { t - 1 } else { t }
}

/// The hinting instance of `font` at `size` pixels per em, if it can be hinted.
fn hinting(font: &fusuma_text::FontData, size: f32) -> Option<HintingInstance> {
    let face = skrifa::FontRef::from_index(font.data.data(), font.index).ok()?;
    HintingInstance::new(
        &face.outline_glyphs(),
        Ppem::new(size),
        LocationRef::default(),
        HINTING,
    )
    .ok()
}

/// The coverage of glyph `id` of `font` at `size` pixels per em, hinted by `hint` when there is one, its place moved
/// `sub` sixteenths of a pixel across.
fn rasterize(
    font: &fusuma_text::FontData,
    id: u32,
    size: f32,
    sub: u8,
    hint: Option<&HintingInstance>,
) -> Option<Mask> {
    let face = skrifa::FontRef::from_index(font.data.data(), font.index).ok()?;
    let glyph = face.outline_glyphs().get(skrifa::GlyphId::new(id))?;
    let mut pen = Pen {
        cmds: Vec::new(),
        off: (f32::from(sub) * (fill::SUB as f32 / STEPS), 0.0),
        lo: (i32::MAX, i32::MAX),
        hi: (i32::MIN, i32::MIN),
    };
    let settings = match hint {
        Some(h) => DrawSettings::hinted(h, false),
        None => DrawSettings::unhinted(Ppem::new(size), LocationRef::default()),
    };
    glyph.draw(settings, &mut pen).ok()?;
    pen.mask()
}

impl Pen {
    /// The coverage of the outline collected: empty when it has no point.
    fn mask(&self) -> Option<Mask> {
        // No command has no point, and a command that is not a point (a close) leaves the box as it was.
        if self.lo.0 > self.hi.0 {
            return Some(Mask::default());
        }
        // The box of whole pixels round the outline (its points bound its curves).
        let sub = fill::SUB as i32;
        let (left, top) = (self.lo.0.div_euclid(sub), self.lo.1.div_euclid(sub));
        let (right, bottom) = (self.hi.0.div_euclid(sub) + 1, self.hi.1.div_euclid(sub) + 1);
        let (w, h) = ((right - left) as u32, (bottom - top) as u32);
        if w > 2048 || h > 2048 {
            return None;
        }
        let outline = fill::Outline::fill_units(&self.cmds).ok()?;
        let mut alpha = alloc::vec![0u8; w as usize * h as usize];
        let (x0, y0) = (i64::from(left), i64::from(top));
        fill::rasterize(
            &outline,
            fill::Rule::NonZero,
            (x0, y0, i64::from(right), i64::from(bottom)),
            |y, x, run| {
                let at = (y - y0) as usize * w as usize + (x - x0) as usize;
                match run {
                    fill::Run::Solid(n) => alpha[at..at + n].fill(255),
                    fill::Run::Edge(a) => alpha[at..at + a.len()].copy_from_slice(a),
                }
            },
        )
        .ok()?;
        Some(Mask {
            left,
            top,
            w,
            h,
            alpha,
            colors: Vec::new(),
            serial: 0,
        })
    }
}

/// Collects an outline in 1/256 px, `y` down, moved by `off`, and the box of its points.
struct Pen {
    cmds: Vec<PathCmd>,
    off: (f32, f32),
    lo: (i32, i32),
    hi: (i32, i32),
}

impl Pen {
    fn pt(&mut self, x: f32, y: f32) -> Point {
        let s = fill::SUB as f32;
        let round = |v: f32| floor(v + 0.5).clamp(-(1 << 28), 1 << 28) as i32;
        let p = Point::new(round(x * s + self.off.0), round(-y * s + self.off.1));
        self.lo = (self.lo.0.min(p.x), self.lo.1.min(p.y));
        self.hi = (self.hi.0.max(p.x), self.hi.1.max(p.y));
        p
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.cmds.push(PathCmd::MoveTo(p));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.cmds.push(PathCmd::LineTo(p));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (c, p) = (self.pt(cx, cy), self.pt(x, y));
        self.cmds.push(PathCmd::QuadTo(c, p));
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b, p) = (self.pt(ax, ay), self.pt(bx, by), self.pt(x, y));
        self.cmds.push(PathCmd::CubicTo(a, b, p));
    }
    fn close(&mut self) {
        self.cmds.push(PathCmd::Close);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use fusuma_fonts::FontSet;
    use fusuma_render::{Color, Font};

    use super::*;

    /// Google's COLRv1 test glyphs (`tests/fonts/README.md`), from U+F0100.
    static COLR: &[u8] = include_bytes!("../../tests/fonts/colr_1.ttf");

    /// A glyph given to the caller: where, and its mask.
    type Drawn = ((i64, i64), Mask);

    /// `text` laid out in the sans at `size` and placed with its top left at `origin`: whether the font was there, and
    /// each glyph drawn (where, and its mask).
    fn lay(g: &mut Glyphs, text: &str, size: u32, origin: (f32, f32)) -> (bool, Vec<Drawn>) {
        let mut got = Vec::new();
        let found = g.draw_layout(
            text,
            Font::Sans,
            size,
            Color::WHITE,
            |_| Some(origin),
            |p| got.push((p.at, p.mask.clone())),
        );
        (found, got)
    }

    #[test]
    fn mask_ink_uses_nonzero_coverage_signed_offsets_and_checked_edges() {
        let mask = Mask {
            left: -2,
            top: -1,
            w: 3,
            h: 2,
            alpha: alloc::vec![0, 5, 0, 9, 0, 20],
            ..Mask::default()
        };
        let mut ink = None;
        assert_eq!(
            add_mask_ink(
                &mut ink,
                Placed {
                    at: (0, 0),
                    mask: &mask
                }
            ),
            Some(())
        );
        let expected = Some(fusuma_render::TextInkBounds {
            left: -2,
            top: -1,
            right: 1,
            bottom: 1,
        });
        assert_eq!(ink, expected);
        assert_eq!(
            add_mask_ink(
                &mut ink,
                Placed {
                    at: (7, 3),
                    mask: &mask
                }
            ),
            Some(())
        );
        let expected = Some(fusuma_render::TextInkBounds {
            left: -2,
            top: -1,
            right: 8,
            bottom: 4,
        });
        assert_eq!(ink, expected, "the bounds must union all glyphs");
        let empty = Mask {
            w: 2,
            h: 1,
            alpha: alloc::vec![0, 0],
            ..Mask::default()
        };
        assert_eq!(
            add_mask_ink(
                &mut ink,
                Placed {
                    at: (100, 100),
                    mask: &empty
                }
            ),
            Some(())
        );
        assert_eq!(
            ink, expected,
            "transparent padding must not expand the bounds"
        );
        let overflow = Mask {
            left: 1,
            w: 1,
            h: 1,
            alpha: alloc::vec![255],
            ..Mask::default()
        };
        assert_eq!(
            add_mask_ink(
                &mut ink,
                Placed {
                    at: (i64::MAX, 0),
                    mask: &overflow
                }
            ),
            None
        );
        assert_eq!(ink, expected, "overflow must not return a truncated bound");
    }

    #[test]
    fn the_text_engine_has_the_fonts_the_glyphs_were_given() {
        // No family at all: nothing to lay out in, and nothing placed. Given one later, with the engine made or not yet.
        let mut g = Glyphs::new(FontSet::NONE);
        assert!(!g.with(|e| e.has(Font::Sans)));
        assert!(!lay(&mut g, "Hi", 20, (0.0, 0.0)).0);
        g.set_fonts(FontSet::default());
        assert_eq!(g.fonts, FontSet::default());
        assert!(g.with(|e| e.has(Font::Sans)));
        let (found, got) = lay(&mut g, "Hi", 20, (0.0, 0.0));
        assert!(found && got.len() == 2);
        let mut g = Glyphs::new(FontSet::NONE);
        g.set_fonts(FontSet::default());
        assert!(g.with(|e| e.has(Font::Sans)), "before the engine is made");
    }

    #[test]
    fn a_fallback_font_is_kept_and_the_engine_made_later_has_it() {
        let mut g = Glyphs::new(FontSet::default());
        assert!(!g.add_fallback(b"not a font"));
        assert!(g.fallbacks.is_empty());
        assert!(g.add_fallback(COLR));
        assert_eq!(g.fallbacks.len(), 1);
        // A new set of glyphs given a fallback before its engine exists: the character the sans has not comes from it.
        let mut g = Glyphs::new(FontSet::default());
        g.fallbacks.push(COLR);
        let from_colr = g.with(|e| {
            let laid = e.layout("\u{F0100}", Font::Sans, 40).unwrap();
            laid.runs.iter().any(|r| r.font.data.data() == COLR)
        });
        assert!(from_colr);
    }

    #[cfg(all(feature = "png", not(feature = "bitmap-color")))]
    #[test]
    fn regression_png_alone_does_not_enable_bitmap_glyphs() {
        for font in [
            include_bytes!("../../tests/fonts/bitmap_cbdt.ttf").as_slice(),
            include_bytes!("../../tests/fonts/bitmap_sbix.ttf").as_slice(),
        ] {
            let mut glyphs = Glyphs::new(FontSet::default());
            assert!(glyphs.add_fallback(font));
            let (_, placed) = lay(&mut glyphs, "\u{f0100}", 32, (0.0, 0.0));
            assert_eq!(placed.len(), 1, "fixture must have a drawable outline");
            assert!(
                placed[0].1.colors.is_empty(),
                "png alone must not select embedded color"
            );
            assert!(placed[0].1.alpha.iter().any(|&a| a != 0));
        }
    }

    #[test]
    fn glyphs_say_how_many_masks_they_keep() {
        let mut g = Glyphs::default();
        assert_eq!(std::format!("{g:?}"), "Glyphs { masks: 0, .. }");
        lay(&mut g, "Hi", 20, (0.0, 0.0));
        assert_eq!(std::format!("{g:?}"), "Glyphs { masks: 2, .. }");
    }

    #[test]
    fn each_mask_made_has_the_next_serial_from_one_and_is_kept() {
        let mut g = Glyphs::default();
        let (_, got) = lay(&mut g, "Hi", 20, (0.0, 0.0));
        assert_eq!(got.iter().map(|g| g.1.serial).collect::<Vec<_>>(), [1, 2]);
        // The same glyphs again: the masks kept, not made again.
        let (_, again) = lay(&mut g, "Hi", 20, (0.0, 0.0));
        assert_eq!(again.iter().map(|g| g.1.serial).collect::<Vec<_>>(), [1, 2]);
        let (_, more) = lay(&mut g, "o", 20, (0.0, 0.0));
        assert_eq!(more[0].1.serial, 3);
    }

    #[test]
    fn a_mask_is_kept_by_the_size_in_sixtyfourths_of_a_pixel_of_the_em() {
        // A 20 px line is an em of 20 * 100 / 121 = 16.5289 px, which is 1057.85 sixtyfourths: 1058.
        let mut g = Glyphs::default();
        lay(&mut g, "Hi", 20, (0.0, 0.0));
        assert!(
            g.masks.entries.keys().all(|k| k.ppem == 1058),
            "{:?}",
            g.masks.entries.keys()
        );
        assert_eq!(g.hints.keys().map(|k| k.1).collect::<Vec<_>>(), [1058]);
    }

    #[test]
    fn regression_explicit_typography_reuses_only_identical_glyph_masks() {
        fn placed(g: &mut Glyphs, spacing: TextSpacing) -> Vec<((i64, i64), u64, Vec<u8>)> {
            let mut placed = Vec::new();
            assert!(g.draw_layout_kind(
                "HH",
                Font::Sans,
                LayoutSize::Spaced(spacing),
                Color::WHITE,
                |_| Some((0.0, 0.0)),
                |p| placed.push((p.at, p.mask.serial, p.mask.alpha.clone())),
            ));
            assert_eq!(placed.len(), 2);
            placed
        }

        let mut glyphs = Glyphs::default();
        let regular = TextSpacing::new(TextMetrics::new(16, 24), 0);
        let tall = TextSpacing::new(TextMetrics::new(16, 32), 0);
        let spaced = TextSpacing::new(TextMetrics::new(16, 24), 32);
        let large = TextSpacing::new(TextMetrics::new(20, 24), 0);
        let first = placed(&mut glyphs, regular);
        let taller = placed(&mut glyphs, tall);
        assert_eq!(first[0].1, taller[0].1);
        assert_eq!(first[1].1, taller[1].1);
        let shifted = placed(&mut glyphs, spaced);
        assert_ne!(
            first, shifted,
            "fractional tracking must change placement or coverage"
        );
        let fresh = placed(&mut Glyphs::default(), spaced);
        for (cached, cold) in shifted.iter().zip(&fresh) {
            assert_eq!(cached.0, cold.0);
            assert_eq!(cached.2, cold.2, "warm cache must match a cold mask");
        }
        assert_eq!(shifted, placed(&mut glyphs, spaced));
        let enlarged = placed(&mut glyphs, large);
        assert_ne!(first[0].1, enlarged[0].1, "em size changes the glyph mask");
        assert_eq!(first, placed(&mut glyphs, regular));
    }

    #[test]
    fn each_glyph_goes_where_the_origin_and_its_own_place_in_the_line_put_it() {
        let mut g = Glyphs::default();
        let mut own = Vec::new();
        let mut got = Vec::new();
        let found = g.draw_layout(
            "Hi",
            Font::Sans,
            20,
            Color::WHITE,
            |l| {
                own = l.runs[0].glyphs.clone();
                Some((10.0, 20.0))
            },
            |p| got.push(p.at),
        );
        assert!(found);
        assert_eq!(got.len(), 2);
        // The second glyph is a letter's width from the first, the baseline well below the top of the line.
        assert!(own[1].x > 5.0 && own[0].y > 8.0, "{own:?}");
        for (glyph, at) in own.iter().zip(&got) {
            let (px, _, py) = snap(10.0 + glyph.x, 20.0 + glyph.y);
            assert_eq!(*at, (px, py));
        }
        // Placed by an origin that is not there: nothing, though the font was found.
        let mut n = 0;
        let found = g.draw_layout("Hi", Font::Sans, 20, Color::WHITE, |_| None, |_| n += 1);
        assert!(found && n == 0);
    }

    #[test]
    fn a_glyph_with_nothing_to_draw_is_not_given_to_the_caller() {
        let mut g = Glyphs::default();
        assert_eq!(lay(&mut g, "a b", 20, (0.0, 0.0)).1.len(), 2, "the space");
        assert_eq!(lay(&mut g, "   ", 20, (0.0, 0.0)).1.len(), 0);
    }

    #[cfg(feature = "text-profile")]
    #[test]
    fn profile_counts_hits_misses_evictions_and_reset_without_flushing() {
        let mut cache = MaskCache::default();
        let key = |glyph| Key {
            font: (0, 0),
            glyph,
            ppem: 0,
            sub: 0,
            fg: 0,
        };
        let make = || Mask {
            alpha: alloc::vec![1, 2, 3],
            ..Mask::default()
        };
        cache.get_or_insert(key(0), make);
        cache.get_or_insert(key(0), || panic!("a hit must not rasterize"));
        let s = cache.snapshot();
        assert_eq!((s.hits, s.misses, s.entries), (1, 1, 1));
        assert!(s.payload_bytes >= 3);
        cache.stats = TextCacheStats::default();
        assert_eq!(cache.snapshot().entries, 1);
        assert_eq!(cache.snapshot().hits, 0);
        cache.get_or_insert(key(0), || panic!("reset must not flush"));
        for glyph in 1..=KEPT as u32 {
            cache.get_or_insert(key(glyph), Mask::default);
        }
        // Trimming happens before the next lookup, even when it hits.
        cache.get_or_insert(key(KEPT as u32), || panic!("last entry remains"));
        let s = cache.snapshot();
        assert_eq!(s.count_evictions, 1);
        assert_eq!(s.entries, KEPT);
        assert_eq!(s.misses, KEPT as u64);
        assert_eq!(s.hits, 2);
        cache.stats.hits = u64::MAX;
        cache.get_or_insert(key(KEPT as u32), || panic!("last entry remains"));
        assert_eq!(cache.snapshot().hits, u64::MAX, "counters saturate");
    }

    #[cfg(all(feature = "text-profile", feature = "bitmap-color"))]
    #[test]
    fn profile_counts_transient_bitmaps_and_bitmap_evictions() {
        let mut cache = MaskCache::default();
        let key = |glyph| Key {
            font: (0, 0),
            glyph,
            ppem: 0,
            sub: 0,
            fg: 0,
        };
        let make = || {
            (
                Mask {
                    alpha: alloc::vec![1; 8],
                    ..Mask::default()
                },
                true,
            )
        };
        let mut temporary = None;
        cache.get_or_insert_bitmap(key(1), make, &mut temporary, 8);
        cache.get_or_insert_bitmap(key(1), || panic!("bitmap hit"), &mut temporary, 8);
        // A single queued entry gets a second chance, then is evicted.
        cache.get_or_insert_bitmap(key(2), make, &mut temporary, 8);
        cache.get_or_insert_bitmap(key(3), make, &mut temporary, 0);
        let s = cache.snapshot();
        assert_eq!((s.hits, s.misses), (1, 3));
        assert_eq!(s.bitmap_evictions, 1);
        assert_eq!(s.bitmap_transient, 1);
        assert_eq!(s.bitmap_bytes, 8);
        assert_eq!(s.entries, 1);
    }

    #[test]
    fn regression_hot_glyph_survives_capacity_pressure() {
        let mut g = Glyphs::default();
        let (_, first) = lay(&mut g, "Hot", 20, (0.0, 0.0));
        assert_eq!(first.len(), 3);
        for glyph in 0..KEPT as u32 {
            g.masks.get_or_insert(
                Key {
                    font: (0, 0),
                    glyph,
                    ppem: 0,
                    sub: 0,
                    fg: 0,
                },
                Mask::default,
            );
        }
        let (_, after) = lay(&mut g, "Hot", 20, (0.0, 0.0));
        assert_eq!(
            first.iter().map(|g| g.1.serial).collect::<Vec<_>>(),
            after.iter().map(|g| g.1.serial).collect::<Vec<_>>()
        );
    }

    #[test]
    #[ignore = "cache frame benchmark, run by hand"]
    fn glyph_cache_cliff_distribution() {
        use std::time::Instant;
        let text = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789ΑΒΓΔЕЖЗИ";
        let hot_text = "Hot cache line 0123456789";
        for (label, sizes) in [("0.9x", 51), ("1.1x", 65), ("2x", 117)] {
            let mut glyphs = Glyphs::default();
            let (mut frames, mut hot_times) = (Vec::new(), Vec::new());
            let (mut misses, mut checksum) = (0u64, 0u64);
            for i in 0..(sizes * 3) {
                let size = 10 + (i % sizes) as u32;
                let frame_start = Instant::now();
                let (_, cold) = lay(&mut glyphs, text, size, (0.0, 0.0));
                let before = glyphs.serial;
                let hot_start = Instant::now();
                let (_, hot) = lay(&mut glyphs, hot_text, 20, (0.0, 0.0));
                let hot_us = hot_start.elapsed().as_secs_f64() * 1e6;
                let frame_us = frame_start.elapsed().as_secs_f64() * 1e6;
                if i >= sizes {
                    hot_times.push(hot_us);
                    frames.push(frame_us);
                    misses += glyphs.serial - before;
                    for (_, mask) in cold.iter().chain(&hot) {
                        for b in &mask.alpha {
                            checksum = checksum.wrapping_mul(31).wrapping_add(u64::from(*b));
                        }
                    }
                }
            }
            frames.sort_by(f64::total_cmp);
            hot_times.sort_by(f64::total_cmp);
            let stats = |samples: &[f64]| {
                (
                    samples[samples.len() / 2],
                    samples[samples.len() * 95 / 100],
                    samples[samples.len() * 99 / 100],
                    samples[samples.len() - 1],
                )
            };
            let frame = stats(&frames);
            let hot = stats(&hot_times);
            let payload: usize = glyphs
                .masks
                .entries
                .values()
                .map(|e| {
                    e.mask.alpha.capacity()
                        + e.mask.colors.capacity() * core::mem::size_of::<Color>()
                })
                .sum();
            let aux = glyphs.masks.order.capacity() * core::mem::size_of::<Key>();
            std::println!(
                "glyph {label} samples {} frame {:.1} {:.1} {:.1} {:.1} hot {:.1} {:.1} {:.1} {:.1} misses {misses} lookups {} live {} payload {payload} aux {aux} checksum {checksum:016x}",
                frames.len(),
                frame.0,
                frame.1,
                frame.2,
                frame.3,
                hot.0,
                hot.1,
                hot.2,
                hot.3,
                frames.len() * hot_text.chars().count(),
                glyphs.masks.entries.len()
            );
        }
    }

    #[cfg(feature = "bitmap-color")]
    fn bitmap_cache_key(glyph: u32) -> Key {
        Key {
            font: (123, 0),
            glyph,
            ppem: 16,
            sub: 0,
            fg: 0,
        }
    }

    #[cfg(feature = "bitmap-color")]
    fn bitmap_cache_mask(serial: u64) -> Mask {
        // Capacity is intentionally greater than length; accounting lengths would miss retained memory.
        Mask {
            w: 1,
            h: 1,
            alpha: Vec::with_capacity(17),
            colors: Vec::with_capacity(13),
            serial,
            ..Mask::default()
        }
    }

    #[cfg(feature = "bitmap-color")]
    #[test]
    fn regression_bitmap_cache_tracks_capacity_reuse_and_incremental_eviction() {
        let mut cache = MaskCache::default();
        let first = bitmap_cache_mask(101);
        let bytes = MaskCache::bitmap_payload(&first).unwrap();
        assert!(bytes >= 17 + 13 * core::mem::size_of::<fusuma_render::Color>());
        let mut temp = None;
        let m = cache.get_or_insert_bitmap(bitmap_cache_key(1), || (first, true), &mut temp, bytes);
        assert_eq!(m.serial, 101);
        assert!(temp.is_none());
        assert_eq!(cache.bitmap_bytes, bytes);
        let mut temp = None;
        let m = cache.get_or_insert_bitmap(
            bitmap_cache_key(1),
            || panic!("a cache hit must not decode"),
            &mut temp,
            bytes,
        );
        assert_eq!(m.serial, 101);
        assert_eq!(cache.bitmap_bytes, bytes);
        let mut temp = None;
        let second = bitmap_cache_mask(102);
        assert_eq!(MaskCache::bitmap_payload(&second), Some(bytes));
        let m =
            cache.get_or_insert_bitmap(bitmap_cache_key(2), || (second, true), &mut temp, bytes);
        assert_eq!(m.serial, 102);
        assert!(temp.is_none());
        assert!(!cache.entries.contains_key(&bitmap_cache_key(1)));
        assert!(cache.entries.contains_key(&bitmap_cache_key(2)));
        assert_eq!(cache.bitmap_bytes, bytes);
        assert_eq!(cache.entries.len(), cache.order.len());
    }

    #[cfg(feature = "bitmap-color")]
    #[test]
    fn regression_bitmap_budget_is_hard_even_when_clock_cannot_evict_in_eight_probes() {
        let mut cache = MaskCache::default();
        for glyph in 0..EVICT_PROBES as u32 {
            cache.get_or_insert(bitmap_cache_key(glyph), Mask::default);
        }
        let stored = bitmap_cache_mask(111);
        let bytes = MaskCache::bitmap_payload(&stored).unwrap();
        let mut temp = None;
        cache.get_or_insert_bitmap(bitmap_cache_key(100), || (stored, true), &mut temp, bytes);
        assert_eq!(cache.bitmap_bytes, bytes);
        for serial in [112, 113] {
            let mut temp = None;
            let m = cache.get_or_insert_bitmap(
                bitmap_cache_key(200),
                || (bitmap_cache_mask(serial), true),
                &mut temp,
                bytes,
            );
            assert_eq!(
                m.serial, serial,
                "an unretained glyph must receive a fresh GPU atlas identity"
            );
            assert!(temp.is_some());
            assert!(!cache.entries.contains_key(&bitmap_cache_key(200)));
            assert!(cache.bitmap_bytes <= bytes);
            // Return the clock to the same ordinary keys for the next re-decode.
            cache.order.rotate_right(EVICT_PROBES);
        }
        assert_eq!(cache.entries.len(), cache.order.len());
    }

    #[cfg(feature = "bitmap-color")]
    #[test]
    fn regression_real_unretained_bitmap_is_redrawn_with_fresh_atlas_identity() {
        let mut glyphs = Glyphs::new(FontSet::default());
        assert!(glyphs.add_fallback(include_bytes!("../../tests/fonts/bitmap_sbix.ttf")));
        for glyph in 0..EVICT_PROBES as u32 {
            glyphs
                .masks
                .get_or_insert(bitmap_cache_key(glyph), Mask::default);
        }
        // A feature-only bitmap ballast occupies almost the entire budget, behind the ordinary
        // masks in the clock. It is not drawn; its actual Vec capacity is what is accounted.
        let ballast = Mask {
            alpha: Vec::with_capacity(BITMAP_PAYLOAD_BUDGET - 256),
            ..Mask::default()
        };
        let mut temp = None;
        glyphs.masks.get_or_insert_bitmap(
            bitmap_cache_key(100),
            || (ballast, true),
            &mut temp,
            BITMAP_PAYLOAD_BUDGET,
        );
        assert!(temp.is_none());
        let used = glyphs.masks.bitmap_bytes;
        assert!(used <= BITMAP_PAYLOAD_BUDGET);
        let (_, first) = lay(&mut glyphs, "\u{f0100}", 192, (0.0, 0.0));
        assert_eq!(first.len(), 1);
        assert!(
            !first[0].1.colors.is_empty(),
            "the fallback fixture must draw a bitmap"
        );
        assert!(MaskCache::bitmap_payload(&first[0].1).unwrap() > BITMAP_PAYLOAD_BUDGET - used);
        assert_eq!(
            glyphs.masks.bitmap_bytes, used,
            "the first bitmap must be transient"
        );
        // Restore the ordinary keys at the clock front to make the repeated draw transient too.
        glyphs.masks.order.rotate_right(EVICT_PROBES);
        let (_, second) = lay(&mut glyphs, "\u{f0100}", 192, (0.0, 0.0));
        assert_eq!(second.len(), 1);
        assert_ne!(first[0].1.serial, 0);
        assert_ne!(first[0].1.serial, second[0].1.serial);
        assert_eq!(first[0].1.alpha, second[0].1.alpha);
        assert_eq!(first[0].1.colors, second[0].1.colors);
        assert_eq!(
            glyphs.masks.bitmap_bytes, used,
            "neither bitmap may enter the cache"
        );
    }

    #[cfg(feature = "bitmap-color")]
    #[test]
    fn regression_bitmap_oversize_and_capacity_overflow_never_enter_cache() {
        assert_eq!(
            MaskCache::bitmap_payload_from_capacities(usize::MAX, 1),
            None
        );
        assert_eq!(
            MaskCache::bitmap_payload_from_capacities(0, usize::MAX),
            None
        );
        assert_eq!(MaskCache::bitmap_payload_from_capacities(0, 0), Some(0));
        let mut cache = MaskCache::default();
        let mask = bitmap_cache_mask(55);
        let bytes = MaskCache::bitmap_payload(&mask).unwrap();
        let mut temp = None;
        let m =
            cache.get_or_insert_bitmap(bitmap_cache_key(1), || (mask, true), &mut temp, bytes - 1);
        assert_eq!(m.serial, 55);
        assert!(temp.is_some());
        assert_eq!(cache.bitmap_bytes, 0);
        assert!(cache.entries.is_empty());
        assert!(cache.order.is_empty());
    }

    #[cfg(feature = "bitmap-color")]
    #[test]
    fn regression_count_clock_removal_debits_bitmap_capacity() {
        let mut cache = MaskCache::default();
        let mask = bitmap_cache_mask(1);
        let bytes = MaskCache::bitmap_payload(&mask).unwrap();
        let mut temp = None;
        cache.get_or_insert_bitmap(bitmap_cache_key(0), || (mask, true), &mut temp, bytes);
        cache.entries.get_mut(&bitmap_cache_key(0)).unwrap().recent = false;
        for glyph in 1..=KEPT as u32 {
            cache.get_or_insert(bitmap_cache_key(glyph), Mask::default);
        }
        assert_eq!(cache.entries.len(), KEPT + 1);
        cache.get_or_insert(bitmap_cache_key(9000), Mask::default);
        assert_eq!(cache.bitmap_bytes, 0);
        assert!(!cache.entries.contains_key(&bitmap_cache_key(0)));
        assert_eq!(cache.entries.len(), cache.order.len());
    }

    #[test]
    fn regression_mask_cache_is_bounded_and_keeps_recent_glyphs() {
        let dummy = |glyph| Key {
            font: (0, 0),
            glyph,
            ppem: 0,
            sub: 0,
            fg: 0,
        };
        let mut g = Glyphs::default();
        let (_, a) = lay(&mut g, "e", 20, (0.0, 0.0));
        for i in 0..(KEPT as u32 * 2) {
            g.masks.get_or_insert(dummy(i), Mask::default);
            if i % 16 == 0 {
                lay(&mut g, "e", 20, (0.0, 0.0));
            }
            assert!(g.masks.entries.len() <= KEPT + 1);
            assert_eq!(g.masks.entries.len(), g.masks.order.len());
        }
        let (_, b) = lay(&mut g, "e", 20, (0.0, 0.0));
        assert_eq!(a[0].1.serial, b[0].1.serial);
    }

    #[test]
    fn regression_a_hit_at_capacity_does_not_evict_any_mask() {
        let key = |glyph| Key {
            font: (0, 0),
            glyph,
            ppem: 0,
            sub: 0,
            fg: 0,
        };
        let mut cache = MaskCache::default();
        for glyph in 0..KEPT as u32 {
            cache.get_or_insert(key(glyph), Mask::default);
        }
        cache.get_or_insert(key(0), || panic!("a cached mask is not rebuilt"));
        assert_eq!(cache.entries.len(), KEPT);
        assert_eq!(cache.order.len(), KEPT);
        assert_eq!(cache.order.front(), Some(&key(0)));
    }

    #[test]
    fn regression_evicted_key_is_recreated_without_stale_mask() {
        let key = |glyph| Key {
            font: (0, 0),
            glyph,
            ppem: 0,
            sub: 0,
            fg: 0,
        };
        let mut cache = MaskCache::default();
        for glyph in 0..=KEPT as u32 {
            cache.get_or_insert(key(glyph), || Mask {
                serial: u64::from(glyph) + 1,
                ..Mask::default()
            });
        }
        // Every entry is recent, so the eighth bounded probe is evicted.
        cache.get_or_insert(key(7), || Mask {
            serial: 99_999,
            ..Mask::default()
        });
        assert_eq!(cache.entries.get(&key(7)).unwrap().mask.serial, 99_999);
        assert_eq!(cache.entries.len(), KEPT + 1);
        assert_eq!(cache.order.len(), KEPT + 1);
    }

    #[test]
    fn regression_real_glyph_recreated_after_eviction_has_identical_coverage() {
        let mut glyphs = Glyphs::default();
        let (_, before) = lay(&mut glyphs, "H", 20, (0.0, 0.0));
        for glyph in 0..(KEPT as u32 * 2) {
            let key = Key {
                font: (0, 0),
                glyph,
                ppem: 0,
                sub: 0,
                fg: 0,
            };
            glyphs.masks.get_or_insert(key, Mask::default);
        }
        let (_, after) = lay(&mut glyphs, "H", 20, (0.0, 0.0));
        let (a, b) = (&before[0].1, &after[0].1);
        assert_ne!(a.serial, b.serial);
        assert_eq!((a.left, a.top, a.w, a.h), (b.left, b.top, b.w, b.h));
        assert_eq!(a.alpha, b.alpha);
        assert_eq!(a.colors, b.colors);
    }

    #[test]
    fn regression_hint_cache_is_bounded_when_sizes_change() {
        let mut glyphs = Glyphs::default();
        for size in 0..KEPT as u32 {
            glyphs.hints.insert(((0, 0), size), None);
        }
        lay(&mut glyphs, "A", 20, (0.0, 0.0));
        assert_eq!(glyphs.hints.len(), KEPT);
        assert!(!glyphs.hints.contains_key(&((0, 0), 0)));
        let before = glyphs.hints.keys().copied().collect::<Vec<_>>();
        lay(&mut glyphs, "B", 20, (0.0, 0.0));
        assert_eq!(glyphs.hints.keys().copied().collect::<Vec<_>>(), before);
    }

    #[cfg(feature = "icons")]
    #[test]
    fn the_icon_masks_kept_are_emptied_only_when_there_are_more_than_the_most() {
        let mut g = Glyphs::default();
        let mut made = 0;
        let mut ask = |g: &mut Glyphs, c: char, size: u32| {
            let mut fresh = false;
            let serial = g
                .icon(c, size, || {
                    fresh = true;
                    Mask::default()
                })
                .serial;
            made += u32::from(fresh);
            (fresh, serial)
        };
        // Serials count the masks made, from one.
        assert_eq!(ask(&mut g, 'a', 1), (true, 1));
        assert_eq!(ask(&mut g, 'a', 2), (true, 2));
        assert_eq!(ask(&mut g, 'a', 1), (false, 1), "kept");
        for size in 3..=KEPT as u32 {
            ask(&mut g, 'a', size);
        }
        assert_eq!(g.icons.len(), KEPT);
        // As many as the most: none goes. One more: they all go before the next is made.
        assert!(!ask(&mut g, 'a', 1).0);
        assert!(ask(&mut g, 'b', 1).0);
        assert_eq!(g.icons.len(), KEPT + 1);
        assert!(ask(&mut g, 'a', 1).0, "gone");
        assert_eq!(g.icons.len(), 1);
        assert_eq!(made as usize, KEPT + 2);
    }

    #[test]
    fn a_point_of_a_glyph_is_rounded_to_a_256th_of_a_pixel_with_y_down_and_clamped() {
        let mut pen = Pen {
            cmds: Vec::new(),
            off: (0.0, 0.0),
            lo: (i32::MAX, i32::MAX),
            hi: (i32::MIN, i32::MIN),
        };
        // One pixel is 256: x to the right, y up in the font and down here.
        assert_eq!(pen.pt(1.0, 2.0), Point::new(256, -512));
        // Rounded to the nearest, a half up: 1.5 256ths (exact in binary) is 2, -1.5 is -1; the font's y -1.5 is 1.5 down.
        let q = 1.0 / 256.0;
        assert_eq!(pen.pt(1.5 * q, 0.0), Point::new(2, 0));
        assert_eq!(pen.pt(1.4 * q, 0.0), Point::new(1, 0));
        assert_eq!(pen.pt(-1.5 * q, 0.0), Point::new(-1, 0));
        assert_eq!(pen.pt(-1.6 * q, 0.0), Point::new(-2, 0));
        assert_eq!(pen.pt(0.0, -1.5 * q), Point::new(0, 2));
        assert_eq!(pen.pt(0.0, 1.5 * q), Point::new(0, -1));
        // Far outside: 2^28 and -2^28 at most.
        assert_eq!(pen.pt(1e9, 1e9), Point::new(1 << 28, -(1 << 28)));
        assert_eq!(pen.pt(-1e9, -1e9), Point::new(-(1 << 28), 1 << 28));
        // The box of the points seen.
        assert_eq!(
            (pen.lo, pen.hi),
            ((-(1 << 28), -(1 << 28)), (1 << 28, 1 << 28))
        );
        // Moved by `off` (in 256ths) before it is rounded.
        let mut pen = Pen {
            cmds: Vec::new(),
            off: (128.0, 64.0),
            lo: (i32::MAX, i32::MAX),
            hi: (i32::MIN, i32::MIN),
        };
        assert_eq!(pen.pt(1.0, 2.0), Point::new(384, -448));
        assert_eq!((pen.lo, pen.hi), ((384, -448), (384, -448)));
    }

    #[test]
    fn the_pen_keeps_each_command_of_the_outline_in_order() {
        let mut pen = Pen {
            cmds: Vec::new(),
            off: (0.0, 0.0),
            lo: (i32::MAX, i32::MAX),
            hi: (i32::MIN, i32::MIN),
        };
        pen.move_to(1.0, 1.0);
        pen.line_to(2.0, 1.0);
        pen.quad_to(3.0, 1.0, 3.0, 2.0);
        pen.curve_to(3.0, 3.0, 2.0, 3.0, 1.0, 3.0);
        pen.close();
        let p = |x: i32, y: i32| Point::new(x * 256, -y * 256);
        assert_eq!(
            pen.cmds,
            [
                PathCmd::MoveTo(p(1, 1)),
                PathCmd::LineTo(p(2, 1)),
                PathCmd::QuadTo(p(3, 1), p(3, 2)),
                PathCmd::CubicTo(p(3, 3), p(2, 3), p(1, 3)),
                PathCmd::Close,
            ]
        );
        assert_eq!((pen.lo, pen.hi), ((256, -3 * 256), (3 * 256, -256)));
    }

    #[test]
    fn a_font_with_outlines_can_be_hinted_at_a_size() {
        let g = Glyphs::default();
        let font = g.with(|e| e.layout("H", Font::Sans, 20).unwrap().runs[0].font.clone());
        assert!(hinting(&font, 16.5).is_some());
    }

    /// The font and glyph of `c` in the sans, as the engine lays it out.
    fn sans_glyph(c: char) -> (fusuma_text::FontData, u32) {
        let g = Glyphs::default();
        g.with(|e| {
            let laid = e
                .layout(c.encode_utf8(&mut [0; 4]), Font::Sans, 20)
                .unwrap();
            (laid.runs[0].font.clone(), laid.runs[0].glyphs[0].id)
        })
    }

    /// The box of the points of an outline, in the font's y up.
    struct Extent([f32; 4]);

    impl Extent {
        fn add(&mut self, x: f32, y: f32) {
            let [x0, x1, y0, y1] = self.0;
            self.0 = [x0.min(x), x1.max(x), y0.min(y), y1.max(y)];
        }
    }

    impl OutlinePen for Extent {
        fn move_to(&mut self, x: f32, y: f32) {
            self.add(x, y);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.add(x, y);
        }
        fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
            self.add(cx, cy);
            self.add(x, y);
        }
        fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
            self.add(ax, ay);
            self.add(bx, by);
            self.add(x, y);
        }
        fn close(&mut self) {}
    }

    /// The box of glyph `id`'s unhinted outline at `size` px per em, moved `sub` sixteenths across, drawn here by the
    /// font's own outline (not by the pen of `rasterize`): left, right, top and bottom in pixels, y down.
    fn ink_box(font: &fusuma_text::FontData, id: u32, size: f32, sub: u8) -> (f32, f32, f32, f32) {
        let face = skrifa::FontRef::from_index(font.data.data(), font.index).unwrap();
        let glyph = face.outline_glyphs().get(skrifa::GlyphId::new(id)).unwrap();
        let mut extent = Extent([f32::MAX, f32::MIN, f32::MAX, f32::MIN]);
        let settings = DrawSettings::unhinted(Ppem::new(size), LocationRef::default());
        glyph.draw(settings, &mut extent).unwrap();
        let [x0, x1, y0, y1] = extent.0;
        let s = f32::from(sub) / 16.0;
        (x0 + s, x1 + s, -y1, -y0)
    }

    #[test]
    fn the_mask_of_a_bar_is_the_area_it_covers_in_the_box_of_the_pixels_it_touches() {
        // The sans's I is a plain bar (a rectangle): the coverage of a pixel is the area of the bar in it. Moved across by
        // `sub` sixteenths of a pixel, the box and the coverage move with it.
        let (font, id) = sans_glyph('I');
        for sub in [0u8, 4, 8, 15] {
            let m = rasterize(&font, id, 40.0, sub, None).unwrap();
            let (x0, x1, y0, y1) = ink_box(&font, id, 40.0, sub);
            let (left, top) = (x0.floor() as i32, y0.floor() as i32);
            let (right, bottom) = (x1.floor() as i32 + 1, y1.floor() as i32 + 1);
            assert_eq!(
                (m.left, m.top, m.w, m.h),
                (left, top, (right - left) as u32, (bottom - top) as u32),
                "sub {sub}"
            );
            assert_eq!(m.alpha.len(), (m.w * m.h) as usize);
            let overlap =
                |a: f32, b: f32, p: i32| (b.min(p as f32 + 1.0) - a.max(p as f32)).max(0.0);
            for r in 0..m.h {
                for c in 0..m.w {
                    let (px, py) = (left + c as i32, top + r as i32);
                    let want = 255.0 * overlap(x0, x1, px) * overlap(y0, y1, py);
                    let got = f32::from(m.alpha[(r * m.w + c) as usize]);
                    assert!(
                        (got - want).abs() <= 1.0,
                        "sub {sub} at ({c}, {r}): {got} for {want}"
                    );
                }
            }
            assert!(m.alpha.contains(&255));
        }
    }

    fn new_pen() -> Pen {
        Pen {
            cmds: Vec::new(),
            off: (0.0, 0.0),
            lo: (i32::MAX, i32::MAX),
            hi: (i32::MIN, i32::MIN),
        }
    }

    #[test]
    fn an_outline_with_no_point_has_an_empty_mask_even_with_a_close() {
        // Nothing collected, and a close alone (a command with no point): no box to compute, no panic (debug builds trap
        // an overflow of the box of nothing).
        let none = new_pen().mask().unwrap();
        assert_eq!((none.w, none.h, none.alpha.len()), (0, 0, 0));
        let mut pen = new_pen();
        pen.close();
        assert_eq!(pen.cmds, [PathCmd::Close]);
        let closed = pen.mask().unwrap();
        assert_eq!((closed.w, closed.h, closed.alpha.len()), (0, 0, 0));
    }

    #[test]
    fn an_outline_as_thin_as_a_line_still_has_a_mask_of_the_pixels_it_touches() {
        // All its points on x = 3 (the 256ths 768): the box is the one pixel column 3 and the rows -2 to 0, with nothing
        // covered (it has no area). It is a mask all the same, as it always was.
        let mut pen = new_pen();
        pen.move_to(3.0, 0.0);
        pen.line_to(3.0, 2.0);
        pen.close();
        let m = pen.mask().unwrap();
        assert_eq!((m.left, m.top, m.w, m.h), (3, -2, 1, 3));
        assert_eq!(m.alpha, [0, 0, 0]);
    }

    #[test]
    fn a_glyph_with_no_outline_has_an_empty_mask() {
        let (font, id) = sans_glyph(' ');
        let m = rasterize(&font, id, 40.0, 0, None).unwrap();
        assert_eq!((m.w, m.h, m.alpha.len()), (0, 0, 0));
    }

    /// The boxes `rasterize` makes for glyph `id` at ems from `from` up by a quarter pixel, `n` of them: `None` where it
    /// makes none.
    fn boxes(font: &fusuma_text::FontData, id: u32, from: f32, n: u32) -> Vec<Option<(u32, u32)>> {
        (0..n)
            .map(|k| rasterize(font, id, from + k as f32 * 0.25, 0, None).map(|m| (m.w, m.h)))
            .collect()
    }

    /// Whole boxes up to a `side` of 2048 pixels, then none: the last made is exactly 2048.
    fn made_up_to_2048(got: &[Option<(u32, u32)>], side: fn((u32, u32)) -> u32) {
        let first_none = got
            .iter()
            .position(Option::is_none)
            .expect("a size too big");
        assert!(first_none > 0, "{got:?}");
        assert!(got[first_none..].iter().all(Option::is_none), "{got:?}");
        assert_eq!(side(got[first_none - 1].unwrap()), 2048, "{got:?}");
        assert!(got[..first_none].iter().all(|b| side(b.unwrap()) <= 2048));
    }

    #[test]
    fn a_glyph_box_taller_or_wider_than_2048_pixels_is_not_made() {
        // A bar's box is a pixel taller than the bar, and narrow: 2048 high at an em of about 2812. A dash is wide and low.
        let (font, bar) = sans_glyph('I');
        made_up_to_2048(&boxes(&font, bar, 2800.0, 120), |b| b.1);
        let (font, dash) = sans_glyph('\u{2014}');
        let (x0, x1, _, _) = ink_box(&font, dash, 100.0, 0);
        // Its width a hundredth of its em at 100 px, so 2040 px across at an em of 2040 / that.
        let from = 2040.0 / ((x1 - x0) / 100.0);
        made_up_to_2048(&boxes(&font, dash, from, 120), |b| b.0);
    }

    /// The font and glyph of the colour test font's U+F0100.
    fn colour_glyph() -> (fusuma_text::FontData, u32) {
        let mut e = TextEngine::new();
        assert!(e.add_fallback(COLR));
        let laid = e.layout("\u{F0100}", Font::Sans, 40).unwrap();
        let run = laid
            .runs
            .iter()
            .find(|r| r.font.data.data() == COLR)
            .unwrap();
        (run.font.clone(), run.glyphs[0].id)
    }

    #[test]
    fn a_colour_glyph_is_painted_and_moved_across_by_its_sixteenths() {
        let (font, id) = colour_glyph();
        let fg = 0x0a14_1eff;
        let at = |sub| paint_color(&font, id, 40.0, sub, fg).unwrap();
        let (a, b) = (at(0), at(8));
        assert!(a.w > 0 && !a.colors.is_empty() && a.colors.len() == a.alpha.len());
        // Half a pixel to the right: the same ink, its middle half a pixel further.
        let weigh = |m: &Mask| {
            let (mut sum, mut across) = (0.0f64, 0.0f64);
            for (i, &v) in m.alpha.iter().enumerate() {
                let x = f64::from(m.left) + (i as u32 % m.w) as f64 + 0.5;
                sum += f64::from(v);
                across += f64::from(v) * x;
            }
            (sum, across / sum)
        };
        let ((ink_a, mid_a), (ink_b, mid_b)) = (weigh(&a), weigh(&b));
        assert!((ink_b / ink_a - 1.0).abs() < 0.03, "{ink_a} {ink_b}");
        assert!((mid_b - mid_a - 0.5).abs() < 0.03, "{mid_a} {mid_b}");
    }

    #[test]
    fn a_glyph_of_a_colour_font_is_given_with_its_colours() {
        let mut g = Glyphs::default();
        assert!(g.add_fallback(COLR));
        let (_, got) = lay(&mut g, "\u{F0100}", 40, (0.0, 0.0));
        assert_eq!(got.len(), 1);
        let m = &got[0].1;
        assert!(
            m.w > 0 && m.colors.len() == m.alpha.len(),
            "{} {}",
            m.w,
            m.colors.len()
        );
    }

    #[test]
    fn a_glyph_snaps_to_the_nearest_sixteenth_and_whole_baseline() {
        assert_eq!(snap(10.0, 7.0), (10, 0, 7));
        assert_eq!(
            snap(10.97, 7.49),
            (11, 0, 7),
            "rounded up across, down down"
        );
        assert_eq!(snap(10.5, 7.5), (10, 8, 8));
        assert_eq!(snap(10.03, 6.6), (10, 0, 7));
        assert_eq!(snap(10.04, 0.0), (10, 1, 0));
        assert_eq!(snap(-0.97, -0.6), (-1, 0, -1), "below zero too");
        assert_eq!(snap(-0.5, -0.4), (-1, 8, 0));
        assert_eq!(floor(f32::NAN), 0);
    }
}
