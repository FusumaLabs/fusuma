//! What a chart is made of: a kind, series of numbers, and the words that go with them.

use crate::scale::{Axis, axis};

/// The shape of a chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Lines on a grid: one per series, the points of a series left to right.
    Line,
    /// Lines with the area under them filled.
    Area,
    /// Bars side by side: a group per point, a bar per series.
    Bars,
    /// Bars on top of each other: a column per point, a part per series.
    Stacked,
    /// A tiny line with no axes, for a table cell or a card (the first series).
    Sparkline,
    /// A ring cut in slices: the values of the first series, one slice each.
    Donut,
    /// One value on an arc: the first value of the first series, up to [`Chart::max`] (100 when not set).
    Gauge,
    /// Points on two axes: the values of a series are pairs, `x0, y0, x1, y1, ...`.
    Scatter,
    /// A grid of cells shaded by value: a row per series, a column per point.
    Heat,
}

impl Kind {
    /// What a chart of this kind is called.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Area => "Area",
            Self::Bars => "Bars",
            Self::Stacked => "Stacked bars",
            Self::Sparkline => "Sparkline",
            Self::Donut => "Donut",
            Self::Gauge => "Gauge",
            Self::Scatter => "Scatter",
            Self::Heat => "Heat map",
        }
    }

    /// Whether it has a grid and axes.
    #[must_use]
    pub const fn has_axes(self) -> bool {
        matches!(
            self,
            Self::Line | Self::Area | Self::Bars | Self::Stacked | Self::Scatter
        )
    }
}

/// A named run of numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Series<'a> {
    /// The name in the legend and the tooltip.
    pub name: &'a str,
    /// The values (see [`Kind`] for what they mean in each chart).
    pub values: &'a [f32],
}

impl<'a> Series<'a> {
    /// A series.
    #[must_use]
    pub const fn new(name: &'a str, values: &'a [f32]) -> Self {
        Self { name, values }
    }
}

/// A chart: what to draw and the data to draw it from. Built with [`Chart::new`] and the methods after it, usually in a `const`.
///
/// ```
/// use fusuma_charts::{Chart, Kind, Series};
///
/// const SALES: [f32; 4] = [12.0, 18.0, 9.0, 24.0];
/// static SERIES: [Series<'static>; 1] = [Series::new("Sales", &SALES)];
/// let chart = Chart::new(Kind::Bars, &SERIES).labels(&["Q1", "Q2", "Q3", "Q4"]).unit(" k");
/// assert_eq!(chart.points(), 4);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chart<'a> {
    /// The shape.
    pub kind: Kind,
    /// The data.
    pub series: &'a [Series<'a>],
    /// The name of each point (the x axis of a line or bars, the slices of a donut, the columns of a heat map).
    pub labels: &'a [&'a str],
    /// A least value on the axis (without it, the data's least, or 0 for bars).
    pub min: Option<f32>,
    /// A greatest value on the axis.
    pub max: Option<f32>,
    /// Written after a value: `" %"`, `" kWh"`.
    pub unit: &'a str,
    /// Curves instead of straight lines (line and area).
    pub smooth: bool,
    /// What a screen reader says it is.
    pub title: &'static str,
}

impl<'a> Chart<'a> {
    /// A chart of `kind` over `series`.
    #[must_use]
    pub const fn new(kind: Kind, series: &'a [Series<'a>]) -> Self {
        Self {
            kind,
            series,
            labels: &[],
            min: None,
            max: None,
            unit: "",
            smooth: false,
            title: "",
        }
    }

    /// With names for the points.
    #[must_use]
    pub const fn labels(mut self, labels: &'a [&'a str]) -> Self {
        self.labels = labels;
        self
    }

    /// With a least and a greatest value on the axis.
    #[must_use]
    pub const fn range(mut self, min: f32, max: f32) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self
    }

    /// With a greatest value (a gauge's end, the top of an axis).
    #[must_use]
    pub const fn max(mut self, max: f32) -> Self {
        self.max = Some(max);
        self
    }

    /// With a unit written after values.
    #[must_use]
    pub const fn unit(mut self, unit: &'a str) -> Self {
        self.unit = unit;
        self
    }

    /// With curves between the points.
    #[must_use]
    pub const fn smooth(mut self, on: bool) -> Self {
        self.smooth = on;
        self
    }

    /// With a name for a screen reader.
    #[must_use]
    pub const fn title(mut self, title: &'static str) -> Self {
        self.title = title;
        self
    }

    /// How many points a line, a bar group or a heat map row has (the longest series; pairs count once in a scatter).
    #[must_use]
    pub fn points(&self) -> usize {
        let longest = self
            .series
            .iter()
            .map(|s| s.values.len())
            .max()
            .unwrap_or(0);
        if self.kind == Kind::Scatter {
            longest / 2
        } else {
            longest
        }
    }

    /// How many things can be chosen: a point, a slice, a cell.
    #[must_use]
    pub fn selectable(&self) -> usize {
        match self.kind {
            Kind::Gauge => 0,
            Kind::Heat => self.series.len() * self.points(),
            Kind::Scatter => self.series.iter().map(|s| s.values.len() / 2).sum(),
            Kind::Donut => self.series.first().map_or(0, |s| s.values.len()),
            _ => self.points(),
        }
    }

    /// The value of series `s` at point `i`, if it has one.
    #[must_use]
    pub fn value(&self, s: usize, i: usize) -> Option<f32> {
        self.series
            .get(s)
            .and_then(|s| s.values.get(i))
            .copied()
            .filter(|v| v.is_finite())
    }

    /// The axis of the values: what the data spans, from zero for bars, widened to round numbers.
    #[must_use]
    pub fn value_axis(&self) -> Axis {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        match self.kind {
            Kind::Stacked => {
                for i in 0..self.points() {
                    let (mut up, mut down) = (0.0f32, 0.0f32);
                    for s in 0..self.series.len() {
                        let v = self.value(s, i).unwrap_or(0.0);
                        if v >= 0.0 {
                            up += v;
                        } else {
                            down += v;
                        }
                    }
                    lo = lo.min(down);
                    hi = hi.max(up);
                }
            }
            Kind::Scatter => {
                for s in self.series {
                    for p in s.values.as_chunks::<2>().0 {
                        if p[1].is_finite() {
                            lo = lo.min(p[1]);
                            hi = hi.max(p[1]);
                        }
                    }
                }
            }
            _ => {
                for s in self.series {
                    for v in s.values.iter().filter(|v| v.is_finite()) {
                        lo = lo.min(*v);
                        hi = hi.max(*v);
                    }
                }
            }
        }
        if matches!(self.kind, Kind::Bars | Kind::Stacked | Kind::Area) {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        if let Some(m) = self.min {
            lo = m;
        }
        if let Some(m) = self.max {
            hi = m;
        }
        axis(lo, hi, 4)
    }

    /// The axis of the x values of a scatter chart.
    #[must_use]
    pub fn x_axis(&self) -> Axis {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for s in self.series {
            for p in s.values.as_chunks::<2>().0 {
                if p[0].is_finite() {
                    lo = lo.min(p[0]);
                    hi = hi.max(p[0]);
                }
            }
        }
        axis(lo, hi, 5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: [f32; 3] = [1.0, 5.0, 3.0];
    const B: [f32; 3] = [2.0, 4.0, 6.0];

    #[test]
    fn points_and_choices_follow_the_kind() {
        let s = [Series::new("a", &A), Series::new("b", &B[..2])];
        assert_eq!(Chart::new(Kind::Line, &s).points(), 3);
        assert_eq!(Chart::new(Kind::Line, &s).selectable(), 3);
        assert_eq!(Chart::new(Kind::Heat, &s).selectable(), 6);
        assert_eq!(Chart::new(Kind::Donut, &s).selectable(), 3);
        assert_eq!(Chart::new(Kind::Gauge, &s).selectable(), 0);
        // A scatter series holds pairs: three values are one point and a stray.
        assert_eq!(Chart::new(Kind::Scatter, &s).points(), 1);
        assert_eq!(Chart::new(Kind::Scatter, &s).selectable(), 2);
        assert_eq!(Chart::new(Kind::Line, &[]).points(), 0);
    }

    #[test]
    fn bars_start_at_zero_and_lines_follow_the_data() {
        let v = [90.0, 95.0, 100.0];
        let s = [Series::new("v", &v)];
        let bars = Chart::new(Kind::Bars, &s).value_axis();
        assert_eq!(bars.lo, 0.0);
        let line = Chart::new(Kind::Line, &s).value_axis();
        assert!(line.lo > 0.0 && line.hi >= 100.0);
        let fixed = Chart::new(Kind::Line, &s).range(0.0, 200.0).value_axis();
        assert_eq!((fixed.lo, fixed.hi), (0.0, 200.0));
    }

    #[test]
    fn stacked_columns_add_up_and_negative_values_go_below() {
        let up = [3.0, 1.0];
        let more = [4.0, -2.0];
        let s = [Series::new("a", &up), Series::new("b", &more)];
        let a = Chart::new(Kind::Stacked, &s).value_axis();
        assert!(a.hi >= 7.0 && a.lo <= -2.0, "{a:?}");
    }

    #[test]
    fn a_value_that_is_not_a_number_is_not_there() {
        let v = [1.0, f32::NAN];
        let s = [Series::new("v", &v)];
        let c = Chart::new(Kind::Line, &s);
        assert_eq!(c.value(0, 0), Some(1.0));
        assert_eq!(c.value(0, 1), None);
        assert_eq!(c.value(0, 2), None);
        assert_eq!(c.value(3, 0), None);
        let a = c.value_axis();
        assert!(a.lo.is_finite() && a.hi.is_finite());
    }

    #[test]
    fn the_scatter_x_axis_is_made_from_the_first_of_each_pair() {
        let v = [10.0, 1.0, 50.0, 9.0];
        let s = [Series::new("v", &v)];
        let x = Chart::new(Kind::Scatter, &s).x_axis();
        assert!(x.lo <= 10.0 && x.hi >= 50.0);
        let y = Chart::new(Kind::Scatter, &s).value_axis();
        assert!(y.hi >= 9.0 && y.hi < 50.0);
    }
}
