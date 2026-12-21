use crate::calc;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use fusuma::platform::Settings;
use fusuma::render::Point;
use fusuma::sumie::{self, Rgba};
use fusuma::{App, Edit, Input, InputText, Key, Pointer, Shell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{
    CanvasRenderingContext2d, ClipboardEvent, CompositionEvent, Document, HtmlCanvasElement,
    HtmlTextAreaElement, ImageData, KeyboardEvent, MouseEvent, TouchEvent, WheelEvent, Window,
};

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
    /// sumie on the CPU, copied to a 2D canvas a rectangle at a time.
    Soft {
        renderer: Box<Rgba>,
        ctx: CanvasRenderingContext2d,
    },
    /// sumie's GPU engine on WebGPU, the picture copied into the canvas on the GPU.
    #[cfg(feature = "gpu")]
    Gpu {
        renderer: Box<fusuma::sumie::gpu::Gpu>,
        shown: crate::gpu::Shown,
    },
}

struct State<A: App + 'static> {
    shell: Shell<A>,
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
    scheduled: Rc<Cell<bool>>,
    /// Changes when a GPU canvas is replaced; retired listeners ignore later events.
    canvas_generation: Rc<Cell<u32>>,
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
    /// What the app wants to do after each frame ([`Config::on_frame`]).
    on_frame: Option<Hook<A>>,
}

/// What an app wants done after a frame.
type Hook<A> = Box<dyn FnMut(&mut A)>;
type Start<A> = Box<dyn FnOnce(&mut A, &Page)>;

type Shared<A> = Rc<RefCell<State<A>>>;

fn window() -> Window {
    web_sys::window().expect("a window")
}

fn document() -> Document {
    window().document().expect("a document")
}

fn now_ms() -> f64 {
    window().performance().map_or(0.0, |p| p.now())
}

/// The height of the bar the page has over the canvas ([`Config::bar`]; 0 without one or in a frame).
fn bar_height() -> f64 {
    let Some(id) = BAR.with(std::cell::Cell::get) else {
        return 0.0;
    };
    document()
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
        .map_or(0.0, |e| f64::from(e.offset_height()))
}

/// The pixel ratio the canvas is drawn at: the screen's, or less when the address says `?dpr=0.7` (a small copy of the page,
/// shown scaled down by the page around it, needs no more pixels than it shows; fewer pixels are cheaper to draw and keep).
fn pixel_ratio() -> f64 {
    calc::pixel_ratio(window().device_pixel_ratio(), asked("dpr").as_deref())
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
    calc::canvas_size(
        css(w.inner_width()),
        css(w.inner_height()),
        bar_height(),
        dpr,
    )
}

thread_local! {
    /// What the app's waker calls: a waker may cross threads, and what it wakes here may not.
    static PAGE: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    /// This host deliberately owns the page for the lifetime of the WebAssembly instance.
    static STARTED: Cell<bool> = const { Cell::new(false) };
    /// The id of the element at the top of the page whose height the canvas leaves free (a bar with a way back), if any.
    static BAR: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// The app's way to ask for a frame when what it waits for arrives (an answer from the server): see `App::waker`.
struct PageWaker;

impl std::task::Wake for PageWaker {
    fn wake(self: std::sync::Arc<Self>) {
        PAGE.with(|page| {
            // Called from inside a frame or an input, the page is in use, and a frame follows that anyway.
            if let Ok(page) = page.try_borrow()
                && let Some(wake) = page.as_ref()
            {
                wake();
            }
        });
    }
}

/// Asks the page for a frame, once.
fn schedule<A: App + 'static>(state: &Shared<A>) {
    let pending = state.borrow().scheduled.clone();
    let result = crate::lifecycle::request(&pending, || {
        let cancelled = Rc::new(Cell::new(false));
        let on_cancel = cancelled.clone();
        let st = state.clone();
        crate::lifecycle::register_once(
            || {
                Closure::once_into_js(move |_t: f64| {
                    if !on_cancel.get() {
                        frame(&st);
                    }
                })
            },
            |cb| {
                window()
                    .request_animation_frame(cb.unchecked_ref())
                    .map(|_| ())
            },
            |cb| {
                // once_into_js frees its FnOnce only when invoked. Release it without drawing when registration fails.
                cancelled.set(true);
                let _ = cb
                    .unchecked_ref::<js_sys::Function>()
                    .call1(&JsValue::UNDEFINED, &JsValue::from_f64(0.0));
            },
        )
    });
    if let Err(error) = result {
        web_sys::console::error_1(&error);
    }
}

fn frame<A: App + 'static>(state: &Shared<A>) {
    #[cfg(feature = "gpu")]
    if let Err(error) = recover_gpu(state) {
        web_sys::console::error_1(&error);
        state.borrow().scheduled.set(false);
        return;
    }
    let again = {
        let mut guard = state.borrow_mut();
        let s = &mut *guard;
        // An embedded frame keeps nothing: the page around it chooses the look.
        if !s.embed
            && let Some(hook) = s.on_frame.as_mut()
        {
            hook(&mut s.shell.app);
        }
        s.scheduled.set(false);
        let (w, h) = s.size;
        let now = now_ms().floor() as u64;
        // sumie keeps its picture; only the part this frame redrew is copied to the canvas.
        match &mut s.gfx {
            Gfx::Soft { renderer, ctx } => {
                if let Ok(Some(r)) = s.shell.frame(now, &mut **renderer) {
                    let region = r.intersect(&fusuma::render::Rect::new(0, 0, w, h));
                    if region.w > 0 && region.h > 0 {
                        show(ctx, renderer.framebuffer().pixels(), w, region);
                    }
                }
            }
            // The picture is kept on the GPU: what changed is already in it, and the whole is copied there.
            #[cfg(feature = "gpu")]
            Gfx::Gpu { renderer, shown } => {
                if let Ok(Some(_)) = s.shell.frame(now, &mut **renderer) {
                    shown.present(renderer);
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
            let result = crate::deadline::register(
                move || schedule(&st),
                |cb| {
                    window()
                        .set_timeout_with_callback_and_timeout_and_arguments_0(
                            cb,
                            i32::try_from(ms).unwrap_or(i32::MAX),
                        )
                        .map(|_| ())
                },
            );
            if let Err(error) = result {
                web_sys::console::error_1(&error);
            }
        }
        (false, _) => {}
    }
}

/// Copies `region` of the picture `argb` (premultiplied `0xAARRGGBB`, `width` pixels a row) onto the canvas, which takes
/// straight RGBA.
fn show(ctx: &CanvasRenderingContext2d, argb: &[u32], width: u32, region: fusuma::render::Rect) {
    let (x, y) = (region.x.max(0) as usize, region.y.max(0) as usize);
    let (w, h) = (region.w as usize, region.h as usize);
    let stride = width as usize;
    let mut out = Vec::with_capacity(w * h * 4);
    for row in y..y + h {
        let start = row * stride + x;
        let Some(px) = argb.get(start..start + w) else {
            return;
        };
        for &p in px {
            let a = p >> 24;
            let straight = |c: u32| {
                if a == 0 || a == 255 {
                    c as u8
                } else {
                    ((c * 255 + a / 2) / a).min(255) as u8
                }
            };
            out.extend([
                straight((p >> 16) & 255),
                straight((p >> 8) & 255),
                straight(p & 255),
                a as u8,
            ]);
        }
    }
    if let Ok(img) = ImageData::new_with_u8_clamped_array_and_sh(Clamped(&out), w as u32, h as u32)
    {
        let _ = ctx.put_image_data(&img, x as f64, y as f64);
    }
}

/// The hidden text area follows the focused text field: it has the focus while one has, and sits at its caret so an
/// input method's candidate window and a phone's keyboard appear there.
fn sync_text_area<A: App + 'static>(s: &mut State<A>) {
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
        // The canvas can hand text input to the textarea; the semantic copy and
        // other page controls keep their own focus.
        let canvas_focused = active.as_ref() == Some(s.canvas.as_ref());
        if crate::lifecycle::take_text_focus(wants, canvas_focused) {
            focus_quietly(&s.textarea);
        }
    } else if s.typing {
        let active = document().active_element();
        let textarea_focused = active.as_ref() == Some(s.textarea.as_ref());
        let _ = s.textarea.blur();
        if crate::lifecycle::return_canvas_focus(s.typing, wants, textarea_focused) {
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
fn sync_a11y<A: App + 'static>(s: &mut State<A>) {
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
fn assist<A: App + 'static>(state: &Shared<A>, request: fusuma::Assist<'_>) {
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
fn install_a11y<A: App + 'static>(state: &Shared<A>) {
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
        // A treeitem owns its navigation keys; dispatch straight to that row, never through
        // the document/canvas shortcut path. This also establishes native focus and reveal.
        if let Some((id, el)) = widget_at(e.target())
            && el.get_attribute("role").as_deref() == Some("treeitem")
        {
            // A chord belongs to the page/application, not to the tree's bare-key path.
            // Return before generic Enter/Space activation too; do not prevent or stop it.
            if e.is_composing() || e.shift_key() || e.ctrl_key() || e.alt_key() || e.meta_key() {
                return;
            }
            let key = match key.as_str() {
                "ArrowUp" => Some(Key::Up),
                "ArrowDown" => Some(Key::Down),
                "ArrowLeft" => Some(Key::Left),
                "ArrowRight" => Some(Key::Right),
                "Home" => Some(Key::Home),
                "End" => Some(Key::End),
                "Enter" | " " => Some(Key::Activate),
                _ => None,
            };
            if let Some(key) = key {
                e.prevent_default();
                e.stop_propagation();
                assist(&st, fusuma::Assist::TreeKey(id, key));
                return;
            }
        }
        if let Some((id, el)) = widget_at(e.target())
            && el.get_attribute("role").as_deref() == Some("tab")
            && el
                .parent_element()
                .and_then(|p| p.get_attribute("data-tab-group"))
                .as_deref()
                == Some("true")
        {
            if e.is_composing() || e.shift_key() || e.ctrl_key() || e.alt_key() || e.meta_key() {
                return;
            }
            let key = match key.as_str() {
                "ArrowLeft" => Some(Key::Left),
                "ArrowRight" => Some(Key::Right),
                "Home" => Some(Key::Home),
                "End" => Some(Key::End),
                _ => None,
            };
            if let Some(key) = key {
                e.prevent_default();
                e.stop_propagation();
                assist(&st, fusuma::Assist::TabKey(id, key));
                return;
            }
        }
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

fn send<A: App + 'static>(state: &Shared<A>, input: Input) {
    state.borrow_mut().shell.input(input);
    schedule(state);
}

/// The pointer's position in the canvas, in device pixels.
fn at<A: App + 'static>(state: &Shared<A>, client_x: f64, client_y: f64) -> Point {
    let s = state.borrow();
    let r = s.canvas.get_bounding_client_rect();
    // By the canvas's real shown size, not by the pixel ratio: on a phone `100vh` is taller than the visible window (the
    // address bar), so the canvas is shown stretched and a fixed ratio lands the touch off the finger.
    let sx = calc::touch_scale(s.canvas.width(), r.width(), s.dpr);
    let sy = calc::touch_scale(s.canvas.height(), r.height(), s.dpr);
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

/// Canvas listeners from before a GPU fallback must not dispatch into the replacement canvas.
fn listen_canvas<E: JsCast + wasm_bindgen::convert::FromWasmAbi + 'static>(
    target: &web_sys::EventTarget,
    generation: &Rc<Cell<u32>>,
    name: &str,
    mut f: impl FnMut(E) + 'static,
) {
    let installed = generation.get();
    let current = generation.clone();
    listen(target, name, move |event| {
        if crate::lifecycle::live_canvas(installed, current.get()) {
            f(event);
        }
    });
}

/// Whether the app has something to scroll at `p` (device pixels): down a column (`x` false) or along a row, by `d` pixels. A
/// framed app lets the page have the wheel and the finger when it has not.
fn app_scrolls<A: App + 'static>(state: &Shared<A>, p: Point, x: bool, d: i32) -> bool {
    state.borrow().shell.app.scrolls_at(p, x, d)
}

// Only the keys owned by a hierarchy are guarded; other widgets and Shift+Tab
// keep their existing behavior. The caller checks whether a tree item has focus.
fn modified_hierarchy_key(ev: &KeyboardEvent) -> bool {
    (ev.shift_key() || ev.ctrl_key() || ev.alt_key() || ev.meta_key())
        && matches!(
            ev.key().as_str(),
            "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Home" | "End" | "Enter" | " "
        )
}

fn modified_tab_key(ev: &KeyboardEvent) -> bool {
    (ev.shift_key() || ev.ctrl_key() || ev.alt_key() || ev.meta_key())
        && matches!(
            ev.key().as_str(),
            "ArrowLeft" | "ArrowRight" | "Home" | "End"
        )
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
        "Home" if wants_text => edit(Edit::Home(shift)),
        "End" if wants_text => edit(Edit::End(shift)),
        "Home" => Some(Input::Key(Key::Home)),
        "End" => Some(Input::Key(Key::End)),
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

fn install_canvas<A: App + 'static>(state: &Shared<A>) {
    let canvas = state.borrow().canvas.clone();
    let generation = state.borrow().canvas_generation.clone();
    let target: &web_sys::EventTarget = canvas.as_ref();

    // Mouse.
    let st = state.clone();
    listen_canvas(target, &generation, "mousedown", move |e: MouseEvent| {
        if e.button() == 0 {
            let p = at(&st, f64::from(e.client_x()), f64::from(e.client_y()));
            st.borrow_mut().engaged = true;
            send(&st, Input::Pointer(Pointer::Down(p)));
            e.prevent_default();
            focus_quietly(&st.borrow().canvas);
        }
    });
    let st = state.clone();
    listen_canvas(target, &generation, "mousemove", move |e: MouseEvent| {
        let p = at(&st, f64::from(e.client_x()), f64::from(e.client_y()));
        send(&st, Input::Pointer(Pointer::Move(p)));
    });
    let st = state.clone();
    listen_canvas(target, &generation, "mouseup", move |e: MouseEvent| {
        if e.button() == 0 {
            let p = at(&st, f64::from(e.client_x()), f64::from(e.client_y()));
            send(&st, Input::Pointer(Pointer::Up(p)));
        }
    });
    let st = state.clone();
    listen_canvas(target, &generation, "mouseleave", move |_: MouseEvent| {
        send(&st, Input::Pointer(Pointer::Leave));
    });
    let st = state.clone();
    listen_canvas(target, &generation, "wheel", move |e: WheelEvent| {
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
        listen_canvas(target, &generation, name, move |e: TouchEvent| {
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
}

fn install<A: App + 'static>(state: &Shared<A>) {
    install_canvas(state);
    // Keys: on the page, whoever has the focus (the canvas or the text area).
    let st = state.clone();
    let doc: web_sys::EventTarget = document().into();
    listen(&doc, "keydown", move |e: KeyboardEvent| {
        if e.is_composing() {
            return;
        }
        // In the hidden copy the page itself moves between elements and presses buttons (Tab, Enter, Space); the rest is
        // the app's keys as ever.
        let target = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let (in_copy, on_canvas, on_textarea) = {
            let s = st.borrow();
            (
                target.as_ref().is_some_and(|el| s.a11y.contains(Some(el))),
                target.as_ref() == Some(s.canvas.as_ref()),
                target.as_ref() == Some(s.textarea.as_ref()),
            )
        };
        if !crate::lifecycle::owns_keyboard(on_canvas, on_textarea, in_copy) {
            return;
        }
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
        if !wants && modified_hierarchy_key(&e) {
            let mut focused_tree_item = false;
            st.borrow().shell.app.semantics(&mut |s| {
                focused_tree_item |= s.focused && s.role == fusuma::Role::TreeItem;
            });
            if focused_tree_item {
                return;
            }
        }
        if !wants && modified_tab_key(&e) && fusuma::focused_tab_group(&st.borrow().shell.app) {
            return;
        }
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

/// A WebGPU canvas cannot give a 2D context. Replace it with a clone and rebind its pointer handlers on loss.
#[cfg(feature = "gpu")]
fn recover_gpu<A: App + 'static>(state: &Shared<A>) -> Result<(), JsValue> {
    let (old, size, fonts, failed) = {
        let s = state.borrow();
        let failed = match &s.gfx {
            Gfx::Gpu { renderer, .. } => renderer.status().err(),
            Gfx::Soft { .. } => None,
        };
        (s.canvas.clone(), s.size, s.fonts, failed)
    };
    let Some(error) = failed else { return Ok(()) };
    web_sys::console::warn_1(&JsValue::from_str(&format!("{error}: drawing on the CPU")));
    let focused = document()
        .active_element()
        .is_some_and(|element| element.is_same_node(Some(&old)));
    let canvas: HtmlCanvasElement = old.clone_node_with_deep(false)?.dyn_into()?;
    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")?
        .ok_or("the replacement canvas has no 2d context")?
        .dyn_into()?;
    let mut renderer = sumie::new(size.0, size.1).ok_or("cannot make a CPU surface")?;
    renderer.set_fonts(fonts);
    old.parent_node()
        .ok_or("the canvas has no parent")?
        .replace_child(&canvas, &old)?;
    {
        let mut s = state.borrow_mut();
        s.canvas_generation
            .set(s.canvas_generation.get().wrapping_add(1));
        s.canvas = canvas;
        let _ = s.canvas.set_attribute("data-renderer", "sumie");
        s.gfx = Gfx::Soft {
            renderer: Box::new(renderer),
            ctx,
        };
        s.shell.app.redraw_all();
    }
    install_canvas(state);
    if focused {
        focus_quietly(&state.borrow().canvas);
    }
    Ok(())
}

/// The window changed: a new surface, and the app told.
fn resize<A: App + 'static>(state: &Shared<A>) {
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
            Gfx::Soft { renderer, .. } => {
                let Some(mut r) = sumie::new(size.0, size.1) else {
                    return;
                };
                r.set_fonts(fonts);
                **renderer = r;
            }
            #[cfg(feature = "gpu")]
            Gfx::Gpu { renderer, shown } => match shown.resize(renderer, size.0, size.1) {
                Ok(()) => {}
                Err(e) => {
                    web_sys::console::warn_1(&JsValue::from_str(&e));
                    return;
                }
            },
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
    state.borrow_mut().shell.app.redraw_all();
}

/// What draws on `canvas` of `size`: sumie's GPU engine on WebGPU when it is built in, the browser has it and the address
/// does not ask for the CPU (`?renderer=cpu`); else sumie on the CPU. With its name.
async fn gfx(
    canvas: &HtmlCanvasElement,
    size: (u32, u32),
    fonts: fusuma::fonts::FontSet,
) -> Result<(Gfx, &'static str), JsValue> {
    #[cfg(feature = "gpu")]
    if asked("renderer").as_deref() != Some("cpu") {
        match crate::gpu::Shown::open(canvas, size.0, size.1).await {
            Ok((shown, mut renderer)) => {
                renderer.set_fonts(fonts);
                let renderer = Box::new(renderer);
                return Ok((Gfx::Gpu { renderer, shown }, "sumie-gpu"));
            }
            Err(e) => web_sys::console::log_1(&JsValue::from_str(&format!("{e}: on the CPU"))),
        }
    }
    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")?
        .ok_or("the canvas has no 2d context")?
        .dyn_into()?;
    let mut renderer = sumie::new(size.0, size.1).ok_or("cannot make a surface")?;
    renderer.set_fonts(fonts);
    let renderer = Box::new(renderer);
    Ok((Gfx::Soft { renderer, ctx }, "sumie"))
}

/// What the address says for `key` (`?key=value`; a bare `?key` is the empty text).
fn asked(key: &str) -> Option<String> {
    let search = window().location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get(key)
}

/// What the host needs to know besides the app.
pub struct Config<A> {
    settings: &'static str,
    canvas: &'static str,
    bar: Option<&'static str>,
    on_frame: Option<Hook<A>>,
    on_start: Option<Start<A>>,
}

impl<A> core::fmt::Debug for Config<A> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Config")
            .field("canvas", &self.canvas)
            .field("bar", &self.bar)
            .finish_non_exhaustive()
    }
}

impl<A: App + 'static> Config<A> {
    /// A host with the app's settings (the text of its `fusuma.toml`: fonts, palette, accent) and the canvas `fusuma`.
    #[must_use]
    pub fn new(settings: &'static str) -> Self {
        Self {
            settings,
            canvas: "fusuma",
            bar: None,
            on_frame: None,
            on_start: None,
        }
    }

    /// The id of the `<canvas>` on the page (default `fusuma`).
    #[must_use]
    pub const fn canvas(mut self, id: &'static str) -> Self {
        self.canvas = id;
        self
    }

    /// The id of an element over the canvas (a bar), whose height the canvas leaves free.
    #[must_use]
    pub const fn bar(mut self, id: &'static str) -> Self {
        self.bar = Some(id);
        self
    }

    /// Runs `hook` after every frame, but not in an embedded frame: for what the app keeps between visits ([`local_set`]).
    #[must_use]
    pub fn on_frame(mut self, hook: impl FnMut(&mut A) + 'static) -> Self {
        self.on_frame = Some(Box::new(hook));
        self
    }

    /// Runs `hook` once, when the page is ready: after the host has given the app the palette of its settings, the screen
    /// and the size, so what the hook chooses (a palette or a page from the address) is not overwritten by the host.
    #[must_use]
    pub fn on_start(mut self, hook: impl FnOnce(&mut A, &Page) + 'static) -> Self {
        self.on_start = Some(Box::new(hook));
        self
    }
}

/// What the page tells the app as it is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// The canvas's width in device pixels.
    pub width: u32,
    /// The canvas's height in device pixels.
    pub height: u32,
    /// Shown in a frame of another page (`?embed=1`).
    pub embed: bool,
}

impl Page {
    /// What the address says for `key` (`?key=value`; a bare `?key` is the empty text).
    #[must_use]
    pub fn param(key: &str) -> Option<String> {
        asked(key)
    }
}

/// The text kept under `key` in the browser's `localStorage`, if any (storage can be shut off, so every step may fail).
#[must_use]
pub fn local_get(key: &str) -> Option<String> {
    window().local_storage().ok()??.get_item(key).ok()?
}

/// Keeps `value` under `key` in `localStorage`, when the browser lets it.
pub fn local_set(key: &str, value: &str) {
    if let Ok(Some(store)) = window().local_storage() {
        let _ = store.set_item(key, value);
    }
}

/// Builds the app with `build` and runs it on the page's canvas; the loop goes on after this returns.
///
/// `build` sees the size of the canvas and whether the page is a frame; it can read the address with [`Page::param`].
/// The host is a page-lifetime singleton: the first call permanently reserves the page, including while starting or if
/// asynchronous startup fails. There is no unmount; reload the page to start again.
///
/// # Errors
/// A duplicate call returns an error synchronously, before side effects. Other startup errors are reported asynchronously
/// in the console and page because renderer initialization can await WebGPU.
pub fn start<A: App + 'static>(
    config: Config<A>,
    build: impl FnOnce(&Page) -> A + 'static,
) -> Result<(), JsValue> {
    // A non-configurable window marker also rejects another wasm instance on the same page.
    let win = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let marker = JsValue::from_str("__fusuma_web_host_started__");
    let claimed = STARTED.with(|local| {
        crate::lifecycle::claim_shared(
            local,
            || js_sys::Reflect::has(win.as_ref(), &marker),
            || {
                let descriptor = js_sys::Object::new();
                js_sys::Reflect::set(&descriptor, &JsValue::from_str("value"), &JsValue::TRUE)?;
                if js_sys::Reflect::define_property::<JsValue>(
                    win.unchecked_ref(),
                    &marker,
                    &descriptor,
                )? {
                    Ok(())
                } else {
                    Err(JsValue::from_str("cannot reserve the Fusuma web host"))
                }
            },
        )
    })?;
    if !claimed {
        return Err(JsValue::from_str(
            "the Fusuma web host already owns this page",
        ));
    }
    console_error_panic_hook::set_once();
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(e) = run(config, build).await {
            web_sys::console::error_1(&e);
            if let Some(b) = document().body() {
                b.set_text_content(Some(&format!("{e:?}")));
            }
        }
    });
    Ok(())
}

async fn run<A: App + 'static>(
    mut config: Config<A>,
    build: impl FnOnce(&Page) -> A,
) -> Result<(), JsValue> {
    BAR.with(|b| b.set(config.bar));
    let doc = document();
    let canvas: HtmlCanvasElement = doc
        .get_element_by_id(config.canvas)
        .ok_or_else(|| {
            JsValue::from_str(&format!("no <canvas id=\"{}\"> on the page", config.canvas))
        })?
        .dyn_into()?;
    let settings =
        Settings::from_toml(config.settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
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

    let (gfx, which) = gfx(&canvas, size, fonts).await?;
    let _ = canvas.set_attribute("data-renderer", which);
    web_sys::console::log_1(&JsValue::from_str(&format!(
        "renderer: {which} (simd128 {})",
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

    let embed = asked("embed").is_some_and(|v| v != "0");
    let page = Page {
        width: size.0,
        height: size.1,
        embed,
    };
    let app = build(&page);
    let mut shell = Shell::new(app);
    shell.input(Input::Palette(palette));
    let density = match settings.theme.density.as_deref() {
        Some("comfortable") => fusuma::Density::Comfortable,
        _ => fusuma::Density::Compact,
    };
    shell.app.density(density);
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
    if let Some(start) = config.on_start.take() {
        start(&mut shell.app, &page);
    }
    if embed && let Some(root) = document().document_element() {
        // The page around this one scrolls over a frame: the canvas lets the finger and the wheel through.
        let _ = root.class_list().add_1("embed");
    }
    let state: Shared<A> = Rc::new(RefCell::new(State {
        shell,
        gfx,
        canvas,
        textarea,
        fonts,
        dpr,
        size,
        composing: false,
        scheduled: Rc::new(Cell::new(false)),
        canvas_generation: Rc::new(Cell::new(0)),
        typing: false,
        drawn: asked("stats").map(|_| (0, 0.0)),
        a11y,
        live,
        page: fusuma_access::web::Page::default(),
        embed,
        engaged: !embed,
        touching: false,
        on_frame: config.on_frame,
    }));
    let waking = state.clone();
    PAGE.with(|page| {
        *page.borrow_mut() = Some(Rc::new(move || {
            // The page may be in use (a frame or an input is running): a frame follows that anyway.
            if waking.try_borrow_mut().is_ok() {
                schedule(&waking);
            }
        }));
    });
    state
        .borrow_mut()
        .shell
        .app
        .waker(std::task::Waker::from(std::sync::Arc::new(PageWaker)));
    #[cfg(feature = "gpu")]
    if let Gfx::Gpu { renderer, .. } = &state.borrow().gfx {
        renderer.set_error_waker(std::task::Waker::from(std::sync::Arc::new(PageWaker)));
    }
    install(&state);
    install_a11y(&state);
    schedule(&state);
    // A framed app does not take the focus at start: the page around it keeps its keys until a press inside.
    if !embed {
        focus_quietly(&state.borrow().canvas);
    }
    Ok(())
}
