//! Checked geometry, tightly packed storage, and an opt-in zero-blur shadow pilot.
//!
//! This module never allocates or redirects a renderer. Callers capture complete
//! ink themselves and independently derive filter-output bounds; this module
//! does not calculate blur reach or qualify generic filter-layer fallback.

// Shared with Rgba8::mix, so full-coverage composition has exactly the same
// premultiplied rounding as the production CPU framebuffer.
#[inline(always)]
pub(crate) fn mix_rgba8(dst: u32, src: u32, coverage: u8) -> u32 {
    #[inline(always)]
    const fn div255(t: u32) -> u32 {
        (t + (t >> 8)) >> 8
    }
    let a = u32::from(coverage);
    let keep = 255 - div255((src >> 24) * a + 128);
    let ch = |shift: u32| {
        let (s, d) = ((src >> shift) & 0xff, (dst >> shift) & 0xff);
        div255(s * a + d * keep + 128).min(255)
    };
    (ch(24) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// A nonempty, half-open rectangle in signed global coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Left edge in global pixels.
    pub x: i32,
    /// Top edge in global pixels.
    pub y: i32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Caller-supplied working rectangle and independent output restrictions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    /// Complete scratch working area, including every pixel the filter reads or writes.
    pub work: Rect,
    /// Complete foreground ink, before destination clipping.
    pub ink: Rect,
    /// Conservative affected output, before destination clipping.
    pub output: Rect,
    /// Caller-provided output clip in global coordinates (not an input clip).
    pub clip: Rect,
    /// Actual origin-zero destination dimensions.
    pub surface: (u32, u32),
}

/// Hard caller limits for tightly packed, equal-sized image planes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum working width in pixels.
    pub width: u32,
    /// Maximum working height in pixels.
    pub height: u32,
    /// Bytes in one pixel of one plane; zero is invalid.
    pub bytes_per_pixel: usize,
    /// Number of simultaneously live equal-sized planes; zero is invalid.
    pub planes: usize,
    /// Maximum combined bytes of those planes.
    pub bytes: usize,
}

/// Validated allocation-free description, not a reservation or rendering operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capture {
    /// Global scratch area, retained even when its ink is outside the surface.
    pub work: Rect,
    /// Affected output intersected with both the output clip and the destination.
    pub visible: Rect,
    /// The visible output's nonnegative origin in the scratch working area.
    pub visible_in_work: (u32, u32),
    /// Exact bytes per tightly packed row of one plane.
    pub row_bytes: usize,
    /// Exact combined bytes for the requested equal-sized planes.
    pub total_bytes: usize,
}

// Internal wide edges avoid signed subtraction/addition overflow.
#[derive(Clone, Copy)]
struct Edges {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

fn edges(rect: Rect) -> Option<Edges> {
    if rect.width == 0 || rect.height == 0 {
        return None;
    }
    let left = i64::from(rect.x);
    let top = i64::from(rect.y);
    let right = left + i64::from(rect.width);
    let bottom = top + i64::from(rect.height);
    // Future integer target APIs must represent the exclusive right/bottom too.
    if right > i64::from(i32::MAX) || bottom > i64::from(i32::MAX) {
        return None;
    }
    Some(Edges {
        left,
        top,
        right,
        bottom,
    })
}

fn contains(outer: Edges, inner: Edges) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

/// Checks caller-derived bounds and exact storage for tightly packed image planes.
///
/// `work` must contain the complete foreground and the *visible* output; neither
/// the surface nor the output clip truncates captured input. Returns `None` for
/// an empty visible output, invalid or unrepresentable edges, an insufficient work
/// area, or any exceeded/overflowing limit. It does not account for row padding,
/// allocator metadata, filter-specific auxiliary storage, target readback, or
/// overlapping planes: callers must separately budget those. No filter support,
/// clip semantics, capture correctness, or actual renderer integration is implied.
#[must_use]
pub fn plan(geometry: Geometry, limits: Limits) -> Option<Capture> {
    let work = edges(geometry.work)?;
    let ink = edges(geometry.ink)?;
    let output = edges(geometry.output)?;
    let clip = edges(geometry.clip)?;
    if geometry.surface.0 == 0
        || geometry.surface.1 == 0
        || geometry.surface.0 > i32::MAX as u32
        || geometry.surface.1 > i32::MAX as u32
        || geometry.work.width > limits.width
        || geometry.work.height > limits.height
        || limits.bytes_per_pixel == 0
        || limits.planes == 0
        || !contains(work, ink)
    {
        return None;
    }
    let visible = Edges {
        left: output.left.max(clip.left).max(0),
        top: output.top.max(clip.top).max(0),
        right: output
            .right
            .min(clip.right)
            .min(i64::from(geometry.surface.0)),
        bottom: output
            .bottom
            .min(clip.bottom)
            .min(i64::from(geometry.surface.1)),
    };
    if visible.left >= visible.right || visible.top >= visible.bottom || !contains(work, visible) {
        return None;
    }
    let row_bytes = usize::try_from(geometry.work.width)
        .ok()?
        .checked_mul(limits.bytes_per_pixel)?;
    let plane_bytes = row_bytes.checked_mul(usize::try_from(geometry.work.height).ok()?)?;
    // One Rust slice/allocation cannot address more than isize::MAX bytes.
    if plane_bytes > isize::MAX as usize {
        return None;
    }
    let total_bytes = plane_bytes.checked_mul(limits.planes)?;
    if total_bytes > limits.bytes {
        return None;
    }
    Some(Capture {
        work: geometry.work,
        visible: Rect {
            x: i32::try_from(visible.left).ok()?,
            y: i32::try_from(visible.top).ok()?,
            width: u32::try_from(visible.right - visible.left).ok()?,
            height: u32::try_from(visible.bottom - visible.top).ok()?,
        },
        visible_in_work: (
            u32::try_from(visible.left - work.left).ok()?,
            u32::try_from(visible.top - work.top).ok()?,
        ),
        row_bytes,
        total_bytes,
    })
}

/// Caller-owned tightly packed premultiplied RGBA8 capture plane.
///
/// This stores rows and can composite them into a caller-supplied row. It is
/// not connected to `Embedded` or its filter layers. The caller must provide
/// valid premultiplied pixel words in Sumie's `Rgba8` representation and prove
/// that the supplied geometry and budget cover the complete operation.
#[derive(Debug)]
pub struct Scratch<'a> {
    capture: Capture,
    geometry: Geometry,
    pixels: &'a mut [u32],
}

impl<'a> Scratch<'a> {
    /// Validates one RGBA8 plane and clears only its active pixels to transparent.
    ///
    /// Rejection leaves the entire caller buffer unchanged. The byte limit covers
    /// this one plane only, not filter scratch, other planes or metadata.
    #[must_use]
    pub fn new(geometry: Geometry, limits: Limits, pixels: &'a mut [u32]) -> Option<Self> {
        if limits.bytes_per_pixel != 4 || limits.planes != 1 {
            return None;
        }
        let capture = plan(geometry, limits)?;
        let len = capture.total_bytes.checked_div(4)?;
        let active = pixels.get_mut(..len)?;
        active.fill(0);
        Some(Self {
            capture,
            geometry,
            pixels: active,
        })
    }

    /// Validated working and output rectangles for this plane.
    #[must_use]
    pub fn capture(&self) -> Capture {
        self.capture
    }

    /// Replaces one nonempty, fully contained global-coordinate span.
    ///
    /// Returns false without writing for an empty or out-of-bounds span. This
    /// copies raw premultiplied pixels; it does not apply clips or source-over.
    pub fn replace_span(&mut self, x: i32, y: i32, pixels: &[u32]) -> bool {
        let work = self.capture.work;
        let dx = i64::from(x) - i64::from(work.x);
        let dy = i64::from(y) - i64::from(work.y);
        let Ok(len) = i64::try_from(pixels.len()) else {
            return false;
        };
        if len == 0
            || dx < 0
            || dy < 0
            || dy >= i64::from(work.height)
            || dx > i64::from(work.width)
            || len > i64::from(work.width) - dx
        {
            return false;
        }
        let (Ok(dx), Ok(dy), Ok(width)) = (
            usize::try_from(dx),
            usize::try_from(dy),
            usize::try_from(work.width),
        ) else {
            return false;
        };
        let Some(start) = dy.checked_mul(width).and_then(|v| v.checked_add(dx)) else {
            return false;
        };
        let Some(end) = start.checked_add(pixels.len()) else {
            return false;
        };
        let Some(row) = self.pixels.get_mut(start..end) else {
            return false;
        };
        row.copy_from_slice(pixels);
        true
    }

    /// Composites one visible global row over an origin-zero destination row.
    ///
    /// Both source and destination must contain valid premultiplied `0xAARRGGBB`
    /// pixels. `destination[0]` is global x=0 and the caller must supply the
    /// row corresponding to `y`. Only the planned visible span is written, at
    /// full coverage using the same source-over rounding as `Rgba8::mix`.
    /// Returns false without writing when `y` is not visible or the destination
    /// row does not contain the whole visible span. Does not support masks,
    /// additional coverage, filtering, or readback from a renderer target.
    pub fn composite_row(&self, y: i32, destination: &mut [u32]) -> bool {
        let Some(source) = self.visible_row(y) else {
            return false;
        };
        let Ok(start) = usize::try_from(self.capture.visible.x) else {
            return false;
        };
        let Some(end) = start.checked_add(source.len()) else {
            return false;
        };
        let Some(output) = destination.get_mut(start..end) else {
            return false;
        };
        for (dst, &src) in output.iter_mut().zip(source) {
            *dst = mix_rgba8(*dst, src, 255);
        }
        true
    }

    /// Composites an isolated zero-blur shifted shadow, then foreground, into
    /// an origin-zero, tightly packed RGBA8 destination.
    ///
    /// The caller captures the complete isolated foreground in this plane
    /// first, with no pixels outside `Geometry::ink`. The shadow colour is
    /// straight `[red, green, blue, alpha]`; scratch and destination pixels
    /// are premultiplied `0xAARRGGBB`. The caller must provide a complete
    /// rectangular output clip, not a path or coverage mask. No transform,
    /// nested layer, backdrop, or nonzero blur is supported by this primitive.
    ///
    /// Requires `Geometry::output` to contain both complete ink and the
    /// shifted ink. The full destination buffer, coordinate bounds and
    /// affected rectangle are checked before any destination write. `false`
    /// leaves the destination unchanged. Scratch remains unchanged on success
    /// and failure. This does not route any renderer or capture drawing calls.
    pub fn composite_shifted_shadow(
        &self,
        destination: &mut [u32],
        offset: (i32, i32),
        color: [u8; 4],
    ) -> bool {
        let geometry = self.geometry;
        let Some(ink) = edges(geometry.ink) else {
            return false;
        };
        let Some(output) = edges(geometry.output) else {
            return false;
        };
        let shifted = Edges {
            left: ink.left + i64::from(offset.0),
            right: ink.right + i64::from(offset.0),
            top: ink.top + i64::from(offset.1),
            bottom: ink.bottom + i64::from(offset.1),
        };
        if shifted.left < i64::from(i32::MIN)
            || shifted.top < i64::from(i32::MIN)
            || shifted.right > i64::from(i32::MAX)
            || shifted.bottom > i64::from(i32::MAX)
            || !contains(output, ink)
            || !contains(output, shifted)
        {
            return false;
        }
        let (Ok(width), Ok(height), Ok(work_width)) = (
            usize::try_from(geometry.surface.0),
            usize::try_from(geometry.surface.1),
            usize::try_from(geometry.work.width),
        ) else {
            return false;
        };
        let Some(required) = width.checked_mul(height) else {
            return false;
        };
        if destination.len() < required {
            return false;
        }
        let visible = self.capture.visible;
        let left = visible.x as usize;
        let top = visible.y as usize;
        let right = left + visible.width as usize;
        let bottom = top + visible.height as usize;
        let work_left = i64::from(geometry.work.x);
        let work_top = i64::from(geometry.work.y);
        let sample = |x: i64, y: i64| {
            if x < ink.left || x >= ink.right || y < ink.top || y >= ink.bottom {
                0
            } else {
                let index = (y - work_top) as usize * work_width + (x - work_left) as usize;
                self.pixels[index]
            }
        };
        let ca = u32::from(color[3]);
        for y in top..bottom {
            for x in left..right {
                let (gx, gy) = (x as i64, y as i64);
                let alpha = sample(gx - i64::from(offset.0), gy - i64::from(offset.1)) >> 24;
                // Match cpu::filter::apply's zero-sigma DropShadow tint.
                let tint =
                    |component: u8| (u32::from(component) * ca * alpha + 255 * 127) / (255 * 255);
                let shadow = (tint(255) << 24)
                    | (tint(color[0]) << 16)
                    | (tint(color[1]) << 8)
                    | tint(color[2]);
                let index = y * width + x;
                destination[index] = mix_rgba8(
                    mix_rgba8(destination[index], shadow, 255),
                    sample(gx, gy),
                    255,
                );
            }
        }
        true
    }

    /// Returns the output-clipped portion of a global row, without compositing.
    #[must_use]
    pub fn visible_row(&self, y: i32) -> Option<&[u32]> {
        let visible = self.capture.visible;
        let dy = i64::from(y) - i64::from(visible.y);
        if dy < 0 || dy >= i64::from(visible.height) {
            return None;
        }
        let (x, y0) = self.capture.visible_in_work;
        let width = usize::try_from(self.capture.work.width).ok()?;
        let row = usize::try_from(i64::from(y0) + dy).ok()?;
        let start = row
            .checked_mul(width)?
            .checked_add(usize::try_from(x).ok()?)?;
        let end = start.checked_add(usize::try_from(visible.width).ok()?)?;
        self.pixels.get(start..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const fn r(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }
    fn example() -> (Geometry, Limits) {
        (
            Geometry {
                work: r(-4, -3, 14, 12),
                ink: r(-4, -3, 2, 2),
                output: r(-1, -1, 10, 9),
                clip: r(2, 1, 5, 6),
                surface: (8, 6),
            },
            Limits {
                width: 14,
                height: 12,
                bytes_per_pixel: 4,
                planes: 2,
                bytes: 1344,
            },
        )
    }
    #[test]
    fn scratch_replaces_global_rows_and_exposes_only_clipped_output() {
        let (g, mut limits) = example();
        limits.planes = 1;
        let mut pixels = [0xfeed_beef; 170];
        {
            let mut plane = Scratch::new(g, limits, &mut pixels).unwrap();
            assert_eq!(plane.capture().visible, r(2, 1, 5, 5));
            assert!(plane.replace_span(
                -4,
                1,
                &[10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23]
            ));
            assert_eq!(plane.visible_row(1), Some(&[16, 17, 18, 19, 20][..]));
            assert_eq!(plane.visible_row(2), Some(&[0; 5][..]));
            assert_eq!(plane.visible_row(0), None);
            assert_eq!(plane.visible_row(6), None);
            assert!(plane.replace_span(-4, -3, &[77]));
            assert!(plane.replace_span(9, 8, &[88]));
        }
        assert_eq!(pixels[0], 77);
        assert_eq!(pixels[167], 88);
        assert_eq!(&pixels[168..], &[0xfeed_beef; 2]);
    }

    // Independent integer source-over reference for valid premultiplied values.
    fn reference_over(dst: u32, src: u32) -> u32 {
        let keep = 255 - (src >> 24);
        let mut result = 0;
        for shift in [0, 8, 16, 24] {
            let s = (src >> shift) & 255;
            let d = (dst >> shift) & 255;
            result |= (s + (d * keep + 127) / 255).min(255) << shift;
        }
        result
    }

    #[test]
    fn shifted_shadow_matches_independent_padded_scene_at_each_surface_edge() {
        let limits = Limits {
            width: 24,
            height: 24,
            bytes_per_pixel: 4,
            planes: 1,
            bytes: 24 * 24 * 4,
        };
        let source = [0x8080_0000, 0x4000_4000, 0xff00_0080, 0x0000_0000];
        let color = [47u8, 131, 203, 159];
        for (x, y, dx, dy) in [
            (-2, 2, 3, 0),
            (8, 2, -3, 0),
            (2, -2, 0, 3),
            (2, 8, 0, -3),
            (-1, -1, 2, 2),
            (3, 3, -1, 1),
        ] {
            let geometry = Geometry {
                work: r(-8, -8, 24, 24),
                ink: r(x, y, 2, 2),
                output: r(-8, -8, 24, 24),
                clip: r(1, 1, 6, 6),
                surface: (8, 8),
            };
            let mut storage = [0; 24 * 24];
            let mut scratch = Scratch::new(geometry, limits, &mut storage).unwrap();
            assert!(scratch.replace_span(x, y, &source[..2]));
            assert!(scratch.replace_span(x, y + 1, &source[2..]));
            let mut actual = [0xff12_3456; 64];
            assert!(scratch.composite_shifted_shadow(&mut actual, (dx, dy), color));

            // Independent padded scene, with global origin (-8,-8), separate
            // shadow/foreground passes and final destination-clip intersection.
            let mut padded = [0xff12_3456; 24 * 24];
            for (i, &pixel) in source.iter().enumerate() {
                let a = pixel >> 24;
                let component = |c: u8| (u32::from(c) * u32::from(color[3]) * a + 32385) / 65025;
                let shadow = (component(255) << 24)
                    | (component(color[0]) << 16)
                    | (component(color[1]) << 8)
                    | component(color[2]);
                let sx = x + (i % 2) as i32 + dx + 8;
                let sy = y + (i / 2) as i32 + dy + 8;
                let index = sy as usize * 24 + sx as usize;
                padded[index] = reference_over(padded[index], shadow);
            }
            for (i, &pixel) in source.iter().enumerate() {
                let sx = x + (i % 2) as i32 + 8;
                let sy = y + (i / 2) as i32 + 8;
                let index = sy as usize * 24 + sx as usize;
                padded[index] = reference_over(padded[index], pixel);
            }
            for yy in 0..8 {
                for xx in 0..8 {
                    let expected = if (1..7).contains(&xx) && (1..7).contains(&yy) {
                        padded[(yy + 8) * 24 + xx + 8]
                    } else {
                        0xff12_3456
                    };
                    assert_eq!(
                        actual[yy * 8 + xx],
                        expected,
                        "source=({x},{y}) offset=({dx},{dy}) pixel=({xx},{yy})"
                    );
                }
            }
        }
    }

    #[test]
    fn shifted_shadow_rejects_invalid_destination_or_footprint_atomically() {
        let geometry = Geometry {
            work: r(-2, -2, 12, 12),
            ink: r(0, 0, 2, 2),
            output: r(0, 0, 4, 4),
            clip: r(0, 0, 8, 8),
            surface: (8, 8),
        };
        let limits = Limits {
            width: 12,
            height: 12,
            bytes_per_pixel: 4,
            planes: 1,
            bytes: 12 * 12 * 4,
        };
        let mut pixels = [0; 144];
        let mut scratch = Scratch::new(geometry, limits, &mut pixels).unwrap();
        assert!(scratch.replace_span(0, 0, &[0xffff_0000, 0x8080_0000]));
        let saved = scratch.pixels.to_vec();
        for offset in [
            (-1, 0),
            (0, -1),
            (3, 0),
            (0, 3),
            (i32::MAX, 0),
            (0, i32::MIN),
        ] {
            let mut destination = [0xff12_3456; 64];
            assert!(!scratch.composite_shifted_shadow(&mut destination, offset, [255, 0, 0, 255]));
            assert_eq!(destination, [0xff12_3456; 64]);
            assert_eq!(scratch.pixels, saved);
        }
        let mut short = [0xff12_3456; 63];
        assert!(!scratch.composite_shifted_shadow(&mut short, (1, 1), [255, 0, 0, 255]));
        assert_eq!(short, [0xff12_3456; 63]);
        assert_eq!(scratch.pixels, saved);
    }

    #[test]
    fn composite_visible_global_rows_only_and_rejects_atomically() {
        let (g, mut limits) = example();
        limits.planes = 1;
        let mut pixels = [0; 168];
        let mut plane = Scratch::new(g, limits, &mut pixels).unwrap();
        let source = [0, 0xffff_0000, 0x8080_0000, 0x4000_4000, 0x8000_0040];
        assert!(plane.replace_span(2, 1, &source));
        let background = [
            0xff12_3456,
            0xff12_3456,
            0x8040_2010,
            0x8080_8080,
            0x8000_8000,
            0x4000_0040,
            0,
            0xff12_3456,
        ];
        let mut row = background;
        assert!(plane.composite_row(1, &mut row));
        assert_eq!(&row[..2], &background[..2]);
        assert_eq!(&row[7..], &background[7..]);
        for i in 0..5 {
            assert_eq!(row[2 + i], reference_over(background[2 + i], source[i]));
        }
        assert_eq!(row[2], background[2]); // transparent source
        assert_eq!(row[3], 0xffff_0000); // opaque source
        assert_eq!(row[6], source[4]); // transparent destination
        for y in [i32::MIN, 0, 6, i32::MAX] {
            let mut row = background;
            assert!(!plane.composite_row(y, &mut row));
            assert_eq!(row, background);
        }
        let mut short = [0x8080_0000; 6];
        assert!(!plane.composite_row(1, &mut short));
        assert_eq!(short, [0x8080_0000; 6]);
        let mut next = background;
        assert!(plane.composite_row(2, &mut next)); // cleared transparent row
        assert_eq!(next, background);
    }

    #[test]
    fn compositing_matches_independent_reference_for_all_alpha_pairs() {
        let mut state = 0x8c36_49abu32;
        for sa in 0..=255u32 {
            for da in 0..=255u32 {
                // Deterministic varied channels always bounded by their alpha.
                let mut color = |a| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    state % (a + 1)
                };
                let s = (sa << 24) | (color(sa) << 16) | (color(sa) << 8) | color(sa);
                let d = (da << 24) | (color(da) << 16) | (color(da) << 8) | color(da);
                assert_eq!(
                    mix_rgba8(d, s, 255),
                    reference_over(d, s),
                    "src={s:08x}, dst={d:08x}"
                );
            }
        }
    }

    #[test]
    fn shared_blend_preserves_partial_coverage_rounding() {
        // Independent formula also covers Rgba8::mix callers with partial coverage.
        for sa in 0..=255u32 {
            for coverage in 0..=255u32 {
                let src = (sa << 24) | (sa << 16) | ((sa / 2) << 8);
                let dst = 0xc060_3010u32;
                let keep = 255 - (sa * coverage + 127) / 255;
                let mut expected = 0;
                for shift in [0, 8, 16, 24] {
                    let source = (src >> shift) & 255;
                    let destination = (dst >> shift) & 255;
                    let value = (source * coverage + destination * keep + 127) / 255;
                    expected |= value.min(255) << shift;
                }
                assert_eq!(
                    mix_rgba8(dst, src, coverage as u8),
                    expected,
                    "alpha={sa}, coverage={coverage}"
                );
            }
        }
    }

    #[test]
    fn scratch_rejects_bad_geometry_format_budget_and_size_without_mutation() {
        let (g, mut limits) = example();
        limits.planes = 1;
        let sentinel = 0xaabb_ccdd;
        // Enough room for two planes so rejection cannot rely on buffer length.
        let mut pixels = [sentinel; 336];
        for bad in [
            Limits {
                bytes_per_pixel: 3,
                ..limits
            },
            Limits {
                planes: 2,
                ..limits
            },
            Limits {
                bytes: 671,
                ..limits
            },
        ] {
            assert!(Scratch::new(g, bad, &mut pixels).is_none());
            assert!(pixels.iter().all(|&p| p == sentinel));
        }
        assert!(
            Scratch::new(
                Geometry {
                    clip: r(100, 100, 1, 1),
                    ..g
                },
                limits,
                &mut pixels
            )
            .is_none()
        );
        assert!(pixels.iter().all(|&p| p == sentinel));
        assert!(Scratch::new(g, limits, &mut pixels[..167]).is_none());
        assert!(pixels.iter().all(|&p| p == sentinel));
    }

    #[test]
    fn scratch_rejects_each_outside_span_atomically() {
        let (g, mut limits) = example();
        limits.planes = 1;
        let mut pixels = [1; 168];
        let mut plane = Scratch::new(g, limits, &mut pixels).unwrap();
        for (x, y, data) in [
            (-5, -3, &[7][..]),
            (-4, -4, &[7][..]),
            (9, 8, &[7, 8][..]),
            (9, 9, &[7][..]),
            (i32::MIN, 0, &[7][..]),
            (i32::MAX, 0, &[7][..]),
            (0, 0, &[][..]),
        ] {
            assert!(!plane.replace_span(x, y, data), "{x},{y}");
        }
        assert_eq!(pixels, [0; 168]);
    }

    #[test]
    fn outside_ink_remains_captured_and_output_clip_is_independent() {
        let (g, limits) = example();
        let p = plan(g, limits).unwrap();
        assert_eq!(p.work, g.work);
        assert_eq!(p.visible, r(2, 1, 5, 5));
        assert_eq!(p.visible_in_work, (6, 4));
        assert_eq!((p.row_bytes, p.total_bytes), (56, 1344));
        let p = plan(
            Geometry {
                clip: r(-8, -8, 40, 40),
                ..g
            },
            limits,
        )
        .unwrap();
        assert_eq!(p.visible, r(0, 0, 8, 6));
        assert_eq!(p.visible_in_work, (4, 3));
        let p = plan(
            Geometry {
                clip: r(1, 1, 6, 3),
                ..g
            },
            limits,
        )
        .unwrap();
        assert_eq!(p.visible, r(1, 1, 6, 3));
        assert_eq!(p.visible_in_work, (5, 4));
    }
    #[test]
    fn work_must_contain_ink_and_visible_on_every_edge() {
        let (g, limits) = example();
        for ink in [
            r(-5, -3, 1, 1),
            r(-4, -4, 1, 1),
            r(9, 0, 2, 1),
            r(0, 8, 1, 2),
        ] {
            assert_eq!(plan(Geometry { ink, ..g }, limits), None);
        }
        for work in [
            r(3, -3, 7, 12),
            r(-4, 2, 14, 7),
            r(-4, -3, 10, 12),
            r(-4, -3, 14, 8),
        ] {
            // Use inside ink for the first two, so visible containment alone rejects.
            let ink = r(work.x, work.y, 1, 1);
            assert_eq!(plan(Geometry { work, ink, ..g }, limits), None);
        }
    }
    #[test]
    fn caller_limits_empty_overflow_and_coordinate_edges_fail_closed() {
        let (g, l) = example();
        for limits in [
            Limits { width: 13, ..l },
            Limits { height: 11, ..l },
            Limits { bytes: 1343, ..l },
            Limits {
                bytes_per_pixel: 0,
                ..l
            },
            Limits { planes: 0, ..l },
            Limits {
                bytes_per_pixel: usize::MAX,
                ..l
            },
            Limits {
                planes: usize::MAX,
                ..l
            },
        ] {
            assert_eq!(plan(g, limits), None);
        }
        for invalid in [
            Geometry {
                work: r(0, 0, 0, 1),
                ..g
            },
            Geometry {
                ink: r(0, 0, 1, 0),
                ..g
            },
            Geometry {
                output: r(i32::MAX, 0, 1, 1),
                ..g
            },
            Geometry {
                clip: r(0, i32::MAX, 1, 1),
                ..g
            },
            Geometry {
                clip: r(40, 40, 1, 1),
                ..g
            },
            Geometry {
                surface: (0, 1),
                ..g
            },
            Geometry {
                surface: (i32::MAX as u32 + 1, 1),
                ..g
            },
        ] {
            assert_eq!(plan(invalid, l), None);
        }
        let extreme = Geometry {
            work: r(i32::MIN, 0, u32::MAX, 1),
            ink: r(i32::MIN, 0, 1, 1),
            output: r(0, 0, 1, 1),
            clip: r(0, 0, 1, 1),
            surface: (1, 1),
        };
        let big = Limits {
            width: u32::MAX,
            height: 1,
            bytes_per_pixel: 1,
            planes: 1,
            bytes: usize::MAX,
        };
        if usize::BITS > 32 {
            let p = plan(extreme, big).unwrap();
            assert_eq!(p.visible_in_work, (1 << 31, 0));
        } else {
            assert_eq!(plan(extreme, big), None);
        }
        let unit = Geometry {
            work: r(0, 0, 1, 1),
            ink: r(0, 0, 1, 1),
            output: r(0, 0, 1, 1),
            clip: r(0, 0, 1, 1),
            surface: (1, 1),
        };
        let too_large_plane = Limits {
            bytes_per_pixel: isize::MAX as usize + 1,
            planes: 1,
            bytes: usize::MAX,
            ..l
        };
        assert_eq!(plan(unit, too_large_plane), None);
    }
}
