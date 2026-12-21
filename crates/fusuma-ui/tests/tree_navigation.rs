//! Regression tests for the allocation-free visible-tree navigation model.
use fusuma_ui::tree_navigation::{Key, Outcome, Row, navigate};

fn rows() -> [Row; 7] {
    [
        Row::branch(0, true, true),
        Row::branch(1, true, false),
        Row::leaf(2, false),
        Row::leaf(2, true),
        Row::branch(1, false, true),
        Row::leaf(0, false),
        Row::leaf(0, true),
    ]
}

#[test]
fn regression_navigation_skips_disabled_rows_without_losing_children() {
    let r = rows();
    assert_eq!(navigate(&r, Some(0), Key::Down), Some(Outcome::Select(3)));
    assert_eq!(navigate(&r, Some(0), Key::Right), Some(Outcome::Select(3)));
    assert_eq!(navigate(&r, Some(3), Key::Left), Some(Outcome::Select(0)));
    assert_eq!(navigate(&r, Some(3), Key::Down), Some(Outcome::Select(4)));
    assert_eq!(navigate(&r, Some(4), Key::Right), Some(Outcome::Expand(4)));
    assert_eq!(navigate(&r, Some(4), Key::Left), Some(Outcome::Select(0)));
}

#[test]
fn regression_navigation_boundaries_stale_and_disabled_selection() {
    let r = rows();
    assert_eq!(navigate(&r, None, Key::Down), Some(Outcome::Select(0)));
    assert_eq!(navigate(&r, None, Key::Up), Some(Outcome::Select(6)));
    assert_eq!(navigate(&r, Some(6), Key::Down), None);
    assert_eq!(navigate(&r, Some(0), Key::Up), None);
    assert_eq!(navigate(&r, Some(usize::MAX), Key::Left), None);
    assert_eq!(navigate(&r, Some(1), Key::Activate), None);
    assert_eq!(navigate(&[], None, Key::Home), None);
    assert_eq!(navigate(&r, Some(3), Key::Home), Some(Outcome::Select(0)));
    assert_eq!(navigate(&r, Some(3), Key::End), Some(Outcome::Select(6)));
    assert_eq!(navigate(&r, Some(0), Key::Left), Some(Outcome::Collapse(0)));
    assert_eq!(
        navigate(&r, Some(4), Key::Activate),
        Some(Outcome::Expand(4))
    );
    assert_eq!(navigate(&r, Some(3), Key::Activate), None);
    assert_eq!(
        navigate(&r, Some(0), Key::Activate),
        Some(Outcome::Collapse(0))
    );
    assert_eq!(navigate(&r, Some(1), Key::Right), None);
    // A selected ID that disappeared is treated like no selection, as in Dodai's view.
    assert_eq!(
        navigate(&r, Some(usize::MAX), Key::Down),
        Some(Outcome::Select(0))
    );
    assert_eq!(
        navigate(&r, Some(usize::MAX), Key::Up),
        Some(Outcome::Select(6))
    );
    // Directional navigation can recover when a selected row became disabled.
    assert_eq!(navigate(&r, Some(1), Key::Down), Some(Outcome::Select(3)));
    assert_eq!(navigate(&r, Some(1), Key::Up), Some(Outcome::Select(0)));
    assert_eq!(navigate(&r, Some(1), Key::Home), Some(Outcome::Select(0)));
    assert_eq!(navigate(&r, Some(1), Key::End), Some(Outcome::Select(6)));
    assert_eq!(navigate(&[Row::leaf(0, false)], None, Key::End), None);
}

#[test]
fn regression_disabled_branches_are_not_toggled_but_their_children_remain_reachable() {
    let rows = [
        Row::branch(0, true, true),
        Row::branch(1, true, false),
        Row::leaf(2, true),
    ];
    assert_eq!(
        navigate(&rows, Some(0), Key::Right),
        Some(Outcome::Select(2))
    );
    assert_eq!(navigate(&rows, Some(1), Key::Right), None);
    assert_eq!(navigate(&rows, Some(1), Key::Left), None);
    assert_eq!(navigate(&rows, Some(1), Key::Activate), None);
    assert_eq!(
        navigate(&rows, Some(2), Key::Left),
        Some(Outcome::Select(0))
    );
}

#[test]
fn regression_leaf_activation_does_not_toggle_or_select_again() {
    let rows = [Row::leaf(0, true), Row::branch(0, false, true)];
    assert_eq!(navigate(&rows, Some(0), Key::Activate), None);
    assert_eq!(
        navigate(&rows, Some(1), Key::Activate),
        Some(Outcome::Expand(1))
    );
}

#[test]
fn regression_caller_resolves_stable_identity_again_after_reorder_and_collapse() {
    // IDs are caller-owned, not indexes or Tree node handles. The model never stores either.
    let before = [
        (90_u32, Row::branch(0, true, true)),
        (40, Row::leaf(1, true)),
        (70, Row::leaf(0, true)),
    ];
    let after_reorder = [
        (70_u32, Row::leaf(0, true)),
        (90, Row::branch(0, true, true)),
        (40, Row::leaf(1, true)),
    ];
    let selected_id = 40;
    let at = after_reorder.iter().position(|(id, _)| *id == selected_id);
    let rows = after_reorder.map(|(_, row)| row);
    assert_eq!(navigate(&rows, at, Key::Left), Some(Outcome::Select(1)));
    assert_eq!(after_reorder[1].0, 90);
    assert_ne!(
        before[1].0, after_reorder[1].0,
        "old index identifies another row"
    );
    // The branch remains present after an explicit collapse, so focus can be restored to it by ID.
    let collapsed = [
        (70_u32, Row::leaf(0, true)),
        (90, Row::branch(0, false, true)),
    ];
    assert!(collapsed.iter().all(|(id, _)| *id != selected_id));
    let parent_index = collapsed.iter().position(|(id, _)| *id == 90);
    assert_eq!(parent_index, Some(1));
    assert_eq!(
        navigate(&collapsed.map(|(_, row)| row), parent_index, Key::Right),
        Some(Outcome::Expand(1))
    );
    // Actual post-layout focus/reveal needs the UI adapter; no focus or scroll is asserted here.
}

#[test]
fn regression_home_end_do_not_emit_selection_when_already_at_edge() {
    let rows = [Row::leaf(0, true), Row::leaf(0, false), Row::leaf(0, true)];
    assert_eq!(navigate(&rows, Some(0), Key::Home), None);
    assert_eq!(navigate(&rows, Some(2), Key::End), None);
    assert_eq!(navigate(&rows, None, Key::Home), Some(Outcome::Select(0)));
    assert_eq!(navigate(&rows, None, Key::End), Some(Outcome::Select(2)));
}

#[test]
fn regression_right_never_selects_an_unrelated_sibling() {
    let rows = [Row::branch(0, true, true), Row::leaf(0, true)];
    assert_eq!(navigate(&rows, Some(0), Key::Right), None);
    assert_eq!(navigate(&rows, Some(1), Key::Left), None);
}
