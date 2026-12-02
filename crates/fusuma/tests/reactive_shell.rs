#![allow(clippy::unwrap_used, clippy::expect_used)]
//! What a whole app as a program needs around its pages: a theme that is part of its state, a style on a widget that has
//! no setters, a fixed array of children, a menu whose rows stretch, and a runner a host can look into between frames.
//! Found by writing the big showcase (`examples/showcase-manual`) as a program.

use fusuma::Env;
use fusuma::{
    Children, Program, Runner, Sub, Task, button, column, item, menu, named, row, styled, tab_bar,
    text,
};
use fusuma_render::{Point, Probe, Rect};
use fusuma_render_integer::{Embedded, Frame};
use fusuma_ui::{App, Id, Length, NodeId, Palette, Pointer, Style, Theme};

const W: u32 = 320;
const H: u32 = 240;
const BUTTON: Id = Id::new(1);
const MENU: Id = Id::new(2);
const ROW0: Id = Id::new(10);
const WIDE: Id = Id::new(20);
const TABS: Id = Id::new(21);
const CELL0: Id = Id::new(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Open(bool),
    Dark(bool),
    Wide(bool),
    Cells(u8),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct State {
    open: bool,
    /// `None`: the runner's theme. `Some`: the app's own, dark or light.
    dark: Option<bool>,
    wide: bool,
    /// Which of the four cells are there, a bit each.
    cells: u8,
}

struct Shell;

impl Program for Shell {
    type State = State;
    type Msg = Msg;

    fn init() -> State {
        State {
            open: false,
            dark: None,
            wide: true,
            cells: 0b0101,
        }
    }

    fn update(s: &mut State, m: Msg) -> Task<Msg> {
        match m {
            Msg::Open(open) => s.open = open,
            Msg::Dark(dark) => s.dark = Some(dark),
            Msg::Wide(wide) => s.wide = wide,
            Msg::Cells(cells) => s.cells = cells,
            Msg::Nothing => {}
        }
        Task::none()
    }

    fn theme(s: &State, env: &Env) -> Option<Theme> {
        let dark = s.dark?;
        Some(
            Theme::DARK
                .with_colors(Palette::OCEAN.colors(dark))
                .with_text_scale(u32::from(env.text_scale)),
        )
    }

    fn view<'a>(s: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        let fill = Style::new().width(Length::Fill(1));
        let cells: [_; 4] = core::array::from_fn(|i| {
            (s.cells & (1 << i) != 0)
                .then(|| named(Id::new(CELL0.0 + i as u16), text(["a", "b", "c", "d"][i])))
        });
        (
            column((
                named(BUTTON, button("Menu").on_press(Msg::Open(true))),
                named(
                    WIDE,
                    styled(
                        if s.wide {
                            fill
                        } else {
                            Style::new().width(Length::Fixed(50))
                        },
                        button("Wide"),
                    ),
                ),
                named(
                    TABS,
                    tab_bar((button("one"), column((text("a"), text("b"), text("c"))))),
                ),
                column(cells),
            ))
            .width(Length::Fixed(W))
            .height(Length::Fill(1)),
            named(
                MENU,
                menu(
                    s.open,
                    BUTTON,
                    (
                        row((
                            named(
                                ROW0,
                                styled(fill, item("Dark", true).on_select(Msg::Dark(true))),
                            ),
                            styled(fill, item("Light", false).on_select(Msg::Dark(false))),
                        )),
                        text("A longer line that makes the menu wide"),
                    ),
                )
                .padding(4)
                .on_dismiss(Msg::Open(false)),
            ),
        )
    }

    fn subscription(_: &State) -> Sub<Msg> {
        Sub::none()
    }
}

type Screen = Embedded<Frame<Vec<u16>>>;

fn start() -> (Runner<Shell, 64, 32>, Screen) {
    let app = Runner::new(W, H);
    let r = Embedded::new(Frame::new(W as u16, H as u16, vec![0u16; (W * H) as usize]).unwrap());
    (app, r)
}

fn rect(app: &Runner<Shell, 64, 32>, id: Id) -> Rect {
    let node = app.tree().find(id).unwrap();
    app.tree().rect(node).unwrap()
}

fn tap(app: &mut Runner<Shell, 64, 32>, id: Id) {
    let r = rect(app, id);
    let p = Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32);
    for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
        app.pointer(e);
    }
}

#[test]
fn a_style_on_a_widget_is_set_when_it_is_built_and_follows_the_view() {
    let (mut app, mut r) = start();
    app.frame(&mut r).unwrap();
    let node = app.tree().find(WIDE).unwrap();
    assert_eq!(rect(&app, WIDE).w, W, "as wide as its column");
    app.send(Msg::Wide(false));
    app.frame(&mut r).unwrap();
    assert_eq!(rect(&app, WIDE).w, 50, "the style of the new view");
    assert_eq!(app.tree().find(WIDE), Some(node), "on the node it had");
    app.send(Msg::Wide(true));
    app.frame(&mut r).unwrap();
    assert_eq!(rect(&app, WIDE).w, W);
}

#[test]
fn the_rows_of_a_menu_and_the_tabs_of_a_bar_stretch_across_it_after_any_pass() {
    // The tree builds a menu and a tab bar that stretch their children; the view put its own style on the node right after
    // and they no longer did. Seen as a theme dropdown whose Dark and Light rows were as wide as their words.
    let (mut app, mut r) = start();
    app.frame(&mut r).unwrap();
    for pass in 0..3 {
        if pass == 0 {
            tap(&mut app, BUTTON);
        } else {
            app.send(Msg::Nothing);
        }
        app.frame(&mut r).unwrap();
        let m = rect(&app, MENU);
        assert!(app.tree().is_menu_open(app.tree().find(MENU).unwrap()));
        let row0 = app.tree().find(ROW0).unwrap();
        let line = app
            .tree()
            .rect(app.tree().parent_of(row0).unwrap())
            .unwrap();
        assert_eq!(
            line.w + 8,
            m.w,
            "pass {pass}: the row of two is as wide as the menu"
        );
        assert!(
            rect(&app, ROW0).w * 2 >= line.w - 1,
            "pass {pass}: and each of the two has half of it"
        );
        let bar = app.tree().find(TABS).unwrap();
        let tall = app.tree().rect(bar).unwrap().h;
        for tab in app.tree().children(bar).collect::<Vec<_>>() {
            assert_eq!(app.tree().rect(tab).unwrap().h, tall, "pass {pass}: a tab");
        }
    }
}

fn cells(app: &Runner<Shell, 64, 32>) -> Vec<(u16, NodeId)> {
    (0..4)
        .filter_map(|i| Some((i, app.tree().find(Id::new(CELL0.0 + i))?)))
        .collect()
}

#[test]
fn an_array_of_optional_children_follows_its_view_and_what_stays_keeps_its_node() {
    let (mut app, _) = start();
    app.settle();
    let mut before = cells(&app);
    assert_eq!(before.iter().map(|c| c.0).collect::<Vec<_>>(), [0, 2]);
    // Every set of cells from every other.
    for step in 1..=64u8 {
        let now = step.wrapping_mul(7) & 15;
        app.send(Msg::Cells(now));
        app.settle();
        let after = cells(&app);
        let want: Vec<u16> = (0..4).filter(|i| now & (1 << i) != 0).collect();
        assert_eq!(after.iter().map(|c| c.0).collect::<Vec<_>>(), want);
        for (i, node) in &after {
            if let Some((_, was)) = before.iter().find(|(k, _)| k == i) {
                assert_eq!(node, was, "cell {i} stayed, so it is the same node");
            }
        }
        // In the order of the array.
        let parent = after
            .first()
            .map(|(_, n)| app.tree().parent_of(*n).unwrap());
        if let Some(parent) = parent {
            let order: Vec<NodeId> = app.tree().children(parent).collect();
            assert_eq!(order, after.iter().map(|c| c.1).collect::<Vec<_>>());
        }
        before = after;
    }
}

#[test]
fn a_theme_that_is_part_of_the_state_is_used_and_changes_with_it() {
    let (mut app, mut r) = start();
    app.frame(&mut r).unwrap();
    let own = *app.theme();
    // Nothing of the program's yet: the same size said again is nothing to draw.
    App::resized(&mut app, W, H, 100);
    assert_eq!(app.frame(&mut r).unwrap(), None);

    app.send(Msg::Dark(false));
    let light = Theme::DARK.with_colors(Palette::OCEAN.colors(false));
    assert_eq!(*app.theme(), light, "right after the message");
    assert_ne!(own, light);
    assert_eq!(
        app.frame(&mut r).unwrap(),
        Some(Rect::new(0, 0, W, H)),
        "another theme: everything is drawn again"
    );
    // The display has fewer levels than the theme, so near enough.
    let (got, want) = (r.pixel(1, H as i32 - 2).unwrap(), light.colors.background);
    assert!(
        got.r.abs_diff(want.r) < 8 && got.g.abs_diff(want.g) < 4 && got.b.abs_diff(want.b) < 8,
        "{got:?} for {want:?}"
    );

    // The same theme again draws nothing.
    app.send(Msg::Dark(false));
    assert_eq!(app.frame(&mut r).unwrap(), None);

    // What the platform says does not replace it, and the environment reaches it.
    App::palette(&mut app, Palette::WASHI);
    assert_eq!(*app.theme(), light);
    app.set_text_scale(150);
    assert_eq!(*app.theme(), light.with_text_scale(150));
    App::resized(&mut app, W, H - 40, 100);
    assert_eq!(*app.theme(), light.with_text_scale(150));
}

#[test]
fn the_tree_can_be_made_to_match_the_state_and_laid_out_without_a_frame() {
    let (mut app, mut r) = start();
    app.settle();
    app.layout(&r);
    assert_eq!(rect(&app, WIDE).w, W, "laid out before any frame");
    app.send(Msg::Cells(0b1111));
    assert_eq!(
        cells(&app).len(),
        2,
        "a message alone waits for the next pass"
    );
    app.settle();
    assert_eq!(cells(&app).len(), 4);
    app.send(Msg::Wide(false));
    app.settle();
    app.layout(&r);
    assert_eq!(rect(&app, WIDE).w, 50);
    // A frame of the tree as it is: what a message changed waits for `settle`.
    assert!(app.paint(&mut r).unwrap().is_some(), "the first picture");
    app.send(Msg::Wide(true));
    assert!(
        app.paint(&mut r).unwrap().is_none(),
        "nothing changed in the tree"
    );
    assert_eq!(rect(&app, WIDE).w, 50);
    app.settle();
    assert!(app.paint(&mut r).unwrap().is_some());
    assert_eq!(rect(&app, WIDE).w, W);
    // By hand, what the program does not drive.
    let wide = app.tree().find(WIDE).unwrap();
    assert!(app.tree_mut().focus(wide));
    assert_eq!(app.tree().focused(), Some(wide));
}

#[test]
fn a_node_whose_view_has_another_name_now_is_found_by_the_new_one_only() {
    // Found by the showcase's tiles: a tile that came to show another page kept the name of the page it showed before, so
    // a page that was gone was still found.
    #[derive(Clone, Copy)]
    struct To(u16);
    struct Rename;
    impl Program for Rename {
        type State = u16;
        type Msg = To;
        fn init() -> u16 {
            100
        }
        fn update(s: &mut u16, m: To) -> Task<To> {
            *s = m.0;
            Task::none()
        }
        fn view<'a>(s: &'a u16, _: &Env) -> impl Children<To> + 'a {
            (column((
                named(Id::new(*s), text("a")),
                named(Id::new(*s + 1), text("b")),
            )),)
        }
        fn subscription(_: &u16) -> Sub<To> {
            Sub::none()
        }
    }
    let mut app: Runner<Rename, 16, 4> = Runner::new(W, H);
    app.settle();
    let (a, b) = (
        app.tree().find(Id::new(100)).unwrap(),
        app.tree().find(Id::new(101)).unwrap(),
    );
    // The second takes the name the first had.
    app.send(To(99));
    app.settle();
    assert_eq!(app.tree().find(Id::new(99)), Some(a));
    assert_eq!(app.tree().find(Id::new(100)), Some(b));
    assert_eq!(
        app.tree().find(Id::new(101)),
        None,
        "nothing is called that now"
    );
    app.send(To(100));
    app.settle();
    assert_eq!(app.tree().find(Id::new(100)), Some(a));
    assert_eq!(app.tree().find(Id::new(101)), Some(b));
    assert_eq!(app.tree().find(Id::new(99)), None);
    assert_eq!(app.tree().id_of_node(a), Some(Id::new(100)));
}
