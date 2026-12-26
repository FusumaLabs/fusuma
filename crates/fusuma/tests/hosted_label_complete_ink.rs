#![allow(clippy::unwrap_used)]
#![cfg(all(feature = "sumie", feature = "text", feature = "fonts-fusuma"))]
//! Full glyph coverage through an actual retained label, independent of the label's chosen origin.

use fusuma_render::{Color, Point, Probe, Rect, Renderer};
use fusuma_ui::{CrossAlign, Style, TextRole, Theme, Tree};
use sumie::Rgba;

const SCREEN: Rect = Rect::new(0, 0, 800, 220);

fn surface() -> Rgba {
    let mut r = sumie::new(SCREEN.w, SCREEN.h).unwrap();
    r.set_fonts(fusuma::fonts::FontSet::choose(Some("fusuma"), None, None).unwrap());
    r.set_run_time_text(true);
    r
}

/// Crop to non-background pixels, retaining the exact color of every pixel in the crop.
/// Normalizing position allows the label to reserve optical insets without weakening the
/// glyph-pixel oracle. Both images still have to contain precisely the same shape and colors.
fn ink(r: &Rgba, background: Color) -> (u32, u32, Vec<Color>) {
    let mut left = SCREEN.w;
    let mut top = SCREEN.h;
    let mut right = 0;
    let mut bottom = 0;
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
    assert!(
        left < right && top < bottom,
        "the fixture must draw visible ink"
    );
    // The full reference and the hosted label must have surrounding room, so an
    // off-surface truncation cannot be mistaken for a legitimate tight crop.
    assert!(left > 0 && top > 0 && right < SCREEN.w && bottom < SCREEN.h);
    let mut pixels = Vec::new();
    for y in top..bottom {
        for x in left..right {
            pixels.push(r.pixel(x as i32, y as i32).unwrap());
        }
    }
    (right - left, bottom - top, pixels)
}

#[test]
fn regression_hosted_labels_keep_all_signed_ink_when_room_is_available() {
    let samples = [
        (TextRole::Caption, "Ăă Șș Țț café naïve"),
        (TextRole::Caption, "Hello il1 | AV 08:42"),
        (TextRole::Body, "jfj ÉÅgjypq"),
        (TextRole::Body, "Hello il1 | AV 08:42"),
        (TextRole::Title, "ÎÉlévation Î"),
    ];
    let mut failures = Vec::new();
    let mut cases = 0;
    for scale in [100, 125, 150, 175, 200] {
        let theme = Theme::FUSUMA.scaled(scale);
        for (role, text) in samples {
            let mut reference = surface();
            reference.clear(theme.colors.background).unwrap();
            reference
                .draw_text(text, Point::new(48, 48), &theme.text_style(role))
                .unwrap();

            let mut tree = Tree::<8>::new();
            let root = tree
                .column(None, Style::new().padding(24).align(CrossAlign::Start))
                .unwrap();
            let label = tree.label(Some(root), text, role).unwrap();
            let mut actual = surface();
            tree.update(&actual, &theme, SCREEN);
            let rect = tree.rect(label).unwrap();
            assert!(rect.x >= 24 && rect.y >= 24 && rect.right() < SCREEN.right());
            assert_eq!(
                tree.paint_frame(&mut actual, &theme, SCREEN).unwrap(),
                Some(SCREEN)
            );
            let actual_ink = ink(&actual, theme.colors.background);
            let reference_ink = ink(&reference, theme.colors.background);
            if actual_ink != reference_ink {
                failures.push((
                    scale,
                    role,
                    text,
                    rect,
                    (actual_ink.0, actual_ink.1),
                    (reference_ink.0, reference_ink.1),
                ));
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 25);
    assert!(
        failures.is_empty(),
        "hosted ink differs from direct ink: {failures:?}"
    );
}

fn assert_pixels_equal(a: &Rgba, b: &Rgba, context: &str) {
    for y in 0..SCREEN.h as i32 {
        for x in 0..SCREEN.w as i32 {
            assert_eq!(a.pixel(x, y), b.pixel(x, y), "{context} at ({x}, {y})");
        }
    }
}

fn fresh_frame(tree: &Tree<8>, theme: &Theme) -> Rgba {
    let mut copy = tree.clone();
    let mut result = surface();
    copy.invalidate();
    copy.update(&result, theme, SCREEN);
    copy.paint_frame(&mut result, theme, SCREEN).unwrap();
    result
}

#[test]
fn regression_hosted_ink_repaints_same_box_replacement_and_removal() {
    let mut theme = Theme::FUSUMA.scaled(150);
    // Deliberately guarantee an overhang instead of relying on the default role's current ppem.
    theme.text.title = fusuma_ui::RoleMetrics::new(53, 64, 0);
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let label = tree
        .label(Some(root), "ÎÉlévation Î", TextRole::Title)
        .unwrap();
    let mut actual = surface();
    tree.update(&actual, &theme, SCREEN);
    // Pin the original advance width, not an arbitrary width that may truncate the
    // original run or absorb its overhang. The replacement below is shorter.
    let width = tree.rect(label).unwrap().w;
    tree.set_style(label, Style::new().width(fusuma_ui::Length::Fixed(width)));
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let original = tree.rect(label).unwrap();
    let outside = (0..SCREEN.h as i32)
        .flat_map(|y| (0..SCREEN.w as i32).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            !original.contains(Point::new(x, y))
                && actual.pixel(x, y).unwrap() != theme.colors.background
        })
        .count();
    assert!(
        outside > 0,
        "the fixture must actually paint outside its label"
    );
    let before = fresh_frame(&tree, &theme);
    assert_pixels_equal(&actual, &before, "first frame");
    tree.set_text(label, "Élévation");
    tree.update(&actual, &theme, SCREEN);
    assert_eq!(
        tree.rect(label).unwrap(),
        original,
        "same-footprint precondition"
    );
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let expected = fresh_frame(&tree, &theme);
    assert_pixels_equal(&actual, &expected, "same-footprint replacement");
    assert!(tree.remove(label));
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let expected = fresh_frame(&tree, &theme);
    assert_pixels_equal(&actual, &expected, "label removal");
}

#[test]
fn regression_raw_region_retires_hosted_overhang_to_the_clipped_path() {
    let mut theme = Theme::FUSUMA.scaled(150);
    // Deliberately guarantee an overhang instead of relying on the default role's current ppem.
    theme.text.title = fusuma_ui::RoleMetrics::new(53, 64, 0);
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let label = tree
        .label(Some(root), "ÎÉlévation Î", TextRole::Title)
        .unwrap();
    let mut actual = surface();
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    tree.set_text(label, "Élévation Î");
    tree.update(&actual, &theme, SCREEN);
    let region = tree.take_damage_in(SCREEN).expect("changed label");
    actual.save().unwrap();
    actual.clip(region).unwrap();
    actual.clear(theme.colors.background).unwrap();
    tree.paint_region(&mut actual, &theme, region).unwrap();
    actual.restore().unwrap();
    let mut expected = surface();
    expected.clear(theme.colors.background).unwrap();
    let mut copy = tree.clone();
    copy.paint(&mut expected, &theme).unwrap();
    assert_pixels_equal(&actual, &expected, "raw region retires overhang");
    tree.set_text(label, "ÎÉlévation Î");
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let expected = fresh_frame(&tree, &theme);
    assert_pixels_equal(&actual, &expected, "hosted frame resumes after raw region");
}

#[test]
fn regression_hosted_ink_respects_translated_caller_clip() {
    let mut theme = Theme::FUSUMA;
    theme.text.title = fusuma_ui::RoleMetrics::new(53, 64, 0);
    let text = "ÎÉlévation Î";
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let label = tree.label(Some(root), text, TextRole::Title).unwrap();
    let mut actual = surface();
    tree.update(&actual, &theme, SCREEN);
    let rect = tree.rect(label).unwrap();
    let style = theme.text_style(TextRole::Title);
    let size = actual.measure_text(text, &style);
    let at = Point::new(rect.x, rect.y + (rect.h as i32 - size.h as i32) / 2);
    let clip = Rect::new(rect.x, 0, 360, SCREEN.h);
    actual.clear(theme.colors.background).unwrap();
    actual.save().unwrap();
    actual.translate(7, 3).unwrap();
    actual.clip(clip).unwrap();
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    actual.restore().unwrap();

    let mut reference = surface();
    reference.clear(theme.colors.background).unwrap();
    reference.save().unwrap();
    reference.translate(7, 3).unwrap();
    reference.clip(clip).unwrap();
    reference.draw_text(text, at, &style).unwrap();
    reference.restore().unwrap();
    assert_pixels_equal(&actual, &reference, "translated caller clip");
}

/// Pick an actually visible overhang rather than assuming a particular font's
/// metrics at one ppem. A renderer that clips every candidate must fail.
fn frame_with_overhang() -> (Tree<8>, Rgba, fusuma_ui::NodeId, Theme) {
    let samples = [
        (TextRole::Caption, "Ăă Șș Țț café naïve"),
        (TextRole::Caption, "Hello il1 | AV 08:42"),
        (TextRole::Body, "jfj ÉÅgjypq"),
        (TextRole::Body, "Hello il1 | AV 08:42"),
        (TextRole::Title, "ÎÉlévation Î"),
    ];
    for scale in [100, 125, 150, 175, 200] {
        let theme = Theme::FUSUMA.scaled(scale);
        for (role, text) in samples {
            let mut tree = Tree::<8>::new();
            let root = tree
                .column(None, Style::new().padding(24).align(CrossAlign::Start))
                .unwrap();
            let label = tree.label(Some(root), text, role).unwrap();
            let mut actual = surface();
            tree.update(&actual, &theme, SCREEN);
            tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
            let rect = tree.rect(label).unwrap();
            let outside = (0..SCREEN.h as i32).any(|y| {
                (0..SCREEN.w as i32).any(|x| {
                    !rect.contains(Point::new(x, y))
                        && actual.pixel(x, y).unwrap() != theme.colors.background
                })
            });
            if outside {
                return (tree, actual, label, theme);
            }
        }
    }
    panic!("the 25 real-font samples must contain a painted overhang");
}

#[test]
fn regression_hosted_ink_replacement_damages_old_coverage_without_full_screen() {
    let (mut tree, mut actual, label, theme) = frame_with_overhang();
    let old_rect = tree.rect(label).unwrap();
    let outside = (0..SCREEN.h as i32)
        .flat_map(|y| (0..SCREEN.w as i32).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            !old_rect.contains(Point::new(x, y))
                && actual.pixel(x, y).unwrap() != theme.colors.background
        })
        .collect::<Vec<_>>();
    assert!(
        !outside.is_empty(),
        "the old frame must contain actual overhang"
    );

    tree.set_text(label, " ");
    tree.update(&actual, &theme, SCREEN);
    let damage = tree
        .paint_frame(&mut actual, &theme, SCREEN)
        .unwrap()
        .expect("the replacement must redraw");
    assert_ne!(
        damage, SCREEN,
        "a local replacement must not redraw the screen"
    );
    for (x, y) in outside {
        assert!(
            damage.contains(Point::new(x, y)),
            "old overhang at ({x}, {y}) was not presented"
        );
    }
    assert_pixels_equal(&actual, &fresh_frame(&tree, &theme), "bounded replacement");
}

#[test]
fn regression_unrelated_dirty_sibling_does_not_repaint_unchanged_hosted_overhang() {
    let (mut tree, mut actual, label, theme) = frame_with_overhang();
    let root = tree.root().unwrap();
    // Keep the new sibling away from the first label's signed ink, so this is
    // genuinely a separate dirty region rather than a sibling overlap case.
    tree.set_gap(root, 48);
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    let label_rect = tree.rect(label).unwrap();
    let overhang = (0..SCREEN.h as i32)
        .flat_map(|y| (0..SCREEN.w as i32).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = Point::new(x, y);
            !label_rect.contains(p) && actual.pixel(x, y).unwrap() != theme.colors.background
        })
        .collect::<Vec<_>>();
    assert!(
        !overhang.is_empty(),
        "the unchanged label must paint real overhang"
    );
    let sibling = tree
        .label(Some(root), "Changed sibling", TextRole::Body)
        .unwrap();
    tree.update(&actual, &theme, SCREEN);
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();
    assert_eq!(
        tree.rect(label).unwrap(),
        label_rect,
        "first label must not move"
    );
    let sibling_rect = tree.rect(sibling).unwrap();
    assert!(
        overhang.iter().all(|&(x, y)| {
            !sibling_rect.contains(Point::new(x, y))
                && actual.pixel(x, y).unwrap() != theme.colors.background
        }),
        "the sibling must not cover the first label's ink"
    );
    assert!(
        (sibling_rect.y..sibling_rect.bottom()).any(|y| {
            (sibling_rect.x..sibling_rect.right())
                .any(|x| actual.pixel(x, y).unwrap() != theme.colors.background)
        }),
        "the changed sibling must contain visible ink"
    );

    tree.set_text(sibling, " ");
    tree.update(&actual, &theme, SCREEN);
    assert_eq!(
        tree.rect(label).unwrap(),
        label_rect,
        "first label must not move"
    );
    let damage = tree
        .paint_frame(&mut actual, &theme, SCREEN)
        .unwrap()
        .expect("sibling change");
    assert_ne!(damage, SCREEN, "unrelated changes must remain bounded");
    for (x, y) in overhang {
        let p = Point::new(x, y);
        assert!(
            !tree.frame_rects().iter().any(|r| r.contains(p)),
            "unrelated sibling repainted old overhang ({x}, {y})"
        );
        assert!(
            !damage.contains(p),
            "unrelated sibling presented old overhang ({x}, {y})"
        );
    }
    assert_pixels_equal(
        &actual,
        &fresh_frame(&tree, &theme),
        "unrelated dirty sibling",
    );
}

#[test]
fn regression_hosted_ink_moves_hides_and_returns_without_stale_pixels() {
    let (mut tree, mut actual, label, theme) = frame_with_overhang();
    let original = tree.rect(label).unwrap();
    let root = tree.root().unwrap();
    tree.set_style(root, Style::new().padding(60).align(CrossAlign::Start));
    tree.update(&actual, &theme, SCREEN);
    let moved = tree.rect(label).unwrap();
    assert_ne!(
        (original.x, original.y),
        (moved.x, moved.y),
        "movement precondition"
    );
    assert!(
        tree.paint_frame(&mut actual, &theme, SCREEN)
            .unwrap()
            .is_some()
    );
    assert_pixels_equal(&actual, &fresh_frame(&tree, &theme), "moved label");

    tree.set_hidden(label, true);
    tree.update(&actual, &theme, SCREEN);
    assert!(
        tree.paint_frame(&mut actual, &theme, SCREEN)
            .unwrap()
            .is_some()
    );
    assert_pixels_equal(&actual, &fresh_frame(&tree, &theme), "hidden label");

    tree.set_hidden(label, false);
    tree.update(&actual, &theme, SCREEN);
    assert!(
        tree.paint_frame(&mut actual, &theme, SCREEN)
            .unwrap()
            .is_some()
    );
    assert_pixels_equal(&actual, &fresh_frame(&tree, &theme), "unhidden label");
}

#[test]
fn regression_scroll_fallback_stays_clipped_when_a_label_moves() {
    let theme = Theme::FUSUMA.scaled(150);
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new().padding(24)).unwrap();
    let scroll = tree
        .scroll(
            Some(root),
            Style::new().height(fusuma_ui::Length::Fixed(45)),
        )
        .unwrap();
    let first = tree
        .label(Some(scroll), "ÎÉlévation Î", TextRole::Title)
        .unwrap();
    tree.label(Some(scroll), "jfj ÉÅgjypq", TextRole::Title)
        .unwrap();
    tree.label(Some(scroll), "Ăă Șș Țț café", TextRole::Title)
        .unwrap();
    let mut actual = surface();
    tree.update(&actual, &theme, SCREEN);
    let before = tree.rect(first).unwrap();
    assert!(
        tree.scroll_max(scroll).unwrap() > 0,
        "scroll fixture must overflow"
    );
    tree.paint_frame(&mut actual, &theme, SCREEN).unwrap();

    for offset in [20, 0] {
        tree.scroll_to(scroll, offset);
        tree.update(&actual, &theme, SCREEN);
        if offset != 0 {
            assert_ne!(
                before.y,
                tree.rect(first).unwrap().y,
                "scroll must move the label"
            );
        }
        assert!(
            tree.paint_frame(&mut actual, &theme, SCREEN)
                .unwrap()
                .is_some()
        );
        // Independent legacy full-paint path clips labels inside scroll containers;
        // it must agree pixel-for-pixel after both the downward and return scroll.
        let mut reference_tree = tree.clone();
        let mut reference = surface();
        reference.clear(theme.colors.background).unwrap();
        reference_tree.paint(&mut reference, &theme).unwrap();
        assert_pixels_equal(&actual, &reference, "scroll clipped fallback");
    }
}

#[test]
fn scrolling_a_disjoint_viewport_keeps_title_ink_and_reuses_pixels() {
    let theme = Theme::FUSUMA.scaled(150);
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    tree.set_gap(root, 48);
    let title = tree
        .label(Some(root), "ÎÉlévation Î", TextRole::Title)
        .unwrap();
    let scroll = tree
        .scroll(
            Some(root),
            Style::new()
                .width(fusuma_ui::Length::Fixed(240))
                .height(fusuma_ui::Length::Fixed(50)),
        )
        .unwrap();
    for text in ["First row", "Second row", "Third row"] {
        tree.label(Some(scroll), text, TextRole::Title).unwrap();
    }
    let mut retained = FailAfterText {
        inner: surface(),
        armed: false,
        injected: false,
        text_changed_pixels: false,
        shift: None,
        draw_area: 0,
    };
    tree.update(&retained.inner, &theme, SCREEN);
    tree.paint_frame(&mut retained, &theme, SCREEN).unwrap();
    let title = tree.rect(title).unwrap();
    let viewport = tree.rect(scroll).unwrap();
    assert!(
        (title.y - 12..title.y).any(|y| {
            (title.x..title.right())
                .any(|x| retained.inner.pixel(x, y).unwrap() != theme.colors.background)
        }),
        "title needs visible ink above its allocation"
    );
    assert!(tree.scroll_max(scroll).unwrap() >= 12);
    for offset in [12, 0] {
        tree.scroll_to(scroll, offset);
        tree.update(&retained.inner, &theme, SCREEN);
        retained.shift = None;
        retained.draw_area = 0;
        assert_eq!(
            tree.paint_frame(&mut retained, &theme, SCREEN).unwrap(),
            Some(viewport)
        );
        // frame_rects can merge the overlapping bar and strip into the entire viewport.
        // Observe what the renderer did instead of inferring it from the damage envelope.
        assert_eq!(
            retained.shift,
            Some((viewport, if offset == 0 { 12 } else { -12 }))
        );
        assert!(
            retained.draw_area > 0
                && retained.draw_area < u64::from(viewport.w) * u64::from(viewport.h)
        );
        assert_pixels_equal(
            &retained.inner,
            &fresh_frame(&tree, &theme),
            "scroll shift beside title",
        );
    }
}

/// Test-only seam: the real retained CPU renderer reports a failure *after* a
/// text draw has changed the framebuffer. Ink measurement must be forwarded as
/// well, otherwise the hosted overhang path silently falls back to clipping.
struct FailAfterText {
    inner: Rgba,
    armed: bool,
    injected: bool,
    text_changed_pixels: bool,
    shift: Option<(Rect, i32)>,
    draw_area: u64,
}

impl Renderer for FailAfterText {
    type Error = ();

    fn will_draw(&mut self, r: Rect) {
        self.draw_area += u64::from(r.w) * u64::from(r.h);
        self.inner.will_draw(r);
    }
    fn shift_area(&mut self, r: Rect, dy: i32) -> bool {
        let shifted = self.inner.shift_area(r, dy);
        if shifted {
            self.shift = Some((r, dy));
        }
        shifted
    }
    fn size(&self) -> fusuma_render::Size {
        self.inner.size()
    }
    fn capabilities(&self) -> fusuma_render::Capabilities {
        self.inner.capabilities()
    }
    fn save(&mut self) -> Result<(), ()> {
        self.inner.save().map_err(|_| ())
    }
    fn restore(&mut self) -> Result<(), ()> {
        self.inner.restore().map_err(|_| ())
    }
    fn clip(&mut self, r: Rect) -> Result<(), ()> {
        self.inner.clip(r).map_err(|_| ())
    }
    fn translate(&mut self, x: i32, y: i32) -> Result<(), ()> {
        self.inner.translate(x, y).map_err(|_| ())
    }
    fn clear(&mut self, c: Color) -> Result<(), ()> {
        self.inner.clear(c).map_err(|_| ())
    }
    fn fill_rect(&mut self, r: Rect, radius: u32, c: Color) -> Result<(), ()> {
        self.inner.fill_rect(r, radius, c).map_err(|_| ())
    }
    fn stroke_rect(&mut self, r: Rect, radius: u32, w: u32, c: Color) -> Result<(), ()> {
        self.inner.stroke_rect(r, radius, w, c).map_err(|_| ())
    }
    fn fill_circle(&mut self, p: Point, radius: u32, c: Color) -> Result<(), ()> {
        self.inner.fill_circle(p, radius, c).map_err(|_| ())
    }
    fn fill_path(&mut self, p: &[fusuma_render::PathCmd], c: Color) -> Result<(), ()> {
        self.inner.fill_path(p, c).map_err(|_| ())
    }
    fn stroke_path(&mut self, p: &[fusuma_render::PathCmd], w: u32, c: Color) -> Result<(), ()> {
        self.inner.stroke_path(p, w, c).map_err(|_| ())
    }
    fn draw_text(
        &mut self,
        text: &str,
        at: Point,
        style: &fusuma_render::TextStyle,
    ) -> Result<(), ()> {
        let before: Vec<_> = if self.armed {
            (0..SCREEN.h as i32)
                .flat_map(|y| (0..SCREEN.w as i32).map(move |x| (x, y)))
                .map(|(x, y)| self.inner.pixel(x, y))
                .collect()
        } else {
            Vec::new()
        };
        self.inner.draw_text(text, at, style).map_err(|_| ())?;
        if self.armed {
            self.armed = false;
            self.injected = true;
            self.text_changed_pixels = before.iter().enumerate().any(|(i, pixel)| {
                let x = (i % SCREEN.w as usize) as i32;
                let y = (i / SCREEN.w as usize) as i32;
                *pixel != self.inner.pixel(x, y)
            });
            Err(())
        } else {
            Ok(())
        }
    }
    fn measure_text(&self, text: &str, style: &fusuma_render::TextStyle) -> fusuma_render::Size {
        self.inner.measure_text(text, style)
    }
    fn measure_text_ink(
        &mut self,
        text: &str,
        at: Point,
        style: &fusuma_render::TextStyle,
    ) -> Option<fusuma_render::TextInkMetrics> {
        self.inner.measure_text_ink(text, at, style)
    }
    fn draw_image(&mut self, image: &fusuma_render::Image<'_>, at: Point) -> Result<(), ()> {
        self.inner.draw_image(image, at).map_err(|_| ())
    }
}

#[test]
fn regression_hosted_overhang_retry_after_partial_text_draw() {
    let mut theme = Theme::FUSUMA.scaled(150);
    theme.text.title = fusuma_ui::RoleMetrics::new(53, 64, 0);
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let label = tree
        .label(Some(root), "ÎÉlévation Î", TextRole::Title)
        .unwrap();
    let toast = tree.toast(Some(root)).unwrap();
    tree.show_toast(toast, "Saved", 10000);
    tree.advance(&theme, theme.motion.normal_ms);
    let mut renderer = FailAfterText {
        inner: surface(),
        armed: false,
        injected: false,
        text_changed_pixels: false,
        shift: None,
        draw_area: 0,
    };
    tree.update(&renderer, &theme, SCREEN);
    let width = tree.rect(label).unwrap().w;
    tree.set_style(label, Style::new().width(fusuma_ui::Length::Fixed(width)));
    tree.update(&renderer, &theme, SCREEN);
    assert_eq!(
        tree.paint_frame(&mut renderer, &theme, SCREEN).unwrap(),
        Some(SCREEN)
    );
    let rect = tree.rect(label).unwrap();
    let witness = Rect::new(rect.x - 12, rect.y - 12, rect.w + 24, rect.h + 24).intersect(&SCREEN);
    assert!(witness.intersect(&tree.rect(toast).unwrap()).is_empty());
    let outside = (witness.y..witness.bottom())
        .flat_map(|y| (witness.x..witness.right()).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            !rect.contains(Point::new(x, y))
                && renderer.inner.pixel(x, y).unwrap() != theme.colors.background
        })
        .count();
    assert!(
        outside > 0,
        "real glyph pixels must extend outside the label"
    );
    let before = fresh_frame(&tree, &theme);
    assert_pixels_equal(&renderer.inner, &before, "initial retained frame");

    tree.set_text(label, "Élévation");
    tree.update(&renderer, &theme, SCREEN);
    assert_eq!(
        tree.rect(label).unwrap(),
        rect,
        "replacement keeps the same box"
    );
    renderer.armed = true;
    assert!(tree.paint_frame(&mut renderer, &theme, SCREEN).is_err());
    assert!(
        renderer.injected,
        "the failure must follow a real text draw"
    );
    assert!(
        renderer.text_changed_pixels,
        "the failed text draw itself must change pixels"
    );
    assert!(tree.needs_frame(), "the failed paint must stay pending");
    assert!(
        tree.frame_rects().is_empty(),
        "a partial frame must not be presented"
    );
    assert_eq!(tree.changed(), None);

    assert_eq!(
        tree.paint_frame(&mut renderer, &theme, SCREEN).unwrap(),
        Some(SCREEN)
    );
    assert_eq!(tree.frame_rects(), [SCREEN]);
    // Rebuild the scene independently, without cloning retained ink or damage state.
    let mut fresh_tree = Tree::<8>::new();
    let fresh_root = fresh_tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .unwrap();
    let fresh_label = fresh_tree
        .label(Some(fresh_root), "Élévation", TextRole::Title)
        .unwrap();
    let fresh_toast = fresh_tree.toast(Some(fresh_root)).unwrap();
    fresh_tree.show_toast(fresh_toast, "Saved", 10000);
    fresh_tree.advance(&theme, theme.motion.normal_ms);
    fresh_tree.set_style(
        fresh_label,
        Style::new().width(fusuma_ui::Length::Fixed(width)),
    );
    let mut expected = surface();
    fresh_tree.update(&expected, &theme, SCREEN);
    assert_eq!(fresh_tree.rect(fresh_label).unwrap(), rect);
    assert_eq!(
        fresh_tree
            .paint_frame(&mut expected, &theme, SCREEN)
            .unwrap(),
        Some(SCREEN)
    );
    assert_pixels_equal(&renderer.inner, &expected, "retry equals fresh scene");
    assert_eq!(
        tree.paint_frame(&mut renderer, &theme, SCREEN).unwrap(),
        None
    );
}
