//! Which Vello backend the desktop draws with: the shared chooser, fed the facts of a computer.

use fusuma::platform::{Backend, Hardware, Machine, Plan, Render, RenderLayer};

/// The backends this crate links: Vello always; the integer renderer with the `integer` feature and Fusuma's own, `sumie`,
/// with `sumie`, each only when asked for (a computer always has what Vello needs).
pub const LINKED: &[Backend] = &[
    #[cfg(feature = "integer")]
    Backend::Integer,
    #[cfg(feature = "sumie")]
    Backend::Sumie,
    Backend::VelloCpu,
    Backend::VelloGpu,
];

/// What a computer has, as far as the choice cares: memory is not a constraint (a frame is a few megabytes),
/// and `gpu` says whether `wgpu` found an adapter.
pub fn hardware(gpu: bool) -> Hardware {
    Hardware {
        ram_kb: u32::MAX / 2,
        psram_kb: 0,
        fpu: true,
        // The targets `fearless_simd` has code for: on another one Vello runs its scalar fallback.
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
    fn a_computer_with_a_gpu_draws_on_it_and_one_without_draws_on_the_cpu() {
        assert_eq!(
            plan_for(800, 600, true, &[]).unwrap().uses,
            Backend::VelloGpu
        );
        assert_eq!(
            plan_for(800, 600, false, &[]).unwrap().uses,
            Backend::VelloCpu
        );
    }

    #[test]
    fn the_layers_override_the_hardware_and_the_build_beats_the_file() {
        assert_eq!(
            plan_for(800, 600, true, &[pin(Backend::VelloCpu)])
                .unwrap()
                .uses,
            Backend::VelloCpu
        );
        let layers = [pin(Backend::VelloGpu), pin(Backend::VelloCpu)];
        assert_eq!(
            plan_for(800, 600, true, &layers).unwrap().uses,
            Backend::VelloCpu
        );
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

    #[cfg(feature = "sumie")]
    #[test]
    fn sumie_is_used_when_asked_for_and_never_chosen() {
        for gpu in [false, true] {
            assert_ne!(plan_for(320, 240, gpu, &[]).unwrap().uses, Backend::Sumie);
            let p = plan_for(800, 600, gpu, &[pin(Backend::Sumie)]).unwrap();
            assert_eq!(p.uses, Backend::Sumie);
        }
    }

    /// A backend not built in is replaced by the nearest lighter one, else the lightest heavier one (the shared rule).
    #[cfg(not(feature = "sumie"))]
    #[test]
    fn sumie_not_built_in_is_replaced() {
        let p = plan_for(800, 600, false, &[pin(Backend::Sumie)]).unwrap();
        let want = if cfg!(feature = "integer") {
            Backend::Integer
        } else {
            Backend::VelloCpu
        };
        assert_eq!(p.uses, want);
    }

    #[cfg(not(feature = "integer"))]
    #[test]
    fn a_backend_the_desktop_does_not_link_is_replaced_and_the_plan_says_so() {
        let p = plan_for(800, 600, true, &[pin(Backend::Integer)]).unwrap();
        // Nothing lighter is built in: the lightest heavier one.
        let (want, name) = if cfg!(feature = "sumie") {
            (Backend::Sumie, "sumie")
        } else {
            (Backend::VelloCpu, "vello-cpu")
        };
        assert_eq!((p.choice.backend, p.uses), (Backend::Integer, want));
        assert!(
            p.to_string()
                .contains(&format!("integer is not built in, using {name}")),
            "{p}"
        );
    }
}
