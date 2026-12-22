#![cfg(feature = "text")]
#![allow(clippy::unwrap_used)]
//! The adapter must pass the same typography request to Vello drawing and editing.
//! Both engines use Fusuma's text shaper; this checks adapter forwarding and Vello's
//! rasterization, not independent text shaping or a physical GPU.

use fusuma_render::{Color, Font, Point, Probe, Renderer, TextStyle};
use fusuma_text::{TextEngine, TextMetrics, TextSpacing};

const TEXT: &str = "Hello AV café";

fn oracle() -> vello_oracle::VelloCpu {
    let mut r = vello_oracle::new(240, 80).unwrap();
    r.set_fonts(fusuma::fonts::FontSet::default());
    r
}

fn spans(r: &impl Renderer, style: &TextStyle) -> Vec<(i32, i32)> {
    let mut result = Vec::new();
    r.selection_spans(TEXT, style, 0, TEXT.len(), &mut |a, b| result.push((a, b)));
    result
}

fn picture(style: &TextStyle) -> Vec<Color> {
    let mut r = oracle();
    r.clear(Color::WHITE).unwrap();
    r.draw_text(TEXT, Point::new(8, 8), style).unwrap();
    (0..80)
        .flat_map(|y| (0..240).map(move |x| (x, y)))
        .map(|(x, y)| r.pixel(x, y).unwrap())
        .collect()
}

#[test]
fn explicit_size_and_tracking_reach_every_vector_text_path() {
    let style = TextStyle::new(30, Color::BLACK)
        .font(Font::Sans)
        .typography(14, 128);
    let no_spacing = style.typography(14, 0);
    let bigger = style.typography(22, 128);
    let legacy = TextStyle::new(30, Color::BLACK).font(Font::Sans);
    let spacing = TextSpacing::new(TextMetrics::new(14, 30), 128);
    let mut engine = TextEngine::new();
    engine.set_fonts(fusuma::fonts::FontSet::default());
    let mut r = oracle();
    let mut sumie = sumie::new(240, 80).unwrap();
    sumie.set_fonts(fusuma::fonts::FontSet::default());
    sumie.set_run_time_text(true);
    let measured = engine
        .measure_with_spacing(TEXT, Font::Sans, spacing)
        .unwrap();
    assert_eq!(r.measure_text(TEXT, &style), measured);
    assert_eq!(sumie.measure_text(TEXT, &style), measured);
    assert_ne!(
        measured,
        r.measure_text(TEXT, &no_spacing),
        "tracking witness"
    );
    assert_ne!(
        measured,
        r.measure_text(TEXT, &bigger),
        "explicit em witness"
    );
    assert_ne!(measured, r.measure_text(TEXT, &legacy), "legacy em witness");
    for at in TEXT.char_indices().map(|(i, _)| i).chain([TEXT.len()]) {
        let expected = engine
            .caret_x_with_spacing(TEXT, Font::Sans, spacing, at)
            .unwrap();
        assert_eq!(
            r.caret_x(TEXT, &style, at),
            expected.max(0.0).round() as u32
        );
        assert_eq!(sumie.caret_x(TEXT, &style, at), r.caret_x(TEXT, &style, at));
    }
    let mut differing_hits = 0;
    let mut differing_size_hits = 0;
    for x in 0..180 {
        let expected = engine
            .index_at_with_spacing(TEXT, Font::Sans, spacing, x as f32)
            .unwrap();
        assert_eq!(r.index_at(TEXT, &style, x), expected);
        assert_eq!(sumie.index_at(TEXT, &style, x), expected);
        differing_hits +=
            usize::from(r.index_at(TEXT, &style, x) != r.index_at(TEXT, &no_spacing, x));
        differing_size_hits +=
            usize::from(r.index_at(TEXT, &style, x) != r.index_at(TEXT, &bigger, x));
    }
    assert!(differing_hits > 0, "hit-test tracking witness");
    assert!(differing_size_hits > 0, "hit-test em-size witness");
    let expected: Vec<_> = engine
        .selection_spans_with_spacing(TEXT, Font::Sans, spacing, 0, TEXT.len())
        .unwrap()
        .iter()
        .map(|(a, b)| (a.round() as i32, b.round() as i32))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(spans(&r, &style), expected);
    assert_eq!(spans(&sumie, &style), expected);
    assert_ne!(
        spans(&r, &style),
        spans(&r, &no_spacing),
        "selection tracking witness"
    );
    assert_ne!(
        spans(&r, &style),
        spans(&r, &bigger),
        "selection em-size witness"
    );
    assert_ne!(
        r.caret_x(TEXT, &style, TEXT.len()),
        r.caret_x(TEXT, &no_spacing, TEXT.len()),
        "caret tracking witness"
    );
    assert_ne!(
        r.caret_x(TEXT, &style, TEXT.len()),
        r.caret_x(TEXT, &bigger, TEXT.len()),
        "caret em-size witness"
    );
    let styled = picture(&style);
    assert!(
        styled.iter().any(|pixel| *pixel != Color::WHITE),
        "Vello produced actual ink"
    );
    assert_ne!(
        styled,
        picture(&legacy),
        "explicit metrics must affect Vello pixels"
    );
    assert_ne!(
        styled,
        picture(&no_spacing),
        "tracking must affect Vello pixels"
    );
    assert_ne!(
        styled,
        picture(&bigger),
        "explicit em must affect Vello pixels"
    );
    // This backend cannot supply signed glyph bounds. The trait default must stay
    // unavailable, not guess bounds from the advance or silently claim no ink.
    assert_eq!(r.measure_text_ink(TEXT, Point::new(8, 8), &style), None);
}

#[test]
fn legacy_and_unavailable_fonts_keep_their_fallback_contract() {
    let mut r = oracle();
    let legacy = TextStyle::new(24, Color::BLACK);
    let mut ignored_tracking = legacy;
    ignored_tracking.tracking_64 = 128;
    assert_eq!(
        r.measure_text(TEXT, &legacy),
        r.measure_text(TEXT, &ignored_tracking)
    );
    assert_eq!(picture(&legacy), picture(&ignored_tracking));
    assert_eq!(
        r.caret_x(TEXT, &legacy, 5),
        r.caret_x(TEXT, &ignored_tracking, 5)
    );
    assert_eq!(
        r.index_at(TEXT, &legacy, 30),
        r.index_at(TEXT, &ignored_tracking, 30)
    );
    assert_eq!(spans(&r, &legacy), spans(&r, &ignored_tracking));

    let bitmap = legacy.font(Font::Bitmap);
    let styled_bitmap = bitmap.typography(14, 128);
    assert_eq!(
        r.measure_text(TEXT, &bitmap),
        r.measure_text(TEXT, &styled_bitmap)
    );
    assert_eq!(picture(&bitmap), picture(&styled_bitmap));
    assert_eq!(
        r.caret_x(TEXT, &bitmap, 5),
        r.caret_x(TEXT, &styled_bitmap, 5)
    );
    assert_eq!(
        r.index_at(TEXT, &bitmap, 30),
        r.index_at(TEXT, &styled_bitmap, 30)
    );
    assert_eq!(spans(&r, &bitmap), spans(&r, &styled_bitmap));

    // Explicit invalid vector metrics cannot shape and take the same bitmap fallback.
    let invalid = legacy.typography(0, 128);
    assert_eq!(
        r.measure_text(TEXT, &invalid),
        r.measure_text(TEXT, &bitmap)
    );
    assert_eq!(picture(&invalid), picture(&bitmap));
    r.set_fonts(fusuma::fonts::FontSet::NONE);
    assert_eq!(
        r.measure_text(TEXT, &legacy.typography(14, 128)),
        r.measure_text(TEXT, &bitmap)
    );
}
