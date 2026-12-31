//! Checked opaque rectangle capture into caller-owned effect scratch.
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
    let ink = r.ink;
    if ink.width == 0 || ink.height == 0 || r.foreground >> 24 != 255 {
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
            if !scratch.replace_span(gx, gy, &row[..count as usize]) {
                return false;
            }
            dx += count;
        }
    }
    scratch.composite_shifted_shadow(destination, r.offset, r.shadow)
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
