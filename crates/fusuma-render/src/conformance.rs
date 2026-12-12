//! The test-suite every backend must pass, so that they all draw the same picture.
//!
//! ```ignore
//! #[test]
//! fn conforms() {
//!     fusuma_render::conformance::run_all(|| MyBackend::new(64, 64));
//! }
//! ```
//!
//! `make` must give a fresh renderer at least 64x64 pixels big. Colors are compared with a
//! tolerance, because a 16-bit display cannot hold every 8-bit value. Alpha and anti-aliasing
//! are only checked when [`Capabilities`] say the backend has them.

use crate::color::Color;
use crate::dash::Dash;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::path::{PathCmd, triangle};
use crate::renderer::{Capabilities, MIN_STATE_DEPTH, Probe, Renderer};
use crate::shader::{ShaderCx, Uniforms};
use crate::text::{Align, TextStyle};

const BLACK: Color = Color::BLACK;
const RED: Color = Color::rgb(255, 0, 0);
const GREEN: Color = Color::rgb(0, 255, 0);
const BLUE: Color = Color::rgb(0, 0, 255);
const WHITE: Color = Color::WHITE;
/// How far a channel may be off (RGB565 steps are up to 8 wide).
const TOLERANCE: u8 = 10;

fn near(a: Color, b: Color) -> bool {
    a.r.abs_diff(b.r) <= TOLERANCE
        && a.g.abs_diff(b.g) <= TOLERANCE
        && a.b.abs_diff(b.b) <= TOLERANCE
}

#[track_caller]
fn is<R: Probe>(r: &R, x: i32, y: i32, want: Color, what: &str) {
    let got = r
        .pixel(x, y)
        .unwrap_or_else(|| panic!("{what}: pixel ({x}, {y}) is outside the surface"));
    assert!(
        near(got, want),
        "{what}: pixel ({x}, {y}) is {got:?}, want {want:?}"
    );
}

fn fresh<R: Renderer + Probe>(make: &impl Fn() -> R) -> R {
    let mut r = make();
    let s = r.size();
    assert!(
        s.w >= 64 && s.h >= 64,
        "the surface must be at least 64x64, is {}x{}",
        s.w,
        s.h
    );
    r.clear(BLACK).expect("clear");
    r
}

/// A busy 1 024 x 768 picture for timing a backend: a gradient, 400 rounded boxes, 200 see-through discs, 8 shadows and 60
/// curved paths. The same scene on every backend, so the times compare.
///
/// # Panics
/// When the renderer returns an error.
pub fn complex_scene<R: Renderer>(r: &mut R) {
    use crate::{Gradient, Shadow};
    r.fill_gradient(
        Rect::new(0, 0, 1024, 768),
        0,
        Gradient::vertical(Color::rgb(20, 30, 60), Color::rgb(200, 120, 80)),
    )
    .expect("gradient");
    for i in 0..400i32 {
        let (x, y) = (i % 25 * 40, i / 25 * 46);
        let c = Color::rgb(
            (i * 37 % 256) as u8,
            (i * 91 % 256) as u8,
            (i * 53 % 256) as u8,
        );
        r.fill_rect(Rect::new(x + 2, y + 2, 36, 40), 8, c)
            .expect("box");
    }
    for i in 0..200i32 {
        r.fill_circle(
            Point::new(i * 53 % 1024, i * 29 % 768),
            (10 + i % 30) as u32,
            Color::rgba(255, 255, 255, 90),
        )
        .expect("disc");
    }
    for i in 0..8i32 {
        r.draw_shadow(
            Rect::new(60 + i * 110, 300, 90, 90),
            12,
            Shadow::drop(24, 8, 120),
        )
        .expect("shadow");
    }
    for i in 0..60i32 {
        let (x, y) = (i * 17 % 900, i * 13 % 700);
        let path = [
            PathCmd::MoveTo(Point::new(x, y)),
            PathCmd::CubicTo(
                Point::new(x + 60, y - 30),
                Point::new(x + 90, y + 60),
                Point::new(x + 120, y),
            ),
            PathCmd::LineTo(Point::new(x + 60, y + 90)),
            PathCmd::Close,
        ];
        r.fill_path(&path, Color::rgba(30, 220, 160, 140))
            .expect("path");
    }
}

/// Runs every check on fresh renderers from `make`; panics on the first difference.
///
/// # Panics
/// When the backend does not draw what the trait promises.
pub fn run_all<R: Renderer + Probe>(make: impl Fn() -> R) {
    rect_fills_inside_only(&make);
    rounded_corners_are_cut(&make);
    corner_styles(&make);
    circle_covers_its_disc(&make);
    stroked_rect_lies_inside(&make);
    filled_path(&make);
    stroked_path(&make);
    dashed_path(&make);
    rounded_clip(&make);
    path_clip(&make);
    mask_layer(&make);
    blur_layer(&make);
    clip_limits_drawing(&make);
    clip_limits_clear(&make);
    translate_moves_the_origin(&make);
    save_and_restore(&make);
    clips_nest_and_translate_first(&make);
    state_stack_depth(&make);
    text_is_drawn_inside_its_measure(&make);
    text_alignment(&make);
    empty_text_and_clipped_text(&make);
    images(&make);
    scaled_images(&make);
    optional_alpha(&make);
    optional_antialiasing(&make);
    gradients(&make);
    backdrop_blur(&make);
    shaders(&make);
    shadows(&make);
    shapes(&make);
    shape_borders(&make);
    painted_borders(&make);
    image_tiles(&make);
    filter_layers(&make);
    compose_layers(&make);
    shapes_far_out(&make);
    elevation(&make);
    transforms(&make);
    glows(&make);
    inner_shadows(&make);
    layers(&make);
    blend_layers(&make);
    smooth_images(&make);
    accented_text(&make);
}

fn rect_fills_inside_only<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.fill_rect(Rect::new(10, 10, 20, 10), 0, RED)
        .expect("fill_rect");
    for (x, y) in [(10, 10), (29, 19), (20, 15)] {
        is(&r, x, y, RED, "rect inside");
    }
    for (x, y) in [(9, 10), (30, 10), (10, 9), (10, 20), (0, 0)] {
        is(&r, x, y, BLACK, "rect outside");
    }
    r.fill_rect(Rect::new(40, 40, 0, 10), 0, RED)
        .expect("empty rect");
    is(&r, 40, 45, BLACK, "an empty rect draws nothing");
}

fn rounded_corners_are_cut<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.fill_rect(Rect::new(8, 8, 40, 40), 12, RED)
        .expect("rounded");
    is(&r, 8, 8, BLACK, "rounded corner");
    is(&r, 47, 47, BLACK, "rounded corner");
    is(&r, 28, 28, RED, "rounded center");
    is(&r, 28, 8, RED, "rounded top edge");
    is(&r, 8, 28, RED, "rounded left edge");
    // A radius bigger than the rectangle is clamped, not an error.
    r.fill_rect(Rect::new(0, 50, 10, 10), 1000, GREEN)
        .expect("clamped radius");
    is(&r, 5, 55, GREEN, "clamped radius center");
}

/// Whether the backend clips to a path (see [`Renderer::clip_path`]).
fn clips_to_paths<R: Renderer>(r: &mut R) -> bool {
    let square = [
        PathCmd::MoveTo(Point::new(0, 0)),
        PathCmd::LineTo(Point::new(4, 0)),
        PathCmd::LineTo(Point::new(4, 4)),
        PathCmd::Close,
    ];
    r.save().expect("save");
    let yes = r.clip_path(&square).expect("clip path");
    r.restore().expect("restore");
    yes
}

fn corner_styles<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::corners::{CornerSet, CornerStyle};
    let b = Rect::new(8, 8, 40, 40);
    // Cut corners, top right and bottom left only.
    let mut r = fresh(make);
    CornerStyle::CYBER.of(12).fill(&mut r, b, RED).expect("cut");
    is(&r, 8, 8, RED, "the square corner stays");
    is(&r, 47, 47, RED, "the square corner stays");
    is(&r, 47, 8, BLACK, "top right is cut");
    is(&r, 8, 47, BLACK, "bottom left is cut");
    is(&r, 42, 12, BLACK, "inside the cut");
    is(&r, 38, 14, RED, "past the cut");
    is(&r, 28, 28, RED, "the middle");
    // A scoop bites a quarter disc out of every corner.
    let mut r = fresh(make);
    CornerStyle::TICKET
        .of(10)
        .fill(&mut r, b, RED)
        .expect("scoop");
    is(&r, 8, 8, BLACK, "scooped");
    is(&r, 10, 10, BLACK, "inside the scoop");
    is(&r, 47, 47, BLACK, "scooped");
    is(&r, 19, 19, RED, "past the scoop");
    is(&r, 28, 8, RED, "the edge between");
    // A border follows the cut and leaves the middle alone.
    let mut r = fresh(make);
    CornerStyle::CYBER
        .of(12)
        .stroke(&mut r, b, 2, GREEN)
        .expect("border");
    is(&r, 28, 8, GREEN, "top edge");
    is(&r, 8, 8, GREEN, "square corner border");
    is(&r, 47, 8, BLACK, "the cut is empty");
    is(&r, 28, 28, BLACK, "the middle is empty");
    is(&r, 41, 14, GREEN, "the border runs along the cut");
    // The inside of a border has the shape of the box a border smaller: a round corner (12,12), a cut (17,17) are inside it.
    let mut r = fresh(make);
    CornerStyle {
        set: CornerSet::TOP,
        ..CornerStyle::ROUND
    }
    .of(24)
    .stroke(&mut r, Rect::new(4, 4, 56, 56), 6, GREEN)
    .expect("round border");
    is(&r, 16, 16, BLACK, "round border: inside");
    let mut r = fresh(make);
    CornerStyle::CUT
        .of(12)
        .stroke(&mut r, b, 4, GREEN)
        .expect("cut border");
    is(&r, 17, 17, BLACK, "cut border: inside");
    let mut r = fresh(make);
    CornerStyle::TICKET
        .of(10)
        .stroke(&mut r, b, 2, GREEN)
        .expect("scoop border");
    is(&r, 17, 17, GREEN, "scoop border: the inside bites deeper");
    // A cut is limited to half the shorter side.
    let mut r = fresh(make);
    CornerStyle::CYBER
        .of(100)
        .fill(&mut r, Rect::new(8, 8, 48, 10), RED)
        .expect("long");
    is(
        &r,
        50,
        9,
        RED,
        "a long box cuts no further than half its height",
    );
    is(&r, 30, 13, RED, "long: the middle");
    // One rounded corner only.
    let mut r = fresh(make);
    let one = CornerStyle {
        set: CornerSet::TOP_LEFT,
        ..CornerStyle::ROUND
    };
    one.of(14).fill(&mut r, b, RED).expect("one corner");
    is(&r, 8, 8, BLACK, "rounded");
    is(&r, 13, 13, RED, "a round corner is rounder than a cut one");
    is(&r, 47, 8, RED, "square");
    is(&r, 47, 47, RED, "square");
    // A scooped border follows the bite.
    let mut r = fresh(make);
    CornerStyle::TICKET
        .of(10)
        .stroke(&mut r, b, 2, GREEN)
        .expect("scoop border");
    is(&r, 28, 8, GREEN, "scoop: top edge");
    is(&r, 28, 28, BLACK, "scoop: the middle is empty");
    is(&r, 8, 8, BLACK, "scoop: the bite is empty");
    is(&r, 16, 16, GREEN, "scoop: the border runs round the bite");
    // What takes no path gets the radius of a plain box, and none inside a clip of the shape.
    let mut r = fresh(make);
    let radius = CornerStyle::ROUND
        .of(8)
        .within(&mut r, b, |_, radius| Ok(radius));
    assert_eq!(radius.ok(), Some(8), "a plain box keeps its radius");
    let radius = CornerStyle::CYBER
        .of(8)
        .within(&mut r, b, |_, radius| Ok(radius));
    assert_eq!(
        radius.ok(),
        Some(0),
        "a shaped one is square inside its clip"
    );
    let mut r = fresh(make);
    CornerStyle::CYBER
        .of(12)
        .within(&mut r, b, |r, radius| r.fill_rect(b, radius, RED))
        .expect("within");
    is(&r, 8, 8, RED, "within: square");
    // The cut needs a backend that clips to a path; the others clip to the box.
    if clips_to_paths(&mut r) {
        is(&r, 47, 8, BLACK, "within: cut");
    }
    // A clip to a plain round box.
    let mut r = fresh(make);
    r.save().expect("save");
    CornerStyle::ROUND.of(12).clip(&mut r, b).expect("clip");
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 8, 8, BLACK, "round clip: the corner is out");
    is(&r, 28, 28, RED, "round clip: inside");
    // A clip to the shape.
    let mut r = fresh(make);
    r.save().expect("save");
    CornerStyle::CYBER.of(12).clip(&mut r, b).expect("clip");
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 28, 28, RED, "clip: inside");
    is(&r, 52, 28, BLACK, "clip: outside");
    if clips_to_paths(&mut r) {
        is(&r, 47, 8, BLACK, "clip: the cut");
    }
}

fn circle_covers_its_disc<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.fill_circle(Point::new(32, 32), 10, RED).expect("circle");
    for (x, y) in [(32, 32), (32, 24), (24, 32), (40, 32), (32, 40)] {
        is(&r, x, y, RED, "circle inside");
    }
    for (x, y) in [(32, 46), (46, 32), (22, 22), (42, 42), (32, 17)] {
        is(&r, x, y, BLACK, "circle outside");
    }
}

fn stroked_rect_lies_inside<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.stroke_rect(Rect::new(10, 10, 30, 20), 0, 3, RED)
        .expect("stroke_rect");
    for (x, y) in [(10, 10), (11, 20), (25, 10), (25, 28), (38, 20)] {
        is(&r, x, y, RED, "stroke");
    }
    is(&r, 25, 20, BLACK, "inside the stroke");
    is(&r, 9, 20, BLACK, "outside the rect");
    is(&r, 25, 31, BLACK, "outside the rect");
    is(&r, 25, 13, BLACK, "just inside the 3 px stroke");
}

fn filled_path<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    let t = triangle(Point::new(10, 50), Point::new(50, 50), Point::new(30, 10));
    r.fill_path(&t, RED).expect("fill_path");
    is(&r, 30, 37, RED, "triangle center");
    is(&r, 30, 15, RED, "triangle apex");
    for (x, y) in [(12, 12), (48, 12), (30, 54), (5, 40), (56, 40)] {
        is(&r, x, y, BLACK, "outside the triangle");
    }
    // An open path is closed, and two sub-paths fill both shapes.
    let mut r = fresh(make);
    let two = [
        PathCmd::MoveTo(Point::new(2, 2)),
        PathCmd::LineTo(Point::new(20, 2)),
        PathCmd::LineTo(Point::new(20, 20)),
        PathCmd::LineTo(Point::new(2, 20)),
        PathCmd::MoveTo(Point::new(30, 30)),
        PathCmd::LineTo(Point::new(50, 30)),
        PathCmd::LineTo(Point::new(50, 50)),
        PathCmd::LineTo(Point::new(30, 50)),
        PathCmd::Close,
    ];
    r.fill_path(&two, GREEN).expect("two sub-paths");
    is(&r, 10, 10, GREEN, "first square");
    is(&r, 40, 40, GREEN, "second square");
    is(&r, 25, 25, BLACK, "between the squares");
    // A quadratic and a cubic curve stay inside their control hull.
    let mut r = fresh(make);
    let curve = [
        PathCmd::MoveTo(Point::new(10, 50)),
        PathCmd::QuadTo(Point::new(30, 0), Point::new(50, 50)),
        PathCmd::CubicTo(Point::new(40, 60), Point::new(20, 60), Point::new(10, 50)),
        PathCmd::Close,
    ];
    r.fill_path(&curve, BLUE).expect("curves");
    is(&r, 30, 45, BLUE, "inside the curves");
    is(&r, 30, 5, BLACK, "above the arch");
    is(&r, 5, 30, BLACK, "left of the shape");
}

fn stroked_path<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    let line = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(50, 10)),
    ];
    r.stroke_path(&line, 3, RED).expect("stroke_path");
    is(&r, 30, 10, RED, "line");
    is(&r, 30, 20, BLACK, "away from the line");
    is(&r, 30, 5, BLACK, "away from the line");
    let mut r = fresh(make);
    let vertical = [
        PathCmd::MoveTo(Point::new(20, 10)),
        PathCmd::LineTo(Point::new(20, 50)),
    ];
    r.stroke_path(&vertical, 5, BLUE).expect("vertical");
    is(&r, 20, 30, BLUE, "vertical line");
    is(&r, 30, 30, BLACK, "away from the vertical line");
}

fn dashed_path<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let line = [
        PathCmd::MoveTo(Point::new(4, 10)),
        PathCmd::LineTo(Point::new(60, 10)),
    ];
    // Dashes of 8 and gaps of 6 along the centre, width 2: the round ends add one pixel each side.
    let mut r = fresh(make);
    r.stroke_path_dashed(&line, 2, Dash::new(8, 6), RED)
        .expect("dashed");
    for x in [8, 22, 36, 50] {
        is(&r, x, 10, RED, "in a dash");
    }
    for x in [15, 29, 43, 57] {
        is(&r, x, 10, BLACK, "in a gap");
    }
    is(&r, 8, 14, BLACK, "away from the dashes");
    // Starting inside the pattern: 8 in is the start of the first gap.
    let mut r = fresh(make);
    r.stroke_path_dashed(&line, 2, Dash::new(8, 6).from(8), RED)
        .expect("phase");
    is(&r, 6, 10, BLACK, "the gap the phase starts in");
    is(&r, 14, 10, RED, "the dash after it");
    // A pattern with no gap is a plain stroke, one with no dash draws nothing.
    let mut r = fresh(make);
    r.stroke_path_dashed(&line, 2, Dash::new(8, 0), RED)
        .expect("solid");
    is(&r, 15, 10, RED, "no gap");
    let mut r = fresh(make);
    r.stroke_path_dashed(&line, 2, Dash::new(0, 6), RED)
        .expect("nothing");
    is(&r, 8, 10, BLACK, "no dash");
    // The pattern goes round corners and starts again with each sub-path.
    let mut r = fresh(make);
    let two = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(10, 50)),
        PathCmd::MoveTo(Point::new(30, 10)),
        PathCmd::LineTo(Point::new(30, 50)),
    ];
    r.stroke_path_dashed(&two, 2, Dash::new(8, 6), BLUE)
        .expect("sub-paths");
    for x in [10, 30] {
        is(&r, x, 14, BLUE, "first dash of each sub-path");
        is(&r, x, 21, BLACK, "first gap of each sub-path");
    }
    let mut r = fresh(make);
    let bend = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(30, 10)),
        PathCmd::LineTo(Point::new(30, 40)),
    ];
    r.stroke_path_dashed(&bend, 2, Dash::new(8, 6), GREEN)
        .expect("corner");
    // 20 along the first side is a dash (14..22) cut at 20 and going on for two down the second.
    is(&r, 29, 10, GREEN, "the dash round the corner");
    is(&r, 30, 11, GREEN, "the dash round the corner");
}

/// A mask layer shows the group where the mask is 255, hides it where it is 0, and in between shows part of it; a backend that
/// cannot says so and draws the group in full.
fn mask_layer<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let area = Rect::new(10, 10, 20, 20);
    // Left half shown, right half hidden, a soft column between.
    let mut mask = [0u8; 400];
    for y in 0..20 {
        for x in 0..20 {
            mask[y * 20 + x] = if x < 8 {
                255
            } else if x == 9 {
                128
            } else {
                0
            };
        }
    }
    // A mask that is not the size of the area, or an empty one, is refused, and the group is drawn in full.
    for wrong in [&mask[..10], &mask[..0], &[0u8; 401][..]] {
        let mut r = fresh(make);
        assert!(
            !r.push_mask_layer(area, wrong).expect("mask layer"),
            "wrong size"
        );
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
        r.pop_layer().expect("pop");
        is(&r, 28, 20, RED, "a refused mask: drawn in full");
    }
    let mut r = fresh(make);
    let masked = r.push_mask_layer(area, &mask).expect("mask layer");
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
    r.pop_layer().expect("pop");
    if !masked {
        is(&r, 12, 20, RED, "no mask: the group is drawn");
        is(&r, 28, 20, RED, "no mask: all of it");
        // A mask that is not the size of the area is refused the same way.
        let mut r = fresh(make);
        assert!(!r.push_mask_layer(area, &mask[..10]).expect("mask layer"));
        r.pop_layer().expect("pop");
        return;
    }
    is(&r, 12, 20, RED, "inside the mask");
    is(&r, 17, 20, RED, "inside the mask, its last shown column");
    is(&r, 22, 20, BLACK, "hidden by the mask");
    is(&r, 28, 20, BLACK, "hidden by the mask, at the far side");
    is(&r, 5, 20, BLACK, "outside the area nothing is shown");
    is(&r, 12, 5, BLACK, "above the area nothing is shown");
    let soft = r.pixel(19, 20).expect("pixel");
    assert!(soft.r > 90 && soft.r < 170, "half shown: {soft:?}");
    // It is placed in the translated space.
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(10, 0).expect("translate");
    assert!(r.push_mask_layer(area, &mask).expect("mask layer"));
    r.fill_rect(Rect::new(-20, 0, 80, 64), 0, GREEN)
        .expect("fill");
    r.pop_layer().expect("pop");
    r.restore().expect("restore");
    is(&r, 22, 20, GREEN, "the moved mask's shown part");
    is(&r, 12, 20, BLACK, "where the mask was before it moved");
    is(&r, 33, 20, BLACK, "and its hidden part");
    // A mask that reaches past the surface on every side, moved down: only what is on the surface is shown, and nothing panics.
    let big = Rect::new(-10, -10, 100, 100);
    let all = [255u8; 10_000];
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(0, 5).expect("translate");
    assert!(r.push_mask_layer(big, &all).expect("mask layer"));
    r.fill_rect(Rect::new(0, 0, 64, 4), 0, RED).expect("fill");
    r.fill_rect(Rect::new(0, 4, 64, 4), 0, GREEN).expect("fill");
    r.pop_layer().expect("pop");
    r.restore().expect("restore");
    is(&r, 30, 6, RED, "shown, moved down");
    is(&r, 63, 10, GREEN, "and at the right edge");
    is(&r, 0, 14, BLACK, "below what was drawn");
    // It moves down with the translation.
    let strip = [255u8; 640];
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(0, 20).expect("translate");
    assert!(
        r.push_mask_layer(Rect::new(0, 0, 64, 10), &strip)
            .expect("mask layer")
    );
    r.fill_rect(Rect::new(0, -20, 64, 64), 0, RED)
        .expect("fill");
    r.pop_layer().expect("pop");
    r.restore().expect("restore");
    is(&r, 10, 25, RED, "the strip, moved down");
    is(&r, 10, 5, BLACK, "where it would be unmoved");
    // What the mask hides leaves what was under it.
    let mut r = fresh(make);
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, BLUE).expect("fill");
    assert!(r.push_mask_layer(area, &mask).expect("mask layer"));
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
    r.pop_layer().expect("pop");
    is(&r, 12, 20, RED, "shown over the picture");
    is(&r, 28, 20, BLUE, "hidden: the picture is as it was");
    is(
        &r,
        22,
        20,
        BLUE,
        "hidden: the picture is as it was, next to it",
    );
}

/// A blur layer spreads what it holds, so the edge of a bar is soft and the middle is as it was; a backend that cannot says so and
/// draws it sharp.
fn blur_layer<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    let blurred = r
        .push_blur_layer(Rect::new(0, 0, 64, 64), 4)
        .expect("blur layer");
    r.fill_rect(Rect::new(20, 0, 24, 64), 0, WHITE)
        .expect("fill");
    r.pop_layer().expect("pop");
    if !blurred {
        is(&r, 19, 30, BLACK, "sharp: just outside the bar");
        is(&r, 20, 30, WHITE, "sharp: the bar's first column");
        return;
    }
    is(&r, 32, 30, WHITE, "the middle of the bar is as it was");
    let edge = r.pixel(20, 30).expect("pixel");
    assert!(edge.r > 40 && edge.r < 220, "the edge is soft: {edge:?}");
    let outside = r.pixel(14, 30).expect("pixel");
    assert!(outside.r > 0, "it spread outside the bar: {outside:?}");
    is(&r, 2, 30, BLACK, "and not far");
    // A blur of nothing, and one at no strength, leave what is drawn alone.
    let mut r = fresh(make);
    assert!(
        !r.push_blur_layer(Rect::new(0, 0, 64, 64), 0)
            .expect("blur layer")
    );
    r.fill_rect(Rect::new(20, 0, 24, 64), 0, WHITE)
        .expect("fill");
    r.pop_layer().expect("pop");
    is(&r, 19, 30, BLACK, "no blur: sharp");
}

/// A backend that clips to a path draws inside it and nowhere else, the clip ends with `restore`, it follows `translate`, and a
/// backend that cannot says so and leaves the drawing as it was.
fn path_clip<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let all = Rect::new(0, 0, 64, 64);
    let tri = triangle(Point::new(10, 10), Point::new(50, 10), Point::new(10, 50));
    // A rectangle is a clip every backend has.
    let rect_path = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(40, 10)),
        PathCmd::LineTo(Point::new(40, 30)),
        PathCmd::LineTo(Point::new(10, 30)),
        PathCmd::Close,
    ];
    let mut r = fresh(make);
    r.save().expect("save");
    assert!(
        r.clip_path(&rect_path).expect("clip path"),
        "a rectangle path"
    );
    r.fill_rect(all, 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 20, 20, RED, "inside the rectangle path");
    is(&r, 45, 20, BLACK, "right of it");
    is(&r, 20, 35, BLACK, "below it");
    let mut r = fresh(make);
    r.save().expect("save");
    if !r.clip_path(&tri).expect("clip path") {
        // Nothing was clipped: the fill covers everything.
        r.fill_rect(all, 0, RED).expect("fill");
        r.restore().expect("restore");
        is(
            &r,
            45,
            45,
            RED,
            "a backend that cannot clip to a path leaves it",
        );
        return;
    }
    r.fill_rect(all, 0, RED).expect("fill");
    r.restore().expect("restore");
    for (x, y) in [(15, 15), (12, 30), (30, 12), (20, 20)] {
        is(&r, x, y, RED, "inside the path clip");
    }
    for (x, y) in [(45, 45), (40, 40), (5, 5), (55, 12), (12, 55), (35, 35)] {
        is(&r, x, y, BLACK, "outside the path clip");
    }
    // The clip ended with the restore.
    r.fill_rect(Rect::new(40, 40, 10, 10), 0, GREEN)
        .expect("fill");
    is(&r, 45, 45, GREEN, "after the restore");
    // It is in the translated space, and nests with another clip.
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(4, 0).expect("translate");
    assert!(r.clip_path(&tri).expect("clip path"));
    r.clip(Rect::new(0, 0, 30, 64)).expect("clip");
    r.fill_rect(all, 0, BLUE).expect("fill");
    r.restore().expect("restore");
    is(&r, 18, 15, BLUE, "the moved triangle, inside the rectangle");
    is(&r, 16, 30, BLUE, "the moved triangle's left side");
    is(&r, 12, 30, BLACK, "left of the moved triangle");
    is(&r, 40, 12, BLACK, "the rectangle cuts the triangle's tip");
}

/// Draws `paint` inside a clip of `(10, 10, 40, 30)` with corners of 10 and returns the renderer.
fn rounded<R: Renderer + Probe>(make: &impl Fn() -> R, paint: impl Fn(&mut R)) -> R {
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip_rounded(Rect::new(10, 10, 40, 30), 10)
        .expect("rounded clip");
    paint(&mut r);
    r.restore().expect("restore");
    r
}

/// Every pixel of the clip's four corners outside the curve, and the ones inside it.
fn rounded_clip<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let all = Rect::new(0, 0, 64, 64);
    let r = rounded(make, |r| r.fill_rect(all, 0, RED).expect("fill"));
    for (x, y) in [
        (30, 20),
        (30, 10),
        (30, 39),
        (10, 25),
        (49, 25),
        (13, 13),
        (46, 36),
    ] {
        is(&r, x, y, RED, "inside the rounded clip");
    }
    for (x, y) in [
        (10, 10),
        (49, 10),
        (10, 39),
        (49, 39),
        (11, 10),
        (30, 9),
        (9, 25),
        (30, 40),
        (0, 0),
    ] {
        is(&r, x, y, BLACK, "outside the rounded clip");
    }
    // Everything that draws is cut by the curve, not only fills.
    let outside = |r: &R, what: &str| {
        for (x, y) in [(10, 10), (49, 10), (10, 39), (49, 39)] {
            is(r, x, y, BLACK, what);
        }
    };
    let r = rounded(make, |r| {
        r.fill_circle(Point::new(30, 25), 40, GREEN)
            .expect("circle")
    });
    outside(&r, "a circle");
    is(&r, 30, 25, GREEN, "the circle inside");
    let r = rounded(make, |r| r.clear(BLUE).expect("clear"));
    outside(&r, "clear");
    is(&r, 30, 25, BLUE, "cleared inside");
    let r = rounded(make, |r| {
        r.fill_path(
            &triangle(Point::new(0, 0), Point::new(63, 0), Point::new(0, 63)),
            RED,
        )
        .expect("path");
        r.fill_path(
            &triangle(Point::new(63, 63), Point::new(63, 0), Point::new(0, 63)),
            RED,
        )
        .expect("path");
    });
    outside(&r, "a path");
    is(&r, 30, 25, RED, "the path inside");
    let r = rounded(make, |r| {
        r.stroke_rect(Rect::new(0, 0, 64, 64), 0, 20, WHITE)
            .expect("stroke");
        r.stroke_rect(Rect::new(9, 9, 42, 32), 0, 3, WHITE)
            .expect("stroke");
    });
    is(&r, 30, 10, WHITE, "a stroke along the straight edge");
    is(&r, 10, 10, BLACK, "a stroke at the corner");
    let px = [255u8; 64 * 64 * 4];
    let img = Image::new(64, 64, &px).expect("image");
    let r = rounded(make, |r| r.draw_image_in(&img, all).expect("image"));
    outside(&r, "an image");
    is(&r, 30, 25, WHITE, "the image inside");
    let r = rounded(make, |r| {
        r.fill_gradient(all, 0, crate::effects::Gradient::vertical(RED, RED))
            .expect("gradient");
    });
    outside(&r, "a gradient");
    is(&r, 30, 25, RED, "the gradient inside");
    let r = rounded(make, |r| {
        r.fill_gradient(all, 0, crate::effects::Gradient::horizontal(RED, RED))
            .expect("gradient");
    });
    outside(&r, "a gradient across");
    is(&r, 30, 25, RED, "the gradient across inside");
    // Clips narrow one another: a rectangle inside a rounded clip is still rounded, and the other way about.
    let r = rounded(make, |r| {
        r.clip(Rect::new(0, 0, 64, 20)).expect("clip");
        r.fill_rect(all, 0, RED).expect("fill");
    });
    is(&r, 30, 15, RED, "inside both");
    is(&r, 30, 25, BLACK, "outside the rectangle");
    is(&r, 10, 10, BLACK, "still rounded");
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip(Rect::new(0, 0, 64, 20)).expect("clip");
    r.clip_rounded(Rect::new(10, 10, 40, 30), 10)
        .expect("rounded clip");
    r.fill_rect(all, 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 30, 15, RED, "inside both");
    is(&r, 30, 25, BLACK, "outside the rectangle");
    is(&r, 10, 10, BLACK, "rounded");
    // Two rounded clips, one in the other: only what is in both stays.
    let r = rounded(make, |r| {
        r.clip_rounded(Rect::new(0, 0, 40, 30), 15).expect("second");
        r.fill_rect(all, 0, RED).expect("fill");
    });
    is(&r, 20, 20, RED, "inside both");
    is(&r, 10, 10, BLACK, "outside the first");
    is(&r, 12, 12, BLACK, "outside the first");
    is(&r, 45, 20, BLACK, "outside the second");
    is(&r, 39, 29, BLACK, "the second clip's corner");
    is(&r, 35, 20, RED, "inside both");
    // A square corner is a plain clip, and `restore` brings the old clip back.
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip_rounded(Rect::new(10, 10, 40, 30), 0)
        .expect("square");
    r.fill_rect(all, 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 10, 10, RED, "a square corner");
    r.save().expect("save");
    r.clip_rounded(Rect::new(10, 10, 40, 30), 10)
        .expect("rounded");
    r.restore().expect("restore");
    r.fill_rect(Rect::new(0, 0, 5, 5), 0, BLUE).expect("fill");
    is(&r, 0, 0, BLUE, "after the restore");
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip_rounded(Rect::new(10, 10, 40, 30), 10)
        .expect("rounded");
    r.translate(5, 5).expect("translate");
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 40, 30, RED, "the clip is where it was when it was made");
    is(&r, 50, 40, BLACK, "and does not move with the translation");
    // A radius past half the side is half the side.
    let r = rounded(make, |r| {
        r.clip_rounded(Rect::new(0, 0, 64, 64), 1000).expect("pill");
        r.fill_rect(all, 0, RED).expect("fill");
    });
    is(&r, 30, 20, RED, "inside");
    is(&r, 10, 10, BLACK, "the corner of the pill");
}

fn clip_limits_drawing<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip(Rect::new(20, 20, 10, 10)).expect("clip");
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 25, 25, RED, "inside the clip");
    is(&r, 20, 20, RED, "clip corner");
    for (x, y) in [(19, 25), (30, 25), (25, 19), (25, 30), (0, 0), (63, 63)] {
        is(&r, x, y, BLACK, "outside the clip");
    }
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip(Rect::new(-50, -50, 40, 40))
        .expect("off-screen clip");
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 5, 5, BLACK, "a clip off the surface hides everything");
}

fn clip_limits_clear<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip(Rect::new(10, 10, 10, 10)).expect("clip");
    r.clear(BLUE).expect("clear");
    r.restore().expect("restore");
    is(&r, 15, 15, BLUE, "cleared inside the clip");
    is(&r, 5, 5, BLACK, "clear stops at the clip");
    is(&r, 20, 20, BLACK, "clear stops at the clip");
}

fn translate_moves_the_origin<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(10, 5).expect("translate");
    r.fill_rect(Rect::new(0, 0, 5, 5), 0, RED).expect("fill");
    r.restore().expect("restore");
    for (x, y) in [(10, 5), (14, 9)] {
        is(&r, x, y, RED, "translated");
    }
    for (x, y) in [(9, 5), (0, 0), (15, 9), (10, 10)] {
        is(&r, x, y, BLACK, "not translated");
    }
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(10, 10).expect("translate");
    r.translate(5, -3).expect("translate again");
    r.fill_rect(Rect::new(0, 0, 2, 2), 0, GREEN).expect("fill");
    r.restore().expect("restore");
    is(&r, 15, 7, GREEN, "translations add up");
    is(&r, 10, 10, BLACK, "translations add up");
}

fn save_and_restore<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(20, 20).expect("translate");
    r.clip(Rect::new(0, 0, 5, 5)).expect("clip");
    r.restore().expect("restore");
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED).expect("fill");
    is(&r, 0, 0, RED, "translation undone");
    is(&r, 40, 40, RED, "clip undone");
    assert!(r.restore().is_err(), "restore without save must fail");
}

fn clips_nest_and_translate_first<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip(Rect::new(10, 10, 30, 30)).expect("outer clip");
    r.save().expect("save");
    r.clip(Rect::new(20, 20, 30, 30)).expect("inner clip");
    r.fill_rect(Rect::new(0, 0, 64, 64), 0, RED)
        .expect("fill inner");
    r.restore().expect("restore inner");
    r.fill_rect(Rect::new(0, 0, 10, 10), 0, BLUE)
        .expect("fill outer");
    r.fill_rect(Rect::new(12, 12, 4, 4), 0, BLUE)
        .expect("fill outer");
    r.restore().expect("restore outer");
    is(&r, 25, 25, RED, "nested clips overlap");
    is(&r, 45, 45, BLACK, "outside both");
    is(&r, 15, 15, BLUE, "the outer clip is back after restore");
    is(&r, 5, 5, BLACK, "outer clip still applies");

    // A clip is given in the translated space.
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(10, 10).expect("translate");
    r.clip(Rect::new(0, 0, 5, 5)).expect("clip");
    r.fill_rect(Rect::new(-100, -100, 500, 500), 0, RED)
        .expect("fill");
    r.restore().expect("restore");
    is(&r, 12, 12, RED, "clip after translate");
    is(&r, 9, 9, BLACK, "clip after translate");
    is(&r, 16, 16, BLACK, "clip after translate");
}

fn state_stack_depth<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    for i in 0..MIN_STATE_DEPTH {
        r.save()
            .unwrap_or_else(|e| panic!("save {i} of {MIN_STATE_DEPTH} failed: {e:?}"));
    }
    let mut extra = 0;
    while r.save().is_ok() {
        extra += 1;
        assert!(extra < 10_000, "the stack never reports being full");
    }
    for _ in 0..MIN_STATE_DEPTH + extra {
        r.restore().expect("restore every save");
    }
    assert!(r.restore().is_err(), "the stack is empty again");
}

fn lit_in<R: Probe>(r: &R, area: Rect) -> usize {
    let mut n = 0;
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            if r.pixel(x, y)
                .is_some_and(|c| c.r > 100 || c.g > 100 || c.b > 100)
            {
                n += 1;
            }
        }
    }
    n
}

fn text_is_drawn_inside_its_measure<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    let style = TextStyle::new(20, WHITE);
    let size = r.measure_text("Hi", &style);
    assert!(size.w > 0 && size.h > 0, "measure_text gave {size:?}");
    assert!(
        r.measure_text("Hello", &style).w > size.w,
        "longer text is wider"
    );
    assert!(
        r.measure_text("Hi", &TextStyle::new(10, WHITE)).h <= size.h,
        "a smaller size is not taller"
    );
    r.draw_text("Hi", Point::new(10, 10), &style)
        .expect("draw_text");
    let area = Rect::new(10, 10, size.w, size.h);
    assert!(
        lit_in(&r, area) >= 5,
        "the text lights some pixels inside its box"
    );
    assert_eq!(
        lit_in(&r, Rect::new(0, 0, 64, 9)),
        0,
        "nothing above the text"
    );
    assert_eq!(
        lit_in(&r, Rect::new(0, 0, 9, 64)),
        0,
        "nothing left of the text"
    );
    let to_the_right = Rect::new(
        area.right() + 1,
        0,
        64u32.saturating_sub(area.right() as u32 + 1),
        64,
    );
    assert_eq!(lit_in(&r, to_the_right), 0, "nothing right of the text box");
}

fn text_alignment<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let style = TextStyle::new(20, WHITE);
    let width = fresh(make).measure_text("Hi", &style).w as i32;
    let mut r = fresh(make);
    r.draw_text("Hi", Point::new(40, 10), &style.aligned(Align::Center))
        .expect("center");
    assert!(
        lit_in(&r, Rect::new(0, 0, 40, 64)) > 0,
        "centered text has pixels left of the anchor"
    );
    assert!(
        lit_in(&r, Rect::new(40, 0, 24, 64)) > 0,
        "centered text has pixels right of the anchor"
    );
    let mut r = fresh(make);
    r.draw_text("Hi", Point::new(60, 10), &style.aligned(Align::Right))
        .expect("right");
    assert_eq!(
        lit_in(&r, Rect::new(61, 0, 3, 64)),
        0,
        "right-aligned text ends at the anchor"
    );
    assert!(
        lit_in(&r, Rect::new(60 - width, 10, width as u32, 20)) > 0,
        "right-aligned text is left of the anchor"
    );
}

fn empty_text_and_clipped_text<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    let style = TextStyle::new(20, WHITE);
    assert_eq!(r.measure_text("", &style).w, 0, "empty text has no width");
    r.draw_text("", Point::new(5, 5), &style)
        .expect("empty text");
    assert_eq!(
        lit_in(&r, Rect::new(0, 0, 64, 64)),
        0,
        "empty text draws nothing"
    );
    r.save().expect("save");
    r.clip(Rect::new(0, 0, 12, 64)).expect("clip");
    r.draw_text("Hello", Point::new(5, 10), &style)
        .expect("clipped text");
    r.restore().expect("restore");
    assert!(
        lit_in(&r, Rect::new(0, 0, 12, 64)) > 0,
        "the visible part is drawn"
    );
    assert_eq!(
        lit_in(&r, Rect::new(12, 0, 52, 64)),
        0,
        "the clip hides the rest"
    );
}

fn images<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    #[rustfmt::skip]
    let data = [
        255, 0, 0, 255,   0, 255, 0, 255,
        0, 0, 255, 255,   255, 255, 255, 0,
    ];
    let img = Image::new(2, 2, &data).expect("image");
    r.draw_image(&img, Point::new(10, 10)).expect("draw_image");
    is(&r, 10, 10, RED, "image pixel");
    is(&r, 11, 10, GREEN, "image pixel");
    is(&r, 10, 11, BLUE, "image pixel");
    is(
        &r,
        11,
        11,
        BLACK,
        "a transparent pixel leaves the target alone",
    );
    is(&r, 12, 10, BLACK, "outside the image");
    is(&r, 9, 10, BLACK, "outside the image");
    r.save().expect("save");
    r.translate(30, 30).expect("translate");
    r.draw_image(&img, Point::new(1, 1))
        .expect("translated image");
    r.restore().expect("restore");
    is(&r, 31, 31, RED, "images follow the translation");
    let empty = Image::new(0, 0, &[]).expect("empty image");
    r.draw_image(&empty, Point::new(0, 0))
        .expect("an empty image is fine");
    r.draw_image(&img, Point::new(-1, 0))
        .expect("partly off the surface is fine");
    r.draw_image(&img, Point::new(1000, 1000))
        .expect("fully off the surface is fine");
    is(&r, 0, 0, GREEN, "the visible part of a partly hidden image");
    is(&r, 0, 1, BLACK, "its transparent pixel");
}

fn scaled_images<R: Renderer + Probe>(make: &impl Fn() -> R) {
    #[rustfmt::skip]
    let data = [
        255, 0, 0, 255,   0, 255, 0, 255,
        0, 0, 255, 255,   255, 255, 255, 0,
    ];
    let img = Image::new(2, 2, &data).expect("image");
    // Three times as big: each pixel is a square of nine, and the transparent one leaves what is there.
    let mut r = fresh(make);
    r.draw_image_in(&img, Rect::new(10, 20, 6, 6))
        .expect("draw_image_in");
    for (x, y, want, what) in [
        (10, 20, RED, "the first pixel begins at the corner"),
        (12, 22, RED, "and is three across and down"),
        (13, 20, GREEN, "then the next"),
        (15, 22, GREEN, "to the edge"),
        (10, 23, BLUE, "the row under it"),
        (12, 25, BLUE, "to the corner"),
        (14, 24, BLACK, "a transparent pixel leaves the target alone"),
        (16, 21, BLACK, "outside, right"),
        (9, 21, BLACK, "outside, left"),
        (11, 19, BLACK, "outside, above"),
        (11, 26, BLACK, "outside, under"),
    ] {
        is(&r, x, y, want, what);
    }
    // Not the same on both sides: wide, and one row high, which shows the row under its middle (the second).
    let mut r = fresh(make);
    r.draw_image_in(&img, Rect::new(4, 4, 8, 1)).expect("wide");
    is(&r, 4, 4, BLUE, "the left half");
    is(&r, 7, 4, BLUE, "the left half");
    is(&r, 8, 4, BLACK, "the right half is the transparent pixel");
    is(&r, 6, 5, BLACK, "one row only");
    is(&r, 6, 3, BLACK, "one row only");
    // And tall: two columns, each pixel four rows.
    let mut r = fresh(make);
    r.draw_image_in(&img, Rect::new(4, 4, 2, 8)).expect("tall");
    is(&r, 4, 7, RED, "the top half");
    is(&r, 5, 4, GREEN, "the top half");
    is(&r, 4, 8, BLUE, "the bottom half");
    is(&r, 4, 11, BLUE, "the bottom half");
    is(&r, 6, 6, BLACK, "two columns only");
    // Smaller: a picture of one colour is that colour, whichever pixels are shown.
    let blue: [u8; 64] = core::array::from_fn(|i| [0, 0, 255, 255][i % 4]);
    let four = Image::new(4, 4, &blue).expect("image");
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(20, 0).expect("translate");
    r.clip(Rect::new(0, 0, 2, 9)).expect("clip");
    r.draw_image_in(&four, Rect::new(1, 1, 2, 2))
        .expect("small");
    r.restore().expect("restore");
    is(&r, 21, 1, BLUE, "made smaller, moved");
    is(&r, 21, 2, BLUE, "made smaller, moved");
    is(&r, 22, 1, BLACK, "and cut by the clip");
    is(&r, 21, 3, BLACK, "two rows only");
    // At its own size it is `draw_image`; with nothing to fill, or nothing to show, nothing is drawn.
    let mut r = fresh(make);
    r.draw_image_in(&img, Rect::new(10, 10, 2, 2)).expect("own");
    is(&r, 10, 10, RED, "its own size");
    is(&r, 11, 10, GREEN, "its own size");
    is(&r, 12, 10, BLACK, "its own size");
    r.draw_image_in(&img, Rect::new(30, 30, 0, 5))
        .expect("empty");
    r.draw_image_in(&img, Rect::new(30, 30, 5, 0))
        .expect("empty");
    let empty = Image::new(0, 0, &[]).expect("empty image");
    r.draw_image_in(&empty, Rect::new(30, 30, 5, 5))
        .expect("no image");
    r.draw_image_in(&img, Rect::new(-3, 14, 6, 6))
        .expect("partly off the surface, left");
    r.draw_image_in(&img, Rect::new(14, -3, 6, 6))
        .expect("partly off the surface, above");
    r.draw_image_in(&img, Rect::new(5000, 5000, 6, 6))
        .expect("off the surface");
    is(&r, 31, 31, BLACK, "nothing drawn");
    is(&r, 2, 16, GREEN, "the part that is on the surface");
    is(&r, 2, 17, BLACK, "the part that is on the surface");
    is(&r, 3, 15, BLACK, "the part that is on the surface");
    is(&r, 16, 2, BLUE, "the part that is on the surface");
    is(&r, 17, 2, BLACK, "the part that is on the surface");
}

fn optional_alpha<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    let caps: Capabilities = r.capabilities();
    r.fill_rect(Rect::new(0, 0, 20, 20), 0, RED).expect("base");
    r.fill_rect(Rect::new(0, 0, 20, 20), 0, Color::rgba(255, 255, 255, 128))
        .expect("overlay");
    r.fill_rect(Rect::new(30, 0, 10, 10), 0, Color::TRANSPARENT)
        .expect("transparent");
    is(&r, 35, 5, BLACK, "a fully transparent fill draws nothing");
    if caps.alpha {
        let c = r.pixel(10, 10).expect("pixel");
        assert!(
            c.r >= 245 && (100..=160).contains(&c.g) && (100..=160).contains(&c.b),
            "50% white over red is pink, is {c:?}"
        );
    }
}

fn optional_antialiasing<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    if !r.capabilities().antialiasing {
        return;
    }
    r.fill_circle(Point::new(32, 32), 14, RED).expect("circle");
    let mut between = 0;
    for y in 16..48 {
        for x in 16..48 {
            let c = r.pixel(x, y).expect("pixel");
            if c.r > 30 && c.r < 225 && c.g < 30 && c.b < 30 {
                between += 1;
            }
        }
    }
    assert!(
        between >= 8,
        "an anti-aliased circle has soft edge pixels, found {between}"
    );
}

/// Within `tol` of `want` on every colour channel.
fn within(c: Color, want: Color, tol: u8) -> bool {
    c.r.abs_diff(want.r) <= tol && c.g.abs_diff(want.g) <= tol && c.b.abs_diff(want.b) <= tol
}

/// A shader gives every pixel of the box its colour, counted from the box's own corner, wherever the box is; it sees the box's
/// size, the time and the numbers it was given; the corners, the clip and what is outside the box are the renderer's.
fn shaders<R: Renderer + Probe>(make: &impl Fn() -> R) {
    // The colour is the place in the box: red the column, green the row (steps of 8, so a 565 display tells them apart).
    let place = |x: u32, y: u32, _: &ShaderCx| {
        Color::rgb((x * 8).min(255) as u8, (y * 8).min(255) as u8, 0)
    };
    let mut r = fresh(make);
    r.draw_shader(Rect::new(10, 20, 20, 12), 0, &place, Uniforms::default())
        .expect("shader");
    is(
        &r,
        10,
        20,
        Color::rgb(0, 0, 0),
        "the corner of the box is 0, 0",
    );
    is(&r, 13, 20, Color::rgb(24, 0, 0), "three columns in");
    is(&r, 10, 24, Color::rgb(0, 32, 0), "four rows down");
    is(
        &r,
        29,
        31,
        Color::rgb(152, 88, 0),
        "the last pixel is 19, 11",
    );
    is(&r, 9, 25, BLACK, "left of the box");
    is(&r, 30, 25, BLACK, "right of the box");
    is(&r, 15, 19, BLACK, "above the box");
    is(&r, 15, 32, BLACK, "below the box");
    // A translation moves the box, not what the shader sees.
    let mut r = fresh(make);
    r.save().expect("save");
    r.translate(7, 5).expect("translate");
    r.draw_shader(Rect::new(10, 20, 20, 12), 0, &place, Uniforms::default())
        .expect("shader");
    r.restore().expect("restore");
    is(
        &r,
        20,
        27,
        Color::rgb(24, 16, 0),
        "(3, 2) of the box at 17, 25",
    );
    is(
        &r,
        10,
        20,
        BLACK,
        "not where it would be without the translation",
    );
    // The size, the time and the numbers get there.
    let info = |x: u32, y: u32, f: &ShaderCx| {
        if x == 0 && y == 0 {
            Color::rgb(f.w as u8, f.h as u8, 0)
        } else if x == 1 && y == 0 {
            Color::rgb(f.time_ms as u8, f.params[1] as u8, f.params[3] as u8)
        } else {
            Color::BLACK
        }
    };
    let mut r = fresh(make);
    let u = Uniforms::at(200).param(1, 90).param(3, 40).param(9, 255);
    r.draw_shader(Rect::new(8, 8, 24, 16), 0, &info, u)
        .expect("shader");
    is(&r, 8, 8, Color::rgb(24, 16, 0), "width and height");
    is(
        &r,
        9,
        8,
        Color::rgb(200, 90, 40),
        "time and parameters (a ninth is ignored)",
    );
    // Corners, clip.
    let solid = |_: u32, _: u32, _: &ShaderCx| GREEN;
    let mut r = fresh(make);
    r.draw_shader(Rect::new(10, 10, 40, 40), 16, &solid, Uniforms::default())
        .expect("shader");
    is(&r, 30, 30, GREEN, "the middle");
    is(&r, 10, 10, BLACK, "a round corner is not drawn");
    is(&r, 49, 49, BLACK, "a round corner is not drawn");
    is(&r, 30, 10, GREEN, "the straight edge");
    let mut r = fresh(make);
    r.save().expect("save");
    r.clip(Rect::new(0, 0, 30, 64)).expect("clip");
    r.draw_shader(Rect::new(10, 10, 40, 40), 0, &solid, Uniforms::default())
        .expect("shader");
    r.restore().expect("restore");
    is(&r, 29, 30, GREEN, "inside the clip");
    is(&r, 30, 30, BLACK, "outside the clip");
    // A box outside the picture, or with no area, is nothing.
    let mut r = fresh(make);
    for rect in [
        Rect::new(-500, -500, 30, 30),
        Rect::new(10, 10, 0, 5),
        Rect::new(10, 10, 5, 0),
        Rect::new(1000, 1000, 9, 9),
    ] {
        r.draw_shader(rect, 4, &solid, Uniforms::default())
            .expect("nothing");
    }
    is(&r, 5, 5, BLACK, "nothing drawn");
    // Colours with alpha are mixed in where the backend can, else drawn as they are.
    if r.capabilities().alpha {
        let half = |_: u32, _: u32, _: &ShaderCx| Color::rgba(255, 0, 0, 128);
        let mut r = fresh(make);
        r.fill_rect(Rect::new(0, 0, 64, 64), 0, BLUE).expect("blue");
        r.draw_shader(Rect::new(10, 10, 20, 20), 0, &half, Uniforms::default())
            .expect("shader");
        let c = r.pixel(20, 20).expect("pixel");
        assert!(
            within(c, Color::rgb(128, 0, 127), 12),
            "half red over blue: {c:?}"
        );
        is(&r, 40, 40, BLUE, "outside it is blue");
    }
}

/// Blurring what is behind: only for a backend that says it can (`true`), and then the hard edge goes soft inside the box and
/// nothing outside it is touched. A backend that says `false` must have changed nothing.
fn backdrop_blur<R: Renderer + Probe>(make: &impl Fn() -> R) {
    let mut r = fresh(make);
    r.fill_rect(Rect::new(0, 0, 30, 64), 0, RED).expect("left");
    r.fill_rect(Rect::new(30, 0, 34, 64), 0, BLUE)
        .expect("right");
    let did = r
        .blur_backdrop(Rect::new(10, 10, 40, 20), 0, 6)
        .expect("blur");
    if !did {
        is(&r, 29, 20, RED, "not blurred, not changed");
        is(&r, 30, 20, BLUE, "not blurred, not changed");
        return;
    }
    let (a, b) = (r.pixel(28, 20).expect("a"), r.pixel(31, 20).expect("b"));
    assert!(a.r > 60 && a.b > 60, "the edge is soft: {a:?}");
    assert!(b.r > 60 && b.b > 60, "the edge is soft: {b:?}");
    assert!(a.b < b.b, "going from red to blue: {a:?} {b:?}");
    is(&r, 12, 20, RED, "far from the edge it is as it was");
    is(&r, 47, 20, BLUE, "far from the edge it is as it was");
    for (x, y) in [(9, 20), (50, 20), (29, 9), (31, 30), (30, 40)] {
        let want = if x < 30 { RED } else { BLUE };
        is(&r, x, y, want, "outside the box");
    }
    // Rounded corners leave the corner of the box alone.
    let mut r = fresh(make);
    r.fill_rect(Rect::new(0, 0, 30, 64), 0, RED).expect("left");
    r.fill_rect(Rect::new(30, 0, 34, 64), 0, BLUE)
        .expect("right");
    r.blur_backdrop(Rect::new(10, 10, 40, 40), 16, 6)
        .expect("blur");
    is(&r, 10, 10, RED, "a rounded corner is not blurred");
    let mid = r.pixel(30, 30).expect("mid");
    assert!(mid.r > 60 && mid.b > 60, "the middle is: {mid:?}");
}

fn gradients<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::effects::Gradient;
    // Vertical: black at the top to white at the bottom of a 40 high box; nothing outside it.
    let mut r = fresh(make);
    r.fill_gradient(
        Rect::new(10, 10, 20, 40),
        0,
        Gradient::vertical(BLACK, Color::WHITE),
    )
    .expect("gradient");
    assert!(
        within(r.pixel(20, 10).expect("top"), BLACK, 12),
        "the top is the start colour"
    );
    assert!(
        within(r.pixel(20, 49).expect("bottom"), Color::WHITE, 12),
        "the bottom is the end colour"
    );
    let mut last = 0u8;
    for y in 10..50 {
        let c = r.pixel(20, y).expect("pixel");
        assert!(
            c.r >= last.saturating_sub(2),
            "the gradient only gets lighter: {c:?} at {y}"
        );
        assert!(
            c.r.abs_diff(c.g) <= 9 && c.g.abs_diff(c.b) <= 9,
            "stays gray: {c:?}"
        );
        last = c.r;
    }
    let mid = r.pixel(20, 30).expect("middle");
    assert!(
        (100..=156).contains(&mid.r),
        "about half way in the middle: {mid:?}"
    );
    assert_eq!(
        r.pixel(20, 10),
        r.pixel(10, 10),
        "the same colour along a row"
    );
    for (x, y) in [(9, 30), (30, 30), (20, 9), (20, 50)] {
        is(&r, x, y, BLACK, "outside the gradient");
    }
    // Horizontal: red to blue.
    let mut r = fresh(make);
    r.fill_gradient(Rect::new(0, 0, 40, 10), 0, Gradient::horizontal(RED, BLUE))
        .expect("horizontal");
    assert!(
        within(r.pixel(0, 5).expect("left"), RED, 12)
            && within(r.pixel(39, 5).expect("right"), BLUE, 12)
    );
    assert_eq!(
        r.pixel(10, 0),
        r.pixel(10, 9),
        "the same colour down a column"
    );
    assert!(
        r.pixel(20, 5).expect("m").r < r.pixel(5, 5).expect("l").r,
        "less red going right"
    );
    // A stop between the ends: red, green in the middle, blue, across a 60 wide box, and down a 60 high one.
    let green = Color::rgb(0, 255, 0);
    let mut r = fresh(make);
    r.fill_gradient(
        Rect::new(0, 0, 61, 10),
        0,
        Gradient::horizontal(RED, BLUE).stop(500, green),
    )
    .expect("stops across");
    assert!(within(r.pixel(0, 5).expect("l"), RED, 14), "start");
    assert!(
        within(r.pixel(30, 5).expect("m"), green, 14),
        "the stop is its colour"
    );
    assert!(within(r.pixel(60, 5).expect("r"), BLUE, 14), "end");
    let q = r.pixel(15, 5).expect("q");
    assert!(
        q.r > 90 && q.g > 90 && q.b < 30,
        "halfway to the stop: {q:?}"
    );
    let mut r = fresh(make);
    r.fill_gradient(
        Rect::new(0, 0, 10, 61),
        0,
        Gradient::vertical(RED, BLUE).stop(250, green),
    )
    .expect("stops down");
    assert!(
        within(r.pixel(5, 15).expect("s"), green, 16),
        "a stop a quarter down"
    );
    assert!(within(r.pixel(5, 0).expect("t"), RED, 14), "top");
    assert!(within(r.pixel(5, 60).expect("b"), BLUE, 14), "bottom");
    let h = r.pixel(5, 38).expect("h");
    assert!(
        h.r < 30 && h.g > 90 && h.b > 90,
        "between the stop and the end: {h:?}"
    );
    // Radial: red in the middle, blue at the corners, the same all round, nothing outside.
    let mut r = fresh(make);
    r.fill_gradient(Rect::new(10, 10, 41, 41), 0, Gradient::radial(RED, BLUE))
        .expect("radial");
    assert!(
        within(r.pixel(30, 30).expect("c"), RED, 24),
        "the middle is the start colour: {:?}",
        r.pixel(30, 30)
    );
    assert!(
        within(r.pixel(10, 10).expect("k"), BLUE, 40),
        "the corner is the end colour"
    );
    let (a, b, c) = (
        r.pixel(40, 30).expect("p"),
        r.pixel(20, 30).expect("p"),
        r.pixel(30, 40).expect("p"),
    );
    assert!(
        a.b.abs_diff(b.b) <= 24 && a.b.abs_diff(c.b) <= 24,
        "the same all round: {a:?} {b:?} {c:?}"
    );
    assert!(
        a.b > r.pixel(33, 30).expect("p").b && a.b < r.pixel(48, 30).expect("p").b.max(a.b + 1),
        "bluer going out"
    );
    for (x, y) in [(9, 30), (51, 30), (30, 9), (30, 51)] {
        is(&r, x, y, BLACK, "outside the radial");
    }
    // Round corners of a radial are cut too.
    let mut r = fresh(make);
    r.fill_gradient(Rect::new(8, 8, 40, 40), 12, Gradient::radial(RED, RED))
        .expect("radial rounded");
    is(&r, 8, 8, BLACK, "rounded corner of a radial");
    is(&r, 28, 28, RED, "radial centre");
    // Round corners are cut, the middle of the edges is not.
    let mut r = fresh(make);
    r.fill_gradient(Rect::new(8, 8, 40, 40), 12, Gradient::vertical(RED, RED))
        .expect("rounded");
    is(&r, 8, 8, BLACK, "rounded corner of a gradient");
    is(&r, 47, 47, BLACK, "rounded corner of a gradient");
    is(&r, 28, 28, RED, "rounded centre");
    is(&r, 28, 8, RED, "top edge");
    // Nothing to draw, and nothing to fail on.
    let mut r = fresh(make);
    r.fill_gradient(Rect::new(5, 5, 0, 9), 3, Gradient::vertical(RED, BLUE))
        .expect("empty");
    r.fill_gradient(Rect::new(5, 5, 9, 0), 3, Gradient::vertical(RED, BLUE))
        .expect("empty");
    is(&r, 5, 5, BLACK, "an empty gradient draws nothing");
    // Clipped like everything else.
    r.save().expect("save");
    r.clip(Rect::new(0, 0, 10, 10)).expect("clip");
    r.fill_gradient(Rect::new(0, 0, 40, 40), 0, Gradient::vertical(RED, RED))
        .expect("clipped");
    r.restore().expect("restore");
    is(&r, 5, 5, RED, "inside the clip");
    is(&r, 20, 20, BLACK, "outside the clip");
}

fn layers<R: Renderer + Probe>(make: &impl Fn() -> R) {
    // Two red boxes that overlap, in a group at half strength over white.
    let draw = |r: &mut R, alpha: u8| {
        r.clear(Color::WHITE).expect("clear");
        let faded = r
            .push_layer(Rect::new(8, 8, 40, 40), alpha)
            .expect("push_layer");
        r.fill_rect(Rect::new(10, 10, 20, 20), 0, RED).expect("a");
        r.fill_rect(Rect::new(20, 20, 20, 20), 0, RED).expect("b");
        r.pop_layer().expect("pop_layer");
        faded
    };
    let mut r = fresh(make);
    let faded = draw(&mut r, 128);
    assert!(
        faded || !r.capabilities().layers,
        "a backend that says it has layers fades a group this small"
    );
    if !faded {
        // Drawn as it is, at full strength, and the picture is whole.
        is(&r, 15, 15, RED, "without layers the group is as drawn");
        is(&r, 25, 25, RED, "without layers the group is as drawn");
        is(&r, 50, 50, Color::WHITE, "outside the group");
        return;
    }
    // Faded as one: where the two overlap is the same as where one is alone, about half way from white to red.
    let (alone, both) = (r.pixel(12, 12).expect("a"), r.pixel(25, 25).expect("ab"));
    assert!(
        within(alone, both, 4),
        "the overlap is not darker: {alone:?} {both:?}"
    );
    assert!(
        alone.r > 240 && (110..146).contains(&alone.g) && (110..146).contains(&alone.b),
        "half red over white: {alone:?}"
    );
    is(&r, 35, 12, Color::WHITE, "where the group drew nothing");
    is(&r, 50, 50, Color::WHITE, "outside the group");
    // At no strength the picture is as it was, and at full strength the group is as drawn.
    let mut r = fresh(make);
    draw(&mut r, 0);
    is(
        &r,
        15,
        15,
        Color::WHITE,
        "a group at alpha 0 leaves nothing",
    );
    let mut r = fresh(make);
    draw(&mut r, 255);
    is(&r, 15, 15, RED, "a group at alpha 255 is as drawn");
    // Layers nest.
    let mut r = fresh(make);
    r.clear(Color::WHITE).expect("clear");
    r.push_layer(Rect::new(0, 0, 40, 40), 128).expect("outer");
    r.push_layer(Rect::new(0, 0, 20, 20), 128).expect("inner");
    r.fill_rect(Rect::new(0, 0, 20, 20), 0, BLACK)
        .expect("fill");
    r.pop_layer().expect("inner");
    r.fill_rect(Rect::new(20, 20, 20, 20), 0, BLACK)
        .expect("fill");
    r.pop_layer().expect("outer");
    let (twice, once) = (
        r.pixel(10, 10).expect("in").r,
        r.pixel(30, 30).expect("out").r,
    );
    assert!((180..200).contains(&twice), "faded twice: {twice}");
    assert!((120..136).contains(&once), "faded once: {once}");
}

/// A group mixed with the picture under it: opaque shapes multiply, screen, darken and lighten it, at full strength and faded.
fn blend_layers<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::effects::BlendMode;
    let (back, src) = (Color::rgb(200, 100, 48), Color::rgb(100, 200, 255));
    let draw = |r: &mut R, mode: BlendMode, alpha: u8| {
        r.clear(back).expect("clear");
        let mixed = r
            .push_layer_blend(Rect::new(8, 8, 24, 24), alpha, mode)
            .expect("push_layer_blend");
        r.fill_rect(Rect::new(10, 10, 12, 12), 0, src)
            .expect("fill");
        r.pop_layer().expect("pop_layer");
        mixed
    };
    let want = |mode: BlendMode| {
        Color::rgb(
            mode.mix(back.r, src.r),
            mode.mix(back.g, src.g),
            mode.mix(back.b, src.b),
        )
    };
    for mode in [
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
    ] {
        let mut r = fresh(make);
        let mixed = draw(&mut r, mode, 255);
        assert!(
            mixed || !r.capabilities().layers,
            "a backend with layers mixes a group this small"
        );
        if !mixed {
            // Drawn as it is; the picture is whole.
            is(&r, 15, 15, src, "a group that cannot blend is as drawn");
            is(&r, 40, 40, back, "outside the group");
            continue;
        }
        let got = r.pixel(15, 15).expect("in");
        assert!(
            within(got, want(mode), 12),
            "{mode:?}: {got:?}, want {:?}",
            want(mode)
        );
        is(
            &r,
            28,
            28,
            back,
            "inside the group but where it drew nothing",
        );
        is(&r, 40, 40, back, "outside the group");
        // Half strength: half way from the picture to the blend.
        let mut r = fresh(make);
        draw(&mut r, mode, 128);
        let (got, full) = (r.pixel(15, 15).expect("in"), want(mode));
        let half = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
        let half = Color::rgb(
            half(back.r, full.r),
            half(back.g, full.g),
            half(back.b, full.b),
        );
        assert!(
            within(got, half, 12),
            "{mode:?} faded: {got:?}, want {half:?}"
        );
    }
    // Normal is an ordinary group.
    let mut r = fresh(make);
    draw(&mut r, BlendMode::Normal, 255);
    is(&r, 15, 15, src, "normal draws the group as it is");
}

/// A picture drawn smoothed: the ends keep their colours, the middle goes from one to the other in steps that only grow, and
/// a backend that cannot smooth still draws the picture.
fn smooth_images<R: Renderer + Probe>(make: &impl Fn() -> R) {
    // Two pixels, black then white, a row of four of each; stretched to 16 wide.
    let rgba = [0, 0, 0, 255, 255, 255, 255, 255];
    let img = Image::new(2, 1, &rgba).expect("2x1 image").smooth(true);
    let mut r = fresh(make);
    r.clear(Color::rgb(255, 0, 0)).expect("clear");
    r.draw_image_in(&img, Rect::new(4, 4, 16, 4)).expect("draw");
    let lum = |x: i32| u16::from(r.pixel(x, 5).expect("in").g);
    if lum(4) == 0 && lum(19) == 255 && lum(11) != 0 && lum(11) != 255 {
        let mut last = 0;
        for x in 4..20 {
            assert!(
                lum(x) + 6 >= last,
                "a smooth ramp only grows: {last} then {} at {x}",
                lum(x)
            );
            last = lum(x);
        }
        // Over the first quarter it is still black, over the last it is white (the edge goes on).
        assert!(lum(5) < 20 && lum(18) > 235, "{} {}", lum(5), lum(18));
        assert!(
            (100..=155).contains(&lum(11)),
            "the middle is gray: {}",
            lum(11)
        );
    } else {
        // A backend that cannot smooth shows the nearest pixel, half and half.
        assert!(lum(5) == 0 && lum(18) == 255, "{} {}", lum(5), lum(18));
    }
    is(&r, 2, 5, Color::rgb(255, 0, 0), "outside the picture");
    // Smoothing off: no gray at all.
    let plain = Image::new(2, 1, &rgba).expect("2x1 image");
    let mut r = fresh(make);
    r.draw_image_in(&plain, Rect::new(4, 4, 16, 4))
        .expect("draw");
    for x in 4..20 {
        let g = r.pixel(x, 5).expect("in").g;
        assert!(g == 0 || g == 255, "nearest has no gray: {g} at {x}");
    }
}

fn shadows<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::effects::Shadow;
    let mut r = fresh(make);
    let alpha = r.capabilities().alpha;
    let rect = Rect::new(20, 20, 24, 20);
    r.draw_shadow(rect, 4, Shadow::drop(8, 4, 200))
        .expect("shadow");
    // Black on black cannot be seen: draw it on white.
    let mut r = fresh(make);
    r.clear(Color::WHITE).expect("clear");
    r.draw_shadow(rect, 4, Shadow::drop(8, 4, 200))
        .expect("shadow");
    if !alpha {
        is(&r, 32, 32, Color::WHITE, "no alpha, no shadow");
        return;
    }
    // Darkest under the box, softer away from it, nothing far away; and lower than the box by the offset.
    let under = r.pixel(32, 34).expect("under").r;
    assert!(under < 120, "the middle of the shadow is dark: {under}");
    let near_edge = r.pixel(32, 44).expect("edge").r;
    let far = r.pixel(32, 60).expect("far").r;
    assert!(far > 250, "far from the box there is no shadow: {far}");
    assert!(
        under < near_edge && near_edge < far,
        "it fades out: {under} {near_edge} {far}"
    );
    // The offset: just inside the box's bottom edge is darker than just inside its top edge (the shadow is 4 lower).
    let top = r.pixel(32, 22).expect("top").r;
    let bottom = r.pixel(32, 38).expect("bottom").r;
    assert!(
        bottom + 8 < top,
        "shifted down: near the top {top}, near the bottom {bottom}"
    );
    // Left and right are alike (no horizontal offset).
    let (l, rt) = (r.pixel(14, 30).expect("l").r, r.pixel(49, 30).expect("r").r);
    assert!(l.abs_diff(rt) <= 12, "{l} {rt}");
    // Clipped like everything else, and an invisible shadow draws nothing.
    let mut r = fresh(make);
    r.clear(Color::WHITE).expect("clear");
    r.save().expect("save");
    r.clip(Rect::new(0, 0, 10, 10)).expect("clip");
    r.draw_shadow(rect, 4, Shadow::drop(8, 4, 200))
        .expect("clipped");
    r.restore().expect("restore");
    r.draw_shadow(rect, 4, Shadow::drop(8, 4, 0))
        .expect("invisible");
    is(
        &r,
        32,
        34,
        Color::WHITE,
        "a shadow outside the clip, and an invisible one",
    );
}

fn shapes<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::shape::{Paint, Shape};
    // Corners of their own: round top left and bottom right, square the others.
    let mut r = fresh(make);
    let rect = Rect::new(8, 8, 40, 40);
    r.fill_shape(rect, Shape::Rounded([12, 0, 12, 0]), Paint::Solid(RED))
        .expect("rounded");
    is(&r, 8, 8, BLACK, "a round corner is cut");
    is(&r, 47, 47, BLACK, "a round corner is cut");
    is(&r, 47, 8, RED, "a square corner is filled");
    is(&r, 8, 47, RED, "a square corner is filled");
    is(&r, 28, 28, RED, "the middle");
    // Alike corners are a rounded rectangle, a circle is the disc in the middle of its box, a pill has round ends.
    let mut r = fresh(make);
    r.fill_shape(Rect::new(0, 0, 40, 20), Shape::Circle, Paint::Solid(GREEN))
        .expect("circle");
    is(&r, 4, 10, BLACK, "beside the circle");
    is(&r, 20, 10, GREEN, "the middle of the circle");
    is(&r, 11, 1, BLACK, "the corner of the circle's square");
    r.fill_shape(Rect::new(0, 30, 40, 20), Shape::Pill, Paint::Solid(BLUE))
        .expect("pill");
    is(&r, 0, 30, BLACK, "a pill's end is round");
    is(&r, 20, 31, BLUE, "a pill's straight side");
    r.fill_shape(Rect::new(44, 0, 10, 10), Shape::Rect, Paint::Solid(RED))
        .expect("rect");
    is(&r, 44, 0, RED, "a square corner");
    // A gradient in a shape whose corners differ: the shape, or (where the backend neither clips by a path nor draws the
    // shape) the rounded box of its smallest radius.
    let mut r = fresh(make);
    let g = crate::effects::Gradient::horizontal(RED, BLUE);
    r.fill_shape(rect, Shape::Rounded([12, 4, 12, 4]), Paint::Gradient(g))
        .expect("gradient");
    let mid = r.pixel(28, 28).expect("in");
    assert!(
        mid.r > 60 && mid.b > 60 && mid.g < 20,
        "the middle of the gradient: {mid:?}"
    );
    is(&r, 8, 8, BLACK, "every corner is round");
    is(&r, 47, 47, BLACK, "every corner is round");
    let paths = {
        let mut probe = fresh(make);
        clips_to_paths(&mut probe)
    };
    // Cut by the big radius wherever a path clips (a backend may also draw the shape itself, clip or not).
    let big = r.pixel(10, 10).expect("in");
    assert!(
        !paths || near(big, BLACK),
        "inside the small radius, outside the big one: {big:?}"
    );
    is(&r, 48, 28, BLACK, "nothing past the box");
    is(&r, 28, 48, BLACK, "nothing past the box");
    // Alike corners with a gradient: what `fill_gradient` draws.
    let mut r = fresh(make);
    r.fill_shape(rect, Shape::rounded(12), Paint::Gradient(g))
        .expect("gradient");
    is(&r, 8, 8, BLACK, "a round corner is cut");
    assert_ne!(r.pixel(28, 28), Some(BLACK), "the middle is painted");
}

/// Found by the fuzzer: shapes far out, near the ends of an `i32`, are drawn or left out without a panic (a path clip's box
/// was rounded out past `i32::MIN`).
fn shapes_far_out<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::effects::{Gradient, Shadow};
    use crate::shape::{Paint, Shape};
    let g = Paint::Gradient(Gradient::vertical(RED, BLUE));
    let mut r = fresh(make);
    for (x, y) in [
        (i32::MIN, i32::MIN),
        (i32::MAX - 20, i32::MAX - 20),
        (i32::MIN + 3, 0),
        (0, i32::MAX - 100),
    ] {
        // From the far left, `u32::MAX` wide would reach over the surface: such a box is drawn, rightly.
        let widest = if x < 0 { 1 << 20 } else { u32::MAX };
        for w in [7, 90, widest] {
            let rect = Rect::new(x, y, w, w);
            let shape = Shape::Rounded([40, 0, 41, 3]);
            r.fill_shape(rect, shape, g).expect("far fill");
            let s = Shadow::drop(9, 3, 90);
            r.draw_elevation(rect, shape, s, s, true).expect("far cut");
            r.draw_inner_shadow(rect, shape, Shadow { spread: -9, ..s })
                .expect("far inner");
            r.draw_inner_shadow(rect, shape, Shadow { spread: 9, ..s })
                .expect("far inner");
        }
    }
    // The path that was: a cubic whose box comes out a hair past `i32::MIN` in floating point.
    let (lo, hi) = (i32::MIN, i32::MAX);
    let p = |x: i32, y: i32| Point::new(x, y);
    let path = [
        PathCmd::MoveTo(p(hi, lo + 101)),
        PathCmd::CubicTo(p(hi, lo + 46), p(lo + 45, lo), p(lo + 100, lo)),
        PathCmd::LineTo(p(hi - 102, lo)),
        PathCmd::Close,
    ];
    r.save().expect("save");
    r.translate(129, 122).expect("move");
    let _ = r.clip_path(&path).expect("far clip");
    r.restore().expect("restore");
    is(&r, 32, 32, BLACK, "nothing near");
}

fn shape_borders<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::shape::{Border, Shape};
    let rect = Rect::new(8, 8, 40, 40);
    for shape in [Shape::Rounded([12, 0, 12, 0]), Shape::rounded(12)] {
        let mut r = fresh(make);
        r.stroke_shape(rect, shape, Border::new(3, RED))
            .expect("border");
        is(&r, 28, 8, RED, "the top edge");
        is(&r, 28, 10, RED, "the top edge, inside");
        is(&r, 28, 12, BLACK, "inside the border");
        is(&r, 8, 8, BLACK, "outside a round corner");
        is(&r, 28, 28, BLACK, "the middle");
        is(&r, 28, 48, BLACK, "past the box");
    }
    let mut r = fresh(make);
    r.stroke_shape(rect, Shape::Rounded([12, 0, 12, 0]), Border::new(3, RED))
        .expect("border");
    is(&r, 47, 8, RED, "a square corner of the border");
    let mut r = fresh(make);
    r.stroke_shape(rect, Shape::Rect, Border::new(0, RED))
        .expect("no border");
    is(&r, 8, 8, BLACK, "a border 0 wide draws nothing");
}

/// A green box cut out of a red one by `DestOut`, and kept only inside it by `DestIn`; drawn as it is where the backend
/// does not take the layer.
fn compose_layers<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::Compose;
    for (op, inside, outside) in [
        (Compose::DestOut, BLACK, RED),
        (Compose::DestIn, RED, BLACK),
        (Compose::SrcOver, GREEN, RED),
    ] {
        let mut r = fresh(make);
        r.fill_rect(Rect::new(10, 10, 30, 30), 0, RED)
            .expect("under");
        let took = r
            .push_compose_layer(Rect::new(10, 10, 30, 30), op)
            .expect("layer");
        r.fill_rect(Rect::new(20, 20, 10, 10), 0, GREEN)
            .expect("over");
        r.pop_layer().expect("pop");
        if took {
            // A clear pixel over black reads black on every target.
            let got = r.pixel(25, 25).expect("in");
            assert!(
                got == inside || near(got, inside) || got.a == 0,
                "{op:?} inside: {got:?}"
            );
            let got = r.pixel(12, 12).expect("in");
            assert!(
                got == outside || near(got, outside) || (outside == BLACK && got.a == 0),
                "{op:?} outside: {got:?}"
            );
        } else {
            is(&r, 25, 25, GREEN, "drawn as it is");
            is(&r, 12, 12, RED, "drawn as it is");
        }
        is(&r, 45, 45, BLACK, "nothing past the layer");
    }
}

/// A red box in a filter layer: filtered when the backend takes the layer, as it is when it does not; nothing outside.
fn filter_layers<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::Filter;
    let rect = Rect::new(10, 10, 20, 20);
    let cases = [
        (Filter::Invert(1000), Color::rgb(0, 255, 255)),
        (Filter::Grayscale(1000), Color::rgb(54, 54, 54)),
        // 30 % of 255 is 76.5: rounded, 77.
        (Filter::Opacity(300), Color::rgb(77, 0, 0)),
        (Filter::Brightness(500), Color::rgb(128, 0, 0)),
    ];
    for (filter, want) in cases {
        let mut r = fresh(make);
        let took = r.push_filter_layer(rect, filter).expect("layer");
        r.fill_rect(rect, 0, RED).expect("fill");
        r.pop_layer().expect("pop");
        let got = r.pixel(20, 20).expect("in");
        if took {
            assert!(near(got, want), "{filter:?}: {got:?}, want {want:?}");
        } else {
            assert_eq!(got, RED, "{filter:?}: drawn as it is");
        }
        is(&r, 5, 20, BLACK, "nothing left of the box");
        is(&r, 20, 35, BLACK, "nothing below the box");
    }
    // A drop shadow: the box itself is as drawn.
    let mut r = fresh(make);
    let shadow = Filter::DropShadow {
        offset: (4, 4),
        sigma: 2,
        color: GREEN,
    };
    let took = r.push_filter_layer(rect, shadow).expect("layer");
    r.fill_rect(rect, 0, RED).expect("fill");
    r.pop_layer().expect("pop");
    is(&r, 20, 20, RED, "the group over its shadow");
    if took {
        let under = r.pixel(32, 32).expect("in");
        assert!(
            under.g > 60 && under.r < 30,
            "the shadow down and right: {under:?}"
        );
    }
}

/// A picture filling a box past where it is placed, by each [`Extend`](crate::Extend): a 2 by 1 picture (red, green)
/// placed 4 by 2 at x = 10 in a box from x = 2 to 22.
fn image_tiles<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::{Extend, Image};
    let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
    let image = Image::new(2, 1, &rgba).expect("image");
    let rect = Rect::new(2, 3, 20, 6);
    let place = Rect::new(10, 5, 4, 2);
    // From x = 2: what each column shows, `R` red, `G` green.
    let cases: [(Extend, &str); 3] = [
        (Extend::Pad, "RRRRRRRRRRGGGGGGGGGG"),
        (Extend::Repeat, "RRGGRRGGRRGGRRGGRRGG"),
        (Extend::Reflect, "RRGGGGRRRRGGGGRRRRGG"),
    ];
    for (extend, want) in cases {
        let mut r = fresh(make);
        r.fill_image(rect, &image, place, extend).expect("tiles");
        for (i, c) in want.bytes().enumerate() {
            let x = 2 + i as i32;
            let color = if c == b'R' { RED } else { GREEN };
            // The same in every row of the box, above and below the place too.
            for y in [3, 5, 8] {
                is(&r, x, y, color, "a column of the tiles");
            }
        }
        is(&r, 1, 5, BLACK, "nothing left of the box");
        is(&r, 22, 5, BLACK, "nothing right of the box");
        is(&r, 12, 2, BLACK, "nothing above the box");
        is(&r, 12, 9, BLACK, "nothing below the box");
    }
    // Moved: the place moves with the box.
    let mut r = fresh(make);
    r.translate(2, 0).expect("move");
    r.fill_image(rect, &image, place, Extend::Repeat)
        .expect("tiles");
    is(&r, 4, 5, RED, "moved two right");
    is(&r, 6, 5, GREEN, "moved two right");
    // An empty box, an empty place: nothing.
    let mut r = fresh(make);
    r.fill_image(Rect::new(2, 3, 0, 6), &image, place, Extend::Pad)
        .expect("empty");
    r.fill_image(rect, &image, Rect::new(10, 5, 0, 2), Extend::Repeat)
        .expect("empty");
    is(&r, 12, 5, BLACK, "nothing drawn");
}

fn painted_borders<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::shape::{Border, Paint, Shape};
    let rect = Rect::new(8, 8, 40, 40);
    let g = crate::effects::Gradient::vertical(RED, GREEN);
    for shape in [
        Shape::Rounded([12, 0, 12, 0]),
        Shape::rounded(12),
        Shape::Rect,
    ] {
        let mut r = fresh(make);
        r.stroke_shape(rect, shape, Border::painted(3, Paint::Gradient(g)))
            .expect("border");
        let (top, bottom) = (
            r.pixel(28, 9).expect("top"),
            r.pixel(28, 46).expect("bottom"),
        );
        assert!(
            top != BLACK && bottom != BLACK,
            "{shape:?}: the ring is drawn: {top:?} {bottom:?}"
        );
        // From red at the top to green at the bottom (or, where no path can clip, the colour half way all round).
        assert!(
            top.r >= bottom.r && top.g <= bottom.g,
            "{shape:?}: top {top:?}, bottom {bottom:?}"
        );
        is(&r, 28, 28, BLACK, "the middle");
        is(&r, 28, 14, BLACK, "inside the border");
        is(&r, 28, 52, BLACK, "past the box");
        if shape != Shape::Rect {
            is(&r, 8, 8, BLACK, "outside a round corner");
        }
    }
    let mut r = fresh(make);
    r.stroke_shape(
        rect,
        Shape::rounded(12),
        Border::painted(0, Paint::Gradient(g)),
    )
    .expect("no border");
    is(&r, 28, 8, BLACK, "a border 0 wide draws nothing");
}

fn elevation<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::effects::Shadow;
    use crate::shape::Shape;
    let rect = Rect::new(20, 16, 24, 20);
    let (key, ambient) = (Shadow::drop(6, 4, 160), Shadow::drop(16, 0, 60));
    let mut r = fresh(make);
    r.clear(WHITE).expect("clear");
    r.draw_elevation(rect, Shape::rounded(4), key, ambient, false)
        .expect("elevation");
    if !r.capabilities().alpha {
        is(&r, 32, 26, WHITE, "no alpha, no shadow");
        return;
    }
    let under = r.pixel(32, 26).expect("under").r;
    let below = r.pixel(32, 40).expect("below").r;
    let far = r.pixel(32, 62).expect("far").r;
    assert!(
        under < below && below < far && far > 250,
        "dark under the box, fading out: {under} {below} {far}"
    );
    // Two shadows are darker than the key alone.
    let mut one = fresh(make);
    one.clear(WHITE).expect("clear");
    one.draw_shadow(rect, 4, key).expect("key");
    assert!(
        under < one.pixel(32, 26).expect("under").r,
        "the ambient shadow adds"
    );
    // Cut: the inside of the box is left as it was where the backend clips paths, and the shadow around it is drawn.
    let mut r = fresh(make);
    r.clear(WHITE).expect("clear");
    r.draw_elevation(rect, Shape::rounded(4), key, ambient, true)
        .expect("cut");
    let cuts = {
        let mut probe = fresh(make);
        clips_to_paths(&mut probe)
    };
    let inside = r.pixel(32, 26).expect("inside").r;
    if cuts {
        assert!(inside > 245, "the box's own shadow is cut away: {inside}");
    }
    let outside = r.pixel(32, 40).expect("below").r;
    assert!(outside < 245, "the shadow around the box stays: {outside}");
    // A half see-through box over its cut shadow shows the same middle as with no shadow at all.
    let half = Color::rgba(40, 80, 200, 128);
    let mut with = fresh(make);
    with.clear(WHITE).expect("clear");
    with.draw_elevation(rect, Shape::rounded(4), key, ambient, true)
        .expect("cut");
    with.fill_rect(rect, 4, half).expect("box");
    let mut without = fresh(make);
    without.clear(WHITE).expect("clear");
    without.fill_rect(rect, 4, half).expect("box");
    let native = r.capabilities().alpha && cuts;
    if native {
        assert_eq!(
            with.pixel(32, 26),
            without.pixel(32, 26),
            "the shadow does not show through a 50 % box"
        );
    }
    // And the clip is given back.
    r.fill_rect(Rect::new(30, 24, 4, 4), 0, RED).expect("after");
    is(&r, 31, 25, RED, "drawing after a cut shadow");
}

/// The fall-off of a soft shadow is smooth: going out from a box, through a side and through a corner, the shadow only
/// grows lighter, and by no more than 2/255 from one pixel to the next (stacked translucent boxes fail this: they fade in
/// steps). For a backend that draws real shadows on 8 bits a channel; not in [`run_all`] (RGB565 has steps of 8/255, and
/// Vello's adapter stacks boxes).
///
/// # Panics
/// On the first step that is too big or goes the wrong way.
pub fn smooth_shadows<R: Renderer + Probe>(make: impl Fn() -> R) {
    use crate::effects::Shadow;
    use crate::shape::Shape;
    // What an ambient shadow is: wide and faint.
    let (rect, s) = (Rect::new(80, 80, 60, 40), Shadow::drop(64, 0, 60));
    type Walk = (&'static str, (i32, i32), (i32, i32));
    let walks: [Walk; 4] = [
        ("right", (140, 100), (1, 0)),
        ("down", (110, 120), (0, 1)),
        ("left", (79, 100), (-1, 0)),
        ("through a corner", (138, 118), (1, 1)),
    ];
    for cut in [false, true] {
        let mut r = make();
        r.clear(WHITE).expect("clear");
        r.draw_elevation(rect, Shape::rounded(12), s, Shadow::drop(0, 0, 0), cut)
            .expect("shadow");
        for (what, (x, y), (dx, dy)) in walks {
            let mut last = r.pixel(x, y).expect("in").r;
            for k in 1..48 {
                let p = r.pixel(x + k * dx, y + k * dy).expect("in").r;
                assert!(
                    p >= last && p - last <= 2,
                    "{what}, {k} out: {last} then {p} (cut {cut})"
                );
                last = p;
            }
            assert!(last > 250, "{what}: it fades out ({last})");
        }
    }
}

/// A glow is a shadow in the accent colour with no offset: it keeps its hue, evenly round the box.
fn glows<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::effects::Shadow;
    use crate::shape::Shape;
    let mut r = fresh(make);
    if !r.capabilities().alpha {
        return;
    }
    let glow = Shadow {
        offset: (0, 0),
        blur: 12,
        spread: 2,
        color: Color::rgba(0, 200, 255, 200),
    };
    let rect = Rect::new(22, 22, 20, 20);
    r.draw_elevation(rect, Shape::rounded(4), glow, Shadow::drop(0, 0, 0), true)
        .expect("glow");
    let (left, right, up, down) = (
        r.pixel(19, 32).expect("in"),
        r.pixel(44, 32).expect("in"),
        r.pixel(32, 19).expect("in"),
        r.pixel(32, 44).expect("in"),
    );
    assert!(
        left.g > 40 && left.b > left.g && left.r < 8,
        "the hue: {left:?}"
    );
    for c in [right, up, down] {
        assert!(c.g.abs_diff(left.g) <= 12, "even all round: {left:?} {c:?}");
    }
    is(&r, 32, 32, BLACK, "nothing under the box");
}

/// An inner shadow lies inside the box only, darkest along the edges the offset points away from.
fn inner_shadows<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::effects::Shadow;
    use crate::shape::Shape;
    let mut r = fresh(make);
    r.clear(WHITE).expect("clear");
    let rect = Rect::new(12, 12, 40, 40);
    // Light from above: the page casts down into the well.
    r.draw_inner_shadow(rect, Shape::rounded(6), Shadow::drop(8, 4, 200))
        .expect("inner");
    is(&r, 11, 32, WHITE, "nothing outside");
    is(&r, 32, 53, WHITE, "nothing outside");
    if !r.capabilities().alpha {
        return;
    }
    let (top, mid, bottom) = (
        r.pixel(32, 13).expect("in").r,
        r.pixel(32, 32).expect("in").r,
        r.pixel(32, 50).expect("in").r,
    );
    assert!(
        top < bottom && bottom <= mid,
        "darkest at the top: {top} {bottom} {mid}"
    );
    assert!(top < 200, "a shadow along the top: {top}");
    assert!(mid > 245, "the middle is clear: {mid}");
    // A spread draws it farther in: deeper under the top edge, the same picture moved down.
    let mut far = fresh(make);
    far.clear(WHITE).expect("clear");
    let spread = Shadow {
        spread: 6,
        ..Shadow::drop(8, 4, 200)
    };
    far.draw_inner_shadow(rect, Shape::rounded(6), spread)
        .expect("spread");
    let (near, deep) = (
        r.pixel(32, 22).expect("in").r,
        far.pixel(32, 22).expect("in").r,
    );
    assert!(
        deep + 20 < near,
        "spread 6 is darker 10 in: {deep} against {near}"
    );
    // An invisible one draws nothing, and the clip is given back.
    let mut r = fresh(make);
    r.draw_inner_shadow(rect, Shape::Rect, Shadow::drop(8, 4, 0))
        .expect("none");
    r.fill_rect(Rect::new(0, 0, 4, 4), 0, RED).expect("after");
    is(&r, 1, 1, RED, "drawing after an inner shadow");
    is(&r, 20, 20, BLACK, "nothing drawn");
}

fn transforms<R: Renderer + Probe>(make: &impl Fn() -> R) {
    use crate::shape::Affine;
    let mut r = fresh(make);
    r.save().expect("save");
    assert!(
        r.transform(Affine::translate(5.0, 6.0)).expect("move"),
        "every backend moves by whole pixels"
    );
    r.fill_rect(Rect::new(0, 0, 2, 2), 0, RED).expect("fill");
    r.restore().expect("restore");
    is(&r, 5, 6, RED, "moved");
    is(&r, 0, 0, BLACK, "not where it was");
    r.fill_rect(Rect::new(0, 0, 2, 2), 0, GREEN).expect("fill");
    is(&r, 0, 0, GREEN, "restore ends the transform");
    // A scale is taken only by a backend that says so, and a refusal changes nothing.
    let mut r = fresh(make);
    let can = r.capabilities().transforms;
    r.save().expect("save");
    let took = r.transform(Affine::scale(2.0, 2.0)).expect("scale");
    assert_eq!(took, can, "a scale is taken where the backend says it can");
    r.fill_rect(Rect::new(4, 4, 4, 4), 0, RED).expect("fill");
    r.restore().expect("restore");
    if took {
        is(&r, 14, 14, RED, "scaled by two");
    } else {
        is(&r, 7, 7, RED, "as it was");
        is(&r, 9, 9, BLACK, "not scaled");
    }
}

fn accented_text<R: Renderer + Probe>(make: &impl Fn() -> R) {
    // Latin-1 letters are letters, not question marks: `é` and `ü` do not draw what `?` draws, and are as wide as one character.
    let style = TextStyle::new(20, Color::WHITE);
    // A fingerprint of the picture (no allocator here) and whether anything was drawn.
    let picture = |text: &str| {
        let mut r = fresh(make);
        r.draw_text(text, Point::new(4, 4), &style).expect("text");
        let m = r.measure_text(text, &style);
        let (mut hash, mut ink) = (0xcbf2_9ce4_8422_2325u64, false);
        for y in 0..m.h.min(40) as i32 + 4 {
            for x in 0..m.w.min(60) as i32 + 8 {
                let lit = r.pixel(x, y).expect("pixel") != BLACK;
                ink |= lit;
                hash = (hash ^ u64::from(lit)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        (hash, ink, m)
    };
    let (e_acute, ink, m_acute) = picture("é");
    let (e_plain, _, m_plain) = picture("e");
    let (q, _, m_q) = picture("?");
    let (u_uml, _, _) = picture("ü");
    assert_eq!(
        m_acute.w, m_plain.w,
        "an accented letter is as wide as its plain one"
    );
    assert!(m_q.w > 0);
    assert!(ink, "é has ink");
    assert!(e_acute != q, "é is not a question mark");
    assert!(u_uml != q, "ü is not a question mark");
    assert!(e_acute != e_plain, "é is not an e");
}
