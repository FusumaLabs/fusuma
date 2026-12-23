//! Wrapped text: a paragraph breaks its text into lines that fit the width it is given, at spaces (a word longer than
//! the line is cut where it no longer fits) and at a newline, and a text view is a paragraph in a scroll container.
//! The lines are worked out with the renderer's own measuring, so they fit on sumie (Parley) and on the integer
//! renderer (glyph atlases) alike; the same code draws them.

use fusuma_render::{Point, Renderer, Size};
use unicode_segmentation::UnicodeSegmentation;

use crate::theme::{TextRole, Theme};
use crate::tree::{BuildError, Flags, Kind, NodeId, SmallText, Style, Tree};

/// The text of a paragraph: short text stored inline, or a longer `'static` string (a constant, or a leaked one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Para {
    Inline(SmallText),
    Static(&'static str),
}

impl Para {
    /// Retain the longest prefix of the original text that fits without splitting a grapheme.
    pub(crate) fn inline_text(text: &str) -> SmallText {
        let end = if text.len() <= crate::TEXT_CAP {
            text.len()
        } else {
            text.grapheme_indices(true)
                .take_while(|(at, grapheme)| at + grapheme.len() <= crate::TEXT_CAP)
                .last()
                .map_or(0, |(at, grapheme)| at + grapheme.len())
        };
        SmallText::new(&text[..end])
    }

    pub(crate) fn as_str(&self) -> &str {
        match self {
            Self::Inline(t) => t.as_str(),
            Self::Static(s) => s,
        }
    }
}

/// The lines of `text` that fit `width` pixels, as byte ranges, in order. A line is as many words as fit; a newline
/// ends one; a word wider than `width` is broken at an extended grapheme boundary (at least one grapheme).
/// This is not a full Unicode line-break algorithm or a guarantee of shaping-cluster boundaries.
pub(crate) struct Lines<'a, F: Fn(&str) -> u32> {
    text: &'a str,
    at: usize,
    width: u32,
    measure: F,
}

impl<'a, F: Fn(&str) -> u32> Lines<'a, F> {
    /// The lines of `text` at `width`, measured with `measure`.
    pub(crate) fn new(text: &'a str, width: u32, measure: F) -> Self {
        Self::resume(text, 0, width, measure)
    }

    /// The lines of `text` from byte `at` (what [`at`](Self::at) said after a line), so a caller can put the measuring
    /// away between lines.
    pub(crate) fn resume(text: &'a str, at: usize, width: u32, measure: F) -> Self {
        Self {
            text,
            at,
            width,
            measure,
        }
    }

    /// Where the next line starts.
    pub(crate) const fn at(&self) -> usize {
        self.at
    }
}

impl<F: Fn(&str) -> u32> Iterator for Lines<'_, F> {
    type Item = (usize, usize);

    fn next(&mut self) -> Option<(usize, usize)> {
        let text = self.text;
        if self.at > text.len() {
            return None;
        }
        let start = self.at;
        let rest = &text[start..];
        // A hard line break ends the line; what comes after it starts the next.
        let (hard, after) = rest.find('\n').map_or((rest.len(), None), |n| {
            // CRLF is one hard break, not a trailing carriage return in the line.
            let end = if rest.as_bytes().get(n.wrapping_sub(1)) == Some(&b'\r') {
                n - 1
            } else {
                n
            };
            (end, Some(n + 1))
        });
        let line = &rest[..hard];
        let fits = |s: &str| (self.measure)(s) <= self.width;
        let end = if fits(line) {
            hard
        } else {
            // Only a whole ASCII-space grapheme is a word separator. A space
            // carrying a mark, or following a Prepend character, must not be eaten.
            let mut best = None;
            let mut spaces = None;
            for (i, grapheme) in line.grapheme_indices(true) {
                if grapheme == " " {
                    let first = *spaces.get_or_insert(i);
                    if i > 0 {
                        if fits(&line[..i]) {
                            best = Some(first);
                        } else {
                            break;
                        }
                    }
                } else {
                    spaces = None;
                }
            }
            match best.filter(|&end| end > 0) {
                Some(i) => i,
                None => {
                    // Emit at least one whole grapheme, even when it exceeds the width.
                    let mut cut = 0;
                    for (at, grapheme) in line.grapheme_indices(true) {
                        let end = at + grapheme.len();
                        if !fits(&line[..end]) {
                            if cut == 0 {
                                cut = end;
                            }
                            break;
                        }
                        cut = end;
                    }
                    cut
                }
            }
        };
        // Where the next line starts: after the spaces that the break ate, or after the newline.
        let mut next = start + end;
        if end == line.len() {
            next = after.map_or(text.len() + 1, |n| start + n);
        } else {
            for grapheme in text[next..].graphemes(true) {
                if grapheme != " " {
                    break;
                }
                next += grapheme.len();
            }
        }
        self.at = next;
        Some((start, start + end))
    }
}

impl<const N: usize> Tree<N> {
    /// Adds a paragraph: `text` (up to [`TEXT_CAP`](crate::TEXT_CAP) bytes) wrapped to the width it gets. If it is
    /// longer, the retained prefix ends at an extended grapheme boundary; an oversized first grapheme retains no text.
    /// Omitted text is not indicated by the line-clamp ellipsis. Use [`paragraph_static`](Self::paragraph_static) for
    /// longer static text. Give it a width (`Length::Fixed`, or a `Fill` or a `Stretch` in its parent) or it takes the width of the screen.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn paragraph(
        &mut self,
        parent: Option<NodeId>,
        text: &str,
        role: TextRole,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Paragraph {
                text: Para::Inline(Para::inline_text(text)),
                role,
                wrap_w: crate::tree::NOT_PLACED,
                max_lines: 0,
            },
            Style::DEFAULT,
        )
    }

    /// Adds a paragraph of a longer text that lives for ever (a constant, or one leaked on purpose).
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn paragraph_static(
        &mut self,
        parent: Option<NodeId>,
        text: &'static str,
        role: TextRole,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Paragraph {
                text: Para::Static(text),
                role,
                wrap_w: crate::tree::NOT_PLACED,
                max_lines: 0,
            },
            Style::DEFAULT,
        )
    }

    /// Adds a text view: a scroll container (`style` should give it a height) with one paragraph in it, which
    /// scrolls by drag, wheel and keys when the text is taller than the view. Returns the container and the paragraph.
    ///
    /// # Errors
    /// [`BuildError`] when a node cannot be added there.
    pub fn text_view(
        &mut self,
        parent: Option<NodeId>,
        text: &'static str,
        style: Style,
    ) -> Result<(NodeId, NodeId), BuildError> {
        let view = self.scroll(parent, style.align(crate::tree::CrossAlign::Stretch))?;
        let para = self.paragraph_static(Some(view), text, TextRole::Body)?;
        Ok((view, para))
    }

    /// Limits paragraph `id` to `lines` lines (0: as many as it needs, the default): the last one ends in an ellipsis when
    /// there is more text (`-webkit-line-clamp`). The layout is redone.
    pub fn set_max_lines(&mut self, id: NodeId, lines: u8) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Paragraph { max_lines, .. } = &mut self.nodes[i].kind
            && *max_lines != lines
        {
            *max_lines = lines;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// Limits the wrapping row `id` to `lines` lines (0: as many as it needs, the default): the children on later lines get no
    /// room, as `-webkit-line-clamp` does for the boxes of a row of tags. A grid ignores it. The layout is redone.
    pub fn set_flow_lines(&mut self, id: NodeId, lines: u8) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Flow { max_lines, .. } = &mut self.nodes[i].kind
            && *max_lines != lines
        {
            *max_lines = lines;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// Places a flow's wrapped lines from the opposite cross edge, without
    /// changing child traversal or accessibility order. Applies to wrapping
    /// rows and fixed-height [`Tree::column_flow`] columns; grids ignore it.
    /// A stale ID or a non-flow ID is ignored. Changing the setting requests
    /// layout and paint, so retained layouts are updated on the next frame.
    pub fn set_wrap_reverse(&mut self, id: NodeId, on: bool) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Flow {
            cols: 0,
            wrap_reverse,
            ..
        } = &mut self.nodes[i].kind
            && *wrap_reverse != on
        {
            *wrap_reverse = on;
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// Replaces the text of a paragraph with a `'static` one; the layout is redone.
    pub fn set_paragraph_static(&mut self, id: NodeId, to: &'static str) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Paragraph { text, .. } = &mut self.nodes[i].kind
            && text.as_str() != to
        {
            *text = Para::Static(to);
            self.request(i, Flags::LAYOUT | Flags::PAINT);
        }
    }

    /// The height of one line of `role`'s text and the space added between lines.
    pub(crate) fn line_metrics<M: fusuma_render::Measure>(
        r: &M,
        theme: &Theme,
        role: TextRole,
    ) -> (u32, u32) {
        let h = r.measure_text("Ag", &theme.text_style(role)).h.max(1);
        (h, h / 5)
    }

    /// The size a paragraph wants when wrapped to `wrap` pixels: the widest line and all the lines.
    pub(crate) fn measure_paragraph<M: fusuma_render::Measure>(
        r: &M,
        theme: &Theme,
        text: &str,
        role: TextRole,
        wrap: u32,
        max_lines: u8,
    ) -> Size {
        let style = theme.text_style(role);
        let (h, gap) = Self::line_metrics(r, theme, role);
        let measure = |s: &str| r.measure_text(s, &style).w;
        let (mut lines, mut widest) = (0u32, 0u32);
        for (a, b) in Lines::new(text, wrap, measure) {
            lines = lines.saturating_add(1);
            widest = widest.max(measure(&text[a..b]));
            if max_lines > 0 && lines >= u32::from(max_lines) {
                break;
            }
        }
        let lines = lines.max(1);
        Size::new(
            widest,
            lines
                .saturating_mul(h)
                .saturating_add((lines - 1).saturating_mul(gap)),
        )
    }

    /// Draws a paragraph, line by line, clipped to its rectangle.
    pub(crate) fn paint_paragraph<R: Renderer>(
        &self,
        i: usize,
        r: &mut R,
        theme: &Theme,
    ) -> Result<(), R::Error> {
        let n = &self.nodes[i];
        let Kind::Paragraph {
            text,
            role,
            max_lines,
            ..
        } = n.kind
        else {
            return Ok(());
        };
        let inner = self.effective_style(n).inner(n.rect);
        let style = theme.text_style(role);
        let (h, gap) = Self::line_metrics(r, theme, role);
        let text = text.as_str();
        let mut y = i64::from(inner.y);
        let mut at = 0;
        let mut shown = 0u32;
        let clip = n.rect;
        Self::in_clip(r, clip, |r| {
            loop {
                // One line at a time: the renderer is borrowed to measure, then to draw.
                let line = {
                    let measure = |s: &str| r.measure_text(s, &style).w;
                    let mut lines = Lines::resume(text, at, inner.w, measure);
                    let line = lines.next();
                    at = lines.at();
                    line
                };
                let Some((a, b)) = line else { return Ok(()) };
                shown += 1;
                // The last line that may be shown, with more text after it, ends in the mark.
                let cut = max_lines > 0 && shown >= u32::from(max_lines) && at <= text.len();
                let top = y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
                // Lines above or below the rectangle are not drawn (a long text in a scroll container).
                let bottom = y + i64::from(h);
                if bottom > i64::from(clip.y) && y < i64::from(clip.bottom()) && b > a {
                    if cut {
                        let mut buf = [0u8; crate::ellipsis::ROOM];
                        let width = |s: &str| r.measure_text(s, &style).w;
                        let line =
                            crate::ellipsis::marked(&text[a..b], inner.w, "…", width, &mut buf);
                        r.draw_text(line, Point::new(inner.x, top), &style)?;
                    } else {
                        r.draw_text(&text[a..b], Point::new(inner.x, top), &style)?;
                    }
                }
                if cut {
                    return Ok(());
                }
                y += i64::from(h) + i64::from(gap);
                if y >= i64::from(clip.bottom()) {
                    return Ok(());
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::{Color, Probe, Rect, Renderer};
    use sumie::Rgba;

    use super::*;
    use crate::event::Pointer;
    use crate::theme::Theme;
    use crate::tree::{CrossAlign, Length};

    const THEME: Theme = crate::theme::BITMAP_TEST;

    /// Six pixels a character, whatever it is: the tests then count in characters.
    fn six(s: &str) -> u32 {
        s.chars().count() as u32 * 6
    }

    fn lines(text: &str, chars: u32) -> Vec<&str> {
        Lines::new(text, chars * 6, six)
            .map(|(a, b)| &text[a..b])
            .collect()
    }

    #[test]
    fn words_fill_a_line_and_the_rest_goes_on_the_next() {
        assert_eq!(lines("the quick brown fox", 10), ["the quick", "brown fox"]);
        assert_eq!(lines("the quick brown fox", 9), ["the quick", "brown fox"]);
        assert_eq!(
            lines("the quick brown fox", 8),
            ["the", "quick", "brown", "fox"]
        );
        assert_eq!(lines("the quick brown fox", 100), ["the quick brown fox"]);
        assert_eq!(lines("", 10), [""], "no text is one empty line");
        // The spaces that a break eats are gone, the ones inside a line stay.
        assert_eq!(lines("aa   bb  cc", 5), ["aa", "bb", "cc"]);
        assert_eq!(lines("aa  bb", 10), ["aa  bb"]);
    }

    #[test]
    fn a_newline_always_ends_a_line_and_a_trailing_one_leaves_an_empty_line() {
        assert_eq!(lines("one\ntwo", 20), ["one", "two"]);
        assert_eq!(lines("one\n\nthree", 20), ["one", "", "three"]);
        assert_eq!(lines("a\n", 20), ["a", ""]);
        assert_eq!(lines("\n", 20), ["", ""]);
        assert_eq!(
            lines("long words wrap\nand so do these", 6),
            ["long", "words", "wrap", "and so", "do", "these"]
        );
    }

    #[test]
    fn a_word_wider_than_the_line_is_cut_and_nothing_loops() {
        assert_eq!(lines("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(
            lines("ab abcdefghij cd", 4),
            ["ab", "abcd", "efgh", "ij", "cd"]
        );
        // No room for even one character: one character a line, and it ends.
        assert_eq!(lines("abc", 0), ["a", "b", "c"]);
        assert_eq!(Lines::new("abc", 0, six).count(), 3);
        // Multi-byte characters are never split.
        assert_eq!(
            lines("éééé 日本語日本語", 3),
            ["ééé", "é", "日本語", "日本語"]
        );
    }

    #[test]
    fn regression_emergency_break_keeps_basic_combining_sequence() {
        assert_eq!(lines("e\u{301}x", 1), ["e\u{301}", "x"]);
        assert_eq!(lines("ae\u{301}x", 2), ["a", "e\u{301}", "x"]);
        assert_eq!(lines("e\u{301}x", 0), ["e\u{301}", "x"]);
    }

    #[test]
    fn regression_emergency_break_keeps_zwj_sequence_and_makes_progress() {
        let emoji = "👩\u{200d}💻";
        assert_eq!(lines("👩\u{200d}💻x", 1), [emoji, "x"]);
        assert_eq!(lines("👩\u{200d}💻x", 0), [emoji, "x"]);
        assert_eq!(lines("👩\u{200d}💻\nX", 0), [emoji, "X"]);
        assert_eq!(Lines::new("👩\u{200d}💻x", 0, six).count(), 2);
    }

    #[test]
    fn regression_emergency_break_keeps_variation_and_skin_tone() {
        assert_eq!(lines("✈\u{fe0f}x", 1), ["✈\u{fe0f}", "x"]);
        assert_eq!(lines("👍🏽x", 1), ["👍🏽", "x"]);
        assert_eq!(lines("a\u{200d} b", 0), ["a\u{200d}", "b"]);
        assert_eq!(lines("abc", 1), ["a", "b", "c"]);
    }

    #[test]
    fn inline_storage_stops_before_a_grapheme_crossing_capacity() {
        for (prefix, cluster) in [
            (63, "e\u{301}"),
            (60, "👩‍💻"),
            (60, "🇺🇸"),
            (63, "\r\n"),
            (62, "क्ष"),
        ] {
            let expected = "x".repeat(prefix);
            let source = format!("{expected}{cluster}z");
            assert_eq!(Para::inline_text(&source).as_str(), expected);
        }
        let huge = format!("a{}", "\u{301}".repeat(crate::TEXT_CAP));
        assert_eq!(Para::inline_text(&huge).as_str(), "");
        let exact = format!("{}e\u{301}", "x".repeat(61));
        assert_eq!(exact.len(), crate::TEXT_CAP);
        assert_eq!(Para::inline_text(&exact).as_str(), exact);
    }

    #[test]
    fn inline_paragraph_creation_and_retained_updates_share_storage_boundaries() {
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        let prefix = "x".repeat(63);
        let input = format!("{prefix}e\u{301}z");
        let id = t.paragraph(Some(root), &input, TextRole::Body).unwrap();
        assert_eq!(t.text(id), Some(prefix.as_str()));
        assert_eq!(t.semantic(id).unwrap().name, prefix);

        t.clear_flag(Flags::LAYOUT | Flags::PAINT | Flags::ANIM);
        let same_prefix = format!("{prefix}a\u{301}more");
        t.set_text(id, &same_prefix);
        assert!(
            !t.nodes[t.slot(id).unwrap()]
                .own
                .has(Flags::LAYOUT | Flags::PAINT)
        );

        let next_prefix = "y".repeat(60);
        let next = format!("{next_prefix}🇺🇸z");
        t.set_text(id, &next);
        assert_eq!(t.text(id), Some(next_prefix.as_str()));
        assert_eq!(t.semantic(id).unwrap().name, next_prefix);
        let flags = t.nodes[t.slot(id).unwrap()].own;
        assert!(flags.has(Flags::LAYOUT) && flags.has(Flags::PAINT));

        t.set_paragraph_static(id, "static paragraph");
        t.set_text(id, "not an inline paragraph");
        assert_eq!(t.text(id), Some("static paragraph"));
    }

    #[test]
    fn indic_conjunct_and_spacing_mark_remain_whole() {
        assert_eq!(lines("क्षx", 1), ["क्ष", "x"]);
        assert_eq!(lines("काx", 1), ["का", "x"]);
    }
    #[test]
    fn regional_indicators_pair_from_the_start() {
        assert_eq!(lines("🇺🇸🇨🇦x", 1), ["🇺🇸", "🇨🇦", "x"]);
        assert_eq!(lines("🇺🇸🇨x", 1), ["🇺🇸", "🇨", "x"]);
    }
    #[test]
    fn emoji_zwj_is_one_grapheme_but_arbitrary_zwj_does_not_join_letters() {
        assert_eq!(lines("👩🏽‍💻x", 1), ["👩🏽‍💻", "x"]);
        assert_eq!(lines("a\u{200d}bx", 1), ["a\u{200d}", "b", "x"]);
    }
    #[test]
    fn crlf_is_one_hard_break_and_has_no_stray_carriage_return() {
        assert_eq!(lines("a\r\nb\r\n", 20), ["a", "b", ""]);
        assert_eq!(lines("\r\n\r\nx", 0), ["", "", "x"]);
    }
    #[test]
    fn space_with_combining_mark_or_prepend_is_not_discarded_or_split() {
        assert_eq!(lines("a \u{301}b", 1), ["a", " \u{301}", "b"]);
        assert_eq!(lines("a\u{600} b", 1), ["a", "\u{600} ", "b"]);
    }

    #[test]
    fn every_line_and_resumed_offset_is_a_grapheme_boundary() {
        for text in ["क्ष 🇺🇸👩🏽‍💻", "a \u{301}b\r\n\u{600} x", "🇺🇸🇨🇦🇬"]
        {
            let boundaries: Vec<_> = text
                .grapheme_indices(true)
                .map(|(at, _)| at)
                .chain([text.len()])
                .collect();
            for width in 0..=8 {
                let expected: Vec<_> = Lines::new(text, width * 6, six).collect();
                let mut lines = Lines::new(text, width * 6, six);
                let mut index = 0;
                while let Some((a, b)) = lines.next() {
                    assert!(boundaries.contains(&a) && boundaries.contains(&b));
                    let at = lines.at();
                    if at <= text.len() {
                        assert!(boundaries.contains(&at));
                        assert_eq!(
                            Lines::resume(text, at, width * 6, six).collect::<Vec<_>>(),
                            expected[index + 1..]
                        );
                    }
                    index += 1;
                }
            }
        }
    }

    #[test]
    fn whatever_the_text_and_width_the_lines_cover_it_in_order_and_fit() {
        let mut seed = 99u64;
        let mut next = |n: u32| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) as u32) % n
        };
        let alphabet = ['a', 'b', 'é', ' ', ' ', '日', '\n', 'x'];
        for _ in 0..300 {
            let text: String = (0..next(60)).map(|_| alphabet[next(8) as usize]).collect();
            let chars = next(12);
            let got: Vec<(usize, usize)> = Lines::new(&text, chars * 6, six).collect();
            assert!(got.len() <= text.chars().count() + 2, "{text:?}: {got:?}");
            let mut last = 0;
            for &(a, b) in &got {
                assert!(a >= last && a <= b && b <= text.len(), "{text:?}: {got:?}");
                last = b;
                let line = &text[a..b];
                assert!(!line.contains('\n'));
                assert!(six(line) <= chars.max(1) * 6, "{line:?} at {chars}");
            }
            // Every character that is not a space or a newline is on some line, in order.
            let kept: String = got
                .iter()
                .flat_map(|&(a, b)| text[a..b].chars())
                .filter(|c| !matches!(c, ' ' | '\n'))
                .collect();
            let want: String = text.chars().filter(|c| !matches!(c, ' ' | '\n')).collect();
            assert_eq!(kept, want, "{text:?} at {chars}");
        }
    }

    fn screen(w: u32, h: u32) -> Rgba {
        sumie::new(w, h).unwrap()
    }

    const TEXT: &str =
        "Fusuma draws the same text on a watch and on a desktop, wrapping it to the room it has";

    #[test]
    fn a_paragraph_is_as_tall_as_its_lines_and_taller_when_narrower() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Stretch))
            .unwrap();
        let p = t
            .paragraph(Some(root), "a few words to wrap onto lines", TextRole::Body)
            .unwrap();
        let line = screen(10, 10)
            .measure_text("Ag", &THEME.text_style(TextRole::Body))
            .h;
        t.update(&screen(10, 10), &THEME, Rect::new(0, 0, 400, 300));
        assert_eq!(t.rect(p).unwrap().h, line, "one line when it fits");
        let mut last = 0;
        for w in [300, 200, 120, 80, 40] {
            t.update(&screen(10, 10), &THEME, Rect::new(0, 0, w, 300));
            let r = t.rect(p).unwrap();
            assert_eq!(r.w, w, "stretched across the column");
            assert!(
                r.h >= last,
                "narrower is never shorter: {} after {last}",
                r.h
            );
            let n = (r.h + line / 5) / (line + line / 5);
            assert!(
                n >= 1 && r.h == n * line + (n - 1) * (line / 5),
                "whole lines: {}",
                r.h
            );
            last = r.h;
        }
        assert!(last > line * 3, "40 px is many lines: {last}");
        assert_eq!(t.text(p), Some("a few words to wrap onto lines"));
        t.set_text(p, "short");
        t.update(&screen(10, 10), &THEME, Rect::new(0, 0, 100, 300));
        assert_eq!(
            t.rect(p).unwrap().h,
            line,
            "the text changed, so did the height"
        );
    }

    #[test]
    fn a_fixed_width_wraps_to_that_width_whatever_the_screen() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let p = t
            .paragraph_static(Some(root), TEXT, TextRole::Body)
            .unwrap();
        t.set_style(p, Style::new().width(Length::Fixed(150)).padding(4));
        t.update(&screen(10, 10), &THEME, Rect::new(0, 0, 600, 600));
        let r = t.rect(p).unwrap();
        assert_eq!(r.w, 150);
        let (line, gap) = (
            screen(10, 10)
                .measure_text("Ag", &THEME.text_style(TextRole::Body))
                .h,
            0,
        );
        let _ = gap;
        assert!(r.h > line * 3, "{TEXT:?} wraps at 142 px: {}", r.h);
    }

    #[test]
    fn it_draws_every_line_inside_its_rectangle_and_nothing_outside() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().padding(10).align(CrossAlign::Stretch))
            .unwrap();
        let p = t
            .paragraph_static(Some(root), TEXT, TextRole::Body)
            .unwrap();
        let (w, h) = (140u32, 200u32);
        let mut s = screen(w, h);
        t.update(&s, &THEME, Rect::new(0, 0, w, h));
        s.clear(THEME.colors.background).unwrap();
        t.paint(&mut s, &THEME).unwrap();
        let r = t.rect(p).unwrap();
        let bg = THEME.colors.background;
        let inked = |y: i32| (0..w as i32).any(|x| s.pixel(x, y) != Some(bg));
        let line = screen(10, 10)
            .measure_text("Ag", &THEME.text_style(TextRole::Body))
            .h as i32;
        let lines = (r.h as i32 + line / 5) / (line + line / 5);
        assert!(lines >= 3);
        for k in 0..lines {
            let y0 = r.y + k * (line + line / 5);
            assert!((y0..y0 + line).any(inked), "line {k} has ink");
        }
        for y in (0..r.y).chain(r.bottom()..h as i32) {
            assert!(!inked(y), "row {y} outside the paragraph is clean");
        }
        for y in r.y..r.bottom() {
            for x in (0..r.x).chain(r.right()..w as i32) {
                assert_eq!(s.pixel(x, y), Some(bg), "({x}, {y}) is outside it");
            }
        }
    }

    #[test]
    fn a_text_view_scrolls_text_that_is_taller_than_it() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Stretch))
            .unwrap();
        let (view, para) = t
            .text_view(Some(root), TEXT, Style::new().height(Length::Fixed(40)))
            .unwrap();
        let mut s = screen(120, 120);
        t.update(&s, &THEME, Rect::new(0, 0, 120, 120));
        assert!(
            t.scroll_max(view).unwrap() > 20,
            "taller than the view: {:?}",
            t.scroll_max(view)
        );
        let before = t.rect(para).unwrap();
        t.pointer(Pointer::Wheel(fusuma_render::Point::new(10, 10), 25));
        t.update(&s, &THEME, Rect::new(0, 0, 120, 120));
        assert_eq!(t.scroll_offset(view), Some(25));
        assert_eq!(t.rect(para).unwrap().y, before.y - 25);
        s.clear(THEME.colors.background).unwrap();
        t.paint(&mut s, &THEME).unwrap();
        // Nothing is drawn below the view.
        let bg = THEME.colors.background;
        let v = t.rect(view).unwrap();
        for y in v.bottom()..120 {
            assert!((0..120).all(|x| s.pixel(x, y) == Some(bg)), "row {y}");
        }
        let _ = Color::BLACK;
    }

    #[test]
    fn a_stale_handle_and_the_wrong_kind_are_ignored() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let p = t.paragraph(Some(root), "x", TextRole::Body).unwrap();
        let l = t.label(Some(root), "y", TextRole::Body).unwrap();
        t.set_paragraph_static(l, "no");
        assert_eq!(t.text(l), Some("y"));
        t.remove(p);
        t.set_paragraph_static(p, "gone");
        assert_eq!(t.text(p), None);
    }
}
