//! The opt-in `sin` lowering, held to the CPU through the checked native compute adapter.
//!
//! This is a test-only execution of the checked source emitter, not a renderer route.
//! `Program::new` still keeps `sin` on the CPU; `Program::with_extras(.., &[Extra::Sine])`
//! lowers the CPU's 256-step parabola. The fixtures below check the default constructor
//! first, then run the lowered program on the adapter and compare every output channel
//! with `TextShader::shade` exactly: no blending, no texture presentation, one backend.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use fusuma_render::{
    Shader, ShaderCx, TextShader, Uniforms,
    shader_text::lowering::{Domain, Extra, Ineligible, Program},
};
use sumie::gpu::{
    Gpu,
    text_shader::{
        TextShaderCompute,
        composite::{CompositeRect, CompositeSource},
    },
};

/// A box wide enough that `x` sweeps every residue of 256 through `x * 839` and `x * 97`.
const W: u32 = 256;
const H: u32 = 4;

/// Four channels whose `sin` arguments cover both signs, many whole turns, `t`, and the
/// raw 0..=255 output that a one-step error of the parabola shows up in.
fn sweep_shader() -> TextShader {
    TextShader::parse("sin(x*839 + p0)/2+50, sin(p0 - x)/2+128, sin(x*97 + t), 255")
        .expect("shader")
}

fn sweep_domain() -> Domain {
    Domain::new([
        (0, W as i32 - 1),
        (0, H as i32 - 1),
        (W as i32, W as i32),
        (H as i32, H as i32),
        (0, 1000),
        (-800_000, 800_000),
        (0, 0),
        (0, 0),
        (0, 0),
    ])
    .expect("domain")
}

/// The frames the sweep is run with: `p0` either side of zero and far from it, three times.
fn sweep_frames() -> Vec<ShaderCx> {
    let mut frames = Vec::new();
    for p0 in [-800_000, -12_345, -257, -1, 0, 1, 257, 12_345, 800_000] {
        for time in [0, 7, 1000] {
            frames.push(ShaderCx::new(W, H, &Uniforms::at(time).param(0, p0)));
        }
    }
    frames
}

/// `sin` arguments at and around the `i32` extremes, where the CPU still reduces exactly.
fn extremes_shader() -> TextShader {
    TextShader::parse("sin(p0)/2+128, sin(p0)/2+50, sin(p1)/2+128, 255").expect("shader")
}

fn extremes_domain() -> Domain {
    Domain::new([
        (0, 0),
        (0, 0),
        (1, 1),
        (1, 1),
        (0, 0),
        (i32::MIN, i32::MAX),
        (i32::MIN, i32::MAX),
        (0, 0),
        (0, 0),
    ])
    .expect("domain")
}

fn extremes_frames() -> Vec<ShaderCx> {
    let values = [
        i32::MIN,
        i32::MIN + 1,
        i32::MIN + 255,
        -257,
        -256,
        -64,
        -1,
        0,
        1,
        63,
        64,
        127,
        128,
        129,
        191,
        192,
        193,
        255,
        256,
        320,
        i32::MAX - 255,
        i32::MAX - 1,
        i32::MAX,
    ];
    values
        .chunks(2)
        .map(|pair| {
            let second = pair.get(1).copied().unwrap_or(pair[0]);
            ShaderCx::new(1, 1, &Uniforms::at(0).param(0, pair[0]).param(1, second))
        })
        .collect()
}

fn gpu() -> Option<Gpu> {
    match Gpu::new(1, 1) {
        Ok(gpu) => Some(gpu),
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU adapter required: {error}")
        }
        Err(error) => {
            eprintln!("no GPU adapter, skipped: {error}");
            None
        }
    }
}

/// Reads the whole `frame` box back from the adapter and compares every pixel with the CPU.
fn assert_box_parity(gpu: &Gpu, shader: &TextShader, program: Program, frame: ShaderCx) {
    let adapter =
        TextShaderCompute::new(gpu.device(), program).expect("the lowered source must compile");
    let [w, h] = [frame.w, frame.h];
    let rect = CompositeRect {
        local: [0, 0],
        destination: [0, 0],
        size: [w, h],
    };
    let readback = adapter.readback(gpu.device(), gpu.queue(), &frame, [0, 0], [w, h]);
    assert!(
        readback.is_some(),
        "the whole box is inside the proved domain: {frame:?}"
    );
    let pixels = usize::try_from(w).expect("small") * usize::try_from(h).expect("small");
    let word = |x: u32, y: u32| {
        let c = shader.shade(x, y, &frame);
        u32::from(c.a) << 24 | u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
    };
    let mut computed = vec![0xff00_0000u32; pixels];
    let route =
        adapter.composite_rgba8(&mut computed, [w, h], &frame, rect, readback.as_ref(), word);
    assert_eq!(
        route,
        Some(CompositeSource::Compute),
        "the adapter must consume its own readback"
    );
    // The same box through the adapter's CPU fallback, so the two differ only by where
    // the pixels came from.
    let mut fallback = vec![0xff00_0000u32; pixels];
    let route = adapter.composite_rgba8(&mut fallback, [w, h], &frame, rect, None, word);
    assert_eq!(route, Some(CompositeSource::CpuFallback));
    for (index, (&computed, &fallback)) in computed.iter().zip(&fallback).enumerate() {
        let index = u32::try_from(index).expect("small");
        let (x, y) = (index % w, index / w);
        let c = shader.shade(x, y, &frame);
        let expected = 0xff00_0000 | u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b);
        assert_eq!(computed, expected, "{frame:?} x={x} y={y}");
        assert_eq!(computed, fallback, "{frame:?} x={x} y={y}");
    }
}

#[test]
fn sine_is_opt_in_so_no_existing_program_gains_a_route() {
    for (shader, domain) in [
        (sweep_shader(), sweep_domain()),
        (extremes_shader(), extremes_domain()),
    ] {
        assert!(
            shader.wgsl().is_none(),
            "the CPU shader stays the runtime route"
        );
        assert_eq!(
            Program::new(shader, domain).unwrap_err(),
            Ineligible::Unsupported,
            "the default constructor keeps sin on the CPU"
        );
        assert!(
            Program::with_extras(shader, domain, &[Extra::Sine]).is_ok(),
            "the extra lowers it"
        );
    }
    let program =
        Program::with_extras(sweep_shader(), sweep_domain(), &[Extra::Sine]).expect("eligible");
    assert!(program.contains_frame(&ShaderCx::new(W, H, &Uniforms::at(0))));
    assert!(!program.contains_frame(&ShaderCx::new(W, H, &Uniforms::at(0).param(0, 800_001))));
    assert!(!program.contains_frame(&ShaderCx::new(W, H, &Uniforms::at(1001))));
    // `sin` needs no bound of its own, so both `i32` extremes qualify inside one frame.
    let extremes = Program::with_extras(extremes_shader(), extremes_domain(), &[Extra::Sine])
        .expect("eligible");
    assert!(extremes.contains_frame(&ShaderCx::new(
        1,
        1,
        &Uniforms::at(0).param(0, i32::MIN).param(1, i32::MAX)
    )));
}

#[test]
fn sine_sweep_of_every_residue_matches_the_cpu_exactly() {
    let Some(gpu) = gpu() else { return };
    eprintln!("device: {:?}", gpu.device().adapter_info());
    let shader = sweep_shader();
    let program = Program::with_extras(shader, sweep_domain(), &[Extra::Sine]).expect("eligible");
    for frame in sweep_frames() {
        assert_box_parity(&gpu, &shader, program, frame);
    }
}

#[test]
fn sine_at_the_i32_extremes_matches_the_cpu_and_out_of_domain_frames_decline() {
    let Some(gpu) = gpu() else { return };
    eprintln!("device: {:?}", gpu.device().adapter_info());
    let shader = extremes_shader();
    let program =
        Program::with_extras(shader, extremes_domain(), &[Extra::Sine]).expect("eligible");
    for frame in extremes_frames() {
        assert_box_parity(&gpu, &shader, program, frame);
    }
    // A frame outside the proved domain must decline before any dispatch: the caller's
    // fallback is the CPU shader, and nothing is read back.
    let narrow = Program::with_extras(shader, extremes_domain(), &[Extra::Sine]).expect("eligible");
    let adapter = TextShaderCompute::new(gpu.device(), narrow).expect("compiled");
    let outside = ShaderCx {
        w: 2,
        h: 1,
        time_ms: 0,
        params: [0; 4],
    };
    assert!(
        adapter
            .readback(gpu.device(), gpu.queue(), &outside, [0, 0], [2, 1])
            .is_none()
    );
}
