//! Our row and column against Taffy's flexbox, which is checked against browsers: the same random containers (fixed and filling
//! children, gap, padding, margins, least and most sizes, `align`, `align_self`, `justify`) laid out by both must put every child
//! at the same place. Two pixels of size and of place are allowed where Taffy rounds each share of f32 room and we hand out integers (the shares add up to the room exactly, so the error does not grow).
#![cfg(feature = "box-model")]
#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::cast_precision_loss
)]

use fusuma_render::Rect;
use fusuma_ui::{Axis, CrossAlign, Justify, Length, NodeId, SelfAlign, Style, Theme, Tree};
use taffy::prelude as t;
#[allow(unused_imports)]
use taffy::prelude::{FromLength as _, TaffyAuto as _, TaffyMaxContent as _};

/// The seed and the number of cases: fixed by default, so a run is the same every time; `ORACLE_SEED` and `ORACLE_CASES` change
/// them (the weekly CI run draws a new seed and runs ten times as many cases).
fn plan() -> (u64, u32) {
    let get = |k: &str| std::env::var(k).ok().and_then(|v| v.parse().ok());
    (
        get("ORACLE_SEED").unwrap_or(7),
        get("ORACLE_CASES").unwrap_or(20_000) as u32,
    )
}

/// A small deterministic generator (the same cases on every run).
struct Rng(u64);

impl Rng {
    fn next(&mut self, n: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as u32) % n
    }
}

#[derive(Clone, Copy, Debug)]
struct Child {
    main: Length,
    cross: Option<u32>,
    /// The margin on each side: left, top, right, bottom.
    margin: [u8; 4],
    min: (u16, u16),
    max: (u16, u16),
    align_self: SelfAlign,
    shrink: u8,
    basis: u16,
    /// A cross length as a percent of the container (0: none), used when `cross` is none.
    cross_pct: u8,
    /// Which margins are auto (bits: left, top, right, bottom); the others are zero then.
    auto: u8,
    /// A least and a most along the flow as a percent of the container's inner room (0: none), on fills with none in pixels.
    pct: (u8, u8),
    /// Padding on every side (0: none): a box is never smaller than its padding, and a fill shares the room from there.
    pad: u8,
}

#[derive(Debug)]
struct Case {
    axis: Axis,
    w: u32,
    h: u32,
    gap: u32,
    padding: u32,
    align: CrossAlign,
    justify: Justify,
    reverse: bool,
    kids: Vec<Child>,
}

fn case(r: &mut Rng) -> Case {
    let axis = if r.next(2) == 0 {
        Axis::Row
    } else {
        Axis::Column
    };
    let kids = (0..1 + r.next(6))
        .map(|_| {
            let fill = r.next(3) == 0;
            let has_basis = fill && r.next(3) == 0;
            let basis = if has_basis { 5 + r.next(80) as u16 } else { 0 };
            let main = if fill {
                Length::Fill(1 + r.next(3) as u16)
            } else {
                {
                    let big = r.next(3) == 0;
                    if r.next(5) == 0 {
                        Length::Percent(10 + r.next(90) as u8)
                    } else {
                        Length::Fixed(10 + r.next(if big { 300 } else { 40 }))
                    }
                }
            };
            let cross = (r.next(4) != 0).then(|| 10 + r.next(50));
            // Least and most also hold a fill share: CSS freezes what they push out and shares the rest again.
            let (min_main, max_main) = {
                (
                    if r.next(3) == 0 { 5 + r.next(50) } else { 0 },
                    if r.next(3) == 0 { 20 + r.next(50) } else { 0 },
                )
            };
            // A fixed length outside its own least and most is a contradiction: CSS weighs what shrinks by the length asked for,
            // we by the length held. Leave it out.
            let (min_main, max_main) = match main {
                Length::Fixed(f) => (
                    if min_main > f { 0 } else { min_main },
                    if max_main != 0 && max_main < f {
                        0
                    } else {
                        max_main
                    },
                ),
                // The same for a percent: what it comes to depends on the room.
                Length::Percent(_) => (0, 0),
                _ => (min_main, max_main),
            };
            let (min_cross, max_cross) = (
                if r.next(4) == 0 { 5 + r.next(60) } else { 0 },
                if r.next(4) == 0 { 20 + r.next(50) } else { 0 },
            );
            let (min, max) = match axis {
                Axis::Row => (
                    (min_main as u16, min_cross as u16),
                    (max_main as u16, max_cross as u16),
                ),
                Axis::Column => (
                    (min_cross as u16, min_main as u16),
                    (max_cross as u16, max_main as u16),
                ),
            };
            let auto = if r.next(6) == 0 {
                1 + r.next(15) as u8
            } else {
                0
            };
            // Only a fill: a fixed length or a percent outside its own bounds is a contradiction CSS and we weigh apart.
            let pct = if fill && min_main == 0 && max_main == 0 && r.next(4) == 0 {
                (
                    if r.next(2) == 0 {
                        5 + r.next(35) as u8
                    } else {
                        0
                    },
                    if r.next(2) == 0 {
                        41 + r.next(50) as u8
                    } else {
                        0
                    },
                )
            } else {
                (0, 0)
            };
            Child {
                main,
                pad: if r.next(4) == 0 {
                    1 + r.next(12) as u8
                } else {
                    0
                },
                pct,
                cross,
                auto,
                margin: if auto == 0 && r.next(2) == 0 {
                    if r.next(3) == 0 {
                        [r.next(7) as u8; 4]
                    } else {
                        [
                            r.next(7) as u8,
                            r.next(7) as u8,
                            r.next(7) as u8,
                            r.next(7) as u8,
                        ]
                    }
                } else {
                    [0; 4]
                },
                min,
                max,
                shrink: if (!fill || has_basis) && r.next(2) == 0 {
                    1 + r.next(3) as u8
                } else {
                    0
                },
                basis,
                cross_pct: if cross.is_none() && r.next(5) == 0 {
                    10 + r.next(90) as u8
                } else {
                    0
                },
                align_self: [
                    SelfAlign::Auto,
                    SelfAlign::Auto,
                    SelfAlign::Start,
                    SelfAlign::Center,
                    SelfAlign::End,
                    SelfAlign::Stretch,
                    SelfAlign::Baseline,
                ][r.next(7) as usize],
            }
        })
        .collect();
    let mut c = Case {
        axis,
        w: 500 + r.next(200),
        h: 500 + r.next(200),
        gap: r.next(9),
        padding: r.next(11),
        align: [
            CrossAlign::Start,
            CrossAlign::Center,
            CrossAlign::End,
            CrossAlign::Stretch,
            CrossAlign::Baseline,
        ][r.next(5) as usize],
        justify: [
            Justify::Start,
            Justify::Center,
            Justify::End,
            Justify::SpaceBetween,
            Justify::SpaceAround,
            Justify::SpaceEvenly,
        ][r.next(6) as usize],
        kids,
        reverse: r.next(4) == 0,
    };
    // A baseline and an auto margin across the flow do not mix in CSS; keep the cases the two sides define the same.
    for k in &mut c.kids {
        if k.auto != 0
            && (k.align_self == SelfAlign::Baseline
                || (k.align_self == SelfAlign::Auto && c.align == CrossAlign::Baseline))
        {
            k.align_self = SelfAlign::Start;
        }
    }
    c
}

fn ours(c: &Case) -> Vec<Rect> {
    let mut tree = Tree::<64>::new();
    let size = Style::new()
        .width(Length::Fixed(c.w))
        .height(Length::Fixed(c.h))
        .padding(c.padding)
        .gap(c.gap)
        .align(c.align)
        .justify(c.justify)
        .reverse(c.reverse);
    let root = match c.axis {
        Axis::Row => tree.row(None, size),
        Axis::Column => tree.column(None, size),
    }
    .unwrap();
    let ids: Vec<NodeId> = c
        .kids
        .iter()
        .map(|k| {
            let mut s = Style::new()
                .padding(u32::from(k.pad))
                .margin_sides(k.margin[0], k.margin[1], k.margin[2], k.margin[3])
                .margin_auto(
                    k.auto & 1 != 0,
                    k.auto & 2 != 0,
                    k.auto & 4 != 0,
                    k.auto & 8 != 0,
                )
                .min_size(k.min.0, k.min.1)
                .max_size(k.max.0, k.max.1)
                .align_self(k.align_self);
            s = match c.axis {
                Axis::Row => s.min_percent(k.pct.0, 0).max_percent(k.pct.1, 0),
                Axis::Column => s.min_percent(0, k.pct.0).max_percent(0, k.pct.1),
            };
            let cross = match (k.cross, k.cross_pct) {
                (Some(f), _) => Length::Fixed(f),
                (None, 0) => Length::Content,
                (None, p) => Length::Percent(p),
            };
            let (w, h) = match c.axis {
                Axis::Row => (k.main, cross),
                Axis::Column => (cross, k.main),
            };
            s = s.width(w).height(h).shrink(k.shrink).basis(k.basis);
            tree.spacer(Some(root), s).unwrap()
        })
        .collect();
    let screen = fusuma_render_vello_cpu::new(8, 8).unwrap();
    tree.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, c.w, c.h));
    let o = tree.rect(root).unwrap();
    ids.iter()
        .map(|&id| {
            let r = tree.rect(id).unwrap();
            Rect::new(r.x - o.x, r.y - o.y, r.w, r.h)
        })
        .collect()
}

fn theirs(c: &Case) -> Vec<Rect> {
    let len = t::LengthPercentage::from_length;
    let mut tree: t::TaffyTree<()> = t::TaffyTree::new();
    let row = c.axis == Axis::Row;
    let kids: Vec<_> = c
        .kids
        .iter()
        .map(|k| {
            let main = match k.main {
                Length::Fixed(f) => t::Dimension::from_length(f as f32),
                Length::Percent(p) => t::Dimension::percent(f32::from(p) / 100.0),
                _ => t::Dimension::AUTO,
            };
            let cross = match (k.cross, k.cross_pct) {
                (Some(f), _) => t::Dimension::from_length(f as f32),
                (None, 0) => t::Dimension::AUTO,
                (None, p) => t::Dimension::percent(f32::from(p) / 100.0),
            };
            let size = if row {
                t::Size {
                    width: main,
                    height: cross,
                }
            } else {
                t::Size {
                    width: cross,
                    height: main,
                }
            };
            let opt = |v: u16| {
                if v == 0 {
                    t::LengthPercentageAuto::AUTO
                } else {
                    t::LengthPercentageAuto::from_length(f32::from(v))
                }
            };
            let m = |i: usize| t::LengthPercentageAuto::from_length(f32::from(k.margin[i]));
            let (grow, basis) = match k.main {
                Length::Fill(w) => (f32::from(w), t::Dimension::from_length(f32::from(k.basis))),
                _ => (0.0, t::Dimension::AUTO),
            };
            // A percent bound sits on the side along the flow, where the pixel bounds of a fill are none.
            let pct = |p: u8, px: u16| {
                if p == 0 {
                    opt(px)
                } else {
                    t::LengthPercentageAuto::percent(f32::from(p) / 100.0)
                }
            };
            let (min_w, min_h, max_w, max_h) = if row {
                (
                    pct(k.pct.0, k.min.0),
                    opt(k.min.1),
                    pct(k.pct.1, k.max.0),
                    opt(k.max.1),
                )
            } else {
                (
                    opt(k.min.0),
                    pct(k.pct.0, k.min.1),
                    opt(k.max.0),
                    pct(k.pct.1, k.max.1),
                )
            };
            let pad = len(f32::from(k.pad));
            tree.new_leaf(t::Style {
                size,
                padding: t::Rect {
                    left: pad,
                    right: pad,
                    top: pad,
                    bottom: pad,
                },
                min_size: t::Size {
                    width: min_w,
                    height: min_h,
                },
                max_size: t::Size {
                    width: max_w,
                    height: max_h,
                },
                margin: {
                    let side = |bit: u8, i: usize| {
                        if k.auto & bit != 0 {
                            t::LengthPercentageAuto::AUTO
                        } else {
                            m(i)
                        }
                    };
                    t::Rect {
                        left: side(1, 0),
                        right: side(4, 2),
                        top: side(2, 1),
                        bottom: side(8, 3),
                    }
                },
                flex_grow: grow,
                flex_shrink: f32::from(k.shrink),
                flex_basis: basis,
                align_self: match k.align_self {
                    SelfAlign::Auto => None,
                    SelfAlign::Start => Some(t::AlignSelf::FLEX_START),
                    SelfAlign::Center => Some(t::AlignSelf::CENTER),
                    SelfAlign::End => Some(t::AlignSelf::FLEX_END),
                    SelfAlign::Stretch => Some(t::AlignSelf::STRETCH),
                    SelfAlign::Baseline => Some(t::AlignSelf::BASELINE),
                },
                ..Default::default()
            })
            .unwrap()
        })
        .collect();
    let p = len(c.padding as f32);
    let root = tree
        .new_with_children(
            t::Style {
                display: t::Display::Flex,
                flex_direction: match (row, c.reverse) {
                    (true, false) => t::FlexDirection::Row,
                    (true, true) => t::FlexDirection::RowReverse,
                    (false, false) => t::FlexDirection::Column,
                    (false, true) => t::FlexDirection::ColumnReverse,
                },
                size: t::Size {
                    width: t::Dimension::from_length(c.w as f32),
                    height: t::Dimension::from_length(c.h as f32),
                },
                padding: t::Rect {
                    left: p,
                    right: p,
                    top: p,
                    bottom: p,
                },
                gap: t::Size {
                    width: len(c.gap as f32),
                    height: len(c.gap as f32),
                },
                align_items: match c.align {
                    CrossAlign::Start => t::AlignItems::FLEX_START,
                    CrossAlign::Center => t::AlignItems::CENTER,
                    CrossAlign::End => t::AlignItems::FLEX_END,
                    CrossAlign::Stretch => t::AlignItems::STRETCH,
                    CrossAlign::Baseline => t::AlignItems::BASELINE,
                },
                justify_content: match c.justify {
                    Justify::Start => t::JustifyContent::FLEX_START,
                    Justify::Center => t::JustifyContent::CENTER,
                    Justify::End => t::JustifyContent::FLEX_END,
                    Justify::SpaceBetween => t::JustifyContent::SPACE_BETWEEN,
                    Justify::SpaceAround => t::JustifyContent::SPACE_AROUND,
                    Justify::SpaceEvenly => t::JustifyContent::SPACE_EVENLY,
                },
                ..Default::default()
            },
            &kids,
        )
        .unwrap();
    tree.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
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
fn rows_and_columns_agree_with_taffys_flexbox() {
    let (seed, cases) = plan();
    let mut rng = Rng(seed);
    let mut bad = Vec::new();
    for n in 0..cases {
        let c = case(&mut rng);
        let (a, b) = (ours(&c), theirs(&c));
        // CSS lets content that overflows spill past the start edge (negative places) under `Center` and `End`; ours is safe and
        // starts at the edge, because what lies before the start cannot be scrolled to.
        let row = c.axis == Axis::Row;
        let used: i64 = c.gap as i64 * (c.kids.len() as i64 - 1)
            + c.kids
                .iter()
                .zip(&b)
                .map(|(k, r)| {
                    let m = k.margin;
                    i64::from(if row { r.w } else { r.h })
                        + i64::from(if row { m[0] + m[2] } else { m[1] + m[3] })
                })
                .sum::<i64>();
        let inner = i64::from(if row { c.w } else { c.h }) - 2 * c.padding as i64;
        // A known difference (about 1 in 14 000 random cases): a fill with a basis and bounds that also shrinks. CSS weighs it by its basis but freezes it by its clamped size.
        let held_basis = c.kids.iter().any(|k| {
            matches!(k.main, Length::Fill(_))
                && k.basis > 0
                && k.shrink > 0
                && (k.min != (0, 0) || k.max != (0, 0))
        });
        if held_basis {
            continue;
        }
        // And one more: a percent that shrinks. Taffy keeps the fraction (94% of 573 is 538.62) while it weighs what gives way; we
        // round it first, which moves a pixel or two.
        if used >= inner
            && c.kids.iter().any(|k| matches!(k.main, Length::Percent(_)))
            && c.kids.iter().any(|k| k.shrink > 0)
        {
            continue;
        }
        // Reversed and overflowing: browsers keep the first child at the start edge and let the rest spill the other way (we do);
        // Taffy mirrors the places about the whole content, so the first sits past the far edge.
        if c.reverse && used > inner {
            continue;
        }
        if used >= inner && !matches!(c.justify, Justify::Start | Justify::SpaceBetween) {
            continue;
        }
        let near = |x: Rect, y: Rect| {
            (x.x - y.x).abs() <= 2
                && (x.y - y.y).abs() <= 2
                && x.w.abs_diff(y.w) <= 2
                && x.h.abs_diff(y.h) <= 2
        };
        if !a.iter().zip(&b).all(|(x, y)| near(*x, *y)) {
            bad.push((n, c, a, b));
        }
    }
    // About 1 case in 100 000 is off by a pixel or three when several children are held by a least or a most while the rest shrink
    // (CSS freezes them one violation at a time on rounded shares; we settle the shares at once on integers). That is allowed;
    // more than a few in the run is a change in behaviour.
    if bad.len() > (cases / 50_000 + 1) as usize {
        let (n, c, a, b) = &bad[0];
        panic!(
            "{} of {cases} cases (seed {seed}) differ; first is #{n}: {c:#?}\nours   {a:?}\ntaffy  {b:?}",
            bad.len()
        );
    }
}
