//! Colour glyphs (feature `text`): a COLR glyph's paint, the layers of glyph outlines filled with colours and
//! gradients, clipped, transformed and put together by the 28 modes of COLRv1, worked out pixel by pixel at the place
//! and size the glyph is drawn. `glifo` draws them for Vello into a picture of their own and then draws that picture;
//! here they are worked out on the device's pixels straight away, so nothing is sampled twice.
//!
//! Colours are premultiplied `f32` while the paint is worked out, the gradients mixed premultiplied in sRGB as Vello
//! mixes them; the glyph is kept as straight colours and their coverage, as a plain glyph is kept as its coverage.

use alloc::vec;
use alloc::vec::Vec;

use fusuma_render::{Color, PathCmd, Point};
use skrifa::color::{Brush, ColorPainter, ColorStop, CompositeMode, Extend, Transform};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::types::BoundingBox;
use skrifa::{FontRef, GlyphId, MetadataProvider};

use super::text::Mask;
use crate::raster::fill;

/// A premultiplied colour: red, green, blue and alpha from 0 to 1.
type Rgba = [f32; 4];

/// The largest side of a colour glyph, in pixels: past it the glyph is not drawn (no screen shows an emoji that big).
const LARGEST: f32 = 2048.0;

/// An affine map: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Affine([f32; 6]);

impl Affine {
    /// `self` after `t`: `t` first, then `self`.
    fn then(self, t: Transform) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let (ta, tb, tc, td, te, tf) = (t.xx, t.yx, t.xy, t.yy, t.dx, t.dy);
        Self([
            a * ta + c * tb,
            b * ta + d * tb,
            a * tc + c * td,
            b * tc + d * td,
            a * te + c * tf + e,
            b * te + d * tf + f,
        ])
    }

    fn map(self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    /// The map back, if there is one.
    fn invert(self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
        Some(Self([
            ia,
            ib,
            ic,
            id,
            -(ia * e + ic * f),
            -(ib * e + id * f),
        ]))
    }

    /// The box round `bb` mapped (device pixels).
    fn bounds(self, bb: BoundingBox<f32>) -> Bounds {
        let mut out = Bounds::EMPTY;
        for (x, y) in [
            (bb.x_min, bb.y_min),
            (bb.x_max, bb.y_min),
            (bb.x_min, bb.y_max),
            (bb.x_max, bb.y_max),
        ] {
            out.add(self.map(x, y));
        }
        out
    }
}

/// A box in device pixels (`f32`), empty when `x0 > x1`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Bounds {
    const EMPTY: Self = Self {
        x0: f32::MAX,
        y0: f32::MAX,
        x1: f32::MIN,
        y1: f32::MIN,
    };

    fn add(&mut self, (x, y): (f32, f32)) {
        self.x0 = self.x0.min(x);
        self.y0 = self.y0.min(y);
        self.x1 = self.x1.max(x);
        self.y1 = self.y1.max(y);
    }

    fn is_empty(self) -> bool {
        self.x0 > self.x1 || self.y0 > self.y1
    }

    fn and(self, o: Self) -> Self {
        Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }

    fn or(self, o: Self) -> Self {
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
}

/// The colour glyph `id` of `face` at `size` pixels per em, placed `sub` sixteenths of a pixel across, its foreground
/// (the text's colour, palette entry `0xFFFF`) `fg`: `None` when it is not a colour glyph, an empty mask when it
/// draws nothing or would be too big.
pub(super) fn paint(face: &FontRef<'_>, id: u32, size: f32, sub: f32, fg: Color) -> Option<Mask> {
    let glyph = face.color_glyphs().get(GlyphId::new(id))?;
    let upem = f32::from(
        face.metrics(Size::unscaled(), LocationRef::default())
            .units_per_em
            .max(1),
    );
    let s = size / upem;
    // Font units, `y` up, to device pixels, `y` down, from the glyph's place.
    let base = Affine([s, 0.0, 0.0, -s, sub, 0.0]);
    let location = LocationRef::default();
    // Where it paints: round every outline it fills through, within the clip boxes it goes through (`skrifa` opens the
    // glyph's own clip box first), as `glifo` finds it.
    let mut reach = Reach {
        transforms: vec![base],
        clips: Vec::new(),
        face,
        found: Bounds::EMPTY,
    };
    glyph.paint(location, &mut reach).ok()?;
    let area = reach.found;
    if area.is_empty() || area.x1 - area.x0 > LARGEST || area.y1 - area.y0 > LARGEST {
        return Some(Mask::default());
    }
    let (left, top) = (floor(area.x0) - 1, floor(area.y0) - 1);
    let (w, h) = (
        (floor(area.x1) + 2 - left) as u32,
        (floor(area.y1) + 2 - top) as u32,
    );
    let palette: Vec<Rgba> = face
        .color_palettes()
        .get(0)
        .map(|p| {
            p.colors()
                .iter()
                .map(|c| premul([c.red, c.green, c.blue, c.alpha], 1.0))
                .collect()
        })
        .unwrap_or_default();
    let n = w as usize * h as usize;
    let mut p = Painter {
        face,
        transforms: vec![base],
        clips: Vec::new(),
        layers: vec![(vec![[0.0; 4]; n], CompositeMode::SrcOver)],
        palette,
        fg: premul([fg.r, fg.g, fg.b, fg.a], 1.0),
        left,
        top,
        w,
        h,
        room: Rooms::default(),
    };
    glyph.paint(location, &mut p).ok()?;
    // A font that leaves layers open (a cycle) gets them put together all the same.
    while p.layers.len() > 1 {
        p.pop_layer();
    }
    let picture = &p.layers[0].0;
    let mut alpha = Vec::with_capacity(n);
    let mut colors = Vec::with_capacity(n);
    for c in picture {
        let a = c[3].clamp(0.0, 1.0);
        let straight = |v: f32| {
            if a <= 0.0 { 0 } else { to_u8(v / a) }
        };
        alpha.push(to_u8(a));
        colors.push(Color::rgba(
            straight(c[0]),
            straight(c[1]),
            straight(c[2]),
            255,
        ));
    }
    Some(Mask {
        left,
        top,
        w,
        h,
        alpha,
        colors,
        serial: 0,
    })
}

/// The first pass: the box of everything the glyph fills.
struct Reach<'a> {
    transforms: Vec<Affine>,
    /// The boxes of the clips open, each within the one before.
    clips: Vec<Bounds>,
    face: &'a FontRef<'a>,
    found: Bounds,
}

impl Reach<'_> {
    fn now(&self) -> Affine {
        self.transforms
            .last()
            .copied()
            .unwrap_or(Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]))
    }

    fn clip(&mut self, b: Bounds) {
        let b = self.clips.last().map_or(b, |&c| c.and(b));
        self.clips.push(b);
    }
}

impl ColorPainter for Reach<'_> {
    fn push_transform(&mut self, t: Transform) {
        let m = self.now().then(t);
        self.transforms.push(m);
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, id: GlyphId) {
        let mut pen = Outline::new(self.now());
        draw_outline(self.face, id, &mut pen);
        self.clip(pen.bounds);
    }

    fn push_clip_box(&mut self, bb: BoundingBox<f32>) {
        let b = self.now().bounds(bb);
        self.clip(b);
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, _: Brush<'_>) {
        if let Some(&c) = self.clips.last()
            && !c.is_empty()
        {
            self.found = self.found.or(c);
        }
    }

    fn push_layer(&mut self, _: CompositeMode) {}
}

/// Buffers used again from one clip to the next.
#[derive(Default)]
struct Rooms {
    coverage: Vec<Vec<f32>>,
    layers: Vec<Vec<Rgba>>,
}

/// The second pass: the paint worked out on the glyph's pixels.
struct Painter<'a> {
    face: &'a FontRef<'a>,
    transforms: Vec<Affine>,
    /// The coverage of each clip open (each already within the one before), a value a pixel.
    clips: Vec<Vec<f32>>,
    /// The picture and the layers open on it, each with the mode it is put on the one under it by.
    layers: Vec<(Vec<Rgba>, CompositeMode)>,
    palette: Vec<Rgba>,
    fg: Rgba,
    left: i32,
    top: i32,
    w: u32,
    h: u32,
    room: Rooms,
}

impl Painter<'_> {
    fn now(&self) -> Affine {
        self.transforms
            .last()
            .copied()
            .unwrap_or(Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]))
    }

    fn n(&self) -> usize {
        self.w as usize * self.h as usize
    }

    /// Opens a clip of the outline `cmds` (in units of [`fill::SUB`], from the glyph's place).
    fn clip_outline(&mut self, cmds: &[PathCmd]) {
        let n = self.n();
        let mut cov = self.room.coverage.pop().unwrap_or_default();
        cov.clear();
        cov.resize(n, 0.0);
        if let Ok(outline) = fill::Outline::fill_units(cmds) {
            let (x0, y0) = (i64::from(self.left), i64::from(self.top));
            let w = self.w as usize;
            let _ = fill::rasterize(
                &outline,
                fill::Rule::NonZero,
                (x0, y0, x0 + i64::from(self.w), y0 + i64::from(self.h)),
                |y, x, run| {
                    let at = (y - y0) as usize * w + (x - x0) as usize;
                    match run {
                        fill::Run::Solid(k) => cov[at..at + k].fill(1.0),
                        fill::Run::Edge(a) => {
                            for (c, &v) in cov[at..at + a.len()].iter_mut().zip(a) {
                                *c = f32::from(v) / 255.0;
                            }
                        }
                    }
                },
            );
        }
        if let Some(outer) = self.clips.last() {
            for (c, o) in cov.iter_mut().zip(outer) {
                *c *= o;
            }
        }
        self.clips.push(cov);
    }

    /// A palette entry at `alpha` (`0xFFFF`: the foreground).
    fn entry(&self, index: u16, alpha: f32) -> Rgba {
        let c = if index == 0xFFFF {
            self.fg
        } else {
            self.palette
                .get(usize::from(index))
                .copied()
                .unwrap_or([0.0, 0.0, 0.0, 1.0])
        };
        c.map(|v| v * alpha)
    }

    /// The colour line of `stops`, as Vello takes it: a stop at 0 and at 1 added where missing (the first and last
    /// colours), and of several stops at 1 only the last.
    fn line(&self, stops: &[ColorStop]) -> Vec<(f32, Rgba)> {
        let mut line: Vec<(f32, Rgba)> = stops
            .iter()
            .map(|s| (s.offset, self.entry(s.palette_index, s.alpha)))
            .collect();
        let (first, last) = (line[0], line[line.len() - 1]);
        if first.0 != 0.0 {
            line.insert(0, (0.0, first.1));
        }
        if last.0 != 1.0 {
            line.push((1.0, last.1));
        }
        while line.len() > 2 && (line[line.len() - 2].0 - 1.0).abs() < 1e-6 {
            line.remove(line.len() - 2);
        }
        line
    }

    /// Fills the clip with `paint` (a colour at each pixel's middle, in the paint's own space).
    fn fill_with(&mut self, paint: impl Fn(f32, f32) -> Rgba) {
        let Some(back) = self.now().invert() else {
            return;
        };
        let (w, left, top) = (self.w as usize, self.left as f32, self.top as f32);
        let Some((layer, _)) = self.layers.last_mut() else {
            return;
        };
        let clip = self.clips.last();
        for (i, px) in layer.iter_mut().enumerate() {
            let cov = clip.map_or(1.0, |c| c[i]);
            if cov <= 0.0 {
                continue;
            }
            let (x, y) = (left + (i % w) as f32 + 0.5, top + (i / w) as f32 + 0.5);
            let (u, v) = back.map(x, y);
            let src = paint(u, v).map(|c| c * cov);
            let keep = 1.0 - src[3];
            for k in 0..4 {
                px[k] = src[k] + px[k] * keep;
            }
        }
    }
}

impl ColorPainter for Painter<'_> {
    fn push_transform(&mut self, t: Transform) {
        let m = self.now().then(t);
        self.transforms.push(m);
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, id: GlyphId) {
        let mut pen = Outline::new(self.now());
        draw_outline(self.face, id, &mut pen);
        self.clip_outline(&pen.cmds);
    }

    fn push_clip_box(&mut self, bb: BoundingBox<f32>) {
        let mut pen = Outline::new(self.now());
        pen.move_to(bb.x_min, bb.y_min);
        pen.line_to(bb.x_max, bb.y_min);
        pen.line_to(bb.x_max, bb.y_max);
        pen.line_to(bb.x_min, bb.y_max);
        pen.close();
        self.clip_outline(&pen.cmds);
    }

    fn pop_clip(&mut self) {
        if let Some(c) = self.clips.pop() {
            self.room.coverage.push(c);
        }
    }

    fn fill(&mut self, brush: Brush<'_>) {
        match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => {
                let c = self.entry(palette_index, alpha);
                self.fill_with(|_, _| c);
            }
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => {
                if color_stops.is_empty() {
                    return;
                }
                let line = self.line(color_stops);
                let (dx, dy) = (p1.x - p0.x, p1.y - p0.y);
                let len2 = dx * dx + dy * dy;
                if line.len() == 1 || len2 == 0.0 {
                    let c = line[0].1;
                    self.fill_with(|_, _| c);
                    return;
                }
                self.fill_with(|u, v| {
                    let t = ((u - p0.x) * dx + (v - p0.y) * dy) / len2;
                    at(&line, extend, t)
                });
            }
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => {
                if color_stops.is_empty() {
                    return;
                }
                let line = self.line(color_stops);
                // (Vello fills a gradient whose second circle has no radius with its first colour; here it is the
                // cone it is, shrinking to that point.)
                if line.len() == 1 {
                    let c = line[0].1;
                    self.fill_with(|_, _| c);
                    return;
                }
                // The two-point conical gradient: the largest `t` whose circle (centre and radius from the first to
                // the second, `r` not below 0) goes through the point.
                let (cdx, cdy, dr) = (c1.x - c0.x, c1.y - c0.y, r1 - r0);
                let a = cdx * cdx + cdy * cdy - dr * dr;
                self.fill_with(|u, v| {
                    let (px, py) = (u - c0.x, v - c0.y);
                    let b = px * cdx + py * cdy + r0 * dr;
                    let c = px * px + py * py - r0 * r0;
                    let t = if a.abs() < 1e-6 * (cdx * cdx + cdy * cdy + dr * dr).max(1e-12) {
                        if b == 0.0 {
                            return [0.0; 4];
                        }
                        c / (2.0 * b)
                    } else {
                        let disc = b * b - a * c;
                        if disc < 0.0 {
                            return [0.0; 4];
                        }
                        let root = sqrt(disc);
                        let (t1, t2) = ((b + root) / a, (b - root) / a);
                        let (hi, lo) = if t1 > t2 { (t1, t2) } else { (t2, t1) };
                        if r0 + hi * dr >= 0.0 {
                            hi
                        } else if r0 + lo * dr >= 0.0 {
                            lo
                        } else {
                            return [0.0; 4];
                        }
                    };
                    if r0 + t * dr < 0.0 {
                        return [0.0; 4];
                    }
                    at(&line, extend, t)
                });
            }
            Brush::SweepGradient {
                c0,
                start_angle,
                mut end_angle,
                color_stops,
                extend,
            } => {
                if color_stops.is_empty() {
                    return;
                }
                let line = self.line(color_stops);
                if line.len() == 1 {
                    let c = line[0].1;
                    self.fill_with(|_, _| c);
                    return;
                }
                if start_angle == end_angle {
                    // As Vello: a sweep of no angle is a hair wide.
                    end_angle += 0.01;
                }
                let span = end_angle - start_angle;
                self.fill_with(|u, v| {
                    // Clockwise in the font's space (`y` up), from the right, in degrees from 0 to 360: only that
                    // turn is drawn, whatever the angles say.
                    let deg = degrees(u - c0.x, -(v - c0.y));
                    at(&line, extend, (deg - start_angle) / span)
                });
            }
        }
    }

    fn push_layer(&mut self, mode: CompositeMode) {
        let mut layer = self.room.layers.pop().unwrap_or_default();
        layer.clear();
        layer.resize(self.n(), [0.0; 4]);
        self.layers.push((layer, mode));
    }

    fn pop_layer(&mut self) {
        if self.layers.len() < 2 {
            return;
        }
        let Some((src, mode)) = self.layers.pop() else {
            return;
        };
        if let Some((dst, _)) = self.layers.last_mut() {
            for (d, s) in dst.iter_mut().zip(&src) {
                *d = compose(*s, *d, mode);
            }
        }
        self.room.layers.push(src);
    }
}

/// Collects an outline in units of [`fill::SUB`] through an affine map, and the box of its points in pixels.
struct Outline {
    m: Affine,
    cmds: Vec<PathCmd>,
    bounds: Bounds,
}

impl Outline {
    fn new(m: Affine) -> Self {
        Self {
            m,
            cmds: Vec::new(),
            bounds: Bounds::EMPTY,
        }
    }

    fn pt(&mut self, x: f32, y: f32) -> Point {
        let (x, y) = self.m.map(x, y);
        self.bounds.add((x, y));
        let s = fill::SUB as f32;
        let round = |v: f32| floor(v * s + 0.5).clamp(-(1 << 28), 1 << 28);
        Point::new(round(x), round(y))
    }
}

impl OutlinePen for Outline {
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

/// Draws glyph `id`'s outline, in font units, into `pen` (nothing when it has none).
fn draw_outline(face: &FontRef<'_>, id: GlyphId, pen: &mut Outline) {
    if let Some(g) = face.outline_glyphs().get(id) {
        let _ = g.draw(
            DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
            pen,
        );
    }
}

/// The colour of `line` at `t`, extended past 0 and 1 by `extend`.
fn at(line: &[(f32, Rgba)], extend: Extend, t: f32) -> Rgba {
    if !t.is_finite() {
        return [0.0; 4];
    }
    let t = match extend {
        Extend::Repeat => t - floor_f(t),
        Extend::Reflect => {
            let m = t - 2.0 * floor_f(t / 2.0);
            if m > 1.0 { 2.0 - m } else { m }
        }
        _ => t.clamp(0.0, 1.0),
    };
    let last = line.len() - 1;
    if t <= line[0].0 {
        return line[0].1;
    }
    if t >= line[last].0 {
        return line[last].1;
    }
    // The last stop at or before `t`: of stops at one place, the later wins past it.
    let mut i = 0;
    while i + 1 < last && line[i + 1].0 <= t {
        i += 1;
    }
    let ((o0, c0), (o1, c1)) = (line[i], line[i + 1]);
    let f = if o1 > o0 { (t - o0) / (o1 - o0) } else { 1.0 };
    [0, 1, 2, 3].map(|k| c0[k] + (c1[k] - c0[k]) * f)
}

/// `src` put on `dst` by `mode` (both premultiplied): the Porter-Duff operators, and the mixes over (W3C's
/// compositing and blending).
fn compose(src: Rgba, dst: Rgba, mode: CompositeMode) -> Rgba {
    let (sa, da) = (src[3], dst[3]);
    let pd = |fa: f32, fb: f32| [0, 1, 2, 3].map(|k| src[k] * fa + dst[k] * fb);
    match mode {
        CompositeMode::Clear => [0.0; 4],
        CompositeMode::Src => src,
        CompositeMode::Dest => dst,
        CompositeMode::SrcOver => pd(1.0, 1.0 - sa),
        CompositeMode::DestOver => pd(1.0 - da, 1.0),
        CompositeMode::SrcIn => pd(da, 0.0),
        CompositeMode::DestIn => pd(0.0, sa),
        CompositeMode::SrcOut => pd(1.0 - da, 0.0),
        CompositeMode::DestOut => pd(0.0, 1.0 - sa),
        CompositeMode::SrcAtop => pd(da, 1.0 - sa),
        CompositeMode::DestAtop => pd(1.0 - da, sa),
        CompositeMode::Xor => pd(1.0 - da, 1.0 - sa),
        CompositeMode::Plus => pd(1.0, 1.0).map(|v| v.min(1.0)),
        mix => {
            // Straight colours to mix, then the mix where both are and each alone where the other is not.
            let straight = |c: Rgba| {
                if c[3] <= 0.0 {
                    [0.0; 3]
                } else {
                    [c[0] / c[3], c[1] / c[3], c[2] / c[3]]
                }
            };
            let (cs, cb) = (straight(src), straight(dst));
            let b = blend(cs, cb, mix);
            let both = sa * da;
            let mut out = [0.0; 4];
            for k in 0..3 {
                out[k] = src[k] * (1.0 - da) + dst[k] * (1.0 - sa) + both * b[k];
            }
            out[3] = sa + da - both;
            out
        }
    }
}

/// The mix `mode` of straight colours `cs` (the source) and `cb` (the backdrop).
fn blend(cs: [f32; 3], cb: [f32; 3], mode: CompositeMode) -> [f32; 3] {
    let each = |f: fn(f32, f32) -> f32| [f(cs[0], cb[0]), f(cs[1], cb[1]), f(cs[2], cb[2])];
    fn hard(s: f32, b: f32) -> f32 {
        if s <= 0.5 {
            b * 2.0 * s
        } else {
            let s = 2.0 * s - 1.0;
            b + s - b * s
        }
    }
    match mode {
        CompositeMode::Screen => each(|s, b| s + b - s * b),
        CompositeMode::Overlay => each(|s, b| hard(b, s)),
        CompositeMode::Darken => each(f32::min),
        CompositeMode::Lighten => each(f32::max),
        CompositeMode::ColorDodge => each(|s, b| {
            if b == 0.0 {
                0.0
            } else if s >= 1.0 {
                1.0
            } else {
                (b / (1.0 - s)).min(1.0)
            }
        }),
        CompositeMode::ColorBurn => each(|s, b| {
            if b >= 1.0 {
                1.0
            } else if s <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - b) / s).min(1.0)
            }
        }),
        CompositeMode::HardLight => each(hard),
        CompositeMode::SoftLight => each(|s, b| {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 {
                    ((16.0 * b - 12.0) * b + 4.0) * b
                } else {
                    sqrt(b)
                };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }),
        CompositeMode::Difference => each(|s, b| (b - s).abs()),
        CompositeMode::Exclusion => each(|s, b| b + s - 2.0 * b * s),
        CompositeMode::Multiply => each(|s, b| s * b),
        CompositeMode::HslHue => set_lum(set_sat(cs, sat(cb)), lum(cb)),
        CompositeMode::HslSaturation => set_lum(set_sat(cb, sat(cs)), lum(cb)),
        CompositeMode::HslColor => set_lum(cs, lum(cb)),
        CompositeMode::HslLuminosity => set_lum(cb, lum(cs)),
        _ => cs,
    }
}

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    let c = c.map(|v| v + d);
    // Back into 0 to 1, keeping the luminosity.
    let l = lum(c);
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    c.map(|v| {
        let mut v = v;
        if n < 0.0 {
            v = l + (v - l) * l / (l - n);
        }
        if x > 1.0 {
            v = l + (v - l) * (1.0 - l) / (x - l);
        }
        v
    })
}

fn sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    if x <= n {
        return [0.0; 3];
    }
    c.map(|v| (v - n) * s / (x - n))
}

/// A straight colour `c` (0 to 255) at `alpha`, premultiplied, 0 to 1.
fn premul(c: [u8; 4], alpha: f32) -> Rgba {
    let a = f32::from(c[3]) / 255.0 * alpha;
    [
        f32::from(c[0]) / 255.0 * a,
        f32::from(c[1]) / 255.0 * a,
        f32::from(c[2]) / 255.0 * a,
        a,
    ]
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// `v` rounded down (no `libm` here), within `i32`.
fn floor(v: f32) -> i32 {
    if v.is_nan() {
        return 0;
    }
    let t = v.clamp(-2.0e9, 2.0e9) as i32;
    if (t as f32) > v { t - 1 } else { t }
}

/// `v` rounded down, as a float.
fn floor_f(v: f32) -> f32 {
    floor(v) as f32
}

/// The square root (no `libm` here): a guess from the bits, then Newton's steps.
fn sqrt(v: f32) -> f32 {
    if v <= 0.0 || !v.is_finite() {
        return if v.is_infinite() { v } else { 0.0 };
    }
    let mut r = f32::from_bits((v.to_bits() >> 1) + 0x1fbd_1df5);
    for _ in 0..4 {
        r = 0.5 * (r + v / r);
    }
    r
}

/// The angle of `(x, y)` from the right, towards `y`, in degrees from 0 to 360 (an `atan2` good to 1e-5 rad).
fn degrees(x: f32, y: f32) -> f32 {
    let (ax, ay) = (x.abs(), y.abs());
    if ax == 0.0 && ay == 0.0 {
        return 0.0;
    }
    let m = ax.min(ay) / ax.max(ay);
    let m2 = m * m;
    let a = m
        * (0.999_866
            + m2 * (-0.330_299_5 + m2 * (0.180_141 + m2 * (-0.085_133 + m2 * 0.020_835_1))));
    let first = if ay > ax {
        core::f32::consts::FRAC_PI_2 - a
    } else {
        a
    };
    let r = match (x >= 0.0, y >= 0.0) {
        (true, true) => first,
        (false, true) => core::f32::consts::PI - first,
        (false, false) => core::f32::consts::PI + first,
        (true, false) => 2.0 * core::f32::consts::PI - first,
    };
    r.to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_made_maths_is_libms() {
        for v in [0.0001f32, 0.25, 0.5, 2.0, 1234.5, 1e7] {
            assert!((sqrt(v) - v.sqrt()).abs() <= v.sqrt() * 1e-6, "{v}");
        }
        for k in 0..720 {
            let r = (k as f32 * 0.5).to_radians();
            let (x, y) = (3.0 * r.cos(), 3.0 * r.sin());
            let want = y.atan2(x).to_degrees().rem_euclid(360.0);
            let got = degrees(x, y);
            let d = (got - want).abs();
            assert!(d.min(360.0 - d) < 1e-3, "{k}: {got} {want}");
        }
        assert_eq!(floor(-0.5), -1);
        assert_eq!(floor(2.0), 2);
    }

    /// `a` and `b` alike to within float rounding.
    fn near(a: Rgba, b: Rgba) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    #[test]
    fn the_porter_duff_modes_are_their_factors_and_a_mix_over_nothing_is_the_source() {
        let (s, d) = ([0.4, 0.2, 0.0, 0.5], [0.0, 0.3, 0.6, 0.75]);
        let mode = |m| compose(s, d, m);
        assert!(near(mode(CompositeMode::SrcOver), [0.4, 0.35, 0.3, 0.875]));
        assert!(near(mode(CompositeMode::DestOut), [0.0, 0.15, 0.3, 0.375]));
        assert!((mode(CompositeMode::Xor)[3] - (0.5 * 0.25 + 0.75 * 0.5)).abs() < 1e-6);
        for mode in [
            CompositeMode::Multiply,
            CompositeMode::Screen,
            CompositeMode::HslHue,
            CompositeMode::SoftLight,
        ] {
            assert!(near(compose(s, [0.0; 4], mode), s), "{mode:?}");
        }
        // Multiply of two opaque colours is their product.
        let opaque = ([0.5, 1.0, 0.2, 1.0], [0.5, 0.5, 1.0, 1.0]);
        let m = compose(opaque.0, opaque.1, CompositeMode::Multiply);
        assert!(near(m, [0.25, 0.5, 0.2, 1.0]), "{m:?}");
    }

    #[test]
    fn a_colour_line_pads_repeats_and_reflects() {
        let line = [(0.0, [0.0; 4]), (1.0, [1.0; 4])];
        assert_eq!(at(&line, Extend::Pad, 1.5)[0], 1.0);
        assert_eq!(at(&line, Extend::Pad, -0.5)[0], 0.0);
        assert!((at(&line, Extend::Repeat, 1.25)[0] - 0.25).abs() < 1e-6);
        assert!((at(&line, Extend::Reflect, 1.25)[0] - 0.75).abs() < 1e-6);
        assert!((at(&line, Extend::Reflect, -0.25)[0] - 0.25).abs() < 1e-6);
        // Two stops at one place: past it, the later.
        let hard = [
            (0.0, [0.0; 4]),
            (0.5, [0.0; 4]),
            (0.5, [1.0; 4]),
            (1.0, [1.0; 4]),
        ];
        assert_eq!(at(&hard, Extend::Pad, 0.6)[0], 1.0);
        assert_eq!(at(&hard, Extend::Pad, 0.4)[0], 0.0);
    }
}
