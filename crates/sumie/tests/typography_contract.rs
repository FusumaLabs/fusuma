#![allow(clippy::unwrap_used)]
//! The standard text style must select the same layout for geometry and paint.

#[cfg(feature = "text")]
use fusuma_render::Rect;
use fusuma_render::{Color, Font, Point, Probe, Renderer, TextStyle};
use sumie::{Embedded, Frame};

#[test]
#[cfg(feature = "text")]
fn regression_styled_typography_matches_explicit_shaping_on_rgb565() {
    use sumie::{TextMetrics, TextSpacing};
    let mut standard = Embedded::new(Frame::new(192, 64, [0u16; 192 * 64]).unwrap());
    let mut explicit = Embedded::new(Frame::new(192, 64, [0u16; 192 * 64]).unwrap());
    let fonts = fusuma_fonts::FontSet::choose(Some("fusuma"), None, None).unwrap();
    for r in [&mut standard, &mut explicit] {
        r.set_fonts(fonts);
        r.set_run_time_text(true);
        r.clear(Color::BLACK).unwrap();
        r.clip(Rect::new(0, 0, 96, 64)).unwrap();
        r.translate(3, 2).unwrap();
    }
    let text = "AV Îé אב";
    let style = TextStyle::new(28, Color::WHITE)
        .font(Font::Sans)
        .typography(18, 32);
    let spacing = TextSpacing::new(TextMetrics::new(18, 28), 32);
    let measured = explicit
        .measure_text_with_spacing(text, &style, spacing)
        .unwrap();
    assert_eq!(standard.measure_text(text, &style), measured);
    let at = Point::new(8, 10);
    assert_eq!(
        standard.measure_text_ink(text, at, &style).unwrap().advance,
        measured
    );
    standard.draw_text(text, at, &style).unwrap();
    assert_eq!(
        explicit
            .draw_text_with_spacing(text, at, &style, spacing)
            .unwrap(),
        Some(measured)
    );
    let mut lit = 0;
    for y in 0..64 {
        for x in 0..192 {
            let actual = standard.pixel(x, y);
            assert_eq!(actual, explicit.pixel(x, y), "RGB565 at ({x},{y})");
            if actual != Some(Color::BLACK) {
                lit += 1;
            }
        }
    }
    assert!(lit > 0);
}

#[test]
#[cfg(not(feature = "text"))]
fn regression_bitmap_fallback_does_not_invent_spacing() {
    let mut legacy = Embedded::new(Frame::new(96, 32, [0u16; 96 * 32]).unwrap());
    let mut requested = Embedded::new(Frame::new(96, 32, [0u16; 96 * 32]).unwrap());
    let original = TextStyle::new(15, Color::WHITE).font(Font::Sans);
    let style = original.typography(11, 32);
    let text = "Fallback";
    assert_eq!(
        legacy.measure_text(text, &original),
        requested.measure_text(text, &style)
    );
    assert_eq!(
        legacy.caret_x(text, &original, 3),
        requested.caret_x(text, &style, 3)
    );
    legacy.draw_text(text, Point::new(0, 0), &original).unwrap();
    requested.draw_text(text, Point::new(0, 0), &style).unwrap();
    for y in 0..32 {
        for x in 0..96 {
            assert_eq!(legacy.pixel(x, y), requested.pixel(x, y));
        }
    }
}

#[cfg(feature = "text")]
#[test]
fn regression_styled_text_falls_back_when_strict_shaping_refuses() {
    use sumie::{TextMetrics, TextSpacing};

    let mut r = Embedded::new(Frame::new(128, 48, [0u16; 128 * 48]).unwrap());
    let fonts = fusuma_fonts::FontSet::choose(Some("fusuma"), None, None).unwrap();
    r.set_fonts(fonts);
    let text = "Fallback";
    let at = Point::new(2, 2);
    let metrics = TextMetrics::new(16, 24);
    let strict = TextSpacing::new(metrics, 64);
    let style = TextStyle::new(24, Color::WHITE).typography(16, 64);

    // The strict query explicitly refuses disabled runtime text. The common
    // renderer must still paint its chosen fallback and measure it consistently.
    r.set_run_time_text(false);
    assert_eq!(r.measure_text_with_spacing(text, &style, strict), None);
    assert_eq!(
        r.draw_text_with_spacing(text, at, &style, strict).unwrap(),
        None
    );
    let measured = r.measure_text(text, &style);
    assert!(measured.w > 0 && measured.h > 0);
    r.clear(Color::BLACK).unwrap();
    r.draw_text(text, at, &style).unwrap();
    assert!((0..48).any(|y| (0..128).any(|x| r.pixel(x, y) != Some(Color::BLACK))));

    // A zero-em request is likewise refused by the strict interface; normal
    // renderer calls use fallback rather than pretending that it was shaped.
    r.set_run_time_text(true);
    let invalid = TextStyle::new(24, Color::WHITE).typography(0, 64);
    let bad = TextSpacing::new(TextMetrics::new(0, 24), 64);
    assert_eq!(r.measure_text_with_spacing(text, &invalid, bad), None);
    assert_eq!(
        r.draw_text_with_spacing(text, at, &invalid, bad).unwrap(),
        None
    );
    assert!(r.measure_text(text, &invalid).w > 0);
    r.clear(Color::BLACK).unwrap();
    r.draw_text(text, at, &invalid).unwrap();
    assert!((0..48).any(|y| (0..128).any(|x| r.pixel(x, y) != Some(Color::BLACK))));
}
