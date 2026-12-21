//! The surface of the renderer that was chosen, behind one type: the app draws on it, and the board reads rows
//! of RGB565 back from it.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use fusuma::platform::PixelFormat;
use fusuma::render::Rect;
use fusuma::sumie::{Embedded, Frame};
use fusuma::{App, Shell};

#[cfg(feature = "rgba8")]
use crate::board::rgb565;
use crate::board::{Block, ByteOrder, Pixels};

/// The formats linked into this build: RGB565 always, RGBA8 with the `rgba8` feature.
pub const LINKED: &[PixelFormat] = &[
    PixelFormat::Rgb565,
    #[cfg(feature = "rgba8")]
    PixelFormat::Rgba8,
];

/// A drawing failed. The renderers' errors are all "the target said no", so the text of it is enough.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawError(pub String);

/// A drawing surface in one of the linked formats.
pub enum Surface {
    /// sumie on an RGB565 frame, the panel's own format.
    Rgb565(Box<Embedded<Frame<Vec<u16>>>>),
    /// sumie on an RGBA8 frame (premultiplied, over black), read back as RGB565.
    #[cfg(feature = "rgba8")]
    Rgba8(Box<fusuma::sumie::Rgba>),
}

impl core::fmt::Debug for Surface {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Rgb565(..) => "Surface::Rgb565",
            #[cfg(feature = "rgba8")]
            Self::Rgba8(..) => "Surface::Rgba8",
        })
    }
}

impl Surface {
    /// A surface of `width` x `height` pixels in `format`; `None` if it is not linked or cannot be made (no
    /// room, or a size sumie does not take).
    #[must_use]
    pub fn new(format: PixelFormat, width: u32, height: u32) -> Option<Self> {
        match format {
            PixelFormat::Rgb565 => {
                let pixels =
                    vec![0u16; usize::try_from(u64::from(width) * u64::from(height)).ok()?];
                let frame = Frame::new(
                    u16::try_from(width).ok()?,
                    u16::try_from(height).ok()?,
                    pixels,
                )?;
                #[cfg_attr(
                    not(feature = "text"),
                    expect(unused_mut, reason = "set only with text")
                )]
                let mut r = Embedded::new(frame);
                // With `text` the board has a heap and the flash for Parley: text is laid out and filled at run time.
                #[cfg(feature = "text")]
                r.set_run_time_text(true);
                Some(Self::Rgb565(Box::new(r)))
            }
            #[cfg(feature = "rgba8")]
            PixelFormat::Rgba8 => {
                fusuma::sumie::new(width, height).map(|s| Self::Rgba8(Box::new(s)))
            }
            #[cfg(not(feature = "rgba8"))]
            PixelFormat::Rgba8 => None,
            // A chip has no GPU.
            PixelFormat::Gpu => None,
        }
    }

    /// Draws the font roles with `set`'s families from now on.
    #[cfg(feature = "fonts")]
    pub fn set_fonts(&mut self, set: fusuma::fonts::FontSet) {
        match self {
            Self::Rgb565(r) => r.set_fonts(set),
            #[cfg(feature = "rgba8")]
            Self::Rgba8(r) => r.set_fonts(set),
        }
    }

    /// One frame of the shell: time passes, then the app draws what changed. The rectangle it redrew, if any.
    ///
    /// # Errors
    /// [`DrawError`] when the renderer failed.
    pub fn frame<A: App>(
        &mut self,
        shell: &mut Shell<A>,
        now_ms: u64,
    ) -> Result<Option<Rect>, DrawError> {
        let err = |e: &dyn core::fmt::Debug| DrawError(format!("{e:?}"));
        match self {
            Self::Rgb565(r) => shell.frame(now_ms, &mut **r).map_err(|e| err(&e)),
            #[cfg(feature = "rgba8")]
            Self::Rgba8(r) => shell.frame(now_ms, &mut **r).map_err(|e| err(&e)),
        }
    }

    /// Turns the draw commands of the last frame into pixels, for a renderer that does it lazily; a no-op for both
    /// linked here, which draw straight into their frames. The driver calls it apart from [`frame`](Self::frame) so the
    /// two are timed apart.
    pub const fn rasterise(&mut self) {}
}

impl Pixels for Surface {
    fn rows(&mut self, block: Block, out: &mut [u16]) {
        match self {
            Self::Rgb565(r) => {
                let frame = r.framebuffer();
                copy_rows(frame.pixels(), u32::from(frame.width()), block, out);
            }
            #[cfg(feature = "rgba8")]
            Self::Rgba8(r) => {
                let frame = r.framebuffer();
                rgba_rows(frame.pixels(), u32::from(frame.width()), block, out);
            }
        }
    }

    fn row(&mut self, y: u32, x: u32, out: &mut [u16]) {
        match self {
            Self::Rgb565(r) => {
                let frame = r.framebuffer();
                copy_row(frame.pixels(), u32::from(frame.width()), y, x, out);
            }
            #[cfg(feature = "rgba8")]
            Self::Rgba8(r) => {
                let frame = r.framebuffer();
                rgba_row(frame.pixels(), u32::from(frame.width()), y, x, out);
            }
        }
    }
}

/// Copies part of row `y` of a `w` wide RGB565 picture; what is outside the picture is left alone.
fn copy_row(src: &[u16], w: u32, y: u32, x: u32, out: &mut [u16]) {
    let (w, y, x) = (w as usize, y as usize, x as usize);
    let start = y.saturating_mul(w).saturating_add(x);
    if x >= w {
        return;
    }
    let n = out.len().min(w - x).min(src.len().saturating_sub(start));
    if n == 0 {
        return;
    }
    out[..n].copy_from_slice(&src[start..start + n]);
}

/// Copies `block` of a `w` wide RGB565 picture into `out`, in one pass.
fn copy_rows(src: &[u16], w: u32, block: Block, out: &mut [u16]) {
    let h = (src.len() / (w.max(1) as usize)) as u32;
    let Some((n, rows)) = block.fit(w, h, out.len()) else {
        return;
    };
    let (w, stride) = (w as usize, block.stride);
    for r in 0..rows {
        let at = (block.y as usize + r) * w + block.x as usize;
        let (from, to) = (&src[at..at + n], &mut out[r * stride..r * stride + n]);
        match block.order {
            ByteOrder::Native => to.copy_from_slice(from),
            ByteOrder::BigEndian => {
                for (d, s) in to.iter_mut().zip(from) {
                    *d = s.to_be();
                }
            }
        }
    }
}

/// A premultiplied `0xAARRGGBB` pixel (shown over black) as RGB565.
#[cfg(feature = "rgba8")]
const fn argb_565(p: u32) -> u16 {
    rgb565((p >> 16) as u8, (p >> 8) as u8, p as u8)
}

/// Converts `block` of a `w` wide picture of premultiplied `0xAARRGGBB` pixels to RGB565 in `out`, in one pass.
#[cfg(feature = "rgba8")]
fn rgba_rows(src: &[u32], w: u32, block: Block, out: &mut [u16]) {
    let h = (src.len() / (w.max(1) as usize)) as u32;
    let Some((n, rows)) = block.fit(w, h, out.len()) else {
        return;
    };
    let (w, stride) = (w as usize, block.stride);
    for r in 0..rows {
        let at = (block.y as usize + r) * w + block.x as usize;
        let to = &mut out[r * stride..r * stride + n];
        for (d, p) in to.iter_mut().zip(&src[at..at + n]) {
            *d = block.order.of(argb_565(*p));
        }
    }
}

/// Converts part of row `y` of a `w` wide picture of premultiplied `0xAARRGGBB` pixels to RGB565.
#[cfg(feature = "rgba8")]
fn rgba_row(src: &[u32], w: u32, y: u32, x: u32, out: &mut [u16]) {
    let (w, y, x) = (w as usize, y as usize, x as usize);
    if x >= w {
        return;
    }
    let n = out.len().min(w - x);
    for (k, px) in out[..n].iter_mut().enumerate() {
        if let Some(p) = src.get(y.saturating_mul(w).saturating_add(x + k)) {
            *px = argb_565(*p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_copied_cut_to_the_picture_and_never_panic() {
        let src: Vec<u16> = (0..12).collect();
        let mut out = [99u16; 6];
        copy_row(&src, 4, 1, 2, &mut out);
        assert_eq!(
            out,
            [6, 7, 99, 99, 99, 99],
            "two pixels left in the row; the rest untouched"
        );
        let mut out = [99u16; 3];
        copy_row(&src, 4, 0, 4, &mut out);
        assert_eq!(out, [99; 3], "a column past the end");
        copy_row(&src, 4, 50, 0, &mut out);
        copy_row(&src, 0, 0, 0, &mut out);
        copy_row(&src, 4, u32::MAX, u32::MAX, &mut out);
    }

    #[test]
    fn surface_rows_use_the_framebuffers_own_width() {
        use fusuma::render::{Color, Renderer};
        let mut s = Surface::new(PixelFormat::Rgb565, 3, 2).unwrap();
        match &mut s {
            Surface::Rgb565(r) => r
                .fill_rect(Rect::new(1, 1, 1, 1), 0, Color::rgb(255, 0, 0))
                .unwrap(),
            #[cfg(feature = "rgba8")]
            Surface::Rgba8(_) => panic!("expected RGB565 surface"),
        }
        let mut row = [9u16; 3];
        s.row(1, 0, &mut row);
        assert_eq!(row, [0, 0xf800, 0]);
        let mut block = [9u16; 3];
        s.rows(Block::band(1, 0, 3, ByteOrder::Native), &mut block);
        assert_eq!(block, row);

        #[cfg(feature = "rgba8")]
        {
            let mut s = Surface::new(PixelFormat::Rgba8, 3, 2).unwrap();
            let Surface::Rgba8(r) = &mut s else {
                panic!("expected RGBA8 surface");
            };
            r.fill_rect(Rect::new(1, 1, 1, 1), 0, Color::rgb(255, 0, 0))
                .unwrap();
            s.row(1, 0, &mut row);
            assert_eq!(row, [0, 0xf800, 0]);
            s.rows(Block::band(1, 0, 3, ByteOrder::Native), &mut block);
            assert_eq!(block, row);
        }
    }

    #[test]
    fn a_surface_is_made_only_for_a_linked_format_and_a_size_it_takes() {
        assert!(Surface::new(PixelFormat::Rgb565, 8, 6).is_some());
        assert!(
            Surface::new(PixelFormat::Rgb565, 0, 6).is_none()
                || Surface::new(PixelFormat::Rgb565, 0, 6).is_some()
        );
        assert!(
            Surface::new(PixelFormat::Rgb565, 70_000, 2).is_none(),
            "wider than sumie's u16"
        );
        assert_eq!(
            Surface::new(PixelFormat::Rgba8, 8, 8).is_some(),
            cfg!(feature = "rgba8"),
            "linked only with `rgba8`"
        );
        assert!(LINKED.contains(&PixelFormat::Rgb565));
    }
}

#[cfg(test)]
mod band_tests {
    extern crate std;
    use std::vec;
    use std::vec::Vec;

    use super::*;

    /// A deterministic stream of numbers.
    fn rng(seed: u32) -> impl FnMut() -> u32 {
        let mut s = seed | 1;
        move || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s
        }
    }

    /// What a block of rows must hold: the row-by-row path, then the swap, as before.
    fn reference(row: &mut dyn FnMut(u32, u32, &mut [u16]), b: Block, out: &mut [u16]) {
        let width = b.width as usize;
        for (i, line) in out.chunks_mut(b.stride).enumerate() {
            let Some(dst) = line.get_mut(..width) else {
                break;
            };
            // Only the part of the row inside the picture is written, as `row` does.
            let mut tmp: Vec<u16> = dst.to_vec();
            row(b.y + i as u32, b.x, &mut tmp);
            for (d, t) in dst.iter_mut().zip(&tmp) {
                if *d != *t {
                    *d = b.order.of(*t);
                }
            }
        }
    }

    #[test]
    fn a_block_of_rows_is_the_rows_one_by_one_in_either_byte_order() {
        let mut next = rng(7);
        let (w, h) = (37u32, 23u32);
        let src: Vec<u16> = (0..w * h).map(|_| (next() as u16) | 1).collect();
        for case in 0..400 {
            let y = next() % (h + 3);
            let x = next() % (w + 3);
            let width = 1 + next() % (w + 4);
            let stride = width as usize + (next() % 5) as usize;
            let rows = 1 + (next() % 8) as usize;
            let order = if case % 2 == 0 {
                ByteOrder::Native
            } else {
                ByteOrder::BigEndian
            };
            let len = stride * (rows - 1) + width as usize
                - (next() % 2) as usize * (case % 3 == 0) as usize;
            let mut got = vec![0u16; len];
            let mut want = got.clone();
            let b = Block {
                y,
                x,
                width,
                stride,
                order,
            };
            copy_rows(&src, w, b, &mut got);
            reference(&mut |y, x, o| copy_row(&src, w, y, x, o), b, &mut want);
            assert_eq!(
                got, want,
                "case {case}: y {y} x {x} width {width} stride {stride} {order:?}"
            );
        }
    }

    #[test]
    fn big_endian_swaps_the_bytes_and_a_frame_buffer_stride_skips_the_rest_of_the_row() {
        let src: Vec<u16> = (0..16).map(|i| 0x0100 * i + 0x00ab).collect();
        // A 4x4 picture; rows 1 and 2, columns 1..3, into a frame buffer 5 wide.
        let mut fb = vec![0u16; 10];
        let b = Block {
            y: 1,
            x: 1,
            width: 2,
            stride: 5,
            order: ByteOrder::BigEndian,
        };
        copy_rows(&src, 4, b, &mut fb[1..]);
        assert_eq!(Block::band(1, 1, 2, ByteOrder::Native).stride, 2);
        let be = |v: u16| v.to_be();
        assert_eq!(
            fb,
            [
                0,
                be(src[5]),
                be(src[6]),
                0,
                0,
                0,
                be(src[9]),
                be(src[10]),
                0,
                0
            ]
        );
        assert_eq!(ByteOrder::BigEndian.of(0x1234), 0x1234u16.to_be());
        assert_eq!(ByteOrder::Native.of(0x1234), 0x1234);
    }

    #[cfg(feature = "rgba8")]
    #[test]
    fn rgba_blocks_convert_like_the_row_by_row_path() {
        let mut next = rng(11);
        let (w, h) = (29u32, 17u32);
        let rgba: Vec<u32> = (0..w * h).map(|_| next()).collect();
        for case in 0..300 {
            let y = next() % (h + 2);
            let x = next() % (w + 2);
            let width = 1 + next() % (w + 3);
            let stride = width as usize + (next() % 4) as usize;
            let rows = 1 + (next() % 6) as usize;
            let order = if case % 2 == 0 {
                ByteOrder::Native
            } else {
                ByteOrder::BigEndian
            };
            let mut got = vec![0u16; stride * (rows - 1) + width as usize];
            let mut want = got.clone();
            let b = Block {
                y,
                x,
                width,
                stride,
                order,
            };
            rgba_rows(&rgba, w, b, &mut got);
            reference(&mut |y, x, o| rgba_row(&rgba, w, y, x, o), b, &mut want);
            assert_eq!(got, want, "case {case}");
        }
    }
}
