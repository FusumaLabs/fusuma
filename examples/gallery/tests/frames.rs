#![allow(clippy::unwrap_used, clippy::expect_used)]

//! The gallery as a web page shows it: framed by another page (`?embed=1`) at the width of a phone, a tablet, a desktop and a
//! wide screen, and as the whole app. Nothing may leave the screen sideways: a box cut by the edge of the frame is a page that
//! does not fit, which a visitor on a phone sees as a broken page.
//!
//! The web host declares a desktop (or, with a touch screen, a phone), never a watch, so the screens here do the same. (A frame
//! under 480 px wide used to be taken for a watch, and lost its embed layout.)

use fusuma::{App, FormFactor, Screen};
use fusuma_gallery::{Page, Showcase};

/// `(name, width, height, embed, touch)`: the sizes the site's frames and a browser window have.
const SIZES: [(&str, u32, u32, bool, bool); 16] = [
    ("frame 320", 320, 448, true, true),
    ("frame 350", 350, 448, true, true),
    ("frame 390", 390, 700, true, true),
    ("frame 470", 470, 448, true, false),
    ("frame 600", 600, 720, true, false),
    ("frame 768", 768, 600, true, false),
    ("frame 1100", 1100, 448, true, false),
    ("frame 2560", 2560, 900, true, false),
    ("app 320", 320, 640, false, true),
    ("app landscape", 844, 390, false, true),
    ("app 360", 360, 780, false, true),
    ("app 390", 390, 844, false, true),
    ("app 500", 500, 800, false, false),
    ("app 768", 768, 900, false, false),
    ("app 1440", 1440, 850, false, false),
    ("app 2560", 2560, 1300, false, false),
];

/// The page as the web host sets it up, after a few frames.
fn shown(page: Page, w: u32, h: u32, embed: bool, touch: bool) -> Showcase {
    let mut s = Showcase::new(w, h);
    s.set_start(Some(page.name()), Some(true), None, true, false);
    if embed {
        s.set_embed(true);
    }
    let form = if touch {
        FormFactor::Phone
    } else {
        FormFactor::Desktop
    };
    App::screen(&mut s, Screen::new(w, h).with_form_factor(form));
    let mut r = fusuma::sumie::new(w, h).unwrap();
    for _ in 0..4 {
        App::tick(&mut s, 16);
        s.frame(&mut r).unwrap();
    }
    s
}

/// The boxes of the page that stand past the left or right edge of a `w` x `h` screen while on it. What a scroll container
/// that runs along a row holds is not looked at: it is meant to go past its edge.
fn overflowing(s: &Showcase, w: u32, h: u32) -> Vec<(i64, String)> {
    let t = s.tree();
    let (w, h) = (i64::from(w), i64::from(h));
    let mut found = Vec::new();
    let mut stack: Vec<_> = t.root().into_iter().collect();
    while let Some(id) = stack.pop() {
        if t.is_hidden(id) {
            continue;
        }
        if let Some(r) = t.rect(id) {
            let (x, y) = (i64::from(r.x), i64::from(r.y));
            let (right, bottom) = (x + i64::from(r.w), y + i64::from(r.h));
            let on = r.w > 0 && r.h > 0 && y < h && bottom > 0;
            if on && (x < 0 || right > w) {
                found.push(((-x).max(right - w), std::format!("{id:?}")));
            }
        }
        if !t.scrolls_along_row(id) {
            stack.extend(t.children(id));
        }
    }
    found
}

#[test]
fn no_page_leaves_the_screen_sideways_at_any_width() {
    let mut bad = Vec::new();
    for (name, w, h, embed, touch) in SIZES {
        for page in Page::ALL {
            let s = shown(page, w, h, embed, touch);
            let out = overflowing(&s, w, h);
            if let Some(worst) = out.iter().map(|o| o.0).max() {
                bad.push(std::format!(
                    "{name}: {} by {worst} px ({} boxes)",
                    page.name(),
                    out.len()
                ));
            }
        }
    }
    assert!(bad.is_empty(), "pages that do not fit:\n{}", bad.join("\n"));
}

#[test]
fn a_frame_is_one_page_without_the_header_at_every_width() {
    // The embed layout holds from a phone to a wide screen: the page and nothing else. The back button of a watch, the
    // sidebar and the status line are not there.
    for (name, w, h, embed, touch) in SIZES {
        if !embed {
            continue;
        }
        let s = shown(Page::Buttons, w, h, true, touch);
        assert!(s.sidebar_item(Page::Buttons).is_none(), "{name}: a sidebar");
        assert!(s.nav_buttons().is_none(), "{name}: the buttons of a page");
        assert!(
            s.back_button().is_none(),
            "{name}: the back button of a watch"
        );
        assert!(s.theme_button().is_none(), "{name}: the theme button");
        assert_ne!(s.class(), fusuma::Class::Watch, "{name}: taken for a watch");
    }
}

/// Cards that stand side by side in a grid are as tall as each other (a short card used to leave a hole under it, because a
/// grid cell ignored its own `align_self`).
#[test]
fn cards_in_a_row_of_a_grid_are_as_tall_as_each_other() {
    for page in [
        Page::Foundations,
        Page::Shape,
        Page::Interaction,
        Page::Selection,
        Page::Progress,
    ] {
        let s = shown(page, 1100, 4000, false, false);
        let t = s.tree();
        let mut stack: Vec<_> = t.root().into_iter().collect();
        while let Some(id) = stack.pop() {
            let kids: Vec<_> = t.children(id).filter_map(|k| t.rect(k)).collect();
            for (i, a) in kids.iter().enumerate() {
                for b in &kids[i + 1..] {
                    // Side by side, the same top, both wide enough to be a card and about as wide as each other.
                    let like =
                        a.y == b.y && a.x != b.x && a.w > 200 && b.w > 200 && a.w.abs_diff(b.w) < 4;
                    assert!(!like || a.h == b.h, "{}: {a:?} next to {b:?}", page.name());
                }
            }
            stack.extend(t.children(id));
        }
    }
}

/// The sidebar scrolls, and says so at rest: a faint bar stays after the bar of a move has faded.
#[test]
fn the_sidebar_keeps_a_faint_scrollbar_at_rest() {
    let mut s = shown(Page::Buttons, 1100, 500, false, false);
    for _ in 0..200 {
        App::tick(&mut s, 16);
    }
    let item = s.sidebar_item(Page::Foundations).unwrap();
    // The item is in a column in the row of the entry, and the row is in the scrolling sidebar.
    let t = s.tree();
    let side = t
        .parent_of(t.parent_of(t.parent_of(item).unwrap()).unwrap())
        .unwrap();
    let alpha = s.tree().scrollbar_alpha(side, s.theme()).unwrap();
    assert!(
        (1..255).contains(&alpha),
        "faint, not gone or whole: {alpha}"
    );
}
