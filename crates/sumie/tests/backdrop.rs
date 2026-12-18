//! Backdrop saturation follows the same colour matrix as a filtered group.

#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use embedded_graphics::{
    Pixel,
    draw_target::DrawTarget,
    geometry::{OriginDimensions, Size},
};
use fusuma_render::{Color, Filter, Probe, Rect, Renderer};
use sumie::{Blend, Frame32, PixelSource, Rgba8};

struct Target {
    frame: Frame32<Vec<u32>>,
    replace: bool,
    fail_at: i32,
}

impl OriginDimensions for Target {
    fn size(&self) -> Size {
        self.frame.size()
    }
}

impl DrawTarget for Target {
    type Color = Rgba8;
    type Error = core::convert::Infallible;
    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        self.frame.draw_iter(pixels)
    }
}

impl Blend<Rgba8> for Target {
    fn can_replace_colors(&self) -> bool {
        self.replace
    }
    fn read_row(&self, x: i32, y: i32, out: &mut [u32]) -> bool {
        y < self.fail_at && self.frame.read_row(x, y, out)
    }
    fn put_colors(&mut self, x: i32, y: i32, colors: &[u32]) -> bool {
        self.frame.put_colors(x, y, colors)
    }
}

#[test]
fn regression_saturation_refuses_non_replacement_and_is_atomic_on_read_failure() {
    for (replace, fail_at) in [(false, 20), (true, 10)] {
        let pixels = vec![0x8040_2010u32; 400];
        let target = Target {
            frame: Frame32::new(20, 20, pixels).unwrap(),
            replace,
            fail_at,
        };
        let mut r = sumie::Embedded::with_layers(target, vec![0u32; 400]);
        assert!(
            !r.saturate_backdrop(Rect::new(0, 0, 20, 20), 0, 2000)
                .unwrap()
        );
        for y in 0..20 {
            for x in 0..20 {
                assert_eq!(r.target().frame.pixel_at(x, y), Some(Rgba8(0x8040_2010)));
            }
        }
    }
}

#[test]
fn regression_backdrop_saturation_matches_the_filter_and_preserves_alpha() {
    let rect = Rect::new(0, 0, 20, 20);
    for color in [Color::rgb(120, 80, 40), Color::rgba(120, 80, 40, 128)] {
        for amount in [0, 1000, 1750, 3000, u16::MAX] {
            let mut backdrop = sumie::new(20, 20).unwrap();
            backdrop.fill_rect(rect, 0, color).unwrap();
            assert!(backdrop.saturate_backdrop(rect, 0, amount).unwrap());

            let mut group = sumie::new(20, 20).unwrap();
            assert!(
                group
                    .push_filter_layer(rect, Filter::Saturate(amount))
                    .unwrap()
            );
            group.fill_rect(rect, 0, color).unwrap();
            group.pop_layer().unwrap();
            assert_eq!(
                backdrop.pixel(10, 10),
                group.pixel(10, 10),
                "{color:?} {amount}"
            );
        }
    }
}

#[test]
fn regression_backdrop_saturation_respects_rounded_clips_and_no_room() {
    let rect = Rect::new(0, 0, 20, 20);
    let color = Color::rgb(120, 80, 40);
    let mut r = sumie::new(20, 20).unwrap();
    r.fill_rect(rect, 0, color).unwrap();
    assert!(r.saturate_backdrop(rect, 8, 2000).unwrap());
    assert_eq!(r.pixel(0, 0), Some(color));
    assert_ne!(r.pixel(10, 10), Some(color));

    let frame = sumie::Frame32::new(20, 20, vec![0u32; 400]).unwrap();
    let mut no_room = sumie::Embedded::with_layers(frame, Vec::<u32>::new());
    no_room.fill_rect(rect, 0, color).unwrap();
    assert!(!no_room.saturate_backdrop(rect, 0, 2000).unwrap());
    assert_eq!(no_room.pixel(10, 10), Some(color));
    assert!(no_room.saturate_backdrop(rect, 0, 1000).unwrap());
    assert!(
        no_room
            .saturate_backdrop(Rect::new(0, 0, 0, 10), 0, 2000)
            .unwrap()
    );
}
