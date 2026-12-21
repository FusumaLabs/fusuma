//! Process-isolated hosted stack probe for the W9 Plus route; see W9-PLUS-REMOTE-GATE.md.
#![cfg(feature = "icons")]
#![allow(clippy::unwrap_used)]

use fusuma_icons::Icon;
use fusuma_render::{Color, Font, Point, Rect, Renderer, TextStyle};
use std::{hint::black_box, thread};
use sumie::{Embedded, Frame32};

#[test]
#[ignore = "manual process-isolated requested-stack probe"]
fn w9_plus_requested_stack() {
    let stack_bytes: usize = std::env::var("W9_STACK_BYTES").unwrap().parse().unwrap();
    assert!((32 * 1024..=8 * 1024 * 1024).contains(&stack_bytes));
    let case = std::env::var("W9_CASE").unwrap();
    let expected = std::env::var("W9_EXPECT").unwrap();
    assert!(matches!(expected.as_str(), "base" | "fixed"));
    let (side, size, at, clip, witness, shaped) = match case.as_str() {
        "small" => (
            32u16,
            24u32,
            Point::new(2, 2),
            Rect::new(0, 0, 32, 32),
            (13usize, 13usize),
            false,
        ),
        "damage" => (
            32,
            24,
            Point::new(2, 2),
            Rect::new(13, 0, 1, 32),
            (13, 13),
            false,
        ),
        "large" => (
            520,
            513,
            Point::new(2, 2),
            Rect::new(0, 0, 520, 520),
            (258, 258),
            false,
        ),
        "crop" => (
            4,
            513,
            Point::new(-235, -235),
            Rect::new(0, 0, 4, 4),
            (0, 0),
            false,
        ),
        "shaped" => (
            32,
            24,
            Point::new(2, 2),
            Rect::new(0, 0, 32, 32),
            (13, 13),
            true,
        ),
        _ => panic!("W9_CASE must be small, damage, large, crop or shaped"),
    };
    // Allocate the framebuffer on the spawning thread; the probe reports the worker's requested
    // stack including renderer construction and drawing, not the caller's framebuffer storage.
    let pixels = vec![0u32; usize::from(side) * usize::from(side)];
    let value = thread::Builder::new()
        .name("w9-plus-stack".into())
        .stack_size(stack_bytes)
        .spawn(move || {
            let mut r = Embedded::new(Frame32::new(side, side, pixels).unwrap());
            #[cfg(feature = "text")]
            r.set_run_time_text(false);
            r.clear(Color::BLACK).unwrap();
            r.clip(clip).unwrap();
            if shaped {
                r.clip_rounded(Rect::new(4, 4, 24, 24), 6).unwrap();
            }
            let mut bytes = [0; 4];
            let glyph = Icon::Plus.glyph().encode_utf8(&mut bytes);
            r.draw_text(
                black_box(glyph.as_ref()),
                at,
                &TextStyle::new(size, Color::rgba(255, 255, 255, 128)).font(Font::Icons),
            )
            .unwrap();
            black_box(r.framebuffer().pixels()[witness.1 * usize::from(side) + witness.0])
        })
        .unwrap()
        .join()
        .unwrap();
    let level: u32 = match (case.as_str(), expected.as_str()) {
        ("crop", "base") => 174,
        ("crop", "fixed") => 125,
        (_, "base") => 192,
        (_, "fixed") => 128,
        _ => unreachable!(),
    };
    assert_eq!(value, 0xff00_0000 | level << 16 | level << 8 | level);
    println!(
        "W9_STACK case={case} expected={expected} requested_bytes={stack_bytes} feature_text={} feature_alloc={} witness={value:08x} completed=1",
        cfg!(feature = "text"),
        cfg!(feature = "alloc")
    );
}
