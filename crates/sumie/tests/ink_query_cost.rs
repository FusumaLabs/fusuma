//! Reproducible CPU ink-query probes. Timings are never part of ordinary tests.
#![cfg(feature = "text")]
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test failures need their precise origin.

use std::hint::black_box;
use std::time::{Duration, Instant};

use fusuma_render::{
    Color, Font, Point, Probe, Renderer, TextInkBounds, TextInkMetrics, TextStyle,
};
use sumie::Rgba;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 128;
const POINT: Point = Point::new(32, 24);
const LABEL: &str = "ÎÉlévation Î — jfj ÉÅ";
const PRESSURE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

fn surface() -> Rgba {
    let mut r = sumie::new(WIDTH, HEIGHT).expect("surface");
    r.set_fonts(fusuma_fonts::FontSet::choose(Some("fusuma"), None, None).expect("fonts"));
    r.set_run_time_text(true);
    r
}

fn style() -> TextStyle {
    TextStyle::new(32, Color::WHITE)
        .font(Font::SansBold)
        .typography(26, 0)
}

fn query(r: &mut Rgba) -> TextInkMetrics {
    r.measure_text_ink(LABEL, POINT, &style())
        .expect("runtime ink query must be supported")
}

fn pixels(r: &Rgba) -> Vec<Color> {
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| r.pixel(x as i32, y as i32).unwrap()))
        .collect()
}

fn bounds(r: &Rgba) -> Option<TextInkBounds> {
    let mut result: Option<TextInkBounds> = None;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if r.pixel(x as i32, y as i32).unwrap().a == 0 {
                continue;
            }
            let (x, y) = (i64::from(x), i64::from(y));
            result = Some(match result {
                None => TextInkBounds {
                    left: x,
                    top: y,
                    right: x + 1,
                    bottom: y + 1,
                },
                Some(b) => TextInkBounds {
                    left: b.left.min(x),
                    top: b.top.min(y),
                    right: b.right.max(x + 1),
                    bottom: b.bottom.max(y + 1),
                },
            });
        }
    }
    result
}

/// Request many glyph/size pairs; the optional profile snapshot reports actual cache activity.
fn pressure(r: &mut Rgba) {
    for em in 8..=96 {
        let s = TextStyle::new(em + 4, Color::WHITE).typography(em, 0);
        assert!(r.measure_text_ink(PRESSURE, POINT, &s).is_some());
    }
}

#[test]
fn ink_query_does_not_change_pixels_and_matches_opaque_draw_bounds() {
    let mut direct = surface();
    let mut queried = surface();
    let measured = query(&mut queried);
    assert!(measured.ink.is_some(), "fixture must have visible ink");
    direct.draw_text(LABEL, POINT, &style()).unwrap();
    queried.draw_text(LABEL, POINT, &style()).unwrap();
    assert_eq!(
        pixels(&direct),
        pixels(&queried),
        "query must not paint or alter draw"
    );
    assert_eq!(
        bounds(&direct),
        measured.ink,
        "opaque raster bounds must match query"
    );
    assert_eq!(
        query(&mut queried),
        measured,
        "warm query must preserve metrics"
    );
}

#[cfg(feature = "text-profile")]
#[test]
fn cache_counters_track_query_reuse_and_reset_without_flushing() {
    let mut r = surface();
    let initial = r.text_cache_stats();
    assert_eq!((initial.hits, initial.misses, initial.entries), (0, 0, 0));
    let first = query(&mut r);
    let cold = r.text_cache_stats();
    assert!(cold.misses > 0 && cold.entries > 0);
    r.reset_text_cache_stats();
    let reset = r.text_cache_stats();
    assert_eq!((reset.hits, reset.misses), (0, 0));
    assert_eq!(
        (reset.entries, reset.payload_bytes),
        (cold.entries, cold.payload_bytes)
    );
    assert_eq!(query(&mut r), first);
    let warm = r.text_cache_stats();
    assert!(warm.hits > 0);
    assert_eq!(warm.misses, 0);
}

/// Prints raw individual elapsed nanoseconds. The caller must retain stdout, exact
/// source/executable hashes, build/toolchain and machine/thermal conditions.
#[test]
#[ignore = "manual CPU timing: exclusive, guarded release slot required"]
fn ink_query_cost_and_pressure() {
    let samples: usize = std::env::var("Q20_SAMPLES")
        .unwrap_or_else(|_| "30".into())
        .parse()
        .expect("Q20_SAMPLES");
    assert!((2..=1000).contains(&samples));
    // Fail before reporting any timing if querying changes the result.
    ink_query_does_not_change_pixels_and_matches_opaque_draw_bounds();
    println!(
        "Q20 schema=1 unit=ns scope=cpu-ink-query samples={samples} pressure_sizes=89 pressure_chars=62"
    );
    for sample in 0..samples {
        let states = if sample % 2 == 0 {
            ["cold", "warm", "pressure"]
        } else {
            ["pressure", "warm", "cold"]
        };
        for state in states {
            let mut r = surface();
            if state != "cold" {
                black_box(query(&mut r));
            }
            if state == "pressure" {
                pressure(&mut r);
            }
            // Profiling snapshots traverse the cache and are always outside the timer.
            #[cfg(feature = "text-profile")]
            let setup = r.text_cache_stats();
            #[cfg(feature = "text-profile")]
            r.reset_text_cache_stats();
            let start = Instant::now();
            let measured = black_box(query(&mut r));
            let ns = start.elapsed().as_nanos();
            #[cfg(feature = "text-profile")]
            let request = r.text_cache_stats();
            assert!(measured.ink.is_some());
            // Validate pressure did not alter geometry, outside the measured interval.
            let mut reference = surface();
            assert_eq!(measured, query(&mut reference), "{state} sample {sample}");
            r.draw_text(LABEL, POINT, &style()).unwrap();
            reference.draw_text(LABEL, POINT, &style()).unwrap();
            assert_eq!(pixels(&r), pixels(&reference), "{state} sample {sample}");
            println!("Q20 sample={sample} state={state} elapsed_ns={ns}");
            #[cfg(feature = "text-profile")]
            println!(
                "Q20_CACHE sample={sample} state={state} setup_hits={} setup_misses={} setup_count_evictions={} setup_bitmap_evictions={} setup_bitmap_transient={} setup_entries={} setup_payload_bytes={} setup_bitmap_bytes={} request_hits={} request_misses={} request_count_evictions={} request_bitmap_evictions={} request_bitmap_transient={} request_entries={} request_payload_bytes={} request_bitmap_bytes={}",
                setup.hits,
                setup.misses,
                setup.count_evictions,
                setup.bitmap_evictions,
                setup.bitmap_transient,
                setup.entries,
                setup.payload_bytes,
                setup.bitmap_bytes,
                request.hits,
                request.misses,
                request.count_evictions,
                request.bitmap_evictions,
                request.bitmap_transient,
                request.entries,
                request.payload_bytes,
                request.bitmap_bytes,
            );
        }
        // Negative control checks that the host timer can observe an intentional delay;
        // it is not included in any query sample or performance summary.
        let start = Instant::now();
        std::thread::sleep(Duration::from_millis(2));
        let control = start.elapsed().as_nanos();
        assert!(control >= 2_000_000, "timer negative control");
        println!("Q20 sample={sample} state=delay_control elapsed_ns={control}");
    }
}
