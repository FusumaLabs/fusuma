#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A screen described as data at run time: a form whose fields come from the state, in the tree like any other view.

use fusuma::{App, Children, Env, Program, Runner, Task, Ui};
use fusuma_render::Point;
use fusuma_render_vello_cpu::VelloCpu;
use fusuma_ui::{Pointer, Role};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Name,
    Agree,
    Volume,
    Note,
}

#[derive(Clone, Debug)]
struct Field {
    label: String,
    kind: Kind,
    on: bool,
    permille: u16,
    text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Toggled(u16, bool),
    Volume(u16, u16),
    Typed(u16, usize),
    Submit,
    Add,
    Pop,
    Flip(u16),
}

struct State {
    fields: Vec<Field>,
    submitted: u32,
}

struct Form;

fn field(label: &str, kind: Kind) -> Field {
    Field {
        label: label.to_owned(),
        kind,
        on: false,
        permille: 300,
        text: String::new(),
    }
}

impl Program for Form {
    type State = State;
    type Msg = Msg;

    fn init() -> State {
        State {
            fields: vec![
                field("Agree", Kind::Agree),
                field("Volume", Kind::Volume),
                field("Name", Kind::Name),
            ],
            submitted: 0,
        }
    }

    fn update(s: &mut State, m: Msg) -> Task<Msg> {
        match m {
            Msg::Toggled(i, on) => s.fields[usize::from(i)].on = on,
            Msg::Volume(i, v) => s.fields[usize::from(i)].permille = v,
            Msg::Typed(i, len) => s.fields[usize::from(i)].text = "x".repeat(len),
            Msg::Flip(i) => {
                let f = &mut s.fields[usize::from(i)];
                f.kind = if f.kind == Kind::Agree {
                    Kind::Volume
                } else {
                    Kind::Agree
                };
            }
            Msg::Submit => s.submitted += 1,
            Msg::Add => s.fields.push(field("Note", Kind::Note)),
            Msg::Pop => {
                s.fields.pop();
            }
        }
        Task::none()
    }

    fn view<'a>(s: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        let mut parts = vec![Ui::title("Settings")];
        for (i, f) in s.fields.iter().enumerate() {
            let id = i as u16;
            parts.push(match f.kind {
                Kind::Agree => Ui::checkbox(f.label.clone(), f.on, id, Msg::Toggled),
                Kind::Volume => Ui::slider(f.permille, id, Msg::Volume),
                Kind::Name | Kind::Note => {
                    Ui::text_field(f.text.clone(), id, |i, t| Msg::Typed(i, t.len()))
                }
            });
        }
        parts.push(Ui::button("Save", Msg::Submit).primary());
        (Ui::column(parts).gap(6),)
    }
}

type Run = Runner<Form, 64, 32, 0>;

fn start() -> (Run, VelloCpu) {
    let mut run = Run::new(320, 400);
    let mut r = fusuma_render_vello_cpu::new(320, 400).unwrap();
    run.frame(&mut r).unwrap();
    (run, r)
}

fn names(run: &Run) -> Vec<String> {
    run.tree()
        .semantics()
        .map(|s| s.name.to_owned())
        .filter(|n| !n.is_empty())
        .collect()
}

fn tap(run: &mut Run, r: &mut VelloCpu, name: &str) {
    let id = run
        .tree()
        .semantics()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("{name} is not on the screen: {:?}", names(run)))
        .id;
    let rect = run.tree().rect(id).unwrap();
    let p = Point::new(rect.x + 4, rect.y + 4);
    for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
        run.pointer(e);
    }
    run.frame(r).unwrap();
}

#[test]
fn a_form_from_data_shows_and_its_widgets_send_their_own_field_number() {
    let (mut run, mut r) = start();
    let n = names(&run);
    assert!(
        n.contains(&"Settings".to_owned()) && n.contains(&"Agree".to_owned()),
        "{n:?}"
    );
    tap(&mut run, &mut r, "Agree");
    // Field 0 is the checkbox: the message carried its number, and the view shows the new state.
    assert!(run.state().fields[0].on);
    assert!(
        run.tree()
            .semantics()
            .any(|s| s.name == "Agree" && run.tree().is_checked(s.id))
    );
    tap(&mut run, &mut r, "Save");
    assert_eq!(run.state().submitted, 1);
}

#[test]
fn fields_added_at_run_time_appear_and_the_ones_before_them_keep_their_node() {
    let (mut run, mut r) = start();
    let agree = run
        .tree()
        .semantics()
        .find(|s| s.name == "Agree")
        .unwrap()
        .id;
    let before = run.tree().len();
    run.send(Msg::Add);
    run.send(Msg::Add);
    run.frame(&mut r).unwrap();
    assert!(run.tree().len() > before, "two more fields");
    let again = run
        .tree()
        .semantics()
        .find(|s| s.name == "Agree")
        .unwrap()
        .id;
    assert_eq!(agree, again, "an unchanged field keeps its node");
    // The button, after the fields, is still where the fields end and still works.
    tap(&mut run, &mut r, "Save");
    assert_eq!(run.state().submitted, 1);
}

#[test]
fn a_field_that_changes_kind_is_replaced_and_works_as_its_new_kind() {
    let (mut run, mut r) = start();
    let roles = |run: &Run, role: Role| run.tree().semantics().filter(|s| s.role == role).count();
    assert_eq!(
        (roles(&run, Role::Checkbox), roles(&run, Role::Slider)),
        (1, 1)
    );
    let before = run.tree().len();
    // Field 0 was a checkbox: it becomes a slider, in the same place, and the rest of the form stays.
    run.send(Msg::Flip(0));
    run.frame(&mut r).unwrap();
    assert_eq!(
        (roles(&run, Role::Checkbox), roles(&run, Role::Slider)),
        (0, 2)
    );
    assert_eq!(run.tree().len(), before, "one node for one");
    let order: Vec<Role> = run
        .tree()
        .semantics()
        .map(|s| s.role)
        .filter(|r| matches!(r, Role::Heading | Role::Slider | Role::Button))
        .collect();
    assert_eq!(order[0], Role::Heading);
    assert_eq!(
        order[1],
        Role::Slider,
        "in the place the checkbox had: {order:?}"
    );
    assert_eq!(*order.last().unwrap(), Role::Button);
    // Back again, and the checkbox answers with its own number.
    run.send(Msg::Flip(0));
    run.frame(&mut r).unwrap();
    tap(&mut run, &mut r, "Agree");
    assert!(run.state().fields[0].on);
}

#[test]
fn fewer_fields_remove_their_nodes_and_the_button_stays_last() {
    let (mut run, mut r) = start();
    let base = run.tree().len();
    for _ in 0..6 {
        run.send(Msg::Add);
    }
    run.frame(&mut r).unwrap();
    assert!(run.tree().len() > base);
    for _ in 0..6 {
        run.send(Msg::Pop);
    }
    run.frame(&mut r).unwrap();
    assert_eq!(
        run.tree().len(),
        base,
        "the nodes of the removed fields are gone"
    );
    // Down to no field at all: the title and the button are left, and the button still works.
    for _ in 0..3 {
        run.send(Msg::Pop);
    }
    run.frame(&mut r).unwrap();
    assert!(run.tree().len() < base);
    tap(&mut run, &mut r, "Save");
    assert_eq!(run.state().submitted, 1);
}

mod seams {
    use super::*;
    use fusuma::lazy;

    struct Wrapped;

    impl Program for Wrapped {
        type State = (u32, u32);
        type Msg = Msg;
        fn init() -> (u32, u32) {
            (0, 0)
        }
        fn update(s: &mut (u32, u32), m: Msg) -> Task<Msg> {
            match m {
                Msg::Submit => s.0 += 1,
                Msg::Typed(_, n) => s.1 = n as u32,
                Msg::Volume(_, v) => s.1 = u32::from(v),
                _ => {}
            }
            Task::none()
        }
        fn view<'a>(s: &'a (u32, u32), _: &Env) -> impl Children<Msg> + 'a {
            (
                lazy(&s.0, move || {
                    Ui::column(vec![
                        Ui::text_field("", 7, |i, t| Msg::Typed(i, t.len())),
                        Ui::slider(500, 3, Msg::Volume),
                        Ui::text(format!("n{}", s.0)),
                    ])
                }),
                Ui::button("Go", Msg::Submit),
            )
        }
    }

    #[test]
    fn a_ui_under_lazy_is_changed_not_replaced() {
        let mut run = Runner::<Wrapped, 32, 16, 0>::new(320, 300);
        let mut r = fusuma_render_vello_cpu::new(320, 300).unwrap();
        run.frame(&mut r).unwrap();
        let field = |run: &Runner<Wrapped, 32, 16, 0>| {
            run.tree()
                .semantics()
                .find(|s| s.role == Role::TextField)
                .unwrap()
                .id
        };
        let before = field(&run);
        run.send(Msg::Submit);
        run.frame(&mut r).unwrap();
        assert!(
            run.tree().semantics().any(|s| s.name == "n1"),
            "the closure ran again"
        );
        assert_eq!(before, field(&run), "the text field kept its node");
    }

    #[test]
    fn slider_and_text_field_send_their_own_number() {
        let mut run = Runner::<Wrapped, 32, 16, 0>::new(320, 300);
        let mut r = fusuma_render_vello_cpu::new(320, 300).unwrap();
        run.frame(&mut r).unwrap();
        let s = run
            .tree()
            .semantics()
            .find(|s| s.role == Role::Slider)
            .unwrap();
        let rect = run.tree().rect(s.id).unwrap();
        let p = Point::new(rect.x + rect.w as i32 - 4, rect.y + rect.h as i32 / 2);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            run.pointer(e);
        }
        run.frame(&mut r).unwrap();
        assert!(
            run.state().1 > 800,
            "slider 3 sent its value: {:?}",
            run.state()
        );
    }
}
