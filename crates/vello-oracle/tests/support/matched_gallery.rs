//! Controlled, matched-output gallery timing. This is not a physical presentation test.
//!
//! Requires a checked Vello draw-only submission method (`GpuScene::submit_checked`):
//! `present_checked` adds a copy, and `pixels` includes CPU readback, so neither is a
//! valid native-target timing. Run only after the typography oracle is qualified.
//! Record exact source, dirty state, toolchain, host and raw output externally.
//! Samples are successive frames, not independent process runs; repeat on isolated
//! workers before comparing distributions. This does not measure a swapchain or display.

use super::{Gpu, Metrics, Showcase, wgpu};
use std::time::Instant;

#[path = "matched_host.rs"]
mod matched_host;
#[path = "matched_stats.rs"]
mod matched_stats;
#[path = "matched_timestamp.rs"]
mod matched_timestamp;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 600;
const WARM: usize = 6;

fn showcase(design: u8, dark: bool, page: &str) -> Showcase {
    let mut scene = Showcase::new(WIDTH, HEIGHT);
    scene.set_design(design);
    scene.set_start(Some(page), Some(dark), None, true, false);
    scene
}

fn shown(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("matched gallery presentation copy"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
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

// Both engines use this exact external copy, in its own queue submission. This
// is not Vello's integrated present_checked path, which appends its copy to
// the draw encoder; report that difference instead of calling it a window.
fn copy(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: &wgpu::Texture,
    target: &wgpu::Texture,
) {
    assert_eq!(source.format(), target.format());
    assert_eq!(source.size(), target.size());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("matched gallery external copy"),
    });
    encoder.copy_texture_to_texture(
        source.as_image_copy(),
        target.as_image_copy(),
        source.size(),
    );
    queue.submit([encoder.finish()]);
}

// Read actual GPU textures, not Vello's cached CPU image. It also proves each
// external presentation copy preserved every byte, including alpha.
fn pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: [&wgpu::Texture; 4],
) -> Vec<Vec<u8>> {
    let stride = (WIDTH * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let bytes = u64::from(stride) * u64::from(HEIGHT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("matched gallery pixel gate"),
        size: 4 * bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("matched gallery readback"),
    });
    for (i, texture) in textures.iter().enumerate() {
        assert!(
            matches!(
                texture.format(),
                wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
            ),
            "unexpected presentation format {:?}",
            texture.format()
        );
        assert_eq!((texture.width(), texture.height()), (WIDTH, HEIGHT));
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
            texture.size(),
        );
    }
    queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            sender.send(result).expect("readback receiver");
        });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("pixel gate GPU completion");
    receiver
        .recv()
        .expect("readback callback")
        .expect("readback mapping");
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .expect("mapped readback");
    let formats: Vec<wgpu::TextureFormat> = textures.iter().map(|t| t.format()).collect();
    let result = mapped
        .chunks_exact(bytes as usize)
        .enumerate()
        .map(|(i, image)| as_rgba(image, stride as usize, formats[i]))
        .collect();
    drop(mapped);
    buffer.unmap();
    result
}

/// Present a copied image as RGBA for comparison.
///
/// A `Bgra8Unorm` copy reports its channels as B, G, R, A; the pixel gate compares every
/// engine's bytes as R, G, B, A, so those two channels swap on the way out and nothing else
/// changes. Reading a BGRA copy as if it were RGBA is what made earlier matched runs disagree
/// on color while agreeing on layout.
fn as_rgba(image: &[u8], stride: usize, format: wgpu::TextureFormat) -> Vec<u8> {
    let bgra = format == wgpu::TextureFormat::Bgra8Unorm;
    let row_bytes = WIDTH as usize * 4;
    let mut out = Vec::with_capacity(row_bytes * HEIGHT as usize);
    for row in image.chunks_exact(stride) {
        for pixel in row[..row_bytes].as_chunks::<4>().0 {
            if bgra {
                out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
            } else {
                out.extend_from_slice(pixel);
            }
        }
    }
    out
}

fn gate(images: &[Vec<u8>], case: &str) {
    use fusuma::render::Color;
    assert_eq!(images.len(), 4);
    assert_eq!(images[0], images[1], "Sumie external copy differs: {case}");
    assert_eq!(images[2], images[3], "Vello external copy differs: {case}");
    let mut metrics = Metrics::new(WIDTH, HEIGHT);
    for (i, (a, b)) in images[0]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(images[2].as_chunks::<4>().0)
        .enumerate()
    {
        assert_eq!(a[3], 255, "Sumie alpha: {case} pixel {i}");
        assert_eq!(b[3], 255, "Vello alpha: {case} pixel {i}");
        metrics.add(
            i as u32 % WIDTH,
            i as u32 / WIDTH,
            Color::rgba(a[0], a[1], a[2], a[3]),
            Color::rgba(b[0], b[1], b[2], b[3]),
        );
    }
    assert!(
        metrics.rgb_mean() < 2.0 && metrics.local_ok() && metrics.alpha_max == 0,
        "pixel gate {case}: mean {}, worst tile {}, >10 {}, alpha max {}",
        metrics.rgb_mean(),
        metrics.worst_tile_mean(),
        metrics.rgb_over_10,
        metrics.alpha_max
    );
}

// ABBA balances first/second position; mode first position is swapped too.
use matched_stats::engine_order;

#[test]
#[ignore = "manual matched gallery timing; requires qualified typography oracle and GPU"]
fn matched_gallery_native_and_external_copy() {
    let samples = std::env::var("PERF02_FRAMES")
        .expect("set PERF02_FRAMES to at least 1000")
        .parse::<usize>()
        .expect("PERF02_FRAMES must be a positive integer");
    assert!(
        samples >= 1000 && samples.is_multiple_of(4),
        "at least 1000 samples, divisible by four"
    );
    let selected = std::env::var("PERF02_CASE").ok();
    run_gallery(Some(samples), selected.as_deref());
}

#[test]
#[ignore = "manual full-gallery pixel check on the matched GPU paths"]
fn matched_gallery_pixels_all_pages() {
    run_gallery(None, None);
}

fn run_gallery(samples: Option<usize>, selected: Option<&str>) {
    let trace = std::env::var_os("PERF02_TRACE_CHARTS").is_some_and(|value| value == "1");
    let mut g = Gpu::new(WIDTH, HEIGHT).expect("GPU adapter and device required");
    let device = g.device().clone();
    let queue = g.queue().clone();
    g.set_fonts(fusuma_fonts::FontSet::default());
    let mut v = vello_oracle::gpu::from_device(device.clone(), queue.clone(), WIDTH, HEIGHT)
        .expect("Vello oracle on the same device and queue");
    v.set_fonts(fusuma_fonts::FontSet::default());
    // Each copy target keeps the format of the surface it receives: Sumie's external
    // target is BGRA and Vello's is RGBA, so a fixed format would refuse the copy.
    let sumie_format = g.texture().format();
    let vello_format = v.with_scene(|scene| scene.texture().format());
    eprintln!(
        "PERF02_ADAPTER={:?} targets=sumie:{sumie_format:?},vello:{vello_format:?} extent={WIDTH}x{HEIGHT} samples={samples:?} warm={WARM}",
        device.adapter_info()
    );
    eprintln!(
        "PERF02_BOUNDARIES=cpu_scene_plus_submit,wait_after_submit,total_completed; copy=separate_external_copy_for_both; NOT actual presentation"
    );
    let sumie_shown = shown(&device, sumie_format);
    let vello_shown = shown(&device, vello_format);
    let mut cases = 0;
    for design in [0u8, 1] {
        for dark in [true, false] {
            for page in Showcase::page_names() {
                let case = format!("{design}/{dark}/{page}");
                if selected.is_some_and(|s| s != case) {
                    continue;
                }
                let (mut a, mut b) = (showcase(design, dark, page), showcase(design, dark, page));
                if !a.has_page(page) {
                    assert!(!b.has_page(page));
                    continue;
                }
                assert!(b.has_page(page));
                cases += 1;
                // The two native textures and both actual copy targets are checked
                // before *any* measurements for this case. No adapter skip is accepted.
                a.frame(&mut g).expect("Sumie gate frame");
                g.flush();
                b.frame(&mut v).expect("Vello gate frame");
                v.with_scene(|scene| scene.submit_checked().expect("Vello native submit"));
                let vt = v.with_scene(|scene| scene.texture().clone());
                let gt = g.texture().clone();
                copy(&device, &queue, &gt, &sumie_shown);
                copy(&device, &queue, &vt, &vello_shown);
                gate(
                    &pixels(&device, &queue, [&gt, &sumie_shown, &vt, &vello_shown]),
                    &case,
                );
                g.status().expect("GPU failed during gate");
                eprintln!("PERF02_GATE_PASS case={case}");
                let Some(samples) = samples else { continue };
                let chart_trace = trace && page == "Charts";
                let mut chart_samples = Vec::new();
                let mut observations: [[Vec<[u64; 3]>; 2]; 2] =
                    std::array::from_fn(|_| std::array::from_fn(|_| Vec::new()));
                for i in 0..(WARM + samples) {
                    for mode in if i % 2 == 0 { [0, 1] } else { [1, 0] } {
                        for engine in engine_order(i) {
                            if engine == 0 {
                                a.invalidate();
                            } else {
                                b.invalidate();
                            }
                            let started = Instant::now();
                            let scene_elapsed;
                            let draw_elapsed;
                            if engine == 0 {
                                a.frame(&mut g).expect("Sumie frame");
                                scene_elapsed = chart_trace.then(|| started.elapsed());
                                g.flush();
                                draw_elapsed = chart_trace.then(|| started.elapsed());
                                if mode == 1 {
                                    copy(&device, &queue, g.texture(), &sumie_shown);
                                }
                            } else {
                                b.frame(&mut v).expect("Vello frame");
                                scene_elapsed = chart_trace.then(|| started.elapsed());
                                draw_elapsed = v.with_scene(|scene| {
                                    scene.submit_checked().expect("Vello native submit");
                                    let draw_elapsed = chart_trace.then(|| started.elapsed());
                                    if mode == 1 {
                                        copy(&device, &queue, scene.texture(), &vello_shown);
                                    }
                                    draw_elapsed
                                });
                            }
                            let submitted = started.elapsed();
                            device
                                .poll(wgpu::PollType::wait_indefinitely())
                                .expect("GPU completion");
                            let total = started.elapsed();
                            if i >= WARM {
                                if let (Some(scene), Some(draw)) = (scene_elapsed, draw_elapsed) {
                                    chart_samples.push((
                                        mode,
                                        engine,
                                        i - WARM,
                                        [
                                            scene.as_nanos(),
                                            draw.saturating_sub(scene).as_nanos(),
                                            submitted.saturating_sub(draw).as_nanos(),
                                            total.saturating_sub(submitted).as_nanos(),
                                        ],
                                    ));
                                }
                                observations[mode][engine].push([
                                    submitted.as_nanos().try_into().expect("submit ns overflow"),
                                    total
                                        .saturating_sub(submitted)
                                        .as_nanos()
                                        .try_into()
                                        .expect("wait ns overflow"),
                                    total.as_nanos().try_into().expect("total ns overflow"),
                                ]);
                            }
                        }
                    }
                }
                g.status().expect("GPU failed while timing");
                // These are host call boundaries, not exclusive GPU execution intervals.
                for (mode, engine, sample, [frame, flush, after, wait]) in chart_samples {
                    println!(
                        "PERF02_CHART_HOST case={case} mode={mode} engine={engine} sample={sample} frame_call_ns={frame} final_flush_ns={flush} after_flush_ns={after} completion_wait_ns={wait}"
                    );
                }
                // Both copies reflect their latest copied frame; ensure outputs have
                // remained correct after alternating both modes and engines.
                let vt = v.with_scene(|scene| scene.texture().clone());
                let gt = g.texture().clone();
                copy(&device, &queue, &gt, &sumie_shown);
                copy(&device, &queue, &vt, &vello_shown);
                gate(
                    &pixels(&device, &queue, [&gt, &sumie_shown, &vt, &vello_shown]),
                    &case,
                );
                for (mode, engines) in observations.iter().enumerate() {
                    for (engine, frames) in engines.iter().enumerate() {
                        assert_eq!(frames.len(), samples);
                        for (i, sample) in frames.iter().enumerate() {
                            let cycle = i + WARM;
                            let engine_position = usize::from(engine_order(cycle)[0] != engine);
                            let mode_position = usize::from(cycle % 2 != mode);
                            println!(
                                "PERF02_RAW case={case} mode={} engine={} sample={i} cycle={cycle} mode_position={mode_position} engine_position={engine_position} submit_ns={} wait_ns={} total_ns={}",
                                ["native", "copy"][mode],
                                ["sumie", "vello"][engine],
                                sample[0],
                                sample[1],
                                sample[2]
                            );
                        }
                        for (boundary, index) in [("submit", 0), ("wait", 1), ("total", 2)] {
                            let data: Vec<_> = frames.iter().map(|sample| sample[index]).collect();
                            let [p50, p95, p99] =
                                matched_stats::percentiles(&data).expect("sufficient samples");
                            println!(
                                "PERF02_STATS case={case} mode={} engine={} boundary={boundary} n={} p50_ns={p50} p95_ns={p95} p99_ns={p99}",
                                ["native", "copy"][mode],
                                ["sumie", "vello"][engine],
                                data.len()
                            );
                        }
                    }
                }
                eprintln!("PERF02_CASE_PASS case={case}");
            }
        }
    }
    assert!(cases > 0, "no gallery case selected");
    eprintln!("PERF02_RESULT=PASS cases={cases}");
}

use matched_host::{host_intervals, host_report_stats, host_sample_count_valid};

/// Separate matched external-copy diagnostic. These intervals are host calls,
/// not GPU execution time: renderer-internal submissions remain opaque. Copy
/// recording includes encoder creation, copy encoding, and `finish`.
#[test]
#[ignore = "manual matched Charts host boundaries; requires exclusive GPU"]
fn charts_external_copy_host_intervals() {
    let samples = std::env::var("PERF02_HOST_FRAMES")
        .expect("set PERF02_HOST_FRAMES to at least 1000")
        .parse::<usize>()
        .expect("PERF02_HOST_FRAMES must be a positive integer");
    let smoke = std::env::var_os("PERF02_HOST_SMOKE").is_some_and(|v| v == "1");
    assert!(
        host_sample_count_valid(samples, smoke),
        "at least 1000 frames, divisible by four; explicit smoke requires exactly four"
    );
    let selected =
        std::env::var("PERF02_CASE").expect("set PERF02_CASE to 0/false/Charts or 1/false/Charts");
    let design = match selected.as_str() {
        "0/false/Charts" => 0,
        "1/false/Charts" => 1,
        _ => panic!("host diagnostic requires one of the two light Charts cases"),
    };
    let mut g = Gpu::new(WIDTH, HEIGHT).expect("GPU adapter and device required");
    let device = g.device().clone();
    let queue = g.queue().clone();
    g.set_fonts(fusuma_fonts::FontSet::default());
    let mut v = vello_oracle::gpu::from_device(device.clone(), queue.clone(), WIDTH, HEIGHT)
        .expect("Vello oracle on the same device and queue");
    v.set_fonts(fusuma_fonts::FontSet::default());
    let (mut a, mut b) = (
        showcase(design, false, "Charts"),
        showcase(design, false, "Charts"),
    );
    assert!(a.has_page("Charts") && b.has_page("Charts"));
    let sumie_shown = shown(&device, g.texture().format());
    let vello_shown = shown(&device, v.with_scene(|scene| scene.texture().format()));
    a.frame(&mut g).expect("Sumie gate frame");
    g.flush();
    b.frame(&mut v).expect("Vello gate frame");
    v.with_scene(|scene| scene.submit_checked().expect("Vello gate submit"));
    let gt = g.texture().clone();
    let vt = v.with_scene(|scene| scene.texture().clone());
    copy(&device, &queue, &gt, &sumie_shown);
    copy(&device, &queue, &vt, &vello_shown);
    gate(
        &pixels(&device, &queue, [&gt, &sumie_shown, &vt, &vello_shown]),
        &selected,
    );
    g.status().expect("GPU failed during gate");
    eprintln!(
        "PERF02_HOST_INFO case={selected} adapter={:?} n={samples} smoke={smoke} warm={WARM} mode=external_copy order=abba boundaries=host_only internal_submissions=opaque pixel_gate=before_and_after not_physical_presentation",
        device.adapter_info()
    );
    let mut observations: [Vec<[u64; 5]>; 2] = std::array::from_fn(|_| Vec::new());
    let cycles = WARM.checked_add(samples).expect("frame count overflow");
    for cycle in 0..cycles {
        for engine in engine_order(cycle) {
            if engine == 0 {
                a.invalidate();
            } else {
                b.invalidate();
            }
            let start = Instant::now();
            let elapsed = || {
                Instant::now()
                    .checked_duration_since(start)
                    .expect("host monotonic clock")
            };
            let (scene_done, flush_done, texture) = if engine == 0 {
                a.frame(&mut g).expect("Sumie frame");
                let scene_done = elapsed();
                g.flush();
                let flush_done = elapsed();
                (scene_done, flush_done, g.texture().clone())
            } else {
                b.frame(&mut v).expect("Vello frame");
                let scene_done = elapsed();
                let (flush_done, texture) = v.with_scene(|scene| {
                    scene.submit_checked().expect("Vello final flush");
                    (elapsed(), scene.texture().clone())
                });
                (scene_done, flush_done, texture)
            };
            let target = if engine == 0 {
                &sumie_shown
            } else {
                &vello_shown
            };
            assert_eq!(texture.format(), target.format());
            assert_eq!(texture.size(), target.size());
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("matched Charts host diagnostic copy"),
            });
            encoder.copy_texture_to_texture(
                texture.as_image_copy(),
                target.as_image_copy(),
                texture.size(),
            );
            let command = encoder.finish();
            let copy_done = elapsed();
            queue.submit([command]);
            let submit_done = elapsed();
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("GPU completion");
            let wait_done = elapsed();
            let intervals = host_intervals([
                std::time::Duration::ZERO,
                scene_done,
                flush_done,
                copy_done,
                submit_done,
                wait_done,
            ])
            .expect("ordered host intervals must fit u64 nanoseconds");
            if cycle >= WARM {
                observations[engine].push(intervals);
            }
        }
    }
    g.status().expect("GPU failed while timing");
    let gt = g.texture().clone();
    let vt = v.with_scene(|scene| scene.texture().clone());
    copy(&device, &queue, &gt, &sumie_shown);
    copy(&device, &queue, &vt, &vello_shown);
    gate(
        &pixels(&device, &queue, [&gt, &sumie_shown, &vt, &vello_shown]),
        &selected,
    );
    for (engine, frames) in observations.iter().enumerate() {
        assert_eq!(frames.len(), samples);
        for (i, frame) in frames.iter().enumerate() {
            let cycle = i + WARM;
            let position = usize::from(engine_order(cycle)[0] != engine);
            println!(
                "PERF02_HOST_RAW case={selected} engine={} sample={i} cycle={cycle} engine_position={position} scene_ns={} final_flush_ns={} copy_record_ns={} copy_submit_ns={} blocking_completion_ns={}",
                ["sumie", "vello"][engine],
                frame[0],
                frame[1],
                frame[2],
                frame[3],
                frame[4]
            );
        }
        if host_report_stats(smoke) {
            for (boundary, index) in [
                ("scene", 0),
                ("final_flush", 1),
                ("copy_record", 2),
                ("copy_submit", 3),
                ("blocking_completion", 4),
            ] {
                let data: Vec<_> = frames.iter().map(|sample| sample[index]).collect();
                let [p50, p95, p99] =
                    matched_stats::percentiles(&data).expect("sufficient samples");
                println!(
                    "PERF02_HOST_STATS case={selected} engine={} boundary={boundary} n={} p50_ns={p50} p95_ns={p95} p99_ns={p99}",
                    ["sumie", "vello"][engine],
                    data.len()
                );
            }
        }
    }
    eprintln!("PERF02_HOST_RESULT=PASS case={selected} smoke={smoke} pixel_gate=before_and_after");
}

// These are a separate experiment, not the measurement in `run_gallery`.
// Both policies register the same queue-completion callback after submitting
// the same work. Only the mechanism that drives that callback differs.
fn completion_policy_order(cycle: usize, mode: usize, engine: usize) -> [usize; 2] {
    engine_order(cycle + mode + 2 * engine)
}

fn await_completion(device: &wgpu::Device, queue: &wgpu::Queue, policy: usize) -> u64 {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Duration;

    let done = Arc::new(AtomicBool::new(false));
    let completed = Arc::clone(&done);
    queue.on_submitted_work_done(move || completed.store(true, Ordering::Release));
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut polls = 0u64;
    while !done.load(Ordering::Acquire) {
        let poll = match policy {
            0 => wgpu::PollType::wait_indefinitely(),
            1 => wgpu::PollType::Poll,
            _ => unreachable!("unknown completion policy"),
        };
        device.poll(poll).expect("completion policy device poll");
        polls += 1;
        if policy == 1 && !done.load(Ordering::Acquire) {
            // Deliberately give other host threads a chance; this is a policy
            // intervention, not an estimate of GPU execution time.
            std::thread::yield_now();
            if polls.is_multiple_of(1024) {
                assert!(Instant::now() < deadline, "completion callback timed out");
            }
        }
    }
    polls
}

#[test]
#[ignore = "manual paired Charts completion policy A/B; requires exclusive GPU"]
fn charts_completion_policy_ab() {
    let samples = std::env::var("PERF02_COMPLETION_FRAMES")
        .expect("set PERF02_COMPLETION_FRAMES to at least 1000")
        .parse::<usize>()
        .expect("PERF02_COMPLETION_FRAMES must be a positive integer");
    let smoke = std::env::var_os("PERF02_COMPLETION_SMOKE").is_some_and(|v| v == "1");
    assert!(
        samples.is_multiple_of(4) && samples >= if smoke { 4 } else { 1000 },
        "at least 1000 frames (4 for explicit smoke), divisible by four"
    );
    let selected =
        std::env::var("PERF02_CASE").expect("set PERF02_CASE to 0/false/Charts or 1/false/Charts");
    let design = match selected.as_str() {
        "0/false/Charts" => 0,
        "1/false/Charts" => 1,
        _ => panic!("completion A/B requires one of the two light Charts cases"),
    };
    let mut g = Gpu::new(WIDTH, HEIGHT).expect("GPU adapter and device required");
    let device = g.device().clone();
    let queue = g.queue().clone();
    g.set_fonts(fusuma_fonts::FontSet::default());
    let mut v = vello_oracle::gpu::from_device(device.clone(), queue.clone(), WIDTH, HEIGHT)
        .expect("Vello oracle on the same device and queue");
    v.set_fonts(fusuma_fonts::FontSet::default());
    let (mut a, mut b) = (
        showcase(design, false, "Charts"),
        showcase(design, false, "Charts"),
    );
    assert!(a.has_page("Charts") && b.has_page("Charts"));
    let sumie_shown = shown(&device, g.texture().format());
    let vello_shown = shown(&device, v.with_scene(|scene| scene.texture().format()));
    a.frame(&mut g).expect("Sumie gate frame");
    g.flush();
    b.frame(&mut v).expect("Vello gate frame");
    v.with_scene(|scene| scene.submit_checked().expect("Vello gate submit"));
    let gt = g.texture().clone();
    let vt = v.with_scene(|scene| scene.texture().clone());
    copy(&device, &queue, &gt, &sumie_shown);
    copy(&device, &queue, &vt, &vello_shown);
    gate(
        &pixels(&device, &queue, [&gt, &sumie_shown, &vt, &vello_shown]),
        &selected,
    );
    g.status().expect("GPU failed during gate");
    eprintln!(
        "PERF02_COMPLETION_INFO case={selected} adapter={:?} n={samples} smoke={smoke} warm={WARM} policies=wait_indefinitely,poll_yield callback=queue_completion both_arms_callback=true no_extra_submits=true not_physical_presentation",
        device.adapter_info()
    );
    let mut observations: [[[Vec<[u64; 4]>; 2]; 2]; 2] =
        std::array::from_fn(|_| std::array::from_fn(|_| std::array::from_fn(|_| Vec::new())));
    for i in 0..(WARM + samples) {
        for mode in if i % 2 == 0 { [0, 1] } else { [1, 0] } {
            for engine in engine_order(i) {
                for policy in completion_policy_order(i, mode, engine) {
                    if engine == 0 {
                        a.invalidate();
                    } else {
                        b.invalidate();
                    }
                    let started = Instant::now();
                    if engine == 0 {
                        a.frame(&mut g).expect("Sumie frame");
                        g.flush();
                        if mode == 1 {
                            copy(&device, &queue, g.texture(), &sumie_shown);
                        }
                    } else {
                        b.frame(&mut v).expect("Vello frame");
                        v.with_scene(|scene| {
                            scene.submit_checked().expect("Vello native submit");
                            if mode == 1 {
                                copy(&device, &queue, scene.texture(), &vello_shown);
                            }
                        });
                    }
                    let submitted = started.elapsed();
                    let polls = await_completion(&device, &queue, policy);
                    let total = started.elapsed();
                    if i >= WARM {
                        observations[mode][engine][policy].push([
                            submitted.as_nanos().try_into().expect("submit ns overflow"),
                            total
                                .saturating_sub(submitted)
                                .as_nanos()
                                .try_into()
                                .expect("wait ns overflow"),
                            total.as_nanos().try_into().expect("total ns overflow"),
                            polls,
                        ]);
                    }
                }
            }
        }
    }
    g.status().expect("GPU failed while timing");
    let gt = g.texture().clone();
    let vt = v.with_scene(|scene| scene.texture().clone());
    copy(&device, &queue, &gt, &sumie_shown);
    copy(&device, &queue, &vt, &vello_shown);
    gate(
        &pixels(&device, &queue, [&gt, &sumie_shown, &vt, &vello_shown]),
        &selected,
    );
    for (mode, engines) in observations.iter().enumerate() {
        for (engine, policies) in engines.iter().enumerate() {
            for (policy, frames) in policies.iter().enumerate() {
                assert_eq!(frames.len(), samples);
                for (i, sample) in frames.iter().enumerate() {
                    let cycle = i + WARM;
                    let position =
                        usize::from(completion_policy_order(cycle, mode, engine)[0] != policy);
                    println!(
                        "PERF02_COMPLETION_RAW case={selected} mode={} engine={} policy={} sample={i} cycle={cycle} policy_position={position} submit_ns={} wait_with_callback_ns={} total_ns={} polls={}",
                        ["native", "copy"][mode],
                        ["sumie", "vello"][engine],
                        ["wait", "poll_yield"][policy],
                        sample[0],
                        sample[1],
                        sample[2],
                        sample[3]
                    );
                }
                for (boundary, index) in [("submit", 0), ("wait_with_callback", 1), ("total", 2)] {
                    if smoke {
                        continue;
                    }
                    let data: Vec<_> = frames.iter().map(|sample| sample[index]).collect();
                    let [p50, p95, p99] =
                        matched_stats::percentiles(&data).expect("sufficient samples");
                    println!(
                        "PERF02_COMPLETION_STATS case={selected} mode={} engine={} policy={} boundary={boundary} n={} p50_ns={p50} p95_ns={p95} p99_ns={p99}",
                        ["native", "copy"][mode],
                        ["sumie", "vello"][engine],
                        ["wait", "poll_yield"][policy],
                        data.len()
                    );
                }
            }
        }
    }
    eprintln!("PERF02_COMPLETION_RESULT=PASS case={selected} pixel_gate=before_and_after");
}

#[test]
fn completion_policy_ab_balances_each_engine_and_mode() {
    for mode in 0..2 {
        for engine in 0..2 {
            let orders: Vec<_> = (0..4)
                .map(|i| completion_policy_order(i, mode, engine))
                .collect();
            assert_eq!(orders.iter().filter(|order| order[0] == 0).count(), 2);
            assert!(orders.iter().all(|order| order[0] != order[1]));
        }
    }
}

#[cfg(test)]
mod readback_tests {
    use super::{HEIGHT, WIDTH, as_rgba};
    use wgpu::TextureFormat;

    fn one_row(image: &[u8]) -> Vec<u8> {
        let stride = WIDTH as usize * 4;
        let mut padded = vec![0u8; stride * HEIGHT as usize];
        padded[..image.len()].copy_from_slice(image);
        padded
    }

    #[test]
    fn a_bgra_copy_reads_back_red_when_it_wrote_red() {
        // A red pixel written through a BGRA target is stored as B=0, G=0, R=255.
        let stored = [0u8, 0, 255, 255];
        let rgba = as_rgba(
            &one_row(&stored),
            WIDTH as usize * 4,
            TextureFormat::Bgra8Unorm,
        );
        assert_eq!(
            &rgba[..4],
            &[255, 0, 0, 255],
            "BGRA red must compare as RGBA red"
        );
    }

    #[test]
    fn an_rgba_copy_is_copied_through_unchanged() {
        let stored = [255u8, 0, 0, 255];
        let rgba = as_rgba(
            &one_row(&stored),
            WIDTH as usize * 4,
            TextureFormat::Rgba8Unorm,
        );
        assert_eq!(
            &rgba[..4],
            &[255, 0, 0, 255],
            "RGBA red must not be swapped"
        );
    }

    #[test]
    fn rows_are_unpadded_to_the_image_width() {
        // The copy stride is 256-byte aligned; the compare width is not.
        let stride = (WIDTH as usize * 4).div_ceil(256) * 256;
        let mut padded = vec![0u8; stride * HEIGHT as usize];
        padded[0..4].copy_from_slice(&[1, 2, 3, 255]);
        padded[stride..stride + 4].copy_from_slice(&[4, 5, 6, 255]);
        let rgba = as_rgba(&padded, stride, TextureFormat::Rgba8Unorm);
        assert_eq!(rgba.len(), WIDTH as usize * HEIGHT as usize * 4);
        assert_eq!(&rgba[..4], &[1, 2, 3, 255]);
        assert_eq!(
            &rgba[WIDTH as usize * 4..WIDTH as usize * 4 + 4],
            &[4, 5, 6, 255]
        );
    }
}

/// Separate diagnostic run: timestamp marker passes with storage writes bracket the frame's submissions
/// on the queue. They are *not* renderer pass times or a decomposition of host wait.
/// GPU timestamps may include queue idle and have backend-dependent ordering and
/// precision; the period is not a GPU-to-CPU clock correlation. The extra marker
/// submissions perturb the workload: never pool this with PERF02 latency samples.
///
/// Run with `--features gpu-profile` to also record Sumie's draw submissions and
/// pipeline runs (not all submissions or passes). Select `PERF02_CASE=1/false/Charts`
/// and optionally `PERF02_TIMESTAMP_FRAMES=32` (1..=512). Unsupported timestamp
/// adapters print `PERF02_TIMESTAMP_UNAVAILABLE` rather than claiming evidence.
#[test]
#[ignore = "manual timestamp diagnostic; changes queue submissions"]
fn charts_queue_timestamps() {
    let samples = std::env::var("PERF02_TIMESTAMP_FRAMES")
        .unwrap_or_else(|_| "32".into())
        .parse::<usize>()
        .expect("PERF02_TIMESTAMP_FRAMES must be an integer");
    let count = matched_timestamp::query_count(samples).expect("timestamp frames must be 1..=512");
    let selected = std::env::var("PERF02_CASE").unwrap_or_else(|_| "1/false/Charts".into());
    let (design, dark) = match selected.as_str() {
        "0/true/Charts" => (0, true),
        "0/false/Charts" => (0, false),
        "1/true/Charts" => (1, true),
        "1/false/Charts" => (1, false),
        _ => panic!("PERF02_CASE must select a Charts case"),
    };
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle().with_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("GPU adapter required");
    let supported = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
    let features = if supported {
        wgpu::Features::TIMESTAMP_QUERY
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("matched Charts timestamp diagnostic"),
        required_features: features,
        ..Default::default()
    }))
    .expect("timestamp device");
    let period = queue.get_timestamp_period();
    let mut g = Gpu::with_device(device.clone(), queue.clone(), WIDTH, HEIGHT).expect("Sumie GPU");
    g.set_fonts(fusuma_fonts::FontSet::default());
    let mut v = vello_oracle::gpu::from_device(device.clone(), queue.clone(), WIDTH, HEIGHT)
        .expect("Vello on same device and queue");
    v.set_fonts(fusuma_fonts::FontSet::default());
    let (mut a, mut b) = (
        showcase(design, dark, "Charts"),
        showcase(design, dark, "Charts"),
    );
    assert!(a.has_page("Charts") && b.has_page("Charts"));
    let sumie_shown = shown(&device, g.texture().format());
    let vello_shown = shown(&device, v.with_scene(|scene| scene.texture().format()));
    let gate_frame =
        |g: &mut Gpu, v: &mut vello_oracle::gpu::VelloGpu, a: &mut Showcase, b: &mut Showcase| {
            a.invalidate();
            b.invalidate();
            a.frame(g).expect("Sumie gate frame");
            g.flush();
            b.frame(v).expect("Vello gate frame");
            v.with_scene(|scene: &mut vello_oracle::gpu::GpuScene| {
                scene.submit_checked().expect("Vello gate submit")
            });
            let gt = g.texture().clone();
            let vt =
                v.with_scene(|scene: &mut vello_oracle::gpu::GpuScene| scene.texture().clone());
            copy(&device, &queue, &gt, &sumie_shown);
            copy(&device, &queue, &vt, &vello_shown);
            gate(
                &pixels(&device, &queue, [&gt, &sumie_shown, &vt, &vello_shown]),
                &selected,
            );
            g.status().expect("GPU gate status");
        };
    gate_frame(&mut g, &mut v, &mut a, &mut b);
    eprintln!("PERF02_PIXEL_GATE=PASS phase=before case={selected}");
    if !supported || !period.is_finite() || period <= 0.0 {
        let reason = if supported {
            "invalid_period"
        } else {
            "feature_missing"
        };
        eprintln!(
            "PERF02_TIMESTAMP_UNAVAILABLE case={selected} reason={reason} adapter={:?}",
            adapter.get_info()
        );
        return;
    }
    let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("matched Charts timestamp markers"),
        ty: wgpu::QueryType::Timestamp,
        count,
    });
    let bytes = u64::from(count) * u64::from(wgpu::QUERY_SIZE);
    let resolved = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Charts timestamp resolve"),
        size: bytes,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    // A real write prevents drivers from discarding empty marker passes. Each
    // marker has its own dynamically aligned slot, checked after the run.
    let stride = device.limits().min_storage_buffer_offset_alignment.max(4);
    let marker_bytes = u64::from(stride) * u64::from(count);
    let marker_storage = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Charts marker writes"),
        size: marker_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let marker_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Charts marker layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(4),
            },
            count: None,
        }],
    });
    let marker_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Charts marker bind group"),
        layout: &marker_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &marker_storage,
                offset: 0,
                size: wgpu::BufferSize::new(4),
            }),
        }],
    });
    let marker_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Charts marker shader"),
        source: wgpu::ShaderSource::Wgsl("@group(0) @binding(0) var<storage, read_write> output: u32; @compute @workgroup_size(1) fn main() { output = 0x5a17u; }".into()),
    });
    let marker_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Charts marker pipeline layout"),
        bind_group_layouts: &[Some(&marker_layout)],
        immediate_size: 0,
    });
    let marker_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Charts marker compute pipeline"),
        layout: Some(&marker_pipeline_layout),
        module: &marker_module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Charts timestamp readback"),
        size: bytes + marker_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let marker = |index: u32, beginning: bool| {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Charts timestamp marker"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("storage-writing timestamp marker; not a renderer pass"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &queries,
                    beginning_of_pass_write_index: beginning.then_some(index),
                    end_of_pass_write_index: (!beginning).then_some(index),
                }),
            });
            pass.set_pipeline(&marker_pipeline);
            pass.set_bind_group(0, &marker_bind, &[index * stride]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        queue.submit([encoder.finish()]);
    };
    eprintln!(
        "PERF02_TIMESTAMP_INFO case={selected} adapter={:?} period_ns={period} markers=storage_write_compute_passes extra_marker_submits_per_frame=2 query_resolve_submits=1 engine_submit_count=not_inferred pass_count=not_inferred; timestamps_do_not_decompose_host_wait",
        adapter.get_info()
    );
    let mut rows = Vec::with_capacity(samples * 4);
    for i in 0..(WARM + samples) {
        for mode in if i % 2 == 0 { [0, 1] } else { [1, 0] } {
            for engine in engine_order(i) {
                if engine == 0 {
                    a.invalidate();
                } else {
                    b.invalidate();
                }
                let recording = i >= WARM;
                let index = u32::try_from(rows.len() * 2).expect("query index");
                #[cfg(feature = "gpu-profile")]
                let before = g.trace();
                let started = Instant::now();
                if recording {
                    marker(index, true);
                }
                if engine == 0 {
                    a.frame(&mut g).expect("Sumie frame");
                    g.flush();
                    if mode == 1 {
                        copy(&device, &queue, g.texture(), &sumie_shown);
                    }
                } else {
                    b.frame(&mut v).expect("Vello frame");
                    v.with_scene(|scene| {
                        scene.submit_checked().expect("Vello submit");
                        if mode == 1 {
                            copy(&device, &queue, scene.texture(), &vello_shown);
                        }
                    });
                }
                if recording {
                    marker(index + 1, false);
                }
                let submitted = started.elapsed();
                device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .expect("frame completion");
                let waited = started.elapsed().saturating_sub(submitted);
                if recording {
                    #[cfg(feature = "gpu-profile")]
                    let counters = if engine == 0 {
                        let after = g.trace();
                        Some((
                            after.draw_submits - before.draw_submits,
                            after.runs - before.runs,
                        ))
                    } else {
                        None
                    };
                    #[cfg(not(feature = "gpu-profile"))]
                    let counters: Option<(u64, u64)> = None;
                    rows.push((
                        i - WARM,
                        mode,
                        engine,
                        submitted.as_nanos(),
                        waited.as_nanos(),
                        counters,
                    ));
                }
            }
        }
    }
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Charts resolve timestamps"),
    });
    encoder.resolve_query_set(&queries, 0..count, &resolved, 0);
    encoder.copy_buffer_to_buffer(&resolved, 0, &readback, 0, bytes);
    encoder.copy_buffer_to_buffer(&marker_storage, 0, &readback, bytes, marker_bytes);
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        tx.send(r).expect("map receiver");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("timestamp completion");
    let mapped_ok = rx.recv().is_ok_and(|result| result.is_ok());
    let (values, markers_ok) = if mapped_ok {
        let mapped = readback
            .slice(..)
            .get_mapped_range()
            .expect("timestamp data");
        let query_bytes = usize::try_from(bytes).expect("query bytes");
        let values: Vec<_> = mapped[..query_bytes]
            .as_chunks::<16>()
            .0
            .iter()
            .map(|chunk| {
                (
                    u64::from_le_bytes(chunk[..8].try_into().expect("start timestamp")),
                    u64::from_le_bytes(chunk[8..].try_into().expect("end timestamp")),
                )
            })
            .collect();
        let stride = stride as usize;
        let markers_ok = mapped[query_bytes..]
            .chunks_exact(stride)
            .all(|slot| u32::from_le_bytes(slot[..4].try_into().expect("marker word")) == 0x5a17);
        drop(mapped);
        readback.unmap();
        (values, markers_ok)
    } else {
        (Vec::new(), false)
    };
    // Pixel correctness is independent of whether the timestamps resolve.
    gate_frame(&mut g, &mut v, &mut a, &mut b);
    eprintln!("PERF02_PIXEL_GATE=PASS phase=after case={selected}");
    if values.len() != rows.len() || !matched_timestamp::valid_set(&values, period, markers_ok) {
        eprintln!(
            "PERF02_TIMESTAMP_UNAVAILABLE case={selected} reason=invalid_flat_zero_or_missing_markers mapped={mapped_ok} markers_ok={markers_ok} timestamps={} expected={} pixel_gate=before_and_after",
            values.len(),
            rows.len()
        );
        return;
    }
    for (row, &(begin, end)) in rows.iter().zip(&values) {
        let (ticks, nanoseconds) =
            matched_timestamp::duration(begin, end, period).expect("timestamp set validated");
        let (sample, mode, engine, submit, wait, counters) = row;
        let counts = counters.map_or_else(
            || "unavailable".to_owned(),
            |(draws, runs)| format!("{draws}/{runs}"),
        );
        println!(
            "PERF02_TIMESTAMP_SAMPLE case={selected} sample={sample} mode={} engine={} begin_ticks={begin} end_ticks={end} marker_interval_ticks={ticks} marker_interval_ns={} host_submit_with_markers_ns={submit} host_wait_after_end_marker_ns={wait} marker_submits=2 marker_compute_passes=2 external_copy_submits={} sumie_draw_submits_and_pipeline_runs={counts} other_engine_submits=unknown engine_passes=unknown",
            ["native", "copy"][*mode],
            ["sumie", "vello"][*engine],
            nanoseconds,
            mode
        );
    }
    eprintln!(
        "PERF02_TIMESTAMP_RESULT=AVAILABLE rows={} pixel_gate=before_and_after",
        rows.len()
    );
}
