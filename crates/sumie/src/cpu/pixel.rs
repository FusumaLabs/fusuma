//! The pixel formats the CPU renderer draws into: RGB565 (a chip's display) and premultiplied RGBA8 (a window).

use core::fmt::Debug;

use embedded_graphics::pixelcolor::{
    IntoStorage, PixelColor, Rgb565,
    raw::{RawData, RawU16, RawU32},
};
use fusuma_render::Color;

/// A pixel format: how a colour is kept in a target, and how two are mixed.
///
/// A value of [`Stored`](Self::Stored) is what a framebuffer stores; the renderer works out colours once (a gradient's columns,
/// an image's row) as raw values and hands rows of them to [`Blend`](super::Blend).
pub trait Pixel: PixelColor + Copy + Debug + 'static {
    /// What one pixel is stored as.
    type Stored: Copy + Default + PartialEq + Debug + 'static;

    /// The bits of each channel, red, green, blue, alpha (0 where there is no such channel).
    const BITS: [u32; 4];

    /// `c` as it is stored, opaque (its alpha is the renderer's to mix with).
    #[inline(always)]
    fn pack(c: Color) -> Self::Stored {
        Self::pack_rgb(c.r, c.g, c.b)
    }

    /// The stored value of an opaque colour from its channels. A loop of these over a row of colours is worked many pixels
    /// at a time; through a whole `Color` passed by value it was not (a shader's row, 8.7 against 11.2 us).
    fn pack_rgb(r: u8, g: u8, b: u8) -> Self::Stored;

    /// The colour a stored value shows, each channel widened to eight bits.
    fn unpack(v: Self::Stored) -> Color;

    /// The pixel a stored value is.
    fn from_raw(v: Self::Stored) -> Self;

    /// The stored value of a pixel.
    fn into_raw(self) -> Self::Stored;

    /// `src` over `dst` with coverage `a` out of 255, rounded.
    fn mix(dst: Self::Stored, src: Self::Stored, a: u8) -> Self::Stored;

    /// The channels of a stored value, red, green, blue, alpha, each in its own bits ([`BITS`](Self::BITS)).
    fn parts(v: Self::Stored) -> [u32; 4];

    /// A stored value from its channels, each in its own bits.
    fn join(parts: [u32; 4]) -> Self::Stored;
}

/// `t / 255` to the nearest, for `t` up to 255 x 255 with the 128 that rounds already added.
#[inline(always)]
const fn div255(t: u32) -> u32 {
    (t + (t >> 8)) >> 8
}

impl Pixel for Rgb565 {
    type Stored = u16;
    const BITS: [u32; 4] = [5, 6, 5, 0];

    #[inline(always)]
    fn pack_rgb(r: u8, g: u8, b: u8) -> u16 {
        (u16::from(r >> 3) << 11) | (u16::from(g >> 2) << 5) | u16::from(b >> 3)
    }

    #[inline(always)]
    fn unpack(v: u16) -> Color {
        Color::from_rgb565(v)
    }

    #[inline(always)]
    fn from_raw(v: u16) -> Self {
        Rgb565::from(RawU16::new(v))
    }

    #[inline(always)]
    fn into_raw(self) -> u16 {
        self.into_storage()
    }

    #[inline(always)]
    fn mix(dst: u16, src: u16, a: u8) -> u16 {
        super::mix565(dst, src, a)
    }

    #[inline(always)]
    fn parts(v: u16) -> [u32; 4] {
        [
            u32::from(v >> 11),
            u32::from((v >> 5) & 63),
            u32::from(v & 31),
            0,
        ]
    }

    #[inline(always)]
    fn join([r, g, b, _]: [u32; 4]) -> u16 {
        ((r << 11) | (g << 5) | b) as u16
    }
}

/// A pixel of eight bits a channel, premultiplied by its alpha, stored as `0xAARRGGBB`: what a window's framebuffer takes
/// (a window that ignores the top byte sees `0x00RRGGBB` of an opaque picture).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgba8(pub u32);

impl Rgba8 {
    /// An opaque colour.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self(0xff00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32)
    }

    /// Red, green, blue, alpha, premultiplied.
    #[must_use]
    pub const fn channels(self) -> [u8; 4] {
        let v = self.0;
        [(v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8]
    }
}

impl PixelColor for Rgba8 {
    type Raw = RawU32;
}

impl From<RawU32> for Rgba8 {
    fn from(v: RawU32) -> Self {
        Self(v.into_inner())
    }
}

impl Pixel for Rgba8 {
    type Stored = u32;
    const BITS: [u32; 4] = [8, 8, 8, 8];

    #[inline(always)]
    fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
        Rgba8::rgb(r, g, b).0
    }

    /// The colour a pixel shows; a translucent one is divided back by its alpha.
    #[inline(always)]
    fn unpack(v: u32) -> Color {
        let [r, g, b, a] = Rgba8(v).channels();
        if a == 0 {
            return Color::rgba(r, g, b, a);
        }
        let un = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
        Color::rgba(un(r), un(g), un(b), a)
    }

    #[inline(always)]
    fn from_raw(v: u32) -> Self {
        Self(v)
    }

    #[inline(always)]
    fn into_raw(self) -> u32 {
        self.0
    }

    /// Source over: `src * a + dst * (1 - a * src_alpha)`, every channel (alpha too) premultiplied, so an opaque `src` is a
    /// straight mix and a translucent one adds what it covers.
    #[inline(always)]
    fn mix(dst: u32, src: u32, a: u8) -> u32 {
        let a = u32::from(a);
        let keep = 255 - div255((src >> 24) * a + 128);
        let ch = |shift: u32| {
            let (s, d) = ((src >> shift) & 0xff, (dst >> shift) & 0xff);
            div255(s * a + d * keep + 128).min(255)
        };
        (ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
    }

    #[inline(always)]
    fn parts(v: u32) -> [u32; 4] {
        [(v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff, v >> 24]
    }

    #[inline(always)]
    fn join([r, g, b, a]: [u32; 4]) -> u32 {
        (a << 24) | (r << 16) | (g << 8) | b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_packs_and_unpacks_as_the_colour_does() {
        let c = Color::rgb(200, 100, 50);
        let v = Rgb565::pack(c);
        assert_eq!(v, Rgb565::new(25, 25, 6).into_storage());
        assert_eq!(Rgb565::unpack(v), Color::from_rgb565(v));
        assert_eq!(Rgb565::join(Rgb565::parts(v)), v);
        assert_eq!(Rgb565::from_raw(v).into_raw(), v);
    }

    #[test]
    fn rgba8_is_premultiplied_argb() {
        let v = Rgba8::pack(Color::rgba(10, 20, 30, 7));
        assert_eq!(v, 0xff0a_141e, "packed opaque");
        assert_eq!(Rgba8::parts(v), [10, 20, 30, 255]);
        assert_eq!(Rgba8::join(Rgba8::parts(v)), v);
        assert_eq!(Rgba8::unpack(v), Color::rgb(10, 20, 30));
        // Half red at alpha 128 shows red.
        assert_eq!(Rgba8::unpack(0x8080_0000), Color::rgba(255, 0, 0, 128));
        assert_eq!(Rgba8::unpack(0), Color::rgba(0, 0, 0, 0));
        // Divided back to the nearest: 1 of 2 is 127.5, shown as 128.
        assert_eq!(Rgba8::unpack(0x0201_0000), Color::rgba(128, 0, 0, 2));
        // A translucent value keeps its alpha through its parts.
        assert_eq!(Rgba8::parts(0x8040_2010), [0x40, 0x20, 0x10, 0x80]);
        assert_eq!(Rgba8::join(Rgba8::parts(0x8040_2010)), 0x8040_2010);
        assert_eq!(Rgba8::from_raw(v).into_raw(), v);
    }

    #[test]
    fn rgba8_mixes_source_over() {
        let (white, red) = (Rgba8::rgb(255, 255, 255).0, Rgba8::rgb(255, 0, 0).0);
        assert_eq!(Rgba8::mix(white, red, 255), red, "full cover is the source");
        assert_eq!(Rgba8::mix(white, red, 0), white, "none keeps the pixel");
        assert_eq!(Rgba8::mix(white, red, 128), 0xffff_7f7f, "half way");
        // A translucent source (half red, premultiplied) over transparent stays as it is, and over white adds to it.
        let half = 0x8080_0000;
        assert_eq!(Rgba8::mix(0, half, 255), half);
        assert_eq!(Rgba8::mix(white, half, 255), 0xffff_7f7f);
        // A transparent target under an opaque one at half cover is half covered.
        assert_eq!(Rgba8::mix(0, red, 128), 0x8080_0000);
    }

    #[test]
    fn rgb565_mixes_as_mix565() {
        let (a, b) = (Rgb565::pack(Color::WHITE), Rgb565::pack(Color::BLACK));
        assert_eq!(Rgb565::mix(a, b, 77), super::super::mix565(a, b, 77));
    }
}

#[allow(
    unexpected_cfgs,
    reason = "Kani supplies this cfg only to its verifier"
)]
#[cfg(kani)]
mod kani_rgba_blend {
    use super::{Pixel, Rgba8};

    #[kani::proof]
    fn sumie_rgba_blend_opaque_exact() {
        // Independent channel reference for every opaque source/destination and coverage.
        let dst: u32 = kani::any();
        let src: u32 = kani::any();
        let alpha: u8 = kani::any();
        let dst = dst | 0xff00_0000;
        let src = src | 0xff00_0000;
        let out = Rgba8::mix(dst, src, alpha);
        let a = u32::from(alpha);
        let expected = |shift: u32| {
            ((((src >> shift) & 255) * a + ((dst >> shift) & 255) * (255 - a) + 127) / 255) << shift
        };
        assert_eq!(out, 0xff00_0000 | expected(16) | expected(8) | expected(0));
    }
}
