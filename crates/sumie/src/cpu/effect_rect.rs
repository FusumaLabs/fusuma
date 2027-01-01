//! Checked solid-rectangle and isolated-tile capture into caller-owned effect scratch.
use super::effect_capture::{Geometry, Limits, Rect, Scratch, plan};

pub(super) struct Request {
    pub ink: Rect,
    pub clip: Rect,
    pub size: (u32, u32),
    pub offset: (i32, i32),
    pub foreground: u32,
    pub shadow: [u8; 4],
}

/// The renderer checks unsupported state before entering this helper.
pub(super) fn draw(r: Request, destination: &mut [u32], pixels: &mut [u32]) -> bool {
    draw_source(r, None, destination, pixels)
}

/// The tile is tightly packed premultiplied RGBA8, represented as 0xAARRGGBB.
pub(super) fn draw_tile(
    r: Request,
    tile: &[u32],
    destination: &mut [u32],
    pixels: &mut [u32],
) -> bool {
    let Some(count) = usize::try_from(r.ink.width).ok().and_then(|w| {
        usize::try_from(r.ink.height)
            .ok()
            .and_then(|h| w.checked_mul(h))
    }) else {
        return false;
    };
    if tile.len() != count
        || tile.iter().any(|&p| {
            let a = p >> 24;
            (p >> 16 & 255) > a || (p >> 8 & 255) > a || (p & 255) > a
        })
    {
        return false;
    }
    draw_source(r, Some(tile), destination, pixels)
}

fn draw_source(
    r: Request,
    tile: Option<&[u32]>,
    destination: &mut [u32],
    pixels: &mut [u32],
) -> bool {
    let ink = r.ink;
    if ink.width == 0 || ink.height == 0 {
        return false;
    }
    let x = i64::from(ink.x);
    let y = i64::from(ink.y);
    let right = x + i64::from(ink.width);
    let bottom = y + i64::from(ink.height);
    let sx = x + i64::from(r.offset.0);
    let sy = y + i64::from(r.offset.1);
    let sr = right + i64::from(r.offset.0);
    let sb = bottom + i64::from(r.offset.1);
    let (left, top, end_x, end_y) = (x.min(sx), y.min(sy), right.max(sr), bottom.max(sb));
    let (Ok(left), Ok(top), Ok(end_x), Ok(end_y)) = (
        i32::try_from(left),
        i32::try_from(top),
        i32::try_from(end_x),
        i32::try_from(end_y),
    ) else {
        return false;
    };
    let (Ok(width), Ok(height)) = (
        u32::try_from(i64::from(end_x) - i64::from(left)),
        u32::try_from(i64::from(end_y) - i64::from(top)),
    ) else {
        return false;
    };
    let work = Rect {
        x: left,
        y: top,
        width,
        height,
    };
    let geometry = Geometry {
        work,
        ink,
        output: work,
        clip: r.clip,
        surface: r.size,
    };
    let Some(bytes) = pixels.len().checked_mul(4) else {
        return false;
    };
    let limits = Limits {
        width,
        height,
        bytes_per_pixel: 4,
        planes: 1,
        bytes,
    };
    let Some(capture) = plan(geometry, limits) else {
        return false;
    };
    let Some(dst_len) = usize::try_from(r.size.0).ok().and_then(|w| {
        usize::try_from(r.size.1)
            .ok()
            .and_then(|h| w.checked_mul(h))
    }) else {
        return false;
    };
    if destination.len() < dst_len || capture.total_bytes / 4 > pixels.len() {
        return false;
    }
    let Some(mut scratch) = Scratch::new(geometry, limits, pixels) else {
        return false;
    };
    let row = [r.foreground; 64];
    // All spans are prevalidated by plan: work contains ink, and its exclusive
    // edges fit i32. Consequently these operations cannot fail after clearing.
    for dy in 0..ink.height {
        let gy = (i64::from(ink.y) + i64::from(dy)) as i32;
        let mut dx = 0u32;
        while dx < ink.width {
            let count = (ink.width - dx).min(64);
            let gx = (i64::from(ink.x) + i64::from(dx)) as i32;
            let count = count as usize;
            let source = if let Some(tile) = tile {
                let start = dy as usize * ink.width as usize + dx as usize;
                &tile[start..start + count]
            } else {
                &row[..count]
            };
            if !scratch.replace_span(gx, gy, source) {
                return false;
            }
            dx += count as u32;
        }
    }
    scratch.composite_shifted_shadow(destination, r.offset, r.shadow)
}

/// Draw an opaque rectangular capture with a bounded production-kernel shadow.
#[cfg(feature = "alloc")]
pub(super) fn draw_blurred(
    r: Request,
    sigma: u32,
    destination: &mut [u32],
    pixels: &mut [u32],
) -> bool {
    use super::effect_capture::mix_rgba8;
    use super::{
        filter::{self, Boxes},
        pixel::Rgba8,
    };

    // A hard, explicit resource bound; larger requests may use the ordinary path.
    if !(1..=16).contains(&sigma)
        || r.ink.width == 0
        || r.ink.height == 0
        || r.foreground >> 24 != 255
    {
        return false;
    }
    let reach = i64::from(Boxes::of(sigma).reach());
    let x = i64::from(r.ink.x);
    let y = i64::from(r.ink.y);
    let right = x + i64::from(r.ink.width);
    let bottom = y + i64::from(r.ink.height);
    let sx = x + i64::from(r.offset.0);
    let sy = y + i64::from(r.offset.1);
    let sr = right + i64::from(r.offset.0);
    let sb = bottom + i64::from(r.offset.1);
    let (left, top, end_x, end_y) = (
        x.min(sx - reach),
        y.min(sy - reach),
        right.max(sr + reach),
        bottom.max(sb + reach),
    );
    let (Ok(left), Ok(top), Ok(end_x), Ok(end_y)) = (
        i32::try_from(left),
        i32::try_from(top),
        i32::try_from(end_x),
        i32::try_from(end_y),
    ) else {
        return false;
    };
    let (Ok(width), Ok(height)) = (
        u32::try_from(i64::from(end_x) - i64::from(left)),
        u32::try_from(i64::from(end_y) - i64::from(top)),
    ) else {
        return false;
    };
    let work = Rect {
        x: left,
        y: top,
        width,
        height,
    };
    let geometry = Geometry {
        work,
        ink: r.ink,
        output: work,
        clip: r.clip,
        surface: r.size,
    };
    let Some(bytes) = pixels.len().checked_mul(4) else {
        return false;
    };
    let limits = Limits {
        width,
        height,
        bytes_per_pixel: 4,
        planes: 1,
        bytes,
    };
    let Some(capture) = plan(geometry, limits) else {
        return false;
    };
    let (Ok(w), Ok(h), Ok(dst_w), Ok(dst_h)) = (
        usize::try_from(width),
        usize::try_from(height),
        usize::try_from(r.size.0),
        usize::try_from(r.size.1),
    ) else {
        return false;
    };
    let Some(required) = dst_w.checked_mul(dst_h) else {
        return false;
    };
    if destination.len() < required || pixels.len() < capture.total_bytes / 4 {
        return false;
    }
    // All bounds, row products and output spans have been validated above.
    let plane = &mut pixels[..capture.total_bytes / 4];
    plane.fill(0);
    let ca = u32::from(r.shadow[3]);
    let tint = |c: u8| (u32::from(c) * ca + 127) / 255;
    let shade =
        (ca << 24) | (tint(r.shadow[0]) << 16) | (tint(r.shadow[1]) << 8) | tint(r.shadow[2]);
    let (start_x, start_y) = (
        (sx - i64::from(left)) as usize,
        (sy - i64::from(top)) as usize,
    );
    for row in start_y..start_y + r.ink.height as usize {
        plane[row * w + start_x..row * w + start_x + r.ink.width as usize].fill(shade);
    }
    filter::blur::<Rgba8>(plane, w, h, sigma);
    let visible = capture.visible;
    for yy in visible.y as usize..visible.y as usize + visible.height as usize {
        for xx in visible.x as usize..visible.x as usize + visible.width as usize {
            let px = xx as i64;
            let py = yy as i64;
            let shadow =
                plane[(py - i64::from(top)) as usize * w + (px - i64::from(left)) as usize];
            let i = yy * dst_w + xx;
            let over = mix_rgba8(destination[i], shadow, 255);
            destination[i] = if px >= x && px < right && py >= y && py < bottom {
                r.foreground
            } else {
                over
            };
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_draws_off_surface_and_rejects_small_scratch_without_writes() {
        let ink = Rect {
            x: -2,
            y: 1,
            width: 2,
            height: 2,
        };
        let clip = Rect {
            x: 0,
            y: 0,
            width: 4,
            height: 4,
        };
        let request = || Request {
            ink,
            clip,
            size: (4, 4),
            offset: (4, 0),
            foreground: 0xffff_ffff,
            shadow: [255, 0, 0, 255],
        };
        let mut dst = [0xff00_0000; 16];
        let mut small = [0x1234_5678; 11];
        assert!(!draw(request(), &mut dst, &mut small));
        assert_eq!(dst, [0xff00_0000; 16]);
        assert_eq!(small, [0x1234_5678; 11]);
        let mut scratch = [0u32; 12];
        assert!(draw(request(), &mut dst, &mut scratch));
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(
                    dst[y * 4 + x],
                    if (1..3).contains(&y) && (2..4).contains(&x) {
                        0xffff_0000
                    } else {
                        0xff00_0000
                    }
                );
            }
        }
    }
}
