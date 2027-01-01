//! Matched clipped-opacity control; Hybrid is not Vello Compute.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "support/clipped_opacity.rs"]
mod clipped_opacity;

use clipped_opacity::{CLIP, HEIGHT, INK, WIDTH, expected};
use fusuma_render::{Color, Filter, Probe, Rect, Renderer};

fn rect((x, y, w, h): (i32, i32, u32, u32)) -> Rect {
    Rect::new(x, y, w, h)
}

fn frame<R: Renderer>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    r.clear(Color::BLACK).expect("clear");
    r.save().expect("save");
    r.clip(rect(CLIP)).expect("clip");
    // The full layer contains the ink and clip; the clip is the output boundary.
    assert!(
        r.push_filter_layer(Rect::new(0, 0, WIDTH, HEIGHT), Filter::Opacity(500))
            .expect("opacity"),
        "unsupported opacity is not a passing comparison"
    );
    r.fill_rect(rect(INK), 0, Color::WHITE).expect("fill");
    r.pop_layer().expect("pop");
    r.restore().expect("restore");
}

fn assert_pixels<R: Probe>(name: &str, r: &R) {
    let mut gray = 0;
    for y in 0..HEIGHT as i32 {
        for x in 0..WIDTH as i32 {
            let [red, green, blue, alpha] = expected(x, y);
            let want = Color::rgba(red, green, blue, alpha);
            let actual = r
                .pixel(x, y)
                .unwrap_or_else(|| panic!("{name} missing readback ({x},{y})"));
            assert_eq!(actual, want, "{name} ({x},{y})");
            gray += usize::from(red != 0);
        }
    }
    assert_eq!(gray, 18 * 13, "nonempty clipped effect");
}

#[test]
fn clipped_opacity_sumie_gpu_and_vello_hybrid_match_integer_scene() {
    let mut sumie = match sumie::gpu::Gpu::new(WIDTH, HEIGHT) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU required: {error}")
        }
        Err(error) => {
            eprintln!("missing GPU: {error}; no comparison performed");
            return;
        }
    };
    eprintln!(
        "sumie GPU and vello_gpu 0.4.0 Hybrid, shared adapter: {:?}",
        sumie.device().adapter_info()
    );
    let mut hybrid = vello_oracle::gpu::from_device(
        sumie.device().clone(),
        sumie.queue().clone(),
        WIDTH,
        HEIGHT,
    )
    .expect("Hybrid scene");
    frame(&mut sumie);
    frame(&mut hybrid);
    assert_eq!(
        sumie.read().len(),
        (WIDTH * HEIGHT) as usize,
        "Sumie completed readback"
    );
    assert_pixels("Sumie GPU", &sumie);
    // Probe::pixel invokes the Hybrid scene's render/readback on first access.
    assert_pixels("Vello Hybrid 0.4.0", &hybrid);
    eprintln!("Vello Compute: unsupported in this adapter; no capture or comparison");
}

#[test]
fn hybrid_declines_drop_shadow_instead_of_claiming_effect_support() {
    let gpu = match sumie::gpu::Gpu::new(4, 4) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU required: {error}")
        }
        Err(error) => {
            eprintln!("missing GPU: {error}; no capability check performed");
            return;
        }
    };
    let mut hybrid =
        vello_oracle::gpu::from_device(gpu.device().clone(), gpu.queue().clone(), 4, 4)
            .expect("Hybrid scene");
    let supported = hybrid
        .push_filter_layer(
            Rect::new(0, 0, 4, 4),
            Filter::DropShadow {
                offset: (1, 1),
                sigma: 0,
                color: Color::WHITE,
            },
        )
        .expect("shadow request");
    assert!(
        !supported,
        "a declined filter must not be reported as a comparable shadow"
    );
    hybrid.pop_layer().expect("pop declined fallback group");
}
