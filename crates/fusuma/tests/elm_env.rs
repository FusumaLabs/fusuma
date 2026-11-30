#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The environment of a view: the language and the text size change while the program runs, the view is made again, and
//! only what differs is touched, with no allocation.

use allocation_counter::measure;
use fusuma::{App, Children, Env, Locale, Program, Runner, Task, button, column, text, text_fmt};
use fusuma_render_integer::{Embedded, Frame};

#[repr(usize)]
#[derive(Clone, Copy)]
enum T {
    Title,
    Save,
}

const EN: Locale = Locale::new("en", &["Settings", "Save"]);
const RO: Locale = Locale::new("ro", &["Setări", "Salvează"]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Save,
}

struct P;

impl Program for P {
    type State = u32;
    type Msg = Msg;

    fn init() -> u32 {
        0
    }

    fn update(s: &mut u32, Msg::Save: Msg) -> Task<Msg> {
        *s += 1;
        Task::none()
    }

    fn view<'a>(s: &'a u32, env: &Env) -> impl Children<Msg> + 'a {
        // The layout can follow the setting: a button of its own line either way, but a hint only at the normal size.
        let large = env.text_scale > 100;
        (
            text(env.t(T::Title as usize)).title(),
            text_fmt(format_args!("{} x{s}", env.locale.tag())),
            column((button(env.t(T::Save as usize)).on_press(Msg::Save),)),
            fusuma::show(!large, text("hint").caption()),
        )
    }
}

type Run = Runner<P, 32, 16, 0>;
type Target = Embedded<Frame<Vec<u16>>>;

fn target() -> Target {
    Embedded::new(Frame::new(240, 200, vec![0u16; 240 * 200]).unwrap())
}

fn names(run: &Run) -> Vec<String> {
    run.tree()
        .semantics()
        .map(|s| s.name.to_owned())
        .filter(|n| !n.is_empty())
        .collect()
}

fn started() -> (Run, Target) {
    let mut run = Run::new(240, 200);
    let mut r = target();
    run.set_locale(EN);
    run.frame(&mut r).unwrap();
    (run, r)
}

#[test]
fn the_language_changes_the_words_and_nothing_else() {
    let (mut run, mut r) = started();
    assert!(names(&run).contains(&"Settings".to_owned()));
    assert!(names(&run).contains(&"Save".to_owned()));
    run.set_locale(RO);
    run.frame(&mut r).unwrap();
    let now = names(&run);
    assert!(now.contains(&"Setări".to_owned()), "{now:?}");
    assert!(now.contains(&"Salvează".to_owned()), "{now:?}");
    assert!(now.contains(&"ro x0".to_owned()), "{now:?}");
    assert!(!now.contains(&"Save".to_owned()));
    assert_eq!(run.env().locale, RO);
}

#[test]
fn a_missing_key_is_a_gap_not_a_crash() {
    assert_eq!(EN.get(99), "");
    assert_eq!(Locale::NONE.get(0), "");
}

#[test]
fn the_text_size_reaches_the_view_and_the_tree() {
    let (mut run, mut r) = started();
    assert!(names(&run).contains(&"hint".to_owned()));
    let before = run.tree().rect(first_text(&run)).unwrap().h;
    run.set_text_scale(200);
    run.frame(&mut r).unwrap();
    assert_eq!(run.env().text_scale, 200);
    assert!(
        !names(&run).contains(&"hint".to_owned()),
        "the view chose another layout for large text"
    );
    assert!(
        run.tree().rect(first_text(&run)).unwrap().h > before,
        "the tree draws larger text"
    );
    // Out of range is clamped, and back to normal puts everything as it was.
    run.set_text_scale(9000);
    assert_eq!(run.env().text_scale, 400);
    run.set_text_scale(100);
    run.frame(&mut r).unwrap();
    assert_eq!(run.tree().rect(first_text(&run)).unwrap().h, before);
}

fn first_text(run: &Run) -> fusuma_ui::NodeId {
    run.tree()
        .semantics()
        .find(|s| s.name == "Settings" || s.name == "Setări")
        .unwrap()
        .id
}

#[test]
fn changing_the_language_and_the_text_size_asks_the_allocator_for_nothing() {
    let (mut run, mut r) = started();
    // Both languages and both sizes once, so the first time of anything is not counted.
    for (l, s) in [(RO, 200), (EN, 100)] {
        run.set_locale(l);
        run.set_text_scale(s);
        run.frame(&mut r).unwrap();
    }
    let info = measure(|| {
        for k in 0..20 {
            run.set_locale(if k % 2 == 0 { RO } else { EN });
            run.set_text_scale(if k % 3 == 0 { 150 } else { 100 });
            run.frame(&mut r).unwrap();
        }
    });
    assert_eq!(info.count_total, 0, "{info:?}");
}
