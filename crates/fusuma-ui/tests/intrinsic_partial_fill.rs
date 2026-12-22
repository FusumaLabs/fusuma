//! One partial span across fixed and multiple flexible tracks, compared to Taffy.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{CrossAlign, Length, Style, Theme, Tree};
use taffy::prelude as css;
use taffy::prelude::TaffyMaxContent as _;
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Axis, Track};

struct Fake;
impl Measure for Fake {
    fn measure_text(&self, _: &str, _: &TextStyle) -> Size {
        Size::new(0, 0)
    }
}
#[derive(Clone, Copy, Debug)]
struct Case {
    weights: [u16; 2],
    width: u32,
    gap: u8,
    margins: (u8, u8),
    grid: u32,
}
impl Case {
    fn tracks(self) -> [Track; 3] {
        [
            Track::fixed(20),
            Track::fill(self.weights[0]),
            Track::fill(self.weights[1]),
        ]
    }
}
struct Flat {
    styles: [Plain; 3],
    measured: [Size; 3],
    rects: [Rect; 3],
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
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, s: Size) {
        self.measured[id] = s;
    }
    fn rect(&self, id: usize) -> Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, r: Rect) {
        self.rects[id] = r;
    }
}
fn generic(c: Case) -> [(i32, u32); 2] {
    let mut tracks = [Track::EQUAL; 8];
    tracks[..3].copy_from_slice(&c.tracks());
    let mut t = Flat {
        styles: [
            Plain {
                axis: Axis::Column,
                width: Length::Fixed(200),
                height: Length::Fixed(100),
                align: CrossAlign::Start,
                ..Plain::DEFAULT
            },
            Plain {
                wrap: true,
                cols: 3,
                tracks,
                gap: u32::from(c.gap),
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(c.width),
                height: Length::Fixed(10),
                span: 2,
                margin: [u32::from(c.margins.0), 0, u32::from(c.margins.1), 0],
                ..Plain::DEFAULT
            },
        ],
        measured: [Size::default(); 3],
        rects: [Rect::default(); 3],
    };
    layout(&mut t, 0, Rect::new(0, 0, 200, 100));
    [(t.rects[1].x, t.rects[1].w), (t.rects[2].x, t.rects[2].w)]
}
fn toolkit(c: Case) -> [(i32, u32); 2] {
    let mut t = Tree::<8>::new();
    let root = t
        .column(
            None,
            Style::new()
                .width(Length::Fixed(200))
                .height(Length::Fixed(100))
                .align(CrossAlign::Start),
        )
        .unwrap();
    let grid = t
        .grid_tracks(Some(root), &c.tracks(), Style::new().gap(u32::from(c.gap)))
        .unwrap();
    let child = t
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(c.width))
                .height(Length::Fixed(10))
                .span(2)
                .margin_sides(c.margins.0, 0, c.margins.1, 0),
        )
        .unwrap();
    t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
    let g = t.rect(grid).unwrap();
    let x = t.rect(child).unwrap();
    [(g.x, g.w), (x.x, x.w)]
}
fn reference(c: Case) -> [(i32, u32); 2] {
    let mut t: css::TaffyTree<()> = css::TaffyTree::new();
    let child = t
        .new_leaf(css::Style {
            size: css::Size {
                width: css::length(c.width as f32),
                height: css::length(10.),
            },
            grid_column: css::span(2),
            margin: css::Rect {
                left: css::length(f32::from(c.margins.0)),
                right: css::length(f32::from(c.margins.1)),
                top: css::length(0.),
                bottom: css::length(0.),
            },
            ..Default::default()
        })
        .unwrap();
    let grid = t
        .new_with_children(
            css::Style {
                display: css::Display::Grid,
                grid_template_columns: vec![
                    css::length(20.),
                    css::minmax(css::length(0.), css::fr(f32::from(c.weights[0]))),
                    css::minmax(css::length(0.), css::fr(f32::from(c.weights[1]))),
                ],
                gap: css::Size {
                    width: css::length(f32::from(c.gap)),
                    height: css::length(f32::from(c.gap)),
                },
                ..Default::default()
            },
            &[child],
        )
        .unwrap();
    let root = t
        .new_with_children(
            css::Style {
                display: css::Display::Flex,
                flex_direction: css::FlexDirection::Column,
                align_items: css::AlignItems::START,
                size: css::Size {
                    width: css::length(200.),
                    height: css::length(100.),
                },
                ..Default::default()
            },
            &[grid],
        )
        .unwrap();
    t.compute_layout(root, css::Size::MAX_CONTENT).unwrap();
    let r = |id| {
        let r = t.layout(id).unwrap();
        (r.location.x as i32, r.size.width as u32)
    };
    [r(grid), r(child)]
}
fn check(walk: fn(Case) -> [(i32, u32); 2]) {
    for c in [
        Case {
            weights: [1, 1],
            width: 60,
            gap: 0,
            margins: (0, 0),
            grid: 100,
        },
        Case {
            weights: [2, 1],
            width: 80,
            gap: 0,
            margins: (0, 0),
            grid: 110,
        },
        Case {
            weights: [1, 1],
            width: 55,
            gap: 0,
            margins: (2, 3),
            grid: 100,
        },
        Case {
            weights: [1, 1],
            width: 65,
            gap: 5,
            margins: (0, 0),
            grid: 110,
        },
    ] {
        assert_eq!(
            walk(c),
            [(0, c.grid), (i32::from(c.margins.0), c.width)],
            "{c:?}"
        );
    }
}
#[test]
fn external_taffy() {
    check(reference);
}
#[test]
fn generic_walk() {
    check(generic);
}
#[test]
fn toolkit_walk() {
    check(toolkit);
}

#[test]
fn restyling_the_partial_span_remeasures_the_grid() {
    let mut t = Tree::<8>::new();
    let root = t
        .column(None, Style::new().align(CrossAlign::Start))
        .unwrap();
    let grid = t
        .grid_tracks(
            Some(root),
            &[Track::fixed(20), Track::fill(1), Track::fill(1)],
            Style::new(),
        )
        .unwrap();
    let style = |width| {
        Style::new()
            .width(Length::Fixed(width))
            .height(Length::Fixed(10))
            .span(2)
    };
    let child = t.spacer(Some(grid), style(40)).unwrap();
    for (width, expected) in [(40, 60), (60, 100), (40, 60)] {
        t.set_style(child, style(width));
        t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
        assert_eq!(
            (t.rect(grid).unwrap().w, t.rect(child).unwrap().w),
            (expected, width)
        );
    }
}

#[test]
fn natural_fixed_fill_columns_share_the_largest_intrinsic_fraction() {
    use tsubo::wrap::{Cell, Cells, Wrap};
    struct One(Cell);
    impl Cells for One {
        type Id = ();
        fn first(&self) -> Option<()> {
            Some(())
        }
        fn after(&self, _: ()) -> Option<()> {
            None
        }
        fn cell(&self, _: ()) -> Cell {
            self.0
        }
    }
    let mut wrap = Wrap::grid(3, 0);
    wrap.tracks[..3].copy_from_slice(&[Track::fixed(20), Track::fill(2), Track::fill(1)]);
    let mut c = Cell::new(Size::new(80, 10));
    c.span = 2;
    let cols = wrap.cols(&One(c), 200, true, None);
    assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 60, 30]);
    // A nonintegral fraction rounds at cumulative track boundaries.
    c.size.w = 81;
    let cols = wrap.cols(&One(c), 200, true, None);
    assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 61, 31]);
    // Full-span contributions also include both flexible tracks.
    c.span = 3;
    let cols = wrap.cols(&One(c), 200, true, None);
    assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 41, 20]);
    let cols = wrap.cols(&One(c), 110, false, None);
    assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 60, 30]);

    struct Two(Cell);
    impl Cells for Two {
        type Id = u8;
        fn first(&self) -> Option<u8> {
            Some(0)
        }
        fn after(&self, id: u8) -> Option<u8> {
            (id == 0).then_some(1)
        }
        fn cell(&self, _: u8) -> Cell {
            self.0
        }
    }
    c.span = 2;
    c.size.w = 80;
    let cols = wrap.cols(&Two(c), 200, true, None);
    assert_eq!([cols.width(0), cols.width(1), cols.width(2)], [20, 60, 30]);
}
