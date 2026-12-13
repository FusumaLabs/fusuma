//! sumie's GPU engine (feature `gpu`): the picture lives in a texture of premultiplied RGBA8 and is drawn by pipelines
//! on any adapter wgpu reaches (Metal, Vulkan, DirectX 12, GL).
//!
//! What no pipeline draws yet, the CPU engine draws into a transparent picture of its own and the GPU puts on as a
//! sprite: source over a transparent picture, then that over the target, is the picture the CPU engine makes on the
//! target. Commands drawn this way one after another share the picture and go on as one sprite (source over is
//! associative, and a clear by coverage is a blend towards a colour, which composes with it too); the picture keeps
//! the box of what was written, so the sprite is no larger than what was drawn. A layer, a
//! backdrop blur, and anything else that reads the picture, is drawn by the CPU engine on a copy of the picture read
//! back, and the part it changed is written back (until the GPU draws layers itself).
//!
//! The state (saves, clips, translations, transforms) is the CPU engine's, so both draw in the same place.

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::convert::Infallible;

use fusuma_render::{
    Affine, BlendMode, Border, Capabilities, Color, Gradient, Image, Paint, PathCmd, Point, Probe,
    Rect, Renderer, Shape, Size, TextStyle,
    effects::{Compose, Filter, Shadow},
    shader::{Shader, Uniforms},
};

use fusuma_render::Error;

use crate::Embedded;

mod tracked;

use tracked::{Dirty, Tracked};

pub use wgpu;
pub use wgpu::PollType;

/// The CPU engine the GPU leans on: a picture the size of the target, with room for layers as big.
type Cpu = Embedded<Tracked, Vec<u32>>;

/// The pixel format of the target and of the sprites: premultiplied, stored as `0xAARRGGBB` (`B, G, R, A` in memory),
/// as the CPU engine's RGBA8 and a window's framebuffer hold them.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// Why there is no GPU engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuError {
    /// A side is zero, or larger than the device's textures (or than `u16`).
    BadSize,
    /// No adapter: no GPU, or no driver wgpu can use.
    NoAdapter,
    /// The adapter would not give a device.
    NoDevice(String),
}

impl core::fmt::Display for GpuError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadSize => f.write_str("a side is zero or larger than the GPU's textures"),
            Self::NoAdapter => f.write_str("no GPU adapter"),
            Self::NoDevice(e) => write!(f, "no GPU device: {e}"),
        }
    }
}

impl core::error::Error for GpuError {}

/// How a sprite goes on the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Put {
    /// Source over what is there.
    Over,
    /// In place of what is there.
    Replace,
}

/// A sprite: where it goes, where it comes from in the atlas (or a solid colour), its tint, how it goes on.
#[derive(Clone, Copy, Debug)]
struct Sprite {
    dst: [f32; 4],
    /// The atlas's corner, and 1 in the third place for a solid colour.
    src: [f32; 4],
    /// Premultiplied, 0 to 1: what the atlas's pixels are multiplied by, or the solid colour.
    tint: [f32; 4],
    put: Put,
}

impl Sprite {
    const BYTES: u64 = 48;
}

/// Shelves in the atlas, filled left to right and top to bottom, emptied when its sprites have been drawn.
#[derive(Debug)]
struct Shelves {
    w: u32,
    h: u32,
    x: u32,
    y: u32,
    tall: u32,
}

impl Shelves {
    const fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            x: 0,
            y: 0,
            tall: 0,
        }
    }

    /// A place for `w` by `h`, or `None` when the atlas is full.
    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if w > self.w || h > self.h {
            return None;
        }
        if self.x + w > self.w {
            self.y += self.tall;
            self.x = 0;
            self.tall = 0;
        }
        if self.y + h > self.h {
            return None;
        }
        let at = (self.x, self.y);
        self.x += w;
        self.tall = self.tall.max(h);
        Some(at)
    }

    const fn empty(&mut self) {
        (self.x, self.y, self.tall) = (0, 0, 0);
    }
}

/// What is waiting to be drawn.
#[derive(Debug)]
struct Pending {
    sprites: Vec<Sprite>,
    shelves: Shelves,
}

/// The pipelines and what they read.
#[derive(Debug)]
struct Pipes {
    over: wgpu::RenderPipeline,
    replace: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

const SPRITE_WGSL: &str = include_str!("sprite.wgsl");

/// sumie on a GPU: a [`Renderer`] whose picture is a texture.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: wgpu::Texture,
    atlas: wgpu::Texture,
    pipes: Pipes,
    /// In a cell, so that what reads the picture through `&self` can put on what it drew first.
    cpu: RefCell<Cpu>,
    pending: RefCell<Pending>,
    /// The picture read back, kept until something is drawn.
    seen: RefCell<Option<Vec<u32>>>,
    /// The CPU picture is a copy of the target (a layer or a backdrop is being drawn on it), and how many layers are open.
    mirrored: bool,
    layers: u32,
}

impl core::fmt::Debug for Gpu {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Gpu")
            .field("size", &(self.target.width(), self.target.height()))
            .field("mirrored", &self.mirrored)
            .finish_non_exhaustive()
    }
}

impl Gpu {
    /// The engine on the best adapter there is, without a window. Not on the web, where a device comes from an
    /// asynchronous request: make it there and use [`with_device`](Self::with_device).
    ///
    /// # Errors
    /// [`GpuError`] when the size is bad or there is no GPU.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(width: u32, height: u32) -> Result<Self, GpuError> {
        if width == 0 || height == 0 || width > u32::from(u16::MAX) || height > u32::from(u16::MAX)
        {
            return Err(GpuError::BadSize);
        }
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|_| GpuError::NoAdapter)?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("sumie"),
            ..Default::default()
        }))
        .map_err(|e| GpuError::NoDevice(alloc::string::ToString::to_string(&e)))?;
        Self::with_device(device, queue, width, height)
    }

    /// The engine on a device the host already has, so the picture can go to the host's own pipelines.
    ///
    /// # Errors
    /// [`GpuError::BadSize`] when a side is zero or larger than the device's textures.
    pub fn with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        width: u32,
        height: u32,
    ) -> Result<Self, GpuError> {
        let most = device.limits().max_texture_dimension_2d;
        let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
            return Err(GpuError::BadSize);
        };
        if w == 0 || h == 0 || width > most || height > most {
            return Err(GpuError::BadSize);
        }
        let texture = |label, w: u32, h: u32| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let target = texture("sumie target", width, height);
        // Room for a sprite as big as the picture, so one always fits in an empty atlas.
        let (aw, ah) = (width.max(256).min(most), height.max(256).min(most));
        let atlas = texture("sumie atlas", aw, ah);
        let pipes = Self::pipes(&device, &queue, &atlas, width, height);
        let mut cpu = Embedded::with_layers(
            Tracked::new(w, h).ok_or(GpuError::BadSize)?,
            alloc::vec![0u32; usize::from(w) * usize::from(h)],
        );
        cpu.set_run_time_text(true);
        let gpu = Self {
            device,
            queue,
            target,
            atlas,
            pipes,
            cpu: RefCell::new(cpu),
            pending: RefCell::new(Pending {
                sprites: Vec::new(),
                shelves: Shelves::new(aw, ah),
            }),
            seen: RefCell::new(None),
            mirrored: false,
            layers: 0,
        };
        Ok(gpu)
    }

    fn pipes(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        atlas: &wgpu::Texture,
        w: u32,
        h: u32,
    ) -> Pipes {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sumie sprite"),
            source: wgpu::ShaderSource::Wgsl(SPRITE_WGSL.into()),
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie size"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut size = [0u8; 16];
        size[0..4].copy_from_slice(&(w as f32).to_le_bytes());
        size[4..8].copy_from_slice(&(h as f32).to_le_bytes());
        queue.write_buffer(&uniforms, 0, &size);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sumie sprite"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sumie sprite"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sumie sprite"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
        let pipeline = |blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sumie sprite"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: Sprite::BYTES,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &attributes,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Pipes {
            over: pipeline(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            replace: pipeline(None),
            bind,
        }
    }

    /// The device, lent: a texture the host fills on it can be drawn here, and the picture used there.
    #[must_use]
    pub const fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The queue, lent with the [`device`](Self::device).
    #[must_use]
    pub const fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// The picture, with everything drawn so far on it.
    pub fn texture(&self) -> &wgpu::Texture {
        self.flush();
        &self.target
    }

    /// Draws what is waiting.
    pub fn flush(&self) {
        if !self.mirrored {
            self.put_drawn();
        }
        self.draw_sprites();
    }

    /// Draws the sprites that are waiting.
    fn draw_sprites(&self) {
        let mut pending = self.pending.borrow_mut();
        if pending.sprites.is_empty() {
            return;
        }
        let mut bytes = Vec::with_capacity(pending.sprites.len() * Sprite::BYTES as usize);
        for s in &pending.sprites {
            for v in s.dst.iter().chain(&s.src).chain(&s.tint) {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie sprites"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, &bytes);
        let view = self
            .target
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sumie frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sumie sprites"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.pipes.bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            // Runs of sprites that go on the same way, in order.
            let sprites = &pending.sprites;
            let mut from = 0;
            while from < sprites.len() {
                let put = sprites[from].put;
                let to = sprites[from..]
                    .iter()
                    .position(|s| s.put != put)
                    .map_or(sprites.len(), |n| from + n);
                pass.set_pipeline(match put {
                    Put::Over => &self.pipes.over,
                    Put::Replace => &self.pipes.replace,
                });
                pass.draw(0..4, from as u32..to as u32);
                from = to;
            }
        }
        self.queue.submit([encoder.finish()]);
        pending.sprites.clear();
        pending.shelves.empty();
        *self.seen.borrow_mut() = None;
    }

    /// The picture, read back from the GPU (premultiplied, `0xAARRGGBB`, row by row).
    pub fn read(&self) -> Vec<u32> {
        self.flush();
        self.read_back();
        self.seen.borrow().clone().unwrap_or_default()
    }

    /// Reads the target back into `seen`, unless it is there already. What the CPU engine drew and is not on yet is
    /// not in it.
    fn read_back(&self) {
        if self.seen.borrow().is_some() {
            return;
        }
        self.draw_sprites();
        let (w, h) = (self.target.width(), self.target.height());
        let row = (w * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie read back"),
            size: u64::from(row) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sumie read back"),
            });
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let mut out = alloc::vec![0u32; w as usize * h as usize];
        if matches!(rx.recv(), Ok(Ok(()))) {
            if let Ok(mapped) = buffer.slice(..).get_mapped_range() {
                for (y, line) in out.chunks_exact_mut(w as usize).enumerate() {
                    let from = y * row as usize;
                    let (px, _) = mapped[from..from + w as usize * 4].as_chunks::<4>();
                    for (p, b) in line.iter_mut().zip(px) {
                        *p = u32::from_le_bytes(*b);
                    }
                }
            }
            buffer.unmap();
        }
        *self.seen.borrow_mut() = Some(out);
    }

    /// Writes the box `d` of the CPU picture into `texture` at `at`.
    fn upload(&self, texture: &wgpu::Texture, d: Dirty, at: (u32, u32)) {
        let cpu = self.cpu.borrow();
        let fw = usize::from(cpu.target().frame.width());
        let pixels = cpu.target().frame.pixels();
        let (x0, y0) = (d.x0 as usize, d.y0 as usize);
        let (w, h) = ((d.x1 - d.x0) as u32, (d.y1 - d.y0) as u32);
        let from = y0 * fw + x0;
        let to = (d.y1 as usize - 1) * fw + d.x1 as usize;
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: at.0,
                    y: at.1,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&pixels[from..to]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(fw as u32 * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Puts on what the CPU engine drew since the last time, as a sprite, and makes its picture transparent again.
    fn put_drawn(&self) {
        let d = self.cpu.borrow_mut().target_mut().take();
        if d.is_empty() {
            return;
        }
        let (w, h) = ((d.x1 - d.x0) as u32, (d.y1 - d.y0) as u32);
        let at = self.pending.borrow_mut().shelves.place(w, h);
        let at = match at {
            Some(at) => at,
            None => {
                self.draw_sprites();
                // An empty atlas holds the whole picture.
                self.pending
                    .borrow_mut()
                    .shelves
                    .place(w, h)
                    .unwrap_or((0, 0))
            }
        };
        self.upload(&self.atlas, d, at);
        self.pending.borrow_mut().sprites.push(Sprite {
            dst: [d.x0 as f32, d.y0 as f32, w as f32, h as f32],
            src: [at.0 as f32, at.1 as f32, 0.0, 0.0],
            tint: [1.0; 4],
            put: Put::Over,
        });
        self.cpu.borrow_mut().target_mut().wipe(d);
    }

    /// Draws with the CPU engine; what it drew goes on as a sprite (or, on the copy of the picture, stays there).
    fn cpu<R>(&mut self, f: impl FnOnce(&mut Cpu) -> R) -> R {
        if self.mirrored {
            *self.seen.get_mut() = None;
        }
        f(self.cpu.get_mut())
    }

    /// The CPU picture made a copy of the target, for what reads the picture.
    fn mirror(&mut self) {
        if self.mirrored {
            return;
        }
        self.flush();
        self.read_back();
        let picture = self.seen.get_mut().take().unwrap_or_default();
        let frame = &mut self.cpu.get_mut().target_mut().frame;
        let w = usize::from(frame.width());
        for (y, line) in picture.chunks_exact(w).enumerate() {
            crate::Blend::put_colors(frame, 0, y as i32, line);
        }
        self.mirrored = true;
    }

    /// Writes what was drawn on the copy back to the target, and makes the CPU picture transparent again.
    fn unmirror(&mut self) {
        if !self.mirrored || self.layers > 0 {
            return;
        }
        let d = self.cpu.get_mut().target_mut().take();
        if !d.is_empty() {
            self.upload(&self.target, d, (d.x0 as u32, d.y0 as u32));
        }
        let (w, h) = (
            i32::from(self.cpu.get_mut().target().frame.width()),
            i32::from(self.cpu.get_mut().target().frame.height()),
        );
        self.cpu.get_mut().target_mut().wipe(Dirty {
            x0: 0,
            y0: 0,
            x1: w,
            y1: h,
        });
        self.mirrored = false;
        *self.seen.get_mut() = None;
    }

    /// Opens a layer, on a copy of the picture.
    fn layer(
        &mut self,
        open: impl FnOnce(&mut Cpu) -> Result<bool, Error<Infallible>>,
    ) -> Result<bool, Error<Infallible>> {
        self.mirror();
        *self.seen.get_mut() = None;
        let r = open(self.cpu.get_mut());
        if matches!(r, Ok(true)) {
            self.layers += 1;
        }
        self.unmirror();
        r
    }
}

/// `c` premultiplied, from 0 to 1.
fn premultiplied(c: Color) -> [f32; 4] {
    let a = f32::from(c.a) / 255.0;
    [
        f32::from(c.r) / 255.0 * a,
        f32::from(c.g) / 255.0 * a,
        f32::from(c.b) / 255.0 * a,
        a,
    ]
}

impl Probe for Gpu {
    fn pixel(&self, x: i32, y: i32) -> Option<Color> {
        if self.mirrored {
            return self.cpu.borrow().pixel(x, y);
        }
        let (w, h) = (self.target.width() as i32, self.target.height() as i32);
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        self.flush();
        self.read_back();
        let v = self.seen.borrow().as_ref()?[(y * w + x) as usize];
        Some(<crate::Rgba8 as crate::Pixel>::unpack(v))
    }
}

impl Renderer for Gpu {
    type Error = Error<Infallible>;

    fn size(&self) -> Size {
        self.cpu.borrow().size()
    }

    fn capabilities(&self) -> Capabilities {
        self.cpu.borrow().capabilities()
    }

    fn save(&mut self) -> Result<(), Self::Error> {
        self.cpu.get_mut().save()
    }

    fn restore(&mut self) -> Result<(), Self::Error> {
        self.cpu.get_mut().restore()
    }

    fn clip(&mut self, rect: Rect) -> Result<(), Self::Error> {
        self.cpu.get_mut().clip(rect)
    }

    fn will_draw(&mut self, rect: Rect) {
        self.cpu.get_mut().will_draw(rect);
    }

    fn translate(&mut self, dx: i32, dy: i32) -> Result<(), Self::Error> {
        self.cpu.get_mut().translate(dx, dy)
    }

    fn clip_rounded(&mut self, rect: Rect, radius: u32) -> Result<(), Self::Error> {
        self.cpu.get_mut().clip_rounded(rect, radius)
    }

    fn clip_path(&mut self, path: &[PathCmd]) -> Result<bool, Self::Error> {
        self.cpu.get_mut().clip_path(path)
    }

    fn transform(&mut self, to: Affine) -> Result<bool, Self::Error> {
        self.cpu.get_mut().transform(to)
    }

    fn draw_shader(
        &mut self,
        rect: Rect,
        radius: u32,
        shader: &dyn Shader,
        uniforms: Uniforms,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.draw_shader(rect, radius, shader, uniforms))
    }

    fn clear(&mut self, color: Color) -> Result<(), Self::Error> {
        if self.mirrored {
            return self.cpu(|c| c.clear(color));
        }
        // A plain clip is filled in place, as the CPU engine does; a shaped one is drawn over by its coverage.
        let Some(clip) = self.cpu.get_mut().plain_clip() else {
            return self.cpu(|c| c.clear(color));
        };
        let size = self.cpu.borrow().size();
        let full = Rect::new(0, 0, size.w, size.h);
        let area = clip.intersect(&full);
        if area.w == 0 || area.h == 0 {
            return Ok(());
        }
        self.put_drawn();
        self.pending.get_mut().sprites.push(Sprite {
            dst: [area.x as f32, area.y as f32, area.w as f32, area.h as f32],
            src: [0.0, 0.0, 1.0, 0.0],
            // A clear is the colour opaque, as on the CPU.
            tint: premultiplied(Color::rgb(color.r, color.g, color.b)),
            put: Put::Replace,
        });
        Ok(())
    }

    fn fill_rect(&mut self, rect: Rect, radius: u32, color: Color) -> Result<(), Self::Error> {
        self.cpu(|c| c.fill_rect(rect, radius, color))
    }

    fn stroke_rect(
        &mut self,
        rect: Rect,
        radius: u32,
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.stroke_rect(rect, radius, width, color))
    }

    fn fill_gradient(
        &mut self,
        rect: Rect,
        radius: u32,
        gradient: Gradient,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.fill_gradient(rect, radius, gradient))
    }

    fn draw_shadow(&mut self, rect: Rect, radius: u32, shadow: Shadow) -> Result<(), Self::Error> {
        self.cpu(|c| c.draw_shadow(rect, radius, shadow))
    }

    fn draw_elevation(
        &mut self,
        rect: Rect,
        shape: Shape,
        key: Shadow,
        ambient: Shadow,
        cut: bool,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.draw_elevation(rect, shape, key, ambient, cut))
    }

    fn draw_inner_shadow(
        &mut self,
        rect: Rect,
        shape: Shape,
        shadow: Shadow,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.draw_inner_shadow(rect, shape, shadow))
    }

    fn fill_shape(&mut self, rect: Rect, shape: Shape, paint: Paint) -> Result<(), Self::Error> {
        self.cpu(|c| c.fill_shape(rect, shape, paint))
    }

    fn stroke_shape(
        &mut self,
        rect: Rect,
        shape: Shape,
        border: Border,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.stroke_shape(rect, shape, border))
    }

    fn push_layer(&mut self, rect: Rect, alpha: u8) -> Result<bool, Self::Error> {
        self.layer(|c| c.push_layer(rect, alpha))
    }

    fn push_layer_blend(
        &mut self,
        rect: Rect,
        alpha: u8,
        mode: BlendMode,
    ) -> Result<bool, Self::Error> {
        self.layer(|c| c.push_layer_blend(rect, alpha, mode))
    }

    fn blur_backdrop(&mut self, rect: Rect, radius: u32, blur: u32) -> Result<bool, Self::Error> {
        // It reads the picture: drawn on the copy.
        self.mirror();
        *self.seen.get_mut() = None;
        let r = self.cpu.get_mut().blur_backdrop(rect, radius, blur);
        self.unmirror();
        r
    }

    fn push_blur_layer(&mut self, rect: Rect, sigma: u32) -> Result<bool, Self::Error> {
        self.layer(|c| c.push_blur_layer(rect, sigma))
    }

    fn push_compose_layer(&mut self, rect: Rect, compose: Compose) -> Result<bool, Self::Error> {
        self.layer(|c| c.push_compose_layer(rect, compose))
    }

    fn push_filter_layer(&mut self, rect: Rect, filter: Filter) -> Result<bool, Self::Error> {
        self.layer(|c| c.push_filter_layer(rect, filter))
    }

    fn push_mask_layer(&mut self, rect: Rect, alpha: &[u8]) -> Result<bool, Self::Error> {
        self.layer(|c| c.push_mask_layer(rect, alpha))
    }

    fn pop_layer(&mut self) -> Result<(), Self::Error> {
        *self.seen.get_mut() = None;
        let r = self.cpu.get_mut().pop_layer();
        if r.is_ok() && self.layers > 0 {
            self.layers -= 1;
            self.unmirror();
        }
        r
    }

    fn fill_circle(&mut self, center: Point, radius: u32, color: Color) -> Result<(), Self::Error> {
        self.cpu(|c| c.fill_circle(center, radius, color))
    }

    fn fill_path(&mut self, path: &[PathCmd], color: Color) -> Result<(), Self::Error> {
        self.cpu(|c| c.fill_path(path, color))
    }

    fn stroke_path(
        &mut self,
        path: &[PathCmd],
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.stroke_path(path, width, color))
    }

    fn stroke_path_dashed(
        &mut self,
        path: &[PathCmd],
        width: u32,
        dash: fusuma_render::dash::Dash,
        color: Color,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.stroke_path_dashed(path, width, dash, color))
    }

    fn draw_text(&mut self, text: &str, at: Point, style: &TextStyle) -> Result<(), Self::Error> {
        self.cpu(|c| c.draw_text(text, at, style))
    }

    fn measure_text(&self, text: &str, style: &TextStyle) -> Size {
        self.cpu.borrow().measure_text(text, style)
    }

    fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
        self.cpu.borrow().caret_x(text, style, at)
    }

    fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
        self.cpu.borrow().index_at(text, style, x)
    }

    fn selection_spans(
        &self,
        text: &str,
        style: &TextStyle,
        lo: usize,
        hi: usize,
        out: &mut dyn FnMut(i32, i32),
    ) {
        self.cpu.borrow().selection_spans(text, style, lo, hi, out);
    }

    fn draw_image(&mut self, image: &Image<'_>, at: Point) -> Result<(), Self::Error> {
        self.cpu(|c| c.draw_image(image, at))
    }

    fn draw_image_in(&mut self, image: &Image<'_>, rect: Rect) -> Result<(), Self::Error> {
        self.cpu(|c| c.draw_image_in(image, rect))
    }

    fn fill_image(
        &mut self,
        rect: Rect,
        image: &Image<'_>,
        place: Rect,
        extend: fusuma_render::Extend,
    ) -> Result<(), Self::Error> {
        self.cpu(|c| c.fill_image(rect, image, place, extend))
    }
}

impl Gpu {
    /// Adds a font behind every font role (see [`Embedded::add_fallback_font`]).
    pub fn add_fallback_font(&mut self, data: &'static [u8]) -> bool {
        self.cpu.get_mut().add_fallback_font(data)
    }

    /// Draws the font roles with `set`'s families from now on.
    pub fn set_fonts(&mut self, set: fusuma_fonts::FontSet) {
        self.cpu.get_mut().set_fonts(set);
    }
}
