# Fusuma UI Toolkit

A native Rust UI toolkit for screens from a microcontroller to a desktop. This is the one crate to add; the
rest is behind features.

```toml
fusuma = "0.3"                                                   # toolkit, plus sumie on RGBA8
fusuma = { version = "0.3", default-features = false }           # no_std: the toolkit and the renderer trait only
fusuma = { version = "0.3", default-features = false, features = ["sumie", "fonts-fusuma", "toml"] }  # a chip
```

| Path | What |
|---|---|
| `fusuma::Tree`, `Button`, ... | the widget tree, layout, theme, events (crate `fusuma-ui`) |
| `fusuma::render` | the `Renderer` trait, geometry, colour, text (crate `fusuma-render`) |
| `fusuma::anim` | easing, tweens, springs (crate `fusuma-anim`) |
| `fusuma::text` | Parley layout over the linked fonts, with a cache (crate `fusuma-text`, feature `text`) |
| `fusuma::fonts` | the font families, presets and icons linked (crate `fusuma-fonts`): feature `fonts`, presets `fonts-fusuma` (default), `fonts-material`, `fonts-legible`, `fonts-plex`, `fonts-noto`, `fonts-all`, and `icons` |
| `fusuma::platform` | which renderer a machine draws with, and the settings that override it |
| `fusuma::sumie` | the renderer (feature `sumie`, default): RGB565 for a panel, RGBA8 for a window; `sumie::new`, `sumie::png` with `png`. Its features follow `fusuma`'s: `alloc`, `fonts`, `text` (run-time text, default), `icons`, `png` |

Features are additive. The smaller crates stay usable alone for a firmware that only needs drawing.
