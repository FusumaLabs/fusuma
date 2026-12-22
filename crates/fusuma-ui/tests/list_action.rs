#![allow(clippy::unwrap_used)]
//! List-styled actions remain repeatable and do not alter selectable rows.
use fusuma_render::Rect;
use fusuma_ui::{ActionKind, Assist, Assisted, CellMeasure, Role, Style, Theme, Tree};

#[test]
fn action_is_repeatable_and_does_not_change_list_selection() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let selected = tree.list_item(Some(root), "Selected", true).unwrap();
    let action = tree.list_action(Some(root), "Navigate").unwrap();
    let other = tree.list_item(Some(root), "Other", false).unwrap();
    tree.update(&CellMeasure, &Theme::FUSUMA, Rect::new(0, 0, 400, 400));
    assert_eq!(tree.semantic(action).unwrap().role, Role::Button);
    assert_eq!(tree.semantic(action).unwrap().selected, None);
    for _ in 0..2 {
        assert_eq!(tree.assist(Assist::Click(action)), Assisted::Done);
        let event = tree.pop_action().unwrap();
        assert_eq!((event.source, event.kind), (action, ActionKind::Clicked));
        assert!(tree.is_checked(selected));
        assert!(!tree.is_checked(action));
    }
    assert!(tree.focus(action));
    tree.key(fusuma_ui::Key::Activate);
    let event = tree.pop_action().unwrap();
    assert_eq!((event.source, event.kind), (action, ActionKind::Clicked));
    tree.set_enabled(action, false);
    tree.update(&CellMeasure, &Theme::FUSUMA, Rect::new(0, 0, 400, 400));
    assert_eq!(tree.assist(Assist::Click(action)), Assisted::Ignored);
    assert!(tree.pop_action().is_none());
    tree.set_checked(action, true);
    assert!(tree.is_checked(selected));
    assert!(!tree.is_checked(action));
    assert_eq!(tree.assist(Assist::Click(other)), Assisted::Done);
    let event = tree.pop_action().unwrap();
    assert_eq!((event.source, event.kind), (other, ActionKind::Selected));
    assert!(!tree.is_checked(selected));
    assert!(tree.is_checked(other));
    assert_eq!(tree.assist(Assist::Click(other)), Assisted::Done);
    assert!(tree.pop_action().is_none());
}
