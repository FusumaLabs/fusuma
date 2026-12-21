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

/// What a desktop window is, for the toolkit: a desktop (so a window dragged narrow gets a phone's layout, never a watch's tiles),
/// driven by a pointer and keys. winit reports no millimetres for a monitor, so the glass size stays unknown; a touch screen
/// is added by the host once a finger is seen (`touch_seen`).
#[must_use]
pub const fn device(touch_seen: bool) -> fusuma::Screen {
    let inputs = fusuma::Inputs::POINTER.with(fusuma::Inputs::KEYS);
    fusuma::Screen::new(0, 0)
        .with_form_factor(fusuma::FormFactor::Desktop)
        .with_inputs(if touch_seen {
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
mod tests {
    use super::*;

    #[derive(Default)]
    struct TestApp {
        shortcuts: Vec<ShortcutEvent>,
        keys: Vec<Key>,
        text: String,
        edits: Vec<Edit>,
        focused: bool,
        consume: bool,
        tree: Option<fusuma::Tree<8>>,
    }

    impl App for TestApp {
        fn pointer(&mut self, _: Pointer) {}
        fn key(&mut self, key: Key) {
            self.keys.push(key);
        }
        fn shortcut(&mut self, event: ShortcutEvent) -> bool {
            self.shortcuts.push(event);
            self.consume
        }
        fn text(&mut self, text: &str) {
            self.text.push_str(text);
        }
        fn edit(&mut self, edit: Edit) {
            self.edits.push(edit);
        }
        fn wants_text(&self) -> bool {
            self.focused
        }
        fn semantics(&self, visit: &mut dyn FnMut(&fusuma::Semantic<'_>)) {
            if let Some(tree) = &self.tree {
                tree.semantics().for_each(|semantic| visit(&semantic));
            }
        }
        fn tick(&mut self, _: u32) -> bool {
            false
        }
        fn frame<R: fusuma::render::Renderer>(
            &mut self,
            _: &mut R,
        ) -> Result<Option<fusuma::render::Rect>, R::Error> {
            Ok(None)
        }
    }

    #[derive(Default)]
    struct TestClipboard(Option<String>);
    impl crate::clip::Clipboard for TestClipboard {
        fn get(&mut self) -> Option<String> {
            self.0.clone()
        }
        fn set(&mut self, text: &str) {
            self.0 = Some(text.into());
        }
    }

    #[test]
    fn shortcut_maps_logical_keys_without_treating_ime_strings_as_keys() {
        for (named, expected) in [
            (NamedKey::F1, ShortcutKey::Function(1)),
            (NamedKey::F2, ShortcutKey::Function(2)),
            (NamedKey::F3, ShortcutKey::Function(3)),
            (NamedKey::F4, ShortcutKey::Function(4)),
            (NamedKey::F5, ShortcutKey::Function(5)),
            (NamedKey::PageUp, ShortcutKey::PageUp),
            (NamedKey::PageDown, ShortcutKey::PageDown),
            (NamedKey::Tab, ShortcutKey::Tab),
        ] {
            assert_eq!(shortcut_key(&WKey::Named(named)), Some(expected));
        }
        assert_eq!(
            shortcut_key(&WKey::Character("O".into())),
            Some(ShortcutKey::Character('O'))
        );
        assert_eq!(shortcut_key(&WKey::Character("多字".into())), None);
        assert_eq!(shortcut_key(&WKey::Character("\u{1}".into())), None);
        assert_eq!(shortcut_key(&WKey::Named(NamedKey::F11)), None);
    }

    #[test]
    fn desktop_shortcuts_consume_once_and_preserve_unhandled_navigation() {
        let mut shell = Shell::new(TestApp {
            consume: true,
            ..Default::default()
        });
        let mut clip = TestClipboard::default();
        let mut renderer = fusuma::sumie::new(8, 8).unwrap();
        shell.frame(0, &mut renderer).unwrap();
        assert!(!shell.wants_frame());
        let modifiers = Modifiers {
            control: true,
            shift: true,
            ..Default::default()
        };
        let key = WKey::Character("O".into());
        route_key(
            &mut shell,
            &mut clip,
            &key,
            Some("O"),
            modifiers,
            Some(true),
            false,
        );
        assert_eq!(
            shell.app.shortcuts,
            [ShortcutEvent {
                key: ShortcutKey::Character('O'),
                modifiers,
                repeat: true
            }]
        );
        assert!(shell.app.text.is_empty());
        assert!(shell.app.keys.is_empty());
        assert!(
            shell.wants_frame(),
            "a consumed shortcut wakes an idle shell"
        );
        for consume in [true, false] {
            shell.app.consume = consume;
            route_key(
                &mut shell,
                &mut clip,
                &WKey::Named(NamedKey::Tab),
                None,
                Modifiers::default(),
                Some(false),
                false,
            );
            route_key(
                &mut shell,
                &mut clip,
                &WKey::Character("x".into()),
                Some("x"),
                Modifiers::default(),
                Some(false),
                false,
            );
            if consume {
                assert!(shell.app.keys.is_empty());
                assert!(shell.app.text.is_empty());
            } else {
                assert_eq!(shell.app.keys, [Key::Next]);
                assert_eq!(shell.app.text, "x");
            }
        }
    }

    #[test]
    fn synthetic_tab_preserves_navigation_without_invoking_shortcuts() {
        let mut shell = Shell::new(TestApp {
            consume: true,
            ..Default::default()
        });
        let mut clip = TestClipboard::default();
        let tab = WKey::Named(NamedKey::Tab);
        route_key(
            &mut shell,
            &mut clip,
            &tab,
            None,
            Modifiers::default(),
            None,
            false,
        );
        assert_eq!(shell.app.keys, [Key::Next]);
        assert!(shell.app.shortcuts.is_empty());

        route_key(
            &mut shell,
            &mut clip,
            &tab,
            None,
            Modifiers::default(),
            Some(false),
            false,
        );
        assert_eq!(shell.app.keys, [Key::Next]);
        assert_eq!(shell.app.shortcuts.len(), 1);
        assert_eq!(shell.app.shortcuts[0].key, ShortcutKey::Tab);
    }

    #[test]
    fn modified_hierarchy_chords_reach_shortcuts_but_not_bare_navigation() {
        let mut tree = fusuma::Tree::<8>::new();
        let root = tree
            .hierarchy(None, "Outline", fusuma::Style::new())
            .unwrap();
        let row = tree
            .hierarchy_item(Some(root), "Room", 0, Some(false), true)
            .unwrap();
        assert!(tree.focus(row));
        let mut shell = Shell::new(TestApp {
            tree: Some(tree),
            ..Default::default()
        });
        let mut clip = TestClipboard::default();
        for (key, modifiers) in [
            (
                NamedKey::Home,
                Modifiers {
                    control: true,
                    ..Default::default()
                },
            ),
            (
                NamedKey::End,
                Modifiers {
                    super_key: true,
                    ..Default::default()
                },
            ),
            (
                NamedKey::ArrowRight,
                Modifiers {
                    alt: true,
                    ..Default::default()
                },
            ),
            (
                NamedKey::ArrowDown,
                Modifiers {
                    shift: true,
                    ..Default::default()
                },
            ),
            (
                NamedKey::Enter,
                Modifiers {
                    control: true,
                    ..Default::default()
                },
            ),
        ] {
            route_key(
                &mut shell,
                &mut clip,
                &WKey::Named(key),
                None,
                modifiers,
                Some(false),
                false,
            );
        }
        assert_eq!(shell.app.shortcuts.len(), 5, "offered to the app first");
        assert!(
            shell.app.keys.is_empty(),
            "unhandled chords cannot become bare tree keys"
        );
        shell.app.consume = true;
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Named(NamedKey::Home),
            None,
            Modifiers {
                control: true,
                ..Default::default()
            },
            Some(false),
            false,
        );
        assert_eq!(
            shell.app.shortcuts.len(),
            6,
            "handled chord is offered once"
        );
        assert!(
            shell.app.keys.is_empty(),
            "handled chord is never navigated"
        );
        shell.app.consume = false;
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Named(NamedKey::Home),
            None,
            Modifiers::default(),
            Some(false),
            false,
        );
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Named(NamedKey::Tab),
            None,
            Modifiers {
                shift: true,
                ..Default::default()
            },
            Some(false),
            false,
        );
        assert_eq!(shell.app.keys, [Key::Home, Key::Prev]);
        shell.app.focused = true;
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Named(NamedKey::Home),
            None,
            Modifiers {
                shift: true,
                ..Default::default()
            },
            Some(false),
            false,
        );
        assert_eq!(shell.app.edits, [Edit::Home(true)]);
    }

    #[test]
    fn non_tree_modified_navigation_keeps_existing_routing() {
        let mut shell = Shell::new(TestApp::default());
        let mut clip = TestClipboard::default();
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Named(NamedKey::ArrowRight),
            None,
            Modifiers {
                control: true,
                ..Default::default()
            },
            Some(false),
            false,
        );
        assert_eq!(shell.app.keys, [Key::Right]);
    }

    #[test]
    fn focus_and_ime_take_priority_and_super_is_independent() {
        let mut shell = Shell::new(TestApp {
            focused: true,
            consume: true,
            ..Default::default()
        });
        let mut clip = TestClipboard(Some("paste".into()));
        let cmd = Modifiers {
            super_key: true,
            ..Default::default()
        };
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Character("v".into()),
            Some("v"),
            cmd,
            Some(false),
            false,
        );
        assert_eq!(shell.app.text, "paste");
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Character("a".into()),
            Some("a"),
            cmd,
            Some(false),
            false,
        );
        assert_eq!(shell.app.edits, [Edit::SelectAll]);
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Character("é".into()),
            Some("é"),
            Modifiers::default(),
            Some(false),
            false,
        );
        assert_eq!(shell.app.text, "pasteé");
        assert!(shell.app.shortcuts.is_empty());
        shell.app.focused = false;
        let f1 = WKey::Named(NamedKey::F1);
        route_key(&mut shell, &mut clip, &f1, None, cmd, Some(false), true);
        assert!(shell.app.shortcuts.is_empty());
        route_key(&mut shell, &mut clip, &f1, None, cmd, None, false);
        assert!(
            shell.app.shortcuts.is_empty(),
            "focus replay is not a shortcut"
        );
        route_key(&mut shell, &mut clip, &f1, None, cmd, Some(false), false);
        assert_eq!(shell.app.shortcuts[0].modifiers, cmd);
        assert_eq!(shell.app.shortcuts[0].key, ShortcutKey::Function(1));
    }

    #[test]
    fn positions_round_clamp_and_survive_nan() {
        assert_eq!(point(PhysicalPosition::new(10.4, 20.6)), Point::new(10, 21));
        assert_eq!(point(PhysicalPosition::new(-3.0, 0.0)), Point::new(-3, 0));
        assert_eq!(
            point(PhysicalPosition::new(1e30, -1e30)),
            Point::new(i32::MAX, i32::MIN)
        );
        assert_eq!(
            point(PhysicalPosition::new(f64::NAN, f64::INFINITY)),
            Point::new(0, i32::MAX)
        );
    }

    #[test]
    fn the_toolkit_keys_are_mapped_and_the_rest_are_not() {
        let named = |k| WKey::Named(k);
        assert_eq!(map_key(&named(NamedKey::Tab), false), Some(Key::Next));
        assert_eq!(map_key(&named(NamedKey::Tab), true), Some(Key::Prev));
        assert_eq!(map_key(&named(NamedKey::ArrowDown), false), Some(Key::Down));
        assert_eq!(map_key(&named(NamedKey::ArrowUp), false), Some(Key::Up));
        assert_eq!(map_key(&named(NamedKey::ArrowLeft), false), Some(Key::Left));
        assert_eq!(
            map_key(&named(NamedKey::ArrowRight), false),
            Some(Key::Right)
        );
        assert_eq!(map_key(&named(NamedKey::Home), false), Some(Key::Home));
        assert_eq!(map_key(&named(NamedKey::End), false), Some(Key::End));
        assert_eq!(
            map_edit(&named(NamedKey::Home), false, false),
            Some(Edit::Home(false))
        );
        assert_eq!(
            map_edit(&named(NamedKey::End), false, false),
            Some(Edit::End(false))
        );
        assert_eq!(map_key(&named(NamedKey::Enter), false), Some(Key::Activate));
        assert_eq!(
            map_key(&named(NamedKey::Space), false),
            None,
            "space is text"
        );
        assert_eq!(map_key(&named(NamedKey::Escape), false), Some(Key::Cancel));
        assert_eq!(map_key(&named(NamedKey::F1), false), None);
        assert_eq!(map_key(&WKey::Character("a".into()), false), None);
    }

    #[test]
    fn the_wheel_flips_its_sign_and_converts_lines_to_pixels() {
        assert_eq!(
            wheel(MouseScrollDelta::LineDelta(0.0, -1.0)),
            WHEEL_LINE_PX,
            "away from the user scrolls on"
        );
        assert_eq!(
            wheel(MouseScrollDelta::LineDelta(0.0, 2.0)),
            -2 * WHEEL_LINE_PX
        );
        assert_eq!(
            wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                0.0, -12.4
            ))),
            12
        );
        assert_eq!(
            wheel(MouseScrollDelta::LineDelta(5.0, 0.0)),
            0,
            "sideways is not handled yet"
        );
        assert_eq!(wheel(MouseScrollDelta::LineDelta(0.0, f32::NAN)), 0);
        assert_eq!(wheel(MouseScrollDelta::LineDelta(0.0, f32::MAX)), i32::MIN);
    }

    #[test]
    fn regression_android_back_maps_to_cancel() {
        assert_eq!(
            map_key(&WKey::Named(NamedKey::BrowserBack), false),
            Some(Key::Cancel)
        );
    }

    #[test]
    fn pointer_owner_blocks_mouse_and_touch_interference_in_both_orders() {
        let p = Point::new(4, 5);
        let mut owner = PointerOwner::<u64>::default();
        assert_eq!(
            owner.touch(10, 7, TouchPhase::Started, p),
            [Some(Pointer::Down(p)), None]
        );
        assert_eq!(owner.mouse_move(p), None);
        assert_eq!(owner.mouse_down(p), None);
        assert_eq!(owner.mouse_up(p), None);
        assert_eq!(owner.mouse_leave(), None);
        assert_eq!(
            owner.touch(11, 7, TouchPhase::Moved, p),
            [None, None],
            "same touch ID on another device cannot steal"
        );
        assert_eq!(owner.touch(11, 7, TouchPhase::Ended, p), [None, None]);
        assert_eq!(
            owner.touch(10, 7, TouchPhase::Ended, p),
            [Some(Pointer::Up(p)), Some(Pointer::Leave)]
        );
        assert_eq!(owner.mouse_down(p), Some(Pointer::Down(p)));
        assert_eq!(
            owner.touch(10, 8, TouchPhase::Started, p),
            [None, None],
            "touch cannot replace mouse capture"
        );
        assert_eq!(owner.touch(10, 8, TouchPhase::Moved, p), [None, None]);
        assert_eq!(owner.touch(10, 8, TouchPhase::Ended, p), [None, None]);
        assert_eq!(owner.mouse_move(p), Some(Pointer::Move(p)));
        assert_eq!(owner.mouse_up(p), Some(Pointer::Up(p)));
        assert_eq!(owner.mouse_up(p), None, "stale mouse release ignored");
        assert_eq!(owner.mouse_down(p), Some(Pointer::Down(p)));
        assert_eq!(owner.cancel(), Pointer::Leave);
        assert_eq!(owner.mouse_up(p), None, "blur cancels mouse capture");
        assert_eq!(
            owner.touch(10, 9, TouchPhase::Started, p),
            [Some(Pointer::Down(p)), None]
        );
        assert_eq!(owner.cancel(), Pointer::Leave);
        assert_eq!(
            owner.touch(10, 9, TouchPhase::Ended, p),
            [None, None],
            "blur cancels touch capture"
        );
    }

    #[test]
    fn touch_owner_ignores_secondary_and_cancels_stale_ups_after_blur() {
        let mut owner = PointerOwner::<u64>::default();
        let p = Point::new(3, 4);
        assert_eq!(
            owner.touch(0, 1, TouchPhase::Started, p),
            [Some(Pointer::Down(p)), None]
        );
        for phase in [
            TouchPhase::Started,
            TouchPhase::Moved,
            TouchPhase::Ended,
            TouchPhase::Cancelled,
        ] {
            assert_eq!(
                owner.touch(0, 2, phase, p),
                [None, None],
                "secondary {phase:?}"
            );
        }
        assert_eq!(
            owner.touch(0, 1, TouchPhase::Moved, p),
            [Some(Pointer::Move(p)), None]
        );
        assert_eq!(
            owner.touch(0, 1, TouchPhase::Cancelled, p),
            [Some(Pointer::Leave), None]
        );
        assert_eq!(
            owner.touch(0, 1, TouchPhase::Ended, p),
            [None, None],
            "cancelled up is stale"
        );
        assert_eq!(
            owner.touch(0, 3, TouchPhase::Started, p),
            [Some(Pointer::Down(p)), None]
        );
        assert_eq!(owner.cancel(), Pointer::Leave);
        assert_eq!(
            owner.touch(0, 3, TouchPhase::Ended, p),
            [None, None],
            "blurred up is stale"
        );
        assert_eq!(
            owner.touch(0, 4, TouchPhase::Started, p),
            [Some(Pointer::Down(p)), None]
        );
        assert_eq!(
            owner.touch(0, 4, TouchPhase::Ended, p),
            [Some(Pointer::Up(p)), Some(Pointer::Leave)]
        );
    }

    #[test]
    fn touch_blur_leave_cancels_tree_capture_and_stale_up() {
        let mut tree = fusuma::Tree::<8>::new();
        let root = tree.column(None, fusuma::Style::new()).unwrap();
        let button = tree
            .button(Some(root), "Activate", fusuma::ButtonVariant::Primary)
            .unwrap();
        let screen = fusuma::sumie::new(200, 200).unwrap();
        tree.update(
            &screen,
            &fusuma::Theme::DARK,
            fusuma::render::Rect::new(0, 0, 200, 200),
        );
        let r = tree.rect(button).unwrap();
        let p = Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32);
        let mut owner = PointerOwner::<u64>::default();
        for event in owner
            .touch(0, 1, TouchPhase::Started, p)
            .into_iter()
            .flatten()
        {
            tree.pointer(event);
        }
        assert_eq!(tree.captured(), Some(button));
        tree.pointer(owner.cancel());
        for event in owner
            .touch(0, 1, TouchPhase::Ended, p)
            .into_iter()
            .flatten()
        {
            tree.pointer(event);
        }
        assert!(tree.captured().is_none());
        assert_eq!(tree.pop_action(), None, "blurred stale up cannot click");
        for event in owner
            .touch(0, 2, TouchPhase::Started, p)
            .into_iter()
            .chain(owner.touch(0, 2, TouchPhase::Ended, p))
            .flatten()
        {
            tree.pointer(event);
        }
        assert_eq!(
            tree.pop_action().unwrap().source,
            button,
            "fresh touch still clicks"
        );
    }

    #[test]
    fn regression_cancelled_touch_never_releases() {
        let p = Point::new(3, 4);
        assert_eq!(
            touch(TouchPhase::Cancelled, p),
            [Some(Pointer::Leave), None]
        );
    }

    #[test]
    fn a_finger_is_down_move_then_up_and_leave() {
        let p = Point::new(3, 4);
        assert_eq!(
            touch(TouchPhase::Started, p),
            [Some(Pointer::Down(p)), None]
        );
        assert_eq!(touch(TouchPhase::Moved, p), [Some(Pointer::Move(p)), None]);
        assert_eq!(
            touch(TouchPhase::Ended, p),
            [Some(Pointer::Up(p)), Some(Pointer::Leave)]
        );
    }

    #[test]
    fn a_desktop_window_says_what_it_is_and_a_narrow_one_is_a_phone_layout_not_a_watch() {
        let d = device(false);
        assert_eq!(d.form_factor(), fusuma::FormFactor::Desktop);
        assert!(d.inputs.has(fusuma::Inputs::POINTER) && d.inputs.has(fusuma::Inputs::KEYS));
        assert!(!d.inputs.has(fusuma::Inputs::TOUCH));
        assert!(device(true).inputs.has(fusuma::Inputs::TOUCH));
        // A 300 px wide window: by width a watch, declared a desktop it is a phone layout.
        let narrow = fusuma::Screen {
            width: 300,
            height: 600,
            ..d
        };
        assert_eq!(narrow.class(), fusuma::Class::Phone);
        assert!(!narrow.is_reflective());
    }

    #[test]
    fn a_scale_factor_is_a_whole_zoom_of_at_least_one() {
        for (f, z) in [(1.0, 1), (1.25, 1), (1.5, 2), (2.0, 2), (3.0, 3), (40.0, 8)] {
            assert_eq!(zoom(f), z, "{f}");
        }
        for f in [0.0, 0.5, -2.0, f64::NAN, f64::INFINITY] {
            assert_eq!(zoom(f), 1, "{f}");
        }
    }

    #[test]
    fn scale_factors_become_percent() {
        assert_eq!(scale_percent(1.0), 100);
        assert_eq!(scale_percent(1.5), 150);
        assert_eq!(scale_percent(2.0), 200);
        assert_eq!(scale_percent(0.0), 100);
        assert_eq!(scale_percent(f64::NAN), 100);
        assert_eq!(scale_percent(-2.0), 100);
    }

    #[test]
    fn edit_keys_follow_shift_and_select_all_follows_the_command_key() {
        let named = WKey::Named;
        assert_eq!(
            map_edit(&named(NamedKey::Backspace), false, false),
            Some(Edit::Backspace)
        );
        assert_eq!(
            map_edit(&named(NamedKey::Delete), false, false),
            Some(Edit::Delete)
        );
        assert_eq!(
            map_edit(&named(NamedKey::ArrowLeft), true, false),
            Some(Edit::Left(true))
        );
        assert_eq!(
            map_edit(&named(NamedKey::ArrowRight), false, false),
            Some(Edit::Right(false))
        );
        assert_eq!(
            map_edit(&named(NamedKey::Home), true, false),
            Some(Edit::Home(true))
        );
        assert_eq!(
            map_edit(&named(NamedKey::End), false, false),
            Some(Edit::End(false))
        );
        assert_eq!(
            map_edit(&WKey::Character("a".into()), false, true),
            Some(Edit::SelectAll)
        );
        assert_eq!(
            map_edit(&WKey::Character("A".into()), false, true),
            Some(Edit::SelectAll)
        );
        assert_eq!(
            map_edit(&WKey::Character("a".into()), false, false),
            None,
            "a plain a is text"
        );
        assert_eq!(map_edit(&named(NamedKey::Tab), false, false), None);
    }

    #[test]
    fn the_command_key_adds_undo_redo_and_word_moves() {
        let named = WKey::Named;
        let ch = |s: &str| WKey::Character(s.into());
        assert_eq!(map_edit(&ch("z"), false, true), Some(Edit::Undo));
        assert_eq!(map_edit(&ch("Z"), true, true), Some(Edit::Redo));
        assert_eq!(map_edit(&ch("y"), false, true), Some(Edit::Redo));
        assert_eq!(map_edit(&ch("z"), false, false), None);
        assert_eq!(
            map_edit(&named(NamedKey::ArrowLeft), true, true),
            Some(Edit::WordLeft(true))
        );
        assert_eq!(
            map_edit(&named(NamedKey::ArrowRight), false, true),
            Some(Edit::WordRight(false))
        );
    }

    #[test]
    fn the_clipboard_shortcuts_need_the_command_key() {
        let ch = |s: &str| WKey::Character(s.into());
        assert_eq!(shortcut(&ch("c"), true), Some(Shortcut::Copy));
        assert_eq!(shortcut(&ch("X"), true), Some(Shortcut::Cut));
        assert_eq!(shortcut(&ch("v"), true), Some(Shortcut::Paste));
        assert_eq!(shortcut(&ch("c"), false), None);
        assert_eq!(shortcut(&ch("z"), true), None);
        assert_eq!(shortcut(&WKey::Named(NamedKey::Enter), true), None);
    }

    #[test]
    fn only_printable_text_without_a_command_is_typed() {
        assert_eq!(typed_text(Some("a"), false), Some("a"));
        assert_eq!(typed_text(Some(" "), false), Some(" "));
        assert_eq!(typed_text(Some("é日"), false), Some("é日"));
        assert_eq!(typed_text(Some("a"), true), None, "Ctrl+A is a command");
        assert_eq!(typed_text(Some("\r"), false), None);
        assert_eq!(typed_text(Some("\u{8}"), false), None);
        assert_eq!(typed_text(Some(""), false), None);
        assert_eq!(typed_text(None, false), None);
    }

    #[test]
    fn the_system_bars_are_what_lies_between_the_window_edge_and_the_content_rectangle() {
        let i = system_insets([0, 128, 1080, 2337], (1080, 2400), 1);
        assert_eq!(
            (i.top, i.right, i.bottom, i.left),
            (128, 0, 63, 0),
            "a status bar and a gesture bar"
        );
        let i = system_insets([10, 20, 1070, 2380], (1080, 2400), 2);
        assert_eq!(
            (i.top, i.right, i.bottom, i.left),
            (10, 5, 10, 5),
            "halved at zoom 2"
        );
        let i = system_insets([-5, -5, 2000, 3000], (1080, 2400), 1);
        assert_eq!(
            i,
            fusuma::Insets::all(0),
            "a rectangle that reaches past the window covers nothing"
        );
        assert_eq!(
            system_insets([0, 100, 1080, 2400], (1080, 2400), 0).top,
            100,
            "zoom 0 is 1"
        );
    }

    #[test]
    fn regression_modified_tab_chords_offer_shortcuts_without_bare_navigation() {
        let mut tree = fusuma::Tree::<8>::new();
        let root = tree.column(None, fusuma::Style::new()).unwrap();
        let group = tree.tab_bar(Some(root), fusuma::Style::new()).unwrap();
        let tab = tree.tab(Some(group), None, "Plan", true).unwrap();
        let plain_row = tree.row(Some(root), fusuma::Style::new()).unwrap();
        let plain_tab = tree.tab(Some(plain_row), None, "Legacy", false).unwrap();
        assert!(tree.focus(tab));
        let mut shell = Shell::new(TestApp {
            tree: Some(tree),
            ..Default::default()
        });
        let mut clip = TestClipboard::default();
        for (key, modifiers) in [
            (
                NamedKey::ArrowRight,
                Modifiers {
                    control: true,
                    ..Default::default()
                },
            ),
            (
                NamedKey::Home,
                Modifiers {
                    alt: true,
                    ..Default::default()
                },
            ),
            (
                NamedKey::End,
                Modifiers {
                    super_key: true,
                    ..Default::default()
                },
            ),
            (
                NamedKey::ArrowLeft,
                Modifiers {
                    shift: true,
                    ..Default::default()
                },
            ),
        ] {
            route_key(
                &mut shell,
                &mut clip,
                &WKey::Named(key),
                None,
                modifiers,
                Some(false),
                false,
            );
        }
        assert_eq!(
            shell.app.shortcuts.len(),
            4,
            "each chord is offered to the app first"
        );
        assert!(
            shell.app.keys.is_empty(),
            "unhandled chords cannot become bare tab keys"
        );
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Named(NamedKey::ArrowRight),
            None,
            Modifiers::default(),
            Some(false),
            false,
        );
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Named(NamedKey::Tab),
            None,
            Modifiers {
                shift: true,
                ..Default::default()
            },
            Some(false),
            false,
        );
        assert_eq!(shell.app.keys, [Key::Right, Key::Prev]);
        shell.app.keys.clear();
        assert!(shell.app.tree.as_mut().unwrap().focus(plain_tab));
        route_key(
            &mut shell,
            &mut clip,
            &WKey::Named(NamedKey::ArrowRight),
            None,
            Modifiers {
                control: true,
                ..Default::default()
            },
            Some(false),
            false,
        );
        assert_eq!(
            shell.app.keys,
            [Key::Right],
            "legacy ungrouped tabs retain their route"
        );
    }
}
