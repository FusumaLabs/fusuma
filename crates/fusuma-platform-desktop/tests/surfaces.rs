#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The desktop host fills the surfaces of an app's layer plan and draws what the app put inside them over the host's picture.

use fusuma::Length;
use fusuma::fonts::FontSet;
use fusuma::platform::PixelFormat;
use fusuma::render::Rect;
use fusuma::ui::{ButtonVariant, Style, Tree};
use fusuma::{App, Pointer, Shell};
use fusuma_platform_desktop::{Canvas, Surfaces};

/// A tiny app whose tree a test builds by hand.
struct Rig {
    tree: Tree<64>,
    theme: fusuma::ui::Theme,
    bounds: Rect,
    #[cfg(feature = "gpu")]
    fail_pass: Option<&'static str>,
}

impl Rig {
    fn new(build: impl FnOnce(&mut Tree<64>)) -> Self {
        let mut tree = Tree::new();
        tree.column(None, Style::new()).unwrap();
        build(&mut tree);
        Self {
            tree,
            theme: fusuma::ui::Theme::DARK,
            bounds: Rect::new(0, 0, 320, 240),
            #[cfg(feature = "gpu")]
            fail_pass: None,
        }
    }

    /// A surface (`id`, `w` by `h`) with a spacer and a button inside it, so the button is at the bottom.
    fn player() -> Self {
        Self::new(|t| {
            let root = t.root_id();
            let size = Style::new()
                .width(Length::Fixed(200))
                .height(Length::Fixed(120));
            let s = t.surface(root, 5, size).unwrap();
            t.spacer(Some(s), Style::new().height(Length::Fill(1)))
                .unwrap();
            t.button(Some(s), "Play", ButtonVariant::Primary).unwrap();
            t.button(root, "Other", ButtonVariant::Primary).unwrap();
        })
    }
}

impl App for Rig {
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
        #[cfg(feature = "gpu")]
        if self.fail_pass == Some("over") {
            self.fail_pass = None;
            return injected_error(r);
        }
        self.tree.paint_over(r, &self.theme, id, region)
    }
    fn paint_overlays<R: fusuma::render::Renderer>(
        &mut self,
        r: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        #[cfg(feature = "gpu")]
        if self.fail_pass == Some("overlay") {
            self.fail_pass = None;
            return injected_error(r);
        }
        self.tree.paint_overlays(r, &self.theme, region)
    }
    fn paint_topmost<R: fusuma::render::Renderer>(
        &mut self,
        r: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        #[cfg(feature = "gpu")]
        if self.fail_pass == Some("topmost") {
            self.fail_pass = None;
            return injected_error(r);
        }
        self.tree.paint_topmost(r, &self.theme, region)
    }
    fn layers(&self) -> Option<fusuma::LayerPlan> {
        Some(self.tree.layers())
    }
}

/// Obtain a genuine renderer error while restoring every save that succeeded.
#[cfg(feature = "gpu")]
fn injected_error<R: fusuma::render::Renderer>(r: &mut R) -> Result<(), R::Error> {
    let mut saved = 0;
    loop {
        match r.save() {
            Ok(()) => {
                saved += 1;
                assert!(saved < 1024, "renderer did not enforce a state stack limit");
            }
            Err(error) => {
                for _ in 0..saved {
                    r.restore().expect("restore injected state");
                }
                return Err(error);
            }
        }
    }
}

fn rgb(c: u32) -> (u32, u32, u32) {
    ((c >> 16) & 255, (c >> 8) & 255, c & 255)
}

type Cell<T> = std::rc::Rc<std::cell::Cell<T>>;

fn cell<T>(v: T) -> Cell<T> {
    std::rc::Rc::new(std::cell::Cell::new(v))
}

fn canvas(format: PixelFormat) -> Option<Canvas> {
    let c = Canvas::new(format, 320, 240, FontSet::default());
    if c.is_none() {
        eprintln!("{} is not available here, skipped", format.name());
    }
    c
}

fn at(canvas: &Canvas, x: i32, y: i32) -> u32 {
    canvas.pixels()[y as usize * 320 + x as usize]
}

fn near(c: u32, want: u32) -> bool {
    let (a, b) = (rgb(c), rgb(want));
    a.0.abs_diff(b.0) < 8 && a.1.abs_diff(b.1) < 8 && a.2.abs_diff(b.2) < 8
}

/// A host that paints every surface one colour (by id) and counts how often it is asked.
fn colours(colour: &Cell<u32>, calls: &Cell<u32>) -> Surfaces {
    let (c, n) = (colour.clone(), calls.clone());
    Surfaces {
        pixels: Some(Box::new(move |_, _, px| {
            n.set(n.get() + 1);
            px.fill(c.get());
        })),
    }
}

/// The host's picture is in the window, with the app's button drawn over it, and a change of the surface follows.
fn a_surface_shows_the_hosts_picture_with_controls_over_it(format: PixelFormat) {
    let Some(mut canvas) = canvas(format) else {
        return;
    };
    let mut shell = Shell::new(Rig::player());
    let (colour, calls) = (cell(0x00C8_1EC8_u32), cell(0));
    let mut hosts = colours(&colour, &calls);
    canvas.frame_with(&mut shell, 0, &mut hosts).unwrap();
    assert_eq!(calls.get(), 1);
    let surface = shell.app.tree.layers().surfaces().next().unwrap().rect;
    // Where only the host draws: its colour, not the toolkit's background.
    let top = at(&canvas, surface.x + 100, surface.y + 5);
    assert!(near(top, 0xC81EC8), "{top:06x}");
    // The button inside the surface is drawn over it: not the host's colour.
    let btn = at(&canvas, surface.x + 8, surface.bottom() - 14);
    assert_ne!(btn, top, "the button is over the picture");
    assert_ne!(at(&canvas, 300, 5), top);
    // The host's picture changes by itself: tell the app, and the next frame shows it, the button still over it.
    colour.set(0x0020_C820);
    shell.app.tree.surface_changed(5);
    canvas.frame_with(&mut shell, 16, &mut hosts).unwrap();
    assert_eq!(calls.get(), 2);
    let top = at(&canvas, surface.x + 100, surface.y + 5);
    assert!(near(top, 0x20C820), "{top:06x}");
    assert_ne!(at(&canvas, surface.x + 8, surface.bottom() - 14), top);
    // A frame that touches nothing near the surface leaves it alone and does not ask the host.
    canvas.frame_with(&mut shell, 32, &mut hosts);
    assert_eq!(calls.get(), 2);
}

/// An open dialog over a surface is not covered by the host's picture, and is dimmed once, not once per frame.
fn a_dialog_stays_above_a_surface(format: PixelFormat) {
    let Some(mut canvas) = canvas(format) else {
        return;
    };
    let mut shell = Shell::new(Rig::new(|t| {
        let root = t.root_id();
        t.surface(
            root,
            5,
            Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
        )
        .unwrap();
        let d = t.dialog(root, Style::new().padding(12)).unwrap();
        t.button(Some(d), "Delete", ButtonVariant::Primary).unwrap();
        t.open_dialog(d);
    }));
    let (colour, calls) = (cell(0x00C8_1EC8_u32), cell(0));
    let mut hosts = colours(&colour, &calls);
    for step in 0..30 {
        shell.app.tick(30);
        canvas.frame_with(&mut shell, step * 30, &mut hosts);
    }
    // Away from the dialog: the host's picture with the scrim over it.
    let dim = at(&canvas, 4, 4);
    assert!(
        !near(dim, 0xC81EC8),
        "the scrim is over the picture: {dim:06x}"
    );
    // The dialog itself is over the picture: its middle is not the host's colour either.
    let middle = at(&canvas, 160, 120);
    assert!(!near(middle, 0xC81EC8), "{middle:06x}");
    // Another frame, the surface asked for again: the dimming does not pile up.
    shell.app.tree.surface_changed(5);
    canvas.frame_with(&mut shell, 2000, &mut hosts);
    assert_eq!(at(&canvas, 4, 4), dim, "dimmed once");
    assert_eq!(at(&canvas, 160, 120), middle);
}

/// A surface inside another one's children is over it, and what is over the outer one is under the inner one.
fn a_surface_nests_in_another(format: PixelFormat) {
    let Some(mut canvas) = canvas(format) else {
        return;
    };
    let mut shell = Shell::new(Rig::new(|t| {
        let root = t.root_id();
        let outer = t
            .surface(
                root,
                5,
                Style::new()
                    .width(Length::Fixed(200))
                    .height(Length::Fixed(120)),
            )
            .unwrap();
        t.surface(
            Some(outer),
            6,
            Style::new()
                .width(Length::Fixed(60))
                .height(Length::Fixed(40)),
        )
        .unwrap();
    }));
    let mut hosts = Surfaces {
        pixels: Some(Box::new(|id, _, px| {
            px.fill(if id == 5 { 0x00C8_0000 } else { 0x0000_C800 });
        })),
    };
    canvas.frame_with(&mut shell, 0, &mut hosts).unwrap();
    let plan = shell.app.tree.layers();
    let ids: Vec<_> = plan.layers().iter().map(|l| l.kind).collect();
    assert_eq!(
        ids,
        [
            fusuma::LayerKind::Ui,
            fusuma::LayerKind::Surface(5),
            fusuma::LayerKind::Over(5),
            fusuma::LayerKind::Surface(6),
        ]
    );
    let outer = plan.surfaces().next().unwrap().rect;
    let inner = plan.surfaces().nth(1).unwrap().rect;
    assert!(near(
        at(&canvas, outer.right() - 4, outer.bottom() - 4),
        0xC80000
    ));
    let c = (inner.x + 20, inner.y + 10);
    assert!(
        near(at(&canvas, c.0, c.1), 0x00C800),
        "the inner one is on top"
    );
}

/// A surface in a list that scrolls is drawn only inside the list, but the host is given the whole of it.
fn a_surface_in_a_list_stays_in_the_list(format: PixelFormat) {
    let Some(mut canvas) = canvas(format) else {
        return;
    };
    let mut seen = None;
    let mut shell = Shell::new(Rig::new(|t| {
        let root = t.root_id();
        let list = t
            .scroll(root, Style::new().height(Length::Fixed(80)))
            .unwrap();
        t.surface(
            Some(list),
            5,
            Style::new()
                .width(Length::Fixed(200))
                .height(Length::Fixed(300)),
        )
        .unwrap();
        t.button(root, "Below", ButtonVariant::Primary).unwrap();
    }));
    let size = std::rc::Rc::new(std::cell::Cell::new((0, 0)));
    let s = size.clone();
    let mut hosts = Surfaces {
        pixels: Some(Box::new(move |_, rect, px| {
            s.set((rect.w, rect.h));
            px.fill(0x00C8_1EC8);
        })),
    };
    canvas.frame_with(&mut shell, 0, &mut hosts).unwrap();
    let layer = shell.app.tree.layers().surfaces().next().copied().unwrap();
    seen.replace(layer);
    assert_eq!(size.get(), (200, 300), "the host gets the whole surface");
    assert_eq!(layer.visible.h, 80, "only the list's height can be seen");
    // Just under the list: the button's row, not the host's picture.
    let below = at(&canvas, 4, layer.visible.bottom() + 2);
    assert!(!near(below, 0xC81EC8), "{below:06x}");
    assert!(near(at(&canvas, 100, layer.visible.y + 10), 0xC81EC8));
}

/// A surface inside an open dialog is above the dialog and the dimmed picture, and above a surface that lies under both.
fn a_surface_in_a_dialog_is_above_the_dialog(format: PixelFormat) {
    let Some(mut canvas) = canvas(format) else {
        return;
    };
    let mut shell = Shell::new(Rig::new(|t| {
        let root = t.root_id();
        t.surface(
            root,
            1,
            Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
        )
        .unwrap();
        let d = t.dialog(root, Style::new().padding(12)).unwrap();
        t.surface(
            Some(d),
            2,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(60)),
        )
        .unwrap();
        t.button(Some(d), "Close", ButtonVariant::Primary).unwrap();
        t.open_dialog(d);
    }));
    let mut hosts = Surfaces {
        pixels: Some(Box::new(|id, _, px| {
            px.fill(if id == 1 { 0x00C8_0000 } else { 0x0000_C800 });
        })),
    };
    for step in 0..30 {
        shell.app.tick(30);
        canvas.frame_with(&mut shell, step * 30, &mut hosts);
    }
    let plan = shell.app.tree.layers();
    let order: Vec<_> = plan.layers().iter().map(|l| (l.kind, l.above)).collect();
    assert_eq!(
        order,
        [
            (fusuma::LayerKind::Ui, false),
            (fusuma::LayerKind::Surface(1), false),
            (fusuma::LayerKind::Surface(2), true)
        ]
    );
    let inner = plan.surfaces().nth(1).unwrap().rect;
    let c = at(&canvas, inner.x + 50, inner.y + 30);
    assert!(
        near(c, 0x00C800),
        "the video in the dialog is not covered: {c:06x}"
    );
    // Under the dialog the first one is dimmed, not covered by the dialog's panel.
    let dim = at(&canvas, 4, 4);
    assert!(!near(dim, 0xC80000) && rgb(dim).0 > 0x40, "{dim:06x}");
    // It stays right when the first surface is drawn again.
    shell.app.tree.surface_changed(1);
    canvas.frame_with(&mut shell, 5000, &mut hosts);
    assert_eq!(at(&canvas, 4, 4), dim);
    assert!(near(at(&canvas, inner.x + 50, inner.y + 30), 0x00C800));
}

macro_rules! in_rgba8 {
    ($($name:ident),*) => {$(
        mod $name {
            use super::*;
            #[test]
            fn in_rgba8() { super::$name(PixelFormat::Rgba8); }
        }
    )*};
}

in_rgba8!(
    a_surface_shows_the_hosts_picture_with_controls_over_it,
    a_dialog_stays_above_a_surface,
    a_surface_nests_in_another,
    a_surface_in_a_list_stays_in_the_list,
    a_surface_in_a_dialog_is_above_the_dialog
);

#[cfg(feature = "gpu")]
mod gpu_host {
    use super::*;
    use fusuma::sumie::gpu::wgpu;
    use fusuma_platform_desktop::GpuSurfaces;
    use std::{cell::RefCell, rc::Rc};

    fn clear(colour: Rc<std::cell::Cell<bool>>, seen: Rc<RefCell<Vec<(u32, u32)>>>) -> GpuSurfaces {
        GpuSurfaces::new(Box::new(move |_, rect, device, queue, texture| {
            seen.borrow_mut().push((rect.w, rect.h));
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hosted-surface-test"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(if colour.get() {
                                wgpu::Color::GREEN
                            } else {
                                wgpu::Color::RED
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_viewport(0.0, 0.0, rect.w as f32, rect.h as f32, 0.0, 1.0);
            }
            queue.submit([encoder.finish()]);
            Ok(())
        }))
    }

    #[test]
    fn cpu_canvas_reports_gpu_unavailable() {
        let mut canvas = Canvas::new(PixelFormat::Rgba8, 320, 240, FontSet::default()).unwrap();
        let mut shell = Shell::new(Rig::player());
        let mut host = clear(cell(false), Rc::new(RefCell::new(Vec::new())));
        assert!(
            canvas
                .frame_with_gpu(&mut shell, 0, &mut host)
                .unwrap_err()
                .to_string()
                .contains("require a GPU")
        );
    }

    #[test]
    fn gpu_surface_is_clipped_and_dialog_stays_on_top() {
        let Some(mut canvas) = canvas(PixelFormat::Gpu) else {
            assert!(
                std::env::var_os("SUMIE_GPU_REQUIRED").is_none(),
                "GPU required"
            );
            return;
        };
        let mut shell = Shell::new(Rig::new(|t| {
            let root = t.root_id();
            let list = t
                .scroll(root, Style::new().height(Length::Fixed(80)))
                .unwrap();
            t.surface(
                Some(list),
                5,
                Style::new()
                    .width(Length::Fixed(200))
                    .height(Length::Fixed(300)),
            )
            .unwrap();
            t.button(root, "Below", ButtonVariant::Primary).unwrap();
        }));
        let sizes = Rc::new(RefCell::new(Vec::new()));
        let mut host = clear(cell(false), sizes.clone());
        canvas
            .frame_with_gpu(&mut shell, 0, &mut host)
            .unwrap()
            .unwrap();
        let layer = shell.app.tree.layers().surfaces().next().copied().unwrap();
        assert_eq!(&*sizes.borrow(), &[(200, 300)]);
        assert_eq!(layer.visible.h, 80);
        let pixels = canvas.gpu().unwrap().read();
        let at = |x: i32, y: i32| pixels[y as usize * 320 + x as usize] & 0x00ff_ffff;
        assert!(near(at(100, layer.visible.y + 10), 0xff0000));
        assert!(!near(at(4, layer.visible.bottom() + 2), 0xff0000));

        let mut shell = Shell::new(Rig::new(|t| {
            let root = t.root_id();
            t.surface(
                root,
                5,
                Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
            )
            .unwrap();
            let d = t.dialog(root, Style::new().padding(12)).unwrap();
            t.button(Some(d), "Delete", ButtonVariant::Primary).unwrap();
            t.open_dialog(d);
        }));
        for step in 0..30 {
            shell.app.tick(30);
            canvas
                .frame_with_gpu(&mut shell, step * 30, &mut host)
                .unwrap();
        }
        let read = canvas.gpu().unwrap().read();
        let dim = read[4 * 320 + 4] & 0x00ff_ffff;
        let middle = read[120 * 320 + 160] & 0x00ff_ffff;
        assert!(!near(dim, 0xff0000));
        assert!(!near(middle, 0xff0000));
        shell.app.tree.surface_changed(5);
        canvas.frame_with_gpu(&mut shell, 2000, &mut host).unwrap();
        let after = canvas.gpu().unwrap().read();
        assert_eq!(after[4 * 320 + 4] & 0x00ff_ffff, dim);
        assert_eq!(after[120 * 320 + 160] & 0x00ff_ffff, middle);
    }

    #[test]
    fn srgb_render_view_encodes_rgb_once_and_preserves_alpha_and_raw_default() {
        let Some(mut canvas) = canvas(PixelFormat::Gpu) else {
            assert!(
                std::env::var_os("SUMIE_GPU_REQUIRED").is_none(),
                "GPU required"
            );
            return;
        };
        let mut shell = Shell::new(Rig::new(|t| {
            t.surface(
                t.root_id(),
                5,
                Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
            )
            .unwrap();
        }));
        // A known non-black background makes the half-alpha check sensitive to alpha.
        shell.app.theme.colors.background = fusuma::render::Color::WHITE;
        let values = Rc::new(RefCell::new(wgpu::Color {
            r: 0.003_130_8,
            g: 0.18,
            b: 0.8,
            a: 1.0,
        }));
        // Keep handles only to compare texture identity, never to render with old textures.
        let seen = Rc::new(RefCell::new(Vec::<wgpu::Texture>::new()));
        let producer = |srgb: bool| {
            let values = Rc::clone(&values);
            let seen = Rc::clone(&seen);
            let host = GpuSurfaces::new(Box::new(move |_, _, device, queue, texture| {
                seen.borrow_mut().push(texture.clone());
                let view = texture.create_view(&wgpu::TextureViewDescriptor {
                    format: srgb.then_some(wgpu::TextureFormat::Rgba8UnormSrgb),
                    ..Default::default()
                });
                let mut encoder = device.create_command_encoder(&Default::default());
                {
                    let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("sRGB hosted surface transfer"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(*values.borrow()),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                }
                queue.submit([encoder.finish()]);
                Ok(())
            }));
            if srgb { host.srgb_render_view() } else { host }
        };
        let mut raw = producer(false);
        let mut encoded = producer(true);
        canvas.frame_with_gpu(&mut shell, 0, &mut raw).unwrap();
        let raw_pixel = canvas.gpu().unwrap().read()[120 * 320 + 160] & 0x00ff_ffff;
        let close = |got: u32, want: u32| {
            let (g, w) = (rgb(got), rgb(want));
            g.0.abs_diff(w.0) <= 2 && g.1.abs_diff(w.1) <= 2 && g.2.abs_diff(w.2) <= 2
        };
        assert!(
            close(raw_pixel, 0x012ecc),
            "linear unorm default: {raw_pixel:06x}"
        );
        shell.app.tree.surface_changed(5);
        canvas.frame_with_gpu(&mut shell, 16, &mut encoded).unwrap();
        let srgb_pixel = canvas.gpu().unwrap().read()[120 * 320 + 160] & 0x00ff_ffff;
        assert_ne!(
            seen.borrow()[0],
            seen.borrow()[1],
            "raw to sRGB must recreate"
        );
        assert!(
            close(srgb_pixel, 0x0a76e7),
            "encoded dark/mid/bright RGB: {srgb_pixel:06x}"
        );
        shell.app.tree.surface_changed(5);
        canvas.frame_with_gpu(&mut shell, 32, &mut raw).unwrap();
        assert_eq!(
            canvas.gpu().unwrap().read()[120 * 320 + 160] & 0x00ff_ffff,
            raw_pixel
        );
        assert_ne!(
            seen.borrow()[1],
            seen.borrow()[2],
            "sRGB to raw must recreate"
        );

        // The hardware's sRGB conversion must not affect alpha. A transparent black
        // overlay has identical composited output whichever view was used to clear it.
        *values.borrow_mut() = wgpu::Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.5,
        };
        shell.app.redraw_all();
        canvas.frame_with_gpu(&mut shell, 48, &mut raw).unwrap();
        let raw_alpha = canvas.gpu().unwrap().read()[120 * 320 + 160];
        assert_eq!(
            seen.borrow()[2],
            seen.borrow()[3],
            "unchanged mode reuses texture"
        );
        assert!(
            close(raw_alpha & 0x00ff_ffff, 0x7f7f7f),
            "half-alpha black over white: {raw_alpha:08x}"
        );
        shell.app.redraw_all();
        canvas.frame_with_gpu(&mut shell, 64, &mut encoded).unwrap();
        assert_eq!(canvas.gpu().unwrap().read()[120 * 320 + 160], raw_alpha);

        // Nonzero straight RGB is encoded first, then composited with the unchanged alpha.
        *values.borrow_mut() = wgpu::Color {
            r: 0.003_130_8,
            g: 0.18,
            b: 0.8,
            a: 0.5,
        };
        shell.app.redraw_all();
        canvas.frame_with_gpu(&mut shell, 80, &mut encoded).unwrap();
        let translucent = canvas.gpu().unwrap().read()[120 * 320 + 160] & 0x00ff_ffff;
        assert!(
            close(translucent, 0x84baf3),
            "straight encoded RGB at half alpha over white: {translucent:06x}"
        );
    }

    /// A partial nested update must not reblend the outer texture over stale pixels.
    #[test]
    fn translucent_outer_surface_is_not_double_blended_on_nested_update() {
        let Some(mut canvas) = canvas(PixelFormat::Gpu) else {
            assert!(
                std::env::var_os("SUMIE_GPU_REQUIRED").is_none(),
                "GPU required"
            );
            return;
        };
        let mut shell = Shell::new(Rig::new(|tree| {
            let root = tree.root_id();
            let outer = tree
                .surface(
                    root,
                    1,
                    Style::new()
                        .width(Length::Fixed(240))
                        .height(Length::Fixed(160)),
                )
                .unwrap();
            tree.surface(
                Some(outer),
                2,
                Style::new()
                    .width(Length::Fixed(64))
                    .height(Length::Fixed(48)),
            )
            .unwrap();
        }));
        shell.app.theme.colors.background = fusuma::render::Color::WHITE;
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = calls.clone();
        let mut host = GpuSurfaces::new(Box::new(move |id, _, device, queue, texture| {
            seen.borrow_mut().push(id);
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("translucent nested damage regression"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(if id == 1 {
                                wgpu::Color {
                                    r: 0.0,
                                    g: 0.0,
                                    b: 0.0,
                                    a: 0.5,
                                }
                            } else {
                                wgpu::Color::RED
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
        canvas
            .frame_with_gpu(&mut shell, 0, &mut host)
            .unwrap()
            .unwrap();
        let outer = shell
            .app
            .tree
            .layers()
            .surfaces()
            .find(|layer| layer.kind == fusuma::LayerKind::Surface(1))
            .unwrap()
            .visible;
        let inner = shell
            .app
            .tree
            .layers()
            .surfaces()
            .find(|layer| layer.kind == fusuma::LayerKind::Surface(2))
            .unwrap()
            .visible;
        assert!(
            !inner.is_empty() && outer.w > inner.w && outer.h > inner.h,
            "fixture must have untouched outer pixels"
        );
        calls.borrow_mut().clear();
        shell.app.tree.surface_changed(2);
        let damage = canvas
            .frame_with_gpu(&mut shell, 16, &mut host)
            .unwrap()
            .unwrap();
        assert!(
            damage.w < outer.w || damage.h < outer.h,
            "fixture must repaint only part of the outer surface: {damage:?}"
        );
        assert_eq!(&*calls.borrow(), &[1, 2]);
        let retained = canvas.gpu().unwrap().read();
        shell.redraw_all();
        canvas
            .frame_with_gpu(&mut shell, 16, &mut host)
            .unwrap()
            .unwrap();
        let fresh = canvas.gpu().unwrap().read();
        assert_eq!(
            retained, fresh,
            "nested partial repaint differs from a fresh composition"
        );
    }

    /// A failed pass after the first filled surface must leave an idle retry pending.
    #[test]
    fn hosted_composition_failures_retry_without_input_and_match_a_fresh_frame() {
        let Some(mut canvas) = canvas(PixelFormat::Gpu) else {
            assert!(
                std::env::var_os("SUMIE_GPU_REQUIRED").is_none(),
                "GPU required"
            );
            return;
        };
        let mut shell = Shell::new(Rig::new(|t| {
            let root = t.root_id();
            let base = t
                .surface(
                    root,
                    1,
                    Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
                )
                .unwrap();
            t.button(Some(base), "Under", ButtonVariant::Primary)
                .unwrap();
            let dialog = t.dialog(root, Style::new().padding(12)).unwrap();
            let inside = t
                .surface(
                    Some(dialog),
                    2,
                    Style::new()
                        .width(Length::Fixed(100))
                        .height(Length::Fixed(60)),
                )
                .unwrap();
            t.button(Some(inside), "Inside", ButtonVariant::Primary)
                .unwrap();
            t.open_dialog(dialog);
        }));
        let fail_producer = cell(false);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let fail = fail_producer.clone();
        let calls = seen.clone();
        let mut host = GpuSurfaces::new(Box::new(move |id, _, device, queue, texture| {
            calls.borrow_mut().push(id);
            if id == 2 && fail.replace(false) {
                anyhow::bail!("injected second producer failure");
            }
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("composition-retry-test"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(if id == 1 {
                                wgpu::Color::RED
                            } else {
                                wgpu::Color::GREEN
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
        for step in 0..30 {
            shell.app.tick(30);
            canvas
                .frame_with_gpu(&mut shell, step * 30, &mut host)
                .unwrap();
        }
        // Force one full frame with stable animation: this is the independently
        // recomposed reference, not a crop or an inferred damage rectangle.
        shell.redraw_all();
        canvas
            .frame_with_gpu(&mut shell, 1000, &mut host)
            .unwrap()
            .unwrap();
        let fresh = canvas.gpu().unwrap().read();
        for stage in ["producer", "over", "overlay", "topmost"] {
            seen.borrow_mut().clear();
            shell.redraw_all();
            if stage == "producer" {
                fail_producer.set(true);
            } else {
                shell.app.fail_pass = Some(stage);
            }
            let error = canvas
                .frame_with_gpu(&mut shell, 1000, &mut host)
                .unwrap_err();
            if stage == "producer" {
                assert!(
                    error
                        .to_string()
                        .contains("injected second producer failure")
                );
                assert_eq!(&*seen.borrow(), &[1, 2], "first surface was already filled");
            } else {
                assert!(
                    error.to_string().contains("composition failed"),
                    "{stage}: {error}"
                );
                assert!(seen.borrow().contains(&1), "{stage}: a surface was filled");
            }
            // No invalidation, time advance, or other app input between calls.
            assert!(
                canvas
                    .frame_with_gpu(&mut shell, 1000, &mut host)
                    .unwrap()
                    .is_some(),
                "{stage}"
            );
            assert_eq!(
                canvas.gpu().unwrap().read(),
                fresh,
                "{stage} retry differs from full fresh frame"
            );
            assert!(
                canvas
                    .frame_with_gpu(&mut shell, 1000, &mut host)
                    .unwrap()
                    .is_none(),
                "{stage} did not settle"
            );
        }
    }

    #[test]
    fn producer_error_is_not_silently_rendered() {
        let Some(mut canvas) = canvas(PixelFormat::Gpu) else {
            return;
        };
        let mut shell = Shell::new(Rig::player());
        let mut host = GpuSurfaces::new(Box::new(|_, _, _, _, _| anyhow::bail!("producer failed")));
        let error = canvas.frame_with_gpu(&mut shell, 0, &mut host).unwrap_err();
        assert!(error.to_string().contains("producer failed"));
    }

    #[test]
    fn gpu_surface_is_composited_overlays_resize_and_remove() {
        let Some(mut canvas) = canvas(PixelFormat::Gpu) else {
            assert!(
                std::env::var_os("SUMIE_GPU_REQUIRED").is_none(),
                "GPU required"
            );
            return;
        };
        let node = Rc::new(RefCell::new(None));
        let capture = node.clone();
        let mut shell = Shell::new(Rig::new(|t| {
            let surface = t
                .surface(
                    t.root_id(),
                    5,
                    Style::new()
                        .width(Length::Fixed(200))
                        .height(Length::Fixed(120)),
                )
                .unwrap();
            *capture.borrow_mut() = Some(surface);
            t.spacer(Some(surface), Style::new().height(Length::Fill(1)))
                .unwrap();
            t.button(Some(surface), "Play", ButtonVariant::Primary)
                .unwrap();
        }));
        let colour = cell(false);
        let sizes = Rc::new(RefCell::new(Vec::new()));
        let removed = Rc::new(RefCell::new(Vec::new()));
        let notice = removed.clone();
        let mut host =
            clear(colour.clone(), sizes.clone()).on_remove(move |id| notice.borrow_mut().push(id));
        canvas
            .frame_with_gpu(&mut shell, 0, &mut host)
            .unwrap()
            .unwrap();
        assert_eq!(canvas.gpu().unwrap().read_backs(), 0);
        let rect = shell.app.tree.layers().surfaces().next().unwrap().rect;
        let pixels = canvas.gpu().unwrap().read();
        let at = |x: i32, y: i32| pixels[y as usize * 320 + x as usize] & 0x00ff_ffff;
        assert!(near(at(rect.x + 100, rect.y + 5), 0xff0000));
        assert!(
            !near(at(rect.x + 8, rect.bottom() - 14), 0xff0000),
            "button overlays texture"
        );
        colour.set(true);
        shell.app.tree.set_style(
            node.borrow().unwrap(),
            Style::new()
                .width(Length::Fixed(150))
                .height(Length::Fixed(90)),
        );
        canvas
            .frame_with_gpu(&mut shell, 16, &mut host)
            .unwrap()
            .unwrap();
        assert_eq!(&*sizes.borrow(), &[(200, 120), (150, 90)]);
        let p = canvas.gpu().unwrap().read();
        assert!(near(
            p[(rect.y as usize + 5) * 320 + rect.x as usize + 50] & 0x00ff_ffff,
            0x00ff00
        ));
        shell.app.tree.remove(node.borrow().unwrap());
        canvas
            .frame_with_gpu(&mut shell, 32, &mut host)
            .unwrap()
            .unwrap();
        assert_eq!(sizes.borrow().len(), 2);
        assert_eq!(&*removed.borrow(), &[5]);
    }
}
