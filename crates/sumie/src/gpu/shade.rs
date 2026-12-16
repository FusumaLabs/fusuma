//! Shaders on the GPU: a [`Wgsl`] function run by a compute pass, a pixel a thread, whose colours go into a buffer the
//! quad shader reads (`quad.wgsl`, paint 6). The quad mixes them in as the CPU engine mixes what a shader gives, so a
//! shader whose WGSL gives the Rust's colours draws the CPU engine's picture.
//!
//! Each function is wrapped and compiled the first time it is drawn, and kept, or kept as failed (the CPU engine draws
//! it). The jobs of a frame wait here and go before its draws, in the same submission.

use alloc::string::String;
use alloc::vec::Vec;

use fusuma_render::shader::{ShaderCx, Wgsl};

/// What a module is given: the shader's context.
const PRELUDE: &str = "struct ShaderCx { w: u32, h: u32, time_ms: u32, params: vec4<i32> }\n";

/// The compute pass around the shader's function, `FUNCTION` its name: a box of it into the buffer, from a word, rows
/// `stride` words apart.
const WRAPPER: &str = "
struct SumieJob { cx: ShaderCx, start: vec2<u32>, size: vec2<u32>, at: u32, stride: u32 }
@group(0) @binding(0) var<uniform> sumie_job: SumieJob;
@group(0) @binding(1) var<storage, read_write> sumie_out: array<u32>;
@compute @workgroup_size(8, 8) fn sumie_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= sumie_job.size.x || id.y >= sumie_job.size.y {
        return;
    }
    let c = min(FUNCTION(sumie_job.start.x + id.x, sumie_job.start.y + id.y, sumie_job.cx), vec4<u32>(255u));
    sumie_out[sumie_job.at + id.y * sumie_job.stride + id.x] = (c.a << 24u) | (c.r << 16u) | (c.g << 8u) | c.b;
}
";

/// A job's uniforms, as `SumieJob` lays them out.
const JOB: u64 = 64;

/// A function, by where its module and name are (they are `'static`).
type Key = (usize, usize, usize, usize);

fn key(w: Wgsl) -> Key {
    (
        w.module.as_ptr() as usize,
        w.module.len(),
        w.function.as_ptr() as usize,
        w.function.len(),
    )
}

/// The shader's source: the prelude, the module, and the wrapper calling its function.
pub(super) fn source(w: Wgsl) -> String {
    let mut s = String::from(PRELUDE);
    s.push_str(w.module);
    s.push_str(&WRAPPER.replace("FUNCTION", w.function));
    s
}

/// The pipelines, the jobs waiting and the buffer their colours go to.
#[derive(Debug)]
pub(super) struct Shade {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: std::collections::HashMap<Key, Option<wgpu::ComputePipeline>>,
    /// The colours, a word a pixel (straight `0xAARRGGBB`), read by the quads; how many words, and how many the jobs
    /// waiting take.
    pub out: wgpu::Buffer,
    words: u32,
    used: u32,
    /// The jobs' uniforms, `step` bytes apart, and the bind group reading them (made again when they grow).
    jobs: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    step: u64,
    data: Vec<u8>,
    /// The jobs waiting: which pipeline and how many groups across and down.
    list: Vec<(Key, u32, u32)>,
}

impl Shade {
    /// Room for `words` colours.
    pub(super) fn new(device: &wgpu::Device, words: u32) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sumie shader"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(JOB),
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
            label: Some("sumie shader"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let out = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie shaded"),
            size: u64::from(words.max(1)) * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        Self {
            layout,
            pipeline_layout,
            pipelines: std::collections::HashMap::new(),
            out,
            words: words.max(1),
            used: 0,
            jobs: None,
            step: u64::from(device.limits().min_uniform_buffer_offset_alignment).max(JOB),
            data: Vec::new(),
            list: Vec::new(),
        }
    }

    /// How many colours the buffer holds.
    pub(super) const fn words(&self) -> u32 {
        self.words
    }

    /// Whether `w` is compiled, compiling it the first time; `false` when it does not compile (checked where the
    /// device can be waited on: a browser's is not, and there a module that does not compile loses its frame).
    pub(super) fn ready(&mut self, device: &wgpu::Device, w: Wgsl) -> bool {
        let layout = &self.pipeline_layout;
        self.pipelines
            .entry(key(w))
            .or_insert_with(|| {
                #[cfg(not(target_arch = "wasm32"))]
                let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(w.function),
                    source: wgpu::ShaderSource::Wgsl(source(w).into()),
                });
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(w.function),
                    layout: Some(layout),
                    module: &module,
                    entry_point: Some("sumie_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                });
                #[cfg(not(target_arch = "wasm32"))]
                if pollster::block_on(scope.pop()).is_some() {
                    return None;
                }
                Some(pipeline)
            })
            .is_some()
    }

    /// A job: `w` (ready) over `size` of a box `cx` is the context of, from `from` in it. The word its colours start
    /// at, rows `size.0` words apart; `None` when the buffer has no room left (draw what waits and ask again).
    pub(super) fn job(
        &mut self,
        w: Wgsl,
        cx: &ShaderCx,
        from: (u32, u32),
        size: (u32, u32),
    ) -> Option<u32> {
        let n = size.0.checked_mul(size.1)?;
        if n > self.words - self.used {
            return None;
        }
        let at = self.used;
        self.used += n;
        let mut job = [0u32; JOB as usize / 4];
        job[..3].copy_from_slice(&[cx.w, cx.h, cx.time_ms]);
        for (o, p) in job[4..8].iter_mut().zip(cx.params) {
            *o = p as u32;
        }
        job[8..14].copy_from_slice(&[from.0, from.1, size.0, size.1, at, size.0]);
        let start = self.data.len();
        self.data.resize(start + self.step as usize, 0);
        self.data[start..start + JOB as usize].copy_from_slice(bytemuck::cast_slice(&job));
        self.list
            .push((key(w), size.0.div_ceil(8), size.1.div_ceil(8)));
        Some(at)
    }

    /// Runs the jobs waiting into `encoder`, their uniforms written first.
    pub(super) fn run(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        if self.list.is_empty() {
            return;
        }
        let size = self.data.len() as u64;
        if self.jobs.as_ref().is_none_or(|(b, _)| b.size() < size) {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sumie shader jobs"),
                size: size.next_power_of_two(),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sumie shader"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &buffer,
                            offset: 0,
                            size: wgpu::BufferSize::new(JOB),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.out.as_entire_binding(),
                    },
                ],
            });
            self.jobs = Some((buffer, bind));
        }
        let Some((buffer, bind)) = &self.jobs else {
            return;
        };
        queue.write_buffer(buffer, 0, &self.data);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("sumie shaders"),
            timestamp_writes: None,
        });
        for (i, &(k, x, y)) in self.list.iter().enumerate() {
            let Some(Some(pipeline)) = self.pipelines.get(&k) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[(i as u64 * self.step) as u32]);
            pass.dispatch_workgroups(x, y, 1);
        }
        drop(pass);
        self.data.clear();
        self.list.clear();
        self.used = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_wraps_the_function_named() {
        let s = source(Wgsl {
            module: "fn ink(x: u32, y: u32, cx: ShaderCx) -> vec4<u32> { return vec4<u32>(x, y, 0u, 255u); }",
            function: "ink",
        });
        assert!(s.starts_with(PRELUDE));
        assert!(s.contains("min(ink(sumie_job.start.x + id.x"));
        assert!(!s.contains("FUNCTION"));
    }
}
