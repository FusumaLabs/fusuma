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
    Chart::new(Kind::Gauge, &LOAD_S).unit("%").title("CPU load"),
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
