#![no_main]
//! A chart of any numbers (the ends of `f32`, not a number, no end, none at all) of any kind, at any size, is laid out, drawn,
//! tapped, dragged over and stepped through with the keys without a panic: what a chart shows came from outside.

use std::sync::Mutex;

use fusuma_charts::{
    Axis, Chart, ChartBox, Kind, Series, Show, Source, axis, format_exact, format_value, select_at,
};
use fusuma_render::{Point, Rect};
use fusuma_render_integer::{Embedded, Frame};
use fusuma_ui::{Key, Length, Pointer, Style, Theme, Tree};
use libfuzzer_sys::fuzz_target;

const KINDS: [Kind; 13] = [
    Kind::Line,
    Kind::Area,
    Kind::Bars,
    Kind::Stacked,
    Kind::Sparkline,
    Kind::Donut,
    Kind::Gauge,
    Kind::Pie,
    Kind::Rows,
    Kind::Histogram,
    Kind::Radar,
    Kind::Scatter,
    Kind::Heat,
];

/// Numbers a fuzzer would be long in finding by turning bits.
const ODD: [f32; 12] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    f32::MAX,
    f32::MIN,
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MIN_POSITIVE,
    1e-40,
    16_777_217.0,
];

const NAMES: [&str; 4] = ["Mon", "", "A name that is long enough to be cut", "é"];

/// What the chart of this run is made of.
struct Case {
    kind: Kind,
    flags: u8,
    bins: u8,
    range: (f32, f32),
    marks: (f32, f32),
    first: Vec<f32>,
    second: Vec<f32>,
}

static CASE: Mutex<Option<Case>> = Mutex::new(None);

struct Live;

impl Source for Live {
    fn with(&self, id: u16, f: &mut dyn FnMut(&Chart<'_>)) {
        if id != 0 {
            return;
        }
        let guard = CASE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(case) = guard.as_ref() else { return };
        let both = [
            Series::new("a", &case.first),
            Series::new("b", &case.second),
        ];
        let series = if case.flags & 1 == 0 {
            &both[..]
        } else {
            &both[..1]
        };
        let mut chart = Chart::new(case.kind, series)
            .smooth(case.flags & 2 != 0)
            .bins(case.bins);
        if case.flags & 4 != 0 {
            chart = chart.range(case.range.0, case.range.1);
        }
        if case.flags & 8 != 0 {
            chart = chart.thresholds(case.marks.0, case.marks.1);
        }
        if case.flags & 16 != 0 {
            chart = chart.labels(&NAMES).unit("kW");
        }
        f(&chart.log(case.flags & 32 != 0));
    }
}

static BOX: ChartBox = ChartBox::new(&Live);

/// A number from four bytes: one of the odd ones one time in eight, otherwise the bits as they come.
fn number(b: &[u8]) -> f32 {
    if b[0] & 7 == 0 {
        ODD[usize::from(b[1]) % ODD.len()]
    } else {
        f32::from_bits(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

fuzz_target!(|data: &[u8]| {
    if data.len() < 24 {
        return;
    }
    let (head, rest) = data.split_at(24);
    let numbers: Vec<f32> = rest
        .as_chunks::<4>()
        .0
        .iter()
        .take(96)
        .map(|b| number(b))
        .collect();
    let cut = usize::from(head[3]) % (numbers.len() + 1);
    let range = (number(&head[4..8]), number(&head[8..12]));
    let marks = (number(&head[12..16]), number(&head[16..20]));
    let (w, h) = (1 + u32::from(head[20]) * 2, 1 + u32::from(head[21]));
    // The small parts by themselves.
    let a = axis(range.0, range.1, u32::from(head[22]));
    assert!(
        a.ticks() >= 1 && a.lo.is_finite() && a.hi.is_finite(),
        "{a:?}"
    );
    let by_hand = Axis {
        lo: range.0,
        hi: range.1,
        step: marks.0,
        log: head[22] % 2 == 0,
    };
    let n = by_hand.ticks();
    let _ = by_hand.tick(n - 1);
    let _ = by_hand.unit(marks.1);
    let _ = format_value(range.0, range.1);
    let _ = format_exact(range.0);
    *CASE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Case {
        kind: KINDS[usize::from(head[0]) % KINDS.len()],
        flags: head[1],
        bins: head[2],
        range,
        marks,
        first: numbers[..cut].to_vec(),
        second: numbers[cut..].to_vec(),
    });
    Live.with(0, &mut |c| {
        let _ = select_at(c, range.0, range.1, marks.0, marks.1);
        let _ = select_at(c, w as f32, h as f32, f32::from(head[23]), 3.0);
        let _ = c.histogram();
        let _ = c.value_axis();
        let _ = c.x_axis();
    });
    let mut tree = Tree::<4>::new();
    let Ok(root) = tree.column(None, Style::new()) else {
        return;
    };
    let style = Style::new()
        .width(Length::Fixed(w))
        .height(Length::Fixed(h));
    let Ok(node) = tree.custom(Some(root), &BOX, Show::of(0), style) else {
        return;
    };
    let Some(frame) = Frame::new(w as u16, h as u16, vec![0u16; (w * h) as usize]) else {
        return;
    };
    let mut r = Embedded::new(frame);
    let screen = Rect::new(0, 0, w, h);
    tree.update(&r, &Theme::DARK, screen);
    let _ = tree.paint(&mut r, &Theme::DARK);
    let at = Point::new(
        i32::from(head[23]) * 2 % w as i32,
        i32::from(head[22]) % h as i32,
    );
    tree.pointer(Pointer::Down(at));
    tree.pointer(Pointer::Move(Point::new(at.x + 5, at.y)));
    tree.pointer(Pointer::Up(at));
    tree.update(&r, &Theme::DARK, screen);
    let _ = tree.paint(&mut r, &Theme::DARK);
    tree.focus(node);
    for key in [
        Key::Right,
        Key::Right,
        Key::Left,
        Key::Left,
        Key::Left,
        Key::Cancel,
    ] {
        tree.key(key);
        tree.update(&r, &Theme::DARK, screen);
        let _ = tree.paint(&mut r, &Theme::DARK);
    }
});
