#![cfg(feature = "box-model")]
#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::cast_precision_loss
)]
//! Our grid (column tracks `Fixed`, `Fill` and `Auto`, spans, gaps, a gap of its own between rows, margins, `align`) against
//! Taffy's CSS grid. Every child is compared by where it starts and how tall it is; widths are not compared, because ours stretch to
//! the cell and a CSS item with a width of its own does not.

use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Length, NodeId, Style, Theme, Track, Tree};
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

#[derive(Clone, Copy, Debug)]
enum Col {
    Fixed(u16),
    Fill(u16),
    Auto,
}

#[derive(Debug)]
struct Kid {
    w: u32,
    h: u32,
    margin: u32,
    span: u8,
    /// How many rows it covers.
    rspan: u8,
}

#[derive(Debug)]
struct Case {
    w: u32,
    gap: u32,
    row_gap: u32,
    align: CrossAlign,
    cols: Vec<Col>,
    /// The height of every row: none (content), a length, or an equal share of a height the grid has.
    rows: Option<Col>,
    /// A first row of its own, this tall (taller than any child, which CSS would let spill).
    head: Option<u16>,
    h: u32,
    kids: Vec<Kid>,
}

fn case(r: &mut Rng) -> Case {
    let n = 1 + r.next(5) as usize;
    let cols: Vec<Col> = (0..n)
        .map(|_| match r.next(3) {
            0 => Col::Fixed(20 + r.next(120) as u16),
            1 => Col::Fill(1 + r.next(3) as u16),
            _ => Col::Auto,
        })
        .collect();
    let kids = (0..1 + r.next(12))
        .map(|_| Kid {
            w: 10 + r.next(80),
            h: 5 + r.next(60),
            margin: if r.next(3) == 0 { r.next(6) } else { 0 },
            rspan: if r.next(5) == 0 {
                2 + r.next(2) as u8
            } else {
                1
            },
            span: if r.next(4) == 0 {
                1 + r.next(n as u32) as u8
            } else {
                1
            },
        })
        .collect();
    let rows = match r.next(4) {
        0 => Some(Col::Fixed(10 + r.next(80) as u16)),
        1 => Some(Col::Fill(1)),
        _ => None,
    };
    let head = (r.next(4) == 0).then(|| 75 + r.next(40) as u16);
    let mut c = Case {
        rows,
        head,
        h: 200 + r.next(400),
        w: 300 + r.next(400),
        gap: r.next(9),
        row_gap: r.next(9),
        align: [
            CrossAlign::Start,
            CrossAlign::Center,
            CrossAlign::End,
            CrossAlign::Stretch,
        ][r.next(4) as usize],
        cols,
        kids,
    };
    // A child over rows is checked where CSS and ours agree on how the rows share it: auto rows, and a child at the start of its
    // area (CSS spreads what the child needs over the rows it covers; ours gives it to the last).
    if c.rows.is_some() || !matches!(c.align, CrossAlign::Start | CrossAlign::Stretch) {
        c.kids.iter_mut().for_each(|k| k.rspan = 1);
    }
    // To a child over rows the gaps between them are room it need not ask the rows for. Here its height is below the gap, so it never
    // makes its rows grow, which is the one thing the two do differently (see the unit tests for ours).
    if c.kids.iter().any(|k| k.rspan > 1) {
        c.row_gap = c.row_gap.max(7);
        for k in c.kids.iter_mut().filter(|k| k.rspan > 1) {
            k.h = 1 + k.h % 5;
            k.margin = 0;
        }
    }
    c
}

fn ours(c: &Case) -> Vec<Rect> {
    let mut tree = Tree::<64>::new();
    let tracks: Vec<Track> = c
        .cols
        .iter()
        .map(|k| match *k {
            Col::Fixed(p) => Track::fixed(p),
            Col::Fill(f) => Track::fill(f),
            Col::Auto => Track::AUTO,
        })
        .collect();
    // Inside a column, which takes the screen: a root takes the size of its screen, a child its own.
    let outer = tree.column(None, Style::new()).unwrap();
    let root = tree
        .grid_tracks(
            Some(outer),
            &tracks,
            Style::new()
                .width(Length::Fixed(c.w))
                .gap(c.gap)
                .row_gap(c.row_gap)
                .align(c.align)
                .rows(match c.rows {
                    Some(Col::Fixed(p)) => Track::fixed(p),
                    Some(Col::Fill(_)) => Track::fill(1),
                    _ => Track::AUTO,
                })
                .first_row(c.head.map_or(Track::EQUAL, Track::fixed))
                .height(if has_height(c) {
                    Length::Fixed(c.h)
                } else {
                    Length::Content
                }),
        )
        .unwrap();
    let ids: Vec<NodeId> = c
        .kids
        .iter()
        .map(|k| {
            let s = Style::new()
                .width(Length::Fixed(k.w))
                .height(Length::Fixed(k.h))
                .margin(k.margin as u8)
                .span(k.span)
                .row_span(k.rspan);
            tree.spacer(Some(root), s).unwrap()
        })
        .collect();
    let screen = fusuma_render_vello_cpu::new(8, 8).unwrap();
    tree.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, c.w, 4000));
    let o = tree.rect(root).unwrap();
    ids.iter()
        .map(|&id| {
            let r = tree.rect(id).unwrap();
            Rect::new(r.x - o.x, r.y - o.y, r.w, r.h)
        })
        .collect()
}

fn taffy(c: &Case) -> Vec<Rect> {
    let mut tree: t::TaffyTree<()> = t::TaffyTree::new();
    let len = t::LengthPercentage::from_length;
    let kids: Vec<_> = c
        .kids
        .iter()
        .map(|k| {
            let m = t::LengthPercentageAuto::from_length(k.margin as f32);
            tree.new_leaf(t::Style {
                size: t::Size {
                    width: t::Dimension::AUTO,
                    height: t::Dimension::from_length(k.h as f32),
                },
                // Our widths are the cell's; the content width a CSS item reports to an auto track is what it asks for.
                min_size: t::Size {
                    width: t::LengthPercentageAuto::from_length(k.w as f32),
                    height: t::LengthPercentageAuto::AUTO,
                },
                max_size: t::Size {
                    width: t::LengthPercentageAuto::from_length(k.w as f32),
                    height: t::LengthPercentageAuto::AUTO,
                },
                margin: t::Rect {
                    left: m,
                    right: m,
                    top: m,
                    bottom: m,
                },
                grid_column: t::span(u16::from(k.span)),
                grid_row: t::span(u16::from(k.rspan)),
                ..Default::default()
            })
            .unwrap()
        })
        .collect();
    let cols: Vec<t::GridTemplateComponent<String>> = c
        .cols
        .iter()
        .map(|k| match *k {
            Col::Fixed(p) => t::length(f32::from(p)),
            // `minmax(0, fr)`: a fill may be narrower than its content, as in our flex.
            Col::Fill(f) => t::minmax(t::length(0.0), t::fr(f32::from(f))),
            Col::Auto => t::auto(),
        })
        .collect();
    let root = tree
        .new_with_children(
            t::Style {
                display: t::Display::Grid,
                size: t::Size {
                    width: t::Dimension::from_length(c.w as f32),
                    height: if has_height(c) {
                        t::Dimension::from_length(c.h as f32)
                    } else {
                        t::Dimension::AUTO
                    },
                },
                grid_auto_rows: match c.rows {
                    Some(Col::Fixed(p)) => vec![t::length(f32::from(p))],
                    Some(Col::Fill(_)) => vec![t::minmax(t::length(0.0), t::fr(1.0))],
                    _ => vec![],
                },
                grid_template_rows: c
                    .head
                    .map(|h| t::length(f32::from(h)))
                    .into_iter()
                    .collect(),
                grid_template_columns: cols,
                gap: t::Size {
                    width: len(c.gap as f32),
                    height: len(c.row_gap as f32),
                },
                align_items: match c.align {
                    CrossAlign::Start => t::AlignItems::START,
                    CrossAlign::Center => t::AlignItems::CENTER,
                    CrossAlign::End => t::AlignItems::END,
                    _ => t::AlignItems::STRETCH,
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

/// Whether the grid has a height of its own: equal rows need one, and about half of the grids with auto rows have one (they grow by
/// an equal share each to fill it).
fn has_height(c: &Case) -> bool {
    match c.rows {
        Some(Col::Fill(_)) => true,
        None => c.h.is_multiple_of(2),
        _ => false,
    }
}

#[test]
fn grids_agree_with_taffys_css_grid() {
    let (seed, n) = plan();
    let mut r = Rng(seed);
    let (mut bad, mut first) = (0, None);
    for k in 0..n {
        let c = case(&mut r);
        // Known difference (about 1 in 1,300 random grids): several children that span two or more columns over several auto
        // ones, which CSS grows in two phases (base size, then growth limit) and we in one.
        if c.kids.iter().filter(|k| k.span >= 2).count() >= 2
            && c.cols.iter().filter(|k| matches!(k, Col::Auto)).count() >= 2
        {
            continue;
        }
        // A child taller than its fixed row: CSS lets it spill past the start edge under `End` and `Center`; ours starts at the edge.
        let row = match c.rows {
            Some(Col::Fixed(row)) => u32::from(row),
            _ => 0,
        };
        if c.kids.iter().any(|k| row > 0 && k.h + 2 * k.margin > row) {
            continue;
        }
        if matches!(c.rows, Some(Col::Fill(_))) {
            // How many rows the children make, and whether one of them is taller than an equal share.
            let n = c.cols.len() as u8;
            let (mut rows, mut col) = (0u32, 0u8);
            for k in &c.kids {
                let span = k.span.min(n);
                if col + span > n {
                    col = 0;
                }
                rows += u32::from(col == 0);
                col = (col + span) % n;
            }
            let head = c.head.map_or(0, u32::from);
            let rest = rows - u32::from(c.head.is_some());
            let share = c.h.saturating_sub(c.row_gap * (rows - 1) + head) / rest.max(1);
            if c.kids.iter().any(|k| k.h + 2 * k.margin > share) {
                continue;
            }
        }
        let (a, b) = (ours(&c), taffy(&c));
        let same = a.iter().zip(&b).all(|(a, b)| {
            (a.x - b.x).abs() <= 2 && (a.y - b.y).abs() <= 1 && a.h.abs_diff(b.h) <= 1
        });
        if !same {
            bad += 1;
            if first.is_none() {
                first = Some((k, format!("{c:#?}\nours  {a:?}\ntaffy {b:?}")));
            }
        }
    }
    // Known: about 1 in 20,000 grids with auto columns and one spanning child, where CSS sizes the tracks in two phases (base size,
    // then growth limit) and we in one. More than a handful means something broke.
    if let (true, Some((k, text))) = (bad > 5 * n / 20_000, first) {
        panic!("{bad} of {n} cases (seed {seed}) differ; first is #{k}: {text}");
    }
}
