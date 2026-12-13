//! Layers on the GPU, with nothing read back: the picture under the group is copied aside when it opens, the group is
//! drawn in place as any other drawing (on a clear area for a group drawn alone), and when it ends one pass puts each
//! pixel of its area back as the CPU engine does (`Embedded::pop_layer`, `mix_back`, `alone_back`), bit for bit.

use alloc::vec::Vec;

use fusuma_render::{BlendMode, Compose, Rect};

use super::FORMAT;

const WGSL: &str = include_str!("fade.wgsl");

/// How a layer is put back when it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// Mixed `alpha`/255 of the way from what was kept to the group, in a blend mode.
    Mix(u8, BlendMode),
    /// The group (drawn alone) put together with what was kept by a Porter-Duff operator.
    Compose(Compose),
    /// The group (drawn alone) times a mask over this device box, then over what was kept.
    Mask(Rect),
    /// The group (drawn alone) through a colour matrix ([`crate::cpu::gpu_matrix`]), then over what was kept.
    Color([[i32; 4]; 3]),
}

/// The number `fade.wgsl` knows a blend mode by.
const fn mode_number(mode: BlendMode) -> u32 {
    match mode {
        BlendMode::Normal => 0,
        BlendMode::Multiply => 1,
        BlendMode::Screen => 2,
        BlendMode::Overlay => 3,
        BlendMode::Darken => 4,
        BlendMode::Lighten => 5,
    }
}

/// The number `fade.wgsl` knows an operator by.
const fn compose_number(op: Compose) -> u32 {
    match op {
        Compose::Clear => 0,
        Compose::Copy => 1,
        Compose::Dest => 2,
        Compose::SrcOver => 3,
        Compose::DestOver => 4,
        Compose::SrcIn => 5,
        Compose::DestIn => 6,
        Compose::SrcOut => 7,
        Compose::DestOut => 8,
        Compose::SrcAtop => 9,
        Compose::DestAtop => 10,
        Compose::Xor => 11,
        Compose::Plus => 12,
    }
}

/// The pipeline, and the textures that keep the picture under each open layer (one a depth), what the group left, a
/// clear one to clear an area from, and a mask.
pub(super) struct Fade {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    kept: Vec<Option<wgpu::Texture>>,
    now: Option<wgpu::Texture>,
    clear: Option<wgpu::Texture>,
    mask: Option<wgpu::Texture>,
}

/// A texture of `format` at least `w` x `h` in `slot`, made (larger) when there is none that big. A new texture is
/// clear (wgpu fills it with zeros).
fn room<'a>(
    device: &wgpu::Device,
    slot: &'a mut Option<wgpu::Texture>,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
) -> Option<&'a wgpu::Texture> {
    if slot
        .as_ref()
        .is_none_or(|t| t.width() < w || t.height() < h)
    {
        let (ow, oh) = slot.as_ref().map_or((0, 0), |t| (t.width(), t.height()));
        *slot = Some(device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sumie layer"),
            size: wgpu::Extent3d {
                width: w.max(ow).max(1),
                height: h.max(oh).max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        }));
    }
    slot.as_ref()
}

/// Copies a `w` x `h` box from `(fx, fy)` of `from` to `(tx, ty)` of `to`.
fn copy(
    encoder: &mut wgpu::CommandEncoder,
    (from, fx, fy): (&wgpu::Texture, u32, u32),
    (to, tx, ty): (&wgpu::Texture, u32, u32),
    (w, h): (u32, u32),
) {
    let at = |texture, x, y| wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin: wgpu::Origin3d { x, y, z: 0 },
        aspect: wgpu::TextureAspect::All,
    };
    encoder.copy_texture_to_texture(
        at(from, fx, fy),
        at(to, tx, ty),
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

impl Fade {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sumie fade"),
            source: wgpu::ShaderSource::Wgsl(WGSL.into()),
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sumie fade"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture(1),
                texture(2),
                texture(3),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sumie fade"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sumie fade"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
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
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie fade"),
            size: UNIFORMS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            uniforms,
            kept: Vec::new(),
            now: None,
            clear: None,
            mask: None,
        }
    }

    /// Keeps `area` of `target`, the picture under the layer opened at `depth`; `alone`, clears it there for the
    /// group to be drawn on nothing.
    pub(super) fn keep(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::Texture,
        (depth, area, alone): (usize, Rect, bool),
    ) {
        if self.kept.len() <= depth {
            self.kept.resize_with(depth + 1, || None);
        }
        let size = (area.w, area.h);
        let Some(kept) = room(device, &mut self.kept[depth], size, FORMAT) else {
            return;
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sumie layer"),
        });
        let (x, y) = (area.x as u32, area.y as u32);
        copy(&mut encoder, (target, x, y), (kept, 0, 0), size);
        if alone && let Some(clear) = room(device, &mut self.clear, size, FORMAT) {
            copy(&mut encoder, (clear, 0, 0), (target, x, y), size);
        }
        queue.submit([encoder.finish()]);
    }

    /// Ends the layer opened at `depth` over `area`: `target` there what was kept and what is there now put together as
    /// `end` says (`mask`, the bytes of a mask's box).
    pub(super) fn end(
        &mut self,
        (device, queue, target): (&wgpu::Device, &wgpu::Queue, &wgpu::Texture),
        (depth, area): (usize, Rect),
        end: End,
        mask: &[u8],
    ) {
        let Some(Some(kept)) = self.kept.get(depth) else {
            return;
        };
        let size = (area.w, area.h);
        let Some(now) = room(device, &mut self.now, size, FORMAT) else {
            return;
        };
        let at = match end {
            End::Mask(at) => at,
            _ => Rect::new(0, 0, 1, 1),
        };
        let Some(mask_texture) = room(
            device,
            &mut self.mask,
            (at.w, at.h),
            wgpu::TextureFormat::R8Unorm,
        ) else {
            return;
        };
        if let End::Mask(at) = end {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: mask_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                mask,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(at.w),
                    rows_per_image: Some(at.h),
                },
                wgpu::Extent3d {
                    width: at.w,
                    height: at.h,
                    depth_or_array_layers: 1,
                },
            );
        }
        queue.write_buffer(&self.uniforms, 0, &uniforms(target, area, end));
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let views = [view(kept), view(now), view(mask_texture)];
        let target_view = view(target);
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sumie fade"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&views[2]),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sumie layer"),
        });
        copy(
            &mut encoder,
            (target, area.x as u32, area.y as u32),
            (now, 0, 0),
            size,
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sumie fade"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..4, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

/// The size of the uniforms `fade.wgsl` reads.
const UNIFORMS: usize = 128;

/// The uniforms of a pass over `area` of `target` that ends a layer as `end` says: the area and the picture's size
/// (floats), then `alpha, mode, kind, operator`, the mask's box, and the colour matrix.
fn uniforms(target: &wgpu::Texture, area: Rect, end: End) -> [u8; UNIFORMS] {
    let mut bytes = [0u8; UNIFORMS];
    let floats = [
        area.x as f32,
        area.y as f32,
        area.w as f32,
        area.h as f32,
        target.width() as f32,
        target.height() as f32,
    ];
    let (k, at, m) = match end {
        End::Mix(alpha, mode) => (
            [u32::from(alpha), mode_number(mode), 0, 0],
            Rect::default(),
            [[0; 4]; 3],
        ),
        End::Compose(op) => ([0, 0, 1, compose_number(op)], Rect::default(), [[0; 4]; 3]),
        End::Mask(at) => ([0, 0, 2, 0], at, [[0; 4]; 3]),
        End::Color(m) => ([0, 0, 3, 0], Rect::default(), m),
    };
    let words = floats
        .iter()
        .map(|v| v.to_le_bytes())
        .chain([[0; 4]; 2])
        .chain(k.map(u32::to_le_bytes))
        .chain([at.x, at.y, at.w as i32, at.h as i32].map(i32::to_le_bytes))
        .chain(m.iter().flatten().map(|v| v.to_le_bytes()));
    for (out, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *out = word;
    }
    bytes
}
