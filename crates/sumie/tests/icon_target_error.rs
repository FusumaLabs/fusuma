//! A target error while painting an ordinary icon outline must reach the caller.
#![cfg(feature = "icons")]
#![allow(clippy::unwrap_used)]

use embedded_graphics::{
    Pixel,
    geometry::{OriginDimensions, Size},
    prelude::DrawTarget,
};
use fusuma_icons::Icon;
use fusuma_render::{Color, Error, Font, Point, Renderer, TextStyle};
use sumie::{Blend, Embedded, Frame32, Rgba8};

struct FailAfterPixels {
    frame: Frame32<[u32; 64 * 32]>,
    limit: usize,
    written: usize,
    failures: usize,
}

impl OriginDimensions for FailAfterPixels {
    fn size(&self) -> Size {
        self.frame.size()
    }
}

impl DrawTarget for FailAfterPixels {
    type Color = Rgba8;
    type Error = u8;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for pixel in pixels {
            if self.written == self.limit {
                self.failures += 1;
                return Err(17);
            }
            self.frame.draw_iter([pixel]).unwrap();
            self.written += 1;
        }
        Ok(())
    }
}

impl Blend<Rgba8> for FailAfterPixels {}

#[test]
fn ordinary_icon_stops_and_propagates_target_errors_even_after_partial_output() {
    for limit in [0, 3] {
        let target = FailAfterPixels {
            frame: Frame32::new(64, 32, [0; 64 * 32]).unwrap(),
            limit,
            written: 0,
            failures: 0,
        };
        let mut renderer = Embedded::new(target);
        #[cfg(feature = "text")]
        renderer.set_run_time_text(false);
        let mut bytes = [0; 4];
        let glyph = Icon::Minus.glyph().encode_utf8(&mut bytes);
        let two_glyphs = glyph.repeat(2);
        let result = renderer.draw_text(
            &two_glyphs,
            Point::new(2, 2),
            &TextStyle::new(24, Color::WHITE).font(Font::Icons),
        );
        assert_eq!(result, Err(Error::Target(17)), "limit {limit}");
        assert_eq!(renderer.target().written, limit, "limit {limit}");
        assert_eq!(renderer.target().failures, 1, "must stop at first error");
        if limit > 0 {
            assert!(renderer.target().frame.pixels().iter().any(|&p| p != 0));
        }
    }
}
