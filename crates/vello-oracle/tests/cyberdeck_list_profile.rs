#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]
//! Focused Cyberdeck List CPU comparison. Explicitly run on an isolated worker:
//!
//! ```text
//! FUSUMA_LIST_REV=<full-commit> FUSUMA_LIST_HOST='<host and toolchain>' \
//!   FUSUMA_LIST_MODE=paired FUSUMA_LIST_PATTERN=on FUSUMA_LIST_SAMPLES=100 \
//!   cargo test --release --locked -p vello-oracle --test cyberdeck_list_profile \
//!   -- --ignored --nocapture --test-threads 1
//! ```
//!
//! Set `FUSUMA_LIST_MODE=sumie` or `vello` with a large `FUSUMA_LIST_SAMPLES`
//! to collect a process profile; no per-frame logging is done in those modes.
//! Run again with `FUSUMA_LIST_PATTERN=off`; never pool those samples. Pattern
//! on keeps Cyberdeck's default decor, off uses its real gallery preference.
//! Each light/dark case uses the same laid-out gallery and bundled font set. Full
//! RGB comparisons use the existing gallery oracle's mean < 1 and flat <= 8
//! criteria before and after timing. This is not a bit-exact reference or a
//! substitute for an independent shaping oracle. Record actual machine, rustc,
//! build flags, source revision, contention and profiler separately: the two
//! provenance environment variables are operator assertions, not attestation.
//!
//! A timed full frame begins after `invalidate`, ends after one `pixel` read,
//! and includes `Showcase::frame`, Vello's lazy CPU completion, and the same
//! probe for Sumie. Frame setup, initial layout, correctness scans, logging and
//! percentile calculation are outside the timer. No layout-construction,
//! incremental-damage, GPU, presentation, or cold-start result is implied.

use fusuma::render::Probe;
use fusuma::sumie::{Embedded, Frame32};
use fusuma_gallery::{Msg, Showcase};
use std::time::Instant;

type Sumie = Embedded<Frame32<Vec<u32>>, Vec<u32>>;
const W: u16 = 1024;
const H: u16 = 600;
const PIXELS: usize = W as usize * H as usize;

fn compare(a: &dyn Probe, b: &dyn Probe, pattern: &str, theme: &str, phase: &str) {
    let px = |r: &dyn Probe, x: i32, y: i32| r.pixel(x, y).expect("in-bounds pixel");
    let mut sum = 0u64;
    let mut max_flat = 0u8;
    let mut distinct = false;
    let first = px(a, 0, 0);
    for y in 0..i32::from(H) {
        for x in 0..i32::from(W) {
            let (p, q) = (px(a, x, y), px(b, x, y));
            distinct |= p != first;
            let d = [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)];
            sum += d.iter().map(|&v| u64::from(v)).sum::<u64>();
            let max = d.into_iter().max().unwrap_or(0);
            if max > max_flat {
                let flat = |r: &dyn Probe| {
                    let c = px(r, x, y);
                    (-1..=1)
                        .all(|dy| (-1..=1).all(|dx| r.pixel(x + dx, y + dy).is_none_or(|v| v == c)))
                };
                if flat(a) && flat(b) {
                    max_flat = max;
                }
            }
        }
    }
    let mean = sum as f64 / (3 * PIXELS) as f64;
    assert!(distinct, "blank {theme} scene");
    assert!(
        mean < 1.0 && max_flat <= 8,
        "{theme} {phase}: mean={mean} max_flat={max_flat}"
    );
    eprintln!(
        "pixel_gate,pattern={pattern},theme={theme},phase={phase},mean={mean:.6},max_flat={max_flat}"
    );
}

fn time(showcase: &mut Showcase, draw: &mut dyn FnMut(&mut Showcase)) -> u128 {
    showcase.invalidate();
    let start = Instant::now();
    draw(showcase);
    start.elapsed().as_nanos()
}

#[test]
#[ignore = "controlled CPU comparison/profile; requires explicit provenance"]
fn cyberdeck_list_cpu_matched_frames() {
    let revision = std::env::var("FUSUMA_LIST_REV").expect("set full source revision");
    assert!(revision.len() == 40 && revision.bytes().all(|c| c.is_ascii_hexdigit()));
    let host = std::env::var("FUSUMA_LIST_HOST").expect("set host and toolchain");
    assert!(!host.trim().is_empty());
    let mode = std::env::var("FUSUMA_LIST_MODE").unwrap_or_else(|_| "paired".into());
    assert!(matches!(mode.as_str(), "paired" | "sumie" | "vello"));
    let pattern = std::env::var("FUSUMA_LIST_PATTERN").unwrap_or_else(|_| "on".into());
    assert!(matches!(pattern.as_str(), "on" | "off"));
    let samples: usize = std::env::var("FUSUMA_LIST_SAMPLES")
        .expect("set sample count")
        .parse()
        .expect("sample count must be an integer");
    assert!((1..=1_000_000).contains(&samples));
    assert!(
        mode != "paired" || samples >= 20,
        "paired mode needs at least 20 rounds"
    );
    eprintln!(
        "list_cpu,revision={revision},host={host:?},mode={mode},pattern={pattern},rounds={samples},resolution={W}x{H},warm=6,boundary=frame_plus_pixel,invalidate=outside"
    );

    for dark in [true, false] {
        let theme = if dark { "dark" } else { "light" };
        let mut showcase = Showcase::new(u32::from(W), u32::from(H));
        showcase.set_design(1);
        showcase.set_start(Some("List"), Some(dark), None, true, false);
        if pattern == "off" {
            showcase.send(Msg::Patterns(1));
        }
        assert!(showcase.has_page("List"));
        let decor = showcase.theme().decor;
        if pattern == "off" {
            assert_eq!(
                (decor.hatch, decor.dots),
                (0, 0),
                "pattern-off must disable hatch and dots"
            );
        } else {
            assert!(
                decor.hatch != 0 || decor.dots != 0,
                "Cyberdeck must have patterns enabled"
            );
        }
        let fonts = fusuma::fonts::FontSet::default();
        let mut sumie: Sumie = Embedded::with_layers(
            Frame32::new(W, H, vec![0; PIXELS]).unwrap(),
            vec![0; PIXELS * 2],
        );
        sumie.set_fonts(fonts);
        sumie.set_run_time_text(true);
        let mut vello = vello_oracle::new(W.into(), H.into()).unwrap();
        vello.set_fonts(fonts);
        {
            let mut a = |s: &mut Showcase| {
                s.frame(&mut sumie).unwrap();
                std::hint::black_box(sumie.pixel(0, 0).expect("sumie frame"));
            };
            let mut b = |s: &mut Showcase| {
                s.frame(&mut vello).unwrap();
                std::hint::black_box(vello.pixel(0, 0).expect("vello frame"));
            };
            for _ in 0..6 {
                time(&mut showcase, &mut a);
                time(&mut showcase, &mut b);
            }
        }
        compare(&sumie, &vello, &pattern, theme, "before");
        let mut records = Vec::new();
        if mode == "paired" {
            assert!(samples <= 100_000, "paired record limit");
            records.reserve(samples * 4);
        }
        {
            let mut a = |s: &mut Showcase| {
                s.frame(&mut sumie).unwrap();
                std::hint::black_box(sumie.pixel(0, 0).expect("sumie frame"));
            };
            let mut b = |s: &mut Showcase| {
                s.frame(&mut vello).unwrap();
                std::hint::black_box(vello.pixel(0, 0).expect("vello frame"));
            };
            let start = Instant::now();
            for round in 0..samples {
                if mode == "paired" {
                    // Alternating ABBA/BAAB mitigates position and thermal drift.
                    let order = if round % 2 == 0 {
                        [true, false, false, true]
                    } else {
                        [false, true, true, false]
                    };
                    for (slot, is_sumie) in order.into_iter().enumerate() {
                        let ns = if is_sumie {
                            time(&mut showcase, &mut a)
                        } else {
                            time(&mut showcase, &mut b)
                        };
                        records.push((round, slot, is_sumie, ns));
                    }
                } else if mode == "sumie" {
                    time(&mut showcase, &mut a);
                } else {
                    time(&mut showcase, &mut b);
                }
            }
            eprintln!(
                "profile_window,pattern={pattern},theme={theme},mode={mode},rounds={samples},wall_ns={}",
                start.elapsed().as_nanos()
            );
            // Refresh both outputs even in single-engine profile mode.
            time(&mut showcase, &mut a);
            time(&mut showcase, &mut b);
        }
        compare(&sumie, &vello, &pattern, theme, "after");
        for (round, slot, is_sumie, ns) in records {
            println!(
                "sample,{pattern},{theme},{round},{slot},{},{ns}",
                if is_sumie { "sumie" } else { "vello" }
            );
        }
    }
}

#[path = "support/matched_stats.rs"]
mod matched_stats;

// Snapshot the entire image, not just the probe inside the timed boundary. The
// A/B images are expected to differ; only each image's before/after replay must
// be byte-identical to itself.
fn frame_pixels(probe: &dyn Probe) -> Vec<[u8; 4]> {
    let mut pixels = Vec::with_capacity(PIXELS);
    for y in 0..i32::from(H) {
        for x in 0..i32::from(W) {
            let p = probe.pixel(x, y).expect("in-bounds pixel");
            pixels.push([p.r, p.g, p.b, p.a]);
        }
    }
    pixels
}

// Compare every rectangle in tree order instead of relying on a checksum.
fn geometry(s: &Showcase) -> Vec<(u32, i32, i32, u32, u32)> {
    fn walk(s: &Showcase, id: fusuma::NodeId, out: &mut Vec<(u32, i32, i32, u32, u32)>) {
        let r = s.rect_of(id).expect("laid-out node");
        out.push((id.to_raw(), r.x, r.y, r.w, r.h));
        for child in s.tree().children(id) {
            walk(s, child, out);
        }
    }
    let mut result = Vec::new();
    walk(s, s.tree().root().expect("gallery root"), &mut result);
    result
}

// Optional, untimed full-RGBA receipts for comparing separately compiled paint
// isolation binaries. Existing before/after in-process replay checks still run.
fn save_snapshot(theme: &str, pattern: &str, engine: &str, pixels: &[[u8; 4]]) {
    if let Some(dir) = std::env::var_os("FUSUMA_LIST_SNAPSHOT_DIR") {
        let path = std::path::Path::new(&dir).join(format!("{theme}-{pattern}-{engine}.rgba"));
        write_snapshot(&path, pixels).expect("write snapshot to a fresh path");
    }
}

fn write_snapshot(path: &std::path::Path, pixels: &[[u8; 4]]) -> std::io::Result<()> {
    use std::io::Write;
    // Exclusive creation prevents accidentally comparing a previous run.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    let mut bytes = Vec::with_capacity(pixels.len() * 4);
    for pixel in pixels {
        bytes.extend_from_slice(pixel);
    }
    file.write_all(&bytes)
}

#[test]
fn snapshot_is_rgba_and_refuses_overwrite() {
    let dir = std::env::temp_dir().join(format!(
        "fusuma-list-snapshot-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("frame.rgba");
    write_snapshot(&path, &[[1, 2, 3, 4], [5, 6, 7, 8]]).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(
        write_snapshot(&path, &[[0; 4]]).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    std::fs::remove_dir_all(dir).unwrap();
}

fn pattern_order(round: usize) -> [usize; 4] {
    if round & 1 == 0 {
        [0, 1, 1, 0]
    } else {
        [1, 0, 0, 1]
    }
}

#[test]
fn pattern_pair_order_is_balanced() {
    let order: Vec<_> = (0..2).map(pattern_order).collect();
    assert_eq!(order, [[0, 1, 1, 0], [1, 0, 0, 1]]);
    for slot in 0..4 {
        assert_ne!(order[0][slot], order[1][slot]);
    }
}

/// Same-process preference A/B, not the hatch-only compile-time intervention in
/// `docs/plans/ENGINE-COMPARISON.md`. Each full frame includes all paint work.
#[test]
#[ignore = "controlled CPU comparison; requires explicit provenance and an idle machine"]
fn cyberdeck_list_pattern_preference_paired() {
    let revision = std::env::var("FUSUMA_LIST_REV").expect("set full source revision");
    assert!(revision.len() == 40 && revision.bytes().all(|c| c.is_ascii_hexdigit()));
    let host = std::env::var("FUSUMA_LIST_HOST").expect("set host and toolchain");
    assert!(!host.trim().is_empty());
    let rounds: usize = std::env::var("FUSUMA_LIST_SAMPLES")
        .expect("set round count")
        .parse()
        .expect("round count must be an integer");
    assert!((1..=100_000).contains(&rounds));
    eprintln!(
        "pattern_ab,revision={revision},host={host:?},rounds={rounds},resolution={W}x{H},warm=6,boundary=frame_plus_pixel,invalidate=outside,order=abba_baab"
    );
    for dark in [true, false] {
        let theme = if dark { "dark" } else { "light" };
        let mut scenes = [false, true].map(|off| {
            let mut s = Showcase::new(u32::from(W), u32::from(H));
            s.set_design(1);
            s.set_start(Some("List"), Some(dark), None, true, false);
            if off {
                s.send(Msg::Patterns(1));
            }
            assert!(s.has_page("List"));
            s
        });
        let mut on = *scenes[0].theme();
        let off = *scenes[1].theme();
        assert!(on.decor.hatch != 0 || on.decor.dots != 0);
        assert_eq!((off.decor.hatch, off.decor.dots), (0, 0));
        assert_eq!(
            on.decor.flat(),
            off.decor,
            "only hatch/dots decor may differ"
        );
        on.decor = off.decor;
        assert_eq!(on, off, "the remainder of the theme must match");

        let fonts = fusuma::fonts::FontSet::default();
        let mut sumie: Sumie = Embedded::with_layers(
            Frame32::new(W, H, vec![0; PIXELS]).unwrap(),
            vec![0; PIXELS * 2],
        );
        sumie.set_fonts(fonts);
        sumie.set_run_time_text(true);
        let mut vello = vello_oracle::new(W.into(), H.into()).unwrap();
        vello.set_fonts(fonts);
        let mut references = Vec::new();
        for (i, scene) in scenes.iter_mut().enumerate() {
            let mut a = |s: &mut Showcase| {
                s.frame(&mut sumie).unwrap();
                std::hint::black_box(sumie.pixel(0, 0).unwrap());
            };
            let mut b = |s: &mut Showcase| {
                s.frame(&mut vello).unwrap();
                std::hint::black_box(vello.pixel(0, 0).unwrap());
            };
            for _ in 0..6 {
                time(scene, &mut a);
                time(scene, &mut b);
            }
            let pattern = if i == 0 { "on" } else { "off" };
            compare(&sumie, &vello, pattern, theme, "before");
            let pixels = (frame_pixels(&sumie), frame_pixels(&vello));
            save_snapshot(theme, pattern, "sumie", &pixels.0);
            save_snapshot(theme, pattern, "vello", &pixels.1);
            references.push(pixels);
        }
        let expected_geometry = geometry(&scenes[0]);
        assert!(!expected_geometry.is_empty());
        assert_eq!(
            expected_geometry,
            geometry(&scenes[1]),
            "pattern preference changed layout"
        );
        let differing = references[0]
            .0
            .iter()
            .zip(&references[1].0)
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            differing > 0,
            "pattern change must affect the rendered frame"
        );
        eprintln!(
            "pattern_ab_control,theme={theme},nodes={},different_sumie_pixels={differing}",
            expected_geometry.len()
        );

        let mut records = Vec::with_capacity(rounds * 8);
        let mut values: [[Vec<u64>; 2]; 2] =
            std::array::from_fn(|_| std::array::from_fn(|_| Vec::with_capacity(rounds * 2)));
        for round in 0..rounds {
            // Engine order alternates in an ABBA sequence; every engine then
            // gets a balanced pattern ABBA/BAAB at the same four positions.
            for engine in matched_stats::engine_order(round) {
                for (slot, variant) in pattern_order(round).into_iter().enumerate() {
                    let ns = if engine == 0 {
                        time(&mut scenes[variant], &mut |s| {
                            s.frame(&mut sumie).unwrap();
                            std::hint::black_box(sumie.pixel(0, 0).unwrap());
                        })
                    } else {
                        time(&mut scenes[variant], &mut |s| {
                            s.frame(&mut vello).unwrap();
                            std::hint::black_box(vello.pixel(0, 0).unwrap());
                        })
                    };
                    let ns = u64::try_from(ns).expect("frame duration fits u64");
                    values[engine][variant].push(ns);
                    records.push((round, engine, slot, variant, ns));
                }
            }
        }
        for (i, scene) in scenes.iter_mut().enumerate() {
            time(scene, &mut |s| {
                s.frame(&mut sumie).unwrap();
                std::hint::black_box(sumie.pixel(0, 0).unwrap());
            });
            time(scene, &mut |s| {
                s.frame(&mut vello).unwrap();
                std::hint::black_box(vello.pixel(0, 0).unwrap());
            });
            let pattern = if i == 0 { "on" } else { "off" };
            compare(&sumie, &vello, pattern, theme, "after");
            assert_eq!(
                frame_pixels(&sumie),
                references[i].0,
                "Sumie {theme} {pattern} frame changed"
            );
            assert_eq!(
                frame_pixels(&vello),
                references[i].1,
                "Vello {theme} {pattern} frame changed"
            );
            assert_eq!(
                geometry(scene),
                expected_geometry,
                "geometry changed during timing"
            );
        }
        for (engine, variants) in values.iter().enumerate() {
            for (variant, samples) in variants.iter().enumerate() {
                let e = if engine == 0 { "sumie" } else { "vello" };
                let p = if variant == 0 { "on" } else { "off" };
                if let Some([p50, p95, p99]) = matched_stats::percentiles(samples) {
                    println!(
                        "pattern_ab_summary,{theme},{e},{p},n={},p50_ns={p50},p95_ns={p95},p99_ns={p99}",
                        samples.len()
                    );
                } else {
                    println!(
                        "pattern_ab_summary,{theme},{e},{p},n={},percentiles=unavailable",
                        samples.len()
                    );
                }
            }
        }
        for (round, engine, slot, variant, ns) in records {
            println!(
                "pattern_ab_sample,{theme},{round},{},{slot},{},{ns}",
                if engine == 0 { "sumie" } else { "vello" },
                if variant == 0 { "on" } else { "off" }
            );
        }
    }
}
