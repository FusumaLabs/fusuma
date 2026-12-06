//! Every kind of chart draws, a tap or a key chooses a value and says which, and a source without the chart draws nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_charts::{Chart, ChartBox, Fixed, Kind, Series, Show, select_at};
use fusuma_render::{Color, Point, Probe, Rect, Renderer};
use fusuma_ui::{ActionKind, Key, Length, NodeId, Pointer, Style, Theme, Tree};

const W: u32 = 320;
const H: u32 = 200;
const THEME: Theme = Theme::DARK;

static A: [f32; 6] = [12.0, 18.0, 9.0, 24.0, 20.0, 30.0];
static B: [f32; 6] = [8.0, 11.0, 14.0, 10.0, 16.0, 13.0];
static PIE: [f32; 3] = [40.0, 25.0, 35.0];
static DOTS: [f32; 8] = [1.0, 2.0, 3.0, 5.0, 6.0, 4.0, 8.0, 9.0];
static ONE: [f32; 1] = [72.0];
static TWO: [Series<'static>; 2] = [Series::new("North", &A), Series::new("South", &B)];
static SOLO: [Series<'static>; 1] = [Series::new("Sales", &A)];
static SHARES: [Series<'static>; 1] = [Series::new("Share", &PIE)];
static XY: [Series<'static>; 1] = [Series::new("Runs", &DOTS)];
static LOAD: [Series<'static>; 1] = [Series::new("CPU", &ONE)];
static DAYS: [&str; 6] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
static NAMES: [&str; 3] = ["Rent", "Food", "Fun"];

static CHARTS: Fixed = Fixed(&[
    Chart::new(Kind::Line, &TWO).labels(&DAYS).title("Line"),
    Chart::new(Kind::Area, &SOLO).smooth(true).title("Area"),
    Chart::new(Kind::Bars, &TWO).labels(&DAYS).title("Bars"),
    Chart::new(Kind::Stacked, &TWO)
        .labels(&DAYS)
        .title("Stacked"),
    Chart::new(Kind::Sparkline, &SOLO).title("Spark"),
    Chart::new(Kind::Donut, &SHARES)
        .labels(&NAMES)
        .title("Donut"),
    Chart::new(Kind::Gauge, &LOAD).unit("%").title("Gauge"),
    Chart::new(Kind::Scatter, &XY).title("Scatter"),
    Chart::new(Kind::Heat, &TWO).labels(&DAYS).title("Heat"),
]);
static BOX: ChartBox = ChartBox::new(&CHARTS);

fn tree(id: u16) -> (Tree<4>, NodeId) {
    let mut t = Tree::<4>::new();
    let root = t.column(None, Style::new()).unwrap();
    let node = t
        .custom(
            Some(root),
            &BOX,
            Show::of(id),
            Style::new()
                .width(Length::Fixed(W))
                .height(Length::Fixed(H)),
        )
        .unwrap();
    let s = fusuma_render_vello_cpu::new(W, H).unwrap();
    t.update(&s, &THEME, Rect::new(0, 0, W, H));
    (t, node)
}

/// How many pixels are not the colour the surface was cleared to.
fn ink(t: &mut Tree<4>) -> usize {
    let mut s = fusuma_render_vello_cpu::new(W, H).unwrap();
    t.update(&s, &THEME, Rect::new(0, 0, W, H));
    s.clear(Color::BLACK).unwrap();
    t.paint(&mut s, &THEME).unwrap();
    let mut n = 0;
    for y in 0..H {
        for x in 0..W {
            if s.pixel(x as i32, y as i32).unwrap() != Color::BLACK {
                n += 1;
            }
        }
    }
    n
}

fn actions(t: &mut Tree<4>) -> Vec<ActionKind> {
    core::iter::from_fn(|| t.pop_action())
        .map(|a| a.kind)
        .collect()
}

fn tap(t: &mut Tree<4>, node: NodeId, x: i32, y: i32) {
    let r = t.rect(node).unwrap();
    let p = Point::new(r.x + x, r.y + y);
    t.pointer(Pointer::Down(p));
    t.pointer(Pointer::Up(p));
    t.pointer(Pointer::Leave);
}

#[test]
fn every_kind_of_chart_draws_something() {
    for id in 0..9u16 {
        let (mut t, _) = tree(id);
        let drawn = ink(&mut t);
        assert!(drawn > 300, "chart {id} drew {drawn} pixels");
    }
}

#[test]
fn a_chart_that_the_source_does_not_have_draws_nothing_and_does_not_fail() {
    assert!(!BOX.has(9));
    let (mut t, _) = tree(9);
    assert_eq!(ink(&mut t), 0);
}

#[test]
fn a_tap_on_a_line_chart_chooses_the_point_and_shows_its_value() {
    let (mut t, node) = tree(0);
    let before = ink(&mut t);
    let plot = fusuma_charts::plot(&CHARTS.0[0], W as f32, H as f32);
    let x = plot.point_x(3, 6).round() as i32;
    tap(&mut t, node, x, 80);
    assert_eq!(t.custom_state(node, &BOX), Some(4), "the fourth point");
    assert_eq!(actions(&mut t), [ActionKind::Changed(3)]);
    assert!(ink(&mut t) > before, "a tooltip and a marker are drawn");
    // The same tap again says nothing new.
    tap(&mut t, node, x, 80);
    assert!(actions(&mut t).is_empty());
}

#[test]
fn a_drag_follows_the_finger_along_the_bars() {
    let (mut t, node) = tree(2);
    let plot = fusuma_charts::plot(&CHARTS.0[2], W as f32, H as f32);
    let r = t.rect(node).unwrap();
    let at = |i: usize| {
        Point::new(
            r.x + (plot.x0 + plot.band(6) * (i as f32 + 0.5)) as i32,
            r.y + 80,
        )
    };
    t.pointer(Pointer::Down(at(1)));
    t.pointer(Pointer::Move(at(2)));
    t.pointer(Pointer::Move(at(4)));
    t.pointer(Pointer::Up(at(4)));
    assert_eq!(
        actions(&mut t),
        [
            ActionKind::Changed(1),
            ActionKind::Changed(2),
            ActionKind::Changed(4)
        ]
    );
    assert_eq!(t.custom_state(node, &BOX), Some(5));
}

#[test]
fn the_arrow_keys_step_along_the_points_wrap_round_and_escape_clears() {
    let (mut t, node) = tree(0);
    t.focus(node);
    t.key(Key::Right);
    assert_eq!(t.custom_state(node, &BOX), Some(1), "the first");
    t.key(Key::Right);
    assert_eq!(t.custom_state(node, &BOX), Some(2));
    t.key(Key::Left);
    t.key(Key::Left);
    assert_eq!(t.custom_state(node, &BOX), Some(6), "wraps to the last");
    t.key(Key::Right);
    assert_eq!(t.custom_state(node, &BOX), Some(1), "and round again");
    assert_eq!(actions(&mut t), [0, 1, 0, 5, 0].map(ActionKind::Changed));
    t.key(Key::Cancel);
    assert_eq!(t.custom_state(node, &BOX), Some(0), "escape clears it");
}

#[test]
fn a_gauge_cannot_be_chosen() {
    let (mut t, node) = tree(6);
    t.focus(node);
    t.key(Key::Right);
    tap(&mut t, node, 80, 70);
    assert_eq!(t.custom_state(node, &BOX), Some(0));
    assert!(actions(&mut t).is_empty());
}

#[test]
fn a_donut_tap_chooses_the_slice_and_the_centre_changes() {
    let (mut t, node) = tree(5);
    let before = ink(&mut t);
    let (cx, cy, r) = fusuma_charts::ring(W as f32, H as f32);
    // Just right of the top is the first slice.
    tap(&mut t, node, (cx + r * 0.2) as i32, (cy - r * 0.85) as i32);
    assert_eq!(t.custom_state(node, &BOX), Some(1));
    assert_ne!(ink(&mut t), before);
}

#[test]
fn a_larger_value_draws_a_longer_gauge_arc() {
    static LOW: [f32; 1] = [10.0];
    static HIGH: [f32; 1] = [95.0];
    static S1: [Series<'static>; 1] = [Series::new("", &LOW)];
    static S2: [Series<'static>; 1] = [Series::new("", &HIGH)];
    static TWO_GAUGES: Fixed = Fixed(&[Chart::new(Kind::Gauge, &S1), Chart::new(Kind::Gauge, &S2)]);
    static GB: ChartBox = ChartBox::new(&TWO_GAUGES);
    // The top of the arc is on the value when it is past the middle, and on the track when it is not.
    let mut tops = Vec::new();
    for id in 0..2u16 {
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        t.custom(
            Some(root),
            &GB,
            Show::of(id),
            Style::new()
                .width(Length::Fixed(W))
                .height(Length::Fixed(H)),
        )
        .unwrap();
        let mut s = fusuma_render_vello_cpu::new(W, H).unwrap();
        t.update(&s, &THEME, Rect::new(0, 0, W, H));
        s.clear(Color::BLACK).unwrap();
        t.paint(&mut s, &THEME).unwrap();
        let (cx, cy, r) = fusuma_charts::centered(W as f32, H as f32);
        let mid = r - r * 0.17 / 2.0 - 1.0;
        tops.push(s.pixel(cx as i32, (cy - mid) as i32).unwrap());
    }
    assert_eq!(tops[1], THEME.colors.primary);
    assert_ne!(tops[0], THEME.colors.primary);
}

#[test]
fn select_at_agrees_with_what_a_tap_does() {
    for (id, chart) in CHARTS.0.iter().enumerate() {
        let (mut t, node) = tree(id as u16);
        for (x, y) in [(40, 60), (160, 100), (280, 120), (10, 10)] {
            let expect = select_at(chart, W as f32, H as f32, x as f32, y as f32);
            tap(&mut t, node, x, y);
            let now = t.custom_state(node, &BOX).unwrap();
            assert_eq!(
                now,
                expect.map_or(0, |i| i as u32 + 1),
                "chart {id} at {x},{y}"
            );
            actions(&mut t);
        }
    }
}
