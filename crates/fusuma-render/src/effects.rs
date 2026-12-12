//! Gradients and shadows: what a renderer can add to flat colour. Every backend can draw them, because the trait has a default for
//! each that uses only rectangles; a backend that can do better (smooth, with real curves) overrides it, and says so in
//! [`Capabilities::effects`](crate::Capabilities).
//!
//! The defaults are meant to look right, not to be fast: a gradient is one fill for each row or column (at most [`MAX_BANDS`]), a
//! shadow is a few stacked, translucent rounded rectangles.

use crate::color::Color;
use crate::geometry::Rect;

/// The most strips a default gradient is cut into: a 2000 pixel gradient is drawn in 256 bands of about 8 pixels.
pub const MAX_BANDS: u32 = 256;

/// The most layers a default shadow is stacked from.
pub const MAX_SHADOW_LAYERS: u32 = 12;

/// Which way a gradient runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// From the top edge (`from`) to the bottom edge (`to`).
    #[default]
    Vertical,
    /// From the left edge (`from`) to the right edge (`to`).
    Horizontal,
    /// From the middle of the box (`from`) in a circle out to its corners (`to`).
    Radial,
    /// In a straight line at an angle, in degrees clockwise from up (0 runs up, 90 to the right, 180 down: CSS's
    /// `linear-gradient`), long enough that the corners it starts and ends at are `from` and `to`. A backend that cannot
    /// draw it draws the nearest of [`Vertical`](Self::Vertical) and [`Horizontal`](Self::Horizontal)
    /// ([`Gradient::straight`]).
    Angle(u16),
    /// Round the middle of the box, clockwise from the angle given (degrees from up): `from` there and `to` a whole turn
    /// on (CSS's `conic-gradient`). A backend that cannot draw it draws it [`Radial`](Self::Radial).
    Sweep(u16),
}

/// A colour that changes in a straight line from one edge of a box to the opposite one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gradient {
    /// The colour at the start edge.
    pub from: Color,
    /// The colour at the end edge.
    pub to: Color,
    /// The way it runs.
    pub direction: Direction,
    /// Colours between `from` and `to`, each at a place along the way in thousandths (see [`stop`](Self::stop)); only the
    /// first `stops` are in use.
    pub middle: [(u16, Color); MAX_STOPS],
    /// How many of `middle` are in use.
    pub stops: u8,
}

/// How many colours a gradient can have between its two ends.
pub const MAX_STOPS: usize = 3;

impl Gradient {
    /// A gradient from the top (`from`) to the bottom (`to`).
    #[must_use]
    pub const fn vertical(from: Color, to: Color) -> Self {
        Self {
            from,
            to,
            direction: Direction::Vertical,
            middle: [(0, Color::BLACK); MAX_STOPS],
            stops: 0,
        }
    }

    /// A gradient from the left (`from`) to the right (`to`).
    #[must_use]
    pub const fn horizontal(from: Color, to: Color) -> Self {
        Self {
            from,
            to,
            direction: Direction::Horizontal,
            middle: [(0, Color::BLACK); MAX_STOPS],
            stops: 0,
        }
    }

    /// A gradient from the middle of the box (`from`) to its corners (`to`), in circles.
    #[must_use]
    pub const fn radial(from: Color, to: Color) -> Self {
        Self {
            from,
            to,
            direction: Direction::Radial,
            middle: [(0, Color::BLACK); MAX_STOPS],
            stops: 0,
        }
    }

    /// A gradient at `degrees` clockwise from up ([`Direction::Angle`]).
    #[must_use]
    pub const fn angle(from: Color, to: Color, degrees: u16) -> Self {
        Self {
            from,
            to,
            direction: Direction::Angle(degrees % 360),
            middle: [(0, Color::BLACK); MAX_STOPS],
            stops: 0,
        }
    }

    /// A gradient round the middle, starting at `degrees` clockwise from up ([`Direction::Sweep`]).
    #[must_use]
    pub const fn sweep(from: Color, to: Color, degrees: u16) -> Self {
        Self {
            from,
            to,
            direction: Direction::Sweep(degrees % 360),
            middle: [(0, Color::BLACK); MAX_STOPS],
            stops: 0,
        }
    }

    /// What a backend that cannot draw [`Direction::Angle`] or [`Direction::Sweep`] draws instead: an angle as the
    /// nearest straight direction (its ends swapped where it runs up or left), a sweep as radial. The other directions
    /// are themselves.
    #[must_use]
    pub const fn straight(self) -> Self {
        let (direction, swap) = match self.direction {
            Direction::Angle(d) => match ((d % 360) + 45) / 90 {
                1 => (Direction::Horizontal, false),
                2 => (Direction::Vertical, false),
                3 => (Direction::Horizontal, true),
                _ => (Direction::Vertical, true),
            },
            Direction::Sweep(_) => (Direction::Radial, false),
            d => (d, false),
        };
        let mut g = self;
        g.direction = direction;
        if !swap {
            return g;
        }
        g.from = self.to;
        g.to = self.from;
        let n = if (self.stops as usize) < MAX_STOPS {
            self.stops as usize
        } else {
            MAX_STOPS
        };
        let mut i = 0;
        while i < n {
            let (at, c) = self.middle[n - 1 - i];
            g.middle[i] = (1000 - if at > 1000 { 1000 } else { at }, c);
            i += 1;
        }
        g
    }

    /// The same gradient with `color` at `permille` thousandths of the way (500 is halfway). Stops are given in order: one
    /// that is before the one given last is put at it, past 1000 is put at 1000, and one past the third is left out.
    #[must_use]
    pub const fn stop(mut self, permille: u16, color: Color) -> Self {
        let n = self.stops as usize;
        if n >= MAX_STOPS {
            return self;
        }
        let mut at = if permille > 1000 { 1000 } else { permille };
        if n > 0 && at < self.middle[n - 1].0 {
            at = self.middle[n - 1].0;
        }
        self.middle[n] = (at, color);
        self.stops += 1;
        self
    }

    /// The colour `k` steps along of `steps` (0 is `from`, `steps - 1` is `to`; one step is `from`), each channel mixed in
    /// integers and rounded.
    #[must_use]
    pub const fn at(&self, k: u32, steps: u32) -> Color {
        if steps <= 1 || k == 0 {
            return self.from;
        }
        if k >= steps - 1 {
            return self.to;
        }
        const fn ch(a: u8, b: u8, k: u32, n: u32) -> u8 {
            let (a, b) = (a as i64, b as i64);
            let d = n as i64;
            ((a * (d - k as i64) + b * k as i64 + d / 2) / d) as u8
        }
        let n = steps - 1;
        if self.stops > 0 {
            return self.at_stops(k, n);
        }
        Color::rgba(
            ch(self.from.r, self.to.r, k, n),
            ch(self.from.g, self.to.g, k, n),
            ch(self.from.b, self.to.b, k, n),
            ch(self.from.a, self.to.a, k, n),
        )
    }
}

impl Gradient {
    /// The colour `k` of `n` steps along (0 < k < n) when there are stops between the ends: the segment `k / n` falls in is
    /// mixed like the whole of a plain gradient is.
    const fn at_stops(&self, k: u32, n: u32) -> Color {
        // Positions are compared in thousandths of `n`, so nothing is rounded before the mix.
        let at = k as i64 * 1000;
        let (mut a, mut pa) = (self.from, 0i64);
        let mut i = 0;
        while i < self.stops as usize {
            let (p, c) = self.middle[i];
            if at < p as i64 * n as i64 {
                return mix(a, c, at - pa * n as i64, (p as i64 - pa) * n as i64);
            }
            (a, pa) = (c, p as i64);
            i += 1;
        }
        // `k < n`, so a last stop at 1000 returned above and `pa < 1000` here.
        mix(a, self.to, at - pa * n as i64, (1000 - pa) * n as i64)
    }
}

/// `a` mixed with `b`, `num` parts of `den`, each channel in integers and rounded.
const fn mix(a: Color, b: Color, num: i64, den: i64) -> Color {
    const fn ch(a: u8, b: u8, num: i64, den: i64) -> u8 {
        ((a as i64 * (den - num) + b as i64 * num + den / 2) / den) as u8
    }
    Color::rgba(
        ch(a.r, b.r, num, den),
        ch(a.g, b.g, num, den),
        ch(a.b, b.b, num, den),
        ch(a.a, b.a, num, den),
    )
}

/// A soft shadow of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shadow {
    /// Where the shadow is from the box: right and down are positive.
    pub offset: (i32, i32),
    /// How far the edge is blurred, in pixels (0 is a hard edge).
    pub blur: u32,
    /// How much bigger (positive) or smaller the shadow is than the box before it is blurred.
    pub spread: i32,
    /// The colour at the middle of the shadow; its alpha is how dark it gets.
    pub color: Color,
}

impl Shadow {
    /// A shadow `blur` pixels soft, `dy` pixels below the box, in black at `alpha`.
    #[must_use]
    pub const fn drop(blur: u32, dy: i32, alpha: u8) -> Self {
        Self {
            offset: (0, dy),
            blur,
            spread: 0,
            color: Color::rgba(0, 0, 0, alpha),
        }
    }
}

/// How far in from the edge a row `dy` pixels from the top of a box with corners of `radius` starts, when the corners are round:
/// 0 where the row is past the corner. The chord of the circle at the middle of the row, rounded to cover the pixels it touches.
#[must_use]
pub const fn corner_inset(radius: u32, dy: u32) -> u32 {
    if radius == 0 || dy >= radius {
        return 0;
    }
    // A corner this big is beyond any surface; the cap keeps the squares below inside u64.
    let (radius, dy) = if radius > 1 << 30 {
        (1 << 30, if dy < (1 << 30) { dy } else { (1 << 30) - 1 })
    } else {
        (radius, dy)
    };
    // The distance from the circle's centre to the middle of the row, doubled to stay in integers.
    let d2 = 2 * (radius as u64) - 2 * (dy as u64) - 1;
    let r2 = 2 * (radius as u64);
    let chord2 = r2 * r2 - d2 * d2;
    // Integer square root of chord2: the doubled half-chord.
    let mut lo = 0u64;
    let mut hi = r2;
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if mid * mid <= chord2 {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    // radius - half_chord, rounded up so that a pixel the circle only grazes is left out.
    let inset = (r2 - lo).div_ceil(2);
    if inset > radius as u64 {
        radius
    } else {
        inset as u32
    }
}

/// A radial gradient drawn as discs, the biggest first, each one colour: for a backend without a real one. The box is clipped (with its
/// round corners) and the discs reach its corners, so the middle is `from` and the corners are `to`. At most [`MAX_BANDS`] discs.
/// Where a colour has alpha the discs pile up (a disc shows through to the one under it), so this is for colours that hide.
///
/// # Errors
/// Returns the backend's error.
pub fn rings<R: crate::Renderer + ?Sized>(
    r: &mut R,
    rect: Rect,
    radius: u32,
    g: &Gradient,
) -> Result<(), R::Error> {
    if rect.is_empty() {
        return Ok(());
    }
    // The distance from the middle to a corner, rounded up.
    let (w, h) = (u128::from(rect.w), u128::from(rect.h));
    let (mut lo, mut hi) = (0u128, 1u128 << 33);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if mid * mid * 4 < w * w + h * h {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let reach = lo;
    let count = u32::try_from(reach).unwrap_or(u32::MAX).clamp(1, MAX_BANDS);
    let middle = crate::Point::new(
        rect.x.saturating_add((rect.w / 2) as i32),
        rect.y.saturating_add((rect.h / 2) as i32),
    );
    r.save()?;
    r.clip_rounded(rect, radius.min(rect.w / 2).min(rect.h / 2))?;
    for k in (0..count).rev() {
        let disc = (reach * u128::from(k + 1)).div_ceil(u128::from(count));
        r.fill_circle(
            middle,
            u32::try_from(disc).unwrap_or(u32::MAX),
            g.at(k, count),
        )?;
    }
    r.restore()
}

/// The strips a default gradient is drawn in, as `(strip, colour)` where the strip is a rectangle inside `rect` with the corners of
/// `radius` cut out of it. Calls `fill` for each.
pub fn bands<E>(
    rect: Rect,
    radius: u32,
    g: &Gradient,
    mut fill: impl FnMut(Rect, Color) -> Result<(), E>,
) -> Result<(), E> {
    if rect.is_empty() {
        return Ok(());
    }
    let r = radius.min(rect.w / 2).min(rect.h / 2);
    let g = &g.straight();
    let (len, cross) = match g.direction {
        Direction::Horizontal => (rect.w, rect.h),
        _ => (rect.h, rect.w),
    };
    let strips = len.min(MAX_BANDS);
    for k in 0..strips {
        // Strip `k` covers the pixels from `a` to `b` along the gradient.
        let a = (u64::from(len) * u64::from(k) / u64::from(strips)) as u32;
        let b = (u64::from(len) * u64::from(k + 1) / u64::from(strips)) as u32;
        if b == a {
            continue;
        }
        // The colour of the middle of the strip.
        let colour = g.at(k, strips);
        // The corners cut by the circle: the strip is as wide as its most cut row.
        let inset = (a..b)
            .map(|p| corner_inset(r, p).max(corner_inset(r, len - 1 - p)))
            .max()
            .unwrap_or(0)
            .min(cross / 2);
        let strip = match g.direction {
            Direction::Vertical | Direction::Radial | Direction::Angle(_) | Direction::Sweep(_) => {
                Rect::new(
                    rect.x.saturating_add(inset as i32),
                    rect.y.saturating_add(a as i32),
                    cross - 2 * inset,
                    b - a,
                )
            }
            Direction::Horizontal => Rect::new(
                rect.x.saturating_add(a as i32),
                rect.y.saturating_add(inset as i32),
                b - a,
                cross - 2 * inset,
            ),
        };
        fill(strip, colour)?;
    }
    Ok(())
}

/// What a layer does to its group when the group ends ([`Renderer::push_filter_layer`](crate::Renderer::push_filter_layer)):
/// CSS's `filter`. Amounts are in thousandths (1000 is CSS's `100%` or `1`); the colour ones work on the straight (not
/// premultiplied) sRGB colours by the matrices of the Filter Effects specification, each channel clamped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Blurred as one, a Gaussian of this standard deviation in pixels (as
    /// [`push_blur_layer`](crate::Renderer::push_blur_layer)).
    Blur(u32),
    /// The group over its own shadow: its shape (its alpha) moved by `offset`, blurred by a Gaussian of `sigma` pixels and
    /// coloured `color` (CSS's `drop-shadow`, with the deviation given and not CSS's blur radius, which is twice it).
    DropShadow {
        /// How far the shadow is moved, right and down.
        offset: (i32, i32),
        /// The standard deviation of its blur, in pixels.
        sigma: u32,
        /// Its colour; the alpha is how dark it is.
        color: Color,
    },
    /// Each colour times the amount (1000: unchanged, 0: black).
    Brightness(u16),
    /// Each colour pushed from or toward the middle grey by the amount (1000: unchanged, 0: all grey).
    Contrast(u16),
    /// Toward grey by the amount (1000: wholly grey).
    Grayscale(u16),
    /// The hues turned round by this many degrees.
    HueRotate(u16),
    /// Toward the opposite colour by the amount (1000: wholly).
    Invert(u16),
    /// The alpha times the amount (as [`push_layer`](crate::Renderer::push_layer)).
    Opacity(u16),
    /// The colours more (over 1000) or less (under) saturated.
    Saturate(u16),
    /// Toward sepia by the amount (1000: wholly).
    Sepia(u16),
}

/// How a group is put together with the picture under it, the source `S` (the group) and the destination `D` (what was
/// there), each premultiplied: Porter and Duff's operators, as CSS's `mix-blend-mode`'s compositing and Vello's
/// `Compose` ([`Renderer::push_compose_layer`](crate::Renderer::push_compose_layer)). Each is `S * Fa + D * Fb`, with
/// `as` and `ad` the alphas of the two; the operator works over the whole box of its layer, so where the group drew
/// nothing it still acts (a `Copy` clears the rest of its box).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Compose {
    /// Nothing is left (`Fa = 0, Fb = 0`).
    Clear,
    /// The group replaces the picture (`1, 0`).
    Copy,
    /// The picture is kept and the group thrown away (`0, 1`).
    Dest,
    /// The group over the picture (`1, 1 - as`): what every other layer does.
    #[default]
    SrcOver,
    /// The picture over the group (`1 - ad, 1`).
    DestOver,
    /// The group where the picture is (`ad, 0`).
    SrcIn,
    /// The picture where the group is (`0, as`).
    DestIn,
    /// The group where the picture is not (`1 - ad, 0`).
    SrcOut,
    /// The picture where the group is not (`0, 1 - as`): the group cuts a hole.
    DestOut,
    /// The group over the picture, only where the picture is (`ad, 1 - as`).
    SrcAtop,
    /// The picture over the group, only where the group is (`1 - ad, as`).
    DestAtop,
    /// Each where the other is not (`1 - ad, 1 - as`).
    Xor,
    /// The two added, each channel at most 255 (`1, 1`).
    Plus,
}

impl Compose {
    /// The source `s` put together with the destination `d` (premultiplied `[r, g, b, a]`), each channel rounded.
    #[must_use]
    pub const fn apply(self, s: [u8; 4], d: [u8; 4]) -> [u8; 4] {
        let (sa, da) = (s[3] as u32, d[3] as u32);
        // The factors, in 255ths.
        let (fa, fb) = match self {
            Self::Clear => (0, 0),
            Self::Copy => (255, 0),
            Self::Dest => (0, 255),
            Self::SrcOver => (255, 255 - sa),
            Self::DestOver => (255 - da, 255),
            Self::SrcIn => (da, 0),
            Self::DestIn => (0, sa),
            Self::SrcOut => (255 - da, 0),
            Self::DestOut => (0, 255 - sa),
            Self::SrcAtop => (da, 255 - sa),
            Self::DestAtop => (255 - da, sa),
            Self::Xor => (255 - da, 255 - sa),
            Self::Plus => (255, 255),
        };
        let mut out = [0u8; 4];
        let mut c = 0;
        while c < 4 {
            let v = (s[c] as u32 * fa + d[c] as u32 * fb + 127) / 255;
            out[c] = if v > 255 { 255 } else { v as u8 };
            c += 1;
        }
        out
    }
}

/// The layers of a default shadow of `rect` with corners of `radius`, from the biggest and faintest to the smallest and darkest:
/// `(rectangle, radius, colour)`. None when the shadow cannot be seen (no alpha, or an empty box).
pub fn shadow_layers<E>(
    rect: Rect,
    radius: u32,
    s: &Shadow,
    mut draw: impl FnMut(Rect, u32, Color) -> Result<(), E>,
) -> Result<(), E> {
    if rect.is_empty() || s.color.a == 0 {
        return Ok(());
    }
    let base = Rect::new(
        rect.x.saturating_add(s.offset.0),
        rect.y.saturating_add(s.offset.1),
        rect.w,
        rect.h,
    );
    let layers = s.blur.clamp(1, MAX_SHADOW_LAYERS);
    // Each layer adds a share of the colour, so the middle ends up near the colour's alpha.
    let alpha = (u32::from(s.color.a) * 2 / (layers + 1)).clamp(1, 255) as u8;
    for k in 0..layers {
        // The first layer reaches `blur` beyond the spread edge, the last one stops `blur / 2` inside it: the edge is soft on both
        // sides, as a blurred box is.
        let grow = i64::from(s.spread)
            + i64::from(s.blur) * i64::from(layers - k) / i64::from(layers)
            - i64::from(s.blur) / 2;
        let r = grown(base, grow);
        if r.is_empty() {
            continue;
        }
        let radius = (i64::from(radius) + grow).clamp(0, i64::from(u32::MAX)) as u32;
        draw(r, radius, s.color.with_alpha(alpha))?;
    }
    Ok(())
}

/// The pixels a shadow of a box in `rect` can reach, on every backend: the box moved by the offset and grown by the spread
/// and the blur (no backend's shadow goes farther: the stacked boxes reach the blur, a blurred box about half of it).
#[must_use]
pub fn shadow_reach(rect: Rect, s: &Shadow) -> Rect {
    let moved = Rect::new(
        rect.x.saturating_add(s.offset.0),
        rect.y.saturating_add(s.offset.1),
        rect.w,
        rect.h,
    );
    grown(moved, i64::from(s.spread) + i64::from(s.blur))
}

/// `r` made `by` pixels bigger on every side (smaller when negative), empty rather than inverted.
fn grown(r: Rect, by: i64) -> Rect {
    let w = i64::from(r.w) + 2 * by;
    let h = i64::from(r.h) + 2 * by;
    if w <= 0 || h <= 0 {
        return Rect::new(0, 0, 0, 0);
    }
    Rect::new(
        (i64::from(r.x) - by).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        (i64::from(r.y) - by).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        w.min(i64::from(u32::MAX)) as u32,
        h.min(i64::from(u32::MAX)) as u32,
    )
}

/// The widest window half of a backdrop blur uses, in pixels: a bigger blur is the same window drawn again
/// ([`Renderer::blur_backdrop`](crate::Renderer::blur_backdrop)), so every backend gives the same picture.
pub const BLUR_REACH: u32 = 8;

/// How many times a backdrop blur of radius `blur` draws its window (`BLUR_REACH` wide at most) and how wide the window is.
#[must_use]
pub const fn blur_passes(blur: u32) -> (u32, u32) {
    (
        1 + blur.saturating_sub(1) / BLUR_REACH,
        if blur < BLUR_REACH { blur } else { BLUR_REACH },
    )
}

/// How a group ([`Renderer::push_layer_blend`](crate::Renderer::push_layer_blend)) mixes with the picture under it: the
/// separable modes of CSS and Vello, worked out one channel at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    /// What the group draws replaces what is under it.
    #[default]
    Normal,
    /// Darker: a channel is the product of the two (white leaves the picture as it is).
    Multiply,
    /// Lighter: the complement of the product of the complements (black leaves the picture as it is).
    Screen,
    /// Multiply where the picture is dark, screen where it is light.
    Overlay,
    /// The darker of the two channels.
    Darken,
    /// The lighter of the two channels.
    Lighten,
}

impl BlendMode {
    /// One channel (0 to 255) of an opaque source `src` over the backdrop `back`.
    #[must_use]
    pub const fn mix(self, back: u8, src: u8) -> u8 {
        let (b, s) = (back as u32, src as u32);
        let r = match self {
            Self::Normal => s,
            Self::Multiply => (b * s + 127) / 255,
            Self::Screen => b + s - (b * s + 127) / 255,
            Self::Overlay => {
                if b < 128 {
                    (2 * b * s + 127) / 255
                } else {
                    255 - (2 * (255 - b) * (255 - s) + 127) / 255
                }
            }
            Self::Darken => {
                if b < s {
                    b
                } else {
                    s
                }
            }
            Self::Lighten => {
                if b > s {
                    b
                } else {
                    s
                }
            }
        };
        if r > 255 { 255 } else { r as u8 }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::vec::Vec;

    #[test]
    fn porter_duff_is_its_factors() {
        use super::Compose::*;
        // Half-clear red over half-clear blue, premultiplied.
        let (s, d) = ([128, 0, 0, 128], [0, 0, 128, 128]);
        let cases = [
            (Clear, [0, 0, 0, 0]),
            (Copy, s),
            (Dest, d),
            (SrcOver, [128, 0, 64, 192]),
            (DestOver, [64, 0, 128, 192]),
            (SrcIn, [64, 0, 0, 64]),
            (DestIn, [0, 0, 64, 64]),
            (SrcOut, [64, 0, 0, 64]),
            (DestOut, [0, 0, 64, 64]),
            (SrcAtop, [64, 0, 64, 128]),
            (DestAtop, [64, 0, 64, 128]),
            (Xor, [64, 0, 64, 127]),
            (Plus, [128, 0, 128, 255]),
        ];
        for (op, want) in cases {
            assert_eq!(op.apply(s, d), want, "{op:?}");
        }
        assert_eq!(
            Plus.apply([200, 0, 0, 200], [100, 0, 0, 100]),
            [255, 0, 0, 255],
            "added, at most 255"
        );
        assert_eq!(Compose::default(), SrcOver);
        // Opaque over anything is itself; anything over nothing is itself.
        for op in [SrcOver, SrcAtop, Copy] {
            assert_eq!(
                op.apply([10, 20, 30, 255], [200, 100, 0, 255]),
                [10, 20, 30, 255],
                "{op:?}"
            );
        }
        assert_eq!(SrcOver.apply([10, 20, 30, 40], [0; 4]), [10, 20, 30, 40]);
    }

    use super::*;

    #[test]
    fn a_gradient_runs_from_one_colour_to_the_other_and_never_leaves_between() {
        let g = Gradient::vertical(Color::rgb(0, 0, 0), Color::rgb(255, 100, 50));
        assert_eq!(g.at(0, 11), Color::rgb(0, 0, 0));
        assert_eq!(g.at(10, 11), Color::rgb(255, 100, 50));
        assert_eq!(g.at(5, 11), Color::rgb(128, 50, 25));
        assert_eq!(g.at(7, 1), g.from, "one step is the start");
        assert_eq!(g.at(3, 0), g.from);
        assert_eq!(g.at(99, 5), g.to, "past the end is the end");
        for steps in [2u32, 3, 7, 256, 1000] {
            let mut last = g.at(0, steps);
            for k in 1..steps {
                let c = g.at(k, steps);
                assert!(
                    c.r >= last.r && c.g >= last.g && c.b >= last.b,
                    "monotone at {k} of {steps}"
                );
                last = c;
            }
        }
        // Alpha runs too.
        let fade = Gradient::horizontal(Color::rgba(9, 9, 9, 0), Color::rgba(9, 9, 9, 200));
        assert_eq!(
            (fade.at(0, 5).a, fade.at(2, 5).a, fade.at(4, 5).a),
            (0, 100, 200)
        );
    }

    #[test]
    fn stops_bend_a_gradient_through_a_colour_and_without_them_it_is_what_it_was() {
        let (r, g, b) = (
            Color::rgb(255, 0, 0),
            Color::rgb(0, 255, 0),
            Color::rgb(0, 0, 255),
        );
        let three = Gradient::horizontal(r, b).stop(500, g);
        assert_eq!(three.at(0, 101), r);
        assert_eq!(three.at(50, 101), g);
        assert_eq!(three.at(100, 101), b);
        assert_eq!(
            three.at(25, 101),
            Color::rgb(128, 128, 0),
            "halfway to the stop"
        );
        assert_eq!(three.at(75, 101), Color::rgb(0, 128, 128));
        // An uneven place, and a stop at an end.
        let early = Gradient::vertical(r, b).stop(200, g);
        assert_eq!(early.at(20, 101), g);
        assert_eq!(early.at(60, 101), Color::rgb(0, 128, 128));
        let at_end = Gradient::vertical(r, b).stop(1000, g);
        assert_eq!(at_end.at(100, 101), b, "the end is the end");
        assert_eq!(at_end.at(50, 101), Color::rgb(128, 128, 0));
        let past = Gradient::vertical(r, b).stop(5000, g);
        assert_eq!(past.middle[0].0, 1000, "past the end is put at the end");
        assert_eq!(past.at(50, 101), Color::rgb(128, 128, 0));
        let at_start = Gradient::vertical(r, b).stop(0, g);
        assert_eq!(at_start.at(0, 101), r);
        assert_eq!(at_start.at(50, 101), Color::rgb(0, 128, 128));
        // Three stops in order, one out of order is put at the one before, one too many is left out.
        let many = Gradient::vertical(r, b)
            .stop(300, g)
            .stop(100, r)
            .stop(900, g)
            .stop(950, b);
        assert_eq!(many.stops, 3);
        assert_eq!(many.middle[1].0, 300);
        assert_eq!(
            many.at(30, 101),
            r,
            "the later of two at one place wins from there on"
        );
        // Without stops the old result, step for step.
        let plain = Gradient::horizontal(r, b);
        for steps in [2u32, 3, 7, 100, 255] {
            for k in 0..steps {
                let n = steps - 1;
                let want = |a: u8, b: u8| {
                    ((i64::from(a) * i64::from(n - k.min(n))
                        + i64::from(b) * i64::from(k.min(n))
                        + i64::from(n / 2))
                        / i64::from(n)) as u8
                };
                if k > 0 && k < n {
                    assert_eq!(plain.at(k, steps).r, want(255, 0));
                }
            }
        }
        // The in-between colours of a stop never leave the two they are between.
        for k in 0..101 {
            let c = three.at(k, 101);
            assert!(
                u16::from(c.r) + u16::from(c.g) + u16::from(c.b) <= 256,
                "{k}: {c:?}"
            );
        }
    }

    #[test]
    fn the_corner_inset_is_zero_past_the_corner_and_the_radius_at_the_very_top() {
        assert_eq!(corner_inset(0, 0), 0);
        assert_eq!(corner_inset(8, 8), 0);
        assert_eq!(corner_inset(8, 100), 0);
        assert!(
            corner_inset(8, 0) >= 6 && corner_inset(8, 0) <= 8,
            "{}",
            corner_inset(8, 0)
        );
        // Getting less as the row goes down, never negative, never more than the radius.
        for r in [1u32, 2, 5, 16, 100] {
            let mut last = r;
            for dy in 0..r {
                let i = corner_inset(r, dy);
                assert!(i <= last && i <= r, "r {r} dy {dy}: {i}");
                last = i;
            }
            assert!(corner_inset(r, r - 1) <= 1 + r / 10, "r {r}");
        }
        // The huge ones do not overflow.
        let _ = corner_inset(u32::MAX, 0);
        let _ = corner_inset(u32::MAX, u32::MAX - 1);
    }

    #[test]
    fn bands_cover_the_box_exactly_once_in_order_and_cut_the_corners() {
        for (w, h, radius, dir) in [
            (40u32, 30u32, 0u32, Direction::Vertical),
            (40, 30, 10, Direction::Vertical),
            (40, 30, 10, Direction::Horizontal),
            (3, 500, 4, Direction::Vertical),
            (1, 1, 9, Direction::Horizontal),
            (2000, 7, 3, Direction::Horizontal),
        ] {
            let g = Gradient {
                from: Color::BLACK,
                to: Color::WHITE,
                direction: dir,
                middle: [(0, Color::BLACK); MAX_STOPS],
                stops: 0,
            };
            let rect = Rect::new(5, 7, w, h);
            let mut strips: Vec<(Rect, Color)> = Vec::new();
            bands::<()>(rect, radius, &g, |r, c| {
                strips.push((r, c));
                Ok(())
            })
            .unwrap();
            assert!(strips.len() as u32 <= MAX_BANDS, "{} strips", strips.len());
            assert!(!strips.is_empty());
            // In order along the gradient, edge to edge, no gap and no overlap.
            let mut next = match dir {
                Direction::Vertical
                | Direction::Radial
                | Direction::Angle(_)
                | Direction::Sweep(_) => rect.y,
                Direction::Horizontal => rect.x,
            };
            for (s, _) in &strips {
                let start = match dir {
                    Direction::Vertical
                    | Direction::Radial
                    | Direction::Angle(_)
                    | Direction::Sweep(_) => s.y,
                    Direction::Horizontal => s.x,
                };
                assert_eq!(start, next, "{w}x{h} r{radius} {dir:?}");
                next = start
                    + match dir {
                        Direction::Vertical
                        | Direction::Radial
                        | Direction::Angle(_)
                        | Direction::Sweep(_) => s.h,
                        Direction::Horizontal => s.w,
                    } as i32;
                // Inside the box.
                assert!(
                    s.x >= rect.x
                        && s.y >= rect.y
                        && s.right() <= rect.right()
                        && s.bottom() <= rect.bottom()
                );
            }
            assert_eq!(
                next,
                match dir {
                    Direction::Vertical
                    | Direction::Radial
                    | Direction::Angle(_)
                    | Direction::Sweep(_) => rect.bottom(),
                    Direction::Horizontal => rect.right(),
                },
                "reaches the far edge"
            );
            // The colours run from the start to the end.
            assert_eq!(strips.first().unwrap().1, Color::BLACK);
            assert_eq!(
                strips.last().unwrap().1,
                if strips.len() == 1 {
                    Color::BLACK
                } else {
                    Color::WHITE
                }
            );
            // Round corners: the first strip is narrower than the box, a flat one is the whole box.
            if radius >= 2 && w.min(h) >= 6 {
                let first = strips[0].0;
                let across = match dir {
                    Direction::Vertical
                    | Direction::Radial
                    | Direction::Angle(_)
                    | Direction::Sweep(_) => (first.w, w),
                    Direction::Horizontal => (first.h, h),
                };
                assert!(
                    across.0 < across.1,
                    "{w}x{h} r{radius}: the first strip is cut"
                );
            }
        }
        // An empty box draws nothing.
        bands::<()>(
            Rect::new(0, 0, 0, 5),
            3,
            &Gradient::vertical(Color::BLACK, Color::WHITE),
            |_, _| panic!(),
        )
        .unwrap();
    }

    #[test]
    fn a_shadow_is_layers_from_the_widest_and_faintest_to_the_narrowest_and_darkest() {
        let rect = Rect::new(50, 50, 40, 30);
        let s = Shadow::drop(8, 4, 120);
        let mut layers: Vec<(Rect, u32, Color)> = Vec::new();
        shadow_layers::<()>(rect, 6, &s, |r, rad, c| {
            layers.push((r, rad, c));
            Ok(())
        })
        .unwrap();
        assert_eq!(layers.len(), 8);
        // Smaller and smaller, all around the same middle, the offset applied.
        for w in layers.windows(2) {
            assert!(w[1].0.w < w[0].0.w && w[1].0.h < w[0].0.h);
            assert!(w[1].1 <= w[0].1 + 1);
        }
        let mid = |r: Rect| (r.x + r.w as i32 / 2, r.y + r.h as i32 / 2);
        assert!(
            layers.iter().all(|l| mid(l.0) == (70, 69)),
            "{:?}",
            layers.iter().map(|l| mid(l.0)).collect::<Vec<_>>()
        );
        // The biggest reaches past the box by about the blur; the smallest is inside it.
        assert!(layers[0].0.w > rect.w + 4 && layers[7].0.w < rect.w);
        // Translucent, and the colour is the shadow's.
        assert!(
            layers
                .iter()
                .all(|l| l.2.a > 0 && l.2.a < 120 && (l.2.r, l.2.g, l.2.b) == (0, 0, 0))
        );
        // Stacked, the centre is about as dark as asked (within a third, since the layers add up in thirds of the rest).
        let mut a = 0.0f64;
        for l in &layers {
            a = a + (1.0 - a) * f64::from(l.2.a) / 255.0;
        }
        assert!(
            (a * 255.0 - 120.0).abs() < 40.0,
            "centre alpha {}",
            a * 255.0
        );
        // Nothing to draw: invisible colour, empty box.
        shadow_layers::<()>(rect, 6, &Shadow::drop(8, 4, 0), |_, _, _| panic!()).unwrap();
        shadow_layers::<()>(Rect::new(0, 0, 0, 9), 6, &s, |_, _, _| panic!()).unwrap();
        // A hard shadow (no blur) is one layer, as big as the box shifted.
        let mut one = Vec::new();
        shadow_layers::<()>(
            rect,
            0,
            &Shadow {
                offset: (3, 5),
                blur: 0,
                spread: 2,
                color: Color::rgba(0, 0, 0, 90),
            },
            |r, _, _| {
                one.push(r);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(one, [Rect::new(51, 53, 44, 34)]);
        // Absurd values do not panic.
        shadow_layers::<()>(
            Rect::new(i32::MAX, i32::MIN, u32::MAX, u32::MAX),
            u32::MAX,
            &Shadow {
                offset: (i32::MAX, i32::MIN),
                blur: u32::MAX,
                spread: i32::MIN,
                color: Color::BLACK,
            },
            |_, _, _| Ok(()),
        )
        .unwrap();
    }

    #[test]
    fn blend_modes_keep_their_identities_and_stay_in_range() {
        for v in [0u8, 1, 77, 127, 128, 200, 254, 255] {
            assert_eq!(BlendMode::Multiply.mix(v, 255), v, "white");
            assert_eq!(BlendMode::Multiply.mix(v, 0), 0, "black");
            assert_eq!(BlendMode::Screen.mix(v, 0), v, "black");
            assert_eq!(BlendMode::Screen.mix(v, 255), 255, "white");
            assert_eq!(BlendMode::Normal.mix(v, 9), 9);
            assert_eq!(BlendMode::Darken.mix(v, 100), v.min(100));
            assert_eq!(BlendMode::Lighten.mix(v, 100), v.max(100));
            for s in [0u8, 50, 128, 255] {
                let (m, sc) = (BlendMode::Multiply.mix(v, s), BlendMode::Screen.mix(v, s));
                assert!(m <= v.min(s) && sc >= v.max(s), "{v} {s}");
                let _ = BlendMode::Overlay.mix(v, s);
            }
        }
        // Overlay: dark backdrop multiplies twice, light screens.
        assert_eq!(BlendMode::Overlay.mix(64, 128), 64);
        assert_eq!(BlendMode::Overlay.mix(192, 128), 192);
        assert_eq!(BlendMode::Overlay.mix(0, 255), 0);
        assert_eq!(BlendMode::Overlay.mix(255, 0), 255);
    }
}
