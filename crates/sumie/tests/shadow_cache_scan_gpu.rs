//! Opt-in shadow cache under mixed, over-capacity styles and changing scenes.
#![cfg(feature = "gpu-shadow-cache-trial")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Rect, Renderer, Shadow};
use sumie::gpu::Gpu;

fn gpu() -> Option<Gpu> {
    match Gpu::new(128, 128) {
        Ok(gpu) => Some(gpu),
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU is required: {error}");
        }
        Err(error) => {
            eprintln!("GPU unavailable; test skipped: {error}");
            None
        }
    }
}

fn scene(gpu: &mut Gpu, styles: u32, frame: u32) {
    gpu.clear(Color::rgb(20, 50, 70)).unwrap();
    for index in 0..12u32 {
        let mut shadow = Shadow::drop(6, 2, 137);
        shadow.color = if index % 2 == 0 {
            Color::rgba(30, 80, 190, 137)
        } else {
            Color::rgba(210, 40, 60, 137)
        };
        let x = 26 + i32::try_from(index % 4).unwrap() * 12 + i32::try_from(frame % 2).unwrap();
        let y = 26 + i32::try_from(index / 4).unwrap() * 12;
        gpu.draw_shadow(Rect::new(x, y, 18, 16), 3 + index % styles, shadow)
            .unwrap();
        if index == 5 {
            gpu.fill_rect(Rect::new(30, 30, 24, 20), 0, Color::rgba(200, 30, 80, 170))
                .unwrap();
        }
    }
}

#[test]
fn mixed_shadow_scans_match_trial_disabled_pixels() {
    let (Some(mut baseline), Some(mut trial)) = (gpu(), gpu()) else {
        return;
    };
    for styles in [1, 2, 4, 5, 6] {
        // Reset between workloads so the test witnesses real cold and warm starts.
        trial.set_shadow_cache_trial(true);
        let mut warm_hits = 0;
        for frame in 0..12 {
            let before = trial.shadow_cache_trial_hits();
            scene(&mut baseline, styles, frame);
            scene(&mut trial, styles, frame);
            baseline.flush();
            trial.flush();
            assert_eq!(
                baseline.read(),
                trial.read(),
                "styles={styles} frame={frame}"
            );
            let hits = trial.shadow_cache_trial_hits() - before;
            if frame >= 4 {
                warm_hits += hits;
                if styles <= 4 {
                    assert_eq!(hits, 12, "styles={styles} frame={frame}");
                } else {
                    assert!(hits >= 4, "styles={styles} frame={frame} hits={hits}");
                }
            }
        }
        eprintln!("styles={styles} warm hits={warm_hits}/96");
    }
}
