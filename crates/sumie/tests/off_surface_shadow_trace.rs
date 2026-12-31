//! Production trace of the surface-bounded isolated-shadow limitation.
//! Draft: not compiled or run; the offline Cargo archive cache was unavailable.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Filter, Probe, Rect, Renderer};

const BLACK: Color = Color::rgba(0, 0, 0, 255);
const RED: Color = Color::rgba(255, 0, 0, 255);
const WHITE: Color = Color::rgba(255, 255, 255, 255);

fn frame(r: &mut sumie::Rgba, pad: i32, ink: Rect, offset: (i32, i32), clip: Rect) {
    r.clear(BLACK).unwrap();
    r.translate(pad, pad).unwrap();
    r.clip(clip).unwrap();
    assert!(
        r.push_filter_layer(
            ink,
            Filter::DropShadow {
                offset,
                sigma: 0,
                color: RED,
            }
        )
        .unwrap()
    );
    r.fill_rect(ink, 0, WHITE).unwrap();
    r.pop_layer().unwrap();
}

#[test]
fn shadow_from_each_off_surface_edge_is_lost_before_filtering() {
    let viewport = Rect::new(0, 0, 32, 24);
    for (ink, offset, visible) in [
        (Rect::new(-6, 8, 4, 4), (9, 0), (3, 9)),
        (Rect::new(34, 8, 4, 4), (-9, 0), (25, 9)),
        (Rect::new(10, -6, 4, 4), (0, 9), (11, 3)),
        (Rect::new(10, 26, 4, 4), (0, -9), (11, 17)),
    ] {
        let mut target = sumie::new(32, 24).unwrap();
        let mut padded = sumie::new(64, 56).unwrap();
        frame(&mut target, 0, ink, offset, viewport);
        frame(&mut padded, 16, ink, offset, viewport);
        let (x, y) = visible;
        // The shifted, opaque four-pixel rectangle is red over black.
        assert_eq!(padded.pixel(x + 16, y + 16), Some(RED), "{ink:?}");
        // Known limitation: the isolated group cannot capture the original pixels.
        assert_eq!(target.pixel(x, y), Some(BLACK), "{ink:?}");
    }
}

#[test]
fn shadow_composite_respects_output_clip_in_padded_control() {
    let mut padded = sumie::new(64, 56).unwrap();
    frame(
        &mut padded,
        16,
        Rect::new(-6, 8, 4, 4),
        (9, 0),
        Rect::new(4, 0, 2, 24),
    );
    assert_eq!(padded.pixel(19, 25), Some(BLACK));
    assert_eq!(padded.pixel(20, 25), Some(RED));
    assert_eq!(padded.pixel(21, 25), Some(RED));
    assert_eq!(padded.pixel(22, 25), Some(BLACK));
}

#[test]
fn captured_in_surface_foreground_matches_padded_reference() {
    let mut target = sumie::new(32, 24).unwrap();
    let mut padded = sumie::new(64, 56).unwrap();
    let ink = Rect::new(2, 8, 4, 4);
    let clip = Rect::new(0, 0, 32, 24);
    frame(&mut target, 0, ink, (9, 0), clip);
    frame(&mut padded, 16, ink, (9, 0), clip);
    assert_eq!(target.pixel(11, 9), Some(RED));
    assert_eq!(target.pixel(2, 9), Some(WHITE));
    for y in 0..24 {
        for x in 0..32 {
            assert_eq!(
                target.pixel(x, y),
                padded.pixel(x + 16, y + 16),
                "({x},{y})"
            );
        }
    }
}
