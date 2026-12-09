//! Light that casts shadows: pixshade's radiance cascades as a widget, lit in the colours of the theme.
//!
//! [`LightBox`] builds a small scene of lights, walls and glow, solves how the light spreads (soft shadows, light round a corner,
//! lit rims) and draws the result over its box. The scene is solved at a fraction of the box's pixels and sampled up smoothly, so a
//! frame costs a few milliseconds on one core.

use fusuma_render::shader::{Shader, ShaderCx, Uniforms};
use fusuma_render::{Color, Rect, Size};
use fusuma_ui::{Canvas, Colors, Description, EventCx, MeasureCx, PaintCx, Role, Widget};
use pixshade::radiance::{Cascades, Cell, Scene, solve_on};
use pixshade::{Vec3, vec3};

/// How many scenes [`LightBox`] knows (its props count them; a number past the last wraps).
pub const SCENES: u16 = 3;

/// The most solved pixels along one side: a box is solved at a coarser grid than its own.
const MAX_SIDE: u32 = 96;

fn rgb(c: Color) -> Vec3 {
    vec3(f32::from(c.r), f32::from(c.g), f32::from(c.b)) * (1.0 / 255.0)
}

/// The scene `n` at `ms` milliseconds for a grid of `w` by `h`: what sits where is a fraction of the size, so it looks the same at
/// any resolution.
fn scene(n: u16, w: u32, h: u32, ms: u32, colors: &Colors) -> Scene {
    let (wf, hf) = (w as f32, h as f32);
    let t = ms as f32 / 1000.0;
    let mut s = Scene::new(w, h);
    let warm = rgb(colors.primary) * 8.0;
    let cool = rgb(colors.warning) * 8.0;
    match n % SCENES {
        // One lamp circling two blocks: the blocks throw shadows that sweep round.
        0 => {
            s.fill_rect(wf * 0.40, hf * 0.22, wf * 0.46, hf * 0.58, Cell::wall());
            s.fill_rect(wf * 0.62, hf * 0.50, wf * 0.82, hf * 0.58, Cell::wall());
            let a = t * 0.9;
            s.fill_disc(
                wf * 0.5 + a.cos() * wf * 0.36,
                hf * 0.5 + a.sin() * hf * 0.36,
                hf * 0.07,
                Cell::light(warm),
            );
        }
        // Two lamps in two colours, one wall between them.
        1 => {
            s.fill_rect(wf * 0.48, hf * 0.15, wf * 0.52, hf * 0.85, Cell::wall());
            let (a, b) = ((t * 0.7).sin(), (t * 0.9 + 1.0).sin());
            s.fill_disc(wf * 0.2, hf * (0.5 + a * 0.3), hf * 0.05, Cell::light(warm));
            s.fill_disc(wf * 0.8, hf * (0.5 + b * 0.3), hf * 0.05, Cell::light(cool));
        }
        // A lamp behind drifting smoke: a thin glow dims it and tints what it lights.
        _ => {
            s.fill_disc(wf * 0.5, hf * 0.5, hf * 0.06, Cell::light(warm));
            for i in 0..3 {
                let p = t * 0.4 + i as f32 * 2.1;
                s.fill_disc(
                    wf * 0.5 + p.cos() * wf * 0.22,
                    hf * 0.5 + (p * 1.3).sin() * hf * 0.2,
                    hf * 0.16,
                    Cell::glow(cool * 0.12, 0.08),
                );
            }
            s.fill_rect(wf * 0.70, hf * 0.30, wf * 0.74, hf * 0.70, Cell::wall());
        }
    }
    s
}

/// A solved and coloured scene: a picture a shader can sample.
#[derive(Clone, Debug, PartialEq)]
pub struct LightPicture {
    w: u32,
    h: u32,
    px: Vec<Vec3>,
}

impl LightPicture {
    /// Scene `n` at `ms` for a box of `box_w` by `box_h` pixels, solved and coloured with `colors`.
    #[must_use]
    pub fn build(n: u16, box_w: u32, box_h: u32, ms: u32, colors: &Colors) -> Self {
        let step = box_w.max(box_h).div_ceil(MAX_SIDE).max(1);
        let (w, h) = ((box_w / step).max(1), (box_h / step).max(1));
        let sc = scene(n, w, h, ms, colors);
        // Spacing 2: 3.5 times cheaper than 1 for a softer penumbra (see `pixshade::radiance`'s cost table); this runs every frame.
        let layout = Cascades {
            spacing: 2,
            ..Cascades::default()
        };
        let light = solve_on(1, &sc, &layout);
        let ground = rgb(colors.background);
        let wall = rgb(colors.surface_raised);
        let at = |x: u32, y: u32| light[y.min(h - 1) as usize * w as usize + x.min(w - 1) as usize];
        let mut px = Vec::with_capacity(light.len());
        for y in 0..h {
            for x in 0..w {
                let cell = sc.cell(x, y);
                let solid = cell.absorption > 32.0;
                let (base, lit) = if solid && cell.source == Vec3::default() {
                    // a wall is lit by what shines on the air beside it
                    let rim = [
                        at(x.saturating_sub(1), y),
                        at(x + 1, y),
                        at(x, y.saturating_sub(1)),
                        at(x, y + 1),
                    ]
                    .into_iter()
                    .fold(Vec3::default(), |a, b| {
                        if b.luma() > a.luma() { b } else { a }
                    });
                    (wall, rim * 0.8)
                } else if cell.absorption > 0.0 {
                    (cell.source, at(x, y))
                } else {
                    (ground, at(x, y))
                };
                let c = base + lit * 2.4;
                let tone = |v: f32| v.max(0.0) / (1.0 + v.max(0.0)) * 1.3;
                px.push(vec3(tone(c.x), tone(c.y), tone(c.z)));
            }
        }
        Self { w, h, px }
    }
}

impl Shader for LightPicture {
    fn shade(&self, x: u32, y: u32, frame: &ShaderCx) -> Color {
        // Bilinear, so the coarse grid does not show as blocks.
        let u = ((x as f32 + 0.5) * self.w as f32 / frame.w.max(1) as f32 - 0.5)
            .clamp(0.0, (self.w - 1) as f32);
        let v = ((y as f32 + 0.5) * self.h as f32 / frame.h.max(1) as f32 - 0.5)
            .clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (u as u32, v as u32);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (u - x0 as f32, v - y0 as f32);
        let p = |x: u32, y: u32| self.px[(y * self.w + x) as usize];
        let top = p(x0, y0) * (1.0 - fx) + p(x1, y0) * fx;
        let bottom = p(x0, y1) * (1.0 - fx) + p(x1, y1) * fx;
        let c = top * (1.0 - fy) + bottom * fy;
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        Color::rgb(q(c.x), q(c.y), q(c.z))
    }
}

/// A widget that lights a scene (props: which, 0 to [`SCENES`] - 1, wrapping) with radiance cascades, in the colours of the theme
/// it is drawn in. Keep it in a `static` (`static LIGHT: LightBox = LightBox;`) and use `widget::<LightBox, Msg>(&LIGHT, 0)`.
/// 64 by 64 unless the style says otherwise; the clock runs while it is shown.
#[derive(Clone, Copy, Debug)]
pub struct LightBox;

impl Widget for LightBox {
    type Props = u16;
    /// The clock in milliseconds.
    type State = u32;
    const ANIMATED: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, _: &u16, _: &u32) -> Size {
        Size::new(64, 64)
    }

    fn paint(&self, cx: &PaintCx<'_, u16, u32>, canvas: &mut dyn Canvas) {
        let pic = LightPicture::build(*cx.props, cx.size.w, cx.size.h, *cx.state, &cx.theme.colors);
        canvas.draw_shader(
            Rect::new(0, 0, cx.size.w, cx.size.h),
            8,
            &pic,
            Uniforms::at(0),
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

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_ui::Theme;

    fn at(p: &LightPicture, fx: f32, fy: f32) -> Vec3 {
        p.px[((fy * p.h as f32) as u32 * p.w + (fx * p.w as f32) as u32) as usize]
    }

    #[test]
    fn a_wall_throws_a_shadow() {
        // Scene 0 at 3491 ms: the lamp is at the far left (0.14, 0.5) and the block (0.40-0.46 across, 0.22-0.58 down) is in the way
        // of the point (0.52, 0.5). The point (0.38, 0.92) is as far from the lamp (about 35 grid pixels) and in the open.
        let p = LightPicture::build(0, 96, 60, 3491, &Theme::DARK.colors);
        let open = at(&p, 0.38, 0.92);
        let behind = at(&p, 0.52, 0.5);
        assert!(
            open.luma() > behind.luma() * 1.3,
            "open {open:?} behind the block {behind:?}"
        );
    }

    #[test]
    fn the_theme_colours_the_light() {
        let (mut a, mut b) = (Theme::DARK.colors, Theme::DARK.colors);
        a.primary = Color::rgb(255, 0, 0);
        b.primary = Color::rgb(0, 0, 255);
        let (pa, pb) = (
            LightPicture::build(0, 64, 40, 0, &a),
            LightPicture::build(0, 64, 40, 0, &b),
        );
        let (ca, cb) = (at(&pa, 0.9, 0.5), at(&pb, 0.9, 0.5));
        assert!(
            ca.x > ca.z && cb.z > cb.x,
            "red light is redder, blue bluer: {ca:?} {cb:?}"
        );
        let ground_a = Theme::DARK.colors.background;
        let mut c = Theme::DARK.colors;
        c.background = Color::rgb(200, 200, 200);
        assert_ne!(
            at(&LightPicture::build(1, 64, 40, 0, &c), 0.05, 0.05),
            at(
                &LightPicture::build(1, 64, 40, 0, &Theme::DARK.colors),
                0.05,
                0.05
            ),
            "{ground_a:?}"
        );
    }

    #[test]
    fn the_light_moves_with_the_clock() {
        let c = Theme::DARK.colors;
        assert_ne!(
            LightPicture::build(0, 64, 40, 0, &c),
            LightPicture::build(0, 64, 40, 1500, &c)
        );
        assert_eq!(
            LightPicture::build(0, 64, 40, 700, &c),
            LightPicture::build(0, 64, 40, 700, &c)
        );
    }

    #[test]
    fn a_scene_number_wraps_and_any_size_is_safe() {
        let c = Theme::DARK.colors;
        assert_eq!(
            LightPicture::build(SCENES, 40, 30, 5, &c),
            LightPicture::build(0, 40, 30, 5, &c)
        );
        for (w, h) in [(0, 0), (1, 1), (2, 700), (700, 2), (513, 301)] {
            for n in 0..SCENES {
                let p = LightPicture::build(n, w, h, 123, &c);
                assert!(p.w >= 1 && p.h >= 1 && p.w <= MAX_SIDE && p.h <= MAX_SIDE);
                let frame = ShaderCx::new(w.max(1), h.max(1), &Uniforms::at(0));
                let _ = p.shade(w.saturating_sub(1), h.saturating_sub(1), &frame);
            }
        }
    }

    #[test]
    fn sampling_blends_between_solved_pixels_not_blocks() {
        let c = Theme::DARK.colors;
        let p = LightPicture::build(0, 400, 240, 0, &c);
        let frame = ShaderCx::new(400, 240, &Uniforms::at(0));
        // across a box 4x the solved grid, no two neighbours jump by more than a smooth ramp
        let jump = (0..399).map(|x| {
            let (a, b) = (p.shade(x, 120, &frame), p.shade(x + 1, 120, &frame));
            u32::from(a.r.abs_diff(b.r)).max(u32::from(a.g.abs_diff(b.g)))
        });
        let worst = jump.max().unwrap_or(0);
        assert!(
            worst < 40,
            "a step of {worst} between neighbours means blocks"
        );
    }
}
