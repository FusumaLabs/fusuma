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
            .column(
                Some(grid),
                Style::new().padding(8).gap(4).align(CrossAlign::Stretch),
            )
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
    let screen = sumie::new(8, 8).unwrap();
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

/// A page that wraps (600 boxes of different widths in a flow) and one that nests (a column in a row in a column, 60 deep): the two
/// shapes the dashboard does not have.
#[test]
#[ignore = "a benchmark: run it by hand"]
fn wrapping_and_nesting_against_taffy() {
    let screen = sumie::new(8, 8).unwrap();
    let theme = Theme::CYBERDECK;
    let bounds = |w: u32| Rect::new(0, 0, w, 100_000);
    let width = |k: usize| 20 + (k * 37 % 60) as u32;
    let len = t::LengthPercentage::from_length;

    // Wrapping.
    let mut ours = Tree::<1500>::new();
    let root = ours.column(None, Style::new().padding(4)).unwrap();
    let flow = ours
        .flow(Some(root), Style::new().gap(4).row_gap(4))
        .unwrap();
    let mut theirs: t::TaffyTree<()> = t::TaffyTree::new();
    let mut kids = Vec::new();
    for k in 0..600 {
        ours.spacer(
            Some(flow),
            Style::new()
                .width(Length::Fixed(width(k)))
                .height(Length::Fixed(16 + (k % 3) as u32 * 4)),
        )
        .unwrap();
        kids.push(
            theirs
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::from_length(width(k) as f32),
                        height: t::Dimension::from_length((16 + (k % 3) * 4) as f32),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let wrap_style = |w: f32| t::Style {
        display: t::Display::Flex,
        flex_wrap: t::FlexWrap::Wrap,
        align_items: t::AlignItems::START,
        align_content: t::AlignContent::START,
        gap: t::Size {
            width: len(4.0),
            height: len(4.0),
        },
        size: t::Size {
            width: t::Dimension::from_length(w),
            height: t::Dimension::AUTO,
        },
        ..Default::default()
    };
    let troot = theirs.new_with_children(wrap_style(800.0), &kids).unwrap();
    ours.update(&screen, &theme, bounds(808));
    theirs.compute_layout(troot, t::Size::MAX_CONTENT).unwrap();
    let (mine, others) = (ours.rect(flow).unwrap(), theirs.layout(troot).unwrap());
    assert!(
        (mine.h as i32 - others.size.height as i32).abs() <= 4,
        "wrapped heights {} {}",
        mine.h,
        others.size.height
    );
    let wrap_ours = nanos(2000, |k| {
        ours.update(&screen, &theme, bounds(if k % 2 == 0 { 608 } else { 808 }));
    });
    let wrap_theirs = nanos(2000, |k| {
        theirs
            .set_style(troot, wrap_style(if k % 2 == 0 { 600.0 } else { 800.0 }))
            .unwrap();
        theirs.compute_layout(troot, t::Size::MAX_CONTENT).unwrap();
    });

    // Nesting: row { box, column { box, row { ... } } }.
    let mut ours = Tree::<1000>::new();
    let mut parent = ours.row(None, Style::new().padding(2).gap(2)).unwrap();
    let mut theirs: t::TaffyTree<()> = t::TaffyTree::new();
    let boxed = |tree: &mut t::TaffyTree<()>| {
        tree.new_leaf(t::Style {
            size: t::Size {
                width: t::Dimension::from_length(10.0),
                height: t::Dimension::from_length(10.0),
            },
            ..Default::default()
        })
        .unwrap()
    };
    let container = |dir: t::FlexDirection, kids: &[t::NodeId], tree: &mut t::TaffyTree<()>| {
        tree.new_with_children(
            t::Style {
                display: t::Display::Flex,
                flex_direction: dir,
                padding: t::Rect {
                    left: len(2.0),
                    right: len(2.0),
                    top: len(2.0),
                    bottom: len(2.0),
                },
                gap: t::Size {
                    width: len(2.0),
                    height: len(2.0),
                },
                ..Default::default()
            },
            kids,
        )
        .unwrap()
    };
    const DEPTH: usize = 60;
    let mut chain = Vec::new();
    for d in 0..DEPTH {
        ours.spacer(
            Some(parent),
            Style::new()
                .width(Length::Fixed(10))
                .height(Length::Fixed(10)),
        )
        .unwrap();
        let style = Style::new().padding(2).gap(2);
        parent = if d % 2 == 0 {
            ours.column(Some(parent), style).unwrap()
        } else {
            ours.row(Some(parent), style).unwrap()
        };
        chain.push(d);
    }
    ours.spacer(
        Some(parent),
        Style::new()
            .width(Length::Fixed(10))
            .height(Length::Fixed(10)),
    )
    .unwrap();
    // Taffy builds from the inside out.
    let mut inner = boxed(&mut theirs);
    for d in chain.into_iter().rev() {
        let leaf = boxed(&mut theirs);
        let dir = if d % 2 == 0 {
            t::FlexDirection::Column
        } else {
            t::FlexDirection::Row
        };
        inner = container(dir, &[leaf, inner], &mut theirs);
    }
    let leaf = boxed(&mut theirs);
    let troot = container(t::FlexDirection::Row, &[leaf, inner], &mut theirs);
    ours.update(&screen, &theme, bounds(2000));
    theirs.compute_layout(troot, t::Size::MAX_CONTENT).unwrap();
    // The root fills the screen, so compare the first nested container.
    let root = ours.root().unwrap();
    let first = ours
        .first_child(root)
        .and_then(|c| ours.next_sibling(c))
        .unwrap();
    assert_eq!(
        ours.rect(first).unwrap().h,
        theirs.layout(inner).unwrap().size.height as u32,
        "nested heights"
    );
    // A change at the bottom: the leaf of the deepest level changes size, every level above grows.
    let deepest = ours.first_child(parent).unwrap();
    let mut tdeep = inner;
    while let Ok(c) = theirs.child_at_index(tdeep, 1) {
        tdeep = c;
    }
    let nest_ours = nanos(5000, |k| {
        ours.set_style(
            deepest,
            Style::new()
                .width(Length::Fixed(10 + k % 2))
                .height(Length::Fixed(10)),
        );
        ours.update(&screen, &theme, bounds(2000));
    });
    let nest_theirs = nanos(5000, |k| {
        let mut s = theirs.style(tdeep).unwrap().clone();
        s.size.width = t::Dimension::from_length((10 + k % 2) as f32);
        theirs.set_style(tdeep, s).unwrap();
        theirs.compute_layout(troot, t::Size::MAX_CONTENT).unwrap();
    });

    println!("                    ours        taffy     ratio");
    println!(
        "600 wrapped   {:>9.1} µs {:>9.1} µs   {:.1}x",
        wrap_ours / 1e3,
        wrap_theirs / 1e3,
        wrap_theirs / wrap_ours
    );
    println!(
        "60 deep, leaf {:>9.1} µs {:>9.1} µs   {:.1}x",
        nest_ours / 1e3,
        nest_theirs / 1e3,
        nest_theirs / nest_ours
    );
}

/// The same 600-child flow with every child growing from a flex basis, so each wrapped line is actually solved.
#[test]
#[ignore = "a benchmark: run it by hand"]
fn flexible_wrapping() {
    let screen = sumie::new(8, 8).unwrap();
    let theme = Theme::CYBERDECK;
    let bounds = |w: u32| Rect::new(0, 0, w, 100_000);
    let mut tree = Tree::<1500>::new();
    let root = tree.column(None, Style::new().padding(4)).unwrap();
    let flow = tree
        .flow(Some(root), Style::new().gap(4).row_gap(4))
        .unwrap();
    let mut last = flow;
    for k in 0..600 {
        last = tree
            .spacer(
                Some(flow),
                Style::new()
                    .width(Length::Fill(1))
                    .basis(20 + (k * 37 % 60) as u16)
                    .height(Length::Fixed(16)),
            )
            .unwrap();
    }
    tree.update(&screen, &theme, bounds(808));
    assert!(tree.rect(last).unwrap().y > tree.rect(flow).unwrap().y);
    let elapsed = nanos(2000, |k| {
        tree.update(&screen, &theme, bounds(if k % 2 == 0 { 608 } else { 808 }))
    });
    println!("600 growing wrapped  {:.1} µs", elapsed / 1e3);
}

/// The row every list and menu is made of: an icon and a label. 200 of them in a column; a layout from scratch (the width changes),
/// and the cost of one label getting new text (only that row is laid out again). Ours only: Taffy needs a text measure for this.
#[test]
#[ignore = "a benchmark: run it by hand"]
fn icon_and_text_rows() {
    let screen = sumie::new(8, 8).unwrap();
    let theme = Theme::CYBERDECK;
    let bounds = |w: u32| Rect::new(0, 0, w, 100_000);
    let mut tree = Tree::<1000>::new();
    let root = tree.column(None, Style::new().padding(4).gap(2)).unwrap();
    let mut labels = Vec::new();
    for k in 0..200 {
        let row = tree
            .row(Some(root), Style::new().gap(6).align(CrossAlign::Center))
            .unwrap();
        tree.icon(Some(row), fusuma_icons::Icon::Check).unwrap();
        labels.push(
            tree.label(
                Some(row),
                &format!("Item number {k}"),
                fusuma_ui::TextRole::Body,
            )
            .unwrap(),
        );
    }
    tree.update(&screen, &theme, bounds(400));
    let scratch = nanos(2000, |k| {
        tree.update(&screen, &theme, bounds(if k % 2 == 0 { 400 } else { 420 }));
    });
    let before = tree.rect(labels[3]).unwrap().w;
    tree.set_text(labels[3], "A much longer text than before");
    tree.update(&screen, &theme, bounds(400));
    assert!(
        tree.rect(labels[3]).unwrap().w > before,
        "the label did not grow"
    );
    let mut flip = false;
    let one = nanos(5000, |k| {
        flip = !flip;
        tree.set_text(
            labels[(k as usize * 7) % 200],
            if flip { "Changed" } else { "Item" },
        );
        tree.update(&screen, &theme, bounds(400));
    });
    println!(
        "200 icon+text rows, from scratch {:7.1} µs",
        scratch / 1000.0
    );
    println!("one label's text changes         {:7.1} µs", one / 1000.0);
}

/// The same fixed-height column flow and its transposed legacy row flow.
#[test]
#[ignore = "a benchmark: run it by hand"]
fn column_wrap_against_transposed_row() {
    let screen = sumie::new(8, 8).unwrap();
    let theme = Theme::CYBERDECK;
    let mut row = Tree::<700>::new();
    let mut column = Tree::<700>::new();
    let row_style = |main| {
        Style::new()
            .width(Length::Fixed(main))
            .height(Length::Fixed(100_000))
            .gap(4)
            .row_gap(4)
    };
    let column_style = |main| {
        Style::new()
            .width(Length::Fixed(100_000))
            .height(Length::Fixed(main))
            .gap(4)
            .row_gap(4)
    };
    let r = row.flow(None, row_style(808)).unwrap();
    let c = column.column_flow(None, column_style(808)).unwrap();
    let mut pairs = Vec::new();
    for k in 0..600 {
        let main = 20 + k * 37 % 60;
        let a = row
            .spacer(
                Some(r),
                Style::new()
                    .width(Length::Fixed(main))
                    .height(Length::Fixed(16)),
            )
            .unwrap();
        let b = column
            .spacer(
                Some(c),
                Style::new()
                    .width(Length::Fixed(16))
                    .height(Length::Fixed(main)),
            )
            .unwrap();
        pairs.push((a, b));
    }
    row.update(&screen, &theme, Rect::new(0, 0, 808, 100_000));
    column.update(&screen, &theme, Rect::new(0, 0, 100_000, 808));
    for (a, b) in pairs {
        let (a, b) = (row.rect(a).unwrap(), column.rect(b).unwrap());
        assert_eq!((a.x, a.y, a.w, a.h), (b.y, b.x, b.h, b.w));
    }
    let mut row_bench = || {
        nanos(500, |k| {
            let main = if k % 2 == 0 { 608 } else { 808 };
            row.set_style(r, row_style(main));
            row.update(&screen, &theme, Rect::new(0, 0, main, 100_000));
        })
    };
    let mut col_bench = || {
        nanos(500, |k| {
            let main = if k % 2 == 0 { 608 } else { 808 };
            column.set_style(c, column_style(main));
            column.update(&screen, &theme, Rect::new(0, 0, 100_000, main));
        })
    };
    let (a, b) = if std::env::var_os("BENCH_COLUMN_FIRST").is_some() {
        let b = col_bench();
        (row_bench(), b)
    } else {
        (row_bench(), col_bench())
    };
    println!(
        "transposed 600-child row {:.3} µs column {:.3} µs",
        a / 1e3,
        b / 1e3
    );
}
