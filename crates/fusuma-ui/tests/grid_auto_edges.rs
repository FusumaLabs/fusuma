//! Sized grid-item physical auto-margin regressions; no browser capture is implied.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]

use fusuma_render::Rect;
use fusuma_ui::{Length, SelfAlign, Style, Theme, Tree};
use sumie::{Embedded, Frame};
use tsubo::Size;
use tsubo::tree::{Nodes, Style as Plain, layout};

struct Flat {
    styles: [Plain; 2],
    measured: [Size; 2],
    rects: [tsubo::Rect; 2],
}

impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        (id == 1).then_some(0)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id == 0).then_some(1)
    }
    fn next_sibling(&self, _: usize) -> Option<usize> {
        None
    }
    fn content(&self, _: usize) -> Size {
        Size::default()
    }
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.measured[id] = size;
    }
    fn rect(&self, id: usize) -> tsubo::Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, rect: tsubo::Rect) {
        self.rects[id] = rect;
    }
}

fn standalone(width: Length, auto: (bool, bool), justify: SelfAlign) -> tsubo::Rect {
    let mut t = Flat {
        styles: [
            Plain {
                wrap: true,
                cols: 1,
                width: Length::Fixed(100),
                height: Length::Fixed(30),
                ..Plain::DEFAULT
            },
            Plain {
                width,
                height: Length::Fixed(10),
                auto_margin: [auto.0, false, auto.1, false],
                justify_self: justify,
                ..Plain::DEFAULT
            },
        ],
        measured: [Size::default(); 2],
        rects: [tsubo::Rect::default(); 2],
    };
    layout(&mut t, 0, tsubo::Rect::new(0, 0, 100, 30));
    t.rects[1]
}

#[test]
fn regression_grid_auto_edge_calculation_respects_fixed_margins_and_overflow() {
    use tsubo::tree::grid_cell_with_auto;
    assert_eq!(
        grid_cell_with_auto(SelfAlign::Start, true, 20, 100, 10, (true, false)),
        (20, 70)
    );
    assert_eq!(
        grid_cell_with_auto(SelfAlign::End, true, 20, 100, 10, (false, true)),
        (20, 0)
    );
    assert_eq!(
        grid_cell_with_auto(SelfAlign::End, true, 20, 100, 10, (true, true)),
        (20, 35)
    );
    assert_eq!(
        grid_cell_with_auto(SelfAlign::Stretch, false, 20, 100, 10, (true, false)),
        (20, 70)
    );
    assert_eq!(
        grid_cell_with_auto(SelfAlign::Start, true, 120, 100, 10, (true, false)),
        (90, 0)
    );
    assert_eq!(
        grid_cell_with_auto(SelfAlign::End, true, 20, 100, 10, (false, false)),
        (20, 70)
    );
}

#[test]
fn regression_sized_grid_item_auto_margins_are_physical_in_both_walks() {
    // Auto margins consume free space before justify-self. Both auto sides share it.
    // All values are independently calculated; none are browser measurements.
    for (width, auto, justify, expected_x, expected_width) in [
        (Length::Fixed(20), (true, false), SelfAlign::Start, 80, 20),
        (Length::Fixed(20), (false, true), SelfAlign::End, 0, 20),
        (Length::Fixed(20), (true, true), SelfAlign::End, 40, 20),
        (
            Length::PercentBasisPoints(2500),
            (true, false),
            SelfAlign::Start,
            75,
            25,
        ),
        (Length::Fixed(120), (true, false), SelfAlign::Start, 0, 120),
        (Length::Percent(150), (false, true), SelfAlign::End, 0, 150),
    ] {
        let plain = standalone(width, auto, justify);
        assert_eq!(
            (plain.x, plain.w),
            (expected_x, expected_width),
            "standalone width={width:?}, auto={auto:?}, justify={justify:?}"
        );
        for rtl in [false, true] {
            let mut t = Tree::<8>::new();
            t.set_rtl(rtl);
            let grid = t
                .grid(
                    None,
                    1,
                    Style::new()
                        .width(Length::Fixed(100))
                        .height(Length::Fixed(30)),
                )
                .unwrap();
            let child = t
                .spacer(
                    Some(grid),
                    Style::new()
                        .width(width)
                        .height(Length::Fixed(10))
                        .justify_self(justify)
                        .margin_auto(auto.0, false, auto.1, false),
                )
                .unwrap();
            let mut pixel = [0u16; 1];
            let screen = Embedded::new(Frame::new(1, 1, &mut pixel).unwrap());
            t.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 30));
            let rect = t.rect(child).unwrap();
            assert_eq!(
                (rect.x, rect.w),
                (
                    if rtl && expected_width > 100 {
                        100 - expected_width as i32
                    } else {
                        expected_x
                    },
                    expected_width
                ),
                "toolkit rtl={rtl}, width={width:?}, auto={auto:?}, justify={justify:?}"
            );
        }
    }
}

#[test]
fn regression_explicit_grid_width_overflow_preserves_width_and_zeroes_auto_margins() {
    use tsubo::tree::grid_explicit_cell_with_auto;
    for alignment in [
        SelfAlign::Auto,
        SelfAlign::Start,
        SelfAlign::Center,
        SelfAlign::End,
        SelfAlign::Stretch,
    ] {
        let signed_offset = match alignment {
            SelfAlign::Center => -15,
            SelfAlign::End => -30,
            _ => 0,
        };
        assert_eq!(
            grid_explicit_cell_with_auto(alignment, 120, 100, 10, (false, false)),
            (120, signed_offset)
        );
        for auto in [(true, false), (false, true), (true, true)] {
            assert_eq!(
                grid_explicit_cell_with_auto(alignment, 120, 100, 10, auto),
                (120, 0)
            );
        }
    }
    assert_eq!(
        grid_explicit_cell_with_auto(SelfAlign::Center, 20, 100, 10, (false, false)),
        (20, 35)
    );
    assert_eq!(
        grid_explicit_cell_with_auto(SelfAlign::End, 20, 100, 10, (false, false)),
        (20, 70)
    );
    assert_eq!(
        grid_explicit_cell_with_auto(SelfAlign::End, 20, 100, 10, (true, false)),
        (20, 70)
    );
    assert_eq!(
        grid_explicit_cell_with_auto(SelfAlign::End, 20, 100, 10, (false, true)),
        (20, 0)
    );
}

/// Odd spare pixels use the inline-start half; mirroring can move the pixel.
#[test]
fn regression_grid_auto_both_edges_round_in_inline_direction() {
    let plain = standalone(Length::Fixed(25), (true, true), SelfAlign::Start);
    assert_eq!((plain.x, plain.w), (37, 25));
    for (rtl, x) in [(false, 37), (true, 38)] {
        let mut t = Tree::<8>::new();
        t.set_rtl(rtl);
        let grid = t
            .grid(
                None,
                1,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(30)),
            )
            .unwrap();
        let child = t
            .spacer(
                Some(grid),
                Style::new()
                    .width(Length::Fixed(25))
                    .height(Length::Fixed(10))
                    .margin_auto(true, false, true, false),
            )
            .unwrap();
        let mut pixel = [0u16; 1];
        let screen = Embedded::new(Frame::new(1, 1, &mut pixel).unwrap());
        t.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 30));
        let rect = t.rect(child).unwrap();
        assert_eq!((rect.x, rect.w), (x, 25), "rtl={rtl}");
    }
}

/// Auto margins prevent a content-sized child from stretching to its grid cell.
#[test]
fn regression_intrinsic_grid_item_auto_margin_prevents_stretch_in_both_walks() {
    let mut plain = Flat {
        styles: [
            Plain {
                wrap: true,
                cols: 1,
                width: Length::Fixed(100),
                height: Length::Fixed(30),
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Content,
                height: Length::Fixed(10),
                padding: [10, 0, 10, 0],
                auto_margin: [true, false, false, false],
                ..Plain::DEFAULT
            },
        ],
        measured: [Size::default(); 2],
        rects: [tsubo::Rect::default(); 2],
    };
    layout(&mut plain, 0, tsubo::Rect::new(0, 0, 100, 30));
    assert_eq!((plain.rects[1].x, plain.rects[1].w), (80, 20));
    for rtl in [false, true] {
        let mut t = Tree::<8>::new();
        t.set_rtl(rtl);
        let grid = t
            .grid(
                None,
                1,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(30)),
            )
            .unwrap();
        let child = t
            .spacer(
                Some(grid),
                Style::new()
                    .height(Length::Fixed(10))
                    .padding_sides(10, 0, 10, 0)
                    .margin_auto(true, false, false, false),
            )
            .unwrap();
        let mut pixel = [0u16; 1];
        let screen = Embedded::new(Frame::new(1, 1, &mut pixel).unwrap());
        t.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 30));
        let rect = t.rect(child).unwrap();
        assert_eq!((rect.x, rect.w), (80, 20), "rtl={rtl}");
    }
}

/// Style and reading-direction changes must replace the previously placed inline offset.
#[test]
fn regression_grid_auto_edges_update_incrementally() {
    let mut t = Tree::<8>::new();
    let grid = t
        .grid(
            None,
            1,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(30)),
        )
        .unwrap();
    let child = t
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(10)),
        )
        .unwrap();
    let mut pixel = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixel).unwrap());
    for (rtl, auto, x) in [
        (false, (false, false), 0),
        (false, (true, false), 80),
        (false, (false, true), 0),
        (true, (false, true), 0),
        (true, (true, true), 40),
        (false, (true, true), 40),
    ] {
        t.set_rtl(rtl);
        t.set_style(
            child,
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(10))
                .margin_auto(auto.0, false, auto.1, false),
        );
        t.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 30));
        assert_eq!(
            (t.rect(child).unwrap().x, t.rect(child).unwrap().w),
            (x, 20),
            "rtl={rtl} auto={auto:?}"
        );
    }
}

#[test]
fn regression_sized_grid_item_without_auto_margin_keeps_justify_self() {
    let plain = standalone(Length::Fixed(20), (false, false), SelfAlign::End);
    assert_eq!((plain.x, plain.w), (80, 20));
    for (rtl, expected_x) in [(false, 80), (true, 0)] {
        let mut t = Tree::<8>::new();
        t.set_rtl(rtl);
        let grid = t
            .grid(
                None,
                1,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(30)),
            )
            .unwrap();
        let child = t
            .spacer(
                Some(grid),
                Style::new()
                    .width(Length::Fixed(20))
                    .height(Length::Fixed(10))
                    .justify_self(SelfAlign::End),
            )
            .unwrap();
        let mut pixel = [0u16; 1];
        let screen = Embedded::new(Frame::new(1, 1, &mut pixel).unwrap());
        t.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 30));
        let rect = t.rect(child).unwrap();
        assert_eq!((rect.x, rect.w), (expected_x, 20));
    }
}
