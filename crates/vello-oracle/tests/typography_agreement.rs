#![cfg(feature = "text")]
#![allow(clippy::unwrap_used)]
//! The Vello oracle must forward one typography request — line height, explicit em, tracking,
//! face and alignment — to measurement, drawing, caret, hit testing and selection, on every face.
//!
//! Both engines shape with Fusuma's `fusuma-text`, so the oracle and the CPU engine must answer
//! the same request identically; the exact comparison below holds the adapter, not the shaper.
//! That shared shaper is also why this is not an independent font oracle, and no GPU,
//! presentation or timing claim follows from it.

use fusuma_render::{Align, Color, Font, Point, Probe, Renderer, TextStyle};
use fusuma_text::{TextEngine, TextMetrics, TextSpacing};

const W: u32 = 260;
const H: u32 = 96;
const TEXT: &str = "Hello AV café";
const BIDI: &str = "ab אב";
const ICONS: &str = "\u{e102}\u{e103}\u{e104}";

/// The vector faces the role set names: regular, medium, semibold, bold and mono.
const FACES: [Font; 5] = [
    Font::Sans,
    Font::SansMedium,
    Font::SansSemibold,
    Font::SansBold,
    Font::Mono,
];

/// Line height, and the explicit em and 1/64 tracking the style asks for with it.
/// `None` is the legacy line-height-derived em; `17` is a fractional 0.265625 px per glyph.
const STYLES: [(u32, Option<(u32, u16)>); 5] = [
    (30, None),
    (30, Some((14, 0))),
    (30, Some((14, 17))),
    (30, Some((18, 255))),
    (18, Some((24, 7))),
];

fn styled(size: u32, font: Font, explicit: Option<(u32, u16)>) -> TextStyle {
    let style = TextStyle::new(size, Color::BLACK).font(font);
    match explicit {
        Some((em, tracking)) => style.typography(em, tracking),
        None => style,
    }
}

/// What the style asks the shaper for, as `TextStyle` documents it: an explicit em and tracking,
/// or `None` for the legacy line-height-derived em.
fn request(style: &TextStyle) -> Option<TextSpacing> {
    style
        .font_size
        .map(|em| TextSpacing::new(TextMetrics::new(em, style.size), style.tracking_64))
}

fn engine() -> TextEngine {
    let mut engine = TextEngine::new();
    engine.set_fonts(fusuma::fonts::FontSet::default());
    engine
}

fn oracle() -> vello_oracle::VelloCpu {
    let mut r = vello_oracle::new(W, H).unwrap();
    r.set_fonts(fusuma::fonts::FontSet::default());
    r
}

fn cpu() -> sumie::Rgba {
    let mut r = sumie::new(W, H).unwrap();
    r.set_fonts(fusuma::fonts::FontSet::default());
    r.set_run_time_text(true);
    r
}

fn spans(
    r: &impl Renderer,
    text: &str,
    style: &TextStyle,
    lo: usize,
    hi: usize,
) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    r.selection_spans(text, style, lo, hi, &mut |a, b| out.push((a, b)));
    out
}

/// How far a pixel is from `background`, on any channel: edge antialiasing is not what this test is about.
fn apart(p: Color, background: Color) -> u8 {
    let d = |a: u8, b: u8| a.abs_diff(b);
    d(p.r, background.r)
        .max(d(p.g, background.g))
        .max(d(p.b, background.b))
        .max(d(p.a, background.a))
}

/// The horizontal extent of the ink, as the first and last visibly lit column. Vello and the CPU
/// engine antialias an edge differently, so a column counts as lit at a coverage well above an
/// edge tap; a face, em or tracking change moves the glyph bodies, not only their fringe.
fn ink_columns(r: &(impl Renderer + Probe), background: Color) -> (i32, i32) {
    let lit = |x: i32| {
        (0..H as i32)
            .filter_map(|y| r.pixel(x, y))
            .any(|p| apart(p, background) >= 16)
    };
    let mut first = None;
    let mut last = None;
    for x in 0..W as i32 {
        if lit(x) {
            first.get_or_insert(x);
            last = Some(x);
        }
    }
    (first.unwrap_or(-1), last.unwrap_or(-1))
}

fn picture(text: &str, style: &TextStyle) -> Vec<Color> {
    let mut r = oracle();
    r.clear(Color::WHITE).unwrap();
    r.draw_text(text, Point::new(4, 4), style).unwrap();
    (0..H as i32)
        .flat_map(|y| (0..W as i32).map(move |x| (x, y)))
        .map(|(x, y)| r.pixel(x, y).unwrap())
        .collect()
}

#[test]
fn every_face_forwards_size_tracking_caret_hit_and_selection() {
    let mut engine = engine();
    let oracle = oracle();
    let cpu = cpu();
    let mut checked = 0;
    for font in FACES {
        for (size, explicit) in STYLES {
            let style = styled(size, font, explicit);
            let spacing = request(&style);
            for text in [TEXT, BIDI] {
                let expected = match explicit {
                    Some(_) => engine
                        .measure_with_spacing(text, font, spacing.expect("an explicit style"))
                        .expect("the shaper accepts these metrics"),
                    None => engine
                        .measure(text, font, size)
                        .expect("the shaper has this face"),
                };
                assert_eq!(
                    oracle.measure_text(text, &style),
                    expected,
                    "oracle measure [{font:?} {size} {explicit:?}] {text:?}"
                );
                assert_eq!(
                    cpu.measure_text(text, &style),
                    expected,
                    "CPU measure [{font:?} {size} {explicit:?}] {text:?}"
                );
                for at in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
                    let shaped = match explicit {
                        Some(_) => engine
                            .caret_x_with_spacing(
                                text,
                                font,
                                spacing.expect("an explicit style"),
                                at,
                            )
                            .expect("the shaper accepts these metrics"),
                        None => engine
                            .caret_x(text, font, size, at)
                            .expect("the shaper has this face"),
                    };
                    let wanted = shaped.max(0.0).round() as u32;
                    assert_eq!(
                        oracle.caret_x(text, &style, at),
                        wanted,
                        "oracle caret {at} [{font:?} {size} {explicit:?}] {text:?}"
                    );
                    assert_eq!(
                        cpu.caret_x(text, &style, at),
                        wanted,
                        "CPU caret {at} [{font:?} {size} {explicit:?}] {text:?}"
                    );
                    checked += 1;
                }
                for x in 0..200 {
                    let shaped = match explicit {
                        Some(_) => engine
                            .index_at_with_spacing(
                                text,
                                font,
                                spacing.expect("an explicit style"),
                                x as f32,
                            )
                            .expect("the shaper accepts these metrics"),
                        None => engine
                            .index_at(text, font, size, x as f32)
                            .expect("the shaper has this face"),
                    };
                    assert_eq!(
                        oracle.index_at(text, &style, x),
                        shaped,
                        "oracle hit {x} [{font:?} {size} {explicit:?}] {text:?}"
                    );
                    assert_eq!(
                        cpu.index_at(text, &style, x),
                        shaped,
                        "CPU hit {x} [{font:?} {size} {explicit:?}] {text:?}"
                    );
                }
                for (lo, hi) in [(0, text.len()), (2, 5), (1, text.len())] {
                    let shaped: Vec<(i32, i32)> = match explicit {
                        Some(_) => engine
                            .selection_spans_with_spacing(
                                text,
                                font,
                                spacing.expect("an explicit style"),
                                lo,
                                hi,
                            )
                            .expect("the shaper accepts these metrics")
                            .iter()
                            .map(|(a, b)| (a.round() as i32, b.round() as i32))
                            .collect(),
                        None => engine
                            .selection_spans(text, font, size, lo, hi)
                            .expect("the shaper has this face")
                            .iter()
                            .map(|(a, b)| (a.round() as i32, b.round() as i32))
                            .collect(),
                    };
                    assert_eq!(
                        spans(&oracle, text, &style, lo, hi),
                        shaped,
                        "oracle spans {lo}..{hi} [{font:?} {size} {explicit:?}] {text:?}"
                    );
                    assert_eq!(
                        spans(&cpu, text, &style, lo, hi),
                        shaped,
                        "CPU spans {lo}..{hi} [{font:?} {size} {explicit:?}] {text:?}"
                    );
                }
            }
        }
    }
    // Every char boundary of both runs, for every face and style: the matrix is not vacuous.
    let boundaries = TEXT.chars().count() + 1 + BIDI.chars().count() + 1;
    assert_eq!(checked, FACES.len() * STYLES.len() * boundaries);
}

#[test]
fn weight_face_and_fractional_tracking_change_the_shape() {
    let mut engine = engine();
    let text = TEXT;
    let mut widths = Vec::new();
    for font in FACES {
        let style = styled(30, font, Some((14, 17)));
        let measured = engine
            .measure_with_spacing(text, font, request(&style).expect("an explicit style"))
            .expect("the shaper accepts these metrics");
        assert_eq!(oracle().measure_text(text, &style), measured);
        widths.push((font, measured.w));
    }
    // Faces are forwarded, not folded into one: a dropped face measures like the regular one.
    let sans = widths[0].1;
    let medium = widths[1].1;
    let semibold = widths[2].1;
    assert!(sans < medium, "medium must advance further than regular");
    assert!(
        medium < semibold,
        "semibold must advance further than medium"
    );
    assert!(
        widths
            .iter()
            .any(|(font, w)| *font == Font::Mono && *w > semibold),
        "mono must be its own face: {widths:?}"
    );
    let bold = engine
        .measure(text, Font::SansBold, 30)
        .expect("the shaper has the bold face in legacy sizing")
        .w;
    let regular = engine.measure(text, Font::Sans, 30).expect("regular").w;
    assert_ne!(bold, regular, "a legacy style keeps the face too");

    // Fractional tracking (17/64 px) is not a whole pixel and still reaches the advance.
    let frac = styled(30, Font::Sans, Some((14, 17)));
    let whole = styled(30, Font::Sans, Some((14, 0)));
    assert_eq!(frac.tracking_64 % 64, 17);
    let spaced = oracle().measure_text(text, &frac);
    let tight = oracle().measure_text(text, &whole);
    assert!(
        spaced.w > tight.w,
        "fractional tracking must widen the run: {spaced:?} against {tight:?}"
    );
    assert_eq!(
        oracle().caret_x(text, &whole, text.len()),
        tight.w,
        "with no tracking the end caret is the advance"
    );
    assert!(oracle().caret_x(text, &frac, text.len()) > tight.w);
    // The largest tracking cannot overflow or wrap into a shortcut.
    let most = styled(30, Font::Sans, Some((14, 255)));
    assert!(oracle().measure_text(text, &most).w > spaced.w);

    // Painting forwards the same request it measured: em, tracking and face all reach the pixels.
    let legacy = styled(30, Font::Sans, None);
    let painted = picture(text, &frac);
    assert_ne!(
        painted,
        picture(text, &legacy),
        "drawing kept the legacy em"
    );
    assert_ne!(
        painted,
        picture(text, &whole),
        "drawing dropped the tracking"
    );
    assert_ne!(
        painted,
        picture(text, &styled(30, Font::Sans, Some((18, 17)))),
        "drawing kept the legacy em instead of the explicit one"
    );
    assert_ne!(
        painted,
        picture(text, &styled(30, Font::SansBold, Some((14, 17)))),
        "drawing dropped the face"
    );
}

#[test]
fn regression_an_explicit_typography_style_keeps_the_icon_font() {
    let icons = TextStyle::new(20, Color::BLACK).font(Font::Icons);
    let styled = icons.typography(14, 32);
    let bitmap = TextStyle::new(20, Color::BLACK)
        .font(Font::Bitmap)
        .typography(14, 32);
    let oracle = oracle();
    // An icon is one line-height square per glyph, as the bitmap font's stand-in is not.
    assert_eq!(
        oracle.measure_text(ICONS, &styled),
        oracle.measure_text(ICONS, &icons),
        "explicit em must not change the icon grid"
    );
    assert_eq!(oracle.measure_text(ICONS, &icons).h, 20);
    assert_eq!(
        oracle.measure_text(ICONS, &icons).w,
        3 * 20,
        "three icons of one line height"
    );
    let cpu = cpu();
    assert_eq!(
        cpu.measure_text(ICONS, &styled),
        oracle.measure_text(ICONS, &styled),
        "the CPU engine draws the same icon square"
    );
    // Editing follows the same square grid, not the bitmap font's advances: a caret after three
    // icons stands at the measured width, which is where the CPU engine puts it too.
    let width = oracle.measure_text(ICONS, &styled).w;
    assert_eq!(
        oracle.caret_x(ICONS, &styled, ICONS.len()),
        width,
        "the end caret is not the advance the icon run was measured at"
    );
    for (n, at) in ICONS
        .char_indices()
        .map(|(i, _)| i)
        .chain([ICONS.len()])
        .enumerate()
    {
        let wanted = u32::try_from(n).unwrap() * 20;
        assert_eq!(oracle.caret_x(ICONS, &styled, at), wanted, "caret {n}");
        assert_eq!(
            oracle.caret_x(ICONS, &styled, at),
            oracle.caret_x(ICONS, &icons, at)
        );
        assert_eq!(
            oracle.caret_x(ICONS, &styled, at),
            cpu.caret_x(ICONS, &styled, at)
        );
        assert_eq!(oracle.index_at(ICONS, &styled, wanted as i32), at);
        assert_eq!(
            oracle.index_at(ICONS, &styled, wanted as i32),
            cpu.index_at(ICONS, &styled, wanted as i32)
        );
    }
    assert_eq!(
        spans(&oracle, ICONS, &styled, 0, ICONS.len()),
        vec![(0, i32::try_from(width).unwrap())],
        "a whole icon run is one selection span"
    );
    assert_eq!(
        spans(&oracle, ICONS, &styled, 0, ICONS.len()),
        spans(&cpu, ICONS, &styled, 0, ICONS.len())
    );
    assert_eq!(
        spans(&oracle, ICONS, &styled, 0, ICONS.len()),
        spans(&oracle, ICONS, &icons, 0, ICONS.len())
    );
    let icons_picture = picture(ICONS, &icons);
    let styled_picture = picture(ICONS, &styled);
    assert!(
        icons_picture.iter().filter(|p| **p != Color::WHITE).count() > 0,
        "the fixture must paint icon ink"
    );
    assert_eq!(
        styled_picture, icons_picture,
        "the icon font must survive an explicit typography style"
    );
    assert_ne!(
        styled_picture,
        picture(ICONS, &bitmap),
        "the characters must not fall back to the bitmap font (a replacement glyph)"
    );
}

#[test]
fn line_height_alignment_empty_text_and_zero_metrics_keep_their_contract() {
    let mut engine = engine();
    let style = styled(30, Font::Sans, Some((14, 17)));
    // The block height is the line height, not the em, and a newline is a second line of it.
    let one_line = engine
        .measure_with_spacing(
            "ab",
            Font::Sans,
            request(&style).expect("an explicit style"),
        )
        .expect("two glyphs");
    let two_lines = oracle().measure_text("a\nb", &style);
    assert_eq!(two_lines.h, 2 * one_line.h, "two lines of the line height");
    assert_eq!(two_lines.h, 60);
    assert_ne!(two_lines.h, 2 * 14, "the em does not set the line");
    assert_eq!(cpu().measure_text("a\nb", &style), two_lines);
    // An empty run still asks for one line of the line height.
    assert_eq!(oracle().measure_text("", &style).h, 30);
    assert_eq!(oracle().measure_text("", &style).w, 0);
    assert_eq!(
        cpu().measure_text("", &style),
        oracle().measure_text("", &style)
    );

    // Alignment moves the measured box, and both adapters agree on where the ink lands.
    let anchor = 100;
    let mut seen = Vec::new();
    for align in [Align::Left, Align::Center, Align::Right] {
        let aligned = style.aligned(align);
        let mut a = oracle();
        a.clear(Color::WHITE).unwrap();
        a.draw_text("AV", Point::new(anchor, 10), &aligned).unwrap();
        let mut b = cpu();
        b.clear(Color::WHITE).unwrap();
        b.draw_text("AV", Point::new(anchor, 10), &aligned).unwrap();
        let (first, last) = ink_columns(&a, Color::WHITE);
        assert_eq!((first, last), ink_columns(&b, Color::WHITE), "{align:?}");
        assert!(first >= 0 && last >= first, "{align:?} painted nothing");
        seen.push((align, first, last));
    }
    let (left, center, right) = (seen[0], seen[1], seen[2]);
    assert!(left.1 >= 100, "left-aligned ink starts at the anchor");
    assert!(right.2 < 100, "right-aligned ink ends before the anchor");
    assert!(
        center.1 < left.1 && center.2 > right.2,
        "centred ink straddles both: {seen:?}"
    );

    // A zero line height cannot shape: both adapters keep the bitmap fallback for it.
    let broken = TextStyle::new(0, Color::BLACK).typography(14, 17);
    assert_eq!(
        oracle().measure_text("A", &broken),
        cpu().measure_text("A", &broken)
    );
    assert_eq!(
        oracle().measure_text("A", &broken),
        oracle().measure_text("A", &TextStyle::new(0, Color::BLACK)),
        "the bitmap fallback, not an invented line"
    );
}
