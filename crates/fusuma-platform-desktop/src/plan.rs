//! Which backend the desktop draws with: the shared chooser, fed the facts of a computer.

use fusuma::platform::{Backend, Hardware, Machine, Plan, Render, RenderLayer};

/// The backends this crate links: sumie always; the integer renderer with the `integer` feature.
pub const LINKED: &[Backend] = &[
    #[cfg(feature = "integer")]
    Backend::Integer,
    Backend::Sumie,
];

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
    use fusuma::platform::BackendSetting;

    fn pin(b: Backend) -> RenderLayer {
        RenderLayer {
            backend: Some(BackendSetting::Fixed(b)),
            ..RenderLayer::EMPTY
        }
    }

    #[test]
    fn a_computer_draws_with_sumie_with_or_without_a_gpu() {
        for gpu in [true, false] {
            assert_eq!(plan_for(800, 600, gpu, &[]).unwrap().uses, Backend::Sumie);
        }
    }

    #[test]
    fn a_window_of_no_size_has_no_plan_and_memory_never_refuses_a_desktop() {
        assert!(plan_for(0, 600, true, &[]).is_none());
        let p = plan_for(16_000, 16_000, false, &[]).unwrap();
        assert_eq!(p.fit, fusuma::platform::Fit::Fits);
    }

    #[cfg(feature = "integer")]
    #[test]
    fn the_integer_renderer_is_used_when_asked_for_and_never_chosen() {
        for gpu in [false, true] {
            assert_ne!(plan_for(320, 240, gpu, &[]).unwrap().uses, Backend::Integer);
            let p = plan_for(800, 600, gpu, &[pin(Backend::Integer)]).unwrap();
            assert_eq!(p.uses, Backend::Integer);
        }
    }

    #[cfg(not(feature = "integer"))]
    #[test]
    fn a_backend_the_desktop_does_not_link_is_replaced_and_the_plan_says_so() {
        let p = plan_for(800, 600, true, &[pin(Backend::Integer)]).unwrap();
        // Nothing lighter is built in: the lightest heavier one.
        assert_eq!(
            (p.choice.backend, p.uses),
            (Backend::Integer, Backend::Sumie)
        );
        assert!(
            p.to_string()
                .contains("integer is not built in, using sumie"),
            "{p}"
        );
    }
}
