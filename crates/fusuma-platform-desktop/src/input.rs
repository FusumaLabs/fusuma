//! Window-system input as Fusuma input: what winit says, in the terms of `fusuma::Pointer` and `fusuma::Key`.
//! Pure functions, so they are tested without a window.

use fusuma::render::Point;
use fusuma::{App, Edit, Input, Key, Modifiers, Pointer, Shell, ShortcutEvent, ShortcutKey};
use winit::dpi::PhysicalPosition;
use winit::event::{MouseScrollDelta, TouchPhase};
use winit::keyboard::{Key as WKey, NamedKey};

/// Pixels a wheel line scrolls. A guess at a comfortable step (about two lines of body text); a platform with
/// a better number can change it.
pub const WHEEL_LINE_PX: i32 = 40;

/// What the system covers, in the app's pixels, from the content rectangle the system gives the window (`left`, `top`, `right`,
/// `bottom` in window pixels) and the window's size: what lies between the window's edge and the rectangle, a whole `zoom`
/// times fewer pixels. A rectangle that reaches past the window, or an edge the wrong way round, covers nothing.
#[must_use]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn system_insets(content: [i32; 4], window: (u32, u32), zoom: u32) -> fusuma::Insets {
    let zoom = i64::from(zoom.max(1));
    let edge = |px: i64| u32::try_from(px / zoom).unwrap_or(0);
    let [left, top, right, bottom] = content.map(i64::from);
    fusuma::Insets {
        top: edge(top),
        left: edge(left),
        right: edge(i64::from(window.0) - right),
        bottom: edge(i64::from(window.1) - bottom),
    }
}

/// Calculate a changed content rectangle in app coordinates, without waking an
/// unchanged screen. NativeActivity can change this rectangle without resizing
/// the window (for example, when a soft keyboard appears).
#[must_use]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn changed_system_insets(
    previous: fusuma::Insets,
    content: [i32; 4],
    window: (u32, u32),
    zoom: u32,
) -> Option<fusuma::Insets> {
    let next = system_insets(content, window, zoom);
    (next != previous).then_some(next)
}

/// What a window reports to the toolkit. Native mobile hosts and known Linux phone
/// sessions report touch before the first finger. Ordinary desktops report touch only
/// after winit delivers it. Pointer and keys remain available on both.
#[must_use]
pub const fn device(touch_seen: bool, linux_phone: bool) -> fusuma::Screen {
    let phone = linux_phone || cfg!(any(target_os = "android", target_os = "ios"));
    let inputs = fusuma::Inputs::POINTER.with(fusuma::Inputs::KEYS);
    fusuma::Screen::new(0, 0)
        .with_form_factor(if phone {
            fusuma::FormFactor::Phone
        } else {
            fusuma::FormFactor::Desktop
        })
        .with_inputs(if touch_seen || phone {
            inputs.with(fusuma::Inputs::TOUCH)
        } else {
            inputs
        })
}

/// A window position in physical pixels as a point: rounded, and held within the coordinate range (a
/// pointer dragged far outside the window reports huge numbers).
#[must_use]
pub fn point(p: PhysicalPosition<f64>) -> Point {
    let to = |v: f64| {
        if v.is_nan() {
            0
        } else {
            v.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
        }
    };
    Point::new(to(p.x), to(p.y))
}

/// Map a winit logical key to an application shortcut key. Multi-scalar characters,
/// dead keys and unidentified keys are not shortcuts; they remain text/IME input.
#[must_use]
pub fn shortcut_key(key: &WKey) -> Option<ShortcutKey> {
    Some(match key {
        WKey::Character(text) => {
            let mut chars = text.chars();
            let c = chars.next()?;
            if c.is_control() || chars.next().is_some() {
                return None;
            }
            ShortcutKey::Character(c)
        }
        WKey::Named(key) => match key {
            NamedKey::F1 => ShortcutKey::Function(1),
            NamedKey::F2 => ShortcutKey::Function(2),
            NamedKey::F3 => ShortcutKey::Function(3),
            NamedKey::F4 => ShortcutKey::Function(4),
            NamedKey::F5 => ShortcutKey::Function(5),
            NamedKey::PageUp => ShortcutKey::PageUp,
            NamedKey::PageDown => ShortcutKey::PageDown,
            NamedKey::Tab => ShortcutKey::Tab,
            NamedKey::Enter => ShortcutKey::Enter,
            NamedKey::Escape => ShortcutKey::Escape,
            NamedKey::ArrowUp => ShortcutKey::Up,
            NamedKey::ArrowDown => ShortcutKey::Down,
            NamedKey::ArrowLeft => ShortcutKey::Left,
            NamedKey::ArrowRight => ShortcutKey::Right,
            NamedKey::Home => ShortcutKey::Home,
            NamedKey::End => ShortcutKey::End,
            NamedKey::Delete => ShortcutKey::Delete,
            NamedKey::Backspace => ShortcutKey::Backspace,
            NamedKey::Space => ShortcutKey::Space,
            _ => return None,
        },
        _ => return None,
    })
}

/// Deliver a pressed key through the same routing path used by the desktop window.
/// Editable focus and IME composition retain priority over application shortcuts.
pub(crate) fn route_key<A: App>(
    shell: &mut Shell<A>,
    clipboard: &mut dyn crate::clip::Clipboard,
    key: &WKey,
    text: Option<&str>,
    modifiers: Modifiers,
    shortcut_repeat: Option<bool>,
    composing: bool,
) {
    let wants = shell.app.wants_text();
    let command = modifiers.control || modifiers.super_key;
    if !wants
        && !composing
        // Focus-replay events retain legacy routing but never invoke app commands.
        && let Some(repeat) = shortcut_repeat
        && let Some(key) = shortcut_key(key)
        && shell.app.shortcut(ShortcutEvent {
            key,
            modifiers,
            repeat,
        })
    {
        shell.woken();
        return;
    }
    if let Some(s) = shortcut(key, command) {
        crate::clip::run_shortcut(s, shell, clipboard);
        return;
    }
    if wants && let Some(edit) = map_edit(key, modifiers.shift, command) {
        shell.input(Input::Edit(edit));
        return;
    }
    // A modified navigation/activation chord that was not claimed by the app must not be
    // downgraded into a bare hierarchy key. Other widgets retain their existing key routing.
    let modified = modifiers.shift || modifiers.control || modifiers.alt || modifiers.super_key;
    if !wants && modified && hierarchy_chord(key) {
        let mut focused_tree_item = false;
        shell.app.semantics(&mut |s| {
            focused_tree_item |= s.focused && s.role == fusuma::Role::TreeItem;
        });
        if focused_tree_item || (tab_chord(key) && fusuma::focused_tab_group(&shell.app)) {
            return;
        }
    }
    if let Some(text) = typed_text(text, command) {
        shell.inputs(fusuma::text_inputs(text));
        return;
    }
    if let Some(key) = map_key(key, modifiers.shift) {
        shell.input(Input::Key(key));
    }
}

// Only keys a hierarchy owns; Shift+Tab and unrelated controls keep their old route.
fn hierarchy_chord(key: &WKey) -> bool {
    matches!(
        key,
        WKey::Named(
            NamedKey::ArrowUp
                | NamedKey::ArrowDown
                | NamedKey::ArrowLeft
                | NamedKey::ArrowRight
                | NamedKey::Home
                | NamedKey::End
                | NamedKey::Enter
                | NamedKey::Space
        )
    ) || matches!(key, WKey::Character(c) if c.as_str() == " ")
}

fn tab_chord(key: &WKey) -> bool {
    matches!(
        key,
        WKey::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End)
    )
}

/// The key a window key event means to the toolkit, if any. Tab moves the focus (Shift+Tab back), the arrows
/// move it or a slider, Enter and Space press.
#[must_use]
pub fn map_key(key: &WKey, shift: bool) -> Option<Key> {
    match key {
        WKey::Named(NamedKey::Tab) => Some(if shift { Key::Prev } else { Key::Next }),
        WKey::Named(NamedKey::ArrowDown) => Some(Key::Down),
        WKey::Named(NamedKey::ArrowUp) => Some(Key::Up),
        WKey::Named(NamedKey::ArrowLeft) => Some(Key::Left),
        WKey::Named(NamedKey::ArrowRight) => Some(Key::Right),
        WKey::Named(NamedKey::Home) => Some(Key::Home),
        WKey::Named(NamedKey::End) => Some(Key::End),
        // Space is text: a text field types it, anything else is pressed by it (the toolkit decides).
        WKey::Named(NamedKey::Enter) => Some(Key::Activate),
        // Android Back is BrowserBack in winit; like Escape it dismisses a dialog.
        WKey::Named(NamedKey::Escape | NamedKey::BrowserBack) => Some(Key::Cancel),
        _ => None,
    }
}

/// The edit command a key means in a text field, if any. Shift extends the selection; Ctrl (or Cmd on a Mac)
/// with `a` selects all, `z` undoes (with Shift redoes), `y` redoes, and the arrows move by word.
#[must_use]
pub fn map_edit(key: &WKey, shift: bool, command: bool) -> Option<Edit> {
    match key {
        WKey::Named(NamedKey::Backspace) => Some(Edit::Backspace),
        WKey::Named(NamedKey::Delete) => Some(Edit::Delete),
        WKey::Named(NamedKey::ArrowLeft) if command => Some(Edit::WordLeft(shift)),
        WKey::Named(NamedKey::ArrowRight) if command => Some(Edit::WordRight(shift)),
        WKey::Named(NamedKey::ArrowLeft) => Some(Edit::Left(shift)),
        WKey::Named(NamedKey::ArrowRight) => Some(Edit::Right(shift)),
        WKey::Named(NamedKey::Home) => Some(Edit::Home(shift)),
        WKey::Named(NamedKey::End) => Some(Edit::End(shift)),
        WKey::Character(c) if command && c.eq_ignore_ascii_case("a") => Some(Edit::SelectAll),
        WKey::Character(c) if command && c.eq_ignore_ascii_case("z") => {
            Some(if shift { Edit::Redo } else { Edit::Undo })
        }
        WKey::Character(c) if command && c.eq_ignore_ascii_case("y") => Some(Edit::Redo),
        _ => None,
    }
}

/// A clipboard command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    /// Copy the selection.
    Copy,
    /// Copy the selection, then delete it.
    Cut,
    /// Insert the clipboard's text.
    Paste,
}

/// The clipboard command of Ctrl+C, Ctrl+X and Ctrl+V (Cmd on a Mac), if `key` is one.
#[must_use]
pub fn shortcut(key: &WKey, command: bool) -> Option<Shortcut> {
    let WKey::Character(c) = key else { return None };
    if !command {
        return None;
    }
    match c.to_ascii_lowercase().as_str() {
        "c" => Some(Shortcut::Copy),
        "x" => Some(Shortcut::Cut),
        "v" => Some(Shortcut::Paste),
        _ => None,
    }
}

/// The text a key event types, if it types any: printable text, not a command (Ctrl or Cmd held) and not a
/// control character (Enter, Tab and Backspace come with text like `"\r"`, which the keys already cover).
#[must_use]
pub fn typed_text(text: Option<&str>, command: bool) -> Option<&str> {
    let t = text?;
    (!command && !t.is_empty() && t.chars().all(|c| !c.is_control())).then_some(t)
}

/// A wheel turn as the pixels [`Pointer::Wheel`] takes. winit counts a turn away from the user (content moves
/// down) as positive; Fusuma counts content moving up as positive, so the sign flips.
#[must_use]
pub fn wheel(delta: MouseScrollDelta) -> i32 {
    match delta {
        MouseScrollDelta::LineDelta(_, y) => fusuma::wheel_pixels(round(-y), WHEEL_LINE_PX),
        MouseScrollDelta::PixelDelta(p) => round(-p.y as f32),
    }
}

fn round(v: f32) -> i32 {
    if v.is_nan() {
        0
    } else {
        v.round().clamp(i32::MIN as f32, i32::MAX as f32) as i32
    }
}

/// The pointer events a touch phase makes: a lifted finger is an Up followed by Leave, because it hovers over
/// nothing afterwards. A cancelled touch leaves without releasing, so it cannot click.
#[must_use]
pub fn touch(phase: TouchPhase, at: Point) -> [Option<Pointer>; 2] {
    match phase {
        TouchPhase::Started => [Some(Pointer::Down(at)), None],
        TouchPhase::Moved => [Some(Pointer::Move(at)), None],
        TouchPhase::Ended => [Some(Pointer::Up(at)), Some(Pointer::Leave)],
        TouchPhase::Cancelled => [Some(Pointer::Leave), None],
    }
}

/// A single press owner across mouse and all touch devices.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PressOwner<D> {
    Mouse,
    Touch(D, u64),
}

pub(crate) struct PointerOwner<D> {
    owner: Option<PressOwner<D>>,
}
impl<D> Default for PointerOwner<D> {
    fn default() -> Self {
        Self { owner: None }
    }
}
impl<D: Copy + Eq> PointerOwner<D> {
    pub(crate) fn touch(
        &mut self,
        device: D,
        id: u64,
        phase: TouchPhase,
        at: Point,
    ) -> [Option<Pointer>; 2] {
        let source = PressOwner::Touch(device, id);
        if phase == TouchPhase::Started {
            if self.owner.is_some() {
                return [None, None];
            }
            self.owner = Some(source);
        } else if self.owner != Some(source) {
            return [None, None];
        }
        let event = touch(phase, at);
        if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.owner = None;
        }
        event
    }
    pub(crate) fn mouse_allowed(&self) -> bool {
        !matches!(self.owner, Some(PressOwner::Touch(..)))
    }
    pub(crate) fn mouse_down(&mut self, at: Point) -> Option<Pointer> {
        if self.owner.is_some() {
            return None;
        }
        self.owner = Some(PressOwner::Mouse);
        Some(Pointer::Down(at))
    }
    pub(crate) fn mouse_move(&self, at: Point) -> Option<Pointer> {
        self.mouse_allowed().then_some(Pointer::Move(at))
    }
    pub(crate) fn mouse_up(&mut self, at: Point) -> Option<Pointer> {
        if self.owner != Some(PressOwner::Mouse) {
            return None;
        }
        self.owner = None;
        Some(Pointer::Up(at))
    }
    pub(crate) fn mouse_leave(&mut self) -> Option<Pointer> {
        if !self.mouse_allowed() {
            return None;
        }
        self.owner = None;
        Some(Pointer::Leave)
    }
    pub(crate) fn cancel(&mut self) -> Pointer {
        self.owner = None;
        Pointer::Leave
    }
}

/// How many pixels of a screen with scale `factor` show one pixel of the RGB565 picture: the factor as a whole
/// number, at least 1.
#[must_use]
pub fn zoom(factor: f64) -> u32 {
    if factor.is_finite() && factor >= 1.0 {
        factor.round().min(8.0) as u32
    } else {
        1
    }
}

/// A scale factor (1.0, 1.5, 2.0) as the percent `Input::Resize` carries; 100 for nonsense.
#[must_use]
pub fn scale_percent(factor: f64) -> u32 {
    if factor.is_finite() && factor > 0.0 {
        (factor * 100.0).round().clamp(1.0, 100_000.0) as u32
    } else {
        100
    }
}

#[cfg(test)]
#[path = "../tests/support/input.rs"]
mod tests;
