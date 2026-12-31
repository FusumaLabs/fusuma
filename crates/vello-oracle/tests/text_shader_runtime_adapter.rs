//! Explicit compute adapter control; not production renderer routing.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use fusuma_render::{
    Color, Probe, Rect, Renderer, Shader, ShaderCx, TextShader, Uniforms,
    shader_text::lowering::{Domain, Program},
};
use sumie::{
    Embedded, Frame32,
    gpu::{
        Gpu,
        text_shader::{
            TextShaderCompute,
            composite::{CompositeRect, CompositeSource, composite_rgba8},
        },
        wgpu,
    },
};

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
    let shader = TextShader::parse("x+p0,y+1,x+y,127").expect("shader");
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
    let rect = CompositeRect {
        local: [2, 1],
        destination: [3, 2],
        size: [4, 3],
    };
    for (cx, mapped, expected_route) in [
        (frame, Some(&bytes[..]), CompositeSource::Compute),
        (outside, None, CompositeSource::CpuFallback),
    ] {
        let mut composed = [0xff20_4060; 70];
        let result = composite_rgba8(
            &mut composed,
            [10, 7],
            [cx.w, cx.h],
            rect,
            mapped,
            |x, y| {
                let c = shader.shade(x, y, &cx);
                u32::from(c.a) << 24 | u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
            },
        );
        assert_eq!(result, Some(expected_route));
        let mut reference = Embedded::new(Frame32::new(10, 7, [0u32; 70]).unwrap());
        reference.clear(Color::rgb(32, 64, 96)).unwrap();
        reference.save().unwrap();
        reference.clip(Rect::new(3, 2, 4, 3)).unwrap();
        let uniforms = Uniforms::at(cx.time_ms).param(0, cx.params[0]);
        reference
            .draw_shader(Rect::new(1, 1, cx.w, cx.h), 0, &shader, uniforms)
            .unwrap();
        for (index, word) in composed.iter().enumerate() {
            let actual = Color::rgb((word >> 16) as u8, (word >> 8) as u8, *word as u8);
            assert_eq!(
                Some(actual),
                reference.pixel((index % 10) as i32, (index / 10) as i32),
                "{expected_route:?} pixel {index}"
            );
        }
        reference.restore().unwrap();
    }
    drop(bytes);
    read.unmap();
}
