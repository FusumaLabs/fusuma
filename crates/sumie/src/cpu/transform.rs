//! Drawing under an affine transform that is more than a move by whole pixels (`alloc` only).
//!
//! Boxes, circles, shapes, paths and strokes are outlines in user space whose points are mapped through the transform
//! before they are filled, so their edges are exact at any scale or turn. Text, images, gradients, shaders and shadows
//! are drawn as they are into a scratch picture (premultiplied RGBA8, user pixels), which is then sampled through the
//! inverse transform, bilinear, inside the clip: sharp under a turn or a scale down, soft under a scale up.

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

/// The widest or tallest scratch picture, in pixels: past that the drawing is cut to it.
const MOST: i64 = 4096;

/// Where a point of the outline (units of 1/256 px) goes under `xf`.
fn map_units(xf: Affine, (x, y): (i64, i64)) -> (i64, i64) {
    let u = fill::SUB as f32;
    let (dx, dy) = xf.apply((x as f32 / u, y as f32 / u));
    let c = |v: f32| (v * u).clamp(i32::MIN as f32, i32::MAX as f32) as i64;
    (c(dx), c(dy))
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
    let (x1, y1) = (x0 + rect.w as f32, y0 + rect.h as f32);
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
        mut outline: fill::Outline,
        rule: fill::Rule,
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        if color.a == 0 {
            return Ok(());
        }
        outline.map(|p| map_units(xf, p));
        self.coverage(&outline, rule, color)
    }

    pub(super) fn xf_path(
        &mut self,
        xf: Affine,
        path: &[PathCmd],
        color: Color,
    ) -> Result<(), Error<T::Error>> {
        let o = fill::Outline::fill(path, (0, 0)).map_err(|_| Error::TooComplex)?;
        self.fill_mapped(xf, o, fill::Rule::EvenOdd, color)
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
        let o = fill::Outline::stroke(path, width, (0, 0)).map_err(|_| Error::TooComplex)?;
        self.fill_mapped(xf, o, fill::Rule::NonZero, color)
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
        let o = shape::outline(rect, shape, (0, 0), ring).map_err(|_| Error::TooComplex)?;
        self.fill_mapped(xf, o, rule, color)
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
    pub(super) fn xf_clip(
        &mut self,
        xf: Affine,
        mut outline: fill::Outline,
        rule: fill::Rule,
    ) -> Result<(), Error<T::Error>> {
        outline.map(|p| map_units(xf, p));
        self.clip_by(|bounds, put| {
            fill::rasterize(&outline, rule, bounds, |y, x, run| match run {
                fill::Run::Solid(n) => put(y, x, &[255; 1][..], n),
                fill::Run::Edge(a) => put(y, x, a, 0),
            })
            .map_err(|_| Error::TooComplex)
        })
    }

    pub(super) fn xf_clip_shape(
        &mut self,
        xf: Affine,
        rect: Rect,
        shape: Shape,
    ) -> Result<(), Error<T::Error>> {
        let o = shape::outline(rect, shape, (0, 0), None).map_err(|_| Error::TooComplex)?;
        self.xf_clip(xf, o, fill::Rule::NonZero)
    }

    pub(super) fn xf_clip_path(
        &mut self,
        xf: Affine,
        path: &[PathCmd],
    ) -> Result<(), Error<T::Error>> {
        let o = fill::Outline::fill(path, (0, 0)).map_err(|_| Error::TooComplex)?;
        self.xf_clip(xf, o, fill::Rule::EvenOdd)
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
        let mut scratch = Scratch::with_layers(frame, room);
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
        let device = bounds(xf, seen).intersect(&clip);
        let (sx, sy) = (seen.x as f32, seen.y as f32);
        // The box's own coverage of each device pixel, where it has an edge.
        let (dw, dh) = (device.w as usize, device.h as usize);
        let mut inside = core::mem::take(&mut self.scratch_cover);
        inside.clear();
        if let Some(e) = edge {
            inside.resize(dw * dh, 0);
            let mut o =
                shape::outline(e, Shape::Rect, (0, 0), None).map_err(|_| Error::TooComplex)?;
            o.map(|p| map_units(xf, p));
            let (x0, y0) = (i64::from(device.x), i64::from(device.y));
            fill::rasterize(
                &o,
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
            .map_err(|_| Error::TooComplex)?;
        }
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
                    if edge.is_some() {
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
                    if let Err(e) = self.blend_plain_one(px_x, y, alpha, px(color)) {
                        self.scratch_cover = inside;
                        return Err(e);
                    }
                }
                x += n as i32;
            }
        }
        self.scratch_cover = inside;
        Ok(())
    }

    pub(super) fn xf_text(
        &mut self,
        xf: Affine,
        text: &str,
        at: Point,
        style: &TextStyle,
    ) -> Result<(), Error<T::Error>> {
        let size = self.measure_text(text, style);
        let left = fusuma_render::left_edge(at.x, size.w, style.align);
        // A little room round the line for what reaches past its box (accents, a slanted letter).
        let user = grown(
            Rect::new(left, at.y, size.w, size.h.max(style.size)),
            style.size / 2 + 2,
        );
        self.through_scratch(xf, user, None, |s| s.draw_text(text, at, style))
    }

    pub(super) fn xf_image(
        &mut self,
        xf: Affine,
        image: &Image<'_>,
        rect: Rect,
    ) -> Result<(), Error<T::Error>> {
        self.through_scratch(xf, rect, Some(rect), |s| s.draw_image_in(image, rect))
    }

    pub(super) fn xf_fill_image(
        &mut self,
        xf: Affine,
        rect: Rect,
        image: &Image<'_>,
        place: Rect,
        extend: fusuma_render::Extend,
    ) -> Result<(), Error<T::Error>> {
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
