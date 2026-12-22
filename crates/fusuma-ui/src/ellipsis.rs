//! A line of text too long for its box ends in an ellipsis (CSS `text-overflow: ellipsis`), instead of being cut through a
//! letter by the clip.

use unicode_segmentation::UnicodeSegmentation;

/// The mark put after the part of a text that fits.
pub(crate) const DOTS: &str = "\u{2026}";
/// Room for the longest text a node holds and the mark after it.
pub(crate) const ROOM: usize = crate::tree::TEXT_CAP + 8;

/// `text` where it is no wider than `room`; else its longest beginning that fits with `dots` after it, written into `buf`.
/// Spaces before the mark are dropped. The text is given back whole (for the clip to cut, as before) where the mark has no
/// width (a font without it) or does not fit either. `width` is asked about ten times at most.
pub(crate) fn shortened<'a>(
    text: &'a str,
    room: u32,
    dots: &str,
    width: impl Fn(&str) -> u32,
    buf: &'a mut [u8; ROOM],
) -> &'a str {
    mark(text, room, dots, width, buf, false)
}

/// Like [`shortened`], but the mark always follows: the last line of a paragraph that is cut after a number of lines says that
/// there is more, whether or not its words fit. The longest beginning of `text` that fits with `dots` after it.
pub(crate) fn marked<'a>(
    text: &'a str,
    room: u32,
    dots: &str,
    width: impl Fn(&str) -> u32,
    buf: &'a mut [u8; ROOM],
) -> &'a str {
    mark(text, room, dots, width, buf, true)
}

fn mark<'a>(
    text: &'a str,
    room: u32,
    dots: &str,
    width: impl Fn(&str) -> u32,
    buf: &'a mut [u8; ROOM],
    always: bool,
) -> &'a str {
    if !always && width(text) <= room {
        return text;
    }
    let mark = width(dots);
    if mark == 0 || mark > room || dots.len() >= ROOM {
        return text;
    }
    // Count only complete extended graphemes that fit the byte buffer.
    // `lo` of them fit with the mark, `hi` do not.
    let most = text
        .grapheme_indices(true)
        .take_while(|&(at, grapheme)| at + grapheme.len() + dots.len() <= ROOM)
        .count();
    let cut = |count: usize, buf: &mut [u8; ROOM]| -> usize {
        let end = text
            .grapheme_indices(true)
            .nth(count)
            .map_or(text.len(), |(at, _)| at);
        // Drop whitespace only when the whole grapheme is whitespace. A space
        // carrying a combining mark or preceded by a Prepend character is not
        // safe to strip one scalar at a time.
        let kept_end = text[..end]
            .grapheme_indices(true)
            .rev()
            .find(|(_, grapheme)| !grapheme.chars().all(char::is_whitespace))
            .map_or(0, |(at, grapheme)| at + grapheme.len());
        let kept = &text[..kept_end];
        buf[..kept.len()].copy_from_slice(kept.as_bytes());
        buf[kept.len()..kept.len() + dots.len()].copy_from_slice(dots.as_bytes());
        kept.len() + dots.len()
    };
    let fits = |count: usize, buf: &mut [u8; ROOM]| {
        let len = cut(count, buf);
        core::str::from_utf8(&buf[..len]).is_ok_and(|s| width(s) <= room)
    };
    let (mut lo, mut hi) = (0, most + 1);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if fits(mid, buf) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let len = cut(lo, buf);
    core::str::from_utf8(&buf[..len]).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{CrossAlign, Length, Style, Tree};
    use crate::{TextRole, Theme};
    use fusuma_render::{
        Capabilities, Color, Image, PathCmd, Point, Rect, Renderer, Size, TextStyle,
    };
    use sumie::Rgba;

    /// Every character 10 wide.
    fn tens(s: &str) -> u32 {
        s.chars().count() as u32 * 10
    }

    fn six(s: &str) -> u32 {
        s.chars().count() as u32 * 6
    }

    #[test]
    fn marked_and_shortened_never_cut_a_grapheme_to_fit_a_mark() {
        let mut buf = [0; ROOM];
        assert_eq!(marked("e\u{301}x", 12, "~", six, &mut buf), "~");
        assert_eq!(marked("क्षx", 18, "~", six, &mut buf), "~");
        assert_eq!(shortened("🇺🇸xx", 12, "~", six, &mut buf), "~");
        assert_eq!(marked("👩‍💻x", 18, "~", six, &mut buf), "~");
    }
    #[test]
    fn grapheme_larger_than_the_buffer_is_not_partially_copied() {
        let text = format!("a{}x", "\u{301}".repeat(ROOM));
        let mut buf = [0; ROOM];
        assert_eq!(marked(&text, 10_000, "~", six, &mut buf), "~");
    }

    #[test]
    fn trim_only_whole_whitespace_graphemes() {
        let mut buf = [0; ROOM];
        assert_eq!(marked("\u{600} abc", 18, "~", six, &mut buf), "\u{600} ~");
        assert_eq!(marked("a   xyz", 30, "~", six, &mut buf), "a~");
    }

    #[test]
    fn a_text_that_fits_is_left_alone_and_a_longer_one_ends_in_the_mark() {
        let mut buf = [0; ROOM];
        assert_eq!(shortened("Hello", 50, DOTS, tens, &mut buf), "Hello");
        // 49 wide: four characters, the last of them the mark.
        assert_eq!(shortened("Hello", 49, DOTS, tens, &mut buf), "Hel\u{2026}");
        assert_eq!(shortened("Hello", 40, DOTS, tens, &mut buf), "Hel\u{2026}");
        assert_eq!(shortened("Hello", 39, DOTS, tens, &mut buf), "He\u{2026}");
        // Room for the mark alone.
        assert_eq!(shortened("Hello", 10, DOTS, tens, &mut buf), "\u{2026}");
    }

    #[test]
    fn spaces_before_the_mark_are_dropped_and_characters_are_never_split() {
        let mut buf = [0; ROOM];
        // "Hi  " and the mark would fit; the spaces go.
        assert_eq!(
            shortened("Hi  there", 50, DOTS, tens, &mut buf),
            "Hi\u{2026}"
        );
        assert_eq!(
            shortened("\u{e9}\u{e9}\u{e9}\u{e9}", 30, DOTS, tens, &mut buf),
            "\u{e9}\u{e9}\u{2026}"
        );
        assert_eq!(shortened("abcdef", 30, "..", tens, &mut buf), "a..");
    }

    #[test]
    fn where_the_mark_cannot_be_shown_the_text_is_given_back_whole() {
        let mut buf = [0; ROOM];
        // No room for the mark.
        assert_eq!(shortened("Hello", 9, DOTS, tens, &mut buf), "Hello");
        // A font without the mark says it has no width.
        let no_mark = |s: &str| if s == DOTS { 0 } else { tens(s) };
        assert_eq!(shortened("Hello", 30, DOTS, no_mark, &mut buf), "Hello");
        assert_eq!(shortened("", 0, DOTS, tens, &mut buf), "");
    }

    #[test]
    fn a_mark_as_long_as_the_buffer_is_not_used() {
        let mut buf = [0; ROOM];
        let long_mark = "x".repeat(ROOM);
        // It would fit the room, but it leaves no byte for the text: the text is given back whole.
        let text = "y".repeat(ROOM + 5);
        assert_eq!(
            shortened(&text, ROOM as u32 * 10, &long_mark, tens, &mut buf),
            text
        );
    }

    /// A renderer that keeps every text it is asked to draw.
    struct Said(Rgba, std::vec::Vec<std::string::String>, std::vec::Vec<i32>);

    impl Renderer for Said {
        type Error = <Rgba as Renderer>::Error;
        fn size(&self) -> Size {
            self.0.size()
        }
        fn capabilities(&self) -> Capabilities {
            self.0.capabilities()
        }
        fn save(&mut self) -> Result<(), Self::Error> {
            self.0.save()
        }
        fn restore(&mut self) -> Result<(), Self::Error> {
            self.0.restore()
        }
        fn clip(&mut self, r: Rect) -> Result<(), Self::Error> {
            self.0.clip(r)
        }
        fn translate(&mut self, dx: i32, dy: i32) -> Result<(), Self::Error> {
            self.0.translate(dx, dy)
        }
        fn clear(&mut self, c: Color) -> Result<(), Self::Error> {
            self.0.clear(c)
        }
        fn fill_rect(&mut self, r: Rect, rad: u32, c: Color) -> Result<(), Self::Error> {
            self.0.fill_rect(r, rad, c)
        }
        fn stroke_rect(&mut self, r: Rect, rad: u32, w: u32, c: Color) -> Result<(), Self::Error> {
            self.0.stroke_rect(r, rad, w, c)
        }
        fn fill_circle(&mut self, p: Point, rad: u32, c: Color) -> Result<(), Self::Error> {
            self.0.fill_circle(p, rad, c)
        }
        fn fill_path(&mut self, p: &[PathCmd], c: Color) -> Result<(), Self::Error> {
            self.0.fill_path(p, c)
        }
        fn stroke_path(&mut self, p: &[PathCmd], w: u32, c: Color) -> Result<(), Self::Error> {
            self.0.stroke_path(p, w, c)
        }
        fn draw_text(&mut self, t: &str, p: Point, s: &TextStyle) -> Result<(), Self::Error> {
            self.1.push(t.into());
            self.2.push(p.x);
            self.0.draw_text(t, p, s)
        }
        fn measure_text(&self, t: &str, s: &TextStyle) -> Size {
            self.0.measure_text(t, s)
        }
        fn draw_image(&mut self, i: &Image<'_>, p: Point) -> Result<(), Self::Error> {
            self.0.draw_image(i, p)
        }
    }

    #[test]
    fn tonal_icon_button_uses_the_measured_room_for_full_or_ellipsized_text() {
        use crate::{ButtonVariant, Density};
        use fusuma_icons::Icon;

        for (name, theme) in [
            ("fusuma", Theme::FUSUMA),
            ("cyberdeck", Theme::CYBERDECK),
            ("glass", Theme::GLASS),
            ("material3", Theme::MATERIAL3),
        ] {
            for density in [Density::Compact, Density::Comfortable] {
                let theme = theme.with_density(density);
                for width in [120, 160, 200] {
                    let mut r = Said(sumie::new(width, 120).unwrap(), Vec::new(), Vec::new());
                    let icon = Icon::Share;
                    let mut glyph_buf = [0; 4];
                    let glyph: &str = icon.glyph().encode_utf8(&mut glyph_buf);
                    let body = theme.text_style(TextRole::Body);
                    let icon_w = r.measure_text(glyph, &theme.text_style(TextRole::Icon)).w;
                    let text_w = r.measure_text("Share", &body).w;
                    let pad = theme
                        .m3
                        .map_or(theme.pad_md(), |m| theme.m3_px(m.size.button_padding));
                    let mut tree = Tree::<8>::new();
                    let root = tree.column(None, Style::new()).unwrap();
                    let button = tree
                        .button_with_icon(Some(root), icon, "Share", ButtonVariant::Tonal)
                        .unwrap();
                    tree.set_style(button, Style::new().width(Length::Fixed(width)));
                    tree.update(&r, &theme, Rect::new(0, 0, width, 120));
                    tree.paint(&mut r, &theme).unwrap();
                    let rect = tree.rect(button).unwrap();
                    let room = rect.w.saturating_sub(pad.saturating_mul(2));
                    let text_room = room.saturating_sub(icon_w.saturating_add(theme.spacing.sm));
                    let mark_w = r.measure_text(DOTS, &body).w;
                    let diagnostic = format!(
                        "theme={name} density={density:?} viewport={width} icon={icon_w} gap={} text={text_w} pad={pad} rect={rect:?} text_room={text_room} mark={mark_w} drawn={:?}",
                        theme.spacing.sm, r.1
                    );
                    eprintln!("{diagnostic}");
                    assert!(icon_w > 0 && text_w > 0, "{diagnostic}");
                    assert_eq!(r.1.len(), 2, "{diagnostic}");
                    assert_eq!(r.1[0], glyph, "{diagnostic}");
                    let drawn = &r.1[1];
                    if width == 200 {
                        assert_eq!(drawn, "Share", "wide control: {diagnostic}");
                    }
                    if text_w <= text_room {
                        assert_eq!(drawn, "Share", "{diagnostic}");
                    } else if mark_w > 0 && mark_w <= text_room {
                        assert!(drawn.ends_with(DOTS), "{diagnostic}");
                        assert!(r.measure_text(drawn, &body).w <= text_room, "{diagnostic}");
                    } else {
                        // `shortened` keeps the original when even the mark cannot fit.
                        assert_eq!(drawn, "Share", "{diagnostic}");
                    }
                }
            }
        }
    }

    #[cfg(feature = "q2-label-probe")]
    #[test]
    fn q2_observes_the_same_ellipsized_label_as_the_renderer() {
        use crate::q2_label_probe::{LabelDraw, with_label_observer};
        use std::{cell::RefCell, string::String, vec::Vec};
        struct ObservedLabel {
            original: String,
            shown: String,
            x: i32,
            role: TextRole,
            style: TextStyle,
            measured: Size,
        }
        std::thread_local! {
            static SEEN: RefCell<Vec<ObservedLabel>> = const { RefCell::new(Vec::new()) };
        }
        fn capture(draw: LabelDraw<'_>) {
            SEEN.with(|s| {
                s.borrow_mut().push(ObservedLabel {
                    original: draw.original.into(),
                    shown: draw.shown.into(),
                    x: draw.at.x,
                    role: draw.role,
                    style: draw.style,
                    measured: draw.measured,
                })
            });
        }
        let mut r = Said(sumie::new(200, 80).unwrap(), Vec::new(), Vec::new());
        let theme = Theme::DARK;
        let mut tree = Tree::<8>::new();
        let root = tree
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let label = tree
            .label(Some(root), "A label far too long for it", TextRole::Body)
            .unwrap();
        tree.set_style(label, Style::new().width(Length::Fixed(70)).padding(4));
        tree.update(&r, &theme, Rect::new(0, 0, 200, 80));
        SEEN.with(|s| s.borrow_mut().clear());
        with_label_observer(capture, || tree.paint(&mut r, &theme).unwrap());
        SEEN.with(|s| {
            let seen = s.borrow();
            assert_eq!(seen.len(), 1);
            let observed = &seen[0];
            assert_eq!(observed.original, "A label far too long for it");
            assert_eq!(observed.shown, r.1[0]);
            assert!(observed.shown.ends_with(DOTS));
            assert_eq!(observed.x, r.2[0]);
            assert_eq!(observed.role, TextRole::Body);
            assert_eq!(observed.style, theme.text_style(TextRole::Body));
            assert_eq!(
                observed.measured,
                r.0.measure_text(&observed.shown, &observed.style)
            );
        });
    }

    #[test]
    fn a_label_narrower_than_its_text_is_drawn_with_an_ellipsis_that_fits_its_box() {
        let theme = Theme::DARK;
        let mut r = Said(
            sumie::new(200, 80).unwrap(),
            std::vec::Vec::new(),
            std::vec::Vec::new(),
        );
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let long = t
            .label(Some(root), "A label far too long for it", TextRole::Body)
            .unwrap();
        t.set_style(long, Style::new().width(Length::Fixed(70)).padding(4));
        t.label(Some(root), "Fits", TextRole::Body).unwrap();
        // An icon is one glyph of the icon font: it is never shortened, however narrow its box.
        let icon = t
            .label(Some(root), "\u{e900}\u{e901}", TextRole::Icon)
            .unwrap();
        t.set_style(icon, Style::new().width(Length::Fixed(3)));
        t.update(&r, &theme, Rect::new(0, 0, 200, 80));
        t.paint(&mut r, &theme).unwrap();
        let style = theme.text_style(TextRole::Body);
        let said = &r.1;
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(
            said[0].starts_with("A la") && said[0].ends_with(DOTS),
            "{said:?}"
        );
        // It fits the box less its padding, and one more character would not.
        let w = |s: &str| r.0.measure_text(s, &style).w;
        assert!(w(&said[0]) <= 62, "{} wide", w(&said[0]));
        let kept = said[0].trim_end_matches(DOTS).chars().count();
        let more: std::string::String = "A label far too long for it"
            .chars()
            .take(kept + 1)
            .chain(DOTS.chars())
            .collect();
        assert!(
            w(&more) > 62 || more.contains(" \u{2026}"),
            "{more:?} fits too"
        );
        assert_eq!(said[1], "Fits");
        assert_eq!(said[2], "\u{e900}\u{e901}");
    }

    fn said_paragraph(
        text: &'static str,
        lines: u8,
        w: u32,
    ) -> (std::vec::Vec<std::string::String>, u32, u32) {
        let theme = Theme::DARK;
        let mut r = Said(
            sumie::new(300, 300).unwrap(),
            std::vec::Vec::new(),
            std::vec::Vec::new(),
        );
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let p = t
            .paragraph_static(Some(root), text, TextRole::Body)
            .unwrap();
        // Taller than the lines: a box that is too big for them must not show more.
        t.set_style(
            p,
            Style::new()
                .width(Length::Fixed(w))
                .height(Length::Fixed(250)),
        );
        t.set_max_lines(p, lines);
        t.update(&r, &theme, Rect::new(0, 0, 300, 300));
        t.paint(&mut r, &theme).unwrap();
        let line = r.0.measure_text("Ag", &theme.text_style(TextRole::Body)).h;
        (r.1.clone(), t.rect(p).unwrap().h, line)
    }

    const LONG: &str =
        "One two three four five six seven eight nine ten eleven twelve thirteen fourteen";

    #[test]
    fn a_paragraph_clamped_to_some_lines_is_that_tall_and_its_last_line_ends_in_the_mark() {
        let (all, all_h, line) = said_paragraph(LONG, 0, 90);
        assert!(all.len() > 3, "{all:?}");
        assert!(all.iter().all(|l| !l.ends_with(DOTS)), "no clamp, no mark");
        let (two, h, _) = said_paragraph(LONG, 2, 90);
        assert_eq!(two.len(), 2, "{two:?}");
        assert_eq!(two[0], all[0], "the first line is as it was");
        assert!(two[1].ends_with(DOTS), "{two:?}");
        assert_eq!(h, 250, "its own height");
        let _ = (all_h, line);
        // The marked line fits its width.
        let theme = Theme::DARK;
        let r = sumie::new(10, 10).unwrap();
        assert!(r.measure_text(&two[1], &theme.text_style(TextRole::Body)).w <= 90);
    }

    #[test]
    fn a_clamp_that_is_not_needed_shows_no_mark() {
        // More lines allowed than there are, or exactly as many as there are: nothing is cut, so nothing is marked.
        let (all, _, _) = said_paragraph(LONG, 0, 90);
        for n in [all.len() as u8, all.len() as u8 + 3] {
            let (got, _, _) = said_paragraph(LONG, n, 90);
            assert_eq!(got, all, "{n} lines");
        }
        let (one, _, _) = said_paragraph("short", 1, 200);
        assert_eq!(one, ["short"]);
        // One line with more after it: the mark, on that one line.
        let (cut, _, _) = said_paragraph(LONG, 1, 90);
        assert_eq!(cut.len(), 1);
        assert!(cut[0].ends_with(DOTS), "{cut:?}");
    }

    #[test]
    fn a_clamped_paragraph_is_as_tall_as_its_lines() {
        let theme = Theme::DARK;
        let r = sumie::new(300, 300).unwrap();
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let p = t
            .paragraph_static(Some(root), LONG, TextRole::Body)
            .unwrap();
        t.set_style(p, Style::new().width(Length::Fixed(90)));
        let line = r.measure_text("Ag", &theme.text_style(TextRole::Body)).h;
        t.update(&r, &theme, Rect::new(0, 0, 300, 300));
        let all = t.rect(p).unwrap().h;
        t.set_max_lines(p, 2);
        t.update(&r, &theme, Rect::new(0, 0, 300, 300));
        assert_eq!(
            t.rect(p).unwrap().h,
            2 * line + line / 5,
            "two lines and the gap"
        );
        assert!(t.rect(p).unwrap().h < all);
        t.set_max_lines(p, 0);
        t.update(&r, &theme, Rect::new(0, 0, 300, 300));
        assert_eq!(t.rect(p).unwrap().h, all, "back to all of it");
    }

    #[test]
    fn the_mark_always_follows_where_the_text_fits_or_not() {
        let mut buf = [0u8; ROOM];
        let six = |s: &str| s.chars().count() as u32 * 6;
        assert_eq!(
            marked("ab", 60, "~", six, &mut buf),
            "ab~",
            "fits with the mark"
        );
        let mut buf = [0u8; ROOM];
        assert_eq!(
            marked("abcdef", 24, "~", six, &mut buf),
            "abc~",
            "cut to fit with the mark"
        );
        let mut buf = [0u8; ROOM];
        assert_eq!(
            shortened("ab", 60, "~", six, &mut buf),
            "ab",
            "shortened leaves what fits"
        );
    }

    #[test]
    fn a_button_a_tab_and_a_row_narrower_than_their_text_end_in_an_ellipsis_that_fits() {
        let theme = Theme::DARK;
        let long = "Something far too long for it";
        let mut r = Said(
            sumie::new(240, 200).unwrap(),
            std::vec::Vec::new(),
            std::vec::Vec::new(),
        );
        let mut t = Tree::<16>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let narrow = Style::new().width(Length::Fixed(96));
        let b = t
            .button(Some(root), long, crate::theme::ButtonVariant::Secondary)
            .unwrap();
        t.set_style(b, narrow);
        let tab = t.tab(Some(root), None, long, false).unwrap();
        t.set_style(tab, narrow);
        let row = t.list_item(Some(root), long, false).unwrap();
        t.set_style(row, narrow);
        // With an icon in front, the icon and its gap are not for the text: all of it still fits the room, and starts where the
        // button's content starts.
        let with_icon = t
            .button_with_icon(
                Some(root),
                fusuma_icons::Icon::Search,
                long,
                crate::theme::ButtonVariant::Secondary,
            )
            .unwrap();
        t.set_style(with_icon, narrow);
        // A button that fits is left alone.
        t.button(Some(root), "Fits", crate::theme::ButtonVariant::Secondary)
            .unwrap();
        t.update(&r, &theme, Rect::new(0, 0, 240, 200));
        t.paint(&mut r, &theme).unwrap();
        let said: std::vec::Vec<&std::string::String> = r.1.iter().collect();
        // The icon is drawn too, so the button with one says two things.
        assert_eq!(said.len(), 6, "{said:?}");
        let style = theme.text_style(TextRole::Body);
        let room = 96 - theme.spacing.md * 2;
        for text in &said[..3] {
            assert!(text.starts_with("Some") && text.ends_with(DOTS), "{text:?}");
            let w = r.0.measure_text(text, &style).w;
            assert!(w <= room, "{text:?} is {w} wide, the room is {room}");
            // One more character would not fit.
            let kept = text.trim_end_matches(DOTS).chars().count();
            let more: std::string::String =
                long.chars().take(kept + 1).chain(DOTS.chars()).collect();
            assert!(
                r.0.measure_text(&more, &style).w > room || more.contains(" \u{2026}"),
                "{more:?} fits too"
            );
        }
        // The button with an icon: its text ends in the mark, and icon, gap and text lie inside the button.
        let at = t.rect(with_icon).unwrap();
        let (icon_at, text_at) = (r.2[3], r.2[4]);
        let text_w = r.0.measure_text(said[4], &style).w;
        assert!(said[4].ends_with(DOTS), "{:?}", said[4]);
        assert!(icon_at >= at.x, "the icon starts left of its button");
        assert!(
            text_at as u32 + text_w <= (at.x as u32) + at.w - theme.spacing.md,
            "the text ({text_at} + {text_w}) runs into the padding of the button ({} + {})",
            at.x,
            at.w
        );
        assert_eq!(said[5].as_str(), "Fits");
    }

    #[test]
    fn a_text_longer_than_the_buffer_is_cut_to_what_the_buffer_holds() {
        let mut buf = [0; ROOM];
        let long = "x".repeat(500);
        let got = shortened(&long, 4990, DOTS, tens, &mut buf);
        assert_eq!(got.len(), ROOM);
        assert!(got.ends_with(DOTS) && got.starts_with("xxx"));
        // Wide characters at the end of the buffer: none is split.
        let wide = "\u{20ac}".repeat(100);
        let got = shortened(&wide, 990, DOTS, tens, &mut buf);
        assert!(got.ends_with(DOTS) && got.len() <= ROOM);
        assert!(got.trim_end_matches(DOTS).chars().all(|c| c == '\u{20ac}'));
    }
}
