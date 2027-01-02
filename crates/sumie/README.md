# sumie

On native `gpu`, compile a checked `gpu::text_shader::TextShaderPaint` once and use `Gpu::draw_text_shader` for ordered GPU painting without readback. The original expression handles failed proofs on CPU. Ordinary `draw_shader` does not implicitly compile text shaders.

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
clip capacity is exceeded — more clips by a mask that narrow than its four layers — it uses the general CPU sprite
fallback, which can round differently over existing pixels. A clip by a mask that is opaque everywhere the clip
reaches takes nothing and spends no layer, so a clip opened again inside itself does not push the next draw to the
CPU (`clip_depth_fallbacks` in the `gpu-profile` counters counts the calls it does). The CPU engine settles that as the
clip is made, so a draw under such clips reads a flag a mask and not a mask's area.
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


### Text metrics and spacing

The standard `Renderer` text operations share one `TextStyle` on CPU and GPU. Its `size` is the line height;
`.typography(em, tracking_64)` specifies the vector font's logical-pixel em and a nonnegative letter spacing in
1/64 pixels (64 is one pixel). Use the same style for measurement, drawing, ink, caret, hit-testing and selection.
Without explicit typography, backends use their usual size for the requested line height.

```ignore
use fusuma_render::{Color, Point, Renderer, TextStyle};

// `renderer` is a Sumie renderer with linked runtime fonts.
renderer.set_run_time_text(true);
let style = TextStyle::new(24, Color::BLACK).typography(16, 32);
let measured = renderer.measure_text("Hello", &style);
renderer.draw_text("Hello", Point::new(8, 8), &style)?;
let caret = renderer.caret_x("Hello", &style, 3);
let _ = (measured, caret);
```

A shaped request is not a guarantee of shaped output: when runtime text or a supported font is unavailable, the
standard operations use their normal atlas or bitmap fallback consistently. Icons retain their square sizing. Ink
measurement may return `None` when it cannot report exact ink; that is not an empty run. Integer translations and
supported affine drawing follow the renderer's regular clipping rules. The standard caret, hit-test and selection
methods use integer-pixel coordinates relative to the laid-out text's left edge; account for alignment and host
translation. Selection can have multiple spans for bidi text.

#### Strict CPU runtime-text queries

With `text`, `sumie::Embedded` also exposes explicit `*_with_metrics` and `*_with_spacing` operations. These are
**not interchangeable in every case** with the standard renderer: they return `None` (or `Ok(None)` for drawing)
and draw nothing for disabled runtime text, invalid metrics, unavailable vector fonts, bitmap/icon fonts, and
non-translation affine states. They never substitute atlas or bitmap drawing. They use the supplied
`TextMetrics`/`TextSpacing`, ignoring `TextStyle::size` and typography fields. Their caret, hit-test and selection
coordinates are `f32`, whereas the standard renderer exposes integer-pixel coordinates. Empty or transparent text
still reports its shaped size when supported. These strict CPU-only calls remain for callers that require refusal or
fractional geometry; they do not imply GPU support. For portable widget rendering, use `TextStyle` as above.

## Licence

MIT.
