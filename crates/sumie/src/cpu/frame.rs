//! A framebuffer over any storage: RGB565 (`Frame`, over `Vec<u16>`, `[u16; N]`, `&mut [u16]`) or premultiplied RGBA8
//! (`Frame32`, over `u32`s).

use core::convert::Infallible;
use core::marker::PhantomData;
use embedded_graphics::{
    geometry::{OriginDimensions, Size},
    pixelcolor::Rgb565,
    prelude::{DrawTarget, Point},
    primitives::Rectangle,
};

use super::pixel::{Pixel, Rgba8};

/// Reads a pixel back; lets a target be used with [`fusuma_render::Probe`] in tests and screenshots.
pub trait PixelSource<P = Rgb565> {
    /// The pixel at `(x, y)`, `None` outside.
    fn pixel_at(&self, x: i32, y: i32) -> Option<P>;
}

/// Mixes a colour into pixels already drawn, for anti-aliased text. A target that cannot read its pixels keeps the
/// default, and the renderer then draws the pixels that are at least half covered, solid.
pub trait Blend<P: Pixel = Rgb565> {
    /// Whether [`blend_row`](Self::blend_row) mixes (so the renderer can promise alpha and anti-aliasing).
    fn can_blend(&self) -> bool {
        false
    }

    /// Mixes `color` into row `y` from column `x`, one pixel for each entry of `alpha` (0 keeps the pixel, 255 is
    /// `color`); pixels outside the target are skipped. False when the target cannot blend.
    fn blend_row(&mut self, x: i32, y: i32, alpha: &[u8], color: P) -> bool {
        let _ = (x, y, alpha, color);
        false
    }

    /// Like [`blend_row`](Self::blend_row), with a colour for each pixel (stored values) beside its alpha: what an
    /// image with transparency needs. False when the target cannot blend.
    fn blend_colors(&mut self, x: i32, y: i32, alpha: &[u8], colors: &[P::Stored]) -> bool {
        let _ = (x, y, alpha, colors);
        false
    }

    /// Whether `put_colors` replaces stored pixels exactly, including their alpha, and succeeds for every row inside
    /// the target. The default source-over implementation does not make that promise.
    fn can_replace_colors(&self) -> bool {
        false
    }

    /// Puts `colors` (stored values) on row `y` from column `x` as they are. The default uses source-over blending at
    /// full coverage, which is equivalent only for opaque colors; targets that copy must advertise `can_replace_colors`.
    fn put_colors(&mut self, x: i32, y: i32, colors: &[P::Stored]) -> bool {
        let full = [255u8; 64];
        let mut at = x;
        for part in colors.chunks(64) {
            if !self.blend_colors(at, y, &full[..part.len()], part) {
                return false;
            }
            at = at.saturating_add(part.len() as i32);
        }
        true
    }

    /// Mixes `color` at one `alpha` into `len` pixels of row `y` from column `x`: what the inside of a translucent shape is.
    /// The default goes through [`blend_row`](Self::blend_row); a target overrides it to skip the row of alphas.
    fn blend_span(&mut self, x: i32, y: i32, len: u32, alpha: u8, color: P) -> bool {
        let buf = [alpha; 64];
        let (mut at, mut left) = (x, len);
        while left > 0 {
            let n = left.min(64);
            if !self.blend_row(at, y, &buf[..n as usize], color) {
                return false;
            }
            at = at.saturating_add(n as i32);
            left -= n;
        }
        true
    }

    /// Copies the pixels of row `y` from column `x` into `out` (stored values), all of which must lie inside the target:
    /// what a layer keeps of the picture under it. False when the target cannot read its pixels (the default).
    fn read_row(&self, x: i32, y: i32, out: &mut [P::Stored]) -> bool {
        let _ = (x, y, out);
        false
    }

    /// Moves the pixels inside the rectangle `x, y, w, h` (which lies inside the target) down by `dy` rows (up when
    /// negative), the way a scroll does; the rows that come into view are left as they were. False when the target
    /// cannot (the default), changing nothing.
    fn shift_rows(&mut self, x: i32, y: i32, w: u32, h: u32, dy: i32) -> bool {
        let _ = (x, y, w, h, dy);
        false
    }
}

/// `t / 255` to the nearest, for `t` up to 255 x 255 with the 128 that rounds already added: a shift where a division was.
#[inline(always)]
const fn div255(t: u32) -> u32 {
    (t + (t >> 8)) >> 8
}

/// `color` over `dst` (both RGB565) with coverage `a` out of 255, rounded. No branch and no division, so a row of them is
/// worked several pixels at a time where the processor can (NEON, SSE, wasm SIMD) and is still cheap where it cannot.
#[must_use]
#[inline(always)]
pub const fn mix565(dst: u16, color: u16, a: u8) -> u16 {
    let (d, c) = (dst as u32, color as u32);
    let (a, b) = (a as u32, 255 - a as u32);
    let r = div255((c >> 11) * a + (d >> 11) * b + 128);
    let g = div255(((c >> 5) & 0x3f) * a + ((d >> 5) & 0x3f) * b + 128);
    let bl = div255((c & 0x1f) * a + (d & 0x1f) * b + 128);
    ((r << 11) | (g << 5) | bl) as u16
}

/// The part of a run of `len` pixels from column `x` that is inside a row `w` wide: how many to skip, and the columns.
fn visible(x: i32, len: usize, w: usize) -> Option<(usize, core::ops::Range<usize>)> {
    let (x, w) = (i64::from(x), w as i64);
    let (from, to) = (x.max(0), (x + len as i64).min(w));
    (from < to).then(|| ((from - x) as usize, from as usize..to as usize))
}

impl<P: Pixel, S: AsRef<[P::Stored]> + AsMut<[P::Stored]>> Buffer<S, P> {
    /// Row `y`, if it is inside.
    fn row_mut(&mut self, y: i32) -> Option<&mut [P::Stored]> {
        let w = usize::from(self.width);
        let y = usize::try_from(y)
            .ok()
            .filter(|&y| y < usize::from(self.height))?;
        self.pixels.as_mut().get_mut(y * w..(y + 1) * w)
    }
}

impl<P: Pixel, S: AsRef<[P::Stored]> + AsMut<[P::Stored]>> Blend<P> for Buffer<S, P> {
    fn can_blend(&self) -> bool {
        true
    }

    fn can_replace_colors(&self) -> bool {
        true
    }

    fn blend_row(&mut self, x: i32, y: i32, alpha: &[u8], color: P) -> bool {
        let w = usize::from(self.width);
        let (Some(row), Some((skip, cols))) = (self.row_mut(y), visible(x, alpha.len(), w)) else {
            return true;
        };
        let color = color.into_raw();
        for (p, &a) in row[cols].iter_mut().zip(&alpha[skip..]) {
            *p = P::mix(*p, color, a);
        }
        true
    }

    fn blend_span(&mut self, x: i32, y: i32, len: u32, alpha: u8, color: P) -> bool {
        let w = usize::from(self.width);
        let (Some(row), Some((_, cols))) = (self.row_mut(y), visible(x, len as usize, w)) else {
            return true;
        };
        let color = color.into_raw();
        for p in &mut row[cols] {
            *p = P::mix(*p, color, alpha);
        }
        true
    }

    fn read_row(&self, x: i32, y: i32, out: &mut [P::Stored]) -> bool {
        let (w, h) = (usize::from(self.width), usize::from(self.height));
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return false;
        };
        if y >= h || x + out.len() > w {
            return false;
        }
        out.copy_from_slice(&self.pixels.as_ref()[y * w + x..y * w + x + out.len()]);
        true
    }

    fn blend_colors(&mut self, x: i32, y: i32, alpha: &[u8], colors: &[P::Stored]) -> bool {
        let w = usize::from(self.width);
        let n = alpha.len().min(colors.len());
        let (Some(row), Some((skip, cols))) = (self.row_mut(y), visible(x, n, w)) else {
            return true;
        };
        for ((p, &a), &c) in row[cols]
            .iter_mut()
            .zip(&alpha[skip..])
            .zip(&colors[skip..])
        {
            *p = P::mix(*p, c, a);
        }
        true
    }

    fn put_colors(&mut self, x: i32, y: i32, colors: &[P::Stored]) -> bool {
        let w = usize::from(self.width);
        let (Some(row), Some((skip, cols))) = (self.row_mut(y), visible(x, colors.len(), w)) else {
            return true;
        };
        let n = cols.len();
        row[cols].copy_from_slice(&colors[skip..skip + n]);
        true
    }

    fn shift_rows(&mut self, x: i32, y: i32, w: u32, h: u32, dy: i32) -> bool {
        let (fw, fh) = (usize::from(self.width), usize::from(self.height));
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return false;
        };
        let (w, h) = (w as usize, h as usize);
        if x + w > fw || y + h > fh {
            return false;
        }
        let by = dy.unsigned_abs() as usize;
        if by == 0 || by >= h {
            return true;
        }
        let px = self.pixels.as_mut();
        // The rows that stay in view, from the far end first so none is overwritten before it is copied.
        for i in 0..h - by {
            let (from, to) = if dy > 0 {
                let r = h - by - 1 - i;
                (y + r, y + r + by)
            } else {
                (y + by + i, y + i)
            };
            px.copy_within(from * fw + x..from * fw + x + w, to * fw + x);
        }
        true
    }
}

/// A framebuffer of `width` x `height` pixels of format `P`, over any storage of its stored values.
#[derive(Clone, Debug)]
pub struct Buffer<S, P> {
    width: u16,
    height: u16,
    pixels: S,
    format: PhantomData<P>,
}

/// A borrowed CPU framebuffer: its dimensions and its tightly packed stored pixels.
///
/// This is a view of the existing storage, not a copy or a GPU readback. For RGB565,
/// pixels are `u16`; for [`Rgba8`] they are premultiplied `0xAARRGGBB` `u32` values,
/// not straight RGBA bytes. Rows have exactly `width` pixels.
#[derive(Debug)]
pub struct FrameView<'a, P: Pixel> {
    pixels: &'a [P::Stored],
    width: u16,
    height: u16,
}

impl<'a, P: Pixel> FrameView<'a, P> {
    pub(super) fn new<S: AsRef<[P::Stored]>>(frame: &'a Buffer<S, P>) -> Self {
        Self {
            pixels: frame.pixels(),
            width: frame.width(),
            height: frame.height(),
        }
    }

    /// The stored pixels, tightly packed in row-major order.
    #[must_use]
    pub const fn pixels(&self) -> &'a [P::Stored] {
        self.pixels
    }

    /// Width in pixels (also the row stride in stored values).
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }
}

/// An RGB565 framebuffer of `width` x `height` pixels (a `u16` each).
pub type Frame<S> = Buffer<S, Rgb565>;

/// A framebuffer of premultiplied RGBA8 pixels (a `u32` each, `0xAARRGGBB`), as a window shows it.
pub type Frame32<S> = Buffer<S, Rgba8>;

impl<P: Pixel, S: AsRef<[P::Stored]>> Buffer<S, P> {
    /// Wraps `pixels`, which must hold exactly `width * height` values; `None` otherwise.
    #[must_use]
    pub fn new(width: u16, height: u16, pixels: S) -> Option<Self> {
        (pixels.as_ref().len() == usize::from(width) * usize::from(height)).then_some(Self {
            width,
            height,
            pixels,
            format: PhantomData,
        })
    }

    /// The pixels given back (to use again).
    #[must_use]
    pub fn into_pixels(self) -> S {
        self.pixels
    }

    /// All pixels, row by row.
    #[must_use]
    pub fn pixels(&self) -> &[P::Stored] {
        self.pixels.as_ref()
    }

    /// Width in pixels.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }
}

impl<P: Pixel, S: AsRef<[P::Stored]> + AsMut<[P::Stored]>> Buffer<S, P> {
    pub(super) fn pixels_mut(&mut self) -> &mut [P::Stored] {
        self.pixels.as_mut()
    }
}

impl<P: Pixel, S: AsRef<[P::Stored]>> PixelSource<P> for Buffer<S, P> {
    fn pixel_at(&self, x: i32, y: i32) -> Option<P> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        if x >= usize::from(self.width) || y >= usize::from(self.height) {
            return None;
        }
        let v = *self.pixels.as_ref().get(y * usize::from(self.width) + x)?;
        Some(P::from_raw(v))
    }
}

impl<P: Pixel, S: AsRef<[P::Stored]>> OriginDimensions for Buffer<S, P> {
    fn size(&self) -> Size {
        Size::new(u32::from(self.width), u32::from(self.height))
    }
}

impl<P: Pixel, S: AsRef<[P::Stored]> + AsMut<[P::Stored]>> DrawTarget for Buffer<S, P> {
    type Color = P;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = embedded_graphics::Pixel<P>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Infallible> {
        let (w, h) = (i32::from(self.width), i32::from(self.height));
        let buf = self.pixels.as_mut();
        for embedded_graphics::Pixel(p, c) in pixels {
            if p.x >= 0 && p.y >= 0 && p.x < w && p.y < h {
                buf[(p.y * w + p.x) as usize] = c.into_raw();
            }
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: P) -> Result<(), Infallible> {
        let area = area.intersection(&Rectangle::new(Point::zero(), self.size()));
        let Some(br) = area.bottom_right() else {
            return Ok(());
        };
        let w = usize::from(self.width);
        let (x0, x1) = (area.top_left.x as usize, br.x as usize + 1);
        let value = color.into_raw();
        let buf = self.pixels.as_mut();
        for y in area.top_left.y as usize..=br.y as usize {
            buf[y * w + x0..y * w + x1].fill(value);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use embedded_graphics::Pixel;
    use std::vec;
    use std::vec::Vec;

    /// A target that mixes and has no copy of its own: the trait's `put_colors`.
    struct Mixing(Frame<Vec<u16>>);

    impl Blend for Mixing {
        fn blend_colors(&mut self, x: i32, y: i32, alpha: &[u8], colors: &[u16]) -> bool {
            self.0.blend_colors(x, y, alpha, colors)
        }
    }

    #[test]
    fn colours_put_as_they_are_equal_colours_mixed_in_at_full_strength() {
        let colors: Vec<u16> = (0..150u16).map(|i| i.wrapping_mul(977) ^ 0x5a5a).collect();
        // Inside, over each edge, past each edge, on no row, and longer than the row and than one chunk of the default.
        for (x, y, n) in [
            (2, 1, 5),
            (-3, 0, 7),
            (6, 2, 9),
            (-200, 1, 150),
            (9, 1, 4),
            (0, 7, 3),
            (0, -1, 3),
            (-70, 2, 150),
            (0, 0, 0),
        ] {
            let mut copied = Frame::new(9, 3, vec![0x1234u16; 27]).unwrap();
            let mut mixed = Mixing(Frame::new(9, 3, vec![0x1234u16; 27]).unwrap());
            assert!(copied.put_colors(x, y, &colors[..n]));
            assert!(mixed.put_colors(x, y, &colors[..n]));
            assert_eq!(copied.pixels(), mixed.0.pixels(), "at ({x}, {y}), {n} long");
        }
        let mut f = Frame::new(9, 3, vec![0u16; 27]).unwrap();
        f.put_colors(-70, 2, &colors);
        assert_eq!(
            f.pixels()[18..],
            colors[70..79],
            "each column gets its own colour"
        );
        assert!(f.pixels()[..18].iter().all(|p| *p == 0));
    }

    #[test]
    fn size_must_match_and_pixels_read_back() {
        assert!(Frame::new(2, 2, vec![0u16; 3]).is_none());
        let mut f = Frame::new(3, 2, [0u16; 6]).unwrap();
        f.fill_solid(
            &Rectangle::new(Point::new(1, 0), Size::new(5, 5)),
            Rgb565::new(31, 0, 0),
        )
        .unwrap();
        assert_eq!(f.pixel_at(0, 0), Some(Rgb565::new(0, 0, 0)));
        assert_eq!(f.pixel_at(2, 1), Some(Rgb565::new(31, 0, 0)));
        assert_eq!(
            (f.pixel_at(3, 0), f.pixel_at(-1, 0), f.pixel_at(0, 2)),
            (None, None, None)
        );
        f.draw_iter([
            Pixel(Point::new(0, 0), Rgb565::new(0, 63, 0)),
            Pixel(Point::new(9, 9), Rgb565::new(1, 1, 1)),
        ])
        .unwrap();
        assert_eq!(f.pixel_at(0, 0), Some(Rgb565::new(0, 63, 0)));
        assert_eq!((f.width(), f.height(), f.pixels().len()), (3, 2, 6));
    }

    #[test]
    fn blending_mixes_each_channel_and_skips_what_is_outside() {
        let (white, black) = (0xffffu16, 0u16);
        assert_eq!(mix565(black, white, 0), black);
        assert_eq!(mix565(black, white, 255), white);
        let half = mix565(black, white, 128);
        assert_eq!((half >> 11, (half >> 5) & 0x3f, half & 0x1f), (16, 32, 16));
        assert_eq!(
            mix565(0xf800, 0x001f, 255),
            0x001f,
            "red under blue, fully covered"
        );
        let mut f = Frame::new(4, 2, vec![0u16; 8]).unwrap();
        assert!(f.blend_row(
            -1,
            1,
            &[255, 255, 0, 128, 255, 255],
            Rgb565::new(31, 63, 31)
        ));
        assert_eq!(&f.pixels()[4..8], &[white, 0, mix565(0, white, 128), white]);
        assert!(
            f.blend_row(0, 5, &[255], Rgb565::new(31, 0, 0)),
            "a row outside is skipped"
        );
        assert_eq!(&f.pixels()[..4], &[0; 4]);
    }

    #[test]
    fn the_mix_without_a_division_is_the_rounded_mix_for_every_value() {
        // Every pair of 6-bit channel values at every alpha against the plain formula.
        for a in 0..=255u32 {
            for d in 0..64u32 {
                for c in 0..64u32 {
                    let want = (c * a + d * (255 - a) + 127) / 255;
                    let got = u32::from(mix565((d << 5) as u16, (c << 5) as u16, a as u8)) >> 5;
                    assert_eq!(got, want, "{c} over {d} at {a}");
                }
            }
        }
    }

    #[test]
    fn a_span_at_one_alpha_is_a_row_of_that_alpha_and_is_cut_to_the_frame() {
        let color = Rgb565::new(31, 10, 3);
        let fresh = || Frame::new(5, 2, vec![0x39e7u16; 10]).unwrap();
        let (mut a, mut b) = (fresh(), fresh());
        assert!(a.blend_span(-2, 1, 9, 77, color));
        assert!(b.blend_row(-2, 1, &[77; 9], color));
        assert_eq!(a.pixels(), b.pixels());
        assert_eq!(&a.pixels()[..5], &[0x39e7; 5], "the other row is as it was");
        assert_ne!(a.pixels()[5], 0x39e7);
        // Outside altogether, and nothing to draw.
        assert!(a.blend_span(9, 0, 4, 255, color) && a.blend_span(0, 7, 4, 255, color));
        assert!(a.blend_span(0, 0, 0, 255, color) && a.blend_span(i32::MAX, 0, 9, 255, color));
        assert_eq!(&a.pixels()[..5], &[0x39e7; 5]);
    }

    #[test]
    fn a_fill_outside_changes_nothing() {
        let mut f = Frame::new(2, 2, vec![0u16; 4]).unwrap();
        f.fill_solid(
            &Rectangle::new(Point::new(5, 5), Size::new(2, 2)),
            Rgb565::new(31, 63, 31),
        )
        .unwrap();
        assert!(f.pixels().iter().all(|&p| p == 0));
    }

    #[test]
    fn shifting_rows_moves_a_window_both_ways_and_touches_nothing_else() {
        let (w, h) = (6u16, 10u16);
        let fresh = || {
            let px: Vec<u16> = (0..usize::from(w) * usize::from(h))
                .map(|i| i as u16)
                .collect();
            Frame::new(w, h, px).unwrap()
        };
        for dy in [-3, -1, 1, 2, 4] {
            let mut f = fresh();
            let before = f.pixels().to_vec();
            assert!(f.shift_rows(1, 2, 4, 6, dy));
            for y in 0..i32::from(h) {
                for x in 0..i32::from(w) {
                    let at = (y * i32::from(w) + x) as usize;
                    let inside = (1..5).contains(&x) && (2..8).contains(&y);
                    let from = (y - dy) * i32::from(w) + x;
                    let want = if inside && (2..8).contains(&(y - dy)) {
                        before[from as usize]
                    } else {
                        before[at]
                    };
                    assert_eq!(f.pixels()[at], want, "dy {dy} at ({x}, {y})");
                }
            }
        }
        // Not inside the frame, or moving the whole window away or nowhere: refused or a no-op, never a panic.
        let mut f = fresh();
        assert!(!f.shift_rows(4, 0, 4, 2, 1), "past the right edge");
        assert!(!f.shift_rows(-1, 0, 2, 2, 1), "before the left edge");
        assert!(!f.shift_rows(0, 8, 2, 4, 1), "past the bottom");
        let before = f.pixels().to_vec();
        assert!(f.shift_rows(0, 0, 6, 4, 9) && f.shift_rows(0, 0, 6, 4, 0));
        assert_eq!(f.pixels(), &before[..]);
    }
}

// Kani verifies these production operations without changing normal builds.
#[allow(
    unexpected_cfgs,
    reason = "Kani supplies this cfg only to its verifier"
)]
#[cfg(kani)]
mod kani_cpu_frame {
    use super::{mix565, visible};

    #[kani::proof]
    fn sumie_rgb565_mix_exact() {
        let dst: u16 = kani::any();
        let src: u16 = kani::any();
        let alpha: u8 = kani::any();
        let a = u32::from(alpha);
        let d = u32::from(dst);
        let s = u32::from(src);
        let channel = |shift: u32, mask: u32| {
            (((s >> shift) & mask) * a + ((d >> shift) & mask) * (255 - a) + 127) / 255
        };
        let expected = (channel(11, 31) << 11) | (channel(5, 63) << 5) | channel(0, 31);
        assert_eq!(u32::from(mix565(dst, src, alpha)), expected);
    }

    #[kani::proof]
    fn sumie_visible_row_index_bounds() {
        let x: i32 = kani::any();
        let len: usize = kani::any();
        let width: usize = kani::any();
        kani::assume((-128..=128).contains(&x));
        kani::assume(len <= 128 && width <= 128);
        let overlap = visible(x, len, width);
        let from = i64::from(x).max(0);
        let to = (i64::from(x) + len as i64).min(width as i64);
        match overlap {
            Some((skip, cols)) => {
                assert!(from < to);
                assert_eq!(cols.start as i64, from);
                assert_eq!(cols.end as i64, to);
                assert!(cols.end <= width && cols.start < cols.end);
                assert!(skip <= len && cols.len() <= len - skip);
                assert_eq!(i64::from(x) + skip as i64, from);
            }
            None => assert!(from >= to),
        }
    }
}
