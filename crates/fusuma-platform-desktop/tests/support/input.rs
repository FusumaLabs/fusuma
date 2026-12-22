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
    let d = device(false, false);
    assert_eq!(d.form_factor(), fusuma::FormFactor::Desktop);
    assert!(d.inputs.has(fusuma::Inputs::POINTER) && d.inputs.has(fusuma::Inputs::KEYS));
    assert!(!d.inputs.has(fusuma::Inputs::TOUCH));
    assert!(device(true, false).inputs.has(fusuma::Inputs::TOUCH));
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
fn regression_android_content_rect_changes_without_window_resize() {
    let window = (1080, 2400);
    let bars = [0, 100, 1080, 2350];
    let keyboard = [0, 100, 1080, 1600];
    let initial = changed_system_insets(fusuma::Insets::all(0), bars, window, 1).unwrap();
    assert_eq!((initial.top, initial.bottom), (100, 50));
    assert_eq!(changed_system_insets(initial, bars, window, 1), None);

    // Both content-rect callbacks have the same window size and need a new
    // Screen on show *and* hide, even if no winit Resized event is delivered.
    let shown = changed_system_insets(initial, keyboard, window, 1).unwrap();
    assert_eq!((shown.top, shown.bottom), (100, 800));
    assert_eq!(changed_system_insets(shown, keyboard, window, 1), None);
    assert_eq!(changed_system_insets(shown, bars, window, 1), Some(initial));

    // The same native content rectangle has different app-space insets after zoom.
    let scaled = changed_system_insets(shown, keyboard, window, 2).unwrap();
    assert_eq!((scaled.top, scaled.bottom), (50, 400));
    assert_eq!(changed_system_insets(scaled, keyboard, window, 2), None);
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

#[test]
fn a_linux_phone_keeps_phone_layout_and_touch_after_first_contact_and_resize() {
    for seen in [false, true] {
        let phone = device(seen, true);
        assert_eq!(phone.form_factor(), fusuma::FormFactor::Phone);
        assert!(phone.inputs.has(fusuma::Inputs::TOUCH));
        assert!(phone.inputs.has(fusuma::Inputs::POINTER));
        assert!(phone.inputs.has(fusuma::Inputs::KEYS));
        let resized = fusuma::Screen {
            width: 1080,
            height: 2400,
            ..phone
        };
        assert_eq!(resized.form_factor(), fusuma::FormFactor::Phone);
    }
    assert_eq!(
        device(true, false).form_factor(),
        fusuma::FormFactor::Desktop
    );
}
