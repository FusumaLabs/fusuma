//! W9 CPU microbenchmark. Run manually on matched release trees; see W9 readiness plan.
#![cfg(feature = "icons")]
#![allow(clippy::unwrap_used)]

use allocation_counter::measure;
use fusuma_icons::Icon;
use fusuma_render::{Color, Font, Point, Rect, Renderer, TextStyle};
use std::{hint::black_box, time::Instant};
use sumie::{Embedded, Frame32};

#[test]
#[ignore = "manual paired-process microbenchmark, not a frame-latency gate"]
fn w9_plus_cost() {
    let case = std::env::var("W9_CASE").unwrap_or_else(|_| "small".into());
    let expected = std::env::var("W9_EXPECT").expect("W9_EXPECT=base or fixed is required");
    assert!(matches!(expected.as_str(), "base" | "fixed"));
    let runtime = std::env::var("W9_RUNTIME").unwrap_or_else(|_| "0".into()) == "1";
    assert!(
        !runtime || cfg!(feature = "text"),
        "W9_RUNTIME=1 requires feature text"
    );
    let frames: usize = std::env::var("W9_FRAMES")
        .unwrap_or_else(|_| "100".into())
        .parse()
        .unwrap();
    let samples: usize = std::env::var("W9_SAMPLES")
        .unwrap_or_else(|_| "12".into())
        .parse()
        .unwrap();
    assert!(frames > 0 && samples > 0);
    // Witnesses are independent integer source-over/area calculations.
    let (side, size, at, clip, witness, opacity) = match case.as_str() {
        "small" => (
            32u16,
            24u32,
            Point::new(2, 2),
            Rect::new(0, 0, 32, 32),
            (13usize, 13usize),
            128,
        ),
        "damage" => (
            32,
            24,
            Point::new(2, 2),
            Rect::new(13, 0, 1, 32),
            (13, 13),
            128,
        ),
        "large" => (
            520,
            513,
            Point::new(2, 2),
            Rect::new(0, 0, 520, 520),
            (258, 258),
            128,
        ),
        "crop" => (
            4,
            513,
            Point::new(-235, -235),
            Rect::new(0, 0, 4, 4),
            (0, 0),
            128,
        ),
        "opaque" => (
            32,
            24,
            Point::new(2, 2),
            Rect::new(0, 0, 32, 32),
            (13, 13),
            255,
        ),
        "clear-small" => (
            32,
            24,
            Point::new(2, 2),
            Rect::new(0, 0, 32, 32),
            (13, 13),
            128,
        ),
        "clear-large" => (
            520,
            513,
            Point::new(2, 2),
            Rect::new(0, 0, 520, 520),
            (258, 258),
            128,
        ),
        _ => {
            panic!("W9_CASE must be small, damage, large, crop, opaque, clear-small or clear-large")
        }
    };
    let n = usize::from(side) * usize::from(side);
    let mut r = Embedded::new(Frame32::new(side, side, vec![0u32; n]).unwrap());
    #[cfg(feature = "text")]
    r.set_run_time_text(runtime);
    let mut encoded = [0; 4];
    let glyph = Icon::Plus.glyph().encode_utf8(&mut encoded);
    let style = TextStyle::new(size, Color::rgba(255, 255, 255, opacity)).font(Font::Icons);
    let (alloc, times) = {
        let mut draw = || {
            r.clear(Color::BLACK).unwrap();
            r.save().unwrap();
            r.clip(clip).unwrap();
            if !case.starts_with("clear-") {
                r.draw_text(black_box(glyph.as_ref()), at, &style).unwrap();
            }
            r.restore().unwrap();
        };
        for _ in 0..32 {
            draw();
        }
        let alloc = measure(&mut draw);
        let mut times = Vec::with_capacity(samples);
        for _ in 0..samples {
            let t = Instant::now();
            for _ in 0..frames {
                draw();
            }
            times.push(t.elapsed().as_nanos());
        }
        (alloc, times)
    };
    let pixels = r.framebuffer().pixels();
    let observed = pixels[witness.1 * usize::from(side) + witness.0];
    let level: u8 = match (case.as_str(), expected.as_str(), runtime) {
        ("clear-small" | "clear-large", _, _) => 0,
        ("opaque", _, _) => 255,
        ("crop", "base", _) => 174,
        ("crop", "fixed", _) => 125,
        (_, _, true) if size <= 512 => 128,
        (_, "base", _) => 192,
        (_, "fixed", _) => 128,
        _ => unreachable!(),
    };
    let p = u32::from(level);
    assert_eq!(
        observed,
        0xff00_0000 | p << 16 | p << 8 | p,
        "wrong case or baseline"
    );
    let checksum = pixels.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &p| {
        (h ^ u64::from(p)).wrapping_mul(0x100_0000_01b3)
    });
    println!(
        "W9_META case={case} runtime={runtime} expected={expected} frames={frames} samples={samples} feature_text={} feature_alloc={} allocs={} bytes={} witness={observed:08x} checksum={checksum:016x}",
        cfg!(feature = "text"),
        cfg!(feature = "alloc"),
        alloc.count_total,
        alloc.bytes_total
    );
    for (sample, ns) in times.iter().enumerate() {
        println!(
            "W9_SAMPLE sample={sample} elapsed_ns={ns} ns_per_frame={}",
            ns / frames as u128
        );
    }
}
