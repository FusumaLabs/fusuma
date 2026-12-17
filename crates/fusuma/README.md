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
| `fusuma::sumie` | the renderer (feature `sumie`, default): CPU RGB565, RGBA8 and one-bit, or GPU with `gpu` / `webgpu`; `sumie::new`, `sumie::png` with `png` |

Features are additive. The smaller crates stay usable alone for a firmware that only needs drawing.

The defaults are `std`, `sumie`, `text` and `fonts-fusuma`. Other features include `alloc`, `box-model`, `async`,
`ui-data`, `toml`, `gpu`, `webgpu`, `fonts` and the `fonts-*` presets, `icons`, `icons-all`, `bitmap-extended`,
`avatars`, `vector`, `charts`, `png` and the debugging aid `check-layout`.

```rust
use fusuma::{ButtonVariant, Style, TextRole, Tree};

let mut tree = Tree::<8>::new();
let root = tree.column(None, Style::new()).unwrap();
tree.label(Some(root), "Hello", TextRole::Title).unwrap();
tree.button(Some(root), "Press me", ButtonVariant::Primary).unwrap();
```

## Licence

MIT.
