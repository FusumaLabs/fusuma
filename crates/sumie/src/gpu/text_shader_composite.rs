//! Checked CPU composition of a tightly packed straight-alpha shader rectangle.

use crate::cpu::effect_capture::mix_rgba8;
use fusuma_render::shader::ShaderCx;

use super::binding::{Binding, Identity};

/// A pre-clipped rectangle in the shader box and the destination framebuffer.
///
/// Both origins name the same pixel; no shape, transformed clip, or rounded
/// corner is implied. All pixels in the rectangle have full geometric coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompositeRect {
    /// Origin relative to the original shader box.
    pub local: [u32; 2],
    /// Origin in the destination framebuffer.
    pub destination: [u32; 2],
    /// Nonzero width and height in pixels.
    pub size: [u32; 2],
}

/// The source selected for a completed composition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositeSource {
    /// Mapped, tightly packed compute output was consumed.
    Compute,
    /// CPU evaluation supplied the pixels instead.
    CpuFallback,
}

/// Reject stale readback before delegating to the pixel compositor.
pub(super) fn composite_bound(
    identity: &Identity,
    pixels: &mut [u32],
    destination_size: [u32; 2],
    frame: &ShaderCx,
    rect: CompositeRect,
    readback: Option<(&Binding, &[u8])>,
    fallback: impl FnMut(u32, u32) -> u32,
) -> Option<CompositeSource> {
    if let Some((binding, _)) = readback
        && !binding.matches(identity, frame, rect.local, rect.size)
    {
        return None;
    }
    composite_rgba8(
        pixels,
        destination_size,
        [frame.w, frame.h],
        rect,
        readback.map(|(_, bytes)| bytes),
        fallback,
    )
}

/// Blend a pre-clipped rectangular shader output over premultiplied RGBA8.
///
/// `pixels` is the complete, tightly packed destination in premultiplied
/// `0xAARRGGBB` format. If `mapped` is `Some`, it must be the exact, completed
/// output of `TextShaderCompute::readback` for the *same* shader, frame, local
/// origin and size, encoded in little-endian `0xAARRGGBB` words. The caller is
/// responsible for synchronization, source identity, original clip/shape and
/// draw ordering. Pass `None` when dispatch or readback is rejected; `fallback`
/// is evaluated with original shader-local coordinates. It returns straight
/// `0xAARRGGBB` words, just like the compute output.
///
/// This is an explicit CPU framebuffer path, not GPU renderer composition. It
/// supports rectangular full-coverage clips only; use the normal renderer for
/// rounded shapes, antialiasing, transforms or other target formats. A rejected
/// request returns `None` without modifying `pixels` or invoking `fallback`.
#[must_use]
pub(super) fn composite_rgba8(
    pixels: &mut [u32],
    destination_size: [u32; 2],
    frame_size: [u32; 2],
    rect: CompositeRect,
    mapped: Option<&[u8]>,
    mut fallback: impl FnMut(u32, u32) -> u32,
) -> Option<CompositeSource> {
    let [w, h] = rect.size;
    if w == 0 || h == 0 {
        return None;
    }
    for i in 0..2 {
        if rect.local[i].checked_add(rect.size[i])? > frame_size[i]
            || rect.destination[i].checked_add(rect.size[i])? > destination_size[i]
        {
            return None;
        }
    }
    let surface_len =
        usize::try_from(u64::from(destination_size[0]) * u64::from(destination_size[1])).ok()?;
    if pixels.len() != surface_len {
        return None;
    }
    let count = usize::try_from(u64::from(w) * u64::from(h)).ok()?;
    if let Some(bytes) = mapped
        && bytes.len() != count.checked_mul(4)?
    {
        return None;
    }
    let stride = usize::try_from(destination_size[0]).ok()?;
    let (dx, dy) = (
        usize::try_from(rect.destination[0]).ok()?,
        usize::try_from(rect.destination[1]).ok()?,
    );
    let width = usize::try_from(w).ok()?;
    let height = usize::try_from(h).ok()?;
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let straight = if let Some(bytes) = mapped {
                let offset = index * 4;
                u32::from_le_bytes([
                    bytes[offset],
                    bytes[offset + 1],
                    bytes[offset + 2],
                    bytes[offset + 3],
                ])
            } else {
                fallback(rect.local[0] + x as u32, rect.local[1] + y as u32)
            };
            // Sumie's CPU shader packs RGB as opaque and uses shader alpha as
            // geometric coverage, avoiding double premultiplication and rounding.
            let opaque = straight | 0xff00_0000;
            let dst = (dy + y) * stride + dx + x;
            pixels[dst] = mix_rgba8(pixels[dst], opaque, (straight >> 24) as u8);
        }
    }
    Some(if mapped.is_some() {
        CompositeSource::Compute
    } else {
        CompositeSource::CpuFallback
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn bound_composition_rejects_stale_results_before_any_paint_or_fallback() {
        let identity = Identity::new();
        let other = Identity::new();
        let frame = ShaderCx {
            w: 8,
            h: 6,
            time_ms: 3,
            params: [1, 2, 3, 4],
        };
        let rect = CompositeRect {
            local: [2, 1],
            destination: [1, 1],
            size: [2, 2],
        };
        let binding = Binding::new(&identity, &frame, rect.local, rect.size);
        let bytes = [0xffu8; 16];
        let mut pixels = [0xff12_3456; 20];
        for (owner, cx, region) in [
            (&other, frame, rect),
            (
                &identity,
                ShaderCx {
                    time_ms: 4,
                    ..frame
                },
                rect,
            ),
            (
                &identity,
                ShaderCx {
                    params: [1, 2, 3, 5],
                    ..frame
                },
                rect,
            ),
            (
                &identity,
                frame,
                CompositeRect {
                    local: [1, 1],
                    ..rect
                },
            ),
            (
                &identity,
                frame,
                CompositeRect {
                    size: [1, 2],
                    ..rect
                },
            ),
        ] {
            assert_eq!(
                composite_bound(
                    owner,
                    &mut pixels,
                    [5, 4],
                    &cx,
                    region,
                    Some((&binding, &bytes)),
                    |_, _| panic!("mismatch invoked fallback")
                ),
                None
            );
            assert_eq!(pixels, [0xff12_3456; 20]);
        }
        assert_eq!(
            composite_bound(
                &identity,
                &mut pixels,
                [5, 4],
                &frame,
                rect,
                Some((&binding, &bytes)),
                |_, _| panic!("valid readback invoked fallback")
            ),
            Some(CompositeSource::Compute)
        );
        assert_eq!(pixels[6], 0xffff_ffff);
    }

    #[test]
    fn compute_and_fallback_map_local_coordinates_and_alpha() {
        let rect = CompositeRect {
            local: [2, 1],
            destination: [1, 1],
            size: [2, 2],
        };
        let values = [0x8010_8020u32, 0x00ff_ffff, 0xff12_3456, 0x4000_ff80];
        let bytes: Vec<u8> = values.iter().flat_map(|x| x.to_le_bytes()).collect();
        let mut computed = [0xff20_4060; 20];
        let mut fallback = computed;
        assert_eq!(
            composite_rgba8(
                &mut computed,
                [5, 4],
                [8, 6],
                rect,
                Some(&bytes),
                |_, _| panic!("compute calls fallback")
            ),
            Some(CompositeSource::Compute)
        );
        assert_eq!(
            composite_rgba8(&mut fallback, [5, 4], [8, 6], rect, None, |x, y| values
                [((y - 1) * 2 + x - 2) as usize]),
            Some(CompositeSource::CpuFallback)
        );
        assert_eq!(computed, fallback);
        assert_eq!(computed[0], 0xff20_4060);
        assert_eq!(computed[7], 0xff20_4060); // zero alpha
        assert_eq!(computed[11], 0xff12_3456); // opaque
        assert_eq!(computed[6], 0xff18_6040); // independently calculated straight-alpha over opaque
    }

    #[test]
    fn rejects_bad_geometry_and_bytes_atomically() {
        let good = CompositeRect {
            local: [2, 1],
            destination: [1, 1],
            size: [2, 2],
        };
        let mut pixels = [0xff12_3456; 20];
        for rect in [
            CompositeRect {
                local: [u32::MAX, 1],
                ..good
            },
            CompositeRect {
                destination: [4, 1],
                ..good
            },
            CompositeRect {
                size: [0, 2],
                ..good
            },
        ] {
            assert_eq!(
                composite_rgba8(&mut pixels, [5, 4], [8, 6], rect, None, |_, _| panic!(
                    "rejected fallback"
                )),
                None
            );
            assert_eq!(pixels, [0xff12_3456; 20]);
        }
        assert_eq!(
            composite_rgba8(
                &mut pixels,
                [5, 4],
                [8, 6],
                good,
                Some(&[0; 15]),
                |_, _| panic!("rejected bytes")
            ),
            None
        );
        assert_eq!(pixels, [0xff12_3456; 20]);
        assert_eq!(
            composite_rgba8(
                &mut pixels,
                [5, 4],
                [8, 6],
                good,
                Some(&[0; 17]),
                |_, _| panic!("extra bytes")
            ),
            None
        );
        assert_eq!(pixels, [0xff12_3456; 20]);
        assert_eq!(
            composite_rgba8(&mut pixels, [4, 4], [8, 6], good, None, |_, _| panic!(
                "bad surface"
            )),
            None
        );
        assert_eq!(pixels, [0xff12_3456; 20]);
    }
}
