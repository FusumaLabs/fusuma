//! Taffy differential for the Q18 intrinsic grid discrepancies and competing spans.
//!
//! Q18's generated HTML and separately captured browser output remain an independent
//! oracle; this test does not embed or claim a Chromium capture. Run in both feature
//! modes (`box-model` and `box-model,alloc`).
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{CrossAlign, Length, Style, Theme, Tree};
use taffy::prelude as css;
use taffy::prelude::TaffyMaxContent as _;
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Axis, Track, TrackSize};

#[derive(Clone, Copy, Debug)]
struct Child {
    width: u16,
    span: u8,
    left: u8,
    right: u8,
}
#[derive(Clone, Copy, Debug)]
struct Case {
    name: &'static str,
    /// Every column with its own kind; the slots above `columns` stay unused.
    tracks: [Track; 4],
    columns: u8,
    gap: u8,
    children: [Child; 2],
    count: usize,
}
const fn child(width: u16, span: u8, left: u8, right: u8) -> Child {
    Child {
        width,
        span,
        left,
        right,
    }
}
impl Case {
    fn track_list(&self) -> &[Track] {
        &self.tracks[..usize::from(self.columns)]
    }
    /// The same columns as CSS, which is what the oracle is asked for.
    fn css_columns(&self) -> Vec<css::GridTemplateComponent<String>> {
        self.track_list()
            .iter()
            .map(|track| match track.size() {
                TrackSize::Fixed(px) => css::length(f32::from(px)),
                TrackSize::Fill(fr) => css::minmax(css::length(0.), css::fr(f32::from(fr))),
                TrackSize::MinMax(min, max) => {
                    css::minmax(css::length(f32::from(min)), css::length(f32::from(max)))
                }
                _ => css::auto(),
            })
            .collect()
    }
}
struct Fake;
impl Measure for Fake {
    fn measure_text(&self, _: &str, _: &TextStyle) -> Size {
        Size::default()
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
fn generic(c: Case) -> Vec<Rect> {
    let list = c.track_list();
    let mut tracks = [Track::EQUAL; 8];
    tracks[..list.len()].copy_from_slice(list);
    let item = |ch: Child| Plain {
        width: Length::Fixed(u32::from(ch.width)),
        height: Length::Fixed(10),
        span: ch.span,
        margin: [u32::from(ch.left), 0, u32::from(ch.right), 0],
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
                cols: c.columns,
                tracks,
                gap: u32::from(c.gap),
                ..Plain::DEFAULT
            },
            item(c.children[0]),
            item(c.children[1]),
        ],
        measured: [Size::default(); 4],
        rects: [Rect::default(); 4],
        count: c.count,
    };
    layout(&mut t, 0, Rect::new(0, 0, 200, 100));
    t.rects[..2 + c.count].to_vec()
}
fn toolkit(c: Case) -> Vec<Rect> {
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
            c.track_list(),
            Style::new().gap(u32::from(c.gap)),
        )
        .unwrap();
    let mut children = Vec::new();
    for ch in &c.children[..c.count] {
        children.push(
            t.spacer(
                Some(grid),
                Style::new()
                    .width(Length::Fixed(u32::from(ch.width)))
                    .height(Length::Fixed(10))
                    .span(ch.span)
                    .margin_sides(ch.left, 0, ch.right, 0),
            )
            .unwrap(),
        );
    }
    t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
    [root, grid]
        .into_iter()
        .chain(children)
        .map(|id| t.rect(id).unwrap())
        .collect()
}
fn reference(c: Case) -> Vec<(i32, u32)> {
    let mut t: css::TaffyTree<()> = css::TaffyTree::new();
    let mut children = Vec::new();
    for ch in &c.children[..c.count] {
        children.push(
            t.new_leaf(css::Style {
                size: css::Size {
                    width: css::length(f32::from(ch.width)),
                    height: css::length(10.),
                },
                grid_column: css::span(u16::from(ch.span)),
                margin: css::Rect {
                    left: css::length(f32::from(ch.left)),
                    right: css::length(f32::from(ch.right)),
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
                grid_template_columns: c.css_columns(),
                gap: css::Size {
                    width: css::length(f32::from(c.gap)),
                    height: css::length(f32::from(c.gap)),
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
    [root, grid]
        .into_iter()
        .chain(children)
        .map(|id| {
            let r = t.layout(id).unwrap();
            (r.location.x as i32, r.size.width as u32)
        })
        .collect()
}
fn check(c: Case) {
    let a = toolkit(c);
    let b = generic(c);
    assert_eq!(a, b, "{}: the two walks must match exactly", c.name);
    let expected = reference(c);
    assert_eq!(a.len(), expected.len());
    for (index, (rect, &(x, width))) in a.iter().zip(&expected).enumerate() {
        assert!(
            rect.x.abs_diff(x) <= 1 && rect.w.abs_diff(width) <= 1,
            "{} node {index}: Tsubo {rect:?}, Taffy x={x} width={width}",
            c.name
        );
    }
}
#[test]
fn q18_reported_intrinsic_spans_match_taffy_in_both_walks() {
    // These are the exact four inputs in grid-intrinsic.json, not browser results.
    let cases = [
        Case {
            name: "partial_fractional",
            tracks: [
                Track::fixed(20),
                Track::fill(3),
                Track::fill(2),
                Track::EQUAL,
            ],
            columns: 3,
            gap: 1,
            children: [child(64, 2, 1, 0), child(0, 1, 0, 0)],
            count: 1,
        },
        Case {
            name: "full_equal",
            tracks: [
                Track::fixed(20),
                Track::fill(1),
                Track::fill(1),
                Track::EQUAL,
            ],
            columns: 3,
            gap: 0,
            children: [child(100, 3, 0, 0), child(0, 1, 0, 0)],
            count: 1,
        },
        Case {
            name: "full_weighted_gap",
            tracks: [
                Track::fixed(20),
                Track::fill(2),
                Track::fill(1),
                Track::EQUAL,
            ],
            columns: 3,
            gap: 4,
            children: [child(101, 3, 2, 1), child(0, 1, 0, 0)],
            count: 1,
        },
        Case {
            name: "logical_asymmetric_ltr",
            tracks: [
                Track::fixed(20),
                Track::fill(2),
                Track::fill(1),
                Track::EQUAL,
            ],
            columns: 3,
            gap: 3,
            children: [child(70, 3, 2, 9), child(0, 1, 0, 0)],
            count: 1,
        },
    ];
    // Reported Taffy widths are fixture controls, not browser snapshots. If an
    // oracle version or fixture changes they must be investigated, not updated
    // solely to make the Tsubo comparison pass.
    for (c, reported_width) in cases.into_iter().zip([95, 100, 104, 81]) {
        assert_eq!(
            reference(c)[1].1,
            reported_width,
            "{} Taffy control",
            c.name
        );
        check(c);
    }
}
#[test]
fn competing_partial_and_full_spans_match_taffy_in_both_orders() {
    // Browser Q18 offset_single_then_span: the 30px item occupies a 20px
    // fixed track, while its neighbour sets the intrinsic fraction.
    let offset = Case {
        name: "offset_single_then_span",
        tracks: [
            Track::fixed(20),
            Track::fill(2),
            Track::fill(1),
            Track::EQUAL,
        ],
        columns: 3,
        gap: 2,
        children: [child(30, 1, 0, 0), child(90, 2, 2, 1)],
        count: 2,
    };
    assert_eq!(reference(offset)[2], (0, 30));
    check(offset);

    // Both spans start at column 1, so auto-placement places them in different
    // rows. Vary which constraint wins, then reverse source order.
    for (partial, full, expected) in [(80, 80, 140), (60, 140, 140), (60, 100, 100)] {
        let a = child(partial, 2, 0, 0);
        let b = child(full, 3, 0, 0);
        for children in [[a, b], [b, a]] {
            let c = Case {
                name: "competing",
                tracks: [
                    Track::fixed(20),
                    Track::fill(1),
                    Track::fill(1),
                    Track::EQUAL,
                ],
                columns: 3,
                gap: 0,
                children,
                count: 2,
            };
            assert_eq!(reference(c)[1].1, expected, "competing Taffy control");
            check(c);
        }
    }
}
#[test]
fn q18_named_track_span_cases_match_taffy_in_both_walks() {
    // The named-track cases appended to grid-intrinsic.json, column for column.
    // None of these is a browser capture: they are the shapes an intrinsic grid
    // with a bounded column, an auto column and one or more fractions reaches.
    let cases = [
        // A span of two over the auto and bounded columns: the auto one takes the
        // rest of the need, the bounded one then reaches its maximum.
        Case {
            name: "span_across_auto_and_bounded",
            tracks: [
                Track::AUTO,
                Track::minmax(20, 100).unwrap(),
                Track::fill(1),
                Track::EQUAL,
            ],
            columns: 3,
            gap: 0,
            children: [child(90, 2, 0, 0), child(10, 1, 0, 0)],
            count: 2,
        },
        // The same columns with a gap, which the span need is net of.
        Case {
            name: "span_across_auto_and_bounded_gap",
            tracks: [
                Track::AUTO,
                Track::minmax(20, 100).unwrap(),
                Track::fill(1),
                Track::EQUAL,
            ],
            columns: 3,
            gap: 5,
            children: [child(90, 2, 0, 0), child(10, 1, 0, 0)],
            count: 2,
        },
        // A partial span over two fractions: one fraction for the grid, shared by
        // weight, and an auto column nothing asks anything of.
        Case {
            name: "span_across_two_fills",
            tracks: [Track::fill(1), Track::fill(1), Track::AUTO, Track::EQUAL],
            columns: 3,
            gap: 0,
            children: [child(50, 2, 0, 0), child(0, 1, 0, 0)],
            count: 1,
        },
        // Two offset spans over four columns: the first sets the auto column, the
        // second the fraction the two flexible columns share.
        Case {
            name: "spans_across_mixed_four_tracks",
            tracks: [
                Track::AUTO,
                Track::minmax(20, 100).unwrap(),
                Track::fill(1),
                Track::fill(1),
            ],
            columns: 4,
            gap: 0,
            children: [child(60, 2, 0, 0), child(40, 2, 0, 0)],
            count: 2,
        },
        // Two bounded columns, both reaching their maximum in an intrinsic grid
        // that also holds a fraction.
        Case {
            name: "span_across_two_bounded",
            tracks: [
                Track::AUTO,
                Track::minmax(20, 100).unwrap(),
                Track::minmax(10, 40).unwrap(),
                Track::fill(1),
            ],
            columns: 4,
            gap: 0,
            children: [child(60, 2, 0, 0), child(10, 1, 0, 0)],
            count: 2,
        },
    ];
    // The grid's own width, as the CSS grid sizing algorithm gives it: the auto
    // column takes what the span asks beyond the columns it also crosses, every
    // bounded column reaches its maximum, and the fractions share one remainder.
    // These are fixture controls, not browser snapshots.
    for (c, reported_width) in cases.into_iter().zip([180, 185, 50, 180, 180]) {
        assert_eq!(
            reference(c)[1].1,
            reported_width,
            "{} Taffy control",
            c.name
        );
        check(c);
    }
}
