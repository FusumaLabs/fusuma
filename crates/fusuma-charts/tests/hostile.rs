//! Numbers no one means to chart (the ends of `f32`, not a number, no end) draw something, or nothing, and never panic or hang:
//! a chart shows what came from outside (a sensor, a file), so its data is not to be trusted.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_charts::{Chart, ChartBox, Fixed, Kind, Series, Show, select_at};
use fusuma_render::Rect;
use fusuma_render_integer::{Embedded, Frame};
use fusuma_ui::{Key, Length, Pointer, Style, Theme, Tree};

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

fn sets() -> Vec<(&'static str, Vec<f32>)> {
    vec![
        ("ends", vec![f32::MAX, -f32::MAX, 0.0, 1.0]),
        ("large", vec![3e38, 1e38, 2e38]),
        ("not a number", vec![f32::NAN, f32::NAN]),
        ("no end", vec![f32::INFINITY, f32::NEG_INFINITY, 1.0]),
        ("tiny", vec![1e-40, 2e-40, 0.0]),
        ("close", vec![16_777_216.0, 16_777_218.0, 16_777_217.0]),
        ("large and close", vec![1e30, 1.000_001e30]),
        ("below zero", vec![-5.0, -1e20, -3.0]),
        ("none", vec![]),
        ("one", vec![f32::MAX]),
        ("mixed", vec![1e-30, 1e30, -1e30, f32::NAN, 5.0]),
    ]
}

/// Draws `chart` at three sizes on both renderers, with a tap, a drag and keys.
fn exercise(chart: Chart<'static>) {
    let _ = select_at(&chart, 320.0, 200.0, 100.0, 100.0);
    let list: &'static [Chart<'static>] = Box::leak(Box::new([chart]));
    let charts: &'static Fixed = Box::leak(Box::new(Fixed(list)));
    let widget: &'static ChartBox = Box::leak(Box::new(ChartBox::new(charts)));
    for (w, h) in [(320u32, 200u32), (5, 5), (2000, 30)] {
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        let style = Style::new()
            .width(Length::Fixed(w))
            .height(Length::Fixed(h));
        let node = t.custom(Some(root), widget, Show::of(0), style).unwrap();
        let mut r = fusuma_render_vello_cpu::new(w, h).unwrap();
        t.update(&r, &Theme::DARK, Rect::new(0, 0, w, h));
        t.paint(&mut r, &Theme::DARK).unwrap();
        let p = fusuma_render::Point::new(w as i32 / 2, h as i32 / 2);
        t.pointer(Pointer::Down(p));
        t.pointer(Pointer::Move(fusuma_render::Point::new(p.x + 3, p.y)));
        t.pointer(Pointer::Up(p));
        t.focus(node);
        t.key(Key::Right);
        t.key(Key::Left);
        t.update(&r, &Theme::DARK, Rect::new(0, 0, w, h));
        t.paint(&mut r, &Theme::DARK).unwrap();
        let frame = Frame::new(w as u16, h as u16, vec![0u16; (w * h) as usize]).unwrap();
        let mut r = Embedded::new(frame);
        t.update(&r, &Theme::DARK, Rect::new(0, 0, w, h));
        // The integer renderer may refuse a path (too many edges); it must not panic.
        let _ = t.paint(&mut r, &Theme::DARK);
    }
}

#[test]
fn every_kind_of_chart_takes_numbers_at_the_ends_of_f32() {
    let mut bad = Vec::new();
    for (name, values) in sets() {
        let values: &'static [f32] = Box::leak(values.into_boxed_slice());
        let series: &'static [Series<'static>] = Box::leak(Box::new([
            Series::new("a", values),
            Series::new("b", values),
        ]));
        for kind in KINDS {
            for variant in 0..5 {
                // 3 and 4: the same, on a logarithmic axis.
                let chart = Chart::new(kind, series)
                    .smooth(variant == 1)
                    .log(variant >= 3);
                let chart = if variant == 2 || variant == 4 {
                    chart
                        .range(-f32::MAX, f32::MAX)
                        .bins(255)
                        .thresholds(f32::NAN, f32::MAX)
                } else {
                    chart
                };
                let start = std::time::Instant::now();
                if std::panic::catch_unwind(move || exercise(chart)).is_err() {
                    bad.push(format!("{name}, {kind:?}, variant {variant}: panicked"));
                }
                if start.elapsed().as_secs() >= 5 {
                    bad.push(format!("{name}, {kind:?}, variant {variant}: slow"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of them: {bad:#?}", bad.len());
}
