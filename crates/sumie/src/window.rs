//! A picture in memory to draw on: RGBA8 at any size, with room for layers and, with `text`, text laid out at run time.
//! What a window, a test or a screenshot draws on.

use alloc::vec::Vec;

use fusuma_render::Probe;

use crate::{Embedded, Frame32};

/// sumie on a picture of premultiplied RGBA8 in memory, with room for layers as big as the picture.
pub type Rgba = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

/// A renderer on a new transparent picture `width` by `height`, with text laid out at run time when the crate has
/// `text`; `None` when a side is zero or above `u16::MAX`.
#[must_use]
pub fn new(width: u32, height: u32) -> Option<Rgba> {
    let (w, h) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
    if w == 0 || h == 0 {
        return None;
    }
    let n = usize::from(w) * usize::from(h);
    let frame = Frame32::new(w, h, alloc::vec![0u32; n])?;
    #[allow(unused_mut)]
    let mut r = Embedded::with_layers(frame, alloc::vec![0u32; n]);
    #[cfg(feature = "text")]
    r.set_run_time_text(true);
    Some(r)
}

/// The picture as straight (not premultiplied) RGBA bytes, row by row.
#[must_use]
pub fn rgba8(r: &Rgba) -> Vec<u8> {
    let (w, h) = (r.target().width(), r.target().height());
    let mut out = Vec::with_capacity(usize::from(w) * usize::from(h) * 4);
    for y in 0..i32::from(h) {
        for x in 0..i32::from(w) {
            let c = r
                .pixel(x, y)
                .unwrap_or(fusuma_render::Color::rgba(0, 0, 0, 0));
            out.extend([c.r, c.g, c.b, c.a]);
        }
    }
    out
}

/// The PNG encoder failed.
#[cfg(feature = "png")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodeError(pub alloc::string::String);

/// The picture as a PNG file.
///
/// # Errors
/// [`EncodeError`] with the encoder's message.
#[cfg(feature = "png")]
pub fn png(r: &Rgba) -> Result<Vec<u8>, EncodeError> {
    let (w, h) = (r.target().width(), r.target().height());
    let mut out = Vec::new();
    let err = |e: png::EncodingError| EncodeError(alloc::string::ToString::to_string(&e));
    {
        let mut enc = png::Encoder::new(&mut out, u32::from(w), u32::from(h));
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(err)?;
        writer.write_image_data(&rgba8(r)).map_err(err)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::{Color, Rect, Renderer};

    #[test]
    fn a_new_picture_is_clear_and_draws() {
        assert!(new(0, 5).is_none() && new(70_000, 5).is_none());
        let mut r = new(8, 6).unwrap();
        assert_eq!(r.pixel(3, 3), Some(Color::rgba(0, 0, 0, 0)));
        r.fill_rect(Rect::new(2, 2, 3, 3), 0, Color::rgba(255, 0, 0, 128))
            .unwrap();
        assert!(
            r.push_layer(Rect::new(0, 0, 8, 6), 100).unwrap(),
            "room for a layer"
        );
        r.pop_layer().unwrap();
        let bytes = rgba8(&r);
        assert_eq!(bytes.len(), 8 * 6 * 4);
        let at = (3 * 8 + 3) * 4;
        assert_eq!(&bytes[at..at + 4], &[255, 0, 0, 128]);
        #[cfg(feature = "png")]
        assert!(png(&r).unwrap().starts_with(b"\x89PNG"));
    }
}
