//! Operator-supplied real emoji fonts. Ignored unless explicitly requested; see Q19-EXTERNAL-EMOJI.md.
#![cfg(feature = "bitmap-color")]
#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use fusuma_render::{Affine, Color, Font, Point, Probe, Rect, Renderer, TextStyle};
use std::io::Write;
use std::process::{Command, Stdio};
use sumie::{Embedded, Frame, Frame32};

const W: u16 = 160;
const H: u16 = 96;
const TEXTS: [&str; 3] = ["😀", "🎉", "🔥"];

struct Asset {
    env: &'static str,
    size: usize,
    blob: &'static str,
    tables: &'static [&'static [u8; 4]],
}
const ASSETS: [Asset; 3] = [
    Asset {
        env: "Q19_CBDT_FONT",
        size: 9_891_544,
        blob: "bdbebfd2dfd1c0218b7684c92d99b5d9ff78f96a",
        tables: &[b"CBDT", b"CBLC"],
    },
    Asset {
        env: "Q19_SBIX_FONT",
        size: 9_017_164,
        blob: "2e661a477af4dee62bbeff3ca2e785d6e2a7c2d9",
        tables: &[b"sbix"],
    },
    Asset {
        env: "Q19_COLR_FONT",
        size: 3_038_756,
        blob: "a88cf77a3b73f883f5c9e860ddc9de5f5de32cf0",
        tables: &[b"COLR", b"CPAL"],
    },
];

/// Hash exactly the bytes passed to the renderer, not a path subsequently reopened.
fn git_blob(bytes: &[u8]) -> String {
    let mut child = Command::new("git")
        .args(["hash-object", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("git hash-object required");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(bytes)
        .expect("hash stdin");
    let out = child.wait_with_output().expect("hash process");
    assert!(out.status.success(), "git hash-object failed");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}
fn u16be(data: &[u8], at: usize) -> u16 {
    u16::from_be_bytes(
        data.get(at..at + 2)
            .expect("truncated SFNT")
            .try_into()
            .unwrap(),
    )
}
fn u32be(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(
        data.get(at..at + 4)
            .expect("truncated SFNT")
            .try_into()
            .unwrap(),
    )
}
fn table<'a>(data: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let count = usize::from(u16be(data, 4));
    for i in 0..count {
        let at = 12usize.checked_add(i.checked_mul(16).unwrap()).unwrap();
        let record = data
            .get(at..at.checked_add(16).unwrap())
            .expect("truncated table directory");
        if &record[..4] == tag {
            let start = usize::try_from(u32be(record, 8)).unwrap();
            let len = usize::try_from(u32be(record, 12)).unwrap();
            return Some(
                data.get(start..start.checked_add(len).unwrap())
                    .expect("table outside SFNT"),
            );
        }
    }
    None
}
fn load(asset: &Asset) -> &'static [u8] {
    let path = std::env::var_os(asset.env)
        .unwrap_or_else(|| panic!("{} must name the pinned font", asset.env));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", asset.env));
    assert_eq!(bytes.len(), asset.size, "{} wrong font length", asset.env);
    assert_eq!(git_blob(&bytes), asset.blob, "{} wrong Git blob", asset.env);
    for tag in asset.tables {
        assert!(
            table(&bytes, tag).is_some(),
            "{} missing {tag:?}",
            asset.env
        );
    }
    if asset.env == "Q19_COLR_FONT" {
        assert_eq!(u16be(table(&bytes, b"COLR").unwrap(), 0), 1, "not COLRv1");
    }
    eprintln!(
        "font={} path={:?} bytes={} git_blob={}",
        asset.env,
        path,
        bytes.len(),
        asset.blob
    );
    Box::leak(bytes.into_boxed_slice())
}

type Cpu = Embedded<Frame32<Vec<u32>>, Vec<u32>>;
fn cpu(font: &'static [u8]) -> Cpu {
    let n = usize::from(W) * usize::from(H);
    let mut r = Embedded::with_layers(Frame32::new(W, H, vec![0; n]).unwrap(), vec![0; n]);
    r.set_run_time_text(true);
    assert!(r.add_fallback_font(font));
    r.clear(Color::WHITE).unwrap();
    r
}
fn shape(font: &'static [u8], text: &str, size: u32) {
    let mut engine = fusuma_text::TextEngine::new();
    assert!(engine.add_fallback(font));
    let laid = engine
        .layout(text, Font::Sans, size)
        .expect("runtime text required");
    let matched: Vec<_> = laid
        .runs
        .iter()
        .filter(|run| run.font.data.data() == font)
        .collect();
    assert!(
        !matched.is_empty(),
        "the supplied font was not selected for {text:?}"
    );
    if text == "A😀B" {
        assert!(
            laid.runs
                .iter()
                .any(|run| run.font.data.data() != font && !run.glyphs.is_empty()),
            "mixed text must also use the primary font"
        );
    }
    for run in matched {
        assert!(!run.glyphs.is_empty());
        assert!(
            run.glyphs.iter().all(|glyph| glyph.id != 0),
            "notdef in selected font"
        );
        eprintln!(
            "text={text:?} face={} ppem={} glyphs={:?} advance={:?}",
            run.font.index, run.size, run.glyphs, laid.size
        );
    }
}
fn paint<R: Renderer>(r: &mut R, text: &str, size: u32, clip: Rect, transformed: bool) {
    r.save().unwrap();
    r.clip(clip).unwrap();
    if transformed {
        assert!(r.transform(Affine::scale(1.25, 1.25)).unwrap());
    }
    r.draw_text(text, Point::new(8, 8), &TextStyle::new(size, Color::BLACK))
        .unwrap();
    r.restore().unwrap();
}
fn pixels(p: &impl Probe) -> Vec<Color> {
    (0..i32::from(H))
        .flat_map(|y| (0..i32::from(W)).map(move |x| p.pixel(x, y).unwrap()))
        .collect()
}
fn color_witness(px: &[Color], text: &str) {
    let mut colors = std::collections::BTreeSet::new();
    for p in px {
        if p.r
            .abs_diff(p.g)
            .max(p.r.abs_diff(p.b))
            .max(p.g.abs_diff(p.b))
            >= 25
        {
            colors.insert((p.r / 16, p.g / 16, p.b / 16));
        }
    }
    assert!(
        colors.len() >= 3,
        "{text:?}: expected multiple chromatic output colors, got {}",
        colors.len()
    );
}

#[test]
#[ignore = "Q19: requires three pinned external fonts; see Q19-EXTERNAL-EMOJI.md"]
fn external_emoji_cpu() {
    for asset in &ASSETS {
        let font = load(asset);
        for text in TEXTS {
            for size in [32, 64] {
                shape(font, text, size);
                let mut whole = cpu(font);
                paint(
                    &mut whole,
                    text,
                    size,
                    Rect::new(0, 0, u32::from(W), u32::from(H)),
                    false,
                );
                let reference = pixels(&whole);
                color_witness(&reference, text);
                let mut strips = cpu(font);
                for x in (0..u32::from(W)).step_by(13) {
                    paint(
                        &mut strips,
                        text,
                        size,
                        Rect::new(x as i32, 0, 13, u32::from(H)),
                        false,
                    );
                }
                assert_eq!(
                    reference,
                    pixels(&strips),
                    "strip repaint {} {text:?} {size}",
                    asset.env
                );
                let mut transformed = cpu(font);
                paint(
                    &mut transformed,
                    text,
                    size,
                    Rect::new(0, 0, u32::from(W), u32::from(H)),
                    true,
                );
                color_witness(&pixels(&transformed), text);
                let n = usize::from(W) * usize::from(H);
                let mut rgb = Embedded::new(Frame::new(W, H, vec![0u16; n]).unwrap());
                rgb.set_run_time_text(true);
                assert!(rgb.add_fallback_font(font));
                rgb.clear(Color::WHITE).unwrap();
                paint(
                    &mut rgb,
                    text,
                    size,
                    Rect::new(0, 0, u32::from(W), u32::from(H)),
                    false,
                );
                color_witness(&pixels(&rgb), text);
            }
        }
        shape(font, "A😀B", 48);
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "Q19: requires three pinned external fonts and a GPU adapter"]
fn external_emoji_gpu_required() {
    for asset in &ASSETS {
        let font = load(asset);
        // Fresh renderer per font: registered fallbacks are ordered and cannot be removed.
        let mut gpu = sumie::gpu::Gpu::new(u32::from(W), u32::from(H))
            .expect("Q19 GPU test requires an adapter; no skips");
        let exact = gpu.blends_exactly() == Some(true);
        let adapter = gpu.device().adapter_info();
        eprintln!(
            "Q19_GPU font={} exact_blend={exact} adapter={adapter:?}",
            asset.env
        );
        assert!(gpu.add_fallback_font(font));
        for text in TEXTS {
            shape(font, text, 48);
            let mut reference = cpu(font);
            gpu.clear(Color::WHITE).unwrap();
            paint(
                &mut reference,
                text,
                48,
                Rect::new(0, 0, u32::from(W), u32::from(H)),
                false,
            );
            paint(
                &mut gpu,
                text,
                48,
                Rect::new(0, 0, u32::from(W), u32::from(H)),
                false,
            );
            let a = pixels(&reference);
            let b = pixels(&gpu);
            color_witness(&b, text);
            let mut sum = 0u64;
            let mut most = 0u8;
            for (p, q) in a.iter().zip(&b) {
                for d in [
                    p.r.abs_diff(q.r),
                    p.g.abs_diff(q.g),
                    p.b.abs_diff(q.b),
                    p.a.abs_diff(q.a),
                ] {
                    sum += u64::from(d);
                    most = most.max(d);
                }
            }
            let mean = sum as f64 / (a.len() * 4) as f64;
            if exact {
                assert_eq!(most, 0, "{} {text:?}", asset.env);
            } else {
                assert!(mean < 0.5, "{} {text:?} mean={mean} max={most}", asset.env);
            }
        }
        gpu.device()
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap_or_else(|error| panic!("{} GPU completion failed: {error}", asset.env));
    }
}

#[cfg(not(feature = "gpu"))]
#[test]
#[ignore = "Q19: requires feature gpu, pinned fonts, and an adapter"]
fn external_emoji_gpu_required() {
    panic!("Q19 GPU acceptance requires --features bitmap-color,gpu");
}

/// Decode with an external implementation, not Sumie's `png` decoder. Feed the exact
/// pinned strike bytes over a pipe rather than writing another copy of the font.
fn independent_rgba(png: &[u8], width: u32, height: u32) -> Vec<u8> {
    assert!(png.len() <= 8 * 1024 * 1024 && width > 0 && height > 0);
    assert!(width <= 512 && height <= 512, "oracle image exceeds bound");
    let mut child = Command::new("magick")
        .args(["png:-", "-alpha", "on", "-depth", "8", "rgba:-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("independent ImageMagick decoder is required");
    let input = png.to_vec();
    let mut stdin = child.stdin.take().unwrap();
    // Avoid a full stdout pipe deadlocking a large PNG writer.
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let out = child.wait_with_output().expect("ImageMagick process");
    writer
        .join()
        .expect("decoder writer")
        .expect("decoder stdin");
    assert!(
        out.status.success(),
        "ImageMagick decode: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let expected = usize::try_from(width).unwrap() * usize::try_from(height).unwrap() * 4;
    assert_eq!(
        out.stdout.len(),
        expected,
        "PNG dimensions/decoder output mismatch"
    );
    out.stdout
}

/// Crop a white-backed image, keeping every non-white sample (and internal whites).
fn white_crop(width: usize, height: usize, data: &[Color]) -> (usize, usize, Vec<Color>) {
    assert_eq!(data.len(), width * height);
    let (mut l, mut t, mut r, mut b) = (width, height, 0, 0);
    for y in 0..height {
        for x in 0..width {
            if data[y * width + x] != Color::WHITE {
                l = l.min(x);
                t = t.min(y);
                r = r.max(x + 1);
                b = b.max(y + 1);
            }
        }
    }
    assert!(l < r && t < b, "blank bitmap oracle is invalid");
    let mut crop = Vec::new();
    for y in t..b {
        crop.extend_from_slice(&data[y * width + l..y * width + r]);
    }
    (r - l, b - t, crop)
}

/// At an exact strike and integral placement, independently decoded source samples
/// composited over white must match a freshly rendered real glyph pixel-for-pixel.
/// The identity of Sumie's private selected strike is inferred, not instrumented.
#[test]
#[ignore = "Q19: requires two pinned external bitmap fonts and ImageMagick"]
fn external_emoji_exact_bitmap_pixel_oracle() {
    use skrifa::{
        GlyphId, MetadataProvider,
        bitmap::{BitmapData, BitmapFormat, BitmapStrikes},
    };
    for (asset, format) in [
        (&ASSETS[0], BitmapFormat::Cbdt),
        (&ASSETS[1], BitmapFormat::Sbix),
    ] {
        let font = load(asset);
        assert!(
            table(font, b"COLR").is_none(),
            "COLR takes priority over bitmap"
        );
        if matches!(format, BitmapFormat::Cbdt) {
            assert!(
                table(font, b"sbix").is_none(),
                "sbix takes priority over CBDT"
            );
        }
        let face = skrifa::FontRef::from_index(font, 0).expect("font face");
        let upem = f32::from(
            face.metrics(
                skrifa::instance::Size::unscaled(),
                skrifa::instance::LocationRef::default(),
            )
            .units_per_em,
        );
        assert!(upem > 0.0);
        let strikes = BitmapStrikes::with_format(&face, format).expect("bitmap strikes");
        let mut matched = false;
        for index in 0..strikes.len().min(256) {
            let Some(strike) = strikes.get(index) else {
                continue;
            };
            let ppem = strike.ppem();
            if !(1.0..=256.0).contains(&ppem) || ppem.fract() != 0.0 {
                continue;
            }
            let mut engine = fusuma_text::TextEngine::new();
            assert!(engine.add_fallback(font));
            let line = ppem as u32 + 64;
            let laid = engine
                .layout_with_metrics(
                    "😀",
                    Font::Sans,
                    fusuma_text::TextMetrics::new(ppem as u32, line),
                )
                .expect("shape");
            let runs: Vec<_> = laid.runs.iter().filter(|r| !r.glyphs.is_empty()).collect();
            if runs.len() != 1
                || runs[0].font.data.data() != font
                || runs[0].font.index != 0
                || runs[0].glyphs.len() != 1
                || runs[0].size != ppem
            {
                continue;
            }
            let shaped = runs[0].glyphs[0];
            let Some(glyph) = strike.get(GlyphId::new(shaped.id)) else {
                continue;
            };
            // Sumie breaks exact-ppem ties by index; do not compare a later candidate.
            if (0..index).any(|i| {
                strikes
                    .get(i)
                    .is_some_and(|s| s.ppem() == ppem && s.get(GlyphId::new(shaped.id)).is_some())
            }) {
                continue;
            }
            if glyph.ppem_x != ppem
                || glyph.ppem_y != ppem
                || glyph.width > 512
                || glyph.height > 512
            {
                continue;
            }
            // Avoid fractional-origin interpolation; the full resampling oracle remains open.
            let sub = (shaped.x * 16.0).round().rem_euclid(16.0) / 16.0;
            let x = glyph.bearing_x * ppem / upem + glyph.inner_bearing_x + sub;
            let y = -glyph.bearing_y * ppem / upem - glyph.inner_bearing_y;
            if x.fract() != 0.0 || y.fract() != 0.0 {
                continue;
            }
            let BitmapData::Png(encoded) = glyph.data else {
                continue;
            };
            let decoded = independent_rgba(encoded, glyph.width, glyph.height);
            let expected: Vec<_> = decoded
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    let a = u32::from(p[3]);
                    let channel = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
                    Color::rgb(channel(p[0]), channel(p[1]), channel(p[2]))
                })
                .collect();
            const SIDE: u16 = 1024;
            let n = usize::from(SIDE) * usize::from(SIDE);
            let mut actual =
                Embedded::with_layers(Frame32::new(SIDE, SIDE, vec![0; n]).unwrap(), vec![0; n]);
            actual.set_run_time_text(true);
            assert!(actual.add_fallback_font(font));
            actual.clear(Color::WHITE).unwrap();
            let style = TextStyle::new(line, Color::BLACK).typography(ppem as u32, 0);
            actual
                .draw_text("😀", Point::new(256, 256), &style)
                .unwrap();
            let rendered: Vec<_> = (0..i32::from(SIDE))
                .flat_map(|y| (0..i32::from(SIDE)).map(move |x| (x, y)))
                .map(|(x, y)| actual.pixel(x, y).unwrap())
                .collect();
            assert!(
                (0..usize::from(SIDE)).all(|i| {
                    rendered[i] == Color::WHITE
                        && rendered[(usize::from(SIDE) - 1) * usize::from(SIDE) + i] == Color::WHITE
                        && rendered[i * usize::from(SIDE)] == Color::WHITE
                        && rendered[i * usize::from(SIDE) + usize::from(SIDE) - 1] == Color::WHITE
                }),
                "actual glyph touches the oracle viewport edge"
            );
            let src = white_crop(glyph.width as usize, glyph.height as usize, &expected);
            let dst = white_crop(usize::from(SIDE), usize::from(SIDE), &rendered);
            eprintln!(
                "{} candidate-only strike index={index} ppem={ppem} glyph={} bytes={} (renderer selection not instrumented)",
                asset.env,
                shaped.id,
                encoded.len()
            );
            assert_eq!(
                (src.0, src.1),
                (dst.0, dst.1),
                "{} oracle crop size",
                asset.env
            );
            if let Some((i, (want, got))) = src
                .2
                .iter()
                .zip(&dst.2)
                .enumerate()
                .find(|(_, (a, b))| a != b)
            {
                panic!(
                    "{} exact-strike mismatch index={index} ppem={ppem} glyph={} pixel=({}, {}) expected={want:?} actual={got:?}",
                    asset.env,
                    shaped.id,
                    i % src.0,
                    i / src.0
                );
            }
            matched = true;
            break;
        }
        assert!(
            matched,
            "{}: no supported integral-placement exact strike; do not report a pixel pass",
            asset.env
        );
    }
}

fn parse_hb_clusters(text: &str) -> Option<Vec<(u32, u32)>> {
    let body = text.trim().strip_prefix('[')?.strip_suffix(']')?;
    if body.is_empty() {
        return None;
    }
    body.split('|')
        .map(|item| {
            let (glyph, cluster) = item.split_once('=')?;
            Some((glyph.parse().ok()?, cluster.parse().ok()?))
        })
        .collect()
}

#[test]
fn external_oracle_controls_reject_empty_malformed_and_white() {
    assert_eq!(
        parse_hb_clusters("[12=0|31=4]\n"),
        Some(vec![(12, 0), (31, 4)])
    );
    for bad in ["[]", "[12]", "[12=]", "[12=0|]", "12=0", "[x=0]"] {
        assert!(parse_hb_clusters(bad).is_none(), "accepted {bad:?}");
    }
    assert!(std::panic::catch_unwind(|| white_crop(1, 1, &[Color::WHITE])).is_err());
    let data = [Color::WHITE, Color::BLACK, Color::WHITE, Color::WHITE];
    assert_eq!(white_crop(2, 2, &data), (1, 1, vec![Color::BLACK]));
}

/// Report variation selectors and ZWJ with both the actual fallback-selection
/// layout and HarfBuzz's independent clusters. A single cluster is not by itself
/// proof of a single ligature or of what the renderer selected.
#[test]
#[ignore = "Q19: requires three pinned external fonts and hb-shape"]
fn external_emoji_variation_and_zwj_diagnostics() {
    for asset in &ASSETS {
        let font = load(asset);
        let path = std::env::var_os(asset.env).expect("font path");
        for text in ["❤︎", "❤️", "👩🏽‍💻"] {
            // hb-shape reopens the path; before/after hashes detect simple replacement,
            // but these are not an atomic path-to-process attestation.
            let before = std::fs::read(&path).expect("font reread");
            assert_eq!(git_blob(&before), asset.blob);
            let output = Command::new("hb-shape")
                .arg("--no-glyph-names")
                .arg("--no-positions")
                .arg("--no-advances")
                .arg("--utf8-clusters")
                .arg(&path)
                .arg(text)
                .output()
                .expect("hb-shape required");
            assert!(
                output.status.success(),
                "hb-shape failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                git_blob(&std::fs::read(&path).expect("font reread")),
                asset.blob
            );
            let hb = String::from_utf8(output.stdout).expect("hb-shape UTF-8");
            let hb_glyphs = parse_hb_clusters(&hb).expect("hb-shape glyph/cluster syntax");
            let mut engine = fusuma_text::TextEngine::new();
            assert!(engine.add_fallback(font));
            let laid = engine.layout(text, Font::Sans, 48).expect("layout");
            let fallback: Vec<_> = laid
                .runs
                .iter()
                .filter(|r| r.font.data.data() == font)
                .flat_map(|r| r.glyphs.iter().map(|g| g.id))
                .collect();
            let selected_all = !fallback.is_empty()
                && laid
                    .runs
                    .iter()
                    .filter(|r| !r.glyphs.is_empty())
                    .all(|r| r.font.data.data() == font);
            let clusters: std::collections::BTreeSet<_> =
                hb_glyphs.iter().map(|(_, c)| *c).collect();
            let ligature =
                text == "👩🏽‍💻" && clusters.len() == 1 && hb_glyphs.len() == 1 && hb_glyphs[0].0 != 0;
            eprintln!(
                "{} text={text:?} independent_hb={hb_glyphs:?} hb_single_ligature={ligature} separately_shaped_fallback={fallback:?} fallback_all_runs={selected_all} renderer_choice=unverified",
                asset.env
            );
            // Report unsupported sequences as coverage, not a passing ligature assertion.
        }
    }
}

#[test]
fn color_witness_rejects_blank_and_monochrome() {
    assert!(std::panic::catch_unwind(|| color_witness(&[Color::WHITE], "blank")).is_err());
    assert!(
        std::panic::catch_unwind(|| color_witness(
            &[Color::BLACK, Color::rgb(128, 128, 128)],
            "mono"
        ))
        .is_err()
    );
    color_witness(
        &[
            Color::rgb(255, 0, 0),
            Color::rgb(0, 255, 0),
            Color::rgb(0, 0, 255),
        ],
        "three colors",
    );
}

#[test]
fn sfnt_table_preflight_rejects_truncation_and_missing_tables() {
    let mut font = vec![0; 32];
    font[5] = 1; // one directory record
    font[12..16].copy_from_slice(b"COLR");
    font[23] = 28; // offset
    font[27] = 2; // length
    font[29] = 1; // COLR version 1
    assert_eq!(u16be(table(&font, b"COLR").unwrap(), 0), 1);
    assert!(table(&font, b"CPAL").is_none());
    font[27] = 9;
    assert!(std::panic::catch_unwind(|| table(&font, b"COLR")).is_err());
}
