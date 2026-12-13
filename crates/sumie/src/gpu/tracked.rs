//! A picture in memory that keeps the box of every pixel written to it: what the CPU engine drew for the GPU, to be put
//! on as a sprite, is that box.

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

/// An RGBA8 picture and the box written to it since [`take`](Self::take).
#[derive(Debug)]
pub(super) struct Tracked {
    pub frame: Frame32<Vec<u32>>,
    pub dirty: Dirty,
}

impl Tracked {
    pub fn new(w: u16, h: u16) -> Option<Self> {
        Some(Self {
            frame: Frame32::new(w, h, alloc::vec![0u32; usize::from(w) * usize::from(h)])?,
            dirty: Dirty::NONE,
        })
    }

    /// The box written since the last call, within the picture; it starts again empty.
    pub fn take(&mut self) -> Dirty {
        let (w, h) = (
            i32::from(self.frame.width()),
            i32::from(self.frame.height()),
        );
        core::mem::replace(&mut self.dirty, Dirty::NONE).within(w, h)
    }

    /// Makes the box `d` transparent again, without counting it as written.
    pub fn wipe(&mut self, d: Dirty) {
        let area = Rectangle::new(
            embedded_graphics::prelude::Point::new(d.x0, d.y0),
            Size::new((d.x1 - d.x0).max(0) as u32, (d.y1 - d.y0).max(0) as u32),
        );
        let _ = self.frame.fill_solid(&area, Rgba8(0));
    }

    fn row(&mut self, x: i32, y: i32, n: usize) {
        self.dirty
            .add(x, y, x.saturating_add(n as i32), y.saturating_add(1));
    }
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
        let frame = &mut self.frame;
        let res = frame.draw_iter(pixels.into_iter().inspect(|p| {
            d.add(
                p.0.x,
                p.0.y,
                p.0.x.saturating_add(1),
                p.0.y.saturating_add(1),
            );
        }));
        self.dirty = d;
        res
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Rgba8) -> Result<(), Infallible> {
        if let Some(br) = area.bottom_right() {
            self.dirty.add(
                area.top_left.x,
                area.top_left.y,
                br.x.saturating_add(1),
                br.y.saturating_add(1),
            );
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

    fn blend_row(&mut self, x: i32, y: i32, alpha: &[u8], color: Rgba8) -> bool {
        self.row(x, y, alpha.len());
        self.frame.blend_row(x, y, alpha, color)
    }

    fn blend_colors(&mut self, x: i32, y: i32, alpha: &[u8], colors: &[u32]) -> bool {
        self.row(x, y, alpha.len().min(colors.len()));
        self.frame.blend_colors(x, y, alpha, colors)
    }

    fn put_colors(&mut self, x: i32, y: i32, colors: &[u32]) -> bool {
        self.row(x, y, colors.len());
        self.frame.put_colors(x, y, colors)
    }

    fn blend_span(&mut self, x: i32, y: i32, len: u32, alpha: u8, color: Rgba8) -> bool {
        self.row(x, y, len as usize);
        self.frame.blend_span(x, y, len, alpha, color)
    }

    fn read_row(&self, x: i32, y: i32, out: &mut [u32]) -> bool {
        self.frame.read_row(x, y, out)
    }

    fn shift_rows(&mut self, x: i32, y: i32, w: u32, h: u32, dy: i32) -> bool {
        self.dirty
            .add(x, y, x.saturating_add(w as i32), y.saturating_add(h as i32));
        self.frame.shift_rows(x, y, w, h, dy)
    }
}
