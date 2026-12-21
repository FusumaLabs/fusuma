//! Fixed/fixed minmax in content-sized grids: independent Taffy and both tree walks.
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
enum Second {
    Fixed,
    Auto,
    Fill,
}
impl Second {
    fn track(self) -> Track {
        match self {
            Self::Fixed => Track::fixed(20),
            Self::Auto => Track::AUTO,
            Self::Fill => Track::fill(1),
        }
    }
}
struct Flat {
    styles: [Plain; 4],
    measured: [Size; 4],
    rects: [Rect; 4],
    two: bool,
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
        (id == 2 && self.two).then_some(3)
    }
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, v: Size) {
        self.measured[id] = v;
    }
    fn rect(&self, id: usize) -> Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, v: Rect) {
        self.rects[id] = v;
    }
}
fn standalone(second: Second, width: u32, span: u8, two: bool) -> Vec<(i32, u32)> {
    let mut tracks = [Track::EQUAL; 8];
    tracks[..2].copy_from_slice(&[Track::minmax(20, 60).unwrap(), second.track()]);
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
                gap: 5,
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(width),
                height: Length::Fixed(10),
                span,
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(10),
                height: Length::Fixed(10),
                ..Plain::DEFAULT
            },
        ],
        measured: [Size::default(); 4],
        rects: [Rect::default(); 4],
        two,
    };
    layout(&mut t, 0, Rect::new(0, 0, 200, 100));
    let mut r = vec![(t.rects[1].x, t.rects[1].w), (t.rects[2].x, t.rects[2].w)];
    if two {
        r.push((t.rects[3].x, t.rects[3].w));
    }
    r
}
fn toolkit(second: Second, width: u32, span: u8, two: bool) -> Vec<(i32, u32)> {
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
            &[Track::minmax(20, 60).unwrap(), second.track()],
            Style::new().gap(5),
        )
        .unwrap();
    let a = t
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(width))
                .height(Length::Fixed(10))
                .span(span),
        )
        .unwrap();
    let b = two.then(|| {
        t.spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(10))
                .height(Length::Fixed(10)),
        )
        .unwrap()
    });
    t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
    let r = |id| {
        let a = t.rect(id).unwrap();
        (a.x, a.w)
    };
    let mut v = vec![r(grid), r(a)];
    if let Some(b) = b {
        v.push(r(b));
    }
    v
}
fn reference(second: Second, width: u32, span: u8, two: bool) -> Vec<(i32, u32)> {
    let mut t: css::TaffyTree<()> = css::TaffyTree::new();
    let a = t
        .new_leaf(css::Style {
            size: css::Size {
                width: css::length(width as f32),
                height: css::length(10.),
            },
            grid_column: css::span(u16::from(span)),
            ..Default::default()
        })
        .unwrap();
    let mut kids = vec![a];
    if two {
        kids.push(
            t.new_leaf(css::Style {
                size: css::Size {
                    width: css::length(10.),
                    height: css::length(10.),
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
                grid_template_columns: vec![
                    css::minmax(css::length(20.), css::length(60.)),
                    match second {
                        Second::Fixed => css::length(20.),
                        Second::Auto => css::auto(),
                        Second::Fill => css::minmax(css::length(0.), css::fr(1.)),
                    },
                ],
                gap: css::Size {
                    width: css::length(5.),
                    height: css::length(5.),
                },
                ..Default::default()
            },
            &kids,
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
        let l = t.layout(id).unwrap();
        (l.location.x as i32, l.size.width as u32)
    };
    let mut v = vec![r(grid), r(a)];
    if two {
        v.push(r(kids[1]));
    }
    v
}
type Walk = fn(Second, u32, u8, bool) -> Vec<(i32, u32)>;
fn check_fixed(walk: Walk, clips_to_cell: bool) {
    for width in [0, 10, 100] {
        // Both walks intentionally clamp grid items to their cells (`wrap::in_cell`),
        // unlike Taffy when an explicitly sized item overflows its grid area.
        let child = if clips_to_cell { width.min(60) } else { width };
        assert_eq!(
            walk(Second::Fixed, width, 1, true),
            vec![(0, 85), (0, child), (65, 10)],
            "width={width}"
        );
    }
    // Fixed track maxima cap the intrinsic contribution, not Taffy's item width.
    let child = if clips_to_cell { 85 } else { 90 };
    assert_eq!(walk(Second::Fixed, 90, 2, false), vec![(0, 85), (0, child)]);
    // Taffy 0.15.1's intrinsic span contribution also enlarges the auto track.
    assert_eq!(walk(Second::Auto, 90, 2, false), vec![(0, 130), (0, 90)]);
    // Mixed intrinsic fill retains its existing behavior, distinct from auto.
    assert_eq!(walk(Second::Fill, 90, 2, false), vec![(0, 90), (0, 90)]);
}
#[test]
fn natural_fixed_minmax_reference() {
    check_fixed(reference, false);
}
#[test]
fn natural_fixed_minmax_generic() {
    check_fixed(standalone, true);
}
#[test]
fn natural_fixed_minmax_toolkit() {
    check_fixed(toolkit, true);
}

#[test]
fn natural_and_definite_tracks_respect_available_room() {
    use tsubo::wrap::{Cell, Cells, Wrap};
    struct Two;
    impl Cells for Two {
        type Id = usize;
        fn first(&self) -> Option<usize> {
            Some(0)
        }
        fn after(&self, id: usize) -> Option<usize> {
            (id == 0).then_some(1)
        }
        fn cell(&self, _: usize) -> Cell {
            Cell::new(Size::new(10, 10))
        }
    }
    let mut tracks = [Track::EQUAL; 8];
    tracks[..2].copy_from_slice(&[Track::minmax(20, 60).unwrap(), Track::fixed(20)]);
    let wrap = Wrap {
        tracks,
        ..Wrap::grid(2, 5)
    };
    for (available, first) in [(0, 20), (1, 20), (45, 20), (60, 35), (85, 60), (120, 60)] {
        for natural in [true, false] {
            let cols = wrap.cols(&Two, available, natural, None);
            assert_eq!(
                (cols.width(0), cols.width(1)),
                (first, 20),
                "available={available}, natural={natural}"
            );
        }
    }
    let mut tracks = [Track::EQUAL; 8];
    tracks[..2].copy_from_slice(&[
        Track::minmax(20, 40).unwrap(),
        Track::minmax(10, 60).unwrap(),
    ]);
    let wrap = Wrap {
        tracks,
        ..Wrap::grid(2, 0)
    };
    for (available, expected) in [
        (0, (20, 10)),
        (40, (25, 15)),
        (80, (40, 40)),
        (120, (40, 60)),
    ] {
        let cols = wrap.cols(&Two, available, true, None);
        assert_eq!(
            (cols.width(0), cols.width(1)),
            expected,
            "two bounds available={available}"
        );
    }
}

#[test]
fn min_content_reference_keeps_fixed_minimum() {
    use taffy::prelude::TaffyMinContent as _;
    let mut t: css::TaffyTree<()> = css::TaffyTree::new();
    let a = t
        .new_leaf(css::Style {
            size: css::Size {
                width: css::length(10.),
                height: css::length(10.),
            },
            ..Default::default()
        })
        .unwrap();
    let b = t
        .new_leaf(css::Style {
            size: css::Size {
                width: css::length(10.),
                height: css::length(10.),
            },
            ..Default::default()
        })
        .unwrap();
    let grid = t
        .new_with_children(
            css::Style {
                display: css::Display::Grid,
                grid_template_columns: vec![
                    css::minmax(css::length(20.), css::length(60.)),
                    css::length(20.),
                ],
                gap: css::Size {
                    width: css::length(5.),
                    height: css::length(0.),
                },
                ..Default::default()
            },
            &[a, b],
        )
        .unwrap();
    t.compute_layout(grid, css::Size::MIN_CONTENT).unwrap();
    assert_eq!(t.layout(grid).unwrap().size.width, 45.);
    assert_eq!(t.layout(b).unwrap().location.x, 25.);
}
