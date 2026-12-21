#![allow(clippy::unwrap_used)]
//! The real UI and generic tsubo walkers share adaptive sizing and settling.
use fusuma_render::Rect;
use fusuma_ui::{Axis, CellMeasure, CrossAlign, Length, Style, TextRole, Theme, Tree};
use tsubo::{
    Size,
    tree::{self, Dirty, Nodes, Style as Plain},
};
struct Generic {
    s: [Plain; 6],
    size: [Size; 6],
    rect: [Rect; 6],
    dirty: [Dirty; 6],
    adaptive: bool,
    invalid_pair: bool,
}
impl Generic {
    fn new(sibling: u32, pad: u32, reverse: bool) -> Self {
        let mut s = [Plain::DEFAULT; 6];
        s[0].axis = Axis::Row;
        s[0].width = Length::Fill(1);
        s[0].height = Length::Fill(1);
        s[0].align = CrossAlign::Stretch;
        s[1].width = Length::Fixed(sibling);
        s[2].width = Length::Fill(1);
        s[2].align = CrossAlign::Stretch;
        s[3].width = Length::Fill(1);
        s[3].wrap = true;
        s[3].gap = 1;
        s[3].align = CrossAlign::Center;
        s[3].padding = [pad; 4];
        s[3].reverse = reverse;
        s[4].width = Length::Fixed(8);
        Self {
            s,
            size: [Size::new(0, 0); 6],
            rect: [Rect::new(0, 0, 0, 0); 6],
            dirty: [Dirty::ALL; 6],
            adaptive: true,
            invalid_pair: false,
        }
    }
    fn set_sibling(&mut self, w: u32) {
        self.s[1].width = Length::Fixed(w);
        tree::mark(self, 1);
    }
}
impl Nodes for Generic {
    type Id = usize;
    fn style(&self, i: usize) -> Plain {
        self.s[i]
    }
    fn parent(&self, i: usize) -> Option<usize> {
        match i {
            0 => None,
            1 | 2 => Some(0),
            3 => Some(2),
            4 | 5 => Some(3),
            _ => None,
        }
    }
    fn first_child(&self, i: usize) -> Option<usize> {
        match i {
            0 => Some(1),
            2 => Some(3),
            3 => Some(4),
            _ => None,
        }
    }
    fn next_sibling(&self, i: usize) -> Option<usize> {
        match i {
            1 => Some(2),
            4 => Some(5),
            _ => None,
        }
    }
    fn adaptive_pair(&self, i: usize) -> Option<(usize, usize)> {
        (i == 3 && self.adaptive).then_some(if self.invalid_pair { (5, 4) } else { (4, 5) })
    }
    fn content(&self, i: usize) -> Size {
        if i == 4 {
            Size::new(4, 1)
        } else if i == 5 {
            Size::new(20, 1)
        } else {
            Size::new(0, 0)
        }
    }
    fn content_at(&self, i: usize, w: u32) -> Option<Size> {
        (i == 5).then(|| Size::new(20u32.min(w), 20u32.div_ceil(w.max(1))))
    }
    fn measured(&self, i: usize) -> Size {
        self.size[i]
    }
    fn set_measured(&mut self, i: usize, s: Size) {
        self.size[i] = s;
    }
    fn rect(&self, i: usize) -> Rect {
        self.rect[i]
    }
    fn set_rect(&mut self, i: usize, r: Rect) {
        self.rect[i] = r;
    }
    fn dirty(&self, i: usize) -> Dirty {
        self.dirty[i]
    }
    fn set_dirty(&mut self, i: usize, d: Dirty) {
        self.dirty[i] = d;
    }
}
#[test]
fn same_window_incremental_pair_matches_generic_walker_and_fresh_trees() {
    for (pad, reverse) in [(0, false), (2, false), (0, cfg!(feature = "box-model"))] {
        let b = Rect::new(0, 0, 70, 30);
        let mut u = Tree::<8>::new();
        let root = u
            .row(None, Style::new().align(CrossAlign::Stretch))
            .unwrap();
        let sibling = u
            .spacer(Some(root), Style::new().width(Length::Fixed(10)))
            .unwrap();
        let panel = u
            .column(
                Some(root),
                Style::new()
                    .width(Length::Fill(1))
                    .align(CrossAlign::Stretch),
            )
            .unwrap();
        let style = Style::new()
            .width(Length::Fill(1))
            .gap(1)
            .padding(pad)
            .align(CrossAlign::Center);
        #[cfg(feature = "box-model")]
        let style = style.reverse(reverse);
        let pair = u.adaptive_labelled_stack(Some(panel), style).unwrap();
        let label = u.label(Some(pair), "Name", TextRole::Caption).unwrap();
        u.set_style(label, Style::new().width(Length::Fixed(8)));
        let editor = u
            .paragraph_static(Some(pair), "abcdefghijklmnopqrst", TextRole::Body)
            .unwrap();
        assert!(u.set_labelled_stack(pair, Axis::Row, label, editor));
        let mut g = Generic::new(10, pad, reverse);
        for n in [10, 55, 53, 54, 10, 65, 10, 70, 10] {
            u.set_style(sibling, Style::new().width(Length::Fixed(n)));
            u.update(&CellMeasure, &Theme::CELLS, b);
            g.set_sibling(n);
            tree::layout(&mut g, 0, b);
            let mut fresh = Generic::new(n, pad, reverse);
            tree::layout(&mut fresh, 0, b);
            let actual = [
                u.rect(pair).unwrap(),
                u.rect(label).unwrap(),
                u.rect(editor).unwrap(),
            ];
            let generic = [g.rect[3], g.rect[4], g.rect[5]];
            let reference = [fresh.rect[3], fresh.rect[4], fresh.rect[5]];
            assert_eq!(generic, reference);
            assert_eq!(actual, generic);
        }
    }
}

#[test]
fn changing_association_with_mark_matches_a_fresh_generic_walk() {
    let bounds = Rect::new(0, 0, 70, 30);
    let mut incremental = Generic::new(55, 0, false);
    tree::layout(&mut incremental, 0, bounds);
    for enabled in [false, true, false, true] {
        incremental.adaptive = enabled;
        tree::mark(&mut incremental, 3);
        tree::layout(&mut incremental, 0, bounds);
        let mut fresh = Generic::new(55, 0, false);
        fresh.adaptive = enabled;
        tree::layout(&mut fresh, 0, bounds);
        assert_eq!(&incremental.rect[3..], &fresh.rect[3..]);
    }
}

#[test]
fn percentage_sizing_agrees_with_generic_walker_after_resizes() {
    let b = Rect::new(0, 0, 70, 30);
    let mut u = Tree::<8>::new();
    let root = u
        .row(None, Style::new().align(CrossAlign::Stretch))
        .unwrap();
    let sib = u
        .spacer(Some(root), Style::new().width(Length::Fixed(10)))
        .unwrap();
    let panel = u
        .column(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let pair = u
        .adaptive_labelled_stack(
            Some(panel),
            Style::new()
                .width(Length::Fill(1))
                .gap(1)
                .align(CrossAlign::Center),
        )
        .unwrap();
    let label = u.label(Some(pair), "Name", TextRole::Caption).unwrap();
    u.set_style(label, Style::new().width(Length::Fixed(8)));
    let editor = u
        .paragraph_static(Some(pair), "abcdefghijklmnopqrst", TextRole::Body)
        .unwrap();
    u.set_style(editor, Style::new().width(Length::Percent(50)));
    assert!(u.set_labelled_stack(pair, Axis::Row, label, editor));
    let mut g = Generic::new(10, 0, false);
    g.s[5].width = Length::Percent(50);
    for n in [10, 55, 53, 54, 10] {
        u.set_style(sib, Style::new().width(Length::Fixed(n)));
        u.update(&CellMeasure, &Theme::CELLS, b);
        g.set_sibling(n);
        tree::layout(&mut g, 0, b);
        let actual = [
            u.rect(pair).unwrap(),
            u.rect(label).unwrap(),
            u.rect(editor).unwrap(),
        ];
        let expected = [g.rect[3], g.rect[4], g.rect[5]];
        eprintln!("{n}: {actual:?} {expected:?}");
        assert_eq!(actual, expected);
    }
}

#[test]
fn malformed_generic_association_falls_back_and_recovers_incrementally() {
    let bounds = Rect::new(0, 0, 70, 30);
    let mut incremental = Generic::new(55, 0, false);
    tree::layout(&mut incremental, 0, bounds);
    for invalid in [true, false, true, false] {
        incremental.invalid_pair = invalid;
        tree::mark(&mut incremental, 3);
        tree::layout(&mut incremental, 0, bounds);
        let mut fresh = Generic::new(55, 0, false);
        fresh.adaptive = !invalid;
        tree::layout(&mut fresh, 0, bounds);
        assert_eq!(&incremental.rect[3..], &fresh.rect[3..]);
    }
}
#[cfg(feature = "box-model")]
#[test]
fn constrained_target_matches_generic_walker_after_resizes() {
    let b = Rect::new(0, 0, 70, 30);
    let mut u = Tree::<8>::new();
    let root = u
        .row(None, Style::new().align(CrossAlign::Stretch))
        .unwrap();
    let sib = u
        .spacer(Some(root), Style::new().width(Length::Fixed(10)))
        .unwrap();
    let panel = u
        .column(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let pair = u
        .adaptive_labelled_stack(
            Some(panel),
            Style::new()
                .width(Length::Fill(1))
                .gap(1)
                .align(CrossAlign::Center),
        )
        .unwrap();
    let label = u.label(Some(pair), "Name", TextRole::Caption).unwrap();
    u.set_style(label, Style::new().width(Length::Fixed(8)));
    let editor = u
        .paragraph_static(Some(pair), "abcdefghijklmnopqrst", TextRole::Body)
        .unwrap();
    u.set_style(editor, Style::new().min_size(12, 0).max_size(15, 100));
    assert!(u.set_labelled_stack(pair, Axis::Row, label, editor));
    let mut g = Generic::new(10, 0, false);
    g.s[5].min = Size::new(12, 0);
    g.s[5].max = Size::new(15, 100);
    for n in [10, 49, 50, 65, 10] {
        u.set_style(sib, Style::new().width(Length::Fixed(n)));
        u.update(&CellMeasure, &Theme::CELLS, b);
        g.set_sibling(n);
        tree::layout(&mut g, 0, b);
        let actual = [
            u.rect(pair).unwrap(),
            u.rect(label).unwrap(),
            u.rect(editor).unwrap(),
        ];
        let expected = [g.rect[3], g.rect[4], g.rect[5]];
        assert_eq!(actual, expected, "sibling width {n}");
    }
}

#[cfg(feature = "box-model")]
#[test]
fn padding_wins_over_too_small_max_in_both_walkers() {
    let b = Rect::new(0, 0, 70, 30);
    let mut u = Tree::<8>::new();
    let root = u
        .row(None, Style::new().align(CrossAlign::Stretch))
        .unwrap();
    let sib = u
        .spacer(Some(root), Style::new().width(Length::Fixed(10)))
        .unwrap();
    let panel = u
        .column(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let pair = u
        .adaptive_labelled_stack(
            Some(panel),
            Style::new()
                .width(Length::Fill(1))
                .gap(1)
                .align(CrossAlign::Center),
        )
        .unwrap();
    let label = u.label(Some(pair), "Name", TextRole::Caption).unwrap();
    u.set_style(label, Style::new().width(Length::Fixed(8)));
    let editor = u
        .paragraph_static(Some(pair), "abcdefghijklmnopqrst", TextRole::Body)
        .unwrap();
    u.set_style(editor, Style::new().padding(6).max_size(5, 100));
    assert!(u.set_labelled_stack(pair, Axis::Row, label, editor));
    let mut g = Generic::new(10, 0, false);
    g.s[5].padding = [6; 4];
    g.s[5].max = Size::new(5, 100);
    for n in [10, 49, 50, 65, 10] {
        u.set_style(sib, Style::new().width(Length::Fixed(n)));
        u.update(&CellMeasure, &Theme::CELLS, b);
        g.set_sibling(n);
        tree::layout(&mut g, 0, b);
        let actual = [
            u.rect(pair).unwrap(),
            u.rect(label).unwrap(),
            u.rect(editor).unwrap(),
        ];
        let expected = [g.rect[3], g.rect[4], g.rect[5]];
        assert_eq!(actual, expected, "sibling width {n}");
    }
}

#[cfg(feature = "box-model")]
#[test]
fn label_padding_wins_over_too_small_max_in_both_walkers() {
    let b = Rect::new(0, 0, 70, 30);
    let mut u = Tree::<8>::new();
    let root = u
        .row(None, Style::new().align(CrossAlign::Stretch))
        .unwrap();
    let sib = u
        .spacer(Some(root), Style::new().width(Length::Fixed(10)))
        .unwrap();
    let panel = u
        .column(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let pair = u
        .adaptive_labelled_stack(
            Some(panel),
            Style::new()
                .width(Length::Fill(1))
                .gap(1)
                .align(CrossAlign::Center),
        )
        .unwrap();
    let label = u.label(Some(pair), "Name", TextRole::Caption).unwrap();
    u.set_style(
        label,
        Style::new()
            .width(Length::Fixed(8))
            .padding(6)
            .max_size(5, 100),
    );
    let editor = u
        .paragraph_static(Some(pair), "abcdefghijklmnopqrst", TextRole::Body)
        .unwrap();
    u.set_style(editor, Style::new());
    assert!(u.set_labelled_stack(pair, Axis::Row, label, editor));
    let mut g = Generic::new(10, 0, false);
    g.s[4].padding = [6; 4];
    g.s[4].max = Size::new(5, 100);
    for n in [10, 49, 50, 65, 10] {
        u.set_style(sib, Style::new().width(Length::Fixed(n)));
        u.update(&CellMeasure, &Theme::CELLS, b);
        g.set_sibling(n);
        tree::layout(&mut g, 0, b);
        let actual = [
            u.rect(pair).unwrap(),
            u.rect(label).unwrap(),
            u.rect(editor).unwrap(),
        ];
        let expected = [g.rect[3], g.rect[4], g.rect[5]];
        assert_eq!(actual, expected, "sibling width {n}");
    }
}
