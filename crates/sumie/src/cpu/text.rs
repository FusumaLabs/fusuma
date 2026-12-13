//! Text at run time (feature `text`): Parley lays it out (`fusuma-text`), `skrifa` gives each glyph's outline, hinted
//! up and down as `glifo` hints it for Vello, and sumie's own filler turns it into coverage, kept by font, glyph, size
//! and sixteenth of a pixel across (the baseline on a whole pixel). A colour glyph (COLR, an emoji) is worked out by
//! [`color`](super::color) and kept with its colours.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::cell::RefCell;

use fusuma_render::{PathCmd, Point};
use fusuma_text::{Laid, TextEngine};
use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size as Ppem};
use skrifa::outline::{DrawSettings, HintingInstance, HintingOptions, OutlinePen};

use crate::raster::fill;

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

/// How many glyph masks are kept before the cache is emptied and starts again.
const KEPT: usize = 4096;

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
    /// Which mask this is, from 1 up, while it is kept; 0 for one not kept. (The GPU engine keeps masks by it.)
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub serial: u64,
}

/// The layout engine and the glyph masks of one renderer.
#[derive(Default)]
pub(super) struct Glyphs {
    engine: RefCell<Option<TextEngine>>,
    fonts: fusuma_fonts::FontSet,
    masks: BTreeMap<Key, Mask>,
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
            .field("masks", &self.masks.len())
            .finish_non_exhaustive()
    }
}

/// A glyph to draw: its mask, and the device pixel its place starts at.
pub(super) struct Placed<'a> {
    pub at: (i64, i64),
    pub mask: &'a Mask,
}

impl Glyphs {
    pub(super) fn new(fonts: fusuma_fonts::FontSet) -> Self {
        Self {
            engine: RefCell::new(None),
            fonts,
            masks: BTreeMap::new(),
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
    pub(super) fn draw_layout(
        &mut self,
        text: &str,
        font: fusuma_render::Font,
        size: u32,
        fg: fusuma_render::Color,
        origin: impl FnOnce(&Laid) -> Option<(f32, f32)>,
        each: impl FnMut(Placed<'_>),
    ) -> bool {
        let mut slot = self.engine.borrow_mut();
        let engine = slot.get_or_insert_with(|| Self::make(self.fonts, &self.fallbacks));
        let Some(laid) = engine.layout(text, font, size) else {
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
        if masks.len() > KEPT {
            masks.clear();
            hints.clear();
        }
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
                let mask = masks.entry(key).or_insert_with(|| {
                    *serial += 1;
                    let made = if color
                        && let Some(m) = paint_color(&run.font, g.id, run.size, sub, fg)
                    {
                        m
                    } else {
                        let hint = hints
                            .entry((font, ppem))
                            .or_insert_with(|| hinting(&run.font, run.size));
                        rasterize(&run.font, g.id, run.size, sub, hint.as_ref()).unwrap_or_default()
                    };
                    Mask {
                        serial: *serial,
                        ..made
                    }
                });
                if mask.w > 0 {
                    each(Placed { at: (px, py), mask });
                }
            }
        }
    }
}

/// What [`Glyphs::place`] keeps and adds to.
struct Kept<'a> {
    masks: &'a mut BTreeMap<Key, Mask>,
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
    if pen.cmds.is_empty() || pen.lo.0 > pen.hi.0 {
        return Some(Mask::default());
    }
    // The box of whole pixels round the outline (its points bound its curves).
    let sub = fill::SUB as i32;
    let (left, top) = (pen.lo.0.div_euclid(sub), pen.lo.1.div_euclid(sub));
    let (right, bottom) = (pen.hi.0.div_euclid(sub) + 1, pen.hi.1.div_euclid(sub) + 1);
    let (w, h) = ((right - left) as u32, (bottom - top) as u32);
    if w > 2048 || h > 2048 {
        return None;
    }
    let outline = fill::Outline::fill_units(&pen.cmds).ok()?;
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
    use super::*;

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
