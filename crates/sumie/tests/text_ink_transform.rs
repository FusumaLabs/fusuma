//! A transformed runtime glyph must not be cropped to its layout advance.
#![cfg(feature = "text")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_render::{Affine, Color, Font, Point, Probe, Rect, Renderer, TextStyle};
use sumie::Rgba;

const W: u32 = 180;
const H: u32 = 130;
const AT: Point = Point::new(50, 25);
const GLYPH: &str = "\u{f0100}";
const SCREEN: Rect = Rect::new(0, 0, W, H);

// The checked-in COLRv1 fixture's glyph 8 maps U+F0100. Retain all of its
// contours and paint, but narrow its horizontal advance from 1000 to 100 font
// units. This represents a legitimate overhanging glyph without adding a font.
fn overhanging_font() -> &'static [u8] {
    let mut font = include_bytes!("fonts/colr_1.ttf").to_vec();
    let u16_at = |p: usize| u16::from_be_bytes([font[p], font[p + 1]]);
    let count = usize::from(u16_at(4));
    let table = (0..count)
        .map(|i| 12 + i * 16)
        .find(|&p| &font[p..p + 4] == b"hmtx")
        .expect("hmtx table");
    let offset = u32::from_be_bytes(font[table + 8..table + 12].try_into().unwrap()) as usize;
    let advance = offset + 8 * 4;
    assert_eq!(&font[advance..advance + 2], &1000u16.to_be_bytes());
    font[advance..advance + 2].copy_from_slice(&100u16.to_be_bytes());
    Box::leak(font.into_boxed_slice())
}

fn surface(font: &'static [u8]) -> Rgba {
    let mut r = sumie::new(W, H).unwrap();
    r.set_fonts(fusuma_fonts::FontSet::choose(Some("fusuma"), None, None).unwrap());
    r.set_run_time_text(true);
    assert!(r.add_fallback_font(font));
    r.clear(Color::BLACK).unwrap();
    r
}

fn paint(r: &mut Rgba, text: &str, clip: Rect, style: &TextStyle) {
    r.save().unwrap();
    r.clip(clip).unwrap();
    assert!(r.transform(Affine::translate(0.0625, 0.0)).unwrap());
    r.draw_text(text, AT, style).unwrap();
    r.restore().unwrap();
}

#[test]
fn regression_transformed_overhang_survives_scratch_clip_and_repaint() {
    let font = overhanging_font();
    let style = TextStyle::new(64, Color::WHITE).font(Font::Sans);
    let mut source = surface(font);
    let metrics = source
        .measure_text_ink(GLYPH, AT, &style)
        .expect("runtime ink");
    let ink = metrics.ink.expect("fixture has ink");
    let old_right = i64::from(AT.x) + i64::from(metrics.advance.w) + 64 / 2 + 2;
    assert!(
        ink.right > old_right + 1,
        "fixture must exceed old scratch: {ink:?}"
    );
    source.draw_text(GLYPH, AT, &style).unwrap();

    let mut whole = surface(font);
    paint(&mut whole, GLYPH, SCREEN, &style);
    let mut witness = None;
    for y in 0..H as i32 {
        for x in (old_right as i32 + 1)..W as i32 {
            let p = source.pixel(x, y).unwrap();
            // Avoid near-transparent edge samples when comparing a fractional shift.
            if p.r.max(p.g).max(p.b) > 40 && whole.pixel(x, y).unwrap() != Color::BLACK {
                witness = Some(Point::new(x, y));
                break;
            }
        }
        if witness.is_some() {
            break;
        }
    }
    assert!(
        witness.is_some(),
        "overhang must survive the transformed scratch"
    );

    // Caller clipping is still authoritative, including where the glyph overhangs.
    let clip = Rect::new(45, 0, 50, H);
    let mut clipped = surface(font);
    paint(&mut clipped, GLYPH, clip, &style);
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            let expected = if clip.contains(Point::new(x, y)) {
                whole.pixel(x, y).unwrap()
            } else {
                Color::BLACK
            };
            assert_eq!(clipped.pixel(x, y).unwrap(), expected, "clip ({x},{y})");
        }
    }

    // A changed run, repainted only within its conservative host damage, agrees
    // with an independent fresh frame; the old overhang is no longer visible.
    let damage = Rect::new(40, 0, 90, H);
    whole.save().unwrap();
    whole.clip(damage).unwrap();
    whole.fill_rect(damage, 0, Color::BLACK).unwrap();
    whole.restore().unwrap();
    paint(&mut whole, "i", damage, &style);
    let mut fresh = surface(font);
    paint(&mut fresh, "i", SCREEN, &style);
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            assert_eq!(whole.pixel(x, y), fresh.pixel(x, y), "repaint ({x},{y})");
        }
    }
}
