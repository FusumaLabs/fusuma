//! The Fusuma components showcase in a web page.
//!
//! One `<canvas id="fusuma">` and nothing else on the page: the app is `fusuma-gallery`, the same code the window,
//! the terminal and the watch run. Where the browser has WebGPU, Vello draws on the GPU and shows each frame on the
//! canvas without reading it back; otherwise (or with `?renderer=cpu` in the address) Vello draws on the CPU into
//! WebAssembly memory and the changed rectangle is copied to the canvas. Pointer, touch, wheel and keys come from the
//! page's events; a hidden `<textarea>` that follows the focused text field takes typing, composition (an input
//! method) and a phone's keyboard.

// The crate is WebAssembly only: on any other target it is empty, so the workspace builds everywhere.
#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::rc::Rc;

use fusuma::platform::Settings;
use fusuma::render::Point;
use fusuma::renderers::vello_cpu::{self, Scene as _, VelloCpu};
use fusuma::renderers::vello_gpu::{self, VelloGpu};
use fusuma::{App, Edit, Input, InputText, Key, Pointer, Shell};
#[cfg(not(feature = "program"))]
use fusuma_gallery::Showcase;

/// The app the page runs: the hand-driven showcase, or with `--features program` the `Program` example.
#[cfg(not(feature = "program"))]
type Demo = Showcase;
// With `program` the hand-driven showcase is not run, but stays a dependency so the page builds either way.
#[cfg(feature = "program")]
use fusuma_gallery as _;
#[cfg(feature = "program")]
type Demo = fusuma_showcase::App;
use wasm_bindgen::prelude::*;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{
    CanvasRenderingContext2d, ClipboardEvent, CompositionEvent, Document, HtmlCanvasElement,
    HtmlTextAreaElement, ImageData, KeyboardEvent, MouseEvent, TouchEvent, WheelEvent, Window,
};

/// The settings of this build: fonts and palette, as for every other host.
const SETTINGS: &str = include_str!("../fusuma.toml");

/// Focuses `el` without scrolling to it. A plain `focus()` scrolls the page that holds this one (the site frames the demo) down
/// to the frame, so a visitor who only came to look would find the page moving by itself.
fn focus_quietly(el: &web_sys::HtmlElement) {
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = el.focus_with_options(&options);
}

/// Rows of text a wheel notch in lines mode scrolls, in CSS pixels.
const LINE_PX: f64 = 16.0;

/// What draws and shows the picture.
enum Gfx {
    /// Vello on the CPU, copied to a 2D canvas a rectangle at a time.
    Cpu(Box<Cpu>),
    /// Vello on WebGPU, shown through the canvas's own surface.
    Gpu(Box<Gpu>),
}

/// The CPU side: a Vello surface and the canvas's 2D context.
struct Cpu {
    renderer: VelloCpu,
    ctx: CanvasRenderingContext2d,
}

/// The WebGPU side: a renderer on the device, and the canvas surface it presents to.
struct Gpu {
    renderer: VelloGpu,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

struct State {
    shell: Shell<Demo>,
    gfx: Gfx,
    canvas: HtmlCanvasElement,
    textarea: HtmlTextAreaElement,
    fonts: fusuma::fonts::FontSet,
    /// Device pixels a CSS pixel is.
    dpr: f64,
    /// The size of the surface in device pixels.
    size: (u32, u32),
    /// An input method is composing.
    composing: bool,
    /// The page asked for a frame that has not run yet.
    scheduled: bool,
    /// Whether the text area has the focus on behalf of a text field.
    typing: bool,
    /// With `?stats` in the address: the frames drawn and the milliseconds the drawing took, kept on the canvas
    /// (`data-frames`, `data-draw-ms`).
    drawn: Option<(u32, f64)>,
    /// The hidden copy of the widgets for a screen reader, the live region that announces a message, and what the copy
    /// shows now (see [`sync_a11y`]).
    a11y: web_sys::Element,
    live: web_sys::Element,
    page: fusuma_access::web::Page,
    /// Shown in a frame of another page (`?embed=1`): the page keeps the wheel, the finger and the keys until the visitor
    /// presses inside.
    embed: bool,
    /// The visitor pressed inside the canvas, so the keys are the app's (always true when the app is not framed).
    engaged: bool,
    /// A framed app has the finger that is down (it landed on something that scrolls).
    touching: bool,
    /// The mode last kept in `localStorage` (see [`remember_mode`]).
    kept_mode: &'static str,
}

type Shared = Rc<RefCell<State>>;

fn window() -> Window {
    web_sys::window().expect("a window")
}

fn document() -> Document {
    window().document().expect("a document")
}

fn now_ms() -> f64 {
    window().performance().map_or(0.0, |p| p.now())
}

/// The height of the bar with the way back to the site (0 in a frame, where the page has none).
fn bar_height() -> f64 {
    document()
        .get_element_by_id("site")
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
        .map_or(0.0, |e| f64::from(e.offset_height()))
}

/// The pixel ratio the canvas is drawn at: the screen's, or less when the address says `?dpr=0.7` (a small copy of the page,
/// shown scaled down by the page around it, needs no more pixels than it shows; fewer pixels are cheaper to draw and keep).
fn pixel_ratio() -> f64 {
    let screen = window().device_pixel_ratio().max(0.5);
    asked("dpr")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .map_or(screen, |v| v.clamp(0.5, screen))
}

/// The CSS height of the canvas: the window less the bar. `innerHeight` is what is visible; `100vh` on a phone is not.
fn canvas_height() -> String {
    let h = window()
        .inner_height()
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(600.0);
    format!("{}px", (h - bar_height()).max(64.0))
}

/// The size the canvas should have: the window less the bar, in device pixels.
fn wanted_size(dpr: f64) -> (u32, u32) {
    let w = window();
    let css = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(800.0);
    let (cw, ch) = (
        css(w.inner_width()),
        (css(w.inner_height()) - bar_height()).max(64.0),
    );
    (
        ((cw * dpr).round() as u32).clamp(64, 8192),
        ((ch * dpr).round() as u32).clamp(64, 8192),
    )
}

thread_local! {
    /// The page, for the app's waker: a waker may cross threads, and what it wakes here may not.
    static PAGE: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

/// The app's way to ask for a frame when what it waits for arrives (an answer from the server): see `App::waker`.
struct PageWaker;

impl std::task::Wake for PageWaker {
    fn wake(self: std::sync::Arc<Self>) {
        PAGE.with(|page| {
            // Called from inside a frame or an input, the page is in use, and a frame follows that anyway.
            if let Ok(page) = page.try_borrow()
                && let Some(state) = page.as_ref()
                && state.try_borrow_mut().is_ok()
            {
                schedule(state);
            }
        });
    }
}

/// Asks the page for a frame, once.
fn schedule(state: &Shared) {
    if state.borrow().scheduled {
        return;
    }
    state.borrow_mut().scheduled = true;
    let st = state.clone();
    let cb = Closure::once_into_js(move |_t: f64| frame(&st));
    let _ = window().request_animation_frame(cb.unchecked_ref());
}

/// One frame: time passes in the app, what changed is drawn, and it is shown on the canvas.
/// The key the mode is kept under in `localStorage`.
const MODE_KEY: &str = "fusuma.mode";

/// The mode kept from the last visit, if any (storage can be shut off, so every step may fail).
#[cfg(not(feature = "program"))]
fn kept_mode() -> Option<fusuma_gallery::Mode> {
    let word = window().local_storage().ok()??.get_item(MODE_KEY).ok()??;
    fusuma_gallery::Mode::from_key(&word)
}

/// Keeps the mode when the person changes it, so the next visit starts in it.
#[cfg(not(feature = "program"))]
fn remember_mode(s: &mut State) {
    let now = s.shell.app.mode().key();
    if now != s.kept_mode {
        s.kept_mode = now;
        if let Ok(Some(store)) = window().local_storage() {
            let _ = store.set_item(MODE_KEY, now);
        }
    }
}

#[cfg(feature = "program")]
fn remember_mode(_: &mut State) {}

fn frame(state: &Shared) {
    let again = {
        let mut guard = state.borrow_mut();
        let s = &mut *guard;
        // An embedded frame keeps nothing: the page around it chooses the look.
        if !s.embed {
            remember_mode(s);
        }
        s.scheduled = false;
        let (w, h) = s.size;
        let now = now_ms().floor() as u64;
        match &mut s.gfx {
            Gfx::Cpu(cpu) => {
                let Cpu { renderer, ctx } = &mut **cpu;
                // The scene forgets what it drew before; this frame redraws only the damaged part.
                renderer.with_scene(vello_cpu::Scene::reset);
                let drawn = s.shell.frame(now, renderer);
                if let Ok(Some(r)) = drawn {
                    let region = r.intersect(&fusuma::render::Rect::new(0, 0, w, h));
                    if region.w > 0 && region.h > 0 {
                        renderer.with_scene(|scene| {
                            vello_cpu::Scene::set_damage(
                                scene,
                                (region.x, region.y, region.w, region.h),
                            );
                            show(ctx, scene.pixels(), w, region);
                        });
                    }
                }
            }
            Gfx::Gpu(gpu) => {
                // The scene keeps its picture in its own texture and draws only what changed over it; the swap chain needs
                // no history, because each present copies the whole texture (on the GPU).
                gpu.renderer.with_scene(vello_gpu::Scene::reset);
                if matches!(s.shell.frame(now, &mut gpu.renderer), Ok(Some(_))) {
                    use wgpu::CurrentSurfaceTexture::{Suboptimal, Success};
                    match gpu.surface.get_current_texture() {
                        Success(t) | Suboptimal(t) => {
                            gpu.renderer.with_scene(|scene| scene.present(&t.texture));
                            gpu.queue.present(t);
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some((frames, ms)) = &mut s.drawn {
            // For a measurement (`?stats`): how many frames were drawn and how long the drawing took, on the canvas.
            *frames += 1;
            *ms += now_ms() - now as f64;
            let _ = s.canvas.set_attribute("data-frames", &frames.to_string());
            let _ = s.canvas.set_attribute("data-draw-ms", &format!("{ms:.1}"));
        }
        sync_text_area(s);
        sync_a11y(s);
        (s.shell.wants_frame(), s.shell.wake(now))
    };
    match again {
        (true, _) => schedule(state),
        // Nothing moves but the clock matters (a message that hides): one wake-up at the deadline, no polling.
        (false, fusuma::Wake::At(ms)) => {
            let st = state.clone();
            let cb = Closure::once_into_js(move || schedule(&st));
            let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.unchecked_ref(),
                i32::try_from(ms).unwrap_or(i32::MAX),
            );
        }
        (false, _) => {}
    }
}

/// Copies `region` of the RGBA picture `rgba` (`width` pixels a row) onto the canvas.
fn show(ctx: &CanvasRenderingContext2d, rgba: &[u8], width: u32, region: fusuma::render::Rect) {
    let (x, y) = (region.x.max(0) as usize, region.y.max(0) as usize);
    let (w, h) = (region.w as usize, region.h as usize);
    let stride = width as usize * 4;
    let mut out = Vec::with_capacity(w * h * 4);
    for row in y..y + h {
        let start = row * stride + x * 4;
        match rgba.get(start..start + w * 4) {
            Some(px) => out.extend_from_slice(px),
            None => return,
        }
    }
    if let Ok(img) = ImageData::new_with_u8_clamped_array_and_sh(Clamped(&out), w as u32, h as u32)
    {
        let _ = ctx.put_image_data(&img, x as f64, y as f64);
    }
}

/// The hidden text area follows the focused text field: it has the focus while one has, and sits at its caret so an
/// input method's candidate window and a phone's keyboard appear there.
fn sync_text_area(s: &mut State) {
    let wants = s.shell.app.wants_text();
    if wants {
        if let Some(c) = s.shell.app.text_cursor() {
            let css = |v: i32| f64::from(v) / s.dpr;
            let style = s.textarea.style();
            let _ = style.set_property("left", &format!("{}px", css(c.x)));
            let _ = style.set_property("top", &format!("{}px", css(c.y)));
            let _ = style.set_property(
                "height",
                &format!("{}px", (f64::from(c.h) / s.dpr).max(16.0)),
            );
        }
        let active = document().active_element();
        let ours: &web_sys::Element = s.textarea.as_ref();
        // A person typing in the page's own copy of the field (a screen reader's) keeps the focus there.
        let in_copy = active.as_ref().is_some_and(|a| s.a11y.contains(Some(a)));
        if active.as_ref() != Some(ours) && !in_copy {
            focus_quietly(&s.textarea);
        }
    } else if s.typing {
        let in_copy = document()
            .active_element()
            .is_some_and(|a| s.a11y.contains(Some(&a)));
        let _ = s.textarea.blur();
        if !in_copy {
            focus_quietly(&s.canvas);
        }
        s.composing = false;
    }
    s.typing = wants;
}

/// Hands an input to the app and asks for a frame.
/// Keeps the hidden copy of the widgets (for a screen reader) like the screen: the elements, which one has the focus, and a
/// message to announce. The elements are patched, not replaced, so the one with the focus (a field being typed into) stays
/// the same element and the reader keeps its place.
fn sync_a11y(s: &mut State) {
    use fusuma_access::web::page_of;
    let page = page_of(|visit| s.shell.app.semantics(visit));
    // The copy covers the canvas, in the canvas's own pixels, scaled to the page.
    let (w, h) = s.size;
    let style = s.a11y.unchecked_ref::<web_sys::HtmlElement>().style();
    let _ = style.set_property("width", &format!("{w}px"));
    let _ = style.set_property("height", &format!("{h}px"));
    let _ = style.set_property("transform", &format!("scale({})", 1.0 / s.dpr));
    if page == s.page {
        return;
    }
    if page.html != s.page.html
        && let Ok(scratch) = document().create_element("div")
    {
        scratch.set_inner_html(&page.html);
        patch_children(&s.a11y, &scratch);
    }
    // The keyboard moved inside the app (Tab on the canvas, a dialog opening): the reader follows.
    let find = |fid: u32| {
        s.a11y
            .query_selector(&format!("[data-fid=\"{fid}\"]"))
            .ok()
            .flatten()
    };
    if page.focus != s.page.focus
        && let Some(id) = page.focus
        && let Some(el) = find(id.to_raw()).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let already = document()
            .active_element()
            .is_some_and(|a| a.get_attribute("data-fid") == el.get_attribute("data-fid"));
        if !already {
            focus_quietly(&el);
        }
    }
    if page.announce != s.page.announce {
        s.live.set_text_content(Some(&page.announce));
    }
    s.page = page;
}

/// Makes `old` (the live element) like `new` (the same element freshly made), keeping every element that is still the same
/// widget so the focus, the caret and the reader's place stay.
fn patch(old: &web_sys::Element, new: &web_sys::Element) {
    // A field's text is a property (its attribute is only the first value); the caret goes to the end, where the app's is.
    if let (Ok(o), Ok(n)) = (
        old.clone().dyn_into::<web_sys::HtmlInputElement>(),
        new.clone().dyn_into::<web_sys::HtmlInputElement>(),
    ) && o.value() != n.value()
        && !COMPOSING.with(std::cell::Cell::get)
    {
        o.set_value(&n.value());
        let end = u32::try_from(n.value().encode_utf16().count()).unwrap_or(0);
        let _ = o.set_selection_range(end, end);
    }
    // Attributes: set what differs, drop what is gone.
    let attrs = new.attributes();
    let mut keep = Vec::new();
    for i in 0..attrs.length() {
        if let Some(a) = attrs.item(i) {
            if old.get_attribute(&a.name()).as_deref() != Some(&a.value()) {
                let _ = old.set_attribute(&a.name(), &a.value());
            }
            keep.push(a.name());
        }
    }
    let have = old.attributes();
    let stale: Vec<String> = (0..have.length())
        .filter_map(|i| have.item(i))
        .map(|a| a.name())
        .filter(|n| !keep.contains(n))
        .collect();
    for name in stale {
        let _ = old.remove_attribute(&name);
    }
    patch_children(old, new);
}

/// The children of `old` made like those of `new`, by position: the same widget is patched, another one replaces it.
fn patch_children(old: &web_sys::Element, new: &web_sys::Element) {
    let (oc, nc) = (old.child_nodes(), new.child_nodes());
    for i in 0..nc.length() {
        let Some(n) = nc.item(i) else { continue };
        match oc.item(i) {
            None => {
                if let Ok(c) = n.clone_node_with_deep(true) {
                    let _ = old.append_child(&c);
                }
            }
            Some(o) => match (
                o.clone().dyn_into::<web_sys::Element>(),
                n.clone().dyn_into::<web_sys::Element>(),
            ) {
                (Ok(oe), Ok(ne))
                    if oe.tag_name() == ne.tag_name()
                        && oe.get_attribute("data-fid") == ne.get_attribute("data-fid") =>
                {
                    patch(&oe, &ne);
                }
                (Err(_), Err(_)) => {
                    if o.node_value() != n.node_value() {
                        o.set_node_value(n.node_value().as_deref());
                    }
                }
                _ => {
                    if let Ok(c) = n.clone_node_with_deep(true) {
                        let _ = old.replace_child(&c, &o);
                    }
                }
            },
        }
    }
    while old.child_nodes().length() > nc.length() {
        if let Some(last) = old.last_child() {
            let _ = old.remove_child(&last);
        }
    }
}

/// What a person asks of a widget through the hidden copy (a screen reader's click, a focus, a character typed).
fn assist(state: &Shared, request: fusuma::Assist<'_>) {
    // A frame moving the page's focus to follow the app fires `focusin` while the frame holds the state: that is the app's own
    // move, not the reader's, and borrowing again would panic (and stop the page).
    let Ok(mut s) = state.try_borrow_mut() else {
        return;
    };
    s.shell.app.assist(request);
    drop(s);
    schedule(state);
}

/// The widget the hidden element `target` stands for.
fn widget_at(target: Option<web_sys::EventTarget>) -> Option<(fusuma::NodeId, web_sys::Element)> {
    let el = target?.dyn_into::<web_sys::Element>().ok()?;
    let found = el.closest("[data-fid]").ok().flatten()?;
    let fid = found.get_attribute("data-fid")?.parse::<u32>().ok()?;
    Some((fusuma_access::web::widget_of_fid(fid), found))
}

/// Listens to the hidden copy.
fn install_a11y(state: &Shared) {
    let target: web_sys::EventTarget = state.borrow().a11y.clone().into();
    // A screen reader's "activate", a tap on a touch-exploring phone, Enter on a button.
    let st = state.clone();
    listen(&target, "click", move |e: web_sys::Event| {
        if let Some((id, _)) = widget_at(e.target()) {
            assist(&st, fusuma::Assist::Click(id));
        }
    });
    // The reader or Tab moved the focus.
    let st = state.clone();
    listen(&target, "focusin", move |e: web_sys::FocusEvent| {
        if let Some((id, _)) = widget_at(e.target()) {
            assist(&st, fusuma::Assist::Focus(id));
        }
    });
    // Enter and Space press what is not a button (a checkbox, a tab, a row).
    let st = state.clone();
    listen(&target, "keydown", move |e: KeyboardEvent| {
        let key = e.key();
        // A slider moves a step with the arrow keys; the page does it itself, so the canvas's own keys do not move it twice.
        let by = match key.as_str() {
            "ArrowRight" | "ArrowUp" => 1,
            "ArrowLeft" | "ArrowDown" => -1,
            _ => 0,
        };
        if by != 0 {
            if let Some((id, el)) = widget_at(e.target())
                && el.get_attribute("role").as_deref() == Some("slider")
            {
                e.prevent_default();
                e.stop_propagation();
                assist(&st, fusuma::Assist::Step(id, by));
            }
            return;
        }
        if key != "Enter" && key != " " {
            return;
        }
        if let Some((id, el)) = widget_at(e.target())
            && !matches!(el.tag_name().as_str(), "BUTTON" | "INPUT")
        {
            e.prevent_default();
            assist(&st, fusuma::Assist::Click(id));
        }
    });
    // Typing into a field's copy goes to the field itself, which owns the text and the caret.
    let st = state.clone();
    listen(&target, "beforeinput", move |e: web_sys::InputEvent| {
        let Some((id, _)) = widget_at(e.target()) else {
            return;
        };
        e.prevent_default();
        // The field gets the keyboard first, whether or not the browser said the focus had moved.
        assist(&st, fusuma::Assist::Focus(id));
        match e.input_type().as_str() {
            "insertText" => {
                if let Some(text) = e.data().filter(|t| !t.is_empty()) {
                    for piece in fusuma::text_inputs(&text) {
                        send(&st, piece);
                    }
                }
            }
            // A paste carries its text on the event, not in `data`.
            "insertFromPaste" | "insertFromDrop" => {
                let text = e
                    .data_transfer()
                    .and_then(|d| d.get_data("text/plain").ok())
                    .filter(|t| !t.is_empty())
                    .or_else(|| e.data());
                if let Some(text) = text {
                    for piece in fusuma::text_inputs(&text) {
                        send(&st, piece);
                    }
                }
            }
            "deleteContentBackward" => send(&st, Input::Edit(Edit::Backspace)),
            "deleteContentForward" => send(&st, Input::Edit(Edit::Delete)),
            _ => {}
        }
    });
    // An input method composes in the field's copy: what is being composed shows in the app as preedit, and what is chosen is
    // typed. The copy's own text is left alone until the composition ends, or the method would lose its place.
    let st = state.clone();
    listen(&target, "compositionstart", move |e: CompositionEvent| {
        if let Some((id, _)) = widget_at(e.target()) {
            assist(&st, fusuma::Assist::Focus(id));
            COMPOSING.with(|c| c.set(true));
        }
    });
    let st = state.clone();
    listen(&target, "compositionupdate", move |e: CompositionEvent| {
        if COMPOSING.with(std::cell::Cell::get) {
            send(
                &st,
                Input::Preedit(InputText::new(&e.data().unwrap_or_default())),
            );
        }
    });
    let st = state.clone();
    listen(&target, "compositionend", move |e: CompositionEvent| {
        if !COMPOSING.with(|c| c.replace(false)) {
            return;
        }
        send(&st, Input::Preedit(InputText::new("")));
        if let Some(text) = e.data().filter(|t| !t.is_empty()) {
            for piece in fusuma::text_inputs(&text) {
                send(&st, piece);
            }
        }
    });
}

thread_local! {
    /// An input method is composing in a field's copy.
    static COMPOSING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn send(state: &Shared, input: Input) {
    state.borrow_mut().shell.input(input);
    schedule(state);
}

/// The pointer's position in the canvas, in device pixels.
fn at(state: &Shared, client_x: f64, client_y: f64) -> Point {
    let s = state.borrow();
    let r = s.canvas.get_bounding_client_rect();
    // By the canvas's real shown size, not by the pixel ratio: on a phone `100vh` is taller than the visible window (the
    // address bar), so the canvas is shown stretched and a fixed ratio lands the touch off the finger.
    let sx = if r.width() > 0.0 {
        f64::from(s.canvas.width()) / r.width()
    } else {
        s.dpr
    };
    let sy = if r.height() > 0.0 {
        f64::from(s.canvas.height()) / r.height()
    } else {
        s.dpr
    };
    Point::new(
        ((client_x - r.left()) * sx).round() as i32,
        ((client_y - r.top()) * sy).round() as i32,
    )
}

fn listen<E: JsCast + wasm_bindgen::convert::FromWasmAbi + 'static>(
    target: &web_sys::EventTarget,
    name: &str,
    f: impl FnMut(E) + 'static,
) {
    let cb = Closure::<dyn FnMut(E)>::new(f);
    let _ = target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
    // The page lives as long as the program.
    cb.forget();
}

/// Whether the app has something to scroll at `p` (device pixels): down a column (`x` false) or along a row, by `d` pixels. A
/// framed app lets the page have the wheel and the finger when it has not.
fn app_scrolls(state: &Shared, p: Point, x: bool, d: i32) -> bool {
    #[cfg(not(feature = "program"))]
    {
        state.borrow().shell.app.tree().wheel_moves(p, x, d)
    }
    #[cfg(feature = "program")]
    {
        let _ = (state, p, x, d);
        true
    }
}

/// A key as input, or `None` for what the app does not use. `wants_text`: a text field has the focus, so typing
/// arrives through the text area and the edit keys edit.
fn key_input(ev: &KeyboardEvent, wants_text: bool) -> Option<Input> {
    let (shift, ctrl) = (ev.shift_key(), ev.ctrl_key() || ev.meta_key());
    let key = ev.key();
    let edit = |e: Edit| wants_text.then_some(Input::Edit(e));
    match key.as_str() {
        "Tab" => Some(Input::Key(if shift { Key::Prev } else { Key::Next })),
        "Enter" => Some(Input::Key(Key::Activate)),
        "Escape" => Some(Input::Key(Key::Cancel)),
        "ArrowUp" => Some(Input::Key(Key::Up)),
        "ArrowDown" => Some(Input::Key(Key::Down)),
        "ArrowLeft" if wants_text && ctrl => edit(Edit::WordLeft(shift)),
        "ArrowRight" if wants_text && ctrl => edit(Edit::WordRight(shift)),
        "ArrowLeft" if wants_text => edit(Edit::Left(shift)),
        "ArrowRight" if wants_text => edit(Edit::Right(shift)),
        "ArrowLeft" => Some(Input::Key(Key::Left)),
        "ArrowRight" => Some(Input::Key(Key::Right)),
        "Backspace" => edit(Edit::Backspace),
        "Delete" => edit(Edit::Delete),
        "Home" => edit(Edit::Home(shift)),
        "End" => edit(Edit::End(shift)),
        k if ctrl && wants_text && k.eq_ignore_ascii_case("a") => edit(Edit::SelectAll),
        k if ctrl && wants_text && k.eq_ignore_ascii_case("z") => {
            edit(if shift { Edit::Redo } else { Edit::Undo })
        }
        k if ctrl && wants_text && k.eq_ignore_ascii_case("y") => edit(Edit::Redo),
        // Space is text: a field types it, anything else is pressed by it (the toolkit decides).
        " " if !wants_text => Some(Input::Text(InputText::new(" "))),
        _ => None,
    }
}

fn install(state: &Shared) {
    let canvas = state.borrow().canvas.clone();
    let target: &web_sys::EventTarget = canvas.as_ref();

    // Mouse.
    let st = state.clone();
    listen(target, "mousedown", move |e: MouseEvent| {
        if e.button() == 0 {
            let p = at(&st, f64::from(e.client_x()), f64::from(e.client_y()));
            st.borrow_mut().engaged = true;
            send(&st, Input::Pointer(Pointer::Down(p)));
            e.prevent_default();
            focus_quietly(&st.borrow().canvas);
        }
    });
    let st = state.clone();
    listen(target, "mousemove", move |e: MouseEvent| {
        let p = at(&st, f64::from(e.client_x()), f64::from(e.client_y()));
        send(&st, Input::Pointer(Pointer::Move(p)));
    });
    let st = state.clone();
    listen(target, "mouseup", move |e: MouseEvent| {
        if e.button() == 0 {
            let p = at(&st, f64::from(e.client_x()), f64::from(e.client_y()));
            send(&st, Input::Pointer(Pointer::Up(p)));
        }
    });
    let st = state.clone();
    listen(target, "mouseleave", move |_: MouseEvent| {
        send(&st, Input::Pointer(Pointer::Leave));
    });
    let st = state.clone();
    listen(target, "wheel", move |e: WheelEvent| {
        let p = at(&st, f64::from(e.client_x()), f64::from(e.client_y()));
        let unit = if e.delta_mode() == 1 { LINE_PX } else { 1.0 };
        let dpr = st.borrow().dpr;
        let turn = |d: f64| (d * unit * dpr).round().clamp(-100_000.0, 100_000.0) as i32;
        let (mut dx, mut dy) = (turn(e.delta_x()), turn(e.delta_y()));
        // Shift and the wheel turn a row (some browsers say so in `delta_x`, some leave it in `delta_y`).
        if e.shift_key() && dx == 0 {
            (dx, dy) = (dy, 0);
        }
        // A sideways swipe turns a row; the up and down wheel a column. A framed app that has nothing to scroll there leaves
        // the turn to the page (a pinch, with the control key, is the page's too).
        let sideways = dx.abs() > dy.abs();
        let (x, d) = if sideways { (true, dx) } else { (false, dy) };
        let framed = st.borrow().embed;
        if framed && (e.ctrl_key() || !app_scrolls(&st, p, x, d)) {
            return;
        }
        e.prevent_default();
        let turn = if sideways {
            Pointer::WheelX(p, dx)
        } else {
            Pointer::Wheel(p, dy)
        };
        send(&st, Input::Pointer(turn));
    });

    // Touch: the first finger is the pointer.
    for (name, kind) in [
        ("touchstart", 0),
        ("touchmove", 1),
        ("touchend", 2),
        ("touchcancel", 2),
    ] {
        let st = state.clone();
        listen(target, name, move |e: TouchEvent| {
            let touch = e.changed_touches().item(0).or_else(|| e.touches().item(0));
            let Some(t) = touch else { return };
            let p = at(&st, f64::from(t.client_x()), f64::from(t.client_y()));
            // A framed app takes a finger that lands where it can scroll (or where it already has the gesture) and leaves the
            // rest to the page, which then scrolls by itself.
            if kind == 0 && st.borrow().embed {
                let mine = app_scrolls(&st, p, false, 1) || app_scrolls(&st, p, false, -1);
                st.borrow_mut().engaged = true;
                st.borrow_mut().touching = mine;
            }
            if st.borrow().embed && !st.borrow().touching {
                return;
            }
            e.prevent_default();
            match kind {
                0 => send(&st, Input::Pointer(Pointer::Down(p))),
                1 => send(&st, Input::Pointer(Pointer::Move(p))),
                _ => {
                    send(&st, Input::Pointer(Pointer::Up(p)));
                    send(&st, Input::Pointer(Pointer::Leave));
                }
            }
        });
    }

    // Keys: on the page, whoever has the focus (the canvas or the text area).
    let st = state.clone();
    let doc: web_sys::EventTarget = document().into();
    listen(&doc, "keydown", move |e: KeyboardEvent| {
        if e.is_composing() {
            return;
        }
        // In the hidden copy the page itself moves between elements and presses buttons (Tab, Enter, Space); the rest is
        // the app's keys as ever.
        let in_copy = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| st.borrow().a11y.contains(Some(&el)));
        if in_copy {
            let key = e.key();
            let field = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|el| el.tag_name() == "INPUT");
            if key == "Tab" || (!field && (key == "Enter" || key == " ")) {
                return;
            }
        }
        // A framed app takes no keys until the visitor has pressed in it: they belong to the page.
        if !st.borrow().engaged {
            return;
        }
        let wants = st.borrow().shell.app.wants_text();
        if let Some(input) = key_input(&e, wants) {
            e.prevent_default();
            send(&st, input);
        }
    });

    // The text area: typing, composition and paste arrive here while a field has the focus.
    let area: web_sys::EventTarget = state.borrow().textarea.clone().into();
    let st = state.clone();
    listen(&area, "input", move |_: web_sys::Event| {
        if st.borrow().composing {
            return;
        }
        let text = st.borrow().textarea.value();
        if !text.is_empty() {
            st.borrow().textarea.set_value("");
            for piece in fusuma::text_inputs(&text) {
                send(&st, piece);
            }
        }
    });
    let st = state.clone();
    listen(&area, "compositionstart", move |_: CompositionEvent| {
        st.borrow_mut().composing = true;
    });
    let st = state.clone();
    listen(&area, "compositionupdate", move |e: CompositionEvent| {
        send(
            &st,
            Input::Preedit(InputText::new(&e.data().unwrap_or_default())),
        );
    });
    let st = state.clone();
    listen(&area, "compositionend", move |e: CompositionEvent| {
        st.borrow_mut().composing = false;
        send(&st, Input::Preedit(InputText::new("")));
        let text = e.data().unwrap_or_default();
        st.borrow().textarea.set_value("");
        if !text.is_empty() {
            send(&st, Input::Text(InputText::new(&text)));
        }
    });
    // Copy and cut take the field's selection.
    for (name, cut) in [("copy", false), ("cut", true)] {
        let st = state.clone();
        listen(&area, name, move |e: ClipboardEvent| {
            let selected = st.borrow().shell.app.selected_text().map(str::to_owned);
            if let (Some(text), Some(data)) = (selected, e.clipboard_data()) {
                let _ = data.set_data("text/plain", &text);
                e.prevent_default();
                if cut {
                    send(&st, Input::Edit(Edit::Backspace));
                }
            }
        });
    }

    // A new size or scale of the window.
    let st = state.clone();
    let win: web_sys::EventTarget = window().into();
    listen(&win, "resize", move |_: web_sys::Event| resize(&st));

    // The system's light or dark appearance, now and when it changes.
    if let Ok(Some(query)) = window().match_media("(prefers-color-scheme: dark)") {
        state
            .borrow_mut()
            .shell
            .input(Input::Appearance(query.matches()));
        let st = state.clone();
        let target: web_sys::EventTarget = query.into();
        listen(&target, "change", move |e: web_sys::MediaQueryListEvent| {
            st.borrow_mut().shell.input(Input::Appearance(e.matches()));
            schedule(&st);
        });
    }
}

/// The window changed: a new surface, and the app told.
fn resize(state: &Shared) {
    let (size, dpr, fonts) = {
        let s = state.borrow();
        let dpr = pixel_ratio();
        (wanted_size(dpr), dpr, s.fonts)
    };
    {
        let mut guard = state.borrow_mut();
        let s = &mut *guard;
        s.canvas.set_width(size.0);
        s.canvas.set_height(size.1);
        match &mut s.gfx {
            Gfx::Cpu(cpu) => {
                let Some(mut r) = vello_cpu::new(size.0, size.1) else {
                    return;
                };
                r.set_fonts(fonts);
                cpu.renderer = r;
            }
            Gfx::Gpu(gpu) => {
                configure(&gpu.surface, &gpu.device, size);
                let Ok(mut r) =
                    vello_gpu::from_device(gpu.device.clone(), gpu.queue.clone(), size.0, size.1)
                else {
                    return;
                };
                r.set_fonts(fonts);
                gpu.renderer = r;
            }
        }
        s.size = size;
        s.dpr = dpr;
        let _ = s.canvas.style().set_property("width", "100vw");
        let _ = s.canvas.style().set_property("height", &canvas_height());
    }
    send(
        state,
        Input::Resize {
            width: size.0,
            height: size.1,
            scale_percent: (dpr * 100.0).round() as u32,
        },
    );
    // Everything is drawn again on a fresh surface.
    state.borrow_mut().shell.app.invalidate();
}

/// Sets up the canvas surface for `size`: the format Vello renders in, so a frame is a copy.
fn configure(surface: &wgpu::Surface<'_>, device: &wgpu::Device, size: (u32, u32)) {
    surface.configure(
        device,
        &wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST,
            format: wgpu::TextureFormat::Rgba8Unorm,
            width: size.0,
            height: size.1,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::default(),
        },
    );
}

/// Vello on the browser's WebGPU, if the browser has it and can show Vello's format on the canvas.
async fn try_gpu(
    canvas: &HtmlCanvasElement,
    size: (u32, u32),
    fonts: fusuma::fonts::FontSet,
) -> Result<Gfx, String> {
    // No `navigator.gpu`: nothing to ask, and the canvas stays free for the 2D fallback.
    let has_gpu = js_sys::Reflect::get(&window().navigator(), &JsValue::from_str("gpu"))
        .map(|g| !g.is_undefined() && !g.is_null())
        .unwrap_or(false);
    if !has_gpu {
        return Err("this browser has no WebGPU".into());
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
        .map_err(|e| format!("no surface: {e}"))?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("no adapter: {e}"))?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("fusuma web"),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("no device: {e}"))?;
    if !surface
        .get_capabilities(&adapter)
        .formats
        .contains(&wgpu::TextureFormat::Rgba8Unorm)
    {
        return Err("the canvas cannot show Rgba8Unorm".into());
    }
    configure(&surface, &device, size);
    let mut renderer = vello_gpu::from_device(device.clone(), queue.clone(), size.0, size.1)
        .map_err(|e| e.to_string())?;
    renderer.set_fonts(fonts);
    Ok(Gfx::Gpu(Box::new(Gpu {
        renderer,
        surface,
        device,
        queue,
    })))
}

/// A new canvas in the place of `old`, with the same id: a canvas that has given a WebGPU context cannot give a 2D
/// one, so after a failed attempt the page gets a fresh one.
fn fresh_canvas(old: &HtmlCanvasElement) -> Result<HtmlCanvasElement, JsValue> {
    let new: HtmlCanvasElement = document().create_element("canvas")?.dyn_into()?;
    new.set_id("fusuma");
    new.set_attribute("tabindex", "0")?;
    if let Some(parent) = old.parent_node() {
        parent.replace_child(&new, old)?;
    }
    Ok(new)
}

/// Which renderer the address asks for: `?renderer=cpu` or `?renderer=gpu`, else whichever Vello works
/// (the GPU first).
fn wanted_renderer() -> Option<String> {
    asked("renderer")
}

/// What the address says for `key` (`?key=value`; a bare `?key` is the empty text).
fn asked(key: &str) -> Option<String> {
    let search = window().location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get(key)
}

/// Builds the page's app and starts the loop.
///
/// # Errors
/// A JavaScript error when the page has no canvas.
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async {
        if let Err(e) = run().await {
            web_sys::console::error_1(&e);
            if let Some(b) = document().body() {
                b.set_text_content(Some(&format!("{e:?}")));
            }
        }
    });
    Ok(())
}

async fn run() -> Result<(), JsValue> {
    let doc = document();
    let mut canvas: HtmlCanvasElement = doc
        .get_element_by_id("fusuma")
        .ok_or("no <canvas id=\"fusuma\"> on the page")?
        .dyn_into()?;
    let settings = Settings::from_toml(SETTINGS).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let fonts = fusuma::fonts::FontSet::choose(
        settings.fonts.preset.as_deref(),
        settings.fonts.sans.as_deref(),
        settings.fonts.mono.as_deref(),
    )
    .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let palette = fusuma::Palette::choose(
        settings.theme.palette.as_deref(),
        settings.theme.accent.as_deref(),
    )
    .map_err(|e| JsValue::from_str(&e.to_string()))?;

    let dpr = pixel_ratio();
    let size = wanted_size(dpr);
    canvas.set_width(size.0);
    canvas.set_height(size.1);
    let _ = canvas.style().set_property("width", "100vw");
    let _ = canvas.style().set_property("height", &canvas_height());

    let wanted = wanted_renderer();
    let mut gfx = None;
    if !matches!(wanted.as_deref(), Some("cpu")) {
        match try_gpu(&canvas, size, fonts).await {
            Ok(g) => gfx = Some(g),
            Err(why) => {
                web_sys::console::log_1(&JsValue::from_str(&format!("Vello on the CPU: {why}")));
                // The attempt may have taken the canvas for WebGPU.
                canvas = fresh_canvas(&canvas)?;
                canvas.set_width(size.0);
                canvas.set_height(size.1);
                let _ = canvas.style().set_property("width", "100vw");
                let _ = canvas.style().set_property("height", &canvas_height());
            }
        }
    }
    let gfx = match gfx {
        Some(g) => g,
        None => {
            let ctx: CanvasRenderingContext2d = canvas
                .get_context("2d")?
                .ok_or("the canvas has no 2d context")?
                .dyn_into()?;
            let mut renderer = vello_cpu::new(size.0, size.1).ok_or("cannot make a surface")?;
            renderer.set_fonts(fonts);
            Gfx::Cpu(Box::new(Cpu { renderer, ctx }))
        }
    };
    let which = match &gfx {
        Gfx::Cpu(_) => "cpu",
        Gfx::Gpu(_) => "gpu",
    };
    let _ = canvas.set_attribute("data-renderer", which);
    web_sys::console::log_1(&JsValue::from_str(&format!(
        "renderer: Vello on the {which} (simd128 {})",
        if cfg!(target_feature = "simd128") {
            "on"
        } else {
            "off"
        }
    )));

    // The hidden text area: invisible, one pixel wide, and kept where the caret is.
    let textarea: HtmlTextAreaElement = doc.create_element("textarea")?.dyn_into()?;
    textarea.set_id("fusuma-input");
    textarea.set_attribute("aria-hidden", "true")?;
    textarea.set_attribute("autocapitalize", "off")?;
    textarea.set_attribute("autocomplete", "off")?;
    textarea.set_attribute("spellcheck", "false")?;
    let style = textarea.style();
    for (k, v) in [
        ("position", "fixed"),
        ("left", "0"),
        ("top", "0"),
        ("width", "1px"),
        ("height", "16px"),
        ("opacity", "0"),
        ("padding", "0"),
        ("border", "0"),
        ("resize", "none"),
        ("overflow", "hidden"),
        ("pointer-events", "none"),
        ("font-size", "16px"),
    ] {
        style.set_property(k, v)?;
    }
    doc.body().ok_or("no body")?.append_child(&textarea)?;

    // The hidden copy of the widgets for a screen reader: invisible, over the canvas, in the canvas's pixels (the page scales
    // it), and a live region for messages.
    let a11y = doc.create_element("div")?;
    a11y.set_id("fusuma-a11y");
    a11y.set_attribute("role", "region")?;
    a11y.set_attribute("aria-label", "Fusuma")?;
    let live = doc.create_element("div")?;
    live.set_id("fusuma-live");
    live.set_attribute("role", "status")?;
    live.set_attribute("aria-live", "polite")?;
    live.set_attribute("aria-atomic", "true")?;
    let css = doc.create_element("style")?;
    css.set_text_content(Some(
        "#fusuma-a11y{position:fixed;left:0;top:0;transform-origin:0 0;opacity:0;overflow:hidden;pointer-events:none}\
         #fusuma-a11y *{position:fixed;margin:0;padding:0;border:0;box-sizing:border-box;overflow:hidden;font:inherit;\
         background:transparent;pointer-events:none}\
         #fusuma-live{position:fixed;left:0;top:0;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}",
    ));
    let body = doc.body().ok_or("no body")?;
    body.append_child(&css)?;
    body.append_child(&a11y)?;
    body.append_child(&live)?;

    #[cfg(not(feature = "program"))]
    let app = Showcase::new(size.0, size.1);
    #[cfg(feature = "program")]
    let app = Demo::new(size.0, size.1);
    // The address can ask for a look, so a screenshot test takes the same picture every time: `?page=Navigation&dark=0
    // &palette=ember&still=1&menu=1`.
    let query = window()
        .location()
        .search()
        .ok()
        .and_then(|q| web_sys::UrlSearchParams::new_with_str(&q).ok());
    let param = |k: &str| query.as_ref().and_then(|q| q.get(k));
    let mut shell = Shell::new(app);
    shell.input(Input::Palette(palette));
    #[cfg(not(feature = "program"))]
    shell.app.set_start(
        param("page").as_deref(),
        param("dark").map(|v| v != "0"),
        param("palette").as_deref(),
        param("still").is_some(),
        param("menu").is_some(),
    );
    // `embed=1`: only the page, for a web page that frames one part of the gallery.
    let embed = param("embed").is_some_and(|v| v != "0");
    // The last visit's mode, unless the address asks for a look (a screenshot) or this is a frame.
    #[cfg(not(feature = "program"))]
    let kept = (!embed && param("dark").is_none())
        .then(kept_mode)
        .flatten();
    #[cfg(not(feature = "program"))]
    if let Some(mode) = kept {
        shell.app.set_start_mode(mode);
    }
    #[cfg(not(feature = "program"))]
    if embed {
        shell.app.set_embed(true);
    }
    #[cfg(feature = "program")]
    let _ = param;

    // A page knows its pixel ratio and, from the browser, whether there is a touch screen; it cannot know the glass's size in
    // millimetres (CSS says so itself, 96 to the inch, whatever the screen), so a phone is told from a watch by its width.
    let touch = window().navigator().max_touch_points() > 0;
    let inputs = fusuma::Inputs::POINTER.with(fusuma::Inputs::KEYS);
    // The web page is never a watch, however narrow its window or frame: a phone has the phone layout and a window the
    // responsive rules by width. (Left alone, a frame under 480 px would be taken for a watch and lose the embed layout.)
    let form = if touch {
        fusuma::FormFactor::Phone
    } else {
        fusuma::FormFactor::Desktop
    };
    shell.input(Input::Screen(
        fusuma::Screen::new(0, 0)
            .with_form_factor(form)
            .with_inputs(if touch {
                inputs.with(fusuma::Inputs::TOUCH)
            } else {
                inputs
            }),
    ));
    shell.input(Input::Resize {
        width: size.0,
        height: size.1,
        scale_percent: (dpr * 100.0).round() as u32,
    });
    if embed && let Some(root) = document().document_element() {
        // The page around this one scrolls over a frame: the canvas lets the finger and the wheel through.
        let _ = root.class_list().add_1("embed");
    }
    let state: Shared = Rc::new(RefCell::new(State {
        shell,
        gfx,
        canvas,
        textarea,
        fonts,
        dpr,
        size,
        composing: false,
        scheduled: false,
        typing: false,
        drawn: asked("stats").map(|_| (0, 0.0)),
        a11y,
        live,
        page: fusuma_access::web::Page::default(),
        embed,
        engaged: !embed,
        touching: false,
        kept_mode: kept.map_or("", fusuma_gallery::Mode::key),
    }));
    PAGE.with(|page| *page.borrow_mut() = Some(state.clone()));
    state
        .borrow_mut()
        .shell
        .app
        .waker(std::task::Waker::from(std::sync::Arc::new(PageWaker)));
    install(&state);
    install_a11y(&state);
    schedule(&state);
    // A framed app does not take the focus at start: the page around it keeps its keys until a press inside.
    if !embed {
        focus_quietly(&state.borrow().canvas);
    }
    Ok(())
}
