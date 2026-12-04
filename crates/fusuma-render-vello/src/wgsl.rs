//! A shader written in WGSL, run on the GPU over a box: the GPU form of [`fusuma_render::shader`]. The same idea (a colour for
//! every pixel of a box, from its place, its size, the time and four numbers), but compiled by the GPU instead of called per pixel
//! on the CPU, so it costs nothing on the processor and can be as heavy as the GPU allows.
//!
//! The source defines one function, with the box's pixel (counted from its top left corner) in and a straight (not
//! premultiplied) colour out, and may read the uniform `u`:
//!
//! ```wgsl
//! fn shade(p: vec2<f32>) -> vec4<f32> {
//!     return vec4<f32>(p.x / u.size.x, p.y / u.size.y, 0.5 + 0.5 * sin(u.time_ms / 500.0), 1.0);
//! }
//! ```
//!
//! `u` is `struct Uniforms { size: vec2<f32>, time_ms: f32, pad: f32, params: vec4<i32> }`: the box's size in pixels, the time in
//! milliseconds and the caller's numbers ([`fusuma_render::shader::Uniforms`]). The rest of the module (the vertex stage, the
//! uniform binding and the premultiplying of the result) is added.

use fusuma_render::{Rect, Renderer, shader::Uniforms};

use crate::{GpuScene, TextureTarget, VelloGpu};

/// What is put before the shader's own source.
const PRELUDE: &str =
    "struct Uniforms { size: vec2<f32>, time_ms: f32, pad: f32, params: vec4<i32> };
@group(0) @binding(0) var<uniform> u: Uniforms;
@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
";

/// What is put after it.
const EPILOGUE: &str = "
@fragment fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = shade(pos.xy);
    return vec4<f32>(c.rgb * c.a, c.a);
}
";

/// How many different shaders are kept compiled.
pub const MAX_PIPELINES: usize = 16;

/// The module source for a shader.
#[must_use]
pub fn module_source(shader: &str) -> String {
    format!("{PRELUDE}{shader}{EPILOGUE}")
}

/// The bytes of the uniform for a box of `w` by `h`.
#[must_use]
pub fn uniform_bytes(w: u32, h: u32, uniforms: &Uniforms) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[0..4].copy_from_slice(&(w as f32).to_le_bytes());
    out[4..8].copy_from_slice(&(h as f32).to_le_bytes());
    out[8..12].copy_from_slice(&(uniforms.time_ms as f32).to_le_bytes());
    for (i, p) in uniforms.params.iter().enumerate() {
        out[16 + i * 4..20 + i * 4].copy_from_slice(&p.to_le_bytes());
    }
    out
}

/// A compiled shader.
pub(crate) struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl GpuScene {
    /// Has the compiled pipeline for `shader` in the cache, made on first use; false when the source does not compile (the error
    /// is not raised).
    fn ensure_pipeline(&mut self, shader: &str) -> bool {
        if !self.pipelines.contains_key(shader) {
            if self.pipelines.len() >= MAX_PIPELINES {
                self.pipelines.clear();
            }
            let Some(pipeline) = self.compile(shader) else {
                return false;
            };
            self.pipelines.insert(shader.to_owned(), pipeline);
        }
        true
    }

    fn compile(&self, shader: &str) -> Option<Pipeline> {
        let device = &self.device;
        #[cfg(not(target_arch = "wasm32"))]
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fusuma wgsl shader"),
            source: wgpu::ShaderSource::Wgsl(module_source(shader).into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fusuma wgsl uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fusuma wgsl layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fusuma wgsl pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        #[cfg(not(target_arch = "wasm32"))]
        if pollster::block_on(scope.pop()).is_some() {
            return None;
        }
        Some(Pipeline { pipeline, layout })
    }
}

impl TextureTarget<'_> {
    /// Runs the WGSL `shader` over a texture of `w` by `h` (see [the module](self)) and says whether it did.
    pub fn run_wgsl(&mut self, w: u32, h: u32, shader: &str, uniforms: &Uniforms) -> bool {
        let texture = self.texture(w, h);
        let (w, h) = (texture.width(), texture.height());
        let scene = &mut *self.scene;
        if !scene.ensure_pipeline(shader) {
            return false;
        }
        let Some(pipeline) = scene.pipelines.get(shader) else {
            return false;
        };
        let device = &scene.device;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fusuma wgsl uniform"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        scene
            .queue
            .write_buffer(&buffer, 0, &uniform_bytes(w, h, uniforms));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fusuma wgsl bind"),
            layout: &pipeline.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("fusuma wgsl"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fusuma wgsl pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        scene.queue.submit([encoder.finish()]);
        true
    }
}

/// Draws the WGSL `shader` over `rect` (corners of `radius`), under the clip and the translation like any drawing, on the GPU. `id`
/// names the texture it is rendered into (kept between frames; give boxes that are on screen together different ids). Returns false,
/// and draws nothing, when the source does not compile, or the box is empty.
///
/// # Errors
/// The renderer's error.
pub fn draw_wgsl(
    r: &mut VelloGpu,
    id: u32,
    rect: Rect,
    radius: u32,
    shader: &str,
    uniforms: &Uniforms,
) -> Result<bool, <VelloGpu as Renderer>::Error> {
    if rect.is_empty() {
        return Ok(false);
    }
    let Some((source, size)) =
        r.with_scene(|s| s.fill_texture(id, |t| t.run_wgsl(rect.w, rect.h, shader, uniforms)))
    else {
        return Ok(false);
    };
    r.save()?;
    let drawn = r
        .clip_rounded(rect, radius)
        .and_then(|()| r.draw_source(source, size, rect, false));
    let restored = r.restore();
    drawn.and(restored).map(|()| true)
}

#[cfg(test)]
mod tests {
    use fusuma_render::{Color, Probe};

    use super::*;

    const RAMP: &str = "fn shade(p: vec2<f32>) -> vec4<f32> {
        return vec4<f32>(p.x / u.size.x, p.y / u.size.y, f32(u.params.x) / 255.0, 1.0);
    }";

    fn gpu(w: u32, h: u32) -> Option<VelloGpu> {
        crate::new(w, h).ok()
    }

    #[test]
    fn the_uniform_has_the_size_the_time_and_the_numbers_where_the_shader_reads_them() {
        let u = Uniforms::at(1500).param(0, 7).param(3, -2);
        let b = uniform_bytes(40, 20, &u);
        let f = |i: usize| f32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let n = |i: usize| i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        assert_eq!((f(0), f(4), f(8)), (40.0, 20.0, 1500.0));
        assert_eq!((n(16), n(20), n(24), n(28)), (7, 0, 0, -2));
        assert_eq!(b[12..16], [0; 4], "the padding");
    }

    #[test]
    fn the_module_is_the_prelude_the_shader_and_the_entry_in_that_order() {
        let m = module_source("fn shade(p: vec2<f32>) -> vec4<f32> { return vec4<f32>(0.0); }");
        let (a, b, c) = (
            m.find("struct Uniforms").unwrap(),
            m.find("fn shade").unwrap(),
            m.find("fn fs_main").unwrap(),
        );
        assert!(a < b && b < c);
    }

    #[test]
    fn a_wgsl_shader_fills_a_box_with_a_colour_per_pixel_and_reads_its_numbers() {
        let Some(mut r) = gpu(64, 48) else { return };
        let u = Uniforms::at(0).param(0, 255);
        assert!(draw_wgsl(&mut r, 1, Rect::new(8, 4, 40, 30), 0, RAMP, &u).unwrap());
        let left = r.pixel(9, 18).unwrap();
        let right = r.pixel(46, 18).unwrap();
        let top = r.pixel(28, 5).unwrap();
        let bottom = r.pixel(28, 32).unwrap();
        assert!(
            left.r < 30 && right.r > 220,
            "red runs left to right: {left:?} {right:?}"
        );
        assert!(
            top.g < 30 && bottom.g > 200,
            "green runs top to bottom: {top:?} {bottom:?}"
        );
        assert!(
            left.b > 245,
            "the caller's number reached the shader: {left:?}"
        );
        assert_eq!(
            r.pixel(2, 2).unwrap(),
            Color::rgba(0, 0, 0, 0),
            "outside the box nothing"
        );
    }

    #[test]
    fn it_obeys_the_clip_and_the_translation_and_the_round_corners() {
        let Some(mut r) = gpu(64, 48) else { return };
        let white = "fn shade(p: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0); }";
        r.save().unwrap();
        r.translate(10, 10).unwrap();
        r.clip(Rect::new(0, 0, 20, 30)).unwrap();
        assert!(
            draw_wgsl(
                &mut r,
                2,
                Rect::new(0, 0, 40, 30),
                0,
                white,
                &Uniforms::at(0)
            )
            .unwrap()
        );
        r.restore().unwrap();
        assert_eq!(
            r.pixel(15, 20).unwrap(),
            Color::WHITE,
            "inside the moved clip"
        );
        assert_eq!(r.pixel(35, 20).unwrap().a, 0, "past the clip");
        assert_eq!(r.pixel(5, 20).unwrap().a, 0, "before the translation");
        let mut r = gpu(64, 48).unwrap();
        assert!(
            draw_wgsl(
                &mut r,
                3,
                Rect::new(0, 0, 40, 40),
                18,
                white,
                &Uniforms::at(0)
            )
            .unwrap()
        );
        assert_eq!(r.pixel(20, 20).unwrap(), Color::WHITE);
        assert!(r.pixel(1, 1).unwrap().a < 100, "the corner is round");
    }

    #[test]
    fn a_source_that_does_not_compile_draws_nothing_and_does_not_panic_and_a_good_one_still_works_after()
     {
        let Some(mut r) = gpu(32, 32) else { return };
        let bad = "fn shade(p: vec2<f32>) -> vec4<f32> { return nonsense; }";
        assert!(!draw_wgsl(&mut r, 4, Rect::new(0, 0, 16, 16), 0, bad, &Uniforms::at(0)).unwrap());
        assert_eq!(r.pixel(4, 4).unwrap().a, 0);
        let ok = "fn shade(p: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }";
        assert!(draw_wgsl(&mut r, 4, Rect::new(0, 0, 16, 16), 0, ok, &Uniforms::at(0)).unwrap());
        assert_eq!(r.pixel(4, 4).unwrap(), Color::rgb(255, 0, 0));
        // An empty box is nothing.
        assert!(!draw_wgsl(&mut r, 5, Rect::new(0, 0, 0, 9), 0, ok, &Uniforms::at(0)).unwrap());
    }

    #[test]
    fn the_same_ramp_on_the_cpu_and_the_gpu_agree() {
        let Some(mut g) = gpu(64, 48) else { return };
        let mut c = fusuma_render_vello_cpu::new(64, 48).unwrap();
        let rect = Rect::new(8, 4, 40, 30);
        draw_wgsl(&mut g, 6, rect, 0, RAMP, &Uniforms::at(0).param(0, 255)).unwrap();
        let cpu = |x: u32, y: u32, f: &fusuma_render::shader::ShaderCx| {
            Color::rgb((x * 255 / f.w) as u8, (y * 255 / f.h) as u8, 255)
        };
        c.draw_shader(rect, 0, &cpu, Uniforms::at(0)).unwrap();
        let far = (0..30)
            .flat_map(|y| (0..40).map(move |x| (x + 8, y + 4)))
            .filter(|&(x, y)| {
                let (a, b) = (g.pixel(x, y).unwrap(), c.pixel(x, y).unwrap());
                a.r.abs_diff(b.r) > 12 || a.g.abs_diff(b.g) > 12 || a.b.abs_diff(b.b) > 4
            })
            .count();
        assert!(far < 30 * 40 / 50, "{far} of 1200 pixels differ");
    }

    #[test]
    fn more_shaders_than_the_cache_holds_still_all_draw() {
        let Some(mut r) = gpu(16, 16) else { return };
        for i in 0..(MAX_PIPELINES + 3) {
            let src = format!(
                "fn shade(p: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(0.0, 0.0, 1.0, 1.0) * {}.0; }}",
                i + 1
            );
            assert!(
                draw_wgsl(&mut r, 7, Rect::new(0, 0, 8, 8), 0, &src, &Uniforms::at(0)).unwrap()
            );
        }
        r.with_scene(|s| assert!(s.pipelines.len() <= MAX_PIPELINES));
    }

    #[test]
    fn a_colour_with_alpha_is_blended_over_what_is_under_it_not_added() {
        let Some(mut r) = gpu(16, 16) else { return };
        r.fill_rect(Rect::new(0, 0, 16, 16), 0, Color::BLACK)
            .unwrap();
        let half = "fn shade(p: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0, 1.0, 1.0, 0.5); }";
        assert!(
            draw_wgsl(
                &mut r,
                8,
                Rect::new(0, 0, 16, 16),
                0,
                half,
                &Uniforms::at(0)
            )
            .unwrap()
        );
        let c = r.pixel(8, 8).unwrap();
        assert!(
            (110..=146).contains(&c.r) && c.a == 255,
            "half white over black is grey: {c:?}"
        );
    }
}
