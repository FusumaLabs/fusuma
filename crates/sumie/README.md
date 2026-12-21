# sumie

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/FusumaLabs/fusuma/blob/main/LICENSE)

Fusuma's 2D renderer (墨絵, ink picture) has two engines. The integer CPU engine draws RGB565, RGBA8 and one-bit
frames, starting at `no_std` without an allocator. The GPU engine draws on wgpu and WebGPU, held to the CPU engine to
the bit where device blending permits it; lavapipe and WARP differ by less than half a level on average. It draws blur,
shadows, gradients and colour glyphs, and shaders through `Shader::wgsl` and `Shader::kernel` (CPU fallback where needed).

The CPU engine can draw to an [`embedded-graphics`](https://crates.io/crates/embedded-graphics) RGB565 `DrawTarget`,
such as an SPI or QSPI display driver, or to this crate's framebuffers.

```toml
sumie = "0.3"
fusuma-render = "0.3"
```

A small RGB565 picture, using fixed storage (as in `tests/look.rs`):

```rust
use fusuma_render::{Color, Rect, Renderer};
use sumie::{Embedded, Frame};

let frame = Frame::new(16, 16, [0u16; 256]).unwrap();
let mut renderer = Embedded::new(frame);
renderer.fill_rect(Rect::new(2, 2, 8, 8), 0, Color::rgb(220, 50, 50)).unwrap();
let frame = renderer.framebuffer();
assert_eq!((frame.width(), frame.height()), (16, 16));
assert_eq!(frame.pixels().len(), 16 * 16);
```

`framebuffer()` borrows the renderer's CPU storage without allocation or copying; the borrow ends before drawing again.
Its width is also the row stride in stored values. RGB565 frames expose `u16` words, while `Frame32` exposes
premultiplied RGBA8 as `0xAARRGGBB` `u32` words, not straight RGBA bytes. This view does not read back a GPU texture;
GPU presentation uses `Gpu::texture()` on the same device instead.


## Font weights

Runtime vector text uses the actual selected medium/semibold Inter outline. Atlas-only text uses
regular/bold atlases for those roles, respectively; the built-in bitmap font has no weight variants.


## Features

No features are on by default.

| Feature | What it adds |
|---|---|
| `alloc` | Heap storage for paths and RGBA8 pictures (`sumie::new`) |
| `fonts` | Build-time glyph atlases for linked font families |
| `text` | Run-time layout and outline/COLR glyphs; includes `alloc` and `fonts` |
| `bitmap-color` | Opt-in CBDT/CBLC and sbix embedded PNG glyphs; includes `text` and `png`, requires `std` |
| `icons` | Shapes for the toolkit's and app's selected Lucide icons |
| `icons-all` | Shapes for every Lucide icon |
| `bitmap-extended` | Central European, Cyrillic and Greek bitmap glyphs |
| `png` | PNG encoding; includes `alloc` |
| `gpu` | wgpu engine; includes `text` |
| `webgpu` | Browser WebGPU support; includes `gpu` |

- Rounded rectangles, circles, rounded borders, filled paths and strokes (miter joins to Vello's limit of 4, round caps)
  are drawn from their coverage in integer maths, with smooth edges; images with alpha are mixed pixel by pixel; plain
  rectangles are exact. Everything is clipped to the current clip, and a scrolled area can be moved instead of redrawn
  (`Blend::shift_rows`).
- Paths (lines, quadratic and cubic curves) are flattened and filled with exact-area coverage in integers. Without
  `alloc` a path may have up to 160 edges (about 20 stroked segments); a bigger one is an `Error::TooComplex`
  and draws nothing. Coordinates anywhere in `i32` are fuzzed (with overflow checks on).
- Text: with the `fonts` feature, the families `fusuma-fonts` links from glyph atlases made at build
  time, blended in; otherwise the built-in mono fonts (6x10, 9x15, 10x20, Latin-1).
  With `text` and run-time text enabled, laid out at run time and filled from the fonts' outlines at any size; colour
  glyphs (COLR, as Noto Color Emoji's COLRv1 build) in colour, from a font added behind the roles with
  `add_fallback_font`. Run-time text is off initially for `Embedded`: call `set_run_time_text(true)`; the GPU engine
  enables it. The optional `bitmap-color` feature additionally reads PNG images of CBDT/CBLC or sbix strikes; `png`
  alone does not enable bitmap glyphs. It does not decode sbix `dupe`, JPEG, TIFF, raw BGRA or monochrome embedded
  strikes. An sbix font with PostScript name `AppleColorEmoji` uses a compatibility baseline offset. PNG source and scaled
  output are each bounded to 1024×1024 pixels and compressed input to 8 MiB. For each table it examines at most the
  first 256 strike indices (including malformed entries), trying up to 16 candidate images among them; if neither format
  yields a supported image it falls back to the glyph outline. Bitmap glyphs have an 8 MiB feature-only retained-payload
  capacity budget; if bounded eviction cannot make room, one transient glyph is drawn without being cached. The PNG
  decoder allocation limit is best effort, and this is not a hard bound on peak memory or on other glyph types. The
  feature uses the existing `png` dependency and requires `std`; Sumie has no default features, and `text` alone does
  not enable `png` and remains `no_std` with `alloc`. Bitmap pixels use their own colour and alpha instead
  of tinting by a text colour with nonzero alpha; a fully transparent text colour skips the entire text draw.
- Fills and text blend with their alpha on a target that can (`Blend`; the `Frame` of this crate does), and
  `Capabilities` then report alpha and anti-aliasing. A target that cannot blend gets the pixels at least half
  covered, solid.
- Under a non-translation affine transform, scratch-dependent draws use at most 4096 user pixels per axis and may be
  truncated when the visible inverse footprint is larger. One exception is `draw_image_in` of an opaque uniform image
  with at most 256 source pixels, for all sampling modes, which uses the clip-first transformed edge without an oversized
  scratch. Nonuniform, translucent and larger images, `fill_image`, text, gradients, shaders and effects retain the
  scratch limit; general tiling and filter halos are not implemented.

**Device-aligned strokes.** The explicit `Renderer::try_stroke_axis_pixel_aligned` request can align
round-capped, even-width horizontal or vertical strokes to device pixels. Sumie's CPU backend with
`alloc` handles bounded translation-only transforms; it declines other cases without drawing, as do
its no-allocation and GPU backends. Callers must draw the ordinary stroke after a decline, and must
not draw a fallback after an error. Ordinary `stroke_path` remains unchanged.

**Styled strokes.** `Renderer::stroke_path_styled` accepts `StrokeStyle::new(width)` with typed caps, joins, miter
limit and an optional dash array and phase. The default solid style delegates to the existing stroke unchanged.
The method returns `false` without drawing on a backend that does not support a requested style. Sumie builds one
outline on the CPU, also without a heap; on the GPU it normally sends that coverage for GPU mixing. When the GPU's
clip capacity is exceeded it uses the general CPU sprite fallback, which can round differently over existing pixels.
The dash array, zero-length behavior and the complexity bound are documented on `StrokeStyle`.

It passes the shared `fusuma_render::conformance` suite.

**One bit.** `MonoFrame` is a black and white framebuffer (eight pixels a byte, a set bit white) the same renderer draws on, for e-paper and
memory LCDs: 48 KB for an 800x480 picture where RGB565 is 768 KB. Colours become black or white as they are drawn, by a threshold
(crisp) or an ordered dither (gray as dots); smooth edges are mixed with what is there first, then turned.

**Automatic GPU selection.** With `gpu` (`webgpu` in a browser), await
`Sumie::auto(&instance, None, width, height)` for an offscreen renderer. It returns `Sumie::Gpu` when GPU setup
works or `Sumie::Cpu` with an RGBA8 framebuffer otherwise. Pass a surface instead of `None` to require a compatible
adapter; configuring and presenting it remain the host's job. With an INFO logger installed, the choice and any
fallback reason go to `log`. With `alloc` but no `gpu`, use `sumie::new` to draw directly on the CPU.

A GPU engine's `resize` reuses its device and pipelines, but resets its picture and drawing state; redraw the whole
picture afterwards. `status` reports a lost device or an uncaptured error, and `set_error_waker` wakes an idle host.
Discard a failed engine. `with_device` installs these device callbacks, replacing any previous handlers. Desktop and web
hosts fall back to CPU; real window/browser recovery has not been verified.
See the [renderer plan](https://github.com/FusumaLabs/fusuma/blob/main/docs/plans/SUMIE.md).


### Opt-in explicit runtime text metrics on CPU

With `text`, `sumie::Embedded` offers `measure_text_with_metrics` and `draw_text_with_metrics` for callers that need
separate font em and line heights. Set `set_run_time_text(true)` first; pass the same text, font, `TextMetrics` and
font configuration to both calls. The drawing method returns the actual size of the layout used for placement, or
`Ok(None)` when unsupported, without falling back to atlas or bitmap text. Configured fallback *fonts* still apply.

```ignore
use fusuma_render::{Color, Point, TextStyle};
use sumie::TextMetrics;

// `renderer` is a CPU `sumie::Embedded` with linked runtime fonts.
renderer.set_run_time_text(true);
let style = TextStyle::new(20, Color::BLACK);
let metrics = TextMetrics::new(16, 24);
let measured = renderer.measure_text_with_metrics("Hello", &style, metrics);
let painted = renderer.draw_text_with_metrics("Hello", Point::new(8, 8), &style, metrics)?;
assert_eq!(measured, painted);
```

`TextMetrics` supplies the logical-pixel em and line height; `TextStyle::size` is ignored for these two methods,
while its font, color and alignment remain relevant. Parley derives the explicit baseline using font metrics and
half-leading; ink may extend outside a short line box. Integer translations, current clipping and masks work as in
normal runtime text, but a non-translation affine transform is unsupported and returns `None`. Runtime text disabled,
zero values, unavailable vector fonts, bitmap and icons likewise return `None`; empty/transparent text still reports
its size. Existing `Renderer` drawing and measurement, including legacy bitmap/icon behavior, are unchanged.

This is a low-level CPU-only path: it does not change `Renderer`, `Canvas`, GPU, widgets or desktop presentation.
The ordinary renderer caret, selection and ink-metrics methods still use legacy sizing and must not be used as if
they measured text drawn with these explicit metrics. Any consumer that needs editing must separately use matching `fusuma-text` metrics and
must handle font configuration, coordinates and clipping consistently.


#### Explicit letter spacing

With `text`, `sumie::TextSpacing::new(metrics, tracking_64)` opts into Parley's letter spacing; 64 means one logical
pixel, and tracking is nonnegative. `Embedded::{measure_text_with_spacing, draw_text_with_spacing,
caret_x_with_spacing, index_at_with_spacing, selection_spans_with_spacing}` share the same configured engine and
spacing. The returned draw size is the size of the layout used for placement. As with explicit metrics, enable runtime
text and use the same text, font, spacing and font configuration for every call; unsupported bitmap/icon fonts,
missing fonts, zero font/line sizes and non-translation affine states return `None` (or `Ok(None)` for draw), with no
silent atlas or bitmap fallback. Zero tracking selects the existing explicit-metrics request unchanged.

Caret, hit-test and selection x coordinates are relative to the **left edge of the laid-out text**, not the drawing
anchor: account for `TextStyle::align` and translation in the host. Selection spans may be disjoint for bidi text.
These are horizontal, single-y editing operations, just like the current `fusuma-text` API; they do not supply a
multiline point hit. `TextStyle::size` is ignored in favor of `spacing.metrics`. The regular `Renderer` methods,
including its ink bounds and caret APIs, still use legacy metrics and must not be mixed with spaced drawing. This is
CPU-only: no GPU, Canvas or widget integration is implied.

## Licence

MIT.
