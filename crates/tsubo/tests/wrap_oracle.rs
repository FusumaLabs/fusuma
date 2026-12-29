//! `tsubo::tree` with rows that wrap and grids against Taffy (`flex-wrap` and CSS grid): the same random containers laid out by
//! both must put every child at the same place. The walk itself (`tsubo::wrap`) is also what `fusuma-ui` lays its flows and grids
//! out with, where a wider oracle (rows of a fixed or shared height, children over rows, dense packing) checks it.
#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use taffy::prelude as t;
use taffy::prelude::{FromLength as _, TaffyAuto as _, TaffyMaxContent as _};
use tsubo::tree::{Nodes, Style, layout};
use tsubo::{CrossAlign, Justify, Length, Rect, SelfAlign, Size, Track, TrackSize};

type Kid = (u32, u32, [u32; 4], u8, bool, Option<SelfAlign>);

fn plan() -> (u64, u32) {
    let get = |k: &str| std::env::var(k).ok().and_then(|v| v.parse().ok());
    (
        get("ORACLE_SEED").unwrap_or(7),
        get("ORACLE_CASES").unwrap_or(10_000) as u32,
    )
}

struct Rng(u64);

impl Rng {
    fn next(&mut self, n: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(n)) as u32
    }
}

/// A container (node 0) and its children (1..), in arrays.
struct Flat {
    style: Vec<Style>,
    /// What the content of a child with no width of its own asks for.
    content: Vec<Size>,
    measured: Vec<Size>,
    rect: Vec<Rect>,
    /// Where a dense grid puts each child, and the bytes it works that out with.
    cell: Vec<Option<(u32, u32)>>,
    rows: [u8; 64],
}

impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
        self.style[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        (id > 0).then_some(0)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id == 0 && self.style.len() > 1).then_some(1)
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id > 0 && id + 1 < self.style.len()).then_some(id + 1)
    }
    fn content(&self, id: usize) -> Size {
        self.content[id]
    }
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.measured[id] = size;
    }
    fn rect(&self, id: usize) -> Rect {
        self.rect[id]
    }
    fn set_rect(&mut self, id: usize, rect: Rect) {
        self.rect[id] = rect;
    }
    fn cell(&self, id: usize) -> Option<(u32, u32)> {
        self.cell[id]
    }
    fn set_cell(&mut self, id: usize, cell: Option<(u32, u32)>) {
        self.cell[id] = cell;
    }
    fn scratch(&mut self) -> &mut [u8] {
        &mut self.rows
    }
}

impl Flat {
    fn new(root: Style) -> Self {
        Self {
            style: vec![root],
            content: vec![Size::default()],
            measured: Vec::new(),
            rect: Vec::new(),
            cell: Vec::new(),
            rows: [0; 64],
        }
    }

    fn add(&mut self, style: Style, content: Size) {
        self.style.push(style);
        self.content.push(content);
    }

    /// Lays it out and gives the children's rectangles, inside the container.
    fn run(mut self) -> Vec<Rect> {
        self.measured = vec![Size::default(); self.style.len()];
        self.rect = vec![Rect::default(); self.style.len()];
        self.cell = vec![None; self.style.len()];
        layout(&mut self, 0, Rect::new(0, 0, 4000, 4000));
        self.rect[1..].to_vec()
    }
}

fn align(r: &mut Rng) -> CrossAlign {
    [
        CrossAlign::Start,
        CrossAlign::Center,
        CrossAlign::End,
        CrossAlign::Stretch,
    ][r.next(4) as usize]
}

fn css_align(a: CrossAlign) -> t::AlignItems {
    match a {
        CrossAlign::Start => t::AlignItems::START,
        CrossAlign::Center => t::AlignItems::CENTER,
        CrossAlign::End => t::AlignItems::END,
        _ => t::AlignItems::STRETCH,
    }
}

fn read(tree: &t::TaffyTree<()>, kids: &[t::NodeId]) -> Vec<Rect> {
    kids.iter()
        .map(|&k| {
            let l = tree.layout(k).unwrap();
            Rect::new(
                l.location.x as i32,
                l.location.y as i32,
                l.size.width as u32,
                l.size.height as u32,
            )
        })
        .collect()
}

/// A fixed width is compared exactly; only distributed wrapped-line x positions may differ by one pixel.
fn same_wrapped_flex(a: Rect, b: Rect, justify: Justify) -> bool {
    let distributed = matches!(
        justify,
        Justify::SpaceBetween | Justify::SpaceAround | Justify::SpaceEvenly
    );
    a.w == b.w
        && a.h == b.h
        && a.y == b.y
        && if distributed {
            a.x.abs_diff(b.x) <= 1
        } else {
            a.x == b.x
        }
}

/// Returns both rounded layouts and Taffy's unrounded (x, width), for the reference's float-rounding pin.
fn wrapped_flex_layouts(
    widths: &[u32],
    grow: bool,
    shrink: u32,
    justify: Justify,
) -> (Vec<Rect>, Vec<Rect>, Vec<(f32, f32)>) {
    let mut ours = Flat::new(Style {
        wrap: true,
        width: Length::Fixed(100),
        justify,
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut ids = Vec::new();
    for &w in widths {
        ours.add(
            Style {
                width: if grow {
                    Length::Fill(1)
                } else {
                    Length::Fixed(w)
                },
                height: Length::Fixed(10),
                basis: if grow { w } else { 0 },
                shrink,
                ..Style::DEFAULT
            },
            Size::default(),
        );
        ids.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: if grow {
                            t::Dimension::AUTO
                        } else {
                            t::Dimension::from_length(w as f32)
                        },
                        height: t::Dimension::from_length(10.0),
                    },
                    flex_basis: if grow {
                        t::Dimension::from_length(w as f32)
                    } else {
                        t::Dimension::AUTO
                    },
                    flex_grow: f32::from(grow),
                    flex_shrink: shrink as f32,
                    min_size: t::Size {
                        width: t::LengthPercentageAuto::from_length(0.0),
                        height: t::LengthPercentageAuto::AUTO,
                    },
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                display: t::Display::Flex,
                flex_wrap: t::FlexWrap::Wrap,
                size: t::Size {
                    width: t::Dimension::from_length(100.0),
                    height: t::Dimension::AUTO,
                },
                align_items: t::AlignItems::START,
                justify_content: match justify {
                    Justify::Start => t::JustifyContent::START,
                    Justify::Center => t::JustifyContent::CENTER,
                    Justify::End => t::JustifyContent::END,
                    Justify::SpaceBetween => t::JustifyContent::SPACE_BETWEEN,
                    Justify::SpaceAround => t::JustifyContent::SPACE_AROUND,
                    Justify::SpaceEvenly => t::JustifyContent::SPACE_EVENLY,
                },
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    let unrounded = ids
        .iter()
        .map(|&id| {
            let layout = taffy.unrounded_layout(id);
            (layout.location.x, layout.size.width)
        })
        .collect();
    (ours.run(), read(&taffy, &ids), unrounded)
}

/// Two or more flex lines must settle each line independently, as Taffy does.
fn wrapped_flex_case(widths: &[u32], grow: bool, shrink: u32, justify: Justify) {
    let (actual, mut expected, unrounded) = wrapped_flex_layouts(widths, grow, shrink, justify);
    if !grow
        && matches!(
            justify,
            Justify::SpaceBetween | Justify::SpaceAround | Justify::SpaceEvenly
        )
    {
        // Taffy's absolute-edge rounding can report 15px for a fixed 14px item at a fractional x.
        // Compare its unrounded integral width exactly instead; never allow a size tolerance.
        for (rect, &(_, width)) in expected.iter_mut().zip(&unrounded) {
            assert_eq!(
                width.fract(),
                0.0,
                "fixed flexed width was fractional: {width}"
            );
            rect.w = width as u32;
        }
    }
    assert!(
        actual
            .iter()
            .zip(&expected)
            .all(|(&a, &b)| same_wrapped_flex(a, b, justify)),
        "widths={widths:?} grow={grow} shrink={shrink} justify={justify:?}\nours={actual:?}\ntaffy={expected:?}"
    );
}

#[test]
fn regression_wrapped_oracle_only_tolerates_one_pixel_of_distributed_x() {
    let a = Rect::new(10, 20, 14, 10);
    for how in [
        Justify::SpaceBetween,
        Justify::SpaceAround,
        Justify::SpaceEvenly,
    ] {
        assert!(same_wrapped_flex(a, Rect::new(11, 20, 14, 10), how));
        assert!(!same_wrapped_flex(a, Rect::new(12, 20, 14, 10), how));
        assert!(!same_wrapped_flex(a, Rect::new(10, 21, 14, 10), how));
        assert!(!same_wrapped_flex(a, Rect::new(10, 20, 15, 10), how));
        assert!(!same_wrapped_flex(a, Rect::new(10, 20, 14, 11), how));
    }
    for how in [Justify::Start, Justify::Center, Justify::End] {
        assert!(!same_wrapped_flex(a, Rect::new(11, 20, 14, 10), how));
    }
}

#[test]
fn regression_wrapped_lines_grow_independently_like_taffy() {
    wrapped_flex_case(&[40, 40, 40], true, 0, Justify::Start);
    wrapped_flex_case(&[30, 30, 30, 30], true, 0, Justify::Start);
}

#[test]
fn regression_wrapped_oversized_child_shrinks_like_taffy() {
    wrapped_flex_case(&[140, 40], false, 1, Justify::Start);
}

/// Taffy accumulates f32 to 59.499996 instead of the exact 59.5 and rounds absolute edges,
/// so it reports x=59 and width=15 for the fixed 14px third child; tsubo keeps x=60 and width=14.
#[test]
#[expect(
    non_snake_case,
    reason = "KNOWN_ marks Taffy's float-rounding divergence"
)]
fn KNOWN_wrapped_space_around_keeps_the_exact_fixed_width() {
    let (ours, taffy, unrounded) =
        wrapped_flex_layouts(&[14, 36, 14, 1, 16, 80], false, 0, Justify::SpaceAround);
    assert_eq!(
        ours,
        [
            Rect::new(2, 0, 14, 10),
            Rect::new(20, 0, 36, 10),
            Rect::new(60, 0, 14, 10),
            Rect::new(77, 0, 1, 10),
            Rect::new(82, 0, 16, 10),
            Rect::new(10, 10, 80, 10)
        ]
    );
    assert_eq!(taffy[2], Rect::new(59, 0, 15, 10));
    assert_eq!(unrounded[2], (59.499_996, 14.0));
}

#[test]
fn regression_wrapped_lines_justify_independently_like_taffy() {
    for justify in [
        Justify::Start,
        Justify::Center,
        Justify::End,
        Justify::SpaceBetween,
        Justify::SpaceAround,
        Justify::SpaceEvenly,
    ] {
        wrapped_flex_case(&[40, 40, 40], false, 0, justify);
    }
}

#[test]
fn regression_wrapped_weighted_growth_with_bounds_and_gaps_matches_taffy() {
    let mut ours = Flat::new(Style {
        wrap: true,
        width: Length::Fixed(100),
        gap: 2,
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut ids = Vec::new();
    for (basis, weight, max) in [(22, 1, 25), (25, 2, 100), (30, 3, 100), (58, 1, 100)] {
        ours.add(
            Style {
                width: Length::Fill(weight),
                basis,
                max: Size::new(max, u32::MAX),
                height: Length::Fixed(10),
                ..Style::DEFAULT
            },
            Size::default(),
        );
        ids.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::AUTO,
                        height: t::Dimension::from_length(10.0),
                    },
                    max_size: t::Size {
                        width: t::LengthPercentageAuto::from_length(max as f32),
                        height: t::LengthPercentageAuto::AUTO,
                    },
                    flex_basis: t::Dimension::from_length(basis as f32),
                    flex_grow: f32::from(weight),
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                flex_wrap: t::FlexWrap::Wrap,
                size: t::Size {
                    width: t::Dimension::from_length(100.0),
                    height: t::Dimension::AUTO,
                },
                gap: t::Size {
                    width: t::LengthPercentage::from_length(2.0),
                    height: t::LengthPercentage::from_length(2.0),
                },
                align_items: t::AlignItems::START,
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run(), read(&taffy, &ids));
}

#[test]
fn wrapped_weighted_growth_with_bounds_matches_taffy() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    for case in 0..cases {
        let gap = r.next(5);
        let mut ours = Flat::new(Style {
            wrap: true,
            width: Length::Fixed(100),
            gap,
            ..Style::DEFAULT
        });
        let mut taffy = t::TaffyTree::<()>::new();
        let mut ids = Vec::new();
        let mut specs = Vec::new();
        for _ in 0..3 + r.next(7) {
            let basis = 5 + r.next(120);
            let weight = 1 + r.next(4) as u16;
            let min = r.next(60);
            let max = 10 + r.next(140);
            let (left, right) = (r.next(7), r.next(7));
            specs.push((basis, weight, min, max, left, right));
            ours.add(
                Style {
                    width: Length::Fill(weight),
                    basis,
                    min: Size::new(min, 0),
                    max: Size::new(max, u32::MAX),
                    margin: [left, 0, right, 0],
                    height: Length::Fixed(10),
                    ..Style::DEFAULT
                },
                Size::default(),
            );
            ids.push(
                taffy
                    .new_leaf(t::Style {
                        margin: t::Rect {
                            left: t::length(left as f32),
                            right: t::length(right as f32),
                            top: t::length(0.0),
                            bottom: t::length(0.0),
                        },
                        size: t::Size {
                            width: t::Dimension::AUTO,
                            height: t::Dimension::from_length(10.0),
                        },
                        min_size: t::Size {
                            width: t::LengthPercentageAuto::from_length(min as f32),
                            height: t::LengthPercentageAuto::AUTO,
                        },
                        max_size: t::Size {
                            width: t::LengthPercentageAuto::from_length(max as f32),
                            height: t::LengthPercentageAuto::AUTO,
                        },
                        flex_basis: t::Dimension::from_length(basis as f32),
                        flex_grow: f32::from(weight),
                        flex_shrink: 0.0,
                        ..Default::default()
                    })
                    .unwrap(),
            );
        }
        let root = taffy
            .new_with_children(
                t::Style {
                    flex_wrap: t::FlexWrap::Wrap,
                    size: t::Size {
                        width: t::Dimension::from_length(100.0),
                        height: t::Dimension::AUTO,
                    },
                    gap: t::Size {
                        width: t::LengthPercentage::from_length(gap as f32),
                        height: t::LengthPercentage::from_length(gap as f32),
                    },
                    align_items: t::AlignItems::START,
                    ..Default::default()
                },
                &ids,
            )
            .unwrap();
        taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
        assert_eq!(
            ours.run(),
            read(&taffy, &ids),
            "seed {seed} case {case} gap {gap} kids {specs:?}"
        );
    }
}

#[test]
fn regression_wrapped_auto_margins_match_taffy() {
    for width in [90, 91] {
        for justify in [Justify::Start, Justify::Center] {
            wrapped_auto_margins_case(width, justify);
        }
    }
}

fn wrapped_auto_margins_case(width: u32, justify: Justify) {
    let mut ours = Flat::new(Style {
        wrap: true,
        width: Length::Fixed(width),
        justify,
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut ids = Vec::new();
    for _ in 0..5 {
        ours.add(
            Style {
                width: Length::Fixed(20),
                height: Length::Fixed(10),
                auto_margin: [true, false, false, false],
                ..Style::DEFAULT
            },
            Size::default(),
        );
        ids.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::from_length(20.0),
                        height: t::Dimension::from_length(10.0),
                    },
                    margin: t::Rect {
                        left: t::LengthPercentageAuto::AUTO,
                        right: t::LengthPercentageAuto::from_length(0.0),
                        top: t::LengthPercentageAuto::from_length(0.0),
                        bottom: t::LengthPercentageAuto::from_length(0.0),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                flex_wrap: t::FlexWrap::Wrap,
                size: t::Size {
                    width: t::Dimension::from_length(width as f32),
                    height: t::Dimension::AUTO,
                },
                justify_content: if justify == Justify::Start {
                    t::JustifyContent::START
                } else {
                    t::JustifyContent::CENTER
                },
                align_items: t::AlignItems::START,
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run(), read(&taffy, &ids));
}

/// Centering must preserve physical margins in both row directions; reversal is not justification.
#[test]
fn regression_wrapped_justify_preserves_asymmetric_margins_in_both_directions() {
    // Two 40px children plus 16px of margins leave 4px: center uses 2px at either edge.
    for (reverse, expected) in [
        (false, [Rect::new(9, 0, 40, 10), Rect::new(54, 0, 40, 10)]),
        (true, [Rect::new(56, 0, 40, 10), Rect::new(5, 0, 40, 10)]),
    ] {
        let mut ours = Flat::new(Style {
            wrap: true,
            width: Length::Fixed(100),
            justify: Justify::Center,
            reverse,
            ..Style::DEFAULT
        });
        let mut taffy = t::TaffyTree::<()>::new();
        let mut ids = Vec::new();
        for margin in [[7, 0, 2, 0], [3, 0, 4, 0]] {
            ours.add(
                Style {
                    width: Length::Fixed(40),
                    height: Length::Fixed(10),
                    margin,
                    ..Style::DEFAULT
                },
                Size::default(),
            );
            ids.push(
                taffy
                    .new_leaf(t::Style {
                        size: t::Size {
                            width: t::Dimension::from_length(40.0),
                            height: t::Dimension::from_length(10.0),
                        },
                        margin: t::Rect {
                            left: t::LengthPercentageAuto::from_length(margin[0] as f32),
                            top: t::LengthPercentageAuto::from_length(margin[1] as f32),
                            right: t::LengthPercentageAuto::from_length(margin[2] as f32),
                            bottom: t::LengthPercentageAuto::from_length(margin[3] as f32),
                        },
                        flex_shrink: 0.0,
                        ..Default::default()
                    })
                    .unwrap(),
            );
        }
        let root = taffy
            .new_with_children(
                t::Style {
                    flex_wrap: t::FlexWrap::Wrap,
                    flex_direction: if reverse {
                        t::FlexDirection::RowReverse
                    } else {
                        t::FlexDirection::Row
                    },
                    size: t::Size {
                        width: t::Dimension::from_length(100.0),
                        height: t::Dimension::AUTO,
                    },
                    justify_content: t::JustifyContent::CENTER,
                    align_items: t::AlignItems::START,
                    ..Default::default()
                },
                &ids,
            )
            .unwrap();
        taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
        assert_eq!(ours.run(), expected, "Tsubo reverse={reverse}");
        assert_eq!(read(&taffy, &ids), expected, "Taffy reverse={reverse}");
    }
}

#[test]
fn regression_wrapped_growth_updates_aspect_height_like_taffy() {
    let mut ours = Flat::new(Style {
        wrap: true,
        width: Length::Fixed(100),
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut ids = Vec::new();
    for _ in 0..3 {
        ours.add(
            Style {
                width: Length::Fill(1),
                basis: 40,
                ratio: 2048,
                ..Style::DEFAULT
            },
            Size::default(),
        );
        ids.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::AUTO,
                        height: t::Dimension::AUTO,
                    },
                    flex_basis: t::Dimension::from_length(40.0),
                    flex_grow: 1.0,
                    flex_shrink: 0.0,
                    aspect_ratio: Some(2.0),
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                flex_wrap: t::FlexWrap::Wrap,
                size: t::Size {
                    width: t::Dimension::from_length(100.0),
                    height: t::Dimension::AUTO,
                },
                align_items: t::AlignItems::START,
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run(), read(&taffy, &ids));
}

#[test]
fn wrapped_flex_lines_with_grow_shrink_and_justify_match_taffy() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    for _ in 0..cases {
        let widths: Vec<_> = (0..3 + r.next(8)).map(|_| 1 + r.next(160)).collect();
        let grow = r.next(2) == 0;
        let shrink = r.next(2);
        let justify = [
            Justify::Start,
            Justify::Center,
            Justify::End,
            Justify::SpaceBetween,
            Justify::SpaceAround,
            Justify::SpaceEvenly,
        ][r.next(6) as usize];
        wrapped_flex_case(&widths, grow, shrink, justify);
    }
}

/// Percent widths in a flow are deliberately content-sized; Taffy resolves them against the flow.
#[test]
#[expect(
    non_snake_case,
    reason = "KNOWN_ marks an intentional Taffy divergence"
)]
fn KNOWN_wrapped_percent_is_content_sized() {
    let mut ours = Flat::new(Style {
        wrap: true,
        width: Length::Fixed(100),
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut ids = Vec::new();
    for _ in 0..2 {
        ours.add(
            Style {
                width: Length::Percent(50),
                height: Length::Fixed(10),
                ..Style::DEFAULT
            },
            Size::default(),
        );
        ids.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::percent(0.5),
                        height: t::Dimension::from_length(10.0),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                flex_wrap: t::FlexWrap::Wrap,
                size: t::Size {
                    width: t::Dimension::from_length(100.0),
                    height: t::Dimension::AUTO,
                },
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run().iter().map(|r| r.w).collect::<Vec<_>>(), [0, 0]);
    assert_eq!(
        read(&taffy, &ids).iter().map(|r| r.w).collect::<Vec<_>>(),
        [50, 50]
    );
}

#[test]
fn rows_that_wrap_agree_with_taffys_flex_wrap() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let mut bad = Vec::new();
    for n in 0..cases {
        let (w, gap, row_gap, pad) = (120 + r.next(400), r.next(12), r.next(12), r.next(9));
        let how = align(&mut r);
        // Each child: width, height (none: as tall as its line when the row stretches), margin.
        let kids: Vec<(u32, Option<u32>, [u32; 4])> = (0..1 + r.next(14))
            .map(|_| {
                (
                    10 + r.next(110),
                    (r.next(4) != 0).then(|| 5 + r.next(50)),
                    if r.next(3) == 0 {
                        [r.next(7), r.next(7), r.next(7), r.next(7)]
                    } else {
                        [0; 4]
                    },
                )
            })
            .collect();
        let mut ours = Flat::new(Style {
            wrap: true,
            width: Length::Fixed(w),
            gap,
            row_gap: Some(row_gap),
            padding: [pad; 4],
            align: how,
            ..Style::DEFAULT
        });
        let mut taffy: t::TaffyTree<()> = t::TaffyTree::new();
        let len = t::LengthPercentage::from_length;
        let mut ids = Vec::new();
        for &(kw, kh, m) in &kids {
            ours.add(
                Style {
                    width: Length::Fixed(kw),
                    height: kh.map_or(Length::Content, Length::Fixed),
                    margin: m,
                    ..Style::DEFAULT
                },
                Size::new(0, 12),
            );
            let side = |k: usize| t::LengthPercentageAuto::from_length(m[k] as f32);
            ids.push(
                taffy
                    .new_leaf(t::Style {
                        size: t::Size {
                            width: t::Dimension::from_length(kw as f32),
                            height: kh.map_or(t::Dimension::AUTO, |h| {
                                t::Dimension::from_length(h as f32)
                            }),
                        },
                        // What the content of a child with no height asks for.
                        min_size: t::Size {
                            width: t::LengthPercentageAuto::AUTO,
                            height: if kh.is_none() {
                                t::LengthPercentageAuto::from_length(12.0)
                            } else {
                                t::LengthPercentageAuto::AUTO
                            },
                        },
                        flex_shrink: 0.0,
                        margin: t::Rect {
                            left: side(0),
                            top: side(1),
                            right: side(2),
                            bottom: side(3),
                        },
                        ..Default::default()
                    })
                    .unwrap(),
            );
        }
        let root = taffy
            .new_with_children(
                t::Style {
                    display: t::Display::Flex,
                    flex_wrap: t::FlexWrap::Wrap,
                    size: t::Size {
                        width: t::Dimension::from_length(w as f32),
                        height: t::Dimension::AUTO,
                    },
                    padding: t::Rect {
                        left: len(pad as f32),
                        right: len(pad as f32),
                        top: len(pad as f32),
                        bottom: len(pad as f32),
                    },
                    gap: t::Size {
                        width: len(gap as f32),
                        height: len(row_gap as f32),
                    },
                    align_items: css_align(how),
                    ..Default::default()
                },
                &ids,
            )
            .unwrap();
        taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
        let (a, b) = (ours.run(), read(&taffy, &ids));
        // Half a pixel in the middle of a line is rounded up by Taffy and down by us.
        let same = a
            .iter()
            .zip(&b)
            .all(|(a, b)| a.x == b.x && (a.y - b.y).abs() <= 1 && a.w == b.w && a.h == b.h);
        if !same {
            if bad.is_empty() {
                eprintln!(
                    "#{n}: w {w} gap {gap}/{row_gap} pad {pad} {how:?}\nkids  {kids:?}\nours  {a:?}\ntaffy {b:?}"
                );
            }
            bad.push(n);
        }
    }
    eprintln!(
        "{} of {cases} wrapping rows differ (seed {seed})",
        bad.len()
    );
    assert!(
        bad.is_empty(),
        "{} of {cases} differ (seed {seed}): {:?}",
        bad.len(),
        &bad[..bad.len().min(10)]
    );
}

/// Mutually exclusive, in precedence order: predicate failure, exact, <=1px, narrowing policy,
/// then zero-width position exemptions, then other tolerated rounding. A narrowing observation is not proof of its cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GridBucket {
    Failure,
    Exact,
    WithinOne,
    OverflowPolicy,
    ZeroWidthPosition,
    ToleratedRounding,
}

fn grid_comparison(
    kids: &[Kid],
    ours: &[Rect],
    theirs: &[Rect],
    items: Option<SelfAlign>,
) -> (GridBucket, u32) {
    assert_eq!(kids.len(), ours.len());
    assert_eq!(kids.len(), theirs.len());
    let mut max_delta = 0;
    let mut narrowed_case = false;
    let mut zero_position_exempt = false;
    let mut same = true;
    for (k, (a, b)) in kids.iter().zip(ours.iter().zip(theirs)) {
        max_delta = max_delta
            .max(a.x.abs_diff(b.x))
            .max(a.y.abs_diff(b.y))
            .max(a.w.abs_diff(b.w))
            .max(a.h.abs_diff(b.h));
        // Preserve the original oracle predicate, including its 2px x tolerance and narrowing exemptions.
        let narrowed = a.w < b.w && b.w >= k.0;
        let none = a.w == 0 && b.w == 0;
        let at =
            none || narrowed && matches!(k.5.or(items), Some(SelfAlign::Center | SelfAlign::End));
        same &= (narrowed || a.w.abs_diff(b.w) <= 1)
            && (at || (a.x - b.x).abs() <= 2)
            && (a.y - b.y).abs() <= 1
            && a.h.abs_diff(b.h) <= 1;
        narrowed_case |= narrowed;
        zero_position_exempt |= none && (a.x - b.x).abs() > 2;
    }
    let bucket = if !same {
        GridBucket::Failure
    } else if max_delta == 0 {
        GridBucket::Exact
    } else if max_delta <= 1 {
        GridBucket::WithinOne
    } else if narrowed_case {
        GridBucket::OverflowPolicy
    } else if zero_position_exempt {
        GridBucket::ZeroWidthPosition
    } else {
        GridBucket::ToleratedRounding
    };
    (bucket, max_delta)
}

#[test]
fn grid_parity_buckets_preserve_existing_acceptance() {
    let kid = (10, 10, [0; 4], 1, true, None);
    let b = Rect::new(0, 0, 10, 10);
    let classify = |a, items| grid_comparison(&[kid], &[a], &[b], items);
    assert_eq!(classify(b, None), (GridBucket::Exact, 0));
    assert_eq!(
        classify(Rect::new(1, 0, 10, 10), None),
        (GridBucket::WithinOne, 1)
    );
    assert_eq!(
        classify(Rect::new(2, 0, 10, 10), None),
        (GridBucket::ToleratedRounding, 2)
    );
    assert_eq!(
        classify(Rect::new(0, 0, 3, 10), None),
        (GridBucket::OverflowPolicy, 7)
    );
    assert_eq!(
        classify(Rect::new(99, 0, 3, 10), Some(SelfAlign::Center)),
        (GridBucket::OverflowPolicy, 99)
    );
    assert_eq!(
        classify(Rect::new(3, 0, 10, 10), None),
        (GridBucket::Failure, 3)
    );
    assert_eq!(
        classify(Rect::new(0, 2, 3, 10), None),
        (GridBucket::Failure, 7)
    );
    let empty = Rect::new(0, 0, 0, 10);
    assert_eq!(
        grid_comparison(&[kid], &[Rect::new(4, 0, 0, 10)], &[empty], None),
        (GridBucket::ZeroWidthPosition, 4)
    );

    // Independently restate the old predicate across both narrowing and alignment boundaries.
    for ax in -3i32..=3 {
        for ay in -2i32..=2 {
            for aw in 0..=12 {
                for ah in 8..=12 {
                    for items in [
                        None,
                        Some(SelfAlign::Start),
                        Some(SelfAlign::Center),
                        Some(SelfAlign::End),
                    ] {
                        let a = Rect::new(ax, ay, aw, ah);
                        let narrow = a.w < b.w && b.w >= kid.0;
                        let at = a.w == 0 && b.w == 0
                            || narrow
                                && matches!(
                                    kid.5.or(items),
                                    Some(SelfAlign::Center | SelfAlign::End)
                                );
                        let legacy = (narrow || a.w.abs_diff(b.w) <= 1)
                            && (at || (a.x - b.x).abs() <= 2)
                            && (a.y - b.y).abs() <= 1
                            && a.h.abs_diff(b.h) <= 1;
                        assert_eq!(classify(a, items).0 != GridBucket::Failure, legacy);
                    }
                }
            }
        }
    }
}

#[test]
fn grids_agree_with_taffys_css_grid() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let (mut bad, mut first) = (0u32, String::new());
    let (mut exact, mut within_one, mut overflow, mut zero_position, mut rounding, mut worst_delta) =
        (0, 0, 0, 0, 0, 0);
    let mut worst = String::new();
    let (mut worst_failure_delta, mut worst_failure) = (0, String::new());
    for n in 0..cases {
        let count = 1 + r.next(5) as usize;
        let tracks: Vec<Track> = (0..count)
            .map(|_| match r.next(3) {
                0 => Track::fixed(20 + r.next(120) as u16),
                1 => Track::fill(1 + r.next(3) as u16),
                _ => Track::AUTO,
            })
            .collect();
        let (w, gap, row_gap) = (300 + r.next(400), r.next(9), r.next(9));
        let how = align(&mut r);
        let place = |r: &mut Rng| {
            [
                SelfAlign::Start,
                SelfAlign::Center,
                SelfAlign::End,
                SelfAlign::Stretch,
            ][r.next(4) as usize]
        };
        let items = (r.next(3) == 0).then(|| place(&mut r));
        // One grid in three places dense: a child goes back up into a hole an earlier row left.
        let dense = count >= 2 && r.next(3) == 0;
        // Each child: width, height, margin, columns, whether the width is its own (else it asks for it and fills its cell),
        // its own place in the cell.
        let kids: Vec<Kid> = (0..1 + r.next(12))
            .map(|_| {
                (
                    10 + r.next(80),
                    5 + r.next(60),
                    if r.next(3) == 0 {
                        [r.next(6), r.next(6), r.next(6), r.next(6)]
                    } else {
                        [0; 4]
                    },
                    if r.next(4) == 0 {
                        1 + r.next(count as u32) as u8
                    } else {
                        1
                    },
                    r.next(2) == 0,
                    (r.next(4) == 0).then(|| place(&mut r)),
                )
            })
            .collect();
        let mut all = [Track::EQUAL; 8];
        all[..count].copy_from_slice(&tracks);
        let mut ours = Flat::new(Style {
            cols: count as u8,
            tracks: all,
            width: Length::Fixed(w),
            gap,
            row_gap: Some(row_gap),
            align: how,
            justify_items: items.unwrap_or(SelfAlign::Auto),
            dense,
            ..Style::DEFAULT
        });
        let mut taffy: t::TaffyTree<()> = t::TaffyTree::new();
        let len = t::LengthPercentage::from_length;
        let css = |p: SelfAlign| match p {
            SelfAlign::Center => t::AlignItems::CENTER,
            SelfAlign::End => t::AlignItems::END,
            SelfAlign::Stretch => t::AlignItems::STRETCH,
            _ => t::AlignItems::START,
        };
        let mut ids = Vec::new();
        for &(kw, kh, m, span, own, justify) in &kids {
            ours.add(
                Style {
                    width: if own {
                        Length::Fixed(kw)
                    } else {
                        Length::Content
                    },
                    height: Length::Fixed(kh),
                    margin: m,
                    span,
                    justify_self: justify.unwrap_or(SelfAlign::Auto),
                    ..Style::DEFAULT
                },
                Size::new(kw, 0),
            );
            let side = |k: usize| t::LengthPercentageAuto::from_length(m[k] as f32);
            let asked = t::LengthPercentageAuto::from_length(kw as f32);
            ids.push(
                taffy
                    .new_leaf(t::Style {
                        size: t::Size {
                            width: if own {
                                t::Dimension::from_length(kw as f32)
                            } else {
                                t::Dimension::AUTO
                            },
                            height: t::Dimension::from_length(kh as f32),
                        },
                        min_size: t::Size {
                            width: if own {
                                t::LengthPercentageAuto::AUTO
                            } else {
                                asked
                            },
                            height: t::LengthPercentageAuto::AUTO,
                        },
                        justify_self: justify.map(css),
                        margin: t::Rect {
                            left: side(0),
                            top: side(1),
                            right: side(2),
                            bottom: side(3),
                        },
                        grid_column: t::span(u16::from(span)),
                        ..Default::default()
                    })
                    .unwrap(),
            );
        }
        let cols: Vec<t::GridTemplateComponent<String>> = tracks
            .iter()
            .map(|k| match k.size() {
                TrackSize::Fixed(p) => t::length(f32::from(p)),
                // `minmax(0, fr)`: a fill may be narrower than its content, as in our flex.
                TrackSize::Fill(f) => t::minmax(t::length(0.0), t::fr(f32::from(f))),
                _ => t::auto(),
            })
            .collect();
        let root = taffy
            .new_with_children(
                t::Style {
                    display: t::Display::Grid,
                    size: t::Size {
                        width: t::Dimension::from_length(w as f32),
                        height: t::Dimension::AUTO,
                    },
                    grid_template_columns: cols,
                    gap: t::Size {
                        width: len(gap as f32),
                        height: len(row_gap as f32),
                    },
                    justify_items: items.map_or_else(t::AlignItems::default, css),
                    grid_auto_flow: if dense {
                        t::GridAutoFlow::RowDense
                    } else {
                        t::GridAutoFlow::Row
                    },
                    align_items: css_align(how),
                    ..Default::default()
                },
                &ids,
            )
            .unwrap();
        taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
        let (a, b) = (ours.run(), read(&taffy, &ids));
        let (bucket, delta) = grid_comparison(&kids, &a, &b, items);
        if delta > worst_delta {
            worst_delta = delta;
            worst = format!("#{n}: bucket {bucket:?}, ours {a:?}, taffy {b:?}");
        }
        match bucket {
            GridBucket::Exact => exact += 1,
            GridBucket::WithinOne => within_one += 1,
            GridBucket::OverflowPolicy => overflow += 1,
            GridBucket::ZeroWidthPosition => zero_position += 1,
            GridBucket::ToleratedRounding => rounding += 1,
            GridBucket::Failure => {}
        }
        if bucket == GridBucket::Failure {
            if bad == 0 || delta > worst_failure_delta {
                worst_failure_delta = delta;
                worst_failure = format!(
                    "#{n}: delta {delta}, w {w} gap {gap}/{row_gap} {how:?} items {items:?} dense {dense}\ntracks {:?}\nkids  {kids:?}\nours  {a:?}\ntaffy {b:?}",
                    tracks.iter().map(|k| k.size()).collect::<Vec<_>>()
                );
            }
            if bad == 0 {
                first = format!(
                    "#{n}: w {w} gap {gap}/{row_gap} {how:?} items {items:?} dense {dense}\ntracks {:?}\nkids  {kids:?}\nours  {a:?}\ntaffy {b:?}",
                    tracks.iter().map(|k| k.size()).collect::<Vec<_>>()
                );
            }
            bad += 1;
        }
    }
    assert_eq!(
        exact + within_one + overflow + zero_position + rounding + bad,
        cases
    );
    eprintln!(
        "grid buckets (disjoint, seed {seed}, cases {cases}): exact={exact} within_one_nonexact={within_one} overflow_policy={overflow} zero_width_position={zero_position} tolerated_rounding={rounding} failure={bad}; max_component_delta={worst_delta}; worst={worst}; worst_failure={worst_failure}"
    );
    // Known, as in `fusuma-ui`'s oracle: about 1 in 50 000 grids with several auto columns and children over two or more of them,
    // where CSS sizes the tracks in more steps than we do, so a column can differ by a pixel or two.
    assert!(
        bad <= 5 * cases / 20_000,
        "{bad} of {cases} differ (seed {seed}); the first:\n{first}"
    );
}

#[test]
fn regression_twenty_equal_columns_without_spans_match_taffy() {
    let mut ours = Flat::new(Style {
        cols: 20,
        width: Length::Fixed(200),
        rows: Track::fixed(10),
        align: CrossAlign::Stretch,
        ..Style::DEFAULT
    });
    let mut taffy: t::TaffyTree<()> = t::TaffyTree::new();
    let mut ids = Vec::new();
    for _ in 0..40 {
        ours.add(Style::DEFAULT, Size::default());
        ids.push(taffy.new_leaf(t::Style::default()).unwrap());
    }
    let root = taffy
        .new_with_children(
            t::Style {
                display: t::Display::Grid,
                size: t::Size {
                    width: t::Dimension::from_length(200.0),
                    height: t::Dimension::AUTO,
                },
                grid_template_columns: vec![t::fr(1.0); 20],
                grid_auto_rows: vec![t::length(10.0)],
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    let rects = ours.run();
    assert_eq!(rects[19], Rect::new(190, 0, 10, 10));
    assert_eq!(rects, read(&taffy, &ids));
}

#[test]
fn regression_last_tracked_column_span_matches_taffy() {
    let mut ours = Flat::new(Style {
        cols: 20,
        width: Length::Fixed(200),
        rows: Track::fixed(10),
        align: CrossAlign::Stretch,
        ..Style::DEFAULT
    });
    let mut taffy: t::TaffyTree<()> = t::TaffyTree::new();
    let mut ids = Vec::new();
    for i in 0..40 {
        let rows = if i == 15 { 2 } else { 1 };
        ours.add(
            Style {
                row_span: rows,
                ..Style::DEFAULT
            },
            Size::default(),
        );
        ids.push(
            taffy
                .new_leaf(t::Style {
                    grid_row: t::span(u16::from(rows)),
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                display: t::Display::Grid,
                size: t::Size {
                    width: t::Dimension::from_length(200.0),
                    height: t::Dimension::AUTO,
                },
                grid_template_columns: vec![t::fr(1.0); 20],
                grid_auto_rows: vec![t::length(10.0)],
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    let rects = ours.run();
    assert_eq!(rects[15], Rect::new(150, 0, 10, 20));
    assert_eq!(rects, read(&taffy, &ids));
}

#[test]
fn regression_span_in_column_seventeen_is_one_row_without_overlap() {
    let mut ours = Flat::new(Style {
        cols: 20,
        width: Length::Fixed(200),
        rows: Track::fixed(10),
        align: CrossAlign::Stretch,
        ..Style::DEFAULT
    });
    for i in 0..40 {
        ours.add(
            Style {
                row_span: if i == 17 { 2 } else { 1 },
                ..Style::DEFAULT
            },
            Size::default(),
        );
    }
    let rects = ours.run();
    assert_eq!(rects[17], Rect::new(170, 0, 10, 10));
    assert_eq!(rects[37], Rect::new(170, 10, 10, 10));
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            assert!(
                a.x + a.w as i32 <= b.x
                    || b.x + b.w as i32 <= a.x
                    || a.y + a.h as i32 <= b.y
                    || b.y + b.h as i32 <= a.y,
                "overlap {a:?} {b:?}"
            );
        }
    }
}

#[test]
fn regression_wide_grid_row_span_agrees_with_taffy() {
    let mut ours = Flat::new(Style {
        cols: 10,
        width: Length::Fixed(100),
        rows: Track::fixed(10),
        ..Style::DEFAULT
    });
    let mut taffy: t::TaffyTree<()> = t::TaffyTree::new();
    let mut ids = Vec::new();
    for i in 0..20 {
        let rows = if i == 8 { 2 } else { 1 };
        ours.add(
            Style {
                row_span: rows,
                height: Length::Fixed(10),
                ..Style::DEFAULT
            },
            Size::default(),
        );
        ids.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::AUTO,
                        height: t::Dimension::from_length(10.0),
                    },
                    grid_row: t::span(u16::from(rows)),
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                display: t::Display::Grid,
                size: t::Size {
                    width: t::Dimension::from_length(100.0),
                    height: t::Dimension::AUTO,
                },
                grid_template_columns: vec![t::fr(1.0); 10],
                grid_auto_rows: vec![t::length(10.0)],
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run(), read(&taffy, &ids));
}

#[test]
fn grid_style_tracks_row_spans_through_column_fifteen() {
    for columns in [16, 17] {
        let mut ours = Flat::new(Style {
            cols: columns,
            width: Length::Fixed(160),
            rows: Track::fixed(10),
            ..Style::DEFAULT
        });
        for i in 0..32 {
            ours.add(
                Style {
                    row_span: if i == 15 { 2 } else { 1 },
                    height: Length::Fixed(10),
                    ..Style::DEFAULT
                },
                Size::default(),
            );
        }
        let rects = ours.run();
        let cell = 160 / u32::from(columns);
        assert_eq!(rects[15], Rect::new((15 * cell) as i32, 0, cell, 10));
        if columns == 16 {
            assert_eq!(rects[30], Rect::new(140, 10, 10, 10));
            assert_eq!(rects[31], Rect::new(0, 20, 10, 10));
        } else {
            assert_eq!(rects[31], Rect::new((14 * cell) as i32, 10, cell, 10));
        }
    }
}

#[test]
fn a_stretched_child_over_two_rows_reaches_down_to_the_bottom_of_the_second() {
    let cell = |h: u32| Style {
        height: Length::Fixed(h),
        ..Style::DEFAULT
    };
    let mut grid = Flat::new(Style {
        cols: 2,
        width: Length::Fixed(200),
        gap: 10,
        align: CrossAlign::Stretch,
        ..Style::DEFAULT
    });
    grid.add(
        Style {
            row_span: 2,
            ..Style::DEFAULT
        },
        Size::new(0, 5),
    );
    grid.add(cell(30), Size::default());
    grid.add(cell(40), Size::default());
    let r = grid.run();
    // Rows of 30 and 40 with 10 between: the first child is as tall as both.
    assert_eq!(r[0], Rect::new(0, 0, 95, 80));
    assert_eq!(r[1], Rect::new(105, 0, 95, 30));
    assert_eq!(r[2], Rect::new(105, 40, 95, 40));
}

#[test]
fn regression_column_wrap_matches_taffy() {
    let mut ours = Flat::new(Style {
        axis: tsubo::Axis::Column,
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut children = Vec::new();
    for _ in 0..3 {
        ours.add(
            Style {
                width: Length::Fixed(20),
                height: Length::Fixed(40),
                ..Style::DEFAULT
            },
            Size::default(),
        );
        children.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::length(20.0),
                        height: t::Dimension::length(40.0),
                    },
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                size: t::Size {
                    width: t::Dimension::length(100.0),
                    height: t::Dimension::length(100.0),
                },
                flex_direction: t::FlexDirection::Column,
                flex_wrap: t::FlexWrap::Wrap,
                align_items: t::AlignItems::START,
                align_content: t::AlignContent::START,
                ..Default::default()
            },
            &children,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run(), read(&taffy, &children));
}

#[test]
fn regression_legacy_wrap_ignores_column_axis() {
    let mut tree = Flat::new(Style {
        axis: tsubo::Axis::Column,
        wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        ..Style::DEFAULT
    });
    for _ in 0..3 {
        tree.add(
            Style {
                width: Length::Fixed(20),
                height: Length::Fixed(40),
                ..Style::DEFAULT
            },
            Size::default(),
        );
    }
    assert_eq!(
        tree.run(),
        [
            Rect::new(0, 0, 20, 40),
            Rect::new(20, 0, 20, 40),
            Rect::new(40, 0, 20, 40),
        ]
    );
}

#[test]
fn regression_column_wrap_margins_and_justify_match_taffy() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        gap: 5,
        row_gap: Some(7),
        justify: Justify::Center,
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut children = Vec::new();
    for _ in 0..3 {
        ours.add(
            Style {
                width: Length::Fixed(20),
                height: Length::Fixed(40),
                margin: [3, 2, 4, 1],
                ..Style::DEFAULT
            },
            Size::default(),
        );
        children.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::length(20.0),
                        height: t::Dimension::length(40.0),
                    },
                    margin: t::Rect {
                        left: t::LengthPercentageAuto::length(3.0),
                        right: t::LengthPercentageAuto::length(4.0),
                        top: t::LengthPercentageAuto::length(2.0),
                        bottom: t::LengthPercentageAuto::length(1.0),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                size: t::Size {
                    width: t::Dimension::length(100.0),
                    height: t::Dimension::length(100.0),
                },
                flex_direction: t::FlexDirection::Column,
                flex_wrap: t::FlexWrap::Wrap,
                gap: t::Size {
                    width: t::LengthPercentage::length(7.0),
                    height: t::LengthPercentage::length(5.0),
                },
                align_items: t::AlignItems::START,
                align_content: t::AlignContent::START,
                justify_content: t::JustifyContent::CENTER,
                ..Default::default()
            },
            &children,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run(), read(&taffy, &children));
}

#[test]
fn regression_column_wrap_flex_growth_matches_taffy() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut children = Vec::new();
    for _ in 0..4 {
        ours.add(
            Style {
                width: Length::Fixed(20),
                height: Length::Fill(1),
                basis: 40,
                ..Style::DEFAULT
            },
            Size::default(),
        );
        children.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::length(20.0),
                        height: t::Dimension::AUTO,
                    },
                    flex_basis: t::Dimension::length(40.0),
                    flex_grow: 1.0,
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                size: t::Size {
                    width: t::Dimension::length(100.0),
                    height: t::Dimension::length(100.0),
                },
                flex_direction: t::FlexDirection::Column,
                flex_wrap: t::FlexWrap::Wrap,
                align_items: t::AlignItems::START,
                align_content: t::AlignContent::START,
                ..Default::default()
            },
            &children,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run(), read(&taffy, &children));
}

#[test]
fn regression_column_wrap_keeps_fixed_cross_size_when_stretched() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        align: CrossAlign::Stretch,
        ..Style::DEFAULT
    });
    for w in [20, 40] {
        ours.add(
            Style {
                width: Length::Fixed(w),
                height: Length::Fixed(40),
                ..Style::DEFAULT
            },
            Size::default(),
        );
    }
    let rects = ours.run();
    assert_eq!((rects[0].w, rects[1].w), (20, 40));
}

#[test]
fn regression_column_wrapped_percent_height_resolves_with_auto_margin() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        ..Style::DEFAULT
    });
    ours.add(
        Style {
            width: Length::Fixed(20),
            height: Length::Percent(50),
            auto_margin: [false, true, false, false],
            ..Style::DEFAULT
        },
        Size::default(),
    );
    assert_eq!(ours.run()[0].h, 50);
}

/// Definite wrapped column percentage heights match Chrome and Taffy.
#[test]
fn column_wrap_percent_height_fixed_parent_matches_taffy() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        ..Style::DEFAULT
    });
    let mut taffy = t::TaffyTree::<()>::new();
    let mut children = Vec::new();
    for _ in 0..2 {
        ours.add(
            Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..Style::DEFAULT
            },
            Size::default(),
        );
        children.push(
            taffy
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::length(20.0),
                        height: t::Dimension::percent(0.5),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = taffy
        .new_with_children(
            t::Style {
                size: t::Size {
                    width: t::Dimension::length(100.0),
                    height: t::Dimension::length(100.0),
                },
                flex_direction: t::FlexDirection::Column,
                flex_wrap: t::FlexWrap::Wrap,
                align_items: t::AlignItems::START,
                align_content: t::AlignContent::START,
                ..Default::default()
            },
            &children,
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(
        ours.run(),
        [Rect::new(0, 0, 20, 50), Rect::new(0, 50, 20, 50)]
    );
    assert_eq!(
        read(&taffy, &children),
        [Rect::new(0, 0, 20, 50), Rect::new(0, 50, 20, 50),]
    );
}

#[test]
fn column_wrap_percent_height_inner_box_bounds_and_wrap() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        padding: [0, 10, 0, 10],
        ..Style::DEFAULT
    });
    for _ in 0..2 {
        ours.add(
            Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                margin: [0, 2, 0, 2],
                min: Size::new(0, 45),
                ..Style::DEFAULT
            },
            Size::default(),
        );
    }
    assert_eq!(
        ours.run(),
        [Rect::new(0, 12, 20, 45), Rect::new(20, 12, 20, 45)]
    );
}

#[test]
fn column_wrap_percent_height_respects_shrink_and_fill_basis() {
    let root = Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        padding: [0, 10, 0, 10],
        ..Style::DEFAULT
    };
    let mut shrink = Flat::new(root);
    shrink.add(
        Style {
            width: Length::Fixed(20),
            height: Length::Percent(150),
            shrink: 1,
            ..Style::DEFAULT
        },
        Size::default(),
    );
    assert_eq!(shrink.run(), [Rect::new(0, 10, 20, 80)]);

    let mut fill = Flat::new(root);
    fill.add(
        Style {
            width: Length::Fixed(20),
            height: Length::Percent(30),
            ..Style::DEFAULT
        },
        Size::default(),
    );
    fill.add(
        Style {
            width: Length::Fixed(20),
            height: Length::Fill(1),
            basis: 20,
            ..Style::DEFAULT
        },
        Size::default(),
    );
    assert_eq!(
        fill.run(),
        [Rect::new(0, 10, 20, 24), Rect::new(0, 34, 20, 56)]
    );
}

#[test]
fn column_wrap_percent_height_does_not_resolve_from_finite_maximum() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Content,
        max: Size::new(u32::MAX, 100),
        ..Style::DEFAULT
    });
    for _ in 0..2 {
        ours.add(
            Style {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..Style::DEFAULT
            },
            Size::default(),
        );
    }
    assert_eq!(ours.run(), [Rect::new(0, 0, 20, 0); 2]);
}

#[test]
fn regression_column_wrap_keeps_cross_size_with_max_bound() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        align: CrossAlign::Stretch,
        ..Style::DEFAULT
    });
    ours.add(
        Style {
            width: Length::Fixed(40),
            height: Length::Fixed(20),
            max: Size::new(20, u32::MAX),
            ..Style::DEFAULT
        },
        Size::default(),
    );
    assert_eq!(ours.run()[0].w, 20);
}

#[test]
fn regression_column_wrap_cross_percent_matches_taffy() {
    let mut ours = Flat::new(Style {
        wrap: true,
        column_wrap: true,
        width: Length::Fixed(100),
        height: Length::Fixed(100),
        ..Style::DEFAULT
    });
    ours.add(
        Style {
            width: Length::Percent(50),
            height: Length::Fixed(40),
            ..Style::DEFAULT
        },
        Size::default(),
    );
    let mut taffy = t::TaffyTree::<()>::new();
    let child = taffy
        .new_leaf(t::Style {
            size: t::Size {
                width: t::Dimension::percent(0.5),
                height: t::Dimension::length(40.0),
            },
            ..Default::default()
        })
        .unwrap();
    let root = taffy
        .new_with_children(
            t::Style {
                size: t::Size {
                    width: t::Dimension::length(100.0),
                    height: t::Dimension::length(100.0),
                },
                flex_direction: t::FlexDirection::Column,
                flex_wrap: t::FlexWrap::Wrap,
                align_items: t::AlignItems::START,
                align_content: t::AlignContent::START,
                ..Default::default()
            },
            &[child],
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(ours.run(), read(&taffy, &[child]));
}

#[test]
fn regression_column_cross_percent_and_content_stretch() {
    for (width, expected) in [
        (Length::Fixed(100), [50, 90, 90]),
        (Length::Content, [90, 90, 90]),
    ] {
        let mut ours = Flat::new(Style {
            wrap: true,
            column_wrap: true,
            width,
            height: Length::Fixed(100),
            align: CrossAlign::Stretch,
            ..Style::DEFAULT
        });
        for w in [Length::Percent(50), Length::Content, Length::Fixed(90)] {
            ours.add(
                Style {
                    width: w,
                    height: Length::Fixed(20),
                    ..Style::DEFAULT
                },
                Size::default(),
            );
        }
        let rects = ours.run();
        assert_eq!([rects[0].w, rects[1].w, rects[2].w], expected, "{width:?}");
    }
}
