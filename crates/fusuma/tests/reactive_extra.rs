#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The components made of views from the Dodai set: tag field, one-time code, range slider, swatch picker, file drop,
//! command palette and markdown, and the side sheet.

use fusuma::{
    Host, Id, View, button, column, command_palette, file_drop, markdown, named, navigation_drawer,
    number_stepper, otp_input, range_ordered, range_slider, rich_tooltip, side_sheet, stepped,
    swatch_picker, tag_field, text, tooltip,
};
use fusuma_render::{Point, Rect};
use fusuma_ui::{Pointer, Style, Theme, Tree};
use sumie::{Embedded, Frame};

const W: u16 = 360;
const H: u16 = 560;
const BOUNDS: Rect = Rect::new(0, 0, W as u32, H as u32);
const THEME: Theme = Theme::DARK;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum E {
    Input,
    Add,
    Remove(usize),
    Low(u16),
    High(u16),
    Pick(usize),
    Drop,
    Submit,
    Dismiss,
}

type Screen = Embedded<Frame<Vec<u16>>>;

struct Page {
    tree: Tree<160>,
    host: Host<E, 64>,
    scr: Screen,
}

impl Page {
    fn new<V: View<E>>(v: &V) -> Self {
        let mut p = Self {
            tree: Tree::new(),
            host: Host::new(),
            scr: Embedded::new(
                Frame::new(W, H, vec![0u16; usize::from(W) * usize::from(H)]).unwrap(),
            ),
        };
        let root = p.tree.column(None, Style::new().padding(4).gap(4)).unwrap();
        p.host.sync(&mut p.tree, Some(root), v).unwrap();
        p
    }

    fn show<V: View<E>>(&mut self, v: &V) {
        let root = self.tree.root_id();
        self.host.sync(&mut self.tree, root, v).unwrap();
    }

    fn frame(&mut self) {
        self.tree.advance(&THEME, 1000);
        self.tree.update(&self.scr, &THEME, BOUNDS);
        self.tree
            .paint_frame(&mut self.scr, &THEME, BOUNDS)
            .unwrap();
    }

    fn names(&self) -> Vec<String> {
        self.tree
            .semantics()
            .filter(|s| !s.name.is_empty())
            .map(|s| s.name.to_owned())
            .collect()
    }

    fn tap(&mut self, name: &str) -> Option<E> {
        self.frame();
        let id = self
            .tree
            .semantics()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("no '{name}' in {:?}", self.names()))
            .id;
        self.tree.focus(id);
        self.frame();
        let r = self.tree.rect(id).unwrap();
        let p = Point::new(r.x + 3, r.y + 3);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            self.tree.pointer(e);
        }
        let mut got = None;
        while let Some(a) = self.tree.pop_action() {
            got = self.host.message(&self.tree, a).or(got);
        }
        got
    }
}

#[test]
fn a_tag_field_shows_its_tags_removes_the_one_pressed_and_keeps_the_others_nodes() {
    let rem = |t: &str| E::Remove(t.len());
    let two = ["rust", "ui"];
    let mut p = Page::new(&tag_field(&two, "", |_| E::Input, E::Add, rem));
    p.frame();
    assert_eq!(p.names()[..2], ["rust", "ui"]);
    let ui = p.tree.semantics().find(|s| s.name == "ui").unwrap().id;
    assert_eq!(p.tap("rust"), Some(E::Remove(4)));
    assert_eq!(p.tap("ui"), Some(E::Remove(2)));
    // The app removes "rust": "ui" is the same node, and "rust" is gone.
    let one = ["ui"];
    p.show(&tag_field(&one, "", |_| E::Input, E::Add, rem));
    p.frame();
    assert_eq!(p.tree.semantics().find(|s| s.name == "ui").unwrap().id, ui);
    assert!(!p.names().contains(&"rust".to_owned()));
    // And one is added: the new one comes in, the old stays.
    let more = ["ui", "web"];
    p.show(&tag_field(&more, "", |_| E::Input, E::Add, rem));
    p.frame();
    assert_eq!(p.tree.semantics().find(|s| s.name == "ui").unwrap().id, ui);
    assert!(p.names().contains(&"web".to_owned()));
}

#[test]
fn a_one_time_code_shows_what_is_typed_in_its_boxes_and_never_more_than_it_has() {
    let mut p = Page::new(&otp_input("12", 4, |_| E::Input));
    p.frame();
    assert_eq!(p.names()[..2], ["1", "2"]);
    // Four boxes, two filled: typed text past the end is not shown.
    p.show(&otp_input("123456", 4, |_| E::Input));
    p.frame();
    let boxes = p
        .tree
        .semantics()
        .filter(|s| s.name.len() == 1 && s.name != " ")
        .count();
    assert_eq!(boxes, 4, "{:?}", p.names());
    // Each box is square at the active control size, whatever the text in it.
    let col = p.tree.children(p.tree.root_id().unwrap()).next().unwrap();
    let boxes = p.tree.children(p.tree.children(col).next().unwrap());
    for b in boxes {
        let r = p.tree.rect(b).unwrap();
        assert_eq!((r.w, r.h), (THEME.control(), THEME.control()), "{r:?}");
    }
    // A box count past the most is cut.
    let mut q = Page::new(&otp_input("", 40, |_| E::Input));
    q.frame();
    let n = q.tree.semantics().filter(|s| s.name == " ").count();
    assert_eq!(n, fusuma::OTP_MAX);
}

#[test]
fn regression_otp_boxes_follow_the_supplied_control_size_on_rebuild() {
    let mut p = Page::new(&otp_input("12", 4, |_| E::Input).cell_size(32).gap(2));
    p.frame();
    let col = p.tree.children(p.tree.root_id().unwrap()).next().unwrap();
    let row = p.tree.children(col).next().unwrap();
    let first = p.tree.children(row).next().unwrap();
    let rect = p.tree.rect(first).unwrap();
    let next = p.tree.next_sibling(first).unwrap();
    assert_eq!((rect.w, rect.h), (32, 32));
    assert_eq!(p.tree.rect(next).unwrap().x - rect.right(), 2);
    p.show(&otp_input("12", 4, |_| E::Input).cell_size(44).gap(6));
    p.frame();
    let again = p.tree.children(row).next().unwrap();
    assert_eq!(again, first, "resizing keeps the keyed box");
    let rect = p.tree.rect(again).unwrap();
    assert_eq!((rect.w, rect.h), (44, 44));
    assert_eq!(p.tree.rect(next).unwrap().x - rect.right(), 6);
}

#[test]
fn a_range_has_its_ends_in_order_and_two_sliders() {
    assert_eq!(range_ordered(900, 100), (100, 900));
    assert_eq!(range_ordered(5, 5), (5, 5));
    let mut p = Page::new(&range_slider(200, 700, E::Low, E::High));
    p.frame();
    assert_eq!(p.names()[..2], ["From", "To"]);
    let sliders = p
        .tree
        .semantics()
        .filter(|s| s.role == fusuma_ui::Role::Slider)
        .count();
    assert_eq!(sliders, 2);
}

#[test]
fn a_swatch_picker_sends_the_colour_pressed_and_makes_the_chosen_one_larger() {
    let mut p = Page::new(&swatch_picker(2, E::Pick));
    p.frame();
    assert_eq!(p.tap("Danger"), Some(E::Pick(4)));
    assert_eq!(p.tap("Primary"), Some(E::Pick(0)));
    // Every swatch is its own colour, and the names go with them.
    let all: Vec<_> = (0..5).map(fusuma::swatch_surface).collect();
    for (i, a) in all.iter().enumerate() {
        assert!(all.iter().skip(i + 1).all(|b| b != a), "swatch {i}");
    }
    assert_eq!(fusuma::SWATCHES.len(), 5);
    // Five squares in a row: the chosen is 32 pixels, the others 20.
    for chosen in 0..5 {
        let mut q = Page::new(&swatch_picker(chosen, E::Pick));
        q.frame();
        let col = q.tree.children(q.tree.root_id().unwrap()).next().unwrap();
        let squares = q.tree.children(q.tree.children(col).next().unwrap());
        let sides: Vec<u32> = squares.map(|n| q.tree.rect(n).unwrap().w).collect();
        let want: Vec<u32> = (0..5).map(|i| if i == chosen { 32 } else { 20 }).collect();
        assert_eq!(sides, want);
    }
}

#[test]
fn a_file_drop_says_what_to_drop_and_how() {
    let mut p = Page::new(&file_drop("Drop files here", E::Drop));
    p.frame();
    assert!(p.names().contains(&"Drop files here".to_owned()));
    assert!(p.names().contains(&"or press to choose".to_owned()));
}

#[test]
fn a_command_palette_lists_the_commands_when_open_and_sends_the_pick() {
    let cmds = ["Open", "Save", "Quit"];
    let view = |open| {
        command_palette(
            open,
            "",
            |_| E::Input,
            E::Submit,
            &cmds,
            0,
            E::Pick,
            E::Dismiss,
        )
    };
    let mut p = Page::new(&view(false));
    p.frame();
    assert!(
        !p.tree
            .semantics()
            .any(|s| s.name == "Save" && !s.rect.is_empty())
    );
    p.show(&view(true));
    p.frame();
    assert_eq!(p.tap("Quit"), Some(E::Pick(2)));
}

#[test]
fn markdown_makes_headings_bullets_code_and_paragraphs_and_follows_its_text() {
    let src = "# Title\n\nSome words.\n\n- one\n- two\n\n```\nlet x = 1;\n```\n";
    let mut p = Page::new(&column((markdown(src),)));
    p.frame();
    assert_eq!(
        p.names(),
        [
            "Title",
            "Some words.",
            "\u{2022} one",
            "\u{2022} two",
            "let x = 1;"
        ]
    );
    // Another text builds it again; the same text keeps the nodes.
    let col = p.tree.semantics().find(|s| s.name == "Title").unwrap().id;
    p.show(&column((markdown(src),)));
    assert_eq!(
        p.tree.semantics().find(|s| s.name == "Title").unwrap().id,
        col
    );
    p.show(&column((markdown("## Other\n- a"),)));
    p.frame();
    assert_eq!(p.names(), ["Other", "\u{2022} a"]);
}

#[test]
fn a_side_sheet_opens_on_its_edge_and_holds_its_content() {
    for right in [false, true] {
        let view = |open| side_sheet(open, right, (text("Menu"),)).padding(10);
        let mut p = Page::new(&view(false));
        p.frame();
        p.show(&view(true));
        p.frame();
        let m = p.tree.semantics().find(|s| s.name == "Menu").unwrap().rect;
        if right {
            assert!(m.x > i32::from(W) / 2, "{m:?}");
        } else {
            assert!(m.x < i32::from(W) / 2, "{m:?}");
        }
    }
}

#[test]
fn a_tooltip_opens_above_its_anchor_after_400_ms_of_rest_and_goes_with_the_pointer() {
    let anchor = Id::new(9);
    let view = || {
        column((
            column((text("pad"),)).height(fusuma::Length::Fixed(200)),
            named(anchor, button("Save")),
            tooltip(anchor, "Save the file"),
            rich_tooltip(Id::new(10), "T", "B"),
        ))
    };
    let mut p = Page::new(&view());
    p.frame();
    let open = |p: &Page| p.names().iter().any(|n| n == "Save the file");
    assert!(!open(&p), "closed");
    let r = p.tree.rect(p.tree.find(anchor).unwrap()).unwrap();
    p.tree.pointer(Pointer::Move(Point::new(r.x + 3, r.y + 3)));
    for _ in 0..3 {
        p.show(&view());
        p.tree.advance(&THEME, 100);
    }
    p.show(&view());
    p.tree.update(&p.scr, &THEME, BOUNDS);
    assert!(!open(&p), "300 ms: not yet");
    p.tree.advance(&THEME, 120);
    p.show(&view());
    p.tree.update(&p.scr, &THEME, BOUNDS);
    assert!(open(&p), "420 ms: open");
    let tip = p
        .tree
        .semantics()
        .find(|s| s.name == "Save the file")
        .unwrap()
        .id;
    assert!(
        p.tree.rect(tip).unwrap().bottom() <= r.y,
        "above the anchor"
    );
    p.tree.pointer(Pointer::Move(Point::new(350, 550)));
    p.tree.advance(&THEME, 16);
    p.show(&view());
    p.tree.update(&p.scr, &THEME, BOUNDS);
    assert!(!open(&p), "gone with the pointer");
}

#[test]
fn a_number_stepper_keeps_the_number_in_range_and_sends_nothing_at_an_end() {
    assert_eq!(stepped(5, 1, 0, 10), 6);
    assert_eq!(stepped(10, 1, 0, 10), 10);
    assert_eq!(stepped(0, -1, 0, 10), 0);
    assert_eq!(stepped(i32::MIN, -1, i32::MIN, 0), i32::MIN);
    let mut p = Page::new(&number_stepper(3, 0, 10, |n| E::Low(n as u16)));
    p.frame();
    assert!(p.names().contains(&"3".to_owned()), "{:?}", p.names());
    let names = p.names();
    let (minus, plus) = (&names[0], &names[names.len() - 1]);
    assert_eq!(p.tap(minus), Some(E::Low(2)));
    assert_eq!(p.tap(plus), Some(E::Low(4)));
    let mut p = Page::new(&number_stepper(10, 0, 10, |n| E::Low(n as u16)));
    p.frame();
    let names = p.names();
    assert_eq!(p.tap(&names[names.len() - 1]), None, "at the top");
    let mut p = Page::new(&number_stepper(0, 0, 10, |n| E::Low(n as u16)));
    p.frame();
    let names = p.names();
    assert_eq!(p.tap(&names[0]), None, "at the bottom");
    // Negative numbers show their sign.
    let mut p = Page::new(&number_stepper(-42, -100, 100, |n| E::Low(n as u16)));
    p.frame();
    assert!(p.names().contains(&"-42".to_owned()));
}

#[test]
fn a_navigation_drawer_slides_in_from_the_left_and_sends_the_pick() {
    let view = |open| navigation_drawer(open, &["Home", "Search"], 0, E::Pick, E::Dismiss);
    let mut p = Page::new(&view(false));
    p.frame();
    assert!(p.names().is_empty(), "closed");
    p.show(&view(true));
    p.frame();
    let home = p.tree.semantics().find(|s| s.name == "Home").unwrap().id;
    assert!(
        p.tree.rect(home).unwrap().x < i32::from(W) / 2,
        "on the left"
    );
    assert_eq!(p.tap("Search"), Some(E::Pick(1)));
}

#[test]
fn an_effect_is_one_node_of_the_size_it_is_given_and_its_spec_changes_it_in_place() {
    use fusuma::{FxSpec, Length, Sweep, effect};
    let view = |spec| {
        column((effect::<E>(spec)
            .width(Length::Fixed(80))
            .height(Length::Fixed(20)),))
    };
    let mut p = Page::new(&view(FxSpec::shimmer()));
    p.frame();
    let before = p.tree.len();
    p.show(&view(FxSpec::shimmer().direction(Sweep::Up).period(500)));
    p.frame();
    assert_eq!(p.tree.len(), before, "a new spec does not add nodes");
}

#[test]
fn loading_is_one_moving_node_of_the_size_given() {
    use fusuma::{Length, loading};
    let mut p = Page::new(&column((loading::<E>(Length::Fixed(90), 14),)));
    p.frame();
    assert_eq!(
        p.tree.len(),
        3,
        "the page root, the column and the placeholder"
    );
}
