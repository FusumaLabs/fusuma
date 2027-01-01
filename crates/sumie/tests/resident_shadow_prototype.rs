//! Isolated, opacity-specific shadow sprite experiment. Not a production cache.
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

/// The mask is captured once, already multiplied by the requested opacity.
/// Its key must include all geometry, blur, offset, spread and opacity.
fn mask(shadow: Shadow) -> Vec<u8> {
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
    cpu.draw_shadow(Rect::new(PAD, PAD, 20, 16), 4, white)
        .unwrap();
    let mut rgba = Vec::with_capacity(usize::from(TILE) * usize::from(TILE) * 4);
    for y in 0..TILE {
        for x in 0..TILE {
            let a = cpu.pixel(i32::from(x), i32::from(y)).unwrap().r;
            if x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1 {
                assert_eq!(a, 0, "fixed capture bounds truncate the shadow");
            }
            rgba.extend_from_slice(&[shadow.color.r, shadow.color.g, shadow.color.b, a]);
        }
    }
    rgba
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

fn card(i: u32, frame: u32) -> Rect {
    Rect::new(
        4 + (i % 10) as i32 * 24 + (frame % 3) as i32,
        4 + (i / 10) as i32 * 15,
        20,
        16,
    )
}

#[test]
fn translated_resident_mask_matches_shadow_and_avoids_repeated_uploads() {
    let mut g = match Gpu::new(W, H) {
        Ok(g) => g,
        Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("GPU required: {e}"),
        Err(e) => {
            eprintln!("GPU unavailable: {e}");
            return;
        }
    };
    for color in [Color::rgba(30, 80, 190, 137), Color::rgba(200, 30, 10, 73)] {
        let mut shadow = Shadow::drop(6, 2, color.a);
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
                            g.draw_shadow(r, 4, shadow).unwrap();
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
