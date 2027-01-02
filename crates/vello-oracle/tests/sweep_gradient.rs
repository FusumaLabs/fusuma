//! Check each renderer against angular geometry, not against another renderer.

use fusuma_render::{Color, Gradient, Probe, Rect, Renderer};

fn check_sweeps<R: Renderer + Probe>(name: &str, renderer: &mut R)
where
    R::Error: core::fmt::Debug,
{
    let mut at_90 = Vec::new();
    for degrees in [0, 37, 90, 450] {
        renderer
            .fill_gradient(
                Rect::new(3, 5, 33, 33),
                4,
                Gradient::sweep(Color::rgb(0, 0, 0), Color::rgb(255, 255, 255), degrees),
            )
            .expect("sweep must render");
        let mut samples = Vec::new();
        // Equal radius from the center pixel (19, 21). Include a diagonal so
        // the two cases with a cardinal seam still have four checked samples.
        for (dx, dy) in [(5, 0), (0, 5), (-5, 0), (0, -5), (3, -4)] {
            let turn = (f64::from(dx).atan2(-f64::from(dy)).to_degrees() - f64::from(degrees))
                .rem_euclid(360.0);
            let pixel = renderer
                .pixel(19 + dx, 21 + dy)
                .expect("sample lies inside the sweep");
            samples.push(pixel);
            if turn == 0.0 {
                continue;
            }
            let expected = (turn * 255.0 / 360.0).round();
            assert_eq!(pixel.a, 255, "{name} {degrees}° ({dx}, {dy})");
            for channel in [pixel.r, pixel.g, pixel.b] {
                assert!(
                    (f64::from(channel) - expected).abs() <= 3.0,
                    "{name} {degrees}° ({dx}, {dy}): got {pixel:?}, expected gray {expected}"
                );
            }
        }
        if degrees == 0 {
            let contrast = samples[2].r.abs_diff(samples[0].r);
            assert!(
                contrast.abs_diff(128) <= 3,
                "{name}: east/west contrast {contrast}"
            );
        } else if degrees == 90 {
            at_90 = samples;
        } else if degrees == 450 {
            assert_eq!(at_90, samples, "{name}: 450° must normalize to 90°");
        }
    }
}

#[test]
fn vello_cpu_rotated_sweeps() {
    check_sweeps("Vello CPU", &mut vello_oracle::new(41, 41).unwrap());
}

#[test]
fn sumie_cpu_rotated_sweeps() {
    check_sweeps("Sumie CPU", &mut sumie::new(41, 41).unwrap());
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a working GPU adapter; run explicitly"]
fn vello_gpu_rotated_sweeps() {
    check_sweeps("Vello GPU", &mut vello_oracle::gpu::new(41, 41).unwrap());
}
