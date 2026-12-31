//! Explicit native-only compute adapter for a range-checked text shader.
//!
//! This is not integrated into [`super::Gpu`] painting. A caller must use the
//! CPU shader when creation or readback returns `None`, and must provide the
//! correct shape and clip. Rejected frames do not submit GPU work. This opt-in adapter avoids the static-source
//! identity cache used by the normal shader path.

use alloc::{string::String, vec::Vec};
use fusuma_render::{shader::ShaderCx, shader_text::lowering::Program};

#[path = "text_shader_binding.rs"]
mod binding;
#[path = "text_shader_bounds.rs"]
mod bounds;
#[path = "text_shader_composite.rs"]
pub mod composite;

/// An explicitly compiled text program. It is not automatically used by `draw_shader`.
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
