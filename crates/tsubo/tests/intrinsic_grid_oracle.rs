//! Intrinsic (content-width) grids: the columns `tsubo` sizes for a grid with no
//! width of its own against an independent model of the CSS grid sizing
//! algorithm, and the same grids laid out against Taffy.
//!
//! The model below is written from CSS Grid §12.4–§12.7 (initialize track
//! sizes, resolve intrinsic track sizes, maximize tracks, expand flexible
//! tracks) in `f32`, independently of the production integer code: no shared
//! helper, a different kind of number, and the steps in the order the spec
//! states them. It is what makes a failure report a rule that is wrong rather
//! than a walk that disagrees with itself.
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
use tsubo::wrap::{Cell, Cells, Wrap};
use tsubo::{CrossAlign, Length, Rect, SelfAlign, Size, Track};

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

// ---------------------------------------------------------------- the model

/// One column of the model, in the same kinds the compact `Track` can name.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ref {
    /// Exactly this wide.
    Fixed(f32),
    /// As wide as its children ask.
    Auto,
    /// Between a fixed minimum and a fixed maximum.
    MinMax(f32, f32),
    /// A share of the free space, in proportion to the weight.
    Fill(f32),
}

/// One child of the model: the column it starts in, how many it covers and the
/// outer width it asks for (its content or its own width, plus its margins).
type Item = (usize, usize, f32);

/// The columns CSS gives a grid that is as wide as its content.
fn model(tracks: &[Ref], gap: f32, items: &[Item]) -> Vec<f32> {
    let n = tracks.len();
    // §12.4: fixed and bounded columns start at their minimum, an auto column at
    // zero with no growth limit yet, a flexible column at zero and flexible.
    let mut base = vec![0.0f32; n];
    let mut limit = vec![f32::INFINITY; n];
    let mut weight = vec![None; n];
    for (k, track) in tracks.iter().enumerate() {
        match *track {
            Ref::Fixed(px) => {
                base[k] = px;
                limit[k] = px;
            }
            Ref::MinMax(min, max) => {
                base[k] = min;
                limit[k] = max;
            }
            Ref::Auto => {}
            Ref::Fill(fr) => weight[k] = Some(fr),
        }
    }
    // §12.5 step 2: a single-column child sets its column's base and growth
    // limit. A column with no child keeps the growth limit it started with
    // (infinity), which is where a later span's need flows first.
    for &(start, span, outer) in items {
        if span == 1 && matches!(tracks[start], Ref::Auto) {
            base[start] = base[start].max(outer);
            limit[start] = limit[start].min(outer);
        }
    }
    // §12.5 step 3: the shortest spans first, and only spans that cross no
    // flexible column. The need goes to the columns that can still grow: the
    // ones with no limit before the ones that reached theirs.
    for span in 2..=n {
        for &(start, item_span, outer) in items {
            if item_span != span || start + span > n {
                continue;
            }
            let range = start..start + span;
            if range.clone().any(|k| weight[k].is_some()) {
                continue;
            }
            let have: f32 = range.clone().map(|k| base[k]).sum::<f32>() + gap * (span - 1) as f32;
            let need = (outer - have).max(0.0);
            let auto = |k: usize| matches!(tracks[k], Ref::Auto);
            let free = |k: usize| auto(k) && limit[k] == f32::INFINITY;
            let grows: Vec<usize> = if range.clone().any(&free) {
                range.clone().filter(|&k| free(k)).collect()
            } else {
                range.clone().filter(|k| auto(*k)).collect()
            };
            if need == 0.0 || grows.is_empty() {
                continue;
            }
            let each = need / grows.len() as f32;
            for k in grows {
                base[k] += each;
            }
        }
    }
    // §12.6: with no definite size to fill, every column reaches its growth limit.
    for (k, track) in tracks.iter().enumerate() {
        if let Ref::MinMax(_, max) = *track {
            base[k] = base[k].max(max);
        }
    }
    // §12.7: one fraction for the grid, the largest any child that crosses a
    // flexible column needs of the columns it does not.
    let mut fraction: f32 = 0.0;
    for &(start, span, outer) in items {
        if start + span > n {
            continue;
        }
        let range = start..start + span;
        let weights: f32 = range.clone().filter_map(|k| weight[k]).sum();
        if weights <= 0.0 {
            continue;
        }
        let taken: f32 = range
            .clone()
            .filter(|&k| weight[k].is_none())
            .map(|k| base[k])
            .sum::<f32>()
            + gap * (span - 1) as f32;
        fraction = fraction.max((outer - taken).max(0.0) / weights);
    }
    for k in 0..n {
        if let Some(w) = weight[k] {
            base[k] = fraction * w;
        }
    }
    base
}

/// The columns each child starts in and covers, in source order: the first free
/// place in the row, else the start of the next one. Every child of this corpus
/// covers one row, so no column of a later row is taken by a child from an
/// earlier one.
fn places(cols: usize, spans: &[usize]) -> Vec<(usize, usize)> {
    let (mut col, mut out) = (0, Vec::with_capacity(spans.len()));
    for &span in spans {
        let span = span.clamp(1, cols);
        if col + span > cols {
            col = 0;
        }
        out.push((col, span));
        col += span;
        if col >= cols {
            col = 0;
        }
    }
    out
}

// ------------------------------------------------------------- the fixtures

/// A child: content width, margins, columns covered, whether its width is its
/// own, and its own place in the cell.
type Kid = (u32, [u32; 4], u8, bool, Option<SelfAlign>);

fn kid(r: &mut Rng, cols: usize) -> Kid {
    (
        10 + r.next(80),
        if r.next(3) == 0 {
            [r.next(6), r.next(6), r.next(6), r.next(6)]
        } else {
            [0; 4]
        },
        // A span of one, or any span up to the whole row.
        if r.next(3) == 0 {
            0
        } else {
            1 + r.next(cols as u32) as u8
        },
        r.next(2) == 0,
        (r.next(4) == 0).then(|| {
            [
                SelfAlign::Start,
                SelfAlign::Center,
                SelfAlign::End,
                SelfAlign::Stretch,
            ][r.next(4) as usize]
        }),
    )
}

/// A grid: its columns, the gap, and its children.
struct Fixture {
    tracks: Vec<Track>,
    gap: u32,
    kids: Vec<Kid>,
    align: CrossAlign,
    items: Option<SelfAlign>,
}

fn fixture(r: &mut Rng) -> Fixture {
    let cols = 1 + r.next(5) as usize;
    let tracks: Vec<Track> = (0..cols)
        .map(|_| match r.next(4) {
            0 => Track::fixed(20 + r.next(120) as u16),
            1 => Track::fill(1 + r.next(3) as u16),
            2 => Track::AUTO,
            _ => {
                let min = r.next(100) as u16;
                Track::minmax(min, min + r.next(29) as u16).unwrap()
            }
        })
        .collect();
    let kids = (0..1 + r.next(8)).map(|_| kid(r, cols)).collect();
    Fixture {
        tracks,
        gap: r.next(9),
        kids,
        align: [
            CrossAlign::Start,
            CrossAlign::Center,
            CrossAlign::End,
            CrossAlign::Stretch,
        ][r.next(4) as usize],
        items: (r.next(3) == 0).then(|| {
            [
                SelfAlign::Start,
                SelfAlign::Center,
                SelfAlign::End,
                SelfAlign::Stretch,
            ][r.next(4) as usize]
        }),
    }
}

impl Fixture {
    fn ref_tracks(&self) -> Vec<Ref> {
        self.tracks
            .iter()
            .map(|track| match track.size() {
                tsubo::TrackSize::Fixed(px) => Ref::Fixed(f32::from(px)),
                tsubo::TrackSize::Fill(fr) => Ref::Fill(f32::from(fr)),
                tsubo::TrackSize::MinMax(min, max) => Ref::MinMax(f32::from(min), f32::from(max)),
                _ => Ref::Auto,
            })
            .collect()
    }

    fn spans(&self) -> Vec<usize> {
        self.kids
            .iter()
            .map(|k| if k.2 == 0 { 1 } else { usize::from(k.2) })
            .collect()
    }

    fn items(&self) -> Vec<Item> {
        let at = places(self.tracks.len(), &self.spans());
        self.kids
            .iter()
            .zip(at)
            .map(|((w, m, _, own, _), (start, span))| {
                let _ = own;
                (start, span, *w as f32 + (m[0] + m[2]) as f32)
            })
            .collect()
    }

    fn cells(&self) -> Vec<Cell> {
        let spans = self.spans();
        self.kids
            .iter()
            .zip(spans)
            .map(|((w, m, _, _, _), span)| Cell {
                size: Size::new(*w, 10),
                margin: *m,
                span: span as u32,
                rows: 1,
            })
            .collect()
    }

    fn wrap(&self) -> Wrap {
        let mut tracks = [Track::EQUAL; 8];
        tracks[..self.tracks.len()].copy_from_slice(&self.tracks);
        Wrap {
            tracks,
            ..Wrap::grid(self.tracks.len() as u8, self.gap)
        }
    }

    /// The columns the production rule gives this grid.
    fn ours(&self) -> Vec<u32> {
        let cells = self.cells();
        let cols = self.wrap().cols(&Kids(&cells), u32::MAX, true, None);
        (0..self.tracks.len() as u32)
            .map(|k| cols.width(k))
            .collect()
    }

    /// The grid's width and its children's rectangles, laid out by the tree walk.
    fn tree(&self) -> (u32, Vec<Rect>) {
        let mut tree = Tree::new(self);
        layout(&mut tree, 0, Rect::new(0, 0, 4000, 4000));
        (tree.rect(1).w, tree.rects[2..].to_vec())
    }
}

/// The columns of a grid read from caller-owned cells.
struct Kids<'a>(&'a [Cell]);

impl Cells for Kids<'_> {
    type Id = usize;
    fn first(&self) -> Option<usize> {
        (!self.0.is_empty()).then_some(0)
    }
    fn after(&self, id: usize) -> Option<usize> {
        (id + 1 < self.0.len()).then_some(id + 1)
    }
    fn cell(&self, id: usize) -> Cell {
        self.0[id]
    }
}

/// Root (0): a column of no fixed width. Grid (1): no fixed width either. Its
/// children (2..).
struct Tree {
    styles: Vec<Style>,
    content: Vec<Size>,
    measured: Vec<Size>,
    rects: Vec<Rect>,
    rows: [u8; 64],
}

impl Tree {
    fn new(f: &Fixture) -> Self {
        let mut tracks = [Track::EQUAL; 8];
        tracks[..f.tracks.len()].copy_from_slice(&f.tracks);
        let mut styles = vec![
            Style {
                axis: tsubo::Axis::Column,
                ..Style::DEFAULT
            },
            Style {
                cols: f.tracks.len() as u8,
                tracks,
                width: Length::Content,
                gap: f.gap,
                align: f.align,
                justify_items: f.items.unwrap_or(SelfAlign::Auto),
                ..Style::DEFAULT
            },
        ];
        let mut content = vec![Size::default(); 2];
        for &(w, m, span, own, place) in &f.kids {
            styles.push(Style {
                width: if own {
                    Length::Fixed(w)
                } else {
                    Length::Content
                },
                height: Length::Fixed(10),
                margin: m,
                span,
                justify_self: place.unwrap_or(SelfAlign::Auto),
                ..Style::DEFAULT
            });
            content.push(Size::new(w, 0));
        }
        let n = styles.len();
        Self {
            styles,
            content,
            measured: vec![Size::default(); n],
            rects: vec![Rect::default(); n],
            rows: [0; 64],
        }
    }
}

impl Nodes for Tree {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        match id {
            0 => None,
            1 => Some(0),
            _ => Some(1),
        }
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        match id {
            0 => Some(1),
            1 => (self.styles.len() > 2).then_some(2),
            _ => None,
        }
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id >= 2 && id + 1 < self.styles.len()).then_some(id + 1)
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
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, rect: Rect) {
        self.rects[id] = rect;
    }
    fn scratch(&mut self) -> &mut [u8] {
        &mut self.rows
    }
}

/// The same grid in Taffy: its width and its children's rectangles relative to
/// its own origin.
fn taffy(f: &Fixture) -> (u32, Vec<Rect>) {
    let mut tree: t::TaffyTree<()> = t::TaffyTree::new();
    let mut ids = Vec::new();
    for &(w, m, span, own, place) in &f.kids {
        let side = |k: usize| t::LengthPercentageAuto::from_length(m[k] as f32);
        ids.push(
            tree.new_leaf(t::Style {
                size: t::Size {
                    width: if own {
                        t::Dimension::from_length(w as f32)
                    } else {
                        t::Dimension::AUTO
                    },
                    height: t::Dimension::from_length(10.0),
                },
                // A content width the child asks for: its max-content contribution.
                min_size: t::Size {
                    width: if own {
                        t::LengthPercentageAuto::AUTO
                    } else {
                        t::LengthPercentageAuto::from_length(w as f32)
                    },
                    height: t::LengthPercentageAuto::AUTO,
                },
                justify_self: place.map(|p| match p {
                    SelfAlign::Center => t::AlignItems::CENTER,
                    SelfAlign::End => t::AlignItems::END,
                    SelfAlign::Stretch => t::AlignItems::STRETCH,
                    _ => t::AlignItems::START,
                }),
                margin: t::Rect {
                    left: side(0),
                    top: side(1),
                    right: side(2),
                    bottom: side(3),
                },
                grid_column: t::span(u16::from(span.max(1))),
                ..Default::default()
            })
            .unwrap(),
        );
    }
    let cols: Vec<t::GridTemplateComponent<String>> = f
        .tracks
        .iter()
        .map(|k| match k.size() {
            tsubo::TrackSize::Fixed(p) => t::length(f32::from(p)),
            tsubo::TrackSize::Fill(fr) => t::minmax(t::length(0.0), t::fr(f32::from(fr))),
            tsubo::TrackSize::MinMax(min, max) => {
                t::minmax(t::length(f32::from(min)), t::length(f32::from(max)))
            }
            _ => t::auto(),
        })
        .collect();
    let grid = tree
        .new_with_children(
            t::Style {
                display: t::Display::Grid,
                size: t::Size {
                    width: t::Dimension::AUTO,
                    height: t::Dimension::AUTO,
                },
                grid_template_columns: cols,
                gap: t::Size {
                    width: t::LengthPercentage::from_length(f.gap as f32),
                    height: t::LengthPercentage::from_length(0.0),
                },
                justify_items: f.items.map_or_else(t::AlignItems::default, |p| match p {
                    SelfAlign::Center => t::AlignItems::CENTER,
                    SelfAlign::End => t::AlignItems::END,
                    SelfAlign::Stretch => t::AlignItems::STRETCH,
                    _ => t::AlignItems::START,
                }),
                align_items: match f.align {
                    CrossAlign::Start => t::AlignItems::START,
                    CrossAlign::Center => t::AlignItems::CENTER,
                    CrossAlign::End => t::AlignItems::END,
                    CrossAlign::Stretch | CrossAlign::Baseline => t::AlignItems::STRETCH,
                },
                ..Default::default()
            },
            &ids,
        )
        .unwrap();
    let root = tree
        .new_with_children(
            t::Style {
                flex_direction: t::FlexDirection::Column,
                ..Default::default()
            },
            &[grid],
        )
        .unwrap();
    tree.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
    let origin = tree.layout(grid).unwrap();
    let at = ids
        .iter()
        .map(|&id| {
            let l = tree.layout(id).unwrap();
            Rect::new(
                (l.location.x - origin.location.x).round() as i32,
                (l.location.y - origin.location.y).round() as i32,
                l.size.width.round() as u32,
                l.size.height.round() as u32,
            )
        })
        .collect();
    (origin.size.width.round() as u32, at)
}

// -------------------------------------------------------------- comparisons

/// Whether a span of this grid crosses a column that an earlier span already
/// grew. Taffy 0.15 freezes such a column at the size the earlier span gave it,
/// while CSS gives a column with no growth limit (no child of one column of its
/// own) an equal share of every span's need; ours and the model do the latter.
/// Those grids stay with the model oracle, the rest are asked of Taffy too.
fn later_span_over_grown_columns(f: &Fixture) -> bool {
    let tracks = f.ref_tracks();
    let items = f.items();
    let n = tracks.len();
    let gap = f.gap as f32;
    let mut base = vec![0.0f32; n];
    let mut limit = vec![f32::INFINITY; n];
    for (k, track) in tracks.iter().enumerate() {
        match *track {
            Ref::Fixed(px) => {
                base[k] = px;
                limit[k] = px;
            }
            Ref::MinMax(min, _) => base[k] = min,
            Ref::Auto | Ref::Fill(_) => {}
        }
    }
    for &(start, span, outer) in &items {
        if span == 1 && matches!(tracks[start], Ref::Auto) {
            base[start] = base[start].max(outer);
            limit[start] = limit[start].min(outer);
        }
    }
    let mut grown = vec![false; n];
    let mut diverges = false;
    for span in 2..=n {
        for &(start, item_span, outer) in &items {
            if item_span != span || start + span > n {
                continue;
            }
            let range = start..start + span;
            if range.clone().any(|k| matches!(tracks[k], Ref::Fill(_))) {
                continue;
            }
            if range.clone().any(|k| grown[k]) {
                diverges = true;
            }
            let have: f32 = range.clone().map(|k| base[k]).sum::<f32>() + gap * (span - 1) as f32;
            let need = (outer - have).max(0.0);
            let auto = |k: usize| matches!(tracks[k], Ref::Auto);
            let free = |k: usize| auto(k) && limit[k] == f32::INFINITY;
            let grows: Vec<usize> = if range.clone().any(&free) {
                range.clone().filter(|&k| free(k)).collect()
            } else {
                range.clone().filter(|&k| auto(k)).collect()
            };
            if need == 0.0 || grows.is_empty() {
                continue;
            }
            let each = need / grows.len() as f32;
            for k in grows {
                base[k] += each;
                grown[k] = true;
            }
        }
    }
    diverges
}

/// Where a difference is: the columns the model gives this grid, ours, and the
/// largest gap between them.
fn column_delta(f: &Fixture) -> (Vec<f32>, Vec<u32>, u32) {
    let model = model(&f.ref_tracks(), f.gap as f32, &f.items());
    let ours = f.ours();
    let worst = model
        .iter()
        .zip(&ours)
        .map(|(a, b)| a.round() as i64 - i64::from(*b))
        .map(|d| d.unsigned_abs() as u32)
        .max()
        .unwrap_or(0);
    (model, ours, worst)
}

fn describe(f: &Fixture, model: &[f32], ours: &[u32]) -> String {
    format!(
        "gap {} {:?} items {:?}\ntracks {:?}\nkids   {:?}\nmodel  {model:?}\nours   {ours:?}",
        f.gap,
        f.align,
        f.items,
        f.tracks.iter().map(|k| k.size()).collect::<Vec<_>>(),
        f.kids,
    )
}

/// The CSS grid oracle: a grid with no width of its own must get the columns the
/// model gives it, and the width the tree walk then gives the grid must be the
/// sum of those columns and the gaps between them.
///
/// The model carries fractions and the rule carries integers, so a column may be
/// a pixel off. Where several spans over the same auto columns are distributed in
/// turn, each round's remainder is a whole pixel in the rule and a fraction in
/// the model: one column can end up two pixels off. The grid's own width stays
/// exact there, because every round hands out the same total. A column more than
/// two pixels off, or a grid wider or narrower than its columns, is a failure.
#[test]
fn intrinsic_columns_agree_with_the_css_model() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let (mut bad, mut first, mut worst_delta, mut worst) =
        (0u32, String::new(), 0u32, String::new());
    let (mut one, mut two) = (0u32, 0u32);
    for n in 0..cases {
        let f = fixture(&mut r);
        let (model, ours, delta) = column_delta(&f);
        let model_total = model.iter().sum::<f32>() + f.gap as f32 * (model.len() - 1) as f32;
        let width = f.tree().0;
        let off = model_total.round() as i64 - i64::from(width);
        if delta > worst_delta || off.abs() > 1 {
            worst_delta = delta.max(worst_delta);
            worst = format!(
                "#{n}: delta {delta}, width {width} vs {model_total}\n{}",
                describe(&f, &model, &ours)
            );
        }
        if delta > 2 || off.abs() > 1 {
            if bad == 0 {
                first = format!(
                    "#{n}: delta {delta}, width {width} vs {model_total}\n{}",
                    describe(&f, &model, &ours)
                );
            }
            bad += 1;
        }
        one += u32::from(delta == 1);
        two += u32::from(delta == 2);
    }
    eprintln!(
        "intrinsic columns (seed {seed}, cases {cases}): failure={bad} one_off={one} two_off={two}; max_delta={worst_delta}; worst={worst}"
    );
    assert_eq!(
        bad, 0,
        "{bad} of {cases} intrinsic grids disagree with the model (seed {seed}); the first:\n{first}"
    );
}

/// Taffy on the same grids. Its track *positions* are what it can be asked for:
/// the width of its own box is left out because Taffy 0.15 reports a container
/// narrower than the columns it then places children in when a span grows them
/// (see `taffy_container_width_is_not_authoritative`).
#[test]
fn intrinsic_grids_agree_with_taffys_css_grid() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let (mut bad, mut first, mut worst_delta, mut worst) =
        (0u32, String::new(), 0u32, String::new());
    let mut wide = 0u32;
    let mut left_out = 0u32;
    for n in 0..cases {
        let f = fixture(&mut r);
        if later_span_over_grown_columns(&f) {
            left_out += 1;
            continue;
        }
        let (_, ours) = f.tree();
        let (width, theirs) = taffy(&f);
        let mut delta = 0;
        let mut same = true;
        for (kid, (a, b)) in f.kids.iter().zip(ours.iter().zip(&theirs)) {
            delta = delta.max(a.x.abs_diff(b.x)).max(a.w.abs_diff(b.w));
            // A child whose own width is wider than its column overflows: our
            // walk leaves it in the cell, Taffy keeps its width at the start.
            let narrowed = a.w < b.w && b.w >= kid.0;
            let none = a.w == 0 && b.w == 0;
            let at = none
                || narrowed
                    && matches!(kid.4.or(f.items), Some(SelfAlign::Center | SelfAlign::End));
            same &= (narrowed || a.w.abs_diff(b.w) <= 1) && (at || (a.x - b.x).abs() <= 2);
        }
        if delta > worst_delta {
            worst_delta = delta;
            worst = format!(
                "#{n}: delta {delta}, ours {ours:?}, taffy {theirs:?}, widths {} vs {width}\n{}",
                f.tree().0,
                describe(
                    &f,
                    &model(&f.ref_tracks(), f.gap as f32, &f.items()),
                    &f.ours()
                )
            );
        }
        if !same {
            if bad == 0 {
                first = format!(
                    "#{n}: ours {ours:?}, taffy {theirs:?}, widths {} vs {width}\n{}",
                    f.tree().0,
                    describe(
                        &f,
                        &model(&f.ref_tracks(), f.gap as f32, &f.items()),
                        &f.ours()
                    )
                );
            }
            bad += 1;
        }
        if width.abs_diff(f.tree().0) > 1 {
            wide += 1;
        }
    }
    eprintln!(
        "intrinsic grids vs Taffy (seed {seed}, cases {cases}): failure={bad}; left_out={left_out}; container_width_off={wide}; max_delta={worst_delta}; worst={worst}"
    );
    assert_eq!(
        bad, 0,
        "{bad} of {cases} grids differ (seed {seed}); the first:\n{first}"
    );
}

/// What a grid is measured to be, it is then placed at: laying the same grid out
/// at the width its own columns add up to must not move a column. This is the
/// measure-then-place seam in one walk, not a comparison between the two walks.
#[test]
fn intrinsic_columns_survive_the_definite_place_pass() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let (mut bad, mut first) = (0u32, String::new());
    for n in 0..cases {
        let f = fixture(&mut r);
        let cells = f.cells();
        let wrap = f.wrap();
        let natural = wrap.cols(&Kids(&cells), u32::MAX, true, None);
        let total = natural.span(0, natural.count(), f.gap);
        let placed = wrap.cols(&Kids(&cells), total, false, None);
        let a = f.ours();
        let b: Vec<u32> = (0..f.tracks.len() as u32)
            .map(|k| placed.width(k))
            .collect();
        let delta = a
            .iter()
            .zip(&b)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        if delta > 1 {
            if bad == 0 {
                first = format!(
                    "#{n}: measured {a:?}, placed {b:?} at {total}\n{}",
                    describe(&f, &model(&f.ref_tracks(), f.gap as f32, &f.items()), &a)
                );
            }
            bad += 1;
        }
    }
    eprintln!(
        "intrinsic to definite columns (seed {seed}, cases {cases}): failure={bad}; first={first}"
    );
    assert_eq!(
        bad, 0,
        "{bad} of {cases} grids move a column when placed (seed {seed})"
    );
}

/// The fixtures this slice was opened for, with the columns the model and the
/// rule give them. Where an independent engine was run for them it is named;
/// `Taffy 0.15` agrees on all of these except the third, where it reports a
/// container narrower than the columns it then places children in and skips a
/// fixed column when a span grows the auto ones beside it (it puts the last
/// child of `auto,20px,auto` at x=55 rather than x=80).
#[test]
fn reported_intrinsic_span_fixtures_get_their_columns() {
    let cases = [
        // (tracks, gap, children, columns, grid width)
        (
            vec![Track::AUTO, Track::minmax(20, 100).unwrap(), Track::fill(1)],
            0,
            vec![(150, 2, [0; 4]), (10, 1, [0; 4])],
            &[130, 100, 10][..],
            240,
        ),
        (
            vec![
                Track::AUTO,
                Track::minmax(20, 100).unwrap(),
                Track::fill(1),
                Track::fill(2),
            ],
            0,
            vec![
                (80, 1, [0; 4]),
                (0, 1, [0; 4]),
                (10, 1, [0; 4]),
                (30, 1, [0; 4]),
                (150, 2, [0; 4]),
                (0, 1, [0; 4]),
                (0, 1, [0; 4]),
                (150, 2, [0; 4]),
            ],
            &[130, 100, 15, 30][..],
            275,
        ),
        (
            vec![Track::fill(1), Track::fill(1), Track::AUTO],
            0,
            vec![(50, 2, [0; 4])],
            &[25, 25, 0][..],
            50,
        ),
        (
            vec![
                Track::fixed(20),
                Track::minmax(20, 100).unwrap(),
                Track::fill(2),
            ],
            5,
            vec![(150, 2, [0; 4]), (10, 1, [0; 4])],
            &[20, 100, 10][..],
            140,
        ),
    ];
    for (tracks, gap, kids, columns, total) in cases {
        let f = Fixture {
            tracks: tracks.clone(),
            gap,
            kids: kids
                .iter()
                .map(|&(w, span, m)| (w, m, span, false, None))
                .collect(),
            align: CrossAlign::Start,
            items: None,
        };
        let (model, ours, delta) = column_delta(&f);
        assert_eq!(ours, columns, "{}", describe(&f, &model, &ours));
        assert!(delta <= 1, "{}", describe(&f, &model, &ours));
        assert_eq!(f.tree().0, total, "{}", describe(&f, &model, &ours));
    }
}
