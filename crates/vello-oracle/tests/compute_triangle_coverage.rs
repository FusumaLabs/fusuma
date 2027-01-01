//! Test-only compute coverage for integer, axis-aligned 45-degree right triangles.
//!
//! This is not Sumie's general path rasterizer or a production route. It returns
//! one u32 coverage value per pixel, before blending, for a bounded fixture.
#![cfg(feature = "gpu")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use fusuma_render::{Color, PathCmd, Point, Probe, Rect, Renderer};
use sumie::gpu::{Gpu, wgpu};

const W: u32 = 64;
const H: u32 = 48;
const PIXELS: usize = (W * H) as usize;

// The box, input and dispatch limits are deliberately far below i32 and device
// limits. Supporting arbitrary coordinates or any other slope requires a new
// overflow proof and cannot silently use this specialization.
#[derive(Clone, Copy, Debug)]
struct Triangle {
    x: i32,
    y: i32,
    leg: i32,
    clip: [i32; 4], // left, top, right, bottom; exclusive
}

impl Triangle {
    fn checked(x: i32, y: i32, leg: i32, clip: [i32; 4]) -> Option<Self> {
        if !(-128..=128).contains(&x)
            || !(-128..=128).contains(&y)
            || !(0..=128).contains(&leg)
            || clip.iter().any(|v| !(-128..=128).contains(v))
            || clip[0] > clip[2]
            || clip[1] > clip[3]
        {
            return None;
        }
        Some(Self { x, y, leg, clip })
    }

    fn words(self) -> [i32; 8] {
        [
            self.x,
            self.y,
            self.leg,
            0,
            self.clip[0],
            self.clip[1],
            self.clip[2],
            self.clip[3],
        ]
    }
}

const SHADER: &str = r#"
@group(0) @binding(0) var<storage, read_write> output: array<u32>;
@group(0) @binding(1) var<storage, read> input: array<i32>;
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= 64u || id.y >= 48u { return; }
    let base = id.z * 8u;
    let x = i32(id.x); let y = i32(id.y);
    let dx = x - input[base]; let dy = y - input[base + 1u];
    let n = input[base + 2u];
    var a = 0u;
    if x >= input[base+4u] && y >= input[base+5u] && x < input[base+6u] && y < input[base+7u] && dx >= 0 && dy >= 0 {
        let d = dx + dy;
        if d < n - 1 { a = 255u; }
        else if d == n - 1 { a = 128u; }
    }
    output[id.z * 3072u + id.y * 64u + id.x] = a;
}
"#;

fn cpu(triangle: Triangle) -> Vec<u32> {
    let mut r = sumie::new(W, H).unwrap();
    r.clear(Color::BLACK).unwrap();
    let [l, t, right, bottom] = triangle.clip;
    r.clip(Rect::new(l, t, (right - l) as u32, (bottom - t) as u32))
        .unwrap();
    let Triangle { x, y, leg, .. } = triangle;
    let path = [
        PathCmd::MoveTo(Point::new(x, y)),
        PathCmd::LineTo(Point::new(x + leg, y)),
        PathCmd::LineTo(Point::new(x, y + leg)),
        PathCmd::Close,
    ];
    r.fill_path(&path, Color::WHITE).unwrap();
    (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .map(|(x, y)| u32::from(r.pixel(x as i32, y as i32).unwrap().r))
        .collect()
}

#[test]
fn triangle_preflight_rejects_unproven_coordinates_and_inverted_clips() {
    let clip = [0, 0, W as i32, H as i32];
    assert!(Triangle::checked(0, 0, 0, clip).is_some());
    assert!(Triangle::checked(i32::MIN, 0, 1, clip).is_none());
    assert!(Triangle::checked(0, i32::MAX, 1, clip).is_none());
    assert!(Triangle::checked(0, 0, -1, clip).is_none());
    assert!(Triangle::checked(0, 0, 129, clip).is_none());
    assert!(Triangle::checked(0, 0, 1, [1, 0, 0, 1]).is_none());
    assert!(Triangle::checked(0, 0, 1, [0, 0, i32::MAX, 1]).is_none());
    let pixels = cpu(Triangle::checked(2, 3, 4, clip).unwrap());
    assert_eq!(pixels[3 * W as usize + 2], 255, "interior");
    assert_eq!(pixels[3 * W as usize + 5], 128, "half pixel");
    assert_eq!(pixels[3 * W as usize + 6], 0, "exterior");
}

#[test]
fn compute_triangle_coverage_matches_sumie_cpu_for_dynamic_clipped_cases() {
    let gpu = match Gpu::new(W, H) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU required: {error}")
        }
        Err(error) => {
            eprintln!("no GPU adapter: {error}");
            return;
        }
    };
    eprintln!(
        "compute triangle adapter: {:?}",
        gpu.device().adapter_info()
    );
    let mut triangles = vec![
        Triangle::checked(0, 0, 0, [0, 0, 64, 48]).unwrap(),
        Triangle::checked(-20, -8, 45, [0, 0, 64, 48]).unwrap(),
        Triangle::checked(3, 5, 27, [7, 9, 19, 21]).unwrap(),
        Triangle::checked(1, 1, 1, [0, 0, 64, 48]).unwrap(),
        Triangle::checked(2, 2, 40, [9, 9, 9, 9]).unwrap(),
    ];
    for i in 0..64 {
        triangles.push(
            Triangle::checked(
                i % 41 - 20,
                i % 23 - 10,
                i * 7 % 80,
                [i % 7 - 3, i % 9 - 4, 50, 42],
            )
            .unwrap(),
        );
    }
    let input_words: Vec<i32> = triangles.iter().flat_map(|t| t.words()).collect();
    let input_bytes: Vec<u8> = input_words.iter().flat_map(|n| n.to_le_bytes()).collect();
    let size = (triangles.len() * PIXELS * 4) as u64;
    let device = gpu.device();
    let input = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("triangle input"),
        size: input_bytes.len() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: true,
    });
    input
        .slice(..)
        .get_mapped_range_mut()
        .unwrap()
        .copy_from_slice(&input_bytes);
    input.unmap();
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("triangle coverage"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("triangle readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("triangle compute"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("triangle compute"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("triangle buffers"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: output.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: input.as_entire_binding(),
            },
        ],
    });
    // Reuse the same buffers and pipeline across changing frames. Rotating
    // fixtures ensures the same output slot must overwrite prior coverage.
    for frame in 0..3 {
        if frame > 0 {
            triangles.rotate_left(17);
            let changed: Vec<u8> = triangles
                .iter()
                .flat_map(|t| t.words())
                .flat_map(i32::to_le_bytes)
                .collect();
            gpu.queue().write_buffer(&input, 0, &changed);
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("triangle dispatch"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("triangle compute"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(W.div_ceil(8), H.div_ceil(8), triangles.len() as u32);
        }
        encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
        gpu.queue().submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let bytes = readback.slice(..).get_mapped_range().unwrap();
        let words: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect();
        for (i, &triangle) in triangles.iter().enumerate() {
            assert_eq!(
                &words[i * PIXELS..(i + 1) * PIXELS],
                cpu(triangle),
                "triangle {i}: {triangle:?}"
            );
        }
        drop(bytes);
        readback.unmap();
    }
}
