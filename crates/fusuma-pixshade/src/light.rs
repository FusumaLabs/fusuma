//! Light that casts shadows: pixshade's radiance cascades as a widget, lit in the colours of the theme.
//!
//! [`LightBox`] builds a small scene of lights, walls and glow, solves how the light spreads (soft shadows, light round a corner,
//! lit rims) and draws the result over its box. The scene is solved at a fraction of the box's pixels and sampled up smoothly.
//!
//! What it costs is chosen, and the cheap way is the default: [`LightBox`] solves at [`LightQuality::Fast`], well under a
//! millisecond a solve on the thread that paints. [`LightBoxWith`] takes the quality from the view, so an app can offer
//! [`LightQuality::Sharp`] (true shadows) or [`LightQuality::Fine`] (the paper's bilinear fix on top: no rings, no light through
//! thin walls) as a setting. At any quality the light is solved at most [`LIGHT_HZ`] times a second, whatever the frame rate,
//! and the memory of a solve is kept for the next.

use core::cell::RefCell;

use fusuma_render::shader::{Shader, ShaderCx, Uniforms};
use fusuma_render::{Color, Rect, Size};
use fusuma_ui::{Canvas, Colors, Description, EventCx, MeasureCx, Pack, PaintCx, Role, Widget};
use pixshade::radiance::{Cascades, Cell, Merge, Scene, Solver};
use pixshade::{Vec3, vec3};

/// How many scenes [`LightBox`] knows (its props count them; a number past the last wraps).
pub const SCENES: u16 = 3;

/// How often the light is solved again, a second: the lamps move slowly, so frames in between show the last solve.
pub const LIGHT_HZ: u32 = 30;

/// The most solved pixels along one side: a box is solved at a coarser grid than its own.
const MAX_SIDE: u32 = 96;

/// How much work a solve does. Each step up costs about 3.5 times the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightQuality {
    /// A probe every second solved pixel, plain merging: the cheapest that still looks like light. Shadows are faint and
    /// soft, and a wall thinner than about four solved pixels lets light through.
    #[default]
    Fast,
    /// A probe per solved pixel: shadows as dark and as sharp as the scene makes them.
    Sharp,
    /// [`Sharp`](Self::Sharp) with the bilinear fix of the paper (Osborne and Sannikov, section 2.5): no rings round a lamp,
    /// no light through any wall.
    Fine,
}

impl LightQuality {
    fn cascades(self) -> Cascades {
        match self {
            Self::Fast => Cascades {
                spacing: 2,
                ..Cascades::default()
            },
            Self::Sharp => Cascades::default(),
            Self::Fine => Cascades {
                merge: Merge::Bilinear,
                ..Cascades::default()
            },
        }
    }
}

impl Pack for LightQuality {
    const WORDS: usize = 1;
    fn pack(&self, out: &mut [u32]) {
        out[0] = *self as u32;
    }
    fn unpack(words: &[u32]) -> Self {
        match words[0] {
            1 => Self::Sharp,
            2 => Self::Fine,
            _ => Self::Fast,
        }
    }
}

/// How bright the solved light is drawn: a lamp of 8 lights the far side of its box a little, not all of it.
const GAIN: f32 = 0.7;
/// The absorption at which smoke shows half of its own colour.
const SMOKE: f32 = 0.5;

/// A theme colour as light: decoded with a gamma of 2 (close to sRGB, and a square root brings it back), so that light adds
/// up the way it does on a wall.
fn linear(c: Color) -> Vec3 {
    let v = vec3(f32::from(c.r), f32::from(c.g), f32::from(c.b)) * (1.0 / 255.0);
    vec3(v.x * v.x, v.y * v.y, v.z * v.z)
}

/// A surface of colour `base` (linear) under the light `lit`: unlit it is `base` exactly, so the dark of a scene is the
/// theme's own surface, and no light takes it past white.
fn lit_surface(base: Vec3, lit: Vec3) -> Vec3 {
    let one = |b: f32, l: f32| {
        let l = l.max(0.0);
        b + (1.0 - b) * (l / (1.0 + l))
    };
    vec3(one(base.x, lit.x), one(base.y, lit.y), one(base.z, lit.z))
}

/// Draws the scene `n` at `ms` milliseconds into `s`: what sits where is a fraction of the size, so it looks the same at any
/// resolution.
fn scene(s: &mut Scene, n: u16, ms: u32, primary: Color, warning: Color) {
    let (wf, hf) = (s.width() as f32, s.height() as f32);
    let t = ms as f32 / 1000.0;
    s.clear();
    let warm = linear(primary) * 8.0;
    let cool = linear(warning) * 8.0;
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
}

/// A solved and coloured scene: a picture a shader can sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightPicture {
    w: u32,
    h: u32,
    /// Display colours (gamma encoded), 0 to 1.
    px: Vec<Vec3>,
}

impl LightPicture {
    /// Scene `n` at `ms` for a box of `box_w` by `box_h` pixels, solved the cheap way and coloured with `colors`.
    #[must_use]
    pub fn build(n: u16, box_w: u32, box_h: u32, ms: u32, colors: &Colors) -> Self {
        Self::build_with(LightQuality::Fast, n, box_w, box_h, ms, colors)
    }

    /// [`build`](Self::build) at a chosen quality.
    #[must_use]
    pub fn build_with(
        quality: LightQuality,
        n: u16,
        box_w: u32,
        box_h: u32,
        ms: u32,
        colors: &Colors,
    ) -> Self {
        let mut work = Work::default();
        work.solve(Key::new(quality, n, box_w, box_h, ms, colors));
        work.picture
    }
}

/// What a picture depends on: the same key is the same picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    quality: LightQuality,
    n: u16,
    w: u32,
    h: u32,
    ms: u32,
    colors: [Color; 4],
}

impl Key {
    fn new(quality: LightQuality, n: u16, box_w: u32, box_h: u32, ms: u32, c: &Colors) -> Self {
        let step = box_w.max(box_h).div_ceil(MAX_SIDE).max(1);
        Self {
            quality,
            n: n % SCENES,
            w: (box_w / step).max(1),
            h: (box_h / step).max(1),
            ms,
            colors: [c.background, c.surface_raised, c.primary, c.warning],
        }
    }

    /// The same box showing the same scene, at whatever time.
    fn same_box(&self, o: &Self) -> bool {
        Self { ms: 0, ..*self } == Self { ms: 0, ..*o }
    }
}

/// How many boxes keep their last picture: more light boxes than this on one screen solve on every frame.
const KEPT: usize = 8;

/// What solving needs and leaves: kept by the thread that paints, so a frame asks for no memory and a frame with nothing new
/// solves nothing.
#[derive(Debug)]
struct Work {
    /// One thread: the solve runs inside a frame, the other cores are the app's (and a browser has none to give).
    solver: Solver,
    scene: Scene,
    picture: LightPicture,
    /// What `picture` shows.
    shown: Option<Key>,
    /// The last picture of the other boxes on screen, oldest first: each box is solved at its own rate, not whenever another
    /// one was painted in between.
    kept: Vec<(Key, LightPicture)>,
    /// Solves so far (tests count them).
    solves: u32,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            solver: Solver::with_threads(1),
            scene: Scene::new(0, 0),
            picture: LightPicture {
                w: 1,
                h: 1,
                px: vec![Vec3::default()],
            },
            shown: None,
            kept: Vec::new(),
            solves: 0,
        }
    }
}

impl Work {
    /// The picture of `key`, solved only when it is not the one already here.
    fn picture(&mut self, key: Key) -> &LightPicture {
        if self.shown.is_some_and(|k| !k.same_box(&key)) {
            // another box: put this picture away and take out the one that box showed last
            if let Some(old) = self.shown.take() {
                self.kept.push((old, core::mem::take(&mut self.picture)));
            }
            if let Some(i) = self.kept.iter().position(|(k, _)| k.same_box(&key)) {
                let (k, p) = self.kept.remove(i);
                (self.shown, self.picture) = (Some(k), p);
            }
            if self.kept.len() > KEPT {
                self.kept.remove(0);
            }
        }
        if self.shown != Some(key) {
            self.solve(key);
        }
        &self.picture
    }

    fn solve(&mut self, key: Key) {
        let (w, h) = (key.w, key.h);
        if (self.scene.width(), self.scene.height()) != (w, h) {
            self.scene = Scene::new(w, h);
        }
        let [background, raised, primary, warning] = key.colors;
        scene(&mut self.scene, key.n, key.ms, primary, warning);
        let sc = &self.scene;
        let light = self.solver.solve(sc, &key.quality.cascades());
        let (ground, wall) = (linear(background), linear(raised));
        let at = |x: u32, y: u32| light[y.min(h - 1) as usize * w as usize + x.min(w - 1) as usize];
        let px = &mut self.picture.px;
        px.clear();
        for y in 0..h {
            for x in 0..w {
                let cell = sc.cell(x, y);
                let solid = cell.absorption > 32.0;
                let c = if solid && cell.source == Vec3::default() {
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
                    lit_surface(wall, rim * GAIN)
                } else if cell.absorption > 0.0 {
                    // a lamp shows its own colour; smoke only as much of it as it is thick
                    let own = cell.source * (cell.absorption / (cell.absorption + SMOKE));
                    lit_surface(ground, own + at(x, y) * GAIN)
                } else {
                    lit_surface(ground, at(x, y) * GAIN)
                };
                px.push(vec3(c.x.sqrt(), c.y.sqrt(), c.z.sqrt()));
            }
        }
        (self.picture.w, self.picture.h) = (w, h);
        self.shown = Some(key);
        self.solves += 1;
    }
}

thread_local! {
    static WORK: RefCell<Work> = RefCell::new(Work::default());
}

/// The colour at pixel `x`, `y` of a `frame` from a coarser picture of `w` by `h` colours (0 to 1): bilinear, so the coarse
/// grid does not show as blocks. A picture of nothing is black.
pub(crate) fn sample(px: &[Vec3], w: u32, h: u32, x: u32, y: u32, frame: &ShaderCx) -> Color {
    if w == 0 || h == 0 || px.len() < w as usize * h as usize {
        return Color::rgb(0, 0, 0);
    }
    let u = ((x as f32 + 0.5) * w as f32 / frame.w.max(1) as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let v = ((y as f32 + 0.5) * h as f32 / frame.h.max(1) as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (u as u32, v as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (u - x0 as f32, v - y0 as f32);
    let p = |x: u32, y: u32| px[(y * w + x) as usize];
    let top = p(x0, y0) * (1.0 - fx) + p(x1, y0) * fx;
    let bottom = p(x0, y1) * (1.0 - fx) + p(x1, y1) * fx;
    let c = top * (1.0 - fy) + bottom * fy;
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    Color::rgb(q(c.x), q(c.y), q(c.z))
}

impl Shader for LightPicture {
    fn shade(&self, x: u32, y: u32, frame: &ShaderCx) -> Color {
        sample(&self.px, self.w, self.h, x, y, frame)
    }
}

/// The clock of the solve a frame at `ms` shows: the last step of 1/[`LIGHT_HZ`] s.
pub(crate) fn solved_at(ms: u32) -> u32 {
    let step = 1000 / LIGHT_HZ;
    ms / step * step
}

/// Paints scene `n` at the clock `ms` over a box of `size`, solving only when the last solve shows something else. The clock
/// is cut to steps of 1/[`LIGHT_HZ`] s.
fn paint(
    quality: LightQuality,
    n: u16,
    ms: u32,
    size: Size,
    colors: &Colors,
    canvas: &mut dyn Canvas,
) {
    let key = Key::new(quality, n, size.w, size.h, solved_at(ms), colors);
    let rect = Rect::new(0, 0, size.w, size.h);
    WORK.with(|work| match work.try_borrow_mut() {
        Ok(mut work) => canvas.draw_shader(rect, 8, work.picture(key), Uniforms::at(0)),
        // a light box painted from inside another one's paint: it gets a picture of its own
        Err(_) => {
            let mut own = Work::default();
            canvas.draw_shader(rect, 8, own.picture(key), Uniforms::at(0));
        }
    });
}

/// A widget that lights a scene (props: which, 0 to [`SCENES`] - 1, wrapping) with radiance cascades, in the colours of the theme
/// it is drawn in. Keep it in a `static` (`static LIGHT: LightBox = LightBox;`) and use `widget::<LightBox, Msg>(&LIGHT, 0)`.
/// 64 by 64 unless the style says otherwise; the clock runs while it is shown. It solves the cheap way
/// ([`LightQuality::Fast`]); [`LightBoxWith`] is the same widget at a quality the view chooses.
#[derive(Clone, Copy, Debug)]
pub struct LightBox;

/// [`LightBox`] at a quality the view chooses (props: the scene and the [`LightQuality`]):
/// `widget::<LightBoxWith, Msg>(&LIGHT, (0, LightQuality::Fine))`. For a box that is the point of the screen, or behind a
/// setting; decoration wants [`LightBox`].
#[derive(Clone, Copy, Debug)]
pub struct LightBoxWith;

macro_rules! light_widget {
    ($name:ident, $props:ty, $read:expr) => {
        impl Widget for $name {
            type Props = $props;
            /// The clock in milliseconds.
            type State = u32;
            const ANIMATED: bool = true;

            fn measure(&self, _: &MeasureCx<'_>, _: &$props, _: &u32) -> Size {
                Size::new(64, 64)
            }

            fn paint(&self, cx: &PaintCx<'_, $props, u32>, canvas: &mut dyn Canvas) {
                let read: fn(&$props) -> (u16, LightQuality) = $read;
                let (n, quality) = read(cx.props);
                paint(quality, n, *cx.state, cx.size, &cx.theme.colors, canvas);
            }

            fn tick(&self, cx: &mut EventCx<'_, $props, u32>, dt_ms: u32) -> bool {
                *cx.state = cx.state.wrapping_add(dt_ms);
                true
            }

            fn describe(&self, _: &$props, _: &u32) -> Description {
                Description::new(Role::Group)
            }
        }
    };
}

light_widget!(LightBox, u16, |n| (*n, LightQuality::Fast));
light_widget!(LightBoxWith, (u16, LightQuality), |p| *p);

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
    fn the_cheap_solve_is_the_default_and_the_fine_one_is_asked_for() {
        assert_eq!(LightQuality::default(), LightQuality::Fast);
        let layout = |q: LightQuality| (q.cascades().spacing, q.cascades().merge);
        assert_eq!(layout(LightQuality::Fast), (2, Merge::Plain));
        assert_eq!(layout(LightQuality::Sharp), (1, Merge::Plain));
        assert_eq!(layout(LightQuality::Fine), (1, Merge::Bilinear));
        // a quality survives the trip through a node's props; a word that is none of them is the cheap one
        for q in [LightQuality::Fast, LightQuality::Sharp, LightQuality::Fine] {
            let mut word = [7u32];
            q.pack(&mut word);
            assert_eq!(LightQuality::unpack(&word), q);
        }
        assert_eq!(LightQuality::unpack(&[99]), LightQuality::Fast);
        // both widgets fit in a node (the sizes are checked when the handle is made)
        static PLAIN: LightBox = LightBox;
        static CHOSEN: LightBoxWith = LightBoxWith;
        let _ = (
            fusuma_ui::Handle::new(&PLAIN),
            fusuma_ui::Handle::new(&CHOSEN),
        );
        let c = Theme::DARK.colors;
        assert_eq!(
            LightPicture::build(0, 96, 60, 3491, &c),
            LightPicture::build_with(LightQuality::Fast, 0, 96, 60, 3491, &c)
        );
        // the fine one is another picture of the same scene: the block still shadows
        let p = LightPicture::build_with(LightQuality::Fine, 0, 96, 60, 3491, &c);
        assert_ne!(p, LightPicture::build(0, 96, 60, 3491, &c));
        assert!(at(&p, 0.38, 0.92).luma() > at(&p, 0.52, 0.5).luma() * 1.3);
        // and what the dearer ones buy is a darker shadow: less light gets past the block
        let behind = |q| at(&LightPicture::build_with(q, 0, 96, 60, 3491, &c), 0.52, 0.5).luma();
        assert!(behind(LightQuality::Sharp) < behind(LightQuality::Fast));
        assert!(behind(LightQuality::Fine) <= behind(LightQuality::Sharp));
    }

    #[test]
    fn an_unlit_surface_is_the_theme_s_colour_and_no_light_passes_white() {
        let base = linear(Color::rgb(40, 90, 200));
        assert_eq!(lit_surface(base, Vec3::default()), base);
        assert_eq!(lit_surface(base, vec3(-3.0, f32::MIN, -0.0)), base);
        let (dim, bright, blinding) = (
            lit_surface(base, vec3(0.1, 0.1, 0.1)),
            lit_surface(base, vec3(2.0, 2.0, 2.0)),
            lit_surface(base, vec3(1e9, 1e9, 1e9)),
        );
        assert!(base.x < dim.x && dim.x < bright.x && bright.x < blinding.x);
        assert!(blinding.x <= 1.0 && blinding.y <= 1.0 && blinding.z <= 1.0);
        // in a picture: deep in the block's shadow the ground is within a few steps of the theme's background
        let c = Theme::DARK.colors;
        let mut work = Work::default();
        let key = Key::new(LightQuality::Fine, 1, 96, 60, 0, &c);
        let frame = ShaderCx::new(96, 60, &Uniforms::at(0));
        let got = work.picture(key).shade(2, 2, &frame);
        assert!(got.r >= c.background.r && got.g >= c.background.g && got.b >= c.background.b);
    }

    #[test]
    fn the_light_is_solved_once_for_a_frame_it_already_shows_and_thirty_times_a_second() {
        let c = Theme::DARK.colors;
        let mut work = Work::default();
        let key = |ms| Key::new(LightQuality::Fast, 0, 200, 120, solved_at(ms), &c);
        let first = work.picture(key(1000)).clone();
        // 60 frames a second: five frames from 1000 to 1066 ms are three solves (990, 1023, 1056)
        for ms in [1000, 1016, 1033, 1050, 1066] {
            let _ = work.picture(key(ms));
        }
        assert_eq!(work.solves, 3);
        assert_eq!(
            (solved_at(0), solved_at(32), solved_at(33), solved_at(999)),
            (0, 0, 33, 990)
        );
        // a theme change or another size is another picture; coming back solves again and gives the same
        let mut light = c;
        light.background = Color::rgb(240, 240, 240);
        let _ = work.picture(Key::new(LightQuality::Fast, 0, 200, 120, 990, &light));
        let _ = work.picture(Key::new(LightQuality::Fine, 2, 31, 77, 5, &c));
        assert_eq!(work.solves, 5);
        assert_eq!(*work.picture(key(1000)), first);
        assert_eq!(first, LightPicture::build(0, 200, 120, 990, &c));
    }

    #[test]
    fn boxes_on_one_screen_are_each_solved_at_their_own_rate() {
        let c = Theme::DARK.colors;
        let mut work = Work::default();
        let key = |n, ms| Key::new(LightQuality::Fast, n, 120, 80, solved_at(ms), &c);
        // three boxes painted in turn, two frames inside one step of the light's clock: three solves, not six
        let mut first = Vec::new();
        for ms in [1000, 1016] {
            for n in 0..3 {
                let p = work.picture(key(n, ms)).clone();
                if ms == 1000 {
                    first.push(p);
                } else {
                    assert_eq!(p, first[usize::from(n)], "box {n} shows its own picture");
                }
            }
        }
        assert_eq!(work.solves, 3);
        assert_ne!(first[0], first[1]);
        // the next step solves each once more
        for n in 0..3 {
            let _ = work.picture(key(n, 1040));
        }
        assert_eq!(work.solves, 6);
        // more boxes than are kept still paint right: the oldest is solved again
        for n in 0..(KEPT as u32 + 3) {
            let _ = work.picture(Key::new(LightQuality::Fast, 0, 40 + n, 30, 0, &c));
        }
        assert!(work.kept.len() <= KEPT);
        assert_eq!(
            *work.picture(key(1, 1040)),
            LightPicture::build(1, 120, 80, solved_at(1040), &c)
        );
    }

    #[test]
    fn a_picture_of_nothing_is_black_not_a_panic() {
        let frame = ShaderCx::new(8, 8, &Uniforms::at(0));
        assert_eq!(
            LightPicture::default().shade(3, 3, &frame),
            Color::rgb(0, 0, 0)
        );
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
