//! Division and remainder through the explicit checked native GPU adapter.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use fusuma_render::{
    Shader, ShaderCx, TextShader,
    shader_text::lowering::{Domain, Program},
};
use sumie::gpu::{
    Gpu,
    text_shader::{
        TextShaderCompute,
        composite::{CompositeRect, CompositeSource},
    },
};

#[test]
fn division_ramp_runs_on_gpu_and_out_of_domain_frames_fall_back() {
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
    let shader = TextShader::parse("x*255/w,y*255/h,t%127").expect("shader");
    let domain = Domain::new([
        (0, 7),
        (0, 7),
        (8, 8),
        (8, 8),
        (0, 1000),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
    ])
    .expect("domain");
    let program = Program::new(shader, domain).expect("nonzero dimensions");
    let adapter = TextShaderCompute::new(gpu.device(), program).expect("WGSL compiles");
    let rect = CompositeRect {
        local: [0, 0],
        destination: [0, 0],
        size: [8, 8],
    };
    for (width, expected) in [
        (8, CompositeSource::Compute),
        (9, CompositeSource::CpuFallback),
    ] {
        let cx = ShaderCx {
            w: width,
            h: 8,
            time_ms: 129,
            params: [0; 4],
        };
        let readback = adapter.readback(gpu.device(), gpu.queue(), &cx, [0, 0], [8, 8]);
        assert_eq!(readback.is_some(), width == 8);
        let mut pixels = [0xff00_0000; 64];
        let route =
            adapter.composite_rgba8(&mut pixels, [8, 8], &cx, rect, readback.as_ref(), |x, y| {
                let c = shader.shade(x, y, &cx);
                u32::from(c.a) << 24 | u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
            });
        assert_eq!(route, Some(expected));
        for (index, &pixel) in pixels.iter().enumerate() {
            let c = shader.shade((index % 8) as u32, (index / 8) as u32, &cx);
            let expected =
                0xff00_0000 | u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b);
            assert_eq!(pixel, expected, "width={width} index={index}");
        }
    }
}
