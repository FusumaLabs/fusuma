#![doc = include_str!("../README.md")]
#![no_std]
#[cfg(feature = "alloc")]
extern crate alloc;

mod canvas;
mod color;
mod rng;
mod styles;

pub use canvas::{MAX, Role};
pub use color::{Palette, Rgba, Tone};

use canvas::Canvas;
use rng::{Rng, hash};

/// What the avatar looks like, in broad strokes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// One of the others, picked by the seed (the family's, if it has one).
    #[default]
    Any,
    /// A boxy head with antennas, ears, a visor or eyes, a mouth.
    Robot,
    /// A blob, a cat, a ghost or a bunny.
    Creature,
    /// Symmetric blocks, like the classic identicon.
    Identicon,
    /// Circuit traces ending in lights.
    Glyph,
    /// Rings with gaps, around a core.
    Orbit,
}

const STYLES: [Style; 5] = [
    Style::Robot,
    Style::Creature,
    Style::Identicon,
    Style::Glyph,
    Style::Orbit,
];

/// The pixel grid, and so how much there is to see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolution {
    /// 8 by 8: a few bold shapes.
    Bit8,
    /// 16 by 16: faces with some expression, rim light and shading.
    #[default]
    Bit16,
    /// 32 by 32: bigger eyes with pupils, dithered shading, more traces and rings.
    Bit32,
}

impl Resolution {
    /// The side of the grid, in cells.
    #[must_use]
    pub const fn side(self) -> u8 {
        match self {
            Self::Bit8 => 8,
            Self::Bit16 => 16,
            Self::Bit32 => 32,
        }
    }
}

/// The expression of a face (robots and creatures; the other styles ignore it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    /// What the seed gives.
    #[default]
    Neutral,
    /// A smile.
    Happy,
    /// A visor and a grill.
    Busy,
    /// Wide eyes in the accent colour, an open mouth.
    Alert,
    /// Dim, flat eyes.
    Sleepy,
    /// Dark eyes and no mouth.
    Off,
}

/// How an avatar is made. The same seed and the same configuration always give the same avatar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    style: Style,
    side: u8,
    tone: Tone,
    hue: (u16, u16),
    palette: Option<Palette>,
    background: bool,
    mood: Mood,
    asymmetry: u8,
    outline: bool,
    family: Option<u64>,
    detail: Option<u8>,
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}

impl Config {
    /// Any style, 16 by 16, neon, every hue, transparent, symmetric.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            style: Style::Any,
            side: 16,
            tone: Tone::Neon,
            hue: (0, 359),
            palette: None,
            background: false,
            mood: Mood::Neutral,
            asymmetry: 0,
            outline: false,
            family: None,
            detail: None,
        }
    }

    /// The style.
    #[must_use]
    pub const fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// The grid: 8, 16 or 32 cells, and how much detail goes with it.
    #[must_use]
    pub const fn resolution(self, r: Resolution) -> Self {
        self.size(r.side())
    }

    /// Any side from 6 to [`MAX`] cells.
    #[must_use]
    pub const fn size(mut self, side: u8) -> Self {
        self.side = if side < 6 {
            6
        } else if side as usize > MAX {
            MAX as u8
        } else {
            side
        };
        self
    }

    /// How the colours are chosen.
    #[must_use]
    pub const fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// The hues the seed may pick, in degrees (`from` above `to` wraps past 360).
    #[must_use]
    pub const fn hue_range(mut self, from: u16, to: u16) -> Self {
        self.hue = (from % 360, to % 360);
        self
    }

    /// Exactly these colours, whatever the seed.
    #[must_use]
    pub const fn palette(mut self, palette: Palette) -> Self {
        self.palette = Some(palette);
        self
    }

    /// Fill what is empty with the palette's `bg`.
    #[must_use]
    pub const fn background(mut self, on: bool) -> Self {
        self.background = on;
        self
    }

    /// The expression.
    #[must_use]
    pub const fn mood(mut self, mood: Mood) -> Self {
        self.mood = mood;
        self
    }

    /// How much of the right half is scrambled, 0 (a mirror) to 100.
    #[must_use]
    pub const fn asymmetry(mut self, percent: u8) -> Self {
        self.asymmetry = if percent > 100 { 100 } else { percent };
        self
    }

    /// A line round the figure.
    #[must_use]
    pub const fn outline(mut self, on: bool) -> Self {
        self.outline = on;
        self
    }

    /// Avatars with the same family share their style, shape and hue (give or take a little): a fleet that looks related. The
    /// seed still decides the details.
    #[must_use]
    pub fn family(mut self, family: impl AsRef<[u8]>) -> Self {
        self.family = Some(hash(family.as_ref()));
        self
    }

    /// The level of finishing touches, 0 to 2, instead of the one the size gives (0 below 12 cells, 1 below 24, else 2):
    /// 1 adds a rim light and shaded edges, 2 adds dithered shading and pupils.
    #[must_use]
    pub const fn detail(mut self, level: u8) -> Self {
        self.detail = Some(if level > 2 { 2 } else { level });
        self
    }
}

/// A finished avatar: a grid of [`Role`]s and the colours of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Avatar {
    cells: [Role; MAX * MAX],
    side: u8,
    style: Style,
    palette: Palette,
    background: bool,
}

impl Avatar {
    /// Makes the avatar of `seed` (a name, an id: any bytes).
    #[must_use]
    pub fn new(seed: impl AsRef<[u8]>, config: &Config) -> Self {
        let id = hash(seed.as_ref());
        let fam = config.family.unwrap_or(id);
        let style = match config.style {
            Style::Any => STYLES[Rng::new(fam, 0).below(STYLES.len() as u32) as usize],
            s => s,
        };
        let n = i32::from(config.side);
        let mut t = Rng::new(fam, 1);
        let mut d = Rng::new(id, 2);
        let mut jitter = Rng::new(id, 3);
        let mut base = Rng::new(fam, 4);
        let (from, to) = (u32::from(config.hue.0), u32::from(config.hue.1));
        let span = (to + 360 - from) % 360;
        let mut hue = from + base.below(span + 1);
        if config.family.is_some() {
            hue += 360 + jitter.below(49) - 24;
        }
        let accent = hue + [30, 120, 150, 180, 210][base.below(5) as usize];
        let palette = config.palette.unwrap_or_else(|| {
            Palette::from_hue((hue % 360) as u16, (accent % 360) as u16, config.tone)
        });

        let mut c = Canvas::new(n);
        match style {
            Style::Robot | Style::Any => styles::robot(&mut c, &mut t, &mut d, config.mood),
            Style::Creature => styles::creature(&mut c, &mut t, &mut d, config.mood),
            Style::Identicon => styles::identicon(&mut c, &mut t, &mut d),
            Style::Glyph => styles::glyph(&mut c, &mut t, &mut d),
            Style::Orbit => styles::orbit(&mut c, &mut t, &mut d),
        }
        let level = config.detail.unwrap_or(if n < 12 {
            0
        } else if n < 24 {
            1
        } else {
            2
        });
        finish(&mut c, level);
        if config.asymmetry > 0 {
            scramble(&mut c, &mut Rng::new(id, 5), u32::from(config.asymmetry));
        }
        if config.outline {
            outline(&mut c);
        }
        Self {
            cells: c.cells,
            side: config.side,
            style,
            palette,
            background: config.background,
        }
    }

    /// The side of the grid, in cells.
    #[must_use]
    pub const fn side(&self) -> u8 {
        self.side
    }

    /// The style it came out as (never [`Style::Any`]).
    #[must_use]
    pub const fn style(&self) -> Style {
        self.style
    }

    /// The colours.
    #[must_use]
    pub const fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The role of cell `(x, y)` (nothing outside the grid).
    #[must_use]
    pub const fn role(&self, x: u8, y: u8) -> Role {
        if x >= self.side || y >= self.side {
            Role::None
        } else {
            self.cells[y as usize * self.side as usize + x as usize]
        }
    }

    /// How many cells are part of the figure.
    #[must_use]
    pub fn filled(&self) -> usize {
        let n = usize::from(self.side);
        self.cells[..n * n].iter().filter(|r| r.is_some()).count()
    }

    /// The colour of cell `(x, y)`: transparent where there is nothing, unless there is a background.
    #[must_use]
    pub const fn rgba(&self, x: u8, y: u8) -> Rgba {
        let p = &self.palette;
        match self.role(x, y) {
            Role::None if self.background && x < self.side && y < self.side => p.bg,
            Role::None => [0; 4],
            Role::Body => p.body,
            Role::Shade => p.shade,
            Role::Light => p.light,
            Role::Accent => p.accent,
            Role::Eye => p.eye,
            Role::Line => p.line,
        }
    }

    /// The bytes [`write_rgba`](Self::write_rgba) needs at `scale` pixels a cell.
    #[must_use]
    pub const fn rgba_len(&self, scale: u32) -> usize {
        let w = self.side as usize * scale as usize;
        w * w * 4
    }

    /// Draws the avatar into `out` (straight RGBA, row by row), each cell `scale` pixels square. Returns the width, which
    /// is also the height; `None` if `out` is too short or `scale` is 0.
    pub fn write_rgba(&self, scale: u32, out: &mut [u8]) -> Option<u32> {
        if scale == 0 || out.len() < self.rgba_len(scale) {
            return None;
        }
        let w = u32::from(self.side) * scale;
        for y in 0..w {
            for x in 0..w {
                let px = self.rgba((x / scale) as u8, (y / scale) as u8);
                let i = ((y * w + x) * 4) as usize;
                out[i..i + 4].copy_from_slice(&px);
            }
        }
        Some(w)
    }

    /// The avatar as an image for the Fusuma renderers, drawn into `buf` first (see [`rgba_len`](Self::rgba_len)).
    #[cfg(feature = "render")]
    pub fn image<'a>(&self, scale: u32, buf: &'a mut [u8]) -> Option<fusuma_render::Image<'a>> {
        let w = self.write_rgba(scale, buf)?;
        fusuma_render::Image::new(w, w, &buf[..self.rgba_len(scale)])
    }

    /// The avatar as RGBA bytes, each cell `scale` pixels square, and the width.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn to_rgba(&self, scale: u32) -> (alloc::vec::Vec<u8>, u32) {
        let mut v = alloc::vec![0; self.rgba_len(scale.max(1))];
        let w = self.write_rgba(scale.max(1), &mut v).unwrap_or(0);
        (v, w)
    }

    /// The avatar as an SVG, one rectangle for each run of a colour in a row.
    #[cfg(feature = "alloc")]
    #[must_use]
    pub fn to_svg(&self) -> alloc::string::String {
        use core::fmt::Write;
        let n = self.side;
        let mut s = alloc::string::String::new();
        let _ = write!(
            s,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {n} {n}\" shape-rendering=\"crispEdges\">"
        );
        for y in 0..n {
            let mut x = 0;
            while x < n {
                let px = self.rgba(x, y);
                let mut e = x + 1;
                while e < n && self.rgba(e, y) == px {
                    e += 1;
                }
                if px[3] != 0 {
                    let _ = write!(
                        s,
                        "<rect x=\"{x}\" y=\"{y}\" width=\"{}\" height=\"1\" fill=\"#{:02x}{:02x}{:02x}\"/>",
                        e - x,
                        px[0],
                        px[1],
                        px[2]
                    );
                }
                x = e;
            }
        }
        s.push_str("</svg>");
        s
    }
}

/// The finishing touches of the finer grids. All of them are symmetric.
fn finish(c: &mut Canvas, level: u8) {
    let n = c.n;
    if level >= 1 {
        let before = *c;
        for y in 0..n {
            let (mut first, mut last, mut count) = (None, None, 0);
            for x in 0..n {
                if before.get(x, y) == Role::Body {
                    first.get_or_insert(x);
                    last = Some(x);
                    count += 1;
                }
            }
            if let (Some(a), Some(b)) = (first, last)
                && count >= 5
            {
                c.put(a, y, Role::Shade);
                c.put(b, y, Role::Shade);
            }
            for x in 0..n {
                if before.get(x, y) == Role::Body
                    && !before.get(x, y - 1).is_some()
                    && before.get(x, y + 1) == Role::Body
                    && c.get(x, y) == Role::Body
                {
                    c.put(x, y, Role::Light);
                }
            }
        }
    }
    if level >= 2 {
        let before = *c;
        for y in 0..n {
            for x in 0..n {
                let around = |role: Role| {
                    (-1..=1).all(|dy| (-1..=1).all(|dx| before.get(x + dx, y + dy) == role))
                };
                if around(Role::Eye) {
                    c.put(x, y, Role::Line);
                } else if before.get(x, y) == Role::Body
                    && y > n * 2 / 3
                    && before.get(x, y + 1) == Role::Shade
                    && (x.min(n - 1 - x) + y) % 2 == 0
                {
                    c.put(x, y, Role::Shade);
                }
            }
        }
    }
}

/// Re-rolls `percent` of the right half: bodies change tone, and empty cells next to a body may grow one.
fn scramble(c: &mut Canvas, rng: &mut Rng, percent: u32) {
    let n = c.n;
    let before = *c;
    for y in 0..n {
        for x in (n + 1) / 2..n {
            if !rng.chance(percent) {
                continue;
            }
            match before.get(x, y) {
                r if r.is_flesh() => c.put(
                    x,
                    y,
                    if r == Role::Shade {
                        Role::Body
                    } else {
                        Role::Shade
                    },
                ),
                Role::None => {
                    let near = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dy)| before.get(x + dx, y + dy) == Role::Body);
                    if near && rng.chance(50) {
                        c.put(x, y, Role::Body);
                    }
                }
                _ => {}
            }
        }
    }
}

/// A `Line` in every empty cell that touches the figure.
fn outline(c: &mut Canvas) {
    let n = c.n;
    let before = *c;
    for y in 0..n {
        for x in 0..n {
            if !before.get(x, y).is_some()
                && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                    let r = before.get(x + dx, y + dy);
                    r.is_some() && r != Role::Line
                })
            {
                c.put(x, y, Role::Line);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::collections::HashSet;
    use std::format;
    use std::vec::Vec;

    use super::*;

    const ALL: [Style; 5] = STYLES;
    const RES: [Resolution; 3] = [Resolution::Bit8, Resolution::Bit16, Resolution::Bit32];

    fn grid(a: &Avatar) -> Vec<Role> {
        let n = a.side();
        (0..n)
            .flat_map(|y| (0..n).map(move |x| (x, y)))
            .map(|(x, y)| a.role(x, y))
            .collect()
    }

    fn key(a: &Avatar) -> (Vec<Role>, Palette) {
        (grid(a), *a.palette())
    }

    #[test]
    fn the_same_seed_and_configuration_always_give_the_same_avatar() {
        for s in ALL {
            for r in RES {
                let c = Config::new()
                    .style(s)
                    .resolution(r)
                    .mood(Mood::Happy)
                    .outline(true);
                assert_eq!(Avatar::new("agent-7", &c), Avatar::new(b"agent-7", &c));
            }
        }
    }

    #[test]
    fn the_avatars_are_symmetric_unless_asked_not_to_be() {
        for s in ALL {
            for side in [6, 7, 8, 9, 12, 16, 17, 24, 32] {
                for k in 0..20 {
                    let a = Avatar::new(format!("s{k}"), &Config::new().style(s).size(side));
                    let n = a.side();
                    for y in 0..n {
                        for x in 0..n {
                            assert_eq!(
                                a.role(x, y),
                                a.role(n - 1 - x, y),
                                "{s:?} side {side} seed {k} at {x},{y}"
                            );
                        }
                    }
                }
            }
        }
        let broken = (0..20).any(|k| {
            let a = Avatar::new(
                format!("s{k}"),
                &Config::new().style(Style::Robot).asymmetry(100),
            );
            (0..16).any(|y| (0..16).any(|x| a.role(x, y) != a.role(15 - x, y)))
        });
        assert!(broken, "asymmetry 100 scrambles the right half");
    }

    #[test]
    fn each_avatar_has_a_figure_of_a_sensible_size_and_stays_inside_its_margin() {
        for s in ALL {
            for r in RES {
                for k in 0..60 {
                    let a = Avatar::new(format!("seed-{k}"), &Config::new().style(s).resolution(r));
                    let n = usize::from(a.side());
                    assert!(
                        a.filled() >= n * n / 10,
                        "{s:?} {r:?} seed {k}: {} cells",
                        a.filled()
                    );
                    assert!(
                        a.filled() <= n * n * 9 / 10,
                        "{s:?} {r:?} seed {k}: not a figure but a block"
                    );
                }
            }
        }
    }

    #[test]
    fn different_seeds_give_different_avatars() {
        for s in ALL {
            for r in RES {
                let seen: HashSet<_> = (0..300)
                    .map(|k| {
                        key(&Avatar::new(
                            format!("agent-{k}"),
                            &Config::new().style(s).resolution(r),
                        ))
                    })
                    .collect();
                let least = if r == Resolution::Bit8 && matches!(s, Style::Orbit) {
                    100
                } else {
                    250
                };
                assert!(
                    seen.len() >= least,
                    "{s:?} {r:?}: only {} of 300 differ",
                    seen.len()
                );
            }
        }
    }

    #[test]
    fn a_finer_grid_has_more_in_it_not_just_more_cells() {
        // The number of distinct colours of cells: rim light, shading, pupils appear only in the finer grids.
        let roles = |r: Resolution| {
            let mut set = HashSet::new();
            for k in 0..40 {
                let a = Avatar::new(
                    format!("a{k}"),
                    &Config::new().style(Style::Robot).resolution(r),
                );
                set.extend(grid(&a).into_iter().map(|r| r as u8));
            }
            set.len()
        };
        assert!(
            roles(Resolution::Bit8) < roles(Resolution::Bit16),
            "{} {}",
            roles(Resolution::Bit8),
            roles(Resolution::Bit16)
        );
        let light = |r: Resolution, detail: Option<u8>| {
            let mut c = Config::new().style(Style::Robot).resolution(r);
            if let Some(d) = detail {
                c = c.detail(d);
            }
            (0..20).any(|k| grid(&Avatar::new(format!("a{k}"), &c)).contains(&Role::Light))
        };
        assert!(!light(Resolution::Bit8, None), "no rim light at 8");
        assert!(light(Resolution::Bit16, None), "rim light at 16");
        assert!(!light(Resolution::Bit16, Some(0)), "detail 0 takes it away");
        assert!(light(Resolution::Bit8, Some(1)), "detail 1 gives it back");
    }

    #[test]
    fn the_same_family_shares_the_style_the_shape_and_nearly_the_hue() {
        let cfg = Config::new()
            .family("blue-team")
            .resolution(Resolution::Bit16);
        let a = Avatar::new("one", &cfg);
        for k in 0..30 {
            let b = Avatar::new(format!("member-{k}"), &cfg);
            assert_eq!(a.style(), b.style());
            if matches!(a.style(), Style::Robot | Style::Creature) {
                let mask = |x: &Avatar| grid(x).into_iter().map(Role::is_some).collect::<Vec<_>>();
                // The outline of the head is traits; the face and marks are details inside it.
                let (ma, mb) = (mask(&a), mask(&b));
                let same = ma.iter().zip(&mb).filter(|(p, q)| p == q).count();
                assert!(
                    same * 100 >= ma.len() * 95,
                    "silhouettes differ: {same} of {}",
                    ma.len()
                );
            }
        }
    }

    #[test]
    fn a_family_hue_stays_close_and_other_families_are_spread_out() {
        let hue = |a: &Avatar| {
            let [r, g, b, _] = a.palette().body;
            let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
            let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
            let d = mx - mn;
            let h = if mx == r {
                ((g - b) / d) % 6.0
            } else if mx == g {
                (b - r) / d + 2.0
            } else {
                (r - g) / d + 4.0
            };
            (h * 60.0 + 360.0) % 360.0
        };
        let cfg = Config::new().family("f1");
        let hs: Vec<f32> = (0..40)
            .map(|k| hue(&Avatar::new(format!("m{k}"), &cfg)))
            .collect();
        let centre = hs[0];
        for h in &hs {
            let d = (h - centre).abs();
            assert!(d.min(360.0 - d) <= 60.0, "{h} far from {centre}");
        }
        let spread: HashSet<u32> = (0..40)
            .map(|k| {
                hue(&Avatar::new(
                    format!("m{k}"),
                    &Config::new().family(format!("fam{k}")),
                )) as u32
                    / 40
            })
            .collect();
        assert!(
            spread.len() >= 5,
            "families cover the colour wheel: {}",
            spread.len()
        );
    }

    #[test]
    fn the_hue_range_limits_the_colours() {
        let c = Config::new().hue_range(100, 140).tone(Tone::Muted);
        for k in 0..40 {
            let a = Avatar::new(format!("x{k}"), &c);
            let [r, g, b, _] = a.palette().body;
            assert!(
                g >= r && g >= b,
                "green in 100..140: {:?}",
                a.palette().body
            );
        }
        let wrap = Config::new().hue_range(350, 10);
        for k in 0..40 {
            let [r, g, b, _] = Avatar::new(format!("x{k}"), &wrap).palette().body;
            assert!(r >= g && r >= b, "red across 0: {r} {g} {b}");
        }
        let p = Palette::from_hue(10, 20, Tone::Mono);
        let own = Config::new().palette(p);
        assert_eq!(*Avatar::new("x", &own).palette(), p);
    }

    #[test]
    fn the_moods_change_the_face_and_nothing_else_about_who_it_is() {
        let at = |m| {
            Avatar::new(
                "agent-9",
                &Config::new()
                    .style(Style::Robot)
                    .resolution(Resolution::Bit16)
                    .mood(m),
            )
        };
        let neutral = at(Mood::Neutral);
        for m in [
            Mood::Happy,
            Mood::Busy,
            Mood::Alert,
            Mood::Sleepy,
            Mood::Off,
        ] {
            let a = at(m);
            assert_eq!(a.palette(), neutral.palette(), "{m:?}");
            assert_ne!(grid(&a), grid(&neutral), "{m:?} looks like neutral");
        }
        let has = |a: &Avatar, r| grid(a).contains(&r);
        assert!(has(&neutral, Role::Eye) || has(&at(Mood::Happy), Role::Eye));
        assert!(!has(&at(Mood::Sleepy), Role::Eye), "sleepy eyes are dim");
        assert!(!has(&at(Mood::Off), Role::Eye), "off eyes are dark");
        assert!(
            !has(&at(Mood::Alert), Role::Eye),
            "alert eyes are in the accent colour"
        );
        let other = Avatar::new(
            "agent-9",
            &Config::new().style(Style::Orbit).mood(Mood::Alert),
        );
        assert_eq!(
            other,
            Avatar::new("agent-9", &Config::new().style(Style::Orbit)),
            "orbits have no face"
        );
    }

    #[test]
    fn an_outline_touches_every_edge_of_the_figure_and_nothing_else() {
        for s in ALL {
            let a = Avatar::new("o", &Config::new().style(s).outline(true));
            let n = a.side();
            for y in 0..n {
                for x in 0..n {
                    if !a.role(x, y).is_some() {
                        for (dx, dy) in [(1i16, 0i16), (-1, 0), (0, 1), (0, -1)] {
                            let (nx, ny) = (i16::from(x) + dx, i16::from(y) + dy);
                            if nx >= 0 && ny >= 0 {
                                let r = a.role(nx as u8, ny as u8);
                                assert!(
                                    !r.is_some() || r == Role::Line,
                                    "{s:?}: {x},{y} touches {r:?}"
                                );
                            }
                        }
                    }
                }
            }
            let plain = Avatar::new("o", &Config::new().style(s));
            assert!(a.filled() > plain.filled(), "{s:?}: the outline adds cells");
        }
    }

    #[test]
    fn pixels_come_out_as_the_palette_says_scaled_and_with_or_without_a_background() {
        let a = Avatar::new(
            "p",
            &Config::new()
                .style(Style::Identicon)
                .resolution(Resolution::Bit8),
        );
        let mut buf = [0u8; 8 * 8 * 3 * 3 * 4];
        assert_eq!(a.write_rgba(3, &mut buf), Some(24));
        for y in 0..8u8 {
            for x in 0..8u8 {
                for (dx, dy) in [(0, 0), (2, 2), (1, 2)] {
                    let i = ((u32::from(y) * 3 + dy) * 24 + u32::from(x) * 3 + dx) as usize * 4;
                    assert_eq!(buf[i..i + 4], a.rgba(x, y));
                }
            }
        }
        assert_eq!(a.write_rgba(0, &mut buf), None);
        assert_eq!(a.write_rgba(4, &mut buf), None, "too short");
        let empty = (0..8)
            .flat_map(|y| (0..8).map(move |x| (x, y)))
            .find(|&(x, y)| !a.role(x, y).is_some())
            .unwrap();
        assert_eq!(a.rgba(empty.0, empty.1)[3], 0);
        let bg = Avatar::new(
            "p",
            &Config::new()
                .style(Style::Identicon)
                .resolution(Resolution::Bit8)
                .background(true),
        );
        assert_eq!(bg.rgba(empty.0, empty.1), bg.palette().bg);
        assert_eq!(bg.rgba(8, 0), [0; 4], "outside is outside");
        assert_eq!(bg.role(8, 0), Role::None);
    }

    #[test]
    fn the_size_is_kept_between_6_and_the_most() {
        assert_eq!(Avatar::new("a", &Config::new().size(1)).side(), 6);
        assert_eq!(
            Avatar::new("a", &Config::new().size(200)).side() as usize,
            MAX
        );
        assert_eq!(
            Resolution::Bit8.side() + Resolution::Bit16.side() + Resolution::Bit32.side(),
            56
        );
        assert_eq!(Config::new().asymmetry(250), Config::new().asymmetry(100));
        assert_eq!(Config::new().detail(9), Config::new().detail(2));
    }

    fn count(a: &Avatar, r: Role) -> usize {
        grid(a).into_iter().filter(|&x| x == r).count()
    }

    #[test]
    fn family_members_differ_a_little_in_hue() {
        let cfg = Config::new().family("f1").style(Style::Robot);
        let bodies: HashSet<Rgba> = (0..40)
            .map(|k| Avatar::new(format!("m{k}"), &cfg).palette().body)
            .collect();
        assert!(bodies.len() >= 10, "{}", bodies.len());
    }

    #[test]
    fn the_finishing_touches_come_one_level_at_a_time() {
        let at = |k: u32, d: u8| {
            Avatar::new(
                format!("a{k}"),
                &Config::new()
                    .style(Style::Robot)
                    .resolution(Resolution::Bit32)
                    .detail(d),
            )
        };
        // Level 1: the edges are shaded.
        assert!((0..20).any(|k| count(&at(k, 1), Role::Shade) > count(&at(k, 0), Role::Shade)));
        // Level 2: pupils (a line cell inside an eye) and dithering (body turned shade).
        let pupil = |a: &Avatar| {
            let n = a.side();
            (1..n - 1).any(|y| {
                (1..n - 1).any(|x| {
                    a.role(x, y) == Role::Line
                        && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                            .iter()
                            .all(|&(px, py)| a.role(px, py) == Role::Eye)
                })
            })
        };
        assert!((0..20).any(|k| pupil(&at(k, 2))));
        assert!(!(0..20).any(|k| pupil(&at(k, 1))));
        let dithered = |k| {
            let (a, b) = (at(k, 1), at(k, 2));
            (0..32)
                .any(|y| (0..32).any(|x| a.role(x, y) == Role::Body && b.role(x, y) == Role::Shade))
        };
        assert!((0..20).any(dithered));
    }

    #[test]
    fn busy_has_a_visor_happy_a_smile_and_alert_tall_eyes() {
        let robot = |k: u32, m, r| {
            Avatar::new(
                format!("a{k}"),
                &Config::new().style(Style::Robot).resolution(r).mood(m),
            )
        };
        let unbroken = |a: &Avatar| {
            let n = a.side();
            (0..n)
                .map(|y| {
                    let (mut best, mut cur) = (0, 0);
                    for x in 0..n {
                        cur = if a.role(x, y) == Role::Eye {
                            cur + 1
                        } else {
                            0
                        };
                        best = best.max(cur);
                    }
                    best
                })
                .max()
                .unwrap_or(0)
        };
        for k in 0..20 {
            assert!(
                unbroken(&robot(k, Mood::Busy, Resolution::Bit16)) >= 4,
                "visor, seed {k}"
            );
            let happy = robot(k, Mood::Happy, Resolution::Bit16);
            let rows = (0..16)
                .filter(|&y| (0..16).any(|x| happy.role(x, y) == Role::Line))
                .count();
            assert!(rows >= 2, "a smile has corners above its line, seed {k}");
        }
        // The accent cells an alert face has over a happy one are its eyes: taller than the happy ones, unless the seed's
        // eyes are tall already.
        let extra = |k: u32| {
            let (alert, happy) = (
                robot(k, Mood::Alert, Resolution::Bit32),
                robot(k, Mood::Happy, Resolution::Bit32),
            );
            let n = alert.side();
            let eyes = (0..n)
                .flat_map(|y| (0..n).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    alert.role(x, y) == Role::Accent && happy.role(x, y) != Role::Accent
                })
                .count();
            (eyes, count(&happy, Role::Eye))
        };
        assert!((0..20).all(|k| extra(k).0 >= extra(k).1));
        assert!((0..20).any(|k| extra(k).0 > extra(k).1));
    }

    #[test]
    fn an_identicon_never_comes_out_empty() {
        for k in 0..20_000 {
            let a = Avatar::new(
                format!("{k}"),
                &Config::new()
                    .style(Style::Identicon)
                    .resolution(Resolution::Bit8),
            );
            assert!(a.filled() >= 7, "seed {k}: {}", a.filled());
        }
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn it_writes_bytes_and_an_svg_with_a_rectangle_for_each_run() {
        let a = Avatar::new(
            "svg",
            &Config::new()
                .style(Style::Robot)
                .resolution(Resolution::Bit8),
        );
        let (px, w) = a.to_rgba(2);
        assert_eq!((w, px.len()), (16, 16 * 16 * 4));
        let svg = a.to_svg();
        assert!(
            svg.starts_with("<svg")
                && svg.ends_with("</svg>")
                && svg.contains("viewBox=\"0 0 8 8\"")
        );
        let rects = svg.matches("<rect").count();
        let filled_runs: usize = (0..8)
            .map(|y| {
                let mut runs = 0;
                let mut prev = [0; 4];
                for x in 0..8 {
                    let p = a.rgba(x, y);
                    if p[3] != 0 && p != prev {
                        runs += 1;
                    }
                    prev = p;
                }
                runs
            })
            .sum();
        assert_eq!(rects, filled_runs);
    }
}
