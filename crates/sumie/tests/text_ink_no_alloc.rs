#![allow(clippy::unwrap_used)]
#![cfg(not(feature = "text"))]
//! Unsupported bitmap/no-alloc renderers must report unknown, not empty ink.

use fusuma_render::{Color, Point, Renderer, TextStyle};
use sumie::{Embedded, Frame};

#[test]
fn no_runtime_text_metrics_are_unavailable() {
    let target = Frame::new(8, 8, [0u16; 64]).unwrap();
    let mut r = Embedded::new(target);
    let style = TextStyle::new(8, Color::WHITE);
    assert_eq!(r.measure_text_ink("A", Point::new(0, 0), &style), None);
}
