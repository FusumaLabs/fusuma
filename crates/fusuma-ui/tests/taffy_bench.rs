//! Ours against Taffy on the same page: a dashboard of cards in a grid, each card a header row and rows of three filling cells
//! (about 900 nodes). Reports time and allocations for a layout from scratch (the width of the page changes) and for small changes
//! (one cell gets shorter or taller), and checks first that the two agree on where things are, so the numbers compare like with like.
//!
//! Run: `cargo test --release -p fusuma-ui --features box-model --test taffy_bench -- --ignored --nocapture`.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use allocation_counter::measure;
use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Length, NodeId, Style, Theme, Tree};
use std::time::Instant;
use taffy::prelude as t;
#[allow(unused_imports)]
use taffy::prelude::{FromLength as _, TaffyAuto as _, TaffyMaxContent as _};

const CARDS: usize = 36;
const ROWS: usize = 5;
const WIDE: u32 = 1280;
const NARROW: u32 = 1000;

struct Ours {
    tree: Tree<1200>,
    root: NodeId,
    cell: NodeId,
    last_card: NodeId,
}

fn ours() -> Ours {
    let mut tree = Tree::<1200>::new();
    // The page is as wide as the screen it is laid out on (see `bounds`).
    let root = tree.column(None, Style::new().padding(8)).unwrap();
    let grid = tree
        .grid(
            Some(root),
            4,
            Style::new().gap(8).row_gap(8).align(CrossAlign::Stretch),
        )
        .unwrap();
    let (mut cell, mut last_card) = (root, root);
    for _ in 0..CARDS {
        let card = tree
            .column(Some(grid), Style::new().padding(8).gap(4))
            .unwrap();
        last_card = card;
        let head = tree.row(Some(card), Style::new().gap(4)).unwrap();
        for w in [Length::Fixed(20), Length::Fill(1), Length::Fixed(20)] {
            tree.spacer(Some(head), Style::new().width(w).height(Length::Fixed(20)))
                .unwrap();
        }
        for _ in 0..ROWS {
            let r = tree.row(Some(card), Style::new().gap(4)).unwrap();
            for _ in 0..3 {
                cell = tree
                    .spacer(
                        Some(r),
                        Style::new()
                            .width(Length::Fill(1))
                            .height(Length::Fixed(18)),
                    )
                    .unwrap();
            }
        }
    }
    Ours {
        tree,
        root,
        cell,
        last_card,
    }
}

struct Theirs {
    tree: t::TaffyTree<()>,
    root: t::NodeId,
    cell: t::NodeId,
    last_card: t::NodeId,
}

fn theirs() -> Theirs {
    let mut tree: t::TaffyTree<()> = t::TaffyTree::new();
    let len = t::LengthPercentage::from_length;
    let leaf = |tree: &mut t::TaffyTree<()>, grow: f32, w: Option<f32>, h: f32| {
        tree.new_leaf(t::Style {
            flex_grow: grow,
            flex_basis: if grow > 0.0 {
                t::Dimension::from_length(0.0)
            } else {
                t::Dimension::AUTO
            },
            size: t::Size {
                width: w.map_or(t::Dimension::AUTO, t::Dimension::from_length),
                height: t::Dimension::from_length(h),
            },
            min_size: t::Size {
                width: t::LengthPercentageAuto::from_length(0.0),
                height: t::LengthPercentageAuto::AUTO,
            },
            ..Default::default()
        })
        .unwrap()
    };
    let flex_row = |tree: &mut t::TaffyTree<()>, kids: &[t::NodeId]| {
        tree.new_with_children(
            t::Style {
                display: t::Display::Flex,
                gap: t::Size {
                    width: len(4.0),
                    height: len(0.0),
                },
                ..Default::default()
            },
            kids,
        )
        .unwrap()
    };
    let (mut cell, mut last_card) = (t::NodeId::new(0), t::NodeId::new(0));
    let mut cards = Vec::new();
    for _ in 0..CARDS {
        let mut rows = Vec::new();
        let head: Vec<_> = [Some(20.0), None, Some(20.0)]
            .iter()
            .map(|w| leaf(&mut tree, if w.is_none() { 1.0 } else { 0.0 }, *w, 20.0))
            .collect();
        rows.push(flex_row(&mut tree, &head));
        for _ in 0..ROWS {
            let kids: Vec<_> = (0..3).map(|_| leaf(&mut tree, 1.0, None, 18.0)).collect();
            cell = kids[2];
            rows.push(flex_row(&mut tree, &kids));
        }
        last_card = tree
            .new_with_children(
                t::Style {
                    display: t::Display::Flex,
                    flex_direction: t::FlexDirection::Column,
                    padding: t::Rect {
                        left: len(8.0),
                        right: len(8.0),
                        top: len(8.0),
                        bottom: len(8.0),
                    },
                    gap: t::Size {
                        width: len(0.0),
                        height: len(4.0),
                    },
                    ..Default::default()
                },
                &rows,
            )
            .unwrap();
        cards.push(last_card);
    }
    let col = |n| taffy::GridTemplateComponent::Single(t::minmax(t::length(0.0), t::fr(n)));
    let grid = tree
        .new_with_children(
            t::Style {
                display: t::Display::Grid,
                grid_template_columns: vec![col(1.0); 4],
                gap: t::Size {
                    width: len(8.0),
                    height: len(8.0),
                },
                align_items: t::AlignItems::STRETCH,
                ..Default::default()
            },
            &cards,
        )
        .unwrap();
    let root = tree
        .new_with_children(
            t::Style {
                display: t::Display::Flex,
                flex_direction: t::FlexDirection::Column,
                size: t::Size {
                    width: t::Dimension::from_length(WIDE as f32),
                    height: t::Dimension::AUTO,
                },
                padding: t::Rect {
                    left: len(8.0),
                    right: len(8.0),
                    top: len(8.0),
                    bottom: len(8.0),
                },
                ..Default::default()
            },
            &[grid],
        )
        .unwrap();
    Theirs {
        tree,
        root,
        cell,
        last_card,
    }
}

fn nanos(runs: u32, mut f: impl FnMut(u32)) -> f64 {
    for k in 0..runs / 10 + 1 {
        f(k); // warm up
    }
    let at = Instant::now();
    for k in 0..runs {
        f(k);
    }
    at.elapsed().as_nanos() as f64 / f64::from(runs)
}

#[test]
#[ignore = "a benchmark: run it by hand"]
fn ours_against_taffy() {
    let screen = fusuma_render_vello_cpu::new(8, 8).unwrap();
    let theme = Theme::CYBERDECK;
    // The screen the page is laid out on: its width is the page's.
    let bounds = |w: u32| Rect::new(0, 0, w, 20000);
    let (mut a, mut b) = (ours(), theirs());
    a.tree.update(&screen, &theme, bounds(WIDE));
    b.tree.compute_layout(b.root, t::Size::MAX_CONTENT).unwrap();

    // The same page: the last card is where the other says it is.
    let mine = a.tree.rect(a.last_card).unwrap();
    let l = b.tree.layout(b.last_card).unwrap();
    let theirs_y = l.location.y as i32
        + b.tree
            .layout(b.tree.parent(b.last_card).unwrap())
            .unwrap()
            .location
            .y as i32;
    assert!(
        (mine.h as i32 - l.size.height as i32).abs() <= 1,
        "heights {} {}",
        mine.h,
        l.size.height
    );
    assert!(
        (mine.y - a.tree.rect(a.root).unwrap().y - theirs_y).abs() <= 2,
        "y {} {theirs_y}",
        mine.y
    );
    println!("nodes: {}", a.tree.len());

    // From scratch: the screen gets another width, so every card is laid out again.
    let taffy_root = b.root;
    let full_ours = nanos(2000, |k| {
        let w = if k % 2 == 0 { NARROW } else { WIDE };
        a.tree.update(&screen, &theme, bounds(w));
    });
    let full_theirs = nanos(2000, |k| {
        let w = if k % 2 == 0 { NARROW } else { WIDE };
        let mut s = b.tree.style(taffy_root).unwrap().clone();
        s.size.width = t::Dimension::from_length(w as f32);
        b.tree.set_style(taffy_root, s).unwrap();
        b.tree
            .compute_layout(taffy_root, t::Size::MAX_CONTENT)
            .unwrap();
    });

    // Back to the wide page, for the rest.
    a.tree.update(&screen, &theme, bounds(WIDE));
    let mut s = b.tree.style(taffy_root).unwrap().clone();
    s.size.width = t::Dimension::from_length(WIDE as f32);
    b.tree.set_style(taffy_root, s).unwrap();
    b.tree
        .compute_layout(taffy_root, t::Size::MAX_CONTENT)
        .unwrap();

    // A cell that changes height inside its row: shorter than a neighbour, nothing around it moves; taller, its card grows and
    // the cards below move.
    let cell = a.cell;
    let tcell = b.cell;
    let mut small = |height: fn(u32) -> u32| {
        let o = nanos(5000, |k| {
            a.tree.set_style(
                cell,
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fixed(height(k))),
            );
            a.tree.update(&screen, &theme, bounds(WIDE));
        });
        let th = nanos(5000, |k| {
            let mut s = b.tree.style(tcell).unwrap().clone();
            s.size.height = t::Dimension::from_length(height(k) as f32);
            b.tree.set_style(tcell, s).unwrap();
            b.tree
                .compute_layout(taffy_root, t::Size::MAX_CONTENT)
                .unwrap();
        });
        (o, th)
    };
    let (fits_ours, fits_theirs) = small(|k| 17 + k % 2);
    let (grows_ours, grows_theirs) = small(|k| 18 + k % 2);

    // A change that moves nothing: the cell's style is set to what it was (nothing to lay out again, a floor for the above).
    let still_ours = nanos(5000, |_| {
        a.tree.set_style(
            cell,
            Style::new()
                .width(Length::Fill(1))
                .height(Length::Fixed(18)),
        );
        a.tree.update(&screen, &theme, bounds(WIDE));
    });
    println!("nothing moved {:>9.1} µs (ours)", still_ours / 1e3);

    // Allocations of one pass.
    let al_full_ours = measure(|| {
        a.tree.update(&screen, &theme, bounds(NARROW));
    });
    let al_full_theirs = measure(|| {
        let mut s = b.tree.style(taffy_root).unwrap().clone();
        s.size.width = t::Dimension::from_length(NARROW as f32 + 1.0);
        b.tree.set_style(taffy_root, s).unwrap();
        b.tree
            .compute_layout(taffy_root, t::Size::MAX_CONTENT)
            .unwrap();
    });

    println!("                    ours        taffy     ratio");
    println!(
        "from scratch  {:>9.1} µs {:>9.1} µs   {:.1}x",
        full_ours / 1e3,
        full_theirs / 1e3,
        full_theirs / full_ours
    );
    println!(
        "cell fits   {:>11.1} µs {:>9.1} µs   {:.1}x",
        fits_ours / 1e3,
        fits_theirs / 1e3,
        fits_theirs / fits_ours
    );
    println!(
        "cell grows  {:>11.1} µs {:>9.1} µs   {:.1}x",
        grows_ours / 1e3,
        grows_theirs / 1e3,
        grows_theirs / grows_ours
    );
    println!(
        "allocations   {:>12} {:>12}   (one from-scratch pass)",
        al_full_ours.count_total, al_full_theirs.count_total
    );
}
