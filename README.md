# Fusuma UI Toolkit

[![CI](https://github.com/FusumaLabs/fusuma/actions/workflows/ci.yml/badge.svg)](https://github.com/FusumaLabs/fusuma/actions/workflows/ci.yml)
[![Security](https://github.com/FusumaLabs/fusuma/actions/workflows/security.yml/badge.svg)](https://github.com/FusumaLabs/fusuma/actions/workflows/security.yml)
[![Fuzz](https://github.com/FusumaLabs/fusuma/actions/workflows/fuzz.yml/badge.svg)](https://github.com/FusumaLabs/fusuma/actions/workflows/fuzz.yml)
[![Kani bounded verification](https://github.com/FusumaLabs/fusuma/actions/workflows/kani-tsubo.yml/badge.svg)](https://github.com/FusumaLabs/fusuma/actions/workflows/kani-tsubo.yml)
[![MSRV](https://img.shields.io/badge/MSRV-1.90-blue.svg)](Cargo.toml)
[![no_std](https://img.shields.io/badge/no__std-yes-success.svg)](crates/fusuma-ui)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A native Rust UI toolkit for everything from a microcontroller to a desktop, with no webview, no HTML and no CSS.

A fusuma (襖) is the sliding door of a Japanese room: a paper-covered panel, often painted with ink, that glides in its
track so one room can become two, or three become one. The toolkit works the same way. Panels of a layout slide, stack,
grow and re-flow to fit the room they are in, whether that is a 1.6-inch watch or a wide desktop window, and the same
screen can be arranged in many ways without being rebuilt. The default design carries the ink too: sumi ink on washi
paper.

A UI toolkit that runs smoothly on many platforms, from an ESP32 board to a desktop window, a phone and a browser: the same widgets, layout, focus, scrolling, dialogs and animation,
laid out by screen size. Everything is drawn by Fusuma's own renderer, sumie: on RGBA8 on a desktop, a phone and in a
browser, and on a panel's RGB565 on a microcontroller, with smooth text and shapes on both. Where there is a GPU (a
desktop window, WebGPU in a browser), sumie's GPU engine draws the same picture: to the bit where the
GPU's blend allows it (Metal), within half a level on average elsewhere (Vulkan's lavapipe, Direct3D's WARP). Vello is its reference and
a source of ideas, not a dependency. Fonts, icons, colours and boards are
data (`fusuma.toml`, a font catalog, `board.toml`), not code.

Not published yet: breaking changes are fine.

## Use

Apps add one crate, `fusuma`:

```rust
use fusuma::{ButtonVariant, Style, TextRole, Tree};

fn build(t: &mut Tree<64>) -> Result<(), fusuma::BuildError> {
    let root = t.column(None, Style::new())?;
    t.label(Some(root), "Hello", TextRole::Title)?;
    t.button(Some(root), "Press me", ButtonVariant::Primary)?;
    Ok(())
}
```

```toml
# fusuma.toml: every key is optional
[render]
pixels = "auto"       # auto, rgb565 or rgba8

[fonts]
preset = "legible"    # fusuma, material, legible, plex or noto

[theme]
palette = "washi"     # 27: washi (default, vermilion on sumi and washi) and washi-indigo/-matcha/-kincha/-sakura, cyberdeck and cyberdeck-orange/-cyan/-lime/-magenta/-amber/-violet, fusuma (blue), forest, ocean, petrol, violet, ember, graphite, rose, amber, mint, sky, indigo, slate, crimson, lime
```

Two designs ship, each with its own palettes: **Fusuma** (named for the sliding paper door: sumi ink and washi paper, one
vermilion accent, small corners, a lattice line inside cards, a seal bar on the chosen row) and **Cyberdeck** (near-black,
mono text, outlines, ticks and hatch). The showcase switches both at run time. Design tokens, a spec and an OpenPencil/Figma file are generated from the theme: see [docs/DESIGN.md](docs/DESIGN.md).

`examples/gallery` is the catalogue and the app every host runs: 22 pages in five sections (foundations, input, display, structure, example screens), including effects (gradients, a dashed stroke, a moving shader), a dialog, a text field, every icon and a palette and design switcher.

```
just showcase-desktop          # in a window
just showcase gpu              # in a window, drawn by sumie's GPU engine
just showcase-esp /dev/ttyACM0 # on the connected board (detected), flashed to an OTA slot
just showcase-esp-restore      # boot the board's factory app again
```

## Crates

| Crate | What | `no_std` |
|---|---|---|
| [`fusuma`](crates/fusuma) | **the crate to add**: the toolkit, the renderer choice and sumie behind features (`sumie`, `gpu`, `webgpu`, `fonts-*`, `icons`, `toml`) | with `default-features = false` |
| [`fusuma-ui`](crates/fusuma-ui) | the toolkit: widget tree, layout, theme and palettes, events, focus, scrolling, dialogs, text input, paint | yes, no allocator |
| [`tsubo`](crates/tsubo) | the integer layout vocabulary and flex solver; checked against Taffy | yes, no allocator |
| [`fusuma-anim`](crates/fusuma-anim) | easing, tweens, keyframes, springs, fling decay, clips, in fixed point | yes |
| [`fusuma-render`](crates/fusuma-render) | the `Renderer` trait, geometry, colours, paths, the conformance suite every backend passes | yes |
| [`sumie`](crates/sumie) | Fusuma's renderer: exact-area anti-aliasing, shadows, gradients, images, filters, layers, transforms, text laid out at run time; RGBA8 and RGB565 on the CPU, and a GPU engine on `wgpu` (feature `gpu`, `webgpu` in a browser) | yes (more with `alloc`; not the GPU engine) |
| [`vello-oracle`](crates/vello-oracle) | Vello on the CPU (and the GPU with `gpu`) behind the trait, only to test sumie against (never published) | no |
| [`fusuma-platform-web`](crates/fusuma-platform-web) | the browser host: canvas, touch, IME, ARIA; sumie on the CPU, or on WebGPU with `gpu` | no |
| [`fusuma-text`](crates/fusuma-text) | Parley layout over the linked fonts | with alloc |
| [`fusuma-icons`](crates/fusuma-icons) | every [Lucide](https://lucide.dev/icons/) icon (2431) as a typed `Icon` enum, with the font in three formats, each as SVG, and as Bézier shapes | yes |
| [`fusuma-atlas`](crates/fusuma-atlas) | the glyph atlas types the fonts and icons crates generate | yes |
| [`fusuma-fonts`](crates/fusuma-fonts) | the font catalog: ten OFL families, five presets, one feature each; glyph atlases | yes |
| [`fusuma-platform`](crates/fusuma-platform) | the renderer choice, `fusuma.toml` and board files (catalog: [docs/BOARDS.md](docs/BOARDS.md)) | yes |
| [`fusuma-platform-desktop`](crates/fusuma-platform-desktop) | a window on Linux, macOS and Windows (`winit`) | no |
| [`fusuma-platform-embedded`](crates/fusuma-platform-embedded) | what every board shares: `Board`, `Driver`, the frame step | yes |
| [`fusuma-access`](crates/fusuma-access) | the semantic tree as an AccessKit tree, and what a screen reader asks as calls on the tree (unpublished, std) | no |
| [`fusuma-platform-esp`](crates/fusuma-platform-esp) | ESP-IDF boards described by files, drivers per controller (CO5300, SH8601, RM690B0, ST7789, GC9A01, EK79007, FT3168, FT5x06, CST816, CST92xx, GT911) | no |
| [`fusuma-cells`](crates/fusuma-cells), [`fusuma-platform-tui`](crates/fusuma-platform-tui) | scaffolds of the text UI: a cell grid with ANSI output; a terminal | yes / no |

How the crates are split, and why: [docs/CRATES.md](docs/CRATES.md).

What is built and what comes next: [the roadmap](docs/ROADMAP.md). A renderer crate never depends on the toolkit,
and a platform crate draws nothing itself; CI checks both.

## Development

`just layout-gate` is the check to pass before a layout or toolkit commit (fmt, clippy over the feature sets, release and debug tests,
`no_std`/alloc/wasm builds, node size). `just check-all` runs the quality gate (fmt, clippy, tests, docs, unused dependencies, the layer rules, the Nushell
tests). `just fuzz-all` runs the fuzz targets (nightly). `just fonts-list` and `just fonts-fetch` manage the font
catalog. Scripts are Nushell, in `scripts/`, with their tests.

## License

MIT. The bundled fonts are under the SIL Open Font License 1.1 (`crates/fusuma-fonts/fonts`), the Lucide icons under ISC
(`crates/fusuma-icons/fonts`); their texts travel with them.
