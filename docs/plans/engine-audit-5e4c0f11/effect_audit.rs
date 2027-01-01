//! Reuses geometry, presentation and readback helpers from dynamic_vector_bench.rs.
#![cfg(feature = "gpu")]
#![allow(clippy::unwrap_used, dead_code)]
use fusuma::render::{Color, PathCmd, Point, Probe, Rect, Renderer};
use std::time::Instant;
use sumie::{Embedded, Frame32};

const BIG: bool = option_env!("AUDIT_LARGE").is_some();
const W: u32 = if BIG { 1024 } else { 320 };
const H: u32 = if BIG { 600 } else { 192 };
const PHASES: usize = 32;
const WARM: usize = PHASES;
// Five vertices with three phase bits each encode 32,768 different paths.
const MAX_SCENES: usize = 1 << 15;
type Cpu = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Stable,
    Cycle,
    Stream,
}

#[derive(Clone, Copy, Debug)]
struct Case {
    large: bool,
    motion: Motion,
}
impl Case {
    fn name(self) -> &'static str {
        match (self.large, self.motion) {
            (false, Motion::Stable) => "tiny-stable",
            (false, Motion::Cycle) => "tiny-cycle",
            (false, Motion::Stream) => "tiny-stream",
            (true, Motion::Stable) => "large-stable",
            (true, Motion::Cycle) => "large-cycle",
            (true, Motion::Stream) => "large-stream",
        }
    }
}
const CASES: [Case; 6] = [
    Case {
        large: false,
        motion: Motion::Stable,
    },
    Case {
        large: false,
        motion: Motion::Cycle,
    },
    Case {
        large: false,
        motion: Motion::Stream,
    },
    Case {
        large: true,
        motion: Motion::Stable,
    },
    Case {
        large: true,
        motion: Motion::Cycle,
    },
    Case {
        large: true,
        motion: Motion::Stream,
    },
];

// A deterministic non-self-intersecting sawtooth band, with every phase sharing
// endpoints and command count. Integer coordinates deliberately avoid stroke/join ambiguity.
fn paths(case: Case, frame: usize) -> Vec<Vec<PathCmd>> {
    let phase = match case.motion {
        Motion::Stable => 0,
        Motion::Cycle => frame % PHASES,
        Motion::Stream => {
            assert!(frame < MAX_SCENES);
            frame
        }
    };
    let (columns, rows, width, height, segments) = if case.large {
        (2, 2, 140, 70, 32)
    } else {
        (8, 4, 30, 30, 4)
    };
    let mut result = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            let x = 5 + column * (width + 8);
            let y = 5 + row * (height + 8);
            let mut path = vec![PathCmd::MoveTo(Point::new(x, y + height))];
            for i in 0..=segments {
                let xx = x + width * i / segments;
                let yy = y
                    + 3
                    + ((i as usize * 7 + column as usize) % 9) as i32
                    + ((phase >> (3 * (i as usize % 5))) & 7) as i32;
                path.push(PathCmd::LineTo(Point::new(xx, yy)));
            }
            path.push(PathCmd::LineTo(Point::new(x + width, y + height)));
            path.push(PathCmd::Close);
            result.push(path);
        }
    }
    result
}

fn draw<R: Renderer>(r: &mut R, scene: &[Vec<PathCmd>])
where
    R::Error: core::fmt::Debug,
{
    r.clear(Color::rgb(20, 32, 54)).unwrap();
    for i in 0..8 {
        r.fill_rect(
            Rect::new(5 + i * 39, 165, 31, 16),
            0,
            Color::rgb(75, 96, 123),
        )
        .unwrap();
    }
    for (i, path) in scene.iter().enumerate() {
        let color = if i % 2 == 0 {
            Color::rgb(202, 91, 47)
        } else {
            Color::rgb(48, 166, 189)
        };
        r.fill_path(path, color).unwrap();
    }
}
fn cpu() -> Cpu {
    let n = (W * H) as usize;
    Embedded::with_layers(
        Frame32::new(W as u16, H as u16, vec![0; n]).unwrap(),
        vec![0; n * 2],
    )
}

#[cfg(feature = "gpu")]
fn shown(
    device: &sumie::gpu::wgpu::Device,
    format: sumie::gpu::wgpu::TextureFormat,
) -> sumie::gpu::wgpu::Texture {
    use sumie::gpu::wgpu;
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("dynamic-vector present"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

#[cfg(feature = "gpu")]
fn wait_for(device: &sumie::gpu::wgpu::Device, index: sumie::gpu::wgpu::SubmissionIndex) {
    use sumie::gpu::wgpu;
    assert!(
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None
            })
            .unwrap()
            .wait_finished()
    );
}

#[cfg(feature = "gpu")]
fn present_sumie(
    r: &sumie::gpu::Gpu,
    target: &sumie::gpu::wgpu::Texture,
) -> sumie::gpu::wgpu::SubmissionIndex {
    use sumie::gpu::wgpu;
    let source = r.texture(); // flush all renderer work before enqueuing the copy
    let mut encoder = r
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("dynamic-vector present"),
        });
    encoder.copy_texture_to_texture(
        source.as_image_copy(),
        target.as_image_copy(),
        source.size(),
    );
    r.queue().submit([encoder.finish()])
}

// Read the actual destination of the checked presentation, not an independently redrawn source.
// This fixture has opaque backgrounds, so premultiplied and straight RGB agree.
#[cfg(feature = "gpu")]
fn presented_image(
    device: &sumie::gpu::wgpu::Device,
    queue: &sumie::gpu::wgpu::Queue,
    texture: &sumie::gpu::wgpu::Texture,
) -> Vec<Color> {
    use sumie::gpu::wgpu;
    let row = W * 4;
    assert_eq!(row % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT, 0);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("dynamic-vector parity readback"),
        size: u64::from(row * H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("dynamic-vector parity readback"),
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    let index = queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            tx.send(result).unwrap();
        });
    wait_for(device, index);
    rx.recv().unwrap().unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let bgra = match texture.format() {
        wgpu::TextureFormat::Bgra8Unorm => true,
        wgpu::TextureFormat::Rgba8Unorm => false,
        format => panic!("unsupported target format {format:?}"),
    };
    let pixels = mapped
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
    pixels
}

use fusuma_render::{Filter, Shader, ShaderCx, Shadow, Shape, TextShader, Uniforms, Wgsl};
use vello::{
    kurbo::{Affine, BezPath, Rect as VR},
    peniko::{Color as VC, Fill},
};
struct Ramp(bool);
impl Shader for Ramp {
    fn shade(&self, x: u32, y: u32, c: &ShaderCx) -> Color {
        Color::rgb(
            (x * 255 / c.w) as u8,
            (y * 255 / c.h) as u8,
            (c.time_ms % 256) as u8,
        )
    }
    fn wgsl(&self) -> Option<Wgsl> {
        self.0.then_some(Wgsl{function:"ramp",module:"fn ramp(x:u32,y:u32,c:ShaderCx)->vec4<u32>{return vec4<u32>(x*255u/c.w,y*255u/c.h,c.time_ms%256u,255u);}"})
    }
}
fn effect<R: Renderer>(r: &mut R, name: &str, t: u32, shader: &TextShader)
where
    R::Error: std::fmt::Debug,
{
    let full = Rect::new(0, 0, W, H);
    r.clear(Color::rgb(255, 255, 255)).unwrap();
    let n = if name.ends_with("12") { 12 } else { 1 };
    for k in 0..n {
        let b = if n == 1 {
            Rect::new(48, 44, 224, 104)
        } else {
            Rect::new(12 + 79 * (k % 4), 12 + 61 * (k / 4), 58, 38)
        };
        let s = Shadow::drop(if name == "soft32" { 32 } else { 12 }, 0, 160);
        let asym = Shape::Rounded([1, 8, 14, 4]);
        match name {
            "base" => {}
            "soft" | "soft12" | "soft32" => r.draw_shadow(b, 10, s).unwrap(),
            "asym12" => r
                .draw_elevation(b, asym, s, Shadow::drop(0, 0, 0), true)
                .unwrap(),
            "inner12" => r.draw_inner_shadow(b, asym, s).unwrap(),
            "pair12" => r
                .draw_elevation(b, asym, s, Shadow::drop(6, 2, 80), true)
                .unwrap(),
            "group" | "tight" => {
                assert!(
                    r.push_filter_layer(
                        if name == "tight" {
                            Rect::new(28, 24, 264, 144)
                        } else {
                            full
                        },
                        Filter::DropShadow {
                            sigma: 5,
                            offset: (0, 3),
                            color: s.color
                        }
                    )
                    .unwrap()
                );
                r.fill_rect(b, 10, Color::rgb(22, 80, 140)).unwrap();
                r.pop_layer().unwrap()
            }
            "glass" => {
                r.fill_rect(Rect::new(60, 0, 100, H), 0, Color::rgb(22, 80, 140))
                    .unwrap();
                assert!(r.blur_backdrop(b, 10, 12).unwrap());
            }
            "rust" | "wgsl" | "text" | "wgsl12" => {
                let ramp = Ramp(name.starts_with("wgsl"));
                let src: &dyn Shader = if name == "text" { shader } else { &ramp };
                r.draw_shader(if n == 1 { full } else { b }, 0, src, Uniforms::at(t))
                    .unwrap()
            }
            _ => unreachable!(),
        }
    }
}
fn report(name: &str, engine: &str, mut a: Vec<u128>) {
    a.sort_unstable();
    let q = |p: usize| a[(a.len() * p).div_ceil(100) - 1];
    println!(
        "TIME {name} {engine} {} {} {} {}",
        a.len(),
        q(50),
        q(95),
        q(99)
    );
}
fn diff(name: &str, a: &[Color], b: &[Color]) {
    let mut all = 0u64;
    let mut mx = 0;
    let mut off = 0;
    let mut active = 0;
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        let d = [
            x.r.abs_diff(y.r),
            x.g.abs_diff(y.g),
            x.b.abs_diff(y.b),
            x.a.abs_diff(y.a),
        ]
        .into_iter()
        .max()
        .unwrap();
        all += u64::from(d);
        mx = mx.max(d);
        off += usize::from(d > 8);
        active += usize::from(*x != Color::rgb(255, 255, 255) || *y != Color::rgb(255, 255, 255));
    }
    println!(
        "DIFF {name} max={mx} above8={off} active={active} mean={:.4}",
        all as f64 / a.len() as f64
    );
    assert!(active > 0 || name == "base");
}
const N: usize = if BIG { 80 } else { 160 };
const PRE: usize = 24;
#[test]
fn effects() {
    let text = TextShader::parse("x*255/w, y*255/h, t").unwrap();
    let mut c = cpu();
    let mut g = sumie::gpu::Gpu::new(W, H).unwrap();
    let target = shown(g.device(), g.texture().format());
    let mut group_image = None;
    let mut ramp_image = None;
    for name in [
        "base", "soft", "soft32", "soft12", "asym12", "inner12", "pair12", "group", "tight",
        "glass", "rust", "wgsl", "text", "wgsl12",
    ] {
        let mut a = vec![];
        let mut b = vec![];
        if BIG && !matches!(name, "base" | "rust" | "wgsl" | "text" | "group" | "tight") {
            continue;
        }
        let mut bytes = 0;
        #[cfg(feature = "gpu-profile")]
        let mut before = g.trace();
        for i in 0..(N + PRE) {
            if i == PRE {
                bytes = g.sent();
                #[cfg(feature = "gpu-profile")]
                {
                    before = g.trace();
                }
            }
            let start = Instant::now();
            effect(&mut c, name, i as u32, &text);
            std::hint::black_box(c.pixel(5, 5).unwrap());
            let cpu = start.elapsed();
            let start = Instant::now();
            effect(&mut g, name, i as u32, &text);
            let idx = present_sumie(&g, &target);
            wait_for(g.device(), idx);
            let gpu = start.elapsed();
            g.status().unwrap();
            if i >= PRE {
                a.push(cpu.as_nanos());
                b.push(gpu.as_nanos());
            }
        }
        report(name, "cpu", a);
        report(name, "gpu", b);
        println!("SENT {name} {}", (g.sent() - bytes) / N as u64);
        #[cfg(feature = "gpu-profile")]
        {
            let z = g.trace();
            println!(
                "PROFILE {name} shader_fallback={} cpu_callbacks={} staged_runs={} staged_pixels={} draw_submits={}",
                z.shader_cpu_fallbacks - before.shader_cpu_fallbacks,
                z.cpu_callbacks - before.cpu_callbacks,
                z.staged_runs - before.staged_runs,
                z.staged_pixels - before.staged_pixels,
                z.draw_submits - before.draw_submits
            );
        }
        let pixels = presented_image(g.device(), g.queue(), &target);
        let expected = (0..H as i32)
            .flat_map(|y| (0..W as i32).map(move |x| (x, y)))
            .map(|(x, y)| c.pixel(x, y).unwrap())
            .collect::<Vec<_>>();
        if name == "group" {
            group_image = Some(pixels.clone());
        }
        if name == "tight" {
            diff("group-vs-tight", group_image.as_ref().unwrap(), &pixels);
        }
        if name == "rust" {
            ramp_image = Some(pixels.clone());
        }
        if name == "wgsl" || name == "text" {
            assert_eq!(ramp_image.as_ref().unwrap(), &pixels);
        }
        diff(name, &expected, &pixels);
        assert_eq!(expected, pixels, "{name}");
    }
}
#[test]
fn compute() {
    assert!(!BIG, "run only effects in large mode");
    let mut g = sumie::gpu::Gpu::new(W, H).unwrap();
    let d = g.device().clone();
    let q = g.queue().clone();
    let gt = shown(&d, g.texture().format());
    let vt = shown(&d, wgpu::TextureFormat::Rgba8Unorm);
    let tex = d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: vt.size(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: vt.format(),
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let mut vr = vello::Renderer::new(&d, Default::default()).unwrap();
    let mut scene = vello::Scene::new();
    if std::env::var_os("AUDIT_SIGMA").is_some() {
        for radius in [0, 10, 40] {
            for blur in [4, 12, 32, 64] {
                let rect = Rect::new(48, 44, 224, 104);
                g.clear(Color::rgb(255, 255, 255)).unwrap();
                g.draw_shadow(rect, radius, Shadow::drop(blur, 0, 160))
                    .unwrap();
                let index = present_sumie(&g, &gt);
                wait_for(&d, index);
                g.status().unwrap();
                let reference = presented_image(&d, &q, &gt);
                for (dx, dy) in [(0., 0.), (-0.5, -0.5), (0.5, 0.5), (-0.5, 0.), (0., -0.5)] {
                    for factor in [0.25, 0.3, 0.325, 0.35, 0.375, 0.4, 0.425, 0.45, 0.5] {
                        if dx != 0. || dy != 0. {
                            if factor != 0.375 {
                                continue;
                            }
                        }
                        scene.reset();
                        scene.draw_blurred_rounded_rect(
                            Affine::IDENTITY,
                            VR::new(48. + dx, 44. + dy, 272. + dx, 148. + dy),
                            VC::from_rgba8(0, 0, 0, 160),
                            radius as f64,
                            blur as f64 * factor,
                        );
                        vr.render_to_texture(
                            &d,
                            &q,
                            &scene,
                            &view,
                            &vello::RenderParams {
                                base_color: VC::from_rgb8(255, 255, 255),
                                width: W,
                                height: H,
                                antialiasing_method: vello::AaConfig::Area,
                            },
                        )
                        .unwrap();
                        diff(
                            &format!("r{radius}-b{blur}-s{factor}-x{dx}-y{dy}"),
                            &reference,
                            &presented_image(&d, &q, &tex),
                        );
                    }
                }
            }
        }
        return;
    }
    for name in [
        "soft",
        "soft32",
        "soft12",
        "tiny-stable",
        "tiny-stream",
        "large-stream",
        "layers2",
        "layers3",
        "layers4",
        "layers8",
        "layers16",
    ] {
        let mut a = vec![];
        let mut b = vec![];
        for i in 0..N + PRE {
            let mut ps = paths(
                Case {
                    large: name == "large-stream",
                    motion: if name == "tiny-stable" {
                        Motion::Stable
                    } else {
                        Motion::Stream
                    },
                },
                i,
            );
            if let Some(depth) = name.strip_prefix("layers") {
                for k in 1..depth.parse::<usize>().unwrap() {
                    ps.extend(paths(
                        Case {
                            large: false,
                            motion: Motion::Stream,
                        },
                        i + 256 * k,
                    ));
                }
            }
            let curves = ps
                .iter()
                .map(|p| {
                    let mut path = BezPath::new();
                    for cmd in p {
                        match cmd {
                            PathCmd::MoveTo(pt) => path.move_to((pt.x as f64, pt.y as f64)),
                            PathCmd::LineTo(pt) => path.line_to((pt.x as f64, pt.y as f64)),
                            PathCmd::Close => path.close_path(),
                            _ => unreachable!(),
                        }
                    }
                    path
                })
                .collect::<Vec<_>>();
            let soft = name.starts_with("soft");
            let blur = if name == "soft32" { 32 } else { 12 };
            let count = if name == "soft12" { 12 } else { 1 };
            for j in 0..2 {
                let start = Instant::now();
                if (i + j) % 2 == 0 {
                    if soft {
                        g.clear(Color::rgb(255, 255, 255)).unwrap();
                        for k in 0..count {
                            g.draw_shadow(
                                if count == 1 {
                                    Rect::new(48, 44, 224, 104)
                                } else {
                                    Rect::new(12 + 79 * (k % 4), 12 + 61 * (k / 4), 58, 38)
                                },
                                10,
                                Shadow::drop(blur, 0, 160),
                            )
                            .unwrap();
                        }
                    } else {
                        draw(&mut g, &ps);
                    }
                    let idx = present_sumie(&g, &gt);
                    wait_for(&d, idx);
                    let dt = start.elapsed();
                    g.status().unwrap();
                    if i >= PRE {
                        a.push(dt.as_nanos());
                    }
                } else {
                    scene.reset();
                    let id = Affine::IDENTITY;
                    if soft {
                        for k in 0..count {
                            let r = if count == 1 {
                                VR::new(48., 44., 272., 148.)
                            } else {
                                let x = (12 + 79 * (k % 4)) as f64;
                                let y = (12 + 61 * (k / 4)) as f64;
                                VR::new(x, y, x + 58., y + 38.)
                            };
                            scene.draw_blurred_rounded_rect(
                                id,
                                r,
                                VC::from_rgba8(0, 0, 0, 160),
                                10.,
                                blur as f64 * 0.375,
                            );
                        }
                    } else {
                        for k in 0..8 {
                            let x = (5 + 39 * k) as f64;
                            scene.fill(
                                Fill::NonZero,
                                id,
                                VC::from_rgb8(75, 96, 123),
                                None,
                                &VR::new(x, 165., x + 31., 181.),
                            );
                        }
                        for (k, path) in curves.iter().enumerate() {
                            scene.fill(
                                Fill::NonZero,
                                id,
                                if k % 2 == 0 {
                                    VC::from_rgb8(202, 91, 47)
                                } else {
                                    VC::from_rgb8(48, 166, 189)
                                },
                                None,
                                path,
                            );
                        }
                    }
                    vr.render_to_texture(
                        &d,
                        &q,
                        &scene,
                        &view,
                        &vello::RenderParams {
                            base_color: if soft {
                                VC::from_rgb8(255, 255, 255)
                            } else {
                                VC::from_rgb8(20, 32, 54)
                            },
                            width: W,
                            height: H,
                            antialiasing_method: vello::AaConfig::Area,
                        },
                    )
                    .unwrap();
                    let mut enc = d.create_command_encoder(&Default::default());
                    enc.copy_texture_to_texture(tex.as_image_copy(), vt.as_image_copy(), vt.size());
                    wait_for(&d, q.submit([enc.finish()]));
                    if i >= PRE {
                        b.push(start.elapsed().as_nanos());
                    }
                }
            }
            if [PRE, N + PRE - 1].contains(&i) {
                diff(
                    name,
                    &presented_image(&d, &q, &gt),
                    &presented_image(&d, &q, &vt),
                );
            }
        }
        report(name, "sumie", a);
        report(name, "compute", b);
    }
}
