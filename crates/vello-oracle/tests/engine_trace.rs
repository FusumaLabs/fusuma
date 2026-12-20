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

fn report_scrolls(s: &Showcase) {
    fn walk(s: &Showcase, id: fusuma::NodeId) {
        if let Some(max) = s.tree().scroll_max(id) {
            println!(
                "scroll node={} rect={:?} max={max}",
                id.to_raw(),
                s.rect_of(id).unwrap()
            );
        }
        for child in s.tree().children(id) {
            walk(s, child);
        }
    }
    if let Some(root) = s.tree().root() {
        walk(s, root);
    }
}

fn present_texture(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    w: u32,
    h: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("profile present"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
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

// Sumie submits its draw and copy separately; Vello appends its copy to its draw encoder.
fn present_sumie(g: &Gpu, shown: &wgpu::Texture) {
    let source = g.texture(); // also flushes pending draws
    let mut encoder = g
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("profile present copy"),
        });
    encoder.copy_texture_to_texture(source.as_image_copy(), shown.as_image_copy(), source.size());
    g.queue().submit([encoder.finish()]);
}

// Outside the timed region: check the whole raw texture, including alpha, with no colour conversion.
fn assert_present_copy(g: &Gpu, shown: &wgpu::Texture) {
    let source = g.texture();
    let size = source.size();
    let stride = (size.width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let bytes = u64::from(stride) * u64::from(size.height);
    let buffer = g.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("profile copy check"),
        size: 2 * bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = g
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("profile copy check"),
        });
    for (i, texture) in [source, shown].into_iter().enumerate() {
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: bytes * i as u64,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            size,
        );
    }
    g.queue().submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
    g.device()
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    rx.recv().unwrap().unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let (a, b) = mapped.split_at(bytes as usize);
    for (a, b) in a
        .chunks_exact(stride as usize)
        .zip(b.chunks_exact(stride as usize))
    {
        assert_eq!(&a[..size.width as usize * 4], &b[..size.width as usize * 4]);
    }
    drop(mapped);
    buffer.unmap();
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
fn regression_sumie_present_copies_full_picture() {
    use fusuma::render::{Color, Rect, Renderer};
    let mut g = match Gpu::new(37, 19) {
        Ok(g) => g,
        Err(sumie::gpu::GpuError::NoAdapter)
            if std::env::var_os("SUMIE_GPU_REQUIRED").is_none() =>
        {
            eprintln!("SKIPPED: GPU adapter unavailable");
            return;
        }
        Err(e) => panic!("GPU initialization: {e}"),
    };
    g.fill_rect(Rect::new(0, 0, 37, 19), 0, Color::rgb(38, 71, 94))
        .unwrap();
    g.fill_rect(Rect::new(3, 5, 11, 7), 0, Color::rgba(191, 55, 80, 128))
        .unwrap();
    let shown = present_texture(g.device(), g.texture().format(), 37, 19);
    present_sumie(&g, &shown);
    assert_present_copy(&g, &shown);
}

// Synthetic control: the same path, opaque paint and target pixels, but either
// keep the clip open between frames or close and reconstruct it every frame.
fn fixture_clip(g: &mut Gpu) {
    fixture_clip_shifted(g, 0);
}

fn fixture_clip_shifted(g: &mut Gpu, dx: i32) {
    use fusuma::render::{PathCmd, Point, Renderer};
    let p = |x, y| Point::new(x + dx, y);
    let path = [
        PathCmd::MoveTo(p(280, 72)),
        PathCmd::LineTo(p(984, 72)),
        PathCmd::LineTo(p(992, 80)),
        PathCmd::LineTo(p(992, 545)),
        PathCmd::LineTo(p(288, 545)),
        PathCmd::LineTo(p(280, 537)),
        PathCmd::Close,
    ];
    g.save().unwrap();
    assert!(g.clip_path(&path).unwrap());
}

fn fixture_background(g: &mut Gpu) {
    use fusuma::render::{Color, Rect, Renderer};
    g.fill_rect(Rect::new(0, 0, W, H), 0, Color::rgb(20, 32, 54))
        .unwrap();
}

fn fixture_frame(g: &mut Gpu, reopen: bool) {
    use fusuma::render::{Color, Rect, Renderer};
    if reopen {
        fixture_clip(g);
    }
    g.fill_rect(Rect::new(0, 0, W, H), 0, Color::rgb(185, 71, 33))
        .unwrap();
    if reopen {
        g.restore().unwrap();
    }
}

#[test]
fn regression_persistent_and_reopened_clip_fixture_pixels_match() {
    use fusuma::render::Renderer;
    let mut g = match Gpu::new(W, H) {
        Ok(g) => g,
        Err(sumie::gpu::GpuError::NoAdapter)
            if std::env::var_os("SUMIE_GPU_REQUIRED").is_none() =>
        {
            eprintln!("SKIPPED: GPU adapter unavailable");
            return;
        }
        Err(e) => panic!("GPU initialization: {e}"),
    };
    fixture_background(&mut g);
    fixture_clip(&mut g);
    fixture_frame(&mut g, false);
    g.flush();
    #[cfg(feature = "gpu-profile")]
    let before_reuse = g.trace();
    for _ in 0..2 {
        fixture_frame(&mut g, false);
        g.flush();
    }
    #[cfg(feature = "gpu-profile")]
    assert_eq!(g.trace().clip_uploads - before_reuse.clip_uploads, 0);
    g.restore().unwrap();
    let pixels: Vec<_> = (0..H as i32)
        .flat_map(|y| (0..W as i32).map(move |x| (x, y)))
        .map(|(x, y)| g.pixel(x, y).unwrap())
        .collect();
    fixture_background(&mut g);
    #[cfg(feature = "gpu-profile")]
    let before_reopen = g.trace();
    for _ in 0..3 {
        fixture_frame(&mut g, true);
        g.flush();
    }
    #[cfg(feature = "gpu-profile")]
    {
        let after = g.trace();
        assert_eq!(after.clip_uploads - before_reopen.clip_uploads, 0);
        assert_eq!(after.clip_stage_bytes - before_reopen.clip_stage_bytes, 0);
        assert_eq!(g.clip_snapshot_bytes(), 712 * 473);
    }
    for (i, expected) in pixels.iter().enumerate() {
        assert_eq!(
            g.pixel((i as u32 % W) as i32, (i as u32 / W) as i32)
                .unwrap(),
            *expected,
            "pixel {i}"
        );
    }
}

#[test]
#[ignore = "manual paired synthetic clip lifecycle trace"]
fn profile_clip_fixture() {
    use fusuma::render::Renderer;
    let variant =
        std::env::var("ENG03_CLIP_FIXTURE").expect("ENG03_CLIP_FIXTURE=reopen, reuse or change");
    assert!(matches!(variant.as_str(), "reopen" | "reuse" | "change"));
    let reopen = variant != "reuse";
    let change = variant == "change";
    let frames = std::env::var("ENG03_FRAMES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(40)
        .max(1);
    let mut g = Gpu::new(W, H).expect("GPU adapter and device required");
    let shown = present_texture(g.device(), g.texture().format(), W, H);
    fixture_background(&mut g);
    if !reopen {
        fixture_clip(&mut g);
    }
    for i in 0..WARM {
        if change {
            fixture_background(&mut g);
            fixture_clip_shifted(&mut g, (i % 2) as i32);
        }
        fixture_frame(&mut g, reopen && !change);
        if change {
            g.restore().unwrap();
        }
        present_sumie(&g, &shown);
        g.device()
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    }
    #[cfg(feature = "gpu-profile")]
    let before = g.trace();
    let mut elapsed = Vec::new();
    let mut waits = Vec::new();
    for i in 0..frames {
        let start = Instant::now();
        if change {
            fixture_background(&mut g);
            fixture_clip_shifted(&mut g, ((i + WARM) % 2) as i32);
        }
        fixture_frame(&mut g, reopen && !change);
        if change {
            g.restore().unwrap();
        }
        present_sumie(&g, &shown);
        elapsed.push(start.elapsed().as_nanos() as u64);
        g.device()
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        waits.push(start.elapsed().as_nanos() as u64);
    }
    #[cfg(feature = "gpu-profile")]
    let after = g.trace();
    if !reopen {
        g.restore().unwrap();
    }
    assert_present_copy(&g, &shown);
    let hash = checksum(&g);
    let (median, p95) = distribution(&mut elapsed);
    let (sync, sync95) = distribution(&mut waits);
    println!(
        "fixture {variant} frames={frames} median={median} p95={p95} sync={sync} sync95={sync95} checksum={hash:016x}"
    );
    #[cfg(feature = "gpu-profile")]
    println!(
        "fixture-counters uploads={} pixels={} clip_bytes={} staged_bytes={} submits={} runs={} snapshot_bytes={}",
        after.clip_uploads - before.clip_uploads,
        after.clip_pixels - before.clip_pixels,
        after.clip_stage_bytes - before.clip_stage_bytes,
        after.staged_bytes - before.staged_bytes,
        after.draw_submits - before.draw_submits,
        after.runs - before.runs,
        g.clip_snapshot_bytes()
    );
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
    let copy_present = std::env::var("ENG03_PRESENT").is_ok_and(|v| v == "copy");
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
                    let shown = copy_present
                        .then(|| present_texture(g.device(), g.texture().format(), W, H));
                    for _ in 0..WARM {
                        s.invalidate();
                        s.frame(&mut g).unwrap();
                        if let Some(shown) = &shown {
                            present_sumie(&g, shown);
                        } else {
                            g.flush();
                        }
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
                        if let Some(shown) = &shown {
                            present_sumie(&g, shown);
                        } else {
                            g.flush();
                        }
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
                    if let Some(shown) = &shown {
                        assert_present_copy(&g, shown);
                    }
                    if std::env::var_os("ENG03_SCROLL_DIAG").is_some() {
                        report_scrolls(&s);
                    }
                    let hash = checksum(&g);
                    let (median, p95) = distribution(&mut elapsed);
                    let (sync, sync95) = distribution(&mut waits);
                    println!(
                        "trace {mode} {engine} {design} {page} {dark} {flat} decor={decor:?} median={median} p95={p95} sync={sync} sync95={sync95} checksum={hash:016x} geometry={:016x} nodes={} copy={copy_present}",
                        geometry(&s),
                        s.node_count()
                    );
                    #[cfg(feature = "gpu-profile")]
                    println!(
                        "counters submits={} runs={} bytes={} sprite={} quad={} stage={} mask={} atlas={} shader={} ramp={} cpu_callbacks={} staged_runs={} staged_pixels={} clip_uploads={} clip_pixels={} clip_stage={} path_hit={} path_miss={} path_clipped={} path_cpu={} shader_cpu={} glyph_atlas_hit={} glyph_atlas_miss={} atlas_rotations={} stage_peak={} mask_peak={} clip_snapshot_bytes={}",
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
                        after.mask_peak_bytes,
                        g.clip_snapshot_bytes()
                    );
                } else {
                    let mut v =
                        vello_oracle::gpu::new(W, H).expect("GPU adapter and device required");
                    v.set_fonts(fusuma_fonts::FontSet::default());
                    let shown =
                        v.with_scene(|g| present_texture(g.device(), g.texture().format(), W, H));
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
                        "trace {mode} {engine} {design} {page} {dark} {flat} decor={decor:?} median={median} p95={p95} sync={sync} sync95={sync95} checksum={hash:016x} geometry={:016x} nodes={} copy=true",
                        geometry(&s),
                        s.node_count()
                    );
                }
            }
        }
    }
}
