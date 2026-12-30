#![cfg(all(feature = "gpu-profile", feature = "gpu-compact-path-trial"))]
#![allow(clippy::unwrap_used)]
//! Ordered-run and upload accounting for mixed full/compact quads; not a benchmark.

use fusuma_render::{Color, PathCmd, Point, Rect, Renderer};
use sumie::gpu::{Gpu, GpuTrace};

fn gpu() -> Option<Gpu> {
    match Gpu::new(64, 64) {
        Ok(gpu) => Some(gpu),
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU required: {error}")
        }
        Err(error) => {
            eprintln!("GPU unavailable; skipped: {error}");
            None
        }
    }
}

fn scene(gpu: &mut Gpu) {
    let path = [
        PathCmd::MoveTo(Point::new(4, 4)),
        PathCmd::LineTo(Point::new(52, 12)),
        PathCmd::LineTo(Point::new(12, 52)),
        PathCmd::Close,
    ];
    // Overlap is intentional: changing the order changes the image.
    gpu.fill_path(&path, Color::rgb(20, 200, 30)).unwrap();
    gpu.fill_rect(Rect::new(14, 14, 28, 20), 0, Color::rgb(220, 30, 40))
        .unwrap();
    gpu.fill_path(&path, Color::rgb(30, 40, 220)).unwrap();
    gpu.fill_rect(Rect::new(20, 20, 20, 24), 0, Color::rgb(220, 210, 30))
        .unwrap();
    gpu.fill_path(&path, Color::rgb(200, 40, 190)).unwrap();
}

fn delta(after: GpuTrace, before: GpuTrace) -> (u64, u64, u64, u64) {
    (
        after.runs - before.runs,
        after.path_quad_bytes - before.path_quad_bytes,
        after.other_quad_bytes - before.other_quad_bytes,
        after.quad_bytes - before.quad_bytes,
    )
}

#[test]
fn mixed_path_and_full_quads_count_ordered_runs_and_actual_uploads() {
    let Some(mut full) = gpu() else { return };
    let Some(mut compact) = gpu() else { return };
    compact.set_compact_path_trial(true);
    // Clear and flush separately so the clear sprite is not part of this control.
    for gpu in [&mut full, &mut compact] {
        gpu.clear(Color::BLACK).unwrap();
        gpu.flush();
    }
    let (a0, b0) = (full.trace(), compact.trace());
    scene(&mut full);
    scene(&mut compact);
    full.flush();
    compact.flush();
    let (a1, b1) = (full.trace(), compact.trace());
    let (ar, ap, ao, aq) = delta(a1, a0);
    let (br, bp, bo, bq) = delta(b1, b0);
    assert_eq!((ar, br), (1, 5), "full/compact ordered pipeline runs");
    assert!(ap > 0 && bp > 0, "paths must emit instances");
    assert_eq!(ap % 128, 0);
    assert_eq!(bp % 80, 0);
    assert_eq!(ap / 128, bp / 80, "same number of path pieces");
    assert_eq!((ao, bo), (2 * 128, 2 * 128), "two ordinary quads");
    assert_eq!((aq, bq), (ap + ao, bp + bo));
    assert_eq!(full.read(), compact.read(), "ordering and pixels");

    // A byte-identical repeated batch reuses both instance snapshots. Runs are
    // still submitted; snapshot reuse must not be reported as uploaded bytes.
    let (a2, b2) = (full.trace(), compact.trace());
    scene(&mut full);
    scene(&mut compact);
    full.flush();
    compact.flush();
    assert_eq!(delta(full.trace(), a2), (1, 0, 0, 0));
    assert_eq!(delta(compact.trace(), b2), (5, 0, 0, 0));
    assert_eq!(full.read(), compact.read(), "replayed snapshots");
}
