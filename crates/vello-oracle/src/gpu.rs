//! Vello on the GPU (`vello_gpu`) behind Fusuma's `Renderer`, as the removed `fusuma-render-vello` drew: the
//! reference sumie's GPU engine is timed against (`tests/gpu_pages.rs`). The WGSL shader hook it had is left out.

use std::prelude::rust_2024::*;
use std::sync::Arc;
use std::vec;

pub use crate::common::Scene;
use crate::common::{
    Backend, BlendMode, ImageSource, MAX_SIDE,
    kurbo::{Affine, BezPath, Rect as KRect},
    peniko::Fill,
    stroke,
};
use vello_gpu::{
    RenderOptions, RenderSize, RenderTarget, RenderTargetConfig, Renderer as GpuRenderer,
    Resources, TargetInit, TextureBindings,
};
use vello_gpu::{TextureId, TextureRegion};
/// The GPU library the scene draws with, so a host makes its textures with the same version.
pub use wgpu;

/// A place in a texture, for a copy.
fn at(texture: &wgpu::Texture, x: u32, y: u32) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin: wgpu::Origin3d { x, y, z: 0 },
        aspect: wgpu::TextureAspect::All,
    }
}

/// The most picture moves one frame may ask for.
/// Renders that may fail in a row before the frames kept for drawing again are given up (a lost device never recovers).
const MAX_FAILED: u8 = 3;

/// The most textures kept for surfaces the host fills; the one used longest ago goes first.
const MAX_HOSTED: usize = 16;

const MAX_SHIFTS: usize = 4;

/// The Fusuma renderer on `vello_gpu`.
pub type VelloGpu = Backend<GpuScene>;

#[cfg(not(target_arch = "wasm32"))]
fn instance_descriptor() -> wgpu::InstanceDescriptor {
    wgpu::InstanceDescriptor::new_without_display_handle().with_env()
}

#[cfg(not(target_arch = "wasm32"))]
fn instance() -> wgpu::Instance {
    wgpu::Instance::new(instance_descriptor())
}

/// Why a GPU scene could not be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuError {
    /// A side is zero or above `u16::MAX`.
    BadSize,
    /// No usable GPU adapter was found.
    NoAdapter,
    /// The adapter would not give a device.
    NoDevice(String),
}

impl core::fmt::Display for GpuError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadSize => f.write_str("a surface side is zero or too big"),
            Self::NoAdapter => f.write_str("no usable GPU adapter"),
            Self::NoDevice(e) => write!(f, "the GPU gave no device: {e}"),
        }
    }
}

impl std::error::Error for GpuError {}

/// A texture the scene owns for a surface the host fills (a video, a camera): the host gets the device and the queue the
/// window draws with, and a texture made on them, so it can write its frames into it on the GPU with no copy through the
/// CPU. The texture is the scene's, never the host's: a `wgpu` texture from another device (or another instance) cannot be
/// told apart from a good one and crashes the renderer, so there is no way to hand one over.
pub struct TextureTarget<'a> {
    scene: &'a mut GpuScene,
    id: u32,
    used: Option<(u32, u32)>,
}

impl core::fmt::Debug for TextureTarget<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TextureTarget")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl TextureTarget<'_> {
    /// The device the window draws with.
    #[must_use]
    pub fn device(&self) -> &wgpu::Device {
        &self.scene.device
    }

    /// The queue the window draws with.
    #[must_use]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.scene.queue
    }

    /// The texture of this surface, `width` by `height`, `Rgba8Unorm` with `TEXTURE_BINDING`, `COPY_DST`, `COPY_SRC` and
    /// `RENDER_ATTACHMENT` (write to it with the queue, copy into it, or render into it). It is kept between frames, so
    /// the same one comes back while the size stays; a new size makes a new texture. Whatever is in it is drawn,
    /// stretched over the surface, when the closure returns `true`.
    pub fn texture(&mut self, width: u32, height: u32) -> wgpu::Texture {
        self.used = Some((width.max(1), height.max(1)));
        self.scene.host_texture(self.id, width, height)
    }
}

/// The encoder, affected readback region and attempt count of a successfully recorded frame.
type RecordedFrame = (wgpu::CommandEncoder, (u32, u32, u32, u32), u8);

/// A recorded draw, with or without a presentation copy, queued but not yet known to have completed.
#[derive(Debug)]
pub struct PresentSubmission {
    /// Submission to wait on with the same device before claiming completion.
    pub index: wgpu::SubmissionIndex,
    /// Number of recording attempts (two means the renderer was rebuilt and retried).
    pub attempts: u8,
}

/// The draw or presentation could not be recorded and no submission was queued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentError {
    /// Both recording attempts failed; drawing remains queued for the next attempt.
    RecordFailed,
}

/// A `vello_gpu` scene, the `wgpu` device it renders on and a texture to render into.
pub struct GpuScene {
    scene: vello_gpu::Scene,
    renderer: GpuRenderer,
    resources: Resources,
    device: wgpu::Device,
    queue: wgpu::Queue,
    texture: wgpu::Texture,
    depth: wgpu::TextureView,
    size: (u16, u16),
    pixels: Vec<u8>,
    /// The parts of the next frame that matter (from [`Scene::add_damage`] and [`Scene::set_damage`]): what is read back
    /// to the CPU. The GPU draws only what was drawn since the last render, wherever that is.
    damage: Vec<(i32, i32, u32, u32)>,
    /// Moves of the picture to make before the new commands are drawn over it ([`Scene::shift`]).
    shifts: Vec<((i32, i32, u32, u32), i32)>,
    /// A copy of rows being moved: a texture cannot be copied onto itself.
    scratch: Option<wgpu::Texture>,
    /// The buffer the changed part is copied into, kept between frames and made larger when a frame needs more.
    #[cfg(not(target_arch = "wasm32"))]
    staging: Option<wgpu::Buffer>,
    /// What the next shapes are drawn with, kept to put back after the scene is emptied.
    translation: (f64, f64),
    paint_transform: Affine,
    /// Clips pushed and not yet popped, with the transform each had: emptying the scene drops them, and they come back.
    open_clips: Vec<crate::common::OpenClip>,
    dirty: bool,
    /// Renders in a row that failed. The frame's commands are kept and drawn again with the next one, so a failure
    /// loses no part of the picture (see [`MAX_FAILED`]).
    failed: u8,
    /// Renders failed more than [`MAX_FAILED`] times in a row: the frames were dropped and the picture is stale.
    lost: bool,
    /// Test hook: the next renders fail.
    #[cfg(test)]
    fail_renders: u8,
    /// The textures of the surfaces the host fills, by the surface's id.
    hosted: std::collections::HashMap<u32, (wgpu::Texture, u64)>,
    /// Counts the frames, to tell which hosted texture was used last.
    tick: u64,
    /// Images uploaded for the frame being recorded.
    bindings: TextureBindings,
    next_texture: u64,
}

impl core::fmt::Debug for GpuScene {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GpuScene")
            .field("size", &self.size)
            .field("dirty", &self.dirty)
            .finish_non_exhaustive()
    }
}

impl GpuScene {
    /// A scene on the best available GPU, without a window. Not on the web, where a device comes from an
    /// asynchronous request: make it there and use [`with_device`](Self::with_device).
    ///
    /// # Errors
    /// [`GpuError`] when the size is bad or there is no GPU.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(width: u32, height: u32) -> Result<Self, GpuError> {
        let (w, h) = Self::check(width, height)?;
        let instance = instance();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|_| GpuError::NoAdapter)?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("fusuma-render-vello"),
            ..Default::default()
        }))
        .map_err(|e| GpuError::NoDevice(e.to_string()))?;
        Ok(Self::with_device(device, queue, w, h))
    }

    /// A scene on a device that the host already has, so the picture can be used by its own
    /// pipelines.
    #[must_use]
    pub fn with_device(device: wgpu::Device, queue: wgpu::Queue, width: u16, height: u16) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fusuma render target"),
            size: wgpu::Extent3d {
                width: u32::from(width),
                height: u32::from(height),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let (renderer, resources) = GpuRenderer::new(
            &device,
            &queue,
            &RenderTargetConfig {
                format: texture.format(),
                width,
                height,
            },
        );
        let depth = renderer.create_depth_texture_view(&RenderSize { width, height });
        Self {
            scene: vello_gpu::Scene::new(width, height),
            renderer,
            resources,
            device,
            queue,
            texture,
            depth,
            size: (width, height),
            pixels: vec![0; usize::from(width) * usize::from(height) * 4],
            damage: Vec::new(),
            shifts: Vec::new(),
            scratch: None,
            translation: (0.0, 0.0),
            paint_transform: Affine::IDENTITY,
            open_clips: Vec::new(),
            dirty: true,
            failed: 0,
            lost: false,
            hosted: std::collections::HashMap::new(),
            tick: 0,
            #[cfg(test)]
            fail_renders: 0,
            bindings: TextureBindings::new(),
            #[cfg(not(target_arch = "wasm32"))]
            staging: None,
            next_texture: 0,
        }
    }

    fn check(width: u32, height: u32) -> Result<(u16, u16), GpuError> {
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(GpuError::BadSize);
        }
        Ok((
            u16::try_from(width).map_err(|_| GpuError::BadSize)?,
            u16::try_from(height).map_err(|_| GpuError::BadSize)?,
        ))
    }

    /// The scene, for what Vello offers beyond Fusuma's trait (layers, filters, blurs). Anything
    /// drawn through it shows up in the next frame.
    pub fn scene_mut(&mut self) -> &mut vello_gpu::Scene {
        self.dirty = true;
        &mut self.scene
    }

    /// Fills surface `id` of the layer plan through `fill`, which is given the texture to write into (see
    /// [`TextureTarget`]), and returns the image to draw over the surface's rectangle (with `Backend::draw_source`) with its
    /// size, or `None` when `fill` said it had nothing.
    pub fn fill_texture(
        &mut self,
        id: u32,
        fill: impl FnOnce(&mut TextureTarget<'_>) -> bool,
    ) -> Option<(ImageSource, (u32, u32))> {
        let mut target = TextureTarget {
            scene: self,
            id,
            used: None,
        };
        let ok = fill(&mut target);
        let size = target.used?;
        if !ok {
            return None;
        }
        let texture = self.hosted.get(&id)?.0.clone();
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let tid = TextureId(self.next_texture);
        self.next_texture += 1;
        self.bindings.insert(tid, view);
        Some((
            ImageSource::external_texture(tid, TextureRegion::Full, true),
            size,
        ))
    }

    /// Whether frames were given up on since the last call (the device kept failing): what is on the picture is stale, so
    /// the host asks the app to draw everything again.
    pub fn take_lost(&mut self) -> bool {
        std::mem::take(&mut self.lost)
    }

    fn host_texture(&mut self, id: u32, width: u32, height: u32) -> wgpu::Texture {
        let (width, height) = (width.clamp(1, 16384), height.clamp(1, 16384));
        let tick = self.tick;
        if let Some((t, used)) = self.hosted.get_mut(&id)
            && t.width() == width
            && t.height() == height
        {
            *used = tick;
            return t.clone();
        }
        // Ids are the app's: a list that gives every row a new one must not keep a texture for each for ever.
        while self.hosted.len() >= MAX_HOSTED {
            let Some(oldest) = self
                .hosted
                .iter()
                .min_by_key(|(_, (_, u))| *u)
                .map(|(k, _)| *k)
            else {
                break;
            };
            self.hosted.remove(&oldest);
        }
        let t = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fusuma surface"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.hosted.insert(id, (t.clone(), tick));
        t
    }

    /// The texture that is rendered into, in `Rgba8Unorm`. Reading it does not submit queued
    /// drawing. It holds a completed frame after waiting for a checked draw/presentation or
    /// after a successful [`pixels`](Scene::pixels) readback.
    #[must_use]
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// The device the scene draws on.
    #[must_use]
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The queue paired with this device, for externally checking a presented texture.
    #[must_use]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Draws what was drawn since the last frame over the picture the scene keeps, and copies the whole picture into
    /// `target` (a texture of the same size and format that the host shows, such as the current texture of a window
    /// surface or a canvas), with no read-back to the CPU.
    ///
    /// The picture lives in the scene's own texture, so a frame that draws one button draws one button: the target
    /// needs no history, which is what a swap chain cannot give (a surface has no buffer age). Only the copy to the
    /// target is the whole picture, and that stays on the GPU.
    pub fn present(&mut self, target: &wgpu::Texture) {
        let _ = self.present_checked(target);
    }

    /// Records and queues a presentation, reporting failure before queue submission.
    ///
    /// A successful return only means that `wgpu::Queue::submit` returned an index; the caller must
    /// wait for that index on this device to establish completion. It does not report asynchronous
    /// device or validation errors. The frame remains queued if recording fails.
    ///
    /// # Errors
    /// [`PresentError::RecordFailed`] if both recording attempts failed and no submission was queued.
    pub fn present_checked(
        &mut self,
        target: &wgpu::Texture,
    ) -> Result<PresentSubmission, PresentError> {
        let (w, h) = self.size;
        let (mut encoder, _, attempts) = self.recorded().ok_or(PresentError::RecordFailed)?;
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: u32::from(w).min(target.width()),
                height: u32::from(h).min(target.height()),
                depth_or_array_layers: 1,
            },
        );
        Ok(self.submit_recorded(encoder, attempts))
    }

    /// Records and queues drawing into the retained native texture, without a presentation
    /// copy or CPU readback. The returned index identifies this submission on [`queue`](Self::queue).
    /// A later copy submitted on the same queue observes this draw in queue order. Wait for the
    /// index on [`device`](Self::device) to establish completion; submission alone cannot report
    /// asynchronous device or validation failures. Like [`present_checked`](Self::present_checked),
    /// this does not refresh the retained CPU pixel snapshot.
    ///
    /// # Errors
    /// [`PresentError::RecordFailed`] if both recording attempts failed and no submission was queued.
    /// The draw remains pending for a later retry.
    pub fn submit_checked(&mut self) -> Result<PresentSubmission, PresentError> {
        let (encoder, _, attempts) = self.recorded().ok_or(PresentError::RecordFailed)?;
        Ok(self.submit_recorded(encoder, attempts))
    }

    fn submit_recorded(
        &mut self,
        encoder: wgpu::CommandEncoder,
        attempts: u8,
    ) -> PresentSubmission {
        let index = self.queue.submit([encoder.finish()]);
        self.forget_drawn();
        self.dirty = false;
        PresentSubmission { index, attempts }
    }

    /// [`record`](Self::record) into a new encoder, tried again on a fresh renderer when it fails (a lost pipeline or a
    /// full pool is rebuilt). When it fails again the frame is kept, not dropped: the commands, the moves and the damage
    /// stay in the scene and are drawn with the next frame, so no part of the picture is left stale for good.
    fn recorded(&mut self) -> Option<RecordedFrame> {
        let closed = self.close_open();
        for attempt in 1..=2 {
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("fusuma frame"),
                });
            if let Some(region) = self.record(&mut encoder) {
                self.failed = 0;
                return Some((encoder, region, attempt));
            }
            self.rebuild_renderer();
        }
        self.failed = self.failed.saturating_add(1);
        // The frame stays in the scene: what was open goes on.
        if closed {
            self.reopen();
            self.scene
                .set_transform(Affine::translate(self.translation));
        }
        None
    }

    fn rebuild_renderer(&mut self) {
        let (renderer, resources) = GpuRenderer::new(
            &self.device,
            &self.queue,
            &RenderTargetConfig {
                format: self.texture.format(),
                width: self.size.0,
                height: self.size.1,
            },
        );
        self.depth = renderer.create_depth_texture_view(&RenderSize {
            width: self.size.0,
            height: self.size.1,
        });
        self.renderer = renderer;
        self.resources = resources;
    }

    /// Records the moves of the picture and then the new commands drawn over it into `encoder`. Returns the part that
    /// matters to the CPU (x, y, width, height): what the frame named, or everything when it named nothing; `None`
    /// when the scene failed to render: the damage and moves are put back, the commands stay in the scene.
    fn record(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<(u32, u32, u32, u32)> {
        let damage = std::mem::take(&mut self.damage);
        let damage_kept = damage.clone();
        let shifts = std::mem::take(&mut self.shifts);
        let mut area: Option<(u32, u32, u32, u32)> = None;
        let mut join = |r: Option<(u32, u32, u32, u32)>| {
            if let Some((x, y, w, h)) = r {
                area = Some(area.map_or((x, y, w, h), |(ax, ay, aw, ah)| {
                    let (x0, y0) = (ax.min(x), ay.min(y));
                    let (x1, y1) = ((ax + aw).max(x + w), (ay + ah).max(y + h));
                    (x0, y0, x1 - x0, y1 - y0)
                }));
            }
        };
        for &(region, dy) in &shifts {
            let clipped = self.clip_rect(region);
            self.shift_picture(encoder, clipped, dy);
            join(clipped);
        }
        let named = !damage.is_empty();
        for r in damage {
            join(self.clip_rect(r));
        }
        let view = self
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut options = RenderOptions::default();
        // The scene holds only what was drawn since the last render, drawn over the picture.
        options.target_init = TargetInit::SrcOver;
        // A scene that fails to render leaves the previous picture; the error has nowhere to go
        // through the `Renderer` trait, and the next frame tries again.
        #[cfg(test)]
        let forced = self.fail_renders > 0;
        #[cfg(test)]
        {
            self.fail_renders = self.fail_renders.saturating_sub(1);
        }
        #[cfg(not(test))]
        let forced = false;
        let rendered = self
            .renderer
            .render(
                &self.scene,
                &mut self.resources,
                encoder,
                RenderTarget {
                    view: &view,
                    depth_view: Some(&self.depth),
                },
                &self.bindings,
                options,
            )
            .ok();
        if forced || rendered.is_none() {
            self.shifts = shifts;
            self.damage = damage_kept;
            return None;
        }
        let whole = (0, 0, u32::from(self.size.0), u32::from(self.size.1));
        Some(if named {
            area.unwrap_or((0, 0, 0, 0))
        } else {
            whole
        })
    }

    /// `region` cut to the surface; `None` when nothing is left.
    fn clip_rect(&self, region: (i32, i32, u32, u32)) -> Option<(u32, u32, u32, u32)> {
        let (w, h) = (i64::from(self.size.0), i64::from(self.size.1));
        let x0 = i64::from(region.0).clamp(0, w);
        let y0 = i64::from(region.1).clamp(0, h);
        let x1 = (i64::from(region.0) + i64::from(region.2)).clamp(0, w);
        let y1 = (i64::from(region.1) + i64::from(region.3)).clamp(0, h);
        (x1 > x0 && y1 > y0).then(|| (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
    }

    /// Moves the rows of `region` down by `dy` (up when negative) in the picture. What comes in at an edge is left as it
    /// was; the frame draws it.
    fn shift_picture(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        region: Option<(u32, u32, u32, u32)>,
        dy: i32,
    ) {
        let Some((x, y, w, h)) = region else { return };
        let by = dy.unsigned_abs();
        if by == 0 || by >= h {
            return;
        }
        let rows = h - by;
        let (from, to) = if dy > 0 { (y, y + by) } else { (y + by, y) };
        let (tw, th) = (u32::from(self.size.0), u32::from(self.size.1));
        let device = &self.device;
        let scratch = self.scratch.get_or_insert_with(|| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("fusuma shift"),
                size: wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        });
        let extent = wgpu::Extent3d {
            width: w,
            height: rows,
            depth_or_array_layers: 1,
        };
        encoder.copy_texture_to_texture(at(&self.texture, x, from), at(scratch, x, from), extent);
        encoder.copy_texture_to_texture(at(scratch, x, from), at(&self.texture, x, to), extent);
    }

    /// Empties the scene once its commands are in the picture, keeping what the next commands are drawn with.
    fn forget_drawn(&mut self) {
        let paint = self.scene.paint().clone();
        self.scene.reset();
        // The images of the frame are in the picture; they are not needed any more.
        self.bindings = TextureBindings::new();
        self.reopen();
        self.scene
            .set_transform(Affine::translate(self.translation));
        self.scene.set_paint_transform(self.paint_transform);
        self.scene.set_paint(paint);
    }

    /// Ends the groups that are open, and the clips with them (they end in order), before a render: Vello does not render a
    /// scene with a layer open. Returns whether anything was ended; [`reopen`](Self::reopen) begins them again.
    fn close_open(&mut self) -> bool {
        if self.open_clips.iter().all(|c| c.2.is_none()) {
            return false;
        }
        for (_, _, opacity, _) in self.open_clips.iter().rev() {
            match opacity {
                None => self.scene.pop_clip(),
                Some(_) => self.scene.pop_layer(),
            }
        }
        true
    }

    /// The clips and groups still open come back, each under the transform it had. The transform is left at the last one.
    fn reopen(&mut self) {
        for (rect, at, opacity, edge) in &self.open_clips {
            self.scene.set_transform(*at);
            match opacity {
                None => match crate::common::clip_path_of(rect, edge) {
                    Some(path) => self.scene.push_clip_path(&path),
                    None => self.scene.push_clip_rect(rect),
                },
                // A group that was open when the picture was read goes on as a new one.
                Some(layer) => {
                    let (path, blend, opacity, mask, filter) =
                        crate::common::layer_args(rect, layer);
                    self.scene
                        .push_layer(Some(&path), blend, opacity, mask, filter);
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn render(&mut self) {
        let Some((mut encoder, region, _)) = self.recorded() else {
            return;
        };
        let (w, _) = self.size;
        // Only the part that matters is copied back to the CPU.
        let (rx, ry, rw, rh) = region;
        if rw == 0 || rh == 0 {
            self.queue.submit([encoder.finish()]);
            self.forget_drawn();
            return;
        }
        let row = (rw * 4).next_multiple_of(256);
        let need = u64::from(row) * u64::from(rh);
        let buffer = match self.staging.take() {
            Some(b) if b.size() >= need => b,
            _ => self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("fusuma read back"),
                size: need.next_power_of_two().max(4096),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
        };
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: rx, y: ry, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: rw,
                height: rh,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        self.forget_drawn();
        let (tx, rx_done) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        if self
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .is_err()
        {
            return;
        }
        if !matches!(rx_done.recv(), Ok(Ok(()))) {
            return;
        }
        if let Ok(mapped) = buffer.slice(..).get_mapped_range() {
            let stride = usize::from(w) * 4;
            let line = rw as usize * 4;
            for y in 0..rh as usize {
                let from = y * row as usize;
                let to = (ry as usize + y) * stride + rx as usize * 4;
                self.pixels[to..to + line].copy_from_slice(&mapped[from..from + line]);
            }
        }
        buffer.unmap();
        self.staging = Some(buffer);
    }
}

impl Scene for GpuScene {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn reset(&mut self) {
        self.tick += 1;
        self.translation = (0.0, 0.0);
        self.paint_transform = Affine::IDENTITY;
        self.open_clips.clear();
        if self.failed > 0 && self.failed <= MAX_FAILED {
            // The last render failed: what it should have drawn is still in the scene, with the images, the moves and the
            // damage. The new frame is drawn after it, so nothing is lost.
            self.scene.set_transform(Affine::IDENTITY);
            self.scene.set_paint_transform(Affine::IDENTITY);
            self.dirty = true;
            return;
        }
        // Given up on: the picture is stale, and the host has to draw all of it again.
        self.lost |= self.failed > MAX_FAILED;
        self.failed = 0;
        self.scene.reset();
        // The images of the forgotten frame are not needed any more.
        self.bindings = TextureBindings::new();
        self.damage.clear();
        self.shifts.clear();
        self.dirty = true;
    }

    fn set_damage(&mut self, region: (i32, i32, u32, u32)) {
        // A frame that said which parts it draws (`add_damage`) knows better than a platform's bounding box. The GPU
        // draws what was drawn wherever it is; the parts only narrow what is copied back to the CPU.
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
        self.dirty = true;
        true
    }

    fn image_source(&mut self, pixmap: Arc<crate::common::Pixmap>) -> ImageSource {
        let (w, h) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fusuma image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            texture.as_image_copy(),
            pixmap.data_as_u8_slice(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: None,
            },
            size,
        );
        let id = TextureId(self.next_texture);
        self.next_texture += 1;
        self.bindings.insert(
            id,
            texture.create_view(&wgpu::TextureViewDescriptor::default()),
        );
        ImageSource::external_texture(id, TextureRegion::Full, true)
    }

    fn set_translation(&mut self, dx: f64, dy: f64) {
        self.translation = (dx, dy);
        self.scene.set_transform(Affine::translate((dx, dy)));
    }

    fn set_paint(&mut self, paint: crate::common::PaintType) {
        self.scene.set_paint(paint);
    }

    fn set_paint_transform(&mut self, transform: Affine) {
        self.paint_transform = transform;
        self.scene.set_paint_transform(transform);
    }

    fn fill_rect(&mut self, rect: &KRect) {
        self.scene.fill_rect(rect);
        self.dirty = true;
    }

    fn fill_path(&mut self, path: &BezPath) {
        self.scene.set_fill_rule(Fill::EvenOdd);
        self.scene.fill_path(path);
        self.scene.set_fill_rule(Fill::NonZero);
        self.dirty = true;
    }

    fn stroke_path(&mut self, path: &BezPath, width: f64) {
        self.scene.set_stroke(stroke(width));
        self.scene.stroke_path(path);
        self.dirty = true;
    }

    fn push_clip(&mut self, rect: &KRect) {
        self.open_clips.push((
            *rect,
            Affine::translate(self.translation),
            None,
            crate::common::Edge::Square,
        ));
        self.scene.push_clip_rect(rect);
    }

    fn push_rounded_clip(&mut self, rect: &KRect, radius: f64) {
        self.open_clips.push((
            *rect,
            Affine::translate(self.translation),
            None,
            crate::common::Edge::Round(radius),
        ));
        self.scene
            .push_clip_path(&crate::common::kurbo::Shape::to_path(
                &crate::common::kurbo::RoundedRect::from_rect(*rect, radius),
                0.1,
            ));
    }

    fn push_path_clip(&mut self, path: &std::sync::Arc<crate::common::kurbo::BezPath>) {
        let rect = crate::common::kurbo::Shape::bounding_box(&**path);
        self.open_clips.push((
            rect,
            Affine::translate(self.translation),
            None,
            crate::common::Edge::Path(path.clone()),
        ));
        self.scene.push_clip_path(path);
    }

    fn pop_clip(&mut self) {
        self.open_clips.pop();
        self.scene.pop_clip();
    }

    fn has_groups(&self) -> bool {
        true
    }

    fn push_group(&mut self, rect: &KRect, opacity: f32, mode: BlendMode) -> bool {
        self.open_clips.push((
            *rect,
            Affine::translate(self.translation),
            Some(crate::common::Layer::Fade(opacity, mode)),
            crate::common::Edge::Square,
        ));
        self.scene.push_layer(
            Some(&crate::common::kurbo::Shape::to_path(rect, 0.1)),
            Some(crate::common::peniko_blend(mode)),
            Some(opacity),
            None,
            None,
        );
        self.dirty = true;
        true
    }

    fn push_special(&mut self, rect: &KRect, layer: &crate::common::Layer) -> bool {
        // The GPU scene does not do masks yet (it panics): the group is drawn without it.
        if matches!(layer, crate::common::Layer::Mask(_)) {
            return false;
        }
        self.open_clips.push((
            *rect,
            Affine::translate(self.translation),
            Some(layer.clone()),
            crate::common::Edge::Square,
        ));
        let (path, blend, opacity, mask, filter) = crate::common::layer_args(rect, layer);
        self.scene
            .push_layer(Some(&path), blend, opacity, mask, filter);
        self.dirty = true;
        true
    }

    fn pop_group(&mut self) {
        self.open_clips.pop();
        self.scene.pop_layer();
        self.dirty = true;
    }

    #[cfg(feature = "text")]
    fn can_draw_glyphs(&self) -> bool {
        true
    }

    #[cfg(feature = "text")]
    fn draw_glyphs(
        &mut self,
        font: &crate::common::peniko::FontData,
        size: f32,
        glyphs: &[fusuma_text::Glyph],
        origin: (f64, f64),
    ) -> bool {
        let (ox, oy) = (origin.0 as f32, origin.1 as f32);
        let placed: Vec<glifo::Glyph> = glyphs
            .iter()
            .map(|g| glifo::Glyph {
                id: g.id,
                x: g.x + ox,
                y: g.y + oy,
            })
            .collect();
        let drawn = self
            .scene
            .glyph_run(&mut self.resources, font)
            .font_size(size)
            .hint(true)
            .fill_glyphs(placed.into_iter())
            .is_ok();
        self.dirty = true;
        drawn
    }

    fn pixels(&mut self) -> &[u8] {
        // Read back on a machine that can wait for the GPU. On the web nothing can, and the picture is shown by
        // `present`: the CPU copy stays as it was.
        #[cfg(not(target_arch = "wasm32"))]
        if self.dirty {
            self.render();
            // A render that failed is tried again by the next read.
            self.dirty = self.failed > 0;
        }
        &self.pixels
    }
}

/// A renderer on a GPU surface of `width` x `height` pixels (not on the web: see [`from_device`]).
///
/// # Errors
/// [`GpuError`] when the size is bad or there is no usable GPU.
#[cfg(not(target_arch = "wasm32"))]
pub fn new(width: u32, height: u32) -> Result<VelloGpu, GpuError> {
    GpuScene::new(width, height).map(Backend::new)
}

/// A renderer on a device the host made (the browser's WebGPU, a window's `wgpu` device), `width` x `height`. Show a
/// frame with [`GpuScene::present`].
///
/// # Errors
/// [`GpuError::BadSize`] for a side that is zero or too big.
pub fn from_device(
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
) -> Result<VelloGpu, GpuError> {
    let (w, h) = GpuScene::check(width, height)?;
    Ok(Backend::new(GpuScene::with_device(device, queue, w, h)))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod present_tests {
    use super::*;

    #[test]
    fn regression_checked_present_distinguishes_record_failure_and_submission() {
        let mut scene = match GpuScene::new(8, 8) {
            Ok(scene) => scene,
            Err(GpuError::NoAdapter) if std::env::var_os("SUMIE_GPU_REQUIRED").is_none() => {
                eprintln!("SKIPPED: GPU adapter unavailable");
                return;
            }
            Err(error) => panic!("GPU initialization: {error}"),
        };
        let target = scene.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("checked present regression"),
            size: wgpu::Extent3d {
                width: 8,
                height: 8,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: scene.texture.format(),
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        scene.set_paint(crate::common::PaintType::Solid(
            crate::common::color::AlphaColor::from_rgba8(31, 77, 201, 255),
        ));
        scene.fill_rect(&KRect::new(0.0, 0.0, 8.0, 8.0));
        // Both actual recording attempts are forced to fail, deterministically.
        scene.fail_renders = 2;
        assert!(matches!(
            scene.present_checked(&target),
            Err(PresentError::RecordFailed)
        ));
        assert_eq!(scene.failed, 1);
        assert!(scene.dirty, "failed frame remains pending");
        let submitted = scene
            .present_checked(&target)
            .expect("later recording must succeed");
        assert_eq!(submitted.attempts, 1);
        assert!(
            scene
                .device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submitted.index),
                    timeout: None,
                })
                .unwrap()
                .wait_finished()
        );
        assert_eq!(scene.failed, 0);
        assert!(!scene.dirty);
        // The previously failed frame must actually reach the present destination.
        let buffer = scene.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("checked present readback"),
            size: 256 * 8,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = scene
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("checked present readback"),
            });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: None,
                },
            },
            target.size(),
        );
        let index = scene.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                tx.send(result).unwrap();
            });
        assert!(
            scene
                .device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(index),
                    timeout: None
                })
                .unwrap()
                .wait_finished()
        );
        rx.recv().unwrap().unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        assert_eq!(
            &mapped[4 * 256 + 4 * 4..4 * 256 + 4 * 4 + 4],
            &[31, 77, 201, 255]
        );
        drop(mapped);
        buffer.unmap();

        scene.fail_renders = 1;
        let retried = scene
            .present_checked(&target)
            .expect("second recording attempt must succeed");
        assert_eq!(retried.attempts, 2);
        assert!(
            scene
                .device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(retried.index),
                    timeout: None,
                })
                .unwrap()
                .wait_finished()
        );

        // The existing API retains its retry-and-drop-result behavior.
        scene.fail_renders = 2;
        scene.present(&target);
        assert_eq!(scene.failed, 1);
        let submitted = scene.present_checked(&target).unwrap();
        assert!(
            scene
                .device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submitted.index),
                    timeout: None,
                })
                .unwrap()
                .wait_finished()
        );
        assert_eq!(scene.failed, 0);

        // The native path uses the same retry protocol but must not copy into the
        // previous presentation target or refresh the CPU snapshot.
        scene.set_paint(crate::common::PaintType::Solid(
            crate::common::color::AlphaColor::from_rgba8(208, 43, 17, 255),
        ));
        scene.fill_rect(&KRect::new(0.0, 0.0, 8.0, 8.0));
        let old_cpu = scene.pixels.clone();
        scene.fail_renders = 2;
        assert!(matches!(
            scene.submit_checked(),
            Err(PresentError::RecordFailed)
        ));
        assert!(scene.dirty, "failed native draw remains queued");
        let native = scene.submit_checked().expect("native retry must succeed");
        assert_eq!(native.attempts, 1);
        assert!(
            scene
                .device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(native.index),
                    timeout: None,
                })
                .unwrap()
                .wait_finished()
        );
        assert!(!scene.dirty);
        assert_eq!(scene.pixels(), old_cpu, "native draw must not read back");

        let buffer = scene.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("checked native and retained present readback"),
            size: 2 * 256 * 8,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = scene
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("checked native and retained present readback"),
            });
        for (i, texture) in [&scene.texture, &target].into_iter().enumerate() {
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: (i * 256 * 8) as u64,
                        bytes_per_row: Some(256),
                        rows_per_image: None,
                    },
                },
                texture.size(),
            );
        }
        let index = scene.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| tx.send(result).unwrap());
        assert!(
            scene
                .device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(index),
                    timeout: None,
                })
                .unwrap()
                .wait_finished()
        );
        rx.recv().unwrap().unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        let center = 4 * 256 + 4 * 4;
        assert_eq!(&mapped[center..center + 4], &[208, 43, 17, 255]);
        let center_target = 256 * 8 + center;
        assert_eq!(
            &mapped[center_target..center_target + 4],
            &[31, 77, 201, 255]
        );
        drop(mapped);
        buffer.unmap();
    }
}

/// Whether a GPU adapter is available.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn gpu_available() -> bool {
    // An adapter is not enough: some machines list one but cannot make a device from it.
    let Ok(adapter) =
        pollster::block_on(instance().request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
    else {
        return false;
    };
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).is_ok()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod instance_tests {
    #[test]
    fn regression_instance_respects_backend_override() {
        const CHILD: &str = "FUSUMA_ORACLE_BACKEND_TEST_CHILD";
        if std::env::var_os(CHILD).is_some() {
            assert_eq!(
                super::instance_descriptor().backends,
                super::wgpu::Backends::VULKAN
            );
            println!("FUSUMA_ORACLE_BACKEND_CHILD=PASS");
            return;
        }
        // A subprocess avoids mutating process-wide environment in a parallel test harness.
        let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "--exact",
                "gpu::instance_tests::regression_instance_respects_backend_override",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("WGPU_BACKEND", "vulkan")
            .output()
            .expect("run backend descriptor child");
        assert!(
            output.status.success(),
            "backend descriptor child failed: {output:?}"
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("FUSUMA_ORACLE_BACKEND_CHILD=PASS"),
            "child test did not run"
        );
    }
}
