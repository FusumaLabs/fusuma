#![doc = include_str!("../README.md")]

mod canvas;
mod clip;
/// Opt-in app-thread editor request transport; not an OS input-method adapter.
pub mod editor_bridge;
#[cfg(feature = "frame-telemetry")]
mod frame_trace;
mod input;
mod plan;
mod present;
#[cfg(feature = "gpu")]
mod present_retry;
#[cfg(feature = "gpu")]
mod shown;

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fusuma::fonts::FontSet;
use fusuma::platform::{FontChoice, Plan, Render, Settings, ThemeChoice};
pub use fusuma::platform::{FormatSetting, PixelFormat, RenderLayer};
use fusuma::{App, Input, Pointer, Shell};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

pub use canvas::{Canvas, blit};

/// What fills a surface of the layer plan: it gets the surface's id, its rectangle on the screen and a buffer of
/// `w * h` pixels (`0x00RRGGBB`, row by row) to write. The pixels are opaque. What the app put inside the surface is drawn
/// over them.
pub type FillSurface = Box<dyn FnMut(u32, fusuma::render::Rect, &mut [u32])>;

/// Produce a surface into the supplied texture using the supplied device and queue.
///
/// The texture is host-owned, has the surface's full size, uses `Rgba8Unorm`, and has
/// `RENDER_ATTACHMENT | TEXTURE_BINDING` usage. With [`GpuSurfaces::srgb_render_view`],
/// the producer may also create an `Rgba8UnormSrgb` render view of the same texture;
/// the compositor always samples its raw `Rgba8Unorm` view as straight RGBA. A producer
/// using transparency must not provide premultiplied RGB. Submit all writes to `queue` before
/// returning. The callback is called when the surface is redrawn, not continuously;
/// request an app redraw when the producer has a new frame. The host samples only the
/// visible clipped rectangle, then redraws widgets and overlays above it. The window
/// presentation may copy the composed picture on the GPU; there is no CPU readback.
///
/// Return an error to stop the host rather than show a stale or uninitialised surface.
#[cfg(feature = "gpu")]
pub type FillGpuSurface = Box<
    dyn FnMut(
        u32,
        fusuma::render::Rect,
        &fusuma::sumie::gpu::wgpu::Device,
        &fusuma::sumie::gpu::wgpu::Queue,
        &fusuma::sumie::gpu::wgpu::Texture,
    ) -> anyhow::Result<()>,
>;

/// What the host puts in the surfaces of the layer plan.
#[derive(Default)]
pub struct Surfaces {
    /// Pixels.
    pub pixels: Option<FillSurface>,
}

impl Surfaces {
    /// Whether the host fills any surface.
    #[must_use]
    pub fn any(&self) -> bool {
        self.pixels.is_some()
    }
}

impl core::fmt::Debug for Surfaces {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Surfaces")
            .field("pixels", &self.pixels.is_some())
            .finish()
    }
}
/// A GPU surface producer. The canvas owns its textures; switching to a pixel host or
/// dropping the canvas releases them. The producer owns its own renderer resources.
#[cfg(feature = "gpu")]
pub struct GpuSurfaces {
    fill: FillGpuSurface,
    removed: Option<Box<dyn FnMut(u32)>>,
    srgb_render_view: bool,
}

#[cfg(feature = "gpu")]
impl core::fmt::Debug for GpuSurfaces {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GpuSurfaces").finish_non_exhaustive()
    }
}

#[cfg(feature = "gpu")]
impl GpuSurfaces {
    /// A GPU surface producer. Its device and queue are supplied on every call, so the
    /// producer can recreate its own resources after a window or device is recreated.
    #[must_use]
    pub fn new(fill: FillGpuSurface) -> Self {
        Self {
            fill,
            removed: None,
            srgb_render_view: false,
        }
    }

    /// Allow a producer to create an `Rgba8UnormSrgb` render view of the lent texture.
    /// Writes through that view encode linear RGB to sRGB; alpha is unchanged. The compositor
    /// still samples the default unorm view, and existing producers retain raw unorm behavior.
    /// A view-mode change recreates the texture on the next damaged frame; the app must invalidate
    /// the surface, and the producer must not reuse views of the old texture.
    #[must_use]
    pub fn srgb_render_view(mut self) -> Self {
        self.srgb_render_view = true;
        self
    }

    /// Notify the producer when a surface id leaves the layer plan, so it can release
    /// per-surface resources. When the entire host is dropped, the producer closure and
    /// its owned state are dropped normally instead.
    #[must_use]
    pub fn on_remove(mut self, removed: impl FnMut(u32) + 'static) -> Self {
        self.removed = Some(Box::new(removed));
        self
    }
}

#[derive(Default)]
enum Hosts {
    #[default]
    None,
    Pixels(Surfaces),
    #[cfg(feature = "gpu")]
    Gpu(GpuSurfaces),
}

pub use clip::{Clipboard, SystemClipboard, run_shortcut};
pub use plan::{LINKED, hardware, plan_for};
pub use present::{Change, History};

/// The window's icon: raw RGBA, 8 bits a channel, rows from the top (`width * height * 4` bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon {
    /// The pixels.
    pub rgba: &'static [u8],
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
}

impl Icon {
    /// Whether the pixels are as many as the size says.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && u64::from(self.width) * u64::from(self.height) * 4 == self.rgba.len() as u64
    }
}

/// What the application chooses about the window and the renderer. The default is the best choice.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The window title.
    pub title: &'static str,
    /// Linux Wayland app ID and X11 window class. Match the desktop entry filename without `.desktop`.
    pub app_id: Option<&'static str>,
    /// The window's icon (the title bar and task bar on Windows and Linux; macOS takes the app bundle's `.icns`). `None`: the system's.
    pub icon: Option<Icon>,
    /// The first size of the drawing area, in logical pixels (the display's scale is applied; it is kept inside the screen).
    pub size: (u32, u32),
    /// The text of the project's settings file (`fusuma.toml`), usually `Some(include_str!("../fusuma.toml"))`:
    /// the middle layer of the renderer choice.
    pub settings: Option<&'static str>,
    /// The build's layer, the strongest: a command-line flag or what the program insists on.
    pub build: RenderLayer,
    /// Show the picture as a round screen does, black outside its circle. Only with RGB565, to look at what
    /// a round panel of [`size`](Self::size) shows.
    pub round: bool,
    /// What the app does about what the system covers (a phone's status and gesture bars, a notch): keep clear of it (the
    /// default), use the whole screen, or only on some sides. A `Custom` value tries a notch on a desktop.
    pub insets: fusuma::InsetsMode,
    /// Open the window full screen. F11 turns it on and off at any time.
    pub fullscreen: bool,
    /// Font files behind every font role, first first: a character the role's family has not (an emoji, another
    /// script) is looked for in them. A colour font (COLR, as Noto Color Emoji's COLRv1 build) draws emoji in colour.
    /// Usually `&[include_bytes!("../fonts/Noto-COLRv1.ttf")]`. Only text laid out at run time (RGBA8) uses them.
    pub fallback_fonts: &'static [&'static [u8]],
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: "Fusuma",
            app_id: None,
            icon: None,
            size: (1024, 640),
            settings: None,
            build: RenderLayer::EMPTY,
            round: false,
            insets: fusuma::InsetsMode::Respect,
            fullscreen: false,
            fallback_fonts: &[],
        }
    }
}

/// How often a frame is run while the app has an animation going, in milliseconds (about 60 a second).
const FRAME_MS: u64 = 16;

/// When the event loop should wake next: in a frame's time while the app has more to do, and not until the
/// next event otherwise, so an idle window costs no wake-ups.
#[must_use]
fn next_wake(wake: fusuma::Wake, now: Instant) -> ControlFlow {
    match wake {
        fusuma::Wake::Now => ControlFlow::WaitUntil(now + Duration::from_millis(FRAME_MS)),
        // Nothing moves but the clock matters (a message that hides): sleep exactly until then.
        fusuma::Wake::At(ms) => ControlFlow::WaitUntil(now + Duration::from_millis(u64::from(ms))),
        fusuma::Wake::Never => ControlFlow::Wait,
    }
}

/// Whether the app or a pending present has become due, and whether this frame is a retry.
fn frame_due(wake: fusuma::Wake, retry_at: Option<Instant>, now: Instant) -> (bool, bool) {
    let retry = retry_at.is_some_and(|due| due <= now);
    (retry || wake <= fusuma::Wake::At(0), retry)
}

/// A pending window present competes with the app's own wake deadline.
#[cfg(feature = "gpu")]
fn next_wake_with_present(next: ControlFlow, due: Option<Instant>) -> ControlFlow {
    match (next, due) {
        (ControlFlow::Wait, Some(due)) => ControlFlow::WaitUntil(due),
        (ControlFlow::WaitUntil(app), Some(due)) => ControlFlow::WaitUntil(app.min(due)),
        (next, _) => next,
    }
}

/// Opens a window and runs `make(width, height)` in it until it is closed.
///
/// # Errors
/// When the settings file is not valid, there is no window system, or no renderer can be made.
pub fn run<A: App + 'static>(
    make: impl FnOnce(u32, u32) -> A + 'static,
    options: Options,
) -> anyhow::Result<()> {
    run_with_hosts(make, options, Surfaces::default())
}

/// Like [`run`], with `fill` for the surfaces the app puts in its layer plan (a video, a camera, a native view): after each
/// frame it is asked to draw every surface that the frame drew around or over, and the window shows them.
///
/// # Errors
/// As [`run`].
pub fn run_with_surfaces<A: App + 'static>(
    make: impl FnOnce(u32, u32) -> A + 'static,
    options: Options,
    fill: Option<FillSurface>,
) -> anyhow::Result<()> {
    run_with_hosts(make, options, Surfaces { pixels: fill })
}

/// Like [`run_with_surfaces`], with the host's [`Surfaces`].
///
/// # Errors
/// As [`run`].
pub fn run_with_hosts<A: App + 'static>(
    make: impl FnOnce(u32, u32) -> A + 'static,
    options: Options,
    surfaces: Surfaces,
) -> anyhow::Result<()> {
    let settings = match options.settings {
        Some(text) => Settings::from_toml(text)
            .map_err(|e| anyhow::anyhow!("fusuma.toml is not valid: {e}"))?,
        None => Settings::default(),
    };
    let fonts = font_set(&settings.fonts)?;
    let palette = palette_for(&settings.theme)?;
    let linux_phone = linux_phone_session();
    let density = density_for(&settings.theme, session_density(linux_phone));
    let layers = [settings.render, options.build];
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    run_loop(
        event_loop,
        None,
        make,
        options,
        Hosts::Pixels(surfaces),
        layers,
        fonts,
        palette,
        density,
        linux_phone,
        None,
        None,
    )
}

/// Runs a desktop app whose hosted surfaces are produced on the compositor's GPU.
///
/// The requested renderer must be GPU-backed; a CPU fallback or lost device is an error,
/// not a silent fallback to pixels. Configure `options.build` to request the GPU renderer.
///
/// # Errors
/// Returns an error when the desktop host cannot use a GPU, the producer fails, or a
/// surface cannot be created or composed. As with [`run`], settings or window setup can fail.
#[cfg(feature = "gpu")]
pub fn run_with_gpu_surfaces<A: App + 'static>(
    make: impl FnOnce(u32, u32) -> A + 'static,
    options: Options,
    surfaces: GpuSurfaces,
) -> anyhow::Result<()> {
    let settings = match options.settings {
        Some(text) => Settings::from_toml(text)
            .map_err(|e| anyhow::anyhow!("fusuma.toml is not valid: {e}"))?,
        None => Settings::default(),
    };
    let fonts = font_set(&settings.fonts)?;
    let palette = palette_for(&settings.theme)?;
    let linux_phone = linux_phone_session();
    let density = density_for(&settings.theme, session_density(linux_phone));
    let layers = [settings.render, options.build];
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    run_loop(
        event_loop,
        None,
        make,
        options,
        Hosts::Gpu(surfaces),
        layers,
        fonts,
        palette,
        density,
        linux_phone,
        None,
        None,
    )
}

/// Runs an Android app: the entry point (`android_main`) hands over the `AndroidApp` the activity gave it. The window
/// is the activity's; it is destroyed when the app goes to the background and made again when it returns (the app lives
/// through that).
///
/// ```ignore
/// #[unsafe(no_mangle)]
/// fn android_main(android: AndroidApp) {
///     fusuma_platform_desktop::run_android(android, MyApp::new, options).ok();
/// }
/// ```
#[cfg(target_os = "android")]
pub fn run_android<A: App + 'static>(
    android: winit::platform::android::activity::AndroidApp,
    make: impl FnOnce(u32, u32) -> A + 'static,
    options: Options,
) -> anyhow::Result<()> {
    run_android_inner(android, make, options, None, None)
}

/// Runs an Android app with an opt-in editor transport. The callback receives a
/// fresh client after each window resumes and `None` when the window is suspended
/// or the loop exits. A client must not be used to address a later activity.
/// Both callbacks run on the app thread and must not wait for editor responses.
/// The second receives changes to `(owner raw node ID, focus epoch)` and `None`
/// on blur/suspend. An integration must invalidate its old session synchronously
/// before posting a new OS focus request. Winit's IME is disabled in this mode;
/// raw keyboard input to focused editors is withheld to prevent duplicate edits.
///
/// # Errors
/// As [`run_android`].
#[cfg(target_os = "android")]
pub fn run_android_with_editor<A: App + 'static>(
    android: winit::platform::android::activity::AndroidApp,
    make: impl FnOnce(u32, u32) -> A + 'static,
    options: Options,
    publish: impl FnMut(Option<editor_bridge::Client>) + 'static,
    focus: impl FnMut(Option<(u32, u64)>) + 'static,
) -> anyhow::Result<()> {
    run_android_inner(
        android,
        make,
        options,
        Some(Box::new(publish)),
        Some(Box::new(focus)),
    )
}

type EditorPublisher = Box<dyn FnMut(Option<editor_bridge::Client>)>;
type EditorFocus = Box<dyn FnMut(Option<(u32, u64)>)>;

#[cfg(target_os = "android")]
fn run_android_inner<A: App + 'static>(
    android: winit::platform::android::activity::AndroidApp,
    make: impl FnOnce(u32, u32) -> A + 'static,
    options: Options,
    publish: Option<EditorPublisher>,
    focus: Option<EditorFocus>,
) -> anyhow::Result<()> {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let settings = match options.settings {
        Some(text) => Settings::from_toml(text)
            .map_err(|e| anyhow::anyhow!("fusuma.toml is not valid: {e}"))?,
        None => Settings::default(),
    };
    let fonts = font_set(&settings.fonts)?;
    let palette = palette_for(&settings.theme)?;
    let density = density_for(&settings.theme, fusuma::Density::Comfortable);
    let layers = [settings.render, options.build];
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .with_android_app(android.clone())
        .build()?;
    run_loop(
        event_loop,
        Some(android),
        make,
        options,
        Hosts::None,
        layers,
        fonts,
        palette,
        density,
        false,
        publish,
        focus,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_loop<A: App + 'static>(
    event_loop: EventLoop<UserEvent>,
    android: Option<Activity>,
    make: impl FnOnce(u32, u32) -> A + 'static,
    options: Options,
    surfaces: Hosts,
    layers: [RenderLayer; 2],
    fonts: FontSet,
    palette: fusuma::Palette,
    density: fusuma::Density,
    linux_phone: bool,
    publish_editor: Option<EditorPublisher>,
    editor_focus: Option<EditorFocus>,
) -> anyhow::Result<()> {
    let mut handler = Handler {
        proxy: event_loop.create_proxy(),
        make: Some(Box::new(make)),
        options,
        layers,
        fonts,
        palette,
        density,
        linux_phone,
        fill: surfaces,
        state: None,
        parked: None,
        android,
        editor_host: None,
        publish_editor,
        editor_focus,
        last_editor_focus: None,
        error: None,
    };
    let result = event_loop.run_app(&mut handler);
    handler.detach_editor();
    result?;
    handler.error.map_or(Ok(()), Err)
}

/// The Android activity; nothing elsewhere.
#[cfg(target_os = "android")]
type Activity = winit::platform::android::activity::AndroidApp;
#[cfg(not(target_os = "android"))]
type Activity = ();

/// Everything that exists once the window does.
struct State<A> {
    /// The font families every canvas draws with.
    fonts: FontSet,
    /// The fonts behind them ([`Options::fallback_fonts`]).
    fallbacks: &'static [&'static [u8]],
    window: Arc<Window>,
    out: Out,
    canvas: Canvas,
    shell: Shell<A>,
    started: Instant,
    #[cfg(feature = "frame-telemetry")]
    frame_trace: frame_trace::Trace,
    cursor: Option<fusuma::render::Point>,
    /// A finger has touched the window: the device has a touch screen.
    touch_seen: bool,
    linux_phone: bool,
    pointer_owner: input::PointerOwner<winit::event::DeviceId>,
    modifiers: fusuma::Modifiers,
    clipboard: SystemClipboard,
    /// An input method has an active, uncommitted composition.
    composing: bool,
    /// An opted-in Android view owns input rather than winit.
    external_ime: bool,
    /// Whether an input method is on, and its last candidate area in physical window pixels.
    ime_on: bool,
    ime_area: Option<fusuma::render::Rect>,
    /// The window must be shown again even if nothing was redrawn (it was exposed, or resized).
    show: bool,
    #[cfg(feature = "gpu")]
    present_retry: present_retry::PresentRetry,
    /// What the last presents changed, so a window buffer is given only what it lacks (see `present`).
    history: present::History,
    /// What fills the surfaces of the layer plan.
    fill: Hosts,
    /// What tells the screen reader about the window.
    #[cfg(feature = "accessibility")]
    access: accesskit_winit::Adapter,
    /// What the system covers, as last told to the app (in the app's pixels).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    insets: fusuma::Insets,
    /// The loop was asleep: the time asleep is not time the app lived through.
    idle: bool,
}

// Temporary opt-in diagnostic. Never records application strings or window titles.
fn q2_enabled() -> bool {
    std::env::var_os("FUSUMA_Q2_PROBE").is_some()
}

// A separately laid out sample, not the actual app's text, face or theme settings.
fn q2_text_sample(fonts: FontSet, fallbacks: &'static [&'static [u8]]) {
    if !q2_enabled() {
        return;
    }
    let height = std::env::var("FUSUMA_Q2_LINE_HEIGHT")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&n| (1..=512).contains(&n))
        .unwrap_or(16);
    let mut engine = fusuma::text::TextEngine::new();
    engine.set_fonts(fonts);
    for &font in fallbacks {
        let _ = engine.add_fallback(font);
    }
    let family = fonts.sans.map_or("bitmap fallback", |f| f.name);
    match engine.layout("Ag", fusuma::render::Font::Sans, height) {
        Some(laid) => {
            eprintln!(
                "Q2 sample=Ag requested_role=Sans requested_family={family:?} sample_line_height_px={height} laid_size={:?} runs={}",
                laid.size,
                laid.runs.len()
            );
            for run in &laid.runs {
                let first = run.glyphs.first();
                eprintln!(
                    "Q2 sample_run layout_ppem={} first_glyph_layout_x_baseline={:?}",
                    run.size,
                    first.map(|g| (g.x, g.y))
                );
            }
        }
        None => eprintln!(
            "Q2 sample=Ag requested_role=Sans requested_family={family:?} sample_line_height_px={height} runtime_layout=unavailable_probe_only"
        ),
    }
}

/// Where the picture is shown.
enum Out {
    /// A buffer of the window the picture in memory is copied into.
    Soft(softbuffer::Surface<Arc<Window>, Arc<Window>>),
    /// The window's GPU surface the GPU engine's picture is copied into on the GPU.
    #[cfg(feature = "gpu")]
    Gpu(shown::Shown),
}

/// The window's buffer for the picture in memory.
fn soft_out(window: &Arc<Window>) -> anyhow::Result<Out> {
    let context = softbuffer::Context::new(window.clone())
        .map_err(|e| anyhow::anyhow!("no display context: {e}"))?;
    let surface = softbuffer::Surface::new(&context, window.clone())
        .map_err(|e| anyhow::anyhow!("no window surface: {e}"))?;
    Ok(Out::Soft(surface))
}

/// What the event loop is sent from elsewhere.
#[derive(Debug)]
enum UserEvent {
    /// The app's waker was called: what it waited for is there (see [`App::waker`]).
    Wake,
    /// A request from the screen reader.
    #[cfg(feature = "accessibility")]
    Access(accesskit_winit::Event),
}

#[cfg(feature = "accessibility")]
impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Access(event)
    }
}

/// Wakes the event loop from any thread.
struct LoopWaker(winit::event_loop::EventLoopProxy<UserEvent>);

impl std::task::Wake for LoopWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        // A loop that has closed has nobody left to wake.
        let _ = self.0.send_event(UserEvent::Wake);
    }
}

struct Handler<A> {
    proxy: winit::event_loop::EventLoopProxy<UserEvent>,
    make: Option<Box<dyn FnOnce(u32, u32) -> A>>,
    options: Options,
    layers: [RenderLayer; 2],
    fonts: FontSet,
    /// The colours `[theme]` asks for, sent to the app before its first frame.
    palette: fusuma::Palette,
    density: fusuma::Density,
    linux_phone: bool,
    fill: Hosts,
    state: Option<State<A>>,
    /// The app while its window is gone: a phone destroys the window when the app goes to the background and makes
    /// another when it returns, and the app (its state, its tasks) must live through that.
    parked: Option<(Shell<A>, Hosts)>,
    /// The activity, for what only it knows (the system bars).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    android: Option<Activity>,
    editor_host: Option<editor_bridge::Host>,
    publish_editor: Option<EditorPublisher>,
    editor_focus: Option<EditorFocus>,
    last_editor_focus: Option<(u32, u64)>,
    error: Option<anyhow::Error>,
}

impl<A> Handler<A> {
    fn detach_editor(&mut self) {
        if self.last_editor_focus.take().is_some()
            && let Some(focus) = self.editor_focus.as_mut()
        {
            focus(None);
        }
        if self.editor_host.take().is_some()
            && let Some(publish) = self.publish_editor.as_mut()
        {
            publish(None);
        }
    }
}

/// A canvas for `plan` drawing with `fonts` (and the `fallbacks` behind them) on a screen of scale `factor`, stepping up
/// to RGBA8 when the surface cannot be made.
fn canvas_for(
    plan: &Plan,
    (w, h): (u32, u32),
    factor: f64,
    (fonts, fallbacks): (FontSet, &'static [&'static [u8]]),
    round: bool,
) -> Option<Canvas> {
    let mut canvas = Canvas::zoomed(plan.uses, w, h, input::zoom(factor), fonts).or_else(|| {
        (plan.uses != PixelFormat::Rgba8).then(|| {
            log::warn!("{} failed, using rgba8", plan.uses.name());
            Canvas::new(PixelFormat::Rgba8, w, h, fonts)
        })?
    })?;
    canvas.set_round(round);
    for f in fallbacks {
        if !canvas.add_fallback_font(f) {
            log::warn!("a fallback font holds no font");
        }
    }
    Some(canvas)
}

/// The canvas for `plan` and where it is shown: the GPU engine on the window's own GPU surface when the plan asks for
/// it and the window has one, else a picture in memory copied into a window buffer.
fn canvas_and_out(
    window: &Arc<Window>,
    plan: &Plan,
    (w, h): (u32, u32),
    fonts: (FontSet, &'static [&'static [u8]]),
    round: bool,
) -> anyhow::Result<(Canvas, Out)> {
    #[cfg(feature = "gpu")]
    if plan.uses == PixelFormat::Gpu {
        match shown::Shown::open(window.clone(), w, h) {
            Ok((shown, gpu)) => return Ok((canvas_with_gpu(gpu, fonts), Out::Gpu(shown))),
            Err(e) => log::warn!("{e}: drawing on the CPU"),
        }
    }
    let plan = if plan.uses == PixelFormat::Gpu {
        Plan {
            uses: PixelFormat::Rgba8,
            ..*plan
        }
    } else {
        *plan
    };
    let canvas = canvas_for(&plan, (w, h), window.scale_factor(), fonts, round)
        .ok_or_else(|| anyhow::anyhow!("cannot make a {w}x{h} surface"))?;
    Ok((canvas, soft_out(window)?))
}

/// A canvas on the GPU engine `gpu`, drawing with `fonts` and the `fallbacks` behind them.
#[cfg(feature = "gpu")]
fn canvas_with_gpu(
    gpu: fusuma::sumie::gpu::Gpu,
    (fonts, fallbacks): (FontSet, &'static [&'static [u8]]),
) -> Canvas {
    let mut canvas = Canvas::with_gpu(gpu, fonts);
    for f in fallbacks {
        if !canvas.add_fallback_font(f) {
            log::warn!("a fallback font holds no font");
        }
    }
    canvas
}

/// What the app is told of its picture: its size, and how many pixels a point is. RGB565's picture is a
/// chip's, one pixel to a point, however dense the screen that shows it.
fn resized(canvas: &Canvas, factor: f64) -> Input {
    let (width, height) = canvas.app_size();
    Input::Resize {
        width,
        height,
        scale_percent: if canvas.format() == PixelFormat::Rgb565 {
            100
        } else {
            input::scale_percent(factor)
        },
    }
}

/// A known phone shell uses touch-friendly spacing; `[theme]` still wins.
fn session_density(linux_phone: bool) -> fusuma::Density {
    if linux_phone {
        fusuma::Density::Comfortable
    } else {
        fusuma::Density::Compact
    }
}

/// Only a positive shell identity changes desktop behavior. The names are hints,
/// not proof of device capabilities or virtual keyboard availability.
#[cfg(any(target_os = "linux", test))]
fn known_phone_session<'a>(names: impl IntoIterator<Item = &'a str>) -> bool {
    names.into_iter().any(|name| {
        fusuma_platform::linux_mobile::shell(name) != fusuma_platform::linux_mobile::Shell::Other
    })
}

fn linux_phone_session() -> bool {
    #[cfg(target_os = "linux")]
    {
        let values = [
            "XDG_CURRENT_DESKTOP",
            "XDG_SESSION_DESKTOP",
            "DESKTOP_SESSION",
        ]
        .map(std::env::var_os);
        known_phone_session(
            values
                .iter()
                .filter_map(|s| s.as_deref().and_then(|s| s.to_str())),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// The host default or the density explicitly requested in `[theme]`.
fn density_for(choice: &ThemeChoice, default: fusuma::Density) -> fusuma::Density {
    match choice.density.as_deref() {
        Some("compact") => fusuma::Density::Compact,
        Some("comfortable") => fusuma::Density::Comfortable,
        _ => default,
    }
}

/// The palette `[theme]` asks for, with its accent.
fn palette_for(choice: &ThemeChoice) -> anyhow::Result<fusuma::Palette> {
    let p = fusuma::Palette::choose(choice.palette.as_deref(), choice.accent.as_deref())
        .map_err(|e| anyhow::anyhow!("fusuma.toml [theme]: {e}"))?;
    log::info!(
        "palette: {}{}",
        p.name,
        choice
            .accent
            .as_deref()
            .map_or(String::new(), |a| format!(" with the {a} accent"))
    );
    Ok(p)
}

/// The font families the `[fonts]` table asks for, among those the build linked.
fn font_set(choice: &FontChoice) -> anyhow::Result<FontSet> {
    let set = FontSet::choose(
        choice.preset.as_deref(),
        choice.sans.as_deref(),
        choice.mono.as_deref(),
    )
    .map_err(|e| anyhow::anyhow!("fusuma.toml [fonts]: {e}"))?;
    log::info!(
        "fonts: sans {}, mono {}",
        set.sans.map_or("the bitmap font", |f| f.name),
        set.mono.map_or("the bitmap font", |f| f.name)
    );
    Ok(set)
}

impl<A: App> Handler<A> {
    fn start(&mut self, el: &ActiveEventLoop) -> anyhow::Result<State<A>> {
        // Logical pixels, as iced, egui and Slint take them: the system multiplies by the display's scale, so the window is
        // the same size to the eye on a 1x and a 2x screen. Never bigger than 90% of the screen it opens on.
        let (mut w, mut h) = (
            f64::from(self.options.size.0),
            f64::from(self.options.size.1),
        );
        if let Some(m) = el.primary_monitor() {
            let screen = m.size().to_logical::<f64>(m.scale_factor());
            let fit = (screen.width * 0.9 / w)
                .min(screen.height * 0.9 / h)
                .min(1.0);
            (w, h) = ((w * fit).round(), (h * fit).round());
        }
        let icon =
            self.options.icon.filter(Icon::is_valid).and_then(|i| {
                winit::window::Icon::from_rgba(i.rgba.to_vec(), i.width, i.height).ok()
            });
        let attrs = Window::default_attributes()
            .with_title(self.options.title)
            .with_window_icon(icon)
            .with_inner_size(LogicalSize::new(w, h))
            .with_fullscreen(
                self.options
                    .fullscreen
                    .then_some(winit::window::Fullscreen::Borderless(None)),
            );
        #[cfg(target_os = "linux")]
        let attrs = if let Some(app_id) = self.options.app_id {
            // Both backend extensions set winit's shared Unix application name.
            winit::platform::wayland::WindowAttributesExtWayland::with_name(attrs, app_id, app_id)
        } else {
            attrs
        };
        // With an assistive technology to talk to, the adapter must exist before the window is first shown.
        #[cfg(feature = "accessibility")]
        let attrs = attrs.with_visible(false);
        let window = Arc::new(el.create_window(attrs)?);
        #[cfg(feature = "accessibility")]
        let access = {
            let a =
                accesskit_winit::Adapter::with_event_loop_proxy(el, &window, self.proxy.clone());
            window.set_visible(true);
            a
        };
        let size = window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        // A GPU is taken to be there when the GPU engine is built in; if no adapter opens, the CPU engine draws
        // (`canvas_and_out`, which logs it).
        let gpu = cfg!(feature = "gpu");
        let render = Render::layered(&self.layers);
        let plan = plan::plan_for(w, h, gpu, &self.layers)
            .ok_or_else(|| anyhow::anyhow!("no renderer for a {w}x{h} window"))?;
        log::info!(
            "{w}x{h} window, gpu {gpu}; settings: fallback {}, keep {} KB free",
            render.fallback,
            render.min_free_kb
        );
        log::info!("renderer: {plan}");
        let fonts = (self.fonts, self.options.fallback_fonts);
        let (canvas, out) = canvas_and_out(&window, &plan, (w, h), fonts, self.options.round)?;
        #[cfg(feature = "gpu")]
        if let Some(gpu) = canvas.gpu() {
            gpu.set_error_waker(std::task::Waker::from(Arc::new(LoopWaker(
                self.proxy.clone(),
            ))));
        }
        log::info!("drawing with {}", canvas.format().name());
        let (app_w, app_h) = canvas.app_size();
        let (mut shell, fill) = if let Some(parked) = self.parked.take() {
            parked
        } else {
            let make = self
                .make
                .take()
                .ok_or_else(|| anyhow::anyhow!("the app was already made"))?;
            let mut shell = Shell::new(make(app_w, app_h));
            shell.app.waker(std::task::Waker::from(Arc::new(LoopWaker(
                self.proxy.clone(),
            ))));
            (shell, std::mem::take(&mut self.fill))
        };
        shell.input(Input::Palette(self.palette));
        shell.app.density(self.density);
        // The system's appearance, when the platform tells (some do not).
        if let Some(theme) = window.theme() {
            shell.input(Input::Appearance(theme == winit::window::Theme::Dark));
        }
        shell.input(Input::Screen(
            input::device(false, self.linux_phone).with_insets_mode(self.options.insets),
        ));
        shell.input(resized(&canvas, window.scale_factor()));
        q2_text_sample(self.fonts, self.options.fallback_fonts);
        Ok(State {
            fonts: self.fonts,
            fallbacks: self.options.fallback_fonts,
            window,
            out,
            canvas,
            shell,
            started: Instant::now(),
            #[cfg(feature = "frame-telemetry")]
            frame_trace: frame_trace::Trace::new(),
            cursor: None,
            touch_seen: false,
            linux_phone: self.linux_phone,
            pointer_owner: input::PointerOwner::default(),
            modifiers: fusuma::Modifiers::default(),
            composing: false,
            clipboard: SystemClipboard::new(),
            external_ime: self.publish_editor.is_some(),
            ime_on: false,
            ime_area: None,
            show: true,
            #[cfg(feature = "gpu")]
            present_retry: present_retry::PresentRetry::default(),
            history: present::History::new(),
            fill,
            #[cfg(feature = "accessibility")]
            access,
            insets: fusuma::Insets::all(0),
            idle: false,
        })
    }

    fn fail(&mut self, el: &ActiveEventLoop, e: anyhow::Error) {
        self.error = Some(e);
        el.exit();
    }
}

/// Returns a changed candidate area in physical window pixels, with a nonempty
/// size for winit. The cache uses the unadjusted physical rectangle.
fn ime_area_update(
    canvas: &Canvas,
    cached: &mut Option<fusuma::render::Rect>,
    caret: fusuma::render::Rect,
) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
    let physical = canvas.to_window(caret);
    if *cached == Some(physical) {
        return None;
    }
    *cached = Some(physical);
    Some((
        PhysicalPosition::new(physical.x, physical.y),
        PhysicalSize::new(physical.w.max(1), physical.h.max(1)),
    ))
}

/// Winit's Wayland backend does not replay a cursor rectangle to a newly
/// entered text-input seat. A scale change also changes physical-to-logical mapping.
#[cfg(any(target_os = "linux", test))]
fn invalidate_ime_area(cached: &mut Option<fusuma::render::Rect>) {
    *cached = None;
}

impl<A: App> State<A> {
    fn pointer(&mut self, p: Pointer) {
        #[cfg(feature = "frame-telemetry")]
        self.frame_trace.pointer();
        self.shell.input(Input::Pointer(p));
    }

    /// Keeps the input method in step with the app: on while a text field has the focus, with its candidate
    /// window next to the caret.
    fn sync_ime(&mut self) {
        if self.external_ime {
            return;
        }
        let wants = self.shell.app.wants_text();
        if wants != self.ime_on {
            self.window.set_ime_allowed(wants);
            self.ime_on = wants;
            self.ime_area = None;
        }
        if wants
            && let Some(c) = self.shell.app.text_cursor()
            && let Some((position, size)) = ime_area_update(&self.canvas, &mut self.ime_area, c)
        {
            self.window.set_ime_cursor_area(position, size);
        }
    }

    /// A key press: a clipboard shortcut, an edit command or typed text when a text field has the focus, a
    /// toolkit key otherwise.
    fn key(&mut self, event: &winit::event::KeyEvent, is_synthetic: bool) {
        input::route_key(
            &mut self.shell,
            &mut self.clipboard,
            &event.logical_key,
            event.text.as_deref(),
            self.modifiers,
            (!is_synthetic).then_some(event.repeat),
            self.composing,
        );
    }

    /// An input method event: a composition in progress, or text it commits.
    fn ime(&mut self, ime: Ime) {
        let clear = Input::Preedit(fusuma::InputText::EMPTY);
        match ime {
            Ime::Preedit(text, _) => {
                self.composing = !text.is_empty();
                self.shell
                    .input(Input::Preedit(fusuma::InputText::new(&text)));
            }
            Ime::Commit(text) => {
                self.composing = false;
                self.shell.input(clear);
                self.shell.inputs(fusuma::text_inputs(&text));
            }
            Ime::Enabled => {
                self.composing = false;
                self.shell.input(clear);
                // On Wayland a newly entered text-input seat does not inherit the
                // cursor rectangle from the previous seat. Re-send even when the
                // app's physical caret did not move.
                #[cfg(target_os = "linux")]
                {
                    invalidate_ime_area(&mut self.ime_area);
                    self.sync_ime();
                }
            }
            Ime::Disabled => {
                self.composing = false;
                self.shell.input(clear);
                #[cfg(target_os = "linux")]
                {
                    invalidate_ime_area(&mut self.ime_area);
                }
            }
        }
    }

    /// The window changed size: a new surface of that size, and the app lays itself out again.
    fn resize(&mut self, size: PhysicalSize<u32>, layers: &[RenderLayer; 2]) {
        let (w, h) = (size.width, size.height);
        if w == 0 || h == 0 || (w, h) == self.canvas.size() {
            return;
        }
        self.remake(w, h, self.window.scale_factor(), layers);
    }

    /// The screen's scale changed: the app hears of it, and a picture shown magnified is made again for the new scale.
    fn rescale(&mut self, factor: f64, layers: &[RenderLayer; 2]) {
        let (w, h) = self.canvas.size();
        if self.canvas.format() == PixelFormat::Rgb565 && input::zoom(factor) != self.canvas.zoom()
        {
            self.remake(w, h, factor, layers);
        } else {
            self.shell.input(resized(&self.canvas, factor));
        }
    }

    /// A new surface for a window of `w` x `h` on a screen of scale `factor`.
    fn remake(&mut self, w: u32, h: u32, factor: f64, layers: &[RenderLayer; 2]) {
        let gpu = false;
        let Some(plan) = plan::plan_for(w, h, gpu, layers) else {
            return;
        };
        let round = self.canvas.is_round();
        #[cfg(feature = "gpu")]
        if let (Out::Gpu(shown), Some(gpu)) = (&mut self.out, self.canvas.gpu_mut()) {
            match shown.resize(gpu, w, h) {
                Ok(()) => {
                    self.canvas.gpu_resized(w, h);
                    self.shell.input(resized(&self.canvas, factor));
                    self.show = true;
                    return;
                }
                Err(e) => log::warn!("{e}, keeping the old surface"),
            }
            return;
        }
        match canvas_for(&plan, (w, h), factor, (self.fonts, self.fallbacks), round) {
            Some(canvas) => self.canvas = canvas,
            None => {
                log::warn!("cannot make a {w}x{h} surface, keeping the old one");
                return;
            }
        }
        self.shell.input(resized(&self.canvas, factor));
        self.show = true;
        self.history = present::History::new();
    }

    /// One frame; shows it if anything was redrawn or `force` says the window needs the picture again.
    fn step(&mut self, force: bool, retry: bool) -> anyhow::Result<()> {
        #[cfg(feature = "frame-telemetry")]
        let mut frame_trace = self.frame_trace.begin(force, retry);
        #[cfg(not(feature = "gpu"))]
        let _ = retry;
        #[cfg(feature = "gpu")]
        if let Some(Err(error)) = self.canvas.gpu().map(|gpu| gpu.status()) {
            if matches!(self.fill, Hosts::Gpu(_)) {
                return Err(anyhow::anyhow!("GPU hosted surface device lost: {error}"));
            }
            log::warn!("{error}: drawing on the CPU");
            let (w, h) = self.canvas.size();
            let mut canvas = Canvas::new(PixelFormat::Rgba8, w, h, self.fonts)
                .ok_or_else(|| anyhow::anyhow!("cannot make a {w}x{h} CPU surface"))?;
            for f in self.fallbacks {
                if !canvas.add_fallback_font(f) {
                    log::warn!("a fallback font holds no font");
                }
            }
            let out = soft_out(&self.window)?;
            self.out = out;
            self.canvas = canvas;
            self.present_retry.cancel();
            self.history = present::History::new();
            self.shell.app.redraw_all();
            self.show = true;
        }
        let now = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.idle {
            self.shell.resume(now);
        }
        let region = match &mut self.fill {
            Hosts::None => self.canvas.frame(&mut self.shell, now),
            Hosts::Pixels(surfaces) => self.canvas.frame_with(&mut self.shell, now, surfaces),
            #[cfg(feature = "gpu")]
            Hosts::Gpu(surfaces) => self.canvas.frame_with_gpu(&mut self.shell, now, surfaces)?,
        };
        let redrawn = region.is_some();
        #[cfg(feature = "frame-telemetry")]
        if let Some(trace) = &mut frame_trace {
            trace.canvas(redrawn);
        }
        self.idle = !self.shell.wants_frame();
        #[cfg(feature = "accessibility")]
        if redrawn {
            // What is on the screen changed: the screen reader hears of it (nothing is built while none is listening).
            let title = self.window.title();
            let app = &self.shell.app;
            self.access
                .update_if_active(|| fusuma_access::app_update(app, &title));
        }
        if !(redrawn || force || self.show) {
            #[cfg(feature = "frame-telemetry")]
            if let Some(trace) = &mut frame_trace {
                trace.outcome("no_draw_or_canvas_error");
            }
            return Ok(());
        }
        let whole = force || self.show;
        self.show = false;
        self.sync_ime();
        let (w, h) = self.canvas.size();
        if q2_enabled() {
            let factor = self.window.scale_factor();
            let physical = self.window.inner_size();
            let logical = physical.to_logical::<f64>(factor);
            let input_percent = if self.canvas.format() == PixelFormat::Rgb565 {
                100
            } else {
                input::scale_percent(factor)
            };
            eprintln!(
                "Q2 host winit_factor={factor} window_logical={logical:?} window_physical={physical:?} input_scale_percent={input_percent} app_backing={:?} canvas_size={:?} canvas_zoom={} pixel_format={:?} canvas_to_window_factor={}",
                self.canvas.app_size(),
                self.canvas.size(),
                self.canvas.zoom(),
                self.canvas.format(),
                self.canvas.zoom()
            );
        }
        let (Some(nw), Some(nh)) = (NonZeroU32::new(w), NonZeroU32::new(h)) else {
            #[cfg(feature = "frame-telemetry")]
            if let Some(trace) = &mut frame_trace {
                trace.outcome("no_surface");
            }
            return Ok(());
        };
        #[cfg(feature = "gpu")]
        if let Out::Gpu(shown) = &mut self.out {
            // The whole picture is copied on the GPU: what changed is already in it.
            if let Some(gpu) = self.canvas.gpu() {
                let result = shown.present(gpu)?;
                #[cfg(feature = "frame-telemetry")]
                if let Some(trace) = &mut frame_trace {
                    trace.outcome(match result {
                        present_retry::PresentResult::Presented => "gpu_present_queued",
                        present_retry::PresentResult::Occluded => "gpu_occluded",
                        present_retry::PresentResult::Timeout => "gpu_timeout",
                    });
                }
                // A fresh app frame is a new picture even when it coincides with a retry deadline.
                self.present_retry
                    .record(result, Instant::now(), retry, redrawn);
                if q2_enabled() {
                    eprintln!(
                        "Q2 presenter=wgpu attempt_result={result:?} retry={retry} redrawn={redrawn}; Presented means queued, not observed on display"
                    );
                }
            }
            return Ok(());
        }
        #[allow(irrefutable_let_patterns, reason = "one way to show without `gpu`")]
        let Out::Soft(surface) = &mut self.out else {
            return Ok(());
        };
        surface
            .resize(nw, nh)
            .map_err(|e| anyhow::anyhow!("cannot resize the window surface: {e}"))?;
        let mut buffer = surface
            .buffer_mut()
            .map_err(|e| anyhow::anyhow!("cannot get the window buffer: {e}"))?;
        // The buffer is given what it lacks (its age says how many presents it missed), and the window system is told
        // what this present changed.
        let change = match region {
            Some(r) if !whole => present::Change::Part(r),
            _ => present::Change::All,
        };
        self.history.push(change);
        let age = usize::from(buffer.age());
        let missing = self.history.missing(age);
        let width = w;
        let n = buffer.len().min(self.canvas.pixels().len());
        if q2_enabled() {
            eprintln!(
                "Q2 presenter=softbuffer requested_buffer={w}x{h} buffer_pixels={} source_pixels={} copy_limit_pixels={n} age={age} filter=none_cpu_copy actual_platform_backend=unavailable",
                buffer.len(),
                self.canvas.pixels().len()
            );
        }
        present::copy(&self.canvas.pixels()[..n], &mut buffer[..n], width, missing);
        let rect = present::damage_rect(self.history.latest(), w, h);
        match rect.and_then(|(x, y, rw, rh)| {
            Some(softbuffer::Rect {
                x,
                y,
                width: NonZeroU32::new(rw)?,
                height: NonZeroU32::new(rh)?,
            })
        }) {
            Some(r) => buffer.present_with_damage(&[r]),
            None => buffer.present(),
        }
        .map_err(|e| anyhow::anyhow!("cannot show the frame: {e}"))?;
        #[cfg(feature = "frame-telemetry")]
        if let Some(trace) = &mut frame_trace {
            trace.outcome("soft_present_requested");
        }
        Ok(())
    }
}

impl<A: App> Handler<A> {
    /// Tells the app what the system covers (the status bar, the gesture bar, the keyboard), when it changed.
    #[cfg(target_os = "android")]
    fn sync_insets(&mut self) {
        let (Some(android), Some(st)) = (self.android.as_ref(), self.state.as_mut()) else {
            return;
        };
        let r = android.content_rect();
        let size = st.window.inner_size();
        if let Some(ins) = input::changed_system_insets(
            st.insets,
            [r.left, r.top, r.right, r.bottom],
            (size.width, size.height),
            st.canvas.zoom(),
        ) {
            log::info!("content rect {r:?} in a {size:?} window: insets {ins:?}");
            st.insets = ins;
            st.shell.input(Input::Screen(
                input::device(st.touch_seen, st.linux_phone)
                    .with_system_insets(ins)
                    .with_insets_mode(self.options.insets),
            ));
            st.shell
                .input(resized(&st.canvas, st.window.scale_factor()));
            st.window.request_redraw();
        }
    }

    #[cfg(not(target_os = "android"))]
    fn sync_insets(&mut self) {}
}

fn editor_focus_changed(current: &mut Option<(u32, u64)>, next: Option<(u32, u64)>) -> bool {
    if *current == next {
        return false;
    }
    *current = next;
    true
}

impl<A: App> Handler<A> {
    fn sync_editor_focus(&mut self) {
        if self.editor_focus.is_none() {
            return;
        }
        let next = self.state.as_ref().and_then(|st| {
            st.shell
                .app
                .editor_state()
                .map(|s| (s.owner.to_raw(), s.epoch))
        });
        if editor_focus_changed(&mut self.last_editor_focus, next)
            && let Some(notify) = self.editor_focus.as_mut()
        {
            notify(next);
        }
    }
}

impl<A: App> ApplicationHandler<UserEvent> for Handler<A> {
    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        self.sync_editor_focus();
        let Some(st) = self.state.as_mut() else {
            return;
        };
        match event {
            // The frame is run before the loop sleeps again (`about_to_wait`).
            UserEvent::Wake => {
                let _ = el;
                if let Some(host) = &self.editor_host {
                    host.service(&mut st.shell);
                }
                st.shell.woken();
            }
            #[cfg(feature = "accessibility")]
            UserEvent::Access(event) => {
                match event.window_event {
                    accesskit_winit::WindowEvent::InitialTreeRequested => {
                        let title = st.window.title();
                        let app = &st.shell.app;
                        st.access
                            .update_if_active(|| fusuma_access::app_update(app, &title));
                    }
                    accesskit_winit::WindowEvent::ActionRequested(request) => {
                        fusuma_access::perform_on_app(&mut st.shell.app, &request);
                        // What was asked may have changed the screen: draw it and tell the reader.
                        if let Err(e) = st.step(true, false) {
                            self.fail(el, e);
                        }
                    }
                    accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
                }
            }
        }
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        match self.start(el) {
            Ok(s) => {
                self.state = Some(s);
                self.sync_insets();
                if let Some(publish) = self.publish_editor.as_mut() {
                    let wake = std::task::Waker::from(Arc::new(LoopWaker(self.proxy.clone())));
                    let (client, host) = editor_bridge::channel(wake);
                    self.editor_host = Some(host);
                    publish(Some(client));
                }
                self.sync_editor_focus();
            }
            Err(e) => self.fail(el, e),
        }
    }

    /// A phone took the window away (the app went to the background): keep the app, drop the surface.
    fn suspended(&mut self, _: &ActiveEventLoop) {
        if cfg!(any(target_os = "android", target_os = "ios"))
            && let Some(st) = self.state.take()
        {
            self.detach_editor();
            self.parked = Some((st.shell, st.fill));
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let layers = self.layers;
        let Some(st) = self.state.as_mut() else {
            return;
        };
        #[cfg(feature = "accessibility")]
        st.access.process_event(&st.window, &event);
        match event {
            WindowEvent::CloseRequested => el.exit(),
            #[cfg(feature = "gpu")]
            WindowEvent::Occluded(hidden) => {
                if st.present_retry.occluded(hidden) {
                    st.window.request_redraw();
                }
            }
            WindowEvent::Resized(size) => {
                st.resize(size, &layers);
                self.sync_insets();
            }
            WindowEvent::ThemeChanged(theme) => {
                st.shell
                    .input(Input::Appearance(theme == winit::window::Theme::Dark));
                st.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                st.rescale(scale_factor, &layers);
                // Winit converts the physical caret to Wayland surface coordinates
                // using the window scale. Its logical rectangle can therefore change
                // even if the cached physical rectangle did not.
                #[cfg(target_os = "linux")]
                {
                    invalidate_ime_area(&mut st.ime_area);
                    st.sync_ime();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = st.canvas.to_app(input::point(position));
                st.cursor = Some(p);
                if let Some(event) = st.pointer_owner.mouse_move(p) {
                    st.pointer(event);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                st.cursor = None;
                if let Some(event) = st.pointer_owner.mouse_leave() {
                    st.pointer(event);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(p) = st.cursor {
                    let event = match state {
                        ElementState::Pressed => st.pointer_owner.mouse_down(p),
                        ElementState::Released => st.pointer_owner.mouse_up(p),
                    };
                    if let Some(event) = event {
                        st.pointer(event);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(p) = st.cursor
                    && st.pointer_owner.mouse_allowed()
                {
                    // A turn in lines is in the app's pixels already; one in pixels is in the window's.
                    let zoom = match delta {
                        winit::event::MouseScrollDelta::PixelDelta(_) => st.canvas.zoom(),
                        winit::event::MouseScrollDelta::LineDelta(..) => 1,
                    };
                    let by = input::wheel(delta) / zoom.cast_signed();
                    st.pointer(Pointer::Wheel(p, by));
                }
            }
            WindowEvent::Touch(t) => {
                if !st.touch_seen {
                    // The first finger tells us there is a touch screen: say so once.
                    st.touch_seen = true;
                    st.shell.input(Input::Screen(
                        input::device(true, st.linux_phone)
                            .with_system_insets(st.insets)
                            .with_insets_mode(self.options.insets),
                    ));
                }
                let at = st.canvas.to_app(input::point(t.location));
                for e in st
                    .pointer_owner
                    .touch(t.device_id, t.id, t.phase, at)
                    .into_iter()
                    .flatten()
                {
                    st.pointer(e);
                }
            }
            WindowEvent::Focused(false) => {
                let event = st.pointer_owner.cancel();
                st.pointer(event);
                st.modifiers = fusuma::Modifiers::default();
                st.composing = false;
            }
            WindowEvent::ModifiersChanged(m) => {
                let m = m.state();
                st.modifiers = fusuma::Modifiers {
                    shift: m.shift_key(),
                    control: m.control_key(),
                    alt: m.alt_key(),
                    super_key: m.super_key(),
                };
            }
            WindowEvent::Ime(ime) if !st.external_ime => st.ime(ime),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && event.logical_key
                        == winit::keyboard::Key::Named(winit::keyboard::NamedKey::F11) =>
            {
                let now = st.window.fullscreen();
                st.window.set_fullscreen(
                    now.is_none()
                        .then_some(winit::window::Fullscreen::Borderless(None)),
                );
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if event.state == ElementState::Pressed => {
                // Until native hardware-key ownership is resolved, do not deliver
                // raw keys to the same focused editor as the InputConnection.
                if !(st.external_ime && st.shell.app.editor_state().is_some()) {
                    st.key(&event, is_synthetic);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = st.step(true, false) {
                    self.fail(el, e);
                }
            }
            _ => {}
        }
        self.sync_editor_focus();
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // Winit 0.30's Android backend consumes ContentRectChanged without a
        // WindowEvent. It does dispatch AboutToWait after processing that event,
        // so re-read the rectangle here even if the native surface kept its size.
        // This is event-driven and does not schedule an idle polling timer.
        self.sync_insets();
        self.sync_editor_focus();
        let Some(st) = self.state.as_mut() else {
            return;
        };
        let now_ms = u64::try_from(st.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        #[cfg(feature = "gpu")]
        let retry_at = st.present_retry.due();
        #[cfg(not(feature = "gpu"))]
        let retry_at = None;
        let (ready, retry) = frame_due(st.shell.wake(now_ms), retry_at, Instant::now());
        // Retry the last composed picture even if the app has no frame to draw.
        if ready && let Err(e) = st.step(retry, retry) {
            self.fail(el, e);
            return;
        }
        self.sync_editor_focus();
        let Some(st) = self.state.as_mut() else {
            return;
        };
        let now_ms = u64::try_from(st.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let next = next_wake(st.shell.wake(now_ms), Instant::now());
        #[cfg(feature = "gpu")]
        let next = next_wake_with_present(next, st.present_retry.due());
        el.set_control_flow(next);
    }
}

#[cfg(test)]
mod wake_tests {
    use super::*;

    #[test]
    fn android_editor_focus_transitions_track_owner_epoch_blur_and_resume() {
        let mut current = None;
        assert!(!editor_focus_changed(&mut current, None));
        assert!(editor_focus_changed(&mut current, Some((10, 4))));
        assert!(!editor_focus_changed(&mut current, Some((10, 4))));
        assert!(editor_focus_changed(&mut current, Some((11, 4))));
        assert!(editor_focus_changed(&mut current, Some((11, 5))));
        assert!(editor_focus_changed(&mut current, None));
        assert!(editor_focus_changed(&mut current, Some((11, 5))));
    }

    #[test]
    fn due_frames_include_independent_app_and_retry_deadlines() {
        let now = Instant::now();
        let future = now + Duration::from_millis(100);
        assert_eq!(frame_due(fusuma::Wake::Never, None, now), (false, false));
        assert_eq!(
            frame_due(fusuma::Wake::Never, Some(future), now),
            (false, false)
        );
        assert_eq!(frame_due(fusuma::Wake::Never, Some(now), now), (true, true));
        assert_eq!(
            frame_due(fusuma::Wake::Now, Some(future), now),
            (true, false)
        );
        assert_eq!(frame_due(fusuma::Wake::At(1), None, now), (false, false));
        assert_eq!(frame_due(fusuma::Wake::At(0), None, now), (true, false));
        assert_eq!(frame_due(fusuma::Wake::Now, Some(now), now), (true, true));
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn a_pending_present_wakes_an_idle_app_without_postponing_earlier_app_work() {
        let now = Instant::now();
        let due = now + Duration::from_millis(100);
        assert_eq!(
            next_wake_with_present(next_wake(fusuma::Wake::Never, now), Some(due)),
            ControlFlow::WaitUntil(due)
        );
        assert_eq!(
            next_wake_with_present(ControlFlow::WaitUntil(now), Some(due)),
            ControlFlow::WaitUntil(now)
        );
        assert_eq!(
            next_wake_with_present(ControlFlow::Wait, None),
            ControlFlow::Wait
        );
    }

    #[test]
    fn an_app_with_nothing_to_do_sleeps_until_an_event_and_one_animating_wakes_in_a_frame() {
        let now = Instant::now();
        assert_eq!(next_wake(fusuma::Wake::Never, now), ControlFlow::Wait);
        assert_eq!(
            next_wake(fusuma::Wake::At(400), now),
            ControlFlow::WaitUntil(now + Duration::from_millis(400)),
            "a deadline is slept until, not polled"
        );
        match next_wake(fusuma::Wake::Now, now) {
            ControlFlow::WaitUntil(t) => {
                let ms = t.duration_since(now).as_millis();
                assert!((10..=20).contains(&ms), "about a frame: {ms} ms");
            }
            other => panic!("expected a timed wake, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_icon_must_have_the_pixels_its_size_says() {
        static ONE: [u8; 4] = [0, 0, 0, 255];
        let ok = Icon {
            rgba: &ONE,
            width: 1,
            height: 1,
        };
        assert!(ok.is_valid());
        assert!(!Icon { width: 2, ..ok }.is_valid());
        assert!(
            !Icon {
                width: 0,
                height: 0,
                rgba: &[]
            }
            .is_valid()
        );
    }

    use super::*;

    #[cfg(feature = "gpu")]
    #[test]
    fn gpu_surface_srgb_render_view_is_opt_in() {
        let raw = GpuSurfaces::new(Box::new(|_, _, _, _, _| Ok(())));
        assert!(!raw.srgb_render_view);
        let encoded = GpuSurfaces::new(Box::new(|_, _, _, _, _| Ok(()))).srgb_render_view();
        assert!(encoded.srgb_render_view);
    }

    #[test]
    fn regression_rgb565_ime_area_tracks_physical_zoom_and_suppresses_duplicates() {
        let fonts = FontSet::default();
        let one = Canvas::zoomed(PixelFormat::Rgb565, 80, 60, 1, fonts).unwrap();
        let two = Canvas::zoomed(PixelFormat::Rgb565, 80, 60, 2, fonts).unwrap();
        let caret = fusuma::render::Rect::new(3, -4, 5, 0);
        let mut cached = None;

        assert_eq!(
            ime_area_update(&one, &mut cached, caret),
            Some((PhysicalPosition::new(3, -4), PhysicalSize::new(5, 1)))
        );
        assert_eq!(ime_area_update(&one, &mut cached, caret), None);
        // The app-space rectangle is identical, but a scale change moves the
        // physical candidate area and must not be hidden by the cache.
        assert_eq!(
            ime_area_update(&two, &mut cached, caret),
            Some((PhysicalPosition::new(6, -8), PhysicalSize::new(10, 1)))
        );
        assert_eq!(ime_area_update(&two, &mut cached, caret), None);
        assert_eq!(cached, Some(two.to_window(caret)));
        // The host clears this cache on an IME enable/disable transition.
        cached = None;
        assert_eq!(
            ime_area_update(&two, &mut cached, caret),
            Some((PhysicalPosition::new(6, -8), PhysicalSize::new(10, 1)))
        );
        assert_eq!(ime_area_update(&two, &mut cached, caret), None);
        assert_eq!(
            ime_area_update(&one, &mut cached, caret),
            Some((PhysicalPosition::new(3, -4), PhysicalSize::new(5, 1)))
        );
        assert_eq!(ime_area_update(&one, &mut cached, caret), None);
        let empty = fusuma::render::Rect::new(0, 0, 0, 0);
        assert_eq!(
            ime_area_update(&two, &mut cached, empty),
            Some((PhysicalPosition::new(0, 0), PhysicalSize::new(1, 1)))
        );
        assert_eq!(ime_area_update(&two, &mut cached, empty), None);
    }

    #[test]
    fn regression_wayland_reentered_ime_seat_and_scale_receive_unchanged_caret() {
        let canvas = Canvas::zoomed(PixelFormat::Rgba8, 80, 60, 1, FontSet::default()).unwrap();
        let caret = fusuma::render::Rect::new(13, 17, 1, 21);
        let expected = Some((PhysicalPosition::new(13, 17), PhysicalSize::new(1, 21)));
        let mut cached = None;

        // The first seat receives the caret once; duplicate calls are suppressed.
        assert_eq!(ime_area_update(&canvas, &mut cached, caret), expected);
        assert_eq!(ime_area_update(&canvas, &mut cached, caret), None);
        // Leave and re-entry use distinct text-input instances. The physical
        // caret can stay exactly the same while the new seat has no rectangle.
        invalidate_ime_area(&mut cached);
        assert_eq!(ime_area_update(&canvas, &mut cached, caret), expected);
        assert_eq!(ime_area_update(&canvas, &mut cached, caret), None);
        // The mapping to surface coordinates changes with the window scale even
        // when this physical rectangle does not.
        invalidate_ime_area(&mut cached);
        assert_eq!(ime_area_update(&canvas, &mut cached, caret), expected);
        assert_eq!(ime_area_update(&canvas, &mut cached, caret), None);
    }

    #[test]
    fn the_app_in_rgb565_hears_of_a_chips_screen_and_in_rgba8_of_the_windows() {
        let fonts = FontSet::default();
        let chip = Canvas::zoomed(PixelFormat::Rgb565, 800, 600, input::zoom(2.0), fonts).unwrap();
        assert!(matches!(
            resized(&chip, 2.0),
            Input::Resize {
                width: 400,
                height: 300,
                scale_percent: 100
            }
        ));
        let full = Canvas::zoomed(PixelFormat::Rgba8, 800, 600, input::zoom(2.0), fonts).unwrap();
        assert!(matches!(
            resized(&full, 2.0),
            Input::Resize {
                width: 800,
                height: 600,
                scale_percent: 200
            }
        ));
    }

    #[test]
    fn the_theme_table_picks_a_palette_and_names_a_mistake() {
        assert_eq!(
            palette_for(&ThemeChoice::default()).unwrap(),
            fusuma::Palette::WASHI
        );
        let forest = ThemeChoice {
            palette: Some("forest".into()),
            accent: None,
            density: None,
        };
        assert_eq!(palette_for(&forest).unwrap(), fusuma::Palette::FOREST);
        let bad = ThemeChoice {
            palette: None,
            accent: Some("red".into()),
            density: None,
        };
        let e = palette_for(&bad).unwrap_err().to_string();
        assert!(e.contains("[theme]") && e.contains("'red'"), "{e}");
    }

    #[test]
    fn linux_phone_session_uses_explicit_shell_names_not_generic_desktops() {
        for name in ["phosh:GNOME", "Plasma-Mobile", "Sxmo", "Lomiri"] {
            assert!(known_phone_session([name]), "{name}");
        }
        assert!(known_phone_session(["GNOME", "phosh"]));
        assert!(!known_phone_session(["GNOME", "KDE", "Plasma"]));
        assert!(!known_phone_session(["Phoshy", "", "unknown"]));
    }

    #[test]
    fn linux_phone_default_is_comfortable_but_settings_override_it() {
        assert_eq!(session_density(true), fusuma::Density::Comfortable);
        assert_eq!(session_density(false), fusuma::Density::Compact);
        let compact = ThemeChoice {
            density: Some("compact".into()),
            ..ThemeChoice::default()
        };
        assert_eq!(
            density_for(&compact, session_density(true)),
            fusuma::Density::Compact
        );
        let comfortable = ThemeChoice {
            density: Some("comfortable".into()),
            ..ThemeChoice::default()
        };
        assert_eq!(
            density_for(&comfortable, session_density(false)),
            fusuma::Density::Comfortable
        );
    }

    #[test]
    fn desktop_and_android_density_defaults_can_be_overridden() {
        let empty = ThemeChoice::default();
        assert_eq!(
            density_for(&empty, fusuma::Density::Compact),
            fusuma::Density::Compact
        );
        assert_eq!(
            density_for(&empty, fusuma::Density::Comfortable),
            fusuma::Density::Comfortable
        );
        for (name, density) in [
            ("compact", fusuma::Density::Compact),
            ("comfortable", fusuma::Density::Comfortable),
        ] {
            let choice = ThemeChoice {
                density: Some(name.into()),
                ..ThemeChoice::default()
            };
            assert_eq!(density_for(&choice, fusuma::Density::Compact), density);
            assert_eq!(density_for(&choice, fusuma::Density::Comfortable), density);
        }
    }

    #[test]
    fn the_fonts_table_picks_linked_families_and_names_a_mistake() {
        let set = font_set(&FontChoice::default()).unwrap();
        assert_eq!(set, FontSet::default_set());
        let bad = FontChoice {
            preset: Some("nope".into()),
            ..FontChoice::default()
        };
        let e = font_set(&bad).unwrap_err().to_string();
        assert!(e.contains("[fonts]") && e.contains("'nope'"), "{e}");
        let mono_as_sans = FontChoice {
            sans: Some("jetbrains-mono".into()),
            ..FontChoice::default()
        };
        assert!(font_set(&mono_as_sans).is_err());
    }
}
