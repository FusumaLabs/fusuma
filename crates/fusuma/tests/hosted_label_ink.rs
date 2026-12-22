#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(all(feature = "sumie", feature = "text", feature = "fonts-fusuma"))]
//! Hosted partial repaint against a fresh full frame, with an independent glyph-ink probe.
//!
//! Hosted labels keep permitted ink; the gauge regression checks a separate clipped consumer.

use fusuma_render::{Color, Font, Point, Probe, Rect, Renderer, Size, TextInkBounds};
use fusuma_ui::{CrossAlign, NodeId, Style, TextRole, Theme, Tree};
use sumie::Rgba;

const W: u32 = 800;
const H: u32 = 220;
const SCREEN: Rect = Rect::new(0, 0, W, H);
const ORIGIN: Point = Point::new(48, 48);
const LONG: &str = "ÎÉlévation Î";
const SHORT: &str = "Hi";

fn theme() -> Theme {
    let mut theme = Theme::DARK;
    theme.fonts.title = Font::SansBold;
    theme.text.title = fusuma_ui::RoleMetrics::new(53, 64, 0);
    theme
}

fn surface(runtime: bool) -> Rgba {
    let mut r = sumie::new(W, H).unwrap();
    r.set_fonts(fusuma::fonts::FontSet::choose(Some("fusuma"), None, None).unwrap());
    r.set_run_time_text(runtime);
    r
}

fn pixels(r: &Rgba) -> Vec<Color> {
    (0..H as i32)
        .flat_map(|y| (0..W as i32).map(move |x| (x, y)))
        .map(|(x, y)| r.pixel(x, y).unwrap())
        .collect()
}

fn tree(text: &str, role: TextRole) -> (Tree<8>, NodeId) {
    let mut t = Tree::new();
    let root = t
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let label = t.label(Some(root), text, role).unwrap();
    (t, label)
}

/// The renderer's un-clipped ink outside its own measured layout box, in screen coordinates.
/// This checks actual non-background pixels, not just the font's outline bounds.
fn outside_ink(theme: &Theme) -> (Size, Vec<Point>) {
    let mut r = surface(true);
    r.clear(Color::BLACK).unwrap();
    let mut style = theme.text_style(TextRole::Title);
    style.color = Color::WHITE;
    let size = r.measure_text(LONG, &style);
    let metrics = r
        .measure_text_ink(LONG, ORIGIN, &style)
        .expect("runtime glyph metrics should be available");
    assert_eq!(metrics.advance, size);
    let measured = Rect::new(ORIGIN.x, ORIGIN.y, size.w, size.h);
    r.draw_text(LONG, ORIGIN, &style).unwrap();
    let mut outside = Vec::new();
    let mut actual: Option<TextInkBounds> = None;
    let mut total = 0;
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            let p = Point::new(x, y);
            if r.pixel(x, y).unwrap() != Color::BLACK {
                total += 1;
                let (x, y) = (i64::from(x), i64::from(y));
                actual = Some(match actual {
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
                if !measured.contains(p) {
                    outside.push(p);
                }
            }
        }
    }
    assert!(total > 0, "font fixture must actually draw ink");
    assert_eq!(metrics.ink, actual, "mask metrics must match rendered ink");
    assert!(
        outside.iter().any(|p| p.x < measured.x),
        "fixture must have nonzero ink left of the measured advance box: {measured:?}"
    );
    assert!(
        outside.iter().any(|p| p.x >= measured.right()),
        "fixture must have nonzero ink right of the measured advance box: {measured:?}"
    );
    (size, outside)
}

/// Compare actual host-style `paint_frame` on the retained old image with a separately built full frame.
fn long_to_short(
    theme: &Theme,
    long: &str,
    short: &str,
    role: TextRole,
    runtime: bool,
    overhang: Option<(Size, Vec<Point>)>,
) {
    let (mut t, label) = tree(long, role);
    let mut incremental = surface(runtime);
    t.update(&incremental, theme, SCREEN);
    let old = t.rect(label).unwrap();
    assert_eq!(
        t.paint_frame(&mut incremental, theme, SCREEN).unwrap(),
        Some(SCREEN)
    );
    let before = pixels(&incremental);

    let expect_overhang = overhang.is_some();
    if let Some((size, ink)) = overhang {
        assert_eq!(
            (old.w, old.h),
            (size.w, size.h),
            "label must use the measured box"
        );
        let mut witnessed = 0;
        let mut visible = 0;
        for p in ink {
            let mapped = Point::new(old.x + p.x - ORIGIN.x, old.y + p.y - ORIGIN.y);
            if SCREEN.contains(mapped) && !old.contains(mapped) {
                witnessed += 1;
                let i = mapped.y as usize * W as usize + mapped.x as usize;
                if before[i] != theme.colors.background {
                    visible += 1;
                }
            }
        }
        assert!(witnessed > 0, "mapped ink fixture must be on screen");
        assert!(
            visible > 0,
            "the hosted label must preserve some actual outside ink"
        );
    }

    t.set_text(label, short);
    t.update(&incremental, theme, SCREEN);
    let new = t.rect(label).unwrap();
    assert!(new.w < old.w, "fixture must shrink: {old:?} -> {new:?}");
    let damage = t
        .paint_frame(&mut incremental, theme, SCREEN)
        .unwrap()
        .expect("text changed");
    if expect_overhang {
        assert_eq!(
            damage, SCREEN,
            "hosted overhang conservatively redraws the screen"
        );
    } else {
        assert_ne!(
            damage, SCREEN,
            "ordinary clipped/bitmap labels retain partial repaint"
        );
    }
    assert_eq!(
        damage.intersect(&old),
        old,
        "damage must include the old label"
    );
    assert_eq!(
        damage.intersect(&new),
        new,
        "damage must include the new label"
    );
    let after = pixels(&incremental);

    // Independently build the short scene on a fresh retained surface. Its first
    // `paint_frame` must cover the screen, not reuse the incremental tree or image.
    let (mut fresh_tree, _) = tree(short, role);
    let mut fresh = surface(runtime);
    fresh_tree.update(&fresh, theme, SCREEN);
    assert_eq!(
        fresh_tree.paint_frame(&mut fresh, theme, SCREEN).unwrap(),
        Some(SCREEN)
    );
    let full = pixels(&fresh);
    assert!(
        before.iter().zip(&full).any(|(a, b)| a != b),
        "the label update must change pixels"
    );
    for (i, ((old_pixel, part_pixel), full_pixel)) in
        before.iter().zip(&after).zip(&full).enumerate()
    {
        let p = Point::new((i % W as usize) as i32, (i / W as usize) as i32);
        if !damage.contains(p) {
            assert_eq!(
                part_pixel, old_pixel,
                "incremental paint touched {p:?} outside {damage:?}"
            );
            assert_eq!(
                old_pixel, full_pixel,
                "changed pixel {p:?} lies outside damage {damage:?}"
            );
        }
        assert_eq!(
            part_pixel, full_pixel,
            "incremental differs from full at {p:?}; old={old:?}, new={new:?}, damage={damage:?}"
        );
    }
    // An identical assignment is a control for a genuinely settled hosted frame.
    t.set_text(label, short);
    t.update(&incremental, theme, SCREEN);
    assert_eq!(
        t.paint_frame(&mut incremental, theme, SCREEN).unwrap(),
        None
    );
    assert_eq!(pixels(&incremental), after);
}

#[test]
fn runtime_bold_accented_long_to_short_matches_full_frame() {
    let theme = theme();
    let overhang = outside_ink(&theme);
    long_to_short(&theme, LONG, SHORT, TextRole::Title, true, Some(overhang));
}

#[test]
fn bitmap_ascii_long_to_short_control_matches_full_frame() {
    let mut theme = theme();
    theme.fonts.body = Font::Bitmap;
    theme.text.body = fusuma_ui::RoleMetrics::new(23, 28, 0);
    long_to_short(
        &theme,
        "Long normal label",
        SHORT,
        TextRole::Body,
        false,
        None,
    );
}

#[test]
fn un_clipped_text_control_exposes_stale_ink_outside_advance_damage() {
    // Deliberately *not* Tree::paint_frame: this is a positive control for the
    // advance-only damage mechanism, not a hosted paint-frame result.
    let theme = theme();
    let _ = outside_ink(&theme);
    let mut style = theme.text_style(TextRole::Title);
    style.color = Color::WHITE;
    let mut partial = surface(true);
    partial.clear(Color::BLACK).unwrap();
    let size = partial.measure_text(LONG, &style);
    let damage = Rect::new(ORIGIN.x, ORIGIN.y, size.w, size.h);
    partial.draw_text(LONG, ORIGIN, &style).unwrap();
    partial.save().unwrap();
    partial.clip(damage).unwrap();
    partial.clear(Color::BLACK).unwrap();
    partial.draw_text(SHORT, ORIGIN, &style).unwrap();
    partial.restore().unwrap();

    let mut fresh = surface(true);
    fresh.clear(Color::BLACK).unwrap();
    fresh.draw_text(SHORT, ORIGIN, &style).unwrap();
    let incremental = pixels(&partial);
    let full = pixels(&fresh);
    let mut stale = 0;
    for (i, (a, b)) in incremental.iter().zip(&full).enumerate() {
        if a != b {
            let p = Point::new((i % W as usize) as i32, (i / W as usize) as i32);
            assert!(
                !damage.contains(p),
                "positive control changed inside the repainted region at {p:?}"
            );
            stale += 1;
        }
    }
    assert!(
        stale > 0,
        "unclipped source ink should survive an advance-only repaint"
    );
}

#[test]
fn gauge_signed_ink_change_matches_full_frame() {
    // The advance fits the gauge exactly. Any horizontal ink outside it is
    // therefore glyph overhang, not a deliberately overwide text run.
    let mut theme = theme();
    theme.fonts.body = Font::SansBold;
    theme.text.body = fusuma_ui::RoleMetrics::new(53, 64, 0);
    let style = theme.text_style(TextRole::Body);
    let mut probe = surface(true);
    let measured = probe.measure_text_ink("Î", ORIGIN, &style).unwrap();
    let ink = measured.ink.unwrap();
    assert!(ink.left < i64::from(ORIGIN.x), "signed left ink: {ink:?}");
    assert!(
        ink.right > i64::from(ORIGIN.x) + i64::from(measured.advance.w),
        "right ink: {ink:?}"
    );
    let scene = |text| {
        let mut tree = Tree::<8>::new();
        let root = tree
            .column(None, Style::new().padding(24).align(CrossAlign::Start))
            .unwrap();
        let gauge = tree.gauge(Some(root), 600, text).unwrap();
        tree.set_style(
            gauge,
            Style::new()
                .width(fusuma_ui::Length::Fixed(measured.advance.w))
                .height(fusuma_ui::Length::Fixed(measured.advance.h)),
        );
        (tree, gauge)
    };
    let (mut tree, gauge) = scene("Î");
    let mut retained = surface(true);
    tree.update(&retained, &theme, SCREEN);
    let rect = tree.rect(gauge).unwrap();
    assert_eq!(rect.w, measured.advance.w, "advance must fit exactly");
    assert_eq!(
        tree.paint_frame(&mut retained, &theme, SCREEN).unwrap(),
        Some(SCREEN)
    );
    let before = pixels(&retained);

    tree.set_text(gauge, "");
    tree.update(&retained, &theme, SCREEN);
    assert_eq!(tree.rect(gauge), Some(rect));
    let damage = tree
        .paint_frame(&mut retained, &theme, SCREEN)
        .unwrap()
        .unwrap();
    assert_ne!(damage, SCREEN);
    assert_eq!(damage.intersect(&rect), rect);
    let after = pixels(&retained);
    let (mut fresh_tree, _) = scene("");
    let mut fresh = surface(true);
    fresh_tree.update(&fresh, &theme, SCREEN);
    assert_eq!(
        fresh_tree.paint_frame(&mut fresh, &theme, SCREEN).unwrap(),
        Some(SCREEN)
    );
    let full = pixels(&fresh);
    assert!(before.iter().zip(&full).any(|(a, b)| a != b));
    let side = rect.w.min(rect.h);
    let square = Rect::new(
        rect.x + (rect.w.saturating_sub(side) / 2) as i32,
        rect.y + (rect.h.saturating_sub(side) / 2) as i32,
        side,
        side,
    );
    assert!(
        before.iter().zip(&full).enumerate().any(|(i, (a, b))| {
            let p = Point::new((i % W as usize) as i32, (i / W as usize) as i32);
            rect.contains(p) && !square.contains(p) && a != b
        }),
        "the node clip must retain text outside the smaller ring square"
    );
    for (i, ((old, updated), full)) in before.iter().zip(&after).zip(&full).enumerate() {
        let p = Point::new((i % W as usize) as i32, (i / W as usize) as i32);
        if !damage.contains(p) {
            assert_eq!(updated, old, "changed outside caller damage at {p:?}");
        }
        assert_eq!(
            updated, full,
            "stale signed gauge ink at {p:?}; gauge={rect:?}, damage={damage:?}"
        );
    }
}
