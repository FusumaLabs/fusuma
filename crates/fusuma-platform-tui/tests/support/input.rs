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
