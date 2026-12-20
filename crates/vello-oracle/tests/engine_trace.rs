#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]
//! Frame-boundary diagnostics. Run isolated engine processes in alternating order; see ENGINE-COMPARISON.md.
use fusuma::render::Probe;
use fusuma::sumie::{Embedded, Frame32};
use fusuma_gallery::{Msg, Showcase};
use std::time::Instant;
use sumie::gpu::{Gpu, wgpu};

type Cpu = Embedded<Frame32<Vec<u32>>, Vec<u32>>;
const W: u32 = 1024;
const H: u32 = 600;
const WARM: usize = 6;

fn distribution(samples: &mut [u64]) -> (u64, u64) {
    samples.sort_unstable();
    (
        samples[samples.len() / 2],
        samples[samples.len() * 95 / 100],
    )
}

fn scene(design: u8, page: &str, dark: bool, flat: bool) -> Showcase {
    let mut s = Showcase::new(W, H);
    s.set_design(design);
    s.set_start(Some(page), Some(dark), None, true, false);
    assert!(s.has_page(page), "missing page {page}");
    if flat {
        s.send(Msg::Patterns(1));
    }
    s
}

// Hash every laid-out node, not only visible pixels. The isolated-pattern experiment
// must keep the same tree and rectangles when only paint calls are suppressed.
fn geometry(s: &Showcase) -> u64 {
    fn walk(s: &Showcase, id: fusuma::NodeId, hash: &mut u64) {
        let rect = s.rect_of(id).expect("laid-out node");
        for v in [id.to_raw(), rect.x as u32, rect.y as u32, rect.w, rect.h] {
            *hash = hash.wrapping_mul(65599).wrapping_add(u64::from(v));
        }
        for child in s.tree().children(id) {
            walk(s, child, hash);
        }
    }
    let mut hash = 0;
    if let Some(root) = s.tree().root() {
        walk(s, root, &mut hash);
    }
    hash
}

fn checksum(r: &dyn Probe) -> u64 {
    let mut sum = 0u64;
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            let c = r.pixel(x, y).unwrap();
            sum = sum
                .wrapping_mul(65599)
                .wrapping_add(u64::from(u32::from_be_bytes([c.r, c.g, c.b, c.a])));
        }
    }
    sum
}

#[test]
fn regression_trace_geometry_distinguishes_pages_and_is_repeatable() {
    let n = (W * H) as usize;
    let mut r: Cpu = Embedded::with_layers(
        Frame32::new(W as u16, H as u16, vec![0; n]).unwrap(),
        vec![0; n * 2],
    );
    r.set_run_time_text(true);
    let mut list = scene(1, "List", true, false);
    list.frame(&mut r).unwrap();
    let first = geometry(&list);
    assert_ne!(first, 0);
    list.invalidate();
    list.frame(&mut r).unwrap();
    assert_eq!(geometry(&list), first);
    let width = W - 100;
    let mut narrower = Showcase::new(width, H);
    narrower.set_design(1);
    narrower.set_start(Some("List"), Some(true), None, true, false);
    let mut narrow_r: Cpu = Embedded::with_layers(
        Frame32::new(width as u16, H as u16, vec![0; (width * H) as usize]).unwrap(),
        vec![0; (width * H * 2) as usize],
    );
    narrow_r.set_run_time_text(true);
    narrower.frame(&mut narrow_r).unwrap();
    assert_eq!(narrower.node_count(), list.node_count());
    assert_ne!(geometry(&narrower), first);
    let mut data = scene(1, "Data", true, false);
    data.frame(&mut r).unwrap();
    assert_ne!(geometry(&data), first);
}

#[test]
#[ignore = "manual paired gallery trace"]
fn profile_gallery() {
    let engine = std::env::var("ENG03_ENGINE").expect("ENG03_ENGINE=sumie or vello");
    let mode = std::env::var("ENG03_MODE").expect("ENG03_MODE=cpu or gpu");
    assert!(matches!(engine.as_str(), "sumie" | "vello"));
    assert!(matches!(mode.as_str(), "cpu" | "gpu"));
    let frames = std::env::var("ENG03_FRAMES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(40)
        .max(1);
    let selected = std::env::var("ENG03_CASE").ok();
    for (design, page) in [(0, "Data"), (1, "Data"), (1, "Charts"), (1, "List")] {
        for dark in [true, false] {
            for flat in [false, true] {
                if selected
                    .as_ref()
                    .is_some_and(|v| *v != format!("{design}/{page}/{dark}/{flat}"))
                {
                    continue;
                }
                // Fusuma's Data is not a decor control; its pattern toggle still gives a matched control.
                let mut s = scene(design, page, dark, flat);
                let decor = (s.theme().decor.hatch, s.theme().decor.dots);
                let mut elapsed = Vec::new();
                let mut waits = Vec::new();
                if mode == "cpu" {
                    let n = (W * H) as usize;
                    let mut a: Cpu = Embedded::with_layers(
                        Frame32::new(W as u16, H as u16, vec![0; n]).unwrap(),
                        vec![0; n * 2],
                    );
                    a.set_run_time_text(true);
                    let mut b = vello_oracle::new(W, H).unwrap();
                    b.set_fonts(fusuma_fonts::FontSet::default());
                    for i in 0..WARM + frames {
                        s.invalidate();
                        let start = Instant::now();
                        if engine == "sumie" {
                            s.frame(&mut a).unwrap();
                            assert!(a.pixel(0, 0).is_some());
                        } else {
                            s.frame(&mut b).unwrap();
                            assert!(b.pixel(0, 0).is_some());
                        }
                        let time = start.elapsed().as_nanos() as u64;
                        if i >= WARM {
                            elapsed.push(time);
                        }
                    }
                    let hash = if engine == "sumie" {
                        checksum(&a)
                    } else {
                        checksum(&b)
                    };
                    let (median, p95) = distribution(&mut elapsed);
                    println!(
                        "trace {mode} {engine} {design} {page} {dark} {flat} decor={decor:?} median={median} p95={p95} checksum={hash:016x} geometry={:016x} nodes={}",
                        geometry(&s),
                        s.node_count()
                    );
                } else if engine == "sumie" {
                    let mut g = Gpu::new(W, H).expect("GPU adapter and device required");
                    for _ in 0..WARM {
                        s.invalidate();
                        s.frame(&mut g).unwrap();
                        g.flush();
                        g.device()
                            .poll(wgpu::PollType::wait_indefinitely())
                            .unwrap();
                    }
                    #[cfg(feature = "gpu-profile")]
                    let before = g.trace();
                    #[cfg(feature = "gpu-profile")]
                    let sent = g.sent();
                    for _ in 0..frames {
                        s.invalidate();
                        let start = Instant::now();
                        s.frame(&mut g).unwrap();
                        g.flush();
                        let submit = start.elapsed().as_nanos() as u64;
                        g.device()
                            .poll(wgpu::PollType::wait_indefinitely())
                            .unwrap();
                        elapsed.push(submit);
                        waits.push(start.elapsed().as_nanos() as u64);
                    }
                    #[cfg(feature = "gpu-profile")]
                    let after = g.trace();
                    #[cfg(feature = "gpu-profile")]
                    let bytes = g.sent() - sent;
                    #[cfg(feature = "gpu-profile")]
                    assert_eq!(
                        bytes,
                        (after.sprite_bytes - before.sprite_bytes)
                            + (after.quad_bytes - before.quad_bytes)
                            + (after.staged_bytes - before.staged_bytes)
                            + (after.mask_bytes - before.mask_bytes)
                            + (after.atlas_bytes - before.atlas_bytes)
                            + (after.shader_bytes - before.shader_bytes)
                            + (after.ramp_bytes - before.ramp_bytes)
                    );
                    let hash = checksum(&g);
                    let (median, p95) = distribution(&mut elapsed);
                    let (sync, sync95) = distribution(&mut waits);
                    println!(
                        "trace {mode} {engine} {design} {page} {dark} {flat} decor={decor:?} median={median} p95={p95} sync={sync} sync95={sync95} checksum={hash:016x}"
                    );
                    #[cfg(feature = "gpu-profile")]
                    println!(
                        "counters submits={} runs={} bytes={} sprite={} quad={} stage={} mask={} atlas={} shader={} ramp={} cpu_callbacks={} staged_runs={} staged_pixels={} clip_uploads={} clip_pixels={} clip_stage={} path_hit={} path_miss={} path_clipped={} path_cpu={} shader_cpu={} glyph_atlas_hit={} glyph_atlas_miss={} atlas_rotations={} stage_peak={} mask_peak={}",
                        after.draw_submits - before.draw_submits,
                        after.runs - before.runs,
                        bytes,
                        after.sprite_bytes - before.sprite_bytes,
                        after.quad_bytes - before.quad_bytes,
                        after.staged_bytes - before.staged_bytes,
                        after.mask_bytes - before.mask_bytes,
                        after.atlas_bytes - before.atlas_bytes,
                        after.shader_bytes - before.shader_bytes,
                        after.ramp_bytes - before.ramp_bytes,
                        after.cpu_callbacks - before.cpu_callbacks,
                        after.staged_runs - before.staged_runs,
                        after.staged_pixels - before.staged_pixels,
                        after.clip_uploads - before.clip_uploads,
                        after.clip_pixels - before.clip_pixels,
                        after.clip_stage_bytes - before.clip_stage_bytes,
                        after.path_hits - before.path_hits,
                        after.path_misses - before.path_misses,
                        after.path_clipped - before.path_clipped,
                        after.path_cpu_fallbacks - before.path_cpu_fallbacks,
                        after.shader_cpu_fallbacks - before.shader_cpu_fallbacks,
                        after.glyph_atlas_hits - before.glyph_atlas_hits,
                        after.glyph_atlas_misses - before.glyph_atlas_misses,
                        after.atlas_rotations - before.atlas_rotations,
                        after.staged_peak_bytes,
                        after.mask_peak_bytes
                    );
                } else {
                    let mut v =
                        vello_oracle::gpu::new(W, H).expect("GPU adapter and device required");
                    v.set_fonts(fusuma_fonts::FontSet::default());
                    let shown = v.with_scene(|g| {
                        g.device().create_texture(&wgpu::TextureDescriptor {
                            label: Some("profile present"),
                            size: wgpu::Extent3d {
                                width: W,
                                height: H,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: g.texture().format(),
                            usage: wgpu::TextureUsages::COPY_DST,
                            view_formats: &[],
                        })
                    });
                    let device = v.with_scene(|g| g.device().clone());
                    for i in 0..WARM + frames {
                        s.invalidate();
                        let start = Instant::now();
                        s.frame(&mut v).unwrap();
                        v.with_scene(|g| g.present(&shown));
                        let submit = start.elapsed().as_nanos() as u64;
                        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                        if i >= WARM {
                            elapsed.push(submit);
                            waits.push(start.elapsed().as_nanos() as u64);
                        }
                    }
                    // Present does not refresh the CPU copy: render once separately for a checksum, outside timings.
                    s.invalidate();
                    s.frame(&mut v).unwrap();
                    let hash = checksum(&v);
                    let (median, p95) = distribution(&mut elapsed);
                    let (sync, sync95) = distribution(&mut waits);
                    println!(
                        "trace {mode} {engine} {design} {page} {dark} {flat} decor={decor:?} median={median} p95={p95} sync={sync} sync95={sync95} checksum={hash:016x}"
                    );
                }
            }
        }
    }
}
