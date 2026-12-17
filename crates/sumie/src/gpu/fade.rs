//! Layers on the GPU, with nothing read back: the picture under the group is copied aside when it opens, the group is
//! drawn in place as any other drawing (on a clear area for a group drawn alone), and when it ends one pass puts each
//! pixel of its area back as the CPU engine does (`Embedded::pop_layer`, `mix_back`, `alone_back`), bit for bit.

use alloc::vec::Vec;

use fusuma_render::{BlendMode, Color, Compose, Rect};

use super::FORMAT;

const WGSL: &str = include_str!("fade.wgsl");
const BLUR: &str = include_str!("blur.wgsl");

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
    /// The group (drawn alone) blurred by a Gaussian of this deviation, then over what was kept.
    Blur(u32),
    /// What was kept blurred `passes` times by a box of half width `reach` (a backdrop blur), put over it by the
    /// coverage of the clip the group left in its alpha.
    Backdrop { passes: u32, reach: u32 },
    /// The kept backdrop through a colour matrix, interpolated by the clip coverage in the group's alpha.
    SaturateBackdrop([[i32; 4]; 3]),
    /// The group (drawn alone) over its shadow, moved and blurred, over what was kept.
    Shadow {
        offset: (i32, i32),
        sigma: u32,
        color: Color,
    },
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
    blur: wgpu::RenderPipeline,
    blur_layout: wgpu::BindGroupLayout,
    blur_uniforms: wgpu::Buffer,
    scratch: [Option<wgpu::Texture>; 2],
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
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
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

/// A pipeline of one fragment shader over a box, drawing into `FORMAT` without blending, bound by `layout`.
fn pipeline(
    device: &wgpu::Device,
    source: &str,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sumie layer"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sumie layer"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sumie layer"),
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
    })
}

/// A bind group layout of a uniform buffer and `textures` textures after it.
fn bind_layout(device: &wgpu::Device, textures: u32) -> wgpu::BindGroupLayout {
    let mut entries = alloc::vec![wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }];
    entries.extend((1..=textures).map(|binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }));
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sumie layer"),
        entries: &entries,
    })
}

/// A bind group of `uniforms` and `textures`, for `layout`.
fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    textures: &[&wgpu::Texture],
) -> wgpu::BindGroup {
    let views: Vec<_> = textures
        .iter()
        .map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()))
        .collect();
    let mut entries = alloc::vec![wgpu::BindGroupEntry {
        binding: 0,
        resource: uniforms.as_entire_binding(),
    }];
    entries.extend(
        views
            .iter()
            .zip(1..)
            .map(|(view, binding)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            }),
    );
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sumie layer"),
        layout,
        entries: &entries,
    })
}

/// Draws `pipeline` bound to `group` into `to` and submits it, after `copy` (if any) is done.
fn run(
    (device, queue): (&wgpu::Device, &wgpu::Queue),
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
    to: &wgpu::Texture,
    before: impl FnOnce(&mut wgpu::CommandEncoder),
) {
    let view = to.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("sumie layer"),
    });
    before(&mut encoder);
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sumie layer"),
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..4, 0..1);
    }
    queue.submit([encoder.finish()]);
}

impl Fade {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let blur_layout = bind_layout(device, 1);
        let blur = pipeline(device, BLUR, &blur_layout);
        let blur_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie blur"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = bind_layout(device, 3);
        let pipeline = pipeline(device, WGSL, &layout);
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
            blur,
            blur_layout,
            blur_uniforms,
            scratch: [None, None],
        }
    }

    /// Runs one blur pass (`kind`, `reach` and `shift`/`color` as `blur.wgsl` reads them) over a `w` x `h` box from
    /// `from` into `to`.
    fn blur_pass(
        &self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        (from, to): (&wgpu::Texture, &wgpu::Texture),
        (w, h): (u32, u32),
        (kind, reach, shift, color): (u32, u32, (i32, i32), [u32; 4]),
    ) {
        let mut bytes = [0u8; 64];
        let words = [to.width() as f32, to.height() as f32, 0.0, 0.0]
            .map(f32::to_le_bytes)
            .into_iter()
            .chain([kind, reach, w, h].map(u32::to_le_bytes))
            .chain([shift.0, shift.1, 0, 0].map(i32::to_le_bytes))
            .chain(color.map(u32::to_le_bytes));
        for (out, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *out = word;
        }
        queue.write_buffer(&self.blur_uniforms, 0, &bytes);
        let group = bind(device, &self.blur_layout, &self.blur_uniforms, &[from]);
        run((device, queue), &self.blur, &group, to, |_| {});
    }

    /// Blurs the `w` x `h` box of `scratch[0]` by boxes of these half widths, back and forth between the two scratch
    /// textures: the one it ends in.
    fn blur(
        &self,
        gpu: (&wgpu::Device, &wgpu::Queue),
        size: (u32, u32),
        halves: impl IntoIterator<Item = u32>,
    ) -> usize {
        let [Some(a), Some(b)] = &self.scratch else {
            return 0;
        };
        let mut at = 0;
        for half in halves {
            for kind in [0, 1] {
                let (from, to) = if at == 0 { (a, b) } else { (b, a) };
                self.blur_pass(gpu, (from, to), size, (kind, half, (0, 0), [0; 4]));
                at = 1 - at;
            }
        }
        at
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
    /// `end` says (`mask`, the bytes of a mask's box), inside `put`; the rest of the area what was kept.
    pub(super) fn end(
        &mut self,
        (device, queue, target): (&wgpu::Device, &wgpu::Queue, &wgpu::Texture),
        (depth, area, put): (usize, Rect, Rect),
        end: End,
        mask: &[u8],
    ) {
        let size = (area.w, area.h);
        let at = match end {
            End::Mask(at) => at,
            _ => Rect::new(0, 0, 1, 1),
        };
        let blurs = matches!(
            end,
            End::Blur(_) | End::Shadow { .. } | End::Backdrop { .. }
        );
        let made = self.kept.get(depth).is_some_and(Option::is_some)
            && room(device, &mut self.now, size, FORMAT).is_some()
            && room(
                device,
                &mut self.mask,
                (at.w, at.h),
                wgpu::TextureFormat::R8Unorm,
            )
            .is_some()
            && (!blurs
                || self
                    .scratch
                    .iter_mut()
                    .all(|slot| room(device, slot, size, FORMAT).is_some()));
        let (Some(Some(kept)), Some(now), Some(mask_texture), true) =
            (self.kept.get(depth), &self.now, &self.mask, made)
        else {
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
        // What the group left, set aside; for a blur, into the first scratch texture as well.
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sumie layer"),
        });
        copy(
            &mut encoder,
            (target, area.x as u32, area.y as u32),
            (now, 0, 0),
            size,
        );
        if let (End::Blur(_), Some(first)) = (end, &self.scratch[0]) {
            copy(
                &mut encoder,
                (target, area.x as u32, area.y as u32),
                (first, 0, 0),
                size,
            );
        }
        if let (End::Backdrop { .. }, Some(first)) = (end, &self.scratch[0]) {
            copy(&mut encoder, (kept, 0, 0), (first, 0, 0), size);
        }
        queue.submit([encoder.finish()]);
        let gpu = (device, queue);
        // The group and what goes under it.
        let (group, under) = match end {
            End::Blur(sigma) => {
                let halves = crate::cpu::gpu_boxes(sigma);
                (self.scratch[self.blur(gpu, size, halves)].as_ref(), None)
            }
            End::Backdrop { passes, reach } => {
                let halves = (0..passes).map(|_| reach);
                (
                    Some(now),
                    self.scratch[self.blur(gpu, size, halves)].as_ref(),
                )
            }
            End::Shadow {
                offset,
                sigma,
                color,
            } => {
                let ca = u32::from(color.a);
                let tint = [color.r, color.g, color.b].map(|c| u32::from(c) * ca);
                let tint = [tint[0], tint[1], tint[2], ca * 255];
                if let Some(first) = &self.scratch[0] {
                    self.blur_pass(gpu, (now, first), size, (2, 0, offset, tint));
                }
                (
                    Some(now),
                    self.scratch[self.blur(gpu, size, crate::cpu::gpu_boxes(sigma))].as_ref(),
                )
            }
            _ => (Some(now), None),
        };
        let Some(group) = group else {
            return;
        };
        let shadow = under.unwrap_or(mask_texture);
        queue.write_buffer(
            &self.uniforms,
            0,
            &uniforms(target, (area, put), end, under.is_some()),
        );
        let third = if blurs { shadow } else { mask_texture };
        let bound = bind(device, &self.layout, &self.uniforms, &[kept, group, third]);
        run(gpu, &self.pipeline, &bound, target, |_| {});
    }
}

/// The size of the uniforms `fade.wgsl` reads.
const UNIFORMS: usize = 128;

/// The uniforms of a pass over `area` of `target` that ends a layer as `end` says: the area and the picture's size
/// (floats), then `alpha, mode, kind, operator`, the mask's box, the colour matrix, and `put`, where it is put back.
fn uniforms(
    target: &wgpu::Texture,
    (area, put): (Rect, Rect),
    end: End,
    shadow: bool,
) -> [u8; UNIFORMS] {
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
        End::Blur(_) | End::Shadow { .. } => {
            ([0, 0, 4, u32::from(shadow)], Rect::default(), [[0; 4]; 3])
        }
        End::Backdrop { .. } => ([0, 0, 5, 0], Rect::default(), [[0; 4]; 3]),
        End::SaturateBackdrop(m) => ([0, 0, 6, 0], Rect::default(), m),
    };
    let words = floats
        .iter()
        .map(|v| v.to_le_bytes())
        .chain([[0; 4]; 2])
        .chain(k.map(u32::to_le_bytes))
        .chain([at.x, at.y, at.w as i32, at.h as i32].map(i32::to_le_bytes))
        .chain(m.iter().flatten().map(|v| v.to_le_bytes()))
        .chain([put.x, put.y, put.w as i32, put.h as i32].map(i32::to_le_bytes));
    for (out, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *out = word;
    }
    bytes
}
