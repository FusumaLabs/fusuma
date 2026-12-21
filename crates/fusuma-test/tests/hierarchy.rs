#![allow(clippy::unwrap_used)]
//! Full runner, renderer, input and controlled-state hierarchy fixture.
use fusuma::{Children, Env, HierarchyRow, Key, Program, Sub, Task, hierarchy};
use fusuma_test::Sim;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Select(u32),
    Expand(u32, bool),
    Shortcut,
}

const ROOT: HierarchyRow<'static> = HierarchyRow {
    id: u32::MAX,
    label: "Scene",
    depth: 0,
    expanded: Some(true),
    enabled: true,
};
const CAMERA: HierarchyRow<'static> = HierarchyRow {
    id: 70000,
    label: "Camera",
    depth: 1,
    expanded: None,
    enabled: true,
};
const HIDDEN: HierarchyRow<'static> = HierarchyRow {
    id: 3,
    label: "Locked mesh",
    depth: 1,
    expanded: None,
    enabled: false,
};
const LIGHT: HierarchyRow<'static> = HierarchyRow {
    id: 4,
    label: "Lights",
    depth: 0,
    expanded: None,
    enabled: true,
};

struct State {
    rows: [HierarchyRow<'static>; 4],
    len: usize,
    selected: u32,
    shortcuts: u32,
}
struct Demo;
impl Program for Demo {
    type State = State;
    type Msg = Msg;
    fn init() -> State {
        State {
            rows: [ROOT, CAMERA, HIDDEN, LIGHT],
            len: 4,
            selected: ROOT.id,
            shortcuts: 0,
        }
    }
    fn update(s: &mut State, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Select(id) => s.selected = id,
            Msg::Expand(id, open) if id == ROOT.id => {
                s.rows = [
                    HierarchyRow {
                        expanded: Some(open),
                        ..ROOT
                    },
                    CAMERA,
                    HIDDEN,
                    LIGHT,
                ];
                if open {
                    s.len = 4;
                } else {
                    s.rows[1] = LIGHT;
                    s.len = 2;
                    s.selected = ROOT.id;
                }
            }
            Msg::Expand(_, _) => {}
            Msg::Shortcut => s.shortcuts += 1,
        }
        Task::none()
    }
    fn subscription(_: &State) -> Sub<Msg> {
        Sub::keys(91, |key| (key == Key::Right).then_some(Msg::Shortcut))
    }
    fn view<'a>(s: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        (hierarchy(
            "Scene hierarchy",
            &s.rows[..s.len],
            Some(s.selected),
            Msg::Select,
            Msg::Expand,
        ),)
    }
}

#[test]
fn full_runner_handles_keys_expansion_focus_and_disabled_rows() {
    let mut sim: Sim<Demo, 32, 32, 16> = Sim::new(280, 220);
    assert!(sim.shows("Camera"));
    sim.key(Key::Right);
    assert_eq!(
        sim.state().shortcuts,
        1,
        "without hierarchy focus the shortcut is unchanged"
    );
    sim.key(Key::Next);
    sim.key(Key::Right);
    assert_eq!(sim.state().selected, CAMERA.id);
    assert_eq!(
        sim.state().shortcuts,
        1,
        "a focused hierarchy owns its arrows"
    );
    sim.key(Key::Down);
    assert_eq!(sim.state().selected, LIGHT.id, "disabled row is skipped");
    sim.key(Key::Home);
    assert_eq!(sim.state().selected, ROOT.id);
    sim.key(Key::Left);
    assert!(!sim.shows("Camera"));
    assert_eq!(sim.state().rows[0].expanded, Some(false));
    sim.key(Key::Right);
    assert!(sim.shows("Camera"));
    if let Some(dir) = std::env::var_os("FUSUMA_HIERARCHY_SHOT_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("hierarchy-wide.png"),
            sim.screenshot(),
        )
        .unwrap();
        let mut narrow: Sim<Demo, 32, 32, 16> = Sim::new(120, 220);
        std::fs::write(
            std::path::Path::new(&dir).join("hierarchy-narrow.png"),
            narrow.screenshot(),
        )
        .unwrap();
    }
}
