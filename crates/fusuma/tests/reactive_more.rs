#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The second set of components made of views (top bar, toolbar, form field, key and value, icon badge, navigation bar and
//! rail, toggle, chip and button groups, split button, floating action button, search bar, avatar group): what they build,
//! which message each part sends, that a changed count or label reaches the tree, and that a pass with nothing changed costs
//! no allocation.

use allocation_counter::measure;
use fusuma::{
    Host, View, avatar_group, button, button_group, chip_group, fab, form_field, icon_badge,
    key_value, marks, navigation_bar, navigation_rail, search_bar, split_button, text, text_field,
    toggle_group, toolbar, top_bar,
};
use fusuma_render::{Point, Probe, Rect, Renderer, TextStyle};
use fusuma_ui::{CrossAlign, Length, NodeId, Pointer, Style, Surface, Theme, Tone, Tree};
use sumie::{Embedded, Frame};

const W: u16 = 400;
const H: u16 = 900;
const BOUNDS: Rect = Rect::new(0, 0, W as u32, H as u32);
const THEME: Theme = Theme::DARK;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Nav(usize),
    Rail(usize),
    Toggle(usize),
    Chip(usize),
    Act(usize),
    Main,
    More,
    Add,
    Search(String),
    Submit,
    Menu,
}

struct State {
    nav: [bool; 3],
    rail: [bool; 2],
    toggles: [bool; 3],
    chips: [bool; 4],
    count: u16,
    error: bool,
    people: usize,
    query: String,
}

const NAV: [&str; 3] = ["Home", "Cars", "Me"];
const RAIL: [&str; 2] = ["Inbox", "Sent"];
const TOGGLES: [&str; 3] = ["Bold", "Italic", "Underline"];
const CHIPS: [&str; 4] = ["Wi-Fi", "Bluetooth", "NFC", "GPS"];
const ACTIONS: [&str; 3] = ["Cut", "Copy", "Paste"];
const PEOPLE: [&str; 5] = ["Ana Maria", "Bob Stone", "Cleo Fox", "Dan Hill", "Eve Moon"];

fn view(s: &State) -> impl View<Msg> + use<'_> {
    fusuma::column((
        fusuma::column((
            top_bar("Garage", (button("Edit").on_press(Msg::Menu),)),
            toolbar((button("A"), button("B"))),
            form_field(
                "Name",
                text_field("x"),
                "As on the card",
                if s.error { "Required" } else { "" },
            ),
            key_value("Range", "412 km"),
            icon_badge(fusuma::Icon::Bell, s.count),
        ))
        .gap(4),
        fusuma::column((
            navigation_bar(&NAV, marks(&s.nav), Msg::Nav),
            navigation_rail(&RAIL, marks(&s.rail), Msg::Rail),
            toggle_group(&TOGGLES, marks(&s.toggles), Msg::Toggle),
            chip_group(&CHIPS, marks(&s.chips), Msg::Chip),
            button_group(&ACTIONS, Msg::Act),
        ))
        .gap(4),
        fusuma::column((
            split_button("Charge", Msg::Main, Msg::More),
            fab(fusuma::Icon::Plus, "Add").on_press(Msg::Add),
            search_bar(
                fusuma::Icon::Search,
                &s.query,
                |q| Msg::Search(q.to_owned()),
                Msg::Submit,
            ),
            avatar_group(&PEOPLE[..s.people], 28, 3),
            text("end"),
        ))
        .gap(4),
    ))
    .gap(4)
}

type Screen = Embedded<Frame<Vec<u16>>>;

fn screen() -> Screen {
    Embedded::new(Frame::new(W, H, vec![0u16; usize::from(W) * usize::from(H)]).unwrap())
}

struct App {
    tree: Tree<256>,
    host: Host<Msg, 64>,
    state: State,
}

impl App {
    fn new() -> Self {
        let mut a = Self {
            tree: Tree::new(),
            host: Host::new(),
            state: State {
                nav: [true, false, false],
                rail: [true, false],
                toggles: [false; 3],
                chips: [false; 4],
                count: 3,
                error: false,
                people: 5,
                query: String::new(),
            },
        };
        a.sync();
        a
    }

    fn sync(&mut self) {
        if self.tree.root_id().is_none() {
            self.tree.column(None, Style::new()).unwrap();
        }
        let root = self.tree.root_id();
        self.host
            .sync(&mut self.tree, root, &view(&self.state))
            .unwrap();
    }

    fn frame(&mut self, r: &mut Screen) {
        self.tree.update(r, &THEME, BOUNDS);
        self.tree.paint_frame(r, &THEME, BOUNDS).unwrap();
    }

    fn find(&self, name: &str) -> NodeId {
        self.tree
            .semantics()
            .find(|s| match name.strip_prefix('@') {
                Some(icon) => s.name.is_empty() && s.icon.is_some_and(|i| i.name() == icon),
                None => s.name == name,
            })
            .unwrap_or_else(|| panic!("no '{name}'"))
            .id
    }

    fn names(&self) -> Vec<String> {
        self.tree
            .semantics()
            .filter(|s| !s.name.is_empty())
            .map(|s| s.name.to_owned())
            .collect()
    }

    fn tap(&mut self, name: &str) -> Option<Msg> {
        let mut screen = screen();
        self.frame(&mut screen);
        let id = self.find(name);
        let r = self.tree.rect(id).unwrap();
        let p = Point::new(r.x + 3, r.y + 3);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            self.tree.pointer(e);
        }
        let mut got = None;
        while let Some(a) = self.tree.pop_action() {
            if let Some(m) = self.host.message(&self.tree, a) {
                match &m {
                    Msg::Nav(i) => self.state.nav = [0, 1, 2].map(|k| k == *i),
                    Msg::Rail(i) => self.state.rail = [0, 1].map(|k| k == *i),
                    Msg::Toggle(i) => self.state.toggles[*i] ^= true,
                    Msg::Chip(i) => self.state.chips[*i] ^= true,
                    _ => {}
                }
                got = Some(m);
            }
        }
        if got.is_some() {
            self.sync();
        }
        got
    }
}

#[test]
fn every_part_sends_its_own_message() {
    let mut a = App::new();
    assert_eq!(a.tap("Cars"), Some(Msg::Nav(1)));
    assert_eq!(a.tap("Sent"), Some(Msg::Rail(1)));
    assert_eq!(a.tap("Italic"), Some(Msg::Toggle(1)));
    assert_eq!(a.tap("Copy"), Some(Msg::Act(1)));
    assert_eq!(a.tap("Charge"), Some(Msg::Main));
    assert_eq!(a.tap("@chevron-down"), Some(Msg::More));
    assert_eq!(a.tap("Add"), Some(Msg::Add));
    assert_eq!(a.tap("Edit"), Some(Msg::Menu));
}

#[test]
fn a_navigation_bar_and_a_rail_have_one_place_and_a_toggle_group_any_number() {
    let mut a = App::new();
    a.tap("Me");
    assert_eq!(a.state.nav, [false, false, true]);
    a.tap("Cars");
    assert_eq!(a.state.nav, [false, true, false], "one at a time");
    a.tap("Bold");
    a.tap("Underline");
    assert_eq!(a.state.toggles, [true, false, true], "any number");
    a.tap("Bold");
    assert_eq!(a.state.toggles, [false, false, true]);
    // The chips are on or off each, and the marks reach the tree.
    a.tap("NFC");
    a.tap("GPS");
    let primary = |a: &App, n: &str| a.tree.is_primary(a.find(n));
    assert!(primary(&a, "NFC") && primary(&a, "GPS") && !primary(&a, "Wi-Fi"));
    // The toggles are the same, and the actions are never on.
    assert!(primary(&a, "Underline") && !primary(&a, "Bold"));
    a.tap("Cut");
    assert!(!primary(&a, "Cut"));
}

#[test]
fn regression_form_hint_inherits_its_parent_and_error_keeps_its_tint() {
    for base in [Theme::FUSUMA, Theme::LIGHT] {
        for density in [fusuma::Density::Compact, fusuma::Density::Comfortable] {
            for width in [140, 240] {
                let theme = base.with_density(density);
                let bounds = Rect::new(0, 0, width, 180);
                let mut tree = Tree::<16>::new();
                let root = tree
                    .column(
                        None,
                        Style::new()
                            .width(Length::Fixed(width))
                            .height(Length::Fixed(180))
                            .padding(8)
                            .align(CrossAlign::Stretch)
                            .background(Surface::Raised),
                    )
                    .unwrap();
                let mut host = Host::<(), 8>::new();
                let mut screen = sumie::new(width, 180).unwrap();
                let view = form_field(
                    "Display name",
                    text_field::<()>("Hello"),
                    "On your profile",
                    "",
                );
                host.sync_themed(&mut tree, Some(root), &view, &theme)
                    .unwrap();
                tree.update(&screen, &theme, bounds);
                tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                let hint = tree
                    .semantics()
                    .find(|s| s.name == "On your profile")
                    .unwrap()
                    .id;
                let row = tree.parent(hint).unwrap();
                let rect = tree.rect(row).unwrap();
                let hint_rect = tree.rect(hint).unwrap();
                let hint_style = TextStyle::new(theme.text.caption, theme.colors.text_muted)
                    .font(theme.fonts.body);
                assert!(
                    screen.measure_text("On your profile", &hint_style).w <= hint_rect.w,
                    "narrow hint must remain visible"
                );
                assert!(hint_rect.right() <= rect.right());
                let sample = Point::new(rect.right() - 4, rect.y + rect.h as i32 / 2);
                assert_eq!(
                    screen.pixel(sample.x, sample.y),
                    theme.surface(Surface::Raised),
                    "hint should not paint a strip"
                );
                let group = tree.first_child(root).unwrap();
                let label = tree.first_child(group).unwrap();
                let field = tree.next_sibling(label).unwrap();
                let field_rect = tree.rect(field).unwrap();
                if density == fusuma::Density::Comfortable {
                    assert!(field_rect.h >= 44, "comfortable target: {field_rect:?}");
                }
                let allocations = measure(|| {
                    host.sync_themed(&mut tree, Some(root), &view, &theme)
                        .unwrap()
                });
                assert_eq!(allocations.count_total, 0, "{allocations:?}");
                assert_eq!(tree.first_child(root), Some(group));
                tree.update(&screen, &theme, bounds);
                assert_eq!(tree.paint_frame(&mut screen, &theme, bounds).unwrap(), None);
                let point = Point::new(
                    field_rect.x + (field_rect.w / 2) as i32,
                    field_rect.y + (field_rect.h / 2) as i32,
                );
                tree.pointer(Pointer::Move(point));
                tree.update(&screen, &theme, bounds);
                tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                assert_eq!(
                    screen.pixel(point.x, field_rect.y),
                    Some(theme.colors.primary),
                    "hover border"
                );
                assert_eq!(
                    screen.pixel(sample.x, sample.y),
                    theme.surface(Surface::Raised)
                );
                tree.focus(field);
                tree.pointer(Pointer::Leave);
                tree.update(&screen, &theme, bounds);
                tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                assert_eq!(
                    screen.pixel(point.x, field_rect.y),
                    Some(theme.colors.primary),
                    "focus border"
                );
                assert_eq!(
                    screen.pixel(sample.x, sample.y),
                    theme.surface(Surface::Raised)
                );
                tree.set_enabled(field, false);
                tree.update(&screen, &theme, bounds);
                tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                assert_eq!(
                    screen.pixel(point.x, field_rect.y),
                    Some(theme.colors.border),
                    "disabled border"
                );
                assert_eq!(
                    screen.pixel(sample.x, sample.y),
                    theme.surface(Surface::Raised)
                );
                tree.set_enabled(field, true);
                let error_view = form_field(
                    "Display name",
                    text_field::<()>("Hello"),
                    "On your profile",
                    "Required",
                );
                host.sync_themed(&mut tree, Some(root), &error_view, &theme)
                    .unwrap();
                tree.update(&screen, &theme, bounds);
                tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                let error = tree.semantics().find(|s| s.name == "Required").unwrap().id;
                assert_eq!(tree.parent(error), Some(row));
                assert_eq!(tree.rect(row).unwrap(), rect);
                assert_eq!(
                    screen.pixel(sample.x, sample.y),
                    theme.surface(Surface::ToneSoft(Tone::Danger))
                );
                host.sync_themed(&mut tree, Some(root), &view, &theme)
                    .unwrap();
                tree.update(&screen, &theme, bounds);
                tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                let hint = tree
                    .semantics()
                    .find(|s| s.name == "On your profile")
                    .unwrap()
                    .id;
                assert_eq!(tree.parent(hint), Some(row));
                assert_eq!(tree.rect(row).unwrap(), rect);
                assert_eq!(
                    screen.pixel(sample.x, sample.y),
                    theme.surface(Surface::Raised)
                );
            }
        }
    }
}

#[test]
fn the_form_field_swaps_a_hint_for_an_error_and_keeps_its_shape() {
    let mut a = App::new();
    let mut r = screen();
    a.frame(&mut r);
    assert!(a.names().iter().any(|n| n == "As on the card"));
    let before = a.tree.rect(a.find("As on the card")).unwrap();
    a.state.error = true;
    a.sync();
    a.frame(&mut r);
    let names = a.names();
    assert!(names.iter().any(|n| n == "Required"), "{names:?}");
    assert!(!names.iter().any(|n| n == "As on the card"));
    assert_eq!(
        a.tree.rect(a.find("Required")).unwrap().y,
        before.y,
        "the line below did not move"
    );
}

#[test]
fn the_icon_badge_shows_the_count_and_caps_it() {
    let mut a = App::new();
    let mut r = screen();
    a.frame(&mut r);
    assert!(a.names().iter().any(|n| n == "3"));
    for (count, shown) in [(12, "12"), (99, "99"), (100, "99+"), (4000, "99+")] {
        a.state.count = count;
        a.sync();
        a.frame(&mut r);
        assert!(a.names().iter().any(|n| n == shown), "{count} -> {shown}");
    }
    // Zero keeps the icon and drops the number.
    a.state.count = 0;
    a.sync();
    a.frame(&mut r);
    assert!(!a.names().iter().any(|n| n == "99+" || n == "12"));
}

#[test]
fn the_avatar_group_shows_initials_and_a_count_of_the_rest() {
    let mut a = App::new();
    let mut r = screen();
    a.frame(&mut r);
    let n = a.names();
    for want in ["AM", "BS", "CF", "+2"] {
        assert!(n.iter().any(|x| x == want), "{want} in {n:?}");
    }
    assert!(!n.iter().any(|x| x == "DH"), "only three are shown");
    // Fewer people than the most: no count.
    a.state.people = 2;
    a.sync();
    a.frame(&mut r);
    let n = a.names();
    assert!(n.iter().any(|x| x == "AM") && n.iter().any(|x| x == "BS"));
}

#[test]
fn a_pass_with_nothing_changed_allocates_nothing() {
    let mut a = App::new();
    let mut r = screen();
    a.frame(&mut r);
    a.sync();
    let used = measure(|| {
        a.sync();
    });
    assert_eq!(used.count_total, 0, "{used:?}");
}

#[test]
fn regression_form_label_uses_body_role_and_keeps_interaction_and_idle() {
    fn luminance(c: fusuma_render::Color) -> f64 {
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }
    fn contrast(a: fusuma_render::Color, b: fusuma_render::Color) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    for palette in fusuma::Palette::ALL {
        for colors in [palette.dark, palette.light] {
            for background in [colors.background, colors.surface, colors.surface_raised] {
                assert!(
                    contrast(colors.text, background) >= 4.5,
                    "{}: {:.2}",
                    palette.name,
                    contrast(colors.text, background)
                );
            }
        }
    }
    for (base, palette) in [
        (Theme::FUSUMA, fusuma::Palette::WASHI),
        (Theme::CYBERDECK, fusuma::Palette::CYBERDECK),
        (Theme::GLASS, fusuma::Palette::GLASS),
        (Theme::MATERIAL3, fusuma::Palette::MATERIAL3),
    ] {
        for colors in [palette.dark, palette.light] {
            for density in [fusuma::Density::Compact, fusuma::Density::Comfortable] {
                // This fixture checks the complete label and hint; the smaller width must
                // accommodate both after the container padding and em-sized text.
                for (width, scale) in [(200, 100), (240, 100), (240, 150)] {
                    let theme = base.with_colors(colors).with_density(density).scaled(scale);
                    let bounds = Rect::new(0, 0, width, 180);
                    let mut tree = Tree::<16>::new();
                    let root = tree
                        .column(
                            None,
                            Style::new()
                                .width(Length::Fixed(width))
                                .height(Length::Fixed(180))
                                .padding(8)
                                .align(CrossAlign::Stretch)
                                .background(Surface::Raised),
                        )
                        .unwrap();
                    let mut host = Host::<(), 8>::new();
                    let view = form_field(
                        "Display name",
                        text_field::<()>("Hello"),
                        "On your profile",
                        "",
                    );
                    let mut screen = sumie::new(width, 180).unwrap();
                    host.sync_themed(&mut tree, Some(root), &view, &theme)
                        .unwrap();
                    tree.update(&screen, &theme, bounds);
                    tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                    let group = tree.first_child(root).unwrap();
                    let label = tree.first_child(group).unwrap();
                    let field = tree.next_sibling(label).unwrap();
                    let label_rect = tree.rect(label).unwrap();
                    let field_rect = tree.rect(field).unwrap();
                    let hint = tree
                        .semantics()
                        .find(|s| s.name == "On your profile")
                        .unwrap()
                        .id;
                    let hint_rect = tree.rect(hint).unwrap();
                    let body = theme.text_style(fusuma::TextRole::Body);
                    let caption = theme.text_style(fusuma::TextRole::Caption);
                    let body_size = screen.measure_text("Display name", &body);
                    let hint_size = screen.measure_text("On your profile", &caption);
                    assert!(
                        label_rect.w >= body_size.w,
                        "label fits {width}: {label_rect:?}, {body_size:?}"
                    );
                    assert!(
                        hint_rect.w >= hint_size.w,
                        "hint fits {width}: {hint_rect:?}, {hint_size:?}"
                    );
                    assert_eq!(label_rect.h, body_size.h, "label uses body, not caption");
                    assert_eq!(hint_rect.h, hint_size.h, "hint stays a caption");
                    assert!(
                        label_rect.bottom() <= field_rect.y && field_rect.bottom() <= hint_rect.y
                    );
                    let mut reference = sumie::new(width, 180).unwrap();
                    reference
                        .fill_rect(
                            bounds,
                            0,
                            screen.pixel(label_rect.x - 1, label_rect.y).unwrap(),
                        )
                        .unwrap();
                    reference
                        .draw_text(
                            "Display name",
                            Point::new(label_rect.x, label_rect.y),
                            &body,
                        )
                        .unwrap();
                    let assert_label = |screen: &sumie::Rgba| {
                        for y in label_rect.y..label_rect.bottom() {
                            for x in label_rect.x..label_rect.right() {
                                assert_eq!(
                                    screen.pixel(x, y),
                                    reference.pixel(x, y),
                                    "label ink/role at ({x},{y})"
                                );
                            }
                        }
                    };
                    assert_label(&screen);
                    let allocations = measure(|| {
                        host.sync_themed(&mut tree, Some(root), &view, &theme)
                            .unwrap()
                    });
                    assert_eq!(allocations.count_total, 0);
                    assert_eq!(tree.first_child(root), Some(group));
                    assert_eq!(tree.first_child(group), Some(label));
                    tree.update(&screen, &theme, bounds);
                    assert_eq!(tree.paint_frame(&mut screen, &theme, bounds).unwrap(), None);
                    let point = Point::new(
                        field_rect.x + (field_rect.w / 2) as i32,
                        field_rect.y + (field_rect.h / 2) as i32,
                    );
                    tree.pointer(Pointer::Move(point));
                    tree.update(&screen, &theme, bounds);
                    assert!(
                        tree.paint_frame(&mut screen, &theme, bounds)
                            .unwrap()
                            .is_some()
                    );
                    assert_label(&screen);
                    tree.pointer(Pointer::Down(point));
                    tree.pointer(Pointer::Up(point));
                    assert_eq!(tree.focused(), Some(field));
                    tree.update(&screen, &theme, bounds);
                    tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                    assert_label(&screen);
                    tree.clear_focus();
                    tree.key(fusuma::Key::Next);
                    assert_eq!(tree.focused(), Some(field));
                    tree.set_enabled(field, false);
                    tree.clear_focus();
                    tree.update(&screen, &theme, bounds);
                    tree.pointer(Pointer::Down(point));
                    tree.pointer(Pointer::Up(point));
                    assert_ne!(tree.focused(), Some(field));
                    tree.update(&screen, &theme, bounds);
                    tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                    assert_label(&screen);
                    tree.set_enabled(field, true);
                    let error_view = form_field(
                        "Display name",
                        text_field::<()>("Hello"),
                        "On your profile",
                        "Required",
                    );
                    host.sync_themed(&mut tree, Some(root), &error_view, &theme)
                        .unwrap();
                    tree.update(&screen, &theme, bounds);
                    tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                    assert!(tree.semantics().any(|s| s.name == "Required"));
                    assert_eq!(tree.first_child(group), Some(label));
                    assert_eq!(tree.rect(label), Some(label_rect));
                    assert_label(&screen);
                }
            }
        }
    }
}
