use alloc::boxed::Box;

use crate::Rgba;
use crate::gpu::{Gpu, wgpu};

/// The renderer picked at startup by [`Sumie::auto`].
#[derive(Debug)]
pub enum Sumie {
    /// A GPU renderer whose picture lives in a texture.
    Gpu(Box<Gpu>),
    /// A CPU renderer whose picture lives in RGBA8 memory.
    Cpu(Box<Rgba>),
}

impl Sumie {
    /// Try the GPU first, then fall back to an RGBA8 CPU renderer if GPU setup fails.
    ///
    /// Pass a surface to restrict the probe to adapters that can present to it, or `None` for offscreen drawing.
    /// This does not configure or present the surface. The successful choice (and the reason for a CPU fallback)
    /// is logged at INFO through the application's `log` logger.
    ///
    /// Returns `None` when either side is zero or exceeds `u16::MAX`.
    pub async fn auto(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        width: u32,
        height: u32,
    ) -> Option<Self> {
        match Gpu::request(instance, surface, width, height).await {
            Ok(gpu) => {
                log::info!("sumie: drawing on the GPU");
                Some(Self::Gpu(Box::new(gpu)))
            }
            Err(error) => {
                let cpu = crate::new(width, height)?;
                log::info!("sumie: drawing on the CPU ({error})");
                Some(Self::Cpu(Box::new(cpu)))
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use fusuma_render::{Color, Probe, Rect, Renderer};

    fn no_backends() -> wgpu::Instance {
        wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::empty(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        })
    }

    #[test]
    fn auto_draws_on_the_cpu_without_an_adapter() {
        let Some(Sumie::Cpu(mut cpu)) = pollster::block_on(Sumie::auto(&no_backends(), None, 8, 6))
        else {
            panic!("expected CPU fallback");
        };
        assert_eq!(
            cpu.fill_rect(Rect::new(0, 0, 8, 6), 0, Color::WHITE),
            Ok(())
        );
        assert_eq!(cpu.pixel(7, 5), Some(Color::WHITE));
        assert_eq!(cpu.pixel(8, 5), None);
    }

    #[test]
    fn auto_rejects_bad_sizes_without_picking_a_renderer() {
        let instance = no_backends();
        for (w, h) in [(0, 6), (8, 0), (65_536, 6), (8, 65_536)] {
            assert!(pollster::block_on(Sumie::auto(&instance, None, w, h)).is_none());
        }
    }

    #[test]
    fn auto_picks_the_gpu_when_it_can_open() {
        let instance = wgpu::Instance::default();
        match pollster::block_on(Sumie::auto(&instance, None, 8, 6)) {
            Some(Sumie::Gpu(gpu)) => {
                assert_eq!(gpu.texture().width(), 8);
                assert_eq!(gpu.texture().height(), 6);
            }
            Some(Sumie::Cpu(_)) => {
                let probe = pollster::block_on(Gpu::request(&instance, None, 8, 6));
                assert!(probe.is_err(), "auto chose CPU despite a working GPU");
                assert!(
                    std::env::var_os("SUMIE_GPU_REQUIRED").is_none(),
                    "{probe:?}"
                );
            }
            None => panic!("a valid size must pick a renderer"),
        }
    }
}
