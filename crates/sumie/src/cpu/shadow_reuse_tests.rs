//! Controls for a prospective ordinary-shadow coverage cache. These capture the real CPU-to-GPU runs, before
//! GPU masks and blending. They do not model transformed shadows, inner shadows, cut elevations or GPU completion.

use alloc::vec;
use alloc::vec::Vec;
use fusuma_render::{Color, Rect, Renderer, Shadow};

use super::RunSink;

const SIDE: usize = 96;

fn shadow(x: i32, y: i32, radius: u32, spec: Shadow, clip: Rect) -> Vec<u8> {
    let mut cpu = crate::new(SIDE as u32, SIDE as u32).expect("nonempty image");
    cpu.clip(clip).expect("clip on memory target");
    cpu.run_sink = Some(RunSink::default());
    cpu.draw_shadow(Rect::new(x, y, 24, 19), radius, spec)
        .expect("shadow on memory target");
    let sink = cpu.run_sink.take().expect("installed run sink");
    let mut mask = vec![0; SIDE * SIDE];
    for run in sink.runs {
        assert!(run.x >= 0 && run.y >= 0);
        let start = run.y as usize * SIDE + run.x as usize;
        for n in 0..run.n as usize {
            let a = if run.at == u32::MAX {
                run.flat
            } else {
                sink.alpha[run.at as usize + n]
            };
            assert_eq!(mask[start + n], 0, "ordinary shadow runs must not overlap");
            mask[start + n] = a;
        }
    }
    mask
}

const FULL: Rect = Rect::new(0, 0, SIDE as u32, SIDE as u32);

#[test]
fn shadow_runs_follow_integer_translation_and_rgb_not_geometry() {
    let mut s = Shadow::drop(7, 2, 137);
    s.offset.0 = -2;
    s.spread = 3;
    s.color = Color::rgba(22, 75, 181, 137);
    let baseline = shadow(26, 28, 8, s, FULL);
    s.color = Color::rgba(200, 17, 7, 137);
    let moved = shadow(33, 39, 8, s, FULL);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let expected = if x >= 7 && y >= 11 {
                baseline[(y - 11) * SIDE + x - 7]
            } else {
                0
            };
            assert_eq!(moved[y * SIDE + x], expected, "{x},{y}");
        }
    }
    let different_corner = shadow(26, 28, 2, s, FULL);
    assert_ne!(baseline, different_corner);
    s.spread = -2;
    assert_ne!(baseline, shadow(26, 28, 8, s, FULL));
}

#[test]
fn shadow_runs_are_preclipped_and_cannot_be_reused_as_full_coverage() {
    let s = Shadow::drop(8, 1, 200);
    let full = shadow(26, 28, 8, s, FULL);
    let clip = Rect::new(32, 31, 12, 14);
    let clipped = shadow(26, 28, 8, s, clip);
    assert_ne!(full, clipped);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let inside = (32..44).contains(&x) && (31..45).contains(&y);
            assert_eq!(
                clipped[y * SIDE + x],
                if inside { full[y * SIDE + x] } else { 0 }
            );
        }
    }
}

#[test]
fn opaque_eight_bit_runs_are_not_an_exact_opacity_independent_mask() {
    let mut s = Shadow::drop(9, 0, 255);
    let opaque = shadow(26, 28, 8, s, FULL);
    let mut different = false;
    // A cached 8-bit opaque mask multiplied by the new opacity rounds twice; the analytic path scales its
    // 0..=256 share by that opacity directly. Find an actual differing pixel rather than asserting a tolerance.
    for a in 1..255 {
        s.color.a = a;
        let actual = shadow(26, 28, 8, s, FULL);
        if actual
            .iter()
            .zip(&opaque)
            .any(|(&got, &base)| got != ((u16::from(base) * u16::from(a) + 127) / 255) as u8)
        {
            different = true;
            break;
        }
    }
    assert!(different, "fixture must expose opacity double rounding");
}
