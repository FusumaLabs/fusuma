//! Whether a device's fixed blend rounds as the CPU engine does.
//!
//! The GPU engine mixes most of what it draws with the device's blend (a premultiplied colour over the target),
//! trusting it to round once to the nearest level, as the CPU engine does. Metal does, for every colour, whole or
//! not; Direct3D's WARP rounds 24 of the 65 536 blends of whole levels down (all of them exactly 128/255 of a
//! level above one), and lavapipe turns a colour that is no whole level into 8 bits before it blends, so rounds
//! twice; nothing the shader adds reaches either.
//! On such a device the pictures are a level or so off the CPU engine's, and stacked layers carry it further.

use alloc::vec::Vec;

/// A side of the probe: every alpha against every level under it.
const SIDE: u32 = 256;

const SHADER: &str = r"
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// The target before the blend: the row in every channel.
@fragment
fn under(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(f32(u32(p.y)) / 255.0);
}

// Blended over it: alpha the column; red half of it, green all of it (premultiplied, whole levels), blue the colour
// `255 - row` at that alpha, `c × a / 65025`, which is no whole level: a device that turns the source into 8 bits
// before it blends (lavapipe does) is a level off there, where Metal keeps it as a float and is exact.
@fragment
fn over(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let a = u32(p.x);
    let c = 255u - u32(p.y);
    return vec4<f32>(f32(a / 2u) / 255.0, f32(a) / 255.0, f32(c * a) / 65025.0, f32(a) / 255.0);
}
";

/// The blend of every alpha over every level, read back: `None` when it could not be read.
pub(super) fn blended(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Vec<[u8; 4]>> {
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sumie blend probe"),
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
        label: Some("sumie blend probe"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline = |entry: &str, blend: Option<wgpu::BlendState>| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sumie blend probe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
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
        })
    };
    let under = pipeline("under", None);
    let over = pipeline("over", Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let row = SIDE * 4;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sumie blend probe"),
        size: u64::from(row * SIDE),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("sumie blend probe"),
    });
    for p in [&under, &over] {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sumie blend probe"),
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
        pass.set_pipeline(p);
        pass.draw(0..3, 0..1);
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    if !matches!(rx.recv(), Ok(Ok(()))) {
        return None;
    }
    let out = buffer
        .slice(..)
        .get_mapped_range()
        .ok()?
        .as_chunks::<4>()
        .0
        .to_vec();
    buffer.unmap();
    Some(out)
}

/// How many pixels of the probe differ from the blend rounded once, as the CPU engine rounds it: a source of
/// alpha `a` (the column) over a target of level `d` (the row) is `source + (d × (255 − a) + 127) / 255`; for the
/// blue channel, whose colour `255 − d` is not a whole level at that alpha, `(c × a + d × (255 − a) + 127) / 255`.
pub(super) fn wrong(picture: &[[u8; 4]]) -> usize {
    let mut wrong = 0;
    for (i, got) in picture.iter().enumerate() {
        let (a, d) = (i as u32 % SIDE, i as u32 / SIDE);
        let left = (d * (255 - a) + 127) / 255;
        let blue = ((255 - d) * a + d * (255 - a) + 127) / 255;
        let want = [a / 2 + left, a + left, blue, a + left];
        if got.iter().zip(want).any(|(g, w)| u32::from(*g) != w) {
            wrong += 1;
        }
    }
    wrong
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The exact blend of every pixel of the probe, as the engine's own formula gives it.
    fn exact() -> Vec<[u8; 4]> {
        (0..SIDE * SIDE)
            .map(|i| {
                let (a, d) = (i % SIDE, i / SIDE);
                let left = (d * (255 - a) + 127) / 255;
                let blue = ((255 - d) * a + d * (255 - a) + 127) / 255;
                [a / 2 + left, a + left, blue, a + left].map(|v| u8::try_from(v).unwrap_or(u8::MAX))
            })
            .collect()
    }

    #[test]
    fn the_exact_blend_is_not_wrong_and_any_level_off_is() {
        let mut p = exact();
        assert_eq!(wrong(&p), 0);
        // WARP's first: an alpha of 26 over 152 is 136.502 left of the target, 137 rounded.
        p[152 * 256 + 26][1] -= 1;
        assert_eq!(wrong(&p), 1);
        for c in [0, 2, 3] {
            let mut p = exact();
            p[200 * 256 + 3][c] ^= 1;
            assert_eq!(wrong(&p), 1, "channel {c}");
        }
        // The rounding is to the nearest: 128/255 of a level goes up, 127/255 down.
        let left = |a: u32, d: u32| (d * (255 - a) + 127) / 255;
        assert_eq!(left(26, 152), 137);
        assert_eq!((152 * 229) % 255, 128);
    }
}
