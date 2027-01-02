//! A native demo of an **opt-in prepared text paint**: the host compiles one pipeline outside
//! the frame loop, keeps it in a value it owns, rebuilds it on purpose, and every frame either
//! paints from the prepared pipeline or falls back to the original shader.
//!
//! This is a demo, not a draw route. [`Canvas::draw_shader`] hands a widget `&dyn Shader`, and
//! [`Gpu::draw_text_shader`] is an inherent method on one backend, so a widget (`ShaderBox`
//! included) cannot reach a prepared pipeline without a new method on the public `Renderer`
//! trait. That trait is deliberately left alone here; the consumer below is the smallest thing a
//! native host writes instead.
//!
//! Two rules it keeps, and no others:
//! * the route is the proof, never a size, a time or a measured threshold: a frame is painted
//!   from the pipeline exactly when the prepared domain covers it;
//! * a frame the domain does not cover is not recompiled on the fly: it falls back, and the host
//!   rebuilds the pipeline when its own inputs change.
//!
//! Run (needs a native adapter; `--nocapture` prints the frame tally). No timing is taken
//! here, so the dev profile is enough; the release profile is for the timing benches only.
//!
//! ```sh
//! SUMIE_GPU_REQUIRED=1 cargo test -p sumie --features gpu \
//!     --test text_shader_prepared_demo -- --nocapture --test-threads 1
//! ```
//!
//! Without an adapter the tests print one line and pass; `SUMIE_GPU_REQUIRED=1` makes a
//! missing one fail instead, as `scripts/ci/gpu.nu` does.
//!
//! [`Canvas::draw_shader`]: fusuma_render::Renderer::draw_shader
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_render::{
    Color, Probe, Rect, Renderer, TextShader, Uniforms, shader_text::lowering::Domain,
};
use sumie::{
    Embedded, Frame32,
    gpu::{
        Gpu,
        text_shader::{TextShaderPaint, TextShaderRoute},
    },
};

const W: u32 = 96;
const H: u32 = 64;
/// The prepared shader: a diagonal ramp, a vertical ramp and a moving bar, and full alpha.
const SOURCE: &str = "x*255/w,y*255/h,(x+y+t)%64,255";
/// The box the demo paints, in the page's own coordinates.
const BOX: Rect = Rect::new(0, 0, 84, 48);
const RADIUS: u32 = 9;
/// The number the shader reads as `p0`; the demo's domain proves this one value.
const PARAM: i32 = 7;

/// The CPU twin: an RGBA8 picture in memory with room for layers, as a window draws on.
type Cpu = sumie::Rgba;

/// What a native host keeps beside its renderer: the original shader and the paint (drop it to
/// free the pipeline after queued work).
///
/// [`draw`](Self::draw) takes `&self`, so a frame cannot build a pipeline: the only two places
/// that do are [`compile`](Self::compile) and [`recompile`](Self::recompile), both called by the
/// host between frames. That is the whole of "compilation outside the frame loop".
struct PreparedText {
    shader: TextShader,
    paint: TextShaderPaint,
    /// Pipelines compiled so far; `compile` and `recompile` are the only places it moves.
    compiles: u32,
}

impl PreparedText {
    /// Compiles once, here, before any frame is drawn.
    fn compile(gpu: &Gpu, shader: TextShader, domain: Domain) -> Self {
        Self {
            shader,
            paint: TextShaderPaint::new(gpu, shader, domain),
            compiles: 1,
        }
    }

    /// The host's own inputs changed (a new domain or a new expression): rebuild on purpose.
    fn recompile(&mut self, gpu: &Gpu, shader: TextShader, domain: Domain) {
        self.shader = shader;
        self.paint = TextShaderPaint::new(gpu, shader, domain);
        self.compiles += 1;
    }

    /// Paints one box and says which route actually ran. `&self`: it cannot compile anything.
    fn draw(&self, gpu: &mut Gpu, rect: Rect, radius: u32, time_ms: u32) -> TextShaderRoute {
        gpu.draw_text_shader(rect, radius, &self.paint, at(time_ms))
            .unwrap()
    }

    /// The ordinary path, for a renderer that is not the one this paint was built for.
    fn draw_unprepared<R: Renderer>(&self, r: &mut R, rect: Rect, radius: u32, time_ms: u32)
    where
        R::Error: core::fmt::Debug,
    {
        r.draw_shader(rect, radius, &self.shader, at(time_ms))
            .unwrap();
    }
}

const fn at(time_ms: u32) -> Uniforms {
    Uniforms::at(time_ms).param(0, PARAM)
}

/// A domain covering every box from 1×1 up to `max_w` by `max_h`, times `0..=max_time`, and the
/// demo's one parameter value.
fn cover(max_w: u32, max_h: u32, max_time: i32) -> Domain {
    Domain::new([
        (0, (max_w - 1) as i32),
        (0, (max_h - 1) as i32),
        (1, max_w as i32),
        (1, max_h as i32),
        (0, max_time),
        (PARAM, PARAM),
        (0, 0),
        (0, 0),
        (0, 0),
    ])
    .unwrap()
}

fn gpu() -> Option<Gpu> {
    match Gpu::new(W, H) {
        Ok(gpu) => Some(gpu),
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{error}"),
        Err(error) => {
            eprintln!("no GPU adapter: {error}");
            None
        }
    }
}

fn shader() -> TextShader {
    TextShader::parse(SOURCE).unwrap()
}

fn empty_cpu() -> Cpu {
    Embedded::with_layers(
        Frame32::new(W as u16, H as u16, vec![0u32; (W * H) as usize]).unwrap(),
        vec![0u32; (W * H) as usize],
    )
}

/// One frame of the demo page, with a translucent card over the painted box in draw order. The
/// same code draws on the GPU and on the CPU twin, so a difference is the renderer's.
fn page<R: Renderer>(r: &mut R, paint: &mut dyn FnMut(&mut R))
where
    R::Error: core::fmt::Debug,
{
    r.clear(Color::rgb(18, 22, 30)).unwrap();
    r.fill_rect(Rect::new(2, 2, W - 4, H - 4), 8, Color::rgb(38, 44, 58))
        .unwrap();
    r.save().unwrap();
    r.translate(4, 3).unwrap();
    r.clip_rounded(Rect::new(1, 1, 86, 50), 9).unwrap();
    paint(r);
    r.restore().unwrap();
    r.fill_rect(Rect::new(8, 38, 34, 20), 4, Color::rgba(225, 70, 20, 160))
        .unwrap();
}

/// How far two pictures are apart, in whole levels of a channel: the largest, and the sum.
fn apart(a: &Gpu, b: &Cpu) -> (u8, u64) {
    let (mut most, mut sum) = (0u8, 0u64);
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            let a = a.pixel(x, y).unwrap();
            let b = b.pixel(x, y).unwrap();
            for (u, v) in [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)] {
                let d = u.abs_diff(v);
                most = most.max(d);
                sum += u64::from(d);
            }
        }
    }
    (most, sum)
}

/// The one measurement the plan allows from a demo: whole-level distance, not a time. A device
/// whose blend keeps a source of no whole level must match to the bit; the others are allowed
/// the mean the renderer's own tests allow.
fn assert_same(gpu: &Gpu, cpu: &Cpu, what: &str) -> (u8, u64) {
    let (most, sum) = apart(gpu, cpu);
    if gpu.blends_exactly() == Some(true) {
        assert_eq!(most, 0, "{what}: largest {most}, sum {sum}");
    } else {
        assert!(
            (sum as f64) / (f64::from(W) * f64::from(H) * 4.0) < 0.5,
            "{what}: largest {most}, sum {sum}"
        );
    }
    (most, sum)
}

#[test]
fn prepared_paint_compiles_once_and_paints_every_frame_without_a_readback() {
    let Some(mut gpu) = gpu() else { return };
    eprintln!("device: {:?}", gpu.device().adapter_info());
    let prepared = PreparedText::compile(&gpu, shader(), cover(84, 48, 127));
    assert!(
        prepared.paint.compiled(),
        "the demo's pipeline must compile"
    );

    // Sixty frames, all inside the prepared domain: every one is painted from the pipeline.
    let mut frames = (0u32, 0u32);
    for frame in 0..60u32 {
        let time = (frame * 2) % 128;
        let mut route = TextShaderRoute::Cpu;
        page(&mut gpu, &mut |r| {
            route = prepared.draw(r, BOX, RADIUS, time);
        });
        assert_eq!(route, TextShaderRoute::Gpu, "frame {frame} at {time} ms");
        match route {
            TextShaderRoute::Gpu => frames.0 += 1,
            TextShaderRoute::Cpu => frames.1 += 1,
        }
    }
    assert_eq!(frames, (60, 0));
    // Compilation happened outside the loop, where it was asked for, and only there.
    assert_eq!(prepared.compiles, 1);
    gpu.flush();
    assert_eq!(
        gpu.read_backs(),
        0,
        "a prepared frame must not read the target"
    );
    eprintln!(
        "{} frames, {} compiled, {} on the GPU, {} fell back, {} read-backs",
        frames.0 + frames.1,
        prepared.compiles,
        frames.0,
        frames.1,
        gpu.read_backs()
    );
}

#[test]
fn a_frame_the_domain_does_not_cover_falls_back_and_never_recompiles_itself() {
    let Some(mut gpu) = gpu() else { return };
    // Proved for times 0 to 127 only.
    let mut prepared = PreparedText::compile(&gpu, shader(), cover(84, 48, 127));
    for time in [0u32, 100, 127] {
        assert_eq!(
            prepared.draw(&mut gpu, BOX, RADIUS, time),
            TextShaderRoute::Gpu,
            "time {time} is proved"
        );
    }
    for time in [128u32, 400, u32::MAX] {
        assert_eq!(
            prepared.draw(&mut gpu, BOX, RADIUS, time),
            TextShaderRoute::Cpu,
            "time {time} is not proved, so it falls back"
        );
    }
    // Falling back is not a rebuild: the host still owns one pipeline.
    assert_eq!(prepared.compiles, 1);

    // The host's inputs changed, so the host rebuilds, once, and the old pipeline goes.
    prepared.recompile(&gpu, shader(), cover(84, 48, 400));
    assert_eq!(prepared.compiles, 2);
    for time in [0u32, 300, 400] {
        assert_eq!(
            prepared.draw(&mut gpu, BOX, RADIUS, time),
            TextShaderRoute::Gpu,
            "time {time} is proved by the rebuilt domain"
        );
    }
    // Past the new domain it falls back again, still with no rebuild.
    assert_eq!(
        prepared.draw(&mut gpu, BOX, RADIUS, 401),
        TextShaderRoute::Cpu
    );
    assert_eq!(prepared.compiles, 2);
    gpu.flush();
    assert_eq!(gpu.read_backs(), 0);
    // Six proved frames (three before the rebuild, three after) and four fallbacks.
    eprintln!(
        "ten frames, {} compiled, 6 on the GPU, 4 fell back",
        prepared.compiles
    );
}

#[test]
fn the_route_is_the_proof_and_not_a_size_threshold() {
    let Some(mut gpu) = gpu() else { return };
    let wide = PreparedText::compile(&gpu, shader(), cover(96, 64, 10));
    // Small and large both come from the pipeline: there is no pixel-count cutoff.
    for (w, h) in [(1, 1), (3, 2), (48, 32), (96, 64)] {
        assert_eq!(
            gpu.draw_text_shader(Rect::new(0, 0, w, h), 0, &wide.paint, at(5))
                .unwrap(),
            TextShaderRoute::Gpu,
            "{w}x{h} is inside the proof"
        );
    }
    // A box one pixel past the proof falls back whole, however few pixels are visible.
    let narrow = PreparedText::compile(&gpu, shader(), cover(96, 64, 10));
    assert_eq!(
        gpu.draw_text_shader(Rect::new(0, 0, 97, 1), 0, &narrow.paint, at(5))
            .unwrap(),
        TextShaderRoute::Cpu
    );
    // The same box, after the host widened the proof on purpose.
    let mut widened = narrow;
    widened.recompile(&gpu, shader(), cover(97, 64, 10));
    assert_eq!(
        gpu.draw_text_shader(Rect::new(0, 0, 97, 1), 0, &widened.paint, at(5))
            .unwrap(),
        TextShaderRoute::Gpu
    );
    gpu.flush();
    assert_eq!(gpu.read_backs(), 0);
}

#[test]
fn a_paint_belongs_to_the_renderer_that_compiled_it_and_falls_back_on_any_other() {
    let Some(mut owner) = gpu() else { return };
    let Some(mut other) = gpu() else { return };
    let prepared = PreparedText::compile(&owner, shader(), cover(84, 48, 127));
    // Neither draw reads the target back: the count is taken before any pixel is probed,
    // because probing is itself a read-back.
    let before = owner.read_backs();
    assert_eq!(
        prepared.draw(&mut owner, BOX, RADIUS, 9),
        TextShaderRoute::Gpu
    );
    assert_eq!(
        owner.read_backs(),
        before,
        "a prepared draw must not read back"
    );
    // The other renderer holds no such pipeline: the same paint falls back there.
    let before = other.read_backs();
    assert_eq!(
        prepared.draw(&mut other, BOX, RADIUS, 9),
        TextShaderRoute::Cpu
    );
    assert_eq!(
        other.read_backs(),
        before,
        "the fallback must not read back"
    );
    // The fallback drew the original shader, pixel for pixel, on the other renderer only.
    page(&mut other, &mut |r| {
        prepared.draw_unprepared(r, BOX, RADIUS, 9)
    });
    let mut cpu = empty_cpu();
    page(&mut cpu, &mut |r| {
        prepared.draw_unprepared(r, BOX, RADIUS, 9)
    });
    owner.flush();
    other.flush();
    assert_eq!((owner.read_backs(), other.read_backs()), (0, 0));
    let _ = assert_same(&other, &cpu, "the fallback on a foreign renderer");
}

#[test]
fn prepared_and_fallback_frames_are_the_cpu_picture() {
    let Some(mut gpu) = gpu() else { return };
    let prepared = PreparedText::compile(&gpu, shader(), cover(84, 48, 127));
    // One frame from the pipeline, one from the fallback, both on the same page.
    for time in [60u32, 900] {
        let before = gpu.read_backs();
        let mut route = TextShaderRoute::Cpu;
        page(&mut gpu, &mut |r| {
            route = prepared.draw(r, BOX, RADIUS, time);
        });
        assert_eq!(
            gpu.read_backs(),
            before,
            "time {time}: a frame must not read back"
        );
        let mut cpu = empty_cpu();
        page(&mut cpu, &mut |r| {
            prepared.draw_unprepared(r, BOX, RADIUS, time)
        });
        let expected = if time <= 127 {
            TextShaderRoute::Gpu
        } else {
            TextShaderRoute::Cpu
        };
        assert_eq!(route, expected, "route at time {time}");
        let (most, sum) = assert_same(&gpu, &cpu, &format!("time {time}"));
        eprintln!("frame {time} ms: {route:?}, largest {most}, sum {sum}");
    }
    assert_eq!(prepared.compiles, 1);
    gpu.flush();
}
