//! Tracked multi-row grid items' physical block auto margins.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]

use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Justify, Length, SelfAlign, Style, Theme, Track, Tree};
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
    content_align: Justify,
    grid_height: u32,
    expected: (i32, u32),
}
struct Flat {
    styles: [Plain; 4],
    measured: [Size; 4],
    rects: [tsubo::Rect; 4],
}
impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        (id > 0).then_some(0)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id == 0).then_some(1)
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id > 0 && id < 3).then_some(id + 1)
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
    let filler = Plain {
        width: Length::Fixed(10),
        height: Length::Fixed(5),
        ..Plain::DEFAULT
    };
    let mut t = Flat {
        styles: [
            Plain {
                wrap: true,
                cols: 2,
                rows: Track::fixed(40),
                width: Length::Fixed(100),
                height: Length::Fixed(c.grid_height),
                row_gap: Some(10),
                align: CrossAlign::Stretch,
                align_content: c.content_align,
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(20),
                height: c.height,
                align_self: c.align,
                row_span: 2,
                padding: [0, u32::from(c.padding), 0, u32::from(c.padding)],
                margin: [0, u32::from(c.margin.0), 0, u32::from(c.margin.1)],
                auto_margin: [false, c.auto.0, false, c.auto.1],
                ..Plain::DEFAULT
            },
            filler,
            filler,
        ],
        measured: [Size::default(); 4],
        rects: [tsubo::Rect::default(); 4],
    };
    layout(&mut t, 0, tsubo::Rect::new(0, 0, 100, c.grid_height));
    let rows = match c.content_align {
        Justify::Center => (10, 60),
        Justify::End => (20, 70),
        Justify::SpaceBetween => (0, 70),
        Justify::SpaceAround => (5, 65),
        Justify::SpaceEvenly => (10, 70),
        _ => (0, 50),
    };
    assert_eq!(
        (t.rects[2].y, t.rects[3].y),
        rows,
        "standalone siblings {c:?}"
    );
    (t.rects[1].y, t.rects[1].h)
}
fn toolkit(c: Case, rtl: bool) -> (i32, u32) {
    let mut tree = Tree::<8>::new();
    tree.set_rtl(rtl);
    let grid = tree
        .grid(
            None,
            2,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(c.grid_height))
                .rows(Track::fixed(40))
                .row_gap(10)
                .align(CrossAlign::Stretch)
                .align_content(c.content_align),
        )
        .unwrap();
    let child = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(20))
                .height(c.height)
                .row_span(2)
                .padding_sides(0, c.padding, 0, c.padding)
                .margin_sides(0, c.margin.0, 0, c.margin.1)
                .margin_auto(false, c.auto.0, false, c.auto.1)
                .align_self(c.align),
        )
        .unwrap();
    let filler = Style::new()
        .width(Length::Fixed(10))
        .height(Length::Fixed(5));
    let a = tree.spacer(Some(grid), filler).unwrap();
    let b = tree.spacer(Some(grid), filler).unwrap();
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, c.grid_height));
    let rows = match c.content_align {
        Justify::Center => (10, 60),
        Justify::End => (20, 70),
        Justify::SpaceBetween => (0, 70),
        Justify::SpaceAround => (5, 65),
        Justify::SpaceEvenly => (10, 70),
        _ => (0, 50),
    };
    assert_eq!(
        (tree.rect(a).unwrap().y, tree.rect(b).unwrap().y),
        rows,
        "toolkit siblings {c:?}"
    );
    let r = tree.rect(child).unwrap();
    (r.y, r.h)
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
            grid_row: css::span(2),
            ..Default::default()
        })
        .unwrap();
    let filler = css::Style {
        size: css::Size {
            width: css::Dimension::from_length(10.0),
            height: css::Dimension::from_length(5.0),
        },
        ..Default::default()
    };
    let a = tree.new_leaf(filler.clone()).unwrap();
    let b = tree.new_leaf(filler).unwrap();
    let root = tree
        .new_with_children(
            css::Style {
                display: css::Display::Grid,
                size: css::Size {
                    width: css::Dimension::from_length(100.0),
                    height: css::Dimension::from_length(c.grid_height as f32),
                },
                grid_template_columns: vec![css::length(50.0), css::length(50.0)],
                grid_template_rows: vec![css::length(40.0), css::length(40.0)],
                gap: css::Size {
                    width: css::length(0.0),
                    height: css::length(10.0),
                },
                align_content: match c.content_align {
                    Justify::Center => css::AlignContent::CENTER,
                    Justify::End => css::AlignContent::END,
                    Justify::SpaceBetween => css::AlignContent::SPACE_BETWEEN,
                    Justify::SpaceAround => css::AlignContent::SPACE_AROUND,
                    Justify::SpaceEvenly => css::AlignContent::SPACE_EVENLY,
                    _ => css::AlignContent::NORMAL,
                },
                ..Default::default()
            },
            &[child, a, b],
        )
        .unwrap();
    tree.compute_layout(root, css::Size::MAX_CONTENT).unwrap();
    let r = tree.layout(child).unwrap();
    (r.location.y as i32, r.size.height as u32)
}
#[test]
fn spanning_grid_block_auto_margins_match_hand_values_and_taffy() {
    use SelfAlign::{End, Start, Stretch};
    let cases = [
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::Start,
            grid_height: 90,
            expected: (80, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: End,
            auto: (false, true),
            margin: (0, 0),
            content_align: Justify::Start,
            grid_height: 90,
            expected: (0, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: End,
            auto: (true, true),
            margin: (0, 0),
            content_align: Justify::Start,
            grid_height: 90,
            expected: (40, 10),
        },
        Case {
            height: Length::Content,
            padding: 5,
            align: Stretch,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::Start,
            grid_height: 90,
            expected: (80, 10),
        },
        Case {
            height: Length::Fixed(100),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::Start,
            grid_height: 90,
            expected: (0, 100),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 7),
            content_align: Justify::Start,
            grid_height: 90,
            expected: (73, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::Center,
            grid_height: 110,
            expected: (90, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::End,
            grid_height: 110,
            expected: (100, 10),
        },
        Case {
            height: Length::Content,
            padding: 5,
            align: Stretch,
            auto: (false, false),
            margin: (0, 0),
            content_align: Justify::Start,
            grid_height: 90,
            expected: (0, 90),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::SpaceBetween,
            grid_height: 110,
            expected: (100, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: End,
            auto: (true, true),
            margin: (0, 0),
            content_align: Justify::SpaceBetween,
            grid_height: 110,
            expected: (50, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: End,
            auto: (false, true),
            margin: (0, 0),
            content_align: Justify::SpaceBetween,
            grid_height: 110,
            expected: (0, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 7),
            content_align: Justify::SpaceBetween,
            grid_height: 110,
            expected: (93, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::SpaceAround,
            grid_height: 110,
            expected: (95, 10),
        },
        Case {
            height: Length::Fixed(10),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::SpaceEvenly,
            grid_height: 120,
            expected: (100, 10),
        },
        Case {
            height: Length::Content,
            padding: 5,
            align: Stretch,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::SpaceBetween,
            grid_height: 110,
            expected: (100, 10),
        },
        Case {
            height: Length::Fixed(120),
            padding: 0,
            align: Start,
            auto: (true, false),
            margin: (0, 0),
            content_align: Justify::SpaceBetween,
            grid_height: 110,
            expected: (0, 120),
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
fn spanning_grid_block_auto_margin_restyle_updates_in_place() {
    let mut tree = Tree::<8>::new();
    let grid = tree
        .grid(
            None,
            2,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(90))
                .rows(Track::fixed(40))
                .row_gap(10),
        )
        .unwrap();
    let child = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(10))
                .row_span(2),
        )
        .unwrap();
    let filler = Style::new()
        .width(Length::Fixed(10))
        .height(Length::Fixed(5));
    let a = tree.spacer(Some(grid), filler).unwrap();
    let b = tree.spacer(Some(grid), filler).unwrap();
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    for (rtl, auto, expected) in [
        (false, (true, false), 80),
        (false, (false, true), 0),
        (true, (true, true), 40),
        (true, (true, false), 80),
        (false, (true, false), 80),
    ] {
        tree.set_rtl(rtl);
        tree.set_style(
            child,
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(10))
                .row_span(2)
                .align_self(SelfAlign::End)
                .margin_auto(false, auto.0, false, auto.1),
        );
        tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 90));
        assert_eq!(
            (tree.rect(child).unwrap().y, tree.rect(child).unwrap().h),
            (expected, 10),
            "rtl={rtl}, auto={auto:?}"
        );
        assert_eq!((tree.rect(a).unwrap().y, tree.rect(b).unwrap().y), (0, 50));
    }
}

#[test]
fn distributed_auto_spans_ending_on_different_empty_rows_keep_their_own_shift() {
    struct Two {
        styles: [Plain; 3],
        sizes: [Size; 3],
        rects: [tsubo::Rect; 3],
    }
    impl Nodes for Two {
        type Id = usize;
        fn style(&self, id: usize) -> Plain {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            (id > 0).then_some(0)
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            (id == 0).then_some(1)
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id == 1).then_some(2)
        }
        fn measured(&self, id: usize) -> Size {
            self.sizes[id]
        }
        fn set_measured(&mut self, id: usize, s: Size) {
            self.sizes[id] = s;
        }
        fn rect(&self, id: usize) -> tsubo::Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, r: tsubo::Rect) {
            self.rects[id] = r;
        }
    }
    let root = Plain {
        wrap: true,
        cols: 2,
        rows: Track::fixed(40),
        row_gap: Some(10),
        width: Length::Fixed(100),
        height: Length::Fixed(250),
        align_content: Justify::SpaceBetween,
        ..Plain::DEFAULT
    };
    let item = |rows| Plain {
        width: Length::Fixed(20),
        height: Length::Fixed(10),
        row_span: rows,
        auto_margin: [false, true, false, false],
        ..Plain::DEFAULT
    };
    let mut flat = Two {
        styles: [root, item(2), item(4)],
        sizes: [Size::default(); 3],
        rects: [tsubo::Rect::default(); 3],
    };
    layout(&mut flat, 0, tsubo::Rect::new(0, 0, 100, 250));
    let expected = [100, 240];
    assert_eq!([flat.rects[1].y, flat.rects[2].y], expected, "standalone");
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    for rtl in [false, true] {
        let mut tree = Tree::<8>::new();
        tree.set_rtl(rtl);
        let grid = tree
            .grid(
                None,
                2,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(250))
                    .rows(Track::fixed(40))
                    .row_gap(10)
                    .align_content(Justify::SpaceBetween),
            )
            .unwrap();
        let child = |rows| {
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(10))
                .row_span(rows)
                .margin_auto(false, true, false, false)
        };
        let a = tree.spacer(Some(grid), child(2)).unwrap();
        let b = tree.spacer(Some(grid), child(4)).unwrap();
        tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 250));
        assert_eq!(
            [tree.rect(a).unwrap().y, tree.rect(b).unwrap().y],
            expected,
            "toolkit rtl={rtl}"
        );
    }
    let mut tree: css::TaffyTree<()> = css::TaffyTree::new();
    let item = |rows| css::Style {
        size: css::Size {
            width: css::Dimension::from_length(20.0),
            height: css::Dimension::from_length(10.0),
        },
        margin: css::Rect {
            left: css::length(0.0),
            top: css::LengthPercentageAuto::AUTO,
            right: css::length(0.0),
            bottom: css::length(0.0),
        },
        grid_row: css::span(rows),
        ..Default::default()
    };
    let a = tree.new_leaf(item(2)).unwrap();
    let b = tree.new_leaf(item(4)).unwrap();
    let root = tree
        .new_with_children(
            css::Style {
                display: css::Display::Grid,
                size: css::Size {
                    width: css::Dimension::from_length(100.0),
                    height: css::Dimension::from_length(250.0),
                },
                grid_template_columns: vec![css::length(50.0), css::length(50.0)],
                grid_template_rows: vec![css::length(40.0); 4],
                gap: css::Size {
                    width: css::length(0.0),
                    height: css::length(10.0),
                },
                align_content: css::AlignContent::SPACE_BETWEEN,
                ..Default::default()
            },
            &[a, b],
        )
        .unwrap();
    tree.compute_layout(root, css::Size::MAX_CONTENT).unwrap();
    assert_eq!(
        [
            tree.layout(a).unwrap().location.y as i32,
            tree.layout(b).unwrap().location.y as i32
        ],
        expected,
        "Taffy"
    );
}

#[test]
fn distributed_spanning_auto_margins_restyle_and_parent_alignment_update() {
    let mut tree = Tree::<8>::new();
    let root_style = |align, height| {
        Style::new()
            .width(Length::Fixed(100))
            .height(Length::Fixed(height))
            .rows(Track::fixed(40))
            .row_gap(10)
            .align_content(align)
    };
    let grid = tree
        .grid(None, 2, root_style(Justify::SpaceBetween, 110))
        .unwrap();
    let child_style = |auto: (bool, bool)| {
        Style::new()
            .width(Length::Fixed(20))
            .height(Length::Fixed(10))
            .row_span(2)
            .align_self(SelfAlign::End)
            .margin_auto(false, auto.0, false, auto.1)
    };
    let child = tree.spacer(Some(grid), child_style((true, false))).unwrap();
    let filler = Style::new()
        .width(Length::Fixed(10))
        .height(Length::Fixed(5));
    tree.spacer(Some(grid), filler).unwrap();
    tree.spacer(Some(grid), filler).unwrap();
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    for (rtl, align, height, auto, want) in [
        (false, Justify::SpaceBetween, 110, (true, false), 100),
        (false, Justify::SpaceBetween, 110, (true, true), 50),
        (true, Justify::SpaceAround, 110, (true, false), 95),
        (true, Justify::Center, 110, (true, false), 90),
        (false, Justify::SpaceEvenly, 120, (true, false), 100),
        (false, Justify::SpaceBetween, 110, (false, true), 0),
    ] {
        tree.set_rtl(rtl);
        tree.set_style(grid, root_style(align, height));
        tree.set_style(child, child_style(auto));
        tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, height));
        assert_eq!(
            (tree.rect(child).unwrap().y, tree.rect(child).unwrap().h),
            (want, 10),
            "rtl={rtl}, align={align:?}, auto={auto:?}"
        );
    }
}
