//! CPU crop control for the GPU clipped-shadow regression.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

#[path = "support/clipped_shadow_reference.rs"]
mod clipped_shadow_reference;

use clipped_shadow_reference::{Box2, CASES, Pixel, expected};
use fusuma_render::{Color, Filter, Probe, Rect, Renderer};

const BG: Color = Color::rgb(17, 43, 69);
const FG: Color = Color::rgb(224, 172, 91);
const SHADOW: Color = Color::rgb(39, 101, 198);

fn rect(b: Box2, pad: i32) -> Rect {
    Rect::new(b.x + pad, b.y + pad, b.w, b.h)
}

fn shadow<R: Renderer>(r: &mut R, ink: Rect, offset: (i32, i32))
where
    R::Error: core::fmt::Debug,
{
    assert!(
        r.push_filter_layer(
            ink,
            Filter::DropShadow {
                offset,
                sigma: 0,
                color: SHADOW
            }
        )
        .unwrap()
    );
    r.fill_rect(ink, 0, FG).unwrap();
    r.pop_layer().unwrap();
}

#[test]
fn clipped_and_padded_cpu_match_independent_integer_shadow() {
    const PAD: i32 = 24;
    for case in CASES {
        let mut clipped = sumie::new(64, 48).unwrap();
        let mut padded = sumie::new(112, 96).unwrap();
        clipped.clear(BG).unwrap();
        padded.clear(BG).unwrap();
        clipped.clip(rect(case.clip, 0)).unwrap();
        shadow(&mut clipped, rect(case.ink, 0), case.offset);
        shadow(&mut padded, rect(case.ink, PAD), case.offset);
        for y in 0..48 {
            for x in 0..64 {
                let want = match expected(case, x, y) {
                    Pixel::Background => BG,
                    Pixel::Foreground => FG,
                    Pixel::Shadow => SHADOW,
                };
                let crop = if case.clip.contains(x, y) {
                    padded.pixel(x + PAD, y + PAD).unwrap()
                } else {
                    BG
                };
                assert_eq!(crop, want, "padded {case:?} at ({x},{y})");
                assert_eq!(
                    clipped.pixel(x, y),
                    Some(want),
                    "clipped {case:?} at ({x},{y})"
                );
            }
        }
    }
}
