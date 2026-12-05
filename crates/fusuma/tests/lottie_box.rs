//! A Lottie in a tree plays with the frame clock.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(all(feature = "vector", feature = "renderer-vello-cpu"))]

use fusuma::render::{Color, Probe, Rect, Renderer};
use fusuma::{Length, LottieBox, NodeId, Play, Style, SvgBox, Theme, Tree};

/// A red square that is there from frame 10 to 20 of 40, at 10 frames a second: from 1 s to 2 s of 4 s.
const SHOWN_1S_TO_2S: &str = r#"{"fr":10,"ip":0,"op":40,"w":100,"h":100,"layers":[{"ty":4,"ind":1,"ip":10,"op":20,"shapes":[
{"ty":"rc","p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0}},
{"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}}]}]}"#;

static BOX: LottieBox = LottieBox::new(SHOWN_1S_TO_2S);
static BROKEN: LottieBox = LottieBox::new("not json");

const THEME: Theme = Theme::DARK;

/// A tree that is laid out (a node that has no place yet is not stepped).
fn tree(widget: &'static LottieBox, play: Play) -> (Tree<4>, NodeId) {
    let mut t = Tree::<4>::new();
    let root = t.column(None, Style::new()).unwrap();
    let id = t
        .custom(
            Some(root),
            widget,
            play,
            Style::new()
                .width(Length::Fixed(40))
                .height(Length::Fixed(40)),
        )
        .unwrap();
    let s = fusuma::renderers::vello_cpu::new(60, 60).unwrap();
    t.update(&s, &THEME, Rect::new(0, 0, 60, 60));
    (t, id)
}

/// Whether the middle of the box is red now.
fn red(t: &mut Tree<4>) -> bool {
    let mut s = fusuma::renderers::vello_cpu::new(60, 60).unwrap();
    t.update(&s, &THEME, Rect::new(0, 0, 60, 60));
    s.clear(Color::BLACK).unwrap();
    t.paint(&mut s, &THEME).unwrap();
    let p = s.pixel(20, 20).unwrap();
    p.r > 200 && p.g < 40 && p.b < 40
}

#[test]
fn it_shows_the_frame_the_clock_is_at() {
    let (mut t, id) = tree(&BOX, Play::once());
    assert!(!red(&mut t), "the layer comes in at 1 s");
    assert!(t.advance(&THEME, 500));
    assert!(!red(&mut t), "0.5 s");
    t.advance(&THEME, 1000);
    assert!(red(&mut t), "1.5 s");
    assert_eq!(t.custom_state(id, &BOX), Some(1500));
    t.advance(&THEME, 1000);
    assert!(!red(&mut t), "2.5 s: the layer has gone");
}

#[test]
fn once_it_stops_on_the_last_frame_and_asks_for_no_more_frames() {
    let (mut t, id) = tree(&BOX, Play::once());
    assert!(t.advance(&THEME, 3000), "still running");
    assert!(t.advance(&THEME, 5000), "this step reaches the end");
    assert_eq!(t.custom_state(id, &BOX), Some(4000), "held at its length");
    assert!(!t.advance(&THEME, 16), "at rest: no more frames");
    assert_eq!(t.custom_state(id, &BOX), Some(4000));
}

#[test]
fn looping_starts_again_and_never_stops() {
    let (mut t, id) = tree(&BOX, Play::looping());
    t.advance(&THEME, 3900);
    assert!(
        t.advance(&THEME, 1600),
        "5.5 s is 1.5 s of the second round"
    );
    assert_eq!(t.custom_state(id, &BOX), Some(1500));
    assert!(red(&mut t));
    assert!(t.advance(&THEME, 10));
}

#[test]
fn held_it_does_not_move_and_asks_for_nothing() {
    let (mut t, id) = tree(&BOX, Play::looping().paused(true));
    assert!(!t.advance(&THEME, 1500));
    assert_eq!(t.custom_state(id, &BOX), Some(0));
    assert!(!red(&mut t));
}

#[test]
fn text_that_is_no_animation_is_an_empty_box_that_does_not_run() {
    assert!(BOX.is_readable());
    assert!(!BROKEN.is_readable());
    let (mut t, id) = tree(&BROKEN, Play::looping());
    assert!(!t.advance(&THEME, 100), "nothing to play");
    assert_eq!(t.custom_state(id, &BROKEN), Some(0));
    assert!(!red(&mut t));
}

#[test]
fn its_size_is_the_compositions_unless_the_style_says() {
    let mut t = Tree::<4>::new();
    let root = t.column(None, Style::new()).unwrap();
    let id = t
        .custom(Some(root), &BOX, Play::once(), Style::new())
        .unwrap();
    let s = fusuma::renderers::vello_cpu::new(200, 200).unwrap();
    t.update(&s, &THEME, Rect::new(0, 0, 200, 200));
    let r = t.rect(id).unwrap();
    assert_eq!((r.w, r.h), (100, 100));
}

/// Shown only on the last frame (39 of 40), and a one-millisecond animation, and one with no length at all.
static LAST: LottieBox = LottieBox::new(
    r#"{"fr":10,"ip":0,"op":40,"w":100,"h":100,"layers":[{"ty":4,"ind":1,"ip":39,"op":40,"shapes":[
{"ty":"rc","p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0}},
{"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}}]}]}"#,
);
static ONE_MS: LottieBox = LottieBox::new(r#"{"fr":1000,"ip":0,"op":1,"w":10,"h":10,"layers":[]}"#);
static NO_LENGTH: LottieBox =
    LottieBox::new(r#"{"fr":1000,"ip":0,"op":0.0001,"w":10,"h":10,"layers":[]}"#);

#[test]
fn played_once_it_ends_on_its_last_frame_not_its_first() {
    let (mut t, _) = tree(&LAST, Play::once());
    assert!(!red(&mut t), "the first frame is empty");
    t.advance(&THEME, 9000);
    assert!(red(&mut t), "the last frame is held");
}

#[test]
fn a_loop_of_one_millisecond_or_none_wraps_and_does_not_divide_by_zero() {
    let (mut t, id) = tree(&ONE_MS, Play::looping());
    assert!(t.advance(&THEME, 1));
    assert_eq!(t.custom_state(id, &ONE_MS), Some(0), "1 ms is one round");
    let (mut t, id) = tree(&NO_LENGTH, Play::looping());
    assert!(t.advance(&THEME, 50));
    assert_eq!(t.custom_state(id, &NO_LENGTH), Some(0));
}

#[test]
fn what_cannot_be_read_is_64_by_64() {
    let mut t = Tree::<4>::new();
    let root = t.column(None, Style::new()).unwrap();
    let id = t
        .custom(Some(root), &BROKEN, Play::once(), Style::new())
        .unwrap();
    let s = fusuma::renderers::vello_cpu::new(200, 200).unwrap();
    t.update(&s, &THEME, Rect::new(0, 0, 200, 200));
    let r = t.rect(id).unwrap();
    assert_eq!((r.w, r.h), (64, 64));
}

static DOT: SvgBox = SvgBox::new(
    r#"<svg viewBox="0 0 10 10"><rect width="10" height="10" fill="currentColor"/></svg>"#,
);
static NO_SVG: SvgBox = SvgBox::new("<p>no</p>");

#[test]
fn an_svg_takes_the_theme_text_colour_for_current_color_and_has_the_pictures_size() {
    let mut t = Tree::<4>::new();
    let root = t.column(None, Style::new()).unwrap();
    let id = t.custom(Some(root), &DOT, (), Style::new()).unwrap();
    let mut s = fusuma::renderers::vello_cpu::new(60, 60).unwrap();
    t.update(&s, &THEME, Rect::new(0, 0, 60, 60));
    assert_eq!((t.rect(id).unwrap().w, t.rect(id).unwrap().h), (10, 10));
    s.clear(Color::BLACK).unwrap();
    t.paint(&mut s, &THEME).unwrap();
    assert_eq!(s.pixel(5, 5).unwrap(), THEME.colors.text);
    assert_eq!(s.pixel(30, 30).unwrap(), Color::BLACK, "nothing around it");
    let light = Theme::LIGHT;
    s.clear(Color::BLACK).unwrap();
    t.paint(&mut s, &light).unwrap();
    assert_eq!(
        s.pixel(5, 5).unwrap(),
        light.colors.text,
        "and it follows the theme"
    );
}

#[test]
fn an_svg_that_cannot_be_read_is_an_empty_24_by_24_box() {
    assert!(DOT.is_readable() && !NO_SVG.is_readable());
    let mut t = Tree::<4>::new();
    let root = t.column(None, Style::new()).unwrap();
    let id = t.custom(Some(root), &NO_SVG, (), Style::new()).unwrap();
    let mut s = fusuma::renderers::vello_cpu::new(60, 60).unwrap();
    t.update(&s, &THEME, Rect::new(0, 0, 60, 60));
    assert_eq!((t.rect(id).unwrap().w, t.rect(id).unwrap().h), (24, 24));
    s.clear(Color::BLACK).unwrap();
    t.paint(&mut s, &THEME).unwrap();
    assert_eq!(s.pixel(5, 5).unwrap(), Color::BLACK);
}
