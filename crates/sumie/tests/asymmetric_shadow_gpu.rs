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
    // The current GPU has four mask layers. Five open paths take the CPU pixel fallback;
    // one and four use CPU coverage runs blended on the GPU. Each path is independently opened.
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
    for (masks, xf) in [(1, false), (4, false), (5, false), (1, true)] {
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
                {
                    let after = gpu.trace().staged_pixels;
                    if masks > 4 || xf {
                        assert!(after > before, "CPU fallback must stage pixels");
                    } else {
                        assert_eq!(after, before, "run-sink must not stage CPU pixels");
                    }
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

/// Cross the four-mask capacity in both directions in one retained frame. The
/// fifth mask excludes the final shadow; after restore the original four masks
/// must be active again, rather than a stale fifth mask or no mask at all.
#[test]
fn regression_asymmetric_shadow_mask_capacity_restore_uses_the_right_clip() {
    let mut gpu = match Gpu::new(u32::from(W), u32::from(H)) {
        Ok(g) => g,
        Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("no GPU: {e}"),
        Err(e) => {
            eprintln!("no GPU engine; skipped: {e}");
            return;
        }
    };
    let exact = gpu.blends_exactly() == Some(true);
    let mut cpu = Embedded::new(Frame32::new(W, H, vec![0; usize::from(W * H)]).unwrap());

    fn setup<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        r.clear(BG).unwrap();
        r.save().unwrap();
        r.clip(CLIP).unwrap();
        // Each non-rectangular path opens an independent mask; all three
        // witness points are strictly inside every one of these four masks.
        for i in 0..4 {
            let path = [
                PathCmd::MoveTo(Point::new(2, 2 + i)),
                PathCmd::LineTo(Point::new(62, 2)),
                PathCmd::LineTo(Point::new(62, 33 - i)),
                PathCmd::LineTo(Point::new(2, 62)),
                PathCmd::Close,
            ];
            assert!(r.clip_path(&path).unwrap());
        }
    }

    fn open_fifth<R: Renderer>(r: &mut R)
    where
        R::Error: core::fmt::Debug,
    {
        // Its lower edge slants through the clip's rows, so the mask is partial coverage there and
        // must hold a layer: a mask opaque everywhere the clip reaches takes nothing and is left
        // out (`sync_masks`), which this fixture is not about.
        let path = [
            PathCmd::MoveTo(Point::new(22, 6)),
            PathCmd::LineTo(Point::new(42, 7)),
            PathCmd::LineTo(Point::new(42, 45)),
            PathCmd::LineTo(Point::new(22, 53)),
            PathCmd::Close,
        ];
        r.save().unwrap();
        assert!(r.clip_path(&path).unwrap());
    }

    fn shadow<R: Renderer>(r: &mut R, rect: Rect)
    where
        R::Error: core::fmt::Debug,
    {
        let deep = Shadow {
            offset: (0, 0),
            blur: 0,
            spread: 50,
            color: Color::rgba(0, 0, 0, 180),
        };
        r.draw_inner_shadow(rect, Shape::Rounded([0, 6, 2, 4]), deep)
            .unwrap();
    }

    // A control without path clips proves the lower witness is inside the
    // shadow; the four-mask clip, not the box edge, must suppress it.
    let mut unclipped = Embedded::new(Frame32::new(W, H, vec![0; usize::from(W * H)]).unwrap());
    unclipped.clear(BG).unwrap();
    unclipped.clip(CLIP).unwrap();
    shadow(&mut unclipped, Rect::new(44, 16, 12, 24));
    assert_ne!(unclipped.pixel(50, 39), Some(BG));

    setup(&mut cpu);
    setup(&mut gpu);
    let rects = [
        Rect::new(10, 16, 12, 24),
        Rect::new(26, 16, 12, 24),
        Rect::new(44, 16, 12, 24),
    ];
    for (step, rect) in rects.into_iter().enumerate() {
        if step == 1 {
            open_fifth(&mut cpu);
            open_fifth(&mut gpu);
        } else if step == 2 {
            cpu.restore().unwrap();
            gpu.restore().unwrap();
        }
        // Isolate this draw's staging from earlier queued work and mask uploads.
        gpu.flush();
        #[cfg(feature = "gpu-profile")]
        let before = gpu.trace().staged_pixels;
        shadow(&mut cpu, rect);
        shadow(&mut gpu, rect);
        gpu.flush();
        #[cfg(feature = "gpu-profile")]
        {
            let after = gpu.trace().staged_pixels;
            if step == 1 {
                assert!(after > before, "fifth mask must use CPU pixel fallback");
            } else {
                assert_eq!(
                    after, before,
                    "four masks must use the run sink at step {step}"
                );
            }
        }
        let x = [16, 32, 50][step];
        assert_ne!(cpu.pixel(x, 25), Some(BG), "CPU witness at step {step}");
        assert_ne!(gpu.pixel(x, 25), Some(BG), "GPU witness at step {step}");
        if step == 1 {
            assert_eq!(cpu.pixel(50, 25), Some(BG));
            assert_eq!(gpu.pixel(50, 25), Some(BG));
        } else if step == 2 {
            assert_eq!(cpu.pixel(50, 39), Some(BG), "CPU restored mask edge");
            assert_eq!(gpu.pixel(50, 39), Some(BG), "GPU restored mask edge");
        }
    }
    cpu.restore().unwrap();
    gpu.restore().unwrap();
    gpu.flush();

    let mut total = 0u64;
    let mut largest = 0u8;
    for y in 0..i32::from(H) {
        for x in 0..i32::from(W) {
            let (a, b) = (gpu.pixel(x, y).unwrap(), cpu.pixel(x, y).unwrap());
            if !CLIP.contains(Point::new(x, y)) {
                assert_eq!(a, BG, "GPU wrote outside the parent clip at ({x},{y})");
            }
            for (a, b) in [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)] {
                let d = a.abs_diff(b);
                total += u64::from(d);
                largest = largest.max(d);
            }
        }
    }
    if exact {
        assert_eq!(largest, 0);
    } else {
        let mean = total as f64 / f64::from(u32::from(W) * u32::from(H) * 4);
        assert!(mean < 0.5, "mean={mean} max={largest}");
    }
}
