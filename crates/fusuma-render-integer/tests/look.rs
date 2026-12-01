//! Writes a picture of the effects to `target/effects.ppm`, to look at. Run by hand:
//! `cargo test --release -p fusuma-render-integer --test look -- --ignored`.
#![allow(clippy::unwrap_used)]

use fusuma_render::effects::{Gradient, Shadow};
use fusuma_render::{Color, PathCmd, Point, Probe, Rect, Renderer};
use fusuma_render_integer::{Embedded, Frame};

#[test]
#[ignore = "writes a picture, run by hand"]
fn look() {
    let (w, h) = (480u16, 320u16);
    let frame = Frame::new(w, h, vec![0u16; usize::from(w) * usize::from(h)]).unwrap();
    let mut r = Embedded::with_layers(frame, vec![0u16; 200 * 120]);
    r.fill_gradient(
        Rect::new(0, 0, 480, 320),
        0,
        Gradient::vertical(Color::rgb(236, 240, 248), Color::rgb(196, 206, 226)),
    )
    .unwrap();
    // A card with a shadow and a gradient with round corners.
    let card = Rect::new(30, 30, 200, 120);
    r.draw_shadow(card, 18, Shadow::drop(40, 10, 110)).unwrap();
    r.fill_gradient(
        card,
        18,
        Gradient::horizontal(Color::rgb(60, 90, 230), Color::rgb(190, 70, 210)),
    )
    .unwrap();
    // A shadow alone, hard and soft.
    r.draw_shadow(Rect::new(270, 40, 80, 60), 10, Shadow::drop(0, 0, 160))
        .unwrap();
    r.draw_shadow(Rect::new(375, 40, 80, 60), 10, Shadow::drop(60, 0, 200))
        .unwrap();
    // Two boxes that overlap: each at half strength, then as one group at half strength.
    let red = Color::rgb(220, 50, 50);
    r.fill_rect(Rect::new(40, 190, 80, 80), 12, red.with_alpha(128))
        .unwrap();
    r.fill_rect(Rect::new(80, 220, 80, 80), 12, red.with_alpha(128))
        .unwrap();
    assert!(r.push_layer(Rect::new(200, 190, 130, 120), 128).unwrap());
    r.fill_rect(Rect::new(200, 190, 80, 80), 12, red).unwrap();
    r.fill_rect(Rect::new(240, 220, 80, 80), 12, red).unwrap();
    r.pop_layer().unwrap();
    // A path, filled.
    let blob = [
        PathCmd::MoveTo(Point::new(400, 190)),
        PathCmd::CubicTo(
            Point::new(470, 190),
            Point::new(470, 300),
            Point::new(400, 300),
        ),
        PathCmd::CubicTo(
            Point::new(350, 300),
            Point::new(350, 190),
            Point::new(400, 190),
        ),
        PathCmd::Close,
    ];
    r.fill_path(&blob, Color::rgb(30, 160, 110)).unwrap();
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for y in 0..i32::from(h) {
        for x in 0..i32::from(w) {
            let c = r.pixel(x, y).unwrap();
            out.extend_from_slice(&[c.r, c.g, c.b]);
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::write(dir.join("effects.ppm"), out).unwrap();
}
