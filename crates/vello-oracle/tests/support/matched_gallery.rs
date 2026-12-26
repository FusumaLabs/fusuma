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

#[path = "matched_stats.rs"]
mod matched_stats;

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
