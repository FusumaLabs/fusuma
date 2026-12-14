//! Showing sumie's GPU engine in the page: the canvas's WebGPU context on the engine's device, and the picture copied
//! into the canvas's texture on the GPU each frame. Nothing is read back.

use fusuma::sumie::gpu::{Gpu, wgpu};
use web_sys::HtmlCanvasElement;

/// The canvas's surface and how it is set up.
pub struct Shown {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl Shown {
    /// The GPU engine of `w` x `h` and the surface of `canvas` it shows on, when the browser has WebGPU. The adapter
    /// is asked for before the canvas is touched: a canvas whose context is WebGPU can no longer give a 2D one, so on
    /// any failure before that the host still draws on the CPU.
    ///
    /// # Errors
    /// Why there is no GPU drawing (no WebGPU, no adapter, no surface on the canvas).
    pub async fn open(canvas: &HtmlCanvasElement, w: u32, h: u32) -> Result<(Self, Gpu), String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let gpu = Gpu::request(&instance, None, w, h)
            .await
            .map_err(|e| format!("no WebGPU: {e:?}"))?;
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|e| format!("no WebGPU surface on the canvas: {e}"))?;
        let config = wgpu::SurfaceConfiguration {
            // The picture is BGRA8, which every WebGPU canvas takes.
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: wgpu::TextureFormat::Bgra8Unorm,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: Vec::new(),
            color_space: wgpu::SurfaceColorSpace::default(),
        };
        surface.configure(gpu.device(), &config);
        Ok((Self { surface, config }, gpu))
    }

    /// A GPU engine of `w` x `h` on the device of `gpu`, and the surface set up for that size.
    ///
    /// # Errors
    /// When the size is one the device takes no texture of.
    pub fn resize(&mut self, gpu: &Gpu, w: u32, h: u32) -> Result<Gpu, String> {
        let next = Gpu::with_device(gpu.device().clone(), gpu.queue().clone(), w, h)
            .map_err(|e| format!("no GPU engine: {e:?}"))?;
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(gpu.device(), &self.config);
        Ok(next)
    }

    /// Shows the picture of `gpu`: copied into the canvas's texture on the GPU; the browser shows it when this frame's
    /// callback returns.
    pub fn present(&mut self, gpu: &Gpu) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.surface.configure(gpu.device(), &self.config);
                frame
            }
            _ => {
                self.surface.configure(gpu.device(), &self.config);
                return;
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
    }
}
