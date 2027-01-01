# fusuma-render

Checked text shader lowering includes signed division and remainder when the domain rules out zero divisors and signed overflow. Preserve the CPU expression for unsupported frames.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/FusumaLabs/fusuma/blob/main/LICENSE)

A small renderer abstraction for 2D user interfaces. A toolkit draws through one trait,
`Renderer`; backends implement it for the target.

| Crate | Backend | For |
|---|---|---|
| `fusuma-render` | the trait, geometry, colors, paths, the conformance suite (`no_std`, no allocator) | everyone |
| `sumie` | Fusuma's renderer: CPU RGB565, RGBA8 and one-bit, or GPU with wgpu and WebGPU | every device; screenshots |

The renderer layer of [Fusuma](https://github.com/FusumaLabs/fusuma). It knows nothing about any
operating system and nothing about the toolkit above it.

## Use

```toml
fusuma-render = "0.3"
```

No features are on by default. `bitmap` adds the built-in bitmap fonts, `bitmap-extended` adds more scripts, and
`conformance` exposes the backend test suite.

```rust
use fusuma_render::{Color, Rect, Renderer};

fn card<R: Renderer>(r: &mut R) -> Result<(), R::Error> {
    r.clear(Color::rgb(16, 18, 24))?;
    r.fill_rect(Rect::new(8, 8, 120, 64), 12, Color::rgb(40, 46, 60))
}
```

`TextStyle` carries the same typography request through painting, measurement, caret
positioning, hit testing and selection. Its `size` is the line height. Calling
`.typography(em_pixels, tracking_64)` requests a separate vector em size and
nonnegative letter spacing in 1/64 pixels; `TextStyle::new` without it leaves the
backend's normal font-size selection in place. Bitmap, icon or unsupported backends
may use their closest available fallback, but must use matching geometry for drawing
and measuring. An ink-bounds query is optional and its absence does not mean empty ink.

## What a backend offers beyond the drawing calls

The trait has optional parts with a safe default, so a backend that cannot do them still conforms: `shift_area` (move the
pixels of a scrolled area instead of redrawing them; `false` means "draw it") and `will_draw` (tell a CPU renderer which part a
frame will touch, so it rasterises only that). `Capabilities` says whether alpha and anti-aliasing are real.

`fill_gradient` and `draw_shadow` have defaults made of rectangles, so every backend draws them; sumie draws them exactly.
Layers (opacity, blend and compose modes, filters, masks), transforms and shaders are in the trait, each with a default.
`stroke_path_styled` adds typed caps, joins, miter limits and dash arrays without changing `stroke_path`; it returns `false`
without drawing if the backend cannot implement the requested style. `StrokeStyle::new(width)` gives the legacy stroke.

## Development

`just check-all` runs the gate. Every backend runs `fusuma_render::conformance::run_all` in its tests, so they stay in step.
sumie's one-bit target (`MonoFrame`) cannot: the suite compares colours, and one bit has two. Its tests
draw the same scenes on it and on the colour frame and compare after the threshold. All of them are fuzzed (`fuzz/draw`).

## License

MIT
