//! sumie's CPU engine: everything drawn with integers into a target of RGB565 or RGBA8 pixels, `no_std`, no allocator
//! unless `alloc` gives it a heap.

#[cfg(feature = "text")]
mod color;
#[cfg(feature = "alloc")]
pub mod effect_bounds;
pub mod effect_capture;
mod effect_rect;
#[cfg(feature = "alloc")]
mod filter;
#[cfg(feature = "gpu")]
pub(crate) use filter::{gpu_boxes, gpu_matrix};
mod frame;
#[cfg(feature = "icons")]
mod icon;
mod mono;
mod pixel;
pub(crate) mod sample;
#[cfg(feature = "text")]
mod text;
#[cfg(feature = "alloc")]
mod transform;
#[cfg(feature = "gpu")]
pub(crate) use transform::AloneArea;

use crate::raster::{self, cover, fill, soft};

pub use frame::{Blend, Buffer, Frame, Frame32, FrameView, PixelSource, mix565};
#[cfg(feature = "text")]
pub use fusuma_text::{TextMetrics, TextSpacing};
pub use mono::{Dither, MonoFrame, luma565};
pub use pixel::{Pixel, Rgba8};
#[cfg(feature = "text-profile")]
pub use text::TextCacheStats;

use core::fmt::Debug;

use embedded_graphics::{
    draw_target::DrawTargetExt,
    geometry::Size as EgSize,
    mono_font::MonoTextStyle,
    prelude::{DrawTarget, Drawable, Point as EgPoint},
    primitives::Rectangle,
    text::{Baseline, Text},
};
use fusuma_render::effects::{self, BlendMode, Direction, Gradient, Shadow};
use fusuma_render::{
    Capabilities, Color, Compose, Error, Extend, Filter, Image, PathCmd, Point, Probe, Rect,
    Renderer, Sampling, Shader, ShaderCx, Size, TextStyle, Uniforms, left_edge,
};

/// Coordinates farther than this from the origin (after the translation) are not drawn, except
/// for plain rectangles, which are clipped exactly. `embedded-graphics` does its geometry in
/// `i32` and overflows near the ends of the range; no display is anywhere near this size.
const BAND: i64 = 1 << 24;

/// What a layer drawn alone does when it ends ([`Embedded::push_alone`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Alone {
    Filter(Filter),
    Compose(Compose),
    /// Masked as a whole by the innermost of `group_masks`.
    #[cfg(feature = "alloc")]
    Mask,
}

/// How many columns of a picture are worked out at a time ([`Columns`]).
const COLUMNS: usize = 256;

/// What each column of a picture's run reads, worked out once for all its rows ([`Embedded::image_area`]).
/// How a picture is drawn: its axes (where it is placed, how large, how it carries on), its sampling, and the device
/// columns and rows it fills, inside the clip; `inside` when it is at its own size and all of them read it.
#[derive(Clone, Copy)]
pub(crate) struct ImagePlan {
    pub ax: sample::Axis,
    pub ay: sample::Axis,
    pub sampling: Sampling,
    pub x: (i64, i64),
    pub y: (i64, i64),
    pub inside: bool,
}

// On the stack for one picture's run, and no heap without `alloc`: the empty variant's size does not matter.
#[allow(clippy::large_enum_variant)]
enum Columns {
    /// Nearest: the byte each column starts at in a row of the picture.
    Nearest([u32; COLUMNS]),
    /// Bilinear: each column's two pixels and its share.
    Bilinear([sample::Pair; COLUMNS]),
    /// Worked out for each pixel.
    Each,
}

/// What colour a gradient over a box (device pixels) gives each pixel, as `fill_gradient` of that box draws it: a
/// border in a gradient, or a squircle filled with one, is coloured pixel by pixel from it.
struct Field {
    g: Gradient,
    rect: Rect,
    /// The colours `k / 255` of the way, for the directions worked out as a place along the way.
    table: [Color; 256],
    /// Angle: the direction `(sin, -cos)` and one over the line's length. Sweep: the start, in turns.
    sin: f32,
    cos: f32,
    inv: f32,
    /// Radial: `255^2 << 32` over the box's doubled diagonal squared.
    reach: u64,
}

impl Field {
    fn new(g: &Gradient, rect: Rect) -> Self {
        let mut table = [Color::BLACK; 256];
        if !matches!(g.direction, Direction::Vertical | Direction::Horizontal) {
            for (k, c) in table.iter_mut().enumerate() {
                *c = g.at(k as u32, 256);
            }
        }
        let (mut sin, mut cos, mut inv, mut reach) = (0.0, 0.0, 0.0, 0);
        match g.direction {
            Direction::Angle(deg) => {
                // Along `(sin, -cos)` of the angle, the line as long as the box's shadow on it, centred on the box.
                (sin, cos) = sin_cos(deg);
                let len = (rect.w as f32 * sin).abs() + (rect.h as f32 * cos).abs();
                inv = if len > 0.0 { 1.0 / len } else { 0.0 };
            }
            Direction::Sweep(deg) => inv = f32::from(deg % 360) / 360.0,
            Direction::Radial => {
                // As `gradient_radial`: distances doubled, a corner the last colour.
                let (w, h) = (u64::from(rect.w), u64::from(rect.h));
                reach = ((255u64 * 255) << 32) / (w * w).saturating_add(h * h).max(1);
            }
            _ => {}
        }
        Self {
            g: *g,
            rect,
            table,
            sin,
            cos,
            inv,
            reach,
        }
    }

    /// How far along the way (0 at `from`, 1 at `to`) the point `(x, y)` is, for an angle or a sweep.
    fn along(&self, x: f32, y: f32) -> f32 {
        let (cx, cy) = (
            self.rect.x as f32 + self.rect.w as f32 / 2.0,
            self.rect.y as f32 + self.rect.h as f32 / 2.0,
        );
        if let Direction::Sweep(_) = self.g.direction {
            let t = turn(x - cx, y - cy) - self.inv;
            return t - (t as i32) as f32 + if t < 0.0 { 1.0 } else { 0.0 };
        }
        ((x - cx) * self.sin - (y - cy) * self.cos) * self.inv + 0.5
    }

    /// The colour of pixel `(x, y)`.
    fn color(&self, x: i64, y: i64) -> Color {
        let r = self.rect;
        match self.g.direction {
            Direction::Vertical => self
                .g
                .at((y - i64::from(r.y)).clamp(0, i64::from(r.h)) as u32, r.h),
            Direction::Horizontal => self
                .g
                .at((x - i64::from(r.x)).clamp(0, i64::from(r.w)) as u32, r.w),
            Direction::Radial => {
                let dx = (x * 2 + 1 - (i64::from(r.x) * 2 + i64::from(r.w))).unsigned_abs();
                let dy = (y * 2 + 1 - (i64::from(r.y) * 2 + i64::from(r.h))).unsigned_abs();
                let q = dx
                    .saturating_mul(dx)
                    .saturating_add(dy.saturating_mul(dy))
                    .saturating_mul(self.reach)
                    >> 32;
                self.table[usize::from(isqrt9(q.min(255 * 255) as u32))]
            }
            Direction::Angle(_) | Direction::Sweep(_) => {
                let t = self.along(x as f32 + 0.5, y as f32 + 0.5);
                self.table[(t * 255.0 + 0.5).clamp(0.0, 255.0) as usize]
            }
        }
    }
}

/// `v` to the nearest whole number (no `libm` here), within `i32`.
#[cfg(feature = "text")]
fn round_f32(v: f32) -> i32 {
    let r = if v < 0.0 { v - 0.5 } else { v + 0.5 };
    r as i32
}

/// The sine and cosine of `deg` degrees, by the few terms of their series that 1/1000 needs, after folding the angle into
/// the first eighth of a turn (no `libm` here).
fn sin_cos(deg: u16) -> (f32, f32) {
    let d = f32::from(deg % 360);
    // Into `[-180, 180)`, then by quarter turns into `[-45, 45]`.
    let d = if d >= 180.0 { d - 360.0 } else { d };
    let q = ((d + 45.0) / 90.0) as i32 - i32::from(d < -45.0);
    let r = (d - q as f32 * 90.0) * (core::f32::consts::PI / 180.0);
    let r2 = r * r;
    let s = r * (1.0 - r2 / 6.0 * (1.0 - r2 / 20.0 * (1.0 - r2 / 42.0)));
    let c = 1.0 - r2 / 2.0 * (1.0 - r2 / 12.0 * (1.0 - r2 / 30.0));
    match q.rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// How far round from up, clockwise, the direction `(dx, dy)` is (screen axes, `y` down), in turns from 0 to 1: an
/// `atan2` in `f32` to well inside a 256th of a turn.
fn turn(dx: f32, dy: f32) -> f32 {
    let (ax, ay) = (dx.abs(), dy.abs());
    if ax == 0.0 && ay == 0.0 {
        return 0.0;
    }
    // The angle in the first eighth, `atan(m)` for `m` up to 1 (a polynomial good to 1e-5 rad).
    let m = ax.min(ay) / ax.max(ay);
    let m2 = m * m;
    let a = m
        * (0.999_866
            + m2 * (-0.330_299_5 + m2 * (0.180_141 + m2 * (-0.085_133 + m2 * 0.020_835_1))));
    // From the axis nearest: up is `-y`.
    let up = -dy;
    let from_up = if ax > ay {
        core::f32::consts::FRAC_PI_2 - a
    } else {
        a
    };
    let angle = match (dx >= 0.0, up >= 0.0) {
        (true, true) => from_up,
        (true, false) => core::f32::consts::PI - from_up,
        (false, false) => core::f32::consts::PI + from_up,
        (false, true) => 2.0 * core::f32::consts::PI - from_up,
    };
    angle / (2.0 * core::f32::consts::PI)
}

/// How many columns at each end of a shadow are worked out once ([`Sides`]).
const SIDE: usize = 96;

/// The alphas of the columns at the two ends of a shadow's rows, the same on every straight row.
struct Sides {
    ends: [[u8; SIDE]; 2],
    starts: [i64; 2],
}

impl Sides {
    /// The alpha of column `x`, if it is at one of the ends.
    fn get(&self, x: i64) -> Option<u8> {
        self.ends
            .iter()
            .zip(&self.starts)
            .find_map(|(end, &start)| {
                usize::try_from(x - start)
                    .ok()
                    .and_then(|i| end.get(i).copied())
            })
    }
}

fn in_band(v: i64) -> bool {
    (-BAND..=BAND).contains(&v)
}

const MAX_EXTENT: u32 = 16_383;

/// The widest stroke drawn; a wider one is drawn this wide.
const MAX_STROKE: u32 = 1024;

/// How many nested `save` calls the renderer allows: 8 on a chip; with `alloc` (a window, where a page nests scrollers
/// and dialogs deeper), 64.
#[cfg(not(feature = "alloc"))]
pub const STATE_DEPTH: usize = 8;
/// How many nested `save` calls the renderer allows: 8 on a chip; with `alloc` (a window, where a page nests scrollers
/// and dialogs deeper), 64.
#[cfg(feature = "alloc")]
pub const STATE_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug)]
struct State {
    clip: Rect,
    tx: i32,
    ty: i32,
    /// The rounded rectangles the clip is also cut to ([`Renderer::clip_rounded`]), in device pixels; `clip` is their
    /// bounding box. A third one is only a rectangle.
    round: [Option<cover::RoundRect>; ROUNDS],
    /// How many clips by a path ([`Renderer::clip_path`]) and by a mask are open: the first that many of
    /// `Embedded::masks` (with `alloc`; always 0 without).
    #[cfg(feature = "alloc")]
    masks: usize,
    #[cfg(not(feature = "alloc"))]
    masks: u8,
    /// The transform from user space to device pixels when it is more than a move by whole pixels (`tx`, `ty`); only
    /// with `alloc`.
    xf: Option<fusuma_render::Affine>,
}

/// A clip by a path or a mask: how much of each pixel of `area` (device pixels) it leaves, row by row, from `from` in the
/// renderer's arena of masks (open masks are a stack, so they lie one after another there).
#[cfg(feature = "alloc")]
#[derive(Clone, Copy, Debug)]
struct ClipMask {
    area: Rect,
    from: usize,
    /// Its coverage is 255 in every pixel of its area, so as a clip it is that area alone. Said once, where the bytes
    /// are written: the GPU engine reads it a draw at a time, and reading the bytes there would cost a mask's area.
    #[cfg(feature = "gpu")]
    opaque: bool,
    /// Which clip this is, of all the renderer made: what the GPU engine knows it has (or not) by.
    #[cfg(feature = "gpu")]
    serial: u32,
}

#[cfg(feature = "alloc")]
impl ClipMask {
    /// How much of pixel `(x, y)` it leaves, from the arena `data`: none outside its area.
    fn at(&self, data: &[u8], x: i64, y: i64) -> u8 {
        let a = self.area;
        let (dx, dy) = (x - i64::from(a.x), y - i64::from(a.y));
        if dx < 0 || dy < 0 || dx >= i64::from(a.w) || dy >= i64::from(a.h) {
            return 0;
        }
        data.get(self.from + dy as usize * a.w as usize + dx as usize)
            .copied()
            .unwrap_or(0)
    }

    /// Row `y` of it from the arena `data` (empty outside its area).
    fn row<'d>(&self, data: &'d [u8], y: i64) -> &'d [u8] {
        let a = self.area;
        let dy = y - i64::from(a.y);
        if dy < 0 || dy >= i64::from(a.h) {
            return &[];
        }
        let start = self.from + dy as usize * a.w as usize;
        data.get(start..start + a.w as usize).unwrap_or(&[])
    }

    /// Where it ends in the arena.
    fn end(&self) -> usize {
        self.from + self.area.w as usize * self.area.h as usize
    }
}

/// How many rounded clips ([`Renderer::clip_rounded`]) can be open in one state, one inside the other.
const ROUNDS: usize = 2;

/// Which of a run of pixels a clip leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cover {
    /// All of them.
    Full,
    /// None.
    Nothing,
    /// Some, by the shares in the buffer.
    Part,
}

/// A target that draws only what the rounded clips leave, pixel by pixel (the pixels at least half inside): what the
/// bitmap font is drawn on, which is solid pixels.
struct Masked<'a, T> {
    target: &'a mut T,
    round: [Option<cover::RoundRect>; ROUNDS],
    #[cfg(feature = "alloc")]
    masks: &'a [ClipMask],
    #[cfg(feature = "alloc")]
    data: &'a [u8],
}

impl<P: Pixel, T: DrawTarget<Color = P>> embedded_graphics::geometry::Dimensions for Masked<'_, T> {
    fn bounding_box(&self) -> Rectangle {
        self.target.bounding_box()
    }
}

impl<P: Pixel, T: DrawTarget<Color = P>> DrawTarget for Masked<'_, T> {
    type Color = P;
    type Error = T::Error;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = embedded_graphics::Pixel<P>>,
    {
        let round = self.round;
        #[cfg(feature = "alloc")]
        let (masks, data) = (self.masks, self.data);
        self.target.draw_iter(pixels.into_iter().filter(|p| {
            let (x, y) = (i64::from(p.0.x), i64::from(p.0.y));
            #[cfg(feature = "alloc")]
            if masks.iter().any(|m| m.at(data, x, y) < 128) {
                return false;
            }
            round.iter().flatten().all(|r| r.coverage(x, y) >= 128)
        }))
    }
}

/// `text` (bitmap font, runs of one font each) from `origin` on `t`.
fn bitmap_text<P: Pixel, D: DrawTarget<Color = P>>(
    t: &mut D,
    (text, size): (&str, u32),
    origin: EgPoint,
    advance: i32,
    colour: P,
) -> Result<(), D::Error> {
    // Nearly every text is one run of one font; a text with Romanian or Cyrillic letters is a few.
    for run in runs(text, size) {
        let x = origin
            .x
            .saturating_add(advance.saturating_mul(i32::try_from(run.before).unwrap_or(i32::MAX)));
        let mono = MonoTextStyle::new(run.font, colour);
        Text::with_baseline(run.text, EgPoint::new(x, origin.y), mono, Baseline::Top)
            .draw(t)
            .map(drop)?;
    }
    Ok(())
}

pub use fusuma_render::bitmap::{font_for, font_for_char, runs, text_size};

/// The widest half window [`box_blur`] takes: a layer's blur makes its boxes up to this wide.
const BOX_MOST: usize = 255;

/// Ceiling reciprocal in 2^32ths. The estimate can exceed the exact quotient by at most one for a u32 sum.
fn blur_reciprocal(window: u32) -> u64 {
    (1u64 << 32).div_ceil(u64::from(window))
}

#[inline]
fn blur_mean(sum: u32, half: u32, window: u32, reciprocal: u64, wide: bool) -> u32 {
    let n = sum + half;
    let q = ((u64::from(n) * reciprocal) >> 32) as u32;
    // Eight-bit channels cannot overshoot. Keep wider custom Pixel implementations exact as well.
    if wide {
        q - u32::from(u64::from(q) * u64::from(window) > u64::from(n))
    } else {
        q
    }
}

/// Blurs `n` pixels of `data` (stored values of `P`) that start at `base` and are `stride` apart, in place: each becomes the
/// average of the `2 * reach + 1` around it, with the first and last repeated past the ends.
#[inline(never)]
fn box_blur<P: Pixel>(data: &mut [P::Stored], base: usize, stride: usize, n: usize, reach: usize) {
    let reach = reach.min(BOX_MOST);
    if n < 2 || reach == 0 {
        return;
    }
    let at = |k: usize| base + k * stride;
    let (first, last) = (data[at(0)], data[at(n - 1)]);
    let get = |data: &[P::Stored], i: isize| match usize::try_from(i) {
        Err(_) => first,
        Ok(i) if i >= n => last,
        Ok(i) => data[at(i)],
    };
    let reach_i = reach as isize;
    let window = 2 * reach as u32 + 1;
    let mut sum = (0u32, 0u32, 0u32, 0u32);
    let add =
        |s: (u32, u32, u32, u32), p: [u32; 4]| (s.0 + p[0], s.1 + p[1], s.2 + p[2], s.3 + p[3]);
    for j in -reach_i..=reach_i {
        sum = add(sum, P::parts(get(data, j)));
    }
    // The originals of the last `reach + 1` pixels (the ones this pass has already overwritten).
    let mut ring = [P::Stored::default(); BOX_MOST + 1];
    let slots = reach + 1;
    let half = window / 2;
    let reciprocal = blur_reciprocal(window);
    let wide = P::BITS.iter().any(|&bits| bits > 8);
    for i in 0..n {
        ring[i % slots] = data[at(i)];
        let (r, g, b, a) = sum;
        data[at(i)] = P::join([
            blur_mean(r, half, window, reciprocal, wide),
            blur_mean(g, half, window, reciprocal, wide),
            blur_mean(b, half, window, reciprocal, wide),
            blur_mean(a, half, window, reciprocal, wide),
        ]);
        // Out goes the pixel `reach` behind, in comes the one `reach + 1` ahead.
        let out = i as isize - reach_i;
        let gone = if out < 0 {
            first
        } else {
            ring[out as usize % slots]
        };
        let came = get(data, i as isize + reach_i + 1);
        let (g, c) = (P::parts(gone), P::parts(came));
        sum = add(sum, c);
        sum = (sum.0 - g[0], sum.1 - g[1], sum.2 - g[2], sum.3 - g[3]);
    }
}

/// The square root of `n` (at most 65025), rounded down: bit by bit, nine times.
fn isqrt9(n: u32) -> u8 {
    let (mut root, mut rest) = (0u32, n);
    let mut bit = 1u32 << 16;
    while bit > 0 {
        if rest >= root + bit {
            rest -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    root.min(255) as u8
}

/// `c` as a pixel of `P`, opaque.
fn px<P: Pixel>(c: Color) -> P {
    P::from_raw(P::pack(c))
}

fn eg_rect(r: Rect) -> Rectangle {
    Rectangle::new(EgPoint::new(r.x, r.y), EgSize::new(r.w, r.h))
}

/// How many layers ([`Renderer::push_layer`]) may be open at once.
pub const LAYER_DEPTH: usize = 4;

/// An open layer: the area it fades (device pixels), by how much, and where the picture under it is kept.
#[derive(Clone, Copy, Debug, Default)]
struct Layer {
    area: Rect,
    alpha: u8,
    /// How the group mixes with the picture under it.
    mode: BlendMode,
    /// Where its pixels start in the store; `None` for a layer there was no room for (drawn as it is).
    kept: Option<usize>,
    /// A mask layer: a clip by the mask, opened by `save` and ended by `restore`.
    clipped: bool,
    /// A layer whose group was drawn alone on a clear area: a filter (a blur, a shadow, colours) is put on it, then it is
    /// put over what is kept; or it is put together with what is kept by a Porter-Duff operator.
    alone: Option<Alone>,
    /// The clip before a filter layer cut it to its area: put back when it ends (not by `save` and `restore`, so the
    /// caller's own states stay theirs).
    clip: Rect,
}

/// A shape in device pixels, with its rows and its columns that are inside the clip.
pub(crate) type Placed = (cover::Shape, (i64, i64), (i64, i64));

/// Coverage as the rasterizer gives it, row by row, and the box around it: what the GPU engine makes a mask of.
#[cfg(feature = "gpu")]
#[derive(Debug, Default)]
pub(crate) struct Spans {
    /// Each run: its row, its first column, how many pixels, and where its alphas start in `alpha` (`u32::MAX` for
    /// pixels covered wholly).
    pub runs: alloc::vec::Vec<(i32, i32, u32, u32)>,
    pub alpha: alloc::vec::Vec<u8>,
    /// `x0, y0, x1, y1`; empty when `x0 >= x1`.
    pub area: (i32, i32, i32, i32),
    /// Flattened outline segments for the most recent successful path rasterization.
    #[cfg(feature = "gpu-profile")]
    pub path_segments: u64,
}

#[cfg(feature = "gpu")]
impl Spans {
    fn clear(&mut self) {
        self.runs.clear();
        self.alpha.clear();
        self.area = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        #[cfg(feature = "gpu-profile")]
        {
            self.path_segments = 0;
        }
    }

    /// Number of 16px tiles in the bounding rectangle of emitted coverage runs.
    /// Bounding the rectangle rather than unioning tiles intentionally overcounts.
    #[cfg(feature = "gpu-profile")]
    pub(crate) fn path_tile_pressure(&self) -> u64 {
        let (x0, y0, x1, y1) = self.area;
        if x0 >= x1 || y0 >= y1 {
            return 0;
        }
        let tiles = |a: i32, b: i32| -> u64 {
            let first = i64::from(a).div_euclid(16);
            let last = (i64::from(b) - 1).div_euclid(16);
            (last - first + 1) as u64
        };
        tiles(x0, x1).saturating_mul(tiles(y0, y1))
    }

    fn push(&mut self, y: i64, x: i64, run: fill::Run<'_>) {
        let (y, x) = (y as i32, x as i32);
        let (n, at) = match run {
            fill::Run::Solid(n) => (n as u32, u32::MAX),
            fill::Run::Edge(a) => {
                let at = self.alpha.len() as u32;
                self.alpha.extend_from_slice(a);
                (a.len() as u32, at)
            }
        };
        if n == 0 {
            return;
        }
        let a = &mut self.area;
        *a = (
            a.0.min(x),
            a.1.min(y),
            a.2.max(x + n as i32),
            a.3.max(y + 1),
        );
        self.runs.push((y, x, n, at));
    }
}

/// The Fusuma renderer for an `embedded-graphics` target of RGB565 or premultiplied RGBA8 pixels ([`Pixel`]).
///
/// `L` is the room for layers (groups faded as one): none by default, so nothing is paid for it; give it a buffer with
/// [`with_layers`](Self::with_layers).
#[derive(Debug)]
pub struct Embedded<T, L = [u16; 0]> {
    target: T,
    size: Size,
    state: State,
    stack: [State; STATE_DEPTH],
    depth: usize,
    /// The picture under each open layer, one after the other.
    store: L,
    /// How much of the store is taken.
    stored: usize,
    layers: [Layer; LAYER_DEPTH],
    layer_depth: usize,
    /// The clips by a path or a mask, the open ones first ([`State::masks`]); those past them are closed. Their alphas
    /// lie in `mask_data`, reserved for two pictures at the first clip, so a running program asks the allocator for
    /// nothing.
    #[cfg(feature = "alloc")]
    masks: alloc::vec::Vec<ClipMask>,
    #[cfg(feature = "alloc")]
    mask_data: alloc::vec::Vec<u8>,
    /// Room a clip by a path is worked out in, kept from one clip to the next.
    #[cfg(feature = "alloc")]
    mask_room: alloc::vec::Vec<u8>,
    /// How many clips by a mask were made (the last one's serial).
    #[cfg(feature = "gpu")]
    mask_serial: u32,
    /// A serial wrapped since the GPU last synchronized its mask tags.
    #[cfg(feature = "gpu")]
    mask_serial_wrapped: bool,
    /// The room of what is drawn under a transform (`transform::through_scratch`): its picture, its layers and the box's
    /// coverage, kept from one drawing to the next.
    #[cfg(feature = "alloc")]
    scratch: [alloc::vec::Vec<u32>; 2],
    #[cfg(feature = "alloc")]
    scratch_cover: alloc::vec::Vec<u8>,
    /// Typed buffers for putting an isolated group and its shadow back; kept between layers.
    #[cfg(feature = "alloc")]
    alone_room: AloneRoom,
    /// The masks of the open mask layers drawn alone (device box, coverage row by row), the innermost last.
    #[cfg(feature = "alloc")]
    group_masks: alloc::vec::Vec<(Rect, alloc::vec::Vec<u8>)>,
    #[cfg(feature = "alloc")]
    group_mask_room: alloc::vec::Vec<alloc::vec::Vec<u8>>,
    /// Which linked family draws each font role (smooth text).
    #[cfg(feature = "fonts")]
    fonts: fusuma_fonts::FontSet,
    /// Text laid out and its glyphs filled at run time, the masks kept; used only once turned on
    /// ([`set_run_time_text`](Self::set_run_time_text)).
    #[cfg(feature = "text")]
    glyphs: text::Glyphs,
    #[cfg(feature = "text")]
    run_time_text: bool,
    /// The outline and row room for renderer paths and shapes, kept between draws: made for each, they would be tens
    /// of kilobytes zeroed and copied (with a heap a path holds 1024 edges in place). Made with the renderer, so a
    /// running program's first path asks the heap for nothing; `None` only while a path is being drawn.
    #[cfg(feature = "alloc")]
    paths: Option<alloc::boxed::Box<fill::Scratch>>,
    /// For the GPU engine: where the coverage of grey glyphs goes instead of being mixed in, while it is set.
    #[cfg(feature = "gpu")]
    pub(crate) glyph_sink: Option<GlyphSink>,
    /// For the GPU engine: where runs of one colour (`blend` and `span`) go instead of being mixed in, while it is set.
    #[cfg(feature = "gpu")]
    pub(crate) run_sink: Option<RunSink>,
}

/// Retained isolated-layer buffers for common stored pixels. Other user-defined storage types use temporary buffers;
/// keeping concrete types here preserves `Embedded`'s Send/Sync auto traits without constraining its public type.
#[cfg(feature = "alloc")]
#[derive(Debug, Default)]
struct AloneRoom {
    words: (alloc::vec::Vec<u32>, alloc::vec::Vec<u32>),
    shorts: (alloc::vec::Vec<u16>, alloc::vec::Vec<u16>),
}

#[cfg(feature = "alloc")]
impl AloneRoom {
    fn get<S: 'static>(&mut self) -> Option<&mut (alloc::vec::Vec<S>, alloc::vec::Vec<S>)> {
        let room: &mut dyn core::any::Any =
            if core::any::TypeId::of::<S>() == core::any::TypeId::of::<u32>() {
                &mut self.words
            } else {
                &mut self.shorts
            };
        room.downcast_mut()
    }
}

/// Runs of one colour, before the clips, for the GPU engine to mix: each run's row, first column, length, where its
/// alphas start in `alpha` (or `u32::MAX` and its one alpha in `flat`), and which of `colors` (opaque) it is in.
#[cfg(feature = "gpu")]
#[derive(Debug, Default)]
pub(crate) struct RunSink {
    pub runs: alloc::vec::Vec<SinkRun>,
    pub alpha: alloc::vec::Vec<u8>,
    pub colors: alloc::vec::Vec<Color>,
}

/// A run in a [`RunSink`].
#[cfg(feature = "gpu")]
#[derive(Clone, Copy, Debug)]
pub(crate) struct SinkRun {
    pub y: i32,
    pub x: i32,
    pub n: u32,
    pub at: u32,
    pub flat: u8,
    pub color: u16,
}

#[cfg(feature = "gpu")]
impl RunSink {
    pub fn clear(&mut self) {
        self.runs.clear();
        self.alpha.clear();
        self.colors.clear();
    }

    /// Which of `colors` `c` is, added when it is not the last. It is opaque: a pixel value is packed opaque, and a
    /// run's alphas are its own.
    fn color(&mut self, c: Color) -> u16 {
        if self.colors.last() != Some(&c) {
            self.colors.push(c);
        }
        (self.colors.len() - 1) as u16
    }
}

/// The coverage of glyphs, within the clip, for the GPU engine to mix. A kept glyph's mask goes in `atlas` once and
/// is read from there; another's part inside the clip is copied into `alpha`, its rows tightly packed.
#[cfg(feature = "gpu")]
#[derive(Debug, Default)]
pub(crate) struct GlyphSink {
    pub glyphs: alloc::vec::Vec<SunkGlyph>,
    pub alpha: alloc::vec::Vec<u8>,
    pub atlas: crate::gpu::atlas::Atlas,
    #[cfg(feature = "gpu-profile")]
    pub atlas_hits: u64,
    #[cfg(feature = "gpu-profile")]
    pub atlas_misses: u64,
}

/// A glyph in a [`GlyphSink`]: its box (device pixels, inside the clip), its colour, and where its first row starts
/// and how far apart its rows are: in the masks' buffer when `kept`, else in the sink's `alpha`. A colour glyph
/// (`colored`) is always kept, a word a pixel (its coverage, then its opaque colour: `0xAARRGGBB`), `at` and
/// `stride` in words.
#[cfg(feature = "gpu")]
#[derive(Clone, Copy, Debug)]
pub(crate) struct SunkGlyph {
    pub area: [i32; 4],
    pub color: Color,
    pub at: u32,
    pub stride: u32,
    pub kept: bool,
    pub colored: bool,
}

impl<P: Pixel, S: AsRef<[P::Stored]>, L> Embedded<Buffer<S, P>, L> {
    /// Borrow the current CPU framebuffer without copying or exposing the draw target.
    ///
    /// The view's dimensions are in pixels, and its pixels are the stored format:
    /// RGB565 `u16` or premultiplied RGBA8 `0xAARRGGBB` `u32`. The view cannot
    /// outlive or be retained across a mutable borrow of this renderer.
    #[must_use]
    pub fn framebuffer(&self) -> FrameView<'_, P> {
        FrameView::new(&self.target)
    }
}

impl<S: AsRef<[u32]> + AsMut<[u32]>, L> Embedded<Frame32<S>, L> {
    /// Explicitly draw one isolated solid rectangle and its zero-blur shadow.
    ///
    /// `rect` is in device coordinates; this opt-in path rejects translation,
    /// transforms, rounded or mask clips, open layers, empty or
    /// unrepresentable bounds, and insufficient caller scratch. It preserves
    /// the current rectangular output clip and uses premultiplied RGBA8
    /// source-over, including for translucent foreground and shadow colours. The complete foreground and its shifted shadow must
    /// fit in `scratch` as one tightly packed rectangular plane. On rejection
    /// neither target nor scratch is modified. Returns `false` for no visible
    /// output as well as unsupported inputs. This does not change ordinary
    /// filter layer routing or support blur, paths, RGB565, or nested groups.
    pub fn draw_captured_rect_shadow(
        &mut self,
        rect: Rect,
        foreground: Color,
        offset: (i32, i32),
        shadow: Color,
        scratch: &mut [u32],
    ) -> bool {
        if self.state.tx != 0
            || self.state.ty != 0
            || self.state.xf.is_some()
            || self.state.round.iter().any(Option::is_some)
            || self.state.masks != 0
            || self.layer_depth != 0
        {
            return false;
        }
        let clip = self.state.clip;
        let request = effect_rect::Request {
            ink: effect_capture::Rect {
                x: rect.x,
                y: rect.y,
                width: rect.w,
                height: rect.h,
            },
            clip: effect_capture::Rect {
                x: clip.x,
                y: clip.y,
                width: clip.w,
                height: clip.h,
            },
            size: (
                u32::from(self.target.width()),
                u32::from(self.target.height()),
            ),
            offset,
            // Exactly the pixel produced by painting the solid colour over a
            // transparent RGBA8 group, including the framebuffer's rounding.
            foreground: effect_capture::mix_rgba8(
                0,
                Rgba8::rgb(foreground.r, foreground.g, foreground.b).0,
                foreground.a,
            ),
            shadow: [shadow.r, shadow.g, shadow.b, shadow.a],
        };
        effect_rect::draw(request, self.target.pixels_mut(), scratch)
    }
    /// Draw a complete isolated tile and its zero-blur shadow in device coordinates.
    ///
    /// `tile` is tightly packed row-major premultiplied RGBA8 represented as
    /// `0xAARRGGBB`, exactly `rect.w * rect.h` pixels; each color channel must
    /// be at most its alpha. The caller must supply the entire isolated tile,
    /// including any off-surface pixels. Its foreground and shifted shadow
    /// must fit in the caller's `scratch`. The current rectangular clip is
    /// applied only to output. Translation, transforms, rounded or mask clips,
    /// open layers, unrepresentable or empty geometry, invalid tile pixels or
    /// lengths, insufficient scratch and invisible output return `false`
    /// without writing either the target or scratch. This opt-in operation
    /// does not alter ordinary layer routing, support blur, or support RGB565.
    pub fn draw_captured_tile_shadow(
        &mut self,
        rect: Rect,
        tile: &[u32],
        offset: (i32, i32),
        shadow: Color,
        scratch: &mut [u32],
    ) -> bool {
        if self.state.tx != 0
            || self.state.ty != 0
            || self.state.xf.is_some()
            || self.state.round.iter().any(Option::is_some)
            || self.state.masks != 0
            || self.layer_depth != 0
        {
            return false;
        }
        let clip = self.state.clip;
        let request = effect_rect::Request {
            ink: effect_capture::Rect {
                x: rect.x,
                y: rect.y,
                width: rect.w,
                height: rect.h,
            },
            clip: effect_capture::Rect {
                x: clip.x,
                y: clip.y,
                width: clip.w,
                height: clip.h,
            },
            size: (
                u32::from(self.target.width()),
                u32::from(self.target.height()),
            ),
            offset,
            foreground: 0,
            shadow: [shadow.r, shadow.g, shadow.b, shadow.a],
        };
        effect_rect::draw_tile(request, tile, self.target.pixels_mut(), scratch)
    }

    /// Draw an opaque rectangle and its bounded nonzero blurred shadow using caller scratch.
    ///
    /// Available with `alloc`; `sigma` must be 1 through 16. The blur uses the
    /// same box passes as CPU filter layers, over the complete off-surface input.
    /// This explicitly invoked path only supports an untransformed rectangular
    /// clip and no open layer or masks. It checks scratch and geometry before
    /// writing either buffer. False also means no visible output. The scratch
    /// must hold the bounding rectangle of foreground and the shifted shadow's
    /// complete blur reach. This does not route ordinary filter layers.
    #[cfg(feature = "alloc")]
    pub fn draw_captured_rect_blurred_shadow(
        &mut self,
        rect: Rect,
        foreground: Color,
        offset: (i32, i32),
        sigma: u32,
        shadow: Color,
        scratch: &mut [u32],
    ) -> bool {
        if self.state.tx != 0
            || self.state.ty != 0
            || self.state.xf.is_some()
            || self.state.round.iter().any(Option::is_some)
            || self.state.masks != 0
            || self.layer_depth != 0
            || foreground.a != 255
        {
            return false;
        }
        let clip = self.state.clip;
        let request = effect_rect::Request {
            ink: effect_capture::Rect {
                x: rect.x,
                y: rect.y,
                width: rect.w,
                height: rect.h,
            },
            clip: effect_capture::Rect {
                x: clip.x,
                y: clip.y,
                width: clip.w,
                height: clip.h,
            },
            size: (
                u32::from(self.target.width()),
                u32::from(self.target.height()),
            ),
            offset,
            foreground: Rgba8::rgb(foreground.r, foreground.g, foreground.b).0,
            shadow: [shadow.r, shadow.g, shadow.b, shadow.a],
        };
        effect_rect::draw_blurred(request, sigma, self.target.pixels_mut(), scratch)
    }
}

impl<P: Pixel, T: DrawTarget<Color = P>> Embedded<T, [P::Stored; 0]> {
    /// Draws on `target`; the surface is the target's bounding box, which must start at (0, 0).
    pub fn new(target: T) -> Self {
        Embedded::with_layers(target, [])
    }
}

impl<P: Pixel, T: DrawTarget<Color = P>, L> Embedded<T, L> {
    /// Draws on `target`, with `store` as the room for layers: a group that is faded as one keeps the picture under it there
    /// while it is drawn, a stored pixel (`u16` for RGB565, `u32` for RGBA8) for each pixel of its area, so the store says how
    /// big a faded group can be (a toast of 200 x 60 needs 12 000). A `Vec`, an array or a `&mut` slice.
    pub fn with_layers(target: T, store: L) -> Self {
        #[cfg(feature = "alloc")]
        return Self::with_path_room(
            target,
            store,
            Some(alloc::boxed::Box::new(fill::Scratch::new())),
        );
        #[cfg(not(feature = "alloc"))]
        Self::with_path_room(target, store)
    }

    fn with_path_room(
        target: T,
        store: L,
        #[cfg(feature = "alloc")] paths: Option<alloc::boxed::Box<fill::Scratch>>,
    ) -> Self {
        let b = target.bounding_box();
        let size = Size::new(b.size.width, b.size.height);
        let state = State {
            clip: Rect::new(0, 0, size.w, size.h),
            tx: 0,
            ty: 0,
            round: [None; ROUNDS],
            masks: 0,
            xf: None,
        };
        Self {
            target,
            size,
            state,
            stack: [state; STATE_DEPTH],
            depth: 0,
            store,
            stored: 0,
            layers: [Layer::default(); LAYER_DEPTH],
            layer_depth: 0,
            #[cfg(feature = "alloc")]
            masks: alloc::vec::Vec::new(),
            #[cfg(feature = "alloc")]
            mask_room: alloc::vec::Vec::new(),
            #[cfg(feature = "gpu")]
            mask_serial: 0,
            #[cfg(feature = "gpu")]
            mask_serial_wrapped: false,
            #[cfg(feature = "alloc")]
            scratch: [alloc::vec::Vec::new(), alloc::vec::Vec::new()],
            #[cfg(feature = "alloc")]
            scratch_cover: alloc::vec::Vec::new(),
            #[cfg(feature = "alloc")]
            alone_room: AloneRoom::default(),
            #[cfg(feature = "alloc")]
            mask_data: alloc::vec::Vec::new(),
            #[cfg(feature = "alloc")]
            group_masks: alloc::vec::Vec::new(),
            #[cfg(feature = "alloc")]
            group_mask_room: alloc::vec::Vec::new(),
            #[cfg(feature = "fonts")]
            fonts: fusuma_fonts::FontSet::default_set(),
            #[cfg(feature = "text")]
            glyphs: text::Glyphs::new(fusuma_fonts::FontSet::default_set()),
            #[cfg(feature = "text")]
            run_time_text: false,
            #[cfg(feature = "alloc")]
            paths,
            #[cfg(feature = "gpu")]
            glyph_sink: None,
            #[cfg(feature = "gpu")]
            run_sink: None,
        }
    }

    /// Resets the GPU's size-dependent drawing state while retaining configured fonts and their caches.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_resize(&mut self, target: T, store: L) {
        let mut next = Self::with_layers(target, store);
        #[cfg(feature = "fonts")]
        core::mem::swap(&mut self.fonts, &mut next.fonts);
        #[cfg(feature = "text")]
        {
            core::mem::swap(&mut self.glyphs, &mut next.glyphs);
            next.run_time_text = self.run_time_text;
        }
        *self = next;
    }

    /// The target.
    pub const fn target(&self) -> &T {
        &self.target
    }

    /// The target, mutable (to flush a frame, for example).
    pub fn target_mut(&mut self) -> &mut T {
        &mut self.target
    }

    /// Draws the font roles with `set`'s families from now on; a role without one is the bitmap font.
    #[cfg(feature = "fonts")]
    pub fn set_fonts(&mut self, set: fusuma_fonts::FontSet) {
        self.fonts = set;
        #[cfg(feature = "text")]
        self.glyphs.set_fonts(set);
    }

    /// Lays text out and fills its glyphs at run time (Parley and the fonts' outlines: any size, kerning, every script
    /// the fonts have) instead of drawing it from the atlases made at build time. Off at first: new text asks the
    /// allocator for memory, which a program on a chip without a heap must not. A window, and a board with `text`, turns it
    /// on.
    #[cfg(feature = "text")]
    pub fn set_run_time_text(&mut self, on: bool) {
        self.run_time_text = on;
    }

    /// Snapshots CPU runtime glyph-mask cache counters and current payload capacity.
    ///
    /// This scans cached entries, does not include layout or GPU caches, and is
    /// intended for profiling outside timed operations.
    #[cfg(feature = "text-profile")]
    pub fn text_cache_stats(&self) -> TextCacheStats {
        self.glyphs.cache_stats()
    }

    /// Resets profiling counters without clearing any glyph masks.
    #[cfg(feature = "text-profile")]
    pub fn reset_text_cache_stats(&mut self) {
        self.glyphs.reset_cache_stats();
    }

    /// Adds the font file `data` behind every font role, for text laid out at run time: a character the role's family
    /// has not (an emoji, another script) is looked for in it, the fonts added first first. A colour font (COLR, as
    /// Noto Color Emoji's COLRv1 build) draws its glyphs in colour on RGBA8. False when `data` holds no font.
    #[cfg(feature = "text")]
    pub fn add_fallback_font(&mut self, data: &'static [u8]) -> bool {
        self.glyphs.add_fallback(data)
    }

    /// Gives the target back.
    pub fn into_target(self) -> T {
        self.target
    }

    fn shift(&self, p: Point) -> EgPoint {
        EgPoint::new(
            p.x.saturating_add(self.state.tx),
            p.y.saturating_add(self.state.ty),
        )
    }

    /// Whether a device-space point is inside the safe band.
    fn point_ok(p: EgPoint) -> bool {
        in_band(i64::from(p.x)) && in_band(i64::from(p.y))
    }

    /// Runs `f` on the target limited to the current clip.
    fn draw<F>(&mut self, f: F) -> Result<(), Error<T::Error>>
    where
        F: FnOnce(&mut embedded_graphics::draw_target::Clipped<'_, T>) -> Result<(), T::Error>,
    {
        if self.state.clip.is_empty() {
            return Ok(());
        }
        let area = eg_rect(self.state.clip);
        f(&mut self.target.clipped(&area)).map_err(Error::Target)
    }
}

impl<P: Pixel, T: DrawTarget<Color = P> + Blend<P>, L: AsRef<[P::Stored]> + AsMut<[P::Stored]>>
    Embedded<T, L>
{
    /// The clip's box grown by `by` pixels on each side, inside the picture (nothing for no clip): where a filter's group
    /// is drawn and a backdrop read, so that the pixels inside the clip are the ones the whole picture has there. The
    /// clip cuts what an effect makes, not what it reads: a picture repainted in parts is the picture drawn whole.
    pub(crate) fn clip_grown(&self, by: u32) -> Rect {
        let c = self.state.clip;
        if c.is_empty() {
            return c;
        }
        let by = by.min(i32::MAX as u32 / 4);
        let grown = Rect::new(
            c.x.saturating_sub(by as i32),
            c.y.saturating_sub(by as i32),
            c.w.saturating_add(2 * by),
            c.h.saturating_add(2 * by),
        );
        grown.intersect(&Rect::new(0, 0, self.size.w, self.size.h))
    }

    /// Ends a blended layer: each pixel the group changed in `area` is mixed with the picture that was under it (kept in the store
    /// from `start`) the way `mode` says, then faded by `alpha` back toward that picture. Pixels it left alone are not touched.
    /// Opens a layer over `rect` at `alpha` mixed by `mode`, keeping the picture under it when it must be mixed back (or
    /// `always`); whether it was kept.
    fn push_layer_kept(
        &mut self,
        rect: Rect,
        alpha: u8,
        mode: BlendMode,
        always: bool,
    ) -> Result<bool, Error<T::Error>> {
        let slot = self.layer_depth;
        if slot >= LAYER_DEPTH {
            return Err(Error::StackFull);
        }
        self.layer_depth += 1;
        let area = rect
            .translate(self.state.tx, self.state.ty)
            .intersect(&self.state.clip);
        self.layers[slot] = Layer {
            area,
            alpha,
            mode,
            kept: None,
            clipped: false,
            alone: None,
            clip: Rect::default(),
        };
        // Nothing to fade, or nowhere to keep the picture under it: the group is drawn as it is.
        let need = area.w as usize * area.h as usize;
        let store = self.store.as_mut();
        if (alpha == 255 && mode == BlendMode::Normal && !always)
            || area.is_empty()
            || need > store.len().saturating_sub(self.stored)
        {
            return Ok(false);
        }
        let start = self.stored;
        for (k, row) in store[start..start + need]
            .chunks_exact_mut(area.w as usize)
            .enumerate()
        {
            if !self.target.read_row(area.x, area.y + k as i32, row) {
                return Ok(false);
            }
        }
        self.stored += need;
        self.layers[slot].kept = Some(start);
        Ok(true)
    }

    /// Ends a layer whose group was drawn alone over `area`: through its filter ([`filter::apply`]) and over the picture
    /// kept from `start` in the store, or put together with that picture by its operator.
    #[cfg(feature = "alloc")]
    fn alone_back(&mut self, area: Rect, alone: Alone, start: usize, clip: Rect) {
        let (w, h) = (area.w as usize, area.h as usize);
        let mut temporary = (
            alloc::vec::Vec::<P::Stored>::new(),
            alloc::vec::Vec::<P::Stored>::new(),
        );
        let (group, shadow) = self.alone_room.get::<P::Stored>().unwrap_or(&mut temporary);
        group.clear();
        group.resize(w * h, P::Stored::default());
        for (k, row) in group.chunks_exact_mut(w).enumerate() {
            self.target.read_row(area.x, area.y + k as i32, row);
        }
        let filter = match alone {
            Alone::Filter(f) => Some(f),
            Alone::Compose(op) => {
                let kept = &self.store.as_ref()[start..start + w * h];
                let bytes = |p: P::Stored| P::parts(p).map(|v| v as u8);
                for (k, (back, over)) in kept
                    .chunks_exact(w)
                    .zip(group.chunks_exact_mut(w))
                    .enumerate()
                {
                    for (d, s) in back.iter().zip(over.iter_mut()) {
                        *s = P::join(op.apply(bytes(*s), bytes(*d)).map(u32::from));
                    }
                    self.target.put_colors(area.x, area.y + k as i32, over);
                }
                return;
            }
            Alone::Mask => {
                let (at, mask) = self.group_masks.pop().unwrap_or_default();
                // Each pixel of the group times the mask there, then over what was kept. The area is the mask's box cut by
                // the clip, so every pixel of it has a value.
                for (k, row) in group.chunks_exact_mut(w).enumerate() {
                    let y = area.y + k as i32;
                    for (i, p) in row.iter_mut().enumerate() {
                        let x = area.x + i as i32;
                        let at = (y - at.y) as usize * at.w as usize + (x - at.x) as usize;
                        let m = u32::from(mask.get(at).copied().unwrap_or(0));
                        *p = P::join(P::parts(*p).map(|v| (v * m + 127) / 255));
                    }
                }
                self.group_mask_room.push(mask);
                None
            }
        };
        let has_shadow = filter.is_some_and(|f| filter::apply::<P>(group, shadow, w, h, f));
        let opaque = [255u8; 128];
        let kept = &self.store.as_ref()[start..start + w * h];
        // The filtered group goes over what was kept inside the clip only; past it the area was drawn on to be read.
        let put = area.intersect(&clip);
        let cols = (put.x - area.x) as usize..(put.right() - area.x) as usize;
        for (k, (back, over)) in kept.chunks_exact(w).zip(group.chunks_exact(w)).enumerate() {
            let y = area.y + k as i32;
            for (i, b) in back.chunks(128).enumerate() {
                self.target.put_colors(area.x + (i * 128) as i32, y, b);
            }
            if put.is_empty() || y < put.y || y >= put.bottom() {
                continue;
            }
            for i in cols.clone().step_by(128) {
                let n = (cols.end - i).min(128);
                let x = area.x + i as i32;
                // The shadow (if any), then the group over it and what was under (premultiplied: source over).
                if has_shadow {
                    let from = k * w + i;
                    self.target
                        .blend_colors(x, y, &opaque[..n], &shadow[from..from + n]);
                }
                self.target
                    .blend_colors(x, y, &opaque[..n], &over[i..i + n]);
            }
        }
    }

    fn mix_back(&mut self, area: Rect, alpha: u8, mode: BlendMode, start: usize) {
        let w = area.w as usize;
        let expand = |v: u32, bits: u32| {
            let top = (1u32 << bits) - 1;
            (v * 255 + top / 2) / top
        };
        let mut drawn = [P::Stored::default(); 128];
        let mut out = [P::Stored::default(); 128];
        let mut cover = [0u8; 128];
        for k in 0..area.h as usize {
            for i in (0..w).step_by(128) {
                let n = (w - i).min(128);
                let (x, y) = (area.x + i as i32, area.y + k as i32);
                if !self.target.read_row(x, y, &mut drawn[..n]) {
                    return;
                }
                let from = start + k * w + i;
                for j in 0..n {
                    let back = self.store.as_ref()[from + j];
                    cover[j] = if drawn[j] == back { 0 } else { 255 };
                    let (b, d) = (P::parts(back), P::parts(drawn[j]));
                    let mut mixed = [0u32; 4];
                    for c in 0..4 {
                        let bits = P::BITS[c];
                        if bits == 0 {
                            continue;
                        }
                        let (b, s) = (expand(b[c], bits) as u8, expand(d[c], bits) as u8);
                        mixed[c] = u32::from(mode.mix(b, s) >> (8 - bits));
                    }
                    out[j] = P::mix(back, P::join(mixed), alpha);
                }
                self.target.blend_colors(x, y, &cover[..n], &out[..n]);
            }
        }
    }
}

impl<P: Pixel, T: DrawTarget<Color = P> + Blend<P>, L> Embedded<T, L> {
    /// Which of the `buf.len()` pixels of row `y` from `x` the rounded clips leave, and for a part of them how much of each
    /// (0 to 255, in `buf`). With no rounded clip, all of them.
    /// Opens a clip by a mask that `fill` writes: called with the clip's bounds and `put(y, x, alpha, n)`, which writes
    /// `alpha` from column `x` of row `y` (or, `n` over 0, that many pixels of `alpha[0]`). The clip's rectangle shrinks
    /// to what the mask leaves.
    #[cfg(feature = "alloc")]
    fn clip_by(
        &mut self,
        fill: impl FnOnce(
            (i64, i64, i64, i64),
            &mut dyn FnMut(i64, i64, &[u8], usize),
        ) -> Result<(), Error<T::Error>>,
    ) -> Result<(), Error<T::Error>> {
        let clip = self.state.clip;
        let (w, h) = (clip.w as usize, clip.h as usize);
        let (x0, y0) = (i64::from(clip.x), i64::from(clip.y));
        let mut alpha = core::mem::take(&mut self.mask_room);
        let open = self.state.masks;
        if self.masks.capacity() == 0 {
            // At the first clip: room for a picture's worth, two masks deep, and sixteen of them.
            let b = self.target.bounding_box().size;
            let (fw, fh) = (b.width as usize, b.height as usize);
            alpha.reserve(fw * fh);
            self.mask_data.reserve(2 * fw * fh);
            self.masks.reserve(16);
        }
        alpha.clear();
        alpha.resize(w * h, 0);
        // What the mask leaves: its bounds within the clip.
        let (mut lo, mut hi) = ((i64::MAX, i64::MAX), (i64::MIN, i64::MIN));
        if w > 0 && h > 0 {
            fill((x0, y0, x0 + w as i64, y0 + h as i64), &mut |y, x, a, n| {
                let len = if n > 0 { n } else { a.len() };
                let (dy, dx) = ((y - y0) as usize, (x - x0) as usize);
                let row = &mut alpha[dy * w + dx..dy * w + dx + len];
                if n > 0 {
                    row.fill(a[0]);
                } else {
                    row.copy_from_slice(a);
                }
                if a.iter().any(|&v| v > 0) {
                    lo = (lo.0.min(x), lo.1.min(y));
                    hi = (hi.0.max(x + len as i64), hi.1.max(y + 1));
                }
            })?;
        }
        let area = if lo.0 > hi.0 {
            Rect::new(clip.x, clip.y, 0, 0)
        } else {
            Rect::new(
                lo.0 as i32,
                lo.1 as i32,
                (hi.0 - lo.0) as u32,
                (hi.1 - lo.1) as u32,
            )
        };
        // Only the part the mask leaves is kept.
        let (aw, ah) = (area.w as usize, area.h as usize);
        // After the open masks: what lay past them is closed.
        let open = open.min(self.masks.len());
        let start = self.masks[..open].last().map_or(0, ClipMask::end);
        self.mask_data.truncate(start);
        // Whether it leaves all of its area, asked of each row as it is put away: a clip is made far less often than
        // drawn under. The question stops at the first byte short of 255, so a clip that narrows pays its first edge
        // and a clip opaque over all of its area pays one pass over it, once.
        #[cfg(feature = "gpu")]
        let mut opaque = true;
        for y in 0..ah {
            let from = (area.y as usize - y0 as usize + y) * w + (area.x as usize - x0 as usize);
            let row = &alpha[from..from + aw];
            #[cfg(feature = "gpu")]
            if opaque {
                opaque = row.iter().all(|&a| a == u8::MAX);
            }
            self.mask_data.extend_from_slice(row);
        }
        self.masks.truncate(open);
        #[cfg(feature = "gpu")]
        {
            self.mask_serial = self.mask_serial.wrapping_add(1);
            self.mask_serial_wrapped |= self.mask_serial == 0;
        }
        self.masks.push(ClipMask {
            area,
            from: start,
            #[cfg(feature = "gpu")]
            opaque,
            #[cfg(feature = "gpu")]
            serial: self.mask_serial,
        });
        self.mask_room = alpha;
        self.state.masks = self.masks.len();
        self.state.clip = area;
        Ok(())
    }

    /// Whether the clip is more than its rectangle: rounded, or by a path or a mask.
    const fn shaped(&self) -> bool {
        self.state.round[0].is_some() || self.state.masks > 0
    }

    /// The clip, in device pixels, when it is that rectangle alone (not rounded, not by a path or a mask): drawing
    /// is kept inside it and nothing else. What another engine drawing beside this one (the GPU's) needs to know.
    pub const fn plain_clip(&self) -> Option<Rect> {
        if self.shaped() {
            None
        } else {
            Some(self.state.clip)
        }
    }

    /// For the GPU engine: `shape` (local pixels) in device pixels with the rows and columns of it inside the clip,
    /// when nothing but a translation and a clip by a rectangle, rounded or not, apply (else `None`: the CPU engine
    /// draws it); `Some(None)` when nothing of it shows.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_placed(&self, shape: cover::Shape) -> Option<Option<Placed>> {
        self.gpu_plain().then(|| self.placed(shape))
    }

    /// For the GPU engine: whether nothing but a translation and clips apply (by a rectangle, rounded or not, or by
    /// a mask: [`gpu_masks`](Self::gpu_masks)).
    #[cfg(feature = "gpu")]
    pub(crate) const fn gpu_plain(&self) -> bool {
        self.state.xf.is_none()
    }

    /// For the GPU engine: how `draw_image_in(image, rect)` (`fill` `None`) or `fill_image(rect, image, place,
    /// extend)` draws, when nothing but a translation and clips apply (else `None`); `Some(None)` when nothing shows.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_image(
        &self,
        image: &Image<'_>,
        rect: Rect,
        fill: Option<(Rect, Extend)>,
    ) -> Option<Option<ImagePlan>> {
        if !self.gpu_plain() {
            return None;
        }
        let plan = match fill {
            None => {
                let origin = self.shift(Point::new(rect.x, rect.y));
                if !Self::point_ok(origin) {
                    return Some(None);
                }
                let (ox, oy) = (i64::from(origin.x), i64::from(origin.y));
                let area = (ox, oy, ox + i64::from(rect.w), oy + i64::from(rect.h));
                self.image_plan(image, (ox, oy, rect.w, rect.h), area, Extend::Pad)
            }
            Some((place, extend)) => {
                let (rect, place) = (self.device(rect), self.device(place));
                let area = (
                    i64::from(rect.x),
                    i64::from(rect.y),
                    i64::from(rect.x) + i64::from(rect.w),
                    i64::from(rect.y) + i64::from(rect.h),
                );
                let place = (i64::from(place.x), i64::from(place.y), place.w, place.h);
                self.image_plan(image, place, area, extend)
            }
        };
        Some(plan)
    }

    /// For the GPU engine: the step of the 256-colour table each pixel of columns `x0..x1`, rows `y0..y1` (device
    /// pixels) of `g` filling `rect` takes, as `fill_gradient` works it out for a radial gradient (`outer` the placed
    /// box), an angle or a sweep; row by row into `out`. `false` for a direction that has no table.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_gradient_steps(
        &self,
        rect: Rect,
        g: &Gradient,
        outer: cover::RoundRect,
        (x0, x1): (i64, i64),
        (y0, y1): (i64, i64),
        out: &mut alloc::vec::Vec<u8>,
    ) -> bool {
        match g.direction {
            Direction::Radial => {
                // As `gradient_radial`.
                let o = outer;
                let (w, h) = ((o.x1 - o.x0) as u64, (o.y1 - o.y0) as u64);
                let inv = ((255u64 * 255) << 32) / (w * w + h * h).max(1);
                let (mx, my) = (o.x0 * 2 + w as i64, o.y0 * 2 + h as i64);
                for y in y0..y1 {
                    let dy = (y * 2 + 1 - my).unsigned_abs();
                    out.extend((x0..x1).map(|x| {
                        let dx = (x * 2 + 1 - mx).unsigned_abs();
                        let q = ((dx * dx + dy * dy) * inv) >> 32;
                        isqrt9(q.min(255 * 255) as u32)
                    }));
                }
                true
            }
            Direction::Angle(_) | Direction::Sweep(_) => {
                // As `gradient_field`.
                let field = Field::new(g, self.device(rect));
                for y in y0..y1 {
                    let fy = y as f32 + 0.5;
                    out.extend((x0..x1).map(|x| {
                        let t = field.along(x as f32 + 0.5, fy);
                        (t * 255.0 + 0.5).clamp(0.0, 255.0) as u8
                    }));
                }
                true
            }
            Direction::Vertical | Direction::Horizontal => false,
        }
    }

    /// For the GPU engine: the translation and the clip (device pixels) a path is rasterized with now.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_where(&self) -> ((i64, i64), Rect) {
        (self.offset(), self.state.clip)
    }

    /// Takes the sticky rollover signal after the GPU has invalidated every cached mask tag.
    #[cfg(feature = "gpu")]
    pub(crate) fn take_mask_serial_wrap(&mut self) -> bool {
        core::mem::take(&mut self.mask_serial_wrapped)
    }

    #[cfg(all(test, feature = "gpu"))]
    pub(crate) fn test_set_mask_serial(&mut self, serial: u32) {
        self.mask_serial = serial;
    }

    /// For the GPU engine: the clips by a mask that are open, in order (each its serial, its area in device pixels, its
    /// coverage row by row, and whether that coverage is opaque over all of the area). The clip lies inside every one's
    /// area: it only narrows while they are open.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_masks(&self) -> impl Iterator<Item = (u32, Rect, &[u8], bool)> {
        self.open_masks().iter().map(|m| {
            let n = m.area.w as usize * m.area.h as usize;
            (
                m.serial,
                m.area,
                &self.mask_data[m.from..m.from + n],
                m.opaque,
            )
        })
    }

    /// For the GPU engine: the rounded clips open (device pixels), whose coverage every pixel drawn is multiplied by.
    #[cfg(feature = "gpu")]
    pub(crate) const fn rounds(&self) -> [Option<cover::RoundRect>; 2] {
        self.state.round
    }

    /// The disc [`fill_circle`](Renderer::fill_circle) covers (local pixels), or `None` when it draws nothing: the
    /// pixels within `radius` of the centre pixel, a square of side `2r + 1` with corners of half that, so the edge runs
    /// half a pixel past the outermost pixel centres.
    pub(crate) fn circle_shape(&self, center: Point, radius: u32) -> Option<cover::Shape> {
        if !Self::point_ok(self.shift(center)) || radius > MAX_EXTENT {
            return None;
        }
        let (cx, cy, r) = (i64::from(center.x), i64::from(center.y), i64::from(radius));
        let outer =
            cover::RoundRect::new(cx - r, cy - r, cx + r + 1, cy + r + 1, (2 * r + 1) * 128);
        Some(cover::Shape { outer, inner: None })
    }

    /// The clips by a path or a mask that are open.
    #[cfg(feature = "alloc")]
    fn open_masks(&self) -> &[ClipMask] {
        &self.masks[..self.state.masks.min(self.masks.len())]
    }

    fn clip_cover(&self, y: i64, x: i64, buf: &mut [u8]) -> Cover {
        let n = buf.len() as i64;
        let mut cover = Cover::Full;
        #[cfg(feature = "alloc")]
        for m in self.open_masks() {
            let a = m.area;
            if y < i64::from(a.y)
                || y >= i64::from(a.bottom())
                || x + n <= i64::from(a.x)
                || x >= i64::from(a.right())
            {
                return Cover::Nothing;
            }
            // The row of the mask under the run: where it is all of the run and fully opaque (inside the path, most of
            // it), it takes nothing.
            let row = m.row(&self.mask_data, y);
            let (from, to) = (
                (i64::from(a.x).max(x) - x) as usize,
                (i64::from(a.right()).min(x + n) - x) as usize,
            );
            let at = (x + from as i64 - i64::from(a.x)) as usize;
            let under = row.get(at..at + (to - from)).unwrap_or(&[]);
            // (All of them 255: their AND, which has no early way out and so is worked 16 at a time.)
            if from == 0
                && to == buf.len()
                && under.len() == buf.len()
                && under.iter().fold(255u8, |m, &v| m & v) == 255
            {
                continue;
            }
            if cover == Cover::Full {
                buf.fill(255);
            }
            buf[..from].fill(0);
            buf[to..].fill(0);
            for (b, &v) in buf[from..to].iter_mut().zip(under) {
                *b = ((u32::from(*b) * u32::from(v) + 127) / 255) as u8;
            }
            if under.len() < to - from {
                buf[from + under.len()..to].fill(0);
            }
            cover = Cover::Part;
        }
        for r in self.state.round.iter().flatten() {
            if y < r.y0 || y >= r.y1 || x + n <= r.x0 || x >= r.x1 {
                return Cover::Nothing;
            }
            // Between the corners' columns of a straight row, and of a curved one away from the corners.
            if !r.curved_row(y) && x >= r.x0 && x + n <= r.x1 {
                continue;
            }
            if cover == Cover::Full {
                buf.fill(255);
            }
            for (i, b) in buf.iter_mut().enumerate() {
                *b = ((u32::from(*b) * u32::from(r.coverage(x + i as i64, y)) + 127) / 255) as u8;
            }
            cover = Cover::Part;
        }
        if cover == Cover::Part && buf.iter().all(|&b| b == 0) {
            return Cover::Nothing;
        }
        cover
    }

    /// Takes from `alpha` (the opacity of the pixels of row `y` from `x`) what the rounded clips take.
    fn mask_alpha(&self, y: i64, x: i64, alpha: &mut [u8]) {
        if !self.shaped() {
            return;
        }
        let mut buf = [0u8; 64];
        for (k, part) in alpha.chunks_mut(64).enumerate() {
            let at = x + (k * 64) as i64;
            let cov = &mut buf[..part.len()];
            match self.clip_cover(y, at, cov) {
                Cover::Full => {}
                Cover::Nothing => part.fill(0),
                Cover::Part => {
                    for (a, c) in part.iter_mut().zip(cov.iter()) {
                        *a = ((u32::from(*a) * u32::from(*c) + 127) / 255) as u8;
                    }
                }
            }
        }
    }

    /// Mixes `colors` into row `y` from `x`, each at its `alpha`, inside the clips (see [`Blend::blend_colors`]).
    fn blend_colors_in(&mut self, x: i64, y: i64, alpha: &[u8], colors: &[P::Stored]) {
        if !self.shaped() {
            self.target.blend_colors(x as i32, y as i32, alpha, colors);
            return;
        }
        let mut buf = [0u8; 64];
        for (k, (a, c)) in alpha.chunks(64).zip(colors.chunks(64)).enumerate() {
            let at = x + (k * 64) as i64;
            buf[..a.len()].copy_from_slice(a);
            self.mask_alpha(y, at, &mut buf[..a.len()]);
            self.target
                .blend_colors(at as i32, y as i32, &buf[..a.len()], c);
        }
    }

    /// Fills row `y` from `x0` to `x1` (device pixels, inside the clip) in `color` at `alpha` (0 to 255).
    fn span(
        &mut self,
        y: i64,
        x0: i64,
        x1: i64,
        color: P,
        alpha: u8,
    ) -> Result<(), Error<T::Error>> {
        if x1 <= x0 || alpha == 0 {
            return Ok(());
        }
        #[cfg(feature = "gpu")]
        if let Some(sink) = self.run_sink.as_mut() {
            let color = sink.color(P::unpack(color.into_raw()));
            // Inside the clip, so these fit.
            sink.runs.push(SinkRun {
                y: y as i32,
                x: x0 as i32,
                n: (x1 - x0) as u32,
                at: u32::MAX,
                flat: alpha,
                color,
            });
            return Ok(());
        }
        if !self.shaped() {
            return self.span_plain(y, x0, x1, color, alpha);
        }
        let mut buf = [0u8; 256];
        let mut x = x0;
        // Where the pieces the clip leaves whole began: they are filled as one run (most of a row inside a clip).
        let mut whole = x0;
        while x < x1 {
            let n = (x1 - x).min(256);
            let cov = &mut buf[..n as usize];
            match self.clip_cover(y, x, cov) {
                Cover::Full => {}
                Cover::Nothing => {
                    self.span_plain(y, whole, x, color, alpha)?;
                    whole = x + n;
                }
                Cover::Part => {
                    self.span_plain(y, whole, x, color, alpha)?;
                    whole = x + n;
                    for c in cov.iter_mut() {
                        *c = ((u32::from(*c) * u32::from(alpha) + 127) / 255) as u8;
                    }
                    self.blend_plain(x as i32, y as i32, cov, color)?;
                }
            }
            x += n;
        }
        self.span_plain(y, whole, x1, color, alpha)
    }

    /// [`span`](Self::span) with no rounded clip to look at.
    fn span_plain(
        &mut self,
        y: i64,
        x0: i64,
        x1: i64,
        color: P,
        alpha: u8,
    ) -> Result<(), Error<T::Error>> {
        if x1 <= x0 {
            return Ok(());
        }
        // Inside the clip, which is inside the target: these fit `i32`.
        let (x, y) = (x0 as i32, y as i32);
        if alpha == 255 {
            let run = Rectangle::new(EgPoint::new(x, y), EgSize::new((x1 - x0) as u32, 1));
            return self.target.fill_solid(&run, color).map_err(Error::Target);
        }
        if self.target.blend_span(x, y, (x1 - x0) as u32, alpha, color) {
            return Ok(());
        }
        // A target that cannot blend gets what is at least half covered, solid.
        if alpha >= 128 {
            let run = Rectangle::new(EgPoint::new(x, y), EgSize::new((x1 - x0) as u32, 1));
            return self.target.fill_solid(&run, color).map_err(Error::Target);
        }
        Ok(())
    }

    /// Mixes `alpha` (one entry a pixel from `(x, y)`) of `color` into the target, inside the clips; a target that cannot
    /// blend gets the pixels at least half covered, solid.
    fn blend(&mut self, x: i32, y: i32, alpha: &[u8], color: P) -> Result<(), Error<T::Error>> {
        #[cfg(feature = "gpu")]
        if let Some(sink) = self.run_sink.as_mut() {
            let color = sink.color(P::unpack(color.into_raw()));
            sink.runs.push(SinkRun {
                y,
                x,
                n: alpha.len() as u32,
                at: sink.alpha.len() as u32,
                flat: 0,
                color,
            });
            sink.alpha.extend_from_slice(alpha);
            return Ok(());
        }
        if !self.shaped() {
            return self.blend_plain(x, y, alpha, color);
        }
        let mut buf = [0u8; 64];
        for (k, part) in alpha.chunks(64).enumerate() {
            let at = i64::from(x) + (k * 64) as i64;
            buf[..part.len()].copy_from_slice(part);
            self.mask_alpha(i64::from(y), at, &mut buf[..part.len()]);
            self.blend_plain(at as i32, y, &buf[..part.len()], color)?;
        }
        Ok(())
    }

    /// [`blend`](Self::blend) with no rounded clip to look at.
    /// One pixel at `alpha` of `color`, the clip already counted.
    #[cfg(feature = "alloc")]
    fn blend_plain_one(
        &mut self,
        x: i32,
        y: i32,
        alpha: u8,
        color: P,
    ) -> Result<(), Error<T::Error>> {
        self.blend_plain(x, y, &[alpha], color)
    }

    fn blend_plain(
        &mut self,
        x: i32,
        y: i32,
        alpha: &[u8],
        color: P,
    ) -> Result<(), Error<T::Error>> {
        if self.target.blend_row(x, y, alpha, color) {
            return Ok(());
        }
        let solid = alpha
            .iter()
            .enumerate()
            .filter(|(_, a)| **a >= 128)
            .map(|(i, _)| embedded_graphics::Pixel(EgPoint::new(x + i as i32, y), color));
        self.target.draw_iter(solid).map_err(Error::Target)
    }

    /// `shape` (local pixels) in device pixels, with the rows and the columns of it that are inside the clip; none when
    /// nothing of it is.
    fn placed(&self, shape: cover::Shape) -> Option<Placed> {
        let (tx, ty) = (i64::from(self.state.tx), i64::from(self.state.ty));
        let moved = |r: cover::RoundRect| cover::RoundRect {
            x0: r.x0 + tx,
            y0: r.y0 + ty,
            x1: r.x1 + tx,
            y1: r.y1 + ty,
            rad: r.rad,
        };
        let shape = cover::Shape {
            outer: moved(shape.outer),
            inner: shape.inner.map(moved),
        };
        let clip = self.state.clip;
        let (cx0, cy0) = (i64::from(clip.x), i64::from(clip.y));
        let (cx1, cy1) = (cx0 + i64::from(clip.w), cy0 + i64::from(clip.h));
        let o = shape.outer;
        let rows = (o.y0.max(cy0), o.y1.min(cy1));
        let cols = (o.x0.max(cx0), o.x1.min(cx1));
        (cols.0 < cols.1 && rows.0 < rows.1).then_some((shape, rows, cols))
    }

    /// Paints `shape` (local pixels) in `color`, anti-aliased and clipped: rows without a curved edge as spans, the
    /// others pixel by pixel.
    fn cover(&mut self, shape: cover::Shape, color: Color) -> Result<(), Error<T::Error>> {
        let Some((shape, (y0, y1), cols)) = self.placed(shape) else {
            return Ok(());
        };
        for y in y0..y1 {
            self.cover_row(&shape, y, cols, color)?;
        }
        Ok(())
    }

    /// Paints row `y` of `shape` (device pixels) between the columns `vx0` and `vx1` in `color`.
    fn cover_row(
        &mut self,
        shape: &cover::Shape,
        y: i64,
        (vx0, vx1): (i64, i64),
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        let value: P = px(color);
        let opacity = u32::from(color.a);
        match shape.row(y) {
            cover::Row::Empty => {}
            cover::Row::Span(a, b) => self.span(y, a.max(vx0), b.min(vx1), value, color.a)?,
            cover::Row::Bars(a, b, c, d) => {
                self.span(y, a.max(vx0), b.min(vx1), value, color.a)?;
                self.span(y, c.max(vx0), d.min(vx1), value, color.a)?;
            }
            cover::Row::Curved(a, d) => {
                // The corners pixel by pixel, the straight middle as one span.
                let (b, c) = shape.corner_columns();
                let alpha = |cov: u8| (u32::from(cov) * opacity / 255) as u8;
                let mut buf = [0u8; 256];
                for (from, to) in [(a, b), (c, d)] {
                    let (mut x, end) = (from.max(vx0), to.min(vx1));
                    while x < end {
                        let n = (end - x).min(256) as usize;
                        for (i, v) in buf[..n].iter_mut().enumerate() {
                            *v = alpha(shape.coverage(x + i as i64, y));
                        }
                        self.blend(x as i32, y as i32, &buf[..n], value)?;
                        x += n as i64;
                    }
                }
                let middle = alpha(shape.coverage(b, y));
                self.span(y, b.max(vx0), c.min(vx1), value, middle)?;
            }
        }
        Ok(())
    }

    /// A gradient from the left to the right of `shape` (device pixels, `width` wide): every column has its colour, so a
    /// chunk of columns is worked out once and mixed in row by row.
    fn gradient_across(
        &mut self,
        shape: &cover::Shape,
        (y0, y1): (i64, i64),
        (vx0, vx1): (i64, i64),
        (g, width): (&Gradient, u32),
    ) -> Result<(), Error<T::Error>> {
        let (mut colors, mut opacity, mut alpha) =
            ([P::Stored::default(); 128], [0u8; 128], [0u8; 128]);
        let mut x = vx0;
        while x < vx1 {
            let n = (vx1 - x).min(128) as usize;
            for i in 0..n {
                let c = g.at((x + i as i64 - shape.outer.x0) as u32, width);
                colors[i] = P::pack(c);
                opacity[i] = c.a;
            }
            // Columns that hide what is under them are copied where the edge is straight: nothing to mix.
            let solid = opacity[..n].iter().all(|a| *a == 255);
            for y in y0..y1 {
                match shape.row(y) {
                    cover::Row::Empty => continue,
                    cover::Row::Span(a, b) if solid && a <= x && b >= x + n as i64 => {
                        if !self.shaped() {
                            self.target.put_colors(x as i32, y as i32, &colors[..n]);
                        } else {
                            alpha[..n].fill(255);
                            self.blend_colors_in(x, y, &alpha[..n], &colors[..n]);
                        }
                        continue;
                    }
                    cover::Row::Curved(..) => {
                        for i in 0..n {
                            let cov = u32::from(shape.coverage(x + i as i64, y));
                            alpha[i] = (cov * u32::from(opacity[i]) / 255) as u8;
                        }
                    }
                    _ => alpha[..n].copy_from_slice(&opacity[..n]),
                }
                self.blend_colors_in(x, y, &alpha[..n], &colors[..n]);
            }
            x += n as i64;
        }
        Ok(())
    }

    /// A gradient whose place along the way (0 at `from`, 1 at `to`) at the middle of each pixel is `at(x, y)`.
    fn gradient_field(
        &mut self,
        shape: &cover::Shape,
        (y0, y1): (i64, i64),
        (vx0, vx1): (i64, i64),
        g: &Gradient,
        at: impl Fn(f32, f32) -> f32,
    ) -> Result<(), Error<T::Error>> {
        const STEPS: u32 = 256;
        let (mut table, mut opacity) = (
            [P::Stored::default(); STEPS as usize],
            [0u8; STEPS as usize],
        );
        for k in 0..STEPS {
            let c = g.at(k, STEPS);
            table[k as usize] = P::pack(c);
            opacity[k as usize] = c.a;
        }
        let (mut colors, mut alpha) = ([P::Stored::default(); 128], [0u8; 128]);
        for y in y0..y1 {
            let row = shape.row(y);
            if matches!(row, cover::Row::Empty) {
                continue;
            }
            let fy = y as f32 + 0.5;
            let mut x = vx0;
            while x < vx1 {
                let n = (vx1 - x).min(128) as usize;
                for i in 0..n {
                    let t = at((x + i as i64) as f32 + 0.5, fy);
                    // The steps are colours `k / 255` of the way: the nearest one (NaN goes to 0).
                    let k = (t * (STEPS - 1) as f32 + 0.5).clamp(0.0, (STEPS - 1) as f32) as usize;
                    colors[i] = table[k];
                    alpha[i] = opacity[k];
                }
                if let cover::Row::Curved(..) = row {
                    for (i, a) in alpha[..n].iter_mut().enumerate() {
                        let cov = u32::from(shape.coverage(x + i as i64, y));
                        *a = (cov * u32::from(*a) / 255) as u8;
                    }
                }
                self.blend_colors_in(x, y, &alpha[..n], &colors[..n]);
                x += n as i64;
            }
        }
        Ok(())
    }

    /// A radial gradient in one pass: every pixel takes the colour of its distance from the middle of the box (the corners
    /// are the far end), looked up in a table of 256 colours. Integer thresholds carry the distance index between pixels.
    fn gradient_radial(
        &mut self,
        shape: &cover::Shape,
        (y0, y1): (i64, i64),
        (vx0, vx1): (i64, i64),
        g: &Gradient,
    ) -> Result<(), Error<T::Error>> {
        const STEPS: u32 = 256;
        let (mut table, mut opacity) = (
            [P::Stored::default(); STEPS as usize],
            [0u8; STEPS as usize],
        );
        for k in 0..STEPS {
            let c = g.at(k, STEPS);
            table[k as usize] = P::pack(c);
            opacity[k as usize] = c.a;
        }
        let o = shape.outer;
        let (w, h) = ((o.x1 - o.x0) as u64, (o.y1 - o.y0) as u64);
        // Distances are doubled so that the middle of a pixel and of the box are whole numbers; a corner is at
        // `w * w + h * h` and is the last colour.
        let inv = (u64::from((STEPS - 1) * (STEPS - 1)) << 32) / (w * w + h * h).max(1);
        let (mx, my) = (o.x0 * 2 + w as i64, o.y0 * 2 + h as i64);
        let (mut colors, mut alpha) = ([P::Stored::default(); 128], [0u8; 128]);
        let mut x = vx0;
        let mut k = 0u32;
        for y in y0..y1 {
            let dy = (y * 2 + 1 - my).unsigned_abs();
            let row = shape.row(y);
            if matches!(row, cover::Row::Empty) {
                continue;
            }
            x = vx0;
            let dy2 = dy * dy;
            while x < vx1 {
                let n = (vx1 - x).min(128) as usize;
                let mut solid = true;
                for i in 0..n {
                    let dx = ((x + i as i64) * 2 + 1 - mx).unsigned_abs();
                    let q = (((dx * dx + dy2) * inv) >> 32).min(65025) as u32;
                    while k * k > q {
                        k -= 1;
                    }
                    // q is capped at 255², so this cannot advance k past 255.
                    while (k + 1) * (k + 1) <= q {
                        k += 1;
                    }
                    let index = k as usize;
                    colors[i] = table[index];
                    alpha[i] = opacity[index];
                    solid &= opacity[index] == 255;
                }
                match row {
                    cover::Row::Span(a, b) if solid && a <= x && b >= x + n as i64 => {
                        if !self.shaped() {
                            self.target.put_colors(x as i32, y as i32, &colors[..n]);
                            x += n as i64;
                            continue;
                        }
                    }
                    cover::Row::Curved(..) => {
                        for (i, a) in alpha[..n].iter_mut().enumerate() {
                            let cov = u32::from(shape.coverage(x + i as i64, y));
                            *a = (cov * u32::from(*a) / 255) as u8;
                        }
                    }
                    _ => {}
                }
                self.blend_colors_in(x, y, &alpha[..n], &colors[..n]);
                x += n as i64;
            }
        }
        let _ = x;
        Ok(())
    }

    /// A shader in one pass: a row of colours at a time (up to 128 pixels) from the shader, which are blended like a gradient's.
    fn shaded(
        &mut self,
        shape: &cover::Shape,
        (y0, y1): (i64, i64),
        (vx0, vx1): (i64, i64),
        shader: &dyn Shader,
        uniforms: &Uniforms,
    ) -> Result<(), Error<T::Error>> {
        let o = shape.outer;
        let frame = ShaderCx::new((o.x1 - o.x0) as u32, (o.y1 - o.y0) as u32, uniforms);
        let (mut shades, mut colors, mut alpha) =
            ([Color::BLACK; 128], [P::Stored::default(); 128], [0u8; 128]);
        for y in y0..y1 {
            let row = shape.row(y);
            if matches!(row, cover::Row::Empty) {
                continue;
            }
            let mut x = vx0;
            while x < vx1 {
                let n = (vx1 - x).min(128) as usize;
                shader.shade_row(
                    (x - o.x0) as u32,
                    (y - o.y0) as u32,
                    &frame,
                    &mut shades[..n],
                );
                let mut solid = true;
                for i in 0..n {
                    let c = shades[i];
                    colors[i] = P::pack_rgb(c.r, c.g, c.b);
                    alpha[i] = shades[i].a;
                    solid &= alpha[i] == 255;
                }
                match row {
                    cover::Row::Span(a, b) if solid && a <= x && b >= x + n as i64 => {
                        if !self.shaped() {
                            self.target.put_colors(x as i32, y as i32, &colors[..n]);
                            x += n as i64;
                            continue;
                        }
                    }
                    cover::Row::Curved(..) => {
                        for (i, a) in alpha[..n].iter_mut().enumerate() {
                            let cov = u32::from(shape.coverage(x + i as i64, y));
                            *a = (cov * u32::from(*a) / 255) as u8;
                        }
                    }
                    _ => {}
                }
                self.blend_colors_in(x, y, &alpha[..n], &colors[..n]);
                x += n as i64;
            }
        }
        Ok(())
    }

    /// A soft shadow in one pass: every pixel gets the alpha its distance from the edge of `s` (the shadow's box, device
    /// pixels) comes to. The rows are a span where the alpha does not change (under the box, and above and below it) and
    /// pixel by pixel at the sides.
    fn shadow(
        &mut self,
        s: &soft::Soft,
        color: Color,
        hole: Option<&raster::shadow_mask::ShadowMask>,
    ) -> Result<(), Error<T::Error>> {
        let clip = self.state.clip;
        let (cx0, cy0) = (i64::from(clip.x), i64::from(clip.y));
        let (cx1, cy1) = (cx0 + i64::from(clip.w), cy0 + i64::from(clip.h));
        let (x0, y0, x1, y1) = s.reach();
        let (x0, x1) = (x0.max(cx0), x1.min(cx1));
        // All of it beside the clip.
        if x0 >= x1 {
            return Ok(());
        }
        let value: P = px(color);
        // The columns at each end, worked out once: on a straight row they are the same every row.
        let mut ends = [[0u8; SIDE]; 2];
        let starts = [x0, (x1 - SIDE as i64).max(x0)];
        for (end, &start) in ends.iter_mut().zip(&starts) {
            for (i, v) in end.iter_mut().enumerate() {
                *v = s.side_alpha(start + i as i64, color.a);
            }
        }
        let sides = Sides { ends, starts };
        for y in y0.max(cy0)..y1.min(cy1) {
            let row = s.row(y);
            // A row above or below the box the shadow does not reach. (Beside the box the row's share, at a point deeper
            // in than any of the row's, may be nothing where its pixels are not.)
            if row.share == 0 && row.past > 0 {
                continue;
            }
            match hole.filter(|h| y >= h.bounds.y0 && y < h.bounds.y1) {
                None => self.shadow_run(s, y, row, (x0, x1), value, color.a, None, Some(&sides))?,
                Some(h) => {
                    // Beside the box as always; under it only what its edge leaves uncovered, and on a straight row
                    // nothing at all (its edges lie on whole pixels).
                    let (hx0, hx1) = (h.bounds.x0.clamp(x0, x1), h.bounds.x1.clamp(x0, x1));
                    self.shadow_run(s, y, row, (x0, hx0), value, color.a, None, Some(&sides))?;
                    self.shadow_run(s, y, row, (hx1, x1), value, color.a, None, Some(&sides))?;
                    if h.curved_row(y) {
                        self.shadow_run(s, y, row, (hx0, hx1), value, color.a, Some(h), None)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Row `y` of a shadow over the columns `[from, to)`: pixel by pixel where the alpha changes, one span where it does
    /// not; with `hole`, each pixel keeps only the part the box leaves uncovered.
    #[allow(clippy::too_many_arguments)]
    fn shadow_run(
        &mut self,
        s: &soft::Soft,
        y: i64,
        row: soft::Row,
        (from, to): (i64, i64),
        value: P,
        alpha: u8,
        hole: Option<&raster::shadow_mask::ShadowMask>,
        sides: Option<&Sides>,
    ) -> Result<(), Error<T::Error>> {
        if from >= to {
            return Ok(());
        }
        // On a straight row a column's alpha is its own, worked out once for the ends.
        let sides = sides.filter(|_| row.past <= 0);
        let (a, b, flat) = s.flat(y);
        let (a, b) = match hole {
            // Under the box's corner every pixel is its own.
            Some(_) => (to, to),
            None => (a.clamp(from, to), b.clamp(from, to)),
        };
        let mut buf = [0u8; 128];
        for (from, to) in [(from, a), (b, to)] {
            let mut x = from;
            while x < to {
                let n = (to - x).min(128) as usize;
                match sides {
                    Some(e) => {
                        for (i, v) in buf[..n].iter_mut().enumerate() {
                            let at = x + i as i64;
                            *v = e.get(at).unwrap_or_else(|| s.alpha_in(at, &row, alpha));
                        }
                    }
                    None => s.alphas_in(x, &row, alpha, &mut buf[..n]),
                }
                if let Some(h) = hole {
                    for (i, v) in buf[..n].iter_mut().enumerate() {
                        let open = 255 - u32::from(h.coverage(x + i as i64, y));
                        *v = ((u32::from(*v) * open + 127) / 255) as u8;
                    }
                }
                self.blend(x as i32, y as i32, &buf[..n], value)?;
                x += n as i64;
            }
        }
        self.span(y, a, b, value, soft::scaled(flat, alpha))
    }

    /// The translation, in pixels.
    fn offset(&self) -> (i64, i64) {
        (i64::from(self.state.tx), i64::from(self.state.ty))
    }

    /// Whether every point of `path`, moved by the translation, is inside the safe band.
    fn path_ok(&self, path: &[PathCmd]) -> bool {
        let (tx, ty) = self.offset();
        path.iter().all(|c| {
            let pts: &[Point] = match c {
                PathCmd::MoveTo(a) | PathCmd::LineTo(a) => core::slice::from_ref(a),
                PathCmd::QuadTo(a, b) => &[*a, *b],
                PathCmd::CubicTo(a, b, c) => &[*a, *b, *c],
                PathCmd::Close => &[],
            };
            pts.iter()
                .all(|p| in_band(i64::from(p.x) + tx) && in_band(i64::from(p.y) + ty))
        })
    }

    /// Paints an outline's coverage in `color`, clipped.
    #[cfg(any(not(feature = "alloc"), feature = "icons"))]
    fn coverage(
        &mut self,
        outline: &fill::Outline,
        rule: fill::Rule,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        #[cfg(feature = "alloc")]
        return self.with_paths(|r, sc| r.coverage_in(&mut sc.rows, outline, rule, color));
        #[cfg(not(feature = "alloc"))]
        self.coverage_in(&mut fill::Rows::new(), outline, rule, color)
    }

    /// Paints an outline with the supplied row room.
    fn coverage_in(
        &mut self,
        rows: &mut fill::Rows,
        outline: &fill::Outline,
        rule: fill::Rule,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        let clip = self.state.clip;
        if clip.is_empty() || outline.is_empty() {
            return Ok(());
        }
        let (x0, y0) = (i64::from(clip.x), i64::from(clip.y));
        let bounds = (x0, y0, x0 + i64::from(clip.w), y0 + i64::from(clip.h));
        let value: P = px(color);
        let opacity = u32::from(color.a);
        let mut result = Ok(());
        let mut buf = [0u8; 256];
        fill::rasterize_in(rows, outline, rule, bounds, |y, x, run| {
            if result.is_err() {
                return;
            }
            result = match run {
                // The inside of the shape: one fill, or one mix at the colour's alpha.
                fill::Run::Solid(n) => self.span(y, x, x + n as i64, value, color.a),
                fill::Run::Edge(alpha) if opacity == 255 => {
                    self.blend(x as i32, y as i32, alpha, value)
                }
                fill::Run::Edge(alpha) => {
                    let n = alpha.len().min(256);
                    for (b, &a) in buf.iter_mut().zip(&alpha[..n]) {
                        *b = (u32::from(a) * opacity / 255) as u8;
                    }
                    self.blend(x as i32, y as i32, &buf[..n], value)
                }
            };
        })
        .map_err(|_| Error::TooComplex)?;
        result
    }

    /// Runs `f` with the outline and room kept for paths, taken out of the renderer while it runs.
    #[cfg(feature = "alloc")]
    fn with_paths<R>(&mut self, f: impl FnOnce(&mut Self, &mut fill::Scratch) -> R) -> R {
        let mut sc = self
            .paths
            .take()
            .unwrap_or_else(|| alloc::boxed::Box::new(fill::Scratch::new()));
        let r = f(self, &mut sc);
        self.paths = Some(sc);
        r
    }

    /// For the GPU engine: the coverage [`fill_path`](Renderer::fill_path) (no `stroke`) or
    /// [`stroke_path`](Renderer::stroke_path) (`stroke` wide) gives `path`, inside the clip, as runs in `out`. `None`
    /// when the CPU engine has to draw it (a transform, a shaped clip, a path out of range or too complex): it says
    /// why.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_path_cover(
        &mut self,
        path: &[PathCmd],
        stroke: Option<u32>,
        out: &mut Spans,
    ) -> Option<()> {
        out.clear();
        if !self.gpu_plain() || !self.path_ok(path) {
            return None;
        }
        let clip = self.state.clip;
        let (x0, y0) = (i64::from(clip.x), i64::from(clip.y));
        let bounds = (x0, y0, x0 + i64::from(clip.w), y0 + i64::from(clip.h));
        self.gpu_path_cover_inner(path, stroke, self.offset(), bounds, out, false)
    }

    /// Rasterizes a path in a bounded local coordinate system for the GPU's translation-independent cache.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_path_cover_at(
        &mut self,
        path: &[PathCmd],
        stroke: Option<u32>,
        offset: (i64, i64),
        bounds: (i64, i64, i64, i64),
        out: &mut Spans,
    ) -> Option<()> {
        self.gpu_path_cover_inner(path, stroke, offset, bounds, out, true)
    }

    #[cfg(feature = "gpu")]
    fn gpu_path_cover_inner(
        &mut self,
        path: &[PathCmd],
        stroke: Option<u32>,
        offset: (i64, i64),
        bounds: (i64, i64, i64, i64),
        out: &mut Spans,
        complete: bool,
    ) -> Option<()> {
        out.clear();
        self.with_paths(|_, sc| {
            let rule = match stroke {
                Some(w) => {
                    sc.outline.stroke_in(path, w.min(MAX_STROKE), offset).ok()?;
                    fill::Rule::NonZero
                }
                None => {
                    sc.outline.fill_in(path, offset).ok()?;
                    fill::Rule::EvenOdd
                }
            };
            if complete && !sc.outline.within(bounds) {
                return None;
            }
            fill::rasterize_in(&mut sc.rows, &sc.outline, rule, bounds, |y, x, run| {
                out.push(y, x, run);
            })
            .ok()?;
            #[cfg(feature = "gpu-profile")]
            {
                out.path_segments = u64::try_from(sc.outline.segment_count()).unwrap_or(u64::MAX);
            }
            Some(())
        })
    }

    /// Styled stroke coverage for GPU mixing; the CPU builds and, if needed, transforms its outline.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_stroke_style_cover(
        &mut self,
        path: &[PathCmd],
        style: &fusuma_render::StrokeStyle<'_>,
        out: &mut Spans,
    ) -> Result<bool, Error<T::Error>>
    where
        L: AsRef<[P::Stored]> + AsMut<[P::Stored]>,
        T::Error: core::fmt::Debug,
    {
        use fusuma_render::{StrokeCap, StrokeJoin};
        out.clear();
        if !matches!(
            style.cap,
            StrokeCap::Butt | StrokeCap::Round | StrokeCap::Square
        ) || !matches!(
            style.join,
            StrokeJoin::Miter { .. } | StrokeJoin::Round | StrokeJoin::Bevel
        ) {
            return Ok(false);
        }
        if style.width == 0 {
            return Ok(true);
        }
        let xf = self.xf();
        if xf.is_none() && !self.path_ok(path) {
            return Ok(true);
        }
        let clip = self.state.clip;
        let (x0, y0) = (i64::from(clip.x), i64::from(clip.y));
        let bounds = (x0, y0, x0 + i64::from(clip.w), y0 + i64::from(clip.h));
        let mut style = *style;
        style.width = style.width.min(MAX_STROKE);
        self.with_paths(|r, sc| {
            sc.outline
                .stroke_style_in(path, &style, if xf.is_some() { (0, 0) } else { r.offset() })
                .map_err(|_| Error::TooComplex)?;
            if let Some(xf) = xf {
                sc.outline.map(|p| transform::map_units(xf, p));
            }
            fill::rasterize_in(
                &mut sc.rows,
                &sc.outline,
                fill::Rule::NonZero,
                bounds,
                |y, x, run| out.push(y, x, run),
            )
            .map_err(|_| Error::TooComplex)
        })?;
        Ok(true)
    }

    /// The outline of filling `shape` in `rect` (no `stroke`) or of its ring `stroke` wide, moved to the device, and
    /// the rule it is filled by: what `fill_shape` and `stroke_shape` cover when they do not draw a box.
    #[cfg(not(feature = "alloc"))]
    fn shape_outline(
        &self,
        rect: Rect,
        shape: fusuma_render::Shape,
        stroke: Option<u32>,
    ) -> Result<(fill::Outline, fill::Rule), Error<T::Error>> {
        let outline = raster::shape::outline(rect, shape, self.offset(), stroke)
            .map_err(|_| Error::TooComplex)?;
        let rule = if stroke.is_some() {
            fill::Rule::EvenOdd
        } else {
            fill::Rule::NonZero
        };
        Ok((outline, rule))
    }

    /// For the GPU engine: the coverage [`fill_shape`](Renderer::fill_shape) (no `stroke`) or
    /// [`stroke_shape`](Renderer::stroke_shape) (`stroke` wide) gives `shape` in `rect` where it is not a box, inside
    /// the clip, as runs in `out` (nothing but a translation and clips apply: [`gpu_plain`](Self::gpu_plain)).
    ///
    /// # Errors
    /// [`Error::TooComplex`] as those give it.
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_shape_cover(
        &mut self,
        rect: Rect,
        shape: fusuma_render::Shape,
        stroke: Option<u32>,
        out: &mut Spans,
    ) -> Result<(), Error<T::Error>> {
        out.clear();
        let clip = self.state.clip;
        let (x0, y0) = (i64::from(clip.x), i64::from(clip.y));
        let bounds = (x0, y0, x0 + i64::from(clip.w), y0 + i64::from(clip.h));
        self.with_paths(|r, sc| {
            raster::shape::outline_in(&mut sc.outline, rect, shape, r.offset(), stroke)
                .map_err(|_| Error::TooComplex)?;
            let rule = if stroke.is_some() {
                fill::Rule::EvenOdd
            } else {
                fill::Rule::NonZero
            };
            fill::rasterize_in(&mut sc.rows, &sc.outline, rule, bounds, |y, x, run| {
                out.push(y, x, run)
            })
            .map_err(|_| Error::TooComplex)
        })
    }

    /// `rect` (the current space) in device pixels.
    fn device(&self, rect: Rect) -> Rect {
        rect.translate(self.state.tx, self.state.ty)
    }

    /// Paints an outline's coverage in `paint`, clipped: a gradient runs across `rect` (the current space) as
    /// `fill_gradient` of that box would run, each pixel its own colour.
    #[cfg(not(feature = "alloc"))]
    fn paint_coverage(
        &mut self,
        outline: &fill::Outline,
        rule: fill::Rule,
        paint: fusuma_render::Paint,
        rect: Rect,
    ) -> Result<(), Error<T::Error>> {
        self.paint_coverage_in(&mut fill::Rows::new(), outline, rule, paint, rect)
    }

    fn paint_coverage_in(
        &mut self,
        rows: &mut fill::Rows,
        outline: &fill::Outline,
        rule: fill::Rule,
        paint: fusuma_render::Paint,
        rect: Rect,
    ) -> Result<(), Error<T::Error>> {
        let g = match paint {
            fusuma_render::Paint::Solid(c) => return self.coverage_in(rows, outline, rule, c),
            fusuma_render::Paint::Gradient(g) => g,
        };
        let clip = self.state.clip;
        if clip.is_empty() || outline.is_empty() {
            return Ok(());
        }
        let field = Field::new(&g, self.device(rect));
        let (x0, y0) = (i64::from(clip.x), i64::from(clip.y));
        let bounds = (x0, y0, x0 + i64::from(clip.w), y0 + i64::from(clip.h));
        let (mut colors, mut alpha) = ([P::Stored::default(); 128], [0u8; 128]);
        fill::rasterize_in(rows, outline, rule, bounds, |y, x, run| {
            let (n, edge) = match run {
                fill::Run::Solid(n) => (n, None),
                fill::Run::Edge(a) => (a.len(), Some(a)),
            };
            let mut done = 0;
            while done < n {
                let k = (n - done).min(128);
                let at = x + done as i64;
                for i in 0..k {
                    let c = field.color(at + i as i64, y);
                    colors[i] = P::pack(c);
                    let cov = edge.map_or(255, |a| u32::from(a[done + i]));
                    alpha[i] = (cov * u32::from(c.a) / 255) as u8;
                }
                self.blend_colors_in(at, y, &alpha[..k], &colors[..k]);
                done += k;
            }
        })
        .map_err(|_| Error::TooComplex)
    }

    /// Draws `text` from a glyph atlas (smooth text), clipped, each glyph's coverage blended into the target.
    /// Draws `text` laid out at run time with its left (as `style.align` places it) and top at `at`: each glyph's mask
    /// blended in the colour, through the clip and the masks. `None` when the engine has not the font.
    #[cfg(feature = "text")]
    fn draw_laid(
        &mut self,
        text: &str,
        at: Point,
        style: &TextStyle,
        size: text::LayoutSize,
    ) -> Option<Result<Size, Error<T::Error>>> {
        let (tx, ty) = (i64::from(self.state.tx), i64::from(self.state.ty));
        let empty = self.state.clip.is_empty();
        // The masks are lent out while the target is drawn on (taking them asks the allocator for nothing).
        let mut glyphs = core::mem::take(&mut self.glyphs);
        let mut result = Ok(());
        let measured = core::cell::Cell::new(Size::new(0, 0));
        let found = glyphs.draw_layout_kind(
            text,
            style.font,
            size,
            style.color,
            |laid| {
                measured.set(laid.size);
                if text.is_empty() || style.color.a == 0 {
                    return None;
                }
                let left = left_edge(at.x, laid.size.w, style.align);
                let (ox, oy) = (i64::from(left) + tx, i64::from(at.y) + ty);
                // Places are `f32`, whole pixels only up to about 16 million.
                (!empty && ox.abs() <= 1 << 22 && oy.abs() <= 1 << 22)
                    .then_some((ox as f32, oy as f32))
            },
            |g| {
                if result.is_ok() {
                    result = self.blend_mask(g.mask, g.at, style.color);
                }
            },
        );
        self.glyphs = glyphs;
        found.then(|| result.map(|()| measured.get()))
    }

    /// Measures vector text using an explicit em size and line height. Returns `None` if
    /// runtime text is off, the current state has a non-translation affine transform, the
    /// metrics are zero, or the requested font is unavailable, bitmap or icons. It never
    /// falls back to atlas or bitmap drawing (configured font fallbacks still apply).
    ///
    /// The matching [`draw_text_with_metrics`](Self::draw_text_with_metrics) uses the same
    /// shaped layout if the text, font, metrics, and configured fonts are unchanged.
    #[cfg(feature = "text")]
    pub fn measure_text_with_metrics(
        &self,
        text: &str,
        style: &TextStyle,
        metrics: TextMetrics,
    ) -> Option<Size> {
        if !self.run_time_text || self.state.xf.is_some() {
            return None;
        }
        self.glyphs
            .with(|e| e.measure_with_metrics(text, style.font, metrics))
    }

    /// Draws runtime vector text with explicit metrics, returning the measured size of
    /// the exact layout used for placement (even when clipped or outside the safe band). `style.size` is ignored; the metrics supply both
    /// em size and line height. Color and horizontal alignment come from `style`. Translation,
    /// clipping and masks work as for normal runtime text. Ink can overflow the line box.
    ///
    /// Returns `Ok(None)` and draws nothing in the same unsupported cases as
    /// [`measure_text_with_metrics`](Self::measure_text_with_metrics), including affine
    /// transforms. Empty or transparent text still returns its measurement when supported.
    /// This inherent method is CPU-only. The standard [`Renderer`] operations on CPU and
    /// GPU instead use the metrics in `style`; use the same metrics there to keep caret,
    /// selection, ink, measurement and paint in agreement.
    ///
    /// # Errors
    /// Returns the target error if blending a glyph fails; earlier glyphs may already be painted.
    #[cfg(feature = "text")]
    pub fn draw_text_with_metrics(
        &mut self,
        text: &str,
        at: Point,
        style: &TextStyle,
        metrics: TextMetrics,
    ) -> Result<Option<Size>, Error<T::Error>> {
        if !self.run_time_text || self.state.xf.is_some() {
            return Ok(None);
        }
        self.draw_laid(text, at, style, text::LayoutSize::Explicit(metrics))
            .transpose()
    }

    /// Measures runtime vector text with explicit metrics and letter spacing. Has the same
    /// support restrictions as [`measure_text_with_metrics`](Self::measure_text_with_metrics).
    #[cfg(feature = "text")]
    pub fn measure_text_with_spacing(
        &self,
        text: &str,
        style: &TextStyle,
        spacing: TextSpacing,
    ) -> Option<Size> {
        if !self.run_time_text || self.state.xf.is_some() {
            return None;
        }
        self.glyphs
            .with(|e| e.measure_with_spacing(text, style.font, spacing))
    }

    /// Draws spaced runtime vector text and returns the size of the layout actually placed.
    /// `style.size` is ignored. Support, clipping and error behavior match
    /// [`draw_text_with_metrics`](Self::draw_text_with_metrics). Use the same `spacing`,
    /// font configuration and text for measuring, drawing and editing.
    ///
    /// # Errors
    /// Returns the target error if a glyph fails to blend; earlier glyphs may be painted.
    #[cfg(feature = "text")]
    pub fn draw_text_with_spacing(
        &mut self,
        text: &str,
        at: Point,
        style: &TextStyle,
        spacing: TextSpacing,
    ) -> Result<Option<Size>, Error<T::Error>> {
        if !self.run_time_text || self.state.xf.is_some() {
            return Ok(None);
        }
        self.draw_laid(text, at, style, text::LayoutSize::Spaced(spacing))
            .transpose()
    }

    /// Caret x in logical pixels from the laid-out text's left edge, using the same
    /// spaced shaping as paint. Support restrictions match `measure_text_with_spacing`.
    #[cfg(feature = "text")]
    pub fn caret_x_with_spacing(
        &self,
        text: &str,
        style: &TextStyle,
        spacing: TextSpacing,
        at: usize,
    ) -> Option<f32> {
        if !self.run_time_text || self.state.xf.is_some() {
            return None;
        }
        self.glyphs
            .with(|e| e.caret_x_with_spacing(text, style.font, spacing, at))
    }

    /// Byte nearest `x`, measured from the laid-out text's left edge, using the same
    /// spaced shaping as paint. Support restrictions match `measure_text_with_spacing`.
    #[cfg(feature = "text")]
    pub fn index_at_with_spacing(
        &self,
        text: &str,
        style: &TextStyle,
        spacing: TextSpacing,
        x: f32,
    ) -> Option<usize> {
        if !self.run_time_text || self.state.xf.is_some() {
            return None;
        }
        self.glyphs
            .with(|e| e.index_at_with_spacing(text, style.font, spacing, x))
    }

    /// Selection x-spans relative to the laid-out text's left edge, using the same
    /// spaced shaping as paint. Support restrictions match `measure_text_with_spacing`.
    #[cfg(feature = "text")]
    pub fn selection_spans_with_spacing(
        &self,
        text: &str,
        style: &TextStyle,
        spacing: TextSpacing,
        lo: usize,
        hi: usize,
    ) -> Option<alloc::vec::Vec<(f32, f32)>> {
        if !self.run_time_text || self.state.xf.is_some() {
            return None;
        }
        self.glyphs
            .with(|e| e.selection_spans_with_spacing(text, style.font, spacing, lo, hi))
    }

    /// Blends `m` in `color` with its place at `at` (device pixels): its top left `m.left, m.top` from there, through the
    /// clip and the masks.
    #[cfg(feature = "text")]
    fn blend_mask(
        &mut self,
        m: &text::Mask,
        at: (i64, i64),
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        let clip = self.state.clip;
        let (cx0, cy0) = (i64::from(clip.x), i64::from(clip.y));
        let (cx1, cy1) = (cx0 + i64::from(clip.w), cy0 + i64::from(clip.h));
        let value: P = px(color);
        let opacity = u32::from(color.a);
        let mut buf = [0u8; 256];
        let (gx, gy) = (at.0 + i64::from(m.left), at.1 + i64::from(m.top));
        let (x0, x1) = (gx.max(cx0), (gx + i64::from(m.w)).min(cx1));
        let (y0, y1) = (gy.max(cy0), (gy + i64::from(m.h)).min(cy1));
        #[cfg(feature = "gpu")]
        if !m.colors.is_empty()
            && let Some(sink) = self.glyph_sink.as_mut()
            && x0 < x1
            && y0 < y1
        {
            // A colour glyph kept in the atlas, a word a pixel, for the GPU to mix; one that does not fit is mixed
            // here (and goes up with what the CPU engine drew).
            let atlas = &mut sink.atlas;
            #[cfg(feature = "gpu-profile")]
            if atlas.glyphs.contains_key(&m.serial) {
                sink.atlas_hits += 1;
            } else {
                sink.atlas_misses += 1;
            }
            let kept = match atlas.glyphs.get(&m.serial) {
                Some(&at) => Some(at),
                // Every colour mask is kept by the CPU engine, so has a serial.
                None if atlas.keeps(m.alpha.len() * 4) => {
                    let words: alloc::vec::Vec<u8> = m
                        .alpha
                        .iter()
                        .zip(&m.colors)
                        .flat_map(|(&a, c)| [c.b, c.g, c.r, a])
                        .collect();
                    let at = atlas.put(&words);
                    if let Some(at) = at {
                        atlas.glyphs.insert(m.serial, at);
                    }
                    at
                }
                None => None,
            };
            if let Some(at) = kept {
                let first = (y0 - gy) as u32 * m.w + (x0 - gx) as u32;
                sink.glyphs.push(SunkGlyph {
                    // Inside the clip, so these fit `i32`.
                    area: [x0 as i32, y0 as i32, x1 as i32, y1 as i32],
                    color,
                    at: at / 4 + first,
                    stride: m.w,
                    kept: true,
                    colored: true,
                });
                return Ok(());
            }
        }
        if !m.colors.is_empty() {
            // A colour glyph: each pixel its own colour at its own coverage. The text's colour, its alpha too, is only
            // in what the glyph paints in the foreground (as CSS draws an emoji in translucent text: not faded).
            let mut colors = [P::Stored::default(); 256];
            for y in y0..y1 {
                let from_row = (y - gy) as usize * m.w as usize;
                let mut x = x0;
                while x < x1 {
                    let n = ((x1 - x) as usize).min(256);
                    let from = from_row + (x - gx) as usize;
                    for i in 0..n {
                        buf[i] = m.alpha[from + i];
                        colors[i] = P::pack(m.colors[from + i]);
                    }
                    self.blend_colors_in(x, y, &buf[..n], &colors[..n]);
                    x += n as i64;
                }
            }
            return Ok(());
        }
        #[cfg(feature = "gpu")]
        if let Some(sink) = self.glyph_sink.as_mut()
            && x0 < x1
            && y0 < y1
        {
            // Inside the clip, so these fit `i32`.
            let area = [x0 as i32, y0 as i32, x1 as i32, y1 as i32];
            let first = (y0 - gy) as u32 * m.w + (x0 - gx) as u32;
            let atlas = &mut sink.atlas;
            #[cfg(feature = "gpu-profile")]
            if atlas.glyphs.contains_key(&m.serial) {
                sink.atlas_hits += 1;
            } else {
                sink.atlas_misses += 1;
            }
            let kept = match atlas.glyphs.get(&m.serial) {
                Some(&at) => Some(at),
                None if m.serial != 0 => {
                    let at = atlas.put(&m.alpha);
                    if let Some(at) = at {
                        atlas.glyphs.insert(m.serial, at);
                    }
                    at
                }
                None => None,
            };
            let glyph = match kept {
                Some(at) => SunkGlyph {
                    area,
                    color,
                    at: at + first,
                    stride: m.w,
                    kept: true,
                    colored: false,
                },
                None => {
                    let from = sink.alpha.len();
                    for y in y0..y1 {
                        let row = &m.alpha[(y - gy) as usize * m.w as usize..][..m.w as usize];
                        sink.alpha
                            .extend_from_slice(&row[(x0 - gx) as usize..(x1 - gx) as usize]);
                    }
                    SunkGlyph {
                        area,
                        color,
                        at: from as u32,
                        stride: (x1 - x0) as u32,
                        kept: false,
                        colored: false,
                    }
                }
            };
            sink.glyphs.push(glyph);
            return Ok(());
        }
        for y in y0..y1 {
            let row = &m.alpha[(y - gy) as usize * m.w as usize..][..m.w as usize];
            let mut x = x0;
            while x < x1 {
                let n = ((x1 - x) as usize).min(256);
                let from = (x - gx) as usize;
                for (b, &a) in buf.iter_mut().zip(&row[from..from + n]) {
                    *b = (u32::from(a) * opacity / 255) as u8;
                }
                // Inside the clip, so these fit `i32`.
                self.blend(x as i32, y as i32, &buf[..n], value)?;
                x += n as i64;
            }
        }
        Ok(())
    }

    #[cfg(feature = "fonts")]
    fn draw_atlas_text(
        &mut self,
        atlas: &fusuma_fonts::atlas::Atlas,
        text: &str,
        at: Point,
        style: &TextStyle,
    ) -> Result<(), Error<T::Error>> {
        let width = atlas.width(text);
        let left = left_edge(at.x, width, style.align);
        // A smaller atlas than asked sits in the middle of the line, as the bitmap font does.
        let lift = (style.size.saturating_sub(u32::from(atlas.line)) / 2) as i32;
        let origin = self.shift(Point::new(left, at.y.saturating_add(lift)));
        if !Self::point_ok(origin) || self.state.clip.is_empty() {
            return Ok(());
        }
        let clip = self.state.clip;
        let (cx0, cy0) = (i64::from(clip.x), i64::from(clip.y));
        let (cx1, cy1) = (cx0 + i64::from(clip.w), cy0 + i64::from(clip.h));
        let color: P = px(style.color);
        let opacity = u32::from(style.color.a);
        let mut buf = [0u8; 256];
        let mut pen: i64 = 0;
        let mut prev: Option<char> = None;
        for ch in text.chars() {
            let Some(g) = atlas.glyph_or_replacement(ch) else {
                continue;
            };
            // The pair's kerning, as a shaper would apply it.
            if let Some(p) = prev {
                pen += i64::from(atlas.kern(p, ch));
            }
            prev = Some(ch);
            let gx = i64::from(origin.x) + (pen + 32) / 64 + i64::from(g.left);
            let gy = i64::from(origin.y) + i64::from(g.top);
            pen += i64::from(g.advance);
            let (x0, x1) = (gx.max(cx0), (gx + i64::from(g.width)).min(cx1));
            if x0 >= x1 {
                continue;
            }
            for row in 0..u32::from(g.height) {
                let y = gy + i64::from(row);
                if y < cy0 || y >= cy1 {
                    continue;
                }
                let n = (x1 - x0) as usize;
                for (i, a) in buf[..n].iter_mut().enumerate() {
                    let c = u32::from(atlas.coverage_at(g, (x0 - gx) as u32 + i as u32, row));
                    *a = (c * 17 * opacity / 255) as u8;
                }
                // Inside the band checked above, so these fit `i32`.
                self.blend(x0 as i32, y as i32, &buf[..n], color)?;
            }
        }
        Ok(())
    }
}

/// `rect` with corners of `rad` (1/256 px), cut to half its shorter side.
pub(crate) fn round_rect(rect: Rect, rad: i64) -> cover::RoundRect {
    let (x, y) = (i64::from(rect.x), i64::from(rect.y));
    cover::RoundRect::new(x, y, x + i64::from(rect.w), y + i64::from(rect.h), rad)
}

/// The atlas for `style`'s font at its size in `set`, when smooth text is built in and the font is not the bitmap one.
#[cfg(feature = "fonts")]
fn atlas_for(
    set: &fusuma_fonts::FontSet,
    style: &TextStyle,
) -> Option<&'static fusuma_fonts::atlas::Atlas> {
    use fusuma_fonts::Face;
    let face = match style.font {
        fusuma_render::Font::Sans => Face::Sans,
        fusuma_render::Font::SansMedium => Face::SansMedium,
        fusuma_render::Font::SansSemibold => Face::SansSemibold,
        fusuma_render::Font::SansBold => Face::SansBold,
        fusuma_render::Font::Mono => Face::Mono,
        // The icons are drawn from their shapes (`icon.rs`), not from an atlas.
        fusuma_render::Font::Icons => return None,
        fusuma_render::Font::Bitmap => return None,
    };
    fusuma_fonts::atlas::for_face(set, face, style.size)
}

impl<P: Pixel, T: DrawTarget<Color = P> + Blend<P>, L: AsRef<[P::Stored]> + AsMut<[P::Stored]>>
    Embedded<T, L>
where
    T::Error: Debug,
{
    /// Opens a layer whose group is drawn alone over `rect` (device pixels) grown by how far `filter` reaches, on a clear
    /// area, the picture under it kept: [`filter_back`](Self::filter_back) puts the filtered group back over it. Only a
    /// target with an alpha that blends, with `alloc`; otherwise the group is drawn as it is.
    fn push_alone(&mut self, rect: Rect, alone: Alone) -> Result<bool, Error<T::Error>> {
        if P::BITS[3] == 0 || !self.target.can_blend() || cfg!(not(feature = "alloc")) {
            return self.push_layer(rect, 255).map(|_| false);
        }
        #[cfg(not(feature = "alloc"))]
        let grow = 0;
        #[cfg(feature = "alloc")]
        let grow = match alone {
            Alone::Filter(f) => filter::reach(f).min(i32::MAX as u32 / 4) as i32,
            Alone::Compose(_) | Alone::Mask => 0,
        };
        let wide = Rect::new(
            rect.x.saturating_sub(grow),
            rect.y.saturating_sub(grow),
            rect.w.saturating_add(2 * grow as u32),
            rect.h.saturating_add(2 * grow as u32),
        );
        let slot = self.layer_depth;
        // The group is drawn as far past the clip as the filter reaches, the clip cutting only what it makes.
        let clip = self.state.clip;
        self.state.clip = self.clip_grown(grow as u32);
        let kept = self.push_layer_kept(wide, 255, BlendMode::Normal, true);
        if !matches!(kept, Ok(true)) {
            self.state.clip = clip;
            return kept;
        }
        // The group is drawn inside the area only, on nothing.
        let area = self.layers[slot].area;
        self.layers[slot].clip = clip;
        self.state.clip = area;
        let clear = [P::Stored::default(); 128];
        for y in area.y..area.bottom() {
            for x in (area.x..area.right()).step_by(128) {
                let n = (area.right() - x).min(128) as usize;
                if !self.target.put_colors(x, y, &clear[..n]) {
                    // A target that cannot be written row by row: drawn sharp, as it is.
                    self.state.clip = self.layers[slot].clip;
                    self.layers[slot].kept = None;
                    self.stored -= area.w as usize * area.h as usize;
                    return Ok(false);
                }
            }
        }
        self.layers[slot].alone = Some(alone);
        Ok(true)
    }
}

impl<P: Pixel, T: DrawTarget<Color = P> + Blend<P>, L: AsRef<[P::Stored]> + AsMut<[P::Stored]>>
    Renderer for Embedded<T, L>
where
    T::Error: Debug,
{
    type Error = Error<T::Error>;

    fn size(&self) -> Size {
        self.size
    }

    fn capabilities(&self) -> Capabilities {
        // Fills, strokes, text and images mix into a target that can blend.
        let blend = self.target.can_blend();
        Capabilities {
            alpha: blend,
            antialiasing: blend,
            // A colour for every row or column of a gradient with its corners smooth, and a shadow that fades pixel by pixel.
            effects: blend,
            layers: blend && !self.store.as_ref().is_empty(),
            retains_picture: true,
            transforms: cfg!(feature = "alloc"),
            squircle: true,
        }
    }

    fn save(&mut self) -> Result<(), Self::Error> {
        let slot = self.stack.get_mut(self.depth).ok_or(Error::StackFull)?;
        *slot = self.state;
        self.depth += 1;
        Ok(())
    }

    fn restore(&mut self) -> Result<(), Self::Error> {
        self.depth = self.depth.checked_sub(1).ok_or(Error::StackEmpty)?;
        self.state = self.stack[self.depth];
        Ok(())
    }

    fn clip(&mut self, rect: Rect) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_clip_shape(xf, rect, fusuma_render::Shape::Rect);
        }
        let device = rect.translate(self.state.tx, self.state.ty);
        self.state.clip = self.state.clip.intersect(&device);
        Ok(())
    }

    fn clip_rounded(&mut self, rect: Rect, radius: u32) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_clip_shape(
                xf,
                rect,
                fusuma_render::Shape::rounded(radius.min(u32::from(u16::MAX)) as u16),
            );
        }
        self.clip(rect)?;
        let device = rect.translate(self.state.tx, self.state.ty);
        let rad = i64::from(radius.min(device.w / 2).min(device.h / 2));
        // A square corner is the rectangle already; so is a third rounded clip (two is what a state holds).
        if rad == 0 {
            return Ok(());
        }
        if let Some(slot) = self.state.round.iter_mut().find(|r| r.is_none()) {
            *slot = Some(round_rect(device, rad * 256));
        }
        Ok(())
    }

    // A path that is a rectangle is a clip this renderer holds; any other shape needs a mask it does not keep.
    fn clip_path(&mut self, path: &[PathCmd]) -> Result<bool, Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_clip_path(xf, path).map(|()| true);
        }
        if let Some(rect) = fusuma_render::as_rect(path) {
            return self.clip(rect).map(|()| true);
        }
        #[cfg(feature = "alloc")]
        {
            let mut sc = self
                .paths
                .take()
                .unwrap_or_else(|| alloc::boxed::Box::new(fill::Scratch::new()));
            if sc.outline.fill_in(path, self.offset()).is_err() {
                self.paths = Some(sc);
                return Err(Error::TooComplex);
            }
            let fill::Scratch { outline, rows } = &mut *sc;
            let clipped =
                self.clip_by(|bounds, put| {
                    fill::rasterize_in(rows, outline, fill::Rule::EvenOdd, bounds, |y, x, run| {
                        match run {
                            fill::Run::Solid(n) => put(y, x, &[255; 1][..], n),
                            fill::Run::Edge(a) => put(y, x, a, 0),
                        }
                    })
                    .map_err(|_| Error::TooComplex)
                });
            self.paths = Some(sc);
            clipped?;
            return Ok(true);
        }
        #[allow(unreachable_code)]
        Ok(false)
    }

    fn shift_area(&mut self, rect: Rect, dy: i32) -> bool {
        if self.state.xf.is_some() {
            return false;
        }
        let device = rect.translate(self.state.tx, self.state.ty);
        let surface = Rect::new(0, 0, self.size.w, self.size.h);
        if device.is_empty() || device.intersect(&surface) != device {
            return false;
        }
        self.target
            .shift_rows(device.x, device.y, device.w, device.h, dy)
    }

    // Any transform with `alloc`; a move by whole pixels without.
    fn transform(&mut self, to: fusuma_render::Affine) -> Result<bool, Self::Error> {
        #[cfg(feature = "alloc")]
        return Ok(self.take_transform(to));
        #[cfg(not(feature = "alloc"))]
        match to.as_translation() {
            Some((dx, dy)) => self.translate(dx, dy).map(|()| true),
            None => Ok(false),
        }
    }

    fn translate(&mut self, dx: i32, dy: i32) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            self.state.xf = Some(fusuma_render::Affine::translate(dx as f32, dy as f32).then(xf));
            return Ok(());
        }
        self.state.tx = self.state.tx.saturating_add(dx);
        self.state.ty = self.state.ty.saturating_add(dy);
        Ok(())
    }

    fn clear(&mut self, color: Color) -> Result<(), Self::Error> {
        if !self.shaped() {
            return self.draw(|t| t.clear(px(color)));
        }
        let clip = self.state.clip;
        for y in i64::from(clip.y)..i64::from(clip.y) + i64::from(clip.h) {
            self.span(
                y,
                i64::from(clip.x),
                i64::from(clip.x) + i64::from(clip.w),
                px(color),
                255,
            )?;
        }
        Ok(())
    }

    // A squircle, and a box whose corners differ, are filled from their outline in 1/256 px (their edges land where the
    // shape says, not on whole pixels as a path would); the rest as the trait's default does.
    fn fill_shape(
        &mut self,
        rect: Rect,
        shape: fusuma_render::Shape,
        paint: fusuma_render::Paint,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_fill_shape(xf, rect, shape, paint);
        }
        // A box with one radius is drawn by `fill_rect` and `fill_gradient`; a gradient needs blending to be smooth.
        let square = shape.uniform(rect).is_some()
            && !matches!(shape, fusuma_render::Shape::Squircle { .. });
        let gradient = matches!(paint, fusuma_render::Paint::Gradient(_));
        if square || (gradient && !self.target.can_blend()) {
            return fusuma_render::shape::fill(self, rect, shape, paint);
        }
        #[cfg(feature = "alloc")]
        return self.with_paths(|r, sc| {
            raster::shape::outline_in(&mut sc.outline, rect, shape, r.offset(), None)
                .map_err(|_| Error::TooComplex)?;
            r.paint_coverage_in(&mut sc.rows, &sc.outline, fill::Rule::NonZero, paint, rect)
        });
        #[cfg(not(feature = "alloc"))]
        {
            let (outline, rule) = self.shape_outline(rect, shape, None)?;
            self.paint_coverage(&outline, rule, paint, rect)
        }
    }

    fn stroke_shape(
        &mut self,
        rect: Rect,
        shape: fusuma_render::Shape,
        border: fusuma_render::Border,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_stroke_shape(xf, rect, shape, border);
        }
        let gradient = matches!(border.paint, fusuma_render::Paint::Gradient(_));
        let square = shape.uniform(rect).is_some()
            && !matches!(shape, fusuma_render::Shape::Squircle { .. });
        // A target that cannot blend draws a gradient in bands, inside a clip of the ring.
        if (square && !gradient) || (gradient && !self.target.can_blend()) || border.width == 0 {
            return fusuma_render::shape::stroke(self, rect, shape, border);
        }
        #[cfg(feature = "alloc")]
        return self.with_paths(|r, sc| {
            raster::shape::outline_in(&mut sc.outline, rect, shape, r.offset(), Some(border.width))
                .map_err(|_| Error::TooComplex)?;
            r.paint_coverage_in(
                &mut sc.rows,
                &sc.outline,
                fill::Rule::EvenOdd,
                border.paint,
                rect,
            )
        });
        #[cfg(not(feature = "alloc"))]
        {
            let (outline, rule) = self.shape_outline(rect, shape, Some(border.width))?;
            self.paint_coverage(&outline, rule, border.paint, rect)
        }
    }

    fn fill_rect(&mut self, rect: Rect, radius: u32, color: Color) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_shape(
                xf,
                rect,
                fusuma_render::Shape::rounded(radius.min(u32::from(u16::MAX)) as u16),
                None,
                color,
            );
        }
        if rect.is_empty() || color.a == 0 {
            return Ok(());
        }
        if radius.min(rect.w / 2).min(rect.h / 2) > 0 || color.a < 255 || self.shaped() {
            return self.cover(
                cover::Shape {
                    outer: round_rect(rect, i64::from(radius) * 256),
                    inner: None,
                },
                color,
            );
        }
        // A plain opaque rectangle is clipped exactly, whatever its coordinates.
        let visible = rect
            .translate(self.state.tx, self.state.ty)
            .intersect(&self.state.clip);
        if visible.is_empty() {
            return Ok(());
        }
        self.target
            .fill_solid(&eg_rect(visible), px(color))
            .map_err(Error::Target)
    }

    fn fill_gradient(
        &mut self,
        rect: Rect,
        radius: u32,
        gradient: Gradient,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_gradient(xf, rect, radius, gradient);
        }
        if rect.is_empty() {
            return Ok(());
        }
        // Without blending there are no smooth corners to be had: the strips every backend can draw.
        // Radial: in one pass where there is blending, and in discs where there is not (or the box is huge).
        if matches!(gradient.direction, Direction::Radial | Direction::Sweep(_))
            && (!self.target.can_blend() || rect.w.max(rect.h) > 1 << 20)
        {
            let gradient = gradient.straight();
            return effects::rings(self, rect, radius, &gradient);
        }
        if !self.target.can_blend() {
            return effects::bands(rect, radius, &gradient, |strip, color| {
                self.fill_rect(strip, 0, color)
            });
        }
        let shape = cover::Shape {
            outer: round_rect(rect, i64::from(radius) * 256),
            inner: None,
        };
        let Some((shape, rows, cols)) = self.placed(shape) else {
            return Ok(());
        };
        match gradient.direction {
            Direction::Vertical => {
                for y in rows.0..rows.1 {
                    let color = gradient.at((y - shape.outer.y0) as u32, rect.h);
                    self.cover_row(&shape, y, cols, color)?;
                }
                Ok(())
            }
            Direction::Horizontal => self.gradient_across(&shape, rows, cols, (&gradient, rect.w)),
            Direction::Radial => self.gradient_radial(&shape, rows, cols, &gradient),
            Direction::Angle(_) | Direction::Sweep(_) => {
                let field = Field::new(&gradient, self.device(rect));
                self.gradient_field(&shape, rows, cols, &gradient, |x, y| field.along(x, y))
            }
        }
    }

    fn draw_shader(
        &mut self,
        rect: Rect,
        radius: u32,
        shader: &dyn Shader,
        uniforms: Uniforms,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_shader(xf, rect, radius, shader, uniforms);
        }
        if rect.is_empty() {
            return Ok(());
        }
        let shape = cover::Shape {
            outer: round_rect(rect, i64::from(radius) * 256),
            inner: None,
        };
        let Some((shape, rows, cols)) = self.placed(shape) else {
            return Ok(());
        };
        self.shaded(&shape, rows, cols, shader, &uniforms)
    }

    fn draw_shadow(&mut self, rect: Rect, radius: u32, shadow: Shadow) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_elevation(
                xf,
                rect,
                fusuma_render::Shape::rounded(radius.min(u32::from(u16::MAX)) as u16),
                (shadow, Shadow::drop(0, 0, 0)),
                false,
            );
        }
        if rect.is_empty() || shadow.color.a == 0 || !self.target.can_blend() {
            return Ok(());
        }
        let (tx, ty) = self.offset();
        let at = (
            i64::from(rect.x) + i64::from(shadow.offset.0) + tx,
            i64::from(rect.y) + i64::from(shadow.offset.1) + ty,
        );
        let Some(soft) = soft::Soft::new(at, (rect.w, rect.h), [radius; 4], &shadow) else {
            return Ok(());
        };
        self.shadow(&soft, shadow.color, None)
    }

    /// One pass: inside the box, what a blurred copy of it, moved by the offset and drawn in by the spread, leaves
    /// uncovered, times how much of the pixel the box covers.
    fn draw_inner_shadow(
        &mut self,
        rect: Rect,
        shape: fusuma_render::Shape,
        shadow: Shadow,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_inner_shadow(xf, rect, shape, shadow);
        }
        let b = shape.bounds(rect);
        if b.is_empty() || shadow.color.a == 0 || !self.target.can_blend() {
            return Ok(());
        }
        let radii = shape.radii(rect);
        let (tx, ty) = self.offset();
        let (x, y) = (i64::from(b.x) + tx, i64::from(b.y) + ty);
        let well = raster::shadow_mask::ShadowMask::new(
            x,
            y,
            x + i64::from(b.w),
            y + i64::from(b.h),
            radii,
        );
        let at = (
            x + i64::from(shadow.offset.0),
            y + i64::from(shadow.offset.1),
        );
        let inward = Shadow {
            spread: shadow.spread.saturating_neg(),
            ..shadow
        };
        // Drawn in past nothing: the whole box is in shadow.
        let light = soft::Soft::new(at, (b.w, b.h), radii, &inward);
        let clip = self.state.clip;
        let (cx0, cy0) = (i64::from(clip.x), i64::from(clip.y));
        let (cx1, cy1) = (cx0 + i64::from(clip.w), cy0 + i64::from(clip.h));
        let (x0, x1) = (well.bounds.x0.max(cx0), well.bounds.x1.min(cx1));
        let value: P = px(shadow.color);
        let mut buf = [0u8; 128];
        for row in well.bounds.y0.max(cy0)..well.bounds.y1.min(cy1) {
            let lit = light.as_ref().map(|l| (l, l.row(row)));
            let mut at = x0;
            while at < x1 {
                let n = (x1 - at).min(128) as usize;
                for (i, v) in buf[..n].iter_mut().enumerate() {
                    let col = at + i as i64;
                    let open = lit
                        .as_ref()
                        .map_or(0, |(l, r)| u32::from(l.alpha_in(col, r, 255)));
                    let dark = (255 - open) * u32::from(shadow.color.a) / 255;
                    *v = ((dark * u32::from(well.coverage(col, row)) + 127) / 255) as u8;
                }
                self.blend(at as i32, row as i32, &buf[..n], value)?;
                at += n as i64;
            }
        }
        Ok(())
    }

    /// Both shadows in one call, each one pass; with `cut`, nothing under the box but what its round edge leaves
    /// uncovered, so a translucent box does not show its own shadow (no path clip needed).
    fn draw_elevation(
        &mut self,
        rect: Rect,
        shape: fusuma_render::Shape,
        key: Shadow,
        ambient: Shadow,
        cut: bool,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_elevation(xf, rect, shape, (key, ambient), cut);
        }
        let b = shape.bounds(rect);
        if b.is_empty() || !self.target.can_blend() {
            return Ok(());
        }
        let radii = shape.radii(rect);
        let (tx, ty) = self.offset();
        let (x, y) = (i64::from(b.x) + tx, i64::from(b.y) + ty);
        let hole = cut.then(|| {
            raster::shadow_mask::ShadowMask::new(
                x,
                y,
                x + i64::from(b.w),
                y + i64::from(b.h),
                radii,
            )
        });
        for s in [ambient, key] {
            if s.color.a == 0 {
                continue;
            }
            let at = (x + i64::from(s.offset.0), y + i64::from(s.offset.1));
            if let Some(soft) = soft::Soft::new(at, (b.w, b.h), radii, &s) {
                self.shadow(&soft, s.color, hole.as_ref())?;
            }
        }
        Ok(())
    }

    fn push_layer(&mut self, rect: Rect, alpha: u8) -> Result<bool, Self::Error> {
        self.push_layer_blend(rect, alpha, BlendMode::Normal)
    }

    // Without room for a layer sumie holds no mask and no blur: the group is drawn as it is, and still ends with `pop_layer`.
    // The group is drawn alone on a clear area (as wide as the blur reaches past `rect`), which needs a target that
    // keeps alpha (RGBA8) and room in the store for what was there; it is then blurred and put over that.
    fn push_blur_layer(&mut self, rect: Rect, sigma: u32) -> Result<bool, Self::Error> {
        // Under a transform the group's box is the device box round it, and the blur is in device pixels.
        #[cfg(feature = "alloc")]
        let rect = match self.xf() {
            Some(xf) => Self::xf_area(xf, rect),
            None => rect,
        };
        if sigma == 0 {
            return self.push_layer(rect, 255).map(|_| false);
        }
        self.push_alone(rect, Alone::Filter(Filter::Blur(sigma)))
    }

    fn push_filter_layer(&mut self, rect: Rect, filter: Filter) -> Result<bool, Self::Error> {
        match filter {
            // A fade needs no group alone: the plain layer does it, on any target.
            Filter::Opacity(a) => {
                let alpha = (u32::from(a.min(1000)) * 255 + 500) / 1000;
                self.push_layer(rect, alpha as u8)
            }
            Filter::Blur(sigma) => self.push_blur_layer(rect, sigma),
            _ => {
                #[cfg(feature = "alloc")]
                let rect = match self.xf() {
                    Some(xf) => Self::xf_area(xf, rect),
                    None => rect,
                };
                self.push_alone(rect, Alone::Filter(filter))
            }
        }
    }

    fn push_compose_layer(&mut self, rect: Rect, compose: Compose) -> Result<bool, Self::Error> {
        if compose == Compose::SrcOver {
            // An opaque group over the picture is what drawing does: the plain layer, which may report it changes
            // nothing, does it.
            return self.push_layer(rect, 255).map(|_| true);
        }
        #[cfg(feature = "alloc")]
        let rect = match self.xf() {
            Some(xf) => Self::xf_area(xf, rect),
            None => rect,
        };
        self.push_alone(rect, Alone::Compose(compose))
    }

    // A clip by the mask (with `alloc`): each thing drawn in the group shows through it, which is the group shown through
    // it except where the group's own translucent parts lie over each other.
    fn push_mask_layer(&mut self, rect: Rect, alpha: &[u8]) -> Result<bool, Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            let area = Self::xf_area(xf, rect);
            return self.push_layer(area, 255).map(|_| false);
        }
        let fits = (rect.w as usize).checked_mul(rect.h as usize) == Some(alpha.len())
            && !alpha.is_empty();
        #[cfg(feature = "alloc")]
        if fits {
            // The group drawn alone and masked as a whole when it ends, where there is room: overlapping translucent
            // things under a soft mask mix as one group (as CSS and Vello do).
            let device = self.device(rect);
            if self.push_alone(rect, Alone::Mask)? {
                let mut mask = self.group_mask_room.pop().unwrap_or_default();
                mask.clear();
                mask.extend_from_slice(alpha);
                self.group_masks.push((device, mask));
                return Ok(true);
            }
            // No room, or a target that cannot blend: the plain layer it opened is ended, and each thing is masked as it
            // is drawn.
            self.pop_layer()?;
            let slot = self.layer_depth;
            if slot >= LAYER_DEPTH {
                return Err(Error::StackFull);
            }
            self.save()?;
            self.layer_depth += 1;
            self.layers[slot] = Layer {
                clipped: true,
                ..Layer::default()
            };
            let device = rect.translate(self.state.tx, self.state.ty);
            let w = rect.w as usize;
            self.clip_by(|(x0, y0, x1, y1), put| {
                for y in y0.max(i64::from(device.y))..y1.min(i64::from(device.bottom())) {
                    let from = (
                        x0.max(i64::from(device.x)),
                        x1.min(i64::from(device.right())),
                    );
                    if from.0 >= from.1 {
                        continue;
                    }
                    let row = (y - i64::from(device.y)) as usize * w;
                    let i = (from.0 - i64::from(device.x)) as usize;
                    put(
                        y,
                        from.0,
                        &alpha[row + i..row + i + (from.1 - from.0) as usize],
                        0,
                    );
                }
                Ok(())
            })?;
            return Ok(true);
        }
        let _ = fits;
        self.push_layer(rect, 255).map(|_| false)
    }

    fn push_layer_blend(
        &mut self,
        rect: Rect,
        alpha: u8,
        mode: BlendMode,
    ) -> Result<bool, Self::Error> {
        // Under a transform the group's box is the device box round it.
        #[cfg(feature = "alloc")]
        let rect = match self.xf() {
            Some(xf) => Self::xf_area(xf, rect),
            None => rect,
        };
        self.push_layer_kept(rect, alpha, mode, false)
    }

    // Under a transform the rounded box is clipped as the turned shape (a clip by a path) and the blur, in device pixels,
    // covers the box round it.
    fn blur_backdrop(&mut self, rect: Rect, radius: u32, blur: u32) -> Result<bool, Self::Error> {
        if blur == 0 || rect.is_empty() {
            return Ok(true);
        }
        self.save()?;
        let (passes, reach) = fusuma_render::blur_passes(blur);
        let done = (|| -> Result<bool, Self::Error> {
            // Only inside the clip: past it the picture may not be drawn yet (a repaint of a part), so a repaint takes the
            // whole box (`grown_for_frost` in the toolkit).
            self.clip_rounded(rect, radius)?;
            let area = self.state.clip;
            if area.is_empty() {
                return Ok(true);
            }
            let (w, h) = (area.w as usize, area.h as usize);
            let start = self.stored;
            let store = self.store.as_mut();
            if w * h > store.len().saturating_sub(start) {
                return Ok(false);
            }
            let pixels = &mut store[start..start + w * h];
            for (k, row) in pixels.chunks_exact_mut(w).enumerate() {
                if !self.target.read_row(area.x, area.y + k as i32, row) {
                    return Ok(false);
                }
            }
            let reach = reach as usize;
            for _ in 0..passes {
                for row in 0..h {
                    box_blur::<P>(pixels, row * w, 1, w, reach);
                }
                for col in 0..w {
                    box_blur::<P>(pixels, col, w, h, reach);
                }
            }
            let opaque = [255u8; 128];
            let mut part = [P::Stored::default(); 128];
            for k in 0..h {
                for i in (0..w).step_by(128) {
                    let n = (w - i).min(128);
                    let from = start + k * w + i;
                    part[..n].copy_from_slice(&self.store.as_ref()[from..from + n]);
                    self.blend_colors_in(
                        i64::from(area.x) + i as i64,
                        i64::from(area.y) + k as i64,
                        &opaque[..n],
                        &part[..n],
                    );
                }
            }
            Ok(true)
        })();
        self.restore()?;
        done
    }

    fn saturate_backdrop(
        &mut self,
        rect: Rect,
        radius: u32,
        amount: u16,
    ) -> Result<bool, Self::Error> {
        if amount == 1000 || rect.is_empty() {
            return Ok(true);
        }
        #[cfg(not(feature = "alloc"))]
        {
            let _ = radius;
            Ok(false)
        }
        #[cfg(feature = "alloc")]
        {
            if P::BITS != [8, 8, 8, 8] || !self.target.can_replace_colors() {
                return Ok(false);
            }
            let Some(matrix) = filter::Matrix::of(Filter::Saturate(amount)) else {
                return Ok(false);
            };
            self.save()?;
            let done = (|| {
                self.clip_rounded(rect, radius)?;
                let area = self.state.clip;
                let (w, h) = (area.w as usize, area.h as usize);
                let start = self.stored;
                let store = self.store.as_mut();
                if w.saturating_mul(h) > store.len().saturating_sub(start) {
                    return Ok(false);
                }
                let pixels = &mut store[start..start + w * h];
                if w != 0 {
                    for (row, pixels) in pixels.chunks_exact_mut(w).enumerate() {
                        if !self.target.read_row(area.x, area.y + row as i32, pixels) {
                            return Ok(false);
                        }
                    }
                }
                let mut out = [P::Stored::default(); 64];
                let mut coverage = [255u8; 64];
                for y in 0..h {
                    for x in (0..w).step_by(64) {
                        let n = (w - x).min(64);
                        let (px, py) = (area.x + x as i32, area.y + y as i32);
                        coverage[..n].fill(255);
                        self.mask_alpha(i64::from(py), i64::from(px), &mut coverage[..n]);
                        for k in 0..n {
                            let original = P::parts(self.store.as_ref()[start + y * w + x + k]);
                            let filtered = matrix.apply(original);
                            let a = u32::from(coverage[k]);
                            out[k] = P::join(core::array::from_fn(|c| {
                                (original[c] * (255 - a) + filtered[c] * a + 127) / 255
                            }));
                        }
                        // `can_replace_colors` promises success for every row inside the target.
                        let _ = self.target.put_colors(px, py, &out[..n]);
                    }
                }
                Ok(true)
            })();
            self.restore()?;
            done
        }
    }

    fn pop_layer(&mut self) -> Result<(), Self::Error> {
        self.layer_depth = self.layer_depth.checked_sub(1).ok_or(Error::StackEmpty)?;
        let Layer {
            area,
            alpha,
            mode,
            kept,
            clipped,
            alone,
            clip,
        } = self.layers[self.layer_depth];
        if clipped {
            return self.restore();
        }
        let Some(start) = kept else {
            // A layer drawn alone that the GPU engine puts back itself (`gpu_push_alone`) kept nothing here.
            if alone.is_some() {
                self.state.clip = clip;
            }
            return Ok(());
        };
        if let Some(alone) = alone {
            #[cfg(feature = "alloc")]
            self.alone_back(area, alone, start, clip);
            #[cfg(not(feature = "alloc"))]
            let _ = alone;
            self.stored = start;
            self.state.clip = clip;
            return Ok(());
        }
        if mode != BlendMode::Normal {
            self.mix_back(area, alpha, mode, start);
            self.stored = start;
            return Ok(());
        }
        // Each pixel the mix of what was under the group and what the group left, `alpha` of the way to the latter
        // (premultiplied, channel by channel): at 0 the picture is as it was, at 255 the group as drawn, and an empty
        // group leaves it as it was, see-through or not.
        let w = area.w as usize;
        let (k, n) = (u32::from(alpha), area.h as usize);
        let mut now = [P::Stored::default(); 128];
        for row in 0..n {
            let y = area.y + row as i32;
            let mut i = 0;
            while i < w {
                let len = (w - i).min(128);
                let x = area.x + i as i32;
                self.target.read_row(x, y, &mut now[..len]);
                let at = start + row * w + i;
                let kept = &self.store.as_ref()[at..at + len];
                for (c, &b) in now[..len].iter_mut().zip(kept) {
                    let (g, b) = (P::parts(*c), P::parts(b));
                    *c = P::join(core::array::from_fn(|ch| {
                        (b[ch] * (255 - k) + g[ch] * k + 127) / 255
                    }));
                }
                self.target.put_colors(x, y, &now[..len]);
                i += len;
            }
        }
        self.stored = start;
        Ok(())
    }

    fn stroke_rect(
        &mut self,
        rect: Rect,
        radius: u32,
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_shape(
                xf,
                rect,
                fusuma_render::Shape::rounded(radius.min(u32::from(u16::MAX)) as u16),
                Some(width),
                color,
            );
        }
        if rect.is_empty() || width == 0 || color.a == 0 {
            return Ok(());
        }
        if width.saturating_mul(2) >= rect.w.min(rect.h) {
            return self.fill_rect(rect, radius, color);
        }
        if radius.min(rect.w / 2).min(rect.h / 2) == 0 {
            // Four bars: top and bottom full width, left and right between them.
            let side = rect.h - 2 * width;
            let bars = [
                Rect::new(rect.x, rect.y, rect.w, width),
                Rect::new(
                    rect.x,
                    rect.bottom().saturating_sub(width as i32),
                    rect.w,
                    width,
                ),
                Rect::new(rect.x, rect.y.saturating_add(width as i32), width, side),
                Rect::new(
                    rect.right().saturating_sub(width as i32),
                    rect.y.saturating_add(width as i32),
                    width,
                    side,
                ),
            ];
            for bar in bars {
                self.fill_rect(bar, 0, color)?;
            }
            return Ok(());
        }
        // A rounded ring: the outer outline less the inner one, which keeps the radius less the width.
        let outer = i64::from(radius) * 256;
        self.cover(
            cover::Shape {
                outer: round_rect(rect, outer),
                inner: Some(round_rect(
                    rect.inset(width),
                    outer - i64::from(width) * 256,
                )),
            },
            color,
        )
    }

    fn fill_circle(&mut self, center: Point, radius: u32, color: Color) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_circle(xf, center, radius, color);
        }
        if color.a == 0 {
            return Ok(());
        }
        match self.circle_shape(center, radius) {
            Some(shape) => self.cover(shape, color),
            None => Ok(()),
        }
    }

    fn fill_path(&mut self, path: &[PathCmd], color: Color) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_path(xf, path, color);
        }
        if color.a == 0 || !self.path_ok(path) {
            return Ok(());
        }
        #[cfg(feature = "alloc")]
        return self.with_paths(|r, sc| {
            sc.outline
                .fill_in(path, r.offset())
                .map_err(|_| Error::TooComplex)?;
            r.coverage_in(&mut sc.rows, &sc.outline, fill::Rule::EvenOdd, color)
        });
        #[cfg(not(feature = "alloc"))]
        {
            let outline =
                fill::Outline::fill(path, self.offset()).map_err(|_| Error::TooComplex)?;
            self.coverage(&outline, fill::Rule::EvenOdd, color)
        }
    }

    fn stroke_path(
        &mut self,
        path: &[PathCmd],
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_stroke(xf, path, width, color);
        }
        if width == 0 || color.a == 0 || !self.path_ok(path) {
            return Ok(());
        }
        let width = width.min(MAX_STROKE);
        #[cfg(feature = "alloc")]
        return self.with_paths(|r, sc| {
            sc.outline
                .stroke_in(path, width, r.offset())
                .map_err(|_| Error::TooComplex)?;
            r.coverage_in(&mut sc.rows, &sc.outline, fill::Rule::NonZero, color)
        });
        #[cfg(not(feature = "alloc"))]
        {
            let outline =
                fill::Outline::stroke(path, width, self.offset()).map_err(|_| Error::TooComplex)?;
            self.coverage(&outline, fill::Rule::NonZero, color)
        }
    }

    #[cfg(feature = "alloc")]
    fn try_stroke_axis_pixel_aligned(
        &mut self,
        from: Point,
        to: Point,
        width: u32,
        color: Color,
    ) -> Result<bool, Self::Error> {
        self.stroke_axis_pixel_aligned(from, to, width, color)
    }

    fn stroke_path_styled(
        &mut self,
        path: &[PathCmd],
        style: &fusuma_render::StrokeStyle<'_>,
        color: Color,
    ) -> Result<bool, Self::Error> {
        use fusuma_render::{StrokeCap, StrokeJoin};
        if !matches!(
            style.cap,
            StrokeCap::Butt | StrokeCap::Round | StrokeCap::Square
        ) || !matches!(
            style.join,
            StrokeJoin::Miter { .. } | StrokeJoin::Round | StrokeJoin::Bevel
        ) {
            return Ok(false);
        }
        if style.cap == StrokeCap::Round
            && style.join == (StrokeJoin::Miter { limit: 4000 })
            && style.is_solid()
        {
            self.stroke_path(path, style.width, color)?;
            return Ok(true);
        }
        if style.width == 0 || color.a == 0 {
            return Ok(true);
        }
        let mut style = *style;
        style.width = style.width.min(MAX_STROKE);
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            self.xf_stroke_style(xf, path, &style, color)?;
            return Ok(true);
        }
        if !self.path_ok(path) {
            return Ok(true);
        }
        #[cfg(feature = "alloc")]
        self.with_paths(|r, sc| {
            sc.outline
                .stroke_style_in(path, &style, r.offset())
                .map_err(|_| Error::TooComplex)?;
            r.coverage_in(&mut sc.rows, &sc.outline, fill::Rule::NonZero, color)
        })?;
        #[cfg(not(feature = "alloc"))]
        {
            let mut outline = fill::Outline::new();
            outline
                .stroke_style_in(path, &style, self.offset())
                .map_err(|_| Error::TooComplex)?;
            self.coverage(&outline, fill::Rule::NonZero, color)?;
        }
        Ok(true)
    }

    fn draw_text(&mut self, text: &str, at: Point, style: &TextStyle) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_text(xf, text, at, style);
        }
        if text.is_empty() || style.color.a == 0 {
            return Ok(());
        }
        #[cfg(feature = "icons")]
        if matches!(style.font, fusuma_render::Font::Icons) {
            return self.draw_icons(text, at, style);
        }
        #[cfg(feature = "text")]
        if let Some(drawn) = self
            .run_time_text
            .then(|| self.draw_laid(text, at, style, text::LayoutSize::from_style(style)))
            .flatten()
        {
            return drawn.map(|_| ());
        }
        #[cfg(feature = "fonts")]
        if let Some(atlas) = atlas_for(&self.fonts, style) {
            return self.draw_atlas_text(atlas, text, at, style);
        }
        let font = font_for(style.size);
        let width = text_size(font, text).w;
        let left = left_edge(at.x, width, style.align);
        let origin = self.shift(Point::new(left, at.y));
        if !Self::point_ok(origin) {
            return Ok(());
        }
        let advance =
            i32::try_from(font.character_size.width + font.character_spacing).unwrap_or(i32::MAX);
        let colour: P = px(style.color);
        if self.state.clip.is_empty() {
            return Ok(());
        }
        let area = eg_rect(self.state.clip);
        let what = (text, style.size);
        if !self.shaped() {
            bitmap_text(
                &mut self.target.clipped(&area),
                what,
                origin,
                advance,
                colour,
            )
        } else {
            #[cfg(feature = "alloc")]
            let open = self.state.masks.min(self.masks.len());
            let mut masked = Masked {
                target: &mut self.target,
                round: self.state.round,
                #[cfg(feature = "alloc")]
                masks: &self.masks[..open],
                #[cfg(feature = "alloc")]
                data: &self.mask_data,
            };
            bitmap_text(&mut masked.clipped(&area), what, origin, advance, colour)
        }
        .map_err(Error::Target)
    }

    #[cfg(feature = "text")]
    fn measure_text_ink(
        &mut self,
        text: &str,
        at: Point,
        style: &TextStyle,
    ) -> Option<fusuma_render::TextInkMetrics> {
        // Bitmap/atlas and the icon renderer have different drawing paths; do not
        // claim their ink bounds from runtime glyph masks. Affines use scratch.
        if !self.run_time_text
            || self.xf().is_some()
            || matches!(style.font, fusuma_render::Font::Icons)
        {
            return None;
        }
        let (tx, ty) = (i64::from(self.state.tx), i64::from(self.state.ty));
        // Placement is performed in device space, just as draw_text does; using a zero
        // offset here could choose different snapped masks for large coordinates.
        let mut metrics = self.glyphs.ink_metrics(text, at, style, (tx, ty))?;
        if let Some(ink) = metrics.ink.as_mut() {
            ink.left = ink.left.checked_sub(tx)?;
            ink.right = ink.right.checked_sub(tx)?;
            ink.top = ink.top.checked_sub(ty)?;
            ink.bottom = ink.bottom.checked_sub(ty)?;
        }
        Some(metrics)
    }

    fn measure_text(&self, text: &str, style: &TextStyle) -> Size {
        #[cfg(feature = "icons")]
        if matches!(style.font, fusuma_render::Font::Icons) {
            return Self::icons_size(text, style.size);
        }
        #[cfg(feature = "text")]
        if let Some(size) = self
            .run_time_text
            .then(|| {
                self.glyphs
                    .with(|e| text::LayoutSize::from_style(style).measure(e, text, style.font))
            })
            .flatten()
        {
            return size;
        }
        #[cfg(feature = "fonts")]
        if let Some(atlas) = atlas_for(&self.fonts, style) {
            let width = atlas.width(text);
            return Size::new(
                width,
                if width == 0 {
                    0
                } else {
                    style.size.max(u32::from(atlas.line))
                },
            );
        }
        text_size(font_for(style.size), text)
    }

    fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
        #[cfg(feature = "text")]
        if let Some(x) = self
            .run_time_text
            .then(|| {
                self.glyphs
                    .with(|e| text::LayoutSize::from_style(style).caret(e, text, style.font, at))
            })
            .flatten()
        {
            return (x.max(0.0) + 0.5) as u32;
        }
        fusuma_render::measure::prefix_caret_x(&|s| self.measure_text(s, style).w, text, at)
    }

    fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
        #[cfg(feature = "text")]
        if let Some(i) = self
            .run_time_text
            .then(|| {
                self.glyphs.with(|e| {
                    text::LayoutSize::from_style(style).index(e, text, style.font, x as f32)
                })
            })
            .flatten()
        {
            return i;
        }
        fusuma_render::measure::prefix_index_at(&|s| self.measure_text(s, style).w, text, x)
    }

    fn selection_spans(
        &self,
        text: &str,
        style: &TextStyle,
        lo: usize,
        hi: usize,
        out: &mut dyn FnMut(i32, i32),
    ) {
        #[cfg(feature = "text")]
        if let Some(spans) = self
            .run_time_text
            .then(|| {
                self.glyphs.with(|e| {
                    text::LayoutSize::from_style(style).selection(e, text, style.font, lo, hi)
                })
            })
            .flatten()
        {
            for (a, b) in spans {
                out(round_f32(a), round_f32(b));
            }
            return;
        }
        let (a, b) = (self.caret_x(text, style, lo), self.caret_x(text, style, hi));
        out(
            i32::try_from(a).unwrap_or(i32::MAX),
            i32::try_from(b).unwrap_or(i32::MAX),
        );
    }

    fn draw_image(&mut self, image: &Image<'_>, at: Point) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_image(
                xf,
                image,
                Rect::new(at.x, at.y, image.width(), image.height()),
            );
        }
        let origin = self.shift(at);
        self.image_rows(image, origin, (image.width(), image.height()))
    }

    fn draw_image_in(&mut self, image: &Image<'_>, rect: Rect) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_image(xf, image, rect);
        }
        let origin = self.shift(Point::new(rect.x, rect.y));
        self.image_rows(image, origin, (rect.w, rect.h))
    }

    fn fill_image(
        &mut self,
        rect: Rect,
        image: &Image<'_>,
        place: Rect,
        extend: Extend,
    ) -> Result<(), Self::Error> {
        #[cfg(feature = "alloc")]
        if let Some(xf) = self.xf() {
            return self.xf_fill_image(xf, rect, image, place, extend);
        }
        let (rect, place) = (self.device(rect), self.device(place));
        let area = (
            i64::from(rect.x),
            i64::from(rect.y),
            i64::from(rect.x) + i64::from(rect.w),
            i64::from(rect.y) + i64::from(rect.h),
        );
        self.image_area(
            image,
            (i64::from(place.x), i64::from(place.y), place.w, place.h),
            area,
            extend,
        )
    }
}

impl<P: Pixel, T: DrawTarget<Color = P> + Blend<P>, L> Embedded<T, L> {
    /// Draws `image` from `origin` (device pixels) over `shown` pixels, inside the clip.
    fn image_rows(
        &mut self,
        image: &Image<'_>,
        origin: EgPoint,
        shown: (u32, u32),
    ) -> Result<(), Error<T::Error>> {
        if !Self::point_ok(origin) {
            return Ok(());
        }
        let (ox, oy) = (i64::from(origin.x), i64::from(origin.y));
        let area = (ox, oy, ox + i64::from(shown.0), oy + i64::from(shown.1));
        self.image_area(image, (ox, oy, shown.0, shown.1), area, Extend::Pad)
    }

    /// Fills `area` (device pixels, `x0, y0, x1, y1`), inside the clip, with `image` placed over `place` (its corner and
    /// the size it is drawn) and carried on past it by `extend`: each pixel the image's colour under its middle by the
    /// image's sampling ([`sample`]); at its own size and inside it, the pixels themselves.
    fn image_area(
        &mut self,
        image: &Image<'_>,
        place: (i64, i64, u32, u32),
        area: (i64, i64, i64, i64),
        extend: Extend,
    ) -> Result<(), Error<T::Error>> {
        let Some(plan) = self.image_plan(image, place, area, extend) else {
            return Ok(());
        };
        let ImagePlan {
            ax,
            ay,
            sampling,
            x: (x0, x1),
            y: (y0, y1),
            inside,
        } = plan;
        let (ox, oy, w) = (ax.start, ay.start, i64::from(image.width()));
        // Inside the picture at its own size, its rows as they are.
        if inside {
            let rgba = image.rgba();
            let (mut alpha, mut colors) = ([0u8; 64], [P::Stored::default(); 64]);
            for y in y0..y1 {
                let row = ((y - oy) * w) as usize * 4;
                let mut x = x0;
                while x < x1 {
                    let n = (x1 - x).min(64) as usize;
                    let at = row + (x - ox) as usize * 4;
                    for (i, px) in rgba[at..at + n * 4].as_chunks::<4>().0.iter().enumerate() {
                        alpha[i] = px[3];
                        colors[i] = P::pack_rgb(px[0], px[1], px[2]);
                    }
                    self.image_out(x, y, n, &mut alpha, &colors)?;
                    x += n as i64;
                }
            }
            return Ok(());
        }
        // A run of up to 256 columns at a time, what each column reads worked out once for all the rows: nearest its
        // place in a row of the picture, bilinear its two pixels and its share (one table on the stack, 3 KB).
        let mut c0 = x0;
        while c0 < x1 {
            let c1 = (c0 + COLUMNS as i64).min(x1);
            self.image_columns(image, (&ax, &ay), sampling, (c0, c1), (y0, y1))?;
            c0 = c1;
        }
        Ok(())
    }

    /// What [`image_area`](Self::image_area) draws: the picture's axes, its sampling and the device pixels inside the
    /// clip; `None` when nothing shows.
    pub(crate) fn image_plan(
        &self,
        image: &Image<'_>,
        (ox, oy, dw, dh): (i64, i64, u32, u32),
        (ax0, ay0, ax1, ay1): (i64, i64, i64, i64),
        extend: Extend,
    ) -> Option<ImagePlan> {
        let clip = self.state.clip;
        if clip.is_empty() || image.width() == 0 || image.height() == 0 || dw == 0 || dh == 0 {
            return None;
        }
        let (cx0, cy0) = (i64::from(clip.x), i64::from(clip.y));
        let (cx1, cy1) = (cx0 + i64::from(clip.w), cy0 + i64::from(clip.h));
        let (w, h) = (i64::from(image.width()), i64::from(image.height()));
        let (x0, x1) = (ax0.max(cx0), ax1.min(cx1));
        let (y0, y1) = (ay0.max(cy0), ay1.min(cy1));
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        // At its own size a pixel is itself, inside the picture: no sum for each.
        let own = (i64::from(dw), i64::from(dh)) == (w, h);
        let inside = own && x0 >= ox && x1 <= ox + w && y0 >= oy && y1 <= oy + h;
        let sampling = if own {
            Sampling::Nearest
        } else {
            image.sampled()
        };
        let axis = |start, shown, len| sample::Axis {
            start,
            shown,
            len,
            extend,
        };
        Some(ImagePlan {
            ax: axis(ox, dw, image.width()),
            ay: axis(oy, dh, image.height()),
            sampling,
            x: (x0, x1),
            y: (y0, y1),
            inside,
        })
    }

    /// The columns `c0..c1` (at most [`COLUMNS`]) of [`image_area`](Self::image_area), rows `y0..y1`.
    fn image_columns(
        &mut self,
        image: &Image<'_>,
        (ax, ay): (&sample::Axis, &sample::Axis),
        sampling: Sampling,
        (c0, c1): (i64, i64),
        (y0, y1): (i64, i64),
    ) -> Result<(), Error<T::Error>> {
        let width = (c1 - c0) as usize;
        let table = match sampling {
            Sampling::Nearest => {
                let mut cols = [0u32; COLUMNS];
                for (i, c) in cols[..width].iter_mut().enumerate() {
                    *c = ax.nearest(c0 + i as i64) * 4;
                }
                Columns::Nearest(cols)
            }
            Sampling::Bilinear => {
                let mut pairs = [(0u32, 0u32, 0u32); COLUMNS];
                for (i, c) in pairs[..width].iter_mut().enumerate() {
                    *c = ax.linear(c0 + i as i64);
                }
                Columns::Bilinear(pairs)
            }
            Sampling::Bicubic => Columns::Each,
        };
        let rgba = image.rgba();
        let stride = image.width() as usize * 4;
        let (mut alpha, mut colors) = ([0u8; 64], [P::Stored::default(); 64]);
        for y in y0..y1 {
            let rows = sample::Rows::new(ay, y, sampling);
            let mut x = c0;
            while x < c1 {
                let n = (c1 - x).min(64) as usize;
                let from = (x - c0) as usize;
                match &table {
                    Columns::Nearest(cols) => {
                        let line = rgba.get(rows.first() as usize * stride..).unwrap_or(&[]);
                        for (i, &at) in cols[from..from + n].iter().enumerate() {
                            let at = at as usize;
                            let px: [u8; 4] = line
                                .get(at..at + 4)
                                .and_then(|p| p.try_into().ok())
                                .unwrap_or([0; 4]);
                            alpha[i] = px[3];
                            colors[i] = P::pack_rgb(px[0], px[1], px[2]);
                        }
                    }
                    Columns::Bilinear(pairs) => {
                        for (i, &pair) in pairs[from..from + n].iter().enumerate() {
                            let px = sample::bilinear(image, &rows, pair);
                            alpha[i] = px[3];
                            colors[i] = P::pack_rgb(px[0], px[1], px[2]);
                        }
                    }
                    Columns::Each => {
                        for i in 0..n {
                            let px = sample::sample(image, ax, &rows, x + i as i64, sampling);
                            alpha[i] = px[3];
                            colors[i] = P::pack_rgb(px[0], px[1], px[2]);
                        }
                    }
                }
                self.image_out(x, y, n, &mut alpha, &colors)?;
                x += n as i64;
            }
        }
        Ok(())
    }

    /// Puts `n` pixels of a picture's row at `(x, y)` (inside the clip): blended, or where the target cannot blend, the
    /// ones at least half opaque.
    fn image_out(
        &mut self,
        x: i64,
        y: i64,
        n: usize,
        alpha: &mut [u8; 64],
        colors: &[P::Stored; 64],
    ) -> Result<(), Error<T::Error>> {
        if self.target.can_blend() {
            self.blend_colors_in(x, y, &alpha[..n], &colors[..n]);
            return Ok(());
        }
        self.mask_alpha(y, x, &mut alpha[..n]);
        // Inside the clip, so these fit `i32`.
        let (bx, by) = (x as i32, y as i32);
        let solid = (0..n).filter(|&i| alpha[i] >= 128).map(|i| {
            embedded_graphics::Pixel(EgPoint::new(bx + i as i32, by), P::from_raw(colors[i]))
        });
        self.target.draw_iter(solid).map_err(Error::Target)
    }
}

impl<P: Pixel, T: DrawTarget<Color = P> + PixelSource<P>, L> Probe for Embedded<T, L> {
    fn pixel(&self, x: i32, y: i32) -> Option<Color> {
        self.target.pixel_at(x, y).map(|c| P::unpack(c.into_raw()))
    }
}

#[cfg(all(test, feature = "gpu"))]
mod shadow_reuse_tests;

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    #[allow(unused_imports)]
    use embedded_graphics::pixelcolor::{IntoStorage, Rgb565};
    use std::vec;
    use std::vec::Vec;

    type Backend = Embedded<Frame<Vec<u16>>>;

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn path_work_tile_pressure_counts_half_open_bounds_including_negative_coordinates() {
        let mut spans = Spans::default();
        for (area, expected) in [
            ((0, 0, 0, 0), 0),
            ((0, 0, 16, 16), 1),
            ((15, 15, 17, 17), 4),
            ((-17, -1, 1, 16), 6),
            ((i32::MIN, i32::MIN, i32::MAX, i32::MAX), 1u64 << 56),
        ] {
            spans.area = area;
            assert_eq!(spans.path_tile_pressure(), expected, "{area:?}");
        }
        spans.path_segments = 15;
        spans.clear();
        assert_eq!(spans.path_segments, 0);
        assert_eq!(spans.path_tile_pressure(), 0);
    }

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn path_work_uses_completed_flattened_fill_and_expanded_stroke_only() {
        let mut cpu = crate::new(32, 32).unwrap();
        let mut spans = Spans::default();
        let path = [
            PathCmd::MoveTo(Point::new(2, 2)),
            PathCmd::QuadTo(Point::new(14, 24), Point::new(26, 2)),
            PathCmd::Close,
        ];
        cpu.gpu_path_cover_at(&path, None, (0, 0), (0, 0, 32, 32), &mut spans)
            .unwrap();
        let fill = spans.path_segments;
        assert!(fill > 2, "curve must be adaptively flattened");
        assert!(spans.path_tile_pressure() > 0);
        cpu.gpu_path_cover_at(&path, Some(4), (0, 0), (-16, -16, 48, 48), &mut spans)
            .unwrap();
        assert!(spans.path_segments > fill, "stroke expands its outline");
        // A rejected complete outline must not retain an earlier measurement.
        assert!(
            cpu.gpu_path_cover_at(&path, None, (0, 0), (0, 0, 1, 1), &mut spans)
                .is_none()
        );
        assert_eq!(spans.path_segments, 0);
        assert_eq!(spans.path_tile_pressure(), 0);
        cpu.gpu_path_cover_at(&[], None, (0, 0), (0, 0, 32, 32), &mut spans)
            .unwrap();
        assert_eq!(spans.path_segments, 0);
        assert_eq!(spans.path_tile_pressure(), 0);
    }

    fn backend(w: u16, h: u16) -> Backend {
        Embedded::new(Frame::new(w, h, vec![0u16; usize::from(w) * usize::from(h)]).unwrap())
    }

    /// A regression found by the fuzzer: a circle far bigger than the screen used to be walked point by
    /// point (billions of them). It must finish at once and draw the part that is on the screen.
    #[test]
    fn a_huge_circle_is_clipped_and_not_walked_point_by_point() {
        let c = Color::rgb(255, 255, 0);
        let mut b = backend(48, 40);
        b.fill_circle(Point::new(24, 20), 10_000, c).unwrap();
        assert_eq!(b.pixel(0, 0), Some(c), "the screen is inside the circle");
        assert_eq!(b.pixel(47, 39), Some(c));
        // A circle whose edge crosses the screen: the near side is filled, the far corner is not.
        let mut b = backend(48, 40);
        b.fill_circle(Point::new(-4000, 20), 4010, c).unwrap();
        assert_eq!(b.pixel(2, 20), Some(c));
        assert_ne!(b.pixel(47, 20), Some(c));
        // Entirely off the screen: nothing is drawn, and nothing takes long.
        let mut b = backend(48, 40);
        b.fill_circle(Point::new(9000, 9000), 5000, c).unwrap();
        assert_ne!(b.pixel(10, 10), Some(c));
        // A circle just above the threshold looks like one just below it.
        let (mut small, mut big) = (backend(64, 64), backend(64, 64));
        small.fill_circle(Point::new(32, 32), 30, c).unwrap();
        big.fill_circle(Point::new(32, 32), 300, c).unwrap();
        assert_eq!(small.pixel(32, 32), big.pixel(32, 32));
    }

    #[test]
    fn passes_the_shared_conformance_suite() {
        fusuma_render::conformance::run_all(|| backend(64, 64));
        fusuma_render::conformance::run_all(|| backend(200, 120));
    }

    type Wide = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

    fn wide(w: u16, h: u16, room: usize) -> Wide {
        let frame = Frame32::new(w, h, vec![0u32; usize::from(w) * usize::from(h)]).unwrap();
        Embedded::with_layers(frame, vec![0u32; room])
    }

    #[cfg(feature = "text")]
    #[test]
    fn spacing_matches_runtime_draw_measure_and_editing() {
        use fusuma_render::{Align, Font};
        let text = "HHH";
        let metrics = TextMetrics::new(16, 24);
        let zero = TextSpacing::new(metrics, 0);
        let spaced = TextSpacing::new(metrics, 128);
        let style = TextStyle::new(99, Color::BLACK).font(Font::Sans);
        let mut a = wide(128, 80, 0);
        let mut b = wide(128, 80, 0);
        for r in [&mut a, &mut b] {
            r.set_run_time_text(true);
            r.clear(Color::WHITE).unwrap();
        }
        let p = Point::new(16, 16);
        let baseline = a.draw_text_with_metrics(text, p, &style, metrics).unwrap();
        let zero_size = b.draw_text_with_spacing(text, p, &style, zero).unwrap();
        assert_eq!(baseline, zero_size);
        assert_eq!(b.measure_text_with_spacing(text, &style, zero), baseline);
        for y in 0..80 {
            for x in 0..128 {
                assert_eq!(a.pixel(x, y), b.pixel(x, y), "zero spacing {x},{y}");
            }
        }
        b.clear(Color::WHITE).unwrap();
        let size = b.measure_text_with_spacing(text, &style, spaced).unwrap();
        assert!(size.w > baseline.unwrap().w);
        assert_eq!(
            b.draw_text_with_spacing(text, p, &style, spaced).unwrap(),
            Some(size)
        );
        assert!((0..80).any(|y| (0..128).any(|x| b.pixel(x, y) != a.pixel(x, y))));
        let engine_result = b.glyphs.with(|e| {
            (
                e.caret_x_with_spacing(text, style.font, spaced, 1),
                e.index_at_with_spacing(text, style.font, spaced, 10.0),
                e.selection_spans_with_spacing(text, style.font, spaced, 0, 2),
            )
        });
        assert_eq!(
            b.caret_x_with_spacing(text, &style, spaced, 1),
            engine_result.0
        );
        assert_eq!(
            b.index_at_with_spacing(text, &style, spaced, 10.0),
            engine_result.1
        );
        assert_eq!(
            b.selection_spans_with_spacing(text, &style, spaced, 0, 2),
            engine_result.2
        );
        assert!(
            b.caret_x_with_spacing(text, &style, spaced, 1).unwrap()
                > b.caret_x_with_spacing(text, &style, zero, 1).unwrap()
        );

        let mut aligned = wide(128, 80, 0);
        aligned.set_run_time_text(true);
        aligned.clear(Color::WHITE).unwrap();
        let right = TextStyle::new(1, Color::BLACK)
            .font(Font::Sans)
            .aligned(Align::Right);
        assert_eq!(
            aligned
                .draw_text_with_spacing(text, Point::new(16 + size.w as i32, 16), &right, spaced)
                .unwrap(),
            Some(size)
        );
        for y in 0..80 {
            for x in 0..128 {
                assert_eq!(
                    aligned.pixel(x, y),
                    b.pixel(x, y),
                    "right alignment {x},{y}"
                );
            }
        }
        let mut clipped = wide(128, 80, 0);
        clipped.set_run_time_text(true);
        clipped.clear(Color::WHITE).unwrap();
        clipped.clip(Rect::new(0, 0, 25, 80)).unwrap();
        clipped.translate(4, 0).unwrap();
        assert_eq!(
            clipped
                .draw_text_with_spacing(text, Point::new(12, 16), &style, spaced)
                .unwrap(),
            Some(size)
        );
        for y in 0..80 {
            for x in 0..128 {
                assert_eq!(
                    clipped.pixel(x, y),
                    if x < 25 {
                        b.pixel(x, y)
                    } else {
                        Some(Color::WHITE)
                    },
                    "clip {x},{y}"
                );
            }
        }
    }

    #[cfg(feature = "text")]
    #[test]
    fn spacing_methods_share_unsupported_states_and_leave_legacy_unchanged() {
        use fusuma_render::{Affine, Font};
        let mut r = wide(128, 80, 0);
        let mut reference = wide(128, 80, 0);
        let text = "Hello";
        let style = TextStyle::new(20, Color::BLACK);
        let spaced = TextSpacing::new(TextMetrics::new(16, 24), 64);
        let at = Point::new(4, 8);
        r.clear(Color::WHITE).unwrap();
        reference.clear(Color::WHITE).unwrap();
        assert_eq!(r.measure_text_with_spacing(text, &style, spaced), None);
        assert_eq!(
            r.draw_text_with_spacing(text, at, &style, spaced).unwrap(),
            None
        );
        assert_eq!(r.caret_x_with_spacing(text, &style, spaced, 1), None);
        assert_eq!(r.index_at_with_spacing(text, &style, spaced, 1.0), None);
        assert_eq!(
            r.selection_spans_with_spacing(text, &style, spaced, 0, 1),
            None
        );
        r.set_run_time_text(true);
        reference.set_run_time_text(true);
        for (f, m) in [
            (Font::Sans, TextSpacing::new(TextMetrics::new(0, 24), 64)),
            (Font::Sans, TextSpacing::new(TextMetrics::new(16, 0), 64)),
            (Font::Bitmap, spaced),
            (Font::Icons, spaced),
        ] {
            let s = style.font(f);
            assert_eq!(r.measure_text_with_spacing(text, &s, m), None);
            assert_eq!(r.draw_text_with_spacing(text, at, &s, m).unwrap(), None);
            assert_eq!(r.caret_x_with_spacing(text, &s, m, 1), None);
            assert_eq!(r.index_at_with_spacing(text, &s, m, 1.0), None);
            assert_eq!(r.selection_spans_with_spacing(text, &s, m, 0, 1), None);
        }
        r.save().unwrap();
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        assert_eq!(r.measure_text_with_spacing(text, &style, spaced), None);
        assert_eq!(
            r.draw_text_with_spacing(text, at, &style, spaced).unwrap(),
            None
        );
        assert_eq!(r.caret_x_with_spacing(text, &style, spaced, 1), None);
        assert_eq!(r.index_at_with_spacing(text, &style, spaced, 1.0), None);
        assert_eq!(
            r.selection_spans_with_spacing(text, &style, spaced, 0, 1),
            None
        );
        r.restore().unwrap();
        assert!(
            r.draw_text_with_spacing(text, at, &style, spaced)
                .unwrap()
                .is_some()
        );
        r.clear(Color::WHITE).unwrap();
        for f in [Font::Sans, Font::Bitmap, Font::Icons] {
            let s = style.font(f);
            assert_eq!(r.measure_text(text, &s), reference.measure_text(text, &s));
            r.draw_text(text, at, &s).unwrap();
            reference.draw_text(text, at, &s).unwrap();
            for y in 0..80 {
                for x in 0..128 {
                    assert_eq!(r.pixel(x, y), reference.pixel(x, y), "legacy {f:?} {x},{y}");
                }
            }
            r.clear(Color::WHITE).unwrap();
            reference.clear(Color::WHITE).unwrap();
        }
        r.set_fonts(fusuma_fonts::FontSet::NONE);
        assert_eq!(r.measure_text_with_spacing(text, &style, spaced), None);
        assert_eq!(
            r.draw_text_with_spacing(text, at, &style, spaced).unwrap(),
            None
        );
        assert_eq!(r.caret_x_with_spacing(text, &style, spaced, 1), None);
        assert_eq!(r.index_at_with_spacing(text, &style, spaced, 1.0), None);
        assert_eq!(
            r.selection_spans_with_spacing(text, &style, spaced, 0, 1),
            None
        );
    }

    #[cfg(feature = "text")]
    #[test]
    fn explicit_metrics_measure_and_paint_the_same_layout() {
        use fusuma_render::{Align, Font};
        let text = "Hello";
        let style = TextStyle::new(73, Color::BLACK).font(Font::Sans);
        let metrics = TextMetrics::new(16, 20);
        let mut left = wide(128, 80, 0);
        left.set_run_time_text(true);
        left.clear(Color::WHITE).unwrap();
        let expected = left.glyphs.with(|engine| {
            let laid = engine
                .layout_with_metrics(text, Font::Sans, metrics)
                .unwrap();
            assert_eq!(laid.runs[0].size, 16.0);
            laid.size
        });
        let measured = left
            .measure_text_with_metrics(text, &style, metrics)
            .unwrap();
        assert_eq!(measured, expected);
        assert_eq!(measured.h, 20);
        assert_eq!(
            left.draw_text_with_metrics(text, Point::new(16, 20), &style, metrics)
                .unwrap(),
            Some(expected)
        );
        assert!((0..80).any(|y| (0..128).any(|x| left.pixel(x, y) != Some(Color::WHITE))));

        // The size in TextStyle is ignored and right alignment uses the measured width.
        let mut right = wide(128, 80, 0);
        right.set_run_time_text(true);
        right.clear(Color::WHITE).unwrap();
        let right_style = TextStyle::new(1, Color::BLACK)
            .font(Font::Sans)
            .aligned(Align::Right);
        let at = Point::new(16 + measured.w as i32, 20);
        assert_eq!(
            right.measure_text_with_metrics(text, &right_style, metrics),
            Some(measured)
        );
        assert_eq!(
            right
                .draw_text_with_metrics(text, at, &right_style, metrics)
                .unwrap(),
            Some(measured)
        );
        for y in 0..80 {
            for x in 0..128 {
                assert_eq!(left.pixel(x, y), right.pixel(x, y), "alignment at {x},{y}");
            }
        }

        // Larger leading shifts the same masks down by four pixels, not to another em.
        let mut loose = wide(128, 80, 0);
        loose.set_run_time_text(true);
        loose.clear(Color::WHITE).unwrap();
        let loose_metrics = TextMetrics::new(16, 28);
        let loose_size = loose
            .draw_text_with_metrics(text, Point::new(16, 20), &style, loose_metrics)
            .unwrap()
            .unwrap();
        assert_eq!((loose_size.w, loose_size.h), (measured.w, 28));
        for y in 0..76 {
            for x in 0..128 {
                assert_eq!(
                    left.pixel(x, y),
                    loose.pixel(x, y + 4),
                    "leading at {x},{y}"
                );
            }
        }
        let big_metrics = TextMetrics::new(24, 28);
        let big = left
            .measure_text_with_metrics(text, &style, big_metrics)
            .unwrap();
        assert!(big.w > measured.w);
        let mut larger = wide(128, 80, 0);
        larger.set_run_time_text(true);
        larger.clear(Color::WHITE).unwrap();
        assert_eq!(
            larger
                .draw_text_with_metrics(text, Point::new(16, 20), &style, big_metrics)
                .unwrap(),
            Some(big)
        );
        assert!((0..80).any(|y| (0..128).any(|x| larger.pixel(x, y) != left.pixel(x, y))));

        // Translation and clipping pass through the same glyph path.
        let mut clipped = wide(128, 80, 0);
        clipped.set_run_time_text(true);
        clipped.clear(Color::WHITE).unwrap();
        clipped.clip(Rect::new(0, 0, 25, 80)).unwrap();
        clipped.translate(4, 0).unwrap();
        assert_eq!(
            clipped
                .draw_text_with_metrics(text, Point::new(12, 20), &style, metrics)
                .unwrap(),
            Some(measured)
        );
        for y in 0..80 {
            for x in 0..128 {
                let expected = if x < 25 {
                    left.pixel(x, y)
                } else {
                    Some(Color::WHITE)
                };
                assert_eq!(clipped.pixel(x, y), expected, "clipped {x},{y}");
            }
        }
    }

    #[cfg(feature = "text")]
    #[test]
    fn explicit_metrics_refuse_unsupported_states_without_disturbing_legacy() {
        use fusuma_render::{Affine, Font};
        let mut b = wide(128, 80, 0);
        b.clear(Color::WHITE).unwrap();
        let style = TextStyle::new(20, Color::BLACK);
        let metrics = TextMetrics::new(16, 24);
        let p = Point::new(4, 8);
        assert_eq!(b.measure_text_with_metrics("Hello", &style, metrics), None);
        assert_eq!(
            b.draw_text_with_metrics("Hello", p, &style, metrics)
                .unwrap(),
            None
        );
        b.set_run_time_text(true);
        for (font, m) in [
            (Font::Sans, TextMetrics::new(0, 24)),
            (Font::Sans, TextMetrics::new(16, 0)),
            (Font::Bitmap, metrics),
            (Font::Icons, metrics),
        ] {
            let s = style.font(font);
            assert_eq!(b.measure_text_with_metrics("Hello", &s, m), None);
            assert_eq!(b.draw_text_with_metrics("Hello", p, &s, m).unwrap(), None);
        }
        b.save().unwrap();
        assert!(b.transform(Affine::scale(2.0, 2.0)).unwrap());
        assert_eq!(b.measure_text_with_metrics("Hello", &style, metrics), None);
        assert_eq!(
            b.draw_text_with_metrics("Hello", p, &style, metrics)
                .unwrap(),
            None
        );
        b.restore().unwrap();
        assert!(
            b.measure_text_with_metrics("Hello", &style, metrics)
                .is_some()
        );
        let transparent = TextStyle::new(20, Color::TRANSPARENT);
        let transparent_size = b.measure_text_with_metrics("Hello", &transparent, metrics);
        assert_eq!(
            b.draw_text_with_metrics("Hello", p, &transparent, metrics)
                .unwrap(),
            transparent_size
        );
        let empty_size = b.measure_text_with_metrics("", &style, metrics);
        assert_eq!(
            b.draw_text_with_metrics("", p, &style, metrics).unwrap(),
            empty_size
        );
        assert!((0..80).all(|y| (0..128).all(|x| b.pixel(x, y) == Some(Color::WHITE))));

        // Neither using nor rejecting the new API changes legacy bitmap fallback output.
        let mut reference = wide(128, 80, 0);
        reference.clear(Color::WHITE).unwrap();
        reference.set_run_time_text(true);
        let bitmap = style.font(Font::Bitmap);
        let before = reference.measure_text("Legacy", &bitmap);
        reference.draw_text("Legacy", p, &bitmap).unwrap();
        assert_eq!(b.measure_text("Legacy", &bitmap), before);
        b.draw_text("Legacy", p, &bitmap).unwrap();
        for y in 0..80 {
            for x in 0..128 {
                assert_eq!(b.pixel(x, y), reference.pixel(x, y), "bitmap {x},{y}");
            }
        }

        // An explicit draw must not change the legacy runtime-vector recipe or its cache.
        b.clear(Color::WHITE).unwrap();
        reference.clear(Color::WHITE).unwrap();
        assert!(
            b.draw_text_with_metrics("Hello", p, &style, metrics)
                .unwrap()
                .is_some()
        );
        b.clear(Color::WHITE).unwrap();
        assert_eq!(
            b.measure_text("Legacy", &style),
            reference.measure_text("Legacy", &style)
        );
        b.draw_text("Legacy", p, &style).unwrap();
        reference.draw_text("Legacy", p, &style).unwrap();
        for y in 0..80 {
            for x in 0..128 {
                assert_eq!(
                    b.pixel(x, y),
                    reference.pixel(x, y),
                    "legacy runtime {x},{y}"
                );
            }
        }

        b.set_fonts(fusuma_fonts::FontSet::NONE);
        assert_eq!(b.measure_text_with_metrics("Hello", &style, metrics), None);
        assert_eq!(
            b.draw_text_with_metrics("Hello", p, &style, metrics)
                .unwrap(),
            None
        );
    }

    #[cfg(all(feature = "text", feature = "icons"))]
    #[test]
    fn explicit_metrics_rejection_leaves_legacy_icon_drawing_unchanged() {
        use fusuma_render::Font;
        let mut with_rejection = wide(80, 60, 0);
        let mut reference = wide(80, 60, 0);
        for b in [&mut with_rejection, &mut reference] {
            b.set_run_time_text(true);
            b.clear(Color::WHITE).unwrap();
        }
        let mut buf = [0; 4];
        let icon = fusuma_icons::Icon::ALL[0].glyph().encode_utf8(&mut buf);
        let style = TextStyle::new(20, Color::BLACK).font(Font::Icons);
        let p = Point::new(8, 8);
        assert_eq!(
            with_rejection
                .draw_text_with_metrics(icon, p, &style, TextMetrics::new(16, 24))
                .unwrap(),
            None
        );
        assert_eq!(
            with_rejection.measure_text(icon, &style),
            reference.measure_text(icon, &style)
        );
        with_rejection.draw_text(icon, p, &style).unwrap();
        reference.draw_text(icon, p, &style).unwrap();
        for y in 0..60 {
            for x in 0..80 {
                assert_eq!(
                    with_rejection.pixel(x, y),
                    reference.pixel(x, y),
                    "icon {x},{y}"
                );
            }
        }
        assert!((0..60).any(|y| (0..80).any(|x| reference.pixel(x, y) != Some(Color::WHITE))));
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn regression_alone_room_reuses_builtin_storage_and_falls_back_for_custom_storage() {
        let mut room = AloneRoom::default();
        room.get::<u32>().unwrap().0.push(123);
        room.get::<u16>().unwrap().0.push(456);
        assert_eq!(room.get::<u32>().unwrap().0, [123]);
        assert_eq!(room.get::<u16>().unwrap().0, [456]);
        assert!(room.get::<u8>().is_none());
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn regression_shapes_and_transformed_paths_use_retained_path_room() {
        let mut r = wide(64, 64, 4096);
        r.fill_shape(
            Rect::new(4, 4, 32, 32),
            fusuma_render::Shape::Squircle {
                radius: 8,
                power: 40,
            },
            fusuma_render::Paint::Solid(Color::WHITE),
        )
        .unwrap();
        assert!(
            !r.paths.as_ref().unwrap().outline.is_empty(),
            "shape did not use retained outline"
        );
        raster::shape::outline_in(
            &mut r.paths.as_mut().unwrap().outline,
            Rect::new(0, 0, 0, 0),
            fusuma_render::Shape::Circle,
            (0, 0),
            None,
        )
        .unwrap();
        assert!(
            r.paths.as_ref().unwrap().outline.is_empty(),
            "empty shape must clear retained outline"
        );
        r.paths.as_mut().unwrap().outline.clear();
        r.stroke_shape(
            Rect::new(4, 4, 32, 32),
            fusuma_render::Shape::Squircle {
                radius: 8,
                power: 40,
            },
            fusuma_render::Border::new(2, Color::WHITE),
        )
        .unwrap();
        assert!(
            !r.paths.as_ref().unwrap().outline.is_empty(),
            "shape stroke did not reuse room"
        );
        r.paths.as_mut().unwrap().outline.clear();
        r.transform(fusuma_render::Affine::scale(2.0, 2.0)).unwrap();
        r.fill_path(
            &[
                PathCmd::MoveTo(Point::new(1, 1)),
                PathCmd::LineTo(Point::new(10, 1)),
                PathCmd::LineTo(Point::new(5, 10)),
                PathCmd::Close,
            ],
            Color::WHITE,
        )
        .unwrap();
        assert!(
            !r.paths.as_ref().unwrap().outline.is_empty(),
            "transformed path did not use retained outline"
        );
        r.paths.as_mut().unwrap().outline.clear();
        r.clip_path(&[
            PathCmd::MoveTo(Point::new(1, 1)),
            PathCmd::LineTo(Point::new(10, 1)),
            PathCmd::LineTo(Point::new(5, 10)),
            PathCmd::Close,
        ])
        .unwrap();
        assert!(
            !r.paths.as_ref().unwrap().outline.is_empty(),
            "transformed clip did not reuse room"
        );
    }

    #[test]
    fn on_rgba8_it_passes_the_suite_with_and_without_layers() {
        fusuma_render::conformance::run_all(|| {
            Embedded::new(Frame32::new(64, 64, vec![0u32; 64 * 64]).unwrap())
        });
        fusuma_render::conformance::run_all(|| wide(200, 120, 0));
        fusuma_render::conformance::run_all(|| wide(64, 64, 64 * 64));
    }

    #[test]
    fn on_rgba8_shadows_fall_off_smoothly_and_the_box_hides_its_own() {
        fusuma_render::conformance::smooth_shadows(|| wide(240, 200, 0));
        // The default stacked-box renderer must fail the same smoothness rule.
        // Check the known step directly rather than deliberately unwinding a panic:
        // Darwin compatibility layers need not support libtest's panic unwinding.
        let mut stacked = Stacked(wide(240, 200, 0));
        stacked.clear(Color::WHITE).unwrap();
        stacked
            .draw_elevation(
                Rect::new(80, 80, 60, 40),
                fusuma_render::Shape::rounded(12),
                Shadow::drop(64, 0, 60),
                Shadow::drop(0, 0, 0),
                false,
            )
            .unwrap();
        let last = stacked.pixel(144, 100).unwrap().r;
        let next = stacked.pixel(145, 100).unwrap().r;
        assert_eq!((last, next), (205, 213), "the default has a visible step");
        assert!(
            next - last > 2,
            "the conformance rule rejects stacked boxes"
        );
        // Cut: under the box nothing, beside it the same shadow as uncut.
        let (rect, s) = (Rect::new(40, 40, 60, 40), Shadow::drop(16, 4, 160));
        let none = Shadow::drop(0, 0, 0);
        let mut cut = wide(160, 140, 0);
        let mut whole = wide(160, 140, 0);
        for (r, c) in [(&mut cut, true), (&mut whole, false)] {
            r.clear(Color::WHITE).unwrap();
            r.draw_elevation(rect, fusuma_render::Shape::rounded(10), s, none, c)
                .unwrap();
        }
        assert_eq!(cut.pixel(70, 60), Some(Color::WHITE), "the middle");
        assert_eq!(
            cut.pixel(70, 40),
            Some(Color::WHITE),
            "the top row, a corner row"
        );
        assert_eq!(cut.pixel(70, 79), Some(Color::WHITE), "the bottom row");
        assert_eq!(
            cut.pixel(41, 60),
            Some(Color::WHITE),
            "inside a straight edge"
        );
        assert_ne!(whole.pixel(70, 60), Some(Color::WHITE));
        for (x, y) in [(39, 60), (70, 81), (110, 90), (20, 30)] {
            assert_eq!(
                cut.pixel(x, y),
                whole.pixel(x, y),
                "beside the box at {x},{y}"
            );
        }
        // Uncut, each shadow is what `draw_shadow` draws, offset either way and spread.
        let key = Shadow {
            offset: (-5, 3),
            blur: 14,
            spread: 2,
            color: Color::rgba(0, 0, 0, 150),
        };
        let ambient = Shadow {
            offset: (4, 0),
            blur: 30,
            spread: -1,
            color: Color::rgba(0, 0, 0, 50),
        };
        let mut one = wide(160, 140, 0);
        let mut two = wide(160, 140, 0);
        one.clear(Color::WHITE).unwrap();
        two.clear(Color::WHITE).unwrap();
        one.draw_elevation(rect, fusuma_render::Shape::rounded(10), key, ambient, false)
            .unwrap();
        two.draw_shadow(rect, 10, ambient).unwrap();
        two.draw_shadow(rect, 10, key).unwrap();
        assert_eq!(one.target().pixels(), two.target().pixels());
        // On a round corner the pixel the box half covers keeps some of its shadow, one it leaves keeps all.
        let (c, w) = (cut.pixel(42, 43).unwrap().r, whole.pixel(42, 43).unwrap().r);
        assert!(
            c > w && c < 255,
            "a corner pixel keeps part: {c} against {w}"
        );
        assert_eq!(
            cut.pixel(40, 40),
            whole.pixel(40, 40),
            "outside the corner's circle"
        );
    }

    #[test]
    fn on_rgba8_every_pixel_of_a_shadow_is_its_alpha_worked_out_alone() {
        // Spans, the ends worked out once, corners: each pixel as the shadow's own maths says, on a clear frame.
        for (size, radius, blur) in [
            ((40, 120), 0, 6),
            ((200, 60), 0, 30),
            ((90, 90), 12, 16),
            ((10, 80), 3, 40),
        ] {
            let shadow = Shadow {
                offset: (3, -2),
                blur,
                spread: 1,
                color: Color::rgba(0, 0, 0, 200),
            };
            let rect = Rect::new(60, 50, size.0, size.1);
            let mut r = wide(340, 240, 0);
            r.draw_shadow(rect, radius, shadow).unwrap();
            let s = soft::Soft::new((63, 48), size, [radius; 4], &shadow).unwrap();
            // The same alphas, blended one pixel at a time.
            let mut one = wide(340, 240, 0);
            let black: Rgba8 = px(shadow.color);
            for y in 0..240 {
                for x in 0..340 {
                    let a = s.alpha(i64::from(x), i64::from(y), 200);
                    one.blend(x, y, &[a], black).unwrap();
                }
            }
            for y in 0..240 {
                for x in 0..340 {
                    assert_eq!(
                        r.pixel(x, y),
                        one.pixel(x, y),
                        "{size:?} r{radius} blur {blur} at {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn on_rgba8_an_inner_shadow_is_one_smooth_pass_inside_the_box() {
        let rect = Rect::new(20, 20, 80, 60);
        let s = Shadow {
            offset: (0, 6),
            blur: 16,
            spread: 2,
            color: Color::rgba(0, 0, 0, 180),
        };
        let mut r = wide(120, 100, 0);
        r.clear(Color::WHITE).unwrap();
        r.draw_inner_shadow(rect, fusuma_render::Shape::rounded(8), s)
            .unwrap();
        // Down from the top edge it only grows lighter, by small steps, and the middle is clear.
        let mut last = r.pixel(60, 20).unwrap().r;
        assert!(last < 120, "dark along the top: {last}");
        for y in 21..50 {
            let p = r.pixel(60, y).unwrap().r;
            // The smooth step is at most 1.5 times as steep as a straight fall over the blur: 180 * 1.5 / 16.
            assert!(p >= last && p - last <= 18, "row {y}: {last} then {p}");
            last = p;
        }
        assert!(last > 250, "clear in the middle: {last}");
        // The bottom edge, which the offset moves the light toward, is lighter than the top.
        assert!(r.pixel(60, 79).unwrap().r > r.pixel(60, 20).unwrap().r + 40);
        // Nothing outside, also beside a round corner.
        for (x, y) in [(19, 50), (101, 50), (60, 81), (20, 20)] {
            assert_eq!(r.pixel(x, y), Some(Color::WHITE), "outside at {x},{y}");
        }
        // A spread that swallows the box shades all of it, as deep as its colour.
        let mut r = wide(120, 100, 0);
        r.clear(Color::WHITE).unwrap();
        let deep = Shadow {
            spread: 100,
            blur: 0,
            ..s
        };
        r.draw_inner_shadow(rect, fusuma_render::Shape::Rect, deep)
            .unwrap();
        assert_eq!(r.pixel(60, 50).unwrap().r, 75, "255 less 180 of it");
        // Moved by the translation and cut by the clip.
        let mut r = wide(120, 100, 0);
        r.clear(Color::WHITE).unwrap();
        r.translate(10, 0).unwrap();
        r.clip(Rect::new(0, 0, 40, 100)).unwrap();
        r.draw_inner_shadow(Rect::new(0, 20, 60, 40), fusuma_render::Shape::Rect, deep)
            .unwrap();
        assert_eq!(r.pixel(9, 30), Some(Color::WHITE), "left of the moved box");
        assert_eq!(r.pixel(10, 30).unwrap().r, 75);
        // A clip that starts inside the box cuts it there.
        let mut c = wide(120, 100, 0);
        c.clear(Color::WHITE).unwrap();
        c.clip(Rect::new(30, 0, 40, 100)).unwrap();
        c.draw_inner_shadow(Rect::new(10, 20, 80, 40), fusuma_render::Shape::Rect, deep)
            .unwrap();
        assert_eq!(c.pixel(29, 30), Some(Color::WHITE), "left of the clip");
        assert_eq!(c.pixel(30, 30).unwrap().r, 75);
        // The clip moves with the translation: device columns 10 to 50.
        assert_eq!(r.pixel(49, 30).unwrap().r, 75);
        assert_eq!(r.pixel(50, 30), Some(Color::WHITE), "past the clip");
    }

    #[cfg(feature = "alloc")]
    fn star(crossing: bool) -> Vec<PathCmd> {
        // Five points, joined every second one (crossing, its middle a hole under even-odd) or in order round a smaller
        // circle (no crossing).
        (0..if crossing { 5 } else { 10 })
            .map(|k| {
                let step = if crossing { 4.0 } else { 1.0 } * core::f64::consts::PI / 5.0;
                let a = f64::from(k) * step - core::f64::consts::FRAC_PI_2;
                let r = if crossing || k % 2 == 0 { 30.0 } else { 12.0 };
                let p = Point::new(
                    40 + (r * a.cos()).round() as i32,
                    40 + (r * a.sin()).round() as i32,
                );
                if k == 0 {
                    PathCmd::MoveTo(p)
                } else {
                    PathCmd::LineTo(p)
                }
            })
            .chain([PathCmd::Close])
            .collect()
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_row_wider_than_a_chunk_through_a_path_clip_is_filled_whole() {
        // A wide box with a slanted right side: a row's first 256 columns are wholly inside and its last chunk only
        // partly; the whole ones are filled together, and must be filled before the part.
        let mut r = wide(700, 20, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        let cut = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(600, 0)),
            PathCmd::LineTo(Point::new(640, 20)),
            PathCmd::LineTo(Point::new(0, 20)),
            PathCmd::Close,
        ];
        assert!(r.clip_path(&cut).unwrap());
        r.fill_rect(Rect::new(0, 0, 700, 20), 0, Color::WHITE)
            .unwrap();
        r.restore().unwrap();
        for x in [0, 100, 255, 256, 400, 599] {
            assert_eq!(r.pixel(x, 10), Some(Color::WHITE), "{x}");
        }
        assert_eq!(r.pixel(650, 10), Some(Color::BLACK));
        let edge = r.pixel(620, 10).unwrap();
        assert!(edge.r > 0 && edge.r < 255, "{edge:?}");
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_path_clip_is_even_odd_nests_and_ends_with_its_restore() {
        let mut r = wide(80, 80, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(r.clip_path(&star(true)).unwrap());
        // Its rectangle shrank to the star's bounds.
        r.save().unwrap();
        r.clip(Rect::new(0, 0, 80, 40)).unwrap();
        r.fill_rect(Rect::new(0, 0, 80, 80), 0, Color::WHITE)
            .unwrap();
        r.restore().unwrap();
        r.fill_rect(Rect::new(0, 40, 80, 40), 0, Color::rgb(255, 0, 0))
            .unwrap();
        r.restore().unwrap();
        let at = |r: &Wide, x, y| r.pixel(x, y).unwrap();
        assert_eq!(at(&r, 40, 14), Color::WHITE, "the top point");
        assert_eq!(at(&r, 40, 38), Color::BLACK, "the middle, even-odd's hole");
        assert_eq!(
            at(&r, 24, 59),
            Color::rgb(255, 0, 0),
            "a lower point, after the inner restore"
        );
        assert_eq!(at(&r, 5, 5), Color::BLACK, "outside");
        // The clip ended: drawing reaches everywhere again, and a later clip is not the old one.
        r.fill_rect(Rect::new(0, 0, 4, 4), 0, Color::WHITE).unwrap();
        assert_eq!(at(&r, 1, 1), Color::WHITE);
        r.save().unwrap();
        assert!(r.clip_path(&star(false)).unwrap());
        r.fill_rect(Rect::new(0, 0, 80, 80), 0, Color::rgb(0, 0, 255))
            .unwrap();
        r.restore().unwrap();
        assert_eq!(
            at(&r, 40, 40),
            Color::rgb(0, 0, 255),
            "the middle of the plain star"
        );
        assert_eq!(
            at(&r, 32, 40),
            Color::rgb(0, 0, 255),
            "in the crossing star's hole, the plain one's inside"
        );
        assert_eq!(
            at(&r, 60, 60),
            Color::BLACK,
            "the second clip keeps to its star"
        );
    }

    #[test]
    #[cfg(all(feature = "alloc", feature = "gpu"))]
    fn a_clip_by_a_mask_says_once_whether_it_leaves_all_of_its_area() {
        // The GPU engine leaves a mask opaque over all of its area out of a layer (`sync_masks`), so it has to know; the
        // bytes are read as the clip is made, and no draw reads them again.
        let clip = Rect::new(8, 8, 40, 40);
        // A point on an edge keeps a shape from being a rectangle, which would be a clip by a rectangle and no mask.
        let over = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(40, 0)),
            PathCmd::LineTo(Point::new(80, 0)),
            PathCmd::LineTo(Point::new(80, 80)),
            PathCmd::LineTo(Point::new(0, 80)),
            PathCmd::Close,
        ];
        // Its lower edge slants through the clip's own last row: 255 there up to x 40, a part of a pixel after it.
        let fringe = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(80, 0)),
            PathCmd::LineTo(Point::new(80, 46)),
            PathCmd::LineTo(Point::new(0, 50)),
            PathCmd::Close,
        ];
        // A hole in the middle, its sides on whole pixels: 0 there, 255 everywhere else — nothing sampled off a corner
        // or an edge would see it.
        let notch = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(80, 0)),
            PathCmd::LineTo(Point::new(80, 80)),
            PathCmd::LineTo(Point::new(0, 80)),
            PathCmd::Close,
            PathCmd::MoveTo(Point::new(28, 28)),
            PathCmd::LineTo(Point::new(40, 28)),
            PathCmd::LineTo(Point::new(40, 40)),
            PathCmd::LineTo(Point::new(28, 40)),
            PathCmd::Close,
        ];
        // The same edge slanting past the clip's last row: the part it leaves is outside the clip, where nothing is.
        let past = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(80, 0)),
            PathCmd::LineTo(Point::new(80, 51)),
            PathCmd::LineTo(Point::new(0, 55)),
            PathCmd::Close,
        ];
        // A triangle cutting the middle of the clip.
        let cut = [
            PathCmd::MoveTo(Point::new(10, 10)),
            PathCmd::LineTo(Point::new(60, 10)),
            PathCmd::LineTo(Point::new(10, 60)),
            PathCmd::Close,
        ];
        let mut r = wide(80, 80, 0);
        r.clear(Color::BLACK).unwrap();
        let only = |r: &Wide| {
            let mut masks = r.gpu_masks();
            let (_, area, coverage, opaque) = masks.next().unwrap();
            assert!(masks.next().is_none(), "one clip by a mask is open");
            assert_eq!(coverage.len(), area.w as usize * area.h as usize);
            (area, opaque)
        };

        r.save().unwrap();
        r.clip(clip).unwrap();
        assert!(r.clip_path(&over).unwrap());
        assert_eq!(
            only(&r),
            (clip, true),
            "every pixel of the clip's area is left"
        );
        r.restore().unwrap();

        let cases: [(&[PathCmd], Rect, bool, &str); 4] = [
            (
                &fringe,
                clip,
                false,
                "a part of a pixel in the clip's last row",
            ),
            (&notch, clip, false, "a hole in the middle leaves nothing"),
            (
                &past,
                clip,
                true,
                "what is part covered lies outside the clip",
            ),
            (
                &cut,
                Rect::new(10, 10, 38, 38),
                false,
                "edges inside the clip",
            ),
        ];
        for (path, area, opaque, why) in cases {
            r.save().unwrap();
            r.clip(clip).unwrap();
            assert!(r.clip_path(path).unwrap());
            assert_eq!(only(&r), (area, opaque), "{why}");
            r.restore().unwrap();
        }

        // Nothing of it inside the clip: no area, and the GPU engine uploads nothing for it.
        r.save().unwrap();
        r.clip(Rect::new(0, 0, 8, 8)).unwrap();
        let far = [
            PathCmd::MoveTo(Point::new(40, 40)),
            PathCmd::LineTo(Point::new(70, 40)),
            PathCmd::LineTo(Point::new(40, 70)),
            PathCmd::Close,
        ];
        assert!(r.clip_path(&far).unwrap());
        assert!(only(&r).0.is_empty());
        r.restore().unwrap();
        assert!(r.gpu_masks().next().is_none(), "the restores closed them");
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn text_through_a_path_clip_keeps_to_it() {
        // Pixels drawn one by one (bitmap text) are clipped too.
        let mut r = wide(80, 30, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        let left = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(20, 0)),
            PathCmd::LineTo(Point::new(10, 30)),
            PathCmd::LineTo(Point::new(0, 30)),
            PathCmd::Close,
        ];
        assert!(r.clip_path(&left).unwrap());
        r.draw_text(
            "MMMMMMMM",
            Point::new(0, 4),
            &TextStyle::new(20, Color::WHITE).font(fusuma_render::Font::Bitmap),
        )
        .unwrap();
        r.restore().unwrap();
        let lit = |x0: i32, x1: i32| {
            (x0..x1)
                .flat_map(|x| (0..30).map(move |y| (x, y)))
                .filter(|&(x, y)| r.pixel(x, y).unwrap() != Color::BLACK)
                .count()
        };
        assert!(lit(0, 10) > 20, "drawn inside");
        assert_eq!(lit(21, 80), 0, "nothing past the clip");
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_blur_layer_spreads_past_its_box_and_keeps_what_is_under() {
        let mut r = wide(60, 40, 60 * 40 * 2);
        r.clear(Color::rgb(0, 0, 200)).unwrap();
        assert!(r.push_blur_layer(Rect::new(20, 10, 20, 20), 4).unwrap());
        r.fill_rect(Rect::new(26, 16, 8, 8), 0, Color::WHITE)
            .unwrap();
        r.pop_layer().unwrap();
        let at = |x, y| r.pixel(x, y).unwrap();
        // Soft past the bar's edge, and, the blur reaching 12 px, past the layer's box too where the box is close.
        assert!(
            at(30, 20).r > 60 && at(30, 20).r < 255,
            "the middle, softened: {:?}",
            at(30, 20)
        );
        assert!(at(23, 20).r > 0, "spread left: {:?}", at(23, 20));
        assert_eq!(at(5, 20), Color::rgb(0, 0, 200), "far off, what was under");
        assert_eq!(at(30, 20).b.max(200), at(30, 20).b, "over the blue");
    }

    /// How much of pixel `(x, y)` the polygon `pts` covers (16 by 16 samples, even-odd), 0 to 255.
    #[cfg(feature = "alloc")]
    fn true_cover(pts: &[(f32, f32)], x: i32, y: i32) -> u8 {
        let mut c = 0;
        for j in 0..16 {
            for i in 0..16 {
                let (px, py) = (
                    x as f32 + (i as f32 + 0.5) / 16.0,
                    y as f32 + (j as f32 + 0.5) / 16.0,
                );
                let mut inside = false;
                for k in 0..pts.len() {
                    let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                    if (a.1 > py) != (b.1 > py) && px < a.0 + (py - a.1) / (b.1 - a.1) * (b.0 - a.0)
                    {
                        inside = !inside;
                    }
                }
                c += u32::from(inside);
            }
        }
        ((c * 255 + 128) / 256) as u8
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_turned_box_is_the_turned_polygon() {
        use fusuma_render::Affine;
        // 30 degrees about the box's middle, and moved by a fraction of a pixel.
        let (sin, cos) = (0.5f32, 0.866_025_4f32);
        let rect = Rect::new(20, 24, 40, 20);
        let xf = Affine::about(Affine::rotate(sin, cos), Point::new(40, 34))
            .then(Affine::translate(0.25, 0.5));
        let mut r = wide(80, 70, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(r.transform(xf).unwrap());
        r.fill_rect(rect, 0, Color::WHITE).unwrap();
        r.restore().unwrap();
        let corners = [(20.0, 24.0), (60.0, 24.0), (60.0, 44.0), (20.0, 44.0)].map(|p| xf.apply(p));
        let (mut sum, mut most) = (0u32, 0u8);
        for y in 0..70 {
            for x in 0..80 {
                let d = r
                    .pixel(x, y)
                    .unwrap()
                    .g
                    .abs_diff(true_cover(&corners, x, y));
                sum += u32::from(d);
                most = most.max(d);
            }
        }
        assert!(most <= 4 && sum < 80 * 70 / 4, "largest {most}, sum {sum}");
        // Restored: drawing is plain again.
        r.fill_rect(Rect::new(0, 0, 2, 2), 0, Color::rgb(255, 0, 0))
            .unwrap();
        assert_eq!(r.pixel(1, 1), Some(Color::rgb(255, 0, 0)));
        assert_eq!(r.pixel(2, 2), Some(Color::BLACK));
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_scale_by_two_draws_what_twice_the_size_draws() {
        use fusuma_render::Affine;
        let scene = |r: &mut Wide| {
            r.fill_rect(Rect::new(3, 4, 10, 6), 3, Color::rgb(200, 80, 40))
                .unwrap();
            r.fill_circle(Point::new(20, 20), 5, Color::rgb(40, 200, 90))
                .unwrap();
            r.stroke_rect(Rect::new(26, 4, 10, 10), 2, 1, Color::WHITE)
                .unwrap();
        };
        let mut a = wide(80, 60, 0);
        a.clear(Color::BLACK).unwrap();
        a.save().unwrap();
        assert!(a.transform(Affine::scale(2.0, 2.0)).unwrap());
        scene(&mut a);
        a.restore().unwrap();
        let mut b = wide(80, 60, 0);
        b.clear(Color::BLACK).unwrap();
        b.fill_rect(Rect::new(6, 8, 20, 12), 6, Color::rgb(200, 80, 40))
            .unwrap();
        b.stroke_rect(Rect::new(52, 8, 20, 20), 4, 2, Color::WHITE)
            .unwrap();
        // The box and the ring are the same; the disc of radius 5 (an edge 5.5 from the centre pixel's middle) is one of
        // 11 at twice the size, round the middle of pixels 40 and 41.
        for (x, y) in [
            (6, 8),
            (15, 13),
            (25, 19),
            (5, 8),
            (52, 8),
            (55, 11),
            (60, 18),
        ] {
            assert_eq!(a.pixel(x, y), b.pixel(x, y), "at {x},{y}");
        }
        assert_eq!(a.pixel(41, 41).unwrap().g, 200, "the disc's middle");
        assert_eq!(a.pixel(41, 28).unwrap().g, 0, "past its top (30)");
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn text_and_images_are_drawn_through_the_transform() {
        use fusuma_render::Affine;
        let style = TextStyle::new(15, Color::WHITE).font(fusuma_render::Font::Bitmap);
        let mut plain = wide(80, 30, 0);
        plain.clear(Color::BLACK).unwrap();
        plain.draw_text("Wi", Point::new(10, 6), &style).unwrap();
        // Half a pixel to the right: each pixel the mean of its own and the one left of it.
        let mut half = wide(80, 30, 0);
        half.clear(Color::BLACK).unwrap();
        half.save().unwrap();
        assert!(half.transform(Affine::translate(0.5, 0.0)).unwrap());
        half.draw_text("Wi", Point::new(10, 6), &style).unwrap();
        half.restore().unwrap();
        let (mut lit, mut off) = (0, 0u32);
        for y in 0..30 {
            for x in 1..80 {
                let want = (u32::from(plain.pixel(x, y).unwrap().g)
                    + u32::from(plain.pixel(x - 1, y).unwrap().g))
                    / 2;
                let got = u32::from(half.pixel(x, y).unwrap().g);
                off = off.max(got.abs_diff(want));
                lit += u32::from(got > 0);
            }
        }
        assert!(lit > 20 && off <= 2, "lit {lit}, off {off}");
        // An image of two pixels scaled by eight: a smooth ramp between them, and nothing past its box.
        let data = [255u8, 0, 0, 255, 0, 0, 255, 255];
        let img = fusuma_render::Image::new(2, 1, &data).unwrap();
        let mut r = wide(40, 20, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(r.transform(Affine::scale(8.0, 8.0)).unwrap());
        r.draw_image(&img, Point::new(1, 1)).unwrap();
        r.restore().unwrap();
        let at = |x| r.pixel(x, 12).unwrap();
        assert_eq!((at(8).r, at(8).b), (255, 0), "the red pixel's left");
        assert_eq!((at(23).r, at(23).b), (0, 255), "the blue one's right");
        assert!(
            at(16).r > 60 && at(16).b > 60,
            "between them a mix: {:?}",
            at(16)
        );
        assert_eq!(at(24), Color::BLACK, "past its box");
        assert_eq!(r.pixel(12, 5), Some(Color::BLACK), "above it");
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_layer_under_a_transform_after_a_far_move_covers_the_drawing() {
        use fusuma_render::Affine;
        // Found by the fuzzer: a move to the end of `i32`, then a scale, then a group.
        let mut r = wide(40, 40, 40 * 40 * 2);
        r.clear(Color::BLACK).unwrap();
        r.translate(i32::MIN, 0).unwrap();
        r.translate(i32::MAX, 0).unwrap();
        r.translate(11, 0).unwrap();
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        assert!(r.push_layer(Rect::new(0, 0, 10, 10), 128).unwrap());
        r.fill_rect(Rect::new(0, 0, 10, 10), 0, Color::WHITE)
            .unwrap();
        r.pop_layer().unwrap();
        // The box lands at 10 (a move of 10, after `MIN + MAX = -1`), twice the size, at half its strength.
        assert_eq!(r.pixel(15, 5).unwrap().g, 128);
        assert_eq!(r.pixel(5, 5).unwrap().g, 0);
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn transforms_compose_in_user_space_and_pictures_turn_with_them() {
        use fusuma_render::Affine;
        // A move of 40 across, then a scale by two: the scale is of the moved space, so a box at 0 lands at 40.
        let mut r = wide(100, 40, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(r.transform(Affine::translate(40.0, 0.0)).unwrap());
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        assert!(
            !r.shift_area(Rect::new(0, 0, 4, 4), 1),
            "no shifting rows under a scale"
        );
        r.fill_rect(Rect::new(0, 0, 5, 5), 0, Color::WHITE).unwrap();
        r.restore().unwrap();
        assert_eq!(r.pixel(40, 0), Some(Color::WHITE));
        assert_eq!(r.pixel(49, 9), Some(Color::WHITE));
        assert_eq!(r.pixel(39, 0), Some(Color::BLACK));
        assert_eq!(r.pixel(50, 0), Some(Color::BLACK));
        // An image under a quarter turn about its middle: its left column is at the top.
        let data = [255u8, 0, 0, 255, 0, 0, 255, 255];
        let img = fusuma_render::Image::new(2, 1, &data).unwrap();
        let mut r = wide(40, 40, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(
            r.transform(Affine::about(Affine::rotate(1.0, 0.0), Point::new(20, 20)))
                .unwrap()
        );
        r.draw_image_in(&img, Rect::new(10, 15, 20, 10)).unwrap();
        r.restore().unwrap();
        // The box's long side now runs down: red at the top, blue at the bottom.
        let (top, bottom) = (r.pixel(20, 12).unwrap(), r.pixel(20, 27).unwrap());
        assert!(top.r > 200 && top.b < 50, "{top:?}");
        assert!(bottom.b > 200 && bottom.r < 50, "{bottom:?}");
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_clip_under_a_turn_is_turned_and_moves_compose() {
        use fusuma_render::Affine;
        // A quarter turn about (30, 30): a clip of the top half becomes the right half.
        let xf = Affine::about(Affine::rotate(1.0, 0.0), Point::new(30, 30));
        let mut r = wide(60, 60, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(r.transform(xf).unwrap());
        r.clip(Rect::new(0, 0, 60, 30)).unwrap();
        // A move under the turn is turned too: right by 0 and down by... a move of (0, 0) changes nothing.
        r.translate(0, 0).unwrap();
        r.fill_rect(Rect::new(0, 0, 60, 60), 0, Color::WHITE)
            .unwrap();
        r.restore().unwrap();
        assert_eq!(r.pixel(45, 30), Some(Color::WHITE), "right half");
        assert_eq!(r.pixel(15, 30), Some(Color::BLACK), "left half");
        // A whole-pixel move after a turn is turned: down in user space is left on the screen.
        let mut r = wide(60, 60, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(r.transform(xf).unwrap());
        r.translate(0, 10).unwrap();
        r.fill_rect(Rect::new(28, 28, 4, 4), 0, Color::WHITE)
            .unwrap();
        r.restore().unwrap();
        assert_eq!(r.pixel(20, 30), Some(Color::WHITE), "moved left by 10");
        assert_eq!(r.pixel(30, 30), Some(Color::BLACK));
        // A transform that undoes itself is a plain move again, and a flat one draws nothing.
        let mut r = wide(20, 20, 0);
        r.clear(Color::BLACK).unwrap();
        r.save().unwrap();
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        assert!(r.transform(Affine::scale(0.5, 0.5)).unwrap());
        assert!(
            r.shift_area(Rect::new(0, 0, 4, 4), 1),
            "plain again: the fast ways work"
        );
        assert!(r.transform(Affine::scale(0.0, 1.0)).unwrap());
        r.draw_text("W", Point::new(2, 2), &TextStyle::new(15, Color::WHITE))
            .unwrap();
        r.restore().unwrap();
        assert!((0..20).all(|y| (0..20).all(|x| r.pixel(x, y) == Some(Color::BLACK))));
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_mask_layer_masks_its_group_as_a_whole_where_there_is_room() {
        // Two translucent boxes overlapping under a mask of one half: as a group, the overlap is the two mixed and then
        // halved; thing by thing (no room) each is halved before the next goes over it, so the overlap is lighter.
        let (w, h) = (40u16, 20u16);
        let mask = vec![128u8; 40 * 20];
        let draw = |r: &mut Wide| {
            r.clear(Color::WHITE).unwrap();
            assert!(r.push_mask_layer(Rect::new(0, 0, 40, 20), &mask).unwrap());
            r.fill_rect(Rect::new(0, 0, 25, 20), 0, Color::rgba(200, 0, 0, 160))
                .unwrap();
            r.fill_rect(Rect::new(15, 0, 25, 20), 0, Color::rgba(0, 0, 200, 160))
                .unwrap();
            r.pop_layer().unwrap();
        };
        let mut group = wide(w, h, 40 * 20);
        draw(&mut group);
        let mut each = wide(w, h, 0);
        draw(&mut each);
        // The truth for the overlap, premultiplied in f64: blue over red, halved, over white.
        let (ra, ba) = (160.0 / 255.0, 160.0 / 255.0);
        let g = [200.0 * ra * (1.0 - ba), 0.0, 200.0 * ba];
        let ga = ba + ra * (1.0 - ba);
        let m = 128.0 / 255.0;
        let want = g.map(|c| c * m + 255.0 * (1.0 - ga * m));
        let got = group.pixel(20, 10).unwrap();
        for (c, w) in [got.r, got.g, got.b].into_iter().zip(want) {
            assert!((f64::from(c) - w).abs() <= 1.5, "{got:?} want {want:?}");
        }
        assert_ne!(
            each.pixel(20, 10),
            group.pixel(20, 10),
            "thing by thing is not the group"
        );
        // Where only one box is, the two ways agree.
        let (a, b) = (group.pixel(5, 10).unwrap(), each.pixel(5, 10).unwrap());
        assert!(a.r.abs_diff(b.r) <= 1 && a.g.abs_diff(b.g) <= 1 && a.b.abs_diff(b.b) <= 1);
        // Both end what they began: nothing is left open, and no mask clips what comes after.
        for r in [&mut group, &mut each] {
            assert!(matches!(r.pop_layer(), Err(Error::StackEmpty)));
            assert!(matches!(r.restore(), Err(Error::StackEmpty)));
        }
        // Outside the mask's box nothing of the group shows.
        let mut r = wide(w, h, 40 * 20);
        r.clear(Color::WHITE).unwrap();
        assert!(
            r.push_mask_layer(Rect::new(10, 5, 10, 10), &[255u8; 100])
                .unwrap()
        );
        r.fill_rect(Rect::new(0, 0, 40, 20), 0, Color::BLACK)
            .unwrap();
        r.pop_layer().unwrap();
        assert_eq!(
            (r.pixel(15, 10), r.pixel(5, 10)),
            (Some(Color::BLACK), Some(Color::WHITE))
        );
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_compose_layer_under_a_transform_acts_on_the_box_it_lands_on() {
        // Scaled by two: a layer over (5, 5, 10, 10) cuts the hole out of (10, 10, 20, 20) of the picture.
        let mut r = wide(40, 40, 40 * 40);
        r.fill_rect(Rect::new(0, 0, 40, 40), 0, Color::WHITE)
            .unwrap();
        r.save().unwrap();
        r.transform(fusuma_render::Affine::scale(2.0, 2.0)).unwrap();
        assert!(
            r.push_compose_layer(Rect::new(5, 5, 10, 10), Compose::DestOut)
                .unwrap()
        );
        r.fill_rect(Rect::new(5, 5, 10, 10), 0, Color::BLACK)
            .unwrap();
        r.pop_layer().unwrap();
        r.restore().unwrap();
        assert_eq!(
            r.pixel(11, 11),
            Some(Color::rgba(0, 0, 0, 0)),
            "cut where the box lands"
        );
        assert_eq!(r.pixel(28, 28), Some(Color::rgba(0, 0, 0, 0)));
        assert_eq!(r.pixel(31, 31), Some(Color::WHITE), "past it, kept");
        assert_eq!(r.pixel(8, 8), Some(Color::WHITE));
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_filter_layer_keeps_out_of_the_callers_states_and_gives_the_clip_back() {
        use fusuma_render::Filter;
        let mut r = wide(60, 40, 60 * 40);
        r.clip(Rect::new(0, 0, 50, 30)).unwrap();
        for f in [Filter::Blur(3), Filter::Invert(1000)] {
            assert!(r.push_filter_layer(Rect::new(10, 10, 20, 10), f).unwrap());
            assert!(
                matches!(r.restore(), Err(Error::StackEmpty)),
                "no state of the caller's to end"
            );
            r.fill_rect(Rect::new(0, 0, 60, 40), 0, Color::WHITE)
                .unwrap();
            r.pop_layer().unwrap();
            // The clip is the caller's again: a box over all of it reaches its edge, not past.
            r.fill_rect(Rect::new(0, 0, 60, 40), 0, Color::rgb(9, 9, 9))
                .unwrap();
            assert_eq!(r.pixel(49, 29), Some(Color::rgb(9, 9, 9)));
            assert_eq!(r.pixel(50, 30), Some(Color::rgba(0, 0, 0, 0)));
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_colour_filter_layer_is_its_group_through_the_matrix() {
        use fusuma_render::Filter;
        // A group of a gradient and a translucent box over a picture: filtered, it is the same group drawn alone, each
        // pixel through the filter's matrix, then put over the picture.
        let group = |r: &mut Wide| {
            r.fill_gradient(
                Rect::new(10, 8, 60, 40),
                6,
                Gradient::horizontal(Color::rgb(250, 30, 10), Color::rgb(20, 90, 240)),
            )
            .unwrap();
            r.fill_rect(Rect::new(40, 20, 40, 34), 0, Color::rgba(30, 200, 60, 140))
                .unwrap();
        };
        let back = Color::rgb(200, 190, 170);
        for f in [
            Filter::Invert(1000),
            Filter::Grayscale(700),
            Filter::Sepia(1000),
            Filter::HueRotate(120),
            Filter::Saturate(2500),
            Filter::Brightness(600),
            Filter::Contrast(1800),
        ] {
            let mut r = wide(90, 64, 90 * 64);
            r.clear(back).unwrap();
            assert!(
                r.push_filter_layer(Rect::new(10, 8, 72, 48), f).unwrap(),
                "{f:?}"
            );
            group(&mut r);
            r.pop_layer().unwrap();
            let mut alone = wide(90, 64, 0);
            group(&mut alone);
            let m = filter::Matrix::of(f).unwrap();
            let bg = <Rgba8 as Pixel>::pack(back);
            for y in 0..64 {
                for x in 0..90 {
                    let raw = alone.target().pixels()[(y * 90 + x) as usize];
                    let over = <Rgba8 as Pixel>::join(m.apply(<Rgba8 as Pixel>::parts(raw)));
                    let a = <Rgba8 as Pixel>::parts(over)[3] as u8;
                    // Source over, premultiplied: the filtered group plus the picture times what it leaves.
                    let want = <Rgba8 as Pixel>::unpack(<Rgba8 as Pixel>::join({
                        let (o, b) = (<Rgba8 as Pixel>::parts(over), <Rgba8 as Pixel>::parts(bg));
                        [0, 1, 2, 3].map(|c| o[c] + (b[c] * (255 - u32::from(a)) + 127) / 255)
                    }));
                    let got = r.pixel(x, y).unwrap();
                    let d = got
                        .r
                        .abs_diff(want.r)
                        .max(got.g.abs_diff(want.g))
                        .max(got.b.abs_diff(want.b));
                    assert!(d <= 1, "{f:?} ({x}, {y}): {got:?} want {want:?}");
                }
            }
        }
    }

    #[test]
    #[cfg(feature = "alloc")]
    fn a_backdrop_blur_under_a_transform_is_the_blur_of_the_box_it_lands_on() {
        let stripes = |r: &mut Wide| {
            for k in 0..12 {
                let c = if k % 2 == 0 {
                    Color::rgb(250, 250, 250)
                } else {
                    Color::rgb(20, 30, 200)
                };
                r.fill_rect(Rect::new(k * 8, 0, 8, 80), 0, c).unwrap();
            }
        };
        // Scaled by two: the box (5, 6, 20, 15) lands on (10, 12, 40, 30).
        let mut a = wide(96, 80, 96 * 80);
        stripes(&mut a);
        a.save().unwrap();
        assert!(a.transform(fusuma_render::Affine::scale(2.0, 2.0)).unwrap());
        assert!(a.blur_backdrop(Rect::new(5, 6, 20, 15), 0, 4).unwrap());
        a.restore().unwrap();
        let mut b = wide(96, 80, 96 * 80);
        stripes(&mut b);
        assert!(b.blur_backdrop(Rect::new(10, 12, 40, 30), 0, 4).unwrap());
        for y in 0..80 {
            for x in 0..96 {
                assert_eq!(a.pixel(x, y), b.pixel(x, y), "({x}, {y})");
            }
        }
        // Turned: blurred inside the turned box, left alone outside the box round it.
        let mut t = wide(96, 80, 96 * 80);
        stripes(&mut t);
        t.save().unwrap();
        t.transform(fusuma_render::Affine::about(
            fusuma_render::Affine::rotate(0.389, 0.921),
            Point::new(48, 40),
        ))
        .unwrap();
        assert!(t.blur_backdrop(Rect::new(28, 25, 40, 30), 6, 4).unwrap());
        t.restore().unwrap();
        let mut plain = wide(96, 80, 0);
        stripes(&mut plain);
        let mid = (t.pixel(48, 40).unwrap(), plain.pixel(48, 40).unwrap());
        assert_ne!(mid.0, mid.1, "the middle is blurred");
        assert_eq!(t.pixel(2, 2), plain.pixel(2, 2), "far outside, as it was");
    }

    #[test]
    fn a_picture_placed_at_the_ends_of_the_coordinates_fills_without_overflow() {
        let px = [255u8, 0, 0, 255, 0, 255, 0, 255];
        let image = Image::new(2, 1, &px).unwrap();
        let mut r = wide(20, 20, 0);
        for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
            for extend in [Extend::Pad, Extend::Repeat, Extend::Reflect] {
                let image = image.sampling(sampling);
                for place in [
                    Rect::new(i32::MIN, i32::MIN, u32::MAX, 1),
                    Rect::new(i32::MAX, i32::MAX, 1, u32::MAX),
                    Rect::new(-2_000_000_000, 5, 3, 3),
                ] {
                    r.fill_image(Rect::new(0, 0, 20, 20), &image, place, extend)
                        .unwrap();
                }
            }
        }
    }

    #[test]
    fn a_wide_picture_is_the_same_in_runs_of_columns_as_in_pieces() {
        // 600 columns are worked out 256 at a time: the same as three pieces of 200 drawn through clips.
        let px: Vec<u8> = (0..9 * 4 * 4).map(|i| (i * 37 % 256) as u8).collect();
        for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
            let image = Image::new(9, 4, &px).unwrap().sampling(sampling);
            let place = Rect::new(-7, 1, 613, 9);
            let mut whole = wide(600, 12, 0);
            whole
                .fill_image(Rect::new(0, 0, 600, 12), &image, place, Extend::Reflect)
                .unwrap();
            let mut parts = wide(600, 12, 0);
            for k in 0..3 {
                parts.save().unwrap();
                parts.clip(Rect::new(k * 200, 0, 200, 12)).unwrap();
                parts
                    .fill_image(Rect::new(0, 0, 600, 12), &image, place, Extend::Reflect)
                    .unwrap();
                parts.restore().unwrap();
            }
            for y in 0..12 {
                for x in 0..600 {
                    assert_eq!(
                        whole.pixel(x, y),
                        parts.pixel(x, y),
                        "{sampling:?} ({x}, {y})"
                    );
                }
            }
            assert_ne!(whole.pixel(300, 5), Some(Color::rgba(0, 0, 0, 0)), "drawn");
        }
    }

    #[test]
    fn a_picture_fills_by_its_sampling() {
        // A 2 by 1 picture, red and blue, four times its size: nearest is two blocks, bilinear and bicubic a ramp
        // (bicubic steeper in the middle), pad keeps the ends flat.
        let px = [255u8, 0, 0, 255, 0, 0, 255, 255];
        let row = |sampling| {
            let mut r = wide(8, 1, 0);
            let image = Image::new(2, 1, &px).unwrap().sampling(sampling);
            r.fill_image(
                Rect::new(0, 0, 8, 1),
                &image,
                Rect::new(0, 0, 8, 1),
                Extend::Pad,
            )
            .unwrap();
            (0..8).map(|x| r.pixel(x, 0).unwrap().r).collect::<Vec<_>>()
        };
        assert_eq!(row(Sampling::Nearest), [255, 255, 255, 255, 0, 0, 0, 0]);
        let lin = row(Sampling::Bilinear);
        assert_eq!(lin, [255, 255, 223, 159, 96, 32, 0, 0]);
        let cub = row(Sampling::Bicubic);
        assert!(
            cub[0] == 255 && cub[7] == 0 && cub.windows(2).all(|w| w[0] >= w[1]),
            "{cub:?}"
        );
        assert!(
            cub[3] > lin[3] && cub[4] < lin[4],
            "steeper: {cub:?} {lin:?}"
        );
        // At its own size, any sampling is the pixels.
        let mut r = wide(4, 1, 0);
        let image = Image::new(2, 1, &px).unwrap().sampling(Sampling::Bicubic);
        r.fill_image(
            Rect::new(0, 0, 4, 1),
            &image,
            Rect::new(1, 0, 2, 1),
            Extend::Repeat,
        )
        .unwrap();
        let reds: Vec<u8> = (0..4).map(|x| r.pixel(x, 0).unwrap().r).collect();
        assert_eq!(reds, [0, 255, 0, 255]);
    }

    #[test]
    fn a_painted_border_of_the_largest_box_does_not_overflow() {
        use fusuma_render::{Border, Paint, Shape};
        let mut r = wide(40, 40, 0);
        let rect = Rect::new(i32::MIN, i32::MIN, u32::MAX, u32::MAX);
        for g in [
            Gradient::radial(Color::WHITE, Color::BLACK),
            Gradient::sweep(Color::WHITE, Color::BLACK, 7),
        ] {
            r.stroke_shape(
                rect,
                Shape::Rounded([9, 0, 0, 0]),
                Border::painted(u32::MAX / 2, Paint::Gradient(g)),
            )
            .unwrap();
            r.fill_shape(rect, Shape::Rounded([9, 0, 0, 0]), Paint::Gradient(g))
                .unwrap();
        }
    }

    #[test]
    fn a_big_painted_round_box_is_the_gradient_through_its_coverage() {
        use fusuma_render::{Paint, Shape};
        // Wide enough that a run of edge pixels along its top (about 190 in row 1) is longer than one batch of 128.
        let rect = Rect::new(0, 0, 9000, 9000);
        let g = Gradient::horizontal(Color::rgb(255, 40, 0), Color::rgb(0, 40, 255));
        let mut a = wide(9000, 3, 0);
        a.clear(Color::BLACK).unwrap();
        a.fill_shape(rect, Shape::Rounded([4500, 4500, 0, 0]), Paint::Gradient(g))
            .unwrap();
        let mut b = wide(9000, 3, 0);
        b.clear(Color::BLACK).unwrap();
        b.fill_shape(
            rect,
            Shape::Rounded([4500, 4500, 0, 0]),
            Paint::Solid(Color::WHITE),
        )
        .unwrap();
        for y in 0..3 {
            for x in 0..9000 {
                let k = u32::from(b.pixel(x, y).unwrap().r);
                let want = g.at(x as u32, 9000);
                let got = a.pixel(x, y).unwrap();
                let mix = |c: u8| (u32::from(c) * k / 255) as u8;
                assert!(
                    got.r.abs_diff(mix(want.r)) <= 2 && got.b.abs_diff(mix(want.b)) <= 2,
                    "({x}, {y}): {got:?}, {k}"
                );
            }
        }
    }

    #[test]
    fn a_painted_border_and_a_painted_shape_are_the_boxs_gradient_where_they_cover() {
        use fusuma_render::{Border, Paint, Shape};
        let rect = Rect::new(6, 5, 70, 50);
        let shapes = [
            Shape::rounded(14),
            Shape::Rounded([20, 0, 8, 3]),
            Shape::Squircle {
                radius: 18,
                power: 40,
            },
            Shape::Rect,
        ];
        let (a, b) = (Color::rgb(240, 40, 20), Color::rgba(10, 200, 250, 160));
        let gradients = [
            Gradient::vertical(a, b),
            Gradient::horizontal(a, b).stop(300, Color::WHITE),
            Gradient::radial(a, b),
            Gradient::angle(a, b, 60),
            Gradient::sweep(a, b, 200),
        ];
        for g in gradients {
            // What the box's own gradient gives each pixel.
            let mut whole = wide(90, 64, 0);
            whole.clear(Color::rgb(30, 30, 30)).unwrap();
            whole.fill_gradient(rect, 0, g).unwrap();
            for shape in shapes {
                for (what, border) in [("border", Some(4)), ("fill", None)] {
                    let mut r = wide(90, 64, 0);
                    r.clear(Color::rgb(30, 30, 30)).unwrap();
                    // Moved, to see the gradient moves with the box.
                    r.translate(-3, 2).unwrap();
                    let at = Rect::new(rect.x + 3, rect.y - 2, rect.w, rect.h);
                    match border {
                        Some(w) => {
                            r.stroke_shape(at, shape, Border::painted(w, Paint::Gradient(g)))
                        }
                        None => r.fill_shape(at, shape, Paint::Gradient(g)),
                    }
                    .unwrap();
                    // Where the shape covers a pixel and its neighbours wholly (the same shape drawn white says), it is
                    // the gradient's colour there; where it does not touch it, nothing is drawn.
                    let mut plain = wide(90, 64, 0);
                    plain.clear(Color::rgb(30, 30, 30)).unwrap();
                    plain.translate(-3, 2).unwrap();
                    let white = Paint::Solid(Color::WHITE);
                    match border {
                        Some(w) => plain.stroke_shape(at, shape, Border::painted(w, white)),
                        None => plain.fill_shape(at, shape, white),
                    }
                    .unwrap();
                    let (mut inside, mut outside) = (0, 0);
                    for y in 1..63 {
                        for x in 1..89 {
                            let cov = |dx: i32, dy: i32| plain.pixel(x + dx, y + dy).unwrap().r;
                            let full = (-1..=1).all(|dy| (-1..=1).all(|dx| cov(dx, dy) == 255));
                            let none = (-1..=1).all(|dy| (-1..=1).all(|dx| cov(dx, dy) == 30));
                            let (got, want) = (r.pixel(x, y).unwrap(), whole.pixel(x, y).unwrap());
                            if full {
                                inside += 1;
                                let d = got
                                    .r
                                    .abs_diff(want.r)
                                    .max(got.g.abs_diff(want.g))
                                    .max(got.b.abs_diff(want.b));
                                assert!(
                                    d <= 2,
                                    "{what} {shape:?} {:?} at ({x}, {y}): {got:?}, want {want:?}",
                                    g.direction
                                );
                            } else if none {
                                outside += 1;
                                // (A one-radius box in white goes the quicker way of `stroke_rect`, whose edge may differ by 1/255.)
                                let d = got
                                    .r
                                    .abs_diff(30)
                                    .max(got.g.abs_diff(30))
                                    .max(got.b.abs_diff(30));
                                assert!(
                                    d <= 1,
                                    "{what} {shape:?} {:?} at ({x}, {y}): {got:?}",
                                    g.direction
                                );
                            }
                        }
                    }
                    assert!(
                        inside > 150 && outside > 300,
                        "{what} {shape:?}: {inside} {outside}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_sweep_starts_where_it_is_told_and_turns_clockwise() {
        let g = Gradient::sweep(Color::BLACK, Color::WHITE, 0);
        let mut r = wide(100, 100, 0);
        r.fill_gradient(Rect::new(0, 0, 100, 100), 0, g).unwrap();
        let at = |r: &Wide, x, y| r.pixel(x, y).unwrap().g;
        // From up (dark), a quarter at the right, half at the bottom, three quarters at the left.
        assert!(at(&r, 52, 5) < 8, "just right of up: {}", at(&r, 52, 5));
        assert!(at(&r, 47, 5) > 247, "just left of up: {}", at(&r, 47, 5));
        assert!(
            at(&r, 95, 50).abs_diff(64) <= 2
                && at(&r, 50, 95).abs_diff(128) <= 2
                && at(&r, 5, 50).abs_diff(191) <= 2
        );
        // Started at the right: up is three quarters round.
        let mut r = wide(100, 100, 0);
        r.fill_gradient(
            Rect::new(0, 0, 100, 100),
            0,
            Gradient::sweep(Color::BLACK, Color::WHITE, 90),
        )
        .unwrap();
        assert!(at(&r, 50, 5).abs_diff(191) <= 3, "{}", at(&r, 50, 5));
        // Moved: the middle moves with the box.
        let mut r = wide(100, 100, 0);
        r.translate(20, 0).unwrap();
        r.fill_gradient(Rect::new(0, 0, 60, 100), 0, g).unwrap();
        // Its middle is at x = 50: straight down from there is half way round.
        assert!(at(&r, 50, 95).abs_diff(128) <= 3, "{}", at(&r, 50, 95));
    }

    #[test]
    fn an_angle_runs_corner_to_corner() {
        // 45 degrees on a box twice as wide as tall: the bottom-left corner is `from`, the top-right `to`.
        let g = Gradient::angle(Color::BLACK, Color::WHITE, 45);
        let mut r = wide(100, 50, 0);
        r.fill_gradient(Rect::new(0, 0, 100, 50), 0, g).unwrap();
        let at = |x, y| r.pixel(x, y).unwrap().g;
        assert!(
            at(0, 49) < 6 && at(99, 0) > 249,
            "{} {}",
            at(0, 49),
            at(99, 0)
        );
        // The middle is half way, and so is every point on the line through it at a right angle.
        assert!(at(50, 25).abs_diff(128) <= 2 && at(40, 15).abs_diff(128) <= 3);
        // Without blending the nearest straight gradient: 45 is nearer up than right? 45 rounds to right.
        let s = Gradient::angle(Color::BLACK, Color::WHITE, 45).straight();
        assert_eq!(s.direction, Direction::Horizontal);
        let s = Gradient::angle(Color::BLACK, Color::WHITE, 300).straight();
        assert_eq!(
            (s.direction, s.from),
            (Direction::Horizontal, Color::WHITE),
            "runs left: ends swapped"
        );
        let s = Gradient::angle(Color::BLACK, Color::WHITE, 0)
            .stop(200, Color::rgb(255, 0, 0))
            .straight();
        assert_eq!(
            (s.direction, s.from, s.middle[0]),
            (
                Direction::Vertical,
                Color::WHITE,
                (800, Color::rgb(255, 0, 0))
            )
        );
        assert_eq!(
            Gradient::sweep(Color::BLACK, Color::WHITE, 9)
                .straight()
                .direction,
            Direction::Radial
        );
    }

    #[test]
    fn sines_and_turns_are_right_all_round() {
        for deg in (0..720).step_by(7) {
            let (s, c) = sin_cos(deg as u16);
            let r = (deg as f32).to_radians();
            assert!(
                (s - r.sin()).abs() < 1e-3 && (c - r.cos()).abs() < 1e-3,
                "{deg}: {s} {c}"
            );
            // `turn` of the direction at that angle from up, clockwise.
            let t = turn(r.sin(), -r.cos());
            let want = (deg % 360) as f32 / 360.0;
            let d = (t - want).abs();
            assert!(d.min(1.0 - d) < 1e-4, "{deg}: {t} for {want}");
        }
        assert_eq!(turn(0.0, 0.0), 0.0);
    }

    /// A renderer whose `draw_elevation` and `draw_shadow` are the defaults (stacked boxes).
    struct Stacked(Wide);
    impl Renderer for Stacked {
        type Error = <Wide as Renderer>::Error;
        fn size(&self) -> fusuma_render::Size {
            self.0.size()
        }
        fn capabilities(&self) -> fusuma_render::Capabilities {
            self.0.capabilities()
        }
        fn clear(&mut self, c: Color) -> Result<(), Self::Error> {
            self.0.clear(c)
        }
        fn fill_rect(&mut self, r: Rect, rad: u32, c: Color) -> Result<(), Self::Error> {
            self.0.fill_rect(r, rad, c)
        }
        fn stroke_rect(&mut self, r: Rect, rad: u32, w: u32, c: Color) -> Result<(), Self::Error> {
            self.0.stroke_rect(r, rad, w, c)
        }
        fn draw_text(&mut self, t: &str, at: Point, s: &TextStyle) -> Result<(), Self::Error> {
            self.0.draw_text(t, at, s)
        }
        fn measure_text(&self, t: &str, s: &TextStyle) -> fusuma_render::Size {
            self.0.measure_text(t, s)
        }
        fn save(&mut self) -> Result<(), Self::Error> {
            self.0.save()
        }
        fn restore(&mut self) -> Result<(), Self::Error> {
            self.0.restore()
        }
        fn clip(&mut self, r: Rect) -> Result<(), Self::Error> {
            self.0.clip(r)
        }
        fn translate(&mut self, x: i32, y: i32) -> Result<(), Self::Error> {
            self.0.translate(x, y)
        }
        fn fill_circle(&mut self, c: Point, r: u32, col: Color) -> Result<(), Self::Error> {
            self.0.fill_circle(c, r, col)
        }
        fn fill_path(&mut self, p: &[PathCmd], c: Color) -> Result<(), Self::Error> {
            self.0.fill_path(p, c)
        }
        fn stroke_path(&mut self, p: &[PathCmd], w: u32, c: Color) -> Result<(), Self::Error> {
            self.0.stroke_path(p, w, c)
        }
        fn draw_image(
            &mut self,
            i: &fusuma_render::Image<'_>,
            at: Point,
        ) -> Result<(), Self::Error> {
            self.0.draw_image(i, at)
        }
        fn clip_path(&mut self, p: &[PathCmd]) -> Result<bool, Self::Error> {
            self.0.clip_path(p)
        }
    }
    impl Probe for Stacked {
        fn pixel(&self, x: i32, y: i32) -> Option<Color> {
            self.0.pixel(x, y)
        }
    }

    #[test]
    fn regression_default_renderer_reports_unsupported_stroke_styles_without_drawing() {
        use fusuma_render::{StrokeCap, StrokeJoin, StrokeStyle};
        let mut r = Stacked(wide(24, 24, 0));
        let path = [
            PathCmd::MoveTo(Point::new(4, 10)),
            PathCmd::LineTo(Point::new(18, 10)),
        ];
        let style = StrokeStyle::new(4);
        for unsupported in [
            style.with_cap(StrokeCap::Butt),
            style.with_join(StrokeJoin::Round),
            style.with_dash(&[3, 2], 0),
        ] {
            assert!(
                !r.stroke_path_styled(&path, &unsupported, Color::WHITE)
                    .unwrap()
            );
            assert_eq!(r.pixel(10, 10).unwrap().a, 0);
        }
        assert!(r.stroke_path_styled(&path, &style, Color::WHITE).unwrap());
        assert_eq!(r.pixel(10, 10).unwrap().a, 255);
    }

    #[test]
    fn on_rgba8_colours_keep_eight_bits_a_channel() {
        // RGB565 loses the low bits; RGBA8 keeps each one.
        let c = Color::rgb(201, 103, 55);
        let mut r = wide(8, 8, 0);
        r.fill_rect(Rect::new(0, 0, 8, 8), 0, c).unwrap();
        assert_eq!(r.pixel(3, 3), Some(c));
        let mut n = backend(8, 8);
        n.fill_rect(Rect::new(0, 0, 8, 8), 0, c).unwrap();
        assert_ne!(n.pixel(3, 3), Some(c));
        // Half of it over black is half of each channel, to the nearest.
        let mut r = wide(8, 8, 0);
        r.clear(Color::BLACK).unwrap();
        r.fill_rect(Rect::new(0, 0, 8, 8), 0, Color::rgba(201, 103, 55, 128))
            .unwrap();
        assert_eq!(r.pixel(3, 3), Some(Color::rgb(101, 52, 28)));
        // A cleared frame is opaque: the window's top byte is 0xff.
        assert!(r.target().pixels().iter().all(|p| p >> 24 == 0xff));
    }

    #[test]
    fn on_rgba8_a_faded_group_and_a_blend_mode_mix_every_channel() {
        let mut r = wide(32, 32, 32 * 32);
        r.clear(Color::rgb(0, 0, 200)).unwrap();
        assert!(r.push_layer(Rect::new(0, 0, 32, 32), 128).unwrap());
        r.fill_rect(Rect::new(0, 0, 16, 16), 0, Color::rgb(200, 0, 0))
            .unwrap();
        r.pop_layer().unwrap();
        assert_eq!(r.pixel(4, 4), Some(Color::rgb(100, 0, 100)));
        assert_eq!(r.pixel(20, 20), Some(Color::rgb(0, 0, 200)), "left alone");
        // Multiply: blue under, a red and blue square over it: only the blue stays.
        let mut r = wide(32, 32, 32 * 32);
        r.clear(Color::rgb(0, 0, 200)).unwrap();
        assert!(
            r.push_layer_blend(Rect::new(0, 0, 32, 32), 255, BlendMode::Multiply)
                .unwrap()
        );
        r.fill_rect(Rect::new(0, 0, 16, 16), 0, Color::rgb(255, 0, 255))
            .unwrap();
        r.pop_layer().unwrap();
        assert_eq!(r.pixel(4, 4), Some(Color::rgb(0, 0, 200)));
    }

    #[test]
    fn regression_blur_reciprocal_matches_division_for_every_sum() {
        let mut seed = 7u32;
        for reach in 1..=BOX_MOST as u32 {
            let window = 2 * reach + 1;
            let reciprocal = blur_reciprocal(window);
            for sum in 0..=255 * window {
                assert_eq!(
                    blur_mean(sum, reach, window, reciprocal, false),
                    (sum + reach) / window,
                    "window {window}, sum {sum}"
                );
            }
            for _ in 0..10_000 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                assert_eq!(
                    blur_mean(seed, 0, window, reciprocal, true),
                    seed / window,
                    "wide window {window}, sum {seed}"
                );
            }
        }
    }

    #[test]
    fn regression_blur_preserves_wide_custom_pixel_channels() {
        #[derive(Clone, Copy, Debug, PartialEq)]
        struct Wide(u32);
        impl embedded_graphics::pixelcolor::PixelColor for Wide {
            type Raw = embedded_graphics::pixelcolor::raw::RawU32;
        }
        impl Pixel for Wide {
            type Stored = u32;
            const BITS: [u32; 4] = [16, 16, 16, 16];
            fn pack_rgb(r: u8, _: u8, _: u8) -> u32 {
                u32::from(r)
            }
            fn unpack(v: u32) -> Color {
                Color::rgb(v as u8, 0, 0)
            }
            fn from_raw(v: u32) -> Self {
                Self(v)
            }
            fn into_raw(self) -> u32 {
                self.0
            }
            fn mix(_: u32, src: u32, _: u8) -> u32 {
                src
            }
            fn parts(v: u32) -> [u32; 4] {
                [v, 0, 0, 0]
            }
            fn join(p: [u32; 4]) -> u32 {
                p[0]
            }
        }
        let mut line = [0u32; 511];
        line[..136].fill(65_535);
        line[136] = 54_012;
        box_blur::<Wide>(&mut line, 0, 1, 511, 255);
        assert_eq!(line[255], 17_547);
    }

    #[test]
    fn on_rgba8_a_blur_averages_every_channel() {
        let mut line: Vec<u32> = (0..9u32)
            .map(|i| Rgba8::rgb(i as u8 * 20, 7, 255 - i as u8).0)
            .collect();
        box_blur::<Rgba8>(&mut line, 0, 1, 9, 1);
        // The middle one is the average of three: red 60 80 100, blue 252 251 250.
        assert_eq!(Rgba8(line[4]).channels(), [80, 7, 251, 255]);
        // The first repeats itself past the end: (0 + 0 + 20) / 3, to the nearest.
        assert_eq!(Rgba8(line[0]).channels(), [7, 7, 255, 255]);
    }

    type Layered = Embedded<Frame<Vec<u16>>, Vec<u16>>;

    fn layered(w: u16, h: u16, room: usize) -> Layered {
        let frame = Frame::new(w, h, vec![0u16; usize::from(w) * usize::from(h)]).unwrap();
        Embedded::with_layers(frame, vec![0u16; room])
    }

    /// The same line blurred the slow way: every pixel the average of its window, the ends repeated.
    fn slow_blur(line: &[u16], reach: usize) -> Vec<u16> {
        let n = line.len() as isize;
        let at = |i: isize| line[i.clamp(0, n - 1) as usize];
        let window = 2 * reach as u32 + 1;
        (0..n)
            .map(|i| {
                let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                for j in i - reach as isize..=i + reach as isize {
                    let c = at(j);
                    (r, g, b) = (
                        r + u32::from(c >> 11),
                        g + u32::from((c >> 5) & 63),
                        b + u32::from(c & 31),
                    );
                }
                let h = window / 2;
                ((((r + h) / window) << 11) | (((g + h) / window) << 5) | ((b + h) / window)) as u16
            })
            .collect()
    }

    #[test]
    fn the_running_blur_is_the_slow_blur_along_rows_and_down_columns() {
        let mut seed = 12345u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as u16
        };
        for n in [2usize, 3, 5, 9, 17, 40] {
            for reach in 1..=fusuma_render::BLUR_REACH as usize {
                let line: Vec<u16> = (0..n).map(|_| next()).collect();
                let mut a = line.clone();
                box_blur::<Rgb565>(&mut a, 0, 1, n, reach);
                assert_eq!(a, slow_blur(&line, reach), "row of {n}, reach {reach}");
                // The same line as a column of a picture three wide, the others left alone.
                let mut grid: Vec<u16> = (0..n * 3)
                    .map(|i| if i % 3 == 1 { line[i / 3] } else { 7 })
                    .collect();
                box_blur::<Rgb565>(&mut grid, 1, 3, n, reach);
                let column: Vec<u16> = grid.iter().skip(1).step_by(3).copied().collect();
                assert_eq!(
                    column,
                    slow_blur(&line, reach),
                    "column of {n}, reach {reach}"
                );
                assert!(grid.iter().enumerate().all(|(i, &c)| i % 3 == 1 || c == 7));
            }
        }
        // A line of one, and no reach, are as they were.
        let mut one = [1234u16];
        box_blur::<Rgb565>(&mut one, 0, 1, 1, 4);
        assert_eq!(one, [1234]);
        let mut two = [1u16, 9999];
        box_blur::<Rgb565>(&mut two, 0, 1, 2, 0);
        assert_eq!(two, [1, 9999]);
    }

    #[test]
    fn a_blur_without_room_or_a_way_to_read_is_refused_and_changes_nothing() {
        let paint = |r: &mut dyn DynBlur| r.paint();
        let picture = |b: &Backend| -> Vec<Option<Color>> {
            (0..30)
                .flat_map(|y| (0..30).map(move |x| (x, y)))
                .map(|(x, y)| b.pixel(x, y))
                .collect()
        };
        // No store at all.
        let mut plain = backend(40, 40);
        paint(&mut plain);
        let before = picture(&plain);
        assert!(!plain.blur_backdrop(Rect::new(2, 2, 20, 20), 0, 4).unwrap());
        assert_eq!(picture(&plain), before);
        // A store a pixel too small for the area, and one that is just enough.
        let mut small = layered(40, 40, 20 * 20 - 1);
        paint(&mut small);
        let before: Vec<_> = (0..900).map(|i| small.pixel(i % 30, i / 30)).collect();
        assert!(!small.blur_backdrop(Rect::new(2, 2, 20, 20), 0, 4).unwrap());
        assert_eq!(
            (0..900)
                .map(|i| small.pixel(i % 30, i / 30))
                .collect::<Vec<_>>(),
            before
        );
        let mut enough = layered(40, 40, 20 * 20);
        paint(&mut enough);
        assert!(enough.blur_backdrop(Rect::new(2, 2, 20, 20), 0, 4).unwrap());
        assert_ne!(
            (0..900)
                .map(|i| enough.pixel(i % 30, i / 30))
                .collect::<Vec<_>>(),
            before
        );
        // Nothing to blur is done at once; the room that was used is free again (two in a row fit).
        assert!(enough.blur_backdrop(Rect::new(2, 2, 20, 20), 0, 0).unwrap());
        assert!(enough.blur_backdrop(Rect::new(2, 2, 20, 20), 0, 4).unwrap());
        assert!(enough.blur_backdrop(Rect::new(2, 2, 0, 20), 0, 4).unwrap());
        // Outside the clip nothing is touched; moved and clipped, the blur follows.
        let mut clipped = layered(40, 40, 20 * 20);
        paint(&mut clipped);
        let before: Vec<_> = (0..900).map(|i| clipped.pixel(i % 30, i / 30)).collect();
        clipped.save().unwrap();
        clipped.clip(Rect::new(0, 0, 20, 20)).unwrap();
        clipped.translate(5, 5).unwrap();
        assert!(
            clipped
                .blur_backdrop(Rect::new(0, 0, 20, 20), 0, 4)
                .unwrap()
        );
        clipped.restore().unwrap();
        let after: Vec<_> = (0..900).map(|i| clipped.pixel(i % 30, i / 30)).collect();
        for i in 0..900 {
            let (x, y) = (i % 30, i / 30);
            if x >= 20 || y >= 20 || x < 5 || y < 5 {
                assert_eq!(after[i as usize], before[i as usize], "outside at {x}, {y}");
            }
        }
        assert_ne!(after, before);
    }

    #[test]
    fn a_blur_goes_both_ways_as_far_as_asked_keeps_to_the_corners_and_shares_the_room() {
        let (red, blue) = (Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
        // A horizontal edge is softened too (the pass down the columns).
        let mut r = layered(40, 40, 40 * 40);
        r.fill_rect(Rect::new(0, 0, 40, 20), 0, red).unwrap();
        r.fill_rect(Rect::new(0, 20, 40, 20), 0, blue).unwrap();
        assert!(r.blur_backdrop(Rect::new(0, 0, 40, 40), 0, 4).unwrap());
        let (up, down) = (r.pixel(20, 18).unwrap(), r.pixel(20, 21).unwrap());
        assert!(
            up.r > 60 && up.b > 60 && down.r > 60 && down.b > 60,
            "{up:?} {down:?}"
        );
        // A bigger blur reaches further: how many pixels of a column are neither of the two colours.
        let soft = |blur: u32| {
            let mut r = layered(40, 40, 40 * 40);
            r.fill_rect(Rect::new(0, 0, 40, 20), 0, red).unwrap();
            r.fill_rect(Rect::new(0, 20, 40, 20), 0, blue).unwrap();
            assert!(r.blur_backdrop(Rect::new(0, 0, 40, 40), 0, blur).unwrap());
            (0..40)
                .filter(|&y| r.pixel(20, y).unwrap().r.min(r.pixel(20, y).unwrap().b) > 8)
                .count()
        };
        assert!(soft(8) > soft(2), "{} {}", soft(8), soft(2));
        assert!(
            soft(30) > soft(8),
            "a bigger blur is the same window again: {} {}",
            soft(30),
            soft(8)
        );
        // The corner of a rounded box stays what it was, where a square one would have blurred it.
        let stripe = |radius: u32| {
            let mut r = layered(60, 60, 40 * 40);
            r.fill_rect(Rect::new(0, 0, 60, 60), 0, blue).unwrap();
            r.fill_rect(Rect::new(8, 0, 6, 60), 0, red).unwrap();
            assert!(
                r.blur_backdrop(Rect::new(10, 10, 40, 40), radius, 5)
                    .unwrap()
            );
            r.pixel(10, 10).unwrap()
        };
        assert_eq!(stripe(16), red);
        assert_ne!(stripe(0), red);
        // Layers that are open keep their room: the blur has the rest, no more.
        let mut shared = layered(40, 40, 20 * 20 + 10 * 10 - 1);
        assert!(shared.push_layer(Rect::new(0, 0, 10, 10), 128).unwrap());
        assert!(!shared.blur_backdrop(Rect::new(2, 2, 20, 20), 0, 4).unwrap());
        let mut shared = layered(40, 40, 20 * 20 + 10 * 10);
        assert!(shared.push_layer(Rect::new(0, 0, 10, 10), 128).unwrap());
        assert!(shared.blur_backdrop(Rect::new(2, 2, 20, 20), 0, 4).unwrap());
        shared.pop_layer().unwrap();
    }

    trait DynBlur {
        fn paint(&mut self);
    }
    impl<R: Renderer> DynBlur for R {
        fn paint(&mut self) {
            self.fill_rect(Rect::new(0, 0, 15, 40), 0, Color::rgb(255, 0, 0))
                .unwrap();
            self.fill_rect(Rect::new(15, 0, 25, 40), 0, Color::rgb(0, 0, 255))
                .unwrap();
        }
    }

    #[test]
    fn with_room_for_layers_it_passes_the_suite_and_fades_a_group_as_one() {
        fusuma_render::conformance::run_all(|| layered(64, 64, 64 * 64));
        let mut r = layered(64, 64, 40 * 40);
        assert!(r.capabilities().layers && !backend(64, 64).capabilities().layers);
        r.clear(Color::WHITE).unwrap();
        assert!(r.push_layer(Rect::new(8, 8, 40, 40), 128).unwrap());
        r.fill_rect(Rect::new(10, 10, 20, 20), 0, Color::rgb(255, 0, 0))
            .unwrap();
        r.fill_rect(Rect::new(20, 20, 20, 20), 0, Color::rgb(255, 0, 0))
            .unwrap();
        r.pop_layer().unwrap();
        assert_eq!(
            r.pixel(12, 12),
            r.pixel(25, 25),
            "the overlap is as one box"
        );
        assert_ne!(r.pixel(12, 12), Some(Color::rgb(255, 0, 0)));
    }

    #[test]
    fn a_layer_with_no_room_is_drawn_as_it_is_and_the_room_comes_back() {
        let red = Color::rgb(255, 0, 0);
        let mut r = layered(64, 64, 30 * 30);
        r.clear(Color::WHITE).unwrap();
        // Too big for the store: not faded, and said so.
        assert!(!r.push_layer(Rect::new(0, 0, 40, 40), 128).unwrap());
        r.fill_rect(Rect::new(0, 0, 10, 10), 0, red).unwrap();
        r.pop_layer().unwrap();
        assert_eq!(r.pixel(5, 5), Some(red));
        // One that fits, twice in a row: the store is given back when a layer ends.
        for _ in 0..2 {
            assert!(r.push_layer(Rect::new(20, 20, 30, 30), 100).unwrap());
            // Nested, with what is left of the room: none, so the inner one is not faded.
            assert!(!r.push_layer(Rect::new(20, 20, 5, 5), 100).unwrap());
            r.pop_layer().unwrap();
            r.pop_layer().unwrap();
        }
        // The clip cuts what a layer has to keep, so a big group in a small clip fits.
        r.save().unwrap();
        r.clip(Rect::new(0, 0, 20, 20)).unwrap();
        assert!(r.push_layer(Rect::new(0, 0, 64, 64), 100).unwrap());
        r.pop_layer().unwrap();
        r.restore().unwrap();
        // Deeper than the stack, and a pop with nothing open.
        for _ in 0..LAYER_DEPTH {
            r.push_layer(Rect::new(0, 0, 2, 2), 9).unwrap();
        }
        assert_eq!(
            r.push_layer(Rect::new(0, 0, 2, 2), 9),
            Err(Error::StackFull)
        );
        for _ in 0..LAYER_DEPTH {
            r.pop_layer().unwrap();
        }
        assert_eq!(r.pop_layer(), Err(Error::StackEmpty));
        // Outside the surface, and no area at all: nothing to keep, nothing breaks.
        assert!(!r.push_layer(Rect::new(500, 500, 10, 10), 9).unwrap());
        r.pop_layer().unwrap();
        assert!(
            !r.push_layer(Rect::new(i32::MAX, i32::MIN, u32::MAX, u32::MAX), 9)
                .unwrap()
        );
        r.pop_layer().unwrap();
    }

    #[test]
    fn a_gradient_has_a_colour_for_every_row_and_smooth_corners() {
        // 400 rows: more than the 256 strips of the default, so two rows next to each other still differ somewhere.
        let mut r = backend(64, 420);
        let g = Gradient::vertical(Color::rgb(0, 0, 0), Color::rgb(255, 255, 255));
        r.fill_gradient(Rect::new(2, 10, 60, 400), 16, g).unwrap();
        let rows: Vec<u8> = (10..410).map(|y| r.pixel(32, y).unwrap().g).collect();
        assert!(
            rows.windows(2).all(|w| w[0] <= w[1]),
            "it only gets lighter"
        );
        // Green has 64 levels in RGB565: every one of them is there, in runs of about six rows.
        let levels = rows.windows(2).filter(|w| w[0] != w[1]).count();
        assert_eq!(levels, 63);
        // The corner is cut smoothly: a pixel on the curve is between the ground and the colour.
        let mut r = backend(64, 64);
        let red = Color::rgb(255, 0, 0);
        r.fill_gradient(Rect::new(8, 8, 48, 48), 16, Gradient::vertical(red, red))
            .unwrap();
        let edge = (8..24)
            .map(|x| r.pixel(x, 12).unwrap().r)
            .filter(|&v| v > 20 && v < 235)
            .count();
        assert!(edge >= 1, "a partly covered pixel on the corner");
        assert_eq!(r.pixel(8, 8).unwrap().r, 0);
        // Across, with alpha at one end: it fades into what is under it.
        let mut r = backend(64, 64);
        r.clear(Color::WHITE).unwrap();
        let fade = Gradient::horizontal(Color::rgba(0, 0, 0, 255), Color::rgba(0, 0, 0, 0));
        r.fill_gradient(Rect::new(0, 0, 64, 64), 0, fade).unwrap();
        assert!(r.pixel(0, 30).unwrap().r < 10 && r.pixel(63, 30).unwrap().r > 245);
        let mid = r.pixel(32, 30).unwrap().r;
        assert!((110..146).contains(&mid), "{mid}");
    }

    #[test]
    fn a_shadow_fades_in_small_steps_and_is_drawn_once() {
        let mut r = backend(120, 120);
        r.clear(Color::WHITE).unwrap();
        r.draw_shadow(Rect::new(40, 40, 40, 40), 8, Shadow::drop(32, 0, 255))
            .unwrap();
        // From the middle out to the right: darker to lighter, never a jump (a stack of boxes steps by a twelfth).
        let line: Vec<u8> = (60..110).map(|x| r.pixel(x, 60).unwrap().g).collect();
        assert!(line.windows(2).all(|w| w[0] <= w[1]), "{line:?}");
        assert!(line.windows(2).all(|w| w[1] - w[0] <= 16), "{line:?}");
        // A box hardly wider than its blur is not quite black even in the middle, as a blurred box is not.
        assert!(line[0] < 16 && line[49] == 255, "{line:?}");
        // It fades out within the blur past the box (80 + 32), what the toolkit redraws.
        assert!(r.pixel(96, 60).unwrap().g < 255);
        assert!((112..120).all(|x| r.pixel(x, 60).unwrap().g == 255));
        // Found by the fuzzer: a shadow all of which is beside the clip (its columns came out the wrong way round).
        let mut r = backend(48, 40);
        for x in [i32::MAX - 400, i32::MIN + 400, 900, -900] {
            r.draw_shadow(Rect::new(x, 10, 20, 20), 4, Shadow::drop(8, 0, 255))
                .unwrap();
            r.draw_shadow(Rect::new(10, x, 20, 20), 4, Shadow::drop(8, 0, 255))
                .unwrap();
        }
        assert!((0..48).all(|x| r.pixel(x, 20) == Some(Color::rgb(0, 0, 0))));
        // Translated and clipped like everything else.
        let mut r = backend(120, 120);
        r.clear(Color::WHITE).unwrap();
        r.translate(30, 30).unwrap();
        r.clip(Rect::new(0, 0, 30, 60)).unwrap();
        r.draw_shadow(Rect::new(10, 10, 40, 40), 8, Shadow::drop(8, 0, 255))
            .unwrap();
        assert!(
            r.pixel(55, 60).unwrap().g < 8,
            "inside the clip, under the box"
        );
        assert_eq!(r.pixel(65, 60).unwrap().g, 255, "outside the clip");
    }

    /// A target that cannot read its pixels: drawn one bit a pixel, and the renderer says so.
    struct Opaque(Frame<Vec<u16>>);
    impl embedded_graphics::geometry::OriginDimensions for Opaque {
        fn size(&self) -> embedded_graphics::geometry::Size {
            self.0.size()
        }
    }
    impl DrawTarget for Opaque {
        type Color = Rgb565;
        type Error = core::convert::Infallible;
        fn draw_iter<I: IntoIterator<Item = embedded_graphics::Pixel<Rgb565>>>(
            &mut self,
            p: I,
        ) -> Result<(), Self::Error> {
            self.0.draw_iter(p)
        }
    }
    impl Blend for Opaque {}

    #[test]
    fn capabilities_are_honest() {
        let c = backend(8, 8).capabilities();
        assert!(c.alpha && c.antialiasing, "a frame blends");
        let mut opaque = Embedded::new(Opaque(Frame::new(40, 40, vec![0u16; 1600]).unwrap()));
        let c = opaque.capabilities();
        assert!(!c.alpha && !c.antialiasing, "a target that cannot blend");
        // It still draws the shapes, the pixels at least half covered.
        opaque
            .fill_circle(Point::new(20, 20), 12, Color::WHITE)
            .unwrap();
        opaque
            .fill_rect(Rect::new(0, 0, 10, 10), 0, Color::rgba(255, 255, 255, 100))
            .unwrap();
        let px = opaque.target().0.pixels();
        assert!(px.iter().all(|&p| p == 0 || p == 0xffff), "one bit a pixel");
        let lit = px.iter().filter(|&&p| p == 0xffff).count();
        let disc = core::f64::consts::PI * 12.5 * 12.5;
        assert!(
            (lit as f64 - disc).abs() < 0.08 * disc,
            "{lit} pixels for a disc of {disc:.0}"
        );
        assert_eq!(px[0], 0, "a fill under half opacity is left out");
    }

    /// Anti-aliased shapes against Vello drawing the same: the same ink, in the same place.
    #[test]
    fn smooth_shapes_look_like_vellos() {
        let paint = |r: &mut dyn DynShapes| {
            r.wipe(Color::BLACK);
            r.circle(Point::new(30, 30), 20);
            r.circle(Point::new(75, 22), 5);
            r.rect(Rect::new(100, 8, 70, 40), 12);
            r.ring(Rect::new(8, 60, 90, 36), 14, 2);
            r.ring(Rect::new(110, 60, 60, 36), 18, 4);
        };
        let (w, h) = (180u32, 100u32);
        let mut a = backend(w as u16, h as u16);
        let mut v = vello_oracle::new(w, h).unwrap();
        paint(&mut a);
        paint(&mut v);
        let grey = |r: &dyn Probe| -> Vec<i64> {
            (0..h as i32)
                .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
                .map(|(x, y)| r.pixel(x, y).map_or(0, |c| i64::from(c.g)))
                .collect()
        };
        let (pa, pv) = (grey(&a), grey(&v));
        let (ia, iv): (i64, i64) = (pa.iter().sum(), pv.iter().sum());
        let diff: i64 = pa.iter().zip(&pv).map(|(x, y)| (x - y).abs()).sum();
        let soft = pa.iter().filter(|&&g| g > 20 && g < 235).count();
        std::println!(
            "ink {ia} vs {iv}, difference {:.2}% of the ink, {soft} soft pixels",
            diff as f64 * 100.0 / iv as f64
        );
        assert!((ia - iv).abs() * 100 < iv, "ink within 1%: {ia} vs {iv}");
        assert!(diff * 100 < iv * 3, "pixels within 3% of the ink: {diff}");
        assert!(soft > 200, "{soft} soft edge pixels");
    }

    /// Draws `paint` with sumie and with Vello and returns (ink ours, ink Vello's, pixel difference, soft
    /// pixels), the ink being the green channel summed.
    fn compare(w: u32, h: u32, paint: impl Fn(&mut dyn DynPaths)) -> (i64, i64, i64, usize) {
        let mut a = backend(w as u16, h as u16);
        let mut v = vello_oracle::new(w, h).unwrap();
        paint(&mut a);
        paint(&mut v);
        let grey = |r: &dyn Probe| -> Vec<i64> {
            (0..h as i32)
                .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
                .map(|(x, y)| r.pixel(x, y).map_or(0, |c| i64::from(c.g)))
                .collect()
        };
        let (pa, pv) = (grey(&a), grey(&v));
        let diff = pa.iter().zip(&pv).map(|(x, y)| (x - y).abs()).sum();
        let soft = pa.iter().filter(|&&g| g > 20 && g < 235).count();
        (pa.iter().sum(), pv.iter().sum(), diff, soft)
    }

    /// Paths on either renderer.
    trait DynPaths {
        fn wipe(&mut self);
        fn fill(&mut self, path: &[PathCmd]);
        fn stroke(&mut self, path: &[PathCmd], width: u32);
    }
    impl<R: Renderer> DynPaths for R {
        fn wipe(&mut self) {
            Renderer::clear(self, Color::BLACK).unwrap();
        }
        fn fill(&mut self, path: &[PathCmd]) {
            self.fill_path(path, Color::WHITE).unwrap();
        }
        fn stroke(&mut self, path: &[PathCmd], width: u32) {
            self.stroke_path(path, width, Color::WHITE).unwrap();
        }
    }

    fn poly(pts: &[(i32, i32)], close: bool) -> Vec<PathCmd> {
        let mut v: Vec<PathCmd> = pts
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                let p = Point::new(x, y);
                if i == 0 {
                    PathCmd::MoveTo(p)
                } else {
                    PathCmd::LineTo(p)
                }
            })
            .collect();
        if close {
            v.push(PathCmd::Close);
        }
        v
    }

    fn assert_like_vello(name: &str, got: (i64, i64, i64, usize), ink_pct: i64, diff_pct: i64) {
        let (ia, iv, diff, soft) = got;
        std::println!(
            "{name}: ink {ia} vs {iv}, difference {:.2}% of the ink, {soft} soft pixels",
            diff as f64 * 100.0 / iv as f64
        );
        assert!(
            (ia - iv).abs() * 100 <= iv * ink_pct,
            "{name}: ink {ia} vs {iv}"
        );
        assert!(
            diff * 100 <= iv * diff_pct,
            "{name}: pixels differ by {diff} of {iv}"
        );
        assert!(soft > 0, "{name}: no soft edge pixels");
    }

    #[test]
    fn strokes_along_paths_look_like_vellos() {
        // The checkbox tick, a chevron, a slanted line and a closed triangle, flat and curved.
        let tick = poly(&[(6, 18), (12, 25), (26, 8)], false);
        let chevron = poly(&[(6, 6), (18, 20), (6, 34)], false);
        let slant = poly(&[(4, 4), (60, 30)], false);
        let tri = poly(&[(10, 10), (50, 14), (30, 44)], true);
        // A curve is held to the true stroke, which Vello's flattening (to 1/4 px) is further from than sumie's:
        // `tests/vello_oracle.rs`, `curved_strokes_are_nearer_the_truth_than_vellos`.
        for (name, path, width) in [
            ("tick", &tick[..], 2),
            ("fat tick", &tick[..], 4),
            ("chevron", &chevron[..], 3),
            ("wide chevron", &chevron[..], 9),
            ("slant", &slant[..], 5),
            ("triangle", &tri[..], 2),
        ] {
            let got = compare(80, 60, |r| {
                r.wipe();
                r.stroke(path, width);
            });
            assert_like_vello(name, got, 4, 8);
        }
    }

    /// A white fill through a rounded clip of 10 and then the same on Vello CPU: the ink and the soft pixels agree.
    #[test]
    fn a_rounded_clip_is_smooth_and_like_vellos() {
        let paint = |r: &mut dyn DynRound| r.round_fill(Rect::new(5, 5, 50, 36), 12);
        let (w, h) = (60u32, 46u32);
        let mut a = backend(w as u16, h as u16);
        let mut v = vello_oracle::new(w, h).unwrap();
        paint(&mut a);
        paint(&mut v);
        let grey = |r: &dyn Probe| -> Vec<i64> {
            (0..h as i32)
                .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
                .map(|(x, y)| r.pixel(x, y).map_or(0, |c| i64::from(c.g)))
                .collect()
        };
        let (pa, pv) = (grey(&a), grey(&v));
        let (ia, iv): (i64, i64) = (pa.iter().sum(), pv.iter().sum());
        let diff: i64 = pa.iter().zip(&pv).map(|(x, y)| (x - y).abs()).sum();
        let soft = pa.iter().filter(|&&g| g > 20 && g < 235).count();
        // The same corners as a rounded box drawn with them (which is the shape the renderer draws everywhere), and Vello's
        // within what its smooth fills differ by.
        let mut plain = backend(w as u16, h as u16);
        plain
            .fill_rect(Rect::new(5, 5, 50, 36), 12, Color::WHITE)
            .unwrap();
        let same = grey(&plain);
        let off: i64 = pa.iter().zip(&same).map(|(x, y)| (x - y).abs()).sum();
        assert!(off * 100 < iv, "the clip and the box differ by {off}");
        assert!((ia - iv).abs() * 100 < iv * 3, "ink {ia} vs {iv}");
        assert!(diff * 100 < iv * 4, "pixels differ by {diff} of {iv}");
        assert!(soft > 15, "{soft} soft pixels on the corners");
    }

    #[test]
    fn the_nine_bit_square_root_is_the_floor_of_the_root() {
        for n in 0..=65025u32 {
            let want = (0..=255u32).rev().find(|r| r * r <= n).unwrap();
            assert_eq!(u32::from(isqrt9(n)), want, "{n}");
        }
    }

    /// The one-pass radial gradient and the discs a backend without blending draws look alike, with a translucent end and a
    /// rounded corner (the discs are drawn on a fresh picture each, and only the opaque one is compared exactly at the ends).
    #[test]
    fn a_shader_is_one_pass_and_like_its_runs() {
        use fusuma_render::shader::paint_runs;
        // Noisy, with alpha in places, and 300 wide: more than two chunks of 128 pixels.
        let noise = |x: u32, y: u32, f: &ShaderCx| {
            let h = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503) ^ f.time_ms;
            Color::rgba(
                (h >> 3) as u8,
                (h >> 11) as u8,
                (h >> 19) as u8,
                if h & 7 == 0 { 100 } else { 255 },
            )
        };
        let u = Uniforms::at(77);
        for (rect, radius) in [
            (Rect::new(3, 2, 300, 20), 0),
            (Rect::new(-20, -5, 330, 40), 12),
            (Rect::new(1, 1, 1, 1), 0),
            (Rect::new(0, 0, 127, 30), 5),
            (Rect::new(0, 0, 129, 30), 5),
        ] {
            let mut one = backend(320, 40);
            one.fill_rect(Rect::new(0, 0, 320, 40), 0, Color::rgb(10, 80, 160))
                .unwrap();
            let mut runs = backend(320, 40);
            runs.fill_rect(Rect::new(0, 0, 320, 40), 0, Color::rgb(10, 80, 160))
                .unwrap();
            one.draw_shader(rect, radius, &noise, u).unwrap();
            runs.save().unwrap();
            runs.clip_rounded(rect, radius).unwrap();
            paint_runs(rect, &noise, &u, |s, c| runs.fill_rect(s, 0, c)).unwrap();
            runs.restore().unwrap();
            let mut off = 0u64;
            for y in 0..40 {
                for x in 0..320 {
                    let (a, b) = (one.pixel(x, y).unwrap(), runs.pixel(x, y).unwrap());
                    off += u64::from(a.r.abs_diff(b.r))
                        + u64::from(a.g.abs_diff(b.g))
                        + u64::from(a.b.abs_diff(b.b));
                }
            }
            assert!(
                off < 320 * 40 * 3 * 2,
                "{rect:?} r{radius}: differ by {off}"
            );
        }
        // No allocation and no limit: a box of two million pixels each way still draws what the screen shows, and quickly.
        let green = |_: u32, _: u32, _: &ShaderCx| Color::rgb(0, 255, 0);
        let mut huge = backend(80, 60);
        huge.draw_shader(
            Rect::new(-(1 << 20), -(1 << 20), 1 << 21, 1 << 21),
            0,
            &green,
            Uniforms::default(),
        )
        .unwrap();
        assert_eq!(huge.pixel(40, 30).unwrap(), Color::rgb(0, 255, 0));
        // The shader sees the place counted from the box's corner, even where the box begins off the screen.
        let place = |x: u32, y: u32, _: &ShaderCx| Color::rgb((x % 256) as u8, (y % 256) as u8, 0);
        let mut off = backend(80, 60);
        off.draw_shader(
            Rect::new(-10, -20, 200, 200),
            0,
            &place,
            Uniforms::default(),
        )
        .unwrap();
        let c = off.pixel(0, 0).unwrap();
        assert!(c.r.abs_diff(10) < 9 && c.g.abs_diff(20) < 9, "{c:?}");
        // A box with no room on the screen.
        let mut none = backend(80, 60);
        none.draw_shader(Rect::new(100, 100, 30, 30), 3, &green, Uniforms::default())
            .unwrap();
        none.draw_shader(Rect::new(10, 10, 0, 30), 3, &green, Uniforms::default())
            .unwrap();
        assert_eq!(none.pixel(10, 10).unwrap(), Color::BLACK);
        // The default stops at a limit: a box over the area is not walked pixel by pixel.
        let mut walked = 0u64;
        paint_runs(
            Rect::new(0, 0, 2500, 2500),
            &|_: u32, _: u32, _: &ShaderCx| Color::WHITE,
            &u,
            |_, _| {
                walked += 1;
                Ok::<(), ()>(())
            },
        )
        .unwrap();
        assert_eq!(walked, 0);
    }

    #[test]
    fn regression_radial_matches_scalar_pixels_for_odd_clipped_translucent_gradient() {
        fn compare<R: Renderer + fusuma_render::Probe>(mut actual: R, mut reference: R, rect: Rect)
        where
            R::Error: core::fmt::Debug,
        {
            let g = Gradient::radial(Color::rgba(250, 120, 20, 200), Color::rgba(10, 30, 200, 30))
                .stop(470, Color::rgba(30, 220, 100, 120));
            for r in [&mut actual, &mut reference] {
                r.clear(Color::rgb(20, 40, 60)).unwrap();
                r.clip_rounded(Rect::new(1, 1, 175, 38), 7).unwrap();
            }
            actual.fill_gradient(rect, 0, g).unwrap();
            let (w, h) = (u64::from(rect.w), u64::from(rect.h));
            let inv = ((255u64 * 255) << 32) / (w * w + h * h).max(1);
            let (mx, my) = (
                i64::from(rect.x) * 2 + w as i64,
                i64::from(rect.y) * 2 + h as i64,
            );
            for y in 0i32..40 {
                for x in 0i32..180 {
                    if x < rect.x
                        || y < rect.y
                        || i64::from(x) >= i64::from(rect.x) + w as i64
                        || i64::from(y) >= i64::from(rect.y) + h as i64
                    {
                        continue;
                    }
                    let dx = (i64::from(x) * 2 + 1 - mx).unsigned_abs();
                    let dy = (i64::from(y) * 2 + 1 - my).unsigned_abs();
                    let q = (((dx * dx + dy * dy) * inv) >> 32).min(65025);
                    let k = u32::from(isqrt9(q as u32));
                    reference
                        .fill_rect(Rect::new(x, y, 1, 1), 0, g.at(k, 256))
                        .unwrap();
                }
            }
            for y in 0..40 {
                for x in 0..180 {
                    assert_eq!(
                        actual.pixel(x, y),
                        reference.pixel(x, y),
                        "{rect:?}: {x},{y}"
                    );
                }
            }
        }
        for rect in [
            Rect::new(-3, 5, 37, 23),
            Rect::new(5, 5, 1, 1),
            Rect::new(2, -2, 32, 28),
            Rect::new(2, 3, 33, 1),
            Rect::new(-4, 5, 171, 23),
        ] {
            compare(backend(180, 40), backend(180, 40), rect);
            compare(wide(180, 40, 0), wide(180, 40, 0), rect);
        }
    }

    #[test]
    fn a_radial_gradient_is_one_pass_and_like_its_discs() {
        let g = Gradient::radial(Color::rgb(250, 120, 20), Color::rgb(10, 30, 200));
        let rect = Rect::new(4, 4, 70, 50);
        let mut one = backend(80, 60);
        one.fill_gradient(rect, 10, g).unwrap();
        let mut discs = backend(80, 60);
        effects::rings(&mut discs, rect, 10, &g).unwrap();
        let mut off = 0i64;
        for y in 0..60 {
            for x in 0..80 {
                let (a, b) = (one.pixel(x, y).unwrap(), discs.pixel(x, y).unwrap());
                off += i64::from(a.r.abs_diff(b.r))
                    + i64::from(a.g.abs_diff(b.g))
                    + i64::from(a.b.abs_diff(b.b));
            }
        }
        assert!(
            off < 80 * 60 * 3 * 3,
            "the two differ by {off} over the picture"
        );
        // Fading to nothing at the corners: the corner shows what is under it, the middle does not.
        let mut fade = backend(80, 60);
        fade.clear(Color::WHITE).unwrap();
        fade.fill_gradient(
            rect,
            0,
            Gradient::radial(Color::BLACK, Color::rgba(0, 0, 0, 0)),
        )
        .unwrap();
        let (mid, edge) = (fade.pixel(39, 29).unwrap(), fade.pixel(5, 5).unwrap());
        assert!(mid.r < 40, "dark in the middle: {mid:?}");
        assert!(edge.r > 230, "the corner shows the page: {edge:?}");
        // Round about the middle: an even box has the same colours either side of it.
        let mut sym = backend(80, 60);
        sym.fill_gradient(Rect::new(10, 10, 40, 30), 0, g).unwrap();
        for (x, y) in [(12, 12), (20, 15), (35, 30), (10, 25)] {
            assert_eq!(sym.pixel(x, y), sym.pixel(59 - x, 49 - y), "{x}, {y}");
        }
        // A box too big for the one pass is drawn in discs, and still has its colours where the screen is.
        let mut huge = backend(80, 60);
        huge.fill_gradient(Rect::new(-(1 << 20), -(1 << 20), 1 << 21, 1 << 21), 0, g)
            .unwrap();
        assert_ne!(huge.pixel(40, 30).unwrap(), Color::BLACK);
        // Behind a rounded clip nothing leaks out of it.
        let mut clipped = backend(80, 60);
        clipped.clip_rounded(Rect::new(10, 10, 20, 20), 10).unwrap();
        clipped.fill_gradient(rect, 0, g).unwrap();
        assert_eq!(clipped.pixel(10, 10).unwrap(), Color::BLACK);
        assert_eq!(clipped.pixel(40, 40).unwrap(), Color::BLACK);
        assert_ne!(clipped.pixel(20, 20).unwrap(), Color::BLACK);
    }

    trait DynRound {
        fn round_fill(&mut self, rect: Rect, radius: u32);
    }
    impl<R: Renderer> DynRound for R {
        fn round_fill(&mut self, rect: Rect, radius: u32) {
            self.clip_rounded(rect, radius).unwrap();
            self.fill_rect(Rect::new(0, 0, 200, 200), 0, Color::WHITE)
                .unwrap();
        }
    }

    #[test]
    fn a_translucent_fill_through_a_rounded_clip_is_translucent_everywhere() {
        let mut b = backend(40, 40);
        b.clip_rounded(Rect::new(0, 0, 40, 40), 16).unwrap();
        b.fill_rect(Rect::new(0, 0, 40, 40), 0, Color::rgba(255, 255, 255, 128))
            .unwrap();
        let g = |x, y| b.pixel(x, y).map_or(0, |c| i32::from(c.g));
        assert!((g(20, 20) - 128).abs() < 6, "the middle {}", g(20, 20));
        assert!((g(20, 0) - 128).abs() < 6, "the straight edge {}", g(20, 0));
        let soft = (0..40).filter(|&i| g(i, 3) > 0 && g(i, 3) < 120).count();
        assert!(soft > 0, "the corner fades below the fill");
    }

    #[test]
    fn a_picture_through_a_rounded_clip_on_a_target_that_cannot_blend() {
        let mut r = Embedded::new(Opaque(Frame::new(40, 40, vec![0u16; 1600]).unwrap()));
        r.clip_rounded(Rect::new(0, 0, 40, 40), 16).unwrap();
        let px = vec![255u8; 40 * 40 * 4];
        r.draw_image(&Image::new(40, 40, &px).unwrap(), Point::new(0, 0))
            .unwrap();
        let px = r.target().0.pixels();
        assert_eq!(px[0], 0, "the corner is cut");
        assert_eq!(px[20 * 40 + 20], 0xffff, "the middle is there");
    }

    #[test]
    fn rounded_clips_hold_two_deep_and_come_back_with_restore() {
        let mut b = backend(40, 40);
        b.save().unwrap();
        b.clip_rounded(Rect::new(0, 0, 40, 40), 20).unwrap();
        b.clip_rounded(Rect::new(0, 0, 40, 40), 10).unwrap();
        // A third is the rectangle, so the corner of the second still decides.
        b.clip_rounded(Rect::new(0, 0, 40, 40), 5).unwrap();
        b.fill_rect(Rect::new(0, 0, 40, 40), 0, Color::WHITE)
            .unwrap();
        assert!(
            b.pixel(3, 3).is_some_and(|c| c.g < 40),
            "the biggest radius decides"
        );
        b.restore().unwrap();
        b.fill_rect(Rect::new(0, 0, 1, 1), 0, Color::WHITE).unwrap();
        assert!(
            b.pixel(0, 0).is_some_and(|c| c.g > 200),
            "no clip after the restore"
        );
    }

    /// A target that cannot blend (one bit a pixel) takes what is at least half inside.
    #[test]
    fn a_rounded_clip_on_a_one_bit_target_cuts_the_corners_hard() {
        let frame = MonoFrame::new(
            40,
            40,
            vec![0u8; MonoFrame::<Vec<u8>>::stride_of(40) * 40],
            Dither::default(),
        )
        .unwrap();
        let mut r = Embedded::new(frame);
        r.clip_rounded(Rect::new(0, 0, 40, 40), 16).unwrap();
        let px = vec![255u8; 40 * 40 * 4];
        r.draw_image(&Image::new(40, 40, &px).unwrap(), Point::new(0, 0))
            .unwrap();
        let lit = |x, y| r.pixel(x, y).is_some_and(|c| c.g > 128);
        assert_ne!(lit(0, 0), lit(20, 20), "the corner differs from the middle");
        assert!(lit(20, 0) == lit(20, 20) && lit(0, 20) == lit(20, 20));
    }

    #[test]
    fn a_smoothed_picture_is_a_ramp_where_a_plain_one_is_two_blocks() {
        let rgba = [0, 0, 0, 255, 255, 255, 255, 255];
        let at = |smooth: bool, x: i32| {
            let mut r = backend(32, 8);
            let img = Image::new(2, 1, &rgba).unwrap().smooth(smooth);
            r.draw_image_in(&img, Rect::new(4, 2, 16, 4)).unwrap();
            r.pixel(x, 3).unwrap().g
        };
        let grays = |smooth| {
            (4..20)
                .filter(|&x| !matches!(at(smooth, x), 0 | 255))
                .count()
        };
        assert_eq!(grays(false), 0);
        assert!(grays(true) >= 6, "{}", grays(true));
        // Drawn at its own size it is the same either way.
        let mut r = backend(32, 8);
        let img = Image::new(2, 1, &rgba).unwrap().smooth(true);
        r.draw_image(&img, Point::new(4, 2)).unwrap();
        assert_eq!(r.pixel(4, 2).unwrap().g, 0);
        assert_eq!(r.pixel(5, 2).unwrap().g, 255);
    }

    /// A shader that is a gray ramp becomes a ramp of dots on an ordered-dither panel: the lit share of a column follows the gray.
    #[test]
    fn a_gray_ramp_shader_on_an_ordered_dither_panel_is_a_ramp_of_dots() {
        let mut r = Embedded::new(
            MonoFrame::new(
                64,
                16,
                vec![0u8; MonoFrame::<Vec<u8>>::stride_of(64) * 16],
                Dither::Ordered,
            )
            .unwrap(),
        );
        let ramp = |x: u32, _: u32, _: &ShaderCx| {
            let g = (x * 4).min(255) as u8;
            Color::rgb(g, g, g)
        };
        r.draw_shader(Rect::new(0, 0, 64, 16), 0, &ramp, Uniforms::default())
            .unwrap();
        let share = |x0: i32| {
            (0..16)
                .flat_map(|y| (x0..x0 + 4).map(move |x| (x, y)))
                .filter(|&(x, y)| r.target().white_at(x, y) == Some(true))
                .count()
        };
        let (dark, mid, light) = (share(0), share(28), share(60));
        assert!(dark <= 8, "near black is nearly all off: {dark} of 64");
        assert!(
            (24..=40).contains(&mid),
            "a middle gray is half lit: {mid} of 64"
        );
        assert!(light >= 56, "near white is nearly all on: {light} of 64");
        let mut last = 0;
        for x in (0..64).step_by(4) {
            let n = share(x);
            assert!(
                n + 2 >= last,
                "the share only grows: {last} then {n} at {x}"
            );
            last = n;
        }
    }

    /// A target that cannot blend gets the same bits from the one pass as from the runs drawn by hand.
    #[test]
    fn a_shader_on_a_one_bit_target_is_its_runs() {
        let mono = || {
            Embedded::new(
                MonoFrame::new(
                    40,
                    40,
                    vec![0u8; MonoFrame::<Vec<u8>>::stride_of(40) * 40],
                    Dither::default(),
                )
                .unwrap(),
            )
        };
        let ramp = |x: u32, y: u32, _: &ShaderCx| {
            Color::rgba(
                (x * 7) as u8,
                (y * 7) as u8,
                255,
                if x > 30 { 90 } else { 255 },
            )
        };
        let (rect, u) = (Rect::new(2, 3, 34, 30), Uniforms::default());
        let (mut one, mut runs) = (mono(), mono());
        one.draw_shader(rect, 9, &ramp, u).unwrap();
        runs.save().unwrap();
        runs.clip_rounded(rect, 9).unwrap();
        fusuma_render::shader::paint_runs(rect, &ramp, &u, |s, c| runs.fill_rect(s, 0, c)).unwrap();
        runs.restore().unwrap();
        let mut lit = 0;
        for y in 0..40 {
            for x in 0..40 {
                assert_eq!(one.pixel(x, y), runs.pixel(x, y), "{x}, {y}");
                lit += i32::from(one.pixel(x, y).is_some_and(|c| c.g > 128));
            }
        }
        assert!(lit > 50, "something was drawn: {lit}");
    }

    /// The bitmap font draws solid pixels through the clip's mask.
    #[test]
    fn solid_pixels_through_a_rounded_clip_stop_at_the_curve() {
        use embedded_graphics::{prelude::*, primitives::PrimitiveStyle};
        let mut frame = Frame::new(40, 40, vec![0u16; 1600]).unwrap();
        let round = [Some(cover::RoundRect::new(0, 0, 40, 40, 16 * 256)), None];
        let mut m = Masked {
            target: &mut frame,
            round,
            #[cfg(feature = "alloc")]
            masks: &[],
            #[cfg(feature = "alloc")]
            data: &[],
        };
        Rectangle::new(EgPoint::new(0, 0), EgSize::new(40, 40))
            .into_styled(PrimitiveStyle::with_fill(Rgb565::new(31, 63, 31)))
            .draw(&mut m)
            .unwrap();
        assert_eq!(frame.pixel_at(0, 0), Some(Rgb565::new(0, 0, 0)));
        assert_eq!(frame.pixel_at(20, 20), Some(Rgb565::new(31, 63, 31)));
        assert_eq!(frame.pixel_at(20, 0), Some(Rgb565::new(31, 63, 31)));
    }

    #[test]
    fn a_group_faded_inside_a_rounded_clip_leaves_the_corner_alone() {
        let mut r = layered(64, 64, 64 * 64);
        r.clear(Color::WHITE).unwrap();
        r.clip_rounded(Rect::new(0, 0, 40, 40), 16).unwrap();
        assert!(r.push_layer(Rect::new(0, 0, 40, 40), 128).unwrap());
        r.fill_rect(Rect::new(0, 0, 40, 40), 0, Color::rgb(255, 0, 0))
            .unwrap();
        r.pop_layer().unwrap();
        assert_eq!(r.pixel(0, 0), Some(Color::WHITE), "the corner is as it was");
        assert_ne!(
            r.pixel(20, 20),
            Some(Color::WHITE),
            "the middle is faded red"
        );
    }

    #[test]
    fn text_and_pictures_stay_inside_a_rounded_clip() {
        let mut b = backend(60, 40);
        b.clip_rounded(Rect::new(0, 0, 60, 40), 20).unwrap();
        let big = TextStyle::new(40, Color::WHITE);
        b.draw_text("MMMM", Point::new(0, 0), &big).unwrap();
        for (x, y) in [(0, 0), (59, 0), (0, 39), (59, 39)] {
            assert_eq!(b.pixel(x, y), Some(Color::BLACK), "text at ({x}, {y})");
        }
        let px = vec![255u8; 60 * 40 * 4];
        let img = Image::new(60, 40, &px).unwrap();
        b.draw_image(&img, Point::new(0, 0)).unwrap();
        assert_eq!(b.pixel(0, 0), Some(Color::BLACK));
        assert_eq!(b.pixel(30, 20), Some(Color::WHITE));
    }

    #[test]
    fn a_dash_longer_than_one_stroke_holds_is_not_broken() {
        // 60 corners: more than a stroke of this renderer holds at once (plain, it is too complex), so the dash is stroked
        // in pieces that must join up unseen.
        let zig: Vec<(i32, i32)> = (0..60)
            .map(|i| (3 + i * 3, if i % 2 == 0 { 10 } else { 30 }))
            .collect();
        let path = poly(&zig, false);
        let mut b = backend(200, 50);
        // With `alloc` a stroke holds any number of corners; without, this one is too complex.
        assert_eq!(
            b.stroke_path(&path, 3, Color::WHITE).is_err(),
            !cfg!(feature = "alloc")
        );
        b.clear(Color::BLACK).unwrap();
        b.stroke_path_dashed(
            &path,
            3,
            fusuma_render::Dash::new(1_000_000, 5),
            Color::WHITE,
        )
        .unwrap();
        for w in zig.windows(2) {
            let (x, y) = ((w[0].0 + w[1].0) / 2, (w[0].1 + w[1].1) / 2);
            assert!(
                b.pixel(x, y).is_some_and(|c| c.g > 128),
                "gap at ({x}, {y})"
            );
        }
    }

    #[test]
    fn a_pattern_over_a_huge_path_stops_and_a_curve_is_dashed() {
        let mut b = backend(200, 50);
        let far = [
            PathCmd::MoveTo(Point::new(0, 10)),
            PathCmd::LineTo(Point::new(i32::MAX, 10)),
        ];
        // Left to itself this would be a billion dashes.
        let began = std::time::Instant::now();
        b.stroke_path_dashed(&far, 1, fusuma_render::Dash::new(1, 1), Color::WHITE)
            .unwrap();
        assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
        assert!(b.pixel(0, 10).is_some_and(|c| c.g > 0), "the first dash");
        let mut b = backend(100, 60);
        let arch = [
            PathCmd::MoveTo(Point::new(5, 50)),
            PathCmd::CubicTo(Point::new(5, -10), Point::new(95, -10), Point::new(95, 50)),
        ];
        b.stroke_path_dashed(&arch, 2, fusuma_render::Dash::new(6, 8), Color::WHITE)
            .unwrap();
        let mut plain = backend(100, 60);
        plain.stroke_path(&arch, 2, Color::WHITE).unwrap();
        let ink = |r: &Backend| {
            (0..60)
                .flat_map(|y| (0..100).map(move |x| (x, y)))
                .filter(|&(x, y)| r.pixel(x, y).is_some_and(|c| c.g > 128))
                .count()
        };
        let (d, p) = (ink(&b), ink(&plain));
        // Dashes of 6 and gaps of 8, the ends round: a bit under half to two thirds of the line.
        assert!(d * 10 > p * 3 && d * 10 < p * 8, "{d} of {p} pixels");
    }

    /// A translucent stroke is one layer: the pieces it is built from (segments, joins, caps) must not add up
    /// where they overlap.
    #[test]
    fn a_translucent_stroke_is_even_where_its_pieces_overlap() {
        let mut b = backend(40, 40);
        let tick = poly(&[(6, 10), (14, 20), (30, 6)], false);
        b.stroke_path(&tick, 6, Color::rgba(255, 255, 255, 128))
            .unwrap();
        let levels: std::collections::BTreeSet<u8> = (0..40)
            .flat_map(|y| (0..40).map(move |x| (x, y)))
            .filter_map(|(x, y)| b.pixel(x, y))
            .map(|c| c.g)
            .filter(|&g| g > 100)
            .collect();
        // Interior pixels are all the same grey: one layer of 50 %, not 75 % in the overlaps.
        let top = *levels.iter().max().unwrap();
        assert!(
            (120..=136).contains(&top),
            "brightest {top}, levels {levels:?}"
        );
    }

    /// A sharp corner is mitred (a square outer corner), a very sharp one is bevelled, as Vello does.
    #[test]
    fn corners_are_mitred_up_to_the_limit() {
        let mut b = backend(60, 60);
        b.stroke_path(
            &poly(&[(10, 20), (30, 20), (30, 40)], false),
            8,
            Color::WHITE,
        )
        .unwrap();
        // The outer corner pixel, which a round or bevelled join leaves out.
        let corner = b.pixel(34, 16).unwrap().g;
        assert!(
            (55..=75).contains(&corner),
            "a quarter of the corner pixel is inside: {corner}"
        );
        // A hairpin turn is cut off flat, not a spike: its tip would run about 20 px past the end.
        let mut b = backend(60, 60);
        b.stroke_path(
            &poly(&[(10, 30), (50, 30), (10, 42)], false),
            6,
            Color::WHITE,
        )
        .unwrap();
        for y in 28..31 {
            assert_eq!(b.pixel(57, y), Some(Color::BLACK), "no spike past the turn");
        }
    }

    #[test]
    fn paths_outside_the_clip_or_far_away_draw_nothing_and_finish() {
        let tick = poly(&[(0, 0), (30, 30), (60, 0)], false);
        let mut b = backend(40, 40);
        b.clip(Rect::new(0, 0, 20, 20)).unwrap();
        b.stroke_path(&tick, 5, Color::WHITE).unwrap();
        assert_eq!(b.pixel(30, 25), Some(Color::BLACK), "outside the clip");
        assert_ne!(b.pixel(10, 10), Some(Color::BLACK), "inside the clip");
        let far = poly(&[(-2_000_000, 5), (2_000_000, 30)], false);
        let mut b = backend(40, 40);
        b.stroke_path(&far, 3, Color::WHITE).unwrap();
        b.fill_path(
            &poly(
                &[(-9_000_000, -9_000_000), (9_000_000, 0), (0, 9_000_000)],
                true,
            ),
            Color::WHITE,
        )
        .unwrap();
        // Too many edges is an error, not a crash.
        let zigzag: Vec<(i32, i32)> = (0..400)
            .map(|i| (i % 40, if i % 2 == 0 { 2 } else { 30 }))
            .collect();
        let mut b = backend(40, 40);
        let complex = !cfg!(feature = "alloc");
        assert_eq!(
            b.stroke_path(&poly(&zigzag, false), 1, Color::WHITE)
                .is_err(),
            complex
        );
        assert_eq!(
            b.fill_path(&poly(&zigzag, true), Color::WHITE).is_err(),
            complex
        );
    }

    /// An image with alpha mixes into what is under it, as Vello's does, and is cut by the clip.
    #[test]
    fn images_with_alpha_blend_like_vellos() {
        // 24 x 16: red to blue across, opacity 0 to 255 down.
        let (iw, ih) = (24u32, 16u32);
        let mut rgba = Vec::new();
        for y in 0..ih {
            for x in 0..iw {
                rgba.extend_from_slice(&[(255 - x * 10) as u8, 40, (x * 10) as u8, (y * 17) as u8]);
            }
        }
        let img = Image::new(iw, ih, &rgba).unwrap();
        let (w, h) = (48u32, 32u32);
        let mut a = backend(w as u16, h as u16);
        let mut v = vello_oracle::new(w, h).unwrap();
        fn go<R: Renderer>(r: &mut R, img: &Image<'_>) {
            r.clear(Color::rgb(200, 200, 40)).unwrap();
            r.draw_image(img, Point::new(4, 6)).unwrap();
            r.save().unwrap();
            r.clip(Rect::new(30, 0, 10, 32)).unwrap();
            r.draw_image(img, Point::new(26, 10)).unwrap();
            r.restore().unwrap();
        }
        go(&mut a, &img);
        go(&mut v, &img);
        let mut worst = 0i32;
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let (p, q) = (a.pixel(x, y).unwrap(), v.pixel(x, y).unwrap());
                for (m, n) in [(p.r, q.r), (p.g, q.g), (p.b, q.b)] {
                    worst = worst.max((i32::from(m) - i32::from(n)).abs());
                }
            }
        }
        // RGB565 keeps 5 or 6 bits, so a channel can be off by about 8, and rounding adds a little.
        assert!(worst <= 16, "worst channel difference {worst}");
        // Half-opaque pixels are a mix, not on or off.
        let mid = a.pixel(10, 6 + 8).unwrap();
        assert!(mid.r != 200 && mid.r != 255 - 60, "{mid:?}");
        // Cut by the clip: nothing right of it.
        assert_eq!(
            a.pixel(41, 14),
            Some(Color::from_rgb565(Rgb565::pack(Color::rgb(200, 200, 40))))
        );
    }

    #[test]
    fn filled_paths_look_like_vellos() {
        let tri = poly(&[(10, 50), (70, 40), (30, 6)], true);
        let arrow = poly(
            &[
                (5, 20),
                (30, 20),
                (30, 8),
                (55, 30),
                (30, 52),
                (30, 40),
                (5, 40),
            ],
            true,
        );
        let blob = [
            PathCmd::MoveTo(Point::new(10, 30)),
            PathCmd::QuadTo(Point::new(30, -10), Point::new(60, 25)),
            PathCmd::CubicTo(Point::new(75, 60), Point::new(20, 70), Point::new(10, 30)),
            PathCmd::Close,
        ];
        let thin = poly(&[(2, 2), (70, 6), (2, 8)], true);
        for (name, path) in [
            ("triangle", &tri[..]),
            ("arrow", &arrow[..]),
            ("blob", &blob[..]),
            ("sliver", &thin[..]),
        ] {
            let got = compare(80, 60, |r| {
                r.wipe();
                r.fill(path);
            });
            assert_like_vello(name, got, 3, 9);
        }
    }

    /// The few shapes the comparison draws, on either renderer.
    trait DynShapes {
        fn wipe(&mut self, c: Color);
        fn circle(&mut self, at: Point, r: u32);
        fn rect(&mut self, r: Rect, radius: u32);
        fn ring(&mut self, r: Rect, radius: u32, width: u32);
    }
    impl<R: Renderer> DynShapes for R {
        fn wipe(&mut self, c: Color) {
            Renderer::clear(self, c).unwrap();
        }
        fn circle(&mut self, at: Point, r: u32) {
            self.fill_circle(at, r, Color::WHITE).unwrap();
        }
        fn rect(&mut self, r: Rect, radius: u32) {
            self.fill_rect(r, radius, Color::WHITE).unwrap();
        }
        fn ring(&mut self, r: Rect, radius: u32, width: u32) {
            self.stroke_rect(r, radius, width, Color::WHITE).unwrap();
        }
    }

    #[test]
    fn fonts_follow_the_requested_size_and_measure_by_glyph() {
        assert_eq!(font_for(0).character_size.height, 10);
        assert_eq!(font_for(12).character_size.height, 10);
        assert_eq!(font_for(13).character_size.height, 15);
        assert_eq!(font_for(17).character_size.height, 15);
        assert_eq!(font_for(18).character_size.height, 20);
        assert_eq!(font_for(u32::MAX).character_size.height, 20);
        assert_eq!(text_size(font_for(20), "abc"), Size::new(30, 20));
        assert_eq!(text_size(font_for(20), ""), Size::new(0, 0));
        assert_eq!(
            text_size(font_for(20), "é"),
            Size::new(10, 20),
            "chars, not bytes"
        );
    }

    #[test]
    fn the_save_stack_is_bounded_and_restores_exactly() {
        let mut r = backend(8, 8);
        for _ in 0..STATE_DEPTH {
            r.save().unwrap();
        }
        assert_eq!(r.save(), Err(Error::StackFull));
        for _ in 0..STATE_DEPTH {
            r.restore().unwrap();
        }
        assert_eq!(r.restore(), Err(Error::StackEmpty));
    }

    #[test]
    #[cfg(not(feature = "alloc"))]
    fn a_huge_path_is_too_complex_not_a_crash() {
        let mut r = backend(32, 32);
        let mut path = vec![PathCmd::MoveTo(Point::new(0, 0))];
        path.extend((1..=200).map(|i| PathCmd::LineTo(Point::new(i % 30, i % 7))));
        assert_eq!(r.fill_path(&path, Color::WHITE), Err(Error::TooComplex));
        assert_eq!(
            r.stroke_path(&path, 2, Color::WHITE),
            Err(Error::TooComplex)
        );
    }

    #[test]
    fn drawing_with_an_empty_clip_or_far_away_does_nothing_and_never_panics() {
        let mut r = backend(16, 16);
        r.clip(Rect::new(100, 100, 5, 5)).unwrap();
        r.fill_rect(Rect::new(0, 0, 16, 16), 3, Color::WHITE)
            .unwrap();
        r.fill_circle(Point::new(i32::MAX, i32::MIN), u32::MAX, Color::WHITE)
            .unwrap();
        r.draw_text(
            "x",
            Point::new(i32::MIN, i32::MAX),
            &TextStyle::new(10, Color::WHITE),
        )
        .unwrap();
        assert!(r.target().pixels().iter().all(|&p| p == 0));
        let mut r = backend(16, 16);
        r.translate(i32::MAX, i32::MAX).unwrap();
        r.translate(i32::MAX, i32::MAX).unwrap();
        r.fill_rect(
            Rect::new(i32::MAX, i32::MAX, u32::MAX, u32::MAX),
            u32::MAX,
            Color::WHITE,
        )
        .unwrap();
        r.stroke_rect(Rect::new(0, 0, 9, 9), 4, u32::MAX, Color::WHITE)
            .unwrap();
    }

    #[test]
    fn regression_wide_and_long_strokes_do_not_overflow_embedded_graphics() {
        // Found by the draw fuzz target: (2 * width)^2 * length^2 overflowed an i32 in the thick line.
        let mut r = backend(48, 40);
        let line = [
            PathCmd::MoveTo(Point::new(-40_000, 20)),
            PathCmd::LineTo(Point::new(40_000, 20)),
        ];
        r.stroke_path(&line, 1000, Color::WHITE).unwrap();
        assert_eq!(
            r.pixel(10, 20).unwrap(),
            Color::WHITE,
            "the wide band covers the surface"
        );
        let mut r = backend(48, 40);
        r.stroke_path(&line, 6, Color::WHITE).unwrap();
        assert_eq!(r.pixel(10, 20).unwrap(), Color::WHITE);
        assert_eq!(r.pixel(10, 30).unwrap(), Color::BLACK);
        let mut r = backend(48, 40);
        r.stroke_rect(Rect::new(0, 0, 30_000, 30_000), 9, u32::MAX, Color::WHITE)
            .unwrap();
        r.stroke_rect(Rect::new(2, 2, 40, 30), 12, 3, Color::WHITE)
            .unwrap();
        r.fill_rect(Rect::new(0, 0, u32::MAX, u32::MAX), 1_000_000, Color::WHITE)
            .unwrap();
    }

    #[test]
    fn rounded_strokes_are_rings_and_rounded_fills_keep_their_corners_cut() {
        let mut r = backend(60, 60);
        r.stroke_rect(Rect::new(5, 5, 50, 50), 14, 4, Color::WHITE)
            .unwrap();
        assert_eq!(r.pixel(30, 6).unwrap(), Color::WHITE, "top bar");
        assert_eq!(r.pixel(6, 30).unwrap(), Color::WHITE, "left bar");
        assert_eq!(r.pixel(30, 30).unwrap(), Color::BLACK, "hollow inside");
        assert_eq!(r.pixel(5, 5).unwrap(), Color::BLACK, "round corner");
        assert_eq!(
            r.pixel(30, 12).unwrap(),
            Color::BLACK,
            "inside the 4 px ring"
        );
    }

    #[test]
    fn a_target_can_be_taken_back() {
        let mut r = backend(4, 4);
        r.clear(Color::WHITE).unwrap();
        assert!(r.target_mut().pixels().iter().all(|&p| p == 0xFFFF));
        assert!(r.into_target().pixels().iter().all(|&p| p == 0xFFFF));
    }
}

#[cfg(test)]
#[cfg(feature = "icons")]
mod icon_tests {
    extern crate std;
    use std::vec;
    use std::vec::Vec;

    use fusuma_render::{Font, Probe, Renderer, TextStyle};

    use super::*;

    type Screen = Embedded<Frame<Vec<u16>>>;

    fn screen(w: u16, h: u16) -> Screen {
        Embedded::new(Frame::new(w, h, vec![0u16; usize::from(w) * usize::from(h)]).unwrap())
    }

    /// The brightness (0 to 255) of every pixel of a `w x h` area of `r`.
    fn grey(r: &impl Probe, w: u32, h: u32) -> Vec<u8> {
        (0..h as i32)
            .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
            .map(|(x, y)| r.pixel(x, y).map_or(0, |c| c.g))
            .collect()
    }

    /// White `text` on black in `font` at line `size`, drawn by `r`.
    fn paint<R: Renderer>(r: &mut R, text: &str, font: Font, size: u32) {
        r.clear(Color::BLACK).unwrap();
        r.draw_text(
            text,
            Point::new(2, 2),
            &TextStyle::new(size, Color::WHITE)
                .font(font)
                .knockout(Color::BLACK),
        )
        .unwrap();
    }

    /// Every icon, drawn by sumie from its shapes and by Vello from the font's outlines: the same ink in
    /// the same square (the line's), at every size. The weighted overlap of the two pictures is how alike they are.
    #[test]
    fn every_icon_looks_like_vellos() {
        use fusuma_icons::Icon;
        let mut total = 0.0;
        let mut n = 0.0;
        let (mut dx, mut dy, mut ratio) = (0.0, 0.0, 0.0);
        let mut bad: Vec<(f64, std::string::String)> = Vec::new();
        for size in [16u32, 24, 40] {
            let (w, h) = (size + 8, size + 8);
            let (mut a, mut v) = (screen(w as u16, h as u16), vello_oracle::new(w, h).unwrap());
            for icon in Icon::ALL {
                let mut text = [0u8; 4];
                let text = icon.glyph().encode_utf8(&mut text);
                a.clear(Color::BLACK).unwrap();
                v.clear(Color::BLACK).unwrap();
                paint(&mut a, text, Font::Icons, size);
                paint(&mut v, text, Font::Icons, size);
                let (pa, pv) = (grey(&a, w, h), grey(&v, w, h));
                let ink = |p: &[u8]| p.iter().map(|&g| u64::from(g)).sum::<u64>();
                assert!(ink(&pv) > 0, "{icon} {size}: Vello drew nothing");
                assert!(ink(&pa) > 0, "{icon} {size}: drew nothing");
                let inter: u64 = pa.iter().zip(&pv).map(|(&x, &y)| u64::from(x.min(y))).sum();
                let union: u64 = pa.iter().zip(&pv).map(|(&x, &y)| u64::from(x.max(y))).sum();
                let like = inter as f64 / union as f64;
                total += like;
                n += 1.0;
                {
                    let c = |p: &[u8]| {
                        let (mut sx, mut sy, mut t) = (0f64, 0f64, 0f64);
                        for (i, &g) in p.iter().enumerate() {
                            let (x, y) = ((i as u32 % w) as f64, (i as u32 / w) as f64);
                            sx += x * f64::from(g);
                            sy += y * f64::from(g);
                            t += f64::from(g);
                        }
                        (sx / t, sy / t, t)
                    };
                    let (ca, cv) = (c(&pa), c(&pv));
                    dx += ca.0 - cv.0;
                    dy += ca.1 - cv.1;
                    ratio += ca.2 / cv.2;
                    bad.push((like, std::format!("{icon} {size}")));
                }
                // Inside the square (with a pixel for the stroke's round ends).
                for y in 0..h {
                    for x in 0..w {
                        let inside = (1..3 + size).contains(&x) && (1..3 + size).contains(&y);
                        assert!(
                            inside || pa[(y * w + x) as usize] == 0,
                            "{icon} {size}: ink at ({x}, {y})"
                        );
                    }
                }
            }
        }
        bad.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (dx, dy, ratio, mean) = (dx / n, dy / n, ratio / n, total / n);
        // Vello places the glyphs on whole pixels and draws the font's outlines; ours are the strokes themselves.
        assert!(
            dx.abs() < 0.3 && dy.abs() < 0.3,
            "the ink is shifted by ({dx:.3}, {dy:.3}) px"
        );
        assert!((0.85..1.15).contains(&ratio), "ink ratio {ratio:.3}");
        assert!(mean > 0.75, "mean overlap {mean:.3}");
        assert!(bad[0].0 > 0.3, "{}: overlap {:.3}", bad[0].1, bad[0].0);
    }

    /// Filled in, an icon has more ink than its outline, on both renderers, and they agree on how much.
    #[test]
    #[cfg(feature = "text")]
    fn a_plain_icon_from_its_mask_is_the_icon_drawn_shape_by_shape() {
        use fusuma_icons::Icon;
        type Wide = Embedded<Frame32<Vec<u32>>, Vec<u32>>;
        let wide = |w: u16, h: u16| -> Wide {
            let frame = Frame32::new(w, h, vec![0u32; usize::from(w) * usize::from(h)]).unwrap();
            let mut r = Embedded::with_layers(frame, Vec::new());
            r.set_run_time_text(true);
            r
        };
        let bg = Color::rgb(20, 20, 30);
        // Every seventh plain icon at three sizes. Opaque, the kept mask (`draw_text` in the icon font) is what drawing
        // its shapes one after another gives (`draw_icon`), to rounding. Translucent, the mask counts an overlap of two
        // shapes once, as a font's glyph does (drawn shape by shape it would be blended twice): its coverage, times the
        // alpha.
        let mut checked = 0;
        for icon in Icon::ALL.iter().copied().step_by(7) {
            let c = icon.glyph();
            if Icon::is_filled_glyph(c) {
                continue;
            }
            for size in [16u32, 23, 40] {
                let draw = |color: Color| {
                    let mut r = wide(48, 48);
                    r.clear(bg).unwrap();
                    let style = TextStyle::new(size, color).font(Font::Icons);
                    r.draw_text(c.encode_utf8(&mut [0; 4]), Point::new(4, 3), &style)
                        .unwrap();
                    r
                };
                let opaque = Color::rgb(30, 200, 90);
                let (a, faint) = (draw(opaque), draw(Color::rgba(250, 40, 10, 150)));
                let mut b = wide(48, 48);
                b.clear(bg).unwrap();
                b.draw_icon(icon, None, 4, 3, size, opaque).unwrap();
                let mut white = wide(48, 48);
                white.clear(Color::BLACK).unwrap();
                let style = TextStyle::new(size, Color::WHITE).font(Font::Icons);
                white
                    .draw_text(c.encode_utf8(&mut [0; 4]), Point::new(4, 3), &style)
                    .unwrap();
                for y in 0..48 {
                    for x in 0..48 {
                        let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
                        let d =
                            p.r.abs_diff(q.r)
                                .max(p.g.abs_diff(q.g))
                                .max(p.b.abs_diff(q.b));
                        assert!(d <= 1, "{icon:?} {size} at ({x}, {y}): {p:?} {q:?}");
                        let k = f64::from(white.pixel(x, y).unwrap().r) * 150.0 / 255.0 / 255.0;
                        let mix = |c: u8, b: u8| f64::from(c) * k + f64::from(b) * (1.0 - k);
                        let f = faint.pixel(x, y).unwrap();
                        for (got, want) in [
                            (f.r, mix(250, bg.r)),
                            (f.g, mix(40, bg.g)),
                            (f.b, mix(10, bg.b)),
                        ] {
                            assert!(
                                (f64::from(got) - want).abs() <= 1.5,
                                "{icon:?} {size} faint at ({x}, {y}): {f:?}"
                            );
                        }
                    }
                }
                checked += 1;
            }
        }
        assert!(checked > 100, "{checked}");
    }

    #[test]
    fn a_filled_icon_has_its_closed_shapes_filled_on_both_renderers() {
        use fusuma_icons::Icon;
        let size = 24u32;
        let (w, h) = (size + 8, size + 8);
        let (mut a, mut v) = (screen(w as u16, h as u16), vello_oracle::new(w, h).unwrap());
        let ink = |p: &[u8]| p.iter().map(|&g| u64::from(g)).sum::<u64>();
        let (mut total, mut n, mut grew) = (0.0, 0.0, 0);
        for icon in Icon::ALL {
            let closed = icon.shapes().is_some_and(|mut s| s.any(|s| s.is_closed()));
            let mut pics = [(Vec::new(), Vec::new()), (Vec::new(), Vec::new())];
            for (k, glyph) in [icon.glyph(), icon.glyph_filled()].into_iter().enumerate() {
                let mut text = [0u8; 4];
                let text = glyph.encode_utf8(&mut text);
                a.clear(Color::BLACK).unwrap();
                v.clear(Color::BLACK).unwrap();
                paint(&mut a, text, Font::Icons, size);
                paint(&mut v, text, Font::Icons, size);
                pics[k] = (grey(&a, w, h), grey(&v, w, h));
            }
            let [(oa, ov), (fa, fv)] = pics;
            if closed {
                // A closed shape the stroke already covers (a dot) gains nothing; where Vello gains a good deal, so must we.
                let (ga, gv) = (
                    ink(&fa).saturating_sub(ink(&oa)),
                    ink(&fv).saturating_sub(ink(&ov)),
                );
                if gv * 10 > ink(&ov) {
                    assert!(ga * 20 > ink(&oa), "{icon}: Vello gains {gv}, integer {ga}");
                    grew += 1;
                }
            } else {
                assert_eq!(oa, fa, "{icon}: nothing to fill, yet it changed");
            }
            let inter: u64 = fa.iter().zip(&fv).map(|(&x, &y)| u64::from(x.min(y))).sum();
            let union: u64 = fa.iter().zip(&fv).map(|(&x, &y)| u64::from(x.max(y))).sum();
            total += inter as f64 / union as f64;
            n += 1.0;
        }
        assert!(grew > 1000, "only {grew} icons have a closed shape");
        assert!(total / n > 0.8, "mean overlap {:.3}", total / n);
    }

    /// An icon is a square of its size, like the atlas icon it replaces.
    #[test]
    fn an_icon_measures_as_a_square() {
        use fusuma_icons::Icon;
        let a = screen(20, 20);
        for size in [10u32, 15, 20, 33] {
            let mut text = [0u8; 4];
            let text = Icon::Settings.glyph().encode_utf8(&mut text);
            let m = a.measure_text(text, &TextStyle::new(size, Color::WHITE).font(Font::Icons));
            assert_eq!((m.w, m.h), (size, size));
        }
    }
}

#[cfg(test)]
#[cfg(feature = "fonts")]
mod atlas_text_tests {
    extern crate std;
    use std::vec;
    use std::vec::Vec;

    use embedded_graphics::pixelcolor::Rgb565;
    use fusuma_render::{Align, Font, Probe, Rect, Renderer, TextStyle};

    use super::*;

    type Screen = Embedded<Frame<Vec<u16>>>;

    fn screen(w: u16, h: u16) -> Screen {
        Embedded::new(Frame::new(w, h, vec![0u16; usize::from(w) * usize::from(h)]).unwrap())
    }

    /// The brightness (0 to 255) of every pixel of a `w x h` area of `r`.
    fn grey(r: &impl Probe, w: u32, h: u32) -> Vec<u8> {
        (0..h as i32)
            .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
            .map(|(x, y)| r.pixel(x, y).map_or(0, |c| c.g))
            .collect()
    }

    /// White `text` on black in `font` at line `size`, drawn by `r`.
    fn paint<R: Renderer>(r: &mut R, text: &str, font: Font, size: u32) {
        r.clear(Color::BLACK).unwrap();
        r.draw_text(
            text,
            Point::new(2, 2),
            &TextStyle::new(size, Color::WHITE).font(font),
        )
        .unwrap();
    }

    #[test]
    #[cfg(feature = "text")]
    fn runtime_medium_and_semibold_paint_distinct_ink_and_reuse_correct_face() {
        use fusuma_fonts::Face;

        let mut r = screen(240, 56);
        let text = "Settings 123";
        // Merely enabling the `text` feature does not activate runtime text.
        // The default atlas deliberately maps medium to regular.
        paint(&mut r, text, Font::Sans, 40);
        let atlas_regular = grey(&r, 240, 56);
        paint(&mut r, text, Font::SansMedium, 40);
        assert_eq!(atlas_regular, grey(&r, 240, 56));

        r.set_run_time_text(true);
        let pictures: Vec<_> = [
            (Font::Sans, Face::Sans, 400),
            (Font::SansMedium, Face::SansMedium, 500),
            (Font::SansSemibold, Face::SansSemibold, 600),
            (Font::SansBold, Face::SansBold, 700),
            (Font::SansMedium, Face::SansMedium, 500),
        ]
        .into_iter()
        .map(|(font, face, expected_weight)| {
            let file = r.fonts.file(face).unwrap().1;
            assert_eq!(file.weight, expected_weight);
            let size = r.measure_text(text, &TextStyle::new(40, Color::WHITE).font(font));
            assert!(size.w > 0 && size.h > 0);
            let layout_size = r.glyphs.with(|engine| {
                let layout = engine.layout(text, font, 40).unwrap();
                assert_eq!(layout.runs.len(), 1);
                assert_eq!(layout.runs[0].font.data.data(), file.data, "{font:?}");
                layout.size
            });
            assert_eq!(size, layout_size, "measurement must use runtime layout");
            paint(&mut r, text, font, 40);
            grey(&r, 240, 56)
        })
        .collect();
        assert_ne!(pictures[0], pictures[1]);
        assert_ne!(pictures[1], pictures[2]);
        assert_ne!(pictures[2], pictures[3]);
        assert_eq!(pictures[1], pictures[4], "cache must remain face-specific");
    }

    #[test]
    // The atlas's own line height: with `text` the text is laid out at run time instead.
    #[cfg(not(feature = "text"))]
    fn smooth_text_has_partial_pixels_and_fits_its_measured_box() {
        for (font, size) in [
            (Font::Sans, 10),
            (Font::Sans, 15),
            (Font::SansBold, 20),
            (Font::Mono, 15),
        ] {
            let mut r = screen(160, 40);
            let text = "Wi-Fi ș 70%";
            paint(&mut r, text, font, size);
            let px = grey(&r, 160, 40);
            let partial = px.iter().filter(|&&g| g > 10 && g < 245).count();
            let full = px.iter().filter(|&&g| g >= 245).count();
            // At a 10 pixel line Inter's stems are thinner than a pixel, so none is fully covered there.
            let strong = px.iter().any(|&g| g > if size >= 15 { 240 } else { 180 });
            assert!(
                partial > 20 && strong,
                "{font:?} {size}: {partial} partial, {full} full"
            );
            let m = r.measure_text(text, &TextStyle::new(size, Color::WHITE).font(font));
            assert_eq!(m.h, size, "the line is as high as asked");
            // No ink outside the measured box (from (2, 2)), allowing a pixel for edges.
            for y in 0..40i32 {
                for x in 0..160i32 {
                    let inside =
                        (1..=2 + m.w as i32).contains(&x) && (1..=2 + m.h as i32).contains(&y);
                    assert!(
                        inside || px[(y * 160 + x) as usize] == 0,
                        "{font:?} {size}: ink at ({x}, {y}) outside {m:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_bitmap_font_is_still_the_bitmap_font() {
        let mut a = screen(100, 30);
        paint(&mut a, "Hi", Font::Bitmap, 20);
        assert!(
            grey(&a, 100, 30).iter().all(|&g| g == 0 || g == 255),
            "one bit a pixel"
        );
        assert_eq!(
            a.measure_text("Hi", &TextStyle::new(20, Color::WHITE).font(Font::Bitmap)),
            text_size(font_for(20), "Hi")
        );
    }

    #[test]
    fn text_is_clipped_aligned_and_blends_with_what_is_under_it() {
        let style = TextStyle::new(15, Color::WHITE);
        let mut r = screen(120, 30);
        r.clear(Color::rgb(0, 0, 255)).unwrap();
        r.save().unwrap();
        r.clip(Rect::new(0, 0, 20, 30)).unwrap();
        r.draw_text("Notifications", Point::new(2, 2), &style)
            .unwrap();
        r.restore().unwrap();
        for y in 0..30 {
            for x in 20..120 {
                assert_eq!(
                    r.pixel(x, y),
                    Some(Color::rgb(0, 0, 255)),
                    "({x}, {y}) is outside the clip"
                );
            }
        }
        // Cut across the line: rows below the clip stay untouched.
        let mut r2 = screen(120, 30);
        r2.clear(Color::BLACK).unwrap();
        r2.save().unwrap();
        r2.clip(Rect::new(0, 0, 120, 9)).unwrap();
        r2.draw_text("Wipg", Point::new(2, 2), &style).unwrap();
        r2.restore().unwrap();
        assert!(
            (0..120).any(|x| (0..9).any(|y| r2.pixel(x, y).is_some_and(|c| c.g > 0))),
            "the top shows"
        );
        for y in 9..30 {
            for x in 0..120 {
                assert_eq!(
                    r2.pixel(x, y),
                    Some(Color::BLACK),
                    "({x}, {y}) is below the clip"
                );
            }
        }
        // An edge pixel is a mix of white and the blue under it, not of white and black.
        let mixed = (0..30)
            .flat_map(|y| (0..20).map(move |x| (x, y)))
            .filter_map(|(x, y)| r.pixel(x, y))
            .any(|c| c.r > 40 && c.r < 210 && c.b > 230);
        assert!(mixed, "edges blend into the blue");
        // Right-aligned text ends at the anchor.
        let mut r = screen(120, 30);
        r.clear(Color::BLACK).unwrap();
        r.draw_text("Wi", Point::new(100, 5), &style.aligned(Align::Right))
            .unwrap();
        let ink_x: Vec<i32> = (0..120)
            .filter(|&x| (0..30).any(|y| r.pixel(x, y).is_some_and(|c| c.g > 0)))
            .collect();
        assert!(
            *ink_x.last().unwrap() <= 100 && *ink_x.last().unwrap() >= 95,
            "{ink_x:?}"
        );
        // Transparent text draws nothing; absurd positions do not panic.
        r.draw_text(
            "Wi",
            Point::new(10, 5),
            &TextStyle::new(15, Color::rgba(255, 0, 0, 0)),
        )
        .unwrap();
        r.draw_text("Wi", Point::new(i32::MAX, i32::MIN), &style)
            .unwrap();
        r.translate(i32::MAX, 0).unwrap();
        r.draw_text("Wi", Point::new(i32::MAX, 0), &style).unwrap();
    }

    /// A target that cannot read its pixels: the text is drawn one bit a pixel.
    struct Plain(Frame<Vec<u16>>);
    impl embedded_graphics::geometry::OriginDimensions for Plain {
        fn size(&self) -> embedded_graphics::geometry::Size {
            self.0.size()
        }
    }
    impl DrawTarget for Plain {
        type Color = Rgb565;
        type Error = core::convert::Infallible;
        fn draw_iter<I: IntoIterator<Item = embedded_graphics::Pixel<Rgb565>>>(
            &mut self,
            p: I,
        ) -> Result<(), Self::Error> {
            self.0.draw_iter(p)
        }
    }
    impl Blend for Plain {}

    #[test]
    fn a_target_that_cannot_blend_gets_the_half_covered_pixels_solid() {
        let mut r = Embedded::new(Plain(Frame::new(80, 24, vec![0u16; 80 * 24]).unwrap()));
        r.draw_text("Wi", Point::new(2, 2), &TextStyle::new(15, Color::WHITE))
            .unwrap();
        let px = r.target().0.pixels();
        assert!(px.iter().all(|&p| p == 0 || p == 0xffff), "no blending");
        assert!(
            px.iter().filter(|&&p| p == 0xffff).count() > 20,
            "but the strokes are there"
        );
    }

    #[test]
    fn a_target_that_cannot_blend_gets_a_painted_border_in_bands_or_one_colour() {
        use embedded_graphics::pixelcolor::RgbColor as _;
        use fusuma_render::{Border, Paint, Shape};
        let mut r = Embedded::new(Plain(Frame::new(80, 60, vec![0u16; 80 * 60]).unwrap()));
        let g = Gradient::vertical(Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
        r.stroke_shape(
            Rect::new(10, 10, 60, 40),
            Shape::rounded(12),
            Border::painted(4, Paint::Gradient(g)),
        )
        .unwrap();
        let px = |x: usize, y: usize| r.target().0.pixels()[y * 80 + x];
        let (top, bottom) = (
            Rgb565::from(embedded_graphics::pixelcolor::raw::RawU16::new(px(40, 11))),
            Rgb565::from(embedded_graphics::pixelcolor::raw::RawU16::new(px(40, 48))),
        );
        if cfg!(feature = "alloc") {
            // Bands of the gradient inside a clip of the ring.
            assert!(
                top.r() > 25 && top.b() < 6 && bottom.b() > 25 && bottom.r() < 6,
                "{top:?} {bottom:?}"
            );
        } else {
            // No clip by a path without `alloc`: the ring in the colour half way.
            assert!(
                top == bottom && top.r().abs_diff(16) <= 1 && top.b().abs_diff(16) <= 1,
                "{top:?}"
            );
        }
        assert_eq!(
            (px(40, 30), px(10, 10), px(40, 16)),
            (0, 0, 0),
            "the middle and the corner are left alone"
        );
    }

    #[test]
    fn a_target_that_cannot_blend_gets_no_shadow() {
        let mut r = Embedded::new(Plain(Frame::new(80, 60, vec![0xffffu16; 80 * 60]).unwrap()));
        let s = fusuma_render::effects::Shadow::drop(12, 3, 255);
        for cut in [false, true] {
            r.draw_elevation(
                Rect::new(20, 20, 30, 20),
                fusuma_render::Shape::rounded(6),
                s,
                s,
                cut,
            )
            .unwrap();
        }
        r.draw_inner_shadow(Rect::new(20, 20, 30, 20), fusuma_render::Shape::Rect, s)
            .unwrap();
        assert!(
            r.target().0.pixels().iter().all(|&p| p == 0xffff),
            "nothing drawn"
        );
    }

    /// Kerning: pairs such as "AV" and "To" sit closer, as a shaper sets them, so a line is as wide as Vello's.
    #[test]
    fn kerned_text_is_as_wide_as_vellos() {
        let set = fusuma_fonts::FontSet::default_set();
        let mut closer = 0;
        for (text, size) in [
            ("AVATAR", 20u32),
            ("To We Vo", 20),
            ("Typography AV", 15),
            ("WAVE Yo", 20),
            ("Tel. 02-AV", 10),
        ] {
            let mut a = screen(200, 40);
            a.set_fonts(set);
            let mut v = vello_oracle::new(200, 40).unwrap();
            v.set_fonts(set);
            let style = TextStyle::new(size, Color::WHITE).font(Font::Sans);
            let (wa, wv) = (
                a.measure_text(text, &style).w,
                v.measure_text(text, &style).w,
            );
            // What it would be with no kerning: the advances alone.
            let atlas =
                fusuma_fonts::atlas::for_face(&set, fusuma_fonts::Face::Sans, size).unwrap();
            let plain: u32 = text
                .chars()
                .filter_map(|c| atlas.glyph_or_replacement(c))
                .map(|g| u32::from(g.advance))
                .sum::<u32>()
                .div_ceil(64);
            std::println!("{text:?} {size}: atlas {wa}, without kerning {plain}, Vello {wv}");
            assert!(
                wa < plain,
                "{text:?}: kerning closes a pair ({wa} against {plain})"
            );
            assert!(
                wa.abs_diff(wv) <= 2,
                "{text:?} at {size}: {wa} px against Vello's {wv}"
            );
            if wa.abs_diff(wv) < plain.abs_diff(wv) {
                closer += 1;
            }
        }
        assert_eq!(closer, 5, "every line is nearer Vello's with kerning");
    }

    /// The atlas draws the same text as Vello with the same font: the same ink in the same place. Not the same
    /// pixels: Vello hints and kerns, the atlas does neither, and positions glyphs on whole pixels.
    #[test]
    fn smooth_text_looks_like_vellos() {
        for (font, size) in [
            (Font::Sans, 10),
            (Font::Sans, 15),
            (Font::Sans, 20),
            (Font::SansBold, 20),
            (Font::Mono, 15),
        ] {
            let text = "Settings 42 ș";
            let (w, h) = (180u32, 32u32);
            let mut a = screen(w as u16, h as u16);
            let mut v = vello_oracle::new(w, h).unwrap();
            paint(&mut a, text, font, size);
            paint(&mut v, text, font, size);
            let (pa, pv) = (grey(&a, w, h), grey(&v, w, h));
            let ink = |p: &[u8]| p.iter().map(|&g| u64::from(g)).sum::<u64>();
            let (ia, iv) = (ink(&pa), ink(&pv));
            let ratio = ia as f64 / iv as f64;
            // Where the ink is: the bounding box of pixels above half.
            let bbox = |p: &[u8]| {
                let lit: Vec<(u32, u32)> = (0..h)
                    .flat_map(|y| (0..w).map(move |x| (x, y)))
                    .filter(|&(x, y)| p[(y * w + x) as usize] > 127)
                    .collect();
                let xs = lit.iter().map(|p| p.0);
                let ys = lit.iter().map(|p| p.1);
                (
                    xs.clone().min().unwrap(),
                    ys.clone().min().unwrap(),
                    xs.max().unwrap(),
                    ys.max().unwrap(),
                )
            };
            let (ba, bv) = (bbox(&pa), bbox(&pv));
            // Blurred difference: each pixel against the 3x3 mean of the other, so a half-pixel shift does not count.
            let diff: u64 = (1..h - 1)
                .flat_map(|y| (1..w - 1).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let mean = |p: &[u8]| {
                        (0..9)
                            .map(|k| u64::from(p[((y + k / 3 - 1) * w + x + k % 3 - 1) as usize]))
                            .sum::<u64>()
                            / 9
                    };
                    mean(&pa).abs_diff(mean(&pv))
                })
                .sum();
            let rel = diff as f64 / iv as f64;
            if let Ok(dir) = std::env::var("FUSUMA_ATLAS_PGM") {
                let mut out = std::format!("P5 {w} {} 255\n", 2 * h).into_bytes();
                out.extend_from_slice(&pa);
                out.extend_from_slice(&pv);
                std::fs::write(std::format!("{dir}/{font:?}-{size}.pgm"), out).unwrap();
            }
            std::println!(
                "{font:?} {size}: ink ratio {ratio:.3}, boxes {ba:?} vs {bv:?}, blurred difference {:.1}% of the ink",
                rel * 100.0
            );
            assert!(
                (0.85..1.15).contains(&ratio),
                "{font:?} {size}: ink {ia} vs {iv}"
            );
            assert!(
                ba.1.abs_diff(bv.1) <= 1 && ba.3.abs_diff(bv.3) <= 1,
                "{font:?} {size}: rows {ba:?} vs {bv:?}"
            );
            assert!(
                ba.0.abs_diff(bv.0) <= 1 && ba.2.abs_diff(bv.2) <= 3,
                "{font:?} {size}: columns {ba:?} vs {bv:?}"
            );
            assert!(
                rel < 0.25,
                "{font:?} {size}: blurred difference {:.1}%",
                rel * 100.0
            );
        }
    }
}

#[cfg(all(test, feature = "bitmap-extended", not(feature = "fonts")))]
mod bitmap_extended_tests {
    extern crate std;
    use std::{vec, vec::Vec};

    use super::*;

    #[test]
    fn a_text_in_several_scripts_is_drawn_run_by_run_in_the_right_places() {
        use fusuma_render::{Color, Probe, Renderer};
        let style = TextStyle::new(20, Color::WHITE);
        let mut shot = |text: &str| {
            let mut r = Embedded::new(Frame::new(120, 24, vec![0u16; 120 * 24]).unwrap());
            r.draw_text(text, Point::new(0, 0), &style).unwrap();
            (0..120)
                .map(|x| {
                    (0..24)
                        .filter(|y| r.pixel(x, *y).is_some_and(|c| c != Color::BLACK))
                        .count()
                })
                .collect::<Vec<_>>()
        };
        // Each character takes ten pixels whatever font it comes from, so a letter in the middle is where it would be anyway.
        let (plain, ro) = (shot("a?c"), shot("așc"));
        assert_eq!(plain[..10], ro[..10], "the a is the same");
        assert_eq!(
            plain[20..30],
            ro[20..30],
            "and the c, after a character from another font"
        );
        assert_ne!(plain[10..20], ro[10..20], "the ș is not a question mark");
        assert!(ro[10..20].iter().any(|n| *n > 0), "it has ink");
        // Cyrillic and Greek too.
        for t in ["Ж", "λ"] {
            assert_ne!(shot("?")[..10], shot(t)[..10], "{t}");
        }
        assert_eq!(
            Embedded::new(Frame::new(120, 24, vec![0u16; 120 * 24]).unwrap())
                .measure_text("aș日", &style)
                .w,
            30
        );
    }
}
