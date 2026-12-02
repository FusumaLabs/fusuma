//! A borrowed RGBA image.

/// An image of `width` x `height` pixels: 4 bytes per pixel, straight RGBA, row by row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Image<'a> {
    width: u32,
    height: u32,
    rgba: &'a [u8],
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
        })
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
