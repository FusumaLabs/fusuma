//! Drawing a chart on a canvas.

use fusuma_render::{Align, Color, PathCmd, Point, Rect, TextStyle};
use fusuma_ui::{Canvas, Theme, mix};

use crate::geom::{self, CHAR, FONT, Plot};
use crate::model::{Chart, Kind};
use crate::scale::{format_exact, format_value};

/// The colours a chart is drawn in, taken from the theme so a chart looks like what is around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    /// Values and titles.
    pub text: Color,
    /// Labels and the legend.
    pub muted: Color,
    /// Grid lines.
    pub grid: Color,
    /// Axis lines, and the line that marks the chosen point.
    pub strong: Color,
    /// The background of a card the chart sits on (the ring round a dot).
    pub surface: Color,
    /// The background of a tooltip.
    pub raised: Color,
    /// Tracks and empty cells: the card's colour with a little of the outline in it.
    pub track: Color,
    /// The colour of series 0, 1, 2 ... (after the last it starts again).
    pub series: [Color; 6],
}

impl Ink {
    /// The ink of `theme`: the brand colour first, then the four tones, then a quiet one.
    #[must_use]
    pub fn of(theme: &Theme) -> Self {
        let c = &theme.colors;
        Self {
            text: c.text,
            muted: c.text_muted,
            grid: c.border,
            strong: c.border_strong,
            surface: c.surface,
            raised: c.surface_raised,
            track: mix(c.surface, c.border_strong, 380),
            series: [
                c.primary,
                c.info,
                c.success,
                c.warning,
                c.danger,
                c.text_muted,
            ],
        }
    }

    /// The colour of series `i`.
    #[must_use]
    pub fn of_series(&self, i: usize) -> Color {
        self.series[i % self.series.len()]
    }
}

fn pt(x: f32, y: f32) -> Point {
    Point::new(x.round() as i32, y.round() as i32)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(
        x.round() as i32,
        y.round() as i32,
        w.round().max(0.0) as u32,
        h.round().max(0.0) as u32,
    )
}

fn style(size: f32, color: Color, align: Align) -> TextStyle {
    TextStyle {
        align,
        ..TextStyle::new(size.round() as u32, color)
    }
}

fn write(c: &mut dyn Canvas, s: &str, x: f32, y: f32, size: f32, color: Color, align: Align) {
    c.draw_text(s, pt(x, y), &style(size, color, align));
}

fn width_of(c: &dyn Canvas, s: &str) -> f32 {
    c.measure_text(s, &style(FONT, Color::BLACK, Align::Left)).w as f32
}

fn hline(c: &mut dyn Canvas, x0: f32, x1: f32, y: f32, color: Color) {
    let y = y.round();
    c.stroke_path(
        &[PathCmd::MoveTo(pt(x0, y)), PathCmd::LineTo(pt(x1, y))],
        1,
        color,
    );
}

fn vline(c: &mut dyn Canvas, x: f32, y0: f32, y1: f32, color: Color) {
    let x = x.round();
    c.stroke_path(
        &[PathCmd::MoveTo(pt(x, y0)), PathCmd::LineTo(pt(x, y1))],
        1,
        color,
    );
}

/// A line through `pts`, straight or as a curve that does not overshoot the points.
#[must_use]
pub fn curve(pts: &[(f32, f32)], smooth: bool) -> Vec<PathCmd> {
    let mut out = Vec::with_capacity(pts.len() + 1);
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i == 0 {
            out.push(PathCmd::MoveTo(pt(x, y)));
        } else if !smooth || pts.len() < 3 {
            out.push(PathCmd::LineTo(pt(x, y)));
        } else {
            let p1 = pts[i - 1];
            let p0 = if i >= 2 { pts[i - 2] } else { p1 };
            let p3 = pts.get(i + 1).copied().unwrap_or((x, y));
            let (lo, hi) = (p1.1.min(y), p1.1.max(y));
            let c1 = (
                p1.0 + (x - p0.0) / 6.0,
                (p1.1 + (y - p0.1) / 6.0).clamp(lo, hi),
            );
            let c2 = (
                x - (p3.0 - p1.0) / 6.0,
                (y - (p3.1 - p1.1) / 6.0).clamp(lo, hi),
            );
            out.push(PathCmd::CubicTo(pt(c1.0, c1.1), pt(c2.0, c2.1), pt(x, y)));
        }
    }
    out
}

/// A curve of points on a circle: from the angle `a0` to `a1` (radians, clockwise from the right) at radius `r`.
#[must_use]
pub fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<PathCmd> {
    let steps = (((a1 - a0).abs() / 0.06).ceil() as usize).clamp(1, 120);
    (0..=steps)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / steps as f32;
            let p = pt(cx + r * a.cos(), cy + r * a.sin());
            if i == 0 {
                PathCmd::MoveTo(p)
            } else {
                PathCmd::LineTo(p)
            }
        })
        .collect()
}

/// Draws `chart` over the whole canvas, with `selected` (a point, a slice, a cell) marked and described.
pub fn draw(canvas: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, selected: Option<usize>) {
    let size = canvas.size();
    let (w, h) = (size.w as f32, size.h as f32);
    if w < 4.0 || h < 4.0 {
        return;
    }
    let sel = selected.filter(|i| *i < chart.selectable());
    match chart.kind {
        Kind::Line | Kind::Area => lines(canvas, chart, ink, sel, w, h),
        Kind::Sparkline => spark(canvas, chart, ink, w, h),
        Kind::Bars | Kind::Stacked => bars(canvas, chart, ink, sel, w, h),
        Kind::Donut => donut(canvas, chart, ink, sel, w, h),
        Kind::Gauge => gauge(canvas, chart, ink, w, h),
        Kind::Scatter => scatter(canvas, chart, ink, sel, w, h),
        Kind::Heat => heat(canvas, chart, ink, sel, w, h),
    }
}

fn legend(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, p: &Plot) {
    if !geom::has_legend(chart) {
        return;
    }
    let mut x = p.x0;
    for (i, s) in chart.series.iter().enumerate() {
        c.fill_circle(pt(x + 4.0, 10.0), 4, ink.of_series(i));
        write(c, s.name, x + 13.0, 3.0, FONT, ink.muted, Align::Left);
        x += 13.0 + width_of(c, s.name) + 16.0;
    }
}

fn grid_y(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, p: &Plot) {
    for i in 0..p.y.ticks() {
        let v = p.y.tick(i);
        let y = p.at_y(v);
        let line = if v == 0.0 && p.y.lo < 0.0 {
            ink.strong
        } else {
            ink.grid
        };
        hline(c, p.x0, p.x1, y, line);
        let label = format_value(v, p.y.step);
        write(
            c,
            &label,
            p.x0 - 6.0,
            y - FONT / 2.0 - 1.0,
            FONT,
            ink.muted,
            Align::Right,
        );
    }
    let _ = chart;
}

/// Names under the x axis, thinned out so they do not run into each other.
fn labels_x(
    c: &mut dyn Canvas,
    chart: &Chart<'_>,
    ink: &Ink,
    p: &Plot,
    centres: &dyn Fn(usize) -> f32,
    n: usize,
) {
    if chart.labels.is_empty() || n == 0 {
        return;
    }
    let widest = chart
        .labels
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(1) as f32
        * CHAR
        + 8.0;
    let room = if n > 1 {
        (centres(1) - centres(0)).abs().max(1.0)
    } else {
        p.w()
    };
    let every = (widest / room).ceil().max(1.0) as usize;
    for i in (0..n).step_by(every) {
        if let Some(l) = chart.labels.get(i) {
            write(c, l, centres(i), p.y1 + 6.0, FONT, ink.muted, Align::Center);
        }
    }
}

fn tooltip(
    c: &mut dyn Canvas,
    ink: &Ink,
    at_x: f32,
    top: f32,
    title: &str,
    rows: &[(Color, String, String)],
) {
    let size = c.size();
    let pad = 8.0;
    let mut inner = width_of(c, title);
    for (_, name, value) in rows {
        let mut line = width_of(c, value) + 14.0;
        if !name.is_empty() {
            line += width_of(c, name) + 12.0;
        }
        inner = inner.max(line);
    }
    let row_h = FONT + 5.0;
    let head = if title.is_empty() { 0.0 } else { row_h };
    let (bw, bh) = (
        inner + pad * 2.0,
        head + row_h * rows.len() as f32 + pad * 2.0 - 3.0,
    );
    let mut x = at_x + 12.0;
    if x + bw > size.w as f32 - 2.0 {
        x = at_x - bw - 12.0;
    }
    let x = x.clamp(2.0, (size.w as f32 - bw - 2.0).max(2.0));
    let y = top.clamp(2.0, (size.h as f32 - bh - 2.0).max(2.0));
    let r = rect(x, y, bw, bh);
    c.fill_rect(r, 6, ink.raised);
    c.stroke_rect(r, 6, 1, ink.strong);
    let mut ty = y + pad - 1.0;
    if !title.is_empty() {
        write(c, title, x + pad, ty, FONT, ink.muted, Align::Left);
        ty += row_h;
    }
    for (color, name, value) in rows {
        c.fill_circle(pt(x + pad + 3.0, ty + FONT / 2.0 + 1.0), 3, *color);
        let mut tx = x + pad + 14.0;
        if !name.is_empty() {
            write(c, name, tx, ty, FONT, ink.text, Align::Left);
            tx += width_of(c, name) + 12.0;
        }
        write(c, value, tx, ty, FONT, ink.text, Align::Left);
        ty += row_h;
    }
}

fn with_unit(chart: &Chart<'_>, v: f32) -> String {
    format!("{}{}", format_exact(v), chart.unit)
}

fn label_of(chart: &Chart<'_>, i: usize) -> String {
    chart
        .labels
        .get(i)
        .map_or_else(|| format!("{}", i + 1), |l| (*l).to_string())
}

fn points_of(chart: &Chart<'_>, p: &Plot, s: usize, n: usize) -> Vec<(f32, f32)> {
    (0..n)
        .filter_map(|i| chart.value(s, i).map(|v| (p.point_x(i, n), p.at_y(v))))
        .collect()
}

fn lines(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    let n = chart.points();
    legend(c, chart, ink, &p);
    grid_y(c, chart, ink, &p);
    labels_x(c, chart, ink, &p, &|i| p.point_x(i, n), n);
    c.save();
    c.clip(rect(p.x0 - 4.0, p.y0 - 4.0, p.w() + 8.0, p.h() + 8.0));
    let base = p.at_y(0.0f32.clamp(p.y.lo, p.y.hi));
    for (s, _) in chart.series.iter().enumerate() {
        let pts = points_of(chart, &p, s, n);
        if pts.is_empty() {
            continue;
        }
        let color = ink.of_series(s);
        let path = curve(&pts, chart.smooth);
        if chart.kind == Kind::Area && pts.len() > 1 {
            let mut fill = path.clone();
            fill.push(PathCmd::LineTo(pt(pts[pts.len() - 1].0, base)));
            fill.push(PathCmd::LineTo(pt(pts[0].0, base)));
            fill.push(PathCmd::Close);
            c.fill_path(
                &fill,
                color.with_alpha(if chart.series.len() > 1 { 46 } else { 64 }),
            );
        }
        c.stroke_path(&path, 2, color);
        if n <= 16 {
            for &(x, y) in &pts {
                c.fill_circle(pt(x, y), 4, ink.surface);
                c.fill_circle(pt(x, y), 3, color);
            }
        }
    }
    c.restore();
    if let Some(i) = sel {
        let x = p.point_x(i, n);
        vline(c, x, p.y0, p.y1, ink.strong);
        let mut rows = Vec::new();
        for (s, series) in chart.series.iter().enumerate() {
            if let Some(v) = chart.value(s, i) {
                let (y, color) = (p.at_y(v), ink.of_series(s));
                c.fill_circle(pt(x, y), 6, ink.surface);
                c.fill_circle(pt(x, y), 4, color);
                rows.push((
                    color,
                    if chart.series.len() > 1 {
                        series.name.to_string()
                    } else {
                        String::new()
                    },
                    with_unit(chart, v),
                ));
            }
        }
        tooltip(c, ink, x, p.y0, &label_of(chart, i), &rows);
    }
}

fn spark(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    let n = chart.points();
    let pts = points_of(chart, &p, 0, n);
    if pts.is_empty() {
        return;
    }
    let color = ink.of_series(0);
    let path = curve(&pts, chart.smooth);
    if pts.len() > 1 {
        let mut fill = path.clone();
        fill.push(PathCmd::LineTo(pt(pts[pts.len() - 1].0, p.y1)));
        fill.push(PathCmd::LineTo(pt(pts[0].0, p.y1)));
        fill.push(PathCmd::Close);
        c.fill_path(&fill, color.with_alpha(40));
    }
    c.stroke_path(&path, 2, color);
    let (x, y) = pts[pts.len() - 1];
    c.fill_circle(pt(x, y), 4, ink.surface);
    c.fill_circle(pt(x, y), 3, color);
}

fn bars(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    let n = chart.points();
    legend(c, chart, ink, &p);
    grid_y(c, chart, ink, &p);
    let band = p.band(n);
    labels_x(c, chart, ink, &p, &|i| p.x0 + band * (i as f32 + 0.5), n);
    let k = chart.series.len().max(1);
    let stacked = chart.kind == Kind::Stacked;
    let group = band * if stacked { 0.6 } else { 0.72 };
    for i in 0..n {
        let dim = sel.is_some_and(|s| s != i);
        let left = p.x0 + band * i as f32 + (band - group) / 2.0;
        let (mut up, mut down) = (0.0f32, 0.0f32);
        for s in 0..chart.series.len() {
            let Some(v) = chart.value(s, i) else { continue };
            let color = if dim {
                ink.of_series(s).with_alpha(110)
            } else {
                ink.of_series(s)
            };
            let (x, bw) = if stacked {
                (left, group)
            } else {
                let each = (group - 3.0 * (k as f32 - 1.0)) / k as f32;
                (left + (each + 3.0) * s as f32, each)
            };
            let (from, to) = if stacked {
                let from = if v >= 0.0 { up } else { down };
                if v >= 0.0 {
                    up += v
                } else {
                    down += v
                }
                (from, from + v)
            } else {
                (0.0, v)
            };
            let (y_a, y_b) = (
                p.at_y(from.clamp(p.y.lo, p.y.hi)),
                p.at_y(to.clamp(p.y.lo, p.y.hi)),
            );
            let (top, bottom) = (y_a.min(y_b), y_a.max(y_b));
            let height = (bottom - top).max(if v == 0.0 { 0.0 } else { 2.0 });
            let radius = if stacked {
                2
            } else {
                (bw / 2.0).min(5.0) as u32
            };
            let gap = if stacked { 1.0 } else { 0.0 };
            c.fill_rect(
                rect(x, top + gap / 2.0, bw, (height - gap).max(1.0)),
                radius,
                color,
            );
        }
    }
    if let Some(i) = sel {
        let x = p.x0 + band * (i as f32 + 0.5);
        let mut rows = Vec::new();
        for (s, series) in chart.series.iter().enumerate() {
            if let Some(v) = chart.value(s, i) {
                rows.push((
                    ink.of_series(s),
                    if chart.series.len() > 1 {
                        series.name.to_string()
                    } else {
                        String::new()
                    },
                    with_unit(chart, v),
                ));
            }
        }
        if chart.kind == Kind::Stacked && chart.series.len() > 1 {
            let total: f32 = (0..chart.series.len())
                .filter_map(|s| chart.value(s, i))
                .sum();
            rows.push((ink.muted, "Total".to_string(), with_unit(chart, total)));
        }
        tooltip(c, ink, x, p.y0, &label_of(chart, i), &rows);
    }
}

/// The parts of a donut with their names and values, for the legend and the centre.
fn parts(chart: &Chart<'_>) -> Vec<(String, f32)> {
    let values = chart.series.first().map_or(&[][..], |s| s.values);
    values
        .iter()
        .enumerate()
        .map(|(i, v)| (label_of(chart, i), if v.is_finite() { *v } else { 0.0 }))
        .collect()
}

fn donut(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let (cx, cy, r) = geom::ring(w, h);
    let values = chart.series.first().map_or(&[][..], |s| s.values);
    let spans = geom::slices(values);
    let thick = (r * 0.3).max(3.0);
    let gap = if spans.iter().filter(|(a, b)| b > a).count() > 1 {
        0.02
    } else {
        0.0
    };
    let tau = core::f32::consts::TAU;
    let start = -core::f32::consts::FRAC_PI_2;
    c.stroke_path(
        &arc(cx, cy, r - thick / 2.0, 0.0, tau * 0.9999),
        thick.round() as u32,
        ink.track,
    );
    for (i, (a, b)) in spans.iter().enumerate() {
        if b <= a {
            continue;
        }
        let on = sel == Some(i);
        let t = if on { thick + 6.0 } else { thick };
        let color = if sel.is_some() && !on {
            ink.of_series(i).with_alpha(120)
        } else {
            ink.of_series(i)
        };
        let (a0, a1) = (start + tau * (a + gap / 2.0), start + tau * (b - gap / 2.0));
        if a1 > a0 {
            c.stroke_path(
                &arc(cx, cy, r - t / 2.0 + if on { 3.0 } else { 0.0 }, a0, a1),
                t.round() as u32,
                color,
            );
        }
    }
    let all = parts(chart);
    let total: f32 = all.iter().map(|(_, v)| v.max(0.0)).sum();
    let (big, small) = match sel.and_then(|i| all.get(i).map(|p| (i, p))) {
        Some((_, (name, v))) => (with_unit(chart, *v), name.clone()),
        None => (with_unit(chart, total), String::from("Total")),
    };
    let size = (r * 0.42).clamp(11.0, 26.0);
    write(c, &big, cx, cy - size * 0.75, size, ink.text, Align::Center);
    if r > 36.0 {
        write(
            c,
            &small,
            cx,
            cy + size * 0.3,
            FONT,
            ink.muted,
            Align::Center,
        );
    }
    if geom::wide(w, h) {
        let x = h + 14.0;
        let row = FONT + 9.0;
        let top = (h - row * all.len() as f32) / 2.0;
        let name_w = all.iter().map(|(n, _)| width_of(c, n)).fold(0.0, f32::max);
        for (i, (name, v)) in all.iter().enumerate() {
            let y = top.max(2.0) + row * i as f32;
            if y + row > h + 1.0 {
                break;
            }
            let color = if sel.is_some() && sel != Some(i) {
                ink.muted
            } else {
                ink.text
            };
            c.fill_circle(pt(x + 4.0, y + FONT / 2.0 + 1.0), 4, ink.of_series(i));
            write(c, name, x + 14.0, y, FONT, color, Align::Left);
            let share = if total > 0.0 { v / total * 100.0 } else { 0.0 };
            let at = (x + 14.0 + name_w + 14.0).min(w - 4.0);
            write(
                c,
                &format!("{}%", share.round() as i32),
                at,
                y,
                FONT,
                ink.muted,
                Align::Left,
            );
        }
    }
}

fn gauge(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, w: f32, h: f32) {
    let (cx, cy, r) = geom::centered(w, h);
    let max = chart.max.unwrap_or(100.0);
    let min = chart.min.unwrap_or(0.0);
    let v = chart.value(0, 0).unwrap_or(min);
    let frac = if max > min {
        ((v - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thick = (r * 0.17).max(3.0);
    let mid = r - thick / 2.0 - 1.0;
    let (a0, sweep) = (core::f32::consts::PI * 0.75, core::f32::consts::PI * 1.5);
    c.stroke_path(
        &arc(cx, cy, mid, a0, a0 + sweep),
        thick.round() as u32,
        ink.track,
    );
    if frac > 0.0 {
        c.stroke_path(
            &arc(cx, cy, mid, a0, a0 + sweep * frac),
            thick.round() as u32,
            ink.of_series(0),
        );
        // A dot at the end of the value, so a small value can be seen.
        let a = a0 + sweep * frac;
        c.fill_circle(
            pt(cx + mid * a.cos(), cy + mid * a.sin()),
            (thick / 2.0 + 2.0) as u32,
            ink.surface,
        );
        c.fill_circle(
            pt(cx + mid * a.cos(), cy + mid * a.sin()),
            (thick / 2.0) as u32,
            ink.of_series(0),
        );
    }
    let size = (r * 0.5).clamp(12.0, 34.0);
    write(
        c,
        &with_unit(chart, v),
        cx,
        cy - size * 0.6,
        size,
        ink.text,
        Align::Center,
    );
    let name = chart
        .labels
        .first()
        .copied()
        .or_else(|| chart.series.first().map(|s| s.name));
    if let Some(name) = name.filter(|n| !n.is_empty() && r > 40.0) {
        write(
            c,
            name,
            cx,
            cy + size * 0.45,
            FONT,
            ink.muted,
            Align::Center,
        );
    }
    if r > 52.0 {
        let end = mid * 0.72;
        let ey = cy + mid * 0.86;
        write(
            c,
            &format_value(min, 1.0),
            cx - end,
            ey,
            FONT - 1.0,
            ink.muted,
            Align::Center,
        );
        write(
            c,
            &format_value(max, 1.0),
            cx + end,
            ey,
            FONT - 1.0,
            ink.muted,
            Align::Center,
        );
    }
}

fn scatter(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    legend(c, chart, ink, &p);
    grid_y(c, chart, ink, &p);
    for i in 0..p.x.ticks() {
        let v = p.x.tick(i);
        let x = p.at_x(v);
        vline(c, x, p.y0, p.y1, ink.grid);
        write(
            c,
            &format_value(v, p.x.step),
            x,
            p.y1 + 6.0,
            FONT,
            ink.muted,
            Align::Center,
        );
    }
    c.save();
    c.clip(rect(p.x0 - 6.0, p.y0 - 6.0, p.w() + 12.0, p.h() + 12.0));
    let mut flat = 0;
    let mut chosen = None;
    for (s, series) in chart.series.iter().enumerate() {
        for pair in series.values.as_chunks::<2>().0 {
            let (x, y) = (p.at_x(pair[0]), p.at_y(pair[1]));
            if sel == Some(flat) {
                chosen = Some((s, x, y, pair[0], pair[1]));
            } else {
                c.fill_circle(
                    pt(x, y),
                    5,
                    ink.of_series(s)
                        .with_alpha(if sel.is_some() { 110 } else { 200 }),
                );
            }
            flat += 1;
        }
    }
    c.restore();
    if let Some((s, x, y, vx, vy)) = chosen {
        c.fill_circle(pt(x, y), 8, ink.surface);
        c.fill_circle(pt(x, y), 6, ink.of_series(s));
        let name = if chart.series.len() > 1 {
            chart.series[s].name.to_string()
        } else {
            String::new()
        };
        let value = format!("{}, {}", format_exact(vx), with_unit(chart, vy));
        tooltip(c, ink, x, y - 24.0, "", &[(ink.of_series(s), name, value)]);
    }
}

fn heat(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    let (rows, cols) = (chart.series.len(), chart.points());
    if rows == 0 || cols == 0 {
        return;
    }
    let lo = chart.min.unwrap_or_else(|| chart.value_axis().lo.min(0.0));
    let hi = chart.max.unwrap_or_else(|| chart.value_axis().hi);
    let (cw, ch) = (p.w() / cols as f32, p.h() / rows as f32);
    let gap = if cw.min(ch) > 14.0 { 3.0 } else { 1.0 };
    for (r, series) in chart.series.iter().enumerate() {
        write(
            c,
            series.name,
            p.x0 - 6.0,
            p.y0 + ch * (r as f32 + 0.5) - FONT / 2.0 - 1.0,
            FONT,
            ink.muted,
            Align::Right,
        );
        for col in 0..cols {
            let t = chart.value(r, col).map_or(0.0, |v| {
                if hi > lo {
                    ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            });
            let color = mix(ink.track, ink.of_series(0), (t * 1000.0) as u32);
            let cell = rect(
                p.x0 + cw * col as f32 + gap / 2.0,
                p.y0 + ch * r as f32 + gap / 2.0,
                cw - gap,
                ch - gap,
            );
            c.fill_rect(cell, 3, color);
            if sel == Some(r * cols + col) {
                c.stroke_rect(cell, 3, 2, ink.text);
            }
        }
    }
    labels_x(c, chart, ink, &p, &|i| p.x0 + cw * (i as f32 + 0.5), cols);
    if let Some(i) = sel {
        let (r, col) = (i / cols, i % cols);
        if let Some(v) = chart.value(r, col) {
            let x = p.x0 + cw * (col as f32 + 0.5);
            let title = format!("{} · {}", chart.series[r].name, label_of(chart, col));
            tooltip(
                c,
                ink,
                x,
                p.y0 + ch * r as f32 - 6.0,
                &title,
                &[(ink.of_series(0), String::new(), with_unit(chart, v))],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_has_one_command_per_point_and_stays_between_neighbours() {
        let pts = [(0.0, 10.0), (10.0, 50.0), (20.0, 10.0), (30.0, 40.0)];
        let straight = curve(&pts, false);
        assert_eq!(straight.len(), 4);
        assert!(matches!(straight[0], PathCmd::MoveTo(_)));
        assert!(
            straight[1..]
                .iter()
                .all(|c| matches!(c, PathCmd::LineTo(_)))
        );
        let smooth = curve(&pts, true);
        assert_eq!(smooth.len(), 4);
        for (i, cmd) in smooth.iter().enumerate().skip(1) {
            let PathCmd::CubicTo(a, b, _) = cmd else {
                panic!("a curve")
            };
            let (lo, hi) = (
                pts[i - 1].1.min(pts[i].1) as i32,
                pts[i - 1].1.max(pts[i].1) as i32,
            );
            assert!(
                a.y >= lo && a.y <= hi && b.y >= lo && b.y <= hi,
                "no overshoot at {i}"
            );
        }
        // Two points are a line whatever was asked.
        assert!(matches!(curve(&pts[..2], true)[1], PathCmd::LineTo(_)));
        assert!(curve(&[], true).is_empty());
    }

    #[test]
    fn an_arc_starts_at_the_angle_and_ends_at_the_other() {
        let a = arc(100.0, 100.0, 50.0, 0.0, core::f32::consts::PI);
        let (PathCmd::MoveTo(first), PathCmd::LineTo(last)) = (a[0], a[a.len() - 1]) else {
            panic!("a line");
        };
        assert_eq!((first.x, first.y), (150, 100));
        assert_eq!((last.x, last.y), (50, 100));
        assert!(a.len() > 10);
        // Every point is on the circle.
        for cmd in &a {
            let (PathCmd::MoveTo(p) | PathCmd::LineTo(p)) = cmd else {
                panic!()
            };
            let d = (((p.x - 100).pow(2) + (p.y - 100).pow(2)) as f32).sqrt();
            assert!((d - 50.0).abs() < 1.0);
        }
    }

    #[test]
    fn series_take_the_theme_colours_in_turn() {
        let ink = Ink::of(&Theme::DARK);
        assert_eq!(ink.of_series(0), Theme::DARK.colors.primary);
        assert_eq!(ink.of_series(6), ink.of_series(0));
        assert_ne!(ink.of_series(1), ink.of_series(2));
    }
}
