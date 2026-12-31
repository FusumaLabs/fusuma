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
            composite::{CompositeRect, CompositeSource},
        },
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
    let outside = ShaderCx {
        params: [5, 0, 0, 0],
        ..frame
    };
    for (cx, origin, size) in [
        (outside, [2, 1], [4, 3]),
        (frame, [7, 0], [2, 1]),
        (frame, [0, 0], [0, 1]),
    ] {
        assert!(
            adapter
                .readback(device, gpu.queue(), &cx, origin, size)
                .is_none()
        );
    }
    let readback = adapter
        .readback(device, gpu.queue(), &frame, [2, 1], [4, 3])
        .expect("valid dispatch and readback");
    let other_adapter = TextShaderCompute::new(device, program).expect("second WGSL pipeline");
    let rect = CompositeRect {
        local: [2, 1],
        destination: [3, 2],
        size: [4, 3],
    };
    for (cx, mapped, expected_route) in [
        (frame, Some(&readback), CompositeSource::Compute),
        (outside, None, CompositeSource::CpuFallback),
    ] {
        let mut composed = [0xff20_4060; 70];
        let result = adapter.composite_rgba8(&mut composed, [10, 7], &cx, rect, mapped, |x, y| {
            let c = shader.shade(x, y, &cx);
            u32::from(c.a) << 24 | u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
        });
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
    let shifted = CompositeRect {
        local: [1, 1],
        ..rect
    };
    let shrunk = CompositeRect {
        size: [3, 3],
        ..rect
    };
    let mut guarded = [0xff20_4060; 70];
    for (owner, cx, region) in [
        (&other_adapter, frame, rect),
        (&adapter, outside, rect),
        (
            &adapter,
            ShaderCx {
                time_ms: 4,
                ..frame
            },
            rect,
        ),
        (&adapter, frame, shifted),
        (&adapter, frame, shrunk),
    ] {
        assert_eq!(
            owner.composite_rgba8(
                &mut guarded,
                [10, 7],
                &cx,
                region,
                Some(&readback),
                |_, _| { panic!("mismatch invoked fallback") }
            ),
            None,
        );
        assert_eq!(guarded, [0xff20_4060; 70]);
    }
}
