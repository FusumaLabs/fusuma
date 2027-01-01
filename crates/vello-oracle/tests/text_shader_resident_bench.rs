//! Matched checked-text, ordinary text, and native WGSL ramp comparison.
//!
//! Run the ignored benchmark in separate processes on a quiet machine:
//! `SUMIE_GPU_REQUIRED=1 RESIDENT_SIZE=320x192 cargo test --release --locked -p vello-oracle --features gpu --test text_shader_resident_bench -- --ignored --nocapture --test-threads=1`.
//! `RESIDENT_SIZE` also accepts `64x64` and `1024x600`. Times include frame drawing,
//! an external texture copy and blocking completion, not presentation. The checked
//! pipeline's construction is measured separately, with the GPU already created.
//! Route/fallback counters are asserted by a separate `gpu-profile` test build;
//! never compare its instrumented timings with the normal build.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
// These are diagnostic tests: a failed setup or rendering operation must fail the receipt.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Instant;

use fusuma_render::{
    Color, Rect, Renderer, Shader, ShaderCx, TextShader, Uniforms, Wgsl,
    shader_text::lowering::Domain,
};
use sumie::gpu::{
    Gpu,
    text_shader::{TextShaderPaint, TextShaderRoute},
    wgpu,
};

const EXPRESSION: &str = "x*255/w,y*255/h,t%256,255";

struct Ramp;
impl Shader for Ramp {
    fn shade(&self, x: u32, y: u32, frame: &ShaderCx) -> Color {
        Color::rgb(
            (x * 255 / frame.w) as u8,
            (y * 255 / frame.h) as u8,
            (frame.time_ms % 256) as u8,
        )
    }

    fn wgsl(&self) -> Option<Wgsl> {
        Some(Wgsl {
            function: "ramp",
            module: "fn ramp(x:u32,y:u32,c:ShaderCx)->vec4<u32>{return vec4<u32>(x*255u/c.w,y*255u/c.h,c.time_ms%256u,255u);}",
        })
    }
}

#[derive(Clone, Copy, Debug)]
enum Route {
    Text,
    Checked,
    Native,
}

impl Route {
    const ALL: [Self; 3] = [Self::Text, Self::Checked, Self::Native];
}

fn make_gpu(w: u32, h: u32) -> Option<Gpu> {
    match Gpu::new(w, h) {
        Ok(gpu) => Some(gpu),
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU required: {error}")
        }
        Err(error) => {
            eprintln!("no GPU adapter: {error}");
            None
        }
    }
}

fn paint(gpu: &Gpu, shader: TextShader, w: u32, h: u32) -> TextShaderPaint {
    let domain = Domain::new([
        (0, (w - 1) as i32),
        (0, (h - 1) as i32),
        (w as i32, w as i32),
        (h as i32, h as i32),
        (0, 127),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
    ])
    .unwrap();
    let paint = TextShaderPaint::new(gpu, shader, domain);
    assert!(paint.compiled(), "eligible pipeline must compile");
    paint
}

fn target(gpu: &Gpu, w: u32, h: u32) -> wgpu::Texture {
    gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("checked text matched completion target"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: gpu.texture().format(),
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn complete(gpu: &Gpu, target: &wgpu::Texture) {
    let source = gpu.texture(); // Flush all ordered draws before copying.
    let mut encoder = gpu
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("checked text external copy"),
        });
    encoder.copy_texture_to_texture(
        source.as_image_copy(),
        target.as_image_copy(),
        source.size(),
    );
    let submission = gpu.queue().submit([encoder.finish()]);
    assert!(
        gpu.device()
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .unwrap()
            .wait_finished()
    );
}

fn draw(
    gpu: &mut Gpu,
    text: &TextShader,
    compiled: &TextShaderPaint,
    route: Route,
    w: u32,
    h: u32,
    t: u32,
) {
    gpu.clear(Color::rgb(20, 35, 60)).unwrap();
    gpu.save().unwrap();
    gpu.clip(Rect::new(4, 3, w - 8, h - 6)).unwrap();
    let rect = Rect::new(0, 0, w, h);
    let uniforms = Uniforms::at(t);
    match route {
        Route::Text => gpu.draw_shader(rect, 0, text, uniforms).unwrap(),
        Route::Checked => assert_eq!(
            gpu.draw_text_shader(rect, 0, compiled, uniforms).unwrap(),
            if t <= 127 {
                TextShaderRoute::Gpu
            } else {
                TextShaderRoute::Cpu
            },
            "whole-frame domain routing"
        ),
        Route::Native => gpu.draw_shader(rect, 0, &Ramp, uniforms).unwrap(),
    }
    gpu.restore().unwrap();
}

fn image(gpu: &Gpu, target: &wgpu::Texture, w: u32, h: u32) -> Vec<Color> {
    let row = w * 4;
    assert_eq!(row % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT, 0);
    let buffer = gpu.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("checked text pixel gate"),
        size: u64::from(row * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("checked text copied texture readback"),
        });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    let submission = gpu.queue().submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| tx.send(result).unwrap());
    assert!(
        gpu.device()
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .unwrap()
            .wait_finished()
    );
    rx.recv().unwrap().unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let bgra = match target.format() {
        wgpu::TextureFormat::Bgra8Unorm => true,
        wgpu::TextureFormat::Rgba8Unorm => false,
        other => panic!("unsupported target format {other:?}"),
    };
    let result = mapped
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            if bgra {
                Color::rgba(p[2], p[1], p[0], p[3])
            } else {
                Color::rgba(p[0], p[1], p[2], p[3])
            }
        })
        .collect();
    drop(mapped);
    buffer.unmap();
    result
}

fn gate(
    gpu: &mut Gpu,
    target: &wgpu::Texture,
    text: &TextShader,
    compiled: &TextShaderPaint,
    w: u32,
    h: u32,
) {
    assert!(text.wgsl().is_none());
    assert!(Ramp.wgsl().is_some());
    for t in [0, 16, 31, 47, 63, 79, 127, 128] {
        let mut images = Vec::new();
        for route in Route::ALL {
            #[cfg(feature = "gpu-profile")]
            let before = gpu.trace();
            draw(gpu, text, compiled, route, w, h, t);
            complete(gpu, target);
            #[cfg(feature = "gpu-profile")]
            {
                let after = gpu.trace();
                let fallback =
                    matches!(route, Route::Text) || matches!(route, Route::Checked) && t > 127;
                assert_eq!(
                    after.shader_cpu_fallbacks - before.shader_cpu_fallbacks,
                    u64::from(fallback),
                    "{route:?} t={t}"
                );
                assert_eq!(
                    after.shader_cpu_no_gpu_implementation
                        - before.shader_cpu_no_gpu_implementation,
                    u64::from(fallback),
                    "{route:?} t={t}"
                );
                eprintln!("RESIDENT_ROUTE {w}x{h} route={route:?} t={t} cpu_fallback={fallback}");
            }
            images.push(image(gpu, target, w, h));
        }
        assert_eq!(images[0], images[1], "checked route differs at t={t}");
        assert_eq!(images[0], images[2], "native WGSL differs at t={t}");
        let inside = (h / 2 * w + w / 2) as usize;
        let outside = 0;
        assert_eq!(images[0][outside], Color::rgb(20, 35, 60));
        assert_eq!(images[0][inside], Color::rgb(127, 127, t as u8));
    }
}

#[test]
fn matched_resident_shader_routes_and_domain_fallback() {
    let (w, h) = (64, 64);
    let Some(mut gpu) = make_gpu(w, h) else {
        return;
    };
    eprintln!("ADAPTER {:?}", gpu.device().adapter_info());
    let shader = TextShader::parse(EXPRESSION).unwrap();
    let compiled = paint(&gpu, shader, w, h);
    let target = target(&gpu, w, h);
    gate(&mut gpu, &target, &shader, &compiled, w, h);
}

#[test]
#[ignore = "manual matched GPU completion timing; run serially on an idle host"]
fn benchmark_resident_shader_routes() {
    let (w, h) = match std::env::var("RESIDENT_SIZE")
        .as_deref()
        .unwrap_or("320x192")
    {
        "64x64" => (64, 64),
        "320x192" => (320, 192),
        "1024x600" => (1024, 600),
        other => panic!("unsupported RESIDENT_SIZE {other}"),
    };
    let Some(mut gpu) = make_gpu(w, h) else {
        return;
    };
    eprintln!("ADAPTER {:?}", gpu.device().adapter_info());
    let shader = TextShader::parse(EXPRESSION).unwrap();
    let started = Instant::now();
    let compiled = paint(&gpu, shader, w, h);
    let cold_ns = started.elapsed().as_nanos();
    let target = target(&gpu, w, h);
    // Cold first use includes draw, external copy, and completion, but not device creation.
    for route in Route::ALL {
        let started = Instant::now();
        draw(&mut gpu, &shader, &compiled, route, w, h, 0);
        complete(&gpu, &target);
        eprintln!(
            "RESIDENT_COLD {w}x{h} route={route:?} first_frame_ns={}",
            started.elapsed().as_nanos()
        );
    }
    eprintln!(
        "RESIDENT_COMPILE {w}x{h} checked_pipeline_ns={cold_ns} device_creation_excluded=true"
    );
    gate(&mut gpu, &target, &shader, &compiled, w, h);
    let warm = 16;
    let frames = 64;
    let mut samples = [Vec::new(), Vec::new(), Vec::new()];
    for frame in 0..(warm + frames) {
        // Rotate order to balance short-term variation. Same geometry and uniform in each cohort.
        for offset in 0..3 {
            let index = (frame + offset) % 3;
            let started = Instant::now();
            draw(
                &mut gpu,
                &shader,
                &compiled,
                Route::ALL[index],
                w,
                h,
                (frame % 128) as u32,
            );
            complete(&gpu, &target);
            if frame >= warm {
                samples[index].push(started.elapsed().as_nanos());
            }
        }
    }
    for (route, mut sample) in Route::ALL.into_iter().zip(samples) {
        let raw = sample
            .iter()
            .map(u128::to_string)
            .collect::<Vec<_>>()
            .join(",");
        sample.sort_unstable();
        eprintln!(
            "RESIDENT_TIME {w}x{h} route={route:?} warm={warm} frames={frames} p50_ns={} p95_ns={} samples_ns={raw}",
            sample[frames / 2],
            sample[(frames * 95 / 100).min(frames - 1)]
        );
    }
}
