//! Runtime-mask metrics against actual un-clipped RGBA output.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(feature = "text")]

use fusuma_render::{Align, Color, Font, Point, Probe, Rect, Renderer, TextInkBounds, TextStyle};
use sumie::Rgba;

const W: u32 = 900;
const H: u32 = 160;
const TEXT: &str = "ÎÉlévation Î";
const ANCHOR: Point = Point::new(450, 40);

fn surface() -> Rgba {
    let mut r = sumie::new(W, H).unwrap();
    r.set_fonts(fusuma_fonts::FontSet::choose(Some("fusuma"), None, None).unwrap());
    r.set_run_time_text(true);
    // `new` allocates a transparent target. Do not clear it through the draw-color path.
    assert_eq!(r.pixel(0, 0).unwrap().a, 0);
    r
}

fn actual_ink(r: &Rgba) -> Option<TextInkBounds> {
    let mut ink: Option<TextInkBounds> = None;
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            if r.pixel(x, y).unwrap().a == 0 {
                continue;
            }
            let (x, y) = (i64::from(x), i64::from(y));
            ink = Some(match ink {
                None => TextInkBounds {
                    left: x,
                    top: y,
                    right: x + 1,
                    bottom: y + 1,
                },
                Some(b) => TextInkBounds {
                    left: b.left.min(x),
                    top: b.top.min(y),
                    right: b.right.max(x + 1),
                    bottom: b.bottom.max(y + 1),
                },
            });
        }
    }
    ink
}

#[test]
fn runtime_metrics_match_rendered_pixels_for_alignment_and_translation() {
    for align in [Align::Left, Align::Center, Align::Right] {
        let mut r = surface();
        r.translate(3, 4).unwrap();
        let style = TextStyle::new(64, Color::WHITE)
            .font(Font::SansBold)
            .aligned(align);
        let metrics = r
            .measure_text_ink(TEXT, ANCHOR, &style)
            .expect("runtime glyphs");
        assert_eq!(metrics.advance, r.measure_text(TEXT, &style));
        r.draw_text(TEXT, ANCHOR, &style).unwrap();
        assert_eq!(metrics.ink, actual_ink(&r), "alignment {align:?}");
        let ink = metrics.ink.expect("accented text has ink");
        let left = fusuma_render::left_edge(ANCHOR.x, metrics.advance.w, align);
        let left = i64::from(left) + 3;
        assert!(ink.left < left, "fixture has signed left overhang: {ink:?}");
        assert!(
            ink.right > left + i64::from(metrics.advance.w),
            "fixture has right overhang: {ink:?}"
        );
    }
}

#[test]
fn color_glyph_metrics_use_the_composited_color_mask() {
    let mut r = surface();
    assert!(r.add_fallback_font(include_bytes!("fonts/colr_1.ttf")));
    let style = TextStyle::new(40, Color::WHITE).font(Font::Sans);
    let text = "\u{f0100}";
    let metrics = r
        .measure_text_ink(text, ANCHOR, &style)
        .expect("color glyph metrics");
    assert_eq!(metrics.advance, r.measure_text(text, &style));
    assert!(metrics.ink.is_some(), "color fixture must contain ink");
    r.draw_text(text, ANCHOR, &style).unwrap();
    assert_eq!(metrics.ink, actual_ink(&r));
}

#[test]
fn signed_coverage_is_not_clamped_to_the_surface() {
    let mut r = surface();
    let style = TextStyle::new(64, Color::WHITE).font(Font::SansBold);
    let off_screen = r
        .measure_text_ink(TEXT, Point::new(0, 40), &style)
        .unwrap()
        .ink
        .unwrap();
    let shifted = r
        .measure_text_ink(TEXT, Point::new(20, 40), &style)
        .unwrap()
        .ink
        .unwrap();
    assert!(off_screen.left < 0, "negative ink must not be clamped");
    assert_eq!(shifted.left, off_screen.left + 20);
    assert_eq!(shifted.right, off_screen.right + 20);
    assert_eq!(
        (shifted.top, shifted.bottom),
        (off_screen.top, off_screen.bottom)
    );
}

#[test]
fn metrics_ignore_clip_and_do_not_change_it() {
    let mut r = surface();
    let style = TextStyle::new(32, Color::WHITE).font(Font::SansBold);
    let full = r.measure_text_ink(TEXT, ANCHOR, &style).unwrap();
    assert!(full.ink.is_some());
    r.save().unwrap();
    r.clip(Rect::new(0, 0, 2, 2)).unwrap();
    assert_eq!(r.measure_text_ink(TEXT, ANCHOR, &style), Some(full));
    r.draw_text(TEXT, ANCHOR, &style).unwrap();
    assert_eq!(
        actual_ink(&r),
        None,
        "metric query must not replace the clip"
    );
    r.restore().unwrap();
}

#[test]
fn unknown_is_not_empty_and_invisible_or_space_text_has_no_ink() {
    let mut r = surface();
    let style = TextStyle::new(32, Color::WHITE).font(Font::SansBold);
    let empty = r
        .measure_text_ink("", ANCHOR, &style)
        .expect("runtime empty run");
    assert_eq!(empty.advance, r.measure_text("", &style));
    assert_eq!(empty.ink, None);
    let space = r
        .measure_text_ink(" ", ANCHOR, &style)
        .expect("runtime space");
    assert!(space.advance.w > 0);
    assert_eq!(space.ink, None);
    let transparent = TextStyle::new(32, Color::rgba(255, 255, 255, 0)).font(Font::SansBold);
    assert_eq!(
        r.measure_text_ink(TEXT, ANCHOR, &transparent).unwrap().ink,
        None
    );
    assert_eq!(
        r.measure_text_ink(TEXT, ANCHOR, &style.font(Font::Bitmap)),
        None
    );
    assert_eq!(
        r.measure_text_ink(TEXT, ANCHOR, &style.font(Font::Icons)),
        None
    );
    assert_eq!(
        r.measure_text_ink(TEXT, Point::new(i32::MAX, 0), &style),
        None
    );
    r.set_run_time_text(false);
    assert_eq!(r.measure_text_ink(TEXT, ANCHOR, &style), None);
    r.set_run_time_text(true);
    r.set_fonts(fusuma_fonts::FontSet::NONE);
    assert_eq!(
        r.measure_text_ink(TEXT, ANCHOR, &style),
        None,
        "bitmap fallback is unavailable, not an empty vector run"
    );
}

#[test]
fn arbitrary_affine_is_explicitly_unavailable() {
    let mut r = surface();
    let style = TextStyle::new(32, Color::WHITE).font(Font::SansBold);
    assert!(
        r.transform(fusuma_render::Affine::translate(0.25, 0.25))
            .unwrap()
    );
    assert_eq!(r.measure_text_ink(TEXT, ANCHOR, &style), None);
}
