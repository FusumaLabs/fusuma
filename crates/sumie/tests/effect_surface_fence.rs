//! A surface-aware planner fence and an independent shifted rendering control.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Filter, Probe, Rect, Renderer};
use sumie::effect_bounds::{Scope, plan, plan_inside_surface};

const INK: Rect = Rect::new(-6, 8, 4, 4);
const SHADOW: Filter = Filter::DropShadow {
    offset: (9, 0),
    sigma: 0,
    color: Color::rgba(255, 0, 0, 255),
};
const BLACK: Color = Color::rgba(0, 0, 0, 255);
const RED: Color = Color::rgba(255, 0, 0, 255);

fn frame(r: &mut sumie::Rgba, dx: i32) {
    r.clear(BLACK).unwrap();
    r.translate(dx, 0).unwrap();
    // Same local output viewport, but the wider surface captures the negative-x ink.
    r.clip(Rect::new(0, 0, 32, 24)).unwrap();
    assert!(r.push_filter_layer(INK, SHADOW).unwrap());
    r.fill_rect(INK, 0, Color::rgba(255, 255, 255, 255))
        .unwrap();
    r.pop_layer().unwrap();
}

#[test]
fn off_surface_shadow_input_is_not_qualified_by_surface_fence() {
    let mut surface = sumie::new(32, 24).unwrap();
    let mut padded = sumie::new(64, 24).unwrap();
    frame(&mut surface, 0);
    frame(&mut padded, 16);

    // Independently expected opaque shadow at local x=3..7, y=8..12:
    // the opaque white rectangle moved nine pixels, over black.
    assert_eq!(padded.pixel(19, 9), Some(RED));
    assert_eq!(padded.pixel(18, 9), Some(BLACK));
    assert_eq!(padded.pixel(23, 9), Some(BLACK));
    // Today's surface-bounded production group cannot capture the original ink.
    assert_eq!(surface.pixel(3, 9), Some(BLACK));
    assert_ne!(surface.pixel(3, 9), padded.pixel(19, 9));

    // Existing mathematical bounds alone accept it; the new fence declines it.
    assert!(plan(INK, SHADOW, Scope::Isolated).is_some());
    assert!(plan_inside_surface(INK, SHADOW, Scope::Isolated, (32, 24)).is_none());
    assert!(
        plan_inside_surface(Rect::new(0, 8, 4, 4), SHADOW, Scope::Isolated, (32, 24)).is_some()
    );
}
