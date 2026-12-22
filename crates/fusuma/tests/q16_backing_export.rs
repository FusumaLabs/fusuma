#![allow(clippy::unwrap_used)]
#![cfg(all(feature = "png", feature = "text", feature = "fonts-fusuma"))]
//! Operator-only offscreen backing export; not a desktop presentation capture.

use std::{fmt::Write as _, fs, path::Path};

use fusuma::text::{TextEngine, TextMetrics, TextSpacing};
use fusuma_render::{Color, Point, Probe, Rect, Renderer};
use fusuma_ui::{CrossAlign, Style, TextRole, Theme, Tree};
use sumie::Rgba;

const SCREEN: Rect = Rect::new(0, 0, 800, 220);
const SCALES: [u32; 5] = [100, 125, 150, 175, 200];
const SAMPLES: [(&str, TextRole, &str); 5] = [
    ("caption_romanian", TextRole::Caption, "Ăă Șș Țț café naïve"),
    ("caption_hello", TextRole::Caption, "Hello il1 | AV 08:42"),
    ("body_overhang", TextRole::Body, "jfj ÉÅgjypq"),
    ("body_hello", TextRole::Body, "Hello il1 | AV 08:42"),
    ("title_accent", TextRole::Title, "ÎÉlévation Î"),
];

fn surface() -> Rgba {
    let mut surface = sumie::new(SCREEN.w, SCREEN.h).unwrap();
    surface.set_fonts(fusuma::fonts::FontSet::choose(Some("fusuma"), None, None).unwrap());
    surface.set_run_time_text(true);
    surface
}

/// Bounding box of non-background pixels, not renderer-reported glyph bounds.
fn bounds(r: &Rgba, background: Color) -> Rect {
    let (mut left, mut top, mut right, mut bottom) = (SCREEN.w, SCREEN.h, 0, 0);
    for y in 0..SCREEN.h {
        for x in 0..SCREEN.w {
            if r.pixel(x as i32, y as i32).unwrap() != background {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    assert!(left > 0 && top > 0 && left < right && top < bottom);
    assert!(
        right < SCREEN.w && bottom < SCREEN.h,
        "ink touches surface edge"
    );
    Rect::new(left as i32, top as i32, right - left, bottom - top)
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Counts {
    missing: usize,
    extra: usize,
    changed: usize,
    inside: usize,
}

fn category(reference: Color, actual: Color, background: Color, counts: &mut Counts) -> Color {
    if reference == actual {
        Color::BLACK
    } else if reference != background && actual == background {
        counts.missing += 1;
        Color::rgb(255, 0, 0)
    } else if reference == background && actual != background {
        counts.extra += 1;
        Color::rgb(0, 255, 255)
    } else {
        counts.changed += 1;
        Color::rgb(255, 255, 0)
    }
}

/// The two full frames use the same label anchor and are compared without normalization.
fn difference(reference: &Rgba, actual: &Rgba, background: Color, label: Rect) -> (Rgba, Counts) {
    let mut out = surface();
    out.clear(Color::BLACK).unwrap();
    let mut counts = Counts::default();
    for y in 0..SCREEN.h as i32 {
        for x in 0..SCREEN.w as i32 {
            let point = Point::new(x, y);
            let expected = reference.pixel(x, y).unwrap();
            let got = actual.pixel(x, y).unwrap();
            if expected != got && label.contains(point) {
                counts.inside += 1;
            }
            let mark = category(expected, got, background, &mut counts);
            if mark != Color::BLACK {
                out.fill_rect(Rect::new(x, y, 1, 1), 0, mark).unwrap();
            }
        }
    }
    (out, counts)
}

fn export_png(path: &Path, image: &Rgba) {
    let png = sumie::png(image).unwrap();
    // The parent directory must be new; no existing evidence can be overwritten.
    fs::write(path, png).unwrap();
}

/// Record actual font bytes of an independent, same-configured shaping request.
/// This does not expose or attest to the renderer's private selected face.
fn independent_faces(
    dir: &Path,
    key: &str,
    text: &str,
    style: fusuma_render::TextStyle,
    rows: &mut String,
) {
    let mut engine = TextEngine::new();
    engine.set_fonts(fusuma::fonts::FontSet::choose(Some("fusuma"), None, None).unwrap());
    let em = style.font_size.expect("Q16 cases must use explicit em");
    let metrics = TextMetrics::new(em, style.size);
    let layout = engine
        .layout_with_spacing(
            text,
            style.font,
            TextSpacing::new(metrics, style.tracking_64),
        )
        .expect("independent shaped font request");
    assert!(
        !layout.runs.is_empty(),
        "independent shaping returned no runs"
    );
    for (index, run) in layout.runs.iter().enumerate() {
        let file = format!("{key}-independent-run-{index}.font");
        fs::write(dir.join(&file), run.font.data.data()).unwrap();
        writeln!(
            rows,
            "font_run\t{key}\t{index}\t{}\t{}\t{}\t{file}",
            run.font.index,
            run.glyphs.len(),
            run.glyphs.iter().filter(|glyph| glyph.id == 0).count()
        )
        .unwrap();
    }
}

#[test]
fn difference_categories_detect_missing_extra_and_changed_pixels() {
    let mut counts = Counts::default();
    let bg = Color::WHITE;
    let ink = Color::BLACK;
    assert_eq!(category(ink, ink, bg, &mut counts), Color::BLACK);
    assert_eq!(category(ink, bg, bg, &mut counts), Color::rgb(255, 0, 0));
    assert_eq!(category(bg, ink, bg, &mut counts), Color::rgb(0, 255, 255));
    assert_eq!(
        category(ink, Color::rgb(1, 2, 3), bg, &mut counts),
        Color::rgb(255, 255, 0)
    );
    assert_eq!(
        counts,
        Counts {
            missing: 1,
            extra: 1,
            changed: 1,
            inside: 0,
        }
    );
}

#[test]
fn difference_marks_absolute_right_edge_loss_inside_label() {
    let mut reference = surface();
    let mut hosted = surface();
    reference.clear(Color::WHITE).unwrap();
    hosted.clear(Color::WHITE).unwrap();
    reference
        .fill_rect(Rect::new(10, 10, 2, 1), 0, Color::BLACK)
        .unwrap();
    hosted
        .fill_rect(Rect::new(10, 10, 1, 1), 0, Color::BLACK)
        .unwrap();
    let (diff, counts) = difference(&reference, &hosted, Color::WHITE, Rect::new(10, 10, 2, 1));
    assert_eq!(
        counts,
        Counts {
            missing: 1,
            extra: 0,
            changed: 0,
            inside: 1
        }
    );
    assert_eq!(diff.pixel(10, 10), Some(Color::BLACK));
    assert_eq!(diff.pixel(11, 10), Some(Color::rgb(255, 0, 0)));
}

#[test]
#[ignore = "Q16: explicit operator output directory and separate native acceptance required"]
fn q16_export_25_offscreen_backing_cases() {
    let path = std::env::var_os("FUSUMA_Q16_EXPORT_DIR")
        .expect("set FUSUMA_Q16_EXPORT_DIR to a new absolute directory");
    let dir = Path::new(&path);
    assert!(dir.is_absolute(), "output directory must be absolute");
    fs::create_dir(dir).expect("output directory must not already exist; parent must exist");
    let mut rows = String::from(
        "Q16 offscreen CPU backing only; not desktop display or actual renderer font attestation\ncase\tscale\tid\trole\ttext\tstyle\tlabel_rect\tanchor\treference_bounds\thosted_bounds\tmissing\textra\tchanged\tinside\n",
    );
    let mut count = 0;
    for scale in SCALES {
        let theme = Theme::FUSUMA.scaled(scale);
        for (name, role, text) in SAMPLES {
            let key = format!("{scale}-{name}");
            let style = theme.text_style(role);
            let mut reference = surface();
            reference.clear(theme.colors.background).unwrap();
            let mut tree = Tree::<8>::new();
            let root = tree
                .column(None, Style::new().padding(24).align(CrossAlign::Start))
                .unwrap();
            let label = tree.label(Some(root), text, role).unwrap();
            let mut hosted = surface();
            tree.update(&hosted, &theme, SCREEN);
            let rect = tree.rect(label).unwrap();
            assert!(rect.x >= 24 && rect.y >= 24 && rect.right() < SCREEN.right());
            let measured = hosted.measure_text(text, &style);
            assert!(measured.w <= rect.w, "case would be ellipsized");
            let anchor = Point::new(rect.x, rect.y + (rect.h as i32 - measured.h as i32) / 2);
            reference.draw_text(text, anchor, &style).unwrap();
            assert_eq!(
                tree.paint_frame(&mut hosted, &theme, SCREEN).unwrap(),
                Some(SCREEN)
            );
            let reference_bounds = bounds(&reference, theme.colors.background);
            let hosted_bounds = bounds(&hosted, theme.colors.background);
            let (diff, counts) = difference(&reference, &hosted, theme.colors.background, rect);
            export_png(&dir.join(format!("{key}-reference.png")), &reference);
            export_png(&dir.join(format!("{key}-hosted.png")), &hosted);
            export_png(&dir.join(format!("{key}-diff.png")), &diff);
            writeln!(rows, "case\t{scale}\t{name}\t{role:?}\t{text}\t{style:?}\t{rect:?}\t{anchor:?}\t{reference_bounds:?}\t{hosted_bounds:?}\t{}\t{}\t{}\t{}", counts.missing, counts.extra, counts.changed, counts.inside).unwrap();
            independent_faces(dir, &key, text, style, &mut rows);
            count += 1;
        }
    }
    assert_eq!(count, 25);
    fs::write(dir.join("manifest.tsv"), rows).unwrap();
    eprintln!(
        "Q16 wrote 25 offscreen CPU backing cases to {}; no display acceptance implied",
        dir.display()
    );
}
