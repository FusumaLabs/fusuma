//! Group-shadow region control: compare identical content through caller-supplied layer bounds.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Filter, Rect, Renderer};
use sumie::effect_bounds::{Scope, plan};

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 600;
const FULL: Rect = Rect::new(0, 0, WIDTH, HEIGHT);

fn frame(r: &mut sumie::Rgba, layer: Rect, content: Rect, filter: Filter, clip: Rect) {
    r.clear(Color::rgba(24, 43, 61, 190)).unwrap();
    r.save().unwrap();
    r.clip(clip).unwrap();
    assert!(r.push_filter_layer(layer, filter).unwrap());
    r.fill_rect(content, 10, Color::rgba(22, 80, 140, 180))
        .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
}

#[test]
fn regression_tight_group_bounds_match_full_and_fresh_after_reuse() {
    let mut full = sumie::new(WIDTH, HEIGHT).unwrap();
    let mut tight = sumie::new(WIDTH, HEIGHT).unwrap();
    // Transparent foreground, changing extent, clipping and negative origins; clipping occurs after the filter.
    for (content, offset, clip) in [
        (Rect::new(48, 44, 224, 104), (0, 3), FULL),
        (Rect::new(-8, 8, 64, 40), (-7, 5), Rect::new(0, 0, 32, 52)),
        (Rect::new(990, 564, 48, 48), (6, -4), FULL),
        (Rect::new(48, 44, 224, 104), (0, 3), FULL),
    ] {
        let mut fresh = sumie::new(WIDTH, HEIGHT).unwrap();
        for filter in [
            Filter::Blur(5),
            Filter::DropShadow {
                offset,
                sigma: 5,
                color: Color::rgba(0, 0, 0, 160),
            },
        ] {
            let planned = plan(content, filter, Scope::Isolated).unwrap();
            frame(&mut full, FULL, content, filter, clip);
            frame(&mut tight, planned.input, content, filter, clip);
            frame(&mut fresh, planned.input, content, filter, clip);
            assert_eq!(
                sumie::rgba8(&full),
                sumie::rgba8(&tight),
                "full/planned {content:?} {filter:?}"
            );
            assert_eq!(
                sumie::rgba8(&tight),
                sumie::rgba8(&fresh),
                "reused/fresh {content:?} {filter:?}"
            );
        }
    }
}

/// Measures a full-frame invalidation, not partial damage, presentation or GPU work.
#[test]
#[ignore = "manual matched CPU timing; run alone on a quiet host"]
fn full_vs_tight_group_shadow_cpu() {
    use std::{hint::black_box, time::Instant};
    let content = Rect::new(48, 44, 224, 104);
    let mut full = sumie::new(WIDTH, HEIGHT).unwrap();
    let mut tight = sumie::new(WIDTH, HEIGHT).unwrap();
    let filter = Filter::DropShadow {
        offset: (0, 3),
        sigma: 5,
        color: Color::rgba(0, 0, 0, 160),
    };
    let draw = |r: &mut sumie::Rgba, layer| frame(r, layer, content, filter, FULL);
    for _ in 0..4 {
        draw(&mut full, FULL);
        draw(&mut tight, content);
    }
    assert_eq!(sumie::rgba8(&full), sumie::rgba8(&tight));
    let (mut full_ns, mut tight_ns) = (Vec::new(), Vec::new());
    // ABBA, then BAAB, balances order without including image scans or logging in the interval.
    for round in 0..20 {
        for is_full in if round % 2 == 0 {
            [true, false, false, true]
        } else {
            [false, true, true, false]
        } {
            let start = Instant::now();
            if is_full {
                draw(&mut full, FULL);
                black_box(&full);
                full_ns.push(start.elapsed().as_nanos());
            } else {
                draw(&mut tight, content);
                black_box(&tight);
                tight_ns.push(start.elapsed().as_nanos());
            }
        }
    }
    assert_eq!(sumie::rgba8(&full), sumie::rgba8(&tight));
    for (label, samples) in [("full", &mut full_ns), ("tight", &mut tight_ns)] {
        let raw = samples.clone();
        samples.sort_unstable();
        println!(
            "filter-region,{label},n={},p50_ns={},p95_ns={},raw_ns={raw:?}",
            samples.len(),
            samples[(samples.len() - 1) / 2],
            samples[(samples.len() * 95).div_ceil(100) - 1]
        );
    }
}
