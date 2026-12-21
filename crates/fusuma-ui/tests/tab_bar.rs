#![allow(clippy::unwrap_used)]
//! The tab bar is one tab stop; arrows are scoped to that bar, never global shortcuts.

use fusuma_render::Rect;
use fusuma_ui::{ActionKind, Key, Role, Style, Theme, Tree};

fn setup() -> (Tree<24>, [fusuma_ui::NodeId; 3], [fusuma_ui::NodeId; 2]) {
    let mut tree = Tree::<24>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let first = tree.tab_bar(Some(root), Style::new()).unwrap();
    let a = tree.tab(Some(first), None, "Plan", true).unwrap();
    let disabled = tree.tab(Some(first), None, "Section", false).unwrap();
    let b = tree.tab(Some(first), None, "Volume", false).unwrap();
    tree.set_enabled(disabled, false);
    let second = tree.tab_bar(Some(root), Style::new()).unwrap();
    let c = tree.tab(Some(second), None, "Input", false).unwrap();
    let d = tree.tab(Some(second), None, "Output", true).unwrap();
    let surface = sumie::new(400, 200).unwrap();
    tree.update(&surface, &Theme::FUSUMA, Rect::new(0, 0, 400, 200));
    (tree, [a, disabled, b], [c, d])
}

#[test]
fn regression_tabs_expose_tablist_and_tab_selected_semantics() {
    let (tree, [a, disabled, b], _) = setup();
    let bar = tree.parent_of(a).unwrap();
    assert_eq!(tree.semantic(bar).unwrap().role, Role::TabList);
    assert_eq!(tree.semantic(a).unwrap().role, Role::Tab);
    assert_eq!(tree.semantic(a).unwrap().selected, Some(true));
    assert_eq!(tree.semantic(b).unwrap().selected, Some(false));
    assert!(tree.semantic(disabled).unwrap().disabled);
}

#[test]
fn regression_each_tab_bar_is_one_stop_and_keys_stay_in_the_focused_bar() {
    let (mut tree, [a, disabled, b], [c, d]) = setup();
    tree.key(Key::Next);
    assert_eq!(tree.focused(), Some(a));
    tree.key(Key::Right);
    assert_eq!(tree.focused(), Some(b));
    let action = tree.pop_action().unwrap();
    assert_eq!((action.source, action.kind), (b, ActionKind::Selected));
    tree.key(Key::Right);
    assert_eq!(tree.focused(), Some(a), "wrap within first bar only");
    assert_eq!(tree.pop_action().unwrap().source, a);
    assert_ne!(tree.focused(), Some(disabled));
    tree.key(Key::Next);
    assert_eq!(
        tree.focused(),
        Some(d),
        "only selected row is the second bar's stop"
    );
    tree.key(Key::Left);
    assert_eq!(tree.focused(), Some(c));
    assert_eq!(tree.pop_action().unwrap().source, c);
}

#[test]
fn regression_empty_or_disabled_groups_do_not_trap_tab_and_text_arrows_are_untouched() {
    let mut tree = Tree::<12>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let empty = tree.tab_bar(Some(root), Style::new()).unwrap();
    let disabled = tree.tab_bar(Some(root), Style::new()).unwrap();
    let a = tree.tab(Some(disabled), None, "Unavailable", true).unwrap();
    tree.set_enabled(a, false);
    let input = tree.text_input(Some(root), "abc").unwrap();
    let surface = sumie::new(240, 100).unwrap();
    tree.update(&surface, &Theme::FUSUMA, Rect::new(0, 0, 240, 100));
    assert_eq!(tree.semantic(empty).unwrap().role, Role::TabList);
    tree.key(Key::Next);
    assert_eq!(tree.focused(), Some(input));
    tree.set_input_cursor(input, 1);
    tree.key(Key::Right);
    assert_eq!(tree.input_cursor(input), Some((2, 2)));
    assert_eq!(tree.focused(), Some(input));
    assert_eq!(tree.pop_action(), None);
}

#[test]
fn regression_home_and_end_use_the_focused_group_and_skip_disabled() {
    let (mut tree, [a, _, b], [_, d]) = setup();
    assert!(tree.focus(a));
    tree.key(Key::End);
    assert_eq!(tree.focused(), Some(b));
    assert_eq!(tree.pop_action().unwrap().source, b);
    tree.key(Key::Home);
    assert_eq!(tree.focused(), Some(a));
    assert_eq!(tree.pop_action().unwrap().source, a);
    assert_ne!(tree.focused(), Some(d));
}

#[test]
fn regression_rejected_selection_keeps_roving_focus_and_tab_exits_group() {
    let (mut tree, [a, _, b], [_, selected_other]) = setup();
    assert!(tree.focus(a));
    tree.key(Key::Right);
    assert_eq!(tree.focused(), Some(b));
    assert_eq!(tree.pop_action().unwrap().source, b);
    tree.set_checked(a, true); // controlled caller rejected b
    assert!(tree.is_checked(a));
    assert!(!tree.is_checked(b));
    assert_eq!(tree.focused(), Some(b));
    tree.key(Key::Next);
    assert_eq!(tree.focused(), Some(selected_other));
    assert_eq!(tree.pop_action(), None);
}

#[test]
fn regression_assist_tab_key_uses_named_group_and_rejects_disabled_or_unrelated_keys() {
    use fusuma_ui::{Assist, Assisted};
    let (mut tree, [a, disabled, b], _) = setup();
    assert_eq!(
        tree.assist(Assist::TabKey(disabled, Key::Right)),
        Assisted::Ignored
    );
    assert_eq!(tree.assist(Assist::TabKey(a, Key::Down)), Assisted::Ignored);
    assert_eq!(tree.assist(Assist::TabKey(a, Key::Right)), Assisted::Done);
    assert_eq!(tree.focused(), Some(b));
    assert_eq!(tree.pop_action().unwrap().source, b);
}
