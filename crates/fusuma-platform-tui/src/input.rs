//! What the terminal sends, as Fusuma input.

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use fusuma::render::Point;
use fusuma::{App, Edit, Input, InputText, Key, Pointer, Role, wheel_pixels};

/// Rows a wheel notch scrolls: a layout in cells is one row a line.
pub const WHEEL_ROWS: i32 = 3;

/// `event` as a Fusuma input, or `None` for what Fusuma does not use (a key release, a focus change, a paste: not
/// handled yet). `wants_text` is the app's [`fusuma::App::wants_text`]: with a text field focused the edit keys
/// edit, otherwise the arrows move the focus. Mouse positions are in cells.
#[must_use]
pub fn map_event(event: &Event, wants_text: bool) -> Option<Input> {
    match event {
        Event::Key(k) => map_key(k, wants_text),
        Event::Mouse(m) => map_mouse(m),
        Event::Resize(w, h) => Some(Input::Resize {
            width: u32::from(*w),
            height: u32::from(*h),
            scale_percent: 100,
        }),
        _ => None,
    }
}

/// Maps a terminal event with focused application context. Modified navigation/activation
/// chords are not downgraded to bare keys while a hierarchy row owns focus. The caller can
/// still inspect the original event for shortcuts. [`map_event`] preserves its legacy contract.
#[must_use]
pub fn map_event_for<A: App>(event: &Event, app: &A) -> Option<Input> {
    let wants_text = app.wants_text();
    if let Event::Key(k) = event
        && !wants_text
        && k.modifiers.intersects(
            KeyModifiers::SHIFT | KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
        )
        && matches!(
            k.code,
            KeyCode::Up
                | KeyCode::Down
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::Enter
                | KeyCode::Char(' ')
        )
    {
        let mut focused_tree_item = false;
        app.semantics(&mut |s| focused_tree_item |= s.focused && s.role == Role::TreeItem);
        if focused_tree_item
            || (matches!(
                k.code,
                KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End
            ) && fusuma::focused_tab_group(app))
        {
            return None;
        }
    }
    map_event(event, wants_text)
}

fn map_key(k: &KeyEvent, wants_text: bool) -> Option<Input> {
    if k.kind == KeyEventKind::Release {
        return None;
    }
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    let command = k
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER);
    let edit = |e: Edit| wants_text.then_some(Input::Edit(e));
    let word = k
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    match k.code {
        KeyCode::Char(c) if command => {
            if !wants_text {
                return None;
            }
            match c.to_ascii_lowercase() {
                'a' => Some(Input::Edit(Edit::SelectAll)),
                'z' => Some(Input::Edit(if shift { Edit::Redo } else { Edit::Undo })),
                'y' => Some(Input::Edit(Edit::Redo)),
                _ => None,
            }
        }
        KeyCode::Left if wants_text && word => Some(Input::Edit(Edit::WordLeft(shift))),
        KeyCode::Right if wants_text && word => Some(Input::Edit(Edit::WordRight(shift))),
        KeyCode::Char(c) => {
            let mut buf = [0u8; 4];
            Some(Input::Text(InputText::new(c.encode_utf8(&mut buf))))
        }
        KeyCode::Enter => Some(Input::Key(Key::Activate)),
        KeyCode::Tab if shift => Some(Input::Key(Key::Prev)),
        KeyCode::Tab => Some(Input::Key(Key::Next)),
        KeyCode::BackTab => Some(Input::Key(Key::Prev)),
        KeyCode::Esc => Some(Input::Key(Key::Cancel)),
        KeyCode::Up => Some(Input::Key(Key::Up)),
        KeyCode::Down => Some(Input::Key(Key::Down)),
        KeyCode::Left if wants_text => Some(Input::Edit(Edit::Left(shift))),
        KeyCode::Right if wants_text => Some(Input::Edit(Edit::Right(shift))),
        KeyCode::Left => Some(Input::Key(Key::Left)),
        KeyCode::Right => Some(Input::Key(Key::Right)),
        KeyCode::Backspace => edit(Edit::Backspace),
        KeyCode::Delete => edit(Edit::Delete),
        KeyCode::Home if wants_text => edit(Edit::Home(shift)),
        KeyCode::End if wants_text => edit(Edit::End(shift)),
        KeyCode::Home => Some(Input::Key(Key::Home)),
        KeyCode::End => Some(Input::Key(Key::End)),
        _ => None,
    }
}

fn map_mouse(m: &MouseEvent) -> Option<Input> {
    let at = Point::new(i32::from(m.column), i32::from(m.row));
    let p = match m.kind {
        MouseEventKind::Down(MouseButton::Left) => Pointer::Down(at),
        MouseEventKind::Up(MouseButton::Left) => Pointer::Up(at),
        MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved => Pointer::Move(at),
        // Towards the user: the content moves up, which Fusuma counts as positive.
        MouseEventKind::ScrollDown => Pointer::Wheel(at, wheel_pixels(WHEEL_ROWS, 1)),
        MouseEventKind::ScrollUp => Pointer::Wheel(at, wheel_pixels(-WHEEL_ROWS, 1)),
        _ => return None,
    };
    Some(Input::Pointer(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> Event {
        Event::Key(KeyEvent::new(code, modifiers))
    }

    fn plain(code: KeyCode) -> Event {
        key(code, KeyModifiers::NONE)
    }

    struct FocusApp {
        tree: fusuma::Tree<12>,
    }
    impl App for FocusApp {
        fn pointer(&mut self, _: fusuma::Pointer) {}
        fn key(&mut self, _: fusuma::Key) {}
        fn wants_text(&self) -> bool {
            self.tree.wants_text()
        }
        fn semantics(&self, visit: &mut dyn FnMut(&fusuma::Semantic<'_>)) {
            self.tree.semantics().for_each(|semantic| visit(&semantic));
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

    #[test]
    fn focused_tree_chords_are_scoped_without_changing_legacy_or_text() {
        let mut tree = fusuma::Tree::<12>::new();
        let root = tree.column(None, fusuma::Style::new()).unwrap();
        let group = tree
            .hierarchy(Some(root), "Outline", fusuma::Style::new())
            .unwrap();
        let item = tree
            .hierarchy_item(Some(group), "Room", 0, None, true)
            .unwrap();
        let list = tree.list_item(Some(root), "Ordinary", false).unwrap();
        let field = tree.text_input(Some(root), "abc").unwrap();
        assert!(tree.focus(item));
        let mut app = FocusApp { tree };
        for code in [
            KeyCode::Home,
            KeyCode::End,
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Left,
            KeyCode::Right,
        ] {
            for modifiers in [
                KeyModifiers::CONTROL,
                KeyModifiers::ALT,
                KeyModifiers::SUPER,
                KeyModifiers::SHIFT,
            ] {
                let event = key(code, modifiers);
                assert_eq!(map_event_for(&event, &app), None);
                assert!(
                    map_event(&event, false).is_some(),
                    "legacy mapper unchanged"
                );
            }
        }
        assert_eq!(
            map_event_for(&plain(KeyCode::Home), &app),
            Some(Input::Key(Key::Home))
        );
        assert_eq!(
            map_event_for(&key(KeyCode::Tab, KeyModifiers::SHIFT), &app),
            Some(Input::Key(Key::Prev))
        );
        assert!(app.tree.focus(list));
        assert_eq!(
            map_event_for(&key(KeyCode::Right, KeyModifiers::CONTROL), &app),
            Some(Input::Key(Key::Right))
        );
        assert!(app.tree.focus(field));
        assert_eq!(
            map_event_for(&key(KeyCode::Home, KeyModifiers::SHIFT), &app),
            Some(Input::Edit(Edit::Home(true)))
        );
        assert_eq!(
            map_event_for(&key(KeyCode::Right, KeyModifiers::CONTROL), &app),
            Some(Input::Edit(Edit::WordRight(false)))
        );
    }

    #[test]
    fn keys_move_the_focus_and_press() {
        let k = |code| map_event(&plain(code), false);
        assert_eq!(k(KeyCode::Tab), Some(Input::Key(Key::Next)));
        assert_eq!(k(KeyCode::BackTab), Some(Input::Key(Key::Prev)));
        assert_eq!(
            map_event(&key(KeyCode::Tab, KeyModifiers::SHIFT), false),
            Some(Input::Key(Key::Prev))
        );
        assert_eq!(k(KeyCode::Enter), Some(Input::Key(Key::Activate)));
        assert_eq!(k(KeyCode::Esc), Some(Input::Key(Key::Cancel)));
        assert_eq!(k(KeyCode::Left), Some(Input::Key(Key::Left)));
        assert_eq!(k(KeyCode::Down), Some(Input::Key(Key::Down)));
        assert_eq!(k(KeyCode::Backspace), None, "no field: nothing to edit");
        assert_eq!(k(KeyCode::F(5)), None);
    }

    #[test]
    fn home_and_end_navigate_without_overriding_text_editing() {
        assert_eq!(
            map_event(&plain(KeyCode::Home), false),
            Some(Input::Key(Key::Home))
        );
        assert_eq!(
            map_event(&plain(KeyCode::End), false),
            Some(Input::Key(Key::End))
        );
        assert_eq!(
            map_event(&plain(KeyCode::Home), true),
            Some(Input::Edit(Edit::Home(false)))
        );
        assert_eq!(
            map_event(&plain(KeyCode::End), true),
            Some(Input::Edit(Edit::End(false)))
        );
        assert_eq!(
            map_event(&key(KeyCode::Home, KeyModifiers::SHIFT), true),
            Some(Input::Edit(Edit::Home(true)))
        );
        assert_eq!(
            map_event(&key(KeyCode::End, KeyModifiers::SHIFT), true),
            Some(Input::Edit(Edit::End(true)))
        );
    }

    #[test]
    fn with_a_text_field_the_keys_edit_and_characters_are_text() {
        let k = |e| map_event(&e, true);
        assert_eq!(
            k(plain(KeyCode::Char('ș'))),
            Some(Input::Text(InputText::new("ș")))
        );
        assert_eq!(
            k(key(KeyCode::Left, KeyModifiers::SHIFT)),
            Some(Input::Edit(Edit::Left(true)))
        );
        assert_eq!(
            k(plain(KeyCode::Backspace)),
            Some(Input::Edit(Edit::Backspace))
        );
        assert_eq!(
            k(key(KeyCode::Char('a'), KeyModifiers::CONTROL)),
            Some(Input::Edit(Edit::SelectAll))
        );
        assert_eq!(
            k(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            None,
            "a shortcut is not typed"
        );
        let mut release = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        assert_eq!(k(Event::Key(release)), None);
    }

    #[test]
    fn the_mouse_is_a_pointer_in_cells_and_resizes_are_in_cells() {
        let m = |kind| {
            map_event(
                &Event::Mouse(MouseEvent {
                    kind,
                    column: 7,
                    row: 3,
                    modifiers: KeyModifiers::NONE,
                }),
                false,
            )
        };
        let at = Point::new(7, 3);
        assert_eq!(
            m(MouseEventKind::Down(MouseButton::Left)),
            Some(Input::Pointer(Pointer::Down(at)))
        );
        assert_eq!(
            m(MouseEventKind::Drag(MouseButton::Left)),
            Some(Input::Pointer(Pointer::Move(at)))
        );
        assert_eq!(
            m(MouseEventKind::ScrollDown),
            Some(Input::Pointer(Pointer::Wheel(at, 3)))
        );
        assert_eq!(
            m(MouseEventKind::ScrollUp),
            Some(Input::Pointer(Pointer::Wheel(at, -3)))
        );
        assert_eq!(m(MouseEventKind::Down(MouseButton::Right)), None);
        assert_eq!(
            map_event(&Event::Resize(80, 24), false),
            Some(Input::Resize {
                width: 80,
                height: 24,
                scale_percent: 100
            })
        );
        assert_eq!(map_event(&Event::FocusLost, false), None);
    }

    #[test]
    fn undo_redo_and_word_moves_follow_ctrl_and_alt() {
        let k = |code, mods| map_event(&key(code, mods), true);
        assert_eq!(
            k(KeyCode::Char('z'), KeyModifiers::CONTROL),
            Some(Input::Edit(Edit::Undo))
        );
        assert_eq!(
            k(
                KeyCode::Char('Z'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            ),
            Some(Input::Edit(Edit::Redo))
        );
        assert_eq!(
            k(KeyCode::Char('y'), KeyModifiers::CONTROL),
            Some(Input::Edit(Edit::Redo))
        );
        assert_eq!(
            k(KeyCode::Left, KeyModifiers::CONTROL),
            Some(Input::Edit(Edit::WordLeft(false)))
        );
        assert_eq!(
            k(KeyCode::Right, KeyModifiers::ALT | KeyModifiers::SHIFT),
            Some(Input::Edit(Edit::WordRight(true)))
        );
        assert_eq!(
            k(KeyCode::Left, KeyModifiers::NONE),
            Some(Input::Edit(Edit::Left(false)))
        );
        // Without a field they mean nothing (or move the focus).
        assert_eq!(
            map_event(&key(KeyCode::Char('z'), KeyModifiers::CONTROL), false),
            None
        );
    }

    #[test]
    fn regression_tab_chords_use_context_without_changing_legacy_or_text() {
        let mut tree = fusuma::Tree::<12>::new();
        let root = tree.column(None, fusuma::Style::new()).unwrap();
        let group = tree.tab_bar(Some(root), fusuma::Style::new()).unwrap();
        let tab = tree.tab(Some(group), None, "Plan", true).unwrap();
        let row = tree.row(Some(root), fusuma::Style::new()).unwrap();
        let standalone = tree.tab(Some(row), None, "Legacy", false).unwrap();
        let field = tree.text_input(Some(root), "abc").unwrap();
        assert!(tree.focus(tab));
        let mut app = FocusApp { tree };
        for code in [KeyCode::Left, KeyCode::Right, KeyCode::Home, KeyCode::End] {
            for modifiers in [
                KeyModifiers::CONTROL,
                KeyModifiers::ALT,
                KeyModifiers::SUPER,
                KeyModifiers::SHIFT,
            ] {
                let event = key(code, modifiers);
                assert_eq!(map_event_for(&event, &app), None);
                assert!(map_event(&event, false).is_some());
            }
        }
        assert_eq!(
            map_event_for(&plain(KeyCode::Right), &app),
            Some(Input::Key(Key::Right))
        );
        assert_eq!(
            map_event_for(&key(KeyCode::Tab, KeyModifiers::SHIFT), &app),
            Some(Input::Key(Key::Prev))
        );
        assert!(app.tree.focus(standalone));
        assert_eq!(
            map_event_for(&key(KeyCode::Right, KeyModifiers::CONTROL), &app),
            Some(Input::Key(Key::Right))
        );
        assert!(app.tree.focus(field));
        assert_eq!(
            map_event_for(&key(KeyCode::Right, KeyModifiers::CONTROL), &app),
            Some(Input::Edit(Edit::WordRight(false)))
        );
    }
}
