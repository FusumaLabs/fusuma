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
        eprintln!("GPU exact_blend={exact}; operator must record adapter/backend separately");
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
    }
}

#[cfg(not(feature = "gpu"))]
#[test]
#[ignore = "Q19: requires feature gpu, pinned fonts, and an adapter"]
fn external_emoji_gpu_required() {
    panic!("Q19 GPU acceptance requires --features bitmap-color,gpu");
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
