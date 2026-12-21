//! Small browser fixture for the actual accessibility DOM overlay; no extra runtime dependencies.
#[cfg(not(target_arch = "wasm32"))]
fn main() {}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(target_arch = "wasm32")]
mod browser {
    use fusuma::{
        Children, Env, HierarchyRow, Key, Length, Program, Runner, Sub, Task, hierarchy, scroll,
        text,
    };
    use fusuma_platform_web::{Config, Page};
    use wasm_bindgen::prelude::*;

    const ROOT_OPEN: HierarchyRow<'static> = HierarchyRow {
        id: 1,
        label: "Scene",
        depth: 0,
        expanded: Some(true),
        enabled: true,
    };
    const ROOT_CLOSED: HierarchyRow<'static> = HierarchyRow {
        expanded: Some(false),
        ..ROOT_OPEN
    };
    const fn leaf(id: u32, label: &'static str, depth: u32) -> HierarchyRow<'static> {
        HierarchyRow {
            id,
            label,
            depth,
            expanded: None,
            enabled: true,
        }
    }
    const OPEN: [HierarchyRow<'static>; 10] = [
        ROOT_OPEN,
        leaf(2, "Camera", 1),
        HierarchyRow {
            enabled: false,
            ..leaf(3, "Mesh", 1)
        },
        leaf(4, "Light 1", 1),
        leaf(5, "Light 2", 1),
        leaf(6, "Light 3", 1),
        leaf(7, "Light 4", 1),
        leaf(8, "Light 5", 1),
        leaf(9, "Light 6", 1),
        leaf(10, "Last object", 1),
    ];
    const CLOSED: [HierarchyRow<'static>; 1] = [ROOT_CLOSED];
    #[derive(Clone, Copy)]
    enum Msg {
        Select(u32),
        Expand(u32, bool),
        Shortcut,
    }
    struct State {
        open: bool,
        selected: u32,
        shortcut: bool,
    }
    struct Demo;
    impl Program for Demo {
        type State = State;
        type Msg = Msg;
        fn init() -> State {
            State {
                open: false,
                selected: 1,
                shortcut: false,
            }
        }
        fn update(s: &mut State, msg: Msg) -> Task<Msg> {
            match msg {
                Msg::Select(id) => s.selected = id,
                Msg::Expand(1, open) => {
                    s.open = open;
                    if !open {
                        s.selected = 1;
                    }
                }
                Msg::Expand(_, _) => {}
                Msg::Shortcut => s.shortcut = true,
            }
            Task::none()
        }
        fn subscription(_: &State) -> Sub<Msg> {
            Sub::keys(1, |key| (key == Key::Right).then_some(Msg::Shortcut))
        }
        fn view<'a>(s: &'a State, _: &Env) -> impl Children<Msg> + 'a {
            let rows: &[HierarchyRow<'static>] = if s.open { &OPEN } else { &CLOSED };
            (
                scroll((hierarchy(
                    "Scene hierarchy",
                    rows,
                    Some(s.selected),
                    Msg::Select,
                    Msg::Expand,
                ),))
                .height(Length::Fixed(80))
                .width(Length::Fixed(220)),
                text(if s.shortcut {
                    "Shortcut stolen"
                } else {
                    "Shortcut untouched"
                }),
            )
        }
    }

    #[wasm_bindgen(start)]
    pub fn start() -> Result<(), JsValue> {
        type App = Runner<Demo, 64, 64>;
        let config = Config::<App>::new(include_str!("../../../examples/showcase-web/fusuma.toml"));
        fusuma_platform_web::start(config, |page: &Page| App::new(page.width, page.height))
    }
}
