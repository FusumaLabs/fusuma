# fusuma-charts

Charts for [Fusuma](https://github.com/FusumaLabs/fusuma): line, area, bars, stacked bars, ranking, histogram, sparkline, donut, pie, radar, gauge, scatter and heat map, drawn on the toolkit's canvas in the theme's colours. Tap or drag to read a value; the arrow keys step along the points.

```rust,ignore
static SERIES: [Series<'static>; 1] = [Series::new("Power", &[3.0, 5.0, 4.0, 8.0])];
static CHARTS: Fixed = Fixed(&[Chart::new(Kind::Line, &SERIES).smooth(true)]);
static POWER: ChartBox = ChartBox::new(&CHARTS);
// in a view: widget(&POWER, Show::of(0))
```

With the facade: `fusuma = { features = ["charts"] }`, then `fusuma::charts`.

