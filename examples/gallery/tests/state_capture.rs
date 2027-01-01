//! Offscreen native gallery and toolkit state producers. PNGs are evidence to review, not approval.
use std::io::Write;
use std::path::Path;

use fusuma::render::{Point, Probe, Rect, Renderer};
use fusuma::{App, Design, FormFactor, Key, Palette, Pointer, Role, SEGMENT, Screen, Style, Tree};
use fusuma_gallery::{Page, Showcase};

fn save_new(name: &str, surface: &fusuma::sumie::Rgba) {
    if let Some(dir) = std::env::var_os("FUSUMA_STATE_PNG") {
        let path = Path::new(&dir).join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .expect("create fresh capture PNG");
        let png = fusuma::sumie::png(surface).expect("encode capture PNG");
        file.write_all(&png).expect("write capture PNG");
    }
}

fn pixels(surface: &fusuma::sumie::Rgba, rect: Rect) -> Vec<fusuma::render::Color> {
    (rect.y..rect.bottom())
        .flat_map(|y| (rect.x..rect.right()).map(move |x| (x, y)))
        .map(|(x, y)| surface.pixel(x, y).expect("witness inside surface"))
        .collect()
}

/// The Text page is the real gallery; narrow images include its compact navigation.
#[test]
fn gallery_keyboard_field_and_compact_navigation() {
    for (design, palette, expected) in [
        ("fusuma", "washi", Design::Fusuma),
        ("cyberdeck", "cyberdeck", Design::Cyberdeck),
    ] {
        for dark in [false, true] {
            for (viewport, w, h) in [("narrow", 360, 640), ("wide", 1024, 600)] {
                let mut gallery = Showcase::new(w, h);
                App::screen(
                    &mut gallery,
                    Screen::new(w, h).with_form_factor(FormFactor::Desktop),
                );
                gallery.set_start(Some("Text"), Some(dark), Some(palette), true, false);
                let mut surface = fusuma::sumie::new(w, h).unwrap();
                gallery.frame(&mut surface).unwrap();
                assert_eq!(gallery.page(), Page::Text);
                assert_eq!(gallery.palette().design(), expected);
                assert_eq!(gallery.is_dark(), dark);
                if viewport == "narrow" {
                    let (prev, next) = gallery.nav_buttons().expect("compact navigation");
                    for (id, name) in [(prev, "Prev"), (next, "Next")] {
                        let item = gallery.tree().semantic(id).expect("navigation semantics");
                        assert_eq!((item.role, item.name), (Role::Button, name));
                        let r = item.rect;
                        assert!(
                            r.x >= 0
                                && r.y >= 0
                                && r.right() <= w as i32
                                && r.bottom() <= h as i32
                                && r.w > 0
                                && r.h > 0
                        );
                    }
                }
                let field = gallery.widgets().field.expect("Text page field");
                let semantic = gallery.tree().semantic(field).expect("field semantic");
                assert_eq!(semantic.role, Role::TextField);
                assert!(!semantic.disabled);
                let rect = gallery.tree().rect(field).unwrap();
                assert!(
                    rect.x >= 0
                        && rect.y >= 0
                        && rect.right() <= w as i32
                        && rect.bottom() <= h as i32,
                    "field is visible: {rect:?}"
                );
                let p = Point::new(rect.x + 5, rect.y + 5);
                gallery.pointer(Pointer::Down(p));
                gallery.pointer(Pointer::Up(p));
                gallery.frame(&mut surface).unwrap();
                assert_eq!(gallery.tree().focused(), Some(field));
                let before = pixels(&surface, rect);
                let inset = gallery.theme().border_width.saturating_mul(2).max(1);
                let point = (rect.x + (rect.w / 2) as i32, rect.y + inset as i32);
                let focus_color = gallery.theme().colors.text;
                assert_ne!(surface.pixel(point.0, point.1), Some(focus_color));
                // Key::Next marks keyboard focus; cycle through the real gallery's tab order.
                let mut found = false;
                for _ in 0..256 {
                    gallery.key(Key::Next);
                    gallery.frame(&mut surface).unwrap();
                    if gallery.tree().focused() == Some(field) {
                        found = true;
                        break;
                    }
                }
                assert!(found, "field is keyboard reachable");
                assert_eq!(gallery.tree().rect(field), Some(rect));
                assert_eq!(surface.pixel(point.0, point.1), Some(focus_color));
                assert_ne!(
                    before,
                    pixels(&surface, rect),
                    "keyboard focus must alter field pixels"
                );
                let mode = if dark { "dark" } else { "light" };
                save_new(
                    &format!("{design}-{mode}-{viewport}-keyboard-field.png"),
                    &surface,
                );
            }
        }
    }
}

/// A focused component scene, not a claim that the gallery itself exposes disabled segments.
#[test]
fn toolkit_disabled_selected_segment_state() {
    for (name, design, palette) in [
        ("fusuma", Design::Fusuma, Palette::WASHI),
        ("cyberdeck", Design::Cyberdeck, Palette::CYBERDECK),
    ] {
        for dark in [false, true] {
            let colors = palette.colors(dark);
            let theme = design.theme().with_colors(colors);
            let mut tree = Tree::<8>::new();
            let root = tree.column(None, Style::new().padding(16)).unwrap();
            let selected = tree
                .list_item(Some(root), "Selected disabled", true)
                .unwrap();
            tree.set_class(selected, SEGMENT);
            tree.set_enabled(selected, false);
            let unselected = tree
                .list_item(Some(root), "Unselected disabled", false)
                .unwrap();
            tree.set_class(unselected, SEGMENT);
            tree.set_enabled(unselected, false);
            // List items sharing a parent are exclusive; this control is a separate group.
            let enabled_group = tree.column(Some(root), Style::new()).unwrap();
            let enabled = tree
                .list_item(Some(enabled_group), "Selected enabled", true)
                .unwrap();
            tree.set_class(enabled, SEGMENT);
            let mut surface = fusuma::sumie::new(360, 240).unwrap();
            let bounds = Rect::new(0, 0, 360, 240);
            tree.update(&surface, &theme, bounds);
            let item = tree.semantic(selected).unwrap();
            assert_eq!(item.selected, Some(true));
            assert!(item.disabled);
            let control = tree.semantic(enabled).unwrap();
            assert_eq!(control.selected, Some(true));
            assert!(!control.disabled);
            assert!(!tree.activate_node(selected));
            assert_eq!(tree.pop_action(), None);
            let rect = tree.rect(selected).unwrap();
            surface.clear(colors.background).unwrap();
            tree.paint(&mut surface, &theme).unwrap();
            let chosen = pixels(&surface, rect);
            let mode = if dark { "dark" } else { "light" };
            save_new(&format!("{name}-{mode}-disabled-segment.png"), &surface);
            tree.set_checked(selected, false);
            tree.update(&surface, &theme, bounds);
            surface.clear(colors.background).unwrap();
            tree.paint(&mut surface, &theme).unwrap();
            assert_ne!(
                chosen,
                pixels(&surface, rect),
                "disabled selection changes actual pixels"
            );
        }
    }
}

/// A selected tab under a real pointer move in a toolkit component scene.
#[test]
fn toolkit_selected_tab_hover_state() {
    for (name, design, palette) in [
        ("fusuma", Design::Fusuma, Palette::WASHI),
        ("cyberdeck", Design::Cyberdeck, Palette::CYBERDECK),
    ] {
        for dark in [false, true] {
            let colors = palette.colors(dark);
            let theme = design.theme().with_colors(colors);
            let mut tree = Tree::<8>::new();
            let root = tree.column(None, Style::new().padding(16)).unwrap();
            let bar = tree.tab_bar(Some(root), Style::new()).unwrap();
            let selected = tree.tab(Some(bar), None, "Selected", true).unwrap();
            let other = tree.tab(Some(bar), None, "Other", false).unwrap();
            let mut surface = fusuma::sumie::new(360, 240).unwrap();
            let bounds = Rect::new(0, 0, 360, 240);
            tree.update(&surface, &theme, bounds);
            let rect = tree.rect(selected).unwrap();
            assert!(rect.w > 2 && rect.h > 2 && rect.x >= 0 && rect.y >= 0);
            assert!(rect.right() <= 360 && rect.bottom() <= 240);
            let semantic = tree.semantic(selected).unwrap();
            assert_eq!(semantic.role, Role::Tab);
            assert_eq!(semantic.name, "Selected");
            assert_eq!(semantic.selected, Some(true));
            assert_eq!(tree.semantic(other).unwrap().selected, Some(false));
            surface.clear(colors.background).unwrap();
            tree.paint(&mut surface, &theme).unwrap();
            let idle = pixels(&surface, rect);
            tree.pointer(Pointer::Move(Point::new(
                rect.x + (rect.w / 2) as i32,
                rect.y + (rect.h / 2) as i32,
            )));
            assert!(tree.is_hovered(selected));
            assert!(tree.is_checked(selected));
            tree.update(&surface, &theme, bounds);
            surface.clear(colors.background).unwrap();
            tree.paint(&mut surface, &theme).unwrap();
            let hovered = pixels(&surface, rect);
            if name == "fusuma" {
                assert_ne!(idle, hovered, "selected hover must change Fusuma pixels");
            }
            let mode = if dark { "dark" } else { "light" };
            save_new(&format!("{name}-{mode}-selected-hover-tab.png"), &surface);
            tree.set_checked(selected, false);
            tree.update(&surface, &theme, bounds);
            assert!(tree.is_hovered(selected));
            assert_eq!(tree.semantic(selected).unwrap().selected, Some(false));
            surface.clear(colors.background).unwrap();
            tree.paint(&mut surface, &theme).unwrap();
            assert_ne!(
                hovered,
                pixels(&surface, rect),
                "selection must change hovered pixels"
            );
        }
    }
}
