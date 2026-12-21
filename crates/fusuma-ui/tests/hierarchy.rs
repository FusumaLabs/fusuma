//! End-to-end contracts for a controlled native hierarchy.
use fusuma_render::Rect;
use fusuma_ui::{ActionKind, Key, Role, Style, Theme, Tree};

#[test]
fn keyboard_is_scoped_to_the_focused_tree_and_skips_disabled_rows() {
    let mut t = Tree::<24>::new();
    let root = t.column(None, Style::new()).unwrap();
    let left = t
        .hierarchy(Some(root), "Scene hierarchy", Style::new())
        .unwrap();
    let a = t
        .hierarchy_item(Some(left), "A", 0, Some(true), true)
        .unwrap();
    let disabled = t
        .hierarchy_item(Some(left), "disabled", 1, None, false)
        .unwrap();
    t.set_enabled(disabled, false);
    let child = t
        .hierarchy_item(Some(left), "child", 1, None, false)
        .unwrap();
    let right = t
        .hierarchy(Some(root), "Scene hierarchy", Style::new())
        .unwrap();
    let other = t
        .hierarchy_item(Some(right), "other", 0, None, false)
        .unwrap();
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 240, 320));
    assert!(t.focus(a));
    t.key(Key::Down);
    assert_eq!(t.focused(), Some(child));
    let action = t.pop_action().unwrap();
    assert_eq!((action.source, action.kind), (child, ActionKind::Selected));
    t.key(Key::Down);
    assert_eq!(t.focused(), Some(child), "must not leave the hierarchy");
    assert!(t.pop_action().is_none());
    assert!(t.focus(other));
    t.key(Key::Down);
    assert_eq!(t.focused(), Some(other), "no wrap into the other hierarchy");
}

#[test]
fn expand_collapse_is_a_controlled_request_and_described_semantically() {
    let mut t = Tree::<8>::new();
    let group = t.hierarchy(None, "Scene hierarchy", Style::new()).unwrap();
    let branch = t
        .hierarchy_item(Some(group), "Scene", 0, Some(false), true)
        .unwrap();
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 120, 80));
    assert_eq!(t.semantic(group).unwrap().role, Role::Tree);
    let s = t.semantic(branch).unwrap();
    assert_eq!(
        (s.role, s.level, s.expanded),
        (Role::TreeItem, Some(1), Some(false))
    );
    assert!(t.focus(branch));
    t.key(Key::Right);
    let action = t.pop_action().unwrap();
    assert_eq!(
        (action.source, action.kind),
        (branch, ActionKind::Toggled(true))
    );
    assert_eq!(
        t.semantic(branch).unwrap().expanded,
        Some(false),
        "the app owns expansion"
    );
    t.set_hierarchy_item(branch, 0, Some(true));
    assert_eq!(t.semantic(branch).unwrap().expanded, Some(true));
    t.key(Key::Left);
    assert_eq!(t.pop_action().unwrap().kind, ActionKind::Toggled(false));
}

#[test]
fn disclosure_pointer_and_assist_request_do_not_change_controlled_state() {
    use fusuma_render::Point;
    use fusuma_ui::{Assist, Assisted, Pointer};
    let mut t = Tree::<8>::new();
    let group = t.hierarchy(None, "Scene hierarchy", Style::new()).unwrap();
    let row = t
        .hierarchy_item(Some(group), "Scene", 0, Some(false), true)
        .unwrap();
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 120, 80));
    let r = t.rect(row).unwrap();
    let disclosure = Point::new(r.x + 1, r.y + 1);
    t.pointer(Pointer::Down(disclosure));
    t.pointer(Pointer::Up(disclosure));
    assert_eq!(t.pop_action().unwrap().kind, ActionKind::Toggled(true));
    assert_eq!(t.semantic(row).unwrap().expanded, Some(false));
    // Sliding between the label and disclosure is not a click on either control.
    let label = Point::new(r.right() - 1, r.y + 1);
    t.pointer(Pointer::Down(label));
    t.pointer(Pointer::Up(disclosure));
    assert!(t.pop_action().is_none());
    t.pointer(Pointer::Down(disclosure));
    t.pointer(Pointer::Up(label));
    assert!(t.pop_action().is_none());
    assert_eq!(t.assist(Assist::Expand(row, true)), Assisted::Done);
    assert_eq!(t.pop_action().unwrap().kind, ActionKind::Toggled(true));
    t.set_hierarchy_item(row, 0, Some(true));
    assert_eq!(t.assist(Assist::Expand(row, true)), Assisted::Ignored);
    assert_eq!(t.assist(Assist::Expand(row, false)), Assisted::Done);
    assert_eq!(t.pop_action().unwrap().kind, ActionKind::Toggled(false));
}

#[test]
fn tab_treats_the_hierarchy_as_one_stop_and_keys_do_not_wrap() {
    use fusuma_ui::ButtonVariant;
    let mut t = Tree::<12>::new();
    let root = t.column(None, Style::new()).unwrap();
    let before = t
        .button(Some(root), "before", ButtonVariant::Primary)
        .unwrap();
    let group = t
        .hierarchy(Some(root), "Scene hierarchy", Style::new())
        .unwrap();
    let a = t.hierarchy_item(Some(group), "A", 0, None, false).unwrap();
    let b = t.hierarchy_item(Some(group), "B", 0, None, true).unwrap();
    let after = t
        .button(Some(root), "after", ButtonVariant::Primary)
        .unwrap();
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 240, 240));
    assert!(t.focus(before));
    t.key(Key::Next);
    assert_eq!(t.focused(), Some(b));
    t.key(Key::Up);
    assert_eq!(t.focused(), Some(a));
    t.key(Key::Next);
    assert_eq!(t.focused(), Some(after));
}

#[test]
fn assist_tree_key_reveals_the_new_focused_row_after_layout() {
    use fusuma_ui::{Assist, Assisted, Length};
    let mut t = Tree::<24>::new();
    let scroll = t
        .scroll(
            None,
            Style::new()
                .height(Length::Fixed(60))
                .width(Length::Fixed(140)),
        )
        .unwrap();
    let group = t
        .hierarchy(Some(scroll), "Outline", Style::new().width(Length::Fill(1)))
        .unwrap();
    let first = t
        .hierarchy_item(Some(group), "First", 0, None, true)
        .unwrap();
    let mut last = first;
    for _ in 0..8 {
        last = t
            .hierarchy_item(Some(group), "More", 0, None, false)
            .unwrap();
    }
    let screen = sumie::new(8, 8).unwrap();
    let bounds = Rect::new(0, 0, 140, 60);
    t.update(&screen, &Theme::DARK, bounds);
    assert_eq!(t.scroll_offset(scroll), Some(0));
    assert_eq!(t.assist(Assist::TreeKey(first, Key::End)), Assisted::Done);
    assert_eq!(t.focused(), Some(last));
    t.update(&screen, &Theme::DARK, bounds);
    assert!(t.scroll_offset(scroll).unwrap() > 0);
    t.scroll_to(scroll, 0);
    t.update(&screen, &Theme::DARK, bounds);
    assert_eq!(t.assist(Assist::Reveal(last)), Assisted::Done);
    t.update(&screen, &Theme::DARK, bounds);
    assert!(t.scroll_offset(scroll).unwrap() > 0);
}

#[test]
fn native_keyboard_agrees_with_the_visible_preorder_model() {
    use fusuma_ui::tree_navigation::{Key as ModelKey, Outcome, Row, navigate};
    let rows = [
        Row::branch(0, true, true),
        Row::branch(1, true, false),
        Row::leaf(2, false),
        Row::leaf(2, true),
        Row::branch(1, false, true),
        Row::leaf(0, true),
    ];
    let keys = [
        (Key::Up, ModelKey::Up),
        (Key::Down, ModelKey::Down),
        (Key::Left, ModelKey::Left),
        (Key::Right, ModelKey::Right),
        (Key::Home, ModelKey::Home),
        (Key::End, ModelKey::End),
        (Key::Activate, ModelKey::Activate),
    ];
    let screen = sumie::new(8, 8).unwrap();
    for current in (0..rows.len()).filter(|&i| rows[i].enabled) {
        for (native, model) in keys {
            let mut t = Tree::<12>::new();
            let group = t.hierarchy(None, "Outline", Style::new()).unwrap();
            let ids = rows.map(|row| {
                t.hierarchy_item(Some(group), "row", row.depth, row.expanded, false)
                    .unwrap()
            });
            for (id, row) in ids.iter().zip(rows) {
                t.set_enabled(*id, row.enabled);
            }
            t.set_checked(ids[current], true);
            t.update(&screen, &Theme::DARK, Rect::new(0, 0, 180, 400));
            assert!(t.focus(ids[current]));
            t.key(native);
            let expected = navigate(&rows, Some(current), model);
            match expected {
                Some(Outcome::Select(i)) => {
                    assert_eq!(t.focused(), Some(ids[i]), "{current} {native:?}");
                    let a = t.pop_action().unwrap();
                    assert_eq!((a.source, a.kind), (ids[i], ActionKind::Selected));
                }
                Some(Outcome::Expand(i)) | Some(Outcome::Collapse(i)) => {
                    assert_eq!(t.focused(), Some(ids[i]));
                    let a = t.pop_action().unwrap();
                    assert_eq!(a.source, ids[i]);
                    assert_eq!(
                        a.kind,
                        ActionKind::Toggled(matches!(expected, Some(Outcome::Expand(_))))
                    );
                }
                None => {
                    assert_eq!(t.focused(), Some(ids[current]), "{current} {native:?}");
                    if native == Key::Activate && rows[current].expanded.is_none() {
                        let action = t.pop_action().unwrap();
                        assert_eq!(
                            (action.source, action.kind),
                            (ids[current], ActionKind::Clicked)
                        );
                    } else {
                        assert!(t.pop_action().is_none(), "{current} {native:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn selected_leaf_activation_is_delivered_once_even_through_accessibility() {
    use fusuma_ui::{Assist, Assisted};
    let mut t = Tree::<4>::new();
    let group = t.hierarchy(None, "Outline", Style::new()).unwrap();
    let leaf = t
        .hierarchy_item(Some(group), "Mesh", 0, None, true)
        .unwrap();
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 120, 80));
    assert!(t.focus(leaf));
    t.key(Key::Activate);
    assert_eq!(t.pop_action().unwrap().kind, ActionKind::Clicked);
    assert!(t.pop_action().is_none());
    assert_eq!(t.assist(Assist::Click(leaf)), Assisted::Done);
    assert_eq!(t.pop_action().unwrap().kind, ActionKind::Clicked);
    assert!(t.pop_action().is_none());
}

#[test]
fn rejected_assist_tree_keys_do_not_move_focus_or_dispatch() {
    use fusuma_ui::{Assist, Assisted};
    let mut t = Tree::<8>::new();
    let root = t.column(None, Style::new()).unwrap();
    let group = t.hierarchy(Some(root), "Outline", Style::new()).unwrap();
    let a = t.hierarchy_item(Some(group), "A", 0, None, true).unwrap();
    let b = t.hierarchy_item(Some(group), "B", 0, None, false).unwrap();
    // Metadata alone cannot turn a row outside a hierarchy container into an input scope.
    let stray = t.list_item(Some(root), "Stray", false).unwrap();
    t.set_hierarchy_item(stray, 0, Some(false));
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 180, 160));
    assert!(t.focus(a));
    assert_eq!(t.assist(Assist::TreeKey(b, Key::Next)), Assisted::Ignored);
    assert_eq!(
        t.assist(Assist::TreeKey(stray, Key::Right)),
        Assisted::Ignored
    );
    assert_eq!(t.assist(Assist::Expand(stray, true)), Assisted::Ignored);
    assert_eq!(t.focused(), Some(a));
    assert!(t.pop_action().is_none());
}

#[test]
fn a_hierarchy_row_requires_a_live_hierarchy_parent() {
    use fusuma_ui::{BuildError, Role};
    let mut t = Tree::<8>::new();
    let root = t.column(None, Style::new()).unwrap();
    assert_eq!(
        t.hierarchy_item(None, "bad", 0, None, false),
        Err(BuildError::NoSuchParent)
    );
    assert_eq!(
        t.hierarchy_item(Some(root), "bad", 0, None, false),
        Err(BuildError::NotContainer)
    );
    let item = t.list_item(Some(root), "ordinary", false).unwrap();
    t.set_hierarchy_item(item, 1, Some(false));
    assert_eq!(t.semantic(item).unwrap().role, Role::ListItem);
    assert_eq!(t.hierarchy_depth(item), None);
}

#[test]
fn tab_uses_one_stop_per_tree_with_selected_rows_at_the_end() {
    use fusuma_ui::ButtonVariant;
    let mut t = Tree::<128>::new();
    let root = t.column(None, Style::new()).unwrap();
    let before = t
        .button(Some(root), "Before", ButtonVariant::Primary)
        .unwrap();
    let group1 = t.hierarchy(Some(root), "First", Style::new()).unwrap();
    let mut selected1 = before;
    for i in 0..48 {
        selected1 = t
            .hierarchy_item(Some(group1), "row", 0, None, i == 47)
            .unwrap();
    }
    let group2 = t.hierarchy(Some(root), "Second", Style::new()).unwrap();
    let mut selected2 = before;
    for i in 0..48 {
        selected2 = t
            .hierarchy_item(Some(group2), "row", 0, None, i == 47)
            .unwrap();
    }
    let after = t
        .button(Some(root), "After", ButtonVariant::Primary)
        .unwrap();
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 200, 4000));
    assert!(t.focus(before));
    t.key(Key::Next);
    assert_eq!(t.focused(), Some(selected1));
    t.key(Key::Next);
    assert_eq!(t.focused(), Some(selected2));
    t.key(Key::Next);
    assert_eq!(t.focused(), Some(after));
    t.key(Key::Prev);
    assert_eq!(t.focused(), Some(selected2));
    t.key(Key::Prev);
    assert_eq!(t.focused(), Some(selected1));
}

#[test]
fn a_focused_text_field_keeps_its_arrows_when_a_hierarchy_is_present() {
    let mut t = Tree::<8>::new();
    let root = t.column(None, Style::new()).unwrap();
    let group = t.hierarchy(Some(root), "Outline", Style::new()).unwrap();
    let row = t
        .hierarchy_item(Some(group), "Scene", 0, Some(false), true)
        .unwrap();
    let field = t.text_input(Some(root), "abc").unwrap();
    let screen = sumie::new(8, 8).unwrap();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, 180, 160));
    assert!(t.focus(field));
    t.key(Key::Left);
    t.key(Key::Right);
    assert_eq!(t.focused(), Some(field));
    assert_eq!(t.semantic(row).unwrap().expanded, Some(false));
    assert!(t.pop_action().is_none());
}
