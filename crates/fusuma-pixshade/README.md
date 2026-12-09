# fusuma-pixshade

[pixshade](https://crates.io/crates/pixshade)'s generators (`plasma`, `neon_grid`, `tv_snow`, `bars`, and whatever it gains) as
[`fusuma_render::shader::Shader`]s. pixshade knows no UI toolkit and Fusuma knows no pixshade: this crate is the only place the
two meet, so neither depends on the other.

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
brand colours, `warning` the accent. Only **generators** are here: a post effect (`crt`, `vignette`) reads the picture before it,
and a `Shader` gets one pixel at a time. Draw a generator into a box with `Renderer::draw_shader`.
