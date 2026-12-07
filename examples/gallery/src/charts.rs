//! The Charts page's data: every chart is a `static` that the page's views point at by number.

use fusuma::charts::{Chart, ChartBox, Fixed, Kind, Series};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEK: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const QUARTERS: [&str; 4] = ["Q1", "Q2", "Q3", "Q4"];
const SPEND: [&str; 4] = ["Housing", "Food", "Travel", "Fun"];

static SOLAR: [f32; 12] = [
    120.0, 180.0, 260.0, 340.0, 410.0, 470.0, 455.0, 420.0, 330.0, 240.0, 140.0, 100.0,
];
static USE: [f32; 12] = [
    310.0, 290.0, 260.0, 230.0, 210.0, 220.0, 240.0, 235.0, 225.0, 255.0, 290.0, 330.0,
];
static TRAFFIC: [f32; 12] = [
    12.0, 30.0, 85.0, 240.0, 700.0, 1900.0, 5200.0, 14000.0, 21000.0, 33000.0, 52000.0, 90000.0,
];
static VISITS: [f32; 12] = [
    4.0, 7.0, 5.0, 9.0, 12.0, 8.0, 6.0, 10.0, 14.0, 11.0, 9.0, 13.0,
];
static TEMP: [f32; 7] = [14.0, 16.0, 19.0, 22.0, 21.0, 18.0, 15.0];
static RAIN: [f32; 7] = [3.0, 0.0, 1.0, 0.0, 6.0, 9.0, 2.0];
static NORTH: [f32; 4] = [42.0, 51.0, 47.0, 63.0];
static SOUTH: [f32; 4] = [35.0, 38.0, 52.0, 49.0];
static WEST: [f32; 4] = [20.0, 31.0, 28.0, 40.0];
static SHARES: [f32; 4] = [1240.0, 620.0, 310.0, 180.0];
static LOAD: [f32; 1] = [72.0];
static TEMP_NOW: [f32; 1] = [21.5];
static CHARGE: [f32; 1] = [38.0];
static PLANTS: [f32; 16] = [
    1.0, 2.1, 2.0, 3.0, 3.0, 3.4, 4.0, 3.8, 5.0, 5.2, 6.0, 6.1, 7.0, 6.4, 8.0, 8.2,
];
static BIRDS: [f32; 12] = [1.5, 5.0, 2.5, 6.5, 4.0, 3.0, 6.0, 7.5, 7.0, 5.5, 8.5, 6.0];
static COMMITS: [f32; 7] = [2.0, 8.0, 5.0, 0.0, 9.0, 3.0, 1.0];
static REVIEWS: [f32; 7] = [1.0, 3.0, 4.0, 2.0, 6.0, 0.0, 0.0];
static BUILDS: [f32; 7] = [4.0, 9.0, 6.0, 1.0, 10.0, 2.0, 1.0];

static LANGS: [f32; 5] = [38.0, 22.0, 18.0, 9.0, 13.0];
static LANG_NAMES: [&str; 5] = ["Rust", "Go", "C++", "Zig", "Other"];
static MEASURES: [&str; 6] = ["Speed", "Power", "Range", "Comfort", "Safety", "Value"];
static MODEL_A: [f32; 6] = [8.0, 6.0, 7.0, 5.0, 9.0, 6.0];
static MODEL_B: [f32; 6] = [5.0, 9.0, 4.0, 8.0, 6.0, 8.0];
static AUTHORS: [&str; 5] = ["Ada", "Grace", "Linus", "Margaret", "Dennis"];
static COMMITS_BY: [f32; 5] = [132.0, 118.0, 97.0, 76.0, 54.0];
/// Response times in milliseconds, 64 of them.
static LATENCY: [f32; 64] = [
    46.9, 56.1, 47.3, 46.2, 38.8, 47.4, 63.3, 55.1, 62.4, 53.0, 54.7, 52.2, 30.0, 60.3, 56.1, 56.0,
    29.7, 29.1, 39.3, 44.4, 53.7, 49.4, 56.3, 42.3, 53.7, 54.7, 42.1, 70.6, 56.7, 64.4, 42.6, 41.1,
    45.9, 48.7, 57.6, 53.0, 44.6, 38.5, 43.8, 64.7, 40.3, 52.9, 55.1, 32.1, 50.6, 65.7, 25.8, 46.1,
    48.7, 40.2, 56.0, 49.3, 32.4, 59.9, 58.0, 61.4, 67.3, 54.3, 51.4, 34.4, 57.4, 42.7, 44.6, 34.8,
];

static ENERGY_S: [Series<'static>; 2] = [Series::new("Solar", &SOLAR), Series::new("Use", &USE)];
static VISITS_S: [Series<'static>; 1] = [Series::new("Visits", &VISITS)];
static WEATHER_S: [Series<'static>; 2] = [
    Series::new("Temperature", &TEMP),
    Series::new("Rain", &RAIN),
];
static REGIONS_S: [Series<'static>; 3] = [
    Series::new("North", &NORTH),
    Series::new("South", &SOUTH),
    Series::new("West", &WEST),
];
static SHARES_S: [Series<'static>; 1] = [Series::new("Spending", &SHARES)];
static LOAD_S: [Series<'static>; 1] = [Series::new("CPU", &LOAD)];
static TEMP_S: [Series<'static>; 1] = [Series::new("Indoors", &TEMP_NOW)];
static CHARGE_S: [Series<'static>; 1] = [Series::new("Battery", &CHARGE)];
static GROWTH_S: [Series<'static>; 2] =
    [Series::new("Plants", &PLANTS), Series::new("Birds", &BIRDS)];
static LANGS_S: [Series<'static>; 1] = [Series::new("Share", &LANGS)];
static MODELS_S: [Series<'static>; 2] = [
    Series::new("Model A", &MODEL_A),
    Series::new("Model B", &MODEL_B),
];
static AUTHORS_S: [Series<'static>; 1] = [Series::new("Commits", &COMMITS_BY)];
static TRAFFIC_S: [Series<'static>; 1] = [Series::new("Requests per second", &TRAFFIC)];
static LATENCY_S: [Series<'static>; 1] = [Series::new("Requests", &LATENCY)];
static ACTIVITY_S: [Series<'static>; 3] = [
    Series::new("Commits", &COMMITS),
    Series::new("Reviews", &REVIEWS),
    Series::new("Builds", &BUILDS),
];

/// The charts of the page, in the order the views ask for them (see the `*_ID` constants).
pub static CHARTS: Fixed = Fixed(&[
    Chart::new(Kind::Area, &ENERGY_S)
        .labels(&MONTHS)
        .unit(" kWh")
        .smooth(true)
        .title("Solar generation and use by month"),
    Chart::new(Kind::Line, &WEATHER_S)
        .labels(&WEEK)
        .title("Temperature and rain this week"),
    Chart::new(Kind::Bars, &REGIONS_S)
        .labels(&QUARTERS)
        .unit(" k")
        .title("Sales by region and quarter"),
    Chart::new(Kind::Stacked, &REGIONS_S)
        .labels(&QUARTERS)
        .unit(" k")
        .title("Sales by quarter, regions stacked"),
    Chart::new(Kind::Donut, &SHARES_S)
        .labels(&SPEND)
        .unit(" €")
        .title("Spending shares"),
    Chart::new(Kind::Gauge, &LOAD_S)
        .unit("%")
        .thresholds(70.0, 90.0)
        .title("CPU load"),
    Chart::new(Kind::Gauge, &TEMP_S)
        .range(10.0, 30.0)
        .unit(" °C")
        .title("Indoor temperature"),
    Chart::new(Kind::Gauge, &CHARGE_S)
        .unit("%")
        .title("Battery"),
    Chart::new(Kind::Scatter, &GROWTH_S).title("Growth over time"),
    Chart::new(Kind::Heat, &ACTIVITY_S)
        .labels(&WEEK)
        .title("Activity by day"),
    Chart::new(Kind::Sparkline, &VISITS_S)
        .smooth(true)
        .title("Visits"),
    Chart::new(Kind::Pie, &LANGS_S)
        .labels(&LANG_NAMES)
        .unit("%")
        .title("Language share"),
    Chart::new(Kind::Radar, &MODELS_S)
        .labels(&MEASURES)
        .range(0.0, 10.0)
        .title("Two models compared"),
    Chart::new(Kind::Rows, &AUTHORS_S)
        .labels(&AUTHORS)
        .title("Commits by author"),
    Chart::new(Kind::Histogram, &LATENCY_S)
        .bins(10)
        .unit(" ms")
        .title("Response times"),
    Chart::new(Kind::Line, &TRAFFIC_S)
        .labels(&MONTHS)
        .log(true)
        .title("Traffic growth on a log scale"),
]);

/// The chart widget every view uses.
pub static BOX: ChartBox = ChartBox::new(&CHARTS);

/// Solar and use, as areas.
pub const ENERGY: u16 = 0;
/// Temperature and rain, as lines.
pub const WEATHER: u16 = 1;
/// Sales by region, grouped.
pub const REGIONS: u16 = 2;
/// The same, stacked.
pub const STACKED: u16 = 3;
/// Spending shares.
pub const SHARES_ID: u16 = 4;
/// CPU load.
pub const GAUGE_LOAD: u16 = 5;
/// Indoor temperature.
pub const GAUGE_TEMP: u16 = 6;
/// Battery.
pub const GAUGE_CHARGE: u16 = 7;
/// Two series of dots.
pub const GROWTH: u16 = 8;
/// A week of activity.
pub const ACTIVITY: u16 = 9;
/// Visits, tiny.
pub const SPARK: u16 = 10;
/// Language share, as a pie.
pub const PIE: u16 = 11;
/// Two models over six measures.
pub const RADAR: u16 = 12;
/// Commits by author, lying down.
pub const RANKING: u16 = 13;
/// Response times, counted into bins.
pub const HISTOGRAM: u16 = 14;
/// Traffic over a year on a log axis: every step up is ten times more.
pub const TRAFFIC_LOG: u16 = 15;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chart_number_points_at_the_chart_it_is_named_for() {
        let at = |id: u16| &CHARTS.0[usize::from(id)];
        assert_eq!(at(ENERGY).title, "Solar generation and use by month");
        assert_eq!(at(HISTOGRAM).title, "Response times");
        assert_eq!(at(TRAFFIC_LOG).title, "Traffic growth on a log scale");
        assert!(
            at(TRAFFIC_LOG).log,
            "the chart named for the log axis has one"
        );
        assert!(!at(WEATHER).log);
        assert_eq!(
            CHARTS.0.len(),
            usize::from(TRAFFIC_LOG) + 1,
            "the last number is the last chart"
        );
    }
}
