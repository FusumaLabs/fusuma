# fusuma-text

Text for Fusuma: [Parley](https://github.com/linebender/parley) lays text out over the fonts of `fusuma-fonts`, and
the answer (the size, and the glyphs with their positions) is cached, because a UI asks for the same few strings
every frame. `no_std` with an allocator; it uses Parley's `libm` mode, so it builds for ESP-IDF.


## Font weights

Runtime Inter includes genuine 500/600 faces as `Font::SansMedium` and `Font::SansSemibold`;
layout, measure and editing all use the same selected face. Other bundled sans families currently
resolve those roles to their genuine regular/bold files. This is not a request for synthetic emboldening.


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
bitmap font instead. For runtime vector text, `size` is the font em in logical pixels; its requested line height is
125% of that size, rounded up. Font fallback can make a line taller. Bitmap and atlas backends select discrete sizes
and do not promise the same metrics. The fonts are registered from their `'static` data and not copied.

Which fonts exist is decided by `fusuma-fonts`' features (a family or a preset each); which of them draw each role is
a `FontSet` (`set_fonts`), from `[fonts]` in `fusuma.toml`.
Fonts from elsewhere go behind every role with `add_fallback`: a character the role's family has not (an emoji,
another script) is looked for in them.


## Explicit em size and line height

The normal `layout`, `measure` and editing APIs use `size` as the em and request a 125% line height. For a genuinely
different line height, use the same `TextMetrics` for shaping, measurement and editing:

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
ordinary icon API still uses its square and bottom baseline. This is a low-level shaping API: Fusuma canvas,
widgets and platform hosts do not automatically opt in. It does not add font weights or synthesize new font faces.


## Opt-in letter spacing

`TextSpacing` adds nonnegative tracking to explicit metrics without changing `TextMetrics` or the normal request.
`tracking_64` is in 1/64 logical pixels: 64 requests 1 px, 96 requests 1.5 px; negative tracking is not supported.
Pass the same value to layout, measurement and editing. Zero uses exactly the existing explicit-metrics request and
cache entry. Nonzero values are part of the layout-cache key.

```rust
use fusuma_render::Font;
use fusuma_text::{TextEngine, TextMetrics, TextSpacing};

let mut engine = TextEngine::new();
let spacing = TextSpacing::new(TextMetrics::new(16, 24), 64);
let measured = engine.measure_with_spacing("Hello", Font::Sans, spacing);
let laid = engine.layout_with_spacing("Hello", Font::Sans, spacing);
let caret = engine.caret_x_with_spacing("Hello", Font::Sans, spacing, 3);
let byte = engine.index_at_with_spacing("Hello", Font::Sans, spacing, 12.0);
let spans = engine.selection_spans_with_spacing("Hello", Font::Sans, spacing, 1, 3);
```

Parley applies spacing after eligible shaped atoms in **visual** order, including the last eligible atom; newline and
some default-ignorable characters receive no gap. Nonzero spacing disables optional ligatures, while required shaping,
combining clusters and bidi remain Parley's. Fractional input does not guarantee fractional final coordinates because
the engine retains its existing pixel quantization. Line-height/baseline and missing-font/icon/bitmap rules are those of
explicit metrics. Hit testing is still horizontal at the existing y-coordinate, not a multiline point-hit API.

With Sumie's `text` feature its CPU `Embedded` exposes matching opt-in measure, draw, caret, hit and selection methods
for this type. `Renderer`, GPU, widgets and other backends do not automatically opt in.


## Inspecting shaped font runs

For opt-in diagnostics on an existing `Laid`, `font_diagnostics` reports the actual `FontData` for each shaped run,
its glyph count and count of glyph id zero, and whether its face matches a caller-supplied reference. It works for
ordinary, explicit metrics and spaced layouts without reshaping or changing their cache entries.

```rust
use fusuma_render::Font;
use fusuma_text::{TextEngine, TextMetrics, TextSpacing};

let mut engine = TextEngine::new();
// A representative run is a caller-selected reference, not an engine assertion about fallback.
let reference = engine.layout("A", Font::Sans, 24)
    .and_then(|laid| laid.runs.first())
    .map(|run| run.font.clone());
if let Some(reference) = reference {
    let style = TextSpacing::new(TextMetrics::new(16, 24), 64);
    if let Some(laid) = engine.layout_with_spacing("A文", Font::Sans, style) {
        for run in laid.font_diagnostics(&reference) {
            let _blob_id = run.font.data.id();
            let _face_index = run.font.index;
            let _glyphs = run.glyphs;
            let _notdef = run.notdef_glyphs;
            let _same_face = run.matches_reference;
            // Correlate these with the host's own registered fonts and diagnostic policy.
        }
    }
}
```

A face match compares **both** the actual blob resource id and collection index. IDs are process-local resource
identities, not stable file hashes: separately registering identical bytes can produce a different id. The borrowed
`FontData` also exposes its actual bytes and collection index for callers that need another comparison. A different
face does **not** by itself prove a fallback was used; weight, script shaping or the supplied reference can explain it.
The report does not name families, identify source-text byte ranges, identify variable-font instances, or count missing
characters. Glyph zero is usually `.notdef`, but a shaped glyph count is not a character count and zero is not proof
that a glyph is visually blank. Runs follow the existing laid order, not necessarily logical text order. The iterator
allocates nothing; callers who keep the face beyond the layout borrow can clone `FontData`.

## Licence

MIT.
