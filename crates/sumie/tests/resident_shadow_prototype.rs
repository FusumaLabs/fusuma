//! Isolated shadow sprite experiments: a resident sprite, four bytes a pixel with the colour in it, and the control
//! that keeps one byte a pixel and puts the colour on when it is drawn. Neither is a production cache.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Image, Probe, Rect, Renderer, Shadow};
use sumie::{
    Embedded, Frame32,
    gpu::{Gpu, wgpu},
};

const TILE: u16 = 64;
const PAD: i32 = 20;
const W: u32 = 256;
const H: u32 = 160;
const ID: u64 = 123;
/// The shadow both controls draw: 6 px soft, 2 px below its box, which has corners 4 px round.
const BLUR: u32 = 6;
const DOWN: i32 = 2;
const RADIUS: u32 = 4;
/// The most the mean difference of a channel may be on a device whose blend keeps no source of no whole level
/// (`Gpu::blends_exactly`): as sumie's conformance suite holds it.
const MEAN_OFF_DEVICE: f64 = 0.5;

/// The GPU engine, or `None` saying so: CI, which gave the machine an adapter, fails instead of skipping.
fn engine() -> Option<Gpu> {
    match Gpu::new(W, H) {
        Ok(g) => Some(g),
        Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("GPU required: {e}"),
        Err(e) => {
            eprintln!("GPU unavailable: {e}");
            None
        }
    }
}

/// The CPU engine as the GPU engine runs it, with no room for layers (nothing here opens one).
fn twin() -> Embedded<Frame32<Vec<u32>>, [u32; 0]> {
    Embedded::new(Frame32::new(W as u16, H as u16, vec![0u32; W as usize * H as usize]).unwrap())
}

/// [`Shadow::drop`] as both controls want it: the blur and the drop they draw.
fn style(opacity: u8) -> Shadow {
    Shadow::drop(BLUR, DOWN, opacity)
}

/// The shadow's alpha at its own opacity, a byte a pixel: white at that opacity over black, which is the CPU
/// engine's `(coverage × opacity)` in 256ths, rounded — the value a sprite's alpha channel holds.
///
/// A mask serves every colour of its opacity: this is what an `R8Unorm` sprite keeps.
fn alpha(shadow: Shadow) -> Vec<u8> {
    let mut cpu = Embedded::new(
        Frame32::new(
            TILE,
            TILE,
            vec![0u32; usize::from(TILE) * usize::from(TILE)],
        )
        .unwrap(),
    );
    cpu.clear(Color::rgb(0, 0, 0)).unwrap();
    let mut white = shadow;
    white.color = Color::rgba(255, 255, 255, shadow.color.a);
    cpu.draw_shadow(Rect::new(PAD, PAD, 20, 16), RADIUS, white)
        .unwrap();
    let mut out = Vec::with_capacity(usize::from(TILE) * usize::from(TILE));
    for y in 0..TILE {
        for x in 0..TILE {
            let a = cpu.pixel(i32::from(x), i32::from(y)).unwrap().r;
            if x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1 {
                assert_eq!(a, 0, "fixed capture bounds truncate the shadow");
            }
            out.push(a);
        }
    }
    out
}

/// The sprite the first control lends: the mask's alpha under the colour, four bytes a pixel.
///
/// The mask is captured once, already multiplied by the requested opacity. Its key must include all geometry,
/// blur, offset, spread, colour and opacity. (The bytes [`alpha`] takes are the same ones, one a pixel.)
fn mask(shadow: Shadow) -> Vec<u8> {
    let alpha = alpha(shadow);
    let mut rgba = Vec::with_capacity(alpha.len() * 4);
    for a in alpha {
        rgba.extend_from_slice(&[shadow.color.r, shadow.color.g, shadow.color.b, a]);
    }
    rgba
}

/// The sprite the mask control draws, as the CPU engine would: the colour's channels and the mask's alpha.
fn shaded_bytes(mask: &[u8], colour: Color) -> Vec<u8> {
    mask.iter()
        .flat_map(|m| {
            [
                colour.r,
                colour.g,
                colour.b,
                u8::try_from(u32::from(*m) * u32::from(colour.a) / 255).unwrap(),
            ]
        })
        .collect()
}

fn texture(gpu: &Gpu, data: &[u8]) -> wgpu::Texture {
    let texture = gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("bounded shadow mask experiment"),
        size: wgpu::Extent3d {
            width: u32::from(TILE),
            height: u32::from(TILE),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue().write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(u32::from(TILE) * 4),
            rows_per_image: None,
        },
        texture.size(),
    );
    texture
}

/// A sprite's bytes as the GPU wrote them, row by row.
fn read_texture(gpu: &Gpu, texture: &wgpu::Texture) -> Vec<u8> {
    let row = u32::from(TILE) * 4;
    let buffer = gpu.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("resident r8 mask tint read"),
        size: u64::from(row) * u64::from(TILE),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("resident r8 mask tint read"),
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
    gpu.queue().submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = gpu.device().poll(wgpu::PollType::wait_indefinitely());
    let out = match rx.recv() {
        Ok(Ok(())) => buffer
            .slice(..)
            .get_mapped_range()
            .map(|m| m.to_vec())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    buffer.unmap();
    out
}

/// The mask one byte a pixel, as the control keeps it: `TILE × TILE` bytes on the bus, once.
fn alpha_texture(gpu: &Gpu, data: &[u8]) -> wgpu::Texture {
    let texture = gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("resident r8 alpha mask"),
        size: wgpu::Extent3d {
            width: u32::from(TILE),
            height: u32::from(TILE),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue().write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(u32::from(TILE)),
            rows_per_image: None,
        },
        texture.size(),
    );
    texture
}

const TINT: &str = r"
@group(0) @binding(0) var mask: texture_2d<f32>;
@group(0) @binding(1) var<uniform> colour: vec4<u32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// A mask byte a pixel, at the colour's channels and its alpha: `mask × alpha / 255`, rounded down, as the quad
// shader mixes a coverage into a colour (`a = cov × c.a / 255`). At alpha 255 it is the mask itself.
@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(i32(p.x), i32(p.y));
    let m = u32(round(textureLoad(mask, at, 0).r * 255.0));
    let a = m * colour.w / 255u;
    return vec4<f32>(vec3<f32>(f32(colour.r), f32(colour.g), f32(colour.b)) / 255.0, f32(a) / 255.0);
}
";

/// Paints a mask's bytes in a colour, on the GPU, into a sprite the engine can lend today: what a native
/// `R8Unorm` outside texture would sample (`textureLoad` of one channel, the colour from a uniform). It costs an
/// `Rgba8Unorm` texture a native path would not need, and nothing on the bus.
struct Tint {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    colour: wgpu::Buffer,
}

impl Tint {
    fn new(gpu: &Gpu) -> Self {
        let module = gpu
            .device()
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("resident r8 mask tint"),
                source: wgpu::ShaderSource::Wgsl(TINT.into()),
            });
        let pipeline = gpu
            .device()
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("resident r8 mask tint"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });
        let layout = pipeline.get_bind_group_layout(0);
        let colour = gpu.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("resident r8 mask tint"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            colour,
        }
    }

    /// `mask`'s bytes a pixel, in `colour`'s channels at its alpha, into a new sprite.
    fn shade(&self, gpu: &Gpu, mask: &wgpu::TextureView, colour: Color) -> wgpu::Texture {
        let texture = gpu.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("resident r8 mask tint"),
            size: wgpu::Extent3d {
                width: u32::from(TILE),
                height: u32::from(TILE),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            // `COPY_SRC` only for [`read_texture`], which checks what the tint wrote.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut words = [0u8; 16];
        for (i, v) in [colour.r, colour.g, colour.b, colour.a]
            .into_iter()
            .enumerate()
        {
            words[i * 4..i * 4 + 4].copy_from_slice(&u32::from(v).to_le_bytes());
        }
        gpu.queue().write_buffer(&self.colour, 0, &words);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = gpu.device().create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("resident r8 mask tint"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(mask),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.colour.as_entire_binding(),
                },
            ],
        });
        let mut encoder = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("resident r8 mask tint"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("resident r8 mask tint"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        // Queued before the draw that reads the sprite: the engine samples it in a later submission than this one.
        gpu.queue().submit([encoder.finish()]);
        texture
    }
}

fn card(i: u32, frame: u32) -> Rect {
    Rect::new(
        4 + (i % 10) as i32 * 24 + (frame % 3) as i32,
        4 + (i / 10) as i32 * 15,
        20,
        16,
    )
}

/// Where the card's sprite goes: the mask holds the box at [`PAD`], so its tile starts that far before it.
fn sprite(r: Rect) -> Rect {
    Rect::new(r.x - PAD, r.y - PAD, u32::from(TILE), u32::from(TILE))
}

/// One frame both engines draw the same way: a card at each of `count` places, the frame's nudge, and a translucent
/// fill across the middle of the queue so that what comes after it is over it (draw order), all inside one clip
/// (8, 6, 230, 140). `put` draws the card's shadow its own way.
fn scene<R: Renderer>(r: &mut R, count: u32, frame: u32, mut put: impl FnMut(&mut R, Rect))
where
    R::Error: core::fmt::Debug,
{
    r.clear(Color::rgb(20, 50, 70)).unwrap();
    r.save().unwrap();
    r.clip(Rect::new(8, 6, 230, 140)).unwrap();
    for i in 0..count {
        put(r, card(i, frame));
        if i == count / 2 {
            r.fill_rect(Rect::new(20, 12, 96, 75), 0, Color::rgba(190, 20, 80, 160))
                .unwrap();
        }
    }
    r.restore().unwrap();
}

/// The mean and the largest difference of a channel between two pictures (0 to 255), and how many pixels differ.
fn apart(a: &dyn Probe, b: &dyn Probe, w: i32, h: i32) -> (u8, f64, usize) {
    let (mut sum, mut most, mut off) = (0u64, 0u8, 0usize);
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
            if p != q {
                off += 1;
            }
            for (u, v) in [(p.r, q.r), (p.g, q.g), (p.b, q.b), (p.a, q.a)] {
                let d = u.abs_diff(v);
                sum += u64::from(d);
                most = most.max(d);
            }
        }
    }
    (most, sum as f64 / f64::from(w * h * 4), off)
}

/// One colour and opacity drawn both ways: the sprite the first control lends (its bytes and id), the sprite the
/// mask control draws from the mask of its opacity (`tinted`, one byte a pixel on the bus), and the shadow the CPU
/// engine draws for the same frame.
struct Variant {
    id_sprite: u64,
    id_alpha: u64,
    rgba: Vec<u8>,
    tinted: Vec<u8>,
    shadow: Shadow,
}

#[test]
fn translated_resident_mask_matches_shadow_and_avoids_repeated_uploads() {
    let Some(mut g) = engine() else {
        return;
    };
    for color in [Color::rgba(30, 80, 190, 137), Color::rgba(200, 30, 10, 73)] {
        let mut shadow = style(color.a);
        shadow.color = color;
        let data = mask(shadow);
        let t = texture(&g, &data);
        assert!(g.set_texture(ID, &t));
        let image = Image::new(u32::from(TILE), u32::from(TILE), &data)
            .unwrap()
            .keep(ID);
        for count in [1, 12, 100] {
            let mut baseline_bytes = 0;
            let mut resident_bytes = 0;
            for frame in 0..3 {
                let mut pictures = Vec::new();
                let mut transfers = Vec::new();
                for resident in [false, true] {
                    g.clear(Color::rgb(20, 50, 70)).unwrap();
                    let before = g.sent();
                    g.save().unwrap();
                    g.clip(Rect::new(8, 6, 230, 140)).unwrap();
                    for i in 0..count {
                        let r = card(i, frame);
                        if resident {
                            assert!(g.draw_lent_image(
                                &image,
                                Rect::new(r.x - PAD, r.y - PAD, u32::from(TILE), u32::from(TILE))
                            ));
                        } else {
                            g.draw_shadow(r, RADIUS, shadow).unwrap();
                        }
                        if i == count / 2 {
                            g.fill_rect(
                                Rect::new(20, 12, 96, 75),
                                0,
                                Color::rgba(190, 20, 80, 160),
                            )
                            .unwrap();
                        }
                    }
                    g.restore().unwrap();
                    transfers.push(g.sent() - before);
                    pictures.push(g.read());
                }
                assert_eq!(
                    pictures[0], pictures[1],
                    "count {count} frame {frame} alpha {}",
                    color.a
                );
                baseline_bytes += transfers[0];
                resident_bytes += transfers[1];
            }
            eprintln!(
                "count={count} alpha={} frames=3 warm bytes baseline={baseline_bytes} resident={resident_bytes} cold_texture_bytes={}",
                color.a,
                data.len()
            );
            if count == 12 {
                assert!(
                    resident_bytes < baseline_bytes,
                    "replay must reduce renderer transfers"
                );
            }
        }
        assert!(g.remove_texture(ID));
        assert!(
            !g.draw_lent_image(&image, Rect::new(0, 0, u32::from(TILE), u32::from(TILE))),
            "removed entries must reject rather than silently use CPU fallback"
        );
    }
}

/// The R8 alpha-mask control for the resident shadow sprite: one byte a pixel, uploaded once for an opacity, with the
/// colour put on when the sprite is drawn.
///
/// The mask is the CPU engine's own alpha at the shadow's blur, offset and opacity ([`alpha`]); [`Tint`] samples it a
/// byte a pixel and writes the colour asked for with it, which is what a native `R8Unorm` outside texture would
/// sample. The engine lends only `Rgba8Unorm` and `Bgra8Unorm` today (`Gpu::set_texture`), so this control pays an
/// `Rgba8Unorm` texture a native path would not need: only the mask bytes below are the residency claim.
///
/// Parity is exact, against the CPU engine and against the RGBA sprite of the same opacity, where the opacity is in
/// the mask: one mask serves every colour of its opacity, at a quarter of the bytes. A mask of full opacity scaled at
/// draw is a level off at most ([`draw_time_opacity_from_a_full_opacity_mask_is_within_one_level`]). Clipping, draw
/// order and removal are the cases the sprite control holds.
#[test]
fn resident_r8_alpha_mask_colours_one_upload_and_matches_cpu_and_rgba_sprites() {
    let Some(mut g) = engine() else {
        return;
    };
    let exact = g.blends_exactly() == Some(true);
    let tint = Tint::new(&g);
    let (mut alpha_bytes, mut sprite_bytes) = (0u64, 0u64);
    let (mut sprite_traffic, mut alpha_traffic) = (0u64, 0u64);
    let mut masks = Vec::new();
    let mut variants: Vec<Variant> = Vec::new();
    let mut next = ID;
    let mut worst = (0u8, 0.0f64);
    for opacity in [137u8, 255] {
        let bytes = alpha(style(opacity));
        alpha_bytes += bytes.len() as u64;
        let tile = alpha_texture(&g, &bytes);
        masks.push(tile.create_view(&wgpu::TextureViewDescriptor::default()));
        for colour in [
            Color::rgba(30, 80, 190, opacity),
            Color::rgba(200, 30, 10, opacity),
            Color::rgba(255, 255, 255, opacity),
        ] {
            let mut shadow = style(opacity);
            shadow.color = colour;
            // The mask holds the opacity, so the ink that colours it is opaque: `mask × 255 / 255` is the mask.
            let ink = Color::rgba(colour.r, colour.g, colour.b, 255);
            let rgba = mask(shadow);
            let tinted = shaded_bytes(&bytes, ink);
            assert_eq!(
                tinted, rgba,
                "a mask tinted at draw is the sprite of that colour, byte for byte"
            );
            sprite_bytes += rgba.len() as u64;
            let sprite_texture = texture(&g, &rgba);
            next += 1;
            let id_sprite = next;
            assert!(g.set_texture(id_sprite, &sprite_texture));
            // The mask stays resident. Only the 16-byte tint uniform is uploaded outside Sumie.
            let before = g.sent();
            let shaded = tint.shade(&g, masks.last().unwrap(), ink);
            assert_eq!(g.sent(), before, "the tint runs on the GPU");
            next += 1;
            let id_alpha = next;
            assert!(g.set_texture(id_alpha, &shaded));
            variants.push(Variant {
                id_sprite,
                id_alpha,
                rgba,
                tinted,
                shadow,
            });
            let variant = variants.last().unwrap();
            for count in [1u32, 12, 100] {
                for frame in 0..3 {
                    let mut cpu = twin();
                    scene(&mut cpu, count, frame, |cpu, r| {
                        cpu.draw_shadow(r, RADIUS, shadow).unwrap();
                    });
                    let mut pictures = [Vec::new(), Vec::new()];
                    let mut sent = [0u64; 2];
                    for (which, picture) in pictures.iter_mut().enumerate() {
                        let image = Image::new(
                            u32::from(TILE),
                            u32::from(TILE),
                            if which == 0 {
                                &variant.rgba
                            } else {
                                &variant.tinted
                            },
                        )
                        .unwrap()
                        .keep(if which == 0 {
                            variant.id_sprite
                        } else {
                            variant.id_alpha
                        });
                        let before = g.sent();
                        scene(&mut g, count, frame, |g, r| {
                            assert!(
                                g.draw_lent_image(&image, sprite(r)),
                                "the sprite is lent at its own size"
                            );
                        });
                        sent[which] = g.sent() - before;
                        *picture = g.read();
                    }
                    assert_eq!(
                        pictures[0], pictures[1],
                        "one mask and the RGBA sprite of its opacity must draw the same pixels: \
                         count {count} frame {frame} alpha {}",
                        colour.a
                    );
                    sprite_traffic += sent[0];
                    alpha_traffic += sent[1];
                    let (most, mean, off) = apart(&cpu, &g, W as i32, H as i32);
                    if exact {
                        assert_eq!(
                            most, 0,
                            "the CPU engine and the resident mask differ: count {count} frame {frame} \
                             alpha {} mean {mean} off {off}",
                            colour.a
                        );
                    } else {
                        assert!(
                            mean < MEAN_OFF_DEVICE,
                            "count {count} frame {frame} alpha {}: {mean} (largest {most})",
                            colour.a
                        );
                    }
                    if most > worst.0 {
                        worst = (most, mean);
                    }
                    if count == 12 && frame == 0 {
                        // The clip cuts the sprite: the box's own pixels are beside it, which starts at (8, 6).
                        assert_eq!(
                            g.pixel(6, 4).unwrap(),
                            Color::rgb(20, 50, 70),
                            "the clip must cut the sprite as it cuts the shadow"
                        );
                        assert_ne!(
                            g.pixel(10, 8).unwrap(),
                            Color::rgb(20, 50, 70),
                            "the shadow inside the clip must show"
                        );
                    }
                }
            }
        }
    }
    eprintln!(
        "resident R8 alpha mask: {alpha_bytes} bytes uploaded for {} colours, RGBA sprite {sprite_bytes}; \
         renderer traffic {alpha_traffic} against {sprite_traffic}; worst {worst:?}",
        variants.len()
    );
    assert_eq!(
        alpha_bytes,
        2 * u64::from(TILE) * u64::from(TILE),
        "one mask an opacity, whatever the colours drawn from it"
    );
    assert_eq!(
        sprite_bytes,
        6 * u64::from(TILE) * u64::from(TILE) * 4,
        "an RGBA sprite for each colour and opacity"
    );
    assert_eq!(
        alpha_bytes * 12,
        sprite_bytes,
        "twelve times fewer bytes than sprites of the same opacities"
    );
    assert!(
        alpha_traffic <= sprite_traffic,
        "sampling a mask already on the GPU costs the renderer no more than sampling a sprite: \
         {alpha_traffic} against {sprite_traffic}"
    );
    assert!(
        alpha_bytes + variants.len() as u64 * 16 + alpha_traffic <= 4u64 << 20,
        "the parity cohort stays inside a bounded upload budget"
    );

    // Order: one lent id tinted again after the draw that read it was flushed. Each draw must show its own colour,
    // which is what a tint queued before the draw and after the one before it gives.
    let first = variants[0].id_alpha;
    let mut restyled = variants[0].shadow;
    restyled.color = Color::rgba(200, 30, 10, 137);
    let mut order = Vec::new();
    for (colour, shadow, plain) in [
        (
            variants[0].shadow.color,
            variants[0].shadow,
            &variants[0].tinted,
        ),
        (restyled.color, restyled, &variants[1].tinted),
    ] {
        let ink = Color::rgba(colour.r, colour.g, colour.b, 255);
        let shaded = tint.shade(&g, &masks[0], ink);
        assert!(g.set_texture(first, &shaded));
        let image = Image::new(u32::from(TILE), u32::from(TILE), plain)
            .unwrap()
            .keep(first);
        scene(&mut g, 1, 0, |g, r| {
            assert!(g.draw_lent_image(&image, sprite(r)));
        });
        let mut cpu = twin();
        scene(&mut cpu, 1, 0, |cpu, r| {
            cpu.draw_shadow(r, RADIUS, shadow).unwrap();
        });
        let (most, mean, off) = apart(&cpu, &g, W as i32, H as i32);
        if exact {
            assert_eq!(
                most, 0,
                "a re-tinted mask must draw its own colour: mean {mean} off {off}"
            );
        } else {
            assert!(mean < MEAN_OFF_DEVICE, "a re-tinted mask: {mean}");
        }
        order.push(g.read());
    }
    assert_ne!(
        order[0], order[1],
        "the draw after the second tint must not show the first colour"
    );

    // Removal: what is let go is refused, not drawn from its CPU pixels, and the other masks are untouched.
    let gone = Image::new(u32::from(TILE), u32::from(TILE), &variants[0].tinted)
        .unwrap()
        .keep(first);
    assert!(g.draw_lent_image(&gone, sprite(card(0, 0))));
    assert!(g.remove_texture(first));
    assert!(
        !g.draw_lent_image(&gone, sprite(card(0, 0))),
        "a removed mask must be refused, not drawn from its pixels"
    );
    assert!(!g.remove_texture(first), "a second removal has nothing");
    let left = Image::new(u32::from(TILE), u32::from(TILE), &variants[1].tinted)
        .unwrap()
        .keep(variants[1].id_alpha);
    assert!(
        g.draw_lent_image(&left, sprite(card(0, 0))),
        "the masks of other colours and opacities are untouched"
    );
}

/// A full-opacity mask scaled at draw is a level off, and no more: the CPU engine rounds `coverage × opacity` from
/// 256ths of a pixel, and an 8-bit mask cannot carry those nine bits back. The control's colour at draw is exact
/// only where the opacity is already in the mask, one mask for every colour of it.
#[test]
fn draw_time_opacity_from_a_full_opacity_mask_is_within_one_level() {
    let Some(mut g) = engine() else {
        return;
    };
    let exact = g.blends_exactly() == Some(true);
    let tint = Tint::new(&g);
    let bytes = alpha(style(255));
    let texture = alpha_texture(&g, &bytes);
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let colour = Color::rgba(30, 80, 190, 137);
    let mut shadow = style(137);
    shadow.color = colour;
    let shaded = tint.shade(&g, &view, colour);
    let plain = shaded_bytes(&bytes, colour);
    assert_eq!(
        read_texture(&g, &shaded),
        plain,
        "the tint writes `mask × alpha / 255`, rounded down, at the colour's channels"
    );
    assert!(g.set_texture(ID, &shaded));
    let image = Image::new(u32::from(TILE), u32::from(TILE), &plain)
        .unwrap()
        .keep(ID);
    // A level a shadow, and one more where the device's blend keeps no source of no whole level. Shadows that
    // overlap add what each is off by, so the drift of a crowded frame is bounded, not a level: its mean stays
    // under the device bound the conformance suite uses.
    let (mut worst, mut off) = (0u8, 0usize);
    for count in [1u32, 12, 100] {
        for frame in 0..3 {
            let mut cpu = twin();
            scene(&mut cpu, count, frame, |cpu, r| {
                cpu.draw_shadow(r, RADIUS, shadow).unwrap();
            });
            scene(&mut g, count, frame, |g, r| {
                assert!(g.draw_lent_image(&image, sprite(r)));
            });
            let (most, mean, differs) = apart(&cpu, &g, W as i32, H as i32);
            eprintln!(
                "draw-time alpha 137 from a 255 mask: count {count} frame {frame} largest {most} \
                 mean {mean:.3} pixels off {differs}"
            );
            if count == 1 {
                assert!(
                    most <= if exact { 1 } else { 2 },
                    "scaling an 8-bit mask at draw is a level off: frame {frame} largest {most} mean {mean}"
                );
                assert!(
                    differs > 0,
                    "the draw-time route is not exact: it must differ from the CPU engine on some pixel"
                );
            } else {
                assert!(
                    mean < MEAN_OFF_DEVICE,
                    "count {count} frame {frame}: {mean} (largest {most})"
                );
                assert!(
                    most <= if exact { 4 } else { 5 },
                    "stacked shadows drift by a few levels at most: count {count} frame {frame} \
                     largest {most}"
                );
            }
            worst = worst.max(most);
            off += differs;
        }
    }
    eprintln!(
        "draw-time alpha 137 from a 255 mask: largest {worst}, {off} pixels off in nine frames"
    );
}
