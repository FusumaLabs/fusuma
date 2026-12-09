# fusuma-pixshade

[pixshade](https://crates.io/crates/pixshade) in Fusuma: its 117 generators as [`fusuma_render::shader::Shader`]s, whole chains
with post effects as a widget, and its radiance cascades as light. pixshade knows no UI toolkit and Fusuma knows no pixshade:
this crate is the only place the two meet, so neither depends on the other. It re-exports `pixshade` (the catalogue, families,
groups, presets).

```rust
use fusuma_pixshade::PixShader;
use fusuma_render::shader::{Shader, ShaderCx, Uniforms};
use fusuma_ui::{Colors, Theme};

let shader = PixShader::new("neon_grid", &Theme::DARK.colors)?;
let frame = ShaderCx::new(64, 32, &Uniforms::at(1500));
let colour = shader.shade(10, 5, &frame);
assert_eq!(colour.a, 255);
# Ok::<(), fusuma_pixshade::UnknownGenerator>(())
```

The theme's colours drive the picture: `background` and `text` are the ground and the lines, `primary` and `primary_hover` the two
brand colours, `warning` the accent.

| | what it draws | cost |
|---|---|---|
| `PixShader`, `PixBox` | one generator, a pixel at a time (`generator_index("plasma")` is a `PixBox`'s props) | only the pixels drawn, every frame |
| `ChainBox` | a generator and up to three post effects (`ChainBox::parse` of `neon_grid`, `crt` joined by a bar is its props) | the chain on the CPU at 160 pixels a side at most, 30 times a second |
| `LightBox`, `LightBoxWith` | a lit scene with soft shadows | see Light |

A post effect (`crt`, `vignette`) reads the picture before it, and a `Shader` gets one pixel at a time: that is why a chain is
rendered to a small picture first. All of them run only while they are on screen, and none is on unless a view puts it there.

## Light

`LightBox` is pixshade's radiance cascades (2D light with soft shadows, Osborne and Sannikov, arXiv:2408.14425) as a widget,
lit in the theme's colours. It solves the cheap way and at most 30 times a second. `LightBoxWith` takes a `LightQuality` from
the view (`Fast`, `Sharp`, `Fine`; each step costs about 3.5 times the one before), so the better light can sit behind a
setting that is off by default:

```rust,ignore
static LIGHT: LightBoxWith = LightBoxWith;
let quality = if state.fine_light { LightQuality::Fine } else { LightQuality::Fast };
widget::<LightBoxWith, Msg>(&LIGHT, (0, quality))
```
