//! Explicit native-only checked text shader compute and GPU-resident painting.
//!
//! Normal draw_shader is unchanged. The opt-in TextShaderPaint retains the
//! original shader for exact fallback and binds its pipeline to one renderer.
//! The separate readback adapter requires its caller to provide shape and clip.

use alloc::{string::String, vec::Vec};
use fusuma_render::{
    Rect, Renderer, TextShader, Uniforms,
    shader::ShaderCx,
    shader_text::lowering::{Domain, Program},
};

#[path = "text_shader_binding.rs"]
mod binding;
#[path = "text_shader_bounds.rs"]
mod bounds;
#[path = "text_shader_composite.rs"]
pub mod composite;

/// Which path handled a checked text shader draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextShaderRoute {
    /// The GPU quad route accepted the draw (including a fully clipped no-op).
    Gpu,
    /// The original shader was drawn through the CPU fallback.
    Cpu,
}

/// A text shader and its optional range-proven pipeline for one renderer.
///
/// Compilation happens at construction, not on each draw. Unsupported
/// expressions, validation failures, unproven frames, another renderer, and
/// rendering states the GPU quad path cannot express all use the original
/// shader as fallback. The output remains GPU-resident on the GPU path; no
/// texture readback is performed. Drop this object to free the pipeline after
/// any already queued work completes.
#[derive(Debug)]
pub struct TextShaderPaint {
    shader: TextShader,
    checked: Option<(Program, wgpu::ComputePipeline)>,
    owner: std::sync::Arc<()>,
}

impl TextShaderPaint {
    /// Proves and compiles the shader for this GPU and domain.
    ///
    /// Proof or compilation failures leave a valid CPU-only paint. Construction
    /// uses a native wgpu validation scope and may block while compiling.
    #[must_use]
    pub fn new(gpu: &super::Gpu, shader: TextShader, domain: Domain) -> Self {
        let checked = Program::new(shader, domain).ok().and_then(|program| {
            let mut expression = String::new();
            program.write_wgsl(&mut expression).ok()?;
            let pipeline = gpu
                .shade
                .borrow()
                .checked_pipeline(&gpu.device, &expression)?;
            Some((program, pipeline))
        });
        Self {
            shader,
            checked,
            owner: gpu.text_shader_owner.clone(),
        }
    }

    /// Whether a checked pipeline compiled; individual frames may still fall back.
    #[must_use]
    pub const fn compiled(&self) -> bool {
        self.checked.is_some()
    }
}

// A clipped job is never larger than either the box or the target. The
// conservative height also bounds every band when the shaded buffer is small.
fn dispatch_fits(rect: Rect, target: [u32; 2], groups: u32) -> bool {
    rect.w.min(target[0]).div_ceil(8) <= groups && rect.h.min(target[1]).div_ceil(8) <= groups
}

impl super::Gpu {
    /// Draws an explicitly compiled text paint in ordinary draw order, including
    /// existing clips and rounded corners, without a GPU readback.
    ///
    /// Revalidates the entire local shader box and every uniform on every draw.
    /// A paint from another renderer, unsupported frame, or unsupported transform
    /// uses the paint's original CPU shader, not a caller-supplied substitute.
    /// The normal Renderer::draw_shader method is not changed.
    ///
    /// # Errors
    /// Returns the same drawing error as the renderer's CPU fallback.
    pub fn draw_text_shader(
        &mut self,
        rect: Rect,
        radius: u32,
        paint: &TextShaderPaint,
        uniforms: Uniforms,
    ) -> Result<TextShaderRoute, fusuma_render::Error<core::convert::Infallible>> {
        let frame = ShaderCx::new(rect.w, rect.h, &uniforms);
        if std::sync::Arc::ptr_eq(&self.text_shader_owner, &paint.owner)
            && dispatch_fits(
                rect,
                [self.target.width(), self.target.height()],
                self.device.limits().max_compute_workgroups_per_dimension,
            )
            && let Some((program, pipeline)) = &paint.checked
            && program.contains_frame(&frame)
        {
            let shape = crate::raster::cover::Shape {
                outer: crate::cpu::round_rect(rect, i64::from(radius) * 256),
                inner: None,
            };
            if self.quad(
                shape,
                super::Fill::Shader(super::shade::Src::Checked(pipeline), uniforms),
            ) {
                return Ok(TextShaderRoute::Gpu);
            }
        }
        self.draw_shader(rect, radius, &paint.shader, uniforms)?;
        Ok(TextShaderRoute::Cpu)
    }
}

/// An explicitly compiled text program. It is not automatically used by ordinary draw_shader.
#[derive(Debug)]
pub struct TextShaderCompute {
    program: Program,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    identity: binding::Identity,
}

/// Completed pixels bound to one adapter, shader frame, and local rectangle.
///
/// The bytes are private: only [`TextShaderCompute::composite_rgba8`] can
/// consume them, after checking the exact binding.
#[derive(Debug)]
pub struct TextShaderReadback {
    binding: binding::Binding,
    bytes: Vec<u8>,
}

impl TextShaderCompute {
    /// Compiles a range-proven program on `device`; validation failures return `None`.
    ///
    /// The returned adapter and any encoded dispatch must use the same device.
    /// Native validation scopes are used; this API is not exposed on WebAssembly.
    #[must_use]
    pub fn new(device: &wgpu::Device, program: Program) -> Option<Self> {
        let mut expression = String::new();
        program.write_wgsl(&mut expression).ok()?;
        let source = super::shade::source_parts(&expression, "text_shader");
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("checked text shader bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("checked text shader pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("checked text shader source"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("checked text shader pipeline"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("sumie_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        if pollster::block_on(scope.pop()).is_some() {
            return None;
        }
        Some(Self {
            program,
            pipeline,
            layout,
            identity: binding::Identity::new(),
        })
    }

    /// Encodes the local clipped rectangle and returns straight `0xAARRGGBB` words.
    ///
    /// `origin` and `size` are in the shader box, not destination coordinates.
    /// The output has `size[0]` words per row and is `STORAGE | COPY_SRC`.
    /// The caller submits the encoder and owns compositing, synchronization and
    /// fallback. A rejected request creates no buffers or commands.
    #[must_use]
    fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        frame: &ShaderCx,
        origin: [u32; 2],
        size: [u32; 2],
    ) -> Option<wgpu::Buffer> {
        if !self.program.contains_frame(frame) {
            return None;
        }
        let limits = device.limits();
        let plan = bounds::dispatch(
            [frame.w, frame.h],
            origin,
            size,
            limits.max_compute_workgroups_per_dimension,
            limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
        )?;
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("checked text shader pixels"),
            size: plan.bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("checked text shader frame"),
            size: 64,
            usage: wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: true,
        });
        let mut words = [0u32; 16];
        words[..3].copy_from_slice(&[frame.w, frame.h, frame.time_ms]);
        for (out, input) in words[4..8].iter_mut().zip(frame.params) {
            *out = input as u32;
        }
        words[8..14].copy_from_slice(&[origin[0], origin[1], size[0], size[1], 0, size[0]]);
        {
            let mut mapped = uniform.slice(..).get_mapped_range_mut().ok()?;
            mapped.copy_from_slice(bytemuck::cast_slice(&words));
        }
        uniform.unmap();
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("checked text shader frame bindings"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("checked text shader frame"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(plan.groups[0], plan.groups[1], 1);
        }
        Some(output)
    }

    /// Submits an eligible dispatch and synchronously reads its private output.
    ///
    /// `queue` and `device` must belong to the device used to create `self`.
    /// This blocks for GPU completion and is intended only for explicit native
    /// use away from latency-sensitive threads. `None` means use CPU fallback.
    #[must_use]
    pub fn readback(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &ShaderCx,
        origin: [u32; 2],
        size: [u32; 2],
    ) -> Option<TextShaderReadback> {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("checked text shader readback"),
        });
        let output = self.encode(device, &mut encoder, frame, origin, size)?;
        let bytes = u64::from(size[0])
            .checked_mul(u64::from(size[1]))?
            .checked_mul(4)?;
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("checked text shader staging"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(&output, 0, &staging, 0, bytes);
        queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        receiver.recv().ok()?.ok()?;
        let pixels = staging.slice(..).get_mapped_range().ok()?.to_vec();
        staging.unmap();
        Some(TextShaderReadback {
            binding: binding::Binding::new(&self.identity, frame, origin, size),
            bytes: pixels,
        })
    }

    /// Blend one complete rectangular result, or evaluate the CPU fallback.
    ///
    /// A supplied readback for another adapter, frame or local rectangle is
    /// rejected without writing or invoking `fallback`. `None` selects CPU
    /// fallback. The caller preserves draw order and supplies a full-coverage
    /// rectangular clip; shapes, transforms and non-RGBA8 targets need the
    /// normal renderer. See [`composite::CompositeRect`] for coordinates.
    #[must_use]
    pub fn composite_rgba8(
        &self,
        pixels: &mut [u32],
        destination_size: [u32; 2],
        frame: &ShaderCx,
        rect: composite::CompositeRect,
        readback: Option<&TextShaderReadback>,
        fallback: impl FnMut(u32, u32) -> u32,
    ) -> Option<composite::CompositeSource> {
        composite::composite_bound(
            &self.identity,
            pixels,
            destination_size,
            frame,
            rect,
            readback.map(|result| (&result.binding, result.bytes.as_slice())),
            fallback,
        )
    }
}

#[cfg(test)]
mod paint_tests {
    use super::*;

    #[test]
    fn dispatch_preflight_bounds_each_dimension_without_overflow() {
        assert!(dispatch_fits(Rect::new(0, 0, 16, 8), [16, 8], 2));
        assert!(!dispatch_fits(Rect::new(0, 0, 17, 8), [17, 8], 2));
        assert!(!dispatch_fits(Rect::new(0, 0, 8, 17), [8, 17], 2));
        assert!(dispatch_fits(
            Rect::new(0, 0, u32::MAX, u32::MAX),
            [16, 8],
            2
        ));
        assert!(!dispatch_fits(Rect::new(0, 0, 1, 1), [1, 1], 0));
    }
}
