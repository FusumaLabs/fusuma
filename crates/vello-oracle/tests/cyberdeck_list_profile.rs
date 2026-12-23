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
