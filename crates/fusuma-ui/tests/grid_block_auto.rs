//! Single-row grid block-axis auto margins, checked against hand geometry and Taffy.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]

use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Length, SelfAlign, Style, Theme, Track, Tree};
use sumie::{Embedded, Frame};
use taffy::prelude as css;
#[allow(unused_imports)]
use taffy::prelude::{FromLength as _, TaffyAuto as _, TaffyMaxContent as _};
use tsubo::Size;
use tsubo::tree::{Nodes, Style as Plain, layout};

#[derive(Clone, Copy, Debug)]
struct Case {
    height: Length,
    padding: u8,
    align: SelfAlign,
    auto: (bool, bool),
    margin: (u8, u8),
    expected: (i32, u32),
}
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
fn standalone(c: Case) -> (i32, u32) {
    let mut t = Flat {
        styles: [
            Plain {
                wrap: true,
                cols: 1,
                rows: Track::fixed(40),
                width: Length::Fixed(100),
                height: Length::Fixed(40),
                align: CrossAlign::Stretch,
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(20),
                height: c.height,
                align_self: c.align,
                padding: [0, u32::from(c.padding), 0, u32::from(c.padding)],
                margin: [0, u32::from(c.margin.0), 0, u32::from(c.margin.1)],
                auto_margin: [false, c.auto.0, false, c.auto.1],
                ..Plain::DEFAULT
            },
        ],
        measured: [Size::default(); 2],
        rects: [tsubo::Rect::default(); 2],
    };
    layout(&mut t, 0, tsubo::Rect::new(0, 0, 100, 40));
    (t.rects[1].y, t.rects[1].h)
}
fn toolkit(c: Case, rtl: bool) -> (i32, u32) {
    let mut tree = Tree::<8>::new();
    tree.set_rtl(rtl);
    let grid = tree
        .grid(
            None,
            1,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(40))
                .rows(Track::fixed(40))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let child = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(20))
                .height(c.height)
                .padding_sides(0, c.padding, 0, c.padding)
                .margin_sides(0, c.margin.0, 0, c.margin.1)
                .margin_auto(false, c.auto.0, false, c.auto.1)
                .align_self(c.align),
        )
        .unwrap();
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 40));
    let rect = tree.rect(child).unwrap();
    (rect.y, rect.h)
}
fn taffy(c: Case) -> (i32, u32) {
    let mut tree: css::TaffyTree<()> = css::TaffyTree::new();
    let length = |n: u8| css::LengthPercentageAuto::from_length(f32::from(n));
    let side = |auto, n| {
        if auto {
            css::LengthPercentageAuto::AUTO
        } else {
            length(n)
        }
    };
    let align = match c.align {
        SelfAlign::Start => css::AlignSelf::START,
        SelfAlign::End => css::AlignSelf::END,
        SelfAlign::Center => css::AlignSelf::CENTER,
        SelfAlign::Stretch => css::AlignSelf::STRETCH,
        _ => unreachable!(),
    };
    let child = tree
        .new_leaf(css::Style {
            size: css::Size {
                width: css::Dimension::from_length(20.0),
                height: match c.height {
                    Length::Fixed(h) => css::Dimension::from_length(h as f32),
                    _ => css::Dimension::AUTO,
                },
            },
            padding: css::Rect {
                left: css::length(0.0),
                top: css::length(f32::from(c.padding)),
                right: css::length(0.0),
                bottom: css::length(f32::from(c.padding)),
            },
            margin: css::Rect {
                left: length(0),
                top: side(c.auto.0, c.margin.0),
                right: length(0),
                bottom: side(c.auto.1, c.margin.1),
            },
            align_self: Some(align),
            ..Default::default()
        })
        .unwrap();
    let root = tree
        .new_with_children(
            css::Style {
                display: css::Display::Grid,
                size: css::Size {
                    width: css::Dimension::from_length(100.0),
                    height: css::Dimension::from_length(40.0),
                },
                grid_template_columns: vec![css::length(100.0)],
                grid_template_rows: vec![css::length(40.0)],
                ..Default::default()
            },
            &[child],
        )
        .unwrap();
    tree.compute_layout(root, css::Size::MAX_CONTENT).unwrap();
    let rect = tree.layout(child).unwrap();
    (rect.location.y as i32, rect.size.height as u32)
}
#[test]
fn grid_block_auto_calculation_preserves_overflow_and_integer_rounding() {
    use tsubo::wrap::grid_block_with_auto;
    assert_eq!(
        grid_block_with_auto(CrossAlign::End, Some(11), 11, 40, 0, (true, true)),
        (11, 14)
    );
    assert_eq!(
        grid_block_with_auto(CrossAlign::End, Some(50), 50, 40, 0, (true, false)),
        (50, 0)
    );
    assert_eq!(
        grid_block_with_auto(CrossAlign::Stretch, None, 10, 40, 7, (true, false)),
        (10, 23)
    );
    assert_eq!(
        grid_block_with_auto(CrossAlign::Stretch, None, 10, 40, 0, (false, false)),
        (40, 0)
    );
}

#[test]
fn single_row_grid_block_auto_margins_match_hand_values_and_taffy() {
    use SelfAlign::{Center, End, Start, Stretch};
    let cases = [
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            expected: (30, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: End,
            auto: (false, true),
            margin: (0, 0),
            expected: (0, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: End,
            auto: (true, true),
            margin: (0, 0),
            expected: (15, 10),
        },
        Case {
            height: Length::Content,
            padding: 5,
            align: Stretch,
            auto: (true, false),
            margin: (0, 0),
            expected: (30, 10),
        },
        Case {
            height: Length::Fixed(50),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            expected: (0, 50),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 7),
            expected: (23, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: End,
            auto: (false, false),
            margin: (0, 0),
            expected: (30, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Center,
            auto: (false, false),
            margin: (0, 0),
            expected: (15, 10),
        },
        Case {
            height: Length::Content,
            padding: 5,
            align: Stretch,
            auto: (false, false),
            margin: (0, 0),
            expected: (0, 40),
        },
    ];
    for c in cases {
        assert_eq!(taffy(c), c.expected, "Taffy {c:?}");
        assert_eq!(standalone(c), c.expected, "standalone {c:?}");
        for rtl in [false, true] {
            assert_eq!(toolkit(c, rtl), c.expected, "toolkit rtl={rtl} {c:?}");
        }
    }
}

#[test]
fn single_row_grid_block_auto_margin_restyle_updates_in_place() {
    let mut tree = Tree::<8>::new();
    let grid = tree
        .grid(
            None,
            1,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(40))
                .rows(Track::fixed(40)),
        )
        .unwrap();
    let child = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(10)),
        )
        .unwrap();
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    for (rtl, auto, expected) in [
        (false, (true, false), 30),
        (false, (false, true), 0),
        (true, (true, true), 15),
        (true, (true, false), 30),
        (false, (true, false), 30),
    ] {
        tree.set_rtl(rtl);
        tree.set_style(
            child,
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(10))
                .align_self(SelfAlign::End)
                .margin_auto(false, auto.0, false, auto.1),
        );
        tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 40));
        assert_eq!(
            (tree.rect(child).unwrap().y, tree.rect(child).unwrap().h),
            (expected, 10),
            "rtl={rtl}, auto={auto:?}"
        );
    }
}
