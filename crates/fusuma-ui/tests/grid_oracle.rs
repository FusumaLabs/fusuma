//! Our grid (column tracks `Fixed`, `Fill` and `Auto`, spans, gaps, a gap of its own between rows, margins, `align`, `justify-items`
//! and `justify-self`) against Taffy's CSS grid. Every child is compared by where it is and how big it is. Half of the children have
//! a width of its own (which CSS keeps) and half have none (they fill their cell unless `justify` puts them at their own size).
#![cfg(feature = "box-model")]
#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::cast_precision_loss
)]

use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Justify, Length, NodeId, SelfAlign, Style, Theme, Track, Tree};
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

/// How a child is wide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// `w` pixels, which CSS keeps.
    Fixed,
    /// `w` percent (10 to 90) of its cell.
    Percent,
    /// None of its own: it asks for `w` as a least width and fills its cell.
    Fills,
}

#[derive(Debug)]
struct Kid {
    w: u32,
    h: u32,
    /// The margin on each side: left, top, right, bottom.
    margin: [u32; 4],
    span: u8,
    /// How many rows it covers.
    rspan: u8,
    /// How it is wide.
    look: Look,
    /// Its own `justify-self`.
    justify: Option<SelfAlign>,
    /// Its own `align-self` (only for a child of one row: over rows the two share the height their own way).
    align: Option<SelfAlign>,
}

impl Kid {
    /// The percent of a `Look::Percent` child.
    fn pct(&self) -> u8 {
        10 + (self.w % 81) as u8
    }
}

/// A place in the cell, drawn for the grid or for a child.
fn place(r: &mut Rng) -> SelfAlign {
    [
        SelfAlign::Start,
        SelfAlign::Center,
        SelfAlign::End,
        SelfAlign::Stretch,
    ][r.next(4) as usize]
}

/// The same place for Taffy.
fn css(p: SelfAlign) -> t::AlignItems {
    match p {
        SelfAlign::Center => t::AlignItems::CENTER,
        SelfAlign::End => t::AlignItems::END,
        SelfAlign::Stretch => t::AlignItems::STRETCH,
        _ => t::AlignItems::START,
    }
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
    /// The grid's `justify-items`.
    items: Option<SelfAlign>,
    h: u32,
    /// The grid's `align-content`: where its auto rows sit in a height that is taller than they are.
    content: Justify,
    /// `grid-auto-flow: row dense` (ours needs the `alloc` feature for it; without, the flow is the plain one).
    dense: bool,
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
            margin: if r.next(3) == 0 {
                [r.next(6), r.next(6), r.next(6), r.next(6)]
            } else {
                [0; 4]
            },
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
            look: [Look::Fixed, Look::Percent, Look::Fills][r.next(3) as usize],
            justify: (r.next(4) == 0).then(|| place(r)),
            align: (r.next(3) == 0).then(|| place(r)),
        })
        .collect();
    let rows = match r.next(4) {
        0 => Some(Col::Fixed(10 + r.next(80) as u16)),
        1 => Some(Col::Fill(1)),
        _ => None,
    };
    let head = (r.next(4) == 0).then(|| 75 + r.next(40) as u16);
    let items = (r.next(3) == 0).then(|| place(r));
    let mut c = Case {
        rows,
        head,
        items,
        h: 200 + r.next(400),
        content: Justify::Start,
        dense: cfg!(feature = "alloc") && r.next(3) == 0,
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
    c.kids
        .iter_mut()
        .filter(|k| k.rspan > 1)
        .for_each(|k| k.align = None);
    // `align-content` is drawn for a grid with a height and auto rows only, and rows one cell tall (the rest is checked above).
    if c.rows.is_none() && c.head.is_none() && has_height(&c) && c.kids.iter().all(|k| k.rspan == 1)
    {
        c.content = [
            Justify::Start,
            Justify::Center,
            Justify::End,
            Justify::SpaceBetween,
            Justify::SpaceAround,
            Justify::SpaceEvenly,
        ][r.next(6) as usize];
    }
    // To a child over rows the gaps between them are room it need not ask the rows for. Here its height is below the gap, so it never
    // makes its rows grow, which is the one thing the two do differently (see the unit tests for ours).
    if c.kids.iter().any(|k| k.rspan > 1) {
        c.row_gap = c.row_gap.max(7);
        for k in c.kids.iter_mut().filter(|k| k.rspan > 1) {
            k.h = 1 + k.h % 5;
            k.margin = [0; 4];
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
                .dense(c.dense)
                .align_content(c.content)
                .justify_items(c.items.unwrap_or(SelfAlign::Auto))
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
            let mut s = Style::new()
                .height(Length::Fixed(k.h))
                .margin_sides(
                    k.margin[0] as u8,
                    k.margin[1] as u8,
                    k.margin[2] as u8,
                    k.margin[3] as u8,
                )
                .span(k.span)
                .row_span(k.rspan);
            s = match k.look {
                Look::Fixed => s.width(Length::Fixed(k.w)),
                Look::Percent => s.width(Length::Percent(k.pct())),
                Look::Fills => s.min_size(k.w as u16, 0),
            };
            if let Some(j) = k.justify {
                s = s.justify_self(j);
            }
            if let Some(a) = k.align {
                s = s.align_self(a);
            }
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
            let m = |i: usize| t::LengthPercentageAuto::from_length(k.margin[i] as f32);
            let own = t::LengthPercentageAuto::from_length(k.w as f32);
            tree.new_leaf(t::Style {
                size: t::Size {
                    width: match k.look {
                        Look::Fixed => t::Dimension::from_length(k.w as f32),
                        Look::Percent => t::Dimension::percent(f32::from(k.pct()) / 100.0),
                        Look::Fills => t::Dimension::AUTO,
                    },
                    height: t::Dimension::from_length(k.h as f32),
                },
                // A child with no width of its own asks for `w` as a least width: what an auto track is made of.
                min_size: t::Size {
                    width: if k.look == Look::Fills {
                        own
                    } else {
                        t::LengthPercentageAuto::AUTO
                    },
                    height: t::LengthPercentageAuto::AUTO,
                },
                justify_self: k.justify.map(css),
                align_self: k.align.map(css),
                margin: t::Rect {
                    left: m(0),
                    top: m(1),
                    right: m(2),
                    bottom: m(3),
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
                grid_auto_flow: if c.dense {
                    t::GridAutoFlow::RowDense
                } else {
                    t::GridAutoFlow::Row
                },
                gap: t::Size {
                    width: len(c.gap as f32),
                    height: len(c.row_gap as f32),
                },
                justify_items: c.items.map_or_else(t::AlignItems::default, css),
                align_content: match c.content {
                    Justify::Start => t::AlignContent::NORMAL,
                    Justify::Center => t::AlignContent::CENTER,
                    Justify::End => t::AlignContent::END,
                    Justify::SpaceBetween => t::AlignContent::SPACE_BETWEEN,
                    Justify::SpaceAround => t::AlignContent::SPACE_AROUND,
                    Justify::SpaceEvenly => t::AlignContent::SPACE_EVENLY,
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
    let (mut bad, mut first) = (0, Vec::new());
    for k in 0..n {
        let c = case(&mut r);
        // A child taller than its fixed row: CSS lets it spill past the start edge under `End` and `Center`; ours starts at the edge.
        let row = match c.rows {
            Some(Col::Fixed(row)) => u32::from(row),
            _ => 0,
        };
        if c.kids
            .iter()
            .any(|k| row > 0 && k.h + k.margin[1] + k.margin[3] > row)
        {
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
            if c.kids
                .iter()
                .any(|k| k.h + k.margin[1] + k.margin[3] > share)
            {
                continue;
            }
        }
        let (a, b) = (ours(&c), taffy(&c));
        // Rows taller than the grid: CSS lets `center` and `end` spill above the start edge; ours stops at the edge.
        if c.content != Justify::Start && b.iter().any(|r| r.y < 0) {
            continue;
        }
        let same = c.kids.iter().zip(a.iter().zip(&b)).all(|(k, (a, b))| {
            // A child wider than its cell (a width of its own, or a least width, in a narrow fill column): ours is narrowed to the
            // cell, CSS lets it spill (to the right, or past both edges for `center`), so only where it starts is compared, and not
            // at all when it is placed in the middle or at the end.
            let narrowed = a.w < b.w
                && match k.look {
                    Look::Fixed => b.w == k.w,
                    Look::Percent => true,
                    Look::Fills => b.w >= k.w,
                };
            // A percent of a column that is a pixel or two off is a pixel or so more off (and CSS rounds both edges of a box, we the
            // start and the size).
            let slack = if k.look == Look::Percent { 2 } else { 1 };
            let wide = narrowed || a.w.abs_diff(b.w) <= slack;
            // Nothing to compare where there is no room: a box with no width in a cell narrower than its margins.
            let none = a.w == 0 && b.w == 0;
            let at = none
                || narrowed
                    && matches!(
                        k.justify.or(c.items),
                        Some(SelfAlign::Center | SelfAlign::End)
                    );
            wide && (at || (a.x - b.x).abs() <= 2)
                && (a.y - b.y).abs() <= 1
                && a.h.abs_diff(b.h) <= 1
        });
        if !same {
            bad += 1;
            if first.len() < 3 {
                first.push(format!("#{k}: {c:?}\nours  {a:?}\ntaffy {b:?}"));
            }
        }
    }
    // Known: about 1 in 50,000 grids with several auto columns and children spanning two or more of them, where CSS sizes the tracks
    // in more steps (base size, growth limit, then the free space) than we do, so a column can differ by a pixel or two. More than a
    // handful means something broke.
    println!("{bad} of {n} cases differ (seed {seed})");
    if bad > 5 * n / 20_000 {
        panic!(
            "{bad} of {n} cases (seed {seed}) differ; the first ones:\n{}",
            first.join("\n\n")
        );
    }
}
