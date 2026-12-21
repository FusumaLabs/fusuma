#![allow(clippy::unwrap_used)]
//! Checked property proposals are applied by the application, not by the editor.
use core::cell::Cell;
use fusuma::{CheckedEditError, Host, PropertyEdit, View, property_grid, property_row, slider};
use fusuma_ui::{Key, Role, Tree};

#[test]
fn accepted_proposal_replaces_the_target_only_after_validation() {
    let mut value = 5;
    let result = PropertyEdit::new(u32::MAX, 8).apply_to(u32::MAX, &mut value, |old, new| {
        assert_eq!((*old, *new), (5, 8));
        Ok::<(), &'static str>(())
    });
    assert_eq!(result, Ok(()));
    assert_eq!(value, 8);
}

#[test]
fn rejection_preserves_the_noncopy_proposal_error_and_committed_value() {
    let mut value = String::from("original");
    let edit = PropertyEdit::new(70000, String::from("invalid"));
    let result = edit.apply_to(70000, &mut value, |old, new| {
        assert_eq!(old, "original");
        assert_eq!(new, "invalid");
        Err("rejected")
    });
    assert_eq!(value, "original");
    assert_eq!(
        result,
        Err(CheckedEditError::Rejected {
            edit: PropertyEdit::new(70000, String::from("invalid")),
            error: "rejected",
        })
    );
}

#[test]
fn wrong_target_returns_proposal_without_calling_the_validator() {
    let called = Cell::new(false);
    let mut value = 5;
    let result = PropertyEdit::new(70000, 8).apply_to(1, &mut value, |_, _| {
        called.set(true);
        Ok::<(), ()>(())
    });
    assert!(!called.get());
    assert_eq!(value, 5);
    assert_eq!(
        result,
        Err(CheckedEditError::WrongProperty(PropertyEdit::new(70000, 8)))
    );
    let Err(CheckedEditError::WrongProperty(edit)) = result else {
        panic!("the wrong target must return its proposal");
    };
    edit.apply_to(70000, &mut value, |_, _| Ok::<(), ()>(()))
        .unwrap();
    assert_eq!(value, 8);
}

#[test]
fn slider_keyboard_proposals_are_rejected_or_committed_by_the_application() {
    const OPACITY: u32 = u32::MAX;
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Msg {
        Opacity(PropertyEdit<u16>),
    }
    fn view(value: u16) -> impl View<Msg> {
        property_grid((property_row(
            "Opacity",
            slider(value).on_change(|v| Msg::Opacity(PropertyEdit::new(OPACITY, v))),
            100,
            false,
            "",
        ),))
    }
    let mut value = 500;
    let mut tree = Tree::<16>::new();
    let mut host = Host::<Msg, 8>::new();
    host.sync(&mut tree, None, &view(value)).unwrap();
    let id = tree
        .semantics()
        .find(|s| s.role == Role::Slider)
        .unwrap()
        .id;
    assert!(tree.focus(id));

    tree.key(Key::Right);
    let action = tree.pop_action().unwrap();
    let Msg::Opacity(proposal) = host.message(&tree, action).unwrap();
    assert_eq!(proposal, PropertyEdit::new(OPACITY, 550));
    // The widget is optimistic; the application rejects the proposal, then
    // restores its controlled value on the next sync.
    assert_eq!(tree.slider_value(id), Some(550));
    assert_eq!(
        proposal.apply_to(OPACITY, &mut value, |_, new| {
            if *new <= 525 { Ok(()) } else { Err("too high") }
        }),
        Err(CheckedEditError::Rejected {
            edit: proposal,
            error: "too high"
        })
    );
    assert_eq!(value, 500);
    host.sync(&mut tree, None, &view(value)).unwrap();
    assert_eq!(tree.slider_value(id), Some(500));
    assert_eq!(tree.focused(), Some(id));

    tree.key(Key::Left);
    let action = tree.pop_action().unwrap();
    let Msg::Opacity(proposal) = host.message(&tree, action).unwrap();
    assert_eq!(proposal, PropertyEdit::new(OPACITY, 450));
    proposal
        .apply_to(OPACITY, &mut value, |_, new| {
            if *new <= 525 { Ok(()) } else { Err("too high") }
        })
        .unwrap();
    host.sync(&mut tree, None, &view(value)).unwrap();
    assert_eq!(value, 450);
    assert_eq!(tree.slider_value(id), Some(450));
    assert_eq!(tree.focused(), Some(id));
}
