#![doc = include_str!("../README.md")]
#![cfg_attr(not(test), no_std)]

extern crate alloc;

use fusuma_render::{BlendMode, Renderer};
pub use fusuma_render_vello_common::Scene;
use fusuma_render_vello_common::{
    Backend, MAX_SIDE, PaintType,
    kurbo::{Affine, BezPath, Rect as KRect},
    peniko::Fill,
    stroke,
};
use vello_cpu::{Pixmap, RenderContext, Resources};

/// The most memory a damaged region is rasterised through at once, in bytes: the extra RAM a partial render costs,
/// whatever the size of the region (a 410-pixel-wide band of 78 rows).
pub const SCRATCH_BYTES: usize = 128 * 1024;

/// The most picture moves one frame may ask for.
const MAX_SHIFTS: usize = 4;

/// The Fusuma renderer on `vello_cpu`.
pub type VelloCpu = Backend<CpuScene>;

/// A `vello_cpu` context and the pixmap it renders into.
#[derive(Debug)]
pub struct CpuScene {
    ctx: RenderContext,
    resources: Resources,
    target: Pixmap,
    size: (u16, u16),
    dirty: bool,
    /// The parts of the next frame that matter, from [`Scene::add_damage`] and [`Scene::set_damage`].
    damage: alloc::vec::Vec<(i32, i32, u32, u32)>,
    /// Moves of the picture to make before the damage is rendered, from [`Scene::shift`].
    shifts: alloc::vec::Vec<((i32, i32, u32, u32), i32)>,
    /// The reused buffer a damaged region is rasterised through, in bands.
    scratch: alloc::vec::Vec<u8>,
    /// The clips pushed and not yet popped, each with the transform it was pushed under: emptying the scene after a render
    /// (`forget_drawn`) drops the context's own clip stack, and a clip still open (the picture was read between a `clip` and
    /// its `restore`) has to be pushed again or the `restore` pops what is not there.
    open_clips: alloc::vec::Vec<fusuma_render_vello_common::OpenClip>,
    /// Draw commands in the scene not yet in the picture; for the tests, which check the scene does not grow.
    #[cfg(test)]
    queued: u32,
}

impl CpuScene {
    /// A transparent scene of `width` x `height` pixels; `None` when a side is zero or above
    /// `u16::MAX`.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Option<Self> {
        Self::build(width, height, None)
    }

    /// Like [`new`](Self::new), with `threads` worker threads for the rasterizer (0: the thread that renders does all of it).
    /// Only has an effect with the `multithreading` feature; without it the answer is the same single-threaded scene.
    #[must_use]
    pub fn with_threads(width: u32, height: u32, threads: u16) -> Option<Self> {
        Self::build(width, height, Some(threads))
    }

    fn build(width: u32, height: u32, threads: Option<u16>) -> Option<Self> {
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return None;
        }
        let (w, h) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
        Some(Self {
            ctx: match threads {
                Some(num_threads) => RenderContext::new_with(
                    w,
                    h,
                    vello_cpu::RenderSettings {
                        num_threads,
                        ..vello_cpu::RenderSettings::default()
                    },
                ),
                None => RenderContext::new(w, h),
            },
            resources: Resources::new(),
            target: Pixmap::new(w, h),
            size: (w, h),
            dirty: true,
            damage: alloc::vec::Vec::new(),
            shifts: alloc::vec::Vec::new(),
            scratch: alloc::vec::Vec::new(),
            open_clips: alloc::vec::Vec::new(),
            #[cfg(test)]
            queued: 0,
        })
    }

    /// Brings the picture up to date: the moves of what was drawn before, then the parts that changed. With no part
    /// named the whole scene is rendered; with some named, only those.
    ///
    /// The scene holds only what was drawn since the last render, drawn **over** the picture (`SrcOver`), and is
    /// emptied afterwards. Before, a frame that did not clear the whole surface (every partial redraw: a hover, a
    /// press, each scroll step) left its commands in the scene, so each frame rendered all of them again: on the S3
    /// watch a scroll step grew from 135 to 290 us of host time for the same 2800 pixels within eight frames, and
    /// the memory grew with it. Painting over the picture gives the same pixels, because it holds exactly what those
    /// old commands drew.
    fn render_frame(&mut self) {
        self.close_open();
        // With worker threads the scene has to be flushed after its last command (ending the groups is one), or rendering panics.
        self.ctx.flush();
        let damage = core::mem::take(&mut self.damage);
        let shifts = core::mem::take(&mut self.shifts);
        let whole = (0, 0, self.size.0, self.size.1);
        let mut parts: alloc::vec::Vec<(u16, u16, u16, u16)> = alloc::vec::Vec::new();
        let mut full = damage.is_empty() && shifts.is_empty();
        for r in damage {
            match self.clip_damage(r) {
                Some(p) if (p.0, p.1, p.2, p.3) == (0, 0, whole.2, whole.3) => full = true,
                Some(p) => parts.push(p),
                None => {
                    // Empty, or the whole surface: told apart here.
                    if r.2 > 0 && r.3 > 0 && self.covers_surface(r) {
                        full = true;
                    }
                }
            }
        }
        if full {
            let settings = vello_cpu::RasterizerSettings {
                target_init: vello_cpu::TargetInit::SrcOver,
                ..vello_cpu::RasterizerSettings::default()
            };
            self.ctx
                .render_with(&mut self.target, &mut self.resources, settings);
        } else {
            for (region, dy) in shifts {
                self.shift_picture(region, dy);
            }
            for p in parts {
                self.render_region(p);
            }
        }
        self.forget_drawn();
    }

    /// Ends the groups that are open, and the clips with them (they end in order), before a render: Vello does not render a
    /// scene with a layer open. `forget_drawn` begins them again.
    fn close_open(&mut self) {
        if self.open_clips.iter().all(|c| c.2.is_none()) {
            return;
        }
        for (_, _, opacity, _) in self.open_clips.iter().rev() {
            match opacity {
                None => self.ctx.pop_clip(),
                Some(_) => self.ctx.pop_layer(),
            }
        }
    }

    /// Empties the scene once its commands are in the picture, keeping the drawing state (transform, paint, stroke,
    /// fill rule, blend mode) that the next commands are drawn with.
    fn forget_drawn(&mut self) {
        let transform = *self.ctx.transform();
        let paint_transform = *self.ctx.paint_transform();
        let paint = self.ctx.paint().clone();
        let stroke = self.ctx.stroke().clone();
        let fill_rule = *self.ctx.fill_rule();
        let blend = self.ctx.blend_mode();
        self.ctx.reset();
        #[cfg(test)]
        {
            self.queued = 0;
        }
        // The clips still open come back, each under the transform it had.
        for (rect, at, opacity, edge) in &self.open_clips {
            self.ctx.set_transform(*at);
            match opacity {
                None => match fusuma_render_vello_common::clip_path_of(rect, edge) {
                    Some(path) => self.ctx.push_clip_path(&path),
                    None => self.ctx.push_clip_rect(rect),
                },
                // A group that was open when the picture was read goes on as a new one.
                Some(layer) => {
                    let (path, blend, opacity, mask, filter) =
                        fusuma_render_vello_common::layer_args(rect, layer);
                    self.ctx
                        .push_layer(Some(&path), blend, opacity, mask, filter);
                }
            }
        }
        self.ctx.set_transform(transform);
        self.ctx.set_paint_transform(paint_transform);
        self.ctx.set_paint(paint);
        self.ctx.set_stroke(stroke);
        self.ctx.set_fill_rule(fill_rule);
        self.ctx.set_blend_mode(blend);
    }

    /// Whether `region` covers the whole surface.
    fn covers_surface(&self, r: (i32, i32, u32, u32)) -> bool {
        let (w, h) = (i64::from(self.size.0), i64::from(self.size.1));
        i64::from(r.0) <= 0
            && i64::from(r.1) <= 0
            && i64::from(r.0) + i64::from(r.2) >= w
            && i64::from(r.1) + i64::from(r.3) >= h
    }

    /// Moves the rows of `region` down by `dy` (up when negative) in the picture. What comes in at an edge is left
    /// as it was; the frame renders it.
    fn shift_picture(&mut self, region: (i32, i32, u32, u32), dy: i32) {
        let Some((x, y, w, h)) = self.clip_rect(region) else {
            return;
        };
        let (x, y, w, h) = (
            usize::from(x),
            usize::from(y),
            usize::from(w),
            usize::from(h),
        );
        let by = usize::try_from(dy.unsigned_abs()).unwrap_or(usize::MAX);
        if by == 0 || by >= h {
            return;
        }
        let (stride, row) = (usize::from(self.size.0) * 4, w * 4);
        let data = self.target.data_as_u8_slice_mut();
        let copy = |data: &mut [u8], from: usize, to: usize| {
            let (a, b) = (from * stride + x * 4, to * stride + x * 4);
            data.copy_within(a..a + row, b);
        };
        if dy > 0 {
            // Down: the bottom rows first, so a row is not overwritten before it has moved.
            for to in (y + by..y + h).rev() {
                copy(data, to - by, to);
            }
        } else {
            for to in y..y + h - by {
                copy(data, to + by, to);
            }
        }
    }

    /// `region` cut to the surface, as (x, y, width, height) in pixels; `None` when it is empty or is the whole
    /// surface (a full render is then the same work, without the copy).
    fn clip_damage(&self, region: (i32, i32, u32, u32)) -> Option<(u16, u16, u16, u16)> {
        let p = self.clip_rect(region)?;
        let whole = (0, 0, self.size.0, self.size.1);
        ((p.0, p.1, p.2, p.3) != whole).then_some(p)
    }

    /// `region` cut to the surface; `None` when nothing is left.
    fn clip_rect(&self, region: (i32, i32, u32, u32)) -> Option<(u16, u16, u16, u16)> {
        let (w, h) = (i64::from(self.size.0), i64::from(self.size.1));
        let (x0, y0) = (
            i64::from(region.0).clamp(0, w),
            i64::from(region.1).clamp(0, h),
        );
        let x1 = (i64::from(region.0) + i64::from(region.2)).clamp(0, w);
        let y1 = (i64::from(region.1) + i64::from(region.3)).clamp(0, h);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some((x0 as u16, y0 as u16, (x1 - x0) as u16, (y1 - y0) as u16))
    }

    /// Rasterises only `region` of the scene and copies it into the picture: the cost follows the area that
    /// changed, not the surface. It works in bands of rows through one reused buffer of at most [`SCRATCH_BYTES`],
    /// so a large region does not allocate a second picture-sized pixmap.
    fn render_region(&mut self, (x, y, w, h): (u16, u16, u16, u16)) {
        let row = usize::from(w) * 4;
        let band = (SCRATCH_BYTES / row.max(1)).clamp(1, usize::from(h));
        let stride = usize::from(self.size.0) * 4;
        let mut top = 0usize;
        while top < usize::from(h) {
            let rows = band.min(usize::from(h) - top);
            let bytes = rows * row;
            if self.scratch.len() < bytes {
                self.scratch.resize(bytes, 0);
            }
            // `rows` is at most `h`, so it fits a u16.
            // The band starts as the picture has it, and the scene is drawn over it.
            let src = self.target.data_as_u8_slice();
            for r in 0..rows {
                let at = (usize::from(y) + top + r) * stride + usize::from(x) * 4;
                self.scratch[r * row..(r + 1) * row].copy_from_slice(&src[at..at + row]);
            }
            let Some(part) = vello_cpu::PixmapMut::new(w, rows as u16, &mut self.scratch[..bytes])
            else {
                return;
            };
            let settings = vello_cpu::RasterizerSettings {
                offset: (-i32::from(x), -(i32::from(y) + top as i32)),
                target_init: vello_cpu::TargetInit::SrcOver,
                ..vello_cpu::RasterizerSettings::default()
            };
            self.ctx.render_with(part, &mut self.resources, settings);
            let dst = self.target.data_as_u8_slice_mut();
            for r in 0..rows {
                let at = (usize::from(y) + top + r) * stride + usize::from(x) * 4;
                dst[at..at + row].copy_from_slice(&self.scratch[r * row..(r + 1) * row]);
            }
            top += rows;
        }
    }

    /// The context, for what Vello offers beyond Fusuma's trait (layers, filters, blurs).
    /// Anything drawn through it shows up in the next frame.
    pub fn context_mut(&mut self) -> &mut RenderContext {
        self.dirty = true;
        &mut self.ctx
    }
}

impl Scene for CpuScene {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn reset(&mut self) {
        self.ctx.reset();
        self.open_clips.clear();
        #[cfg(test)]
        {
            self.queued = 0;
        }
        self.dirty = true;
        self.damage.clear();
        self.shifts.clear();
    }

    fn set_damage(&mut self, region: (i32, i32, u32, u32)) {
        // A frame that said which parts it draws (`add_damage`) knows better than a platform's bounding box.
        if self.damage.is_empty() {
            self.damage.push(region);
        }
    }

    fn add_damage(&mut self, region: (i32, i32, u32, u32)) {
        self.damage.push(region);
    }

    fn shift(&mut self, region: (i32, i32, u32, u32), dy: i32) -> bool {
        // More than a few moves in one frame is not a scroll: let the caller redraw.
        if self.shifts.len() >= MAX_SHIFTS {
            return false;
        }
        self.shifts.push((region, dy));
        true
    }

    fn set_translation(&mut self, dx: f64, dy: f64) {
        self.ctx.set_transform(Affine::translate((dx, dy)));
    }

    fn set_paint(&mut self, paint: PaintType) {
        self.ctx.set_paint(paint);
    }

    fn set_paint_transform(&mut self, transform: Affine) {
        self.ctx.set_paint_transform(transform);
    }

    fn fill_rect(&mut self, rect: &KRect) {
        self.ctx.fill_rect(rect);
        self.dirty = true;
        #[cfg(test)]
        {
            self.queued += 1;
        }
    }

    fn fill_path(&mut self, path: &BezPath) {
        self.ctx.set_fill_rule(Fill::EvenOdd);
        self.ctx.fill_path(path);
        self.ctx.set_fill_rule(Fill::NonZero);
        self.dirty = true;
        #[cfg(test)]
        {
            self.queued += 1;
        }
    }

    fn stroke_path(&mut self, path: &BezPath, width: f64) {
        self.ctx.set_stroke(stroke(width));
        self.ctx.stroke_path(path);
        self.dirty = true;
        #[cfg(test)]
        {
            self.queued += 1;
        }
    }

    fn push_clip(&mut self, rect: &KRect) {
        self.open_clips.push((
            *rect,
            *self.ctx.transform(),
            None,
            fusuma_render_vello_common::Edge::Square,
        ));
        self.ctx.push_clip_rect(rect);
    }

    fn push_rounded_clip(&mut self, rect: &KRect, radius: f64) {
        self.open_clips.push((
            *rect,
            *self.ctx.transform(),
            None,
            fusuma_render_vello_common::Edge::Round(radius),
        ));
        self.ctx
            .push_clip_path(&fusuma_render_vello_common::kurbo::Shape::to_path(
                &fusuma_render_vello_common::kurbo::RoundedRect::from_rect(*rect, radius),
                0.1,
            ));
    }

    fn push_path_clip(
        &mut self,
        path: &alloc::sync::Arc<fusuma_render_vello_common::kurbo::BezPath>,
    ) {
        let rect = fusuma_render_vello_common::kurbo::Shape::bounding_box(&**path);
        self.open_clips.push((
            rect,
            *self.ctx.transform(),
            None,
            fusuma_render_vello_common::Edge::Path(path.clone()),
        ));
        self.ctx.push_clip_path(path);
    }

    fn pop_clip(&mut self) {
        self.open_clips.pop();
        self.ctx.pop_clip();
    }

    fn has_groups(&self) -> bool {
        true
    }

    fn push_group(&mut self, rect: &KRect, opacity: f32, mode: BlendMode) -> bool {
        self.open_clips.push((
            *rect,
            *self.ctx.transform(),
            Some(fusuma_render_vello_common::Layer::Fade(opacity, mode)),
            fusuma_render_vello_common::Edge::Square,
        ));
        self.ctx.push_layer(
            Some(&fusuma_render_vello_common::kurbo::Shape::to_path(
                rect, 0.1,
            )),
            Some(fusuma_render_vello_common::peniko_blend(mode)),
            Some(opacity),
            None,
            None,
        );
        self.dirty = true;
        true
    }

    fn push_special(&mut self, rect: &KRect, layer: &fusuma_render_vello_common::Layer) -> bool {
        // Vello's worker threads cannot run a filter yet (it panics), so a blur layer goes undrawn there, as on a renderer
        // with no blur: the caller draws the group as it is.
        if matches!(layer, fusuma_render_vello_common::Layer::Blur(_))
            && self.ctx.render_settings().num_threads > 0
        {
            return false;
        }
        self.open_clips.push((
            *rect,
            *self.ctx.transform(),
            Some(layer.clone()),
            fusuma_render_vello_common::Edge::Square,
        ));
        let (path, blend, opacity, mask, filter) =
            fusuma_render_vello_common::layer_args(rect, layer);
        self.ctx
            .push_layer(Some(&path), blend, opacity, mask, filter);
        self.dirty = true;
        true
    }

    fn pop_group(&mut self) {
        self.open_clips.pop();
        self.ctx.pop_layer();
        self.dirty = true;
    }

    #[cfg(feature = "text")]
    fn can_draw_glyphs(&self) -> bool {
        true
    }

    #[cfg(feature = "text")]
    fn draw_glyphs(
        &mut self,
        font: &fusuma_render_vello_common::peniko::FontData,
        size: f32,
        glyphs: &[fusuma_text::Glyph],
        origin: (f64, f64),
    ) -> bool {
        let (ox, oy) = (origin.0 as f32, origin.1 as f32);
        let placed: alloc::vec::Vec<vello_cpu::Glyph> = glyphs
            .iter()
            .map(|g| vello_cpu::Glyph {
                id: g.id,
                x: g.x + ox,
                y: g.y + oy,
            })
            .collect();
        let drawn = self
            .ctx
            .glyph_run(&mut self.resources, font)
            .font_size(size)
            .hint(true)
            .fill_glyphs(placed.into_iter())
            .is_ok();
        self.dirty = true;
        #[cfg(test)]
        {
            self.queued += 1;
        }
        drawn
    }

    fn pixels(&mut self) -> &[u8] {
        if self.dirty {
            self.ctx.flush();
            self.render_frame();
            self.dirty = false;
        }
        self.target.data_as_u8_slice()
    }
}

/// A renderer on a new transparent surface; `None` when a side is zero or above `u16::MAX`.
#[must_use]
pub fn new(width: u32, height: u32) -> Option<VelloCpu> {
    CpuScene::new(width, height).map(Backend::new)
}

/// The PNG encoder failed.
#[cfg(feature = "png")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodeError(pub alloc::string::String);

/// The surface as a PNG file.
///
/// # Errors
/// [`EncodeError`] with the encoder's message.
#[cfg(feature = "png")]
pub fn png(renderer: &VelloCpu) -> Result<alloc::vec::Vec<u8>, EncodeError> {
    renderer.with_scene(|scene| {
        let (w, h) = scene.size();
        let rgba = scene.pixels().to_vec();
        let mut pixmap = Pixmap::new(w, h);
        pixmap.data_as_u8_slice_mut().copy_from_slice(&rgba);
        pixmap
            .into_png()
            .map_err(|e| EncodeError(alloc::string::ToString::to_string(&e)))
    })
}

/// Which renderer trait this is, for a doc test of the bound.
#[doc(hidden)]
pub fn assert_renderer<R: Renderer>(_: &R) {}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::{Color, Point, Probe, Rect};

    #[test]
    fn passes_the_shared_conformance_suite() {
        fusuma_render::conformance::run_all(|| new(64, 64).unwrap());
        fusuma_render::conformance::run_all(|| new(200, 120).unwrap());
    }

    #[test]
    fn a_group_is_faded_as_one_also_when_ended_out_of_order_or_read_half_way() {
        use fusuma_render::Renderer;
        let red = Color::rgb(255, 0, 0);
        let mut r = new(64, 64).unwrap();
        assert!(r.capabilities().layers);
        r.clear(Color::WHITE).unwrap();
        assert!(r.push_layer(Rect::new(8, 8, 40, 40), 128).unwrap());
        r.fill_rect(Rect::new(10, 10, 20, 20), 0, red).unwrap();
        r.fill_rect(Rect::new(20, 20, 20, 20), 0, red).unwrap();
        // Cut to its area.
        r.fill_rect(Rect::new(0, 0, 64, 4), 0, red).unwrap();
        r.pop_layer().unwrap();
        let (alone, both) = (r.pixel(12, 12).unwrap(), r.pixel(25, 25).unwrap());
        assert_eq!(alone, both);
        assert!((120..136).contains(&alone.g), "{alone:?}");
        assert_eq!(r.pixel(30, 2), Some(Color::WHITE));
        // Nothing is left open: the next shape is whole.
        r.fill_rect(Rect::new(50, 50, 4, 4), 0, red).unwrap();
        assert_eq!(r.pixel(51, 51), Some(red));

        // A restore before the layer ended, with a clip begun inside it: both end, in order, and the late `pop_layer` and
        // what follows find the scene as it was before the save.
        let mut r = new(64, 64).unwrap();
        r.clear(Color::WHITE).unwrap();
        r.save().unwrap();
        r.clip(Rect::new(0, 0, 60, 60)).unwrap();
        assert!(r.push_layer(Rect::new(0, 0, 40, 40), 128).unwrap());
        r.clip(Rect::new(0, 0, 30, 30)).unwrap();
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, red).unwrap();
        r.restore().unwrap();
        // The restore ended the layer: this is outside its area and whole.
        r.fill_rect(Rect::new(50, 50, 4, 4), 0, red).unwrap();
        r.pop_layer().unwrap();
        assert_eq!(r.pop_layer(), Err(fusuma_render::Error::StackEmpty));
        assert_eq!(r.pixel(51, 51), Some(red));
        assert!((120..136).contains(&r.pixel(10, 10).unwrap().g));
        assert_eq!(r.pixel(35, 35), Some(Color::WHITE));

        // And a layer ended with a clip of an inner save still open: the save's restore pops nothing twice.
        let mut r = new(64, 64).unwrap();
        r.clear(Color::WHITE).unwrap();
        assert!(r.push_layer(Rect::new(0, 0, 40, 40), 128).unwrap());
        r.save().unwrap();
        r.clip(Rect::new(0, 0, 30, 30)).unwrap();
        r.save().unwrap();
        r.pop_layer().unwrap();
        r.restore().unwrap();
        r.restore().unwrap();
        assert!(r.restore().is_err());

        // The picture read in the middle of a group: the group goes on.
        let mut r = new(64, 64).unwrap();
        r.clear(Color::WHITE).unwrap();
        assert!(r.push_layer(Rect::new(0, 0, 40, 40), 128).unwrap());
        r.fill_rect(Rect::new(0, 0, 10, 10), 0, red).unwrap();
        let _ = r.pixel(5, 5);
        r.fill_rect(Rect::new(20, 20, 10, 10), 0, red).unwrap();
        r.pop_layer().unwrap();
        assert!((120..136).contains(&r.pixel(25, 25).unwrap().g));
        r.fill_rect(Rect::new(50, 50, 4, 4), 0, red).unwrap();
        assert_eq!(r.pixel(51, 51), Some(red));

        // Deeper than allowed is an error, at full strength or out of sight there is no group.
        let mut r = new(64, 64).unwrap();
        assert!(!r.push_layer(Rect::new(0, 0, 40, 40), 255).unwrap());
        assert!(!r.push_layer(Rect::new(100, 100, 40, 40), 9).unwrap());
        for _ in 2..fusuma_render_vello_common::LAYER_DEPTH {
            r.push_layer(Rect::new(0, 0, 4, 4), 9).unwrap();
        }
        assert_eq!(
            r.push_layer(Rect::new(0, 0, 4, 4), 9),
            Err(fusuma_render::Error::StackFull)
        );
    }

    #[test]
    fn sizes_that_cannot_exist_are_refused() {
        assert!(new(0, 10).is_none());
        assert!(new(10, 0).is_none());
        assert!(new(MAX_SIDE + 1, 10).is_none());
        assert!(new(10, MAX_SIDE + 1).is_none());
    }

    #[test]
    fn drawing_after_reading_pixels_keeps_working() {
        let mut r = new(16, 16).unwrap();
        r.clear(Color::BLACK).unwrap();
        r.fill_rect(Rect::new(0, 0, 4, 4), 0, Color::rgb(255, 0, 0))
            .unwrap();
        assert_eq!(r.pixel(1, 1).unwrap(), Color::rgb(255, 0, 0));
        r.fill_rect(Rect::new(8, 8, 4, 4), 0, Color::rgb(0, 255, 0))
            .unwrap();
        assert_eq!(
            r.pixel(9, 9).unwrap(),
            Color::rgb(0, 255, 0),
            "drawn after a read"
        );
        assert_eq!(
            r.pixel(1, 1).unwrap(),
            Color::rgb(255, 0, 0),
            "earlier drawing is kept"
        );
    }

    #[test]
    fn many_frames_of_clear_and_draw_do_not_grow_the_scene() {
        let mut r = new(64, 64).unwrap();
        for i in 0..200 {
            r.clear(Color::BLACK).unwrap();
            r.fill_circle(Point::new(i % 60, 30), 5, Color::WHITE)
                .unwrap();
            assert_eq!(r.pixel(i % 60, 30).unwrap(), Color::WHITE);
        }
    }

    #[test]
    fn png_has_the_signature_and_decodes_to_the_size() {
        let mut r = new(30, 20).unwrap();
        r.clear(Color::rgb(10, 20, 30)).unwrap();
        let bytes = png(&r).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let back = Pixmap::from_png(std::io::Cursor::new(&bytes)).unwrap();
        assert_eq!((back.width(), back.height()), (30, 20));
        let c = back.data()[0];
        assert_eq!((c.r, c.g, c.b, c.a), (10, 20, 30, 255));
    }

    #[test]
    fn the_context_is_open_for_what_vello_offers_beyond_the_trait() {
        use fusuma_render_vello_common::{color::AlphaColor, kurbo::Rect as K};
        let mut r = new(16, 16).unwrap();
        r.clear(Color::BLACK).unwrap();
        r.with_scene(|s| {
            let ctx = s.context_mut();
            ctx.set_paint(AlphaColor::from_rgba8(255, 255, 255, 255));
            ctx.fill_rect(&K::new(2.0, 2.0, 6.0, 6.0));
        });
        assert_eq!(r.pixel(3, 3).unwrap(), Color::WHITE);
    }

    /// One scene on both backends: shapes without curves, text and an image must match, because
    /// the two backends share the fonts and the rules.
    fn scene<R: fusuma_render::Renderer>(r: &mut R) {
        use fusuma_render::{Align, Font, Image, TextStyle};
        let white = Color::WHITE;
        r.clear(Color::rgb(24, 24, 32)).unwrap();
        r.fill_rect(Rect::new(8, 8, 100, 40), 0, Color::rgb(0, 160, 160))
            .unwrap();
        r.stroke_rect(Rect::new(8, 60, 100, 30), 0, 2, Color::rgb(250, 200, 0))
            .unwrap();
        r.draw_text(
            "Dodai",
            Point::new(12, 14),
            &TextStyle::new(20, white).font(Font::Bitmap),
        )
        .unwrap();
        r.draw_text(
            "Fusuma",
            Point::new(110, 70),
            &TextStyle::new(14, white)
                .font(Font::Bitmap)
                .aligned(Align::Right),
        )
        .unwrap();
        r.save().unwrap();
        r.translate(120, 10).unwrap();
        r.clip(Rect::new(0, 0, 30, 30)).unwrap();
        r.fill_rect(Rect::new(-10, -10, 60, 60), 0, Color::rgb(200, 40, 40))
            .unwrap();
        r.draw_text(
            "clip",
            Point::new(2, 8),
            &TextStyle::new(10, white).font(Font::Bitmap),
        )
        .unwrap();
        r.restore().unwrap();
        let data = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 0,
        ];
        r.draw_image(&Image::new(2, 2, &data).unwrap(), Point::new(150, 100))
            .unwrap();
    }

    #[test]
    fn the_same_scene_looks_the_same_as_on_the_integer_backend() {
        use fusuma_render_integer::{Embedded, Frame};
        let mut a = new(180, 120).unwrap();
        let mut b = Embedded::new(Frame::new(180, 120, vec![0u16; 180 * 120]).unwrap());
        scene(&mut a);
        scene(&mut b);
        let differing = (0..120)
            .flat_map(|y| (0..180).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
                p.r.abs_diff(q.r) > 10 || p.g.abs_diff(q.g) > 10 || p.b.abs_diff(q.b) > 10
            })
            .count();
        assert_eq!(
            differing, 0,
            "{differing} pixels differ between the backends"
        );
    }

    #[test]
    fn curves_agree_with_the_integer_backend_except_on_their_edges() {
        use fusuma_render::triangle;
        use fusuma_render_integer::{Embedded, Frame};
        fn curves<R: fusuma_render::Renderer>(r: &mut R) {
            r.clear(Color::BLACK).unwrap();
            r.fill_circle(Point::new(40, 40), 25, Color::WHITE).unwrap();
            r.fill_rect(Rect::new(80, 10, 50, 50), 14, Color::WHITE)
                .unwrap();
            r.fill_path(
                &triangle(Point::new(10, 110), Point::new(70, 110), Point::new(40, 70)),
                Color::WHITE,
            )
            .unwrap();
        }
        let mut a = new(140, 120).unwrap();
        let mut b = Embedded::new(Frame::new(140, 120, vec![0u16; 140 * 120]).unwrap());
        curves(&mut a);
        curves(&mut b);
        let differing = (0..120)
            .flat_map(|y| (0..140).map(move |x| (x, y)))
            .filter(|&(x, y)| (a.pixel(x, y).unwrap().r > 127) != (b.pixel(x, y).unwrap().r > 127))
            .count();
        let area = core::f64::consts::PI * 25.0 * 25.0 + 50.0 * 50.0 + 30.0 * 60.0;
        assert!(
            (differing as f64) < area * 0.03,
            "{differing} of {area:.0} pixels differ"
        );
    }

    #[test]
    fn text_at_twice_the_height_is_the_same_glyphs_twice_as_big() {
        use fusuma_render::{Probe, TextStyle};
        let paint = |size: u32| {
            let mut r = new(120, 60).unwrap();
            r.clear(Color::BLACK).unwrap();
            r.draw_text(
                "I",
                Point::new(0, 0),
                &TextStyle::new(size, Color::WHITE).font(fusuma_render::Font::Bitmap),
            )
            .unwrap();
            r
        };
        let (small, big) = (paint(20), paint(40));
        let lit = |r: &VelloCpu, w: i32, h: i32| {
            (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .filter(|&(x, y)| r.pixel(x, y) != Some(Color::BLACK))
                .count()
        };
        let (a, b) = (lit(&small, 120, 60), lit(&big, 120, 60));
        assert_eq!(
            b,
            a * 4,
            "twice as wide and twice as tall is four times the pixels: {a} {b}"
        );
        // Every lit pixel of the small glyph is a 2x2 block in the big one.
        for y in 0..20 {
            for x in 0..10 {
                let on = small.pixel(x, y) != Some(Color::BLACK);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    assert_eq!(
                        big.pixel(x * 2 + dx, y * 2 + dy) != Some(Color::BLACK),
                        on,
                        "({x}, {y})"
                    );
                }
            }
        }
        assert_eq!(
            small.measure_text(
                "abc",
                &TextStyle::new(20, Color::WHITE).font(fusuma_render::Font::Bitmap)
            ),
            fusuma_render::Size::new(30, 20)
        );
        assert_eq!(
            big.measure_text(
                "abc",
                &TextStyle::new(40, Color::WHITE).font(fusuma_render::Font::Bitmap)
            ),
            fusuma_render::Size::new(60, 40)
        );
    }

    /// Vector text: a proportional font through Parley and `glyph_run`, not the bitmap one.
    #[cfg(feature = "text")]
    mod vector {
        use super::*;
        use fusuma_render::{Font, Probe, TextStyle};

        /// A renderer told before its first text to draw the roles with no family draws the bitmap font: the set
        /// reaches the text engine it makes later.
        #[test]
        fn the_font_set_reaches_the_text_engine() {
            let style = TextStyle::new(20, Color::WHITE);
            let vector = new(200, 40).unwrap();
            let mut bitmap = new(200, 40).unwrap();
            bitmap.set_fonts(fusuma_text::FontSet::NONE);
            let (v, b) = (
                vector.measure_text("Settings", &style),
                bitmap.measure_text("Settings", &style),
            );
            assert_ne!(v, b, "Inter and the bitmap font measure differently");
            assert_eq!(
                b,
                new(200, 40)
                    .unwrap()
                    .measure_text("Settings", &style.font(Font::Bitmap))
            );
            // And a set given after the engine exists reaches it too.
            let mut later = new(200, 40).unwrap();
            let _ = later.measure_text("x", &style);
            later.set_fonts(fusuma_text::FontSet::NONE);
            assert_eq!(later.measure_text("Settings", &style), b);
        }

        fn lit(r: &VelloCpu, w: i32, h: i32) -> usize {
            (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .filter(|&(x, y)| r.pixel(x, y) != Some(Color::BLACK))
                .count()
        }

        fn paint(text: &str, style: TextStyle) -> VelloCpu {
            let mut r = new(260, 60).unwrap();
            r.clear(Color::BLACK).unwrap();
            r.draw_text(text, Point::new(4, 4), &style).unwrap();
            r
        }

        #[test]
        fn the_default_font_is_proportional_and_the_bitmap_one_is_not() {
            let sans = TextStyle::new(24, Color::WHITE);
            let bitmap = sans.font(Font::Bitmap);
            let r = new(8, 8).unwrap();
            let (i, w) = (
                r.measure_text("iiii", &sans).w,
                r.measure_text("WWWW", &sans).w,
            );
            assert!(i < w, "Inter: an i is narrower than a W ({i} against {w})");
            let (bi, bw) = (
                r.measure_text("iiii", &bitmap).w,
                r.measure_text("WWWW", &bitmap).w,
            );
            assert_eq!(bi, bw, "the bitmap font is monospace");
        }

        #[test]
        fn the_caret_and_the_selection_follow_the_shaped_text_and_the_bitmap_font_falls_back_to_prefixes()
         {
            let r = new(8, 8).unwrap();
            let sans = TextStyle::new(24, Color::WHITE);
            let text = "abc \u{5d0}\u{5d1}\u{5d2}";
            let whole = r.measure_text(text, &sans).w;
            // The Hebrew starts at the right edge and ends where it began.
            assert!(r.caret_x(text, &sans, 4).abs_diff(whole) <= 1);
            assert!(r.caret_x(text, &sans, text.len()) + 5 < whole);
            assert_eq!(r.index_at(text, &sans, 0), 0);
            let ab = r.caret_x(text, &sans, 2) as i32;
            assert_eq!(r.index_at(text, &sans, ab), 2);
            assert_eq!(r.index_at(text, &sans, ab + 1), 2);
            let mut spans = std::vec::Vec::new();
            r.selection_spans(text, &sans, 1, 6, &mut |a, b| spans.push((a, b)));
            assert_eq!(spans.len(), 2, "{spans:?}");
            let mut one = std::vec::Vec::new();
            r.selection_spans("Hello", &sans, 1, 3, &mut |a, b| one.push((a, b)));
            assert_eq!(one.len(), 1);
            // The bitmap font is one width a character: prefixes are right, so they are what is used.
            let bm = sans.font(Font::Bitmap);
            let w = r.measure_text("ab", &bm).w;
            assert_eq!(r.caret_x("abcd", &bm, 2), w);
            assert_eq!(r.caret_x("abcd", &bm, 99), r.measure_text("abcd", &bm).w);
            assert_eq!(r.index_at("abcd", &bm, w as i32 + 1), 2);
            let mut b = std::vec::Vec::new();
            r.selection_spans("abcd", &bm, 1, 3, &mut |x, y| b.push((x, y)));
            assert_eq!(
                b,
                [(
                    r.measure_text("a", &bm).w as i32,
                    r.measure_text("abc", &bm).w as i32
                )]
            );
        }

        #[test]
        fn vector_text_draws_anti_aliased_pixels_in_the_text_colour() {
            let r = paint("Hello", TextStyle::new(24, Color::WHITE));
            assert!(lit(&r, 260, 60) > 80, "something was drawn");
            let mut partial = 0;
            for y in 0..60 {
                for x in 0..260 {
                    let p = r.pixel(x, y).unwrap();
                    if p != Color::BLACK && p != Color::WHITE {
                        partial += 1;
                    }
                }
            }
            assert!(
                partial > 20,
                "edges are anti-aliased: {partial} grey pixels"
            );
            // Nothing is drawn above or left of where the text was put.
            assert_eq!(lit(&r, 3, 60), 0);
        }

        #[test]
        fn the_text_stays_inside_the_box_it_was_measured_for() {
            let style = TextStyle::new(24, Color::WHITE);
            let r = paint("Weather Ășț", style);
            let size = r.measure_text("Weather Ășț", &style);
            let (w, h) = (size.w as i32, size.h as i32);
            for y in 0..60 {
                for x in 0..260 {
                    let inside = x >= 4 && x < 4 + w + 1 && y >= 4 && y < 4 + h + 1;
                    if !inside {
                        assert_eq!(
                            r.pixel(x, y),
                            Some(Color::BLACK),
                            "({x}, {y}) is outside {w}x{h}"
                        );
                    }
                }
            }
        }

        #[test]
        fn alignment_and_a_translation_move_the_text_as_they_do_for_the_bitmap_font() {
            use fusuma_render::Align;
            let style = TextStyle::new(24, Color::WHITE);
            let centred = {
                let mut r = new(260, 60).unwrap();
                r.clear(Color::BLACK).unwrap();
                r.draw_text("abc", Point::new(130, 4), &style.aligned(Align::Center))
                    .unwrap();
                r
            };
            let w = centred.measure_text("abc", &style).w as i32;
            let (first, last) = (0..260)
                .filter(|&x| (0..60).any(|y| centred.pixel(x, y) != Some(Color::BLACK)))
                .fold((i32::MAX, i32::MIN), |(a, b), x| (a.min(x), b.max(x)));
            assert!(
                (first - (130 - w / 2)).abs() <= 3 && (last - (130 + w / 2)).abs() <= 3,
                "{first}..{last} for width {w}"
            );
            let mut r = new(260, 60).unwrap();
            r.clear(Color::BLACK).unwrap();
            r.save().unwrap();
            r.translate(100, 20).unwrap();
            r.draw_text("abc", Point::new(0, 0), &style).unwrap();
            r.restore().unwrap();
            assert_eq!(lit(&r, 99, 60), 0, "left of the translation");
            assert!((20..50).any(|y| (100..160).any(|x| r.pixel(x, y) != Some(Color::BLACK))));
        }

        #[test]
        fn a_clip_cuts_the_glyphs_and_a_hidden_text_draws_nothing() {
            let mut r = new(260, 60).unwrap();
            r.clear(Color::BLACK).unwrap();
            r.save().unwrap();
            r.clip(Rect::new(0, 0, 30, 60)).unwrap();
            r.draw_text(
                "Hello world",
                Point::new(4, 4),
                &TextStyle::new(24, Color::WHITE),
            )
            .unwrap();
            r.restore().unwrap();
            assert_eq!(
                lit(&r, 260, 60) - lit(&r, 30, 60),
                0,
                "nothing right of the clip"
            );
            assert!(lit(&r, 30, 60) > 10);
            let mut g = new(60, 60).unwrap();
            g.clear(Color::BLACK).unwrap();
            g.draw_text("", Point::new(1, 1), &TextStyle::new(24, Color::WHITE))
                .unwrap();
            g.draw_text(
                "x",
                Point::new(1, 1),
                &TextStyle::new(24, Color::rgba(255, 255, 255, 0)),
            )
            .unwrap();
            assert_eq!(lit(&g, 60, 60), 0);
        }

        #[test]
        fn extreme_positions_and_sizes_do_not_panic() {
            let mut r = new(40, 40).unwrap();
            for at in [
                Point::new(i32::MAX, i32::MAX),
                Point::new(i32::MIN, 0),
                Point::new(0, i32::MIN),
                Point::new(-5000, 5),
            ] {
                r.draw_text("far", at, &TextStyle::new(20, Color::WHITE))
                    .unwrap();
            }
            for size in [0, 1, 7, 400, 100_000] {
                let _ = r.measure_text("x", &TextStyle::new(size, Color::WHITE));
                r.draw_text(
                    "x",
                    Point::new(0, 0),
                    &TextStyle::new(size.min(2000), Color::WHITE),
                )
                .unwrap();
            }
        }
    }

    /// A scene with shapes, text and a clip, drawn the same way on two surfaces.
    fn busy(r: &mut VelloCpu) {
        use fusuma_render::{Align, TextStyle};
        r.clear(Color::rgb(20, 24, 30)).unwrap();
        r.fill_rect(Rect::new(10, 12, 90, 40), 8, Color::rgb(200, 60, 60))
            .unwrap();
        r.fill_circle(Point::new(120, 70), 30, Color::rgba(60, 160, 220, 200))
            .unwrap();
        r.draw_text(
            "Hello",
            Point::new(14, 20),
            &TextStyle::new(20, Color::WHITE),
        )
        .unwrap();
        r.draw_text(
            "right",
            Point::new(190, 90),
            &TextStyle::new(14, Color::WHITE).aligned(Align::Right),
        )
        .unwrap();
        r.save().unwrap();
        r.clip(Rect::new(40, 80, 60, 30)).unwrap();
        r.fill_rect(Rect::new(0, 0, 200, 200), 0, Color::rgb(30, 200, 90))
            .unwrap();
        r.restore().unwrap();
    }

    #[test]
    fn a_damage_region_renders_exactly_what_a_full_render_has_inside_it() {
        use fusuma_render::Probe;
        let mut full = new(200, 120).unwrap();
        busy(&mut full);
        for region in [
            (0, 0, 50, 30),
            (10, 12, 90, 40),
            (95, 60, 105, 60),
            (150, 100, 50, 20),
            (60, 85, 3, 3),
            (199, 119, 1, 1),
        ] {
            let mut part = new(200, 120).unwrap();
            busy(&mut part);
            part.with_scene(|s| s.set_damage((region.0, region.1, region.2, region.3)));
            for y in region.1..region.1 + region.3 as i32 {
                for x in region.0..region.0 + region.2 as i32 {
                    assert_eq!(
                        part.pixel(x, y),
                        full.pixel(x, y),
                        "region {region:?} at ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn what_is_outside_the_damage_region_is_left_as_the_last_frame_had_it() {
        use fusuma_render::Probe;
        let mut r = new(40, 40).unwrap();
        r.clear(Color::rgb(255, 0, 0)).unwrap();
        assert_eq!(r.pixel(30, 30), Some(Color::rgb(255, 0, 0)));
        r.with_scene(Scene::reset);
        r.fill_rect(Rect::new(0, 0, 10, 10), 0, Color::rgb(0, 0, 255))
            .unwrap();
        r.with_scene(|s| s.set_damage((0, 0, 10, 10)));
        assert_eq!(r.pixel(5, 5), Some(Color::rgb(0, 0, 255)));
        assert_eq!(
            r.pixel(30, 30),
            Some(Color::rgb(255, 0, 0)),
            "not rendered again, not cleared"
        );
    }

    #[test]
    fn odd_damage_regions_are_harmless_and_the_hint_lasts_one_frame() {
        use fusuma_render::Probe;
        let mut r = new(30, 30).unwrap();
        for region in [
            (0, 0, 0, 0),
            (-50, -50, 10, 10),
            (100, 100, 5, 5),
            (0, 0, 30, 30),
            (-5, -5, 100, 100),
            (i32::MAX, 0, 9, 9),
            (i32::MIN, 0, u32::MAX, 5),
            (5, 5, u32::MAX, u32::MAX),
        ] {
            r.with_scene(Scene::reset);
            r.fill_rect(Rect::new(0, 0, 30, 30), 0, Color::rgb(9, 9, 9))
                .unwrap();
            r.with_scene(|s| s.set_damage(region));
            let _ = r.pixel(1, 1);
        }
        // A frame after a hinted one is a full render again.
        r.with_scene(Scene::reset);
        r.fill_rect(Rect::new(0, 0, 30, 30), 0, Color::rgb(7, 7, 7))
            .unwrap();
        assert_eq!(r.pixel(29, 29), Some(Color::rgb(7, 7, 7)));
    }

    #[test]
    fn a_region_taller_than_the_scratch_buffer_is_rendered_in_bands_and_is_still_exact() {
        use fusuma_render::Probe;
        // 400 px wide: 128 KB holds 81 rows, so a 300-row region takes four bands.
        let draw = |r: &mut VelloCpu| {
            r.clear(Color::rgb(10, 10, 40)).unwrap();
            r.fill_rect(Rect::new(5, 5, 390, 290), 12, Color::rgb(220, 80, 40))
                .unwrap();
            r.fill_circle(Point::new(200, 150), 90, Color::rgba(40, 200, 220, 180))
                .unwrap();
            r.draw_text(
                "banded",
                Point::new(30, 140),
                &fusuma_render::TextStyle::new(24, Color::WHITE),
            )
            .unwrap();
        };
        let mut full = new(400, 320).unwrap();
        draw(&mut full);
        let mut part = new(400, 320).unwrap();
        draw(&mut part);
        part.with_scene(|s| s.set_damage((0, 10, 400, 300)));
        for y in 10..310 {
            for x in 0..400 {
                assert_eq!(part.pixel(x, y), full.pixel(x, y), "({x}, {y})");
            }
        }
        part.with_scene(|s| {
            assert!(
                s.scratch.len() <= SCRATCH_BYTES,
                "{} bytes",
                s.scratch.len()
            )
        });
    }

    #[test]
    fn the_scratch_buffer_is_reused_and_never_grows_past_its_cap() {
        let mut r = new(600, 600).unwrap();
        for round in 0..5 {
            r.with_scene(Scene::reset);
            r.fill_rect(Rect::new(0, 0, 600, 600), 0, Color::rgb(round * 10, 0, 0))
                .unwrap();
            r.with_scene(|s| s.set_damage((0, 0, 599, 599)));
            r.with_scene(|s| {
                let _ = s.pixels();
                assert!(s.scratch.len() <= SCRATCH_BYTES);
            });
        }
        // A one-pixel-wide, very tall region is one row per band at worst, and still correct.
        r.with_scene(Scene::reset);
        r.fill_rect(Rect::new(0, 0, 600, 600), 0, Color::rgb(1, 2, 3))
            .unwrap();
        r.with_scene(|s| s.set_damage((7, 0, 1, 600)));
        use fusuma_render::Probe;
        assert_eq!(r.pixel(7, 599), Some(Color::rgb(1, 2, 3)));
    }

    /// A picture with a vertical gradient of distinct rows and some text, so a wrong move shows.
    fn rows(r: &mut VelloCpu) {
        r.clear(Color::rgb(0, 0, 0)).unwrap();
        for y in 0..80 {
            r.fill_rect(
                Rect::new(0, y, 100, 1),
                0,
                Color::rgb(y as u8 * 3, 255 - y as u8 * 3, 40),
            )
            .unwrap();
        }
    }

    #[test]
    fn shifting_moves_the_picture_and_the_frame_renders_what_came_in() {
        use fusuma_render::Probe;
        for dy in [-7, -1, 1, 7, -40, 33] {
            let mut r = new(100, 80).unwrap();
            rows(&mut r);
            assert_eq!(
                r.pixel(0, 0),
                Some(Color::rgb(0, 255, 40)),
                "the first frame is drawn"
            );
            // The next frame: move rows 10..70 by dy, and say what is drawn anew (the strip that came in).
            r.with_scene(Scene::reset);
            assert!(r.shift_area(Rect::new(0, 10, 100, 60), dy));
            let strip = if dy > 0 {
                Rect::new(0, 10, 100, dy as u32)
            } else {
                Rect::new(0, 70 + dy, 100, dy.unsigned_abs())
            };
            r.will_draw(strip);
            r.fill_rect(strip, 0, Color::rgb(250, 0, 250)).unwrap();
            for y in 0..80 {
                let want = if !(10..70).contains(&y) {
                    Color::rgb(y as u8 * 3, 255 - y as u8 * 3, 40)
                } else if (strip.y..strip.bottom()).contains(&y) {
                    Color::rgb(250, 0, 250)
                } else {
                    let from = y - dy;
                    Color::rgb(from as u8 * 3, 255 - from as u8 * 3, 40)
                };
                assert_eq!(r.pixel(50, y), Some(want), "dy {dy}, row {y}");
            }
        }
    }

    /// Regression: a frame that does not clear the whole surface (every partial redraw) left its commands in the
    /// scene, so each later frame rendered all of them again and the S3 watch's home screen got slower with every
    /// hover, press and scroll step.
    #[test]
    fn partial_frames_do_not_pile_up_in_the_scene_and_keep_what_was_drawn() {
        use fusuma_render::Probe;
        let mut r = new(60, 40).unwrap();
        r.clear(Color::BLACK).unwrap();
        r.fill_rect(Rect::new(0, 0, 30, 40), 0, Color::rgb(0, 0, 255))
            .unwrap();
        assert_eq!(r.pixel(5, 5), Some(Color::rgb(0, 0, 255)));
        for i in 0..50u8 {
            // A redraw of one small part, as the toolkit does it: say what is drawn, clip to it, paint it.
            let part = Rect::new(40, 10, 10, 10);
            r.will_draw(part);
            r.save().unwrap();
            r.clip(part).unwrap();
            r.clear(Color::BLACK).unwrap();
            r.fill_rect(part, 2, Color::rgb(i, 200, 0)).unwrap();
            r.restore().unwrap();
            let queued = r.with_scene(|s| s.queued);
            assert!(
                queued <= 2,
                "frame {i}: {queued} commands waiting, the scene grows"
            );
            assert_eq!(r.pixel(45, 15), Some(Color::rgb(i, 200, 0)), "frame {i}");
        }
        assert_eq!(
            r.pixel(5, 5),
            Some(Color::rgb(0, 0, 255)),
            "what an old frame drew stays"
        );
        assert_eq!(r.pixel(55, 35), Some(Color::BLACK));
    }

    #[test]
    fn a_translation_outlives_the_render_that_empties_the_scene() {
        use fusuma_render::Probe;
        let mut r = new(40, 40).unwrap();
        r.clear(Color::BLACK).unwrap();
        r.translate(10, 20).unwrap();
        r.fill_rect(Rect::new(0, 0, 4, 4), 0, Color::WHITE).unwrap();
        assert_eq!(
            r.pixel(11, 21),
            Some(Color::WHITE),
            "rendered, scene emptied"
        );
        r.fill_rect(Rect::new(5, 0, 4, 4), 0, Color::rgb(255, 0, 0))
            .unwrap();
        assert_eq!(
            r.pixel(16, 21),
            Some(Color::rgb(255, 0, 0)),
            "still translated"
        );
        assert_eq!(r.pixel(6, 1), Some(Color::BLACK));
        assert_eq!(
            r.pixel(11, 21),
            Some(Color::WHITE),
            "the first square stays"
        );
    }

    #[test]
    fn a_shift_of_nothing_or_of_the_whole_height_changes_no_pixel() {
        use fusuma_render::Probe;
        let mut r = new(100, 80).unwrap();
        rows(&mut r);
        let before: Vec<_> = (0..80).map(|y| r.pixel(50, y)).collect();
        for dy in [0, 60, -60, 500] {
            r.with_scene(Scene::reset);
            assert!(r.shift_area(Rect::new(0, 10, 100, 60), dy));
            r.will_draw(Rect::new(0, 0, 1, 1));
            r.fill_rect(Rect::new(0, 0, 1, 1), 0, Color::rgb(0, 0, 0))
                .unwrap();
            let after: Vec<_> = (0..80).map(|y| r.pixel(50, y)).collect();
            assert_eq!(after, before, "dy {dy}");
        }
    }

    #[test]
    fn shift_areas_that_do_not_fit_the_surface_are_refused_and_too_many_moves_are_too() {
        let mut r = new(100, 80).unwrap();
        assert!(
            !r.shift_area(Rect::new(0, 0, 200, 10), 1),
            "wider than the surface"
        );
        assert!(
            !r.shift_area(Rect::new(0, 70, 100, 20), 1),
            "past the bottom"
        );
        assert!(!r.shift_area(Rect::new(0, 0, 0, 0), 1), "empty");
        r.with_scene(Scene::reset);
        assert!((0..4).all(|_| r.shift_area(Rect::new(0, 0, 10, 10), 1)));
        assert!(
            !r.shift_area(Rect::new(0, 0, 10, 10), 1),
            "the fifth in one frame"
        );
    }

    #[test]
    fn several_damage_areas_are_each_rendered_and_nothing_between_them_is() {
        use fusuma_render::Probe;
        let mut r = new(100, 80).unwrap();
        r.clear(Color::rgb(9, 9, 9)).unwrap();
        assert_eq!(r.pixel(50, 40), Some(Color::rgb(9, 9, 9)));
        r.with_scene(Scene::reset);
        for rect in [Rect::new(0, 0, 10, 10), Rect::new(90, 70, 10, 10)] {
            r.will_draw(rect);
            r.fill_rect(rect, 0, Color::rgb(1, 2, 3)).unwrap();
        }
        assert_eq!(r.pixel(5, 5), Some(Color::rgb(1, 2, 3)));
        assert_eq!(r.pixel(95, 75), Some(Color::rgb(1, 2, 3)));
        assert_eq!(
            r.pixel(50, 40),
            Some(Color::rgb(9, 9, 9)),
            "the middle was not rendered, so it is as it was"
        );
    }

    /// A red left and a blue right, split at x = 30, on a 64 x 64 surface.
    fn halves<R: fusuma_render::Renderer>(r: &mut R) {
        r.fill_rect(
            fusuma_render::Rect::new(0, 0, 30, 64),
            0,
            fusuma_render::Color::rgb(255, 0, 0),
        )
        .unwrap();
        r.fill_rect(
            fusuma_render::Rect::new(30, 0, 34, 64),
            0,
            fusuma_render::Color::rgb(0, 0, 255),
        )
        .unwrap();
    }

    #[test]
    fn the_blur_of_what_is_behind_is_the_integer_renderers_to_within_rounding_in_a_clip_and_a_translation()
     {
        use fusuma_render::{Color, Probe, Rect, Renderer};
        use fusuma_render_integer::{Embedded, Frame};
        for (blur, radius) in [(3u32, 0u32), (6, 0), (6, 12), (11, 8)] {
            let mut v = new(64, 64).unwrap();
            let mut i = Embedded::with_layers(
                Frame::new(64, 64, vec![0u16; 64 * 64]).unwrap(),
                vec![0u16; 64 * 64],
            );
            halves(&mut v);
            halves(&mut i);
            for ok in [
                v.blur_backdrop(Rect::new(6, 6, 40, 40), radius, blur)
                    .unwrap(),
                i.blur_backdrop(Rect::new(6, 6, 40, 40), radius, blur)
                    .unwrap(),
            ] {
                assert!(ok);
            }
            let mut worst = 0;
            for y in 0..64 {
                for x in 0..64 {
                    let (a, b) = (v.pixel(x, y).unwrap(), i.pixel(x, y).unwrap());
                    worst = worst.max(a.r.abs_diff(b.r)).max(a.b.abs_diff(b.b));
                }
            }
            // The integer renderer works in 565 colour, so it is off by a few steps of 8.
            assert!(worst <= 24, "blur {blur} radius {radius}: {worst}");
            assert_ne!(v.pixel(29, 30), Some(Color::rgb(255, 0, 0)), "it is soft");
        }
        // Inside a translation and a clip it lands where the box is, and no further.
        let mut r = new(64, 64).unwrap();
        halves(&mut r);
        r.save().unwrap();
        r.translate(4, 4).unwrap();
        r.clip(Rect::new(0, 0, 30, 30)).unwrap();
        assert!(r.blur_backdrop(Rect::new(-20, -20, 80, 80), 0, 6).unwrap());
        r.restore().unwrap();
        assert_ne!(
            r.pixel(30, 20),
            Some(Color::rgb(0, 0, 255)),
            "inside the clip it is soft"
        );
        for x in [29, 30] {
            let c = r.pixel(x, 20).unwrap();
            assert!(
                c.r > 60 && c.b > 60,
                "the blurred edge lies on the edge, not shifted by the translation: {x} {c:?}"
            );
        }
        assert_eq!(
            r.pixel(40, 20),
            Some(Color::rgb(0, 0, 255)),
            "past the clip (x 34) it is as it was"
        );
        assert_eq!(
            r.pixel(30, 40),
            Some(Color::rgb(0, 0, 255)),
            "below the clip (y 34) it is as it was"
        );
        assert_eq!(
            r.pixel(2, 2),
            Some(Color::rgb(255, 0, 0)),
            "above and left of the clip (4) it is as it was"
        );
    }

    #[test]
    fn a_path_clip_survives_the_picture_being_read_in_the_middle_of_it() {
        use fusuma_render::{Color, PathCmd, Point, Probe, Rect, Renderer};
        let tri = [
            PathCmd::MoveTo(Point::new(10, 10)),
            PathCmd::LineTo(Point::new(50, 10)),
            PathCmd::LineTo(Point::new(10, 50)),
            PathCmd::Close,
        ];
        let mut r = new(64, 64).unwrap();
        r.save().unwrap();
        assert!(r.clip_path(&tri).unwrap());
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::rgb(255, 0, 0))
            .unwrap();
        // A blur reads the picture back, which ends the open clips and begins them again.
        assert!(r.blur_backdrop(Rect::new(14, 14, 10, 10), 0, 2).unwrap());
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::rgb(0, 0, 255))
            .unwrap();
        r.restore().unwrap();
        assert_eq!(r.pixel(15, 15).unwrap(), Color::rgb(0, 0, 255), "inside");
        assert_eq!(
            r.pixel(45, 45).unwrap(),
            Color::rgba(0, 0, 0, 0),
            "outside (nothing drawn), after the read"
        );
    }

    #[test]
    fn a_mask_layer_and_a_blur_layer_survive_the_picture_being_read_in_the_middle_of_them() {
        use fusuma_render::{Color, Probe, Rect, Renderer};
        let mut r = new(64, 64).unwrap();
        let mut mask = [0u8; 400];
        mask.iter_mut().take(200).for_each(|a| *a = 255);
        assert!(r.push_mask_layer(Rect::new(10, 10, 20, 20), &mask).unwrap());
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::rgb(255, 0, 0))
            .unwrap();
        // The read ends the open layers and begins them again.
        assert!(r.blur_backdrop(Rect::new(50, 50, 10, 10), 0, 2).unwrap());
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::rgb(0, 0, 255))
            .unwrap();
        r.pop_layer().unwrap();
        assert_eq!(
            r.pixel(20, 15).unwrap(),
            Color::rgb(0, 0, 255),
            "top half: shown"
        );
        assert_eq!(
            r.pixel(20, 25).unwrap(),
            Color::rgba(0, 0, 0, 0),
            "bottom half: hidden, after the read"
        );
        // (A blur layer needs the thread that renders to do all of it: Vello's worker threads have no filters.)
        let mut r = CpuScene::with_threads(64, 64, 0).map(Backend::new).unwrap();
        assert!(r.push_blur_layer(Rect::new(0, 0, 64, 64), 3).unwrap());
        r.fill_rect(Rect::new(30, 0, 4, 64), 0, Color::rgb(255, 255, 255))
            .unwrap();
        assert!(r.blur_backdrop(Rect::new(0, 0, 4, 4), 0, 2).unwrap());
        r.pop_layer().unwrap();
        let edge = r.pixel(29, 30).unwrap();
        assert!(
            edge.a > 0,
            "the blur spread past the bar, after the read: {edge:?}"
        );
    }

    #[test]
    fn a_blur_over_a_see_through_picture_keeps_the_colour_straight() {
        use fusuma_render::{Color, Probe, Rect, Renderer};
        let mut r = new(64, 64).unwrap();
        r.fill_rect(Rect::new(0, 0, 30, 64), 0, Color::rgba(255, 0, 0, 128))
            .unwrap();
        assert!(r.blur_backdrop(Rect::new(10, 10, 40, 20), 0, 6).unwrap());
        let c = r.pixel(29, 20).unwrap();
        assert!(c.a > 0 && c.a < 255, "half see-through: {c:?}");
        assert!(c.r > 200 && c.b < 40, "still red, not darker: {c:?}");
    }

    #[test]
    fn a_blur_of_nothing_or_of_a_box_off_the_surface_draws_nothing_and_says_it_could() {
        use fusuma_render::{Color, Probe, Rect, Renderer};
        let mut r = new(64, 64).unwrap();
        halves(&mut r);
        assert!(r.blur_backdrop(Rect::new(10, 10, 20, 20), 4, 0).unwrap());
        assert!(r.blur_backdrop(Rect::new(10, 10, 0, 20), 4, 5).unwrap());
        assert!(r.blur_backdrop(Rect::new(200, 200, 20, 20), 4, 5).unwrap());
        assert_eq!(r.pixel(29, 30), Some(Color::rgb(255, 0, 0)));
        assert_eq!(r.pixel(30, 30), Some(Color::rgb(0, 0, 255)));
    }

    #[test]
    fn reading_the_picture_inside_a_clip_keeps_the_clip_and_its_restore_balanced() {
        // A render (a probe of a pixel) empties the scene; the clips still open must come back under the transform they had, or the
        // restore pops a clip that is not there (found by the fuzzer) and what is drawn next escapes the clip.
        use fusuma_render::{Color, Probe, Rect, Renderer};
        let mut r = new(64, 64).unwrap();
        r.clear(Color::WHITE).unwrap();
        r.save().unwrap();
        r.translate(10, 10).unwrap();
        r.clip(Rect::new(0, 0, 20, 20)).unwrap();
        r.save().unwrap();
        r.translate(5, 5).unwrap();
        r.clip(Rect::new(0, 0, 8, 8)).unwrap();
        r.fill_rect(Rect::new(-50, -50, 200, 200), 0, Color::BLACK)
            .unwrap();
        // Read: renders, and forgets what was drawn.
        assert_eq!(
            r.pixel(17, 17),
            Some(Color::BLACK),
            "inside the inner clip (15..23)"
        );
        assert_eq!(r.pixel(12, 12), Some(Color::WHITE), "outside it");
        // Draw on after the read: still inside both clips, at the same places.
        r.fill_rect(Rect::new(-50, -50, 200, 200), 0, Color::rgb(255, 0, 0))
            .unwrap();
        assert_eq!(r.pixel(17, 17), Some(Color::rgb(255, 0, 0)));
        assert_eq!(r.pixel(25, 25), Some(Color::WHITE), "the inner clip holds");
        r.restore().unwrap();
        // Back in the outer clip (10..30): it holds too, and painting there reaches 10..30 only.
        r.fill_rect(Rect::new(-50, -50, 200, 200), 0, Color::rgb(0, 0, 255))
            .unwrap();
        assert_eq!(r.pixel(25, 25), Some(Color::rgb(0, 0, 255)));
        assert_eq!(r.pixel(35, 35), Some(Color::WHITE), "the outer clip holds");
        assert_eq!(r.pixel(5, 5), Some(Color::WHITE));
        r.restore().unwrap();
        // Out of every clip: the whole surface again, and nothing is left to pop.
        r.fill_rect(Rect::new(0, 60, 64, 4), 0, Color::BLACK)
            .unwrap();
        assert_eq!(r.pixel(32, 62), Some(Color::BLACK));
        assert!(r.restore().is_err(), "the stack is empty");
    }

    /// A complex scene (1 024 x 768: 400 rounded boxes, 200 circles, a gradient, shadows, 60 paths), drawn and rendered whole, and a
    /// small part of it drawn again and rendered: how long each takes with no worker threads and with four. Run by hand:
    /// `cargo test --release -p fusuma-render-vello-cpu --features multithreading --lib -- --ignored --nocapture complex_scene`.
    #[test]
    #[ignore = "a benchmark"]
    fn complex_scene_with_and_without_worker_threads() {
        use fusuma_render::{Color, Gradient, PathCmd, Point, Probe, Rect, Shadow};
        use std::time::Instant;
        let scene = |r: &mut VelloCpu| {
            r.fill_gradient(
                Rect::new(0, 0, 1024, 768),
                0,
                Gradient::vertical(Color::rgb(20, 30, 60), Color::rgb(200, 120, 80)),
            )
            .unwrap();
            for i in 0..400i32 {
                let (x, y) = (i % 25 * 40, i / 25 * 46);
                let c = Color::rgb(
                    (i * 37 % 256) as u8,
                    (i * 91 % 256) as u8,
                    (i * 53 % 256) as u8,
                );
                r.fill_rect(Rect::new(x + 2, y + 2, 36, 40), 8, c).unwrap();
            }
            for i in 0..200i32 {
                r.fill_circle(
                    Point::new(i * 53 % 1024, i * 29 % 768),
                    (10 + i % 30) as u32,
                    Color::rgba(255, 255, 255, 90),
                )
                .unwrap();
            }
            for i in 0..8i32 {
                r.draw_shadow(
                    Rect::new(60 + i * 110, 300, 90, 90),
                    12,
                    Shadow::drop(24, 8, 120),
                )
                .unwrap();
            }
            for i in 0..60i32 {
                let (x, y) = (i * 17 % 900, i * 13 % 700);
                let path = [
                    PathCmd::MoveTo(Point::new(x, y)),
                    PathCmd::CubicTo(
                        Point::new(x + 60, y - 30),
                        Point::new(x + 90, y + 60),
                        Point::new(x + 120, y),
                    ),
                    PathCmd::LineTo(Point::new(x + 60, y + 90)),
                    PathCmd::Close,
                ];
                r.fill_path(&path, Color::rgba(30, 220, 160, 140)).unwrap();
            }
        };
        let mut report = std::string::String::new();
        for threads in [0u16, 4] {
            let mut r = Backend::new(CpuScene::with_threads(1024, 768, threads).unwrap());
            // One warm-up, then the best of five.
            let (mut full, mut part) = (u128::MAX, u128::MAX);
            for round in 0..6 {
                let t = Instant::now();
                scene(&mut r);
                let _ = r.pixel(0, 0);
                let d = t.elapsed().as_micros();
                let t = Instant::now();
                r.fill_rect(Rect::new(400, 300, 120, 80), 6, Color::rgb(255, 0, 0))
                    .unwrap();
                let _ = r.pixel(0, 0);
                let p = t.elapsed().as_micros();
                if round > 0 {
                    full = full.min(d);
                    part = part.min(p);
                }
            }
            report +=
                &std::format!("threads {threads}: whole scene {full} us, small change {part} us\n");
        }
        std::println!("{report}");
    }
}
