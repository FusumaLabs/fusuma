//! CPU/GPU parity for uneven inner/cut shadows under clipped run-sink and CPU-fallback paths.
#![cfg(feature = "gpu")]
#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use fusuma_render::{Affine, Color, PathCmd, Point, Probe, Rect, Renderer, Shape, effects::Shadow};
use sumie::{Embedded, Frame32, gpu::Gpu};

const W: u16 = 64;
const H: u16 = 64;
const BG: Color = Color::WHITE;
const BOX: Rect = Rect::new(12, 12, 40, 40);
const CLIP: Rect = Rect::new(8, 8, 50, 45);
const EMPTY: Shadow = Shadow::drop(0, 0, 0);

fn render<R: Renderer>(r: &mut R, radii: [u16; 4], inner: bool, masks: usize, xf: bool)
where
    R::Error: core::fmt::Debug,
{
    r.clear(BG).unwrap();
    r.save().unwrap();
    r.clip(CLIP).unwrap();
    let path = [
        PathCmd::MoveTo(Point::new(2, 2)),
        PathCmd::LineTo(Point::new(62, 2)),
        PathCmd::LineTo(Point::new(62, 50)),
        PathCmd::LineTo(Point::new(2, 62)),
        PathCmd::Close,
    ];
    // The current GPU has four mask layers. Five open paths take the CPU pixel fallback,
    // while one uses CPU coverage runs blended on the GPU. Each path is independently opened.
    for _ in 0..masks {
        assert!(r.clip_path(&path).unwrap());
    }
    if xf {
        assert!(r.transform(Affine::translate(0.25, 0.25)).unwrap());
    }
    let deep = Shadow {
        offset: (0, 0),
        blur: 0,
        spread: 50,
        color: Color::rgba(0, 0, 0, 180),
    };
    if inner {
        r.draw_inner_shadow(BOX, Shape::Rounded(radii), deep)
            .unwrap();
    } else {
        r.draw_elevation(BOX, Shape::Rounded(radii), deep, EMPTY, true)
            .unwrap();
    }
    r.restore().unwrap();
}

#[test]
fn regression_gpu_clipped_asymmetric_shadow_run_sink_and_cpu_fallback() {
    let mut gpu = match Gpu::new(u32::from(W), u32::from(H)) {
        Ok(g) => g,
        Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("no GPU: {e}"),
        Err(e) => {
            eprintln!("no GPU engine; skipped: {e}");
            return;
        }
    };
    let exact = gpu.blends_exactly() == Some(true);
    for (masks, xf) in [(1, false), (5, false), (1, true)] {
        for radii in [[0, 8, 2, 6], [8, 0, 6, 2], [4, 4, 4, 4]] {
            for inner in [false, true] {
                let mut cpu =
                    Embedded::new(Frame32::new(W, H, vec![0; usize::from(W * H)]).unwrap());
                #[cfg(feature = "gpu-profile")]
                let before = gpu.trace().staged_pixels;
                render(&mut gpu, radii, inner, masks, xf);
                render(&mut cpu, radii, inner, masks, xf);
                gpu.flush();
                #[cfg(feature = "gpu-profile")]
                if masks > 4 || xf {
                    assert!(
                        gpu.trace().staged_pixels > before,
                        "CPU fallback must stage pixels"
                    );
                }
                // This point is strictly inside every path, rectangle and the square top-left
                // corner. A hard deep inner shadow darkens it; the outer cut must leave it clear.
                if !xf && radii[0] == 0 {
                    assert_eq!(cpu.pixel(12, 12) == Some(BG), !inner);
                }
                // Do not let a fully clipped/empty draw make CPU/GPU parity vacuous.
                // These points are strictly within every path and the rectangular clip:
                // a deep inner shadow covers the box centre, while the cut outer shadow
                // covers the halo just to its left. Outside the rectangular clip, neither
                // may paint, including after five nested mask clips.
                if !xf {
                    assert_eq!(cpu.pixel(30, 30) == Some(BG), !inner);
                    assert_eq!(cpu.pixel(10, 20) == Some(BG), inner);
                    assert_eq!(cpu.pixel(7, 20), Some(BG));
                }
                let mut total = 0u64;
                let mut largest = 0u8;
                for y in 0..i32::from(H) {
                    for x in 0..i32::from(W) {
                        let (a, b) = (gpu.pixel(x, y).unwrap(), cpu.pixel(x, y).unwrap());
                        // A global mean can hide even a severe error at a few pixels. No
                        // blending occurs outside the rectangular clip, on any device.
                        if !CLIP.contains(Point::new(x, y)) {
                            assert_eq!(
                                a, BG,
                                "GPU wrote outside clip at ({x},{y}); {radii:?} inner={inner} masks={masks} xf={xf}"
                            );
                        }
                        for (a, b) in [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)] {
                            let d = a.abs_diff(b);
                            total += u64::from(d);
                            largest = largest.max(d);
                        }
                    }
                }
                let mean = total as f64 / f64::from(u32::from(W) * u32::from(H) * 4);
                if exact {
                    assert_eq!(largest, 0, "{radii:?} inner={inner} masks={masks} xf={xf}");
                } else {
                    // Matches the existing device-specific oracle, not a new tolerance.
                    assert!(
                        mean < 0.5,
                        "mean={mean} max={largest} {radii:?} inner={inner} masks={masks} xf={xf}"
                    );
                }
            }
        }
    }
}
