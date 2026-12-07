//! What a chart is made of: a kind, series of numbers, and the words that go with them.

use crate::scale::{Axis, axis, log_axis};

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
    /// A disc cut in slices: the values of the first series, one slice each, with the share written in the slice.
    Pie,
    /// Bars lying down, one row for each point (the row's name at the left), the value at the end of each bar.
    Rows,
    /// How the numbers of the first series are spread: they are counted into bins ([`Chart::bins`]) and each bin is a bar.
    Histogram,
    /// One spoke for each point and a shape for each series on them: how several things compare on the same measures.
    Radar,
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
            Self::Pie => "Pie",
            Self::Rows => "Ranking",
            Self::Histogram => "Histogram",
            Self::Radar => "Radar",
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
            Self::Line
                | Self::Area
                | Self::Bars
                | Self::Stacked
                | Self::Scatter
                | Self::Rows
                | Self::Histogram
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
    /// A logarithmic value axis, a tick for every power of ten (line, area, bars, ranking and scatter; others ignore it). Numbers
    /// at or under zero rest on its first tick.
    pub log: bool,
    /// How many bins a histogram has (0: chosen from how many numbers there are).
    pub bins: u8,
    /// A gauge's value from which it is drawn in the warning colour.
    pub warn: Option<f32>,
    /// A gauge's value from which it is drawn in the danger colour.
    pub danger: Option<f32>,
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
            log: false,
            bins: 0,
            warn: None,
            danger: None,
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

    /// With a logarithmic value axis (see [`Chart::log`](#structfield.log)).
    #[must_use]
    pub const fn log(mut self, on: bool) -> Self {
        self.log = on;
        self
    }

    /// Curves instead of straight lines (line and area).
    #[must_use]
    pub const fn smooth(mut self, on: bool) -> Self {
        self.smooth = on;
        self
    }

    /// With this many bins (a histogram).
    #[must_use]
    pub const fn bins(mut self, bins: u8) -> Self {
        self.bins = bins;
        self
    }

    /// With the values from which a gauge turns to the warning and the danger colour.
    #[must_use]
    pub const fn thresholds(mut self, warn: f32, danger: f32) -> Self {
        self.warn = Some(warn);
        self.danger = Some(danger);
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
        match self.kind {
            Kind::Scatter => longest / 2,
            Kind::Histogram => self.bin_count(),
            _ => longest,
        }
    }

    /// How many bins a histogram has: the ones asked for, or one more than the logarithm of how many numbers there are
    /// (at least 4, at most 20).
    #[must_use]
    pub fn bin_count(&self) -> usize {
        if self.bins > 0 {
            return usize::from(self.bins);
        }
        let n = self
            .series
            .first()
            .map_or(0, |s| s.values.iter().filter(|v| v.is_finite()).count());
        if n == 0 {
            return 0;
        }
        (((usize::BITS - n.leading_zeros()) as usize) + 1).clamp(4, 20)
    }

    /// The bins of a histogram: the first number, the width of a bin and the count in each. The numbers of the first series are
    /// counted; the last bin holds the greatest one.
    #[must_use]
    pub fn histogram(&self) -> (f32, f32, Vec<u32>) {
        let values: Vec<f32> = self
            .series
            .first()
            .map_or(&[][..], |s| s.values)
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect();
        let n = self.bin_count();
        if values.is_empty() || n == 0 {
            return (0.0, 1.0, vec![0; n]);
        }
        let lo = self
            .min
            .unwrap_or_else(|| values.iter().copied().fold(f32::INFINITY, f32::min));
        let hi = self
            .max
            .unwrap_or_else(|| values.iter().copied().fold(f32::NEG_INFINITY, f32::max));
        let width = if hi > lo { (hi - lo) / n as f32 } else { 1.0 };
        let mut counts = vec![0u32; n];
        for v in values {
            if v < lo || v > hi {
                continue;
            }
            let at = (((v - lo) / width) as usize).min(n - 1);
            counts[at] += 1;
        }
        (lo, width, counts)
    }

    /// How many things can be chosen: a point, a slice, a cell.
    #[must_use]
    pub fn selectable(&self) -> usize {
        match self.kind {
            Kind::Gauge => 0,
            Kind::Heat => self.series.len() * self.points(),
            Kind::Scatter => self.series.iter().map(|s| s.values.len() / 2).sum(),
            Kind::Donut | Kind::Pie => self.series.first().map_or(0, |s| s.values.len()),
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
            Kind::Histogram => {
                lo = 0.0;
                hi = self.histogram().2.iter().copied().max().unwrap_or(1) as f32;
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
        if matches!(
            self.kind,
            Kind::Bars | Kind::Stacked | Kind::Area | Kind::Rows | Kind::Radar
        ) {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        if self.kind != Kind::Histogram {
            if let Some(m) = self.min {
                lo = m;
            }
            if let Some(m) = self.max {
                hi = m;
            }
        }
        if self.log && self.takes_log() {
            // Only what can be on a logarithmic axis sets it: the least number above zero.
            let least = self
                .series
                .iter()
                .flat_map(|s| s.values.iter().copied())
                .filter(|v| v.is_finite() && *v > 0.0)
                .fold(f32::INFINITY, f32::min);
            let lo = self.min.filter(|m| *m > 0.0).unwrap_or(least);
            let hi = self.max.filter(|m| *m > 0.0).unwrap_or(hi);
            return log_axis(lo, hi);
        }
        axis(lo, hi, 4)
    }

    /// Whether a chart of this kind has a value axis that can be logarithmic.
    fn takes_log(&self) -> bool {
        matches!(
            self.kind,
            Kind::Line | Kind::Area | Kind::Bars | Kind::Rows | Kind::Scatter | Kind::Sparkline
        )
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
    fn a_histogram_counts_the_numbers_into_bins_and_the_last_bin_holds_the_greatest() {
        let v = [1.0, 1.5, 2.0, 2.2, 2.4, 9.0, 10.0];
        let s = [Series::new("v", &v)];
        let c = Chart::new(Kind::Histogram, &s).bins(3);
        let (lo, width, counts) = c.histogram();
        assert_eq!(lo, 1.0);
        assert!((width - 3.0).abs() < 1e-6);
        assert_eq!(counts, [5, 0, 2], "10 is in the last bin, not past it");
        assert_eq!(c.points(), 3);
        assert_eq!(c.selectable(), 3);
        let axis = c.value_axis();
        assert!(
            axis.lo == 0.0 && axis.hi >= 5.0,
            "the axis counts: {axis:?}"
        );
        // Without a number of bins, one is chosen from how many numbers there are, between 4 and 20.
        let few = Chart::new(Kind::Histogram, &s);
        assert_eq!(few.bin_count(), 4);
        let many = vec![1.0f32; 5000];
        let big = [Series::new("v", &many)];
        assert_eq!(Chart::new(Kind::Histogram, &big).bin_count(), 14);
        let huge = vec![1.0f32; 3_000_000];
        let h = [Series::new("v", &huge)];
        assert_eq!(Chart::new(Kind::Histogram, &h).bin_count(), 20);
        // Nothing to count is no bins, and not a failure.
        let none: [Series<'static>; 0] = [];
        let empty = Chart::new(Kind::Histogram, &none);
        assert_eq!(empty.points(), 0);
        assert_eq!(empty.histogram().2.len(), 0);
    }

    #[test]
    fn a_range_cuts_the_numbers_a_histogram_counts() {
        let v = [1.0, 2.0, 3.0, 50.0];
        let s = [Series::new("v", &v)];
        let c = Chart::new(Kind::Histogram, &s).bins(2).range(1.0, 5.0);
        assert_eq!(c.histogram().2, [2, 1], "the 50 is out of range");
    }

    #[test]
    fn a_pie_has_a_choice_for_each_slice_and_a_ranking_for_each_row() {
        let s = [Series::new("v", &A)];
        assert_eq!(Chart::new(Kind::Pie, &s).selectable(), 3);
        assert_eq!(Chart::new(Kind::Rows, &s).selectable(), 3);
        assert_eq!(Chart::new(Kind::Radar, &s).selectable(), 3);
        assert_eq!(Chart::new(Kind::Rows, &s).value_axis().lo, 0.0);
        assert_eq!(Chart::new(Kind::Radar, &s).value_axis().lo, 0.0);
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
