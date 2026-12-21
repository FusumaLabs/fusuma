//! Intrinsic equal-track grid regressions; no browser capture or allocator is required by the walks.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]

use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Length, Style, Theme, Tree};
use sumie::{Embedded, Frame};
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Axis, Size};

struct Flat {
    styles: [Plain; 3],
    measured: [Size; 3],
    rects: [tsubo::Rect; 3],
}

impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        match id {
            1 => Some(0),
            2 => Some(1),
            _ => None,
        }
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        match id {
            0 => Some(1),
            1 => Some(2),
            _ => None,
        }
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

fn standalone(columns: u8, span: u8, gap: u32, width: u32) -> [tsubo::Rect; 3] {
    let mut tree = Flat {
        styles: [
            Plain {
                axis: Axis::Column,
                width: Length::Fixed(100),
                height: Length::Fixed(50),
                align: CrossAlign::Start,
                ..Plain::DEFAULT
            },
            Plain {
                wrap: true,
                cols: columns,
                gap,
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(width),
                height: Length::Fixed(10),
                span,
                ..Plain::DEFAULT
            },
        ],
        measured: [Size::default(); 3],
        rects: [tsubo::Rect::default(); 3],
    };
    layout(&mut tree, 0, tsubo::Rect::new(0, 0, 100, 50));
    tree.rects
}

#[test]
fn regression_natural_equal_grid_spans_fit_in_both_walks() {
    // Only the child is in the grid. A 5px child over two equal tracks requires
    // two 3px tracks, not two 2px tracks. The 3-column case keeps equal empty tracks.
    for (columns, span, gap, width, grid_width) in [
        (2, 2, 0, 5, 6),
        (3, 3, 0, 1, 3),
        (3, 2, 1, 6, 11),
        (2, 2, 0, 4, 4),
        (2, 2, 2, 1, 2),
    ] {
        let mut tree = Tree::<8>::new();
        let root = tree
            .column(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(50))
                    .align(CrossAlign::Start),
            )
            .unwrap();
        let grid = tree
            .grid(Some(root), columns, Style::new().gap(gap))
            .unwrap();
        let child = tree
            .spacer(
                Some(grid),
                Style::new()
                    .width(Length::Fixed(width))
                    .height(Length::Fixed(10))
                    .span(span),
            )
            .unwrap();
        let mut pixel = [0u16; 1];
        let screen = Embedded::new(Frame::new(1, 1, &mut pixel).unwrap());
        tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 50));
        let grid_rect = tree.rect(grid).unwrap();
        let child_rect = tree.rect(child).unwrap();
        let other = standalone(columns, span, gap, width);
        assert_eq!(
            (grid_rect.x, grid_rect.w, child_rect.x, child_rect.w),
            (0, grid_width, 0, width),
            "toolkit cols={columns}, span={span}, gap={gap}, width={width}"
        );
        assert_eq!(
            (other[1].x, other[1].w, other[2].x, other[2].w),
            (0, grid_width, 0, width),
            "standalone cols={columns}, span={span}, gap={gap}, width={width}"
        );
    }
}

#[test]
fn regression_natural_equal_grid_span_remeasures_when_child_changes() {
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(
            None,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(50))
                .align(CrossAlign::Start),
        )
        .unwrap();
    let grid = tree.grid(Some(root), 2, Style::new()).unwrap();
    let child = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(4))
                .height(Length::Fixed(10))
                .span(2),
        )
        .unwrap();
    let mut pixel = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixel).unwrap());
    for (width, grid_width) in [(4, 4), (5, 6), (4, 4)] {
        tree.set_style(
            child,
            Style::new()
                .width(Length::Fixed(width))
                .height(Length::Fixed(10))
                .span(2),
        );
        tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 50));
        assert_eq!(
            (tree.rect(grid).unwrap().w, tree.rect(child).unwrap().w),
            (grid_width, width)
        );
    }
}
