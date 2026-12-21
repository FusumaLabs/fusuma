# fusuma-text

Text for Fusuma: [Parley](https://github.com/linebender/parley) lays text out over the fonts of `fusuma-fonts`, and
the answer (the size, and the glyphs with their positions) is cached, because a UI asks for the same few strings
every frame. `no_std` with an allocator; it uses Parley's `libm` mode, so it builds for ESP-IDF.

```toml
fusuma-text = "0.3"
fusuma-render = "0.3"
fusuma-fonts = { version = "0.3", features = ["preset-fusuma"] }
```

No features are on by default. `icons` adds the Lucide font; select font families separately through `fusuma-fonts`.

```rust
use fusuma_render::Font;
use fusuma_text::TextEngine;

let mut engine = TextEngine::new();
let size = engine.measure("Hello", Font::Sans, 20);      // Some(Size) or None
let laid = engine.layout("Hello", Font::SansBold, 20); // the glyph runs to draw
```

`None` means the font is not available here (its cargo feature did not bundle it): the caller draws the built-in
bitmap font instead. `size` is the line height in pixels, in whatever font, so a layout does not move when a font
is swapped. The fonts are registered from their `'static` data and not copied.

Which fonts exist is decided by `fusuma-fonts`' features (a family or a preset each); which of them draw each role is
a `FontSet` (`set_fonts`), from `[fonts]` in `fusuma.toml`.
Fonts from elsewhere go behind every role with `add_fallback`: a character the role's family has not (an emoji,
another script) is looked for in them.


## Explicit em size and line height

The existing `layout`, `measure` and editing APIs keep their legacy interpretation: `size` is the requested line height,
and vector text is shaped at `size * 100 / 121` pixels per em. To opt in to a distinct font size and line height,
use the same `TextMetrics` for shaping, measurement and editing:

```rust
use fusuma_render::Font;
use fusuma_text::{TextEngine, TextMetrics};

let mut engine = TextEngine::new();
let metrics = TextMetrics::new(16, 24); // logical pixels: 16 px/em, 24 px line height
let measured = engine.measure_with_metrics("Hello", Font::Sans, metrics);
let laid = engine.layout_with_metrics("Hello", Font::Sans, metrics);
let caret = engine.caret_x_with_metrics("Hello", Font::Sans, metrics, 3);
let byte = engine.index_at_with_metrics("Hello", Font::Sans, metrics, 12.0);
let selection = engine.selection_spans_with_metrics("Hello", Font::Sans, metrics, 1, 3);
```

The explicit path sets Parley's absolute line height. Parley positions the baseline from the line's top using font
ascent and descent and splits the difference (leading) above and below, rounding under this engine's existing pixel
quantization. Consequently changing line height can move the baseline even when font size is unchanged. For short
lines this leading can be negative and glyph ink may overflow the measured line box; the engine does not clip it.
Fallback runs with different metrics can make a line taller than requested. Newlines can produce multiple lines;
the returned height covers Parley's line boxes, rounded up and at least one requested line high. The existing caret
and hit-test APIs are horizontal, as before; use the matching metrics on both drawing and editing paths.

Both values must be nonzero integers; missing fonts, bitmap fonts and icons return `None` for this new API. The
legacy icon API still uses its existing square and bottom baseline. This is a low-level shaping API: Fusuma canvas,
widgets and platform hosts do not automatically opt in. It does not add font weights or synthesize new font faces.

## Licence

MIT.
