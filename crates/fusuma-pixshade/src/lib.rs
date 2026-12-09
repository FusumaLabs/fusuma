#![doc = include_str!("../README.md")]

mod chain;
mod light;
pub use chain::{CHAIN_MAX, ChainBox, chain_props};
pub use light::{LIGHT_HZ, LightBox, LightBoxWith, LightPicture, LightQuality, SCENES};
/// pixshade itself: the catalogue, chains, presets and the light solver.
pub use pixshade;

use fusuma_render::shader::{Shader, ShaderCx, Uniforms};
use fusuma_render::{Color, Rect, Size};
use fusuma_ui::{Canvas, Description, EventCx, MeasureCx, PaintCx, Widget};
use fusuma_ui::{Colors, Role};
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

/// The props of a [`PixBox`] that plays the generator `id`: its place among [`generators`]. `None` for an id that is not a
/// generator.
#[must_use]
pub fn generator_index(id: &str) -> Option<u16> {
    generators()
        .position(|g| g.id == id)
        .and_then(|n| u16::try_from(n).ok())
}

/// The generators of pixshade's catalogue, in order: what [`PixBox`]'s props count.
pub fn generators() -> impl Iterator<Item = &'static Info> {
    pixshade::catalog()
        .iter()
        .filter(|i| i.kind == Kind::Generator)
}

/// A widget that plays pixshade's `n`th generator ([`generators`]) over its box, in the colours of the theme it is drawn in, so
/// it follows a palette or a mode change with no work from the view. Keep it in a `static`
/// (`static PIX: PixBox = PixBox;`) and use `widget::<PixBox, Msg>(&PIX, 1)`. A number past the last wraps. 64 by 64 unless the
/// style says otherwise; the clock runs while it is shown.
#[derive(Clone, Copy, Debug)]
pub struct PixBox;

impl PixBox {
    /// The shader the props `n` mean, in `colors`.
    #[must_use]
    pub fn shader(n: u16, colors: &Colors) -> PixShader {
        let count = generators().count().max(1);
        let info = generators()
            .nth(usize::from(n) % count)
            .expect("the catalogue has a generator");
        PixShader {
            info,
            pal: palette(colors),
        }
    }
}

impl Widget for PixBox {
    type Props = u16;
    /// The clock in milliseconds.
    type State = u32;
    const ANIMATED: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, _: &u16, _: &u32) -> Size {
        Size::new(64, 64)
    }

    fn paint(&self, cx: &PaintCx<'_, u16, u32>, canvas: &mut dyn Canvas) {
        let shader = Self::shader(*cx.props, &cx.theme.colors);
        canvas.draw_shader(
            Rect::new(0, 0, cx.size.w, cx.size.h),
            8,
            &shader,
            Uniforms::at(*cx.state),
        );
    }

    fn tick(&self, cx: &mut EventCx<'_, u16, u32>, dt_ms: u32) -> bool {
        *cx.state = cx.state.wrapping_add(dt_ms);
        true
    }

    fn describe(&self, _: &u16, _: &u32) -> Description {
        Description::new(Role::Group)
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
    fn a_pix_box_picks_the_nth_generator_wrapping_and_follows_the_theme() {
        let n = generators().count() as u16;
        let dark = Theme::DARK.colors;
        let frame = ShaderCx::new(16, 16, &Uniforms::at(300));
        for (i, g) in generators().enumerate() {
            let want = PixShader::new(g.id, &dark).unwrap().shade(3, 4, &frame);
            assert_eq!(
                PixBox::shader(i as u16, &dark).shade(3, 4, &frame),
                want,
                "{}",
                g.id
            );
            assert_eq!(
                PixBox::shader(i as u16 + n, &dark).shade(3, 4, &frame),
                want,
                "wraps"
            );
        }
        let light = Theme::LIGHT.colors;
        let differs = (0..n).any(|i| {
            PixBox::shader(i, &dark).shade(3, 4, &frame)
                != PixBox::shader(i, &light).shade(3, 4, &frame)
        });
        assert!(differs, "a light theme must not paint like a dark one");
    }

    #[test]
    fn a_generator_is_found_by_its_id() {
        let colors = Theme::DARK.colors;
        let frame = ShaderCx::new(16, 16, &Uniforms::at(300));
        for id in ["plasma", "bars", "gh_meadow", "digital_rain"] {
            let n = generator_index(id).unwrap();
            assert_eq!(
                PixBox::shader(n, &colors).shade(5, 6, &frame),
                PixShader::new(id, &colors).unwrap().shade(5, 6, &frame),
                "{id}"
            );
        }
        assert_eq!(generator_index("crt"), None);
        assert_eq!(generator_index("nope"), None);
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
