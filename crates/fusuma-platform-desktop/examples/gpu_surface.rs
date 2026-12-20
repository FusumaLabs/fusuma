//! A same-device hosted GPU texture with a Fusuma button and dialog above it.

use fusuma::Length;
use fusuma::render::Rect;
use fusuma::sumie::gpu::wgpu;
use fusuma::ui::{ButtonVariant, Style, Theme, Tree};
use fusuma::{App, Pointer};
use fusuma_platform_desktop::{
    FormatSetting, GpuSurfaces, Options, PixelFormat, RenderLayer, run_with_gpu_surfaces,
};

struct Demo {
    tree: Tree<64>,
    theme: Theme,
    bounds: Rect,
}

impl Demo {
    fn new(width: u32, height: u32) -> Self {
        let mut tree = Tree::new();
        let root = tree.column(None, Style::new()).expect("root");
        let surface = tree
            .surface(
                Some(root),
                1,
                Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
            )
            .expect("surface");
        tree.spacer(Some(surface), Style::new().height(Length::Fill(1)))
            .expect("spacer");
        tree.button(
            Some(surface),
            "UI above the GPU picture",
            ButtonVariant::Primary,
        )
        .expect("button");
        Self {
            tree,
            theme: Theme::DARK,
            bounds: Rect::new(0, 0, width, height),
        }
    }
}

impl App for Demo {
    fn pointer(&mut self, _: Pointer) {}
    fn key(&mut self, _: fusuma::Key) {}
    fn tick(&mut self, dt: u32) -> bool {
        self.tree.advance(&self.theme, dt)
    }
    fn frame<R: fusuma::render::Renderer>(&mut self, r: &mut R) -> Result<Option<Rect>, R::Error> {
        self.tree.update(r, &self.theme, self.bounds);
        self.tree.paint_frame(r, &self.theme, self.bounds)
    }
    fn frame_rects(&self) -> &[Rect] {
        self.tree.frame_rects()
    }
    fn redraw_all(&mut self) {
        self.tree.invalidate();
    }
    fn host_surfaces(&mut self, on: bool) {
        self.tree.set_host_surfaces(on);
    }
    fn paint_over<R: fusuma::render::Renderer>(
        &mut self,
        r: &mut R,
        id: u32,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.tree.paint_over(r, &self.theme, id, region)
    }
    fn paint_overlays<R: fusuma::render::Renderer>(
        &mut self,
        r: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.tree.paint_overlays(r, &self.theme, region)
    }
    fn paint_topmost<R: fusuma::render::Renderer>(
        &mut self,
        r: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.tree.paint_topmost(r, &self.theme, region)
    }
    fn layers(&self) -> Option<fusuma::LayerPlan> {
        Some(self.tree.layers())
    }
    fn resized(&mut self, width: u32, height: u32, _: u32) {
        self.bounds = Rect::new(0, 0, width, height);
        self.tree.invalidate();
    }
}

fn main() -> anyhow::Result<()> {
    let hosts = GpuSurfaces::new(Box::new(|_, _, device, queue, texture| {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("example viewport"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.1,
                            g: 0.3,
                            b: 0.7,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        queue.submit([encoder.finish()]);
        Ok(())
    }));
    let options = Options {
        title: "Fusuma hosted GPU surface",
        build: RenderLayer {
            pixels: Some(FormatSetting::Fixed(PixelFormat::Gpu)),
            fallback: Some(false),
            ..RenderLayer::EMPTY
        },
        ..Options::default()
    };
    run_with_gpu_surfaces(Demo::new, options, hosts)
}
