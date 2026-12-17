# fusuma-vector

Vector pictures for [Fusuma](https://github.com/FusumaLabs/fusuma): a subset of **SVG** and of **Lottie**, parsed here and
drawn through the `Renderer` trait, so any backend that fills and strokes paths shows them (sumie on a chip
included, where the picture is small enough to afford). The crate uses `std` and has no cargo features.

```toml
fusuma-vector = "0.3"
fusuma-render = "0.3"
```

```rust,ignore
use fusuma_render::{Color, Rect};
use fusuma_vector::{Lottie, Svg};

let icon = Svg::parse(r##"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#c33"/></svg>"##)?;
icon.draw(&mut renderer, Rect::new(8, 8, 48, 48), Color::WHITE)?;

let spinner = Lottie::parse(json)?;
let frame = spinner.frame_at(elapsed_ms, true);
spinner.draw(&mut renderer, Rect::new(8, 64, 96, 96), frame)?;
```

## What is read

**SVG:** `svg` with a `viewBox`, `g`, `path` (every command, arcs included), `rect` (with `rx`/`ry`), `circle`, `ellipse`, `line`,
`polyline`, `polygon`; `fill`, `stroke`, `stroke-width`, `opacity`, `fill-opacity`, `stroke-opacity`, `style="..."`, `transform`,
`currentColor`. Not read: gradients, text, images, clips, masks, filters, `use`, CSS sheets (skipped, not refused).

**Lottie:** shape layers and null layers with transforms and parents; groups, rectangles, ellipses, paths (animated too), fills,
strokes and transforms; every number animated by keyframes (linear, hold, cubic-bezier easing). Not read: precompositions, images,
text, solids, masks, mattes, trim paths, gradients, repeaters, effects, expressions (skipped, not refused).

Coordinates become whole pixels in the end (the renderers' paths are integer), so a picture drawn very small loses detail.
`std` only: the parsers allocate.

## Licence

MIT.
