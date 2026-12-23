//! Opt-in role metrics and representative paragraph layout, not a usability certification.
use fusuma_ui::{TextRole, Theme};

#[test]
fn preset_changes_only_pixel_text_roles_and_composes_with_user_scale() {
    let mut base = Theme::FUSUMA;
    base.text.caption.tracking_64 = 7;
    base.text.body.tracking_64 = 11;
    base.text.title.tracking_64 = 19;
    let comfortable = base.with_comfortable_typography();
    let mut restored = comfortable;
    restored.text = base.text;
    assert_eq!(restored, base, "no other theme tokens or defaults change");
    for (role, font, line, tracking) in [
        (TextRole::Caption, 12, 16, 7),
        (TextRole::Body, 14, 20, 11),
        (TextRole::Title, 20, 26, 19),
        (TextRole::Code, 14, 20, 11),
    ] {
        let style = comfortable.text_style(role);
        assert_eq!(
            (style.font_size, style.size, style.tracking_64),
            (Some(font), line, tracking)
        );
        let scaled = comfortable.with_text_scale(200).text_style(role);
        assert_eq!(
            (scaled.font_size, scaled.size, scaled.tracking_64),
            (Some(font * 2), line * 2, tracking * 2)
        );
    }
    assert_eq!(
        comfortable.text_style(TextRole::Icon),
        base.text_style(TextRole::Icon)
    );
    assert_eq!(Theme::CELLS.with_comfortable_typography(), Theme::CELLS);
    assert_eq!(Theme::FUSUMA.text.caption.font_size, 10);
    assert_eq!(Theme::FUSUMA.text.caption.line_height, 12);
    assert_eq!(Theme::FUSUMA.text.body.font_size, 12);
    assert_eq!(Theme::FUSUMA.text.body.line_height, 15);
    assert_eq!(Theme::FUSUMA.text.title.font_size, 17);
    assert_eq!(Theme::FUSUMA.text.title.line_height, 20);
}

#[cfg(feature = "q5-shaped-caret-test")]
mod actual_text {
    use fusuma_render::{Point, Probe, Rect, Renderer};
    use fusuma_ui::{CrossAlign, Length, Style, TextRole, Theme, Tree};

    const TEXT: &str = "comfortable typography wraps this text";

    fn surface() -> sumie::Rgba {
        let mut renderer: sumie::Rgba =
            sumie::new(320, 240).expect("allocate typography fixture surface");
        renderer.set_run_time_text(true);
        renderer
    }

    #[test]
    fn larger_real_shaped_text_wraps_and_accessibility_name_is_preserved() {
        let mut renderer = surface();
        let base = Theme::FUSUMA;
        let comfortable = base.with_comfortable_typography();
        let old = renderer.measure_text(TEXT, &base.text_style(TextRole::Body));
        let new = renderer.measure_text(TEXT, &comfortable.text_style(TextRole::Body));
        assert!(
            renderer
                .measure_text_ink(
                    TEXT,
                    Point::new(0, 0),
                    &comfortable.text_style(TextRole::Body)
                )
                .is_some()
        );
        assert!(
            new.w > old.w,
            "fixture needs real shaped width change: {old:?}, {new:?}"
        );
        let width = old.w + (new.w - old.w) / 2;
        let layout = |theme: &Theme| {
            let mut t = Tree::<8>::new();
            let root = t
                .column(None, Style::new().align(CrossAlign::Stretch))
                .unwrap();
            let p = t
                .paragraph_static(Some(root), TEXT, TextRole::Body)
                .unwrap();
            t.set_style(p, Style::new().width(Length::Fixed(width)));
            t.update(&renderer, theme, Rect::new(0, 0, width, 240));
            assert_eq!(t.semantic(p).unwrap().name, TEXT);
            t.rect(p).unwrap()
        };
        let old_rect = layout(&base);
        let new_rect = layout(&comfortable);
        let scaled_rect = layout(&comfortable.with_text_scale(200));
        assert_eq!(old_rect.w, width);
        assert_eq!(new_rect.w, width);
        assert!(new_rect.h > old_rect.h, "{old_rect:?} -> {new_rect:?}");
        assert!(
            scaled_rect.h > new_rect.h,
            "{new_rect:?} -> {scaled_rect:?}"
        );
    }

    #[test]
    fn scaled_text_view_clips_painted_pixels_but_remains_scrollable() {
        let theme = Theme::FUSUMA
            .with_comfortable_typography()
            .with_text_scale(200);
        let mut r = surface();
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().padding(10).align(CrossAlign::Stretch))
            .unwrap();
        let (view, p) = t
            .text_view(Some(root), TEXT, Style::new().height(Length::Fixed(65)))
            .unwrap();
        t.update(&r, &theme, Rect::new(0, 0, 320, 240));
        assert!(t.scroll_max(view).unwrap() > 0);
        assert_eq!(t.semantic(p).unwrap().name, TEXT);
        let rect = t.rect(view).unwrap();
        r.clear(theme.colors.background).unwrap();
        t.paint(&mut r, &theme).unwrap();
        let mut ink = 0;
        for y in 0..240 {
            for x in 0..320 {
                if r.pixel(x, y) != Some(theme.colors.background) {
                    assert!(
                        x >= rect.x && x < rect.right() && y >= rect.y && y < rect.bottom(),
                        "ink outside view at {x},{y}"
                    );
                    ink += 1;
                }
            }
        }
        assert!(ink > 0, "real nonblank text witness");
        t.pointer(fusuma_ui::Pointer::Wheel(
            Point::new(rect.x + 5, rect.y + 5),
            20,
        ));
        t.update(&r, &theme, Rect::new(0, 0, 320, 240));
        assert!(
            t.scroll_offset(view).unwrap() > 0,
            "wheel reaches the text view"
        );
        assert_eq!(t.semantic(p).unwrap().name, TEXT);
    }
}
