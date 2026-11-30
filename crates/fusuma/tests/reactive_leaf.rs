#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A leaf view makes its node match every time: its role as well as its text.

use fusuma::{App, Children, Env, Program, Runner, Task, text};
use fusuma_ui::Role;

#[derive(Clone, Copy)]
enum Msg {
    Flip,
}

struct P;

impl Program for P {
    type State = bool;
    type Msg = Msg;
    fn init() -> bool {
        true
    }
    fn update(s: &mut bool, _: Msg) -> Task<Msg> {
        *s = !*s;
        Task::none()
    }
    fn view<'a>(s: &'a bool, _: &Env) -> impl Children<Msg> + 'a {
        (if *s {
            text("hello").title()
        } else {
            text("hello").caption()
        },)
    }
}

#[test]
fn a_title_that_becomes_a_caption_changes_its_role_and_keeps_its_node() {
    let mut run = Runner::<P, 16, 4, 0>::new(200, 100);
    let mut r = fusuma_render_vello_cpu::new(200, 100).unwrap();
    run.frame(&mut r).unwrap();
    let find = |run: &Runner<P, 16, 4, 0>| {
        run.tree()
            .semantics()
            .find(|s| s.name == "hello")
            .map(|s| (s.id, s.role, s.rect.h))
    };
    let (id, role, h) = find(&run).unwrap();
    assert_eq!(role, Role::Heading);
    run.send(Msg::Flip);
    run.frame(&mut r).unwrap();
    let (id2, role2, h2) = find(&run).unwrap();
    assert_eq!(id, id2);
    assert_eq!(role2, Role::Label);
    assert!(h2 < h, "a caption is smaller than a title: {h2} vs {h}");
}
