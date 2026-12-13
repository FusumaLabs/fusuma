//! Faded layers on the GPU (`push_layer` with an alpha): the picture under the group is copied aside when it opens,
//! the group is drawn in place as any other drawing, and when it ends each pixel of its area is mixed back with what
//! was kept, as the CPU engine mixes it (`Embedded::pop_layer`), bit for bit. Nothing is read back.

use alloc::vec::Vec;

use fusuma_render::{BlendMode, Rect};

use super::FORMAT;

const WGSL: &str = include_str!("fade.wgsl");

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

/// The pipeline, and the textures that keep the picture under each open layer (one a depth) and what the group left.
pub(super) struct Fade {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    kept: Vec<Option<wgpu::Texture>>,
    now: Option<wgpu::Texture>,
}

/// A texture at least `w` x `h` in `slot`, made (larger) when there is none that big.
fn room<'a>(
    device: &wgpu::Device,
    slot: &'a mut Option<wgpu::Texture>,
    (w, h): (u32, u32),
) -> Option<&'a wgpu::Texture> {
    if slot
        .as_ref()
        .is_none_or(|t| t.width() < w || t.height() < h)
    {
        let (ow, oh) = slot.as_ref().map_or((0, 0), |t| (t.width(), t.height()));
        *slot = Some(device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sumie layer"),
            size: wgpu::Extent3d {
                width: w.max(ow),
                height: h.max(oh),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        }));
    }
    slot.as_ref()
}

/// Copies `area` of `from` to the corner of `to`.
fn copy(encoder: &mut wgpu::CommandEncoder, from: &wgpu::Texture, to: &wgpu::Texture, area: Rect) {
    encoder.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo {
            texture: from,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: area.x as u32,
                y: area.y as u32,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyTextureInfo {
            texture: to,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::Extent3d {
            width: area.w,
            height: area.h,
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
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            uniforms,
            kept: Vec::new(),
            now: None,
        }
    }

    /// Keeps `area` of `target`, the picture under the layer opened at `depth`.
    pub(super) fn keep(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::Texture,
        depth: usize,
        area: Rect,
    ) {
        if self.kept.len() <= depth {
            self.kept.resize_with(depth + 1, || None);
        }
        let Some(kept) = room(device, &mut self.kept[depth], (area.w, area.h)) else {
            return;
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sumie layer"),
        });
        copy(&mut encoder, target, kept, area);
        queue.submit([encoder.finish()]);
    }

    /// Ends the layer opened at `depth` over `area`: `target` there the mix of what was kept and what is there now,
    /// `alpha`/255 of the way to the latter, in `mode`.
    pub(super) fn mix(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::Texture,
        (depth, area, alpha, mode): (usize, Rect, u8, BlendMode),
    ) {
        let Some(Some(kept)) = self.kept.get(depth) else {
            return;
        };
        let Some(now) = room(device, &mut self.now, (area.w, area.h)) else {
            return;
        };
        let mut bytes = [0u8; 48];
        let floats = [
            area.x as f32,
            area.y as f32,
            area.w as f32,
            area.h as f32,
            target.width() as f32,
            target.height() as f32,
        ];
        for (out, v) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(floats) {
            *out = v.to_le_bytes();
        }
        bytes[32..36].copy_from_slice(&u32::from(alpha).to_le_bytes());
        bytes[36..40].copy_from_slice(&mode_number(mode).to_le_bytes());
        queue.write_buffer(&self.uniforms, 0, &bytes);
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (kept_view, now_view, target_view) = (view(kept), view(now), view(target));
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
                    resource: wgpu::BindingResource::TextureView(&kept_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&now_view),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sumie layer"),
        });
        copy(&mut encoder, target, now, area);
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
