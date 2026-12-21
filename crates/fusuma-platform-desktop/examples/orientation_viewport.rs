//! A single-window camera-orientation control over an actual same-device GPU surface.
//!
//! This draws a camera-oriented coordinate diagram, not a 3D scene. The background click counter
//! simulates application picking; there is no raycast, object manipulation, selection or undo.
//! The example application owns the camera; the widget only sees snapshots and emits intents.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex, MutexGuard};

use fusuma::orientation::{Action, Axis, Basis};
use fusuma::orientation_widget::{OrbitButton, OrientationBox, Parts, Snapshot, Source};
use fusuma::render::{Point, Rect, Renderer};
use fusuma::sumie::gpu::wgpu;
use fusuma::{App, Key, Length, NodeId, Pin, Pointer, Style, Theme, Tree};
use fusuma_platform_desktop::{FormatSetting, GpuSurfaces, Options, PixelFormat, RenderLayer};

const VIEWPORT: u32 = 1;
const CAMERA: u16 = 1;

// The widget requires a 'static Sync Source. This single-window example publishes immutable
// snapshots and queues intents here; the camera itself remains owned by the application.
struct Slot {
    snapshot: Option<(u16, Snapshot)>,
    actions: Vec<Action>,
}
static SLOT: Mutex<Slot> = Mutex::new(Slot {
    snapshot: None,
    actions: Vec::new(),
});
fn slot() -> MutexGuard<'static, Slot> {
    SLOT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
struct CameraSource;
impl Source for CameraSource {
    fn snapshot(&self, id: u16, revision: u16) -> Option<Snapshot> {
        if id != CAMERA {
            return None;
        }
        slot()
            .snapshot
            .filter(|(r, _)| *r == revision)
            .map(|(_, snapshot)| snapshot)
    }
    fn action(&self, id: u16, action: Action) {
        if id == CAMERA {
            slot().actions.push(action);
        }
    }
}
static SOURCE: CameraSource = CameraSource;
static ORIENTATION: OrientationBox = OrientationBox::new(&SOURCE);
static BUTTON: OrbitButton = OrbitButton::new(&SOURCE);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    yaw: f32,
    pitch: f32,
    zoom: f32,
}
impl Camera {
    const HOME: Self = Self {
        yaw: -0.65,
        pitch: 0.4,
        zoom: 1.0,
    };
    fn snapshot(self) -> Snapshot {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Snapshot {
            basis: Basis {
                right: [-sy, cy, 0.0],
                up: [-sp * cy, -sp * sy, cp],
                back: [cp * cy, cp * sy, sp],
            },
            axes: 0x1f, // Dodai Bevy default: +X, +Y, +Z, -X, -Y.
            zoom: true,
        }
    }
    fn apply(&mut self, action: Action) {
        let pi = std::f32::consts::PI;
        match action {
            Action::Home => *self = Self::HOME,
            Action::Select(axis) => {
                let (yaw, pitch) = match axis {
                    Axis::PosX => (0.0, 0.0),
                    Axis::NegX => (pi, 0.0),
                    Axis::PosY => (pi / 2.0, 0.0),
                    Axis::NegY => (-pi / 2.0, 0.0),
                    Axis::PosZ => (0.0, pi / 2.0),
                    Axis::NegZ => (0.0, -pi / 2.0),
                };
                self.yaw = yaw;
                self.pitch = pitch;
            }
            Action::Drag { dx, dy } => {
                self.yaw -= dx as f32 * 0.008;
                self.pitch = (self.pitch + dy as f32 * 0.008).clamp(-1.55, 1.55);
            }
            Action::ZoomIn => self.zoom = (self.zoom * 1.15).min(1.7),
            Action::ZoomOut => self.zoom = (self.zoom / 1.15).max(0.35),
        }
    }
}

fn pin(r: Rect) -> Style {
    Style::new()
        .width(Length::Fixed(r.w))
        .height(Length::Fixed(r.h))
        .pin(Pin::TopLeft, r.x as i16, r.y as i16)
}
fn panel(size: u16) -> Style {
    let area = Parts::area_for(size, false);
    Style::new()
        .width(Length::Fixed(area.w))
        .height(Length::Fixed(area.h))
        .pin(Pin::TopRight, 12, 12)
}

enum Input {
    Pointer(Pointer),
    Key(Key),
}
struct Demo {
    tree: Tree<64>,
    viewport: NodeId,
    panel: NodeId,
    parts: [NodeId; 7],
    buttons: [NodeId; 6],
    label: NodeId,
    camera: Arc<Mutex<Camera>>,
    bounds: Rect,
    scale: u32,
    revision: u16,
    shown: Option<(Snapshot, u16)>,
    events: Vec<Input>,
    pick_start: Option<Point>,
    picks: u32,
}
impl Demo {
    fn new(width: u32, height: u32, camera: Arc<Mutex<Camera>>) -> Self {
        let mut tree = Tree::new();
        let root = tree
            .column(
                None,
                Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
            )
            .unwrap();
        let viewport = tree
            .surface(
                Some(root),
                VIEWPORT,
                Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
            )
            .unwrap();
        let label = tree
            .label(
                Some(viewport),
                "Background clicks: 0 (simulated picking)",
                fusuma::TextRole::Body,
            )
            .unwrap();
        tree.set_style(label, Style::new().pin(Pin::TopLeft, 12, 12));
        let panel_id = tree.column(Some(viewport), panel(130)).unwrap();
        let snapshot = Camera::HOME.snapshot();
        slot().snapshot = Some((0, snapshot));
        let initial = Parts::new(CAMERA, 0, 130, snapshot).unwrap();
        let parts: Vec<_> = initial
            .as_slice()
            .iter()
            .map(|part| {
                tree.custom(Some(panel_id), &ORIENTATION, *part, pin(part.bounds()))
                    .unwrap()
            })
            .collect();
        let buttons: Vec<_> = initial
            .orbit_buttons()
            .as_slice()
            .iter()
            .chain(initial.embedded_zoom().as_slice())
            .map(|part| {
                tree.custom(Some(panel_id), &BUTTON, part.props, pin(part.bounds))
                    .unwrap()
            })
            .collect();
        Self {
            tree,
            viewport,
            panel: panel_id,
            parts: parts.try_into().expect("seven parts"),
            buttons: buttons.try_into().expect("six buttons"),
            label,
            camera,
            bounds: Rect::new(0, 0, width, height),
            scale: 100,
            revision: 0,
            shown: None,
            events: Vec::new(),
            pick_start: None,
            picks: 0,
        }
    }
    fn sync<R: Renderer>(&mut self, renderer: &R, theme: &Theme) -> bool {
        self.tree.update(renderer, theme, self.bounds);
        let viewport = self
            .tree
            .rect(self.viewport)
            .unwrap_or(Rect::new(0, 0, 0, 0));
        let wanted = ((130u64 * u64::from(self.scale.max(1)) + 50) / 100).clamp(64, 300) as u32;
        let (mut low, mut high) = (0, wanted.min(viewport.w.saturating_sub(24)));
        while low < high {
            let mid = (low + high).div_ceil(2);
            if Parts::area_for(mid as u16, true).h <= viewport.h.saturating_sub(24) {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        if low < 64 {
            let changed = self.shown.take().is_some();
            self.tree.set_hidden(self.panel, true);
            self.tree.update(renderer, theme, self.bounds);
            return changed;
        }
        let snapshot = self
            .camera
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .snapshot();
        let size = low as u16;
        if self.shown == Some((snapshot, size)) {
            return false;
        }
        let revision = self.revision.wrapping_add(1);
        let Some(parts) = Parts::new(CAMERA, revision, size, snapshot) else {
            let changed = self.shown.take().is_some();
            self.tree.set_hidden(self.panel, true);
            return changed;
        };
        slot().snapshot = Some((revision, snapshot));
        self.tree.set_style(self.panel, panel(size));
        for (node, part) in self.parts.iter().zip(parts.as_slice()) {
            self.tree.set_custom_props(*node, &ORIENTATION, *part);
            self.tree.set_style(*node, pin(part.bounds()));
        }
        for (node, part) in self.buttons.iter().zip(
            parts
                .orbit_buttons()
                .as_slice()
                .iter()
                .chain(parts.embedded_zoom().as_slice()),
        ) {
            self.tree.set_custom_props(*node, &BUTTON, part.props);
            self.tree.set_style(*node, pin(part.bounds));
        }
        self.tree.set_hidden(self.panel, false);
        self.revision = revision;
        self.shown = Some((snapshot, size));
        self.tree.update(renderer, theme, self.bounds);
        true
    }
    fn apply_actions(&mut self) -> bool {
        let actions = std::mem::take(&mut slot().actions);
        if actions.is_empty() {
            return false;
        }
        let mut camera = self
            .camera
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for action in actions {
            camera.apply(action);
        }
        drop(camera);
        self.tree.surface_changed(VIEWPORT);
        true
    }
    fn over_panel(&self, p: Point) -> bool {
        self.shown.is_some() && self.tree.rect(self.panel).is_some_and(|r| r.contains(p))
    }
    fn input(&mut self, event: Pointer) {
        let captured = self
            .tree
            .captured()
            .is_some_and(|n| self.tree.is_within(self.panel, n));
        self.tree.pointer(event);
        match event {
            Pointer::Down(p) => {
                let control = self
                    .tree
                    .captured()
                    .is_some_and(|n| self.tree.is_within(self.panel, n));
                self.pick_start = (!control
                    && !self.over_panel(p)
                    && self.tree.rect(self.viewport).is_some_and(|r| r.contains(p)))
                .then_some(p);
            }
            Pointer::Move(p) => {
                if let Some(start) = self.pick_start
                    && ((i64::from(p.x) - i64::from(start.x)).abs() > 4
                        || (i64::from(p.y) - i64::from(start.y)).abs() > 4)
                {
                    self.pick_start = None;
                }
            }
            Pointer::Up(p) => {
                if let Some(start) = self.pick_start.take() {
                    let dx = i64::from(p.x) - i64::from(start.x);
                    let dy = i64::from(p.y) - i64::from(start.y);
                    if !captured
                        && !self.over_panel(p)
                        && dx.abs() <= 4
                        && dy.abs() <= 4
                        && self.tree.rect(self.viewport).is_some_and(|r| r.contains(p))
                    {
                        self.picks = self.picks.saturating_add(1);
                        self.tree.set_text(
                            self.label,
                            &format!("Background clicks: {} (simulated picking)", self.picks),
                        );
                    }
                }
            }
            Pointer::Leave => self.pick_start = None,
            Pointer::Wheel(p, dy) if !captured && !self.over_panel(p) => {
                let action = if dy < 0 {
                    Action::ZoomIn
                } else {
                    Action::ZoomOut
                };
                if dy != 0 {
                    slot().actions.push(action);
                }
            }
            _ => {}
        }
        self.apply_actions();
    }
}
impl App for Demo {
    fn pointer(&mut self, event: Pointer) {
        self.events.push(Input::Pointer(event));
        self.tree.invalidate();
    }
    fn key(&mut self, key: Key) {
        self.events.push(Input::Key(key));
        self.tree.invalidate();
    }
    fn assist(&mut self, request: fusuma::Assist<'_>) -> fusuma::Assisted {
        let result = self.tree.assist(request);
        self.tree.invalidate();
        result
    }
    fn semantics(&self, visit: &mut dyn FnMut(&fusuma::Semantic<'_>)) {
        for semantic in self.tree.semantics() {
            visit(&semantic);
        }
    }
    fn tick(&mut self, dt: u32) -> bool {
        let animated = self.tree.advance(&Theme::DARK.scaled(self.scale), dt);
        animated || !self.events.is_empty() || !slot().actions.is_empty()
    }
    fn frame<R: Renderer>(&mut self, renderer: &mut R) -> Result<Option<Rect>, R::Error> {
        let theme = Theme::DARK.scaled(self.scale);
        let changed = self.sync(renderer, &theme);
        let acted = self.apply_actions();
        if acted {
            self.sync(renderer, &theme);
        }
        // Never dispatch a second input against geometry that has not been painted yet.
        // This simple example handles at most one queued input per frame; a real host may
        // choose a more efficient event/frame protocol without changing the widget contract.
        if !changed && !acted && !self.events.is_empty() {
            match self.events.remove(0) {
                Input::Pointer(p) => self.input(p),
                Input::Key(k) => {
                    self.tree.key(k);
                    self.apply_actions();
                }
            }
            self.sync(renderer, &theme);
        }
        self.tree.paint_frame(renderer, &theme, self.bounds)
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
    fn layers(&self) -> Option<fusuma::LayerPlan> {
        Some(self.tree.layers())
    }
    fn paint_over<R: Renderer>(
        &mut self,
        r: &mut R,
        id: u32,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.tree
            .paint_over(r, &Theme::DARK.scaled(self.scale), id, region)
    }
    fn paint_overlays<R: Renderer>(&mut self, r: &mut R, region: Rect) -> Result<(), R::Error> {
        self.tree
            .paint_overlays(r, &Theme::DARK.scaled(self.scale), region)
    }
    fn paint_topmost<R: Renderer>(&mut self, r: &mut R, region: Rect) -> Result<(), R::Error> {
        self.tree
            .paint_topmost(r, &Theme::DARK.scaled(self.scale), region)
    }
    fn resized(&mut self, width: u32, height: u32, scale_percent: u32) {
        // Queued coordinates and an active capture belong to the old layout.
        self.tree.pointer(Pointer::Leave);
        self.apply_actions();
        self.events.clear();
        self.pick_start = None;
        self.bounds = Rect::new(0, 0, width, height);
        self.scale = scale_percent;
        self.tree.invalidate();
    }
}

struct GpuDiagram {
    device: wgpu::Device,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}
impl GpuDiagram {
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("orientation diagram"),
            source: wgpu::ShaderSource::Wgsl(include_str!("orientation_viewport.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("orientation diagram"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("diagram camera"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("diagram camera"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            device: device.clone(),
            pipeline,
            uniform,
            bind,
        }
    }
    fn draw(&self, queue: &wgpu::Queue, texture: &wgpu::Texture, rect: Rect, camera: Camera) {
        let basis = camera.snapshot().basis;
        let values = [
            basis.right[0],
            basis.right[1],
            basis.right[2],
            0.0,
            basis.up[0],
            basis.up[1],
            basis.up[2],
            0.0,
            rect.w as f32,
            rect.h as f32,
            camera.zoom,
            0.0,
        ];
        let bytes: Vec<_> = values.into_iter().flat_map(f32::to_ne_bytes).collect();
        queue.write_buffer(&self.uniform, 0, &bytes);
        let view = texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("orientation diagram"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use fusuma::orientation::{Hit, PixelGeometry};

    #[test]
    fn example_uses_bevy_default_five_axes_but_core_keeps_six() {
        let snapshot = Camera::HOME.snapshot();
        let parts = Parts::new(CAMERA, 0, 130, snapshot).unwrap();
        let targets: Vec<_> = parts.as_slice().iter().map(|p| p.target()).collect();
        assert_eq!(
            targets,
            [
                Hit::Body,
                Hit::Axis(Axis::PosX),
                Hit::Axis(Axis::PosY),
                Hit::Axis(Axis::PosZ),
                Hit::Axis(Axis::NegX),
                Hit::Axis(Axis::NegY),
                Hit::Home
            ]
        );
        let all = Parts::new(
            CAMERA,
            0,
            130,
            Snapshot {
                axes: 0x3f,
                ..snapshot
            },
        )
        .unwrap();
        assert!(
            all.as_slice()
                .iter()
                .any(|p| p.target() == Hit::Axis(Axis::NegZ))
        );
    }

    #[test]
    fn intents_picking_isolation_and_dpi_are_application_owned() {
        let camera = Arc::new(Mutex::new(Camera::HOME));
        let mut demo = Demo::new(900, 720, Arc::clone(&camera));
        let mut screen = fusuma::sumie::new(900, 720).unwrap();
        demo.frame(&mut screen).unwrap();
        assert_eq!(demo.tree.rect(demo.parts[0]).unwrap().w, 130);
        for (index, axis, expected) in [
            (1, Axis::PosX, [1.0, 0.0, 0.0]),
            (2, Axis::PosY, [0.0, 1.0, 0.0]),
            (3, Axis::PosZ, [0.0, 0.0, 1.0]),
            (4, Axis::NegX, [-1.0, 0.0, 0.0]),
            (5, Axis::NegY, [0.0, -1.0, 0.0]),
        ] {
            assert_eq!(
                demo.assist(fusuma::Assist::Click(demo.parts[index])),
                fusuma::Assisted::Done,
                "{axis:?}"
            );
            demo.frame(&mut screen).unwrap();
            let back = camera.lock().unwrap().snapshot().basis.back;
            for i in 0..3 {
                assert!((back[i] - expected[i]).abs() < 1e-5, "{axis:?}: {back:?}");
            }
            assert_eq!(demo.picks, 0, "orientation cannot become a scene pick");
        }
        assert!(demo.tree.focus(demo.parts[1]));
        demo.key(Key::Activate);
        demo.frame(&mut screen).unwrap();
        let back = camera.lock().unwrap().snapshot().basis.back;
        assert!(
            (back[0] - 1.0).abs() < 1e-5,
            "keyboard activates the focused axis"
        );
        assert_eq!(
            demo.assist(fusuma::Assist::Click(demo.parts[6])),
            fusuma::Assisted::Done
        );
        demo.frame(&mut screen).unwrap();
        assert_eq!(*camera.lock().unwrap(), Camera::HOME);
        let zoom = camera.lock().unwrap().zoom;
        assert_eq!(
            demo.assist(fusuma::Assist::Click(demo.buttons[5])),
            fusuma::Assisted::Done
        );
        demo.frame(&mut screen).unwrap();
        assert!(camera.lock().unwrap().zoom > zoom);
        assert_eq!(
            demo.assist(fusuma::Assist::Click(demo.buttons[4])),
            fusuma::Assisted::Done
        );
        demo.frame(&mut screen).unwrap();
        assert!((camera.lock().unwrap().zoom - zoom).abs() < 1e-5);
        let zoom_in = demo.tree.rect(demo.buttons[5]).unwrap();
        let at = Point::new(
            zoom_in.x + (zoom_in.w / 2) as i32,
            zoom_in.y + (zoom_in.h / 2) as i32,
        );
        demo.pointer(Pointer::Down(at));
        demo.pointer(Pointer::Up(at));
        demo.frame(&mut screen).unwrap();
        demo.frame(&mut screen).unwrap();
        assert!(
            camera.lock().unwrap().zoom > zoom,
            "embedded pointer zooms the camera"
        );
        assert_eq!(demo.picks, 0, "embedded zoom cannot become a scene pick");

        let body = demo.tree.rect(demo.parts[0]).unwrap();
        let basis = camera.lock().unwrap().snapshot().basis;
        let geometry = PixelGeometry::new(
            body.w,
            basis,
            [Axis::PosX, Axis::PosY, Axis::PosZ, Axis::NegX, Axis::NegY],
        )
        .unwrap();
        let point = (0..body.h as i32)
            .find_map(|y| {
                (0..body.w as i32).find_map(|x| {
                    (geometry.hit([x, y]) == Hit::Body)
                        .then_some(Point::new(body.x + x, body.y + y))
                })
            })
            .unwrap();
        let yaw = camera.lock().unwrap().yaw;
        demo.pointer(Pointer::Down(point));
        demo.pointer(Pointer::Move(Point::new(point.x + 12, point.y)));
        demo.pointer(Pointer::Up(Point::new(point.x + 12, point.y)));
        for _ in 0..3 {
            demo.frame(&mut screen).unwrap();
        }
        assert!(
            demo.events.is_empty(),
            "each gesture event was processed after a paint"
        );
        assert_ne!(camera.lock().unwrap().yaw, yaw);
        assert_eq!(demo.picks, 0, "gizmo drag is not a scene pick");
        demo.pointer(Pointer::Down(Point::new(20, 200)));
        demo.pointer(Pointer::Up(Point::new(20, 200)));
        for _ in 0..2 {
            demo.frame(&mut screen).unwrap();
        }
        assert_eq!(
            demo.picks, 1,
            "background click is routed to application picking"
        );
        demo.resized(900, 720, 200);
        demo.frame(&mut screen).unwrap();
        assert_eq!(demo.tree.rect(demo.parts[0]).unwrap().w, 260);

        // A pending axis click belongs to the old layout: resize cancels capture
        // and discards queued coordinates instead of snapping or picking later.
        let body = demo.tree.rect(demo.parts[0]).unwrap();
        let basis = camera.lock().unwrap().snapshot().basis;
        let geometry = PixelGeometry::new(
            body.w,
            basis,
            [Axis::PosX, Axis::PosY, Axis::PosZ, Axis::NegX, Axis::NegY],
        )
        .unwrap();
        let axis_point = (0..body.h as i32)
            .find_map(|y| {
                (0..body.w as i32).find_map(|x| {
                    matches!(geometry.hit([x, y]), Hit::Axis(_))
                        .then_some(Point::new(body.x + x, body.y + y))
                })
            })
            .unwrap();
        let before = *camera.lock().unwrap();
        demo.pointer(Pointer::Down(axis_point));
        demo.frame(&mut screen).unwrap();
        assert!(demo.tree.captured().is_some(), "axis down captured");
        demo.pointer(Pointer::Up(axis_point));
        assert_eq!(demo.events.len(), 1);
        demo.resized(900, 720, 100);
        assert!(demo.tree.captured().is_none(), "resize cancels capture");
        assert!(
            demo.events.is_empty(),
            "resize discards queued old-layout up"
        );
        demo.frame(&mut screen).unwrap();
        demo.pointer(Pointer::Up(axis_point));
        demo.frame(&mut screen).unwrap();
        demo.frame(&mut screen).unwrap();
        assert_eq!(*camera.lock().unwrap(), before, "stale up cannot snap");
        assert_eq!(demo.picks, 1, "stale axis up cannot become a pick");

        // A background press has the same cancellation rule, independent of
        // orientation capture: its stale up cannot become a simulated pick.
        let background = Point::new(20, 200);
        demo.pointer(Pointer::Down(background));
        demo.frame(&mut screen).unwrap();
        assert_eq!(demo.pick_start, Some(background));
        demo.pointer(Pointer::Up(background));
        demo.resized(900, 720, 200);
        assert_eq!(demo.pick_start, None);
        assert!(demo.events.is_empty());
        demo.frame(&mut screen).unwrap();
        demo.pointer(Pointer::Up(background));
        demo.frame(&mut screen).unwrap();
        demo.frame(&mut screen).unwrap();
        assert_eq!(demo.picks, 1, "stale background up cannot pick");
        assert_eq!(*camera.lock().unwrap(), before);
    }
}

fn main() -> anyhow::Result<()> {
    let camera = Arc::new(Mutex::new(Camera::HOME));
    let host_camera = Arc::clone(&camera);
    let mut gpu: Option<GpuDiagram> = None;
    let hosts = GpuSurfaces::new(Box::new(move |id, rect, device, queue, texture| {
        if id != VIEWPORT {
            anyhow::bail!("unknown viewport {id}");
        }
        if gpu.as_ref().is_none_or(|g| &g.device != device) {
            gpu = Some(GpuDiagram::new(device));
        }
        let camera = *host_camera
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        gpu.as_ref()
            .expect("GPU diagram")
            .draw(queue, texture, rect, camera);
        Ok(())
    }));
    let options = Options {
        title: "Fusuma camera orientation (background clicks simulate picking)",
        build: RenderLayer {
            pixels: Some(FormatSetting::Fixed(PixelFormat::Gpu)),
            fallback: Some(false),
            ..RenderLayer::EMPTY
        },
        ..Options::default()
    };
    fusuma_platform_desktop::run_with_gpu_surfaces(
        move |w, h| Demo::new(w, h, camera),
        options,
        hosts,
    )
}
