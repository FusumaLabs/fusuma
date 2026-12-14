//! What a GPU does with the two things the GPU engine leans on: turning a float colour into 8 bits, and the fixed
//! blend of a premultiplied colour over the target. Each is measured against the exact integer answer and printed;
//! nothing is asserted. Run by hand or by the `GPU probe` workflow on a machine whose pictures differ:
//! `cargo test --release -p sumie --features gpu --test gpu_probe -- --ignored --nocapture`.

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::collections::BTreeMap;

const SIDE: u32 = 256;

const SHADER: &str = r"
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// Every value as itself over 255: red the column, green the row, blue the column again plus 0.25 (so a GPU that
// rounds down still lands on it), alpha 1.
@fragment
fn exact(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let x = u32(p.x);
    let y = u32(p.y);
    return vec4<f32>(f32(x) / 255.0, f32(y) / 255.0, (f32(x) + 0.25) / 255.0, 1.0);
}

// A product over 65025, as the quads send colour times coverage: red x*y, green x*(255-y).
@fragment
fn product(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let x = u32(p.x);
    let y = u32(p.y);
    return vec4<f32>(f32(x * y) / 65025.0, f32(x * (255u - y)) / 65025.0, 0.0, 1.0);
}

// The target before the blend: the row in every channel.
@fragment
fn under(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let y = f32(u32(p.y)) / 255.0;
    return vec4<f32>(y, y, y, y);
}

// Added to what is blended, in 8-bit levels: below half a 255th of a level it moves no exact answer (an exact blend
// lies at least that far from a rounding boundary), and it may lift a GPU that blends a little low back over.
override nudge: f32 = 0.0;

// What is blended over it: alpha the column, colour half of it (premultiplied), green the whole alpha.
@fragment
fn over(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let a = u32(p.x);
    return (vec4<f32>(f32(a / 2u), f32(a), 0.0, f32(a)) + nudge) / 255.0;
}
";

struct Probe {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: wgpu::Texture,
    module: wgpu::ShaderModule,
}

impl Probe {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::default();
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .ok()?;
        println!("adapter: {:?}", adapter.get_info());
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("probe"),
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("probe"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        Some(Self {
            device,
            queue,
            target,
            module,
        })
    }

    fn draw(&self, entry: &str, blend: Option<wgpu::BlendState>, nudge: f64) {
        let constants = [("nudge", nudge)];
        let options = wgpu::PipelineCompilationOptions {
            constants: if entry == "over" { &constants } else { &[] },
            ..wgpu::PipelineCompilationOptions::default()
        };
        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &self.module,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.module,
                    entry_point: Some(entry),
                    compilation_options: options,
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });
        let view = self
            .target
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(entry),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
    }

    fn read(&self) -> Vec<[u8; 4]> {
        let row = SIDE * 4;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe"),
            size: u64::from(row * SIDE),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        mapped.as_chunks::<4>().0.to_vec()
    }
}

/// Where the exact blend of the wrong pixels lies between two levels, in 255ths (the CPU engine rounds 128 and up).
fn fractions(
    picture: &[[u8; 4]],
    want: impl Fn(u32, u32) -> u32,
    exact255: impl Fn(u32, u32) -> u32,
) {
    let mut seen: BTreeMap<u32, u32> = BTreeMap::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            if u32::from(picture[(y * SIDE + x) as usize][1]) != want(x, y) {
                *seen.entry(exact255(x, y) % 255).or_default() += 1;
            }
        }
    }
    println!("  the wrong ones' fraction (255ths, count): {seen:?}");
}

/// How often each difference from the exact answer came, and the first pixel of each.
fn tally(name: &str, picture: &[[u8; 4]], channel: usize, want: impl Fn(u32, u32) -> u32) {
    let mut seen: BTreeMap<i32, (u32, (u32, u32))> = BTreeMap::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let got = i32::from(picture[(y * SIDE + x) as usize][channel]);
            let d = got - want(x, y) as i32;
            seen.entry(d).or_insert((0, (x, y))).0 += 1;
        }
    }
    let wrong: u32 = seen
        .iter()
        .filter(|(d, _)| **d != 0)
        .map(|(_, (n, _))| n)
        .sum();
    println!(
        "{name}: {wrong} of {} differ; by difference (count, first x,y): {seen:?}",
        SIDE * SIDE
    );
}

/// `a * b / 255` rounded to the nearest, as the CPU engine rounds a product.
fn nearest(a: u32, b: u32) -> u32 {
    (a * b + 127) / 255
}

#[test]
#[ignore = "prints what this machine's GPU does; run by hand or in the GPU probe workflow"]
fn what_this_gpu_does_with_8_bit_colours() {
    let Some(probe) = Probe::new() else {
        println!("no GPU adapter");
        return;
    };
    probe.draw("exact", None, 0.0);
    let p = probe.read();
    tally("v / 255 to 8 bits", &p, 0, |x, _| x);
    tally("(v + 0.25) / 255 to 8 bits", &p, 2, |x, _| x);

    probe.draw("product", None, 0.0);
    let p = probe.read();
    tally("x*y / 65025 to 8 bits", &p, 0, nearest);
    tally("x*(255-y) / 65025 to 8 bits", &p, 1, |x, y| {
        nearest(x, 255 - y)
    });

    // In levels; an exact GPU stays exact below 0.5 / 255 = 0.00196.
    for nudge in [0.0, 0.0005, 0.001, 0.0015, 0.0019] {
        probe.draw("under", None, 0.0);
        probe.draw(
            "over",
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            nudge,
        );
        let p = probe.read();
        println!("nudge {nudge} of a level:");
        // The exact blend, rounded once: source plus the target times what the source leaves.
        tally("  blend: a/2 over row (a = column)", &p, 0, |a, d| {
            a / 2 + nearest(d, 255 - a)
        });
        tally("  blend: a over row (a = column)", &p, 1, |a, d| {
            a + nearest(d, 255 - a)
        });
        tally("  blend alpha: a over row", &p, 3, |a, d| {
            a + nearest(d, 255 - a)
        });
        fractions(&p, |a, d| a + nearest(d, 255 - a), |a, d| d * (255 - a));
    }
}
