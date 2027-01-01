//! Shaders on the GPU: a [`Wgsl`] function run by a compute pass, a pixel a thread, whose colours go into a buffer the
//! quad shader reads (`quad.wgsl`, paint 6). The quad mixes them in as the CPU engine mixes what a shader gives, so a
//! shader whose WGSL gives the Rust's colours draws the CPU engine's picture.
//!
//! A [`Kernel`] draws its whole box into a buffer of colours in floating point (its region of `colours`), and a pass of
//! ours turns the rows a quad shows into words as the Rust side rounds them. Its module is compiled once, each entry
//! point the first time it is drawn.
//!
//! Each function is wrapped and compiled the first time it is drawn, and kept, or kept as failed (the CPU engine draws
//! it). The jobs of a frame wait here and go before its draws, in the same submission.

use alloc::string::String;
use alloc::vec::Vec;

use fusuma_render::shader::{Kernel, ShaderCx, Wgsl};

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

/// The pass turning a kernel's colours into words: a box of them, from `base` and rows `cx.w` apart, into the words
/// from `at`, rows `stride` apart, rounded as `(clamp(v, 0, 1) * 255 + 0.5)` truncated.
const CONVERT: &str = "
struct ShaderCx { w: u32, h: u32, time_ms: u32, params: vec4<i32> }
struct SumieJob { cx: ShaderCx, start: vec2<u32>, size: vec2<u32>, at: u32, stride: u32, base: u32 }
@group(0) @binding(0) var<uniform> sumie_job: SumieJob;
@group(0) @binding(1) var<storage, read_write> sumie_out: array<u32>;
@group(0) @binding(2) var<storage, read> sumie_colours: array<vec4<f32>>;
@compute @workgroup_size(8, 8) fn sumie_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= sumie_job.size.x || id.y >= sumie_job.size.y {
        return;
    }
    let j = sumie_job;
    let v = sumie_colours[j.base + (j.start.y + id.y) * j.cx.w + j.start.x + id.x];
    let c = vec4<u32>(clamp(v, vec4<f32>(0.0), vec4<f32>(1.0)) * 255.0 + 0.5);
    sumie_out[j.at + id.y * j.stride + id.x] = (c.a << 24u) | (c.r << 16u) | (c.g << 8u) | c.b;
}
";

/// A kernel's params, as bound.
const PARAMS: u64 = 128;

/// A job's uniforms, as `SumieJob` lays them out.
const JOB: u64 = 64;

/// A function or an entry point, by where its module and name are (they are `'static`).
type Key = (usize, usize, usize, usize);

fn key(module: &str, name: &str) -> Key {
    (
        module.as_ptr() as usize,
        module.len(),
        name.as_ptr() as usize,
        name.len(),
    )
}

/// A shader's GPU side.
#[derive(Clone, Copy, Debug)]
pub(super) enum Src<'a> {
    Function(Wgsl),
    Kernel(Kernel),
    #[cfg(not(target_arch = "wasm32"))]
    Checked(&'a wgpu::ComputePipeline),
    #[cfg(target_arch = "wasm32")]
    #[expect(
        dead_code,
        reason = "the lifetime is used by the native checked-pipeline variant"
    )]
    Marker(core::marker::PhantomData<&'a ()>),
}

/// A job waiting.
#[derive(Clone, Debug)]
enum Job {
    /// A function's pipeline, its uniforms' offset, and how many groups across and down.
    Function(Key, u32, u32, u32),
    /// An explicitly owned checked text pipeline.
    #[cfg(not(target_arch = "wasm32"))]
    Checked(wgpu::ComputePipeline, u32, u32, u32),
    /// A kernel's pipeline, its params' offset, its region of the colours (from a pixel, how many), the groups.
    Kernel(Key, u64, u64, u64, u32, u32),
    /// Colours into words: the uniforms' offset and the groups.
    Convert(u32, u32, u32),
}

fn storage(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// Compiles, returning `None` for a validation error (where the device can be waited on: a browser's is not, and
/// there a module that does not compile loses its frame).
fn checked<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> Option<T> {
    #[cfg(not(target_arch = "wasm32"))]
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let made = make();
    #[cfg(not(target_arch = "wasm32"))]
    if pollster::block_on(scope.pop()).is_some() {
        return None;
    }
    #[cfg(target_arch = "wasm32")]
    let _ = device;
    Some(made)
}

fn buffer(
    device: &wgpu::Device,
    label: &str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

/// The shader's source: the prelude, the module, and the wrapper calling its function.
pub(super) fn source(w: Wgsl) -> String {
    source_parts(w.module, w.function)
}

/// The same wrapper for a source owned by an experimental caller.
pub(super) fn source_parts(module: &str, function: &str) -> String {
    let mut s = String::from(PRELUDE);
    s.push_str(module);
    s.push_str(&WRAPPER.replace("FUNCTION", function));
    s
}

/// The pipelines, the jobs waiting and the buffers their colours go to.
#[derive(Debug)]
pub(super) struct Shade {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: std::collections::HashMap<Key, Option<wgpu::ComputePipeline>>,
    convert: wgpu::ComputePipeline,
    /// Kernels: the layout of a shader library's (params 0, colours 2), their modules (by where the source is) and pipelines.
    kernel_layout: wgpu::BindGroupLayout,
    kernel_pipeline_layout: wgpu::PipelineLayout,
    modules: std::collections::HashMap<(usize, usize), Option<wgpu::ShaderModule>>,
    kernels: std::collections::HashMap<Key, Option<wgpu::ComputePipeline>>,
    /// The colours, a word a pixel (straight `0xAARRGGBB`), read by the quads; how many words, and how many the jobs
    /// waiting take.
    pub out: wgpu::Buffer,
    words: u32,
    used: u32,
    /// The kernels' colours, a `vec4<f32>` a pixel, made again larger when the jobs waiting need more; how many they
    /// take (regions start `align` pixels apart), and the most a binding holds.
    colours: wgpu::Buffer,
    colours_used: u64,
    align: u64,
    most: u64,
    /// What a kernel's bindings 1 and 3 read: nothing.
    empty: [wgpu::Buffer; 2],
    /// The jobs' uniforms, `step` bytes apart, and the bind group reading them (made again when they grow).
    jobs: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    step: u64,
    data: Vec<u8>,
    /// The kernels' params, `params_step` bytes apart, and their buffer.
    params: Option<wgpu::Buffer>,
    params_step: u64,
    params_data: Vec<u8>,
    list: Vec<Job>,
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
                storage(1, false),
                storage(2, true),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sumie shader"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let convert_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sumie colours"),
            source: wgpu::ShaderSource::Wgsl(CONVERT.into()),
        });
        let convert = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("sumie colours"),
            layout: Some(&pipeline_layout),
            module: &convert_module,
            entry_point: Some("sumie_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let kernel_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sumie kernel"),
            entries: &[
                storage(0, true),
                storage(1, true),
                storage(2, false),
                storage(3, false),
            ],
        });
        let kernel_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sumie kernel"),
                bind_group_layouts: &[Some(&kernel_layout)],
                immediate_size: 0,
            });
        let storage_use = wgpu::BufferUsages::STORAGE;
        let limits = device.limits();
        let storage_align = u64::from(limits.min_storage_buffer_offset_alignment).max(16);
        Self {
            layout,
            pipeline_layout,
            pipelines: std::collections::HashMap::new(),
            convert,
            kernel_layout,
            kernel_pipeline_layout,
            modules: std::collections::HashMap::new(),
            kernels: std::collections::HashMap::new(),
            out: buffer(
                device,
                "sumie shaded",
                u64::from(words.max(1)) * 4,
                storage_use,
            ),
            words: words.max(1),
            used: 0,
            colours: buffer(device, "sumie kernel colours", 16, storage_use),
            colours_used: 0,
            align: storage_align / 16,
            most: limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
                / 16,
            empty: [
                buffer(device, "sumie nothing", 16, storage_use),
                buffer(device, "sumie nothing", 16, storage_use),
            ],
            jobs: None,
            step: u64::from(limits.min_uniform_buffer_offset_alignment).max(JOB),
            data: Vec::new(),
            params: None,
            params_step: storage_align.max(PARAMS),
            params_data: Vec::new(),
            list: Vec::new(),
        }
    }

    /// Grow the output without discarding compiled shader modules and pipelines. Jobs have already been flushed.
    pub(super) fn resize(&mut self, device: &wgpu::Device, words: u32) {
        if words > self.words {
            self.out = buffer(
                device,
                "sumie shaded",
                u64::from(words) * 4,
                wgpu::BufferUsages::STORAGE,
            );
            self.words = words;
            self.jobs = None;
        }
    }

    /// How many colours the buffer holds.
    pub(super) const fn words(&self) -> u32 {
        self.words
    }

    /// How many kernel modules are compiled.
    pub(super) fn modules(&self) -> usize {
        self.modules.values().filter(|m| m.is_some()).count()
    }

    /// Whether `src` is compiled, compiling it the first time, and a kernel's box of `pixels` fits a binding; `false`
    /// when it does not.
    pub(super) fn ready(&mut self, device: &wgpu::Device, src: Src<'_>, pixels: u64) -> bool {
        match src {
            #[cfg(not(target_arch = "wasm32"))]
            Src::Checked(_) => true,
            #[cfg(target_arch = "wasm32")]
            Src::Marker(_) => false,
            Src::Function(w) => {
                let layout = &self.pipeline_layout;
                self.pipelines
                    .entry(key(w.module, w.function))
                    .or_insert_with(|| {
                        checked(device, || {
                            let module =
                                device.create_shader_module(wgpu::ShaderModuleDescriptor {
                                    label: Some(w.function),
                                    source: wgpu::ShaderSource::Wgsl(source(w).into()),
                                });
                            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                                label: Some(w.function),
                                layout: Some(layout),
                                module: &module,
                                entry_point: Some("sumie_main"),
                                compilation_options: wgpu::PipelineCompilationOptions::default(),
                                cache: None,
                            })
                        })
                    })
                    .is_some()
            }
            Src::Kernel(k) => {
                if pixels > self.most {
                    return false;
                }
                let module = self
                    .modules
                    .entry((k.module.as_ptr() as usize, k.module.len()))
                    .or_insert_with(|| {
                        checked(device, || {
                            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                                label: Some("sumie kernels"),
                                source: wgpu::ShaderSource::Wgsl(k.module.into()),
                            })
                        })
                    });
                let Some(module) = module else {
                    return false;
                };
                let layout = &self.kernel_pipeline_layout;
                self.kernels
                    .entry(key(k.module, k.entry))
                    .or_insert_with(|| {
                        checked(device, || {
                            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                                label: Some(k.entry),
                                layout: Some(layout),
                                module,
                                entry_point: Some(k.entry),
                                compilation_options: wgpu::PipelineCompilationOptions::default(),
                                cache: None,
                            })
                        })
                    })
                    .is_some()
            }
        }
    }

    /// Compiles a caller-owned program using the same output layout as regular shader jobs.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn checked_pipeline(
        &self,
        device: &wgpu::Device,
        expression: &str,
    ) -> Option<wgpu::ComputePipeline> {
        checked(device, || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("checked text shader"),
                source: wgpu::ShaderSource::Wgsl(source_parts(expression, "text_shader").into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("checked text shader"),
                layout: Some(&self.pipeline_layout),
                module: &module,
                entry_point: Some("sumie_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        })
    }

    /// Room for `n` words, the first's index; `None` when there is none.
    fn words_for(&mut self, size: (u32, u32)) -> Option<u32> {
        let n = size.0.checked_mul(size.1)?;
        if n > self.words - self.used {
            return None;
        }
        let at = self.used;
        self.used += n;
        Some(at)
    }

    /// Stages a job's uniforms, their offset.
    fn uniforms(
        &mut self,
        cx: &ShaderCx,
        from: (u32, u32),
        size: (u32, u32),
        at: u32,
        base: u32,
    ) -> u32 {
        let mut job = [0u32; JOB as usize / 4];
        job[..3].copy_from_slice(&[cx.w, cx.h, cx.time_ms]);
        for (o, p) in job[4..8].iter_mut().zip(cx.params) {
            *o = p as u32;
        }
        job[8..15].copy_from_slice(&[from.0, from.1, size.0, size.1, at, size.0, base]);
        let start = self.data.len();
        self.data.resize(start + self.step as usize, 0);
        self.data[start..start + JOB as usize].copy_from_slice(bytemuck::cast_slice(&job));
        start as u32
    }

    /// A job: function `w` (ready) over `size` of a box `cx` is the context of, from `from` in it. The word its colours
    /// start at, rows `size.0` words apart; `None` when the buffer has no room left (draw what waits and ask again).
    pub(super) fn job(
        &mut self,
        w: Wgsl,
        cx: &ShaderCx,
        from: (u32, u32),
        size: (u32, u32),
    ) -> Option<u32> {
        let at = self.words_for(size)?;
        let offset = self.uniforms(cx, from, size, at, 0);
        self.list.push(Job::Function(
            key(w.module, w.function),
            offset,
            size.0.div_ceil(8),
            size.1.div_ceil(8),
        ));
        Some(at)
    }

    /// A checked text job. Its pipeline is retained until the queued draw has been submitted.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn checked_job(
        &mut self,
        pipeline: &wgpu::ComputePipeline,
        cx: &ShaderCx,
        from: (u32, u32),
        size: (u32, u32),
    ) -> Option<u32> {
        let at = self.words_for(size)?;
        let offset = self.uniforms(cx, from, size, at, 0);
        self.list.push(Job::Checked(
            pipeline.clone(),
            offset,
            size.0.div_ceil(8),
            size.1.div_ceil(8),
        ));
        Some(at)
    }

    /// A kernel job: `k` (ready) over the whole box `cx` is the context of. The pixel its colours start at; `None` when
    /// the colours waiting take all a binding holds (draw what waits and ask again).
    pub(super) fn kernel(&mut self, k: &Kernel, cx: &ShaderCx) -> Option<u32> {
        let n = u64::from(cx.w) * u64::from(cx.h);
        let base = self.colours_used;
        if base + n > self.most {
            return None;
        }
        self.colours_used = (base + n).next_multiple_of(self.align);
        let start = self.params_data.len();
        self.params_data
            .resize(start + self.params_step as usize, 0);
        self.params_data[start..start + PARAMS as usize]
            .copy_from_slice(bytemuck::cast_slice(&k.params));
        self.list.push(Job::Kernel(
            key(k.module, k.entry),
            start as u64,
            base,
            n,
            cx.w.div_ceil(8),
            cx.h.div_ceil(8),
        ));
        u32::try_from(base).ok()
    }

    /// Turns `size` of a kernel's colours (from pixel `base`, of the box `cx` is the context of) from `from` in its box
    /// into words: the word they start at, rows `size.0` apart; `None` when the buffer has no room left.
    pub(super) fn convert(
        &mut self,
        base: u32,
        cx: &ShaderCx,
        from: (u32, u32),
        size: (u32, u32),
    ) -> Option<u32> {
        let at = self.words_for(size)?;
        let offset = self.uniforms(cx, from, size, at, base);
        self.list
            .push(Job::Convert(offset, size.0.div_ceil(8), size.1.div_ceil(8)));
        Some(at)
    }

    /// Runs the jobs waiting into `encoder`, their uniforms and params written first: the bytes written.
    pub(super) fn run(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
    ) -> usize {
        if self.list.is_empty() {
            return 0;
        }
        let storage_use = wgpu::BufferUsages::STORAGE;
        if self.colours.size() < self.colours_used * 16 {
            self.colours = buffer(
                device,
                "sumie kernel colours",
                (self.colours_used * 16)
                    .next_power_of_two()
                    .min(self.most * 16),
                storage_use,
            );
            self.jobs = None;
        }
        let size = self.data.len() as u64;
        if self.jobs.as_ref().is_none_or(|(b, _)| b.size() < size) {
            let buffer = buffer(
                device,
                "sumie shader jobs",
                size.next_power_of_two().max(JOB),
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            );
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
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.colours.as_entire_binding(),
                    },
                ],
            });
            self.jobs = Some((buffer, bind));
        }
        let params = self.params_data.len() as u64;
        if params > 0 && self.params.as_ref().is_none_or(|b| b.size() < params) {
            self.params = Some(buffer(
                device,
                "sumie kernel params",
                params.next_power_of_two(),
                storage_use | wgpu::BufferUsages::COPY_DST,
            ));
        }
        let Some((jobs, bind)) = &self.jobs else {
            return 0;
        };
        if !self.data.is_empty() {
            queue.write_buffer(jobs, 0, &self.data);
        }
        if let Some(b) = &self.params
            && params > 0
        {
            queue.write_buffer(b, 0, &self.params_data);
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("sumie shaders"),
            timestamp_writes: None,
        });
        for job in &self.list {
            match *job {
                Job::Function(k, offset, x, y) => {
                    let Some(Some(pipeline)) = self.pipelines.get(&k) else {
                        continue;
                    };
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, bind, &[offset]);
                    pass.dispatch_workgroups(x, y, 1);
                }
                #[cfg(not(target_arch = "wasm32"))]
                Job::Checked(ref pipeline, offset, x, y) => {
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, bind, &[offset]);
                    pass.dispatch_workgroups(x, y, 1);
                }
                Job::Convert(offset, x, y) => {
                    pass.set_pipeline(&self.convert);
                    pass.set_bind_group(0, bind, &[offset]);
                    pass.dispatch_workgroups(x, y, 1);
                }
                Job::Kernel(k, at, base, n, x, y) => {
                    let (Some(Some(pipeline)), Some(params)) = (self.kernels.get(&k), &self.params)
                    else {
                        continue;
                    };
                    let part = |buffer, offset, size| {
                        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer,
                            offset,
                            size: wgpu::BufferSize::new(size),
                        })
                    };
                    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("sumie kernel"),
                        layout: &self.kernel_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: part(params, at, PARAMS),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: self.empty[0].as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: part(&self.colours, base * 16, n * 16),
                            },
                            wgpu::BindGroupEntry {
                                binding: 3,
                                resource: self.empty[1].as_entire_binding(),
                            },
                        ],
                    });
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, &group, &[]);
                    pass.dispatch_workgroups(x, y, 1);
                }
            }
        }
        drop(pass);
        let written = self.data.len() + self.params_data.len();
        self.data.clear();
        self.params_data.clear();
        self.list.clear();
        self.used = 0;
        self.colours_used = 0;
        written
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn regression_equal_shader_capacity_keeps_the_job_binding() {
        let gpu = match super::super::Gpu::new(4, 4) {
            Ok(gpu) => gpu,
            Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{error}"),
            Err(_) => return,
        };
        let device = gpu.device();
        let mut shade = Shade::new(device, 16);
        let jobs = buffer(device, "test jobs", JOB, wgpu::BufferUsages::UNIFORM);
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("test shader"),
            layout: &shade.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: jobs.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: shade.out.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: shade.colours.as_entire_binding(),
                },
            ],
        });
        shade.jobs = Some((jobs, bind));
        shade.resize(device, 16);
        assert!(
            shade.jobs.is_some(),
            "equal capacity must reuse the binding"
        );
        shade.resize(device, 17);
        assert!(shade.jobs.is_none(), "growing must rebind the new output");
    }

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
