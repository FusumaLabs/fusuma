//! Animated path/text damage replay: full pixels, not a timing or cross-engine oracle.
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, PathCmd, Point, Probe, Rect, Renderer, TextStyle};
use sumie::{Embedded, Frame, Frame32};

const W: usize = 96;
const H: usize = 72;
const BG: Color = Color::BLACK;
const DAMAGE: [Rect; 2] = [Rect::new(4, 20, 38, 45), Rect::new(42, 20, 38, 45)];

fn rgba() -> Embedded<Frame32<[u32; W * H]>, [u32; 0]> {
    Embedded::new(Frame32::new(W as u16, H as u16, [0; W * H]).unwrap())
}

fn rgb565() -> Embedded<Frame<[u16; W * H]>> {
    Embedded::new(Frame::new(W as u16, H as u16, [0; W * H]).unwrap())
}

// The paths have identical bounds but two different outlines. The recurring frames
// also move the same local path to different integer offsets and then bring it back.
fn scene<R: Renderer>(r: &mut R, frame: usize)
where
    R::Error: core::fmt::Debug,
{
    r.fill_rect(Rect::new(2, 4, 28, 4), 0, Color::WHITE)
        .unwrap();
    let notch = if frame.is_multiple_of(2) { 5 } else { 21 };
    let path = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(26, 0)),
        PathCmd::LineTo(Point::new(26, 18)),
        PathCmd::LineTo(Point::new(0, 18)),
        PathCmd::LineTo(Point::new(notch, 9)),
        PathCmd::Close,
    ];
    r.save().unwrap();
    r.translate(9 + (frame % 3) as i32 * 8, 27).unwrap();
    r.fill_path(&path, Color::WHITE).unwrap();
    r.restore().unwrap();
    let text = if frame.is_multiple_of(2) { "v0" } else { "v1" };
    r.draw_text(
        text,
        Point::new(12 + (frame % 3) as i32 * 8, 49),
        &TextStyle::new(10, Color::WHITE),
    )
    .unwrap();
}

fn check_sequence<R: Renderer + Probe>(
    mut retained: R,
    mut fresh: R,
    mut reset: impl FnMut(&mut R),
) -> (R, R)
where
    R::Error: core::fmt::Debug,
{
    retained.clear(BG).unwrap();
    scene(&mut retained, 0);
    // Revisiting 0 and 1 exercises both warmed shapes after intervening geometry.
    for frame in [0, 1, 2, 3, 4, 0, 2, 1] {
        reset(&mut fresh);
        fresh.clear(BG).unwrap();
        scene(&mut fresh, frame);
        for damage in DAMAGE {
            retained.save().unwrap();
            retained.clip(damage).unwrap();
            retained
                .fill_rect(Rect::new(0, 0, W as u32, H as u32), 0, BG)
                .unwrap();
            scene(&mut retained, frame);
            retained.restore().unwrap();
        }
        let mut partial_coverage = false;
        for y in 0..H as i32 {
            for x in 0..W as i32 {
                let expected = fresh.pixel(x, y).unwrap();
                assert_eq!(
                    retained.pixel(x, y),
                    Some(expected),
                    "frame {frame}, pixel ({x},{y})"
                );
                // Every source and the background are opaque black/white. Restrict
                // the witness to the vector, away from the static bar and text.
                partial_coverage |= (27..37).contains(&y) && expected.r > 0 && expected.r < 255;
            }
        }
        assert!(partial_coverage, "frame {frame} lost antialiased coverage");
    }
    (retained, fresh)
}

#[test]
fn animated_vector_text_split_damage_matches_fresh_cpu() {
    let _ = check_sequence(rgba(), rgba(), |r| *r = rgba());
    let _ = check_sequence(rgb565(), rgb565(), |r| *r = rgb565());
}

#[cfg(feature = "gpu")]
#[test]
fn animated_vector_text_split_damage_matches_cold_gpu() {
    use sumie::gpu::{Gpu, GpuError};
    let retained = match Gpu::new(W as u32, H as u32) {
        Ok(gpu) => gpu,
        Err(GpuError::NoAdapter) if std::env::var_os("SUMIE_GPU_REQUIRED").is_none() => {
            eprintln!("SKIPPED: GPU adapter unavailable");
            return;
        }
        Err(error) => panic!("GPU initialization: {error}"),
    };
    // A matching AdapterInfo alone can describe two identical physical adapters.
    // Use the same device and queue for both renderers instead.
    let fresh = Gpu::with_device(
        retained.device().clone(),
        retained.queue().clone(),
        W as u32,
        H as u32,
    )
    .expect("reference renderer on the retained device");
    eprintln!("Q6_SHARED_ADAPTER={:?}", fresh.device().adapter_info());
    // Constructing `fresh` installs the latest callbacks on the shared device;
    // its status below must therefore be checked for failures of either renderer.
    let (retained, fresh) = check_sequence(retained, fresh, |r| {
        // Recreate target and path/glyph atlas, so the reference has cold GPU
        // coverage while the damage renderer retains and reuses its cache.
        r.resize(W as u32, H as u32).unwrap();
    });
    retained.status().expect("retained GPU failed");
    fresh.status().expect("reference GPU failed");
}
