//! Native Buttons capture at phone width, with a design-switch witness.
//!
//! `FUSUMA_SHOWCASE_PNG=<existing directory>` creates both Cyberdeck images
//! without overwriting existing paths; their presence is not a visual review or
//! a binary-provenance receipt.

use std::io::Write;
use std::path::Path;

use fusuma::render::Probe;
use fusuma::{App, Design, FormFactor, Palette, Role, Screen};
use fusuma_gallery::{Page, Showcase};

const WIDTH: u32 = 360;
const HEIGHT: u32 = 640;

fn write_new_capture(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)
}

#[test]
fn capture_does_not_replace_an_existing_file() {
    let dir = std::env::temp_dir().join(format!("fusuma-narrow-capture-{}", std::process::id()));
    // Fail rather than reusing or removing a pre-existing directory.
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("existing.png");
    write_new_capture(&file, b"original").unwrap();
    let error = write_new_capture(&file, b"replacement").unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&file).unwrap(), b"original");
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn narrow_buttons_switch_to_cyberdeck_in_both_modes() {
    for dark in [true, false] {
        let mut gallery = Showcase::new(WIDTH, HEIGHT);
        App::screen(
            &mut gallery,
            Screen::new(WIDTH, HEIGHT).with_form_factor(FormFactor::Desktop),
        );
        gallery.set_start(Some("Buttons"), Some(dark), Some("washi"), true, false);
        let mut surface = fusuma::sumie::new(WIDTH, HEIGHT).unwrap();
        assert!(gallery.frame(&mut surface).unwrap().is_some());
        assert_eq!(gallery.page(), Page::Buttons);
        assert_eq!(gallery.palette().design(), Design::Fusuma);
        let before: Vec<_> = (0..HEIGHT as i32)
            .flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y)))
            .map(|(x, y)| surface.pixel(x, y).unwrap())
            .collect();

        gallery.set_start(None, Some(dark), Some("cyberdeck"), true, false);
        assert!(gallery.frame(&mut surface).unwrap().is_some());
        assert_eq!(gallery.page(), Page::Buttons);
        assert!(gallery.is_compact());
        assert_eq!(gallery.is_dark(), dark);
        assert_eq!(gallery.palette().design(), Design::Cyberdeck);
        assert_eq!(gallery.theme().colors, Palette::CYBERDECK.colors(dark));

        let click = gallery.widgets().click_me.expect("Buttons primary action");
        let semantic = gallery
            .tree()
            .semantics()
            .find(|entry| entry.id == click)
            .expect("the real primary action is in the semantic tree");
        assert_eq!((semantic.role, semantic.name), (Role::Button, "Click me"));
        assert!(!semantic.disabled);
        let r = semantic.rect;
        assert!(r.w > 0 && r.h > 0 && r.x >= 0 && r.right() <= WIDTH as i32);
        assert!(
            r.y < HEIGHT as i32 && r.bottom() > 0,
            "button is visible: {r:?}"
        );

        let changed = (0..HEIGHT as i32)
            .flat_map(|y| (0..WIDTH as i32).map(move |x| (x, y)))
            .zip(before)
            .any(|((x, y), old)| surface.pixel(x, y) != Some(old));
        assert!(
            changed,
            "the design switch must change actual surface pixels"
        );

        if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
            let mode = if dark { "dark" } else { "light" };
            let png = fusuma::sumie::png(&surface).unwrap();
            let path = Path::new(&dir).join(format!("cyberdeck-{mode}-narrow-Buttons.png"));
            write_new_capture(&path, &png).expect("new capture path must not already exist");
        }
    }
}
