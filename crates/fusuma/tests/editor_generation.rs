//! Declarative reconciliation must invalidate old editor guards, even after ABA.
use fusuma::{EditorGuard, Host, text_field};
use fusuma_ui::{Role, Tree};

#[test]
fn declarative_text_round_trip_invalidates_guard_in_same_focus_session() {
    let mut tree = Tree::<8>::new();
    let mut host = Host::<(), 8>::new();
    host.sync(&mut tree, None, &text_field("ab")).unwrap();
    let field = tree
        .semantics()
        .find(|s| s.role == Role::TextField)
        .unwrap()
        .id;
    assert!(tree.focus(field));
    let state = tree.editor_state().unwrap();
    let old = EditorGuard {
        owner: field,
        epoch: state.epoch,
        generation: state.generation,
        text: "ab",
        selection: (2, 2),
        preedit: "",
        preedit_selection: (0, 0),
    };
    let mut control = tree.clone();
    assert!(
        control.editor_replace(old, 0..2, "ok"),
        "current guard must be usable"
    );
    host.sync(&mut tree, None, &text_field("xy")).unwrap();
    host.sync(&mut tree, None, &text_field("ab")).unwrap();
    let current = tree.editor_state().unwrap();
    assert_eq!(current.owner, old.owner);
    assert_eq!(current.epoch, old.epoch);
    assert_eq!(current.text, old.text);
    assert_eq!((current.cursor, current.anchor), old.selection);
    assert_ne!(current.generation, old.generation);
    assert!(!tree.editor_replace(old, 0..2, "bad"));
}
