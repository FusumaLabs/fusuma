#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The environment of a view: the language and the text size change while the program runs, the view is made again, and
//! only what differs is touched, with no allocation.

use allocation_counter::measure;
use fusuma::{
    App, Children, Env, Locale, Program, Runner, Task, button, column, lazy, text, text_fmt,
};
use sumie::{Embedded, Frame};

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
        let env = *env;
        (
            // The title reads the language, so the environment's stamp is its key: it is made again only when that changes.
            lazy(&env.stamp(), move || text(env.t(T::Title as usize)).title()),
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
fn host_density_changes_natural_controls_and_survives_rebasing() {
    let (mut run, mut r) = started();
    let id = run
        .tree()
        .semantics()
        .find(|s| s.name == "Save")
        .unwrap()
        .id;
    assert_eq!(run.theme().density, fusuma::Density::Comfortable);
    assert_eq!(run.tree().rect(id).unwrap().h, 44);
    App::density(&mut run, fusuma::Density::Compact);
    run.frame(&mut r).unwrap();
    assert_eq!(run.tree().rect(id).unwrap().h, 32);
    App::density(&mut run, fusuma::Density::Compact);
    assert!(
        run.frame(&mut r).unwrap().is_none(),
        "the same density does no work"
    );
    run.set_dark(false);
    run.set_palette(fusuma::Palette::CYBERDECK);
    run.frame(&mut r).unwrap();
    assert_eq!(run.theme().density, fusuma::Density::Compact);
    assert_eq!(run.theme().control(), 32);
    App::density(&mut run, fusuma::Density::Comfortable);
    run.frame(&mut r).unwrap();
    assert_eq!(run.tree().rect(id).unwrap().h, 44);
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
#[cfg_attr(feature = "check-layout", ignore = "the layout check allocates")]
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

mod appearance {
    use super::*;
    use fusuma::Palette;
    use fusuma_ui::Theme;

    fn corner(r: &Target) -> u16 {
        r.target().pixels()[0]
    }

    #[test]
    fn dark_and_light_repaint_and_the_view_sees_it() {
        let (mut run, mut r) = started();
        assert!(run.is_dark() && run.env().dark);
        let dark = corner(&r);
        run.set_dark(false);
        assert!(!run.env().dark);
        run.frame(&mut r).unwrap();
        let light = corner(&r);
        assert_ne!(dark, light, "the background changed");
        // Same again changes nothing and asks for nothing.
        run.set_dark(false);
        assert!(run.frame(&mut r).unwrap().is_none());
        run.set_dark(true);
        run.frame(&mut r).unwrap();
        assert_eq!(corner(&r), dark);
    }

    #[test]
    fn a_palette_keeps_its_colours_across_the_switch_and_a_theme_wins() {
        let (mut run, mut r) = started();
        run.set_palette(Palette::CYBERDECK);
        run.frame(&mut r).unwrap();
        let cd_dark = corner(&r);
        run.set_dark(false);
        run.frame(&mut r).unwrap();
        assert_ne!(corner(&r), cd_dark);
        run.set_dark(true);
        run.set_theme(Theme::LIGHT);
        run.frame(&mut r).unwrap();
        let chosen = corner(&r);
        run.set_dark(false);
        run.frame(&mut r).unwrap();
        assert_eq!(corner(&r), chosen, "a chosen theme has its own colours");
        run.clear_theme();
        run.frame(&mut r).unwrap();
        assert_ne!(corner(&r), chosen);
    }

    #[test]
    fn the_text_size_survives_a_theme_switch() {
        let (mut run, mut r) = started();
        run.set_text_scale(200);
        run.frame(&mut r).unwrap();
        let big = run.tree().rect(first_text(&run)).unwrap().h;
        run.set_dark(false);
        run.set_palette(Palette::CYBERDECK);
        run.frame(&mut r).unwrap();
        assert_eq!(run.tree().rect(first_text(&run)).unwrap().h, big);
    }

    #[test]
    fn the_host_hook_switches_and_nothing_allocates() {
        let (mut run, mut r) = started();
        for d in [false, true] {
            App::appearance(&mut run, d);
            run.frame(&mut r).unwrap();
        }
        let info = measure(|| {
            for k in 0..20 {
                App::appearance(&mut run, k % 2 == 1);
                run.set_palette(Palette::CYBERDECK);
                run.frame(&mut r).unwrap();
            }
        });
        assert_eq!(info.count_total, 0, "{info:?}");
    }
}
