//! Pictures drawn on a real renderer and read back.

use fusuma_render::{Color, Probe, Rect, Renderer};
use fusuma_vector::{Lottie, Svg};

fn canvas() -> impl Renderer + Probe {
    let mut r = fusuma_render_vello_cpu::new(100, 100).expect("a surface");
    r.clear(Color::BLACK).expect("clear");
    r
}

fn near(a: Color, b: Color) -> bool {
    a.r.abs_diff(b.r) < 8 && a.g.abs_diff(b.g) < 8 && a.b.abs_diff(b.b) < 8
}

const RED: Color = Color::rgb(255, 0, 0);
const GREEN: Color = Color::rgb(0, 128, 0);

#[test]
fn an_svg_rect_circle_and_path_are_drawn_where_the_view_box_puts_them() {
    let svg = Svg::parse(
        r##"<?xml version="1.0"?><!-- a comment with <tags> -->
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
          <rect x="0" y="0" width="5" height="5" fill="#f00"/>
          <circle cx="7.5" cy="7.5" r="2" fill="green"/>
          <path d="M5 0 L10 0 L10 5 Z" fill="rgb(0, 0, 255)"/>
        </svg>"##,
    )
    .unwrap();
    assert_eq!((svg.width, svg.height), (10.0, 10.0));
    let mut r = canvas();
    svg.draw(&mut r, Rect::new(0, 0, 100, 100), Color::WHITE)
        .unwrap();
    assert!(near(r.pixel(20, 20).unwrap(), RED), "{:?}", r.pixel(20, 20));
    assert!(
        near(r.pixel(75, 75).unwrap(), GREEN),
        "{:?}",
        r.pixel(75, 75)
    );
    assert!(
        near(r.pixel(90, 10).unwrap(), Color::rgb(0, 0, 255)),
        "the triangle"
    );
    assert!(
        near(r.pixel(55, 10).unwrap(), Color::BLACK),
        "its empty corner"
    );
    assert!(near(r.pixel(10, 90).unwrap(), Color::BLACK), "nothing else");
}

#[test]
fn it_fits_the_picture_in_the_box_centred_with_its_proportions() {
    let svg = Svg::parse(
        r##"<svg viewBox="0 0 20 10"><rect width="20" height="10" fill="#f00"/></svg>"##,
    )
    .unwrap();
    let mut r = canvas();
    svg.draw(&mut r, Rect::new(0, 0, 100, 100), Color::WHITE)
        .unwrap();
    assert!(near(r.pixel(50, 50).unwrap(), RED));
    assert!(
        near(r.pixel(50, 10).unwrap(), Color::BLACK),
        "above the picture: the box is taller than it"
    );
    assert!(near(r.pixel(50, 90).unwrap(), Color::BLACK), "and below");
    let mut r = canvas();
    svg.draw(&mut r, Rect::new(10, 20, 40, 40), Color::WHITE)
        .unwrap();
    assert!(near(r.pixel(30, 40).unwrap(), RED), "moved to the box");
    assert!(near(r.pixel(5, 40).unwrap(), Color::BLACK));
    // An empty box draws nothing.
    svg.draw(&mut r, Rect::new(0, 0, 0, 50), Color::WHITE)
        .unwrap();
}

#[test]
fn groups_pass_their_style_and_transform_down_and_current_color_is_the_callers() {
    let svg = Svg::parse(
        r##"<svg width="10" height="10">
        <g fill="#00f" transform="translate(5 0)">
          <rect width="5" height="5"/>
          <rect y="5" width="5" height="5" fill="currentColor"/>
          <rect x="-5" y="5" width="5" height="5" fill="none" stroke="red" stroke-width="2"/>
        </g></svg>"##,
    )
    .unwrap();
    let mut r = canvas();
    svg.draw(&mut r, Rect::new(0, 0, 100, 100), Color::rgb(255, 255, 0))
        .unwrap();
    assert!(
        near(r.pixel(75, 25).unwrap(), Color::rgb(0, 0, 255)),
        "inherited fill, moved"
    );
    assert!(
        near(r.pixel(75, 75).unwrap(), Color::rgb(255, 255, 0)),
        "currentColor"
    );
    assert!(
        near(r.pixel(25, 50).unwrap(), RED),
        "a stroke with no fill: the edge is red"
    );
    assert!(
        near(r.pixel(25, 75).unwrap(), Color::BLACK),
        "and the inside is empty"
    );
}

#[test]
fn opacity_and_style_attributes_blend_what_is_under() {
    let svg = Svg::parse(
        r##"<svg viewBox="0 0 2 1"><rect width="1" height="1" style="fill:#fff;opacity:0.5"/>
        <rect x="1" width="1" height="1" fill="#fff" fill-opacity="0.25"/></svg>"##,
    )
    .unwrap();
    let mut r = canvas();
    svg.draw(&mut r, Rect::new(0, 0, 100, 100), Color::WHITE)
        .unwrap();
    let a = r.pixel(25, 50).unwrap();
    let b = r.pixel(75, 50).unwrap();
    assert!((110..=146).contains(&a.r), "half: {a:?}");
    assert!((50..=78).contains(&b.r), "a quarter: {b:?}");
}

#[test]
fn a_lottie_square_moves_with_its_keyframes_and_the_easing() {
    let json = r##"{"v":"5.7","fr":10,"ip":0,"op":20,"w":100,"h":100,"layers":[
      {"ty":4,"ind":1,"ip":0,"op":20,"ks":{"p":{"a":1,"k":[
          {"t":0,"s":[10,50],"i":{"x":[1],"y":[1]},"o":{"x":[0],"y":[0]}},
          {"t":20,"s":[90,50]}]}},
       "shapes":[{"ty":"gr","it":[
          {"ty":"rc","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[20,20]},"r":{"a":0,"k":0}},
          {"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}},
          {"ty":"tr","p":{"a":0,"k":[0,0]},"a":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}]}]}]}"##;
    let l = Lottie::parse(json).unwrap();
    assert_eq!(l.duration_ms(), 2000);
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), l.frame_at(0, false))
        .unwrap();
    assert!(
        near(r.pixel(10, 50).unwrap(), RED),
        "at the start it is on the left"
    );
    assert!(near(r.pixel(50, 50).unwrap(), Color::BLACK));
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), l.frame_at(1000, false))
        .unwrap();
    assert!(
        near(r.pixel(50, 50).unwrap(), RED),
        "half way it is in the middle"
    );
    assert!(near(r.pixel(10, 50).unwrap(), Color::BLACK));
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), l.frame_at(5000, false))
        .unwrap();
    assert!(
        near(r.pixel(90, 50).unwrap(), RED),
        "not looped it stays at the end"
    );
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), l.frame_at(2000, true))
        .unwrap();
    assert!(
        near(r.pixel(10, 50).unwrap(), RED),
        "looped it is back at the start"
    );
}

#[test]
fn parents_scale_and_opacity_and_layer_order_work_and_unknown_layers_are_skipped() {
    let json = r##"{"fr":30,"ip":0,"op":30,"w":100,"h":100,"layers":[
      {"ty":4,"ind":1,"parent":2,"ip":0,"op":30,"ks":{"o":{"a":0,"k":50}},
       "shapes":[{"ty":"gr","it":[
          {"ty":"el","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[40,40]}},
          {"ty":"fl","c":{"a":0,"k":[1,1,1,1]},"o":{"a":0,"k":100}},
          {"ty":"tr"}]}]},
      {"ty":3,"ind":2,"ip":0,"op":30,"ks":{"p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[100,100]}}},
      {"ty":0,"ind":3,"ip":0,"op":30},
      {"ty":4,"ind":4,"ip":0,"op":30,
       "shapes":[{"ty":"rc","p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0}},
                 {"ty":"fl","c":{"a":0,"k":[0,0,1,1]},"o":{"a":0,"k":100}},{"ty":"zz"}]},
      {"ty":4,"ind":5,"ip":40,"op":50,
       "shapes":[{"ty":"rc","p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0}},
                 {"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}}]}]}"##;
    let l = Lottie::parse(json).unwrap();
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 5.0).unwrap();
    let c = r.pixel(50, 50).unwrap();
    // The circle is on top (the first layer), half see-through, over the blue square below it; its parent put it in the middle.
    assert!(
        c.b > 200 && (110..=146).contains(&c.r),
        "white at half over blue: {c:?}"
    );
    assert!(
        near(r.pixel(10, 10).unwrap(), Color::rgb(0, 0, 255)),
        "the square covers the rest"
    );
    // A layer that is out of its frames is not drawn: the red one starts at 40.
    assert!(c.r < 200 || c.b > 100);
}

#[test]
fn a_bezier_path_and_a_stroke_and_an_animated_path_are_drawn() {
    let json = r##"{"fr":10,"ip":0,"op":10,"w":100,"h":100,"layers":[{"ty":4,"ind":1,"ip":0,"op":10,
      "shapes":[{"ty":"sh","ks":{"a":1,"k":[
          {"t":0,"s":[{"c":true,"v":[[10,10],[40,10],[40,40],[10,40]],"i":[[0,0],[0,0],[0,0],[0,0]],"o":[[0,0],[0,0],[0,0],[0,0]]}]},
          {"t":10,"s":[{"c":true,"v":[[60,10],[90,10],[90,40],[60,40]],"i":[[0,0],[0,0],[0,0],[0,0]],"o":[[0,0],[0,0],[0,0],[0,0]]}]}]}},
        {"ty":"fl","c":{"a":0,"k":[0,1,0,1]},"o":{"a":0,"k":100}},
        {"ty":"st","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100},"w":{"a":0,"k":6}}]}]}"##;
    let l = Lottie::parse(json).unwrap();
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 0.0).unwrap();
    assert!(
        near(r.pixel(25, 25).unwrap(), Color::rgb(0, 255, 0)),
        "the green square"
    );
    assert!(
        near(r.pixel(8, 25).unwrap(), RED),
        "its red edge, outside the fill: the stroke is the last item so it is under"
    );
    assert!(
        near(r.pixel(75, 25).unwrap(), Color::BLACK),
        "nothing on the right yet"
    );
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 5.0).unwrap();
    assert!(
        near(r.pixel(50, 25).unwrap(), Color::rgb(0, 255, 0)),
        "half way: in the middle"
    );
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 9.9).unwrap();
    assert!(
        near(r.pixel(75, 25).unwrap(), Color::rgb(0, 255, 0)),
        "at the end: on the right"
    );
}

#[test]
fn what_is_not_a_picture_is_refused_with_a_message() {
    assert!(Svg::parse("hello").is_err());
    assert!(Svg::parse("<svg></svg>").is_err(), "no size");
    assert!(Svg::parse("<svg viewBox=\"0 0 0 0\"/>").is_err());
    assert!(Lottie::parse("{").is_err());
    assert!(Lottie::parse("{}").is_err());
    assert!(Lottie::parse(r#"{"fr":0,"ip":0,"op":10,"w":1,"h":1}"#).is_err());
    assert!(Lottie::parse(r#"{"fr":30,"ip":10,"op":10,"w":1,"h":1}"#).is_err());
}

#[test]
fn hostile_input_does_not_panic_or_run_away() {
    // A very deep JSON, a long run of unclosed tags, absurd numbers, odd path data.
    let deep = format!("{}1{}", "[".repeat(10_000), "]".repeat(10_000));
    assert!(fusuma_vector::json::parse(&deep).is_err());
    let tags = format!("<svg viewBox=\"0 0 10 10\">{}", "<g>".repeat(50_000));
    let _ = Svg::parse(&tags);
    let svg = Svg::parse(
        r##"<svg viewBox="0 0 1e30 1e30"><path d="M1e38 1e38 L-1e38 q a 1 1 0 2 2 3 3 C 1 2 3 z M"/><rect width="1e30" height="1e30" fill="#f00" stroke="red" stroke-width="1e30"/></svg>"##,
    );
    if let Ok(s) = svg {
        let mut r = canvas();
        s.draw(
            &mut r,
            Rect::new(i32::MIN, i32::MIN, u32::MAX, u32::MAX),
            Color::WHITE,
        )
        .unwrap();
        s.draw(&mut r, Rect::new(0, 0, 100, 100), Color::WHITE)
            .unwrap();
    }
    let l = Lottie::parse(
        r##"{"fr":1e-30,"ip":0,"op":1e30,"w":1e30,"h":1e-30,"layers":[{"ty":4,"ind":1,"ip":-1e30,"op":1e30,"parent":1,
        "ks":{"s":{"a":0,"k":[1e30,1e30]},"r":{"a":0,"k":1e30}},
        "shapes":[{"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[1e30,0]},"s":{"a":0,"k":[1e30,1e30]},"r":{"a":0,"k":1e30}},
          {"ty":"fl"},{"ty":"st"}]}]}]}"##,
    );
    if let Ok(l) = l {
        let mut r = canvas();
        l.draw(
            &mut r,
            Rect::new(0, 0, 100, 100),
            l.frame_at(u32::MAX, true),
        )
        .unwrap();
        let _ = l.duration_ms();
    }
}

fn layer(extra: &str, shapes: &str) -> String {
    format!(
        r##"{{"fr":10,"ip":0,"op":40,"w":100,"h":100,"layers":[{{"ty":4,"ind":1,{extra}"shapes":[{shapes}]}}]}}"##
    )
}

fn square(color: &str, size: u32) -> String {
    format!(
        r##"{{"ty":"rc","p":{{"a":0,"k":[50,50]}},"s":{{"a":0,"k":[{size},{size}]}},"r":{{"a":0,"k":0}}}},{{"ty":"fl","c":{{"a":0,"k":{color}}},"o":{{"a":0,"k":100}}}}"##
    )
}

#[test]
fn a_layer_is_drawn_only_between_its_in_and_out_frames() {
    let l = Lottie::parse(&layer(r#""ip":10,"op":20,"#, &square("[1,0,0,1]", 100))).unwrap();
    let shown = |f: f32| {
        let mut r = canvas();
        l.draw(&mut r, Rect::new(0, 0, 100, 100), f).unwrap();
        near(r.pixel(50, 50).unwrap(), RED)
    };
    assert!(!shown(9.9), "before its in point");
    assert!(shown(10.0), "at its in point");
    assert!(shown(19.9), "just before its out point");
    assert!(!shown(20.0), "at its out point");
}

#[test]
fn a_lottie_is_fitted_into_a_box_that_is_not_square_with_its_proportions() {
    let l = Lottie::parse(&layer("", &square("[1,0,0,1]", 100))).unwrap();
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 50), 0.0).unwrap();
    assert!(near(r.pixel(50, 25).unwrap(), RED), "in the middle");
    assert!(
        near(r.pixel(10, 25).unwrap(), Color::BLACK),
        "narrower than the box: 25 px each side"
    );
    assert!(near(r.pixel(90, 25).unwrap(), Color::BLACK));
    assert!(
        near(r.pixel(50, 60).unwrap(), Color::BLACK),
        "and not taller than the box"
    );
}

#[test]
fn what_comes_first_in_a_group_is_on_top_and_a_groups_opacity_applies_to_what_it_holds() {
    // A fill listed first is over a stroke listed after it.
    let shapes = String::from(
        r##"{"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[60,60]},"r":{"a":0,"k":0}},
        {"ty":"fl","c":{"a":0,"k":[0,1,0,1]},"o":{"a":0,"k":100}},
        {"ty":"st","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100},"w":{"a":0,"k":20}},
        {"ty":"tr","o":{"a":0,"k":100}}]}"##,
    );
    let l = Lottie::parse(&layer("", &shapes)).unwrap();
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 0.0).unwrap();
    assert!(
        near(r.pixel(25, 50).unwrap(), Color::rgb(0, 255, 0)),
        "the fill is over the inner half of the stroke"
    );
    assert!(
        near(r.pixel(16, 50).unwrap(), RED),
        "and the outer half shows"
    );
    let half = shapes.replace(r#""tr","o":{"a":0,"k":100}"#, r#""tr","o":{"a":0,"k":50}"#);
    let l = Lottie::parse(&layer("", &half)).unwrap();
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 0.0).unwrap();
    let c = r.pixel(50, 50).unwrap();
    assert!((110..=146).contains(&c.g), "half see-through: {c:?}");
}

#[test]
fn a_childs_transform_is_inside_its_parents_and_a_null_layer_draws_nothing_itself() {
    let json = r##"{"fr":10,"ip":0,"op":10,"w":100,"h":100,"layers":[
      {"ty":4,"ind":1,"parent":2,"ip":0,"op":10,"ks":{"p":{"a":0,"k":[10,0]}},
       "shapes":[{"ty":"rc","p":{"a":0,"k":[0,50]},"s":{"a":0,"k":[10,10]},"r":{"a":0,"k":0}},
                 {"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}}]},
      {"ty":3,"ind":2,"ip":0,"op":10,"ks":{"s":{"a":0,"k":[200,200]}},
       "shapes":[{"ty":"rc","p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0}},
                 {"ty":"fl","c":{"a":0,"k":[0,0,1,1]},"o":{"a":0,"k":100}}]}]}"##;
    let l = Lottie::parse(json).unwrap();
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 0.0).unwrap();
    // The child is at x = 10 in its parent, which scales by 2: its centre is at 20, 100 (off the bottom) ... and 10 px wide is 20.
    assert!(near(r.pixel(20, 99).unwrap(), RED), "{:?}", r.pixel(20, 99));
    assert!(
        near(r.pixel(60, 50).unwrap(), Color::BLACK),
        "the null layer's own shape is not drawn"
    );
}

#[test]
fn a_held_path_key_stays_until_the_next_one_and_an_animated_anchor_follows_its_keys() {
    let path = |x: i32| {
        format!(
            r#"{{"c":true,"v":[[{x},10],[{},10],[{},40],[{x},40]],"i":[[0,0],[0,0],[0,0],[0,0]],"o":[[0,0],[0,0],[0,0],[0,0]]}}"#,
            x + 30,
            x + 30
        )
    };
    let shapes = format!(
        r##"{{"ty":"sh","ks":{{"a":1,"k":[{{"t":0,"h":1,"s":[{}]}},{{"t":10,"s":[{}]}}]}}}},{{"ty":"fl","c":{{"a":0,"k":[0,1,0,1]}},"o":{{"a":0,"k":100}}}}"##,
        path(10),
        path(60)
    );
    let l = Lottie::parse(&layer("", &shapes)).unwrap();
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 5.0).unwrap();
    assert!(
        near(r.pixel(25, 25).unwrap(), Color::rgb(0, 255, 0)),
        "held at the first path"
    );
    assert!(near(r.pixel(75, 25).unwrap(), Color::BLACK));
    // An anchor that moves takes the layer's drawing with it.
    let moving = r##"{"fr":10,"ip":0,"op":40,"w":100,"h":100,"layers":[{"ty":4,"ind":1,
      "ks":{"a":{"a":1,"k":[{"t":0,"s":[0,0]},{"t":10,"s":[40,0]}]}},
      "shapes":[{"ty":"rc","p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[10,10]},"r":{"a":0,"k":0}},
                {"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}}]}]}"##;
    let l = Lottie::parse(moving).unwrap();
    let mut r = canvas();
    l.draw(&mut r, Rect::new(0, 0, 100, 100), 10.0).unwrap();
    assert!(
        near(r.pixel(10, 50).unwrap(), RED),
        "anchor at 40: the square moved left by 40"
    );
    assert!(near(r.pixel(50, 50).unwrap(), Color::BLACK));
}

#[test]
fn a_hairline_stroke_still_shows_as_a_pixel() {
    let svg = Svg::parse(
        r##"<svg viewBox="0 0 100 100"><line x1="0" y1="50" x2="100" y2="50" stroke="#fff" stroke-width="0.01"/></svg>"##,
    )
    .unwrap();
    let mut r = canvas();
    svg.draw(&mut r, Rect::new(0, 0, 100, 100), Color::WHITE)
        .unwrap();
    let on = (48..=51).filter_map(|y| r.pixel(50, y)).any(|c| c.r > 100);
    assert!(on, "a line of 0.01 is drawn at least one pixel wide");
}

/// What a target of your own sees: every fill and stroke, in order.
#[derive(Default)]
struct Log(Vec<String>);

impl fusuma_vector::Paths for Log {
    type Error = &'static str;

    fn fill_path(
        &mut self,
        path: &[fusuma_render::PathCmd],
        color: Color,
    ) -> Result<(), &'static str> {
        self.0.push(format!("fill {} {}", path.len(), color.r));
        Ok(())
    }

    fn stroke_path(
        &mut self,
        _: &[fusuma_render::PathCmd],
        width: u32,
        color: Color,
    ) -> Result<(), &'static str> {
        self.0.push(format!("stroke {width} {}", color.g));
        if width > 100 { Err("too wide") } else { Ok(()) }
    }
}

#[test]
fn a_picture_can_be_drawn_onto_a_target_that_is_not_a_renderer() {
    let svg = Svg::parse(r##"<svg viewBox="0 0 10 10"><rect width="10" height="10" fill="#f00" stroke="#0f0" stroke-width="2"/></svg>"##).unwrap();
    let mut log = Log::default();
    svg.draw_paths(&mut log, Rect::new(0, 0, 100, 100), Color::WHITE)
        .unwrap();
    assert_eq!(log.0.len(), 2);
    assert!(
        log.0[0].starts_with("fill ") && log.0[0].ends_with(" 255"),
        "{:?}",
        log.0
    );
    assert_eq!(log.0[1], "stroke 20 255", "scaled by the fit");
    let l = Lottie::parse(&layer("", &square("[0,1,0,1]", 100))).unwrap();
    let mut log = Log::default();
    l.draw_paths(&mut log, Rect::new(0, 0, 100, 100), 0.0)
        .unwrap();
    assert_eq!(log.0.len(), 1);
    assert!(log.0[0].starts_with("fill "));
    // The target's error comes back as it is.
    let wide = Svg::parse(r##"<svg viewBox="0 0 10 10"><rect width="10" height="10" stroke="#0f0" stroke-width="20"/></svg>"##).unwrap();
    assert_eq!(
        wide.draw_paths(&mut Log::default(), Rect::new(0, 0, 100, 100), Color::WHITE),
        Err("too wide")
    );
}
