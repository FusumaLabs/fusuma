//! [`Measure`]: how big text is, which is all a layout needs to know about a renderer.

use crate::geometry::Size;
use crate::renderer::Renderer;
use crate::text::TextStyle;

/// Measures text. A layout asks for nothing else, so it needs no renderer: a text UI measures in character cells
/// (one column a character, one row a line) and lays out the same widgets without drawing a pixel.
pub trait Measure {
    /// The size `text` would cover in `style`: pixels for a renderer, cells for a text UI.
    fn measure_text(&self, text: &str, style: &TextStyle) -> Size;

    /// Where a caret before byte `at` of `text` stands, in pixels (cells) from the start of the line. The default is the width
    /// of the text before it, right for text that runs left to right one letter at a time; a renderer that shapes text
    /// answers by its clusters, also for right-to-left text and ligatures.
    fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
        prefix_caret_x(&|s| self.measure_text(s, style).w, text, at)
    }

    /// The byte of `text` whose caret stands nearest to `x`.
    fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
        prefix_index_at(&|s| self.measure_text(s, style).w, text, x)
    }

    /// Calls `out(left, right)` for each stretch that bytes `lo..hi` cover: one in the default, several where a shaped text
    /// changes direction.
    fn selection_spans(
        &self,
        text: &str,
        style: &TextStyle,
        lo: usize,
        hi: usize,
        out: &mut dyn FnMut(i32, i32),
    ) {
        let (a, b) = (self.caret_x(text, style, lo), self.caret_x(text, style, hi));
        out(
            i32::try_from(a).unwrap_or(i32::MAX),
            i32::try_from(b).unwrap_or(i32::MAX),
        );
    }
}

/// The width of `text` before byte `at` (moved back to a character boundary), by measuring that prefix.
pub fn prefix_caret_x(width: &dyn Fn(&str) -> u32, text: &str, at: usize) -> u32 {
    // Past the end is not a boundary either, so this also brings `at` back to the end.
    let mut at = at;
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    width(&text[..at])
}

/// The character boundary of `text` whose prefix is nearest to `x` wide (the earlier on a tie).
pub fn prefix_index_at(width: &dyn Fn(&str) -> u32, text: &str, x: i32) -> usize {
    let (mut best, mut best_d) = (0, i64::MAX);
    let mut at = 0;
    loop {
        let d = (i64::from(width(&text[..at])) - i64::from(x)).abs();
        if d < best_d {
            (best, best_d) = (at, d);
        }
        match text[at..].chars().next() {
            Some(c) => at += c.len_utf8(),
            None => return best,
        }
    }
}

/// Every renderer measures with its own text drawing.
impl<R: Renderer + ?Sized> Measure for R {
    fn measure_text(&self, text: &str, style: &TextStyle) -> Size {
        Renderer::measure_text(self, text, style)
    }

    fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
        Renderer::caret_x(self, text, style, at)
    }

    fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
        Renderer::index_at(self, text, style, x)
    }

    fn selection_spans(
        &self,
        text: &str,
        style: &TextStyle,
        lo: usize,
        hi: usize,
        out: &mut dyn FnMut(i32, i32),
    ) {
        Renderer::selection_spans(self, text, style, lo, hi, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten wide a byte of the text, so a two-byte character is twenty.
    fn w(s: &str) -> u32 {
        s.len() as u32 * 10
    }

    #[test]
    fn a_caret_is_the_width_before_it_and_a_byte_inside_a_character_means_the_one_before() {
        assert_eq!(prefix_caret_x(&w, "abc", 0), 0);
        assert_eq!(prefix_caret_x(&w, "abc", 2), 20);
        assert_eq!(prefix_caret_x(&w, "abc", 3), 30);
        assert_eq!(prefix_caret_x(&w, "abc", 99), 30);
        // "é" is two bytes: byte 2 is inside it, so the caret is before it.
        assert_eq!(prefix_caret_x(&w, "aéb", 2), 10);
        assert_eq!(prefix_caret_x(&w, "aéb", 3), 30);
    }

    #[test]
    fn a_press_finds_the_nearest_boundary_the_earlier_on_a_tie_and_only_boundaries() {
        assert_eq!(prefix_index_at(&w, "abc", -40), 0);
        assert_eq!(prefix_index_at(&w, "abc", 4), 0);
        assert_eq!(prefix_index_at(&w, "abc", 6), 1);
        assert_eq!(
            prefix_index_at(&w, "abc", 15),
            1,
            "a tie goes to the earlier"
        );
        assert_eq!(prefix_index_at(&w, "abc", 16), 2);
        assert_eq!(prefix_index_at(&w, "abc", 500), 3);
        assert_eq!(prefix_index_at(&w, "", 5), 0);
        // "é" spans 10..30: a press inside it gives a boundary, never byte 2.
        for x in 0..60 {
            assert!(
                [0, 1, 3, 4].contains(&prefix_index_at(&w, "aéb", x)),
                "x = {x}"
            );
        }
        assert_eq!(prefix_index_at(&w, "aéb", 28), 3);
    }
}
