#![allow(clippy::unwrap_used)]
//! AccessKit requests reach the program through Runner's normal action queue.
use accesskit::{Action, ActionRequest, TreeId};
use fusuma::{Children, Env, Program, Runner, Task, slider};
use fusuma_access::{Outcome, ak_id, perform_on_app};
use fusuma_ui::{CellMeasure, Role};

struct SliderProgram;
#[derive(Clone, Copy)]
enum Msg {
    Changed(u16),
}
#[derive(Debug, PartialEq, Eq)]
struct State {
    value: u16,
    changes: u32,
}
impl Program for SliderProgram {
    type State = State;
    type Msg = Msg;
    fn init() -> State {
        State {
            value: 500,
            changes: 0,
        }
    }
    fn update(state: &mut State, Msg::Changed(value): Msg) -> Task<Msg> {
        state.value = value;
        state.changes += 1;
        Task::none()
    }
    fn view<'a>(state: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        (slider(state.value).on_change(Msg::Changed),)
    }
}

#[test]
fn accesskit_steps_reach_runner_update_and_survive_controlled_rebuild() {
    let mut runner = Runner::<SliderProgram, 8, 8, 8>::new(120, 80);
    runner.settle();
    runner.layout(&CellMeasure);
    let slider = runner
        .tree()
        .semantics()
        .find(|s| s.role == Role::Slider)
        .unwrap()
        .id;
    let request = |action| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: ak_id(slider),
        data: None,
    };
    assert_eq!(
        perform_on_app(&mut runner, &request(Action::Increment)),
        Outcome::Done
    );
    assert_eq!(
        *runner.state(),
        State {
            value: 550,
            changes: 1
        }
    );
    runner.settle();
    assert_eq!(runner.tree().slider_value(slider), Some(550));
    assert_eq!(
        perform_on_app(&mut runner, &request(Action::Decrement)),
        Outcome::Done
    );
    assert_eq!(
        *runner.state(),
        State {
            value: 500,
            changes: 2
        }
    );
    runner.settle();
    assert_eq!(runner.tree().slider_value(slider), Some(500));
}
