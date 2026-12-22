//! Intrinsic full-width spans over multiple Fill tracks, with an independent Taffy oracle.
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
    gap: u8,
    widths: [u16; 2],
    count: usize,
    margins: (u8, u8),
    expected: u32,
}
impl Case {
    fn tracks(self) -> [Track; 2] {
        self.weights.map(Track::fill)
    }
}
struct Flat {
    styles: [Plain; 4],
    measured: [Size; 4],
    rects: [Rect; 4],
    count: usize,
}
impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        match id {
            1 => Some(0),
            2 | 3 => Some(1),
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
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id == 2 && self.count == 2).then_some(3)
    }
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.measured[id] = size;
    }
    fn rect(&self, id: usize) -> Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, rect: Rect) {
        self.rects[id] = rect;
    }
}
fn standalone(case: Case) -> Vec<(i32, u32)> {
    let mut tracks = [Track::EQUAL; 8];
    tracks[..2].copy_from_slice(&case.tracks());
    let child = |width| Plain {
        width: Length::Fixed(u32::from(width)),
        height: Length::Fixed(10),
        span: 2,
        margin: [u32::from(case.margins.0), 0, u32::from(case.margins.1), 0],
        ..Plain::DEFAULT
    };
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
                cols: 2,
                tracks,
                gap: u32::from(case.gap),
                ..Plain::DEFAULT
            },
            child(case.widths[0]),
            child(case.widths[1]),
        ],
        measured: [Size::default(); 4],
        rects: [Rect::default(); 4],
        count: case.count,
    };
    layout(&mut t, 0, Rect::new(0, 0, 200, 100));
    let mut out = vec![(t.rects[1].x, t.rects[1].w)];
    out.extend(t.rects[2..2 + case.count].iter().map(|r| (r.x, r.w)));
    out
}
fn toolkit(case: Case) -> Vec<(i32, u32)> {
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
        .grid_tracks(
            Some(root),
            &case.tracks(),
            Style::new().gap(u32::from(case.gap)),
        )
        .unwrap();
    let mut children = Vec::new();
    for &w in &case.widths[..case.count] {
        children.push(
            t.spacer(
                Some(grid),
                Style::new()
                    .width(Length::Fixed(u32::from(w)))
                    .height(Length::Fixed(10))
                    .span(2)
                    .margin_sides(case.margins.0, 0, case.margins.1, 0),
            )
            .unwrap(),
        );
    }
    t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
    let mut out = vec![(t.rect(grid).unwrap().x, t.rect(grid).unwrap().w)];
    out.extend(children.iter().map(|id| {
        let r = t.rect(*id).unwrap();
        (r.x, r.w)
    }));
    out
}
fn reference(case: Case) -> Vec<(i32, u32)> {
    let mut t: css::TaffyTree<()> = css::TaffyTree::new();
    let mut children = Vec::new();
    for &w in &case.widths[..case.count] {
        children.push(
            t.new_leaf(css::Style {
                size: css::Size {
                    width: css::length(f32::from(w)),
                    height: css::length(10.),
                },
                grid_column: css::span(2),
                margin: css::Rect {
                    left: css::length(f32::from(case.margins.0)),
                    right: css::length(f32::from(case.margins.1)),
                    top: css::length(0.),
                    bottom: css::length(0.),
                },
                ..Default::default()
            })
            .unwrap(),
        );
    }
    let grid = t
        .new_with_children(
            css::Style {
                display: css::Display::Grid,
                grid_template_columns: case
                    .weights
                    .iter()
                    .map(|&w| css::minmax(css::length(0.), css::fr(f32::from(w))))
                    .collect(),
                gap: css::Size {
                    width: css::length(f32::from(case.gap)),
                    height: css::length(f32::from(case.gap)),
                },
                ..Default::default()
            },
            &children,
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
    let mut out = vec![r(grid)];
    out.extend(children.iter().map(|&id| r(id)));
    out
}
fn examples() -> [Case; 6] {
    [
        // The same 50px, two-equal-Fill case as the original Tsubo unit regression.
        Case {
            weights: [1, 1],
            gap: 0,
            widths: [50, 0],
            count: 1,
            margins: (0, 0),
            expected: 50,
        },
        Case {
            weights: [1, 1],
            gap: 0,
            widths: [90, 0],
            count: 1,
            margins: (0, 0),
            expected: 90,
        },
        Case {
            weights: [1, 2],
            gap: 6,
            widths: [90, 0],
            count: 1,
            margins: (0, 0),
            expected: 90,
        },
        Case {
            weights: [2, 1],
            gap: 0,
            widths: [40, 90],
            count: 2,
            margins: (0, 0),
            expected: 90,
        },
        Case {
            weights: [1, 2],
            gap: 0,
            widths: [100, 0],
            count: 1,
            margins: (0, 0),
            expected: 100,
        },
        Case {
            weights: [1, 2],
            gap: 0,
            widths: [50, 0],
            count: 1,
            margins: (2, 3),
            expected: 55,
        },
    ]
}
fn check(walk: fn(Case) -> Vec<(i32, u32)>) {
    for case in examples() {
        let mut expected = vec![(0, case.expected)];
        expected.extend(
            case.widths[..case.count]
                .iter()
                .map(|&w| (i32::from(case.margins.0), u32::from(w))),
        );
        assert_eq!(walk(case), expected, "{case:?}");
    }
}
#[test]
fn taffy_reference() {
    check(reference);
}
#[test]
fn generic_walk() {
    check(standalone);
}
#[test]
fn toolkit_walk() {
    check(toolkit);
}

#[test]
fn natural_fill_tracks_keep_weights_and_ignore_partial_span_fallback() {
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
    let mut wrap = Wrap::grid(2, 6);
    wrap.tracks[..2].copy_from_slice(&[Track::fill(1), Track::fill(2)]);
    let mut cell = Cell::new(Size::new(90, 10));
    cell.span = 2;
    let cols = wrap.cols(&One(cell), 200, true, None);
    assert_eq!(
        (cols.width(0), cols.width(1), cols.span(0, 2, 6)),
        (28, 56, 90)
    );
    // Partial spans still use the existing algorithm; this slice does not solve them.
    cell.span = 1;
    let partial = wrap.cols(&One(cell), 200, true, None);
    assert_eq!((partial.width(0), partial.width(1)), (90, 0));
    // Definite grids retain their existing weighted distribution.
    let definite = wrap.cols(&One(cell), 96, false, None);
    assert_eq!((definite.width(0), definite.width(1)), (30, 60));

    let mut eight = Wrap::grid(8, 0);
    eight.tracks = [Track::fill(1); 8];
    cell.span = 8;
    cell.size.w = u32::MAX;
    let extreme = eight.cols(&One(cell), u32::MAX, true, None);
    let total: u64 = (0..8).map(|i| u64::from(extreme.width(i))).sum();
    assert_eq!(total, u64::from(u32::MAX));
}

#[test]
fn restyling_full_span_remeasures_intrinsic_grid() {
    let mut t = Tree::<8>::new();
    let root = t
        .column(None, Style::new().align(CrossAlign::Start))
        .unwrap();
    let grid = t
        .grid_tracks(Some(root), &[Track::fill(1), Track::fill(2)], Style::new())
        .unwrap();
    let style = |width| {
        Style::new()
            .width(Length::Fixed(width))
            .height(Length::Fixed(10))
            .span(2)
    };
    let child = t.spacer(Some(grid), style(20)).unwrap();
    for width in [20, 90, 20] {
        t.set_style(child, style(width));
        t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
        assert_eq!(
            (t.rect(grid).unwrap().w, t.rect(child).unwrap().w),
            (width, width)
        );
    }
}
