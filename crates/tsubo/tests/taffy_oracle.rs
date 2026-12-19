//! `tsubo::tree` against Taffy's flexbox (which is checked against browsers): the same random trees of nested rows and columns
//! laid out by both must put every box at the same place inside its parent. Two pixels are allowed where Taffy rounds shares of
//! `f32` room and we hand out integers. Taffy is a dev-dependency: the crate itself depends on nothing.
#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use taffy::prelude as t;
use taffy::prelude::{FromLength as _, TaffyAuto as _, TaffyMaxContent as _};
use tsubo::tree::{Nodes, Style, layout};
use tsubo::{Axis, CrossAlign, Justify, Length, Rect, SelfAlign, Size};

/// The seed and the number of cases; `ORACLE_SEED` and `ORACLE_CASES` change them.
fn plan() -> (u64, u32) {
    let get = |k: &str| std::env::var(k).ok().and_then(|v| v.parse().ok());
    (
        get("ORACLE_SEED").unwrap_or(7),
        get("ORACLE_CASES").unwrap_or(5_000) as u32,
    )
}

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

#[derive(Clone, Default)]
struct Node {
    style: Style,
    kids: Vec<usize>,
    next: Option<usize>,
    parent: Option<usize>,
    measured: Size,
    rect: Rect,
}

#[derive(Default)]
struct Tree(Vec<Node>);

impl Nodes for Tree {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
        self.0[id].style
    }
    fn parent(&self, id: usize) -> Option<usize> {
        self.0[id].parent
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        self.0[id].kids.first().copied()
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        self.0[id].next
    }
    fn measured(&self, id: usize) -> Size {
        self.0[id].measured
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.0[id].measured = size;
    }
    fn rect(&self, id: usize) -> Rect {
        self.0[id].rect
    }
    fn set_rect(&mut self, id: usize, rect: Rect) {
        self.0[id].rect = rect;
    }
}

impl Tree {
    fn add(&mut self, parent: Option<usize>, style: Style) -> usize {
        let id = self.0.len();
        self.0.push(Node {
            style,
            parent,
            ..Node::default()
        });
        if let Some(p) = parent {
            if let Some(&last) = self.0[p].kids.last() {
                self.0[last].next = Some(id);
            }
            self.0[p].kids.push(id);
        }
        id
    }
}

/// A box with a length of its own along its parent, or one that fills; `hug` says the parent is as long as its children, so
/// nothing in it may fill or be a percent (what it comes to would depend on the parent, which depends on it).
fn child_style(r: &mut Rng, parent: Axis, hug: bool, leaf: bool) -> Style {
    let fill = !hug && r.next(3) == 0;
    let main = if fill {
        Length::Fill(1 + r.next(3) as u16)
    } else if !hug && r.next(6) == 0 {
        Length::Percent(10 + r.next(40) as u8)
    } else if leaf || r.next(2) == 0 {
        Length::Fixed(10 + r.next(if leaf { 60 } else { 200 }))
    } else {
        Length::Content
    };
    let cross = if r.next(3) != 0 {
        Length::Fixed(10 + r.next(if leaf { 50 } else { 150 }))
    } else {
        Length::Content
    };
    let (lo, hi) = match main {
        Length::Fill(_) => (
            if r.next(3) == 0 { 5 + r.next(50) } else { 0 },
            if r.next(3) == 0 {
                20 + r.next(80)
            } else {
                u32::MAX
            },
        ),
        _ => (0, u32::MAX),
    };
    let auto = if leaf && r.next(6) == 0 {
        r.next(16)
    } else {
        0
    };
    let (width, height, min, max) = match parent {
        Axis::Row => (main, cross, Size::new(lo, 0), Size::new(hi, u32::MAX)),
        Axis::Column => (cross, main, Size::new(0, lo), Size::new(u32::MAX, hi)),
    };
    Style {
        axis: if r.next(2) == 0 {
            Axis::Row
        } else {
            Axis::Column
        },
        width,
        height,
        padding: [r.next(8), r.next(8), r.next(8), r.next(8)],
        gap: r.next(9),
        align: [
            CrossAlign::Start,
            CrossAlign::Center,
            CrossAlign::End,
            CrossAlign::Stretch,
        ][r.next(4) as usize],
        justify: [
            Justify::Start,
            Justify::Center,
            Justify::End,
            Justify::SpaceBetween,
            Justify::SpaceAround,
            Justify::SpaceEvenly,
        ][r.next(6) as usize],
        reverse: r.next(4) == 0,
        align_self: [
            SelfAlign::Auto,
            SelfAlign::Auto,
            SelfAlign::Start,
            SelfAlign::Center,
            SelfAlign::End,
            SelfAlign::Stretch,
        ][r.next(6) as usize],
        margin: if auto == 0 && r.next(2) == 0 {
            if r.next(3) == 0 {
                [r.next(7); 4]
            } else {
                [r.next(7), r.next(7), r.next(7), r.next(7)]
            }
        } else {
            [0; 4]
        },
        auto_margin: [auto & 1 != 0, auto & 2 != 0, auto & 4 != 0, auto & 8 != 0],
        min,
        max,
        shrink: if leaf && !fill && r.next(2) == 0 {
            1 + r.next(3)
        } else {
            0
        },
        basis: if fill && r.next(3) == 0 {
            5 + r.next(60)
        } else {
            0
        },
        ..Style::DEFAULT
    }
}

fn grow(r: &mut Rng, tree: &mut Tree, parent: usize, depth: u32) {
    let ps = tree.0[parent].style;
    let hug = matches!(
        match ps.axis {
            Axis::Row => ps.width,
            Axis::Column => ps.height,
        },
        Length::Content
    );
    for _ in 0..1 + r.next(4) {
        let leaf = depth == 0 || r.next(2) == 0;
        let id = tree.add(Some(parent), child_style(r, ps.axis, hug, leaf));
        if !leaf {
            grow(r, tree, id, depth - 1);
        }
    }
}

fn case(r: &mut Rng) -> Tree {
    let mut tree = Tree::default();
    let root = tree.add(
        None,
        Style {
            width: Length::Fixed(500 + r.next(300)),
            height: Length::Fixed(500 + r.next(300)),
            margin: [0; 4],
            auto_margin: [false; 4],
            min: Size::new(0, 0),
            max: Size::new(u32::MAX, u32::MAX),
            ..child_style(r, Axis::Row, true, false)
        },
    );
    grow(r, &mut tree, root, 2);
    lined(r, &mut tree);
    tree
}

/// Some rows of leaves line up by the baseline, the whole row or one child. Only leaves: a box without text has its
/// bottom edge as its baseline, and so has a leaf in Taffy, but Taffy takes a box's first child's.
fn lined(r: &mut Rng, tree: &mut Tree) {
    for i in 0..tree.0.len() {
        let kids = tree.0[i].kids.clone();
        let leaves = kids.iter().all(|&k| tree.0[k].kids.is_empty());
        if tree.0[i].style.axis != Axis::Row || !leaves || r.next(4) != 0 {
            continue;
        }
        if r.next(2) == 0 {
            tree.0[i].style.align = CrossAlign::Baseline;
        } else if let Some(&k) = kids.get(r.next(4) as usize) {
            tree.0[k].style.align_self = SelfAlign::Baseline;
        }
    }
}

fn build_taffy(tree: &Tree) -> (t::TaffyTree<()>, Vec<Option<t::NodeId>>) {
    let mut taffy: t::TaffyTree<()> = t::TaffyTree::new();
    let len = t::LengthPercentage::from_length;
    let mut ids = vec![None; tree.0.len()];
    // Children are made after their parents, so build from the last node back.
    for i in (0..tree.0.len()).rev() {
        let s = &tree.0[i].style;
        // What direction the parent of this node runs in decides which side is the one that fills.
        let parent = tree
            .0
            .iter()
            .find(|n| n.kids.contains(&i))
            .map(|n| n.style.axis);
        let dim = |l: Length| match l {
            Length::Fixed(f) => t::Dimension::from_length(f as f32),
            Length::Percent(p) => t::Dimension::percent(f32::from(p) / 100.0),
            Length::PercentBasisPoints(p) => t::Dimension::percent(f32::from(p) / 10_000.0),
            _ => t::Dimension::AUTO,
        };
        let main = match parent {
            Some(Axis::Row) => s.width,
            _ => s.height,
        };
        let (flex_grow, flex_basis) = match main {
            Length::Fill(w) => (f32::from(w), t::Dimension::from_length(s.basis as f32)),
            _ => (0.0, t::Dimension::AUTO),
        };
        // A least of 0 is said out loud: CSS would not let a box with children shrink under them (`min-width: auto`).
        let least = |v: u32| t::LengthPercentageAuto::from_length(v as f32);
        let most = |v: u32| {
            if v == u32::MAX {
                t::LengthPercentageAuto::AUTO
            } else {
                t::LengthPercentageAuto::from_length(v as f32)
            }
        };
        let side = |k: usize| {
            if s.auto_margin[k] {
                t::LengthPercentageAuto::AUTO
            } else {
                t::LengthPercentageAuto::from_length(s.margin[k] as f32)
            }
        };
        let style = t::Style {
            display: t::Display::Flex,
            flex_direction: match (s.axis, s.reverse) {
                (Axis::Row, false) => t::FlexDirection::Row,
                (Axis::Row, true) => t::FlexDirection::RowReverse,
                (Axis::Column, false) => t::FlexDirection::Column,
                (Axis::Column, true) => t::FlexDirection::ColumnReverse,
            },
            size: t::Size {
                width: dim(s.width),
                height: dim(s.height),
            },
            min_size: t::Size {
                width: least(s.min.w),
                height: least(s.min.h),
            },
            max_size: t::Size {
                width: most(s.max.w),
                height: most(s.max.h),
            },
            padding: t::Rect {
                left: len(s.padding[0] as f32),
                top: len(s.padding[1] as f32),
                right: len(s.padding[2] as f32),
                bottom: len(s.padding[3] as f32),
            },
            margin: t::Rect {
                left: side(0),
                top: side(1),
                right: side(2),
                bottom: side(3),
            },
            gap: t::Size {
                width: len(s.gap as f32),
                height: len(s.gap as f32),
            },
            align_items: match s.align {
                CrossAlign::Start => t::AlignItems::FLEX_START,
                CrossAlign::Center => t::AlignItems::CENTER,
                CrossAlign::End => t::AlignItems::FLEX_END,
                CrossAlign::Stretch => t::AlignItems::STRETCH,
                CrossAlign::Baseline => t::AlignItems::BASELINE,
            },
            justify_content: match s.justify {
                Justify::Start => t::JustifyContent::FLEX_START,
                Justify::Center => t::JustifyContent::CENTER,
                Justify::End => t::JustifyContent::FLEX_END,
                Justify::SpaceBetween => t::JustifyContent::SPACE_BETWEEN,
                Justify::SpaceAround => t::JustifyContent::SPACE_AROUND,
                Justify::SpaceEvenly => t::JustifyContent::SPACE_EVENLY,
            },
            align_self: match s.align_self {
                SelfAlign::Auto => None,
                SelfAlign::Start => Some(t::AlignSelf::FLEX_START),
                SelfAlign::Center => Some(t::AlignSelf::CENTER),
                SelfAlign::End => Some(t::AlignSelf::FLEX_END),
                SelfAlign::Stretch => Some(t::AlignSelf::STRETCH),
                SelfAlign::Baseline => Some(t::AlignSelf::BASELINE),
            },
            flex_grow,
            flex_shrink: s.shrink as f32,
            flex_basis,
            ..Default::default()
        };
        let kids: Vec<_> = tree.0[i].kids.iter().map(|&k| ids[k].unwrap()).collect();
        ids[i] = Some(taffy.new_with_children(style, &kids).unwrap());
    }
    (taffy, ids)
}

fn theirs(tree: &Tree) -> (Vec<Rect>, bool) {
    let (mut taffy, ids) = build_taffy(tree);
    taffy
        .compute_layout(ids[0].unwrap(), t::Size::MAX_CONTENT)
        .unwrap();
    let rects: Vec<Rect> = ids
        .iter()
        .map(|id| {
            let l = taffy.layout(id.unwrap()).unwrap();
            Rect::new(
                l.location.x as i32,
                l.location.y as i32,
                l.size.width as u32,
                l.size.height as u32,
            )
        })
        .collect();
    // Whether the children of some box do not fit in it, along or across: where content overflows, CSS, Taffy and we differ on
    // purpose (see `flex_oracle.rs` in `fusuma-ui`), so those trees are not compared.
    let overflows = tree.0.iter().enumerate().any(|(i, n)| {
        let s = &n.style;
        let row = s.axis == Axis::Row;
        let (iw, ih) = (
            i64::from(rects[i].w) - i64::from(s.padding[0] + s.padding[2]),
            i64::from(rects[i].h) - i64::from(s.padding[1] + s.padding[3]),
        );
        let along: i64 = n
            .kids
            .iter()
            .map(|&k| {
                i64::from(if row { rects[k].w } else { rects[k].h }) + {
                    let m = tree.0[k].style.margin;
                    i64::from(if row { m[0] + m[2] } else { m[1] + m[3] })
                }
            })
            .sum::<i64>()
            + i64::from(s.gap) * (n.kids.len() as i64 - 1).max(0);
        let across = n
            .kids
            .iter()
            .map(|&k| {
                i64::from(if row { rects[k].h } else { rects[k].w }) + {
                    let m = tree.0[k].style.margin;
                    i64::from(if row { m[1] + m[3] } else { m[0] + m[2] })
                }
            })
            .max()
            .unwrap_or(0);
        along > if row { iw } else { ih } || across > if row { ih } else { iw }
    });
    (rects, overflows)
}

#[test]
fn nested_rows_and_columns_agree_with_taffys_flexbox() {
    let (seed, cases) = plan();
    let mut rng = Rng(seed);
    let (mut bad, mut compared) = (Vec::new(), 0u32);
    for n in 0..cases {
        let mut tree = case(&mut rng);
        let (want, overflows) = theirs(&tree);
        if overflows {
            continue;
        }
        compared += 1;
        let bounds = Rect::new(0, 0, 2000, 2000);
        layout(&mut tree, 0, bounds);
        // Places inside the parent, as Taffy gives them.
        let ok = tree.0.iter().all(|p| {
            p.kids.iter().all(|&k| {
                let (a, b) = (tree.0[k].rect, want[k]);
                (a.x - p.rect.x - b.x).abs() <= 2
                    && (a.y - p.rect.y - b.y).abs() <= 2
                    && a.w.abs_diff(b.w) <= 2
                    && a.h.abs_diff(b.h) <= 2
            })
        });
        if !ok {
            bad.push(n);
        }
    }
    assert!(
        compared > cases / 4,
        "only {compared} of {cases} trees were compared"
    );
    eprintln!(
        "{} of {compared} compared trees differ (seed {seed})",
        bad.len()
    );
    if let Some(&n) = bad.first() {
        // Show the first one in full.
        let mut rng = Rng(seed);
        let mut tree = case(&mut rng);
        for _ in 0..n {
            tree = case(&mut rng);
        }
        let (want, _) = theirs(&tree);
        layout(&mut tree, 0, Rect::new(0, 0, 2000, 2000));
        for (i, node) in tree.0.iter().enumerate() {
            eprintln!(
                "{i}: ours {:?} taffy {:?} kids {:?}\n   {:?}",
                node.rect, want[i], node.kids, node.style
            );
        }
    }
    assert!(
        bad.len() as u32 <= compared / 5_000,
        "{} of {compared} trees differ from Taffy (seed {seed}): first {:?}",
        bad.len(),
        &bad[..bad.len().min(10)]
    );
}

/// CSS shares room by the ratios of the weights and shrink factors, not their size: the same trees with every weight
/// and every shrink factor scaled up must give every box the same place. (Large weights once found a level too coarse
/// for them, and large shrink factors one that overflowed and searched too short a range.)
#[test]
fn large_weights_and_shrink_factors_give_the_same_layout() {
    let (seed, cases) = plan();
    let mut rng = Rng(seed);
    let scales: [(u16, u32); 5] = [
        (1000, 1000),
        (20_000, 1),
        (1, 100_000),
        (21_845, 10_000_000),
        (1, 1 << 30),
    ];
    let mut bad = Vec::new();
    for n in 0..cases {
        let mut tree = case(&mut rng);
        let bounds = Rect::new(0, 0, 2000, 2000);
        layout(&mut tree, 0, bounds);
        for (k, &(w, sh)) in scales.iter().enumerate() {
            let mut big = Tree(tree.0.clone());
            for node in &mut big.0 {
                let st = &mut node.style;
                for l in [&mut st.width, &mut st.height] {
                    if let Length::Fill(x) = l {
                        *x = x.saturating_mul(w);
                    }
                }
                st.shrink = st.shrink.saturating_mul(sh);
            }
            layout(&mut big, 0, bounds);
            if tree.0.iter().zip(&big.0).any(|(a, b)| a.rect != b.rect) {
                bad.push((n, k));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} scaled trees differ (seed {seed}, (case, scale)): {:?}",
        bad.len(),
        &bad[..bad.len().min(10)]
    );
}

/// A row of 100 and two children of its height; `main` says what each asks along the row.
fn row_of_two(first: Style, second: Style) -> Tree {
    let mut tree = Tree::default();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(100),
            height: Length::Fixed(20),
            ..Style::DEFAULT
        },
    );
    tree.add(Some(root), first);
    tree.add(Some(root), second);
    layout(&mut tree, 0, Rect::new(0, 0, 100, 20));
    tree
}

/// A non-shrinking item asks for 60px, has a maximum width of 20px and a 2:1 aspect ratio.
#[test]
fn a_capped_non_shrinking_items_ratio_against_taffy() {
    let mut taffy: t::TaffyTree<()> = t::TaffyTree::new();
    let child = taffy
        .new_leaf(t::Style {
            size: t::Size {
                width: t::Dimension::length(60.0),
                height: t::Dimension::AUTO,
            },
            max_size: t::Size {
                width: t::LengthPercentageAuto::length(20.0),
                height: t::LengthPercentageAuto::AUTO,
            },
            aspect_ratio: Some(2.0),
            flex_shrink: 0.0,
            ..Default::default()
        })
        .unwrap();
    let root = taffy
        .new_with_children(
            t::Style {
                size: t::Size {
                    width: t::Dimension::length(50.0),
                    height: t::Dimension::length(40.0),
                },
                align_items: t::AlignItems::FLEX_START,
                ..Default::default()
            },
            &[child],
        )
        .unwrap();
    taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    let size = taffy.layout(child).unwrap().size;
    assert_eq!((size.width, size.height), (20.0, 10.0));

    let line = tsubo::flex::Line {
        axis: Axis::Row,
        main: 50,
        cross: 40,
        gap: 0,
        justify: Justify::Start,
        safe: false,
        scrolls: false,
    };
    let kid = tsubo::flex::Child {
        item: tsubo::flex::Item {
            natural: 60,
            hi: 20,
            ..Default::default()
        },
        main_bounds: (0, 20),
        ratio: 2048,
        cross: tsubo::flex::Cross::Content {
            stretches: false,
            uncut: false,
        },
        ..Default::default()
    };
    let mut sums = tsubo::flex::Sums::default();
    sums.add(&line, &kid);
    let mut run = line.run(&sums, &|f| f(&kid.item), 0);
    let ours = run.place(&kid);
    assert_eq!(
        (ours.main, ours.cross),
        (size.width as u32, size.height as u32)
    );

    // A percentage of the 50px row reaches the same unclamped 60px base through the public tree walk.
    let mut tree = Tree::default();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(50),
            height: Length::Fixed(40),
            align: CrossAlign::Start,
            ..Style::DEFAULT
        },
    );
    let child = tree.add(
        Some(root),
        Style {
            width: Length::Percent(120),
            height: Length::Content,
            max: Size::new(20, u32::MAX),
            ratio: 2048,
            ..Style::DEFAULT
        },
    );
    layout(&mut tree, root, Rect::new(0, 0, 50, 40));
    assert_eq!((tree.0[child].rect.w, tree.0[child].rect.h), (20, 10));
}

#[test]
fn padded_fill_shares_agree_with_taffy() {
    let mut tree = Tree::default();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(300),
            height: Length::Fixed(40),
            ..Style::DEFAULT
        },
    );
    for _ in 0..3 {
        tree.add(
            Some(root),
            Style {
                width: Length::Fill(1),
                padding: [5; 4],
                ..Style::DEFAULT
            },
        );
    }
    let (mut taffy, ids) = build_taffy(&tree);
    taffy
        .compute_layout(ids[root].unwrap(), t::Size::MAX_CONTENT)
        .unwrap();
    layout(&mut tree, root, Rect::new(0, 0, 300, 40));
    for i in 1..=3 {
        let ours = tree.0[i].rect;
        let theirs = taffy.layout(ids[i].unwrap()).unwrap();
        assert_eq!(
            (ours.x, ours.y, ours.w, ours.h),
            (
                theirs.location.x as i32,
                theirs.location.y as i32,
                theirs.size.width as u32,
                theirs.size.height as u32
            )
        );
    }
}

/// Two fills of weight 60 000, the first held to 10: the second takes the other 90 (it once took 50, the level too
/// coarse to see the first held).
#[test]
fn regression_large_fill_weights_share_by_their_ratio() {
    let fill = Style {
        width: Length::Fill(60_000),
        height: Length::Fixed(20),
        ..Style::DEFAULT
    };
    let tree = row_of_two(
        Style {
            max: Size::new(10, u32::MAX),
            ..fill
        },
        fill,
    );
    assert_eq!((tree.0[1].rect.w, tree.0[2].rect.w), (10, 90));
}

/// A shrink factor as large as there is: it gives up all that is over and the other nothing (it once overflowed: a
/// panic where overflow is checked, and a child cut to nothing where it is not).
#[test]
fn regression_the_largest_shrink_factor_does_not_overflow() {
    let fixed = Style {
        width: Length::Fixed(80),
        height: Length::Fixed(20),
        shrink: 1,
        ..Style::DEFAULT
    };
    let tree = row_of_two(
        Style {
            shrink: u32::MAX,
            ..fixed
        },
        fixed,
    );
    // Each share is floored and what is left goes to the last: CSS's 20 and 80, give or take that pixel.
    let (a, b) = (tree.0[1].rect.w, tree.0[2].rect.w);
    assert_eq!(a + b, 100);
    assert!((20..=21).contains(&a), "{a} and {b}");
}

/// Two children of 150 in a row of 100, one with a shrink factor of 2^30: it gives all it has and the other the 50 still
/// over. The level for the second is far past what the first needs (once looked for only up to 2^24).
#[test]
fn regression_a_small_shrink_factor_beside_a_large_one_still_gives_way() {
    let fixed = Style {
        width: Length::Fixed(150),
        height: Length::Fixed(20),
        shrink: 1,
        ..Style::DEFAULT
    };
    let tree = row_of_two(
        Style {
            shrink: 1 << 30,
            ..fixed
        },
        fixed,
    );
    assert_eq!((tree.0[1].rect.w, tree.0[2].rect.w), (0, 100));
}

/// Three children of a billion pixels that shrink by the largest factor: their weights (size times factor) add up past
/// 64 bits and their products with the level past 128, and they still share the cut evenly.
#[test]
fn regression_weights_past_64_bits_share_the_cut_evenly() {
    let mut tree = Tree::default();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(300),
            height: Length::Fixed(20),
            ..Style::DEFAULT
        },
    );
    for _ in 0..3 {
        tree.add(
            Some(root),
            Style {
                width: Length::Fixed(1_000_000_000),
                height: Length::Fixed(20),
                shrink: u32::MAX,
                ..Style::DEFAULT
            },
        );
    }
    layout(&mut tree, 0, Rect::new(0, 0, 300, 20));
    let w: Vec<u32> = tree.0[1..].iter().map(|n| n.rect.w).collect();
    assert!(w.iter().all(|&w| w.abs_diff(100) <= 1), "{w:?}");
}

/// A billion pixels with the largest shrink factor beside 150 that may give only 30: the first gives all it has, the
/// second is held at its least. The second freezes only at a level far past the first's, where the first's size
/// times its factor times the level is past 128 bits.
#[test]
fn regression_a_small_shrinker_freezes_beside_a_huge_one() {
    let tree = row_of_two(
        Style {
            width: Length::Fixed(1_000_000_000),
            height: Length::Fixed(20),
            shrink: u32::MAX,
            ..Style::DEFAULT
        },
        Style {
            width: Length::Fixed(150),
            height: Length::Fixed(20),
            min: Size::new(120, 0),
            shrink: 1,
            ..Style::DEFAULT
        },
    );
    assert_eq!((tree.0[1].rect.w, tree.0[2].rect.w), (0, 120));
}

/// Five billion pixels of children that shrink by the largest factor: more than `u32` holds, so the layout is not
/// exact (what the children take is summed in 32 bits, saturating), but nothing overflows, also where that panics.
#[test]
fn children_past_u32_that_shrink_do_not_overflow() {
    let mut tree = Tree::default();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(300),
            height: Length::Fixed(20),
            ..Style::DEFAULT
        },
    );
    for _ in 0..5 {
        tree.add(
            Some(root),
            Style {
                width: Length::Fixed(1_000_000_000),
                height: Length::Fixed(20),
                shrink: u32::MAX,
                ..Style::DEFAULT
            },
        );
    }
    layout(&mut tree, 0, Rect::new(0, 0, 300, 20));
}

/// A row lined up by the baseline, a box of 50 and one of `second` beside it; ours and Taffy's places, the second with
/// `Fill` across given to Taffy as `percent` (what `Fill` across is).
fn lined_up(second: Style, percent: bool) -> (Vec<Rect>, Vec<Rect>) {
    let mut tree = Tree::default();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(100),
            height: Length::Fixed(100),
            align: CrossAlign::Baseline,
            ..Style::DEFAULT
        },
    );
    let first = Style {
        width: Length::Fixed(20),
        height: Length::Fixed(50),
        ..Style::DEFAULT
    };
    tree.add(Some(root), first);
    tree.add(Some(root), second);
    let mut theirs_tree = Tree(tree.0.clone());
    if percent {
        theirs_tree.0[2].style.height = Length::Percent(100);
    }
    let (want, _) = theirs(&theirs_tree);
    layout(&mut tree, 0, Rect::new(0, 0, 100, 100));
    (tree.0.iter().map(|n| n.rect).collect(), want)
}

/// A child that fills across a row lined up by the baseline is as tall as the row and its bottom is its baseline, as
/// CSS's `height: 100%`: the other child hangs from it. It once lined up by its height before it filled and stood at
/// -50, above the row.
#[test]
fn regression_a_child_filling_across_a_baseline_row_stands_in_it() {
    let (ours, want) = lined_up(
        Style {
            width: Length::Fixed(20),
            height: Length::Fill(1),
            ..Style::DEFAULT
        },
        true,
    );
    assert_eq!(ours[2], Rect::new(20, 0, 20, 100));
    assert_eq!(ours[1], Rect::new(0, 50, 20, 50));
    assert_eq!(
        (ours[1].y, ours[2].y, ours[2].h),
        (want[1].y, want[2].y, want[2].h)
    );
}

/// A child that fills across with a margin above is as tall as the row less the margin, and stands under the margin.
/// The other child hangs from its bottom.
#[test]
fn a_child_filling_across_a_baseline_row_keeps_its_margin() {
    let (ours, want) = lined_up(
        Style {
            width: Length::Fixed(20),
            height: Length::Fill(1),
            margin: [0, 10, 0, 0],
            ..Style::DEFAULT
        },
        true,
    );
    // Taffy's `100%` does not leave room for the margin: it is 100 tall and runs out of the row.
    assert_eq!(want[2].h, 100);
    assert_eq!(ours[2], Rect::new(20, 10, 20, 90));
    assert_eq!(ours[1], Rect::new(0, 50, 20, 50));
}

/// A child whose content is taller than the row is cut to it, and its bottom (its baseline, without text) is the
/// row's: it stands in the row, not above it.
#[test]
fn a_child_taller_than_a_baseline_row_is_cut_and_stands_in_it() {
    let mut tree = Tree::default();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(100),
            height: Length::Fixed(100),
            align: CrossAlign::Baseline,
            ..Style::DEFAULT
        },
    );
    let tall = tree.add(
        Some(root),
        Style {
            axis: Axis::Column,
            width: Length::Fixed(20),
            height: Length::Content,
            ..Style::DEFAULT
        },
    );
    tree.add(
        Some(tall),
        Style {
            width: Length::Fixed(20),
            height: Length::Fixed(150),
            ..Style::DEFAULT
        },
    );
    layout(&mut tree, 0, Rect::new(0, 0, 100, 100));
    assert_eq!(tree.0[tall].rect, Rect::new(0, 0, 20, 100));
}

/// A row lined up by the baseline and as tall as its children: boxes without text line up by their bottom edges, so
/// one of 50 with a margin of 10 below beside one of 80 makes a row of 90, the margin hanging under the line. With an
/// auto margin above the 80, it is out of the baseline and the row is 80, the 50 at the top. (Measuring once took no
/// baseline from boxes without text, or counted the one placed by its margin, and the row was not what it placed.)
#[test]
fn regression_a_baseline_row_of_boxes_is_as_tall_as_it_places_them() {
    for (auto, h, want) in [(false, 90, [30, 0]), (true, 80, [0, 0])] {
        let mut tree = Tree::default();
        let root = tree.add(
            None,
            Style {
                axis: Axis::Column,
                width: Length::Fixed(100),
                height: Length::Fixed(300),
                align: CrossAlign::Start,
                ..Style::DEFAULT
            },
        );
        let row = tree.add(
            Some(root),
            Style {
                axis: Axis::Row,
                width: Length::Content,
                height: Length::Content,
                align: CrossAlign::Baseline,
                ..Style::DEFAULT
            },
        );
        let fixed = |h| Style {
            width: Length::Fixed(20),
            height: Length::Fixed(h),
            ..Style::DEFAULT
        };
        let a = tree.add(
            Some(row),
            Style {
                margin: [0, 0, 0, 10],
                ..fixed(50)
            },
        );
        let b = tree.add(
            Some(row),
            Style {
                auto_margin: [false, auto, false, false],
                ..fixed(80)
            },
        );
        let (theirs_rects, _) = theirs(&tree);
        layout(&mut tree, 0, Rect::new(0, 0, 100, 300));
        assert_eq!(tree.0[row].rect.h, h, "auto margin {auto}");
        assert_eq!(
            [tree.0[a].rect.y, tree.0[b].rect.y],
            want,
            "auto margin {auto}"
        );
        assert_eq!(tree.0[row].rect, theirs_rects[row]);
    }
}

/// In a column nothing lines up by the baseline: children that ask for it stand at the start across, as Taffy puts
/// them, and the column is as tall as they are.
#[test]
fn a_column_has_no_baseline() {
    let mut tree = Tree::default();
    let col = tree.add(
        None,
        Style {
            axis: Axis::Column,
            width: Length::Content,
            height: Length::Content,
            align: CrossAlign::Baseline,
            ..Style::DEFAULT
        },
    );
    for h in [50, 80] {
        tree.add(
            Some(col),
            Style {
                width: Length::Fixed(20 + h / 10),
                height: Length::Fixed(h),
                margin: [0, 0, 0, 10],
                ..Style::DEFAULT
            },
        );
    }
    let (want, _) = theirs(&tree);
    layout(&mut tree, 0, Rect::new(0, 0, 300, 300));
    let ours: Vec<Rect> = tree.0.iter().map(|n| n.rect).collect();
    assert_eq!(ours, want);
    assert_eq!(ours[0].h, 150);
}

/// A child with an auto margin across is placed by its margins and does not line up by the baseline (CSS): the other
/// child stays at the top. It once pushed the line's baseline down to its own height.
#[test]
fn regression_an_auto_margin_across_takes_the_child_out_of_the_baseline() {
    let (ours, want) = lined_up(
        Style {
            width: Length::Fixed(20),
            height: Length::Fixed(80),
            auto_margin: [false, true, false, false],
            ..Style::DEFAULT
        },
        false,
    );
    assert_eq!(ours[1], Rect::new(0, 0, 20, 50));
    assert_eq!(ours[2], Rect::new(20, 20, 20, 80));
    assert_eq!(ours[1..], want[1..]);
}

#[test]
fn a_tree_is_laid_out_without_a_heap() {
    // The README's promise, on a tree in an array: three boxes in a row, the middle one filling.
    struct Flat {
        style: [Style; 4],
        measured: [Size; 4],
        rect: [Rect; 4],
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
            (id == 0).then_some(1)
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            (id > 0 && id < 3).then_some(id + 1)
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
    }
    let fixed = Style {
        width: Length::Fixed(50),
        height: Length::Fixed(20),
        ..Style::DEFAULT
    };
    let mut flat = Flat {
        style: [
            Style {
                axis: Axis::Row,
                width: Length::Fill(1),
                gap: 10,
                padding: [5; 4],
                align: CrossAlign::Center,
                ..Style::DEFAULT
            },
            fixed,
            Style {
                width: Length::Fill(1),
                ..fixed
            },
            fixed,
        ],
        measured: [Size::default(); 4],
        rect: [Rect::default(); 4],
    };
    layout(&mut flat, 0, Rect::new(0, 0, 320, 240));
    assert_eq!(flat.rect[0], Rect::new(0, 0, 320, 30));
    assert_eq!(flat.rect[1], Rect::new(5, 5, 50, 20));
    assert_eq!(flat.rect[2], Rect::new(65, 5, 190, 20));
    assert_eq!(flat.rect[3], Rect::new(265, 5, 50, 20));
}

/// Speed against Taffy on a dashboard of 36 cards (a header and five rows of three filling cells each), laid out from scratch at
/// another width every time. Run by hand: `cargo test --release -p tsubo --test taffy_oracle -- --ignored --nocapture`.
#[test]
#[ignore = "a benchmark, run by hand"]
fn speed_against_taffy() {
    let mut tree = Tree::default();
    let fill = Style {
        width: Length::Fill(1),
        ..Style::DEFAULT
    };
    let root = tree.add(
        None,
        Style {
            width: Length::Fixed(1280),
            gap: 8,
            padding: [8; 4],
            align: CrossAlign::Stretch,
            ..Style::DEFAULT
        },
    );
    for _ in 0..9 {
        let band = tree.add(
            Some(root),
            Style {
                axis: Axis::Row,
                gap: 8,
                ..Style::DEFAULT
            },
        );
        for _ in 0..4 {
            let card = tree.add(
                Some(band),
                Style {
                    padding: [6; 4],
                    gap: 4,
                    align: CrossAlign::Stretch,
                    ..fill
                },
            );
            for row in 0..6 {
                let line = tree.add(
                    Some(card),
                    Style {
                        axis: Axis::Row,
                        gap: 4,
                        ..Style::DEFAULT
                    },
                );
                for _ in 0..if row == 0 { 1 } else { 3 } {
                    tree.add(
                        Some(line),
                        Style {
                            height: Length::Fixed(18),
                            ..fill
                        },
                    );
                }
            }
        }
    }
    let (mut taffy, ids) = build_taffy(&tree);
    let troot = ids[0].unwrap();
    let rounds = 2_000u32;
    let width = |k: u32| 1280 + (k % 2) * 40;
    let start = std::time::Instant::now();
    for k in 0..rounds {
        tree.0[0].style.width = Length::Fixed(width(k));
        layout(&mut tree, 0, Rect::new(0, 0, 4000, 4000));
    }
    let ours = start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);
    let start = std::time::Instant::now();
    for k in 0..rounds {
        let mut s = taffy.style(troot).unwrap().clone();
        s.size.width = t::Dimension::from_length(width(k) as f32);
        taffy.set_style(troot, s).unwrap();
        taffy.compute_layout(troot, t::Size::MAX_CONTENT).unwrap();
    }
    let theirs = start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);
    // The same page: the last cell is as wide and as far down as Taffy puts it.
    let last = tree.0.len() - 1;
    let l = taffy.layout(ids[last].unwrap()).unwrap();
    assert!(tree.0[last].rect.w.abs_diff(l.size.width as u32) <= 2);
    assert!(tree.0[last].rect.w > 50);
    eprintln!(
        "{} boxes from scratch: tsubo {ours:.1} us, Taffy {theirs:.1} us ({:.1}x)",
        tree.0.len(),
        theirs / ours
    );
}

#[test]
fn regression_fractional_percent_matches_taffy() {
    let mut ours = Tree::default();
    let root = ours.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(200),
            height: Length::Fixed(80),
            ..Style::DEFAULT
        },
    );
    let child = ours.add(
        Some(root),
        Style {
            width: Length::PercentBasisPoints(1250),
            height: Length::Fixed(10),
            ..Style::DEFAULT
        },
    );
    layout(&mut ours, root, Rect::new(0, 0, 200, 80));

    let mut taffy = t::TaffyTree::<()>::new();
    let item = taffy
        .new_leaf(t::Style {
            size: t::Size {
                width: t::Dimension::percent(0.125),
                height: t::Dimension::length(10.0),
            },
            ..Default::default()
        })
        .unwrap();
    let parent = taffy
        .new_with_children(
            t::Style {
                size: t::Size {
                    width: t::Dimension::length(200.0),
                    height: t::Dimension::length(80.0),
                },
                flex_direction: t::FlexDirection::Row,
                ..Default::default()
            },
            &[item],
        )
        .unwrap();
    taffy.compute_layout(parent, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(
        ours.0[child].rect.w,
        taffy.layout(item).unwrap().size.width as u32
    );
    assert_eq!(ours.0[child].rect.w, 25);
}
