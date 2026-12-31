//! Explicit compute adapter control; not production renderer routing.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use fusuma_render::{
    Shader, ShaderCx, TextShader,
    shader_text::lowering::{Domain, Program},
};
use sumie::gpu::{Gpu, text_shader::TextShaderCompute, wgpu};

#[test]
fn checked_adapter_dispatches_clipped_local_coordinates_and_declines_bad_frames() {
    let gpu = match Gpu::new(1, 1) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU required: {error}")
        }
        Err(error) => {
            eprintln!("no GPU adapter: {error}");
            return;
        }
    };
    let shader = TextShader::parse("x+p0,y+1,x+y,255").expect("shader");
    let domain = Domain::new([
        (0, 7),
        (0, 5),
        (8, 8),
        (6, 6),
        (0, 10),
        (0, 4),
        (0, 0),
        (0, 0),
        (0, 0),
    ])
    .expect("domain");
    let program = Program::new(shader, domain).expect("proven expression");
    let device = gpu.device();
    eprintln!("adapter: {:?}", device.adapter_info());
    let adapter = TextShaderCompute::new(device, program).expect("WGSL compiles");
    let frame = ShaderCx {
        w: 8,
        h: 6,
        time_ms: 3,
        params: [3, 0, 0, 0],
    };
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("checked text adapter"),
    });
    let outside = ShaderCx {
        params: [5, 0, 0, 0],
        ..frame
    };
    assert!(
        adapter
            .encode(device, &mut encoder, &outside, [2, 1], [4, 3])
            .is_none()
    );
    assert!(
        adapter
            .encode(device, &mut encoder, &frame, [7, 0], [2, 1])
            .is_none()
    );
    assert!(
        adapter
            .encode(device, &mut encoder, &frame, [0, 0], [0, 1])
            .is_none()
    );
    let output = adapter
        .encode(device, &mut encoder, &frame, [2, 1], [4, 3])
        .expect("valid dispatch");
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("checked text adapter readback"),
        size: 48,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    encoder.copy_buffer_to_buffer(&output, 0, &read, 0, 48);
    gpu.queue().submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    read.slice(..)
        .map_async(wgpu::MapMode::Read, move |r| tx.send(r).expect("receiver"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("completion");
    rx.recv().expect("callback").expect("map");
    let bytes = read.slice(..).get_mapped_range().expect("bytes");
    let (words, rest) = bytes.as_chunks::<4>();
    assert!(rest.is_empty());
    for (index, word) in words.iter().enumerate() {
        let x = 2 + (index % 4) as u32;
        let y = 1 + (index / 4) as u32;
        let c = shader.shade(x, y, &frame);
        let expected =
            u32::from(c.a) << 24 | u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b);
        assert_eq!(u32::from_le_bytes(*word), expected, "local {x},{y}");
    }
    drop(bytes);
    read.unmap();
}
