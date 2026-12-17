//! A picture in memory that keeps which tiles of it were written: what the CPU engine drew for the GPU goes on as a
//! sprite for each run of them, so text spread over a page costs its tiles, not the page.
//!
//! It keeps each pixel finer too. A pixel the CPU engine mixes an opaque colour into once, over nothing, is that colour
//! and the coverage, before they are multiplied and rounded to 8 bits; put on with them, the GPU rounds once, where
//! the CPU engine drawing on the picture itself rounds, and the two pictures are the same. A pixel written more than
//! once keeps only its 8 bits.

use alloc::vec::Vec;
use core::convert::Infallible;

use embedded_graphics::{
    geometry::{OriginDimensions, Size},
    prelude::DrawTarget,
    primitives::Rectangle,
};

use crate::{Blend, Frame32, PixelSource, Rgba8};

/// The box of what was written, in pixels: `x0..x1` by `y0..y1`, empty when `x0 >= x1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Dirty {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Dirty {
    pub const NONE: Self = Self {
        x0: i32::MAX,
        y0: i32::MAX,
        x1: i32::MIN,
        y1: i32::MIN,
    };

    pub fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    fn add(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.x0 = self.x0.min(x0);
        self.y0 = self.y0.min(y0);
        self.x1 = self.x1.max(x1);
        self.y1 = self.y1.max(y1);
    }

    /// Within `w` by `h`.
    pub fn within(self, w: i32, h: i32) -> Self {
        Self {
            x0: self.x0.max(0),
            y0: self.y0.max(0),
            x1: self.x1.min(w),
            y1: self.y1.min(h),
        }
    }
}

/// An RGBA8 picture and the box written to it since [`take_runs`](Self::take_runs).
#[derive(Debug)]
pub(super) struct Tracked {
    pub frame: Frame32<Vec<u32>>,
    pub dirty: Dirty,
    /// Each pixel mixed once over nothing with an opaque colour: that colour (straight `0xAARRGGBB`) with the
    /// coverage for alpha. Naught when the pixel is its 8 bits (`frame`).
    fine: Vec<u32>,
    /// Which tiles (`TILE` pixels square, row by row) were written.
    tiles: Vec<bool>,
    /// How many tiles across.
    across: usize,
}

/// The side of a tile, in pixels.
const TILE: i32 = 32;

impl Tracked {
    pub fn new(w: u16, h: u16) -> Option<Self> {
        let n = usize::from(w) * usize::from(h);
        Some(Self {
            frame: Frame32::new(w, h, alloc::vec![0u32; n])?,
            dirty: Dirty::NONE,
            fine: alloc::vec![0; n],
            tiles: alloc::vec![false; tiles(w) * tiles(h)],
            across: tiles(w),
        })
    }

    /// Marks the tiles under `x0..x1` by `y0..y1` written.
    fn mark(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let d = Dirty { x0, y0, x1, y1 }.within(
            i32::from(self.frame.width()),
            i32::from(self.frame.height()),
        );
        if d.is_empty() {
            return;
        }
        for ty in (d.y0 / TILE) as usize..=((d.y1 - 1) / TILE) as usize {
            let row = ty * self.across;
            self.tiles[row + (d.x0 / TILE) as usize..=row + ((d.x1 - 1) / TILE) as usize]
                .fill(true);
        }
    }

    /// The runs of written tiles, a box each (within the picture), into `out`; they start again unwritten.
    pub fn take_runs(&mut self, out: &mut Vec<Dirty>) {
        out.clear();
        let (w, h) = (
            i32::from(self.frame.width()),
            i32::from(self.frame.height()),
        );
        // Only the tiles under the box written are looked at: nothing written, nothing to do.
        let d = core::mem::replace(&mut self.dirty, Dirty::NONE).within(w, h);
        if d.is_empty() {
            return;
        }
        let (ty0, ty1) = ((d.y0 / TILE) as usize, ((d.y1 - 1) / TILE) as usize);
        let (tx0, tx1) = ((d.x0 / TILE) as usize, ((d.x1 - 1) / TILE) as usize);
        for ty in ty0..=ty1 {
            let row = &mut self.tiles[ty * self.across..][..=tx1];
            let mut tx = tx0;
            while tx < row.len() {
                if !row[tx] {
                    tx += 1;
                    continue;
                }
                let from = tx;
                while tx < row.len() && row[tx] {
                    row[tx] = false;
                    tx += 1;
                }
                let (y0, x0) = (ty as i32 * TILE, from as i32 * TILE);
                out.push(
                    Dirty {
                        x0,
                        y0,
                        x1: tx as i32 * TILE,
                        y1: y0 + TILE,
                    }
                    .within(w, h),
                );
            }
        }
    }

    /// The box `d` (inside the picture) written into `out` as each pixel's colour straight with its alpha
    /// (`0xAARRGGBB`), a row every `stride` words: put on as `colour × alpha`, rounded once. `false`, and nothing
    /// written, when a pixel of it is translucent and written more than once: it is only its premultiplied 8 bits,
    /// which [`fine_wide`](Self::fine_wide) sends.
    pub fn fine_narrow(&self, d: Dirty, out: &mut [u32], stride: usize) -> bool {
        let w = usize::from(self.frame.width());
        let pixels = self.frame.pixels();
        let n = (d.x1 - d.x0) as usize;
        // A pixel that is its 8 bits is straight already when it is clear or opaque.
        let straight = (d.y0..d.y1).all(|y| {
            let at = y as usize * w + d.x0 as usize;
            self.fine[at..at + n]
                .iter()
                .zip(&pixels[at..at + n])
                .fold(true, |ok, (f, v)| {
                    ok & (*f != 0 || v.wrapping_add(1 << 24) >> 24 <= 1)
                })
        });
        if !straight {
            return false;
        }
        for (k, y) in (d.y0..d.y1).enumerate() {
            let at = y as usize * w + d.x0 as usize;
            let row = &mut out[k * stride..k * stride + n];
            row.copy_from_slice(&pixels[at..at + n]);
            for (o, f) in row.iter_mut().zip(&self.fine[at..at + n]) {
                if *f != 0 {
                    *o = *f;
                }
            }
        }
        true
    }

    /// The box `d` (inside the picture) appended to `out` premultiplied in 1/65025ths (red, green, blue, alpha, 16
    /// bits each, two to a word, the first low), every row padded to `stride` words.
    pub fn fine_wide(&self, d: Dirty, out: &mut Vec<u32>, stride: usize) {
        let w = usize::from(self.frame.width());
        let pixels = self.frame.pixels();
        let n = (d.x1 - d.x0) as usize;
        for y in d.y0..d.y1 {
            let at = y as usize * w + d.x0 as usize;
            let from = out.len();
            for (f, v) in self.fine[at..at + n].iter().zip(&pixels[at..at + n]) {
                let ([r, g, b, a], k) = if *f != 0 {
                    ([(f >> 16) & 255, (f >> 8) & 255, f & 255, 255], f >> 24)
                } else {
                    ([(v >> 16) & 255, (v >> 8) & 255, v & 255, v >> 24], 255)
                };
                out.extend([(r * k) | ((g * k) << 16), (b * k) | ((a * k) << 16)]);
            }
            out.resize(from + stride, 0);
        }
    }

    /// Notes that `color` (premultiplied `0xAARRGGBB`) is mixed in at `alpha` from `(x, y)` on, before it is.
    fn mixing(&mut self, x: i32, y: i32, alpha: impl Iterator<Item = (u8, u32)>) {
        let (w, h) = (
            i32::from(self.frame.width()),
            i32::from(self.frame.height()),
        );
        if !(0..h).contains(&y) {
            return;
        }
        let row = (y * w) as usize;
        let skip = (-x).max(0) as usize;
        let from = x.max(0);
        let n = (w - from).max(0) as usize;
        let pixels = &self.frame.pixels()[row + from as usize..row + from as usize + n];
        let fine = &mut self.fine[row + from as usize..row + from as usize + n];
        for (((a, color), f), p) in alpha.skip(skip).zip(fine).zip(pixels) {
            if a == 0 {
                continue;
            }
            *f = if *p == 0 && *f == 0 && color >> 24 == 255 {
                (u32::from(a) << 24) | (color & 0x00ff_ffff)
            } else {
                0
            };
        }
    }

    /// Forgets the fine values of `x0..x1` by `y0..y1`: what is written there is its 8 bits.
    fn coarse(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let (w, h) = (
            i32::from(self.frame.width()),
            i32::from(self.frame.height()),
        );
        let (x0, x1) = (x0.clamp(0, w), x1.clamp(0, w));
        for y in y0.max(0)..y1.min(h) {
            let at = (y * w) as usize;
            self.fine[at + x0 as usize..at + x1 as usize].fill(0);
        }
    }

    /// Makes the box `d` transparent again, without counting it as written.
    pub fn wipe(&mut self, d: Dirty) {
        let area = Rectangle::new(
            embedded_graphics::prelude::Point::new(d.x0, d.y0),
            Size::new((d.x1 - d.x0).max(0) as u32, (d.y1 - d.y0).max(0) as u32),
        );
        let _ = self.frame.fill_solid(&area, Rgba8(0));
        self.coarse(d.x0, d.y0, d.x1, d.y1);
    }

    fn row(&mut self, x: i32, y: i32, n: usize) {
        let (x1, y1) = (x.saturating_add(n as i32), y.saturating_add(1));
        self.dirty.add(x, y, x1, y1);
        self.mark(x, y, x1, y1);
    }
}

/// How many tiles cover `n` pixels.
fn tiles(n: u16) -> usize {
    usize::from(n).div_ceil(TILE as usize)
}

impl OriginDimensions for Tracked {
    fn size(&self) -> Size {
        self.frame.size()
    }
}

impl DrawTarget for Tracked {
    type Color = Rgba8;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = embedded_graphics::Pixel<Rgba8>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Infallible> {
        let mut d = self.dirty;
        let (frame, fine) = (&mut self.frame, &mut self.fine);
        let (w, h) = (i32::from(frame.width()), i32::from(frame.height()));
        let (tiles, across) = (&mut self.tiles, self.across);
        let res = frame.draw_iter(pixels.into_iter().inspect(|p| {
            let (x, y) = (p.0.x, p.0.y);
            d.add(x, y, x.saturating_add(1), y.saturating_add(1));
            if (0..w).contains(&x) && (0..h).contains(&y) {
                tiles[(y / TILE) as usize * across + (x / TILE) as usize] = true;
                fine[(y * w + x) as usize] = 0;
            }
        }));
        self.dirty = d;
        res
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Rgba8) -> Result<(), Infallible> {
        if let Some(br) = area.bottom_right() {
            let (x0, y0) = (area.top_left.x, area.top_left.y);
            let (x1, y1) = (br.x.saturating_add(1), br.y.saturating_add(1));
            self.dirty.add(x0, y0, x1, y1);
            self.mark(x0, y0, x1, y1);
            self.coarse(x0, y0, x1, y1);
        }
        self.frame.fill_solid(area, color)
    }
}

impl PixelSource<Rgba8> for Tracked {
    fn pixel_at(&self, x: i32, y: i32) -> Option<Rgba8> {
        self.frame.pixel_at(x, y)
    }
}

impl Blend<Rgba8> for Tracked {
    fn can_blend(&self) -> bool {
        true
    }

    fn can_replace_colors(&self) -> bool {
        true
    }

    fn blend_row(&mut self, x: i32, y: i32, alpha: &[u8], color: Rgba8) -> bool {
        self.row(x, y, alpha.len());
        self.mixing(x, y, alpha.iter().map(|a| (*a, color.0)));
        self.frame.blend_row(x, y, alpha, color)
    }

    fn blend_colors(&mut self, x: i32, y: i32, alpha: &[u8], colors: &[u32]) -> bool {
        self.row(x, y, alpha.len().min(colors.len()));
        self.mixing(x, y, alpha.iter().copied().zip(colors.iter().copied()));
        self.frame.blend_colors(x, y, alpha, colors)
    }

    fn put_colors(&mut self, x: i32, y: i32, colors: &[u32]) -> bool {
        self.row(x, y, colors.len());
        self.coarse(
            x,
            y,
            x.saturating_add(colors.len() as i32),
            y.saturating_add(1),
        );
        self.frame.put_colors(x, y, colors)
    }

    fn blend_span(&mut self, x: i32, y: i32, len: u32, alpha: u8, color: Rgba8) -> bool {
        self.row(x, y, len as usize);
        self.mixing(x, y, (0..len).map(|_| (alpha, color.0)));
        self.frame.blend_span(x, y, len, alpha, color)
    }

    fn read_row(&self, x: i32, y: i32, out: &mut [u32]) -> bool {
        self.frame.read_row(x, y, out)
    }

    fn shift_rows(&mut self, x: i32, y: i32, w: u32, h: u32, dy: i32) -> bool {
        let (x1, y1) = (x.saturating_add(w as i32), y.saturating_add(h as i32));
        self.dirty.add(x, y, x1, y1);
        self.mark(x, y, x1, y1);
        self.coarse(x, y, x1, y1);
        self.frame.shift_rows(x, y, w, h, dy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine clips its rows to the picture before it blends them, but a row above or below it, blended
    /// straight, must change nothing and not fail (its fine values are not looked up).
    #[test]
    fn rows_outside_the_picture_blend_nothing() {
        let mut t = Tracked::new(4, 4).unwrap();
        let red = Rgba8(0xffff_0000);
        for y in [-1, 4, i32::MIN, i32::MAX] {
            t.blend_row(0, y, &[255; 4], red);
            t.blend_span(-2, y, 8, 128, red);
            t.blend_colors(1, y, &[200, 200], &[0xff00_ff00, 0xff00_00ff]);
        }
        assert!(t.frame.pixels().iter().all(|&p| p == 0));
        // Inside, the same calls write and keep the fine value of an opaque colour mixed once.
        t.blend_row(0, 1, &[255, 128, 0, 0], red);
        assert_eq!(t.frame.pixels()[4], 0xffff_0000);
        assert_eq!(t.fine[5], (128 << 24) | 0x00ff_0000);
    }
}
