//! A borrowed RGBA image.

use crate::{color::Color, geometry::Rect};

/// An image of `width` x `height` pixels: 4 bytes per pixel, straight RGBA, row by row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Image<'a> {
    width: u32,
    height: u32,
    rgba: &'a [u8],
    sampling: Sampling,
    id: Option<u64>,
}

/// How a picture drawn bigger or smaller than its own size picks its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sampling {
    /// The pixel under the middle of each one drawn ([`source_of`]): hard edges, pixel art stays pixel art.
    #[default]
    Nearest,
    /// The four pixels around, weighted by how near they are.
    Bilinear,
    /// The sixteen pixels around, through Mitchell's cubic (B = C = 1/3, Vello's and Skia's `High`): sharper than
    /// bilinear when made bigger. A backend that cannot draws it bilinear.
    Bicubic,
}

/// What a picture shows past its edge, where it fills more than the box it is placed in
/// ([`Renderer::fill_image`](crate::Renderer::fill_image)). Each axis the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Extend {
    /// Its edge pixels go on.
    #[default]
    Pad,
    /// It is drawn again and again (tiles).
    Repeat,
    /// It is drawn again and again, every other one mirrored, so the tiles meet without a seam.
    Reflect,
}

impl Extend {
    /// The pixel of a side `n` long shown at place `i` (any whole number, before the side or past it).
    #[must_use]
    pub const fn index(self, i: i64, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let n = n as i64;
        match self {
            Self::Pad => {
                if i < 0 {
                    0
                } else if i >= n {
                    (n - 1) as u32
                } else {
                    i as u32
                }
            }
            Self::Repeat => i.rem_euclid(n) as u32,
            Self::Reflect => {
                let r = i.rem_euclid(2 * n);
                (if r >= n { 2 * n - 1 - r } else { r }) as u32
            }
        }
    }
}

impl<'a> Image<'a> {
    /// Wraps `rgba`, which must hold exactly `width * height * 4` bytes; `None` otherwise.
    #[must_use]
    pub fn new(width: u32, height: u32, rgba: &'a [u8]) -> Option<Self> {
        let want = u64::from(width)
            .checked_mul(u64::from(height))?
            .checked_mul(4)?;
        (rgba.len() as u64 == want).then_some(Self {
            width,
            height,
            rgba,
            sampling: Sampling::Nearest,
            id: None,
        })
    }

    /// Drawn smoothed (bilinear) when it is scaled, instead of pixel for pixel (nearest neighbour, the default). At its own
    /// size it makes no difference. A backend that cannot smooth draws it as it is.
    #[must_use]
    pub const fn smooth(mut self, on: bool) -> Self {
        self.sampling = if on {
            Sampling::Bilinear
        } else {
            Sampling::Nearest
        };
        self
    }

    /// Drawn with `sampling` when it is scaled ([`Sampling`]); at its own size it is drawn pixel for pixel whatever this is.
    #[must_use]
    pub const fn sampling(mut self, sampling: Sampling) -> Self {
        self.sampling = sampling;
        self
    }

    /// Whether the picture is to be smoothed when it is scaled (any sampling but [`Sampling::Nearest`]).
    #[must_use]
    pub const fn is_smooth(&self) -> bool {
        !matches!(self.sampling, Sampling::Nearest)
    }

    /// How it is sampled when it is scaled.
    #[must_use]
    pub const fn sampled(&self) -> Sampling {
        self.sampling
    }

    /// The same picture with a name the backend may keep what it made of it under (a texture on a GPU, a converted copy)
    /// from one frame to the next. The caller promises that the same id always comes with the same pixels: a picture that
    /// changes takes a new id. Without one, nothing is kept. Ids with the top bit set are fusuma-ui's (its static
    /// pictures, by where they are).
    #[must_use]
    pub const fn keep(mut self, id: u64) -> Self {
        self.id = Some(id);
        self
    }

    /// The name given by [`keep`](Self::keep).
    #[must_use]
    pub const fn id(&self) -> Option<u64> {
        self.id
    }

    /// The colour of pixel `(dx, dy)` of the picture drawn `dw` by `dh`, smoothed: the four pixels around the middle of it,
    /// weighted by how near they are (in 256ths), colours by their alpha. At the edge the outer pixel goes on. Where `dw` is the
    /// picture's width and `dh` its height this is the pixel itself.
    #[must_use]
    pub fn smoothed(&self, dx: u32, dy: u32, dw: u32, dh: u32) -> [u8; 4] {
        if self.width == 0 || self.height == 0 || dw == 0 || dh == 0 {
            return [0; 4];
        }
        let axis = |d: u32, src: u32, dst: u32| {
            let u = ((2 * u64::from(d) + 1) * u64::from(src) * 256 / (2 * u64::from(dst)))
                .saturating_sub(128);
            let i = (u >> 8) as u32;
            (i, (i + 1).min(src - 1), (u & 255) as u32)
        };
        let (x0, x1, fx) = axis(dx, self.width, dw);
        let (y0, y1, fy) = axis(dy, self.height, dh);
        let mut sum = [0u64; 4];
        let mut weight = 0u64;
        for (y, wy) in [(y0, 256 - fy), (y1, fy)] {
            for (x, wx) in [(x0, 256 - fx), (x1, fx)] {
                let Some(p) = self.pixel(x, y) else { continue };
                let w = u64::from(wx * wy) * u64::from(p[3]);
                for c in 0..3 {
                    sum[c] += w * u64::from(p[c]);
                }
                sum[3] += u64::from(wx * wy) * u64::from(p[3]);
                weight += w;
            }
        }
        if weight == 0 {
            return [0; 4];
        }
        let rgb = |c: usize| ((sum[c] + weight / 2) / weight) as u8;
        [rgb(0), rgb(1), rgb(2), ((sum[3] + 32_768) >> 16) as u8]
    }

    /// Width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// The raw bytes.
    #[must_use]
    pub const fn rgba(&self) -> &'a [u8] {
        self.rgba
    }

    /// The pixel at `(x, y)` as `[r, g, b, a]`, or `None` outside the image.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (u64::from(y) * u64::from(self.width) + u64::from(x)) as usize * 4;
        self.rgba.get(i..i + 4)?.try_into().ok()
    }
}

/// The body of [`Renderer::fill_image`]'s default, inside a clip of `rect`.
pub(crate) fn tiles<R: crate::Renderer + ?Sized>(
    r: &mut R,
    rect: Rect,
    image: &Image<'_>,
    place: Rect,
    extend: Extend,
) -> Result<(), R::Error> {
    let (w, h) = (image.width(), image.height());
    let pixel = |x: u32, y: u32| {
        let [r, g, b, a] = image.pixel(x, y).unwrap_or([0; 4]);
        Color::rgba(r, g, b, a)
    };
    // A box from `(x0, y0)` to `(x1, y1)`, in `i64`, clamped to what a `Rect` holds; nothing where it is empty.
    let fill = |r: &mut R, x0: i64, y0: i64, x1: i64, y1: i64, c: Color| {
        let lo = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        let (x0, y0, x1, y1) = (lo(x0), lo(y0), lo(x1), lo(y1));
        if x1 <= x0 || y1 <= y0 || c.a == 0 {
            return Ok(());
        }
        let at = Rect::new(x0 as i32, y0 as i32, (x1 - x0) as u32, (y1 - y0) as u32);
        r.fill_rect(at, 0, c)
    };
    let (rx0, ry0) = (i64::from(rect.x), i64::from(rect.y));
    let (rx1, ry1) = (rx0 + i64::from(rect.w), ry0 + i64::from(rect.h));
    let (px0, py0) = (i64::from(place.x), i64::from(place.y));
    let (pw, ph) = (i64::from(place.w), i64::from(place.h));
    let (px1, py1) = (px0 + pw, py0 + ph);
    if extend == Extend::Pad {
        r.draw_image_in(image, place)?;
        // The edge columns up and down, the edge rows left and right.
        for sx in 0..w {
            let (a, b) = shown_at(sx, w, place.w);
            let (a, b) = (px0 + i64::from(a), px0 + i64::from(b));
            fill(r, a, ry0, b, py0, pixel(sx, 0))?;
            fill(r, a, py1, b, ry1, pixel(sx, h - 1))?;
        }
        for sy in 0..h {
            let (a, b) = shown_at(sy, h, place.h);
            let (a, b) = (py0 + i64::from(a), py0 + i64::from(b));
            fill(r, rx0, a, px0, b, pixel(0, sy))?;
            fill(r, px1, a, rx1, b, pixel(w - 1, sy))?;
        }
        fill(r, rx0, ry0, px0, py0, pixel(0, 0))?;
        fill(r, px1, ry0, rx1, py0, pixel(w - 1, 0))?;
        fill(r, rx0, py1, px0, ry1, pixel(0, h - 1))?;
        return fill(r, px1, py1, rx1, ry1, pixel(w - 1, h - 1));
    }
    // The tiles `rect` touches, counted from the one at `place`.
    const MOST: i64 = 64;
    let (tx0, ty0) = ((rx0 - px0).div_euclid(pw), (ry0 - py0).div_euclid(ph));
    let (tx1, ty1) = (
        (rx1 - 1 - px0).div_euclid(pw).min(tx0 + MOST - 1),
        (ry1 - 1 - py0).div_euclid(ph).min(ty0 + MOST - 1),
    );
    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            let (x0, y0) = (px0 + tx * pw, py0 + ty * ph);
            let flip = (
                extend == Extend::Reflect && tx.rem_euclid(2) == 1,
                extend == Extend::Reflect && ty.rem_euclid(2) == 1,
            );
            if flip == (false, false) {
                let (Ok(x), Ok(y)) = (i32::try_from(x0), i32::try_from(y0)) else {
                    continue;
                };
                r.draw_image_in(image, Rect::new(x, y, place.w, place.h))?;
                continue;
            }
            for sy in 0..h {
                let (a, b) = shown_at(sy, h, place.h);
                let (a, b) = if flip.1 {
                    (place.h - b, place.h - a)
                } else {
                    (a, b)
                };
                for sx in 0..w {
                    let (c, d) = shown_at(sx, w, place.w);
                    let (c, d) = if flip.0 {
                        (place.w - d, place.w - c)
                    } else {
                        (c, d)
                    };
                    let (c, d) = (x0 + i64::from(c), x0 + i64::from(d));
                    fill(r, c, y0 + i64::from(a), d, y0 + i64::from(b), pixel(sx, sy))?;
                }
            }
        }
    }
    Ok(())
}

/// Which pixel of a side `src` long is shown at pixel `d` of that side drawn `dst` long: the one under the middle of `d`
/// (nearest neighbour). Every backend scales an image by this rule, so they show the same picture.
#[must_use]
pub const fn source_of(d: u32, src: u32, dst: u32) -> u32 {
    if src == 0 || dst == 0 {
        return 0;
    }
    let s = (2 * d as u64 + 1) * src as u64 / (2 * dst as u64);
    if s >= src as u64 { src - 1 } else { s as u32 }
}

/// Where pixel `s` of a side `src` long is shown when that side is drawn `dst` long: its first pixel and one past its last
/// (the same when it is not shown, as happens when the picture is made smaller). The other way round of [`source_of`].
#[must_use]
pub const fn shown_at(s: u32, src: u32, dst: u32) -> (u32, u32) {
    // The first `d` with (2d + 1) * src >= 2 * dst * s.
    const fn first(s: u128, src: u128, dst: u128) -> u32 {
        let d = (2 * dst * s).saturating_sub(src).div_ceil(2 * src);
        if d > dst { dst as u32 } else { d as u32 }
    }
    if src == 0 || s >= src {
        return (dst, dst);
    }
    let (src, dst) = (src as u128, dst as u128);
    (first(s as u128, src, dst), first(s as u128 + 1, src, dst))
}

/// How a picture fills a box that is not its own size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    /// At its own size, in the middle of the box; what does not go in is cut.
    #[default]
    Own,
    /// Stretched to the box, whatever its shape.
    Fill,
    /// As big as goes in the box with its shape kept: bars are left at two sides.
    Contain,
    /// As small as covers the box with its shape kept: two sides are cut.
    Cover,
}

/// Where along one side of a box a picture that does not fill it sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Along {
    /// At the left or the top.
    Start,
    /// In the middle.
    #[default]
    Middle,
    /// At the right or the bottom.
    End,
}

/// Where a picture sits in its box (`object-position`): along each side. The middle of both is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Anchor {
    /// Along the width.
    pub x: Along,
    /// Along the height.
    pub y: Along,
}

impl Anchor {
    /// In the middle of the box.
    pub const CENTER: Self = Self::new(Along::Middle, Along::Middle);
    /// In the top left corner.
    pub const TOP_LEFT: Self = Self::new(Along::Start, Along::Start);
    /// In the bottom right corner.
    pub const BOTTOM_RIGHT: Self = Self::new(Along::End, Along::End);

    /// Along `x` and along `y`.
    #[must_use]
    pub const fn new(x: Along, y: Along) -> Self {
        Self { x, y }
    }
}

impl Fit {
    /// Where a picture of `w` x `h` pixels is drawn for the box `r`: in the middle of it, and with [`Fit::Cover`] or
    /// [`Fit::Own`] it may reach outside (the caller cuts to the box). A side is never rounded to nothing, so a thin
    /// picture stays a line. Empty when the picture or the box is.
    #[must_use]
    pub fn place(self, w: u32, h: u32, r: crate::Rect) -> crate::Rect {
        self.place_at(w, h, r, Anchor::CENTER)
    }

    /// Like [`place`](Self::place), with the picture at `at` in the box instead of in the middle: the room that is left
    /// (or, for a picture that reaches outside, the part that is cut) is at the other side.
    #[must_use]
    pub fn place_at(self, w: u32, h: u32, r: crate::Rect, at: Anchor) -> crate::Rect {
        if w == 0 || h == 0 || r.w == 0 || r.h == 0 {
            return crate::Rect::new(r.x, r.y, 0, 0);
        }
        let (pw, ph, bw, bh) = (u64::from(w), u64::from(h), u64::from(r.w), u64::from(r.h));
        // The other side at the picture's shape, to the nearest pixel.
        let scaled = |side: u64, by: u64, of: u64| ((side * by + of / 2) / of).max(1);
        // The box is narrower than the picture's shape: its width is what `Contain` fills.
        let narrow = bw * ph <= bh * pw;
        let (dw, dh) = match self {
            Self::Own => (pw, ph),
            Self::Fill => (bw, bh),
            Self::Contain if narrow => (bw, scaled(ph, bw, pw)),
            Self::Cover if !narrow => (bw, scaled(ph, bw, pw)),
            Self::Contain | Self::Cover => (scaled(pw, bh, ph), bh),
        };
        let middle = |at: i32, room: u64, side: u64, along: Along| {
            let left = i128::from(room) - i128::from(side);
            let moved = i128::from(at)
                + match along {
                    Along::Start => 0,
                    Along::Middle => left / 2,
                    Along::End => left,
                };
            moved.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32
        };
        crate::Rect::new(
            middle(r.x, bw, dw, at.x),
            middle(r.y, bh, dh, at.y),
            u32::try_from(dw).unwrap_or(u32::MAX),
            u32::try_from(dh).unwrap_or(u32::MAX),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_placed_in_its_box_by_its_fit() {
        use crate::Rect;
        let b = Rect::new(10, 20, 100, 50);
        // Own size: in the middle, outside the box when bigger.
        assert_eq!(Fit::Own.place(40, 10, b), Rect::new(40, 40, 40, 10));
        assert_eq!(Fit::Own.place(200, 60, b), Rect::new(-40, 15, 200, 60));
        assert_eq!(Fit::default(), Fit::Own);
        // Fill: the box.
        assert_eq!(Fit::Fill.place(3, 7, b), b);
        // Contain: the side that is short of room fills, the other keeps the shape and is in the middle.
        assert_eq!(Fit::Contain.place(40, 10, b), Rect::new(10, 32, 100, 25));
        assert_eq!(Fit::Contain.place(10, 40, b), Rect::new(53, 20, 13, 50));
        // Cover: the other way round, and the picture reaches outside.
        assert_eq!(Fit::Cover.place(40, 10, b), Rect::new(-40, 20, 200, 50));
        assert_eq!(Fit::Cover.place(10, 40, b), Rect::new(10, -155, 100, 400));
        // The box's own shape: all three are the box.
        for fit in [Fit::Fill, Fit::Contain, Fit::Cover] {
            assert_eq!(fit.place(20, 10, b), b);
        }
        // A thin picture stays a line; nothing is nothing; the limits do no harm.
        assert_eq!(Fit::Contain.place(1000, 1, b), Rect::new(10, 44, 100, 1));
        assert_eq!(Fit::Contain.place(0, 4, b), Rect::new(10, 20, 0, 0));
        assert_eq!(
            Fit::Cover.place(4, 4, Rect::new(1, 2, 0, 9)),
            Rect::new(1, 2, 0, 0)
        );
        let far = Fit::Cover.place(u32::MAX, 1, Rect::new(i32::MIN, i32::MAX, 1, u32::MAX));
        assert_eq!((far.x, far.w, far.h), (i32::MIN, u32::MAX, u32::MAX));
        let _ = Fit::Own.place(
            u32::MAX,
            u32::MAX,
            Rect::new(i32::MAX, i32::MIN, u32::MAX, 1),
        );
    }

    #[test]
    fn a_picture_can_sit_at_a_side_or_a_corner_of_its_box() {
        use crate::Rect;
        let b = Rect::new(10, 20, 100, 50);
        let (s, m, e) = (Along::Start, Along::Middle, Along::End);
        // Room left over: the picture is at the start, in the middle or at the end of each side.
        assert_eq!(
            Fit::Own.place_at(40, 10, b, Anchor::new(s, s)),
            Rect::new(10, 20, 40, 10)
        );
        assert_eq!(
            Fit::Own.place_at(40, 10, b, Anchor::new(e, e)),
            Rect::new(70, 60, 40, 10)
        );
        assert_eq!(
            Fit::Own.place_at(40, 10, b, Anchor::new(e, m)),
            Rect::new(70, 40, 40, 10)
        );
        assert_eq!(
            Fit::Contain.place_at(40, 10, b, Anchor::BOTTOM_RIGHT),
            Rect::new(10, 45, 100, 25)
        );
        // Reaching outside: the part that is cut is at the other side.
        assert_eq!(
            Fit::Cover.place_at(40, 10, b, Anchor::TOP_LEFT),
            Rect::new(10, 20, 200, 50)
        );
        assert_eq!(
            Fit::Cover.place_at(40, 10, b, Anchor::BOTTOM_RIGHT),
            Rect::new(-90, 20, 200, 50)
        );
        assert_eq!(
            Fit::Own.place_at(200, 60, b, Anchor::BOTTOM_RIGHT),
            Rect::new(-90, 10, 200, 60)
        );
        // Fill has no room; the middle is what `place` says.
        assert_eq!(Fit::Fill.place_at(3, 7, b, Anchor::BOTTOM_RIGHT), b);
        assert_eq!(Anchor::default(), Anchor::CENTER);
        assert_eq!(
            Fit::Contain.place(40, 10, b),
            Fit::Contain.place_at(40, 10, b, Anchor::CENTER)
        );
        // The limits do no harm.
        let _ = Fit::Own.place_at(
            u32::MAX,
            1,
            Rect::new(i32::MIN, i32::MAX, 1, 1),
            Anchor::BOTTOM_RIGHT,
        );
    }

    #[test]
    fn a_scaled_side_shows_every_pixel_once_and_both_rules_agree() {
        for (src, dst) in [
            (1, 1),
            (2, 6),
            (3, 3),
            (4, 2),
            (5, 7),
            (7, 5),
            (1, 9),
            (9, 1),
            (3, 0),
            (640, 37),
        ] {
            let mut next = 0;
            for s in 0..src {
                let (a, b) = shown_at(s, src, dst);
                assert_eq!(
                    a, next,
                    "{src} as {dst}: {s} begins where the last one ends"
                );
                assert!(b >= a && b <= dst);
                for d in a..b {
                    assert_eq!(source_of(d, src, dst), s, "{src} as {dst}: pixel {d}");
                }
                next = b;
            }
            assert_eq!(next, dst, "{src} as {dst}: the side is covered");
        }
        // At its own size every pixel is itself, and twice as big each is two.
        assert_eq!((source_of(4, 9, 9), shown_at(4, 9, 9)), (4, (4, 5)));
        assert_eq!(shown_at(1, 2, 4), (2, 4));
        // Smaller: the one under the middle is shown, the others are not.
        assert_eq!((shown_at(0, 4, 2), shown_at(1, 4, 2)), ((0, 0), (0, 1)));
        // Nothing to show, and sizes at the limit, do no harm.
        assert_eq!(source_of(5, 0, 9), 0);
        assert_eq!(shown_at(3, 2, 9), (9, 9));
        assert_eq!(
            shown_at(u32::MAX - 1, u32::MAX, u32::MAX),
            (u32::MAX - 1, u32::MAX)
        );
        assert_eq!(source_of(u32::MAX, 3, u32::MAX), 2);
        assert_eq!(shown_at(0, 1, u32::MAX), (0, u32::MAX));
    }

    #[test]
    fn length_must_match() {
        assert!(Image::new(2, 2, &[0; 16]).is_some());
        assert!(Image::new(2, 2, &[0; 15]).is_none());
        assert!(Image::new(0, 0, &[]).is_some());
        assert!(
            Image::new(u32::MAX, u32::MAX, &[]).is_none(),
            "no overflow on huge sizes"
        );
    }

    #[test]
    fn pixels_are_read_row_by_row() {
        let data = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let img = Image::new(2, 2, &data).unwrap();
        assert_eq!(img.pixel(0, 0), Some([1, 2, 3, 4]));
        assert_eq!(img.pixel(1, 0), Some([5, 6, 7, 8]));
        assert_eq!(img.pixel(0, 1), Some([9, 10, 11, 12]));
        assert_eq!(img.pixel(2, 0), None);
        assert_eq!(img.pixel(0, 2), None);
    }

    #[test]
    fn a_smoothed_pixel_is_the_weighted_mean_of_its_neighbours() {
        // Black, white; four wide: 0, 64, 191, 255 (the ends go on).
        let rgba = [0, 0, 0, 255, 255, 255, 255, 255];
        let img = Image::new(2, 1, &rgba).unwrap().smooth(true);
        assert!(img.is_smooth() && !Image::new(2, 1, &rgba).unwrap().is_smooth());
        let row: [u8; 4] = core::array::from_fn(|x| img.smoothed(x as u32, 0, 4, 1)[0]);
        assert_eq!(row, [0, 64, 191, 255]);
        // At its own size a pixel is itself.
        assert_eq!(img.smoothed(1, 0, 2, 1), [255, 255, 255, 255]);
        assert_eq!(img.smoothed(0, 0, 2, 1), [0, 0, 0, 255]);
        // Down the other way.
        let tall = Image::new(1, 2, &rgba).unwrap();
        assert_eq!(tall.smoothed(0, 1, 1, 4)[0], 64);
        assert_eq!(tall.smoothed(0, 2, 1, 4)[0], 191);
        // A clear pixel does not tint its neighbour: the colour is the opaque one, the alpha is the mean.
        let clear = [255, 0, 0, 255, 0, 255, 0, 0];
        let img = Image::new(2, 1, &clear).unwrap();
        let mid = img.smoothed(1, 0, 4, 1);
        assert_eq!(&mid[..3], &[255, 0, 0], "{mid:?}");
        assert!((190..=192).contains(&mid[3]), "{mid:?}");
        assert_eq!(img.smoothed(2, 0, 4, 1)[3], 64, "rounded, not cut");
        assert_eq!(img.smoothed(0, 0, 4, 1)[3], 255);
        // The far edge goes on: still opaque.
        let ramp = Image::new(2, 1, &rgba).unwrap();
        assert_eq!(ramp.smoothed(3, 0, 4, 1)[3], 255);
        // A picture with nothing in it is nothing, and does not divide by zero.
        let none = [9, 9, 9, 0, 9, 9, 9, 0];
        assert_eq!(
            Image::new(2, 1, &none).unwrap().smoothed(1, 0, 4, 1),
            [0; 4]
        );
        // Nothing to draw, nothing to answer.
        assert_eq!(img.smoothed(0, 0, 0, 1), [0; 4]);
        let empty = Image::new(0, 0, &[]).unwrap();
        assert_eq!(empty.smoothed(0, 0, 4, 4), [0; 4]);
    }
}
