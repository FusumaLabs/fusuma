# fusuma-charts

Charts for [Fusuma](https://github.com/FusumaLabs/fusuma): line, area, bars, stacked bars, ranking, histogram, sparkline, donut, pie, radar, gauge, scatter and heat map, drawn on the toolkit's canvas in the theme's colours. Tap or drag to read a value; the arrow keys step along the points.

```toml
fusuma-charts = "0.3"
```

The crate uses `std` and has no cargo features.

```rust
use fusuma_charts::{Chart, ChartBox, Fixed, Kind, Series};

static SERIES: [Series<'static>; 1] = [Series::new("Power", &[3.0, 5.0, 4.0, 8.0])];
static CHARTS: Fixed = Fixed(&[Chart::new(Kind::Line, &SERIES).smooth(true)]);
static POWER: ChartBox = ChartBox::new(&CHARTS);
assert!(POWER.has(0));
// In a view: widget(&POWER, Show::of(0))
```

With the facade: `fusuma = { version = "0.3", features = ["charts"] }`, then `fusuma::charts`.

## Licence

MIT.

