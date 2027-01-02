#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]
//! Matched dynamic-vector workload; see `docs/plans/DYNAMIC-VECTOR-BENCH.md`.
use fusuma::render::{Color, PathCmd, Point, Probe, Rect, Renderer};
use std::time::Instant;
use sumie::{Embedded, Frame32};

#[cfg(feature = "gpu-vector-trials")]
#[path = "support/vector_trial.rs"]
mod vector_trial;

#[path = "support/path_samples.rs"]
mod path_samples;
#[path = "support/path_work.rs"]
mod path_work;

const W: u32 = 320;
const H: u32 = 192;
const PHASES: usize = 32;
const WARM: usize = PHASES;
// Five vertices with three phase bits each encode 32,768 different paths.
const MAX_SCENES: usize = 1 << 15;
type Cpu = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Stable,
    Cycle,
    Stream,
}

#[derive(Clone, Copy, Debug)]
struct Case {
    large: bool,
    motion: Motion,
}
impl Case {
    fn name(self) -> &'static str {
        match (self.large, self.motion) {
            (false, Motion::Stable) => "tiny-stable",
            (false, Motion::Cycle) => "tiny-cycle",
            (false, Motion::Stream) => "tiny-stream",
            (true, Motion::Stable) => "large-stable",
            (true, Motion::Cycle) => "large-cycle",
            (true, Motion::Stream) => "large-stream",
        }
    }
}
const CASES: [Case; 6] = [
    Case {
        large: false,
        motion: Motion::Stable,
    },
    Case {
        large: false,
        motion: Motion::Cycle,
    },
    Case {
        large: false,
        motion: Motion::Stream,
    },
    Case {
        large: true,
        motion: Motion::Stable,
    },
    Case {
        large: true,
        motion: Motion::Cycle,
    },
    Case {
        large: true,
        motion: Motion::Stream,
    },
];

// A deterministic non-self-intersecting sawtooth band, with every phase sharing
// endpoints and command count. Integer coordinates deliberately avoid stroke/join ambiguity.
fn paths(case: Case, frame: usize) -> Vec<Vec<PathCmd>> {
    let phase = match case.motion {
        Motion::Stable => 0,
        Motion::Cycle => frame % PHASES,
        Motion::Stream => {
            assert!(frame < MAX_SCENES);
            frame
        }
    };
    let (columns, rows, width, height, segments) = if case.large {
        (2, 2, 140, 70, 32)
    } else {
        (8, 4, 30, 30, 4)
    };
    let mut result = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            result.push(band_path(column, row, width, height, segments, phase));
        }
    }
    result
}

// One grid cell of `paths`, so a cohort can give each path its own phase. `paths` keeps
// the row-major order and the single phase per frame.
fn band_path(
    column: usize,
    row: usize,
    width: i32,
    height: i32,
    segments: usize,
    phase: usize,
) -> Vec<PathCmd> {
    let x = 5 + column as i32 * (width + 8);
    let y = 5 + row as i32 * (height + 8);
    let mut path = vec![PathCmd::MoveTo(Point::new(x, y + height))];
    for i in 0..=segments {
        let xx = x + width * i as i32 / segments as i32;
        let yy = y + 3 + ((i * 7 + column) % 9) as i32 + ((phase >> (3 * (i % 5))) & 7) as i32;
        path.push(PathCmd::LineTo(Point::new(xx, yy)));
    }
    path.push(PathCmd::LineTo(Point::new(x + width, y + height)));
    path.push(PathCmd::Close);
    path
}

fn draw<R: Renderer>(r: &mut R, scene: &[Vec<PathCmd>])
where
    R::Error: core::fmt::Debug,
{
    r.clear(Color::rgb(20, 32, 54)).unwrap();
    for i in 0..8 {
        r.fill_rect(
            Rect::new(5 + i * 39, 165, 31, 16),
            0,
            Color::rgb(75, 96, 123),
        )
        .unwrap();
    }
    for (i, path) in scene.iter().enumerate() {
        let color = if i % 2 == 0 {
            Color::rgb(202, 91, 47)
        } else {
            Color::rgb(48, 166, 189)
        };
        r.fill_path(path, color).unwrap();
    }
}
fn cpu() -> Cpu {
    let n = (W * H) as usize;
    Embedded::with_layers(
        Frame32::new(W as u16, H as u16, vec![0; n]).unwrap(),
        vec![0; n * 2],
    )
}
fn image(r: &dyn Probe) -> Vec<Color> {
    (0..H as i32)
        .flat_map(|y| (0..W as i32).map(move |x| (x, y)))
        .map(|(x, y)| r.pixel(x, y).unwrap())
        .collect()
}
fn hash(bytes: impl IntoIterator<Item = u32>) -> u64 {
    bytes.into_iter().fold(0xcbf29ce484222325u64, |h, v| {
        (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
    })
}
fn pixels_hash(pixels: &[Color]) -> u64 {
    hash(
        pixels
            .iter()
            .map(|p| u32::from_be_bytes([p.r, p.g, p.b, p.a])),
    )
}
fn geometry_hash(scene: &[Vec<PathCmd>]) -> u64 {
    hash(
        scene
            .iter()
            .flat_map(|path| path.iter())
            .flat_map(|cmd| match cmd {
                PathCmd::MoveTo(p) => [0, p.x as u32, p.y as u32],
                PathCmd::LineTo(p) => [1, p.x as u32, p.y as u32],
                PathCmd::Close => [2, 0, 0],
                _ => panic!("unexpected path command"),
            }),
    )
}
fn parity(a: &[Color], b: &[Color]) {
    assert_eq!(a.len(), b.len());
    let mut sum = 0u64;
    let mut bad = 0usize;
    let across = W.div_ceil(32) as usize;
    let mut tiles = vec![(0u64, 0u64); across * H.div_ceil(32) as usize];
    for (i, (p, q)) in a.iter().zip(b).enumerate() {
        let d = [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)];
        let local = d.iter().map(|&v| u64::from(v)).sum::<u64>();
        sum += local;
        bad += usize::from(d.into_iter().max().unwrap() > 10);
        assert_eq!(p.a, q.a, "alpha at {i}");
        let tile = &mut tiles[(i / W as usize / 32) * across + (i % W as usize / 32)];
        tile.0 += local;
        tile.1 += 1;
    }
    assert!(sum < 6 * a.len() as u64, "RGB mean >= 2");
    assert!(bad <= a.len() / 50, "more than 2% pixels differ by >10");
    assert!(
        tiles.iter().all(|&(s, n)| n == 0 || s <= 48 * n),
        "tile RGB mean >16"
    );
}

// The tolerance above is the only thing between a renderer divergence and a passing parity
// claim, and every parity run exercises it on images that already pass. These controls build
// known-bad pairs directly, so no renderer, adapter or timer is involved, and pin each
// documented budget at its inclusive edge. Images are held in `PIXELS`-sized vectors; `parity`
// reports the first violated budget, which is what the rejection controls name.
const PIXELS: usize = W as usize * H as usize;

fn uniform(c: Color) -> Vec<Color> {
    vec![c; PIXELS]
}

fn shifted(base: &[Color], dr: u8, dg: u8, db: u8) -> Vec<Color> {
    base.iter()
        .map(|p| {
            Color::rgba(
                p.r.wrapping_add(dr),
                p.g.wrapping_add(dg),
                p.b.wrapping_add(db),
                p.a,
            )
        })
        .collect()
}

// One 32-pixel tile, wholly inside tile (0, 0), moved by the given per-channel step.
fn shifted_tile(base: &[Color], step: u8) -> Vec<Color> {
    let start = base[0];
    let mut image = base.to_vec();
    for y in 0..32 {
        for x in 0..32 {
            image[y * W as usize + x] = Color::rgba(
                start.r.wrapping_add(step),
                start.g.wrapping_add(step),
                start.b.wrapping_add(step),
                start.a,
            );
        }
    }
    image
}

#[test]
fn regression_parity_accepts_exact_and_edge_of_budget_images() {
    let base = uniform(Color::rgb(20, 32, 54));
    // Exactly equal images: every budget is met with no divergence at all.
    parity(&base, &base.clone());
    // A uniform two-level shift on one channel is a whole-image mean of 2/3 per channel.
    parity(&base, &shifted(&base, 2, 0, 0));
    // Exactly 2% of pixels one level over the per-pixel limit: the ratio budget is inclusive.
    let mut ratio = base.clone();
    for p in ratio.iter_mut().take(PIXELS / 50) {
        p.r += 11;
    }
    parity(&base, &ratio);
    // One whole tile at exactly a mean of 16 per channel: the tile budget is inclusive.
    parity(&base, &shifted_tile(&base, 16));
}

#[test]
#[should_panic(expected = "RGB mean >= 2")]
fn regression_parity_rejects_whole_image_mean_at_budget() {
    let base = uniform(Color::rgb(20, 32, 54));
    // A mean of exactly 2 per channel is not below the budget.
    parity(&base, &shifted(&base, 2, 2, 2));
}

#[test]
#[should_panic(expected = "more than 2% pixels differ by >10")]
fn regression_parity_rejects_pixel_ratio_over_budget() {
    let base = uniform(Color::rgb(20, 32, 54));
    let mut many = base.clone();
    for p in many.iter_mut().take(PIXELS / 50 + 1) {
        p.r += 11;
    }
    parity(&base, &many);
}

#[test]
#[should_panic(expected = "tile RGB mean >16")]
fn regression_parity_rejects_tile_over_budget() {
    let base = uniform(Color::rgb(20, 32, 54));
    // One level past the tile budget, still inside the whole-image mean and pixel-ratio budgets.
    parity(&base, &shifted_tile(&base, 17));
}

#[test]
#[should_panic(expected = "alpha at ")]
fn regression_parity_rejects_non_exact_alpha() {
    let base = uniform(Color::rgb(20, 32, 54));
    let mut image = base.clone();
    image[PIXELS - 1].a = 254;
    parity(&base, &image);
}

// The audit requires the first 32 phase checksums to be exactly equal across processes and the
// streaming phases to be exactly distinct. Pin the renderer-side assumption behind that rule: a
// renderer that has drawn the whole history and one that draws only the last scene report the
// same bytes, and the first 32 streaming phases are not collapsed into a repeated image.
#[test]
fn regression_fixture_cpu_checksums_are_history_independent_and_distinct() {
    use std::collections::BTreeSet;
    for case in CASES {
        let scenes: Vec<_> = (0..PHASES + 2).map(|i| paths(case, i)).collect();
        let mut fresh = cpu();
        draw(&mut fresh, &scenes[PHASES + 1]);
        let expected = pixels_hash(&image(&fresh));
        let mut warmed = cpu();
        for scene in scenes.iter().take(PHASES + 1) {
            draw(&mut warmed, scene);
        }
        draw(&mut warmed, &scenes[PHASES + 1]);
        assert_eq!(
            pixels_hash(&image(&warmed)),
            expected,
            "{}: rendered bytes depend on the previous frames",
            case.name()
        );
        let mut seen = BTreeSet::new();
        let mut stream = cpu();
        for scene in scenes.iter().take(PHASES) {
            draw(&mut stream, scene);
            seen.insert(pixels_hash(&image(&stream)));
        }
        let distinct = match case.motion {
            Motion::Stable => 1,
            Motion::Cycle | Motion::Stream => PHASES,
        };
        assert_eq!(
            seen.len(),
            distinct,
            "{}: the first 32 phases have the wrong number of distinct images",
            case.name()
        );
    }
}

#[test]
fn regression_dynamic_fixture_changes_geometry_and_keeps_counts() {
    for large in [false, true] {
        let stable = Case {
            large,
            motion: Motion::Stable,
        };
        let cycle = Case {
            large,
            motion: Motion::Cycle,
        };
        let stream = Case {
            large,
            motion: Motion::Stream,
        };
        assert_eq!(paths(stable, 0), paths(cycle, 0));
        assert_eq!(paths(cycle, 0), paths(stream, 0));
        assert_eq!(paths(stable, 0), paths(stable, 13));
        assert_eq!(paths(cycle, 0), paths(cycle, PHASES));
        let distinct = (0..256)
            .map(|i| geometry_hash(&paths(stream, i)))
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(distinct.len(), 256, "stream phases must be distinct");
        // Include the first two frames after the cycle wraps, and compare the
        // complete commands before relying on their diagnostic signatures.
        for i in 0..PHASES + 2 {
            let stable_scene = paths(stable, i);
            let cycle_scene = paths(cycle, i);
            let stream_scene = paths(stream, i);
            let repeated = paths(cycle, i % PHASES);
            assert_eq!(stable_scene, paths(stable, 0));
            assert_eq!(
                geometry_hash(&stable_scene),
                geometry_hash(&paths(stable, 0))
            );
            assert_eq!(cycle_scene, repeated);
            assert_eq!(geometry_hash(&cycle_scene), geometry_hash(&repeated));
            if i < PHASES {
                assert_eq!(cycle_scene, stream_scene);
                assert_eq!(geometry_hash(&cycle_scene), geometry_hash(&stream_scene));
            } else {
                assert_ne!(cycle_scene, stream_scene);
                assert_ne!(geometry_hash(&cycle_scene), geometry_hash(&stream_scene));
            }
            assert_eq!(
                stable_scene.iter().map(Vec::len).collect::<Vec<_>>(),
                stream_scene.iter().map(Vec::len).collect::<Vec<_>>()
            );
        }
    }
}

fn polygon_commands(scene: &[Vec<PathCmd>]) -> Vec<Vec<path_work::Command>> {
    scene
        .iter()
        .map(|path| {
            path.iter()
                .map(|cmd| match cmd {
                    PathCmd::MoveTo(p) => path_work::Command::Move(p.x, p.y),
                    PathCmd::LineTo(p) => path_work::Command::Line(p.x, p.y),
                    PathCmd::Close => path_work::Command::Close,
                    _ => panic!("unsupported curve or path command"),
                })
                .collect()
        })
        .collect()
}

// Offline geometry diagnostic only: no renderer, adapter, timing, cache or frame completion.
// This benchmark's paths are single closed integer polygons, so nonzero straight edges
// are their exact flattened fill-edge count. Unsupported commands reject immediately.
#[test]
#[ignore = "manual work classification; no rendering or performance measurement"]
fn classify_dynamic_path_work() {
    for case in CASES {
        for frame in 0..PHASES + 2 {
            let scene = paths(case, frame);
            let commands = polygon_commands(&scene);
            let work =
                path_work::classify(&commands, W, H, 16).expect("invalid or unbounded geometry");
            println!(
                "PATH_WORK case={} frame={} geometry={:016x} tile_px=16 paths={} segments={} path_bbox_tiles={} unique_bbox_tiles={}",
                case.name(),
                frame,
                geometry_hash(&scene),
                work.paths,
                work.segments,
                work.path_bbox_tiles,
                work.unique_bbox_tiles
            );
        }
    }
}

#[test]
#[ignore = "manual pixel-center geometry diagnostic; not renderer or GPU coverage"]
fn sample_dynamic_path_centers() {
    let frame = PHASES + 1;
    for case in CASES {
        let scene = paths(case, frame);
        let commands = polygon_commands(&scene);
        let bbox = path_work::classify(&commands, W, H, 16).expect("invalid polygon");
        let samples =
            path_samples::sample(&commands, W, H, 16).expect("invalid or excessive sample work");
        assert!(samples.path_sample_tiles <= bbox.path_bbox_tiles);
        assert!(samples.unique_sample_tiles <= bbox.unique_bbox_tiles);
        println!(
            "PATH_SAMPLES case={} frame={} geometry={:016x} path_centers={} unique_centers={} path_sample_tiles={} unique_sample_tiles={} path_bbox_tiles={} unique_bbox_tiles={}",
            case.name(),
            frame,
            geometry_hash(&scene),
            samples.path_hits,
            samples.unique_hits,
            samples.path_sample_tiles,
            samples.unique_sample_tiles,
            bbox.path_bbox_tiles,
            bbox.unique_bbox_tiles
        );
    }
}

fn frames() -> usize {
    let frames: usize = std::env::var("VECTOR_FRAMES")
        .unwrap_or_else(|_| "128".into())
        .parse()
        .unwrap();
    assert!((PHASES..=MAX_SCENES - WARM).contains(&frames));
    frames
}

fn parity_phases(case: Case) -> usize {
    match case.motion {
        Motion::Stable => 1,
        Motion::Cycle => PHASES,
        Motion::Stream => WARM + frames(),
    }
}

#[test]
fn regression_fixture_cpu_pixel_parity() {
    let mut a = cpu();
    let mut b = vello_oracle::new(W, H).unwrap();
    for case in CASES {
        let phases = parity_phases(case);
        for i in 0..phases {
            let scene = paths(case, i);
            draw(&mut a, &scene);
            draw(&mut b, &scene);
            parity(&image(&a), &image(&b));
        }
    }
}

fn measure<R, F, V>(
    r: &mut R,
    mut complete: F,
    mut verify: V,
    case: Case,
    engine: &str,
    mode: &str,
    frames: usize,
) where
    R: Renderer + Probe,
    R::Error: core::fmt::Debug,
    F: FnMut(&mut R) -> Option<u8>,
    V: FnMut(&R, Option<u8>),
{
    let delay_us: u64 = std::env::var("VECTOR_DELAY_US")
        .unwrap_or_else(|_| "0".into())
        .parse()
        .unwrap();
    assert!(
        delay_us <= 1_000_000,
        "negative-control delay exceeds one second"
    );
    let scenes: Vec<_> = (0..WARM + frames).map(|i| paths(case, i)).collect();
    let path_count = scenes[0].len();
    let commands = scenes[0].iter().map(Vec::len).sum::<usize>();
    let geometry_frames: Vec<_> = scenes.iter().map(|scene| geometry_hash(scene)).collect();
    let geometry = geometry_frames.iter().fold(0xcbf29ce484222325u64, |h, &v| {
        (h ^ v).wrapping_mul(0x100000001b3)
    });
    let mut times = Vec::with_capacity(frames);
    let (mut waits, mut records, mut retries) = (0usize, 0usize, 0usize);
    let mut attempts_by_frame = Vec::with_capacity(WARM + frames);
    for (i, scene) in scenes.iter().enumerate() {
        let start = Instant::now();
        draw(r, scene);
        let completion = complete(r);
        // Negative control only: deliberately delay the host after completion and inside the timer.
        // Normal benchmark processes set this to zero; warmup is identical in both modes.
        if i >= WARM && delay_us != 0 {
            std::thread::sleep(std::time::Duration::from_micros(delay_us));
        }
        let elapsed = start.elapsed().as_nanos();
        // Health checks are validation, not part of either timed frame.
        verify(r, completion);
        if mode == "gpu" {
            let attempts = completion.expect("GPU frame did not report a completed wait");
            attempts_by_frame.push(attempts);
            waits += 1;
            if engine == "vello" {
                records += 1;
                retries += usize::from(attempts.saturating_sub(1));
            }
        } else {
            assert!(completion.is_none(), "CPU frame reported GPU completion");
        }
        if i >= WARM {
            times.push(u64::try_from(elapsed).unwrap());
        }
    }
    // Independently redraw and read the first 32 phases outside the timed region.
    let mut checksums = Vec::with_capacity(PHASES);
    for scene in scenes.iter().take(PHASES) {
        draw(r, scene);
        checksums.push(pixels_hash(&image(r)));
        verify(r, None);
    }
    let samples = times
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let checks = checksums
        .iter()
        .map(|v| format!("{v:016x}"))
        .collect::<Vec<_>>()
        .join(",");
    let geometry_frames = geometry_frames
        .iter()
        .map(|v| format!("{v:016x}"))
        .collect::<Vec<_>>()
        .join(",");
    let copies = usize::from(mode == "gpu");
    let copy_bytes = copies * W as usize * H as usize * 4;
    let attempts = if mode == "gpu" {
        attempts_by_frame
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",")
    } else {
        "-".to_owned()
    };
    println!(
        "VECTOR case={} engine={} mode={} frames={} delay_us={} paths={} commands={} ui_rects=8 copies={} copy_bytes={} warm={} waits={} records={} retries={} attempts={} geometry={:016x} geometry_frames={} checksums={} samples_ns={}",
        case.name(),
        engine,
        mode,
        frames,
        delay_us,
        path_count,
        commands,
        copies,
        copy_bytes,
        WARM,
        waits,
        records,
        retries,
        attempts,
        geometry,
        geometry_frames,
        checks,
        samples
    );
}

#[cfg(feature = "gpu")]
fn shown(
    device: &sumie::gpu::wgpu::Device,
    format: sumie::gpu::wgpu::TextureFormat,
) -> sumie::gpu::wgpu::Texture {
    use sumie::gpu::wgpu;
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("dynamic-vector present"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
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

#[cfg(feature = "gpu")]
fn wait_for(device: &sumie::gpu::wgpu::Device, index: sumie::gpu::wgpu::SubmissionIndex) {
    use sumie::gpu::wgpu;
    assert!(
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None
            })
            .unwrap()
            .wait_finished()
    );
}

#[cfg(feature = "gpu")]
fn present_sumie(
    r: &sumie::gpu::Gpu,
    target: &sumie::gpu::wgpu::Texture,
) -> sumie::gpu::wgpu::SubmissionIndex {
    use sumie::gpu::wgpu;
    let source = r.texture(); // flush all renderer work before enqueuing the copy
    let mut encoder = r
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("dynamic-vector present"),
        });
    encoder.copy_texture_to_texture(
        source.as_image_copy(),
        target.as_image_copy(),
        source.size(),
    );
    r.queue().submit([encoder.finish()])
}

// Read the actual destination of the checked presentation, not an independently redrawn source.
// This fixture has opaque backgrounds, so premultiplied and straight RGB agree.
#[cfg(feature = "gpu")]
fn presented_image(
    device: &sumie::gpu::wgpu::Device,
    queue: &sumie::gpu::wgpu::Queue,
    texture: &sumie::gpu::wgpu::Texture,
) -> Vec<Color> {
    use sumie::gpu::wgpu;
    let row = W * 4;
    assert_eq!(row % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT, 0);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("dynamic-vector parity readback"),
        size: u64::from(row * H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("dynamic-vector parity readback"),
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
    let index = queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            tx.send(result).unwrap();
        });
    wait_for(device, index);
    rx.recv().unwrap().unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let bgra = match texture.format() {
        wgpu::TextureFormat::Bgra8Unorm => true,
        wgpu::TextureFormat::Rgba8Unorm => false,
        format => panic!("unsupported target format {format:?}"),
    };
    let pixels = mapped
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            if bgra {
                Color::rgba(p[2], p[1], p[0], p[3])
            } else {
                Color::rgba(p[0], p[1], p[2], p[3])
            }
        })
        .collect();
    drop(mapped);
    buffer.unmap();
    pixels
}

// Capture actual adapter identity from each independently created device, not a caller's label.
#[cfg(feature = "gpu")]
fn adapter_hex(device: &sumie::gpu::wgpu::Device) -> String {
    use std::fmt::Write;
    let mut encoded = String::new();
    for byte in format!("{:?}", device.adapter_info()).bytes() {
        write!(&mut encoded, "{byte:02x}").unwrap();
    }
    encoded
}

#[cfg(feature = "gpu")]
fn report_adapter(case: Case, device: &sumie::gpu::wgpu::Device) {
    println!(
        "VECTOR_ADAPTER case={} info={}",
        case.name(),
        adapter_hex(device)
    );
}

// A successful queue submission and wait do not, on their own, prove that wgpu did not report a
// validation/internal error or loss. Capture those asynchronously and reject the entire run.
#[cfg(feature = "gpu")]
struct DeviceMonitor(std::sync::Arc<std::sync::atomic::AtomicBool>);

#[cfg(feature = "gpu")]
impl DeviceMonitor {
    fn attach(device: &sumie::gpu::wgpu::Device) -> Self {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let failed = Arc::new(AtomicBool::new(false));
        let error = Arc::clone(&failed);
        device.on_uncaptured_error(Arc::new(move |message| {
            eprintln!("dynamic-vector GPU error: {message}");
            error.store(true, Ordering::Release);
        }));
        let lost = Arc::clone(&failed);
        device.set_device_lost_callback(move |reason, message| {
            eprintln!("dynamic-vector GPU lost: {reason:?}: {message}");
            lost.store(true, Ordering::Release);
        });
        Self(failed)
    }
    fn check(&self) {
        assert!(
            !self.0.load(std::sync::atomic::Ordering::Acquire),
            "GPU reported an error or device loss"
        );
    }
}

#[cfg(feature = "gpu")]
#[test]
fn regression_fixture_gpu_pixel_parity() {
    let required = std::env::var_os("SUMIE_GPU_REQUIRED").is_some();
    let mut a = match sumie::gpu::Gpu::new(W, H) {
        Ok(gpu) => gpu,
        Err(sumie::gpu::GpuError::NoAdapter) if !required => {
            eprintln!("SKIPPED: Sumie GPU adapter unavailable");
            return;
        }
        Err(e) => panic!("Sumie GPU initialization: {e}"),
    };
    // A description can match two distinct physical adapters. Clone the actual device
    // and queue instead, preserving Sumie's device-health callbacks for both engines.
    let mut b = vello_oracle::gpu::from_device(a.device().clone(), a.queue().clone(), W, H)
        .expect("Vello GPU initialization on Sumie's device");
    let target_a = shown(a.device(), a.texture().format());
    let (device_b, queue_b, target_b) = b.with_scene(|g| {
        (
            g.device().clone(),
            g.queue().clone(),
            shown(g.device(), g.texture().format()),
        )
    });
    let mut reference = cpu();
    for case in CASES {
        for i in 0..parity_phases(case) {
            let scene = paths(case, i);
            draw(&mut reference, &scene);
            draw(&mut a, &scene);
            let sumie_submission = present_sumie(&a, &target_a);
            wait_for(a.device(), sumie_submission);
            draw(&mut b, &scene);
            let vello_submission = b
                .with_scene(|g| g.present_checked(&target_b))
                .expect("Vello GPU parity frame recording failed");
            assert_eq!(
                vello_submission.attempts, 1,
                "Vello GPU parity frame required retry"
            );
            wait_for(&device_b, vello_submission.index);
            let reference = image(&reference);
            let sumie = presented_image(a.device(), a.queue(), &target_a);
            let vello = presented_image(&device_b, &queue_b, &target_b);
            parity(&reference, &sumie);
            parity(&reference, &vello);
            parity(&sumie, &vello);
            a.status().expect("shared GPU device failed");
        }
    }
    // One marker only after all phases and health checks pass. The runner binds it
    // to the adapter records emitted by every separate timed process.
    println!("\nVECTOR_PARITY_SHARED info={}", adapter_hex(a.device()));
}

#[cfg(feature = "gpu-profile")]
#[test]
#[ignore = "separate instrumented GPU counter pass, not a timing measurement"]
fn profile_vector_counters() {
    use sumie::gpu::Gpu;
    for case in CASES {
        let mut r = Gpu::new(W, H).expect("GPU adapter required for vector counters");
        report_adapter(case, r.device());
        let target = shown(r.device(), r.texture().format());
        let scenes: Vec<_> = (0..WARM + 128).map(|i| paths(case, i)).collect();
        for scene in scenes.iter().take(WARM) {
            draw(&mut r, scene);
            let index = present_sumie(&r, &target);
            wait_for(r.device(), index);
            r.status().expect("Sumie GPU failed");
        }
        let before = r.trace();
        let sent = r.sent();
        for scene in scenes.iter().skip(WARM) {
            draw(&mut r, scene);
            let index = present_sumie(&r, &target);
            wait_for(r.device(), index);
            r.status().expect("Sumie GPU failed");
        }
        let after = r.trace();
        // A separate receipt preserves existing STAGES and COUNTERS consumers. Saturation
        // is explicit: a saturated total cannot safely be differenced into this interval.
        println!(
            "COVERAGE_WORK case={} frames=128 segments={} tile_box_16={} saturated={}",
            case.name(),
            after
                .path_coverage_segments
                .saturating_sub(before.path_coverage_segments),
            after
                .path_coverage_tiles
                .saturating_sub(before.path_coverage_tiles),
            after.path_coverage_segments == u64::MAX || after.path_coverage_tiles == u64::MAX
        );
        println!(
            "STAGES case={} cover_ns={} cut_ns={} keep_ns={} atlas_upload_ns={} atlas_uploads={} atlas_bytes={} atlas_rotations={}",
            case.name(),
            after.path_cover_ns - before.path_cover_ns,
            after.path_cut_ns - before.path_cut_ns,
            after.path_keep_ns - before.path_keep_ns,
            after.atlas_upload_ns - before.atlas_upload_ns,
            after.atlas_uploads - before.atlas_uploads,
            after.atlas_bytes - before.atlas_bytes,
            after.atlas_rotations - before.atlas_rotations
        );
        println!(
            "COUNTERS case={} frames=128 paths_per_frame={} commands_per_frame={} path_hit={} path_miss={} path_clipped={} path_cpu_fallback={} cpu_callbacks={} staged_pixels={} staged_bytes={} sent_bytes={} draw_submits={} runs={}",
            case.name(),
            scenes[0].len(),
            scenes[0].iter().map(Vec::len).sum::<usize>(),
            after.path_hits - before.path_hits,
            after.path_misses - before.path_misses,
            after.path_clipped - before.path_clipped,
            after.path_cpu_fallbacks - before.path_cpu_fallbacks,
            after.cpu_callbacks - before.cpu_callbacks,
            after.staged_pixels - before.staged_pixels,
            after.staged_bytes - before.staged_bytes,
            r.sent() - sent,
            after.draw_submits - before.draw_submits,
            after.runs - before.runs
        );
    }
}

#[test]
#[ignore = "manual isolated matched process benchmark"]
fn benchmark_vector() {
    let engine = std::env::var("VECTOR_ENGINE").expect("VECTOR_ENGINE=sumie or vello");
    assert!(matches!(engine.as_str(), "sumie" | "vello"));
    let mode = std::env::var("VECTOR_MODE").unwrap_or_else(|_| "cpu".into());
    assert!(matches!(mode.as_str(), "cpu" | "gpu"));
    let frames = frames();
    for case in CASES {
        if mode == "cpu" && engine == "sumie" {
            measure(
                &mut cpu(),
                |r| {
                    assert!(r.pixel(0, 0).is_some());
                    None
                },
                |_, _| {},
                case,
                &engine,
                &mode,
                frames,
            );
        } else if mode == "cpu" {
            measure(
                &mut vello_oracle::new(W, H).unwrap(),
                |r| {
                    assert!(r.pixel(0, 0).is_some());
                    None
                },
                |_, _| {},
                case,
                &engine,
                &mode,
                frames,
            );
        } else {
            #[cfg(feature = "gpu")]
            {
                if engine == "sumie" {
                    let mut r = sumie::gpu::Gpu::new(W, H).expect("GPU adapter required");
                    report_adapter(case, r.device());
                    let target = shown(r.device(), r.texture().format());
                    measure(
                        &mut r,
                        |r| {
                            let index = present_sumie(r, &target);
                            wait_for(r.device(), index);
                            Some(1)
                        },
                        |r, _| r.status().expect("Sumie GPU failed"),
                        case,
                        &engine,
                        &mode,
                        frames,
                    );
                    r.status().expect("Sumie GPU failed");
                } else {
                    let mut r = vello_oracle::gpu::new(W, H).expect("GPU adapter required");
                    let device = r.with_scene(|g| g.device().clone());
                    let monitor = DeviceMonitor::attach(&device);
                    report_adapter(case, &device);
                    let target = r.with_scene(|g| shown(g.device(), g.texture().format()));
                    measure(
                        &mut r,
                        |r| {
                            let submission = r
                                .with_scene(|g| g.present_checked(&target))
                                .expect("Vello GPU frame recording failed");
                            wait_for(&device, submission.index);
                            Some(submission.attempts)
                        },
                        |_, attempts| {
                            if let Some(attempts) = attempts {
                                assert_eq!(attempts, 1, "Vello GPU frame required a retry");
                            }
                            monitor.check();
                        },
                        case,
                        &engine,
                        &mode,
                        frames,
                    );
                    monitor.check();
                }
            }
            #[cfg(not(feature = "gpu"))]
            panic!("GPU benchmark requires vello-oracle feature gpu");
        }
    }
}
