#![allow(clippy::unwrap_used)]
//! Accessible stepping follows the same action path as keyboard stepping.
use fusuma_render::Rect;
use fusuma_ui::{Action, ActionKind, Assist, Assisted, CellMeasure, Key, Style, Theme, Tree};

fn frame<const N: usize>(tree: &mut Tree<N>) {
    tree.update(&CellMeasure, &Theme::DARK, Rect::new(0, 0, 120, 80));
}

#[test]
fn slider_step_emits_the_same_action_as_keys_and_set_slider_stays_silent() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let slider = tree.slider(Some(root), 500).unwrap();
    frame(&mut tree);
    assert!(tree.focus(slider));
    for (by, key, expected) in [(1, Key::Right, 550), (-1, Key::Left, 450)] {
        tree.set_slider(slider, 500);
        assert_eq!(
            tree.pop_action(),
            None,
            "programmatic setter must stay silent"
        );
        assert_eq!(tree.assist(Assist::Step(slider, by)), Assisted::Done);
        let from_assist = tree.pop_action().unwrap();
        assert_eq!(
            from_assist,
            Action {
                source: slider,
                kind: ActionKind::Changed(expected)
            }
        );
        assert_eq!(tree.pop_action(), None);
        tree.set_slider(slider, 500);
        tree.key(key);
        assert_eq!(tree.pop_action(), Some(from_assist));
        assert_eq!(tree.pop_action(), None);
    }
}

#[test]
fn step_clamps_at_bounds_handles_extreme_directions_and_never_queues_for_no_change() {
    let mut tree = Tree::<4>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let slider = tree.slider(Some(root), 980).unwrap();
    assert_eq!(tree.assist(Assist::Step(slider, i32::MAX)), Assisted::Done);
    assert_eq!(tree.slider_value(slider), Some(1000));
    assert_eq!(
        tree.pop_action(),
        Some(Action {
            source: slider,
            kind: ActionKind::Changed(1000)
        })
    );
    assert_eq!(tree.assist(Assist::Step(slider, 1)), Assisted::Done);
    assert_eq!(tree.assist(Assist::Step(slider, 0)), Assisted::Done);
    assert_eq!(tree.pop_action(), None);
    tree.set_slider(slider, 20);
    assert_eq!(tree.assist(Assist::Step(slider, i32::MIN)), Assisted::Done);
    assert_eq!(tree.slider_value(slider), Some(0));
    assert_eq!(
        tree.pop_action(),
        Some(Action {
            source: slider,
            kind: ActionKind::Changed(0)
        })
    );
    assert_eq!(tree.assist(Assist::Step(slider, -1)), Assisted::Done);
    assert_eq!(tree.pop_action(), None);
}

#[test]
fn splitter_step_matches_keyboard_change_then_release_even_at_boundaries() {
    let mut tree = Tree::<4>::new();
    let root = tree.row(None, Style::new()).unwrap();
    let splitter = tree.splitter(Some(root), 500).unwrap();
    assert!(tree.focus(splitter));
    assert_eq!(tree.assist(Assist::Step(splitter, 1)), Assisted::Done);
    let changed = tree.pop_action().unwrap();
    let released = tree.pop_action().unwrap();
    assert_eq!(
        changed,
        Action {
            source: splitter,
            kind: ActionKind::Changed(550)
        }
    );
    assert_eq!(
        released,
        Action {
            source: splitter,
            kind: ActionKind::Released
        }
    );
    assert_eq!(tree.pop_action(), None);
    tree.set_slider(splitter, 500);
    tree.key(Key::Right);
    assert_eq!(tree.pop_action(), Some(changed));
    assert_eq!(tree.pop_action(), Some(released));
    tree.set_slider(splitter, 1000);
    assert_eq!(tree.assist(Assist::Step(splitter, 1)), Assisted::Done);
    assert_eq!(tree.pop_action(), Some(released));
    assert_eq!(tree.assist(Assist::Step(splitter, 0)), Assisted::Done);
    assert_eq!(tree.pop_action(), None);
}

#[test]
fn step_refuses_disabled_blocked_and_stale_sliders() {
    let mut tree = Tree::<12>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let group = tree.column(Some(root), Style::new()).unwrap();
    let slider = tree.slider(Some(group), 500).unwrap();
    tree.set_enabled(group, false);
    frame(&mut tree);
    assert_eq!(tree.assist(Assist::Step(slider, 1)), Assisted::Ignored);
    assert_eq!(tree.slider_value(slider), Some(500));
    assert_eq!(tree.pop_action(), None);
    tree.set_enabled(group, true);
    frame(&mut tree);
    let dialog = tree.dialog(Some(root), Style::new()).unwrap();
    let inside = tree.slider(Some(dialog), 300).unwrap();
    tree.open_dialog(dialog);
    assert_eq!(tree.assist(Assist::Step(slider, 1)), Assisted::Ignored);
    assert_eq!(tree.slider_value(slider), Some(500));
    assert_eq!(tree.assist(Assist::Step(inside, 1)), Assisted::Done);
    assert_eq!(
        tree.pop_action(),
        Some(Action {
            source: inside,
            kind: ActionKind::Changed(350)
        })
    );
    tree.remove(inside);
    assert_eq!(tree.assist(Assist::Step(inside, 1)), Assisted::Gone);
    assert_eq!(tree.pop_action(), None);
}
