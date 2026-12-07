//! Charts for Fusuma: a small set of useful ones, drawn on the toolkit's canvas with the theme's colours.
//!
//! | Kind | What it shows |
//! |---|---|
//! | [`Kind::Line`], [`Kind::Area`] | one or more series over time, straight or smooth |
//! | [`Kind::Bars`], [`Kind::Stacked`] | groups of bars, or columns made of parts |
//! | [`Kind::Rows`] | a ranking: bars lying down, the name at the left, the value at the end |
//! | [`Kind::Histogram`] | how numbers are spread, counted into bins |
//! | [`Kind::Sparkline`] | a trend in a table cell or a card |
//! | [`Kind::Donut`], [`Kind::Pie`] | shares of a whole, with a legend and the share of each |
//! | [`Kind::Radar`] | several things compared on the same measures |
//! | [`Kind::Gauge`] | one value against its limit, in the warning and danger colours past thresholds |
//! | [`Kind::Scatter`] | two numbers per point |
//! | [`Kind::Heat`] | a grid shaded by value |
//!
//! A [`Chart`] is plain data (a kind, [`Series`], labels) that lives in a `static`. [`ChartBox`] is the widget that draws it: it
//! takes a tap or a drag to read the value under the finger, and the arrow keys to step along the points. The drawing is
//! also a plain function, [`draw`], over a `Canvas`, for a host that has its own.
//!
//! Paths are cut into pieces a chip's renderer can flatten (see [`draw`]), so every kind draws on the integer renderer too, whatever
//! the data: a test draws 300 jagged points of each. The axes get round numbers ([`axis`]), the colours come from the [`Theme`](fusuma_ui::Theme) ([`Ink`]), so a chart looks like
//! what is around it in every design and in light and dark.
//!
//! ```
//! use fusuma_charts::{Chart, ChartBox, Fixed, Kind, Series};
//!
//! static TEMP: [f32; 5] = [18.0, 21.0, 24.0, 22.0, 19.0];
//! static SERIES: [Series<'static>; 1] = [Series::new("Temperature", &TEMP)];
//! static CHARTS: Fixed = Fixed(&[Chart::new(Kind::Area, &SERIES)
//!     .labels(&["6", "9", "12", "15", "18"])
//!     .unit(" °C")
//!     .smooth(true)
//!     .title("Temperature today")]);
//! static CHART: ChartBox = ChartBox::new(&CHARTS);
//! # assert!(CHART.has(0));
//! ```

mod draw;
mod geom;
mod model;
mod scale;
mod widget;

pub use draw::{Ink, arc, curve, draw};
pub use geom::{Plot, centered, plot, radar, ring, select_at, slices};
pub use model::{Chart, Kind, Series};
pub use scale::{Axis, LIMIT, MAX_TICKS, axis, format_exact, format_value, log_axis, nice_step};
pub use widget::{ChartBox, Fixed, Show, Source};
