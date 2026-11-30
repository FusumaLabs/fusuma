//! A screen read from TOML: it shows, its widgets send the ids the file gave them, and a wrong file says what is wrong.
#![cfg(feature = "ui-data")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma::{App, Children, Env, Events, Program, Runner, Task, Ui};
use fusuma_render::Point;
use fusuma_ui::{Pointer, Role};

const FILE: &str = r#"
kind = "column"
gap = 6
children = [
  { kind = "title", text = "Settings" },
  { kind = "switch", label = "Dark charts", id = 1, checked = true },
  { kind = "slider", id = 2, value = 400 },
  { kind = "field", id = 3 },
  { kind = "button", label = "Save", id = 9, primary = true },
]
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Press(u16),
    Toggle(u16, bool),
    Change(u16, u16),
    Input(u16, usize),
}

const EVENTS: Events<Msg> = Events {
    press: Msg::Press,
    toggle: Msg::Toggle,
    change: Msg::Change,
    input: |id, t| Msg::Input(id, t.len()),
};

struct P;

impl Program for P {
    type State = Vec<Msg>;
    type Msg = Msg;
    fn init() -> Vec<Msg> {
        Vec::new()
    }
    fn update(s: &mut Vec<Msg>, m: Msg) -> Task<Msg> {
        s.push(m);
        Task::none()
    }
    fn view<'a>(_: &'a Vec<Msg>, _: &Env) -> impl Children<Msg> + 'a {
        (Ui::from_toml(FILE, EVENTS).unwrap(),)
    }
}

#[test]
fn a_screen_from_a_file_shows_and_its_widgets_send_their_ids() {
    let mut run = Runner::<P, 32, 16, 0>::new(320, 400);
    let mut r = fusuma_render_vello_cpu::new(320, 400).unwrap();
    run.frame(&mut r).unwrap();
    let n = run
        .tree()
        .semantics()
        .filter(|s| {
            matches!(
                s.role,
                Role::Switch | Role::Slider | Role::Button | Role::TextField
            )
        })
        .count();
    assert_eq!(n, 4);
    let b = run
        .tree()
        .semantics()
        .find(|s| s.name == "Save")
        .unwrap()
        .id;
    let rect = run.tree().rect(b).unwrap();
    let p = Point::new(rect.x + 4, rect.y + 4);
    for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
        run.pointer(e);
    }
    run.frame(&mut r).unwrap();
    assert_eq!(run.state().as_slice(), [Msg::Press(9)]);
}

#[test]
fn the_values_of_the_file_are_the_first_state() {
    let ui = Ui::from_toml(FILE, EVENTS).unwrap();
    let mut seen = Vec::new();
    let mut ui = ui;
    ui.walk_mut(&mut |u| {
        if let Ui::Slider { permille, .. } = u {
            seen.push(*permille);
            *permille = 900;
        }
    });
    assert_eq!(seen, [400]);
}

#[test]
fn a_wrong_file_is_an_error_that_says_what() {
    let err = |t: &str| Ui::from_toml(t, EVENTS).unwrap_err().to_string();
    assert!(
        err("kind = \"knob\"").contains("knob"),
        "{}",
        err("kind = \"knob\"")
    );
    assert!(err("kind = \"slider\"\nvalue = 2000").contains("2000"));
    assert!(err("kind = \"text\"").contains("text"), "a missing field");
    assert!(err("kind = \"text\"\ntext = \"a\"\ncolour = 3").contains("colour"));
    assert!(err("not toml at all [").len() > 3);
}

#[test]
fn a_hostile_file_cannot_nest_the_stack_away() {
    let mut s = String::new();
    for _ in 0..40 {
        s.push_str("{ kind = \"column\", children = [");
    }
    // Written as one inline value: the parser or the depth check says no, and nothing overflows.
    let text = format!("kind = \"column\"\nchildren = [{s}{}]", "]}".repeat(40));
    assert!(Ui::from_toml(&text, EVENTS).is_err());
}

#[test]
fn every_kind_of_the_file_format_reads() {
    let text = r#"
kind = "card"
gap = 2
children = [
  { kind = "text", text = "a" },
  { kind = "caption", text = "b" },
  { kind = "checkbox", label = "c", id = 5, checked = true },
  { kind = "progress", value = 250 },
  { kind = "divider" },
  { kind = "spacer" },
  { kind = "row", gap = 1, children = [{ kind = "text", text = "r" }] },
  { kind = "card", children = [] },
]
"#;
    let ui = Ui::from_toml(text, EVENTS).unwrap();
    let Ui::Card { gap: 2, children } = ui else {
        panic!("a card")
    };
    assert_eq!(children.len(), 8);
    assert!(matches!(
        children[2],
        Ui::Checkbox {
            checked: true,
            id: 5,
            ..
        }
    ));
    assert!(matches!(children[3], Ui::Progress(250)));
    assert!(matches!(children[6], Ui::Row { gap: 1, .. }));
}

#[test]
fn limits_of_depth_and_size_are_errors_that_say_so() {
    // Deep, in a file the parser itself accepts: a column inside a column, 30 times, as nested tables of arrays.
    let mut text = String::from("kind = \"column\"\n");
    let mut inner = String::from("{ kind = \"text\", text = \"x\" }");
    for _ in 0..30 {
        inner = format!("{{ kind = \"column\", children = [{inner}] }}");
    }
    text.push_str(&format!("children = [{inner}]"));
    let e = Ui::from_toml(&text, EVENTS).unwrap_err().to_string();
    assert!(e.contains("deeper") || e.contains("recursion"), "{e}");
    // Wide: more nodes than allowed.
    let many = vec!["{ kind = \"spacer\" }"; 4100].join(",");
    let e = Ui::from_toml(&format!("kind = \"column\"\nchildren = [{many}]"), EVENTS)
        .unwrap_err()
        .to_string();
    assert!(e.contains("4096"), "{e}");
}
