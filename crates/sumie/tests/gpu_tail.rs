//! Offscreen completed-frame tail fixture. Run through `scripts/bench/gpu_tail.nu`.
#![cfg(all(feature = "gpu-profile", not(target_arch = "wasm32")))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_render::{Color, PathCmd, Point, Rect, Renderer, TextStyle};
use std::fmt::Write as _;
use std::time::Instant;
use sumie::gpu::{Gpu, wgpu};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
const WARM: usize = 40;
const FIXTURE: &str = "q9-text-path-v1";

fn hex(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        write!(out, "{b:02x}").unwrap();
    }
    out
}

#[test]
fn adapter_string_encoding_is_unambiguous() {
    assert_eq!(hex("A\té"), "4109c3a9");
    assert_eq!(hex(""), "");
}

fn frame(g: &mut Gpu, index: usize) {
    let x = i32::try_from(index % 32).unwrap();
    let path = [
        PathCmd::MoveTo(Point::new(30 + x, 90)),
        PathCmd::LineTo(Point::new(470, 110)),
        PathCmd::LineTo(Point::new(400, 280)),
        PathCmd::LineTo(Point::new(50 + x, 240)),
        PathCmd::Close,
    ];
    g.clear(Color::rgb(20, 32, 54)).unwrap();
    g.fill_path(&path, Color::rgb(60, 120, 200)).unwrap();
    g.fill_rect(Rect::new(8, 8, 610, 42), 4, Color::rgb(40, 50, 60))
        .unwrap();
    g.draw_text(
        "Sphinx 0123456789 AaBbCcDd",
        Point::new(16, 16),
        &TextStyle::new(16 + u32::try_from(index % 24).unwrap(), Color::WHITE),
    )
    .unwrap();
}

fn completed(g: &Gpu) {
    g.flush();
    g.device()
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    g.status().expect("GPU failed");
}

fn checksum(g: &Gpu) -> u64 {
    let pixels = g.read();
    assert_eq!(pixels.len(), (WIDTH * HEIGHT) as usize, "readback failed");
    assert!(
        pixels.iter().any(|&pixel| pixel != 0),
        "empty or failed readback"
    );
    g.status().expect("GPU failed during readback");
    pixels.into_iter().fold(0u64, |h, px| {
        h.wrapping_mul(65599).wrapping_add(u64::from(px))
    })
}

#[test]
#[ignore = "manual GPU performance fixture; runner enforces paired provenance"]
fn gpu_tail_fixture() {
    let frames: usize = std::env::var("Q9_FRAMES")
        .expect("Q9_FRAMES required")
        .parse()
        .unwrap();
    assert!((100..=5_000).contains(&frames));
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle().with_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        ..Default::default()
    }))
    .expect("GPU adapter required");
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("q9 offscreen fixture"),
        ..Default::default()
    }))
    .expect("GPU device required");
    let mut g = Gpu::with_device(device, queue, WIDTH, HEIGHT).expect("GPU engine required");
    for i in 0..WARM {
        frame(&mut g, i);
        completed(&g);
    }
    let warm_hash = checksum(&g);
    let reads = g.read_backs();
    let mut samples = Vec::with_capacity(frames);
    for i in 0..frames {
        let before = g.trace();
        let start = Instant::now();
        frame(&mut g, WARM + i);
        g.flush();
        g.device()
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let elapsed = u64::try_from(start.elapsed().as_nanos()).unwrap();
        g.status().expect("GPU failed");
        let after = g.trace();
        samples.push((
            elapsed,
            after.path_hits - before.path_hits,
            after.path_misses - before.path_misses,
            after.glyph_atlas_hits - before.glyph_atlas_hits,
            after.glyph_atlas_misses - before.glyph_atlas_misses,
            after.atlas_rotations - before.atlas_rotations,
            after.staged_bytes - before.staged_bytes,
            after.draw_submits - before.draw_submits,
        ));
    }
    assert_eq!(g.read_backs(), reads, "timed loop unexpectedly read back");
    let final_hash = checksum(&g);
    println!(); // libtest can prefix the first output with `test ...`; keep protocol lines standalone.
    println!(
        "Q9_META\t1\t{FIXTURE}\t{WIDTH}\t{HEIGHT}\t{WARM}\t{frames}\t{:?}\t{}\t{}\t{:?}\t{}\t{}\t{}",
        info.backend,
        info.vendor,
        info.device,
        info.device_type,
        hex(&info.name),
        hex(&info.driver),
        hex(&info.driver_info)
    );
    println!("Q9_CHECK\t{warm_hash:016x}\t{final_hash:016x}");
    for (i, (ns, hits, misses, ghit, gmiss, rotations, bytes, submits)) in
        samples.into_iter().enumerate()
    {
        println!(
            "Q9_SAMPLE\t{i}\t{ns}\t{hits}\t{misses}\t{ghit}\t{gmiss}\t{rotations}\t{bytes}\t{submits}"
        );
    }
}
