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
use tsubo::{CrossAlign, Length, Rect, SelfAlign, Size, Track, TrackSize};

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

#[test]
fn grids_agree_with_taffys_css_grid() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let (mut bad, mut first) = (0u32, String::new());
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
        let same = kids.iter().zip(a.iter().zip(&b)).all(|(k, (a, b))| {
            // A child wider than its cell: ours is narrowed to the cell, CSS lets it spill (past both edges for `center`), so only
            // where it starts is compared, and not at all when it is placed in the middle or at the end.
            let narrowed = a.w < b.w && b.w >= k.0;
            let none = a.w == 0 && b.w == 0;
            let at = none
                || narrowed && matches!(k.5.or(items), Some(SelfAlign::Center | SelfAlign::End));
            (narrowed || a.w.abs_diff(b.w) <= 1)
                && (at || (a.x - b.x).abs() <= 2)
                && (a.y - b.y).abs() <= 1
                && a.h.abs_diff(b.h) <= 1
        });
        if !same {
            if bad == 0 {
                first = format!(
                    "#{n}: w {w} gap {gap}/{row_gap} {how:?} items {items:?} dense {dense}\ntracks {:?}\nkids  {kids:?}\nours  {a:?}\ntaffy {b:?}",
                    tracks.iter().map(|k| k.size()).collect::<Vec<_>>()
                );
            }
            bad += 1;
        }
    }
    eprintln!("{bad} of {cases} grids differ (seed {seed})");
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
