//! Colours: a palette of six roles, made from hues or given whole.

/// Straight RGBA, 8 bits a channel.
pub type Rgba = [u8; 4];

/// How saturated and light the colours are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// Bright colours on a dark ground: for dark interfaces.
    #[default]
    Neon,
    /// Soft colours on a light ground.
    Pastel,
    /// Calm, grey-leaning colours.
    Muted,
    /// Grey, with one coloured accent.
    Mono,
}

/// The colours of the six roles of a cell. [`Role::None`](crate::Role::None) is transparent (or `bg`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Palette {
    /// What is behind, when the avatar has a background.
    pub bg: Rgba,
    /// The main colour.
    pub body: Rgba,
    /// A darker tone of the body: shading, ears, stalks.
    pub shade: Rgba,
    /// A lighter tone of the body: the rim light of the finer resolutions.
    pub light: Rgba,
    /// The contrasting colour: stripes, cheeks, lights.
    pub accent: Rgba,
    /// Eyes.
    pub eye: Rgba,
    /// Mouths and outlines.
    pub line: Rgba,
}

impl Palette {
    /// A palette of `hue` (degrees) with an accent of `accent_hue`, in `tone`.
    #[must_use]
    pub fn from_hue(hue: u16, accent_hue: u16, tone: Tone) -> Self {
        let (h, a) = (f32::from(hue % 360), f32::from(accent_hue % 360));
        match tone {
            Tone::Neon => Self {
                bg: hsl(h, 45.0, 10.0),
                body: hsl(h, 90.0, 60.0),
                light: hsl(h, 90.0, 76.0),
                shade: hsl(h, 85.0, 38.0),
                accent: hsl(a, 95.0, 62.0),
                eye: hsl(a, 100.0, 92.0),
                line: hsl(h, 60.0, 12.0),
            },
            Tone::Pastel => Self {
                bg: hsl(h, 60.0, 92.0),
                body: hsl(h, 65.0, 75.0),
                light: hsl(h, 65.0, 91.0),
                shade: hsl(h, 50.0, 58.0),
                accent: hsl(a, 70.0, 62.0),
                eye: hsl(h, 30.0, 15.0),
                line: hsl(h, 35.0, 28.0),
            },
            Tone::Muted => Self {
                bg: hsl(h, 20.0, 20.0),
                body: hsl(h, 35.0, 55.0),
                light: hsl(h, 35.0, 71.0),
                shade: hsl(h, 35.0, 38.0),
                accent: hsl(a, 50.0, 62.0),
                eye: hsl(h, 10.0, 95.0),
                line: hsl(h, 30.0, 15.0),
            },
            Tone::Mono => Self {
                bg: hsl(0.0, 0.0, 10.0),
                body: hsl(0.0, 0.0, 70.0),
                light: hsl(0.0, 0.0, 86.0),
                shade: hsl(0.0, 0.0, 45.0),
                accent: hsl(a, 90.0, 60.0),
                eye: hsl(0.0, 0.0, 95.0),
                line: hsl(0.0, 0.0, 12.0),
            },
        }
    }
}

/// HSL (degrees, percent, percent) to opaque RGBA.
fn hsl(h: f32, s: f32, l: f32) -> Rgba {
    let (s, l) = (s / 100.0, l / 100.0);
    let abs = |v: f32| if v < 0.0 { -v } else { v };
    let c = (1.0 - abs(2.0 * l - 1.0)) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - abs(hp - 2.0 * ((hp / 2.0) as i32 as f32) - 1.0));
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let byte = |v: f32| ((v + m) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    [byte(r), byte(g), byte(b), 255]
}
