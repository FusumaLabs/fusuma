//! Effects that move: a shimmer, CRT scanlines, a pulsing glow and a drifting aurora, each one widget ([`Fx`]) with a
//! [`FxSpec`] that says which and how (period, width, direction, strength, colour). All integer arithmetic and gradients, so
//! they draw the same on every renderer that blends; where nothing blends they are the plain base.
//!
//! The *shimmer* is for every design (a loading block). The *scanlines* and the *glow* belong to Cyberdeck (a terminal glass,
//! a lit edge); the *aurora* to Fusuma (calm, soft colour behind glass). Nothing stops a design using the others.

use fusuma_render::effects::Gradient;
use fusuma_render::{Color, PathCmd, Point, Rect, Size};

use crate::custom::{Canvas, EventCx, MeasureCx, Pack, PaintCx, Widget};
use crate::fx_tex::{self, border_len, border_point};
use crate::theme::Theme;

/// Which effect an [`Fx`] draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxKind {
    /// A light band that sweeps over a block.
    Shimmer,
    /// Fine dark lines like a CRT, and a bright bar that rolls down.
    Scanlines,
    /// The edge of a block lit from inside, breathing.
    Glow,
    /// Two soft discs of colour that drift.
    Aurora,
    /// A bright spot that runs around the border with a fading tail (Dodai's border chase).
    Chase,
    /// A slanted clear-coat glint that sweeps across, like light on a windscreen.
    Glint,
    /// An inner shadow: dark rings pulled in from the edge, fading inward; a sunken surface.
    Depth,
    /// Bracket marks in the four corners.
    Brackets,
    /// A hairline rim lit from the top left.
    Rim,
    /// A faint slanted band that crosses now and then, then rests.
    Sheen,
    /// Bursts of split colour and sideways slices, now and then.
    Glitch,
    /// Diagonal hairlines.
    Hatch,
    /// Diagonal hairlines both ways.
    Crosshatch,
    /// A fine grid with a stronger line every fifth.
    Grid,
    /// A grid of dots.
    Dots,
    /// Slanted stripes.
    Stripes,
    /// A checkerboard.
    Checker,
    /// Warning tape along the top and bottom edge.
    Hazard,
    /// Television snow.
    Snow,
    /// A loading placeholder: the chase where the design asks for it (`decor.chase_loading`, Cyberdeck), the shimmer elsewhere.
    Loading,
}

impl FxKind {
    /// Every kind, in the order it is stored.
    pub const ALL: [Self; 20] = [
        Self::Shimmer,
        Self::Scanlines,
        Self::Glow,
        Self::Aurora,
        Self::Chase,
        Self::Glint,
        Self::Depth,
        Self::Brackets,
        Self::Rim,
        Self::Sheen,
        Self::Glitch,
        Self::Hatch,
        Self::Crosshatch,
        Self::Grid,
        Self::Dots,
        Self::Stripes,
        Self::Checker,
        Self::Hazard,
        Self::Snow,
        Self::Loading,
    ];
}

/// Which way a sweep (shimmer, roll) goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sweep {
    /// Left to right.
    Right,
    /// Right to left.
    Left,
    /// Top to bottom.
    Down,
    /// Bottom to top.
    Up,
}

/// The colour of the light of an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// White: a glint on any surface.
    White,
    /// The main action's colour.
    Accent,
    /// The text colour.
    Text,
    /// The info colour.
    Info,
    /// The success colour.
    Success,
    /// The danger colour.
    Danger,
}

impl Light {
    const ALL: [Self; 6] = [
        Self::White,
        Self::Accent,
        Self::Text,
        Self::Info,
        Self::Success,
        Self::Danger,
    ];

    /// The colour in `theme`.
    #[must_use]
    pub const fn color(self, theme: &Theme) -> Color {
        match self {
            Self::White => Color::rgb(255, 255, 255),
            Self::Accent => theme.colors.primary,
            Self::Text => theme.colors.text,
            Self::Info => theme.colors.info,
            Self::Success => theme.colors.success,
            Self::Danger => theme.colors.danger,
        }
    }
}

/// What an [`Fx`] draws and how: made with [`FxSpec::shimmer`], [`scanlines`](Self::scanlines), [`glow`](Self::glow) or
/// [`aurora`](Self::aurora), each with sensible numbers, then changed with the setters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FxSpec {
    /// Which effect.
    pub kind: FxKind,
    /// One turn of the motion in milliseconds; 0 stops it (a still frame).
    pub period_ms: u16,
    /// The size of the part that moves, in thousandths of the length (a shimmer's band, a roll's bar); a scanline's gap in
    /// pixels; a glow's depth in pixels; an aurora's disc as thousandths of the height.
    pub size: u16,
    /// The way a sweep goes.
    pub direction: Sweep,
    /// How strong the light is, 0 to 255 (its alpha).
    pub strength: u8,
    /// The colour of the light.
    pub light: Light,
    /// The corners of the block in pixels.
    pub round: u8,
}

impl FxSpec {
    /// A shimmer: a white band of a third of the length every 1.4 s, left to right, at 90 of 255. Dodai's busy button uses
    /// 1.4 s and 0.4.
    #[must_use]
    pub const fn shimmer() -> Self {
        Self {
            kind: FxKind::Shimmer,
            period_ms: 1400,
            size: 400,
            direction: Sweep::Right,
            strength: 90,
            light: Light::White,
            round: 4,
        }
    }

    /// CRT lines every 3 pixels at 70 of 255, and a bar of the accent colour rolling down every 5 s.
    #[must_use]
    pub const fn scanlines() -> Self {
        Self {
            kind: FxKind::Scanlines,
            period_ms: 5000,
            size: 3,
            direction: Sweep::Down,
            strength: 70,
            light: Light::Accent,
            round: 0,
        }
    }

    /// An edge lit 10 pixels deep in the accent colour, breathing every 2.4 s.
    #[must_use]
    pub const fn glow() -> Self {
        Self {
            kind: FxKind::Glow,
            period_ms: 2400,
            size: 10,
            direction: Sweep::Right,
            strength: 150,
            light: Light::Accent,
            round: 4,
        }
    }

    /// Two discs (the accent and the info colour) a little over the height, drifting once every 12 s.
    #[must_use]
    pub const fn aurora() -> Self {
        Self {
            kind: FxKind::Aurora,
            period_ms: 12_000,
            size: 1200,
            direction: Sweep::Right,
            strength: 120,
            light: Light::Accent,
            round: 8,
        }
    }

    /// A spot with a tail of 30 % of the border running around every 2.6 s, in the accent colour, on square corners.
    #[must_use]
    pub const fn chase() -> Self {
        Self {
            kind: FxKind::Chase,
            period_ms: 2600,
            size: 300,
            direction: Sweep::Right,
            strength: 255,
            light: Light::Accent,
            round: 0,
        }
    }

    /// A slanted glint a fifth of the width, across every 3 s, white.
    #[must_use]
    pub const fn glint() -> Self {
        Self {
            kind: FxKind::Glint,
            period_ms: 3000,
            size: 220,
            direction: Sweep::Right,
            strength: 110,
            light: Light::White,
            round: 6,
        }
    }

    /// An inner shadow of six rings, the surface sunk in.
    #[must_use]
    pub const fn depth() -> Self {
        Self {
            kind: FxKind::Depth,
            period_ms: 0,
            size: 0,
            direction: Sweep::Right,
            strength: 200,
            light: Light::Text,
            round: 6,
        }
    }

    /// Bracket marks in the four corners in the accent colour.
    #[must_use]
    pub const fn brackets() -> Self {
        Self {
            kind: FxKind::Brackets,
            period_ms: 0,
            size: 0,
            direction: Sweep::Right,
            strength: 230,
            light: Light::Accent,
            round: 0,
        }
    }

    /// A hairline rim lit from the top left.
    #[must_use]
    pub const fn rim() -> Self {
        Self {
            kind: FxKind::Rim,
            period_ms: 0,
            size: 0,
            direction: Sweep::Right,
            strength: 255,
            light: Light::Accent,
            round: 6,
        }
    }

    /// A faint band that crosses a sixth of the width every 4 s (for 45 % of the time, then rests).
    #[must_use]
    pub const fn sheen() -> Self {
        Self {
            kind: FxKind::Sheen,
            period_ms: 4000,
            size: 160,
            direction: Sweep::Right,
            strength: 90,
            light: Light::White,
            round: 6,
        }
    }

    /// A 260 ms burst of split colour and slices every 2.2 s.
    #[must_use]
    pub const fn glitch() -> Self {
        Self {
            kind: FxKind::Glitch,
            period_ms: 2200,
            size: 0,
            direction: Sweep::Right,
            strength: 150,
            light: Light::Accent,
            round: 0,
        }
    }

    /// Diagonal lines every 8 px.
    #[must_use]
    pub const fn hatch() -> Self {
        Self {
            kind: FxKind::Hatch,
            period_ms: 0,
            size: 8,
            direction: Sweep::Right,
            strength: 150,
            light: Light::Text,
            round: 6,
        }
    }

    /// Diagonal lines both ways every 9 px.
    #[must_use]
    pub const fn crosshatch() -> Self {
        Self {
            kind: FxKind::Crosshatch,
            period_ms: 0,
            size: 9,
            direction: Sweep::Right,
            strength: 150,
            light: Light::Text,
            round: 6,
        }
    }

    /// A grid every 12 px, a stronger line every fifth.
    #[must_use]
    pub const fn grid() -> Self {
        Self {
            kind: FxKind::Grid,
            period_ms: 0,
            size: 12,
            direction: Sweep::Right,
            strength: 120,
            light: Light::Text,
            round: 6,
        }
    }

    /// A dot every 8 px.
    #[must_use]
    pub const fn dots() -> Self {
        Self {
            kind: FxKind::Dots,
            period_ms: 0,
            size: 8,
            direction: Sweep::Right,
            strength: 170,
            light: Light::Text,
            round: 6,
        }
    }

    /// Slanted stripes 18 px apart.
    #[must_use]
    pub const fn stripes() -> Self {
        Self {
            kind: FxKind::Stripes,
            period_ms: 0,
            size: 9,
            direction: Sweep::Right,
            strength: 130,
            light: Light::Text,
            round: 6,
        }
    }

    /// A checkerboard of 8 px cells.
    #[must_use]
    pub const fn checker() -> Self {
        Self {
            kind: FxKind::Checker,
            period_ms: 0,
            size: 8,
            direction: Sweep::Right,
            strength: 110,
            light: Light::Text,
            round: 6,
        }
    }

    /// Warning tape along the top and bottom edge.
    #[must_use]
    pub const fn hazard() -> Self {
        Self {
            kind: FxKind::Hazard,
            period_ms: 0,
            size: 10,
            direction: Sweep::Right,
            strength: 230,
            light: Light::Danger,
            round: 6,
        }
    }

    /// Television snow in 3 px cells, new every 42 ms.
    #[must_use]
    pub const fn snow() -> Self {
        Self {
            kind: FxKind::Snow,
            period_ms: 600,
            size: 3,
            direction: Sweep::Right,
            strength: 110,
            light: Light::Text,
            round: 6,
        }
    }

    /// A loading placeholder: the design's own busy look (a chase in Cyberdeck, a shimmer elsewhere), 1.4 s a turn.
    #[must_use]
    pub const fn loading() -> Self {
        Self {
            kind: FxKind::Loading,
            period_ms: 1400,
            size: 350,
            direction: Sweep::Right,
            strength: 200,
            light: Light::Accent,
            round: 4,
        }
    }

    /// With one turn of the motion taking `ms` milliseconds; 0 stops it.
    #[must_use]
    pub const fn period(mut self, ms: u16) -> Self {
        self.period_ms = ms;
        self
    }

    /// With the moving part this size (see [`size`](Self::size)).
    #[must_use]
    pub const fn size(mut self, size: u16) -> Self {
        self.size = size;
        self
    }

    /// With the sweep going this way.
    #[must_use]
    pub const fn direction(mut self, direction: Sweep) -> Self {
        self.direction = direction;
        self
    }

    /// With the light this strong (0 to 255).
    #[must_use]
    pub const fn strength(mut self, strength: u8) -> Self {
        self.strength = strength;
        self
    }

    /// With the light this colour.
    #[must_use]
    pub const fn light(mut self, light: Light) -> Self {
        self.light = light;
        self
    }

    /// With corners this round.
    #[must_use]
    pub const fn round(mut self, px: u8) -> Self {
        self.round = px;
        self
    }
}

impl Pack for FxSpec {
    const WORDS: usize = 2;

    fn pack(&self, out: &mut [u32]) {
        out[0] = u32::from(self.period_ms) | u32::from(self.size) << 16;
        out[1] = (self.kind as u32)
            | (self.direction as u32) << 8
            | (self.light as u32) << 12
            | u32::from(self.strength) << 16
            | u32::from(self.round) << 24;
    }

    fn unpack(w: &[u32]) -> Self {
        let direction = match w[1] >> 8 & 15 {
            0 => Sweep::Right,
            1 => Sweep::Left,
            2 => Sweep::Down,
            _ => Sweep::Up,
        };
        Self {
            kind: FxKind::ALL[((w[1] & 255) as usize).min(FxKind::ALL.len() - 1)],
            period_ms: w[0] as u16,
            size: (w[0] >> 16) as u16,
            direction,
            strength: (w[1] >> 16) as u8,
            light: Light::ALL[((w[1] >> 12) & 15).min(5) as usize],
            round: (w[1] >> 24) as u8,
        }
    }
}

/// Where a band `band` long that sweeps a length `len` starts at `phase_ms` of a `period_ms` turn: it enters from before the
/// start (`-band`) and leaves past the end (`len`), at an even speed. A period of 0 puts it at the start.
#[must_use]
pub const fn sweep_start(phase_ms: u32, period_ms: u32, len: u32, band: u32) -> i32 {
    if period_ms == 0 {
        return -(band as i32);
    }
    let phase = phase_ms % period_ms;
    let travel = (len + band) as u64;
    (phase as u64 * travel / period_ms as u64) as i32 - band as i32
}

/// A triangle wave: 0 at the start of the turn, 1000 half way, 0 at the end. A period of 0 gives 1000 (lit, still).
#[must_use]
pub const fn breathe(phase_ms: u32, period_ms: u32) -> u32 {
    if period_ms == 0 {
        return 1000;
    }
    let p = (phase_ms % period_ms) as u64 * 2000 / period_ms as u64;
    (if p <= 1000 { p } else { 2000 - p }) as u32
}

/// The card a light effect plays on: a vertical wash from the accent-tinted raised surface down to the plain one, so a light
/// has something to show against.
fn base(canvas: &mut dyn Canvas, rect: Rect, round: u32, theme: &Theme) {
    let c = &theme.colors;
    let top = fx_tex::mix(c.surface_raised, c.primary, 140);
    canvas.fill_gradient(rect, round, Gradient::vertical(top, c.surface));
}

/// Two bars like lines of text, so an edge effect has a subject to frame.
fn subject(canvas: &mut dyn Canvas, size: Size, theme: &Theme) {
    let (w, h) = (size.w as i32, size.h as i32);
    let ink = with_alpha(theme.colors.text, 70);
    let (x, bar) = (w / 8, (h / 9).max(2));
    let y = h * 2 / 5;
    canvas.fill_rect(Rect::new(x, y, (w * 5 / 8) as u32, bar as u32), 1, ink);
    canvas.fill_rect(
        Rect::new(x, y + bar * 2, (w * 3 / 8) as u32, bar as u32),
        1,
        with_alpha(theme.colors.text, 40),
    );
}

/// A slanted band `bw` wide starting at `x`, brighter in the middle.
fn slant(canvas: &mut dyn Canvas, h: i32, x: i32, bw: i32, light: Color, a: u32) {
    let p = Point::new;
    let mut strip = |x: i32, bw: i32, a: u32| {
        let path = [
            PathCmd::MoveTo(p(x + h, 0)),
            PathCmd::LineTo(p(x + h + bw, 0)),
            PathCmd::LineTo(p(x + bw, h)),
            PathCmd::LineTo(p(x, h)),
            PathCmd::Close,
        ];
        canvas.fill_path(&path, with_alpha(light, a));
    };
    strip(x, bw, a / 3);
    strip(x + bw / 4, bw / 2, a);
}

/// The effect widget: put it in a view with `widget(&FX, spec)` (or [`shimmer`](https://docs.rs/fusuma) and the other
/// builders of the toolkit). It is the whole block: a base colour with the light on it.
#[derive(Clone, Copy, Debug)]
pub struct Fx;

/// The one [`Fx`] every view points at.
pub static FX: Fx = Fx;

fn with_alpha(c: Color, a: u32) -> Color {
    c.with_alpha(a.min(255) as u8)
}

/// The path of a rectangle with round corners (for a clip).
fn rounded(rect: Rect, r: i32) -> [PathCmd; 10] {
    let (x0, y0) = (rect.x, rect.y);
    let (x1, y1) = (rect.x + rect.w as i32, rect.y + rect.h as i32);
    let k = r * 5523 / 10_000;
    let p = Point::new;
    [
        PathCmd::MoveTo(p(x0 + r, y0)),
        PathCmd::LineTo(p(x1 - r, y0)),
        PathCmd::CubicTo(p(x1 - r + k, y0), p(x1, y0 + r - k), p(x1, y0 + r)),
        PathCmd::LineTo(p(x1, y1 - r)),
        PathCmd::CubicTo(p(x1, y1 - r + k), p(x1 - r + k, y1), p(x1 - r, y1)),
        PathCmd::LineTo(p(x0 + r, y1)),
        PathCmd::CubicTo(p(x0 + r - k, y1), p(x0, y1 - r + k), p(x0, y1 - r)),
        PathCmd::LineTo(p(x0, y0 + r)),
        PathCmd::CubicTo(p(x0, y0 + r - k), p(x0 + r - k, y0), p(x0 + r, y0)),
        PathCmd::Close,
    ]
}

/// Cuts the canvas to the block (round where the canvas can); the caller restores.
fn clip_block(canvas: &mut dyn Canvas, rect: Rect, round: u32) {
    canvas.save();
    let r = round.min(rect.w / 2).min(rect.h / 2) as i32;
    if r > 0 && canvas.clip_path(&rounded(rect, r)) {
        return;
    }
    canvas.clip(rect);
}

/// A band of light, `band` long from `start` along the sweep, fading in and out: the gradient is transparent at both ends.
fn band(
    canvas: &mut dyn Canvas,
    size: Size,
    dir: Sweep,
    start: i32,
    len: u32,
    light: Color,
    alpha: u32,
) {
    let (clear, lit) = (with_alpha(light, 0), with_alpha(light, alpha));
    let horizontal = matches!(dir, Sweep::Right | Sweep::Left);
    let start = match dir {
        Sweep::Left | Sweep::Up => {
            let total = if horizontal { size.w } else { size.h } as i32;
            total - start - len as i32
        }
        _ => start,
    };
    let rect = if horizontal {
        Rect::new(start, 0, len, size.h)
    } else {
        Rect::new(0, start, size.w, len)
    };
    let g = if horizontal {
        Gradient::horizontal(clear, clear)
    } else {
        Gradient::vertical(clear, clear)
    };
    canvas.fill_gradient(rect, 0, g.stop(500, lit));
}

impl Widget for Fx {
    type Props = FxSpec;
    /// The clock of the effect in milliseconds, within one turn.
    type State = u32;
    const ANIMATED: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, p: &FxSpec, _: &u32) -> Size {
        match p.kind {
            FxKind::Shimmer | FxKind::Loading => Size::new(96, 16),
            _ => Size::new(120, 64),
        }
    }

    fn paint(&self, cx: &PaintCx<'_, FxSpec, u32>, canvas: &mut dyn Canvas) {
        let (s, c) = (cx.props, &cx.theme.colors);
        let rect = Rect::new(0, 0, cx.size.w, cx.size.h);
        let round = u32::from(s.round);
        let light = s.light.color(cx.theme);
        let strength = u32::from(s.strength);
        let clock = *cx.state;
        let period = u32::from(s.period_ms);
        let kind = match s.kind {
            FxKind::Loading if cx.theme.decor.chase_loading => FxKind::Chase,
            FxKind::Loading => FxKind::Shimmer,
            k => k,
        };
        // As a placeholder the shimmer is a quiet white glint, not the accent at full strength.
        let (light, strength) = if s.kind == FxKind::Loading && kind == FxKind::Shimmer {
            (Light::White.color(cx.theme), strength / 2)
        } else {
            (light, strength)
        };
        match kind {
            FxKind::Shimmer => {
                canvas.fill_rect(rect, round, c.surface_raised);
                if period == 0 {
                    return;
                }
                let along = if matches!(s.direction, Sweep::Right | Sweep::Left) {
                    cx.size.w
                } else {
                    cx.size.h
                };
                let len = (along * u32::from(s.size).min(1000) / 1000).max(1);
                clip_block(canvas, rect, round);
                band(
                    canvas,
                    cx.size,
                    s.direction,
                    sweep_start(clock, period, along, len),
                    len,
                    light,
                    strength,
                );
                canvas.restore();
            }
            FxKind::Scanlines => {
                canvas.fill_rect(rect, round, c.background);
                clip_block(canvas, rect, round);
                if period != 0 {
                    let along = cx.size.h;
                    let len = (along / 4).max(4);
                    band(
                        canvas,
                        cx.size,
                        s.direction,
                        sweep_start(clock, period, along, len),
                        len,
                        light,
                        strength / 3,
                    );
                }
                let gap = u32::from(s.size).max(2) as i32;
                let dark = Color::rgba(0, 0, 0, s.strength);
                let mut y = gap - 1;
                while y < cx.size.h as i32 {
                    canvas.fill_rect(Rect::new(0, y, cx.size.w, 1), 0, dark);
                    y += gap;
                }
                canvas.restore();
            }
            FxKind::Glow => {
                base(canvas, rect, round, cx.theme);
                clip_block(canvas, rect, round);
                let lit = 400 + breathe(clock, period) * 600 / 1000;
                let depth = u32::from(s.size)
                    .max(1)
                    .min(cx.size.w / 2)
                    .min(cx.size.h / 2);
                for i in 0..depth {
                    // Brightest at the edge, none at the depth: a ring a pixel wide for each step.
                    let a = strength * lit / 1000 * (depth - i) / depth * (depth - i) / depth;
                    let at = i as i32;
                    let r = Rect::new(at, at, cx.size.w - 2 * i, cx.size.h - 2 * i);
                    canvas.stroke_rect(r, round.saturating_sub(i), 1, with_alpha(light, a));
                }
                canvas.restore();
            }
            FxKind::Chase | FxKind::Loading => {
                let loading = s.kind == FxKind::Loading;
                if loading {
                    // A placeholder is a flat, sunken slab with no outline: the light is all there is to see.
                    canvas.fill_rect(rect, round, c.surface);
                } else {
                    base(canvas, rect, round, cx.theme);
                    canvas.stroke_rect(rect, round, 1, with_alpha(light, strength / 8));
                }
                let (w, h) = (cx.size.w as i32, cx.size.h as i32);
                let big = i32::from(loading);
                let r = round as i32;
                let perim = border_len(w, h, r) as u32;
                let tail = (perim * u32::from(s.size).min(1000) / 1000).max(2) as i32;
                let mut head = (clock * perim).checked_div(period).unwrap_or(0) as i32;
                if s.direction == Sweep::Left {
                    head = perim as i32 - head;
                }
                let sign = if s.direction == Sweep::Left { -1 } else { 1 };
                let mut d = 0;
                while d < tail {
                    let (x, y) = border_point(head - sign * d, w, h, r);
                    let fade = (tail - d) as u32;
                    let a = strength * fade / tail as u32 * fade / tail as u32;
                    if d < 6 {
                        // A halo round the head, so it reads as a lit spot and not a pixel.
                        let k = 2 + 2 * big;
                        canvas.fill_rect(
                            Rect::new(x - k, y - k, (2 * k + 1) as u32, (2 * k + 1) as u32),
                            2,
                            with_alpha(light, a / 4),
                        );
                    }
                    let k = 1 + big;
                    canvas.fill_rect(
                        Rect::new(x - k, y - k, (2 * k + 1) as u32, (2 * k + 1) as u32),
                        1,
                        with_alpha(light, a),
                    );
                    d += 2;
                }
            }
            FxKind::Glint => {
                base(canvas, rect, round, cx.theme);
                clip_block(canvas, rect, round);
                let (w, h) = (cx.size.w as i32, cx.size.h as i32);
                let bw = (w * i32::from(s.size).min(1000) / 1000).max(4);
                let x = sweep_start(clock, period, (w + h) as u32, bw as u32);
                slant(canvas, h, x, bw, light, strength);
                canvas.restore();
            }
            FxKind::Depth => {
                base(canvas, rect, round, cx.theme);
                subject(canvas, cx.size, cx.theme);
                clip_block(canvas, rect, round);
                fx_tex::depth(canvas, cx.size.w, cx.size.h, round, strength);
                canvas.restore();
            }
            FxKind::Brackets => {
                base(canvas, rect, round, cx.theme);
                subject(canvas, cx.size, cx.theme);
                fx_tex::brackets(
                    canvas,
                    cx.size.w,
                    cx.size.h,
                    round,
                    with_alpha(light, strength),
                );
            }
            FxKind::Rim => {
                base(canvas, rect, round, cx.theme);
                subject(canvas, cx.size, cx.theme);
                fx_tex::rim(canvas, cx.size.w, cx.size.h, round, light, strength);
            }
            FxKind::Sheen => {
                base(canvas, rect, round, cx.theme);
                subject(canvas, cx.size, cx.theme);
                clip_block(canvas, rect, round);
                let (w, h) = (cx.size.w as i32, cx.size.h as i32);
                let at = clock % period.max(1);
                // The band crosses in the first 45 % of the turn and rests for the rest.
                if period != 0 && at * 100 < period * 45 {
                    let bw = (w * i32::from(s.size).min(1000) / 1000).max(8);
                    let x = sweep_start(at * 100 / 45, period, (w + h) as u32, bw as u32);
                    slant(canvas, h, x, bw, light, strength);
                }
                canvas.restore();
            }
            FxKind::Glitch => {
                base(canvas, rect, round, cx.theme);
                subject(canvas, cx.size, cx.theme);
                clip_block(canvas, rect, round);
                let at = clock % period.max(1);
                // A still glitch shows one frame of a burst; a moving one bursts for 260 ms of every turn.
                if period == 0 || at < 260 {
                    let frame = if period == 0 { 3 } else { (clock / 42) as i32 };
                    fx_tex::glitch(
                        canvas,
                        cx.size,
                        round,
                        [light, c.info, c.text],
                        strength,
                        frame,
                    );
                }
                canvas.restore();
            }
            FxKind::Hatch
            | FxKind::Crosshatch
            | FxKind::Grid
            | FxKind::Dots
            | FxKind::Stripes
            | FxKind::Checker
            | FxKind::Hazard
            | FxKind::Snow => {
                canvas.fill_rect(rect, round, c.surface);
                clip_block(canvas, rect, round);
                let tex = match kind {
                    FxKind::Hatch => fx_tex::Tex::Hatch,
                    FxKind::Crosshatch => fx_tex::Tex::Crosshatch,
                    FxKind::Grid => fx_tex::Tex::Grid,
                    FxKind::Dots => fx_tex::Tex::Dots,
                    FxKind::Stripes => fx_tex::Tex::Stripes,
                    FxKind::Checker => fx_tex::Tex::Checker,
                    FxKind::Hazard => fx_tex::Tex::Hazard,
                    _ => fx_tex::Tex::Static,
                };
                let frame = (clock / 42) as i32;
                fx_tex::texture(
                    canvas,
                    tex,
                    cx.size,
                    u32::from(s.size),
                    light,
                    strength,
                    frame,
                );
                canvas.restore();
            }
            FxKind::Aurora => {
                base(canvas, rect, round, cx.theme);
                clip_block(canvas, rect, round);
                let d = (cx.size.h * u32::from(s.size) / 1000).max(8);
                let (w, h) = (cx.size.w as i32, cx.size.h as i32);
                let x_span = (w - d as i32).max(0);
                let y_span = (h - d as i32).max(0);
                let wave =
                    |offset: u32, turns: u32| breathe(clock * turns + offset, period.max(1)) as i32;
                let quiet = period == 0;
                for (k, colour) in [light, c.info].into_iter().enumerate() {
                    let (a, b) = if quiet {
                        (500, 500)
                    } else if k == 0 {
                        (wave(0, 1), wave(period / 4, 2))
                    } else {
                        (1000 - wave(0, 1), 1000 - wave(period / 4, 2))
                    };
                    let at = Point::new(
                        x_span * a / 1000 - d as i32 / 4,
                        y_span * b / 1000 - d as i32 / 4,
                    );
                    let disc = Rect::new(at.x, at.y, d, d);
                    let g = Gradient::radial(with_alpha(colour, strength), with_alpha(colour, 0));
                    canvas.fill_gradient(disc, d / 2, g);
                }
                canvas.restore();
            }
        }
    }

    fn tick(&self, cx: &mut EventCx<'_, FxSpec, u32>, dt_ms: u32) -> bool {
        let period = u32::from(cx.props.period_ms);
        if period == 0 {
            return false;
        }
        // Aurora runs two turns of its second wave in one period, so the clock keeps a few periods: wrap the sum, not each.
        *cx.state = (*cx.state + dt_ms) % (period * 2);
        true
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use fusuma_render::{Probe, Renderer};
    use fusuma_render_vello_cpu::VelloCpu;

    use super::*;
    use crate::tree::{Length, Style, Tree};

    const THEME: Theme = Theme::DARK;

    /// A 60x20 block of `spec` after `ms` of the clock, drawn on 60x20 glass.
    fn drawn(spec: FxSpec, ms: u32) -> VelloCpu {
        drawn_in(&THEME, spec, ms)
    }

    fn drawn_in(theme: &Theme, spec: FxSpec, ms: u32) -> VelloCpu {
        let mut s = fusuma_render_vello_cpu::new(60, 20).unwrap();
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        t.custom(
            Some(root),
            &FX,
            spec,
            Style::new()
                .width(Length::Fixed(60))
                .height(Length::Fixed(20)),
        )
        .unwrap();
        t.update(&s, theme, Rect::new(0, 0, 60, 20));
        for _ in 0..ms / 10 {
            t.advance(theme, 10);
        }
        t.update(&s, theme, Rect::new(0, 0, 60, 20));
        s.clear(Color::BLACK).unwrap();
        t.paint(&mut s, theme).unwrap();
        s
    }

    fn px(s: &VelloCpu, x: i32, y: i32) -> Color {
        s.pixel(x, y).unwrap()
    }

    #[test]
    fn a_spec_survives_packing_in_every_field() {
        for kind in [
            FxKind::Shimmer,
            FxKind::Scanlines,
            FxKind::Glow,
            FxKind::Aurora,
        ] {
            for (direction, light) in [
                (Sweep::Right, Light::White),
                (Sweep::Left, Light::Accent),
                (Sweep::Down, Light::Danger),
                (Sweep::Up, Light::Success),
            ] {
                let spec = FxSpec {
                    kind,
                    period_ms: 65_535,
                    size: 1234,
                    direction,
                    strength: 201,
                    light,
                    round: 17,
                };
                let mut w = [0u32; 2];
                spec.pack(&mut w);
                assert_eq!(FxSpec::unpack(&w), spec);
            }
        }
    }

    #[test]
    fn a_sweep_enters_before_the_start_crosses_at_an_even_speed_and_leaves_past_the_end() {
        // A band of 20 over a length of 80: it starts 20 before, ends at 80, in 1000 ms.
        assert_eq!(sweep_start(0, 1000, 80, 20), -20);
        assert_eq!(sweep_start(500, 1000, 80, 20), 30);
        assert_eq!(sweep_start(999, 1000, 80, 20), 79);
        assert_eq!(sweep_start(1000, 1000, 80, 20), -20, "a new turn");
        assert_eq!(sweep_start(250, 1000, 80, 20), 5, "even");
        assert_eq!(sweep_start(77, 0, 80, 20), -20, "stopped");
        assert_eq!(breathe(0, 1000), 0);
        assert_eq!(breathe(250, 1000), 500);
        assert_eq!(breathe(500, 1000), 1000);
        assert_eq!(breathe(750, 1000), 500);
        assert_eq!(breathe(5, 0), 1000);
    }

    #[test]
    fn a_shimmer_puts_its_light_where_the_clock_says_and_goes_the_way_it_is_told() {
        let spec = FxSpec::shimmer().period(1000).size(250).strength(255);
        let base = px(&drawn(spec, 0), 30, 10);
        // Band of 15: at 400 ms it starts at 0.4*75-15 = 15 and lights 15..30, brightest in the middle (22).
        let s = drawn(spec, 400);
        let lit = |s: &VelloCpu, x| {
            let c = px(s, x, 10);
            u32::from(c.r) + u32::from(c.g) + u32::from(c.b)
        };
        let dark = lit(&s, 50);
        assert!(lit(&s, 22) > dark + 150, "the middle of the band is lit");
        assert!(lit(&s, 22) > lit(&s, 16), "and brighter than its edge");
        assert!(lit(&s, 4) <= dark + 3, "nothing before the band");
        // Right to left puts the same moment mirrored.
        let l = drawn(spec.direction(Sweep::Left), 400);
        assert!(lit(&l, 59 - 22) > dark + 150, "mirrored");
        assert!(lit(&l, 22) <= dark + 3);
        // Down puts the band on a row.
        let d = drawn(spec.direction(Sweep::Down), 400);
        assert!(lit(&d, 30) >= dark, "a band across the width");
        // Stopped, it is the plain block; and the light is the one asked for.
        assert_eq!(px(&drawn(spec.period(0), 300), 22, 10), base);
        let red = drawn(spec.light(Light::Danger), 400);
        let c = px(&red, 22, 10);
        assert!(c.r > c.b, "{c:?}");
    }

    #[test]
    fn scanlines_darken_every_gap_th_row_and_a_bar_rolls_down_the_glass() {
        let spec = FxSpec::scanlines().size(4).strength(200).period(1000);
        let s = drawn(spec, 0);
        let bg = THEME.colors.background;
        // Rows 3, 7, 11 are dark lines; the rows between are the glass.
        for y in [3, 7, 11] {
            assert!(
                px(&s, 40, y).r < bg.r.max(20),
                "line at {y}: {:?}",
                px(&s, 40, y)
            );
        }
        assert_eq!(px(&s, 40, 5), bg);
        // A wider gap leaves more clear rows.
        let wide = drawn(spec.size(8), 0);
        assert_eq!(px(&wide, 40, 3), bg);
        assert!(px(&wide, 40, 7).r < bg.r.max(20));
        // The roll lights a row that was plain before: at the middle of the turn it is near the middle of the height.
        let rolled = drawn(spec.strength(255).light(Light::White), 500);
        let sum = |c: Color| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
        assert!(
            sum(px(&rolled, 40, 10)) > sum(px(&s, 40, 9)) + 20,
            "{:?}",
            px(&rolled, 40, 10)
        );
    }

    #[test]
    fn a_glow_is_brightest_at_the_edge_fades_inward_and_breathes() {
        let spec = FxSpec::glow().period(1000).size(8).strength(255).round(0);
        let at_peak = drawn(spec, 500);
        let at_rest = drawn(spec, 0);
        let plain = drawn(spec.strength(0), 0);
        let sum = |c: Color| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
        // How far a pixel is from the same pixel with no light.
        let lit = |s: &VelloCpu, y: i32| sum(px(s, 30, y)).abs_diff(sum(px(&plain, 30, y)));
        assert!(lit(&at_peak, 0) > 20, "the edge is lit");
        assert!(lit(&at_peak, 0) > lit(&at_peak, 5), "fading inward");
        assert_eq!(
            px(&at_peak, 30, 10),
            px(&plain, 30, 10),
            "the middle is not"
        );
        let (peak, rest) = (lit(&at_peak, 0), lit(&at_rest, 0));
        assert!(peak > rest, "{peak} against {rest}: breathing");
    }

    #[test]
    fn an_aurora_drifts_and_stays_inside_its_block() {
        let spec = FxSpec::aurora().period(1000).strength(255).size(1000);
        let a = drawn(spec, 0);
        let b = drawn(spec, 250);
        let mut moved = false;
        for x in (0..60).step_by(3) {
            moved |= px(&a, x, 10) != px(&b, x, 10);
        }
        assert!(moved, "the discs moved");
        let tinted = |s: &VelloCpu| {
            (0..60)
                .filter(|&x| px(s, x, 10) != THEME.colors.surface)
                .count()
        };
        assert!(tinted(&a) > 10, "there is colour: {}", tinted(&a));
        // Still, it does not move.
        assert_eq!(
            drawn(spec.period(0), 0).pixel(10, 10),
            drawn(spec.period(0), 500).pixel(10, 10)
        );
    }

    #[test]
    fn the_clock_wraps_and_a_stopped_effect_asks_for_no_frames() {
        let mut s = fusuma_render_vello_cpu::new(60, 20).unwrap();
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        t.custom(Some(root), &FX, FxSpec::shimmer().period(100), Style::new())
            .unwrap();
        t.update(&s, &THEME, Rect::new(0, 0, 60, 20));
        for _ in 0..100 {
            assert!(
                t.advance(&THEME, 37),
                "a running effect wants the next frame"
            );
        }
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        t.custom(Some(root), &FX, FxSpec::shimmer().period(0), Style::new())
            .unwrap();
        t.update(&s, &THEME, Rect::new(0, 0, 60, 20));
        s.clear(Color::BLACK).unwrap();
        assert!(!t.advance(&THEME, 16), "a stopped one does not");
    }

    /// A frosted 30x30 card over a bright backdrop, on glass that cannot blur, painted with `theme`.
    fn frosted(theme: &Theme) -> Color {
        let mut s = fusuma_render_vello_cpu::new(40, 40).unwrap();
        let mut t = Tree::<4>::new();
        let card = t
            .column(
                None,
                Style::new()
                    .width(Length::Fixed(30))
                    .height(Length::Fixed(30))
                    .background(crate::theme::Surface::Frost),
            )
            .unwrap();
        t.update(&s, theme, Rect::new(5, 5, 30, 30));
        s.clear(Color::rgb(255, 255, 255)).unwrap();
        t.paint(&mut s, theme).unwrap();
        let r = t.rect(card).unwrap();
        s.pixel(r.x + 15, r.y + 15).unwrap()
    }

    #[test]
    fn frosted_glass_takes_its_blur_and_tint_from_the_theme() {
        let card = THEME.colors.surface;
        // A tint of 255 is the card colour; less lets the picture behind show.
        let solid = frosted(&THEME.with_frost(6, 255));
        assert_eq!(solid, card, "a full tint is the card colour");
        let plain = frosted(&THEME);
        assert_ne!(
            plain, card,
            "the default lets a little of what is behind through"
        );
        let sum = |c: Color| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
        let clear = frosted(&THEME.with_frost(6, 10));
        assert!(
            sum(clear) > sum(plain) && sum(plain) > sum(solid),
            "a thinner tint is clearer: {clear:?} {plain:?} {solid:?}"
        );
        // No blur is clear glass with the same tint, not a solid card.
        assert!(sum(frosted(&THEME.with_frost(0, 140))) > sum(solid) + 100);
        assert_eq!(THEME.with_frost(9, 77).decor.frost_blur, 9);
        assert_eq!(THEME.with_frost(9, 77).decor.frost_tint, 77);
        assert_eq!(
            (THEME.decor.frost_blur, THEME.decor.frost_tint),
            (6, 140),
            "the defaults"
        );
    }

    #[test]
    fn the_chase_spot_runs_the_border_and_the_glint_sweeps_across() {
        let sum = |c: Color| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
        let spec = FxSpec::chase().period(1000).size(100).light(Light::White);
        let plain = drawn(spec.strength(0), 0);
        let bg = |x, y| sum(px(&plain, x, y));
        // At the start of the turn the head is at the top left and the tail behind it wraps to the left edge.
        let a = drawn(spec, 0);
        assert!(sum(px(&a, 1, 1)) > bg(1, 1) + 100, "the head is lit");
        assert!(sum(px(&a, 30, 10)) == bg(30, 10), "the inside is not");
        // Half a turn on it is on the opposite corner.
        let b = drawn(spec, 500);
        assert!(
            sum(px(&b, 58, 18)) > bg(58, 18) + 100,
            "{:?}",
            px(&b, 58, 18)
        );
        assert!(
            sum(px(&b, 57, 19)) > bg(57, 19) + 100,
            "on the bottom edge, going left"
        );
        assert!(
            sum(px(&b, 1, 1)) < bg(1, 1) + 60,
            "and has left the first corner"
        );
        // Left runs the other way: a quarter of the border back, so the tail trails the other side.
        let l = drawn(spec.direction(Sweep::Left), 250);
        let r = drawn(spec, 250);
        assert_ne!(l.pixel(40, 1), r.pixel(40, 1));
        // The glint: a slanted band that is lit in its middle at the middle of the turn and not at the start.
        let g = FxSpec::glint().period(1000).strength(255).size(300);
        let (mid, start) = (
            sum(px(&drawn(g, 500), 50, 10)),
            sum(px(&drawn(g, 0), 50, 10)),
        );
        assert!(mid > start + 150, "{mid} {start}");
        // Slanted: the lit column on the top row is further right than on the bottom row.
        let d = drawn(g, 500);
        let col = |y| (0..60).max_by_key(|&x| sum(px(&d, x, y))).unwrap();
        assert!(col(1) > col(18), "{} {}", col(1), col(18));
    }

    fn sum(c: Color) -> u32 {
        u32::from(c.r) + u32::from(c.g) + u32::from(c.b)
    }

    #[test]
    fn every_kind_survives_packing() {
        for kind in FxKind::ALL {
            let spec = FxSpec {
                kind,
                ..FxSpec::shimmer()
            };
            let mut w = [0u32; 2];
            spec.pack(&mut w);
            assert_eq!(FxSpec::unpack(&w).kind, kind);
        }
    }

    #[test]
    fn the_border_follows_round_corners_and_never_cuts_them() {
        for r in [0, 4, 10, 40] {
            let (w, h) = (60, 20);
            let len = border_len(w, h, r);
            let eff = r.min(29).min(9);
            let mut last = border_point(0, w, h, r);
            for at in 1..=len {
                let (x, y) = border_point(at, w, h, r);
                assert!(
                    (1..=w - 1).contains(&x) && (1..=h - 1).contains(&y),
                    "r{r} at {at}: {x},{y}"
                );
                assert!(
                    (x - last.0).abs() <= 2 && (y - last.1).abs() <= 2,
                    "r{r}: a jump at {at}: {last:?} to {x},{y}"
                );
                // Inside the corner square the point is on the arc, not the sharp corner.
                if x < 1 + eff && y < 1 + eff {
                    let (dx, dy) = (1 + eff - x, 1 + eff - y);
                    assert!(
                        dx * dx + dy * dy <= (eff + 1) * (eff + 1),
                        "r{r}: {x},{y} is outside the arc"
                    );
                }
                last = (x, y);
            }
            // The lengths are the straight parts plus four quarter circles.
            assert!(
                (len - (2 * (58 - 2 * eff) + 2 * (18 - 2 * eff) + 4 * eff * 1571 / 1000)).abs()
                    <= 1,
                "r{r}: {len}"
            );
        }
        assert_eq!(
            border_point(0, 60, 20, 0),
            (1, 1),
            "a square border starts at the corner"
        );
        assert_ne!(
            border_point(0, 60, 20, 8),
            (1, 1),
            "a round one starts after the curve"
        );
    }

    #[test]
    fn a_round_chase_lights_the_curve_where_a_square_one_has_a_corner() {
        let spec = FxSpec::chase()
            .period(1000)
            .size(100)
            .light(Light::White)
            .strength(255);
        let plain = |r: u8| drawn(spec.round(r).strength(0), 0);
        // A quarter of the way round, on a 60 x 20 block the head is at the right edge; step back through the corner at 0.
        let lit = |r: u8, ms: u32, x: i32, y: i32| {
            sum(px(&drawn(spec.round(r), ms), x, y)).abs_diff(sum(px(&plain(r), x, y)))
        };
        // Arc of radius 8 centred (51, 9): the point at 45 degrees is (51 + 5, 9 - 5) = (56, 4). Time for it: top 42 + 6 round.
        let perim = border_len(60, 20, 8) as u32;
        let ms = (42 + 6) * 1000 / perim;
        assert!(lit(8, ms, 56, 4) > 150, "the head sits on the curve");
        assert!(lit(8, ms, 58, 1) < 40, "and not in the cut corner");
    }

    #[test]
    fn loading_is_a_chase_where_the_design_asks_for_it_and_a_shimmer_elsewhere() {
        let mut chasing = THEME;
        chasing.decor.chase_loading = true;
        let spec = FxSpec::loading().period(1000).round(0);
        let still = |t: &Theme| drawn_in(t, spec.strength(0), 0);
        let (a, b) = (drawn_in(&chasing, spec, 0), drawn_in(&THEME, spec, 0));
        let (pc, ps) = (still(&chasing), still(&THEME));
        let d = |x: &VelloCpu, p: &VelloCpu, px_: (i32, i32)| {
            sum(px(x, px_.0, px_.1)).abs_diff(sum(px(p, px_.0, px_.1)))
        };
        assert!(
            d(&a, &pc, (1, 1)) > 100,
            "the chase head starts at the corner"
        );
        assert!(
            d(&b, &ps, (1, 1)) < 20,
            "a shimmer does not touch the corner"
        );
        // Half a turn on: the shimmer's band is mid-block, the chase has left the middle of the top edge.
        let (a, b) = (drawn_in(&chasing, spec, 500), drawn_in(&THEME, spec, 500));
        assert!(
            d(&b, &ps, (30, 10)) > 20,
            "the shimmer is across the middle"
        );
        assert!(
            d(&a, &pc, (30, 10)) < 20,
            "the chase never enters the middle"
        );
    }

    #[test]
    fn textures_paint_their_pattern_and_stay_still_unless_they_are_snow() {
        let ink = |spec: FxSpec| {
            let plain = drawn(spec.strength(0), 0);
            let on = drawn(spec.strength(255), 0);
            let mut hits = 0;
            for y in 0..20 {
                for x in 0..60 {
                    if px(&on, x, y) != px(&plain, x, y) {
                        hits += 1;
                    }
                }
            }
            hits
        };
        assert!(ink(FxSpec::hatch()) > 60, "hatch");
        assert!(
            ink(FxSpec::crosshatch()) > ink(FxSpec::hatch()),
            "crosshatch has both ways"
        );
        assert!(ink(FxSpec::grid()) > 60, "grid");
        assert!(ink(FxSpec::dots()) > 15, "dots");
        assert!(ink(FxSpec::stripes()) > 100, "stripes");
        let ck = FxSpec::checker().size(10);
        let (cp, co) = (drawn(ck.strength(0), 0), drawn(ck.strength(255), 0));
        assert_ne!(px(&co, 2, 2), px(&cp, 2, 2), "the first cell is inked");
        assert_eq!(px(&co, 12, 2), px(&cp, 12, 2), "the next is not");
        let checker = ink(FxSpec::checker().size(10));
        assert!(
            (500..700).contains(&checker),
            "half of 1200 pixels: {checker}"
        );
        // Hazard stays on the edges: the middle row is untouched.
        let hz = FxSpec::hazard();
        let (p, o) = (drawn(hz.strength(0), 0), drawn(hz.strength(255), 0));
        assert_eq!(px(&p, 30, 10), px(&o, 30, 10), "the middle is clean");
        assert_ne!(px(&p, 3, 1), px(&o, 3, 1), "the tape is on the top edge");
        // A bigger cell is fewer lines.
        assert!(ink(FxSpec::dots().size(16)) < ink(FxSpec::dots()));
        // Still ones do not change with time; snow does.
        assert_eq!(
            drawn(FxSpec::grid(), 0).pixel(11, 5),
            drawn(FxSpec::grid(), 300).pixel(11, 5)
        );
        let moved = (0..60)
            .any(|x| px(&drawn(FxSpec::snow(), 0), x, 5) != px(&drawn(FxSpec::snow(), 100), x, 5));
        assert!(moved, "snow changes every frame");
    }

    #[test]
    fn the_inner_shadow_darkens_the_edge_not_the_middle_and_the_brackets_sit_in_the_corners() {
        let d = FxSpec::depth().round(0);
        let (p, o) = (drawn(d.strength(0), 0), drawn(d, 0));
        assert!(
            sum(px(&o, 30, 1)) < sum(px(&p, 30, 1)),
            "the edge is darker"
        );
        assert!(
            sum(px(&o, 30, 1)) < sum(px(&o, 30, 9)),
            "darker at the edge than inside"
        );
        let dark = |y| sum(px(&p, 30, y)) - sum(px(&o, 30, y));
        assert!(
            dark(1) > 2 * dark(7),
            "fading inward: {} against {}",
            dark(1),
            dark(7)
        );
        assert_eq!(px(&o, 30, 10), px(&p, 30, 10), "the middle is untouched");
        let b = FxSpec::brackets().round(0);
        let (p, o) = (drawn(b.strength(0), 0), drawn(b, 0));
        for (x, y) in [(5, 3), (54, 3), (5, 16), (54, 16)] {
            assert_ne!(px(&o, x, y), px(&p, x, y), "a bracket at {x},{y}");
        }
        assert_eq!(px(&o, 30, 10), px(&p, 30, 10));
        // The rim is brighter on the top edge than the bottom edge.
        let r = FxSpec::rim().round(0);
        let (p, o) = (drawn(r.strength(0), 0), drawn(r, 0));
        let top = sum(px(&o, 10, 0)).abs_diff(sum(px(&p, 10, 0)));
        let bottom = sum(px(&o, 50, 19)).abs_diff(sum(px(&p, 50, 19)));
        assert!(
            top > bottom,
            "{top} against {bottom}: lit from the top left"
        );
    }

    #[test]
    fn the_sheen_rests_most_of_the_turn_and_the_glitch_bursts_briefly() {
        let sh = FxSpec::sheen()
            .period(1000)
            .size(300)
            .strength(255)
            .round(0);
        let p = drawn(sh.strength(0), 0);
        let moving = |ms| (0..60).any(|x| px(&drawn(sh, ms), x, 10) != px(&p, x, 10));
        assert!(moving(250), "it crosses early in the turn");
        assert!(!moving(700), "and rests later");
        let gl = FxSpec::glitch().period(1000).strength(255).round(0);
        let plain = drawn(gl.strength(0), 600);
        let changed = |ms| {
            let o = drawn(gl, ms);
            (0..60).any(|x| (0..20).any(|y| px(&o, x, y) != px(&plain, x, y)))
        };
        assert!(changed(100), "a burst at the start of the turn");
        assert!(!changed(600), "and calm after it");
        assert!(changed(1100), "again the next turn");
    }
}
