//! Where things are in a chart of a given size: the plot area, the positions of points and bars, and which thing a touch is on.
//! Pure arithmetic, so the drawing and the hit test cannot disagree.

use crate::model::{Chart, Kind};
use crate::scale::{Axis, format_value};

/// The text size of everything a chart writes, in pixels.
pub const FONT: f32 = 12.0;
/// The room the legend takes above the plot.
pub const LEGEND: f32 = 22.0;
/// A guess at how wide a character is, to leave room for labels before they are drawn.
pub const CHAR: f32 = 6.6;

/// The area a chart draws its data in, and the axes of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    /// Left edge.
    pub x0: f32,
    /// Top edge.
    pub y0: f32,
    /// Right edge.
    pub x1: f32,
    /// Bottom edge.
    pub y1: f32,
    /// The values, bottom to top.
    pub y: Axis,
    /// The x values of a scatter chart, left to right.
    pub x: Axis,
}

impl Plot {
    /// Width.
    #[must_use]
    pub fn w(&self) -> f32 {
        (self.x1 - self.x0).max(1.0)
    }

    /// Height.
    #[must_use]
    pub fn h(&self) -> f32 {
        (self.y1 - self.y0).max(1.0)
    }

    /// The height of the value `v`.
    #[must_use]
    pub fn at_y(&self, v: f32) -> f32 {
        self.y1 - self.y.unit(v).clamp(-0.5, 1.5) * self.h()
    }

    /// The x of a value on a horizontal axis (a ranking).
    #[must_use]
    pub fn at_h(&self, v: f32) -> f32 {
        self.x0 + self.y.unit(v).clamp(-0.5, 1.5) * self.w()
    }

    /// The x of a scatter value.
    #[must_use]
    pub fn at_x(&self, v: f32) -> f32 {
        self.x0 + self.x.unit(v).clamp(-0.5, 1.5) * self.w()
    }

    /// The x of point `i` of `n` on a line: the first at the left edge and the last at the right.
    #[must_use]
    pub fn point_x(&self, i: usize, n: usize) -> f32 {
        if n < 2 {
            (self.x0 + self.x1) / 2.0
        } else {
            self.x0 + self.w() * i as f32 / (n - 1) as f32
        }
    }

    /// The width of a group of bars of `n`.
    #[must_use]
    pub fn band(&self, n: usize) -> f32 {
        self.w() / n.max(1) as f32
    }
}

/// Whether the legend is shown: more than one series on a chart that has one.
#[must_use]
pub fn has_legend(c: &Chart<'_>) -> bool {
    c.series.len() > 1
        && matches!(
            c.kind,
            Kind::Line
                | Kind::Area
                | Kind::Bars
                | Kind::Stacked
                | Kind::Scatter
                | Kind::Rows
                | Kind::Radar
        )
}

/// The plot area of `c` in `w` by `h` pixels.
#[must_use]
pub fn plot(c: &Chart<'_>, w: f32, h: f32) -> Plot {
    let y = c.value_axis();
    let x = if c.kind == Kind::Scatter {
        c.x_axis()
    } else {
        Axis {
            lo: 0.0,
            hi: 1.0,
            step: 1.0,
            log: false,
        }
    };
    let (left, top, right, bottom) = match c.kind {
        Kind::Sparkline => (3.0, 4.0, 5.0, 4.0),
        Kind::Heat => {
            let names = c
                .series
                .iter()
                .map(|s| s.name.chars().count())
                .max()
                .unwrap_or(0);
            let lab = if c.labels.is_empty() { 4.0 } else { FONT + 8.0 };
            (names as f32 * CHAR + 10.0, 4.0, 4.0, lab)
        }
        Kind::Donut | Kind::Gauge | Kind::Pie | Kind::Radar => (0.0, 0.0, 0.0, 0.0),
        Kind::Rows => {
            let names = c
                .labels
                .iter()
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(0);
            let legend = if has_legend(c) { LEGEND } else { 0.0 };
            (names as f32 * CHAR + 16.0, 10.0 + legend, 48.0, FONT + 12.0)
        }
        _ => {
            let widest = (0..y.ticks())
                .map(|i| format_value(y.tick(i), y.step).chars().count())
                .max()
                .unwrap_or(1);
            let legend = if has_legend(c) { LEGEND } else { 0.0 };
            let lab = if c.labels.is_empty() && !matches!(c.kind, Kind::Scatter | Kind::Histogram) {
                8.0
            } else {
                FONT + 12.0
            };
            (widest as f32 * CHAR + 12.0, 10.0 + legend, 12.0, lab)
        }
    };
    Plot {
        x0: left,
        y0: top,
        x1: (w - right).max(left + 1.0),
        y1: (h - bottom).max(top + 1.0),
        y,
        x,
    }
}

/// The centre and the radius of a gauge in `w` by `h`: in the middle.
#[must_use]
pub fn centered(w: f32, h: f32) -> (f32, f32, f32) {
    (w / 2.0, h / 2.0, (w.min(h) / 2.0 - 6.0).max(4.0))
}

/// The centre and the radius of a radar chart in `w` by `h`: room is left round it for the names of the spokes, and above it for
/// the legend when there is one.
#[must_use]
pub fn radar(c: &Chart<'_>, w: f32, h: f32) -> (f32, f32, f32) {
    let top = if has_legend(c) { LEGEND } else { 0.0 };
    let names = c
        .labels
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0) as f32
        * CHAR;
    let room_h = (h - top).max(1.0);
    let r = ((w / 2.0 - names - 10.0).min(room_h / 2.0 - FONT - 8.0)).max(8.0);
    (w / 2.0, top + room_h / 2.0, r)
}

/// Whether a donut is wide enough to have its legend beside the ring rather than leave it out.
#[must_use]
pub fn wide(w: f32, h: f32) -> bool {
    w >= h * 1.4
}

/// The centre and the radius of a donut in `w` by `h`: in the middle, or at the left when there is room for a legend.
#[must_use]
pub fn ring(w: f32, h: f32) -> (f32, f32, f32) {
    if wide(w, h) {
        (h / 2.0, h / 2.0, (h / 2.0 - 6.0).max(4.0))
    } else {
        centered(w, h)
    }
}

/// The start and the end of each slice of a donut as a part of the whole circle (0 to 1), from the top and clockwise. Slices
/// that are not positive have none.
#[must_use]
pub fn slices(values: &[f32]) -> Vec<(f32, f32)> {
    let total: f32 = values.iter().filter(|v| v.is_finite() && **v > 0.0).sum();
    let mut at = 0.0;
    values
        .iter()
        .map(|v| {
            if total > 0.0 && v.is_finite() && *v > 0.0 {
                let a = at;
                at += v / total;
                (a, at)
            } else {
                (at, at)
            }
        })
        .collect()
}

/// The thing of `c` under the point `(x, y)` of a chart `w` by `h` pixels: the point of a line or a group of bars, the slice of a
/// donut, the nearest dot of a scatter chart, the cell of a heat map.
#[must_use]
pub fn select_at(c: &Chart<'_>, w: f32, h: f32, x: f32, y: f32) -> Option<usize> {
    let n = c.points();
    let p = plot(c, w, h);
    match c.kind {
        Kind::Gauge => None,
        Kind::Line | Kind::Area | Kind::Sparkline => {
            if n == 0 {
                None
            } else if n == 1 {
                Some(0)
            } else {
                let t = ((x - p.x0) / p.w()).clamp(0.0, 1.0);
                Some((t * (n - 1) as f32).round() as usize)
            }
        }
        Kind::Bars | Kind::Stacked | Kind::Histogram => {
            if n == 0 || x < p.x0 || x > p.x1 {
                None
            } else {
                Some((((x - p.x0) / p.band(n)) as usize).min(n - 1))
            }
        }
        Kind::Rows => {
            if n == 0 || y < p.y0 || y > p.y1 {
                None
            } else {
                Some((((y - p.y0) / (p.h() / n as f32)) as usize).min(n - 1))
            }
        }
        Kind::Radar => {
            if n < 3 {
                return None;
            }
            let (cx, cy, r) = radar(c, w, h);
            let (dx, dy) = (x - cx, y - cy);
            if (dx * dx + dy * dy).sqrt() > r + 28.0 {
                return None;
            }
            let mut t = dy.atan2(dx) / core::f32::consts::TAU + 0.25;
            if t < 0.0 {
                t += 1.0;
            }
            Some(((t * n as f32).round() as usize) % n)
        }
        Kind::Donut | Kind::Pie => {
            let (cx, cy, r) = ring(w, h);
            let (dx, dy) = (x - cx, y - cy);
            let d = (dx * dx + dy * dy).sqrt();
            let hole = if c.kind == Kind::Pie { 0.0 } else { r * 0.4 };
            if d > r + 10.0 || d < hole {
                return None;
            }
            // 0 at the top, clockwise.
            let mut t = dy.atan2(dx) / core::f32::consts::TAU + 0.25;
            if t < 0.0 {
                t += 1.0;
            }
            let values = c.series.first().map_or(&[][..], |s| s.values);
            slices(values)
                .iter()
                .position(|(a, b)| b > a && t >= *a && t < *b)
        }
        Kind::Scatter => {
            let mut best: Option<(usize, f32)> = None;
            let mut flat = 0;
            for s in c.series {
                for pair in s.values.as_chunks::<2>().0 {
                    let (px, py) = (p.at_x(pair[0]), p.at_y(pair[1]));
                    let d = (px - x).powi(2) + (py - y).powi(2);
                    if d <= 28.0 * 28.0 && best.is_none_or(|(_, b)| d < b) {
                        best = Some((flat, d));
                    }
                    flat += 1;
                }
            }
            best.map(|(i, _)| i)
        }
        Kind::Heat => {
            let rows = c.series.len();
            if rows == 0 || n == 0 || x < p.x0 || x > p.x1 || y < p.y0 || y > p.y1 {
                return None;
            }
            let col = (((x - p.x0) / (p.w() / n as f32)) as usize).min(n - 1);
            let row = (((y - p.y0) / (p.h() / rows as f32)) as usize).min(rows - 1);
            Some(row * n + col)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Series;

    const V: [f32; 4] = [1.0, 3.0, 2.0, 4.0];

    fn line() -> Chart<'static> {
        static S: [Series<'static>; 1] = [Series::new("v", &V)];
        Chart::new(Kind::Line, &S)
    }

    #[test]
    fn the_plot_leaves_room_for_labels_and_a_legend() {
        let plain = plot(&line(), 300.0, 160.0);
        assert!(plain.x0 > 10.0 && plain.x1 < 300.0 && plain.y0 < plain.y1);
        static S: [Series<'static>; 2] = [Series::new("a", &V), Series::new("b", &V)];
        let two = plot(&Chart::new(Kind::Line, &S), 300.0, 160.0);
        assert!(two.y0 > plain.y0 + 10.0, "the legend takes the top");
        let labelled = plot(&line().labels(&["a", "b", "c", "d"]), 300.0, 160.0);
        assert!(labelled.y1 < plain.y1, "x labels take the bottom");
    }

    #[test]
    fn a_tiny_chart_still_has_a_plot() {
        let p = plot(&line(), 4.0, 4.0);
        assert!(p.x1 > p.x0 && p.y1 > p.y0 && p.w() >= 1.0 && p.h() >= 1.0);
    }

    #[test]
    fn a_line_touch_picks_the_nearest_point_and_stays_inside() {
        let c = line();
        let p = plot(&c, 300.0, 160.0);
        assert_eq!(select_at(&c, 300.0, 160.0, p.x0, 50.0), Some(0));
        assert_eq!(select_at(&c, 300.0, 160.0, p.x1, 50.0), Some(3));
        assert_eq!(select_at(&c, 300.0, 160.0, -50.0, 50.0), Some(0));
        assert_eq!(select_at(&c, 300.0, 160.0, 900.0, 50.0), Some(3));
        let mid = p.point_x(1, 4);
        assert_eq!(select_at(&c, 300.0, 160.0, mid + 3.0, 50.0), Some(1));
        assert_eq!(
            select_at(&Chart::new(Kind::Line, &[]), 300.0, 160.0, 10.0, 10.0),
            None
        );
    }

    #[test]
    fn a_bars_touch_picks_the_group_and_nothing_outside_the_plot() {
        static S: [Series<'static>; 1] = [Series::new("v", &V)];
        let c = Chart::new(Kind::Bars, &S);
        let p = plot(&c, 300.0, 160.0);
        for i in 0..4 {
            let x = p.x0 + p.band(4) * (i as f32 + 0.5);
            assert_eq!(select_at(&c, 300.0, 160.0, x, 60.0), Some(i));
        }
        // The very edge belongs to the last group, not to one past it.
        assert_eq!(select_at(&c, 300.0, 160.0, p.x1, 60.0), Some(3));
        assert_eq!(select_at(&c, 300.0, 160.0, p.x0 - 1.0, 60.0), None);
        assert_eq!(select_at(&c, 300.0, 160.0, p.x1 + 1.0, 60.0), None);
    }

    #[test]
    fn slices_cover_the_circle_in_proportion_and_skip_what_is_not_positive() {
        let s = slices(&[1.0, 3.0, 0.0, -2.0, 4.0]);
        assert_eq!(s.len(), 5);
        assert!((s[0].1 - 0.125).abs() < 1e-6);
        assert!((s[1].1 - 0.5).abs() < 1e-6);
        assert_eq!(s[2].0, s[2].1);
        assert_eq!(s[3].0, s[3].1);
        assert!((s[4].1 - 1.0).abs() < 1e-6);
        assert!(slices(&[0.0, 0.0]).iter().all(|(a, b)| a == b));
        assert!(slices(&[]).is_empty());
    }

    #[test]
    fn a_donut_touch_finds_the_slice_clockwise_from_the_top() {
        static D: [f32; 2] = [1.0, 1.0];
        static S: [Series<'static>; 1] = [Series::new("v", &D)];
        let c = Chart::new(Kind::Donut, &S);
        let (cx, cy, r) = ring(200.0, 200.0);
        // Right of the middle is the first half; left of it the second.
        assert_eq!(select_at(&c, 200.0, 200.0, cx + r * 0.8, cy), Some(0));
        assert_eq!(select_at(&c, 200.0, 200.0, cx - r * 0.8, cy), Some(1));
        // The hole and the outside are nothing.
        assert_eq!(select_at(&c, 200.0, 200.0, cx, cy), None);
        assert_eq!(select_at(&c, 200.0, 200.0, cx + r + 30.0, cy), None);
    }

    #[test]
    fn a_scatter_touch_takes_the_nearest_dot_within_reach() {
        static P: [f32; 4] = [0.0, 0.0, 10.0, 10.0];
        static S: [Series<'static>; 1] = [Series::new("v", &P)];
        let c = Chart::new(Kind::Scatter, &S);
        let p = plot(&c, 300.0, 200.0);
        assert_eq!(
            select_at(&c, 300.0, 200.0, p.at_x(10.0), p.at_y(10.0)),
            Some(1)
        );
        assert_eq!(
            select_at(&c, 300.0, 200.0, p.at_x(0.0) + 2.0, p.at_y(0.0)),
            Some(0)
        );
        assert_eq!(
            select_at(&c, 300.0, 200.0, p.at_x(5.0), p.at_y(5.0) + 60.0),
            None
        );
    }

    #[test]
    fn a_heat_touch_finds_the_cell_by_row_and_column() {
        static A: [f32; 3] = [1.0, 2.0, 3.0];
        static S: [Series<'static>; 2] = [Series::new("a", &A), Series::new("b", &A)];
        let c = Chart::new(Kind::Heat, &S);
        let p = plot(&c, 300.0, 120.0);
        let (cw, ch) = (p.w() / 3.0, p.h() / 2.0);
        assert_eq!(
            select_at(&c, 300.0, 120.0, p.x0 + cw * 2.5, p.y0 + ch * 1.5),
            Some(5)
        );
        assert_eq!(
            select_at(&c, 300.0, 120.0, p.x0 + cw * 0.5, p.y0 + ch * 0.5),
            Some(0)
        );
        assert_eq!(select_at(&c, 300.0, 120.0, p.x0 - 3.0, p.y0 + 3.0), None);
    }

    #[test]
    fn a_ranking_touch_picks_the_row_by_its_height() {
        static S: [Series<'static>; 1] = [Series::new("v", &V)];
        static NAMES: [&str; 4] = ["alpha", "beta", "gamma", "delta"];
        let c = Chart::new(Kind::Rows, &S).labels(&NAMES);
        let p = plot(&c, 300.0, 200.0);
        let band = p.h() / 4.0;
        for i in 0..4 {
            let y = p.y0 + band * (i as f32 + 0.5);
            assert_eq!(select_at(&c, 300.0, 200.0, 150.0, y), Some(i));
        }
        assert_eq!(select_at(&c, 300.0, 200.0, 150.0, p.y0 - 2.0), None);
        assert_eq!(select_at(&c, 300.0, 200.0, 150.0, p.y1), Some(3));
        assert!(p.x0 > 5.0 * CHAR, "room for the names at the left");
        assert!(p.at_h(p.y.hi) <= p.x1 + 0.01);
    }

    #[test]
    fn a_histogram_touch_picks_the_bin() {
        static D: [f32; 8] = [1.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
        static S: [Series<'static>; 1] = [Series::new("v", &D)];
        let c = Chart::new(Kind::Histogram, &S).bins(4);
        let p = plot(&c, 300.0, 160.0);
        for i in 0..4 {
            let x = p.x0 + p.band(4) * (i as f32 + 0.5);
            assert_eq!(select_at(&c, 300.0, 160.0, x, 80.0), Some(i));
        }
        assert_eq!(select_at(&c, 300.0, 160.0, p.x1 + 3.0, 80.0), None);
    }

    #[test]
    fn a_pie_touch_includes_the_middle_and_a_radar_touch_finds_the_spoke() {
        static D: [f32; 2] = [1.0, 3.0];
        static S: [Series<'static>; 1] = [Series::new("v", &D)];
        let pie = Chart::new(Kind::Pie, &S);
        let (cx, cy, r) = ring(200.0, 200.0);
        assert_eq!(
            select_at(&pie, 200.0, 200.0, cx + 1.0, cy - r * 0.5),
            Some(0)
        );
        assert_eq!(
            select_at(&pie, 200.0, 200.0, cx - r * 0.5, cy + 1.0),
            Some(1)
        );
        assert!(
            select_at(&pie, 200.0, 200.0, cx + 2.0, cy + 2.0).is_some(),
            "a pie has no hole"
        );
        assert_eq!(select_at(&pie, 200.0, 200.0, cx + r + 40.0, cy), None);
        static AX: [f32; 4] = [1.0, 2.0, 3.0, 4.0];
        static R: [Series<'static>; 1] = [Series::new("v", &AX)];
        let radar_chart = Chart::new(Kind::Radar, &R);
        let (rx, ry, rr) = radar(&radar_chart, 300.0, 300.0);
        // Four spokes: up, right, down, left.
        assert_eq!(select_at(&radar_chart, 300.0, 300.0, rx, ry - rr), Some(0));
        assert_eq!(select_at(&radar_chart, 300.0, 300.0, rx + rr, ry), Some(1));
        assert_eq!(select_at(&radar_chart, 300.0, 300.0, rx, ry + rr), Some(2));
        assert_eq!(select_at(&radar_chart, 300.0, 300.0, rx - rr, ry), Some(3));
        assert_eq!(
            select_at(&radar_chart, 300.0, 300.0, rx + rr + 90.0, ry),
            None
        );
        // Two spokes are not a shape.
        static TWO: [f32; 2] = [1.0, 2.0];
        static T: [Series<'static>; 1] = [Series::new("v", &TWO)];
        assert_eq!(
            select_at(&Chart::new(Kind::Radar, &T), 300.0, 300.0, rx, ry),
            None
        );
    }

    #[test]
    fn a_gauge_is_not_touched() {
        static S: [Series<'static>; 1] = [Series::new("v", &V)];
        assert_eq!(
            select_at(&Chart::new(Kind::Gauge, &S), 100.0, 100.0, 50.0, 50.0),
            None
        );
    }
}
