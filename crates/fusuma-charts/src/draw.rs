//! Drawing a chart on a canvas.

use fusuma_render::effects::Gradient;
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

// Grid and selection rules are pixel areas with square ends, not stroked chart data.
// Include both rounded endpoints, matching the old path's pixel-centre coordinates.
fn hline(c: &mut dyn Canvas, x0: f32, x1: f32, y: f32, thickness: u32, color: Color) {
    let (a, b) = (pt(x0, y), pt(x1, y));
    // Sumie's existing unstylized path draws nothing for a zero-length segment.
    if a.x == b.x {
        return;
    }
    c.fill_rect(
        Rect::new(
            a.x.min(b.x),
            a.y,
            a.x.abs_diff(b.x).saturating_add(1),
            thickness,
        ),
        0,
        color,
    );
}

fn vline(c: &mut dyn Canvas, x: f32, y0: f32, y1: f32, thickness: u32, color: Color) {
    let (a, b) = (pt(x, y0), pt(x, y1));
    if a.y == b.y {
        return;
    }
    c.fill_rect(
        Rect::new(
            a.x,
            a.y.min(b.y),
            thickness,
            a.y.abs_diff(b.y).saturating_add(1),
        ),
        0,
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
        Kind::Donut => ring_chart(canvas, chart, ink, sel, w, h, false),
        Kind::Pie => ring_chart(canvas, chart, ink, sel, w, h, true),
        Kind::Rows => rows(canvas, chart, ink, sel, w, h),
        Kind::Histogram => histogram(canvas, chart, ink, sel, w, h),
        Kind::Radar => radar(canvas, chart, ink, sel, w, h),
        Kind::Gauge => gauge(canvas, chart, ink, w, h),
        Kind::Scatter => scatter(canvas, chart, ink, sel, w, h),
        Kind::Heat => heat(canvas, chart, ink, sel, w, h),
    }
}

/// How much of a path one stroke may hold: a line counts one, a curve three. sumie on a chip flattens a path into a fixed
/// number of edges, and a long or sharply bending one would not fit.
const PIECE: usize = 16;

/// Strokes `path` in pieces the renderer of a chip can take, with a round dot where one ends and the next begins.
fn stroke(c: &mut dyn Canvas, path: &[PathCmd], width: u32, color: Color) {
    let weight = |cmd: &PathCmd| match cmd {
        PathCmd::CubicTo(..) | PathCmd::QuadTo(..) => 12,
        PathCmd::LineTo(_) => 2,
        PathCmd::MoveTo(_) | PathCmd::Close => 0,
    };
    if path.iter().map(weight).sum::<usize>() <= PIECE {
        c.stroke_path(path, width, color);
        return;
    }
    let mut piece: Vec<PathCmd> = Vec::with_capacity(PIECE + 1);
    let mut used = 0;
    let mut last = None;
    for cmd in path {
        let w = weight(cmd);
        if used + w > PIECE && used > 0 {
            c.stroke_path(&piece, width, color);
            if let Some(p) = last {
                c.fill_circle(p, width / 2, color);
                piece.clear();
                piece.push(PathCmd::MoveTo(p));
            }
            used = 0;
        }
        match cmd {
            PathCmd::MoveTo(p) => {
                piece.clear();
                piece.push(*cmd);
                used = 0;
                last = Some(*p);
            }
            PathCmd::LineTo(p) | PathCmd::QuadTo(_, p) | PathCmd::CubicTo(_, _, p) => {
                piece.push(*cmd);
                used += w;
                last = Some(*p);
            }
            PathCmd::Close => {
                piece.push(*cmd);
            }
        }
    }
    if used > 0 || piece.len() > 1 {
        c.stroke_path(&piece, width, color);
    }
}

/// The most points a filled area keeps: a row of the picture may cross a filled path only so many times on a chip, and a curve
/// is cut into ten edges.
const FILL_POINTS: usize = 40;
/// The most points a filled area keeps as curves.
const FILL_CURVES: usize = 12;

/// A closed path for filling under a line, short enough for a chip: a long one is drawn as straight lines through at most
/// [`FILL_POINTS`] of its points (the highest of each stretch, so a peak stays), a curved one has at most [`FILL_CURVES`] points.
fn fill_under(pts: &[(f32, f32)], smooth: bool, base: f32) -> Vec<PathCmd> {
    let curved = smooth && pts.len() <= FILL_CURVES;
    let mut path = if curved || pts.len() <= FILL_POINTS {
        curve(pts, curved)
    } else {
        let step = pts.len().div_ceil(FILL_POINTS);
        let mut thin: Vec<(f32, f32)> = pts
            .chunks(step)
            .map(|c| {
                let peak = c
                    .iter()
                    .copied()
                    .fold(c[0], |a, b| if b.1 < a.1 { b } else { a });
                // Where the stretch starts, so the area keeps the line's width.
                (c[0].0, peak.1)
            })
            .collect();
        if let Some(last) = pts.last() {
            thin.push(*last);
        }
        curve(&thin, false)
    };
    path.push(PathCmd::LineTo(pt(pts[pts.len() - 1].0, base)));
    path.push(PathCmd::LineTo(pt(pts[0].0, base)));
    path.push(PathCmd::Close);
    path
}

/// Black or white, whichever reads on `bg`.
fn on(bg: Color) -> Color {
    let lum = 0.299 * f32::from(bg.r) + 0.587 * f32::from(bg.g) + 0.114 * f32::from(bg.b);
    if lum > 150.0 {
        Color::rgb(24, 20, 18)
    } else {
        Color::rgb(250, 247, 240)
    }
}

fn legend(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, p: &Plot) {
    if !geom::has_legend(chart) {
        return;
    }
    let mut x = p.x0;
    for (i, s) in chart.series.iter().enumerate() {
        c.fill_circle(pt(x + 5.0, 10.0), 5, ink.of_series(i));
        write(c, s.name, x + 15.0, 3.0, FONT, ink.text, Align::Left);
        x += 15.0 + width_of(c, s.name) + 18.0;
    }
}

fn grid_y(c: &mut dyn Canvas, ink: &Ink, p: &Plot) {
    for i in 0..p.y.ticks() {
        let v = p.y.tick(i);
        let y = p.at_y(v);
        let strong = i == 0 || (v == 0.0 && p.y.lo < 0.0);
        hline(
            c,
            p.x0,
            p.x1,
            y,
            1,
            if strong { ink.strong } else { ink.grid },
        );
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
    let pad = 9.0;
    let mut inner = width_of(c, title);
    for (_, name, value) in rows {
        let mut line = width_of(c, value) + 16.0;
        if !name.is_empty() {
            line += width_of(c, name) + 14.0;
        }
        inner = inner.max(line);
    }
    let row_h = FONT + 6.0;
    let head = if title.is_empty() { 0.0 } else { row_h };
    let (bw, bh) = (
        inner + pad * 2.0,
        head + row_h * rows.len() as f32 + pad * 2.0 - 4.0,
    );
    let mut x = at_x + 12.0;
    if x + bw > size.w as f32 - 2.0 {
        x = at_x - bw - 12.0;
    }
    let x = x.clamp(2.0, (size.w as f32 - bw - 2.0).max(2.0));
    let y = top.clamp(2.0, (size.h as f32 - bh - 2.0).max(2.0));
    // A soft shadow under it, then the card.
    c.fill_rect(rect(x + 1.0, y + 3.0, bw, bh), 8, Color::rgba(0, 0, 0, 46));
    let r = rect(x, y, bw, bh);
    c.fill_rect(r, 8, ink.raised);
    c.stroke_rect(r, 8, 1, ink.strong);
    let mut ty = y + pad - 2.0;
    if !title.is_empty() {
        write(c, title, x + pad, ty, FONT, ink.muted, Align::Left);
        ty += row_h;
    }
    for (color, name, value) in rows {
        c.fill_circle(pt(x + pad + 3.0, ty + FONT / 2.0 + 1.0), 4, *color);
        let mut tx = x + pad + 15.0;
        if !name.is_empty() {
            write(c, name, tx, ty, FONT, ink.muted, Align::Left);
            tx += width_of(c, name) + 14.0;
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

/// The area under a line, filled with a colour that fades towards the axis (a flat tint where the renderer cannot cut to a path).
fn fade_under(c: &mut dyn Canvas, fill: &[PathCmd], color: Color, area: Rect, strong: u8) {
    c.save();
    if c.clip_path(fill) {
        c.fill_gradient(
            area,
            0,
            Gradient::vertical(color.with_alpha(strong), color.with_alpha(4)),
        );
        c.restore();
    } else {
        c.restore();
        c.fill_path(fill, color.with_alpha(strong / 2));
    }
}

fn lines(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    let n = chart.points();
    legend(c, chart, ink, &p);
    grid_y(c, ink, &p);
    labels_x(c, chart, ink, &p, &|i| p.point_x(i, n), n);
    c.save();
    c.clip(rect(p.x0 - 6.0, p.y0 - 6.0, p.w() + 12.0, p.h() + 12.0));
    let base = p.at_y(0.0f32.clamp(p.y.lo, p.y.hi));
    for s in 0..chart.series.len() {
        let pts = points_of(chart, &p, s, n);
        if pts.is_empty() {
            continue;
        }
        let color = ink.of_series(s);
        let path = curve(&pts, chart.smooth);
        if chart.kind == Kind::Area && pts.len() > 1 {
            let fill = fill_under(&pts, chart.smooth, base);
            let top = pts.iter().map(|q| q.1).fold(f32::INFINITY, f32::min);
            let strong = if chart.series.len() > 1 { 110 } else { 150 };
            fade_under(
                c,
                &fill,
                color,
                rect(p.x0, top - 1.0, p.w(), base - top + 2.0),
                strong,
            );
        }
        stroke(c, &path, 2, color);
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
        vline(c, x, p.y0, p.y1, 1, ink.strong);
        let mut rows = Vec::new();
        for (s, series) in chart.series.iter().enumerate() {
            if let Some(v) = chart.value(s, i) {
                let (y, color) = (p.at_y(v), ink.of_series(s));
                c.fill_circle(pt(x, y), 8, color.with_alpha(60));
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
        let fill = fill_under(&pts, chart.smooth, p.y1);
        let top = pts.iter().map(|q| q.1).fold(f32::INFINITY, f32::min);
        fade_under(
            c,
            &fill,
            color,
            rect(0.0, top - 1.0, w, p.y1 - top + 2.0),
            110,
        );
    }
    stroke(c, &path, 2, color);
    let (x, y) = pts[pts.len() - 1];
    c.fill_circle(pt(x, y), 5, color.with_alpha(70));
    c.fill_circle(pt(x, y), 4, ink.surface);
    c.fill_circle(pt(x, y), 3, color);
}

fn bars(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    let n = chart.points();
    legend(c, chart, ink, &p);
    grid_y(c, ink, &p);
    let band = p.band(n);
    labels_x(c, chart, ink, &p, &|i| p.x0 + band * (i as f32 + 0.5), n);
    let k = chart.series.len().max(1);
    let stacked = chart.kind == Kind::Stacked;
    let group = band * if stacked { 0.6 } else { 0.72 };
    let each = if stacked {
        group
    } else {
        (group - 3.0 * (k as f32 - 1.0)) / k as f32
    };
    // Values are written over the bars when there are few and they are wide enough to carry them.
    let labelled = !stacked && n * k <= 14 && each >= 24.0;
    c.save();
    c.clip(rect(p.x0, p.y0 - 12.0, p.w(), p.h() + 12.0));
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
            let x = if stacked {
                left
            } else {
                left + (each + 3.0) * s as f32
            };
            let (from, to) = if stacked {
                let from = if v >= 0.0 { up } else { down };
                if v >= 0.0 {
                    up += v;
                } else {
                    down += v;
                }
                (from, from + v)
            } else {
                (0.0, v)
            };
            let (y_a, y_b) = (
                p.at_y(from.clamp(p.y.lo, p.y.hi)),
                p.at_y(to.clamp(p.y.lo, p.y.hi)),
            );
            let (mut top, mut bottom) = (y_a.min(y_b), y_a.max(y_b));
            let radius = if stacked { 2.0 } else { (each / 2.0).min(6.0) };
            if !stacked {
                // The round end is the one away from the axis: the other is pushed under it and cut off.
                if v >= 0.0 {
                    bottom += radius;
                } else {
                    top -= radius;
                }
            }
            let gap = if stacked { 1.0 } else { 0.0 };
            c.fill_rect(
                rect(x, top + gap / 2.0, each, (bottom - top - gap).max(1.0)),
                radius as u32,
                color,
            );
            if labelled {
                let text = format_value(v, p.y.step);
                let at = if v >= 0.0 {
                    y_a.min(y_b) - FONT - 3.0
                } else {
                    y_a.max(y_b) + 3.0
                };
                write(
                    c,
                    &text,
                    x + each / 2.0,
                    at,
                    FONT,
                    if dim { ink.grid } else { ink.muted },
                    Align::Center,
                );
            }
        }
    }
    c.restore();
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
        if stacked && chart.series.len() > 1 {
            let total: f32 = (0..chart.series.len())
                .filter_map(|s| chart.value(s, i))
                .sum();
            rows.push((ink.muted, "Total".to_string(), with_unit(chart, total)));
        }
        tooltip(c, ink, x, p.y0, &label_of(chart, i), &rows);
    }
}

/// Bars lying down: a row for each point, the name at the left and the value at the end of each bar.
fn rows(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    let n = chart.points();
    legend(c, chart, ink, &p);
    for i in 0..p.y.ticks() {
        let v = p.y.tick(i);
        let x = p.at_h(v);
        vline(
            c,
            x,
            p.y0,
            p.y1,
            1,
            if i == 0 { ink.strong } else { ink.grid },
        );
        write(
            c,
            &format_value(v, p.y.step),
            x,
            p.y1 + 6.0,
            FONT,
            ink.muted,
            Align::Center,
        );
    }
    if n == 0 {
        return;
    }
    let band = p.h() / n as f32;
    let k = chart.series.len().max(1);
    let group = (band * 0.68).min(30.0 * k as f32);
    let each = (group - 3.0 * (k as f32 - 1.0)) / k as f32;
    c.save();
    c.clip(rect(p.x0, p.y0, w - p.x0, p.h() + 2.0));
    for i in 0..n {
        let dim = sel.is_some_and(|s| s != i);
        let top = p.y0 + band * i as f32 + (band - group) / 2.0;
        for s in 0..chart.series.len() {
            let Some(v) = chart.value(s, i) else { continue };
            let color = if dim {
                ink.of_series(s).with_alpha(110)
            } else {
                ink.of_series(s)
            };
            let y = top + (each + 3.0) * s as f32;
            let end = p.at_h(v.clamp(p.y.lo, p.y.hi));
            let radius = (each / 2.0).min(6.0);
            c.fill_rect(
                rect(p.x0 - radius, y, end - p.x0 + radius, each),
                radius as u32,
                color,
            );
        }
    }
    c.restore();
    for i in 0..n {
        let dim = sel.is_some_and(|s| s != i);
        let mid = p.y0 + band * (i as f32 + 0.5);
        let name = label_of(chart, i);
        write(
            c,
            &name,
            p.x0 - 8.0,
            mid - FONT / 2.0 - 1.0,
            FONT,
            if dim { ink.muted } else { ink.text },
            Align::Right,
        );
        // The value, past the end of the bar of each series.
        let group = (band * 0.68).min(30.0 * k as f32);
        let each = (group - 3.0 * (k as f32 - 1.0)) / k as f32;
        let top = p.y0 + band * i as f32 + (band - group) / 2.0;
        for s in 0..chart.series.len() {
            let Some(v) = chart.value(s, i) else { continue };
            let end = p.at_h(v.clamp(p.y.lo, p.y.hi));
            let y = top + (each + 3.0) * s as f32 + each / 2.0 - FONT / 2.0 - 1.0;
            write(
                c,
                &with_unit(chart, v),
                end + 6.0,
                y,
                FONT,
                if dim { ink.grid } else { ink.muted },
                Align::Left,
            );
        }
    }
    if let Some(i) = sel {
        let mut tips = Vec::new();
        for (s, series) in chart.series.iter().enumerate() {
            if let Some(v) = chart.value(s, i) {
                tips.push((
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
        let anchor = chart
            .value(0, i)
            .map_or(p.x0, |v| p.at_h(v.clamp(p.y.lo, p.y.hi)));
        tooltip(
            c,
            ink,
            anchor - 40.0,
            p.y0 + band * i as f32 - 4.0,
            &label_of(chart, i),
            &tips,
        );
    }
}

/// How the numbers are spread: counted into bins, each a bar, with the count over it.
fn histogram(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    let (lo, width, counts) = chart.histogram();
    let n = counts.len();
    grid_y(c, ink, &p);
    if n == 0 {
        return;
    }
    let band = p.band(n);
    let color = ink.of_series(0);
    c.save();
    c.clip(rect(p.x0, p.y0 - 12.0, p.w(), p.h() + 12.0));
    for (i, count) in counts.iter().enumerate() {
        let dim = sel.is_some_and(|s| s != i);
        let x = p.x0 + band * i as f32 + 1.0;
        let top = p.at_y(*count as f32);
        let radius = ((band - 2.0) / 2.0).min(5.0);
        c.fill_rect(
            rect(x, top, band - 2.0, p.y1 - top + radius),
            radius as u32,
            if dim { color.with_alpha(110) } else { color },
        );
    }
    c.restore();
    if band >= 22.0 {
        for (i, count) in counts.iter().enumerate() {
            if *count > 0 {
                write(
                    c,
                    &format!("{count}"),
                    p.x0 + band * (i as f32 + 0.5),
                    p.at_y(*count as f32) - FONT - 3.0,
                    FONT,
                    ink.muted,
                    Align::Center,
                );
            }
        }
    }
    // The edges of the bins, as many as fit.
    let widest = format_value(lo + width * n as f32, width).chars().count() as f32 * CHAR + 10.0;
    let every = (widest / band).ceil().max(1.0) as usize;
    for i in (0..=n).step_by(every) {
        write(
            c,
            &format_value(lo + width * i as f32, width),
            p.x0 + band * i as f32,
            p.y1 + 6.0,
            FONT,
            ink.muted,
            Align::Center,
        );
    }
    if let Some(i) = sel.filter(|i| *i < n) {
        let (a, b) = (lo + width * i as f32, lo + width * (i + 1) as f32);
        let title = format!("{} to {}", format_exact(a), format_exact(b));
        let rows = [(
            color,
            String::new(),
            format!(
                "{} {}",
                counts[i],
                if counts[i] == 1 { "value" } else { "values" }
            ),
        )];
        tooltip(c, ink, p.x0 + band * (i as f32 + 0.5), p.y0, &title, &rows);
    }
}

/// The parts of a round chart with their names and values, for the legend and the centre.
fn parts(chart: &Chart<'_>) -> Vec<(String, f32)> {
    let values = chart.series.first().map_or(&[][..], |s| s.values);
    values
        .iter()
        .enumerate()
        .map(|(i, v)| (label_of(chart, i), if v.is_finite() { *v } else { 0.0 }))
        .collect()
}

/// The names of a donut or a pie in a list beside it, with each one's share.
fn ring_legend(
    c: &mut dyn Canvas,
    ink: &Ink,
    all: &[(String, f32)],
    total: f32,
    sel: Option<usize>,
    w: f32,
    h: f32,
) {
    let x = h + 16.0;
    let row = FONT + 10.0;
    let top = (h - row * all.len() as f32) / 2.0;
    let name_w = all.iter().map(|(n, _)| width_of(c, n)).fold(0.0, f32::max);
    for (i, (name, v)) in all.iter().enumerate() {
        let y = top.max(2.0) + row * i as f32;
        if y + row > h + 1.0 {
            break;
        }
        let on = sel == Some(i);
        let color = if sel.is_some() && !on {
            ink.muted
        } else {
            ink.text
        };
        c.fill_circle(pt(x + 5.0, y + FONT / 2.0 + 1.0), 5, ink.of_series(i));
        write(c, name, x + 16.0, y, FONT, color, Align::Left);
        let share = if total > 0.0 { v / total * 100.0 } else { 0.0 };
        let at = (x + 16.0 + name_w + 16.0).min(w - 4.0);
        write(
            c,
            &format!("{}%", share.round() as i32),
            at,
            y,
            FONT,
            if on { ink.text } else { ink.muted },
            Align::Left,
        );
    }
}

/// A donut (a ring with the total in the middle) or a pie (a disc with the share written in each slice).
fn ring_chart(
    c: &mut dyn Canvas,
    chart: &Chart<'_>,
    ink: &Ink,
    sel: Option<usize>,
    w: f32,
    h: f32,
    pie: bool,
) {
    let (cx, cy, r) = geom::ring(w, h);
    let values = chart.series.first().map_or(&[][..], |s| s.values);
    let spans = geom::slices(values);
    let all = parts(chart);
    let total: f32 = all.iter().map(|(_, v)| v.max(0.0)).sum();
    let tau = core::f32::consts::TAU;
    let start = -core::f32::consts::FRAC_PI_2;
    let many = spans.iter().filter(|(a, b)| b > a).count() > 1;
    let r = if pie { r - 8.0 } else { r };
    if pie {
        // A chosen slice moves out of the disc; the others dim.
        for (i, (a, b)) in spans.iter().enumerate() {
            if b <= a {
                continue;
            }
            let on = sel == Some(i);
            let (a0, a1) = (start + tau * a, start + tau * b);
            let mid = (a0 + a1) / 2.0;
            let off = if on { 8.0 } else { 0.0 };
            let (ox, oy) = (cx + mid.cos() * off, cy + mid.sin() * off);
            let color = if sel.is_some() && !on {
                ink.of_series(i).with_alpha(120)
            } else {
                ink.of_series(i)
            };
            let mut wedge = vec![PathCmd::MoveTo(pt(ox, oy))];
            for cmd in arc(ox, oy, r, a0, a1) {
                match cmd {
                    PathCmd::MoveTo(q) => wedge.push(PathCmd::LineTo(q)),
                    other => wedge.push(other),
                }
            }
            wedge.push(PathCmd::Close);
            c.fill_path(&wedge, color);
            if many {
                stroke(c, &wedge, 2, ink.surface);
            }
            let share = (b - a) * 100.0;
            if share >= 6.0 && r > 40.0 {
                let (lx, ly) = (ox + mid.cos() * r * 0.62, oy + mid.sin() * r * 0.62);
                write(
                    c,
                    &format!("{}%", share.round() as i32),
                    lx,
                    ly - FONT / 2.0 - 1.0,
                    FONT,
                    on_slice(color, ink),
                    Align::Center,
                );
            }
        }
        if let Some(i) = sel.and_then(|i| all.get(i).map(|p| (i, p))) {
            let (i, (name, v)) = i;
            let (a, b) = spans[i];
            let mid = start + tau * (a + b) / 2.0;
            let rows = [(ink.of_series(i), String::new(), with_unit(chart, *v))];
            tooltip(
                c,
                ink,
                cx + mid.cos() * r * 0.5,
                cy + mid.sin() * r * 0.5 - 24.0,
                name,
                &rows,
            );
        }
    } else {
        let thick = (r * 0.3).max(3.0);
        let gap = if many { 0.02 } else { 0.0 };
        stroke(
            c,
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
                stroke(
                    c,
                    &arc(cx, cy, r - t / 2.0 + if on { 3.0 } else { 0.0 }, a0, a1),
                    t.round() as u32,
                    color,
                );
            }
        }
        let (big, small) = match sel.and_then(|i| all.get(i)) {
            Some((name, v)) => (with_unit(chart, *v), name.clone()),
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
    }
    if geom::wide(w, h) {
        ring_legend(c, ink, &all, total, sel, w, h);
    }
}

/// The colour of text written on a slice.
fn on_slice(slice: Color, ink: &Ink) -> Color {
    let _ = ink;
    on(slice)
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
    // The value arc is the brand colour, and the warning and the danger colour from the values the chart names.
    let color = match (chart.danger, chart.warn) {
        (Some(d), _) if v >= d => ink.series[4],
        (_, Some(wn)) if v >= wn => ink.series[3],
        _ => ink.of_series(0),
    };
    let thick = (r * 0.17).max(3.0);
    let mid = r - thick / 2.0 - 1.0;
    let (a0, sweep) = (core::f32::consts::PI * 0.75, core::f32::consts::PI * 1.5);
    stroke(
        c,
        &arc(cx, cy, mid, a0, a0 + sweep),
        thick.round() as u32,
        ink.track,
    );
    if r > 52.0 {
        // Ticks on the outside of the arc: ten steps, longer at the ends and the middle.
        for t in 0..=10 {
            let a = a0 + sweep * t as f32 / 10.0;
            let long = t % 5 == 0;
            let (r0, r1) = (
                mid + thick / 2.0 + 3.0,
                mid + thick / 2.0 + if long { 8.0 } else { 6.0 },
            );
            c.stroke_path(
                &[
                    PathCmd::MoveTo(pt(cx + r0 * a.cos(), cy + r0 * a.sin())),
                    PathCmd::LineTo(pt(cx + r1 * a.cos(), cy + r1 * a.sin())),
                ],
                1,
                if long { ink.strong } else { ink.grid },
            );
        }
    }
    if frac > 0.0 {
        stroke(
            c,
            &arc(cx, cy, mid, a0, a0 + sweep * frac),
            thick.round() as u32,
            color,
        );
        let a = a0 + sweep * frac;
        let at = pt(cx + mid * a.cos(), cy + mid * a.sin());
        c.fill_circle(at, (thick / 2.0 + 3.0) as u32, color.with_alpha(60));
        c.fill_circle(at, (thick / 2.0 + 1.0) as u32, ink.surface);
        c.fill_circle(at, (thick / 2.0 - 1.0).max(1.0) as u32, color);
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
        let ey = cy + mid * 0.88;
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

/// An emphasized axis-aligned radar spoke is a square-ended selection rule, not a data path.
fn radar_spoke(c: &mut dyn Canvas, cx: f32, cy: f32, x: f32, y: f32, on: bool, ink: &Ink) {
    let (a, b) = (pt(cx, cy), pt(x, y));
    if on && a.x == b.x {
        vline(c, cx, cy, y, 2, ink.strong);
    } else if on && a.y == b.y {
        hline(c, cx, x, cy, 2, ink.strong);
    } else {
        c.stroke_path(
            &[PathCmd::MoveTo(a), PathCmd::LineTo(b)],
            if on { 2 } else { 1 },
            if on { ink.strong } else { ink.grid },
        );
    }
}

/// Shapes over spokes: how several things compare on the same measures.
fn radar(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let n = chart.points();
    if n < 3 {
        return;
    }
    let (cx, cy, r) = geom::radar(chart, w, h);
    let axis = chart.value_axis();
    let tau = core::f32::consts::TAU;
    let angle = |i: usize| -core::f32::consts::FRAC_PI_2 + tau * i as f32 / n as f32;
    let at = |i: usize, radius: f32| (cx + radius * angle(i).cos(), cy + radius * angle(i).sin());
    let p = geom::Plot {
        x0: 0.0,
        y0: 0.0,
        x1: w,
        y1: h,
        y: axis,
        x: axis,
    };
    legend(c, chart, ink, &p);
    // The rings, one for each tick of the axis above zero, and a spoke for each name.
    let rings = axis.ticks().saturating_sub(1).max(1);
    for k in 1..=rings {
        let radius = r * k as f32 / rings as f32;
        let mut path: Vec<PathCmd> = (0..n)
            .map(|i| {
                let (x, y) = at(i, radius);
                if i == 0 {
                    PathCmd::MoveTo(pt(x, y))
                } else {
                    PathCmd::LineTo(pt(x, y))
                }
            })
            .collect();
        path.push(PathCmd::Close);
        stroke(c, &path, 1, if k == rings { ink.strong } else { ink.grid });
        // The outer ring's number would sit on the name of the first spoke.
        if k < rings {
            write(
                c,
                &format_value(axis.tick(k), axis.step),
                cx + 4.0,
                cy - radius - FONT - 1.0,
                FONT - 1.0,
                ink.muted,
                Align::Left,
            );
        }
    }
    for i in 0..n {
        let (x, y) = at(i, r);
        let on = sel == Some(i);
        radar_spoke(c, cx, cy, x, y, on, ink);
        let (lx, ly) = at(i, r + 10.0);
        let (dx, dy) = (angle(i).cos(), angle(i).sin());
        let align = if dx > 0.35 {
            Align::Left
        } else if dx < -0.35 {
            Align::Right
        } else {
            Align::Center
        };
        let name = label_of(chart, i);
        write(
            c,
            &name,
            lx,
            ly - FONT / 2.0 - 1.0 + dy * (FONT / 2.0 + 1.0),
            FONT,
            if on { ink.text } else { ink.muted },
            align,
        );
    }
    for s in 0..chart.series.len() {
        let color = ink.of_series(s);
        let pts: Vec<(f32, f32)> = (0..n)
            .map(|i| {
                at(
                    i,
                    r * axis
                        .unit(chart.value(s, i).unwrap_or(axis.lo))
                        .clamp(0.0, 1.0),
                )
            })
            .collect();
        let mut path = curve(&pts, false);
        path.push(PathCmd::Close);
        c.fill_path(
            &path,
            color.with_alpha(if chart.series.len() > 1 { 42 } else { 72 }),
        );
        stroke(c, &path, 2, color);
        for &(x, y) in &pts {
            c.fill_circle(pt(x, y), 4, ink.surface);
            c.fill_circle(pt(x, y), 3, color);
        }
    }
    if let Some(i) = sel {
        let mut rows = Vec::new();
        for (s, series) in chart.series.iter().enumerate() {
            if let Some(v) = chart.value(s, i) {
                let (x, y) = at(i, r * axis.unit(v).clamp(0.0, 1.0));
                c.fill_circle(pt(x, y), 7, ink.of_series(s).with_alpha(70));
                c.fill_circle(pt(x, y), 5, ink.of_series(s));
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
        let (tx, ty) = at(i, r);
        tooltip(c, ink, tx, ty - 20.0, &label_of(chart, i), &rows);
    }
}

fn scatter(c: &mut dyn Canvas, chart: &Chart<'_>, ink: &Ink, sel: Option<usize>, w: f32, h: f32) {
    let p = geom::plot(chart, w, h);
    legend(c, chart, ink, &p);
    grid_y(c, ink, &p);
    for i in 0..p.x.ticks() {
        let v = p.x.tick(i);
        let x = p.at_x(v);
        vline(
            c,
            x,
            p.y0,
            p.y1,
            1,
            if i == 0 { ink.strong } else { ink.grid },
        );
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
                let color = ink.of_series(s);
                c.fill_circle(
                    pt(x, y),
                    6,
                    color.with_alpha(if sel.is_some() { 40 } else { 70 }),
                );
                c.fill_circle(
                    pt(x, y),
                    4,
                    color.with_alpha(if sel.is_some() { 120 } else { 230 }),
                );
            }
            flat += 1;
        }
    }
    c.restore();
    if let Some((s, x, y, vx, vy)) = chosen {
        c.fill_circle(pt(x, y), 10, ink.of_series(s).with_alpha(60));
        c.fill_circle(pt(x, y), 7, ink.surface);
        c.fill_circle(pt(x, y), 5, ink.of_series(s));
        let name = if chart.series.len() > 1 {
            chart.series[s].name.to_string()
        } else {
            String::new()
        };
        let value = format!("{}, {}", format_exact(vx), with_unit(chart, vy));
        tooltip(c, ink, x, y - 28.0, "", &[(ink.of_series(s), name, value)]);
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
    let numbers = cw - gap >= 34.0 && ch - gap >= 20.0;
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
            let value = chart.value(r, col);
            let t = value.map_or(0.0, |v| {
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
            c.fill_rect(cell, 4, color);
            if numbers && let Some(v) = value {
                write(
                    c,
                    &format_value(v, 1.0),
                    p.x0 + cw * (col as f32 + 0.5),
                    p.y0 + ch * (r as f32 + 0.5) - FONT / 2.0 - 1.0,
                    FONT,
                    on(color),
                    Align::Center,
                );
            }
            if sel == Some(r * cols + col) {
                c.stroke_rect(cell, 4, 2, ink.text);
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
                p.y0 + ch * r as f32 - 8.0,
                &title,
                &[(ink.of_series(0), String::new(), with_unit(chart, v))],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // These are actual tree/Canvas/Sumie pixels, not a mock call count. The scale is applied by
    // the renderer, so 2x tests a two-device-pixel rule rather than a larger logical canvas.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn chart_rules_cover_exact_pixels_at_1x_and_2x() {
        use fusuma_render::{Affine, Probe, Renderer, Size};
        use fusuma_ui::{MeasureCx, PaintCx, Style, Tree, Widget};

        struct Rule;
        static RULE: Rule = Rule;
        impl Widget for Rule {
            // flags (vertical/reversed), constant coordinate, logical length, thickness
            type Props = (u16, u16, u16, u16);
            type State = ();
            fn measure(&self, _: &MeasureCx<'_>, _: &Self::Props, _: &()) -> Size {
                Size::new(24, 24)
            }
            fn paint(&self, cx: &PaintCx<'_, Self::Props, ()>, canvas: &mut dyn Canvas) {
                let (flags, at, length, thickness) = *cx.props;
                let vertical = flags & 1 != 0;
                let reverse = flags & 2 != 0;
                let (mut a, mut b) = (3.0, f32::from(length) + 2.0);
                if reverse {
                    core::mem::swap(&mut a, &mut b);
                }
                if vertical {
                    vline(
                        canvas,
                        f32::from(at),
                        a,
                        b,
                        u32::from(thickness),
                        Color::WHITE,
                    );
                } else {
                    hline(
                        canvas,
                        a,
                        b,
                        f32::from(at),
                        u32::from(thickness),
                        Color::WHITE,
                    );
                }
            }
        }

        for scale in [1u32, 2] {
            for vertical in [false, true] {
                for at in [4u16, 5] {
                    for length in [1u16, 8, 9] {
                        for reverse in [false, true] {
                            for thickness in [2u16, 1, 3, 4] {
                                for offset in [0u32, 1] {
                                    let mut tree = Tree::<4>::new();
                                    let root = tree.column(None, Style::new()).unwrap();
                                    tree.custom(
                                        Some(root),
                                        &RULE,
                                        (
                                            u16::from(vertical) | (u16::from(reverse) << 1),
                                            at,
                                            length,
                                            thickness,
                                        ),
                                        Style::new(),
                                    )
                                    .unwrap();
                                    let mut screen =
                                        sumie::new(24 * scale + 1, 24 * scale + 1).unwrap();
                                    tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 24, 24));
                                    screen.clear(Color::BLACK).unwrap();
                                    screen.translate(offset as i32, offset as i32).unwrap();
                                    if scale == 2 {
                                        assert!(screen.transform(Affine::scale(2.0, 2.0)).unwrap());
                                    }
                                    tree.paint(&mut screen, &Theme::DARK).unwrap();
                                    let start = 3 * scale + offset;
                                    let end = (3 + u32::from(length)) * scale + offset;
                                    let cross_start = u32::from(at) * scale + offset;
                                    let cross_end = cross_start + u32::from(thickness) * scale;
                                    for y in 0..24 * scale + 1 {
                                        for x in 0..24 * scale + 1 {
                                            let (along, cross) =
                                                if vertical { (y, x) } else { (x, y) };
                                            let expected = if length > 1
                                                && (start..end).contains(&along)
                                                && (cross_start..cross_end).contains(&cross)
                                            {
                                                Color::WHITE
                                            } else {
                                                Color::BLACK
                                            };
                                            assert_eq!(
                                                screen.pixel(x as i32, y as i32),
                                                Some(expected),
                                                "scale={scale}, vertical={vertical}, at={at}, length={length}, reverse={reverse}, thickness={thickness}, offset={offset}, pixel=({x},{y})"
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn selected_radar_axis_spokes_are_two_crisp_pixels() {
        use fusuma_render::{Affine, Probe, Renderer, Size};
        use fusuma_ui::{MeasureCx, PaintCx, Style, Tree, Widget};

        struct Spoke;
        static SPOKE: Spoke = Spoke;
        impl Widget for Spoke {
            type Props = (bool, bool);
            type State = ();
            fn measure(&self, _: &MeasureCx<'_>, _: &Self::Props, _: &()) -> Size {
                Size::new(24, 24)
            }
            fn paint(&self, cx: &PaintCx<'_, Self::Props, ()>, canvas: &mut dyn Canvas) {
                let (vertical, reverse) = *cx.props;
                let (mut a, mut b) = (3.0, 11.0);
                if reverse {
                    core::mem::swap(&mut a, &mut b);
                }
                let mut ink = Ink::of(cx.theme);
                ink.strong = Color::WHITE;
                if vertical {
                    radar_spoke(canvas, 8.0, a, 8.0, b, true, &ink);
                } else {
                    radar_spoke(canvas, a, 8.0, b, 8.0, true, &ink);
                }
            }
        }
        for scale in [1u32, 2] {
            for vertical in [false, true] {
                for reverse in [false, true] {
                    let mut tree = Tree::<4>::new();
                    let root = tree.column(None, Style::new()).unwrap();
                    tree.custom(Some(root), &SPOKE, (vertical, reverse), Style::new())
                        .unwrap();
                    let mut screen = sumie::new(24 * scale, 24 * scale).unwrap();
                    tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 24, 24));
                    screen.clear(Color::BLACK).unwrap();
                    if scale == 2 {
                        assert!(screen.transform(Affine::scale(2.0, 2.0)).unwrap());
                    }
                    tree.paint(&mut screen, &Theme::DARK).unwrap();
                    for y in 0..24 * scale {
                        for x in 0..24 * scale {
                            let (along, cross) = if vertical { (y, x) } else { (x, y) };
                            let expected = if (3 * scale..12 * scale).contains(&along)
                                && (8 * scale..10 * scale).contains(&cross)
                            {
                                Color::WHITE
                            } else {
                                Color::BLACK
                            };
                            assert_eq!(
                                screen.pixel(x as i32, y as i32),
                                Some(expected),
                                "scale={scale}, vertical={vertical}, reverse={reverse}, pixel=({x},{y})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn chart_data_diagonal_keeps_antialiased_edges() {
        use fusuma_render::{Probe, Renderer, Size};
        use fusuma_ui::{MeasureCx, PaintCx, Style, Tree, Widget};
        struct Diagonal;
        static DIAGONAL: Diagonal = Diagonal;
        impl Widget for Diagonal {
            type Props = ();
            type State = ();
            fn measure(&self, _: &MeasureCx<'_>, _: &(), _: &()) -> Size {
                Size::new(24, 24)
            }
            fn paint(&self, _: &PaintCx<'_, (), ()>, c: &mut dyn Canvas) {
                stroke(
                    c,
                    &[
                        PathCmd::MoveTo(Point::new(3, 3)),
                        PathCmd::LineTo(Point::new(18, 12)),
                    ],
                    1,
                    Color::WHITE,
                );
            }
        }
        let mut tree = Tree::<4>::new();
        let root = tree.column(None, Style::new()).unwrap();
        tree.custom(Some(root), &DIAGONAL, (), Style::new())
            .unwrap();
        let mut screen = sumie::new(24, 24).unwrap();
        tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 24, 24));
        screen.clear(Color::BLACK).unwrap();
        tree.paint(&mut screen, &Theme::DARK).unwrap();
        assert!(
            (0..24).any(|y| (0..24).any(|x| {
                let c = screen.pixel(x, y).unwrap();
                c.r > 0 && c.r < 255
            })),
            "the non-axis chart path still has antialiased edge pixels"
        );
    }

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
