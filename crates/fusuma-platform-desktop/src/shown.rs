//! Showing the GPU engine's picture in a window: the window's surface on the same device, and the picture copied into
//! it on the GPU each time it is shown. Nothing is read back.

use std::sync::Arc;

use fusuma::sumie::gpu::{Gpu, wgpu};
use winit::window::Window;

/// A window's surface and how it is set up.
pub struct Shown {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl core::fmt::Debug for Shown {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Shown")
            .field("format", &self.config.format)
            .field("size", &(self.config.width, self.config.height))
            .finish_non_exhaustive()
    }
}

impl Shown {
    /// The surface of `window` and a GPU engine of `w` x `h` on a device that can show it.
    ///
    /// # Errors
    /// When there is no adapter or device for the window, or its surface takes no copy of the picture (a format other
    /// than BGRA8, or no copy into it): the host then draws on the CPU.
    pub fn open(window: Arc<Window>, w: u32, h: u32) -> anyhow::Result<(Self, Gpu)> {
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window)
            .map_err(|e| anyhow::anyhow!("no GPU surface for the window: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| anyhow::anyhow!("no GPU adapter for the window: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("fusuma window"),
            ..Default::default()
        }))
        .map_err(|e| anyhow::anyhow!("no GPU device: {e}"))?;
        let caps = surface.get_capabilities(&adapter);
        // The picture is BGRA8: copied as it is into a surface of BGRA8 (sRGB or not, the bytes are the same).
        let format = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Bgra8UnormSrgb,
        ]
        .into_iter()
        .find(|f| caps.formats.contains(f))
        .ok_or_else(|| anyhow::anyhow!("the window takes none of BGRA8: {:?}", caps.formats))?;
        if !caps.usages.contains(wgpu::TextureUsages::COPY_DST) {
            anyhow::bail!("the window's surface takes no copy");
        }
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: Vec::new(),
            color_space: wgpu::SurfaceColorSpace::default(),
        };
        surface.configure(&device, &config);
        let gpu = Gpu::with_device(device, queue, w, h)
            .map_err(|e| anyhow::anyhow!("no GPU engine: {e:?}"))?;
        Ok((Self { surface, config }, gpu))
    }

    /// A GPU engine of `w` x `h` on the device of `gpu`, and the surface set up for that size.
    ///
    /// # Errors
    /// When the size is one the device takes no texture of.
    pub fn resize(&mut self, gpu: &Gpu, w: u32, h: u32) -> anyhow::Result<Gpu> {
        let next = Gpu::with_device(gpu.device().clone(), gpu.queue().clone(), w, h)
            .map_err(|e| anyhow::anyhow!("no GPU engine: {e:?}"))?;
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(gpu.device(), &self.config);
        Ok(next)
    }

    /// Shows the picture of `gpu`: copied into the window's next texture on the GPU, and that presented.
    ///
    /// # Errors
    /// When the surface gives no texture (it was lost: it is set up again, and the next frame shows).
    pub fn present(&mut self, gpu: &Gpu) -> anyhow::Result<()> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            // Shown this once, and the surface set up again for the next.
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.surface.configure(gpu.device(), &self.config);
                frame
            }
            // Hidden, or no texture in time: the next frame shows.
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                return Ok(());
            }
            other => {
                self.surface.configure(gpu.device(), &self.config);
                anyhow::bail!("the window gave no texture: {other:?}");
            }
        };
        let picture = gpu.texture();
        let size = wgpu::Extent3d {
            width: self.config.width.min(picture.width()),
            height: self.config.height.min(picture.height()),
            depth_or_array_layers: 1,
        };
        let mut encoder = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fusuma show"),
            });
        encoder.copy_texture_to_texture(
            picture.as_image_copy(),
            frame.texture.as_image_copy(),
            size,
        );
        gpu.queue().submit([encoder.finish()]);
        gpu.queue().present(frame);
        Ok(())
    }
}
