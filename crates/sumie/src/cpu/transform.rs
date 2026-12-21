//! Drawing under an affine transform that is more than a move by whole pixels (`alloc` only).
//!
//! Boxes, circles, shapes, paths and strokes are outlines in user space whose points are mapped through the transform
//! before they are filled, so their edges are exact at any scale or turn. Text, images, gradients, shaders and shadows
//! are drawn as they are into a scratch picture (premultiplied RGBA8, user pixels), which is then sampled through the
//! inverse transform, bilinear, inside the clip: sharp under a turn or a scale down, soft under a scale up. Oversized
//! immutable images compute the same scratch pixels on demand, without materializing the whole source footprint.

use alloc::vec::Vec;
use core::fmt::Debug;

use embedded_graphics::prelude::DrawTarget;
use fusuma_render::{
    Affine, Border, Color, Error, Gradient, Image, PathCmd, Point, Rect, Renderer, Shader, Shape,
    TextStyle, Uniforms, effects::Shadow,
};

use super::{Blend, Embedded, Frame32, Pixel, px};
use crate::raster::{fill, shape};

/// The scratch a transformed drawing is made in.
type Scratch = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

/// The widest or tallest materialized scratch picture, in pixels. Oversized immutable images
/// use a virtual scratch; other scratch-dependent drawings remain cut to this limit.
const MOST: i64 = 4096;

/// Maximum number of source texels checked for the constant-image fast path.
const UNIFORM_IMAGE_PIXELS: u64 = 256;

/// Where a point of the outline (units of 1/256 px) goes under `xf`.
pub(super) fn map_units(xf: Affine, (x, y): (i64, i64)) -> (i64, i64) {
    let u = fill::SUB as f32;
    let (dx, dy) = xf.apply((x as f32 / u, y as f32 / u));
    let c = |v: f32| (v * u).clamp(i32::MIN as f32, i32::MAX as f32) as i64;
    (c(dx), c(dy))
}

/// The source rectangle corners in 1/256-pixel units, without narrowing them before a transform.
fn edge_units(rect: Rect) -> [(i64, i64); 4] {
    let (x0, y0) = (i64::from(rect.x), i64::from(rect.y));
    let (x1, y1) = (x0 + i64::from(rect.w), y0 + i64::from(rect.h));
    [
        (x0 * fill::SUB, y0 * fill::SUB),
        (x1 * fill::SUB, y0 * fill::SUB),
        (x1 * fill::SUB, y1 * fill::SUB),
        (x0 * fill::SUB, y1 * fill::SUB),
    ]
}

/// Maps a rectangle before narrowing its source coordinates to the filler's i32 units.
fn wide_edge_in(out: &mut fill::Outline, rect: Rect, xf: Affine) -> Result<(), fill::TooComplex> {
    if rect.is_empty() {
        out.clear();
        return Ok(());
    }
    let point = |p| {
        let (x, y) = map_units(xf, p);
        let narrow = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        Point::new(narrow(x), narrow(y))
    };
    let [a, b, c, d] = edge_units(rect).map(point);
    out.fill_units_in(&[
        PathCmd::MoveTo(a),
        PathCmd::LineTo(b),
        PathCmd::LineTo(c),
        PathCmd::LineTo(d),
        PathCmd::Close,
    ])
}

/// The exact mapped image edge, shared by scratch sampling and clip-first solid images.
fn image_edge_in(out: &mut fill::Outline, rect: Rect, xf: Affine) -> Result<(), fill::TooComplex> {
    let wide = edge_units(rect)
        .iter()
        .any(|&(x, y)| i32::try_from(x).is_err() || i32::try_from(y).is_err());
    if wide {
        wide_edge_in(out, rect, xf)
    } else {
        shape::outline_in(out, rect, Shape::Rect, (0, 0), None)?;
        out.map(|p| map_units(xf, p));
        Ok(())
    }
}

/// The inverse of `xf`, if it has one.
fn inverse(xf: Affine) -> Option<Affine> {
    let [a, b, c, d, e, f] = xf.0;
    let det = a * d - b * c;
    if !det.is_finite() || det.abs() < 1e-9 {
        return None;
    }
    let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
    Some(Affine([
        ia,
        ib,
        ic,
        id,
        -(ia * e + ic * f),
        -(ib * e + id * f),
    ]))
}

/// The bounding box, in whole pixels, of `rect` under `xf`.
fn bounds(xf: Affine, rect: Rect) -> Rect {
    let (x0, y0) = (rect.x as f32, rect.y as f32);
    // Add in integer space before rounding to f32: large negative origins and large
    // positive extents can otherwise cancel away a visible far edge.
    let (x1, y1) = (
        (i64::from(rect.x) + i64::from(rect.w)) as f32,
        (i64::from(rect.y) + i64::from(rect.h)) as f32,
    );
    let pts = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|p| xf.apply(p));
    let lo = |f: fn(&(f32, f32)) -> f32| pts.iter().map(f).fold(f32::MAX, f32::min);
    let hi = |f: fn(&(f32, f32)) -> f32| pts.iter().map(f).fold(f32::MIN, f32::max);
    let c = |v: f32| v.clamp(i32::MIN as f32 / 2.0, i32::MAX as f32 / 2.0) as i64;
    let (bx0, by0) = (
        c(lo(|p| p.0)).saturating_sub(1),
        c(lo(|p| p.1)).saturating_sub(1),
    );
    let (bx1, by1) = (c(hi(|p| p.0)) + 2, c(hi(|p| p.1)) + 2);
    Rect::new(
        bx0 as i32,
        by0 as i32,
        (bx1 - bx0).max(0) as u32,
        (by1 - by0).max(0) as u32,
    )
}

/// `rect` grown by `by` on every side.
fn grown(rect: Rect, by: u32) -> Rect {
    let by = by.min(1 << 20);
    Rect::new(
        rect.x.saturating_sub(by as i32),
        rect.y.saturating_sub(by as i32),
        rect.w.saturating_add(2 * by),
        rect.h.saturating_add(2 * by),
    )
}

/// How far a shadow reaches past its box.
fn reach(s: Shadow) -> u32 {
    s.blur
        .saturating_add(s.spread.unsigned_abs())
        .saturating_add(s.offset.0.unsigned_abs().max(s.offset.1.unsigned_abs()))
        .saturating_add(1)
}

/// Where a layer the GPU engine draws alone lies, in device pixels: its area (the group is drawn there, as far past the
/// clip as it reaches), the device box of what was pushed, and the part of the area inside the clip, where it is put
/// back.
#[cfg(feature = "gpu")]
#[derive(Clone, Copy, Debug)]
pub(crate) struct AloneArea {
    pub(crate) area: Rect,
    pub(crate) device: Rect,
    pub(crate) put: Rect,
}

impl<P: Pixel, T: DrawTarget<Color = P> + Blend<P>, L: AsRef<[P::Stored]> + AsMut<[P::Stored]>>
    Embedded<T, L>
where
    T::Error: Debug,
{
    /// The transform from user space to device pixels: set when it is more than a move by whole pixels.
    pub(super) const fn xf(&self) -> Option<Affine> {
        self.state.xf
    }

    /// For the GPU engine, which mixes the group back itself: opens a layer (`push_layer_blend`) that keeps nothing, so
    /// that it ends with nothing to do here. The area the GPU mixes (device pixels), or `None` when there is nothing to
    /// mix (the group at full strength in the normal mode, or no area).
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_push_layer(
        &mut self,
        rect: Rect,
        alpha: u8,
        mode: fusuma_render::BlendMode,
    ) -> Result<Option<Rect>, Error<T::Error>> {
        let rect = match self.xf() {
            Some(xf) => Self::xf_area(xf, rect),
            None => rect,
        };
        let slot = self.layer_depth;
        if slot >= super::LAYER_DEPTH {
            return Err(Error::StackFull);
        }
        self.layer_depth += 1;
        let area = rect
            .translate(self.state.tx, self.state.ty)
            .intersect(&self.state.clip);
        self.layers[slot] = super::Layer {
            area,
            alpha,
            ..super::Layer::default()
        };
        let plain = alpha == 255 && mode == fusuma_render::BlendMode::Normal;
        Ok((!plain && !area.is_empty()).then_some(area))
    }

    /// For the GPU engine: the clip's box and the move from user space to device pixels.
    #[cfg(feature = "gpu")]
    pub(crate) const fn gpu_clip(&self) -> (Rect, (i32, i32)) {
        (self.state.clip, (self.state.tx, self.state.ty))
    }

    /// For the GPU engine: drops the transform past the translation, until the state is restored. The clips stay:
    /// they are in device pixels.
    #[cfg(feature = "gpu")]
    pub(crate) const fn gpu_untransform(&mut self) {
        self.state.xf = None;
    }

    /// For the GPU engine, which draws a group alone and puts it back itself: opens a layer as `push_alone` does (the
    /// clip set to its area) that keeps nothing here. Its area, the device box of `rect` and the part of the area inside
    /// the clip, where the group is put back (device pixels), or `None` when it has no area (a layer that does nothing
    /// is open).
    #[cfg(feature = "gpu")]
    pub(crate) fn gpu_push_alone(
        &mut self,
        rect: Rect,
        alone: super::Alone,
    ) -> Result<Option<AloneArea>, Error<T::Error>> {
        let rect = match self.xf() {
            Some(xf) => Self::xf_area(xf, rect),
            None => rect,
        };
        let slot = self.layer_depth;
        if slot >= super::LAYER_DEPTH {
            return Err(Error::StackFull);
        }
        self.layer_depth += 1;
        let device = rect.translate(self.state.tx, self.state.ty);
        // A filter's group is drawn on an area as wide as the filter reaches past it, as `push_alone` draws it.
        let grow = match alone {
            super::Alone::Filter(f) => super::filter::gpu_reach(f).min(i32::MAX as u32 / 4) as i32,
            super::Alone::Compose(_) | super::Alone::Mask => 0,
        };
        let wide = Rect::new(
            device.x.saturating_sub(grow),
            device.y.saturating_sub(grow),
            device.w.saturating_add(2 * grow as u32),
            device.h.saturating_add(2 * grow as u32),
        );
        // Drawn as far past the clip as the filter reaches, the clip cutting only what it makes (`push_alone`).
        let area = wide.intersect(&self.clip_grown(grow as u32));
        self.layers[slot] = super::Layer {
            area,
            ..super::Layer::default()
        };
        if area.is_empty() {
            return Ok(None);
        }
        self.layers[slot].alone = Some(alone);
        self.layers[slot].clip = self.state.clip;
        let put = area.intersect(&self.state.clip);
        self.state.clip = area;
        Ok(Some(AloneArea { area, device, put }))
    }

    /// Takes `to` after what is set now: always, as a transform of the user space.
    pub(super) fn take_transform(&mut self, to: Affine) -> bool {
        let now = self
            .state
            .xf
            .unwrap_or_else(|| Affine::translate(self.state.tx as f32, self.state.ty as f32));
        let next = to.then(now);
        if next.0.iter().any(|v| !v.is_finite()) {
            return false;
        }
        match next.as_translation() {
            // Back to a whole-pixel move: the fast ways again.
            Some((tx, ty)) => {
                (self.state.tx, self.state.ty, self.state.xf) = (tx, ty, None);
            }
            // The move is in the transform now; the whole-pixel one is nothing, so what works in device pixels and adds
            // it (a layer's box, the clip) adds nothing.
            None => (self.state.tx, self.state.ty, self.state.xf) = (0, 0, Some(next)),
        }
        true
    }

    /// Fills `outline` (user space, units of 1/256 px) mapped through `xf` under `rule`.
    fn fill_mapped(
        &mut self,
        xf: Affine,
        sc: &mut fill::Scratch,
        rule: fill::Rule,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        if color.a == 0 {
            return Ok(());
        }
        sc.outline.map(|p| map_units(xf, p));
        self.coverage_in(&mut sc.rows, &sc.outline, rule, color)
    }

    pub(super) fn xf_path(
        &mut self,
        xf: Affine,
        path: &[PathCmd],
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        self.with_paths(|r, sc| {
            sc.outline
                .fill_in(path, (0, 0))
                .map_err(|_| Error::TooComplex)?;
            r.fill_mapped(xf, sc, fill::Rule::EvenOdd, color)
        })
    }

    /// An explicitly requested device-aligned stem. Decline before drawing unless the complete
    /// transform is a bounded translation; other transforms keep their legacy stroke.
    pub(super) fn stroke_axis_pixel_aligned(
        &mut self,
        from: Point,
        to: Point,
        width: u32,
        color: Color,
    ) -> Result<bool, Error<T::Error>> {
        let axis = (from.x == to.x) != (from.y == to.y);
        if !axis || width == 0 || !width.is_multiple_of(2) || width > super::MAX_STROKE {
            return Ok(false);
        }
        // Bounded input keeps all generated 1/256-pixel outline edges in i32 even after translation.
        const POINT_LIMIT: i64 = 2_000_000;
        const TRANSLATION_LIMIT: f32 = 1_000_000.0;
        if [from.x, from.y, to.x, to.y]
            .into_iter()
            .any(|v| i64::from(v).abs() > POINT_LIMIT)
        {
            return Ok(false);
        }
        let xf = self
            .xf()
            .unwrap_or_else(|| Affine::translate(self.state.tx as f32, self.state.ty as f32));
        let [a, b, c, d, tx, ty] = xf.0;
        if [a, b, c, d] != [1.0, 0.0, 0.0, 1.0]
            || !tx.is_finite()
            || !ty.is_finite()
            || tx.abs() > TRANSLATION_LIMIT
            || ty.abs() > TRANSLATION_LIMIT
        {
            return Ok(false);
        }
        if color.a == 0 {
            return Ok(true);
        }
        // The legacy center is an integer + 1/2 + translation. Rounding that to the nearest
        // integer with ties toward negative infinity is integer + ceil(translation). Calculate
        // ceil before quantization, or tiny positive offsets would incorrectly round down at a tie.
        // Bounded translations keep their integer part exactly representable in f32.
        let aligned = |v: f32| {
            let whole = v as i64;
            (whole + i64::from(v > whole as f32)) * fill::SUB - fill::SUB / 2
        };
        let (dx, dy) = (aligned(tx), aligned(ty));
        let path = [PathCmd::MoveTo(from), PathCmd::LineTo(to)];
        self.with_paths(|r, sc| {
            sc.outline
                .stroke_in(&path, width, (0, 0))
                .map_err(|_| Error::TooComplex)?;
            sc.outline.map(|(x, y)| (x + dx, y + dy));
            r.coverage_in(&mut sc.rows, &sc.outline, fill::Rule::NonZero, color)
        })?;
        Ok(true)
    }

    pub(super) fn xf_stroke(
        &mut self,
        xf: Affine,
        path: &[PathCmd],
        width: u32,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        if width == 0 {
            return Ok(());
        }
        self.with_paths(|r, sc| {
            sc.outline
                .stroke_in(path, width, (0, 0))
                .map_err(|_| Error::TooComplex)?;
            r.fill_mapped(xf, sc, fill::Rule::NonZero, color)
        })
    }

    pub(super) fn xf_stroke_style(
        &mut self,
        xf: Affine,
        path: &[PathCmd],
        style: &fusuma_render::StrokeStyle<'_>,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        self.with_paths(|r, sc| {
            sc.outline
                .stroke_style_in(path, style, (0, 0))
                .map_err(|_| Error::TooComplex)?;
            r.fill_mapped(xf, sc, fill::Rule::NonZero, color)
        })
    }

    pub(super) fn xf_shape(
        &mut self,
        xf: Affine,
        rect: Rect,
        shape: Shape,
        ring: Option<u32>,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        let rule = if ring.is_some() {
            fill::Rule::EvenOdd
        } else {
            fill::Rule::NonZero
        };
        self.with_paths(|r, sc| {
            shape::outline_in(&mut sc.outline, rect, shape, (0, 0), ring)
                .map_err(|_| Error::TooComplex)?;
            r.fill_mapped(xf, sc, rule, color)
        })
    }

    pub(super) fn xf_circle(
        &mut self,
        xf: Affine,
        center: Point,
        radius: u32,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        // The disc as drawn untransformed: a square of side `2r + 1` round the centre pixel, as round as it can be.
        let side = radius.saturating_mul(2).saturating_add(1);
        let r = radius as i32;
        let rect = Rect::new(
            center.x.saturating_sub(r),
            center.y.saturating_sub(r),
            side,
            side,
        );
        self.xf_shape(xf, rect, Shape::Circle, None, color)
    }

    /// Opens a clip by `outline` (user space, units of 1/256 px) mapped through `xf`, under `rule`.
    fn xf_clip(
        &mut self,
        xf: Affine,
        sc: &mut fill::Scratch,
        rule: fill::Rule,
    ) -> Result<(), Error<T::Error>> {
        sc.outline.map(|p| map_units(xf, p));
        self.clip_by(|bounds, put| {
            fill::rasterize_in(
                &mut sc.rows,
                &sc.outline,
                rule,
                bounds,
                |y, x, run| match run {
                    fill::Run::Solid(n) => put(y, x, &[255; 1][..], n),
                    fill::Run::Edge(a) => put(y, x, a, 0),
                },
            )
            .map_err(|_| Error::TooComplex)
        })
    }

    pub(super) fn xf_clip_shape(
        &mut self,
        xf: Affine,
        rect: Rect,
        shape: Shape,
    ) -> Result<(), Error<T::Error>> {
        self.with_paths(|r, sc| {
            shape::outline_in(&mut sc.outline, rect, shape, (0, 0), None)
                .map_err(|_| Error::TooComplex)?;
            r.xf_clip(xf, sc, fill::Rule::NonZero)
        })
    }

    pub(super) fn xf_clip_path(
        &mut self,
        xf: Affine,
        path: &[PathCmd],
    ) -> Result<(), Error<T::Error>> {
        self.with_paths(|r, sc| {
            sc.outline
                .fill_in(path, (0, 0))
                .map_err(|_| Error::TooComplex)?;
            r.xf_clip(xf, sc, fill::Rule::EvenOdd)
        })
    }

    /// Draws with `draw` as it is, over `user` (user space), into a scratch picture, then puts that through `xf` inside
    /// the clip.
    ///
    /// With `edge`, what is drawn fills that box (an image, a gradient): the scratch is read clamped to its edge, and the
    /// edge is the exact one of the box mapped through `xf`, not half a scratch pixel of blur.
    pub(super) fn through_scratch(
        &mut self,
        xf: Affine,
        user: Rect,
        edge: Option<Rect>,
        draw: impl FnOnce(&mut Scratch) -> Result<(), Error<core::convert::Infallible>>,
    ) -> Result<(), Error<T::Error>> {
        let Some(inv) = inverse(xf) else {
            return Ok(());
        };
        let clip = self.state.clip;
        if clip.is_empty() || user.is_empty() {
            return Ok(());
        }
        // Only the part of `user` that can land inside the clip is drawn.
        let seen = bounds(inv, clip).intersect(&user);
        if seen.is_empty() {
            return Ok(());
        }
        let (w, h) = (i64::from(seen.w).min(MOST), i64::from(seen.h).min(MOST));
        // The room kept from the last time, cleared to this size (it grows only for a bigger one).
        let [mut px, mut room] = core::mem::take(&mut self.scratch);
        let n = (w * h) as usize;
        px.clear();
        px.resize(n, 0);
        room.clear();
        room.resize(n, 0);
        let frame = Frame32::new(w as u16, h as u16, px).ok_or(Error::TooComplex)?;
        // Lend the path room too: constructing it on every transformed draw zeroes and allocates about 44 KiB.
        let mut scratch = Scratch::with_path_room(frame, room, self.paths.take());
        #[cfg(feature = "fonts")]
        scratch.set_fonts(self.fonts);
        // The text caches are lent, so text under a transform is the same text, and nothing is made again.
        #[cfg(feature = "text")]
        {
            scratch.glyphs = core::mem::take(&mut self.glyphs);
            scratch.run_time_text = self.run_time_text;
        }
        let result = self.scratch_onto(xf, inv, seen, (w, h), edge, &mut scratch, draw);
        #[cfg(feature = "text")]
        {
            self.glyphs = core::mem::take(&mut scratch.glyphs);
        }
        self.paths = scratch.paths.take();
        let room = core::mem::take(&mut scratch.store);
        self.scratch = [scratch.into_target().into_pixels(), room];
        result
    }

    /// The body of [`through_scratch`](Self::through_scratch): draws into `scratch` and puts it through `xf`.
    #[allow(clippy::too_many_arguments)]
    fn scratch_onto(
        &mut self,
        xf: Affine,
        inv: Affine,
        seen: Rect,
        (w, h): (i64, i64),
        edge: Option<Rect>,
        scratch: &mut Scratch,
        draw: impl FnOnce(&mut Scratch) -> Result<(), Error<core::convert::Infallible>>,
    ) -> Result<(), Error<T::Error>> {
        let clip = self.state.clip;
        scratch
            .translate(-seen.x, -seen.y)
            .map_err(|_| Error::TooComplex)?;
        match draw(scratch) {
            Ok(()) | Err(Error::TooComplex) => {}
            Err(e) => return Err(map_err(e)),
        }
        let device = bounds(xf, seen).intersect(&clip);
        // The box's own coverage of each device pixel, where it has an edge.
        let (dw, dh) = (device.w as usize, device.h as usize);
        let mut inside = core::mem::take(&mut self.scratch_cover);
        inside.clear();
        if let Some(e) = edge {
            inside.resize(dw * dh, 0);
            let (x0, y0) = (i64::from(device.x), i64::from(device.y));
            scratch.with_paths(|_, sc| {
                image_edge_in(&mut sc.outline, e, xf).map_err(|_| Error::TooComplex)?;
                fill::rasterize_in(
                    &mut sc.rows,
                    &sc.outline,
                    fill::Rule::NonZero,
                    (x0, y0, x0 + dw as i64, y0 + dh as i64),
                    |y, x, run| {
                        let at = (y - y0) as usize * dw + (x - x0) as usize;
                        match run {
                            fill::Run::Solid(n) => inside[at..at + n].fill(255),
                            fill::Run::Edge(a) => inside[at..at + a.len()].copy_from_slice(a),
                        }
                    },
                )
                .map_err(|_| Error::TooComplex)
            })?;
        }
        let pixels = scratch.target().pixels();
        // Premultiplied 0xAARRGGBB at `(x, y)` of the scratch, nothing outside it.
        let clamp = edge.is_some();
        let at = |x: i64, y: i64| -> [u32; 4] {
            let (x, y) = if clamp {
                (x.clamp(0, w - 1), y.clamp(0, h - 1))
            } else {
                (x, y)
            };
            if x < 0 || y < 0 || x >= w || y >= h {
                return [0; 4];
            }
            let v = pixels[(y * w + x) as usize];
            [(v >> 16) & 255, (v >> 8) & 255, v & 255, v >> 24]
        };
        let result = self.scratch_sample_onto(xf, inv, seen, (w, h), edge.is_some(), &inside, at);
        self.scratch_cover = inside;
        result
    }

    /// Samples a virtual premultiplied scratch using the original global origin and phase.
    #[allow(clippy::too_many_arguments)]
    fn scratch_sample_onto(
        &mut self,
        xf: Affine,
        inv: Affine,
        seen: Rect,
        (w, h): (i64, i64),
        edge: bool,
        inside: &[u8],
        at: impl Fn(i64, i64) -> [u32; 4],
    ) -> Result<(), Error<T::Error>> {
        let device = bounds(xf, seen).intersect(&self.state.clip);
        let (sx, sy) = (seen.x as f32, seen.y as f32);
        let dw = device.w as usize;
        let mut cover = [0u8; 128];
        for y in device.y..device.bottom() {
            let mut x = device.x;
            while x < device.right() {
                let n = (device.right() - x).min(128) as usize;
                let part = self.clip_cover(i64::from(y), i64::from(x), &mut cover[..n]);
                if part == super::Cover::Nothing {
                    x += n as i32;
                    continue;
                }
                for (i, &c) in cover[..n].iter().enumerate() {
                    let mut k = if part == super::Cover::Full {
                        255
                    } else {
                        u32::from(c)
                    };
                    if edge {
                        let at = (y - device.y) as usize * dw + (x - device.x) as usize + i;
                        k = (k * u32::from(inside[at]) + 127) / 255;
                    }
                    if k == 0 {
                        continue;
                    }
                    let px_x = x + i as i32;
                    let (ux, uy) = inv.apply((px_x as f32 + 0.5, y as f32 + 0.5));
                    // Bilinear between the four scratch pixels round the point, in 256ths.
                    let (fx, fy) = (ux - sx - 0.5, uy - sy - 0.5);
                    if !(fx > -2.0 && fy > -2.0 && fx < w as f32 + 1.0 && fy < h as f32 + 1.0) {
                        continue;
                    }
                    // Rounded down: what an `as` cast does for numbers at or over 0, one less below.
                    let floor = |v: f32| (v as i64) - i64::from(v < 0.0 && v != (v as i64) as f32);
                    let (x0, y0) = (floor(fx), floor(fy));
                    let (tx, ty) = (
                        ((fx - x0 as f32) * 256.0) as u32,
                        ((fy - y0 as f32) * 256.0) as u32,
                    );
                    let (a, b, c, d) = (
                        at(x0, y0),
                        at(x0 + 1, y0),
                        at(x0, y0 + 1),
                        at(x0 + 1, y0 + 1),
                    );
                    let mut s = [0u32; 4];
                    for (j, v) in s.iter_mut().enumerate() {
                        let top = a[j] * (256 - tx) + b[j] * tx;
                        let bottom = c[j] * (256 - tx) + d[j] * tx;
                        *v = (top * (256 - ty) + bottom * ty + (1 << 15)) >> 16;
                    }
                    if s[3] == 0 {
                        continue;
                    }
                    // Back to a straight colour, put over at its alpha times the clip's coverage.
                    let un = |v: u32| ((v * 255 + s[3] / 2) / s[3]).min(255) as u8;
                    let color = Color::rgba(un(s[0]), un(s[1]), un(s[2]), 255);
                    let alpha = ((s[3].min(255) * k + 127) / 255) as u8;
                    self.blend_plain_one(px_x, y, alpha, px(color))?;
                }
                x += n as i32;
            }
        }
        Ok(())
    }

    pub(super) fn xf_text(
        &mut self,
        xf: Affine,
        text: &str,
        at: Point,
        style: &TextStyle,
    ) -> Result<(), Error<T::Error>> {
        // Avoid shaping/rasterizing when there is no visible clip, as through_scratch does.
        if self.state.clip.is_empty() {
            return Ok(());
        }
        let size = self.measure_text(text, style);
        let left = fusuma_render::left_edge(at.x, size.w, style.align);
        // Keep the existing conservative box for paths without ink metrics (bitmap,
        // atlas and icons). Runtime text may extend further than any fixed em margin.
        let user = grown(
            Rect::new(left, at.y, size.w, size.h.max(style.size)),
            style.size / 2 + 2,
        );
        #[cfg(feature = "text")]
        let user = if self.run_time_text {
            // Scratch is in user coordinates, before xf and its device-space clip.
            let ink = self.glyphs.ink_metrics(text, at, style, (0, 0));
            let rect = ink.and_then(|m| m.ink).and_then(|b| {
                Some(Rect::new(
                    i32::try_from(b.left).ok()?,
                    i32::try_from(b.top).ok()?,
                    u32::try_from(b.right.checked_sub(b.left)?).ok()?,
                    u32::try_from(b.bottom.checked_sub(b.top)?).ok()?,
                ))
            });
            rect.map_or(user, |ink| user.union(&ink))
        } else {
            user
        };
        self.through_scratch(xf, user, None, |s| s.draw_text(text, at, style))
    }

    /// Draws an oversized image box directly when all its bounded source texels
    /// are the same opaque colour. Every sampler and extend mode then reads the
    /// same value, and no filtered edge halo exists.
    fn xf_uniform_image(
        &mut self,
        xf: Affine,
        image: &Image<'_>,
        rect: Rect,
    ) -> Option<Result<(), Error<T::Error>>> {
        // Scan only when the inverse footprint exceeds the scratch limit.
        if u64::from(image.width()) * u64::from(image.height()) <= UNIFORM_IMAGE_PIXELS
            && let Some([r, g, b, 255]) = image.pixel(0, 0)
            && let Some(inv) = inverse(xf)
        {
            let seen = bounds(inv, self.state.clip).intersect(&rect);
            if (i64::from(seen.w) > MOST || i64::from(seen.h) > MOST)
                && (0..image.height())
                    .all(|y| (0..image.width()).all(|x| image.pixel(x, y) == Some([r, g, b, 255])))
            {
                return Some(self.with_paths(|this, scratch| {
                    image_edge_in(&mut scratch.outline, rect, xf).map_err(|_| Error::TooComplex)?;
                    this.coverage_in(
                        &mut scratch.rows,
                        &scratch.outline,
                        fill::Rule::NonZero,
                        Color::rgb(r, g, b),
                    )
                }));
            }
        }
        None
    }

    /// Samples immutable oversized image fills as a virtual scratch, without
    /// allocating or replaying a giant source rectangle. Each tap uses the same
    /// image sampler and transparent-RGBA blend as a real scratch pixel.
    fn xf_oversized_image(
        &mut self,
        xf: Affine,
        image: &Image<'_>,
        rect: Rect,
        place: Rect,
        extend: fusuma_render::Extend,
    ) -> Option<Result<(), Error<T::Error>>> {
        let inv = inverse(xf)?;
        let seen = bounds(inv, self.state.clip).intersect(&rect);
        if seen.is_empty() || (i64::from(seen.w) <= MOST && i64::from(seen.h) <= MOST) {
            return None;
        }
        if place.is_empty() || image.width() == 0 || image.height() == 0 {
            return Some(Ok(()));
        }
        // `bounds` clamps its origins to half the i32 range before growing by
        // one, so negation is representable. Match Scratch::translate and
        // Rect::translate, including saturating placement arithmetic.
        let (tx, ty) = (-seen.x, -seen.y);
        let area = rect.translate(tx, ty);
        let placed = place.translate(tx, ty);
        let ax = super::sample::Axis {
            start: i64::from(placed.x),
            shown: placed.w,
            len: image.width(),
            extend,
        };
        let ay = super::sample::Axis {
            start: i64::from(placed.y),
            shown: placed.h,
            len: image.height(),
            extend,
        };
        let sampling = if (placed.w, placed.h) == (image.width(), image.height()) {
            fusuma_render::Sampling::Nearest
        } else {
            image.sampled()
        };
        let (w, h) = (i64::from(seen.w), i64::from(seen.h));
        let at = |x: i64, y: i64| {
            let (x, y) = (x.clamp(0, w - 1), y.clamp(0, h - 1));
            let (left, top) = (i64::from(area.x), i64::from(area.y));
            if x < left || y < top || x >= left + i64::from(area.w) || y >= top + i64::from(area.h)
            {
                return [0; 4];
            }
            let rows = super::sample::Rows::new(&ay, y, sampling);
            let [r, g, b, a] = super::sample::sample(image, &ax, &rows, x, sampling);
            let premult = super::Rgba8::mix(0, super::Rgba8::pack_rgb(r, g, b), a);
            super::Rgba8::parts(premult)
        };
        let device = bounds(xf, seen).intersect(&self.state.clip);
        let (dw, dh) = (device.w as usize, device.h as usize);
        let mut inside = core::mem::take(&mut self.scratch_cover);
        inside.clear();
        inside.resize(dw * dh, 0);
        let (x0, y0) = (i64::from(device.x), i64::from(device.y));
        let rasterized = self.with_paths(|_, sc| {
            image_edge_in(&mut sc.outline, rect, xf).map_err(|_| Error::TooComplex)?;
            fill::rasterize_in(
                &mut sc.rows,
                &sc.outline,
                fill::Rule::NonZero,
                (x0, y0, x0 + dw as i64, y0 + dh as i64),
                |y, x, run| {
                    let at = (y - y0) as usize * dw + (x - x0) as usize;
                    match run {
                        fill::Run::Solid(n) => inside[at..at + n].fill(255),
                        fill::Run::Edge(a) => inside[at..at + a.len()].copy_from_slice(a),
                    }
                },
            )
            .map_err(|_| Error::TooComplex)
        });
        let result = rasterized
            .and_then(|()| self.scratch_sample_onto(xf, inv, seen, (w, h), true, &inside, at));
        self.scratch_cover = inside;
        Some(result)
    }

    pub(super) fn xf_image(
        &mut self,
        xf: Affine,
        image: &Image<'_>,
        rect: Rect,
    ) -> Result<(), Error<T::Error>> {
        if let Some(result) = self.xf_uniform_image(xf, image, rect) {
            return result;
        }
        if let Some(result) =
            self.xf_oversized_image(xf, image, rect, rect, fusuma_render::Extend::Pad)
        {
            return result;
        }
        self.through_scratch(xf, rect, Some(rect), |s| {
            // Scratch translation can put a large placement's origin outside
            // image_rows' point band even when the visible footprint is small.
            // The identical Pad fill uses the wide-coordinate image planner.
            let origin = s.shift(Point::new(rect.x, rect.y));
            if Scratch::point_ok(origin) {
                s.draw_image_in(image, rect)
            } else {
                s.fill_image(rect, image, rect, fusuma_render::Extend::Pad)
            }
        })
    }

    pub(super) fn xf_fill_image(
        &mut self,
        xf: Affine,
        rect: Rect,
        image: &Image<'_>,
        place: Rect,
        extend: fusuma_render::Extend,
    ) -> Result<(), Error<T::Error>> {
        // The image planner rejects an empty placement, even for a constant image.
        if !place.is_empty()
            && let Some(result) = self.xf_uniform_image(xf, image, rect)
        {
            return result;
        }
        if let Some(result) = self.xf_oversized_image(xf, image, rect, place, extend) {
            return result;
        }
        self.through_scratch(xf, rect, Some(rect), |s| {
            s.fill_image(rect, image, place, extend)
        })
    }

    pub(super) fn xf_gradient(
        &mut self,
        xf: Affine,
        rect: Rect,
        radius: u32,
        gradient: Gradient,
    ) -> Result<(), Error<T::Error>> {
        self.through_scratch(xf, rect, (radius == 0).then_some(rect), |s| {
            s.fill_gradient(rect, radius, gradient)
        })
    }

    pub(super) fn xf_shader(
        &mut self,
        xf: Affine,
        rect: Rect,
        radius: u32,
        shader: &dyn Shader,
        uniforms: Uniforms,
    ) -> Result<(), Error<T::Error>> {
        self.through_scratch(xf, rect, (radius == 0).then_some(rect), |s| {
            s.draw_shader(rect, radius, shader, uniforms)
        })
    }

    pub(super) fn xf_elevation(
        &mut self,
        xf: Affine,
        rect: Rect,
        shape: Shape,
        shadows: (Shadow, Shadow),
        cut: bool,
    ) -> Result<(), Error<T::Error>> {
        let user = grown(rect, reach(shadows.0).max(reach(shadows.1)));
        self.through_scratch(xf, user, None, |s| {
            s.draw_elevation(rect, shape, shadows.0, shadows.1, cut)
        })
    }

    pub(super) fn xf_inner_shadow(
        &mut self,
        xf: Affine,
        rect: Rect,
        shape: Shape,
        shadow: Shadow,
    ) -> Result<(), Error<T::Error>> {
        self.through_scratch(xf, rect, None, |s| s.draw_inner_shadow(rect, shape, shadow))
    }

    pub(super) fn xf_fill_shape(
        &mut self,
        xf: Affine,
        rect: Rect,
        shape: Shape,
        paint: fusuma_render::Paint,
    ) -> Result<(), Error<T::Error>> {
        match paint {
            fusuma_render::Paint::Solid(c) => self.xf_shape(xf, rect, shape, None, c),
            fusuma_render::Paint::Gradient(_) => {
                self.through_scratch(xf, shape.bounds(rect), None, |s| {
                    s.fill_shape(rect, shape, paint)
                })
            }
        }
    }

    pub(super) fn xf_stroke_shape(
        &mut self,
        xf: Affine,
        rect: Rect,
        shape: Shape,
        border: Border,
    ) -> Result<(), Error<T::Error>> {
        match border.paint {
            fusuma_render::Paint::Solid(c) => self.xf_shape(xf, rect, shape, Some(border.width), c),
            fusuma_render::Paint::Gradient(_) => {
                self.through_scratch(xf, shape.bounds(rect), None, |s| {
                    s.stroke_shape(rect, shape, border)
                })
            }
        }
    }

    /// The device area a layer over `rect` (user space) covers.
    pub(super) fn xf_area(xf: Affine, rect: Rect) -> Rect {
        bounds(xf, rect)
    }
}

/// The scratch's error as this renderer's: the scratch draws on memory, which never fails.
fn map_err<E>(e: Error<core::convert::Infallible>) -> Error<E> {
    match e {
        Error::TooComplex => Error::TooComplex,
        Error::StackFull => Error::StackFull,
        Error::StackEmpty => Error::StackEmpty,
        Error::Target(never) => match never {},
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::vec;
    use std::vec::Vec;

    use fusuma_render::{Extend, Paint, Probe, ShaderCx};

    use super::*;

    type Wide = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

    /// A `w x h` RGBA8 picture of `bg`.
    fn wide(w: u16, h: u16, bg: Color) -> Wide {
        let frame = Frame32::new(w, h, vec![0u32; usize::from(w) * usize::from(h)]).unwrap();
        let mut r = Embedded::with_layers(frame, Vec::new());
        r.clear(bg).unwrap();
        r
    }

    fn at(r: &Wide, x: i32, y: i32) -> Color {
        r.pixel(x, y).unwrap()
    }

    const RED: Color = Color::rgb(255, 0, 0);
    const BLACK: Color = Color::BLACK;
    const WHITE: Color = Color::WHITE;

    /// Every pixel of the picture is `inside` in the device box `[x0, x1) x [y0, y1)` and `outside` elsewhere.
    fn only_in_box(
        r: &Wide,
        (w, h): (i32, i32),
        (x0, y0, x1, y1): (i32, i32, i32, i32),
        inside: Color,
    ) {
        let outside = Color::BLACK;
        for y in 0..h {
            for x in 0..w {
                let want = if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                    inside
                } else {
                    outside
                };
                assert_eq!(at(r, x, y), want, "({x}, {y})");
            }
        }
    }

    /// A way of drawing, by name.
    type Draw<'a> = (&'a str, &'a dyn Fn(&mut Wide));

    /// A shader of one colour.
    struct Flat(Color);

    impl Shader for Flat {
        fn shade(&self, _x: u32, _y: u32, _frame: &ShaderCx) -> Color {
            self.0
        }
    }

    #[test]
    fn the_inverse_of_a_transform_undoes_it_and_one_that_flattens_or_is_not_a_number_has_none() {
        // [1 2 3 4 5 6]: x' = x + 3y + 5, y' = 2x + 4y + 6. Its determinant is -2, so the inverse is
        // [-2 1 1.5 -0.5] with the move (1, -2): from the formulas, every number a half or a whole.
        let inv = inverse(Affine([1.0, 2.0, 3.0, 4.0, 5.0, 6.0])).unwrap();
        assert_eq!(inv.0, [-2.0, 1.0, 1.5, -0.5, 1.0, -2.0]);
        // A point goes there and back.
        let xf = Affine([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(inv.apply(xf.apply((7.0, -3.0))), (7.0, -3.0));
        // Scale by (2, 4) and move by (10, 20): back by (0.5, 0.25) and (-5, -5).
        let inv = inverse(Affine([2.0, 0.0, 0.0, 4.0, 10.0, 20.0])).unwrap();
        assert_eq!(inv.0, [0.5, 0.0, 0.0, 0.25, -5.0, -5.0]);
        // No inverse: nothing, a flat one, a determinant under a billionth, one that is not a number.
        assert!(inverse(Affine([0.0; 6])).is_none());
        assert!(inverse(Affine([1.0, 2.0, 2.0, 4.0, 0.0, 0.0])).is_none());
        assert!(inverse(Affine([1e-5, 0.0, 0.0, 1e-5, 0.0, 0.0])).is_none());
        assert!(inverse(Affine([f32::INFINITY, 0.0, 0.0, 1.0, 0.0, 0.0])).is_none());
        assert!(inverse(Affine([f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0])).is_none());
        // Exactly a billionth is still one (the other side of the limit).
        assert!(inverse(Affine([1e-9, 0.0, 0.0, 1.0, 0.0, 0.0])).is_some());
        assert!(inverse(Affine([-1e-9, 0.0, 0.0, 1.0, 0.0, 0.0])).is_some());
    }

    #[test]
    fn the_box_of_a_rect_under_a_transform_has_every_pixel_it_can_touch_and_one_over() {
        // A pixel less on the left and top than the box's least point (cut to a whole number), two more on the right and
        // bottom than its greatest.
        let r = Rect::new(2, 3, 4, 5);
        assert_eq!(bounds(Affine::IDENTITY, r), Rect::new(1, 2, 7, 8));
        assert_eq!(
            bounds(Affine::translate(10.0, 20.0), Rect::new(0, 0, 5, 5)),
            Rect::new(9, 19, 8, 8)
        );
        // A quarter turn about the origin sends (x, y) to (-y, x): the box 4 by 2 at (0, 0) is x -2 to 0, y 0 to 4.
        assert_eq!(
            bounds(Affine::rotate(1.0, 0.0), Rect::new(0, 0, 4, 2)),
            Rect::new(-3, -1, 5, 7)
        );
        // 1.5 times (1, 1) to (3, 3) is 1.5 to 4.5: cut to 1 and 4.
        assert_eq!(
            bounds(Affine::scale(1.5, 1.5), Rect::new(1, 1, 2, 2)),
            Rect::new(0, 0, 6, 6)
        );
        // Far out: no number past half of what a whole number can hold, so the box can still be told.
        let half = 1i64 << 30;
        let big = bounds(Affine::scale(1e6, 1e6), Rect::new(0, 0, 3000, 3000));
        assert_eq!((i64::from(big.x), i64::from(big.w)), (-1, half + 3));
        let big = bounds(Affine::scale(-1e6, -1e6), Rect::new(0, 0, 3000, 3000));
        assert_eq!((i64::from(big.x), i64::from(big.w)), (-half - 1, half + 3));
    }

    #[test]
    fn regression_extreme_rectangle_bounds_keep_the_visible_far_edge() {
        let span = (i32::MAX as u32) + 101;
        let xf = Affine::scale(0.5, 1.5);
        let x_wide = Rect::new(i32::MIN, 0, span, 2);
        // Its mathematical source right edge is exactly 100, hence device edge 50.
        assert_eq!(i64::from(x_wide.x) + i64::from(x_wide.w), 100);
        assert_eq!(bounds(xf, x_wide).right(), 52);
        // Reflection moves that same edge to -50, with the usual one-pixel margin.
        assert_eq!(bounds(Affine::scale(-0.5, 1.5), x_wide).x, -51);
        let y_wide = Rect::new(0, i32::MIN, 2, span);
        assert_eq!(i64::from(y_wide.y) + i64::from(y_wide.h), 100);
        assert_eq!(bounds(Affine::scale(1.5, 0.5), y_wide).bottom(), 52);
    }

    #[test]
    fn regression_extreme_layer_bounds_fade_the_visible_far_edge() {
        let (w, h) = (64u16, 4u16);
        let count = usize::from(w) * usize::from(h);
        let frame = Frame32::new(w, h, vec![0u32; count]).unwrap();
        let mut r = Embedded::with_layers(frame, vec![0u32; count]);
        r.clear(BLACK).unwrap();
        assert!(r.transform(Affine::scale(0.5, 1.5)).unwrap());
        let layer = Rect::new(i32::MIN, 0, (i32::MAX as u32) + 101, 2);
        assert!(r.push_layer(layer, 128).unwrap());
        r.fill_rect(Rect::new(0, 0, 100, 2), 0, RED).unwrap();
        r.pop_layer().unwrap();
        for x in [0, 1, 2, 30, 49] {
            assert_eq!(at(&r, x, 1), Color::rgb(128, 0, 0), "at x={x}");
        }
        assert_eq!(at(&r, 50, 1), BLACK);
    }

    #[test]
    fn a_rect_grown_has_the_margin_on_every_side_and_no_margin_past_a_million_pixels() {
        assert_eq!(grown(Rect::new(10, 10, 20, 20), 5), Rect::new(5, 5, 30, 30));
        let most = 1i32 << 20;
        assert_eq!(
            grown(Rect::new(0, 0, 10, 10), 1 << 21),
            Rect::new(-most, -most, 10 + 2 * most as u32, 10 + 2 * most as u32)
        );
    }

    #[test]
    fn a_shadow_reaches_its_blur_its_spread_and_its_greatest_move_and_a_pixel_more() {
        let shadow = |offset, blur, spread| Shadow {
            offset,
            blur,
            spread,
            color: BLACK,
        };
        assert_eq!(reach(shadow((4, -7), 3, -2)), 3 + 2 + 7 + 1);
        assert_eq!(reach(shadow((-9, 2), 0, 5)), 5 + 9 + 1);
        assert_eq!(reach(shadow((0, 0), 0, 0)), 1);
    }

    #[test]
    fn a_picture_through_a_transform_is_read_between_four_pixels_in_256ths() {
        // Two white pixels in a clear scratch, at (0, 0) and (3, 3), put through a move of (0.25, 0.5). A device pixel
        // (x, y) reads the scratch at (x - 0.25, y - 0.5) from the centres of the pixels: between the columns x - 1 and
        // x with weights 64 and 192 (256ths), between the rows y - 1 and y with 128 and 128. A white pixel alone has
        // alpha (255 * w + 32768) >> 16 in 65536ths: 96 where its weights are 192 and 128, 32 where 64 and 128.
        let mut r = wide(12, 12, BLACK);
        let xf = Affine::translate(0.25, 0.5);
        r.through_scratch(xf, Rect::new(0, 0, 8, 8), None, |s| {
            s.fill_rect(Rect::new(0, 0, 1, 1), 0, WHITE)?;
            s.fill_rect(Rect::new(3, 3, 1, 1), 0, WHITE)
        })
        .unwrap();
        let lit = [
            ((0, 0), 96),
            ((0, 1), 96),
            ((1, 0), 32),
            ((1, 1), 32),
            ((3, 3), 96),
            ((3, 4), 96),
            ((4, 3), 32),
            ((4, 4), 32),
        ];
        for y in 0..12 {
            for x in 0..12 {
                let want = lit.iter().find(|l| l.0 == (x, y)).map_or(0, |l| l.1);
                assert_eq!(at(&r, x, y), Color::rgb(want, want, want), "({x}, {y})");
            }
        }
    }

    #[test]
    fn a_picture_through_a_transform_keeps_its_colour_where_it_is_half_clear() {
        // A colour pixel (200, 100, 50) read at the quarter of the way from one column to the next: the same colour at a
        // lower alpha (the scratch holds premultiplied values, the colour is made straight again, to the nearest), so
        // over black the pixel is the colour times alpha / 255 to the nearest, give or take the roundings of the steps.
        let mut r = wide(12, 12, BLACK);
        let xf = Affine::translate(0.25, 0.0);
        let color = Color::rgb(200, 100, 50);
        r.through_scratch(xf, Rect::new(0, 0, 8, 8), None, |s| {
            s.fill_rect(Rect::new(3, 0, 1, 8), 0, color)
        })
        .unwrap();
        // Column 3 reads columns 2 and 3 at 64 and 192: alpha 191.25; column 4 reads 3 and 4: alpha 63.75.
        for (x, alpha) in [(3, 191.25f64), (4, 63.75)] {
            let p = at(&r, x, 2);
            for (got, c) in [(p.r, 200.0), (p.g, 100.0), (p.b, 50.0)] {
                let want = c * alpha / 255.0;
                assert!(
                    (f64::from(got) - want).abs() <= 1.0,
                    "{x}: {got} for {want}"
                );
            }
        }
    }

    #[test]
    fn regression_premultiplied_transform_rounding_is_stable_in_damage_strips() {
        // Independent, integer hand calculation for a 200-red opaque pixel shifted 1/16 right:
        // the two columns have weights 240/256 and 16/256. Round premultiplied red and alpha
        // to nearest: (188,239) and (13,16). Straight red is nearest(188*255/239)=201
        // and nearest(13*255/16)=207. Source-over opaque (20,40,60), rounded once,
        // gives (190,3,4) and (32,37,56). On black it gives 188 and 13, respectively.
        // This reference does not call the sampler, unpremultiply, or blend helpers.
        fn draw(r: &mut Wide, clip: Rect) {
            r.save().unwrap();
            r.clip(clip).unwrap();
            r.through_scratch(
                Affine::translate(0.0625, 0.0),
                Rect::new(0, 0, 8, 8),
                None,
                |s| s.fill_rect(Rect::new(3, 0, 1, 8), 0, Color::rgb(200, 0, 0)),
            )
            .unwrap();
            r.restore().unwrap();
        }
        for (bg, left, right) in [
            (BLACK, Color::rgb(188, 0, 0), Color::rgb(13, 0, 0)),
            (
                Color::rgb(20, 40, 60),
                Color::rgb(190, 3, 4),
                Color::rgb(32, 37, 56),
            ),
        ] {
            let mut whole = wide(12, 12, bg);
            draw(&mut whole, Rect::new(0, 0, 12, 12));
            for y in 0..12 {
                for x in 0..12 {
                    let want = if y < 8 && x == 3 {
                        left
                    } else if y < 8 && x == 4 {
                        right
                    } else {
                        bg
                    };
                    assert_eq!(at(&whole, x, y), want, "whole ({x},{y})");
                }
            }
            for vertical in [true, false] {
                let mut parts = wide(12, 12, bg);
                for n in 0..12 {
                    let clip = if vertical {
                        Rect::new(n, 0, 1, 12)
                    } else {
                        Rect::new(0, n, 12, 1)
                    };
                    draw(&mut parts, clip);
                }
                assert_eq!(
                    parts.target().pixels(),
                    whole.target().pixels(),
                    "vertical={vertical}"
                );
            }
        }
    }

    #[test]
    fn regression_premultiplied_transform_rounds_two_dimensional_weights_once() {
        // A single opaque red 200 pixel shifted 1/16 in both axes contributes 240*240,
        // 240*16 (twice), and 16*16 out of 65536. Independently rounding red/alpha
        // yields (176,224), (12,15), and (1,1); straight reds are 200, 204, 255.
        // Source-over opaque (20,40,60) gives the four expected RGB values below.
        let bg = Color::rgb(20, 40, 60);
        let mut r = wide(12, 12, bg);
        r.through_scratch(
            Affine::translate(0.0625, 0.0625),
            Rect::new(0, 0, 8, 8),
            None,
            |s| s.fill_rect(Rect::new(3, 3, 1, 1), 0, Color::rgb(200, 0, 0)),
        )
        .unwrap();
        for y in 0..12 {
            for x in 0..12 {
                let expected = match (x, y) {
                    (3, 3) => Color::rgb(178, 5, 7),
                    (4, 3) | (3, 4) => Color::rgb(31, 38, 56),
                    (4, 4) => Color::rgb(21, 40, 60),
                    _ => bg,
                };
                assert_eq!(at(&r, x, y), expected, "({x},{y})");
            }
        }
    }

    #[test]
    fn regression_premultiplied_transform_half_covered_path_clip_and_damage() {
        // The triangle x>=0, y>=0, x+y<=8 covers exactly half of pixels (3,4) and (4,3).
        // Its 128/255 coverage scales sampled alphas 239 and 16 to 120 and 8. Source-over
        // background (20,40,60), using straight reds 201 and 207, gives (105,21,32) and
        // (26,39,58). Pixels with x+y>=8 are completely outside the triangle.
        let path = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(8, 0)),
            PathCmd::LineTo(Point::new(0, 8)),
            PathCmd::Close,
        ];
        let bg = Color::rgb(20, 40, 60);
        let draw = |r: &mut Wide, clip: Rect| {
            r.save().unwrap();
            r.clip(clip).unwrap();
            assert!(r.clip_path(&path).unwrap());
            r.through_scratch(
                Affine::translate(0.0625, 0.0),
                Rect::new(0, 0, 8, 8),
                None,
                |s| s.fill_rect(Rect::new(3, 0, 1, 8), 0, Color::rgb(200, 0, 0)),
            )
            .unwrap();
            r.restore().unwrap();
        };
        let mut whole = wide(12, 12, bg);
        draw(&mut whole, Rect::new(0, 0, 12, 12));
        assert_eq!(at(&whole, 3, 4), Color::rgb(105, 21, 32));
        assert_eq!(at(&whole, 4, 3), Color::rgb(26, 39, 58));
        assert_eq!(at(&whole, 3, 5), bg);
        assert_eq!(at(&whole, 4, 4), bg);
        for vertical in [true, false] {
            let mut parts = wide(12, 12, bg);
            for n in 0..12 {
                let clip = if vertical {
                    Rect::new(n, 0, 1, 12)
                } else {
                    Rect::new(0, n, 12, 1)
                };
                draw(&mut parts, clip);
            }
            assert_eq!(
                parts.target().pixels(),
                whole.target().pixels(),
                "vertical={vertical}"
            );
        }
    }

    #[test]
    fn regression_premultiplied_transform_preserves_translucent_destination_alpha() {
        // Destination raw premultiplied RGBA=(10,20,30,128). The same two weighted red samples as
        // above are (188,239) and (13,16), straightened to red 201 and 207. Source-over, independently
        // rounded to nearest per channel, is (189,1,2,247) and (22,19,28,136), respectively.
        let mut r = Embedded::with_layers(
            Frame32::new(12, 12, vec![0x800a_141eu32; 144]).unwrap(),
            Vec::new(),
        );
        r.through_scratch(
            Affine::translate(0.0625, 0.0),
            Rect::new(0, 0, 8, 8),
            None,
            |s| s.fill_rect(Rect::new(3, 0, 1, 8), 0, Color::rgb(200, 0, 0)),
        )
        .unwrap();
        for y in 0..12 {
            for x in 0..12 {
                let expected = if y < 8 && x == 3 {
                    0xf7bd_0102
                } else if y < 8 && x == 4 {
                    0x8816_131c
                } else {
                    0x800a_141e
                };
                assert_eq!(r.target().pixels()[y * 12 + x], expected, "({x},{y})");
            }
        }
    }

    #[test]
    fn regression_transformed_text_damage_strips_match_the_full_picture() {
        fn check(font: fusuma_render::Font, runtime: bool) {
            let bg = Color::rgb(20, 40, 60);
            let style = TextStyle::new(10, Color::rgb(200, 0, 0)).font(font);
            let make = || {
                let r = wide(32, 20, bg);
                #[cfg(feature = "text")]
                let r = {
                    let mut r = r;
                    r.set_run_time_text(runtime);
                    r
                };
                let _ = runtime;
                r
            };
            let draw = |r: &mut Wide, clip: Rect| {
                r.save().unwrap();
                r.clip(clip).unwrap();
                assert!(r.transform(Affine::translate(0.0625, 0.0)).unwrap());
                r.draw_text("Hi", Point::new(2, 2), &style).unwrap();
                r.restore().unwrap();
            };
            let mut whole = make();
            draw(&mut whole, Rect::new(0, 0, 32, 20));
            assert!(whole.target().pixels().iter().any(|&p| p != 0xff14_283c));
            for vertical in [true, false] {
                let mut parts = make();
                for n in 0..if vertical { 32 } else { 20 } {
                    let clip = if vertical {
                        Rect::new(n, 0, 1, 20)
                    } else {
                        Rect::new(0, n, 32, 1)
                    };
                    draw(&mut parts, clip);
                }
                assert_eq!(
                    parts.target().pixels(),
                    whole.target().pixels(),
                    "{font:?} vertical={vertical}"
                );
            }
        }
        check(fusuma_render::Font::Bitmap, false);
        #[cfg(feature = "text")]
        check(fusuma_render::Font::Sans, true);
    }

    #[test]
    fn a_colour_read_between_pixels_is_made_straight_again_to_the_nearest() {
        // KNOWN: the scratch holds whole premultiplied numbers, so a colour read at 240/256 of a column comes back a level
        // too bright (not the 200 it was). Red 200 read there: its premultiplied value is 200 * 240 / 256 = 187.5, 188 by
        // the weights, and its alpha 255 * 240 / 256 = 239.06, 239. Straight again, to the nearest, that is 188 * 255 / 239
        // = 200.6, so 201, and over black at alpha 239 it is 201 * 239 / 255 = 188.4, so 188. (Rounded down it would be
        // 200 and 187.) Pinned so that the rounding is to the nearest.
        let mut r = wide(12, 12, BLACK);
        let xf = Affine::translate(0.0625, 0.0);
        r.through_scratch(xf, Rect::new(0, 0, 8, 8), None, |s| {
            s.fill_rect(Rect::new(3, 0, 1, 8), 0, Color::rgb(200, 0, 0))
        })
        .unwrap();
        assert_eq!(at(&r, 3, 2), Color::rgb(188, 0, 0));
    }

    #[test]
    fn wide_rectangle_edge_agrees_with_legacy_for_representable_source() {
        fn coverage(outline: &fill::Outline) -> Vec<u8> {
            let mut pixels = vec![0u8; 32 * 32];
            fill::rasterize(outline, fill::Rule::NonZero, (0, 0, 32, 32), |y, x, run| {
                let from = y as usize * 32 + x as usize;
                match run {
                    fill::Run::Solid(n) => pixels[from..from + n].fill(255),
                    fill::Run::Edge(a) => pixels[from..from + a.len()].copy_from_slice(a),
                }
            })
            .unwrap();
            pixels
        }
        let fixtures = [
            (Rect::new(2, 3, 7, 5), Affine::IDENTITY),
            (Rect::new(2, 3, 7, 5), Affine::translate(0.25, -0.25)),
            (
                Rect::new(-9, -7, 15, 12),
                Affine([-1.0, 0.0, 0.0, 1.0, 16.0, 8.0]),
            ),
            (
                Rect::new(2, 3, 7, 5),
                Affine([1.0, 0.25, 0.5, 1.0, 3.0, 2.0]),
            ),
            (
                Rect::new(8_388_600, 2, 4, 2),
                Affine::translate(-8_388_590.0, 0.0),
            ),
        ];
        for (rect, xf) in fixtures {
            assert!(
                edge_units(rect)
                    .iter()
                    .all(|&(x, y)| i32::try_from(x).is_ok() && i32::try_from(y).is_ok())
            );
            let mut legacy = fill::Outline::new();
            shape::outline_in(&mut legacy, rect, Shape::Rect, (0, 0), None).unwrap();
            legacy.map(|p| map_units(xf, p));
            let mut wide = fill::Outline::new();
            wide_edge_in(&mut wide, rect, xf).unwrap();
            assert_eq!(
                coverage(&wide),
                coverage(&legacy),
                "rect={rect:?}, xf={xf:?}"
            );
        }
    }

    #[test]
    fn regression_transformed_small_image_at_far_source_origin_keeps_its_edge() {
        // Each source image occupies only 4x2 pixels. The finite affine maps that box
        // to the 8x4 device surface; source corners and transform coefficients here
        // are exactly representable in f32. No oversized scratch or shader replay.
        let screen = Rect::new(0, 0, 8, 4);
        let partial = Rect::new(2, 1, 4, 2);
        for (rgba, red) in [
            ([255, 0, 0, 255], RED),
            ([255, 0, 0, 128], Color::rgb(128, 0, 0)),
        ] {
            let image = Image::new(1, 1, &rgba).unwrap();
            for (x, y) in [
                (0, 0),
                (20_000_000, 0),
                (-20_000_000, 0),
                (0, 20_000_000),
                (0, -20_000_000),
                (20_000_000, -20_000_000),
            ] {
                let rect = Rect::new(x, y, 4, 2);
                let xf = Affine([2.0, 0.0, 0.0, 2.0, -2.0 * x as f32, -2.0 * y as f32]);
                for clip in [screen, partial] {
                    let seen = bounds(inverse(xf).unwrap(), clip).intersect(&rect);
                    assert!(
                        !seen.is_empty() && seen.w <= 4 && seen.h <= 2,
                        "{rect:?} {clip:?}: {seen:?}"
                    );
                    // The image origin after the scratch's translation remains inside
                    // the CPU point safety band even when the user-space origin is far.
                    assert!(super::super::in_band(i64::from(x) - i64::from(seen.x)));
                    assert!(super::super::in_band(i64::from(y) - i64::from(seen.y)));
                    let mut r = wide(8, 4, BLACK);
                    r.clip(clip).unwrap();
                    assert!(r.transform(xf).unwrap());
                    r.draw_image_in(&image, rect).unwrap();
                    for py in 0..4 {
                        for px in 0..8 {
                            let expected = if clip.contains(Point::new(px, py)) {
                                red
                            } else {
                                BLACK
                            };
                            assert_eq!(
                                at(&r, px, py),
                                expected,
                                "origin=({x},{y}), clip={clip:?}, pixel=({px},{py})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn wide_edge_does_not_replay_the_scratch_draw() {
        let origin = 20_000_000;
        let rect = Rect::new(origin, 0, 4, 2);
        let xf = Affine([2.0, 0.0, 0.0, 2.0, -40_000_000.0, 0.0]);
        let calls = core::cell::Cell::new(0);
        let mut r = wide(8, 4, BLACK);
        r.through_scratch(xf, rect, Some(rect), |s| {
            calls.set(calls.get() + 1);
            s.fill_rect(rect, 0, RED)
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
        for y in 0..4 {
            for x in 0..8 {
                assert_eq!(at(&r, x, y), RED, "({x},{y})");
            }
        }
    }

    #[test]
    fn regression_fractional_image_far_edge_in_a_bounded_source_clip() {
        // Independent source colours: the final column/row differs from its predecessor.
        // The clipped inverse footprint is only a handful of pixels even when the image is
        // 4097 long; this checks the bounded scratch path independently of the virtual path.
        const PREVIOUS: [u8; 4] = [40, 80, 120, 255];
        const LAST: [u8; 4] = [200, 40, 20, 255];
        let xf = Affine::translate(0.25, 0.25);
        let inv = inverse(xf).unwrap();
        for size in [4095u16, 4096, 4097] {
            for horizontal in [true, false] {
                let (iw, ih) = if horizontal { (size, 2) } else { (2, size) };
                let (sw, sh) = if horizontal {
                    (size + 2, 4)
                } else {
                    (4, size + 2)
                };
                let area = Rect::new(0, 0, u32::from(iw), u32::from(ih));
                let end = i32::from(size) - 1;
                let clip = if horizontal {
                    Rect::new(end - 3, 0, 5, 4)
                } else {
                    Rect::new(0, end - 3, 4, 5)
                };
                let seen = bounds(inv, clip).intersect(&area);
                assert!(
                    seen.w <= 10 && seen.h <= 10,
                    "fixture must not crop its scratch: {seen:?}"
                );
                let mut data = vec![0u8; usize::from(iw) * usize::from(ih) * 4];
                for y in 0..ih {
                    for x in 0..iw {
                        let along = if horizontal { x } else { y };
                        let color = if along == size - 1 { LAST } else { PREVIOUS };
                        let at = (usize::from(y) * usize::from(iw) + usize::from(x)) * 4;
                        data[at..at + 4].copy_from_slice(&color);
                    }
                }
                let image = Image::new(u32::from(iw), u32::from(ih), &data).unwrap();
                let draw = |clip: Rect| {
                    let mut r = wide(sw, sh, BLACK);
                    r.clip(clip).unwrap();
                    assert!(r.transform(xf).unwrap());
                    r.draw_image_in(&image, area).unwrap();
                    r
                };
                let part = draw(clip);
                let point = |along| if horizontal { (along, 1) } else { (1, along) };
                let (x, y) = point(end - 1);
                assert_eq!(
                    at(&part, x, y),
                    Color::rgb(40, 80, 120),
                    "size={size}, horizontal={horizontal}, previous"
                );
                let (x, y) = point(end);
                // The pixel center reads 1/4 of PREVIOUS and 3/4 of LAST; both source
                // rows (or columns) agree, and all four alpha values are opaque.
                assert_eq!(
                    at(&part, x, y),
                    Color::rgb(160, 50, 45),
                    "size={size}, horizontal={horizontal}, last"
                );
                let (x, y) = point(end + 1);
                // The mapped box covers exactly 1/4 of this outside-edge pixel. Coverage
                // is 64/255 and edge clamping samples LAST: over black, (50, 10, 5).
                assert_eq!(
                    at(&part, x, y),
                    Color::rgb(50, 10, 5),
                    "size={size}, horizontal={horizontal}, edge"
                );
                let (x, y) = point(0);
                assert_eq!(at(&part, x, y), BLACK, "outside the parent clip");

                // This control compares the original materialized scratch path on both
                // renders. Oversized whole draws have separate virtual-scratch tests.
                if size <= 4096 {
                    let full = draw(Rect::new(0, 0, u32::from(sw), u32::from(sh)));
                    for y in clip.y..clip.bottom().min(i32::from(sh)) {
                        for x in clip.x..clip.right().min(i32::from(sw)) {
                            assert_eq!(
                                at(&part, x, y),
                                at(&full, x, y),
                                "size={size}, horizontal={horizontal}, ({x},{y})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn nonuniform_image_reaches_beyond_the_scratch_limit() {
        // Two different opaque pixels retain the general image path. Both axes must
        // sample the far side instead of clamping or skipping past 4096.
        let data = [255u8, 0, 0, 255, 254, 0, 0, 255];
        let second = Color::rgb(254, 0, 0);
        let img = Image::new(2, 1, &data).unwrap();
        let mut r = wide(5200, 6, BLACK);
        assert!(r.transform(Affine::scale(1.0, 2.0)).unwrap());
        r.draw_image_in(&img, Rect::new(0, 0, 5000, 2)).unwrap();
        for (x, y, want) in [
            (0, 0, RED),
            (4095, 0, second),
            (4096, 3, second),
            (4097, 0, second),
            (4097, 3, second),
            (4999, 0, second),
            (100, 4, BLACK),
        ] {
            assert_eq!(at(&r, x, y), want, "({x}, {y})");
        }
        let mut r = wide(6, 5200, BLACK);
        assert!(r.transform(Affine::scale(2.0, 1.0)).unwrap());
        r.draw_image_in(&img, Rect::new(0, 0, 2, 5000)).unwrap();
        for (x, y, want) in [
            (0, 0, RED),
            (0, 4095, RED),
            (3, 4096, second),
            (0, 4097, RED),
            (3, 4097, second),
            (0, 4999, RED),
            (4, 100, BLACK),
        ] {
            assert_eq!(at(&r, x, y), want, "({x}, {y})");
        }
    }

    #[test]
    fn regression_large_uniform_opaque_images_match_cropped_references() {
        for (size, sampling, source_w, source_h) in [4095u16, 4096, 4097, 5000]
            .into_iter()
            .flat_map(|size| {
                [
                    fusuma_render::Sampling::Nearest,
                    fusuma_render::Sampling::Bilinear,
                    fusuma_render::Sampling::Bicubic,
                ]
                .map(move |sampling| (size, sampling))
            })
            .flat_map(|(size, sampling)| {
                [(1u32, 1u32), (2, 2), (16, 16)].map(move |(w, h)| (size, sampling, w, h))
            })
        {
            let data = [200u8, 30, 70, 255].repeat(usize::try_from(source_w * source_h).unwrap());
            let image = Image::new(source_w, source_h, &data)
                .unwrap()
                .sampling(sampling);
            for horizontal in [true, false] {
                for shaped in [false, true] {
                    let (w, h) = if horizontal {
                        (size + 3, 5)
                    } else {
                        (5, size + 3)
                    };
                    let area = if horizontal {
                        Rect::new(0, 0, u32::from(size), 2)
                    } else {
                        Rect::new(0, 0, 2, u32::from(size))
                    };
                    let xf = if horizontal {
                        Affine([1.0, 0.0, 0.0, 1.5, 0.25, 0.25])
                    } else {
                        Affine([1.5, 0.0, 0.0, 1.0, 0.25, 0.25])
                    };
                    let make = || {
                        // Premultiplied translucent destination; compare actual stored pixels.
                        let frame = Frame32::new(
                            w,
                            h,
                            vec![0x800a_141eu32; usize::from(w) * usize::from(h)],
                        )
                        .unwrap();
                        let mut r = Embedded::with_layers(frame, Vec::new());
                        if shaped {
                            let path = [
                                PathCmd::MoveTo(Point::new(0, 0)),
                                PathCmd::LineTo(Point::new(i32::from(w), 0)),
                                PathCmd::LineTo(Point::new(i32::from(w), i32::from(h))),
                                PathCmd::Close,
                            ];
                            assert!(r.clip_path(&path).unwrap());
                        }
                        r
                    };
                    let draw = |r: &mut Wide, clip: Rect| {
                        r.save().unwrap();
                        r.clip(clip).unwrap();
                        assert!(r.transform(xf).unwrap());
                        r.draw_image_in(&image, area).unwrap();
                        r.restore().unwrap();
                    };
                    let mut whole = make();
                    draw(&mut whole, Rect::new(0, 0, u32::from(w), u32::from(h)));
                    let mut parts = make();
                    let length = if horizontal { w } else { h };
                    let mut start = 0u16;
                    while start < length {
                        let n = (length - start).min(997);
                        let clip = if horizontal {
                            Rect::new(i32::from(start), 0, u32::from(n), u32::from(h))
                        } else {
                            Rect::new(0, i32::from(start), u32::from(w), u32::from(n))
                        };
                        draw(&mut parts, clip);
                        start += n;
                    }
                    assert_eq!(
                        whole.target().pixels(),
                        parts.target().pixels(),
                        "source={source_w}×{source_h}, sampling={sampling:?}, size={size}, horizontal={horizontal}, shaped={shaped}"
                    );
                    if !shaped {
                        let (x, y) = if horizontal {
                            (i32::from(size) - 1, 1)
                        } else {
                            (1, i32::from(size) - 1)
                        };
                        assert_eq!(at(&whole, x, y), Color::rgb(200, 30, 70));
                    }
                }
            }
        }
    }

    #[test]
    fn regression_large_uniform_opaque_image_reflection_matches_clipped_parts() {
        for side in [1u32, 2] {
            let data = [80u8, 160, 240, 255].repeat(usize::try_from(side * side).unwrap());
            let image = Image::new(side, side, &data).unwrap();
            let area = Rect::new(0, 0, 5000, 2);
            let xf = Affine([-1.0, 0.0, 0.0, 2.0, 5000.25, 0.0]);
            let paint = |r: &mut Wide, clip: Rect| {
                r.save().unwrap();
                r.clip(clip).unwrap();
                assert!(r.transform(xf).unwrap());
                r.draw_image_in(&image, area).unwrap();
                r.restore().unwrap();
            };
            let mut whole = wide(5002, 4, BLACK);
            paint(&mut whole, Rect::new(0, 0, 5002, 4));
            let mut parts = wide(5002, 4, BLACK);
            for (x, width) in [
                (0, 1000),
                (1000, 1000),
                (2000, 1000),
                (3000, 1000),
                (4000, 1002),
            ] {
                paint(&mut parts, Rect::new(x, 0, width, 4));
            }
            assert_eq!(whole.target().pixels(), parts.target().pixels());
            assert_eq!(at(&whole, 4999, 1), Color::rgb(80, 160, 240));
        }
    }

    #[test]
    fn regression_large_uniform_opaque_image_keeps_order_and_rgb565() {
        for side in [1u32, 2] {
            let data = [255u8, 0, 0, 255].repeat(usize::try_from(side * side).unwrap());
            let image = Image::new(side, side, &data).unwrap();
            let mut rgba = wide(5002, 4, BLACK);
            assert!(rgba.transform(Affine::scale(1.0, 2.0)).unwrap());
            rgba.draw_image_in(&image, Rect::new(0, 0, 5000, 2))
                .unwrap();
            rgba.fill_rect(Rect::new(4998, 0, 1, 2), 0, Color::rgb(0, 0, 255))
                .unwrap();
            assert_eq!(at(&rgba, 4997, 1), RED);
            assert_eq!(at(&rgba, 4998, 1), Color::rgb(0, 0, 255));
            assert_eq!(at(&rgba, 4999, 1), RED);
            assert_eq!(at(&rgba, 5000, 1), BLACK);

            let frame = super::super::Frame::new(5002, 4, vec![0u16; 5002 * 4]).unwrap();
            let mut rgb565 = Embedded::new(frame);
            assert!(rgb565.transform(Affine::scale(1.0, 2.0)).unwrap());
            rgb565
                .draw_image_in(&image, Rect::new(0, 0, 5000, 2))
                .unwrap();
            for x in [0, 4095, 4096, 4097, 4999] {
                assert_eq!(rgb565.pixel(x, 1), Some(RED), "RGB565 x={x}");
            }
            assert_eq!(rgb565.pixel(5000, 1), Some(BLACK));
        }
    }

    #[test]
    fn regression_uniform_image_scan_is_bounded_and_checks_every_texel() {
        fn uses_uniform_fast_path(data: &[u8], width: u32) -> bool {
            let image = Image::new(width, 1, data).unwrap();
            let mut r = wide(5002, 4, BLACK);
            r.xf_uniform_image(Affine::scale(1.0, 2.0), &image, Rect::new(0, 0, 5000, 2))
                .is_some()
        }
        for n in [255u32, 256, 257] {
            let data = [255u8, 0, 0, 255].repeat(usize::try_from(n).unwrap());
            assert_eq!(
                uses_uniform_fast_path(&data, n),
                n <= 256,
                "{n} source pixels"
            );
        }
        for (index, channel) in [(0usize, 3usize), (1, 0), (127, 3), (255, 0), (255, 3)] {
            let mut data = [255u8, 0, 0, 255].repeat(256);
            data[index * 4 + channel] = 254;
            assert!(
                !uses_uniform_fast_path(&data, 256),
                "pixel {index}, channel {channel}"
            );
        }
    }

    #[test]
    fn regression_large_translucent_single_pixel_images_reach_far_side() {
        let rgba = [255u8, 0, 0, 128];
        for sampling in [
            fusuma_render::Sampling::Nearest,
            fusuma_render::Sampling::Bilinear,
            fusuma_render::Sampling::Bicubic,
        ] {
            let image = Image::new(1, 1, &rgba).unwrap().sampling(sampling);
            let mut r = wide(5002, 4, BLACK);
            assert!(r.transform(Affine::scale(1.0, 2.0)).unwrap());
            r.draw_image_in(&image, Rect::new(0, 0, 5000, 2)).unwrap();
            let red = Color::rgb(128, 0, 0);
            assert_eq!(at(&r, 100, 1), red);
            assert_eq!(at(&r, 4097, 1), red);
            assert_eq!(at(&r, 4999, 1), red);
        }
    }

    #[test]
    fn a_box_filled_under_a_scale_has_the_exact_edge_of_the_box_scaled() {
        // The box (1, 1) 3 by 2 under a scale by two is the device box [2, 8) x [2, 6): all of it the colour and no pixel
        // beside it touched, a picture, a gradient or a shader alike.
        let data = [255u8, 0, 0, 255];
        let img = Image::new(1, 1, &data).unwrap();
        let rect = Rect::new(1, 1, 3, 2);
        let red = Gradient::vertical(RED, RED);
        let draws: [Draw; 4] = [
            ("picture", &|r| r.draw_image_in(&img, rect).unwrap()),
            ("filled picture", &|r| {
                r.fill_image(rect, &img, rect, Extend::Pad).unwrap()
            }),
            ("gradient", &|r| r.fill_gradient(rect, 0, red).unwrap()),
            ("shader", &|r| {
                r.draw_shader(rect, 0, &Flat(RED), Uniforms::at(0)).unwrap()
            }),
        ];
        for (what, draw) in draws {
            let mut r = wide(14, 10, BLACK);
            assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
            draw(&mut r);
            assert_eq!(at(&r, 5, 4), RED, "{what}");
            only_in_box(&r, (14, 10), (2, 2, 8, 6), RED);
        }
    }

    #[test]
    fn a_rounded_box_filled_under_a_scale_is_read_soft_at_its_edge() {
        // A box 40 by 16 with corners of 4 has a straight left side from y 4 to 12; scaled by two, the device pixel
        // (0, 16) has its centre at (0.25, 8.25) of the user space: a quarter of a pixel and a half past the middle of
        // the first column of the scratch, so a column of clear and a column of colour at 64 and 192, rows at 64 and 192
        // too: alpha 255 * 192 * 256 / 65536 = 191.25, and 191 after the rounding of the weights.
        let rect = Rect::new(0, 0, 40, 16);
        let red = Gradient::vertical(RED, RED);
        let draws: [Draw; 2] = [
            ("gradient", &|r| r.fill_gradient(rect, 4, red).unwrap()),
            ("shader", &|r| {
                r.draw_shader(rect, 4, &Flat(RED), Uniforms::at(0)).unwrap()
            }),
        ];
        for (what, draw) in draws {
            let mut r = wide(90, 40, BLACK);
            assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
            draw(&mut r);
            assert_eq!(at(&r, 0, 16), Color::rgb(191, 0, 0), "{what}: the edge");
            assert_eq!(at(&r, 20, 16), RED, "{what}: inside");
        }
    }

    #[test]
    fn a_wide_box_under_a_scale_is_whole_across_the_chunks_it_is_put_in() {
        // 200 device pixels across, in chunks of 128; from x = 3 so that a chunk does not start at the box's edge.
        let data = [255u8, 0, 0, 255];
        let img = Image::new(1, 1, &data).unwrap();
        let mut r = wide(210, 12, BLACK);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        r.draw_image_in(&img, Rect::new(1, 1, 100, 3)).unwrap();
        only_in_box(&r, (210, 12), (2, 2, 202, 8), RED);
    }

    #[test]
    fn under_a_scale_a_picture_is_put_only_where_the_clip_covers() {
        // A round clip 300 across (device pixels, set before the scale): the corners, wider than a chunk of 128 each, stay
        // as they were.
        let data = [255u8, 0, 0, 255];
        let img = Image::new(1, 1, &data).unwrap();
        let mut r = wide(300, 300, BLACK);
        r.clip_rounded(Rect::new(0, 0, 300, 300), 150).unwrap();
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        r.draw_image_in(&img, Rect::new(0, 0, 150, 150)).unwrap();
        for (x, y, want) in [
            (150, 150, RED),
            (290, 150, RED),
            (150, 5, RED),
            (5, 150, RED),
            (5, 5, BLACK),
            (294, 5, BLACK),
            (5, 294, BLACK),
            (294, 294, BLACK),
            (120, 0, BLACK),
        ] {
            assert_eq!(at(&r, x, y), want, "({x}, {y})");
        }
    }

    #[test]
    fn paths_are_filled_stroked_and_clipped_through_a_scale() {
        let square = [
            PathCmd::MoveTo(Point::new(1, 1)),
            PathCmd::LineTo(Point::new(4, 1)),
            PathCmd::LineTo(Point::new(4, 3)),
            PathCmd::LineTo(Point::new(1, 3)),
            PathCmd::Close,
        ];
        let mut r = wide(14, 10, BLACK);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        r.fill_path(&square, RED).unwrap();
        only_in_box(&r, (14, 10), (2, 2, 8, 6), RED);
        // A line from (1, 2) to (5, 2), 2 wide: in the device from y 2 to 6 (centre 4), the middle of it at x 6.
        let line = [
            PathCmd::MoveTo(Point::new(1, 2)),
            PathCmd::LineTo(Point::new(5, 2)),
        ];
        let mut r = wide(14, 10, BLACK);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        r.stroke_path(&line, 2, RED).unwrap();
        assert_eq!(at(&r, 6, 3), RED);
        assert_eq!(at(&r, 6, 4), RED);
        assert_eq!(at(&r, 6, 1), BLACK);
        assert_eq!(at(&r, 6, 7), BLACK);
        // No width, no line.
        let mut r = wide(14, 10, BLACK);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        r.stroke_path(&line, 0, RED).unwrap();
        only_in_box(&r, (14, 10), (0, 0, 0, 0), RED);
        // A clip by the square, then everything filled: only the square's device box.
        let mut r = wide(14, 10, BLACK);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        assert!(r.clip_path(&square).unwrap());
        r.fill_rect(Rect::new(0, 0, 7, 5), 0, RED).unwrap();
        only_in_box(&r, (14, 10), (2, 2, 8, 6), RED);
    }

    #[test]
    fn shadows_shapes_and_borders_with_a_gradient_are_drawn_through_a_scale() {
        let hard = Shadow {
            offset: (0, 0),
            blur: 0,
            spread: 0,
            color: BLACK,
        };
        let red = Gradient::vertical(RED, RED);
        // An elevation under a scale: the shadow of the box (2, 2) 4 by 4 is black at its device box [4, 12) squared.
        let mut r = wide(20, 20, WHITE);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        r.draw_elevation(Rect::new(2, 2, 4, 4), Shape::Rect, hard, hard, false)
            .unwrap();
        assert_eq!(at(&r, 7, 7), BLACK);
        assert_eq!(at(&r, 1, 1), WHITE);
        assert_eq!(at(&r, 14, 14), WHITE);
        // An inner shadow: something inside the box [4, 20) squared, and nothing a pixel past it.
        let mut r = wide(40, 40, WHITE);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        let shadow = Shadow {
            offset: (2, 0),
            ..hard
        };
        r.draw_inner_shadow(Rect::new(2, 2, 8, 8), Shape::Rect, shadow)
            .unwrap();
        let mut inside = 0;
        for y in 0..40 {
            for x in 0..40 {
                let moved = at(&r, x, y) != WHITE;
                let in_box = (4..20).contains(&x) && (4..20).contains(&y);
                // A device pixel beside the box can have a part of the pixel at its edge (the scratch is read soft).
                let near = (3..21).contains(&x) && (3..21).contains(&y);
                assert!(near || !moved, "({x}, {y}) is beside the box");
                inside += i32::from(in_box && moved);
            }
        }
        assert!(inside > 0, "the inner shadow is there");
        // A box of a gradient: the colour in it and not beside it.
        let mut r = wide(20, 20, WHITE);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        r.fill_shape(Rect::new(2, 2, 4, 4), Shape::Rect, Paint::Gradient(red))
            .unwrap();
        assert_eq!(at(&r, 7, 7), RED);
        assert_eq!(at(&r, 1, 1), WHITE);
        // A border of a gradient, 2 wide (4 device pixels): at the left edge of the box [4, 20), not in its middle.
        let mut r = wide(30, 30, WHITE);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        let border = Border::painted(2, Paint::Gradient(red));
        r.stroke_shape(Rect::new(2, 2, 8, 8), Shape::Rect, border)
            .unwrap();
        assert_eq!(at(&r, 5, 12), RED);
        assert_eq!(at(&r, 12, 12), WHITE);
        assert_eq!(at(&r, 1, 12), WHITE);
    }

    #[cfg(feature = "text")]
    #[test]
    fn text_under_a_scale_is_drawn_in_a_scratch_with_half_its_size_and_two_pixels_round_it() {
        let style = TextStyle::new(20, WHITE);
        let mut r = wide(400, 300, BLACK);
        r.set_run_time_text(true);
        let size = r.measure_text("Hi", &style);
        assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
        r.draw_text("Hi", Point::new(20, 20), &style).unwrap();
        // The line (as wide as the text, as high as the text or the size) and 12 pixels on every side.
        let (w, h) = (size.w + 24, size.h.max(20) + 24);
        assert_eq!(r.scratch[0].len(), (w * h) as usize);
        assert!(r.scratch[1].len() >= (w * h) as usize);
    }

    #[cfg(feature = "text")]
    #[test]
    fn nothing_is_laid_out_for_a_clip_that_shows_nothing() {
        let style = TextStyle::new(20, WHITE);
        let masks = |clipped: bool| {
            let mut r = wide(100, 60, BLACK);
            r.set_run_time_text(true);
            if clipped {
                r.clip(Rect::new(0, 0, 0, 0)).unwrap();
            }
            assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
            r.draw_text("Hi", Point::new(0, 0), &style).unwrap();
            std::format!("{:?}", r.glyphs)
        };
        assert_eq!(masks(false), "Glyphs { masks: 2, .. }");
        assert_eq!(masks(true), "Glyphs { masks: 0, .. }");
    }

    #[cfg(feature = "gpu")]
    mod gpu {
        use fusuma_render::BlendMode;

        use super::*;

        fn full(e: Result<Option<Rect>, Error<core::convert::Infallible>>) -> Option<Rect> {
            e.unwrap()
        }

        #[test]
        fn regression_extreme_transformed_layer_returns_its_complete_gpu_mix_area() {
            let mut r = wide(64, 4, BLACK);
            assert!(r.transform(Affine::scale(0.5, 1.5)).unwrap());
            let layer = Rect::new(i32::MIN, 0, (i32::MAX as u32) + 101, 2);
            let got = full(r.gpu_push_layer(layer, 128, BlendMode::Normal));
            assert_eq!(got, Some(Rect::new(0, 0, 52, 4)));
        }

        #[test]
        fn a_layer_the_gpu_mixes_is_kept_by_its_device_area_and_alpha() {
            let mut r = wide(50, 40, BLACK);
            r.translate(5, 3).unwrap();
            // Moved by (5, 3): the area is the box moved, cut by the clip, and what is to mix when it is not all.
            let got = full(r.gpu_push_layer(Rect::new(10, 10, 20, 20), 128, BlendMode::Normal));
            assert_eq!(got, Some(Rect::new(15, 13, 20, 20)));
            assert_eq!(r.layer_depth, 1);
            assert_eq!(r.layers[0].area, Rect::new(15, 13, 20, 20));
            assert_eq!(r.layers[0].alpha, 128);
            // At full strength in the normal mode there is nothing to mix; in another mode there is.
            let got = full(r.gpu_push_layer(Rect::new(10, 10, 20, 20), 255, BlendMode::Normal));
            assert_eq!(got, None);
            assert_eq!((r.layer_depth, r.layers[1].alpha), (2, 255));
            let got = full(r.gpu_push_layer(Rect::new(10, 10, 20, 20), 255, BlendMode::Multiply));
            assert_eq!(got, Some(Rect::new(15, 13, 20, 20)));
            // Nothing in view: nothing to mix.
            let got = full(r.gpu_push_layer(Rect::new(100, 100, 5, 5), 128, BlendMode::Normal));
            assert_eq!(got, None);
            assert_eq!(r.layer_depth, 4);
            // The stack holds four.
            let more = r.gpu_push_layer(Rect::new(10, 10, 20, 20), 128, BlendMode::Normal);
            assert!(matches!(more, Err(Error::StackFull)));
            assert_eq!(r.layer_depth, 4);
        }

        #[test]
        fn a_layer_the_gpu_mixes_is_cut_by_the_clip_and_follows_a_transform() {
            let mut r = wide(50, 40, BLACK);
            r.clip(Rect::new(0, 0, 20, 20)).unwrap();
            let got = full(r.gpu_push_layer(Rect::new(10, 10, 20, 20), 128, BlendMode::Normal));
            assert_eq!(got, Some(Rect::new(10, 10, 10, 10)));
            // Under a scale by two the box (5, 5) 4 by 4 is the device box [10, 18) and one pixel less and two more round it.
            let mut r = wide(50, 40, BLACK);
            assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
            let got = full(r.gpu_push_layer(Rect::new(5, 5, 4, 4), 128, BlendMode::Normal));
            assert_eq!(got, Some(Rect::new(9, 9, 11, 11)));
        }

        #[test]
        fn the_gpu_reads_the_clip_and_the_move_and_can_drop_the_transform() {
            let mut r = wide(50, 40, BLACK);
            assert_eq!(r.gpu_clip(), (Rect::new(0, 0, 50, 40), (0, 0)));
            r.translate(5, 3).unwrap();
            r.clip(Rect::new(2, 2, 10, 10)).unwrap();
            assert_eq!(r.gpu_clip(), (Rect::new(7, 5, 10, 10), (5, 3)));
            assert!(r.transform(Affine::scale(2.0, 2.0)).unwrap());
            assert!(r.xf().is_some());
            r.gpu_untransform();
            assert!(r.xf().is_none());
        }

        #[test]
        fn a_group_the_gpu_draws_alone_has_the_area_it_reaches_and_the_clip_is_set_to_it() {
            use super::super::super::Alone;
            let mut r = wide(50, 40, BLACK);
            r.translate(5, 3).unwrap();
            r.clip(Rect::new(0, 0, 30, 30)).unwrap();
            let got = r
                .gpu_push_alone(Rect::new(10, 10, 20, 20), Alone::Mask)
                .unwrap()
                .unwrap();
            // The box moved is (15, 13) 20 by 20; the clip (5, 3) 30 by 30 cuts it to 20 by 20: (15, 13) to (35, 33).
            assert_eq!(got.device, Rect::new(15, 13, 20, 20));
            assert_eq!(got.area, Rect::new(15, 13, 20, 20));
            assert_eq!(got.put, Rect::new(15, 13, 20, 20));
            assert_eq!(r.layer_depth, 1);
            assert_eq!(r.layers[0].area, got.area);
            assert!(r.layers[0].alone.is_some());
            assert_eq!(r.layers[0].clip, Rect::new(5, 3, 30, 30));
            assert_eq!(r.state.clip, got.area);
            // A second one is the next layer's.
            let second = r
                .gpu_push_alone(Rect::new(10, 10, 4, 4), Alone::Mask)
                .unwrap()
                .unwrap();
            assert_eq!(r.layer_depth, 2);
            assert_eq!(r.layers[1].area, second.area);
            // Out of view: no area, nothing kept alone, a layer open all the same.
            let mut r = wide(50, 40, BLACK);
            let none = r
                .gpu_push_alone(Rect::new(100, 100, 5, 5), Alone::Mask)
                .unwrap();
            assert!(none.is_none());
            assert_eq!(r.layer_depth, 1);
            assert!(r.layers[0].alone.is_none());
            assert_eq!(r.state.clip, Rect::new(0, 0, 50, 40));
            // Four open: no more.
            for _ in 1..4 {
                r.gpu_push_alone(Rect::new(1, 1, 4, 4), Alone::Mask)
                    .unwrap();
            }
            let more = r.gpu_push_alone(Rect::new(1, 1, 4, 4), Alone::Mask);
            assert!(matches!(more, Err(Error::StackFull)));
        }

        #[test]
        fn a_filter_group_the_gpu_draws_alone_is_drawn_as_far_past_the_clip_as_the_filter_reaches()
        {
            use fusuma_render::effects::Filter;

            use super::super::super::Alone;
            // A drop shadow moved 9 reaches 9 pixels: the box (15, 13) 20 by 20 is drawn on (6, 4) 38 by 38, cut by the
            // picture.
            let mut r = wide(50, 40, BLACK);
            r.translate(5, 3).unwrap();
            let filter = Filter::DropShadow {
                offset: (7, -9),
                sigma: 0,
                color: BLACK,
            };
            let got = r
                .gpu_push_alone(Rect::new(10, 10, 20, 20), Alone::Filter(filter))
                .unwrap()
                .unwrap();
            assert_eq!(got.device, Rect::new(15, 13, 20, 20));
            assert_eq!(got.area, Rect::new(6, 4, 38, 36));
            assert_eq!(got.put, Rect::new(6, 4, 38, 36));
            // A reach beyond any picture is held to a quarter of what a pixel count can hold: the whole picture.
            let mut r = wide(50, 40, BLACK);
            let filter = Filter::DropShadow {
                offset: (i32::MIN, 0),
                sigma: 0,
                color: BLACK,
            };
            let got = r
                .gpu_push_alone(Rect::new(10, 10, 20, 20), Alone::Filter(filter))
                .unwrap()
                .unwrap();
            assert_eq!(got.area, Rect::new(0, 0, 50, 40));
        }
    }
}
