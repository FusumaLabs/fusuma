//! Opt-in embedded PNG color bitmaps from OpenType CBDT/CBLC or sbix tables.
//! They reuse the color-mask path used by COLR, including the GPU atlas.

use alloc::{vec, vec::Vec};
use fusuma_render::Color;
use skrifa::{
    GlyphId, MetadataProvider,
    bitmap::{BitmapData, BitmapFormat, BitmapStrikes, Origin},
    instance::{LocationRef, Size},
    raw::TableProvider,
};

use super::Mask;

/// Restrict both source and output: dimensions and allocation are attacker-controlled font data.
const SIDE: u32 = 1024;
const PIXELS: usize = SIDE as usize * SIDE as usize;
const PNG_LIMIT: usize = 8 * 1024 * 1024;
/// Bound source table index traversal, including malformed entries skipped by skrifa's iterator.
const STRIKE_INDICES: usize = 256;
/// Prevent a hostile font from making one glyph decode an unbounded number of bad strikes.
const STRIKE_ATTEMPTS: usize = 16;

/// The byte extent computed by read-fonts for the sbix or CBLC strike array.
fn strike_table_extent(count: u32, record_bytes: u32) -> u64 {
    8 + u64::from(count) * u64::from(record_bytes)
}

/// Decode a PNG strike. Unknown formats, malformed data or resource-limit failures fall back to outlines.
fn decode(data: &[u8], w: u32, h: u32) -> Option<Vec<[u8; 4]>> {
    if w == 0 || h == 0 || w > SIDE || h > SIDE || data.len() > PNG_LIMIT {
        return None;
    }
    // Reject malformed or inconsistent dimensions before asking PNG to allocate or parse chunks.
    let header = data.get(..24)?;
    if &header[..16] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"
        || u32::from_be_bytes(header[16..20].try_into().ok()?) != w
        || u32::from_be_bytes(header[20..24].try_into().ok()?) != h
    {
        return None;
    }
    let mut dec =
        png::Decoder::new_with_limits(std::io::Cursor::new(data), png::Limits { bytes: PNG_LIMIT });
    dec.set_transformations(png::Transformations::normalize_to_color8());
    // These optional chunks do not affect sample values and can contain compressed metadata.
    dec.set_ignore_text_chunk(true);
    dec.set_ignore_iccp_chunk(true);
    let mut reader = dec.read_info().ok()?;
    if reader.info().width != w || reader.info().height != h {
        return None;
    }
    let len = reader.output_buffer_size()?;
    if len > PIXELS * 4 {
        return None;
    }
    let mut bytes = vec![0; len];
    let info = reader.next_frame(&mut bytes).ok()?;
    // APNG can provide a sub-frame smaller than the canvas. We do not assemble animation frames.
    if info.width != w || info.height != h || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let bytes = bytes.get(..info.buffer_size())?;
    let mut out = Vec::with_capacity((w as usize).checked_mul(h as usize)?);
    match info.color_type {
        png::ColorType::Rgba => out.extend(bytes.as_chunks::<4>().0.iter().copied()),
        png::ColorType::Rgb => out.extend(
            bytes
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| [p[0], p[1], p[2], 255]),
        ),
        png::ColorType::GrayscaleAlpha => out.extend(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| [p[0], p[0], p[0], p[1]]),
        ),
        png::ColorType::Grayscale => out.extend(bytes.iter().map(|&v| [v, v, v, 255])),
        png::ColorType::Indexed => return None,
    }
    (out.len() == (w as usize).checked_mul(h as usize)?).then_some(out)
}

/// The `id`'s best PNG strike, or no bitmap when unsupported. COLR is tried by the caller first.
pub(super) fn paint(font: &fusuma_text::FontData, id: u32, size: f32, sub: u8) -> Option<Mask> {
    if !size.is_finite() || size <= 0.0 {
        return None;
    }
    let face = skrifa::FontRef::from_index(font.data.data(), font.index).ok()?;
    // Try both independent formats: a malformed/missing sbix glyph must not hide a valid CBDT glyph.
    for format in [BitmapFormat::Sbix, BitmapFormat::Cbdt] {
        // read-fonts 0.46 computes `8 + count.saturating_mul(record_size)` in usize.
        // Guard its final addition before asking it for the array, especially on wasm32.
        let extent = match format {
            BitmapFormat::Sbix => face
                .sbix()
                .ok()
                .map(|t| strike_table_extent(t.num_strikes(), 4)),
            BitmapFormat::Cbdt => face
                .cblc()
                .ok()
                .map(|t| strike_table_extent(t.num_sizes(), 48)),
            _ => None,
        };
        if extent.is_none_or(|bytes| bytes > usize::MAX as u64) {
            continue;
        }
        let Some(strikes) = BitmapStrikes::with_format(&face, format) else {
            continue;
        };
        // Apple Color Emoji uses a compatibility offset instead of normal sbix outer bearings,
        // matching the reference renderer and common platform shaping behavior.
        let apple_emoji = format == BitmapFormat::Sbix
            && face
                .localized_strings(skrifa::string::StringId::POSTSCRIPT_NAME)
                .any(|name| name.chars().eq("AppleColorEmoji".chars()));
        // Prefer exact/nearest larger, then nearest smaller. A broken or unsupported best strike
        // must not hide a usable one within the bounded prefix; tie-break by original index.
        let indices = strikes.len().min(STRIKE_INDICES);
        let mut after = None;
        for _ in 0..STRIKE_ATTEMPTS {
            let mut selected = None;
            for index in 0..indices {
                let Some(strike) = strikes.get(index) else {
                    continue;
                };
                let ppem = strike.ppem();
                if !ppem.is_finite() || ppem <= 0.0 {
                    continue;
                }
                let larger = ppem >= size;
                // Positive finite f32 bit patterns have the same ordering as their values.
                let key = (
                    u8::from(!larger),
                    if larger {
                        ppem.to_bits()
                    } else {
                        u32::MAX - ppem.to_bits()
                    },
                    index,
                );
                if after.is_some_and(|previous| key <= previous) {
                    continue;
                }
                let Some(glyph) = strike.get(GlyphId::new(id)) else {
                    continue;
                };
                if selected.as_ref().is_none_or(|(best, _)| key < *best) {
                    selected = Some((key, glyph));
                }
            }
            let Some((key, glyph)) = selected else { break };
            after = Some(key);
            let BitmapData::Png(data) = glyph.data else {
                continue;
            };
            let Some(src) = decode(data, glyph.width, glyph.height) else {
                continue;
            };
            let (sx, sy) = (size / glyph.ppem_x, size / glyph.ppem_y);
            let upem = face
                .metrics(Size::unscaled(), LocationRef::default())
                .units_per_em;
            if upem == 0 || !sx.is_finite() || !sy.is_finite() || sx <= 0.0 || sy <= 0.0 {
                continue;
            }
            let (outer_x, outer_y) = if apple_emoji {
                (0.0, size / 8.0)
            } else {
                (
                    glyph.bearing_x * size / f32::from(upem),
                    -glyph.bearing_y * size / f32::from(upem),
                )
            };
            let x = outer_x + glyph.inner_bearing_x * sx + f32::from(sub) / 16.0;
            let bottom = outer_y - glyph.inner_bearing_y * sy;
            let y = if glyph.placement_origin == Origin::BottomLeft {
                bottom - glyph.height as f32 * sy
            } else {
                bottom
            };
            if !x.is_finite() || !y.is_finite() || x.abs() > 32768.0 || y.abs() > 32768.0 {
                continue;
            }
            let (image_w, image_h) = (glyph.width as f32 * sx, glyph.height as f32 * sy);
            if !image_w.is_finite()
                || !image_h.is_finite()
                || image_w > SIDE as f32
                || image_h > SIDE as f32
            {
                continue;
            }
            let (left, top) = (x.floor() as i32, y.floor() as i32);
            let (right, end) = ((x + image_w).ceil() as i32, (y + image_h).ceil() as i32);
            let (w, h) = ((right - left) as u32, (end - top) as u32);
            if w == 0 || h == 0 || w > SIDE || h > SIDE {
                continue;
            }
            let mut alpha = Vec::with_capacity(w as usize * h as usize);
            let mut colors = Vec::with_capacity(w as usize * h as usize);
            // Bilinear sampling in premultiplied space; transparent samples outside the image avoid color fringes.
            for dy in 0..h {
                for dx in 0..w {
                    let fx = (left as f32 + dx as f32 + 0.5 - x) / sx - 0.5;
                    let fy = (top as f32 + dy as f32 + 0.5 - y) / sy - 0.5;
                    let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
                    let (tx, ty) = (fx - ix as f32, fy - iy as f32);
                    let mut rgba = [0.0f32; 4];
                    for (ox, oy, weight) in [
                        (0, 0, (1.0 - tx) * (1.0 - ty)),
                        (1, 0, tx * (1.0 - ty)),
                        (0, 1, (1.0 - tx) * ty),
                        (1, 1, tx * ty),
                    ] {
                        let (px, py) = (ix + ox, iy + oy);
                        if px < 0 || py < 0 || px >= glyph.width as i32 || py >= glyph.height as i32
                        {
                            continue;
                        }
                        let pixel = src[py as usize * glyph.width as usize + px as usize];
                        let a = f32::from(pixel[3]) * weight;
                        rgba[3] += a;
                        for c in 0..3 {
                            rgba[c] += f32::from(pixel[c]) * a;
                        }
                    }
                    let a = rgba[3].round().clamp(0.0, 255.0) as u8;
                    let channel = |c: usize| {
                        if rgba[3] > 0.0 {
                            (rgba[c] / rgba[3]).round().clamp(0.0, 255.0) as u8
                        } else {
                            0
                        }
                    };
                    alpha.push(a);
                    colors.push(Color::rgb(channel(0), channel(1), channel(2)));
                }
            }
            return Some(Mask {
                left,
                top,
                w,
                h,
                alpha,
                colors,
                serial: 0,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use alloc::boxed::Box;

    /// Diagnostic only: contrasts layout identity, decoded source and output mask for both independent formats.
    #[test]
    #[ignore = "ENG-13 quality-audit diagnosis; run explicitly with --nocapture"]
    fn diagnose_bitmap_audit_layout_decode_and_masks() {
        for (name, data, format) in [
            (
                "CBDT",
                include_bytes!("../../../tests/fonts/bitmap_cbdt.ttf").as_slice(),
                BitmapFormat::Cbdt,
            ),
            (
                "sbix",
                include_bytes!("../../../tests/fonts/bitmap_sbix.ttf").as_slice(),
                BitmapFormat::Sbix,
            ),
        ] {
            let mut glyphs = super::super::Glyphs::default();
            let added = glyphs.add_fallback(data);
            let layout = glyphs.with(|engine| {
                engine
                    .layout("\u{f0100}", fusuma_render::Font::Sans, 32)
                    .map(|laid| {
                        laid.runs
                            .iter()
                            .map(|run| (run.font.clone(), run.size, run.glyphs.clone()))
                            .collect::<Vec<_>>()
                    })
            });
            std::eprintln!(
                "{name}: fallback added={added}, layout={}",
                layout.is_some()
            );
            let Some(runs) = layout else { continue };
            for (font, size, positioned) in runs {
                std::eprintln!(
                    "{name}: selected expected font={}, ppem={size}, glyphs={positioned:?}",
                    font.data.data() == data
                );
                for g in positioned {
                    let Some(face) = skrifa::FontRef::from_index(font.data.data(), font.index).ok()
                    else {
                        continue;
                    };
                    let Some(strikes) = BitmapStrikes::with_format(&face, format) else {
                        std::eprintln!("{name}: requested bitmap table missing");
                        continue;
                    };
                    let Some(glyph) = strikes.glyph_for_size(Size::new(size), GlyphId::new(g.id))
                    else {
                        std::eprintln!("{name}: selected strike has no glyph {}", g.id);
                        continue;
                    };
                    let BitmapData::Png(bytes) = glyph.data else {
                        std::eprintln!("{name}: selected data is not PNG");
                        continue;
                    };
                    std::eprintln!(
                        "{name}: strike ppem=({}, {}), dimensions=({}, {}), bearings=({}, {}, {}, {}), decoded={:?}",
                        glyph.ppem_x,
                        glyph.ppem_y,
                        glyph.width,
                        glyph.height,
                        glyph.bearing_x,
                        glyph.bearing_y,
                        glyph.inner_bearing_x,
                        glyph.inner_bearing_y,
                        decode(bytes, glyph.width, glyph.height)
                    );
                    let (_, sub, _) = super::super::snap(8.0 + g.x, 8.0 + g.y);
                    match paint(&font, g.id, size, sub) {
                        Some(mask) => std::eprintln!(
                            "{name}: sub={sub}, mask left={} top={} size={}x{}, alpha={:?}, colors={:?}",
                            mask.left,
                            mask.top,
                            mask.w,
                            mask.h,
                            mask.alpha,
                            mask.colors
                        ),
                        None => {
                            std::eprintln!("{name}: bitmap paint returned None (outline fallback)")
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn regression_fixture_strike_png_dimensions_alpha_and_channels_are_exact() {
        use skrifa::{
            GlyphId,
            bitmap::{BitmapData, BitmapFormat, BitmapStrikes},
            instance::Size,
        };
        for (font, format) in [
            (
                include_bytes!("../../../tests/fonts/bitmap_cbdt.ttf").as_slice(),
                BitmapFormat::Cbdt,
            ),
            (
                include_bytes!("../../../tests/fonts/bitmap_sbix.ttf").as_slice(),
                BitmapFormat::Sbix,
            ),
        ] {
            let face = skrifa::FontRef::new(font).unwrap();
            let strikes = BitmapStrikes::with_format(&face, format).unwrap();
            let glyph = strikes
                .glyph_for_size(Size::new(16.0), GlyphId::new(8))
                .unwrap();
            assert_eq!((glyph.width, glyph.height), (2, 2));
            let BitmapData::Png(data) = glyph.data else {
                panic!("expected PNG strike")
            };
            assert_eq!(
                decode(data, 2, 2).unwrap(),
                [
                    [255, 0, 0, 255],
                    [0, 255, 0, 128],
                    [0, 0, 255, 0],
                    [0, 0, 255, 255],
                ]
            );
            assert!(decode(data, 1, 2).is_none());
            assert!(decode(&data[..data.len() / 2], 2, 2).is_none());
        }
    }

    #[test]
    fn regression_block_fixture_decodes_every_texel_exactly() {
        for (font, format) in [
            (
                include_bytes!("../../../tests/fonts/blocks_cbdt.ttf").as_slice(),
                BitmapFormat::Cbdt,
            ),
            (
                include_bytes!("../../../tests/fonts/blocks_sbix.ttf").as_slice(),
                BitmapFormat::Sbix,
            ),
        ] {
            let face = skrifa::FontRef::new(font).unwrap();
            let glyph = BitmapStrikes::with_format(&face, format)
                .unwrap()
                .glyph_for_size(Size::new(16.0), GlyphId::new(8))
                .unwrap();
            assert_eq!((glyph.width, glyph.height), (8, 8));
            let BitmapData::Png(data) = glyph.data else {
                panic!("expected PNG strike")
            };
            let pixels = decode(data, 8, 8).unwrap();
            for y in 0..8 {
                for x in 0..8 {
                    let expected = match (x < 4, y < 4) {
                        (true, true) => [255, 0, 0, 255],
                        (false, true) => [0, 255, 0, 128],
                        (true, false) => [0, 0, 255, 0],
                        (false, false) => [0, 0, 255, 255],
                    };
                    assert_eq!(pixels[y * 8 + x], expected, "texel {x},{y}");
                }
            }
        }
    }

    #[test]
    fn regression_original_two_by_two_strikes_keep_bilinear_alpha_and_color() {
        // Independent expected mask values were cross-checked against the 50780629827
        // CPU diagnostic. Tolerance 1 is for floating-point rounding across platforms.
        for (data, origin, expected_alpha, samples) in [
            (
                include_bytes!("../../../tests/fonts/bitmap_cbdt.ttf").as_slice(),
                (0, -4),
                [
                    78, 78, 48, 19, 202, 201, 125, 48, 83, 144, 201, 78, 0, 83, 202, 78,
                ],
                [
                    (0, [255, 0, 0]),
                    (5, [190, 65, 0]),
                    (9, [109, 38, 109]),
                    (10, [0, 65, 190]),
                    (14, [0, 0, 255]),
                ],
            ),
            (
                include_bytes!("../../../tests/fonts/bitmap_sbix.ttf").as_slice(),
                (2, -10),
                [
                    79, 190, 132, 74, 68, 164, 170, 134, 4, 14, 159, 193, 0, 2, 69, 85,
                ],
                [
                    (0, [255, 0, 0]),
                    (1, [253, 2, 0]),
                    (6, [93, 77, 85]),
                    (10, [6, 5, 244]),
                    (14, [0, 0, 255]),
                ],
            ),
        ] {
            let mut glyphs = super::super::Glyphs::default();
            assert!(glyphs.add_fallback(data));
            let (font, id, size) = glyphs.with(|engine| {
                let laid = engine
                    .layout("\u{f0100}", fusuma_render::Font::Sans, 32)
                    .unwrap();
                let run = laid
                    .runs
                    .iter()
                    .find(|r| r.font.data.data() == data)
                    .unwrap();
                (run.font.clone(), run.glyphs[0].id, run.size)
            });
            let mask = paint(&font, id, size, 0).expect("the original PNG must rasterize");
            assert_eq!(
                (mask.left, mask.top, mask.w, mask.h),
                (origin.0, origin.1, 4, 4)
            );
            assert_eq!(mask.alpha.len(), expected_alpha.len());
            for (index, (&actual, &expected)) in mask.alpha.iter().zip(&expected_alpha).enumerate()
            {
                assert!(
                    actual.abs_diff(expected) <= 1,
                    "alpha at {index}: {actual} != {expected}"
                );
            }
            assert_eq!(mask.colors.len(), 16);
            for (index, expected) in samples {
                let color = mask.colors[index];
                for (actual, expected) in [color.r, color.g, color.b].into_iter().zip(expected) {
                    assert!(
                        actual.abs_diff(expected) <= 1,
                        "colour at {index}: {actual} != {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn regression_invalid_nearest_strike_uses_the_next_best_png_strike() {
        let data = include_bytes!("../../../tests/fonts/fallback_sbix.ttf");
        let face = skrifa::FontRef::new(data).unwrap();
        let strikes = BitmapStrikes::with_format(&face, BitmapFormat::Sbix).unwrap();
        let first = strikes
            .glyph_for_size(Size::new(16.0), GlyphId::new(8))
            .unwrap();
        let BitmapData::Png(first_data) = first.data else {
            panic!("expected PNG")
        };
        assert!(decode(first_data, first.width, first.height).is_none());
        let mut glyphs = super::super::Glyphs::default();
        assert!(glyphs.add_fallback(data));
        let (font, id) = glyphs.with(|engine| {
            let laid = engine
                .layout("\u{f0100}", fusuma_render::Font::Sans, 16)
                .unwrap();
            let run = laid
                .runs
                .iter()
                .find(|r| r.font.data.data() == data)
                .unwrap();
            (run.font.clone(), run.glyphs[0].id)
        });
        let mask = paint(&font, id, 16.0, 0).expect("valid 32 ppem fallback strike");
        assert!(mask.w > 0 && mask.h > 0);
        assert!(mask.alpha.iter().any(|&a| a > 0));
        assert!(!mask.colors.is_empty());
    }

    #[test]
    fn regression_apple_sbix_uses_compatibility_bearings_but_cbdt_does_not() {
        // Rename only the PostScript names in our synthetic fixture in memory; no Apple font is used.
        fn apple_name(source: &[u8]) -> &'static [u8] {
            let mut font = source.to_vec();
            let u16_at = |bytes: &[u8], at: usize| {
                u16::from_be_bytes(bytes[at..at + 2].try_into().unwrap()) as usize
            };
            let u32_at = |bytes: &[u8], at: usize| {
                u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
            };
            let count = u16_at(&font, 4);
            let record = (0..count)
                .map(|i| 12 + i * 16)
                .find(|&at| &font[at..at + 4] == b"name")
                .unwrap();
            let base = u32_at(&font, record + 8);
            let name_count = u16_at(&font, base + 2);
            let strings = base + u16_at(&font, base + 4);
            let mut changed = 0;
            for i in 0..name_count {
                let name = base + 6 + i * 12;
                if u16_at(&font, name + 6) != 6 {
                    continue;
                }
                let platform = u16_at(&font, name);
                let replacement: Vec<u8> = if platform == 3 {
                    "AppleColorEmoji"
                        .encode_utf16()
                        .flat_map(u16::to_be_bytes)
                        .collect()
                } else {
                    b"AppleColorEmoji".to_vec()
                };
                let previous_len = u16_at(&font, name + 8);
                assert!(replacement.len() <= previous_len);
                let at = strings + u16_at(&font, name + 10);
                font[at..at + replacement.len()].copy_from_slice(&replacement);
                font[name + 8..name + 10]
                    .copy_from_slice(&(replacement.len() as u16).to_be_bytes());
                changed += 1;
            }
            assert!(changed > 0);
            Box::leak(font.into_boxed_slice())
        }
        fn placed(data: &'static [u8]) -> Mask {
            let mut glyphs = super::super::Glyphs::default();
            assert!(glyphs.add_fallback(data));
            let (font, id) = glyphs.with(|engine| {
                let laid = engine
                    .layout("\u{f0100}", fusuma_render::Font::Sans, 16)
                    .unwrap();
                let run = laid
                    .runs
                    .iter()
                    .find(|r| r.font.data.data() == data)
                    .unwrap();
                (run.font.clone(), run.glyphs[0].id)
            });
            paint(&font, id, 16.0, 0).unwrap()
        }
        let sbix = include_bytes!("../../../tests/fonts/bitmap_sbix.ttf");
        let normal = placed(sbix);
        let apple = placed(apple_name(sbix));
        assert_eq!((normal.left, normal.top), (1, -6));
        assert_eq!((apple.left, apple.top), (0, 0));
        let cbdt = include_bytes!("../../../tests/fonts/bitmap_cbdt.ttf");
        let normal = placed(cbdt);
        let renamed = placed(apple_name(cbdt));
        assert_eq!((normal.left, normal.top), (renamed.left, renamed.top));
        assert_eq!(normal.alpha, renamed.alpha);
        assert_eq!(normal.colors, renamed.colors);
    }

    #[test]
    fn regression_bad_strike_retries_stop_at_the_documented_limit() {
        fn make_font(bad: usize) -> &'static [u8] {
            let mut font = include_bytes!("../../../tests/fonts/fallback_sbix.ttf").to_vec();
            let be32 = |bytes: &[u8], at: usize| {
                u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
            };
            let count = u16::from_be_bytes(font[4..6].try_into().unwrap()) as usize;
            let record = (0..count)
                .map(|i| 12 + i * 16)
                .find(|&at| &font[at..at + 4] == b"sbix")
                .unwrap();
            let base = be32(&font, record + 8);
            let len = be32(&font, record + 12);
            let start_bad = base + be32(&font, base + 8);
            let start_good = base + be32(&font, base + 12);
            let bad_strike = font[start_bad..start_good].to_vec();
            let good_strike = font[start_good..base + len].to_vec();
            let n = bad + 1;
            let mut table = font[base..base + 4].to_vec();
            table.extend_from_slice(&(n as u32).to_be_bytes());
            let mut offset = 8 + 4 * n;
            for i in 0..n {
                table.extend_from_slice(&(offset as u32).to_be_bytes());
                offset += if i < bad {
                    bad_strike.len()
                } else {
                    good_strike.len()
                };
            }
            for i in 0..bad {
                let mut strike = bad_strike.clone();
                strike[..2].copy_from_slice(&(16 + i as u16).to_be_bytes());
                table.extend_from_slice(&strike);
            }
            table.extend_from_slice(&good_strike);
            let padded = font.len().next_multiple_of(4);
            font.resize(padded, 0);
            font[record + 8..record + 12].copy_from_slice(&(padded as u32).to_be_bytes());
            font[record + 12..record + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
            font.extend_from_slice(&table);
            Box::leak(font.into_boxed_slice())
        }
        for (bad, expected) in [(STRIKE_ATTEMPTS - 1, true), (STRIKE_ATTEMPTS, false)] {
            let data = make_font(bad);
            let mut glyphs = super::super::Glyphs::default();
            assert!(glyphs.add_fallback(data));
            let (font, id) = glyphs.with(|engine| {
                let laid = engine
                    .layout("\u{f0100}", fusuma_render::Font::Sans, 16)
                    .unwrap();
                let run = laid
                    .runs
                    .iter()
                    .find(|r| r.font.data.data() == data)
                    .unwrap();
                (run.font.clone(), run.glyphs[0].id)
            });
            assert_eq!(
                paint(&font, id, 16.0, 0).is_some(),
                expected,
                "{bad} bad strikes"
            );
        }
    }

    #[test]
    fn regression_strike_index_limit_counts_malformed_offsets() {
        fn make_font(bad_offsets: usize) -> Vec<u8> {
            let mut font = include_bytes!("../../../tests/fonts/fallback_sbix.ttf").to_vec();
            let be32 = |bytes: &[u8], at: usize| {
                u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
            };
            let count = u16::from_be_bytes(font[4..6].try_into().unwrap()) as usize;
            let record = (0..count)
                .map(|i| 12 + i * 16)
                .find(|&at| &font[at..at + 4] == b"sbix")
                .unwrap();
            let base = be32(&font, record + 8);
            let len = be32(&font, record + 12);
            let good_start = base + be32(&font, base + 12);
            let good = font[good_start..base + len].to_vec();
            let mut table = font[base..base + 4].to_vec();
            table.extend_from_slice(&((bad_offsets + 1) as u32).to_be_bytes());
            for _ in 0..bad_offsets {
                table.extend_from_slice(&u32::MAX.to_be_bytes());
            }
            table.extend_from_slice(&((8 + 4 * (bad_offsets + 1)) as u32).to_be_bytes());
            table.extend_from_slice(&good);
            let padded = font.len().next_multiple_of(4);
            font.resize(padded, 0);
            font[record + 8..record + 12].copy_from_slice(&(padded as u32).to_be_bytes());
            font[record + 12..record + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
            font.extend_from_slice(&table);
            font
        }
        for (bad_offsets, expected) in [(STRIKE_INDICES - 1, true), (STRIKE_INDICES, false)] {
            let data = make_font(bad_offsets);
            let face = skrifa::FontRef::new(&data).unwrap();
            let strikes = BitmapStrikes::with_format(&face, BitmapFormat::Sbix).unwrap();
            assert_eq!(strikes.len(), bad_offsets + 1);
            assert!(strikes.get(bad_offsets - 1).is_none());
            assert!(strikes.get(bad_offsets).is_some());
            let font = fusuma_text::FontData::new(data.into(), 0);
            assert_eq!(
                paint(&font, 8, 16.0, 0).is_some(),
                expected,
                "{bad_offsets} malformed offsets"
            );
        }
    }

    #[test]
    fn regression_last_inspected_sbix_strike_outranks_smaller_and_invalid_falls_back() {
        fn be32(bytes: &[u8], at: usize) -> usize {
            u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
        }
        fn sbix_record(font: &[u8]) -> usize {
            let count = u16::from_be_bytes(font[4..6].try_into().unwrap()) as usize;
            (0..count)
                .map(|i| 12 + i * 16)
                .find(|&at| &font[at..at + 4] == b"sbix")
                .unwrap()
        }
        fn strike(font: &[u8], ppem: u16) -> Vec<u8> {
            let record = sbix_record(font);
            let base = be32(font, record + 8);
            let len = be32(font, record + 12);
            assert_eq!(be32(font, base + 4), 1);
            let start = base + be32(font, base + 8);
            let mut result = font[start..base + len].to_vec();
            result[..2].copy_from_slice(&ppem.to_be_bytes());
            result
        }
        fn font_with_strikes(entries: &[Option<&[u8]>]) -> fusuma_text::FontData {
            let mut font = include_bytes!("../../../tests/fonts/bitmap_sbix.ttf").to_vec();
            let record = sbix_record(&font);
            let base = be32(&font, record + 8);
            let mut table = font[base..base + 4].to_vec();
            table.extend_from_slice(&(entries.len() as u32).to_be_bytes());
            let mut offset = 8 + entries.len() * 4;
            for entry in entries {
                let value = if let Some(bytes) = entry {
                    let start = offset;
                    offset += bytes.len();
                    start as u32
                } else {
                    u32::MAX
                };
                table.extend_from_slice(&value.to_be_bytes());
            }
            for bytes in entries.iter().flatten() {
                table.extend_from_slice(bytes);
            }
            let padded = font.len().next_multiple_of(4);
            font.resize(padded, 0);
            font[record + 8..record + 12].copy_from_slice(&(padded as u32).to_be_bytes());
            font[record + 12..record + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
            font.extend_from_slice(&table);
            fusuma_text::FontData::new(font.into(), 0)
        }
        fn sample(font: &fusuma_text::FontData) -> Mask {
            let mask = paint(font, 8, 16.0, 0).expect("must select a valid PNG strike");
            assert!(mask.alpha.iter().any(|&a| a > 0));
            assert!(!mask.colors.is_empty());
            mask
        }
        fn assert_same(actual: &Mask, expected: &Mask) {
            assert_eq!(
                (actual.left, actual.top, actual.w, actual.h),
                (expected.left, expected.top, expected.w, expected.h)
            );
            assert_eq!(actual.alpha, expected.alpha);
            assert_eq!(actual.colors, expected.colors);
        }

        let small = strike(include_bytes!("../../../tests/fonts/bitmap_sbix.ttf"), 8);
        let large = strike(include_bytes!("../../../tests/fonts/blocks_sbix.ttf"), 32);
        let small_font = font_with_strikes(&[Some(&small)]);
        let large_font = font_with_strikes(&[Some(&large)]);
        for (font, size, width, height, first_pixel) in [
            (&small_font, 8.0, 2, 2, [255, 0, 0, 255]),
            (&large_font, 32.0, 8, 8, [255, 0, 0, 255]),
        ] {
            let face = skrifa::FontRef::new(font.data.data()).unwrap();
            let strikes = BitmapStrikes::with_format(&face, BitmapFormat::Sbix).unwrap();
            let source = strikes.get(0).unwrap().get(GlyphId::new(8)).unwrap();
            assert_eq!(
                (source.ppem_y, source.width, source.height),
                (size, width, height)
            );
            let BitmapData::Png(png) = source.data else {
                panic!("expected PNG")
            };
            assert_eq!(decode(png, width, height).unwrap()[0], first_pixel);
        }
        let smaller = sample(&small_font);
        let larger = sample(&large_font);
        assert_ne!(
            smaller.alpha, larger.alpha,
            "controls must identify different strikes"
        );

        let mut corrupt = large.clone();
        let png = corrupt
            .windows(8)
            .position(|w| w == b"\x89PNG\r\n\x1a\n")
            .unwrap();
        corrupt[png] = 0;
        for (index, bad_png, expected) in [
            (STRIKE_INDICES - 1, false, &larger),
            (STRIKE_INDICES, false, &smaller),
            (STRIKE_INDICES - 1, true, &smaller),
        ] {
            let mut entries = vec![None; index + 1];
            entries[0] = Some(small.as_slice());
            entries[index] = Some(if bad_png {
                corrupt.as_slice()
            } else {
                large.as_slice()
            });
            let font = font_with_strikes(&entries);
            let face = skrifa::FontRef::new(font.data.data()).unwrap();
            let strikes = BitmapStrikes::with_format(&face, BitmapFormat::Sbix).unwrap();
            assert_eq!(strikes.len(), index + 1);
            assert!(strikes.get(1).is_none());
            let candidate = strikes.get(index).unwrap();
            assert_eq!(candidate.ppem(), 32.0);
            let glyph = candidate.get(GlyphId::new(8)).unwrap();
            assert_eq!((glyph.width, glyph.height), (8, 8));
            let BitmapData::Png(png) = glyph.data else {
                panic!("expected PNG")
            };
            assert_eq!(decode(png, 8, 8).is_some(), !bad_png);
            let mask = sample(&font);
            assert_same(&mask, expected);
        }
    }

    #[test]
    fn regression_strike_table_extent_preflight_covers_32_bit_overflow() {
        for stride in [4, 48] {
            let last = (u64::from(u32::MAX) - 8) / u64::from(stride);
            assert!(strike_table_extent(last as u32, stride) <= u64::from(u32::MAX));
            assert!(strike_table_extent(last as u32 + 1, stride) > u64::from(u32::MAX));
            assert!(strike_table_extent(u32::MAX, stride) > u64::from(u32::MAX));
        }
    }

    #[test]
    fn regression_impossible_strike_counts_fall_back_without_panicking() {
        for (original, tag) in [
            (
                include_bytes!("../../../tests/fonts/bitmap_sbix.ttf").as_slice(),
                b"sbix",
            ),
            (
                include_bytes!("../../../tests/fonts/bitmap_cbdt.ttf").as_slice(),
                b"CBLC",
            ),
        ] {
            let mut data = original.to_vec();
            let count = u16::from_be_bytes(data[4..6].try_into().unwrap()) as usize;
            let record = (0..count)
                .map(|i| 12 + i * 16)
                .find(|&at| &data[at..at + 4] == tag)
                .unwrap();
            let table =
                u32::from_be_bytes(data[record + 8..record + 12].try_into().unwrap()) as usize;
            data[table + 4..table + 8].copy_from_slice(&u32::MAX.to_be_bytes());
            let font = fusuma_text::FontData::new(data.into(), 0);
            assert!(paint(&font, 8, 16.0, 0).is_none(), "{tag:?}");
        }
    }

    /// This is deliberately separate from ordinary host tests: it must execute on
    /// a real 32-bit process with overflow checks enabled, not merely cross-compile.
    #[test]
    #[ignore = "requires an executable 32-bit target with overflow checks enabled"]
    fn regression_32_bit_strike_extent_guard_on_fixture_fonts() {
        assert_eq!(usize::BITS, 32, "must execute on a 32-bit target");
        let checked = std::panic::catch_unwind(|| {
            core::hint::black_box(usize::MAX) + core::hint::black_box(8usize)
        });
        assert!(checked.is_err(), "overflow checks must be enabled");

        for (original, tag, format) in [
            (
                include_bytes!("../../../tests/fonts/bitmap_sbix.ttf").as_slice(),
                b"sbix",
                BitmapFormat::Sbix,
            ),
            (
                include_bytes!("../../../tests/fonts/bitmap_cbdt.ttf").as_slice(),
                b"CBLC",
                BitmapFormat::Cbdt,
            ),
        ] {
            // Prove the unmodified fixture traverses this format and decodes a
            // coloured glyph before checking the corrupted count's fallback.
            let face = skrifa::FontRef::new(original).unwrap();
            let strikes = BitmapStrikes::with_format(&face, format).unwrap();
            assert!(
                strikes.get(0).unwrap().get(GlyphId::new(8)).is_some(),
                "{tag:?}"
            );
            let font = fusuma_text::FontData::new(original.to_vec().into(), 0);
            let mask = paint(&font, 8, 16.0, 0).expect("valid bitmap fixture");
            assert!(mask.alpha.iter().any(|&a| a > 0), "{tag:?}");
            assert!(!mask.colors.is_empty(), "{tag:?}");

            let mut data = original.to_vec();
            let count = u16::from_be_bytes(data[4..6].try_into().unwrap()) as usize;
            let record = (0..count)
                .map(|i| 12 + i * 16)
                .find(|&at| &data[at..at + 4] == tag)
                .unwrap();
            let table =
                u32::from_be_bytes(data[record + 8..record + 12].try_into().unwrap()) as usize;
            data[table + 4..table + 8].copy_from_slice(&u32::MAX.to_be_bytes());
            let damaged = fusuma_text::FontData::new(data.into(), 0);
            assert!(paint(&damaged, 8, 16.0, 0).is_none(), "{tag:?}");
        }
    }

    #[test]
    fn regression_png_normalization_preserves_all_supported_eight_bit_color_types() {
        fn encoded(kind: png::ColorType, data: &[u8], palette: Option<&[u8]>) -> Vec<u8> {
            let mut out = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut out, 1, 1);
                encoder.set_color(kind);
                encoder.set_depth(png::BitDepth::Eight);
                if let Some(colors) = palette {
                    encoder.set_palette(colors.to_vec());
                }
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(data)
                    .unwrap();
            }
            out
        }
        for (kind, data, palette, expected) in [
            (
                png::ColorType::Rgba,
                &[10, 20, 30, 40][..],
                None,
                [10, 20, 30, 40],
            ),
            (
                png::ColorType::Rgb,
                &[10, 20, 30][..],
                None,
                [10, 20, 30, 255],
            ),
            (
                png::ColorType::GrayscaleAlpha,
                &[10, 40][..],
                None,
                [10, 10, 10, 40],
            ),
            (
                png::ColorType::Grayscale,
                &[10][..],
                None,
                [10, 10, 10, 255],
            ),
            (
                png::ColorType::Indexed,
                &[0][..],
                Some(&[10, 20, 30][..]),
                [10, 20, 30, 255],
            ),
        ] {
            assert_eq!(
                decode(&encoded(kind, data, palette), 1, 1).unwrap(),
                [expected]
            );
        }
    }

    #[test]
    fn regression_bad_or_oversized_bitmap_is_rejected_before_decode() {
        assert!(decode(&[], 2, 2).is_none());
        assert!(decode(b"not a PNG", 0, 0).is_none());
        assert!(decode(b"not a PNG", SIDE + 1, 1).is_none());
        assert!(decode(b"not a PNG", u32::MAX, u32::MAX).is_none());
        assert!(decode(&vec![0; PNG_LIMIT + 1], 1, 1).is_none());
    }
}
