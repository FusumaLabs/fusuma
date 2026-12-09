#![doc = include_str!("../README.md")]

use fusuma_render::Color;
use fusuma_render::shader::{Shader, ShaderCx};
use fusuma_ui::Colors;
use pixshade::{Ctx, Info, Kind, ShaderPalette, vec2};

/// The id is not a generator of pixshade's catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownGenerator(pub String);

impl core::fmt::Display for UnknownGenerator {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "`{}` is not a pixshade generator", self.0)
    }
}

impl std::error::Error for UnknownGenerator {}

/// A pixshade generator as a Fusuma [`Shader`].
#[derive(Clone, Copy, Debug)]
pub struct PixShader {
    info: &'static Info,
    pal: ShaderPalette,
}

/// A palette from a theme: ground and lines from the neutrals, the two brand colours from the primary action, the accent from
/// the warning colour.
#[must_use]
pub fn palette(colors: &Colors) -> ShaderPalette {
    let v = |c: Color| [u32::from(c.r), u32::from(c.g), u32::from(c.b)];
    ShaderPalette::new(
        v(colors.background),
        v(colors.text),
        v(colors.primary),
        v(colors.primary_hover),
        v(colors.warning),
    )
}

impl PixShader {
    /// The generator `id` (`"plasma"`, `"neon_grid"`, ...), coloured by `colors`.
    ///
    /// # Errors
    /// The id is not in the catalogue, or names a post effect.
    pub fn new(id: &str, colors: &Colors) -> Result<Self, UnknownGenerator> {
        let info = pixshade::by_id(id)
            .filter(|i| i.kind == Kind::Generator)
            .ok_or_else(|| UnknownGenerator(id.to_string()))?;
        Ok(Self {
            info,
            pal: palette(colors),
        })
    }

    /// The same generator with another theme.
    #[must_use]
    pub fn themed(mut self, colors: &Colors) -> Self {
        self.pal = palette(colors);
        self
    }
}

fn quantize(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

impl Shader for PixShader {
    fn shade(&self, x: u32, y: u32, frame: &ShaderCx) -> Color {
        let (w, h) = (frame.w.max(1), frame.h.max(1));
        let ctx = Ctx::new(w, h, frame.time_ms as f32 / 1000.0, self.pal);
        let uv = vec2((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        let c = self.info.generate(uv, &ctx).unwrap_or_default();
        Color::rgb(quantize(c.x), quantize(c.y), quantize(c.z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::Rect;
    use fusuma_render::shader::{Uniforms, paint_runs};
    use fusuma_ui::Theme;
    use pixshade::{Chain, cpu};

    #[test]
    fn it_paints_what_pixshade_renders() {
        let colors = Theme::DARK.colors;
        for id in ["plasma", "neon_grid", "tv_snow", "bars"] {
            let shader = PixShader::new(id, &colors).unwrap();
            let (w, h, ms) = (24, 12, 1700);
            let want = cpu::render(
                &Chain::new(&[id]).unwrap(),
                w,
                h,
                1.7,
                1.0,
                &palette(&colors),
            );
            let frame = ShaderCx::new(w, h, &Uniforms::at(ms));
            for (x, y) in [(0, 0), (5, 3), (23, 11), (12, 6)] {
                let i = ((y * w + x) * 4) as usize;
                let c = shader.shade(x, y, &frame);
                assert_eq!(
                    [c.b, c.g, c.r, c.a],
                    [want[i], want[i + 1], want[i + 2], want[i + 3]],
                    "{id} at {x},{y}"
                );
            }
        }
    }

    #[test]
    fn a_post_effect_or_a_typo_is_refused() {
        let colors = Theme::DARK.colors;
        assert_eq!(
            PixShader::new("crt", &colors).unwrap_err(),
            UnknownGenerator("crt".into())
        );
        assert!(
            PixShader::new("nope", &colors)
                .unwrap_err()
                .to_string()
                .contains("nope")
        );
    }

    #[test]
    fn the_theme_colours_the_picture() {
        let mut a = Theme::DARK.colors;
        let mut b = Theme::DARK.colors;
        a.primary = Color::rgb(0, 0, 255);
        b.primary = Color::rgb(255, 0, 0);
        let frame = ShaderCx::new(16, 16, &Uniforms::at(0));
        let on = |c: &Colors| PixShader::new("bars", c).unwrap().shade(1, 1, &frame);
        let moved = PixShader::new("bars", &a)
            .unwrap()
            .themed(&b)
            .shade(1, 1, &frame);
        assert_eq!(moved, on(&b));
        assert_ne!(on(&a), on(&b));
    }

    #[test]
    fn it_fills_a_box_through_the_renderer_contract() {
        let shader = PixShader::new("plasma", &Theme::DARK.colors).unwrap();
        let mut pixels = 0u32;
        let rect = Rect::new(3, 4, 20, 10);
        paint_runs::<()>(rect, &shader, &Uniforms::at(0), |r, c| {
            assert_eq!(c.a, 255);
            assert!(r.x >= 3 && r.y >= 4 && r.y < 14 && r.x + r.w as i32 <= 23);
            pixels += r.w * r.h;
            Ok(())
        })
        .unwrap();
        assert_eq!(pixels, 200);
    }
}
