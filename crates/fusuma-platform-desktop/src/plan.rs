//! Which pixel format the desktop draws into: the shared chooser, fed the facts of a computer.

use fusuma::platform::{Hardware, Machine, PixelFormat, Plan, Render, RenderLayer};

/// The formats this crate links: both (RGB565 shows what a chip would draw), and the GPU engine with `gpu`.
#[cfg(not(feature = "gpu"))]
pub const LINKED: &[PixelFormat] = &[PixelFormat::Rgb565, PixelFormat::Rgba8];
/// The formats this crate links: both (RGB565 shows what a chip would draw), and the GPU engine with `gpu`.
#[cfg(feature = "gpu")]
pub const LINKED: &[PixelFormat] = &[PixelFormat::Rgb565, PixelFormat::Rgba8, PixelFormat::Gpu];

/// What a computer has, as far as the choice cares: memory is not a constraint (a frame is a few megabytes),
/// and `gpu` says whether a GPU was found.
pub fn hardware(gpu: bool) -> Hardware {
    Hardware {
        ram_kb: u32::MAX / 2,
        psram_kb: 0,
        fpu: true,
        simd: cfg!(any(
            target_arch = "x86",
            target_arch = "x86_64",
            target_arch = "aarch64",
            all(target_arch = "wasm32", target_feature = "simd128"),
        )),
        gpu,
    }
}

/// The plan for a window of `width` x `height`: the settings (`fusuma.toml`, then the build's layer) over the
/// automatic rule. `None` only for a window of no size.
pub fn plan_for(width: u32, height: u32, gpu: bool, layers: &[RenderLayer]) -> Option<Plan> {
    let machine = Machine {
        screen: (width > 0 && height > 0).then_some((width, height)),
        hardware: Some(hardware(gpu)),
        render: Render::layered(layers),
    };
    fusuma::platform::plan(&machine, None, LINKED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma::platform::FormatSetting;

    fn pin(b: PixelFormat) -> RenderLayer {
        RenderLayer {
            pixels: Some(FormatSetting::Fixed(b)),
            ..RenderLayer::EMPTY
        }
    }

    #[test]
    fn a_computer_draws_with_sumie_with_or_without_a_gpu() {
        for gpu in [true, false] {
            assert_eq!(
                plan_for(800, 600, gpu, &[]).unwrap().uses,
                PixelFormat::Rgba8
            );
        }
    }

    #[test]
    fn a_window_of_no_size_has_no_plan_and_memory_never_refuses_a_desktop() {
        assert!(plan_for(0, 600, true, &[]).is_none());
        let p = plan_for(16_000, 16_000, false, &[]).unwrap();
        assert_eq!(p.fit, fusuma::platform::Fit::Fits);
    }

    #[test]
    fn the_gpu_engine_is_used_when_asked_for_and_built_in_and_never_chosen() {
        for gpu in [false, true] {
            assert_ne!(plan_for(800, 600, gpu, &[]).unwrap().uses, PixelFormat::Gpu);
            let asked = plan_for(800, 600, gpu, &[pin(PixelFormat::Gpu)]).unwrap();
            // Without `gpu` the lighter RGBA8 draws.
            let built = if cfg!(feature = "gpu") {
                PixelFormat::Gpu
            } else {
                PixelFormat::Rgba8
            };
            assert_eq!(asked.uses, built);
        }
    }

    #[test]
    fn rgb565_is_used_when_asked_for_and_never_chosen() {
        for gpu in [false, true] {
            assert_ne!(
                plan_for(320, 240, gpu, &[]).unwrap().uses,
                PixelFormat::Rgb565
            );
            let p = plan_for(800, 600, gpu, &[pin(PixelFormat::Rgb565)]).unwrap();
            assert_eq!(p.uses, PixelFormat::Rgb565);
        }
    }
}
