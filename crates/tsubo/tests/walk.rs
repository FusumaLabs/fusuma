//! The walks of `tsubo::tree`: only what changed is laid out and it comes to the same places as a layout from scratch, no depth
//! of tree needs more stack, a wrapping row takes its width from its parent (against Taffy), and children are pinned and packed
//! dense.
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
use tsubo::tree::{DenseEntry, Dirty, Nodes, Style, layout, mark, width_given};
use tsubo::{Axis, CrossAlign, Justify, Length, Pin, Rect, SelfAlign, Size, Track};

fn plan() -> (u64, u32) {
    let get = |k: &str| std::env::var(k).ok().and_then(|v| v.parse().ok());
    (
        get("ORACLE_SEED").unwrap_or(7),
        get("ORACLE_CASES").unwrap_or(3_000) as u32,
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

#[derive(Clone, Default)]
struct Node {
    style: Style,
    content: Size,
    parent: Option<usize>,
    first: Option<usize>,
    last: Option<usize>,
    next: Option<usize>,
    measured: Size,
    rect: Rect,
    dirty: Dirty,
    cell: Option<(u32, u32)>,
    /// Its content is a text that wraps: `content` is its one line, broken at the width it is given.
    flows: bool,
    /// The width its content was last asked for at ([`Nodes::content_at`]).
    asked: std::cell::Cell<u32>,
}

/// A line `one` broken at `width`: no wider than that, and a line taller for every full width in it.
fn flowed(one: Size, width: u32) -> Size {
    let lines = one.w.div_ceil(width.max(1)).max(1);
    Size::new(one.w.min(width), one.h.saturating_mul(lines))
}

/// A tree that keeps a flag per node, and counts the work a layout does.
#[derive(Clone, Default)]
struct Tree {
    nodes: Vec<Node>,
    rows: Vec<u8>,
    dense_indexes: Vec<Vec<Option<DenseEntry<usize>>>>,
    measured: usize,
    placed: usize,
    /// How many times a style was asked for: what a walk looked at.
    looked: std::cell::Cell<usize>,
}

impl Nodes for Tree {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
        self.looked.set(self.looked.get() + 1);
        self.nodes[id].style
    }
    fn parent(&self, id: usize) -> Option<usize> {
        self.nodes[id].parent
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        self.nodes[id].first
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        self.nodes[id].next
    }
    fn content(&self, id: usize) -> Size {
        self.nodes[id].content
    }
    fn content_at(&self, id: usize, width: u32) -> Option<Size> {
        let n = &self.nodes[id];
        n.asked.set(width);
        n.flows.then(|| flowed(n.content, width))
    }
    fn measured(&self, id: usize) -> Size {
        self.nodes[id].measured
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.measured += 1;
        self.nodes[id].measured = size;
    }
    fn rect(&self, id: usize) -> Rect {
        self.nodes[id].rect
    }
    fn set_rect(&mut self, id: usize, rect: Rect) {
        self.placed += 1;
        self.nodes[id].rect = rect;
    }
    fn dirty(&self, id: usize) -> Dirty {
        self.nodes[id].dirty
    }
    fn set_dirty(&mut self, id: usize, dirty: Dirty) {
        self.nodes[id].dirty = dirty;
    }
    fn cell(&self, id: usize) -> Option<(u32, u32)> {
        self.nodes[id].cell
    }
    fn set_cell(&mut self, id: usize, cell: Option<(u32, u32)>) {
        self.nodes[id].cell = cell;
    }
    fn scratch(&mut self) -> &mut [u8] {
        &mut self.rows
    }
    fn dense_index(&self, id: usize) -> &[Option<DenseEntry<usize>>] {
        self.dense_indexes.get(id).map_or(&[], Vec::as_slice)
    }
    fn dense_index_mut(&mut self, id: usize) -> &mut [Option<DenseEntry<usize>>] {
        self.dense_indexes
            .get_mut(id)
            .map_or(&mut [], Vec::as_mut_slice)
    }
}

impl Tree {
    fn new() -> Self {
        Self {
            rows: vec![0; 64],
            ..Self::default()
        }
    }

    fn add(&mut self, parent: Option<usize>, style: Style) -> usize {
        let id = self.nodes.len();
        self.dense_indexes.push(Vec::new());
        self.nodes.push(Node {
            style,
            parent,
            ..Node::default()
        });
        if let Some(p) = parent {
            match self.nodes[p].last {
                Some(last) => self.nodes[last].next = Some(id),
                None => self.nodes[p].first = Some(id),
            }
            self.nodes[p].last = Some(id);
        }
        mark(self, id);
        id
    }

    /// Says that `id` changed.
    fn touch(&mut self, id: usize) {
        mark(self, id);
    }

    /// Whether `id` is `under` or a node below it.
    fn within(&self, id: usize, under: usize) -> bool {
        let mut at = Some(id);
        while let Some(a) = at {
            if a == under {
                return true;
            }
            at = self.nodes[a].parent;
        }
        false
    }

    /// Takes `id` out of its parent and makes it the last child of `to`. Only the two parents are marked: their
    /// children changed, and the node itself did not.
    fn move_to(&mut self, id: usize, to: usize) {
        let from = self.nodes[id].parent.expect("the root stays");
        assert!(!self.within(to, id), "not under itself");
        let (next, mut before) = (self.nodes[id].next.take(), None);
        let mut at = self.nodes[from].first;
        while let Some(a) = at.filter(|&a| a != id) {
            (before, at) = (Some(a), self.nodes[a].next);
        }
        match before {
            Some(b) => self.nodes[b].next = next,
            None => self.nodes[from].first = next,
        }
        if self.nodes[from].last == Some(id) {
            self.nodes[from].last = before;
        }
        match self.nodes[to].last {
            Some(last) => self.nodes[last].next = Some(id),
            None => self.nodes[to].first = Some(id),
        }
        (self.nodes[to].last, self.nodes[id].parent) = (Some(id), Some(to));
        mark(self, from);
        mark(self, to);
    }

    /// The same tree as if nothing had ever been laid out.
    fn fresh(&self) -> Self {
        let mut t = self.clone();
        for n in &mut t.nodes {
            (n.measured, n.rect, n.dirty, n.cell) =
                (Size::default(), Rect::default(), Dirty::CLEAN, None);
        }
        for id in 0..t.nodes.len() {
            mark(&mut t, id);
        }
        t
    }

    fn rects(&self) -> Vec<Rect> {
        self.nodes.iter().map(|n| n.rect).collect()
    }
}

#[test]
fn regression_untracked_row_spans_do_not_revisit_later_children() {
    fn grid(spans: bool) -> Tree {
        let mut tree = Tree::new();
        let root = tree.add(
            None,
            Style {
                cols: 20,
                width: Length::Fixed(200),
                rows: Track::fixed(10),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            },
        );
        for i in 0..200 {
            tree.add(
                Some(root),
                Style {
                    row_span: if spans && i % 20 >= 16 { 2 } else { 1 },
                    ..Style::DEFAULT
                },
            );
        }
        tree.looked.set(0);
        layout(&mut tree, root, BOUNDS);
        tree
    }
    let normal = grid(false);
    let dropped = grid(true);
    assert!(
        normal.looked.get() < 2500,
        "ordinary cells must not scan ahead: {} visits",
        normal.looked.get()
    );
    assert_eq!(normal.rects(), dropped.rects());
    assert_eq!(
        normal.looked.get(),
        dropped.looked.get(),
        "untracked spans must not scan ahead"
    );
}

#[test]
fn regression_tracked_and_cross_boundary_spans_in_tree_walk() {
    fn grid(column_span: u8, rows: u8) -> Tree {
        let mut tree = Tree::new();
        let root = tree.add(
            None,
            Style {
                cols: 20,
                width: Length::Fixed(200),
                rows: Track::fixed(10),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            },
        );
        for i in 0..40 {
            tree.add(
                Some(root),
                Style {
                    span: if i == 15 { column_span } else { 1 },
                    row_span: if i == 15 { rows } else { 1 },
                    ..Style::DEFAULT
                },
            );
        }
        tree.looked.set(0);
        layout(&mut tree, root, BOUNDS);
        tree
    }
    let tracked = grid(1, 2);
    assert_eq!(tracked.nodes[16].rect, Rect::new(150, 0, 10, 20));
    let plain = grid(2, 1);
    let crossing = grid(2, 2);
    assert_eq!(plain.rects(), crossing.rects());
    assert_eq!(plain.looked.get(), crossing.looked.get());
}

#[test]
fn regression_flow_row_span_does_not_scan_ahead() {
    fn flow(rows: u8) -> Tree {
        let mut tree = Tree::new();
        let root = tree.add(
            None,
            Style {
                wrap: true,
                width: Length::Fixed(20),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            },
        );
        for _ in 0..40 {
            tree.add(
                Some(root),
                Style {
                    width: Length::Fixed(10),
                    row_span: rows,
                    ..Style::DEFAULT
                },
            );
        }
        tree.looked.set(0);
        layout(&mut tree, root, BOUNDS);
        tree
    }
    let plain = flow(1);
    let ignored = flow(2);
    assert_eq!(plain.rects(), ignored.rects());
    assert_eq!(plain.looked.get(), ignored.looked.get());
}

#[test]
fn regression_grid_row_alignment_and_percent_cell_width() {
    for (how, expected) in [(Justify::Start, (0, 50)), (Justify::Center, (40, 50))] {
        let mut tree = Tree::new();
        let root = tree.add(
            None,
            Style {
                cols: 1,
                width: Length::Fixed(100),
                height: Length::Fixed(100),
                align_content: how,
                ..Style::DEFAULT
            },
        );
        let a = tree.add(
            Some(root),
            Style {
                width: Length::Percent(50),
                height: Length::Fixed(10),
                ..Style::DEFAULT
            },
        );
        let b = tree.add(
            Some(root),
            Style {
                height: Length::Fixed(10),
                ..Style::DEFAULT
            },
        );
        layout(&mut tree, root, BOUNDS);
        assert_eq!((tree.nodes[a].rect.y, tree.nodes[b].rect.y), expected);
        assert_eq!(tree.nodes[a].rect.w, 50);
    }
}

#[test]
fn regression_direct_measure_and_place_apply_ratios_and_children() {
    for (width, height, expected) in [
        (Length::Fixed(100), Length::Content, Size::new(100, 50)),
        (Length::Content, Length::Fixed(40), Size::new(80, 40)),
    ] {
        let mut tree = Tree::new();
        let root = tree.add(
            None,
            Style {
                width,
                height,
                ratio: 2048,
                ..Style::DEFAULT
            },
        );
        assert_eq!(tsubo::tree::measure(&mut tree, root), expected);
        assert_eq!(tree.nodes[root].measured, expected);
    }
    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            width: Length::Fixed(100),
            height: Length::Fixed(20),
            ..Style::DEFAULT
        },
    );
    let child = tree.add(
        Some(root),
        Style {
            width: Length::Fixed(10),
            height: Length::Fixed(5),
            ..Style::DEFAULT
        },
    );
    assert_eq!(tsubo::tree::measure(&mut tree, root), Size::new(100, 20));
    tsubo::tree::place(&mut tree, root, Rect::new(10, 20, 100, 20));
    assert_eq!(tree.nodes[root].rect, Rect::new(10, 20, 100, 20));
    assert_eq!(tree.nodes[child].rect, Rect::new(10, 20, 10, 5));
}

#[test]
fn regression_width_given_respects_row_child_count_and_shrink() {
    fn row(before: usize, after: usize) -> (Tree, usize, usize) {
        let mut tree = Tree::new();
        let root = tree.add(
            None,
            Style {
                axis: Axis::Row,
                width: Length::Fixed(500),
                ..Style::DEFAULT
            },
        );
        for _ in 0..before {
            tree.add(
                Some(root),
                Style {
                    width: Length::Fixed(10),
                    ..Style::DEFAULT
                },
            );
        }
        let fill = tree.add(
            Some(root),
            Style {
                width: Length::Fill(1),
                ..Style::DEFAULT
            },
        );
        for _ in 0..after {
            tree.add(
                Some(root),
                Style {
                    width: Length::Fixed(10),
                    ..Style::DEFAULT
                },
            );
        }
        (tree, root, fill)
    }
    let (tree, root, fill) = row(0, 7);
    assert_eq!(width_given(&tree, fill, root, Some(500)), Some(430));
    let (tree, root, fill) = row(7, 1);
    assert_eq!(width_given(&tree, fill, root, Some(500)), None);

    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(50),
            ..Style::DEFAULT
        },
    );
    let child = tree.add(
        Some(root),
        Style {
            width: Length::Fixed(40),
            shrink: 1,
            ..Style::DEFAULT
        },
    );
    assert_eq!(width_given(&tree, child, root, Some(50)), None);
    tree.nodes[child].style.shrink = 0;
    assert_eq!(width_given(&tree, child, root, Some(50)), Some(40));
}

/// A wrapping row of the oracle: whether it takes its width from the page, its gap, its children's sizes.
type Row = (bool, u32, Vec<(u32, u32)>);

const BOUNDS: Rect = Rect::new(0, 0, 800, 600);

fn length(r: &mut Rng, most: u32) -> Length {
    match r.next(8) {
        0 | 1 => Length::Fill(1 + r.next(3) as u16),
        2 => Length::Percent(10 + r.next(80) as u8),
        3 | 4 => Length::Content,
        _ => Length::Fixed(5 + r.next(most)),
    }
}

/// Any style: rows, columns, rows that wrap (with a width of their own or their parent's), grids (dense or not), pinned boxes.
fn style(r: &mut Rng) -> Style {
    let mut st = Style {
        axis: if r.next(2) == 0 {
            Axis::Row
        } else {
            Axis::Column
        },
        width: length(r, 300),
        height: length(r, 200),
        padding: if r.next(3) == 0 {
            [r.next(9), r.next(9), r.next(9), r.next(9)]
        } else {
            [0; 4]
        },
        gap: r.next(10),
        align: [
            CrossAlign::Start,
            CrossAlign::Center,
            CrossAlign::End,
            CrossAlign::Stretch,
        ][r.next(4) as usize],
        justify: [Justify::Start, Justify::Center, Justify::SpaceBetween][r.next(3) as usize],
        reverse: r.next(8) == 0,
        margin: if r.next(4) == 0 {
            [r.next(6), r.next(6), r.next(6), r.next(6)]
        } else {
            [0; 4]
        },
        shrink: r.next(2),
        span: 1 + (r.next(6) == 0) as u8 * r.next(3) as u8,
        row_span: 1 + (r.next(8) == 0) as u8 * r.next(3) as u8,
        ..Style::DEFAULT
    };
    match r.next(8) {
        0 | 1 => st.wrap = true,
        2 => {
            st.cols = 1 + r.next(5) as u8;
            st.dense = r.next(2) == 0;
            if r.next(2) == 0 {
                st.tracks[0] = Track::fixed(20 + r.next(60) as u16);
                st.tracks[1] = Track::fill(1);
                st.tracks[2] = Track::AUTO;
                st.tracks[3] = Track::AUTO;
                st.tracks[4] = Track::fill(2);
            }
        }
        _ => {}
    }
    if r.next(12) == 0 {
        st.basis = r.next(260);
    }
    if r.next(12) == 0 {
        st.ratio = 256 + r.next(2048) as u16;
    }
    if r.next(12) == 0 {
        st.auto_margin = [r.next(2) == 0, r.next(2) == 0, r.next(2) == 0, false];
    }
    if r.next(16) == 0 {
        st.min = Size::new(r.next(120), r.next(60));
    }
    if r.next(16) == 0 {
        st.max = Size::new(20 + r.next(300), 20 + r.next(200));
    }
    if r.next(10) == 0 {
        st.pin = [
            Pin::TopLeft,
            Pin::TopRight,
            Pin::BottomLeft,
            Pin::BottomRight,
            Pin::Center,
            Pin::Top,
            Pin::Bottom,
            Pin::Left,
            Pin::Right,
        ][r.next(9) as usize];
        st.at = (r.next(30) as i32 - 5, r.next(30) as i32 - 5);
    }
    st
}

fn grow(r: &mut Rng, tree: &mut Tree, parent: usize, depth: u32) {
    for _ in 0..r.next(5) {
        let id = tree.add(Some(parent), style(r));
        tree.nodes[id].content = Size::new(r.next(60), r.next(30));
        // Some are a text that wraps (it counts where the node has no children).
        if r.next(4) == 0 {
            tree.nodes[id].content = Size::new(r.next(400), 4 + r.next(12));
            tree.nodes[id].flows = true;
        }
        if depth < 4 && r.next(3) != 0 {
            grow(r, tree, id, depth + 1);
        }
    }
}

fn case(r: &mut Rng) -> Tree {
    let mut tree = Tree::new();
    let root = tree.add(None, style(r));
    tree.nodes[root].style.pin = Pin::Flow;
    grow(r, &mut tree, root, 0);
    tree
}

#[test]
fn empty_grid_already_keeps_its_fixed_track_minimum() {
    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Column,
            align: CrossAlign::Center,
            width: Length::Fixed(12),
            ..Style::DEFAULT
        },
    );
    let mut tracks = [Track::EQUAL; 8];
    tracks[..2].copy_from_slice(&[Track::fixed(28), Track::fill(1)]);
    let grid = tree.add(
        Some(root),
        Style {
            cols: 2,
            wrap: true,
            gap: 9,
            padding: [2, 0, 0, 0],
            tracks,
            ..Style::DEFAULT
        },
    );
    layout(&mut tree, root, BOUNDS);
    assert_eq!(tree.rect(grid).w, 39);
    let _ = tree.add(
        Some(grid),
        Style {
            width: Length::Fixed(22),
            ..Style::DEFAULT
        },
    );
    layout(&mut tree, root, BOUNDS);
    let mut fresh = tree.fresh();
    layout(&mut fresh, root, BOUNDS);
    assert_eq!(tree.rect(grid).w, 39);
    assert_eq!(tree.rects(), fresh.rects());
}

#[test]
fn a_changed_tree_is_laid_out_like_one_from_scratch() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let (mut saved, mut all, mut known, mut said) = (0usize, 0usize, 0usize, 0usize);
    for n in 0..cases {
        let mut tree = case(&mut r);
        layout(&mut tree, 0, BOUNDS);
        for step in 0..6 {
            // A style, a content, or the screen changes; then only the flags say what to look at.
            let id = r.next(tree.nodes.len() as u32) as usize;
            let mut bounds = BOUNDS;
            match r.next(6) {
                // A box goes under another parent, with what is in it.
                5 => {
                    let to = r.next(tree.nodes.len() as u32) as usize;
                    if id != 0 && !tree.within(to, id) {
                        tree.move_to(id, to);
                    }
                }
                0 => {
                    let pin = tree.nodes[id].style.pin;
                    tree.nodes[id].style = style(&mut r);
                    if id == 0 {
                        tree.nodes[id].style.pin = pin;
                    }
                    tree.touch(id);
                }
                1 => {
                    tree.nodes[id].content = Size::new(r.next(90), r.next(40));
                    tree.touch(id);
                }
                2 => bounds = Rect::new(3, 4, 300 + r.next(600), 200 + r.next(500)),
                3 => {
                    let kid = tree.add(Some(id), style(&mut r));
                    tree.touch(kid);
                }
                // Nothing at all.
                _ => {}
            }
            let mut scratch = tree.fresh();
            layout(&mut scratch, 0, bounds);
            (tree.measured, tree.placed) = (0, 0);
            layout(&mut tree, 0, bounds);
            assert_eq!(
                tree.rects(),
                scratch.rects(),
                "tree {n}, step {step} (seed {seed}): not where a layout from scratch puts it"
            );
            saved += scratch.placed - tree.placed.min(scratch.placed);
            all += scratch.placed;
            // The marks that are left only say where the wrapping rows are. Of those that wait for their width: on them and
            // above, as a layout from scratch leaves them. Of those whose width is known before: on them and above too, and
            // that mark stays where one was (it only says where to look when a style above changes).
            let waits = |t: &Tree| -> Vec<Dirty> {
                t.nodes
                    .iter()
                    .map(|n| n.dirty.without(Dirty::FLOWS))
                    .collect()
            };
            assert_eq!(
                waits(&tree),
                waits(&scratch),
                "tree {n}, step {step} (seed {seed}): marks"
            );
            for (i, node) in tree.nodes.iter().enumerate() {
                let (d, fresh) = (node.dirty, scratch.nodes[i].dirty);
                assert!(
                    d.without(Dirty::FLOWS) == Dirty::CLEAN
                        || d.without(Dirty::FLOWS) == Dirty::SOFT,
                    "node {i} is left with {d:?}"
                );
                assert!(
                    d.any(Dirty::FLOWS) || !fresh.any(Dirty::FLOWS),
                    "node {i}: a wrapping row with a known width is not marked"
                );
                if let Some(p) = node.parent {
                    for mark in [Dirty::SOFT, Dirty::FLOWS] {
                        assert!(
                            !d.any(mark) || tree.nodes[p].dirty.any(mark),
                            "above node {i}: {mark:?}"
                        );
                    }
                }
            }
            // Where the styles say how wide a box is, that is how wide it was placed: what wraps was measured at it.
            for i in 0..tree.nodes.len() {
                if let Some(w) = width_given(&tree, i, 0, Some(bounds.w)) {
                    said += 1;
                    assert_eq!(
                        tree.nodes[i].rect.w, w,
                        "tree {n}, step {step} (seed {seed}): node {i} is not as wide as its styles say"
                    );
                }
            }
            // A text whose width was taken from the styles above it, before it was placed, was measured at the very width
            // it was then given.
            for (i, node) in tree.nodes.iter().enumerate() {
                let fixed = matches!(node.style.width, Length::Fixed(_));
                if node.flows && node.first.is_none() && !fixed && node.dirty.any(Dirty::FLOWS) {
                    known += 1;
                    assert_eq!(
                        node.asked.get(),
                        node.style.inner(node.rect).w,
                        "tree {n}, step {step} (seed {seed}): node {i} was measured at another width than it has"
                    );
                }
            }
            // Back at the usual screen for the next step.
            if bounds != BOUNDS {
                layout(&mut tree, 0, BOUNDS);
            }
        }
    }
    eprintln!("{saved} of {all} placings were not needed (seed {seed}, {cases} trees)");
    assert!(saved * 4 > all, "only {saved} of {all} placings saved");
    assert!(
        said * 20 > all,
        "only {said} boxes of {all} with a width their styles say"
    );
    assert!(
        known * 20 > cases as usize,
        "only {known} texts with a width known before they were placed"
    );
}

/// A page of `cards` cards of three lines each, in a column.
fn page(cards: usize) -> (Tree, Vec<usize>) {
    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            width: Length::Fixed(400),
            gap: 4,
            align: CrossAlign::Stretch,
            ..Style::DEFAULT
        },
    );
    let mut leaves = Vec::new();
    for _ in 0..cards {
        let card = tree.add(
            Some(root),
            Style {
                padding: [4; 4],
                gap: 2,
                ..Style::DEFAULT
            },
        );
        for _ in 0..3 {
            let leaf = tree.add(Some(card), Style::DEFAULT);
            tree.nodes[leaf].content = Size::new(100, 10);
            leaves.push(leaf);
        }
    }
    (tree, leaves)
}

#[test]
fn a_change_costs_what_changed_not_the_tree() {
    let (mut tree, leaves) = page(200);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 801, "the first layout measures every node");
    assert!(
        tree.nodes.iter().all(|n| n.dirty == Dirty::CLEAN),
        "and clears the flags"
    );

    // Nothing changed: nothing is looked at but the page itself.
    (tree.measured, tree.placed) = (0, 0);
    tree.looked.set(0);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!((tree.measured, tree.placed), (0, 0));
    assert!(tree.looked.get() <= 2, "{} styles read", tree.looked.get());

    // A text of the same height in the last card: the leaf, its card and the page are measured; only the leaf is placed.
    let last = *leaves.last().unwrap();
    tree.nodes[last].content = Size::new(140, 10);
    tree.touch(last);
    (tree.measured, tree.placed) = (0, 0);
    tree.looked.set(0);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 3);
    assert_eq!(tree.placed, 1);
    // The page's 200 cards are read to share its room out, and the card's three lines; no line of another card is.
    assert!(
        tree.looked.get() < 3000,
        "{} styles read",
        tree.looked.get()
    );
    assert_eq!(tree.nodes[last].rect.w, 140);

    // A taller text in the first card: the cards under it move down (199 of them and their 597 lines), nothing is measured
    // but the three.
    let first = leaves[0];
    tree.nodes[first].content = Size::new(100, 25);
    tree.touch(first);
    (tree.measured, tree.placed) = (0, 0);
    tree.looked.set(0);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 3);
    // The page, the card, its three lines, and the 199 cards under it with theirs: those are moved as they are, so the
    // styles of their lines are not read.
    assert_eq!(tree.placed, 1 + 1 + 3 + 199 * 4);
    assert!(
        tree.looked.get() < 2000,
        "{} styles read",
        tree.looked.get()
    );
    let mut scratch = tree.fresh();
    layout(&mut scratch, 0, BOUNDS);
    assert_eq!(tree.rects(), scratch.rects());
}

#[test]
fn a_change_that_leaves_its_parent_the_size_it_was_is_not_measured_further_up() {
    let (mut tree, leaves) = page(200);
    layout(&mut tree, 0, BOUNDS);
    // A narrower text in the last card, whose other lines keep the card as wide as it was: the leaf and its card are
    // measured, the page is not (its 200 cards are not read), and only the leaf gets another rectangle.
    let last = *leaves.last().unwrap();
    tree.nodes[last].content = Size::new(60, 10);
    tree.touch(last);
    (tree.measured, tree.placed) = (0, 0);
    tree.looked.set(0);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!((tree.measured, tree.placed), (2, 1));
    assert!(tree.looked.get() < 40, "{} styles read", tree.looked.get());
    assert_eq!(tree.nodes[last].rect.w, 60);
    assert!(tree.nodes.iter().all(|n| n.dirty == Dirty::CLEAN));

    // A style that changes what is around a box and not its size (a margin) still reaches the parent: it is measured, comes
    // out bigger, and so the page is measured too.
    tree.nodes[last].style.margin = [0, 0, 0, 7];
    tree.touch(last);
    tree.measured = 0;
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 3);
    let mut scratch = tree.fresh();
    layout(&mut scratch, 0, BOUNDS);
    assert_eq!(tree.rects(), scratch.rects());
}

/// A line keeps what its first eight children ask and reads the rest of a longer one again: both ways share the room alike.
#[test]
fn a_line_shares_its_room_the_same_whether_its_children_are_kept_or_read_again() {
    for n in 2..=20usize {
        let mut tree = Tree::new();
        let row = tree.add(
            None,
            Style {
                axis: Axis::Row,
                width: Length::Fixed(700),
                height: Length::Fixed(20),
                gap: 3,
                ..Style::DEFAULT
            },
        );
        // Every child fills; the first may be 30 at most (so the room is shared out with a bound in play), and one in the
        // middle is pinned, out of the line.
        let kids: Vec<usize> = (0..n)
            .map(|k| {
                let mut st = Style {
                    width: Length::Fill(1),
                    ..Style::DEFAULT
                };
                if k == 0 {
                    st.max = Size::new(30, u32::MAX);
                }
                tree.add(Some(row), st)
            })
            .collect();
        let pinned = tree.add(
            Some(row),
            Style {
                pin: Pin::TopRight,
                width: Length::Fixed(5),
                height: Length::Fixed(5),
                ..Style::DEFAULT
            },
        );
        layout(&mut tree, 0, BOUNDS);
        let rects: Vec<Rect> = kids.iter().map(|&k| tree.nodes[k].rect).collect();
        let gaps = 3 * (n as u32 - 1);
        assert_eq!(
            rects.iter().map(|r| r.w).sum::<u32>() + gaps,
            700,
            "{n} children: all the room is given out"
        );
        assert_eq!(
            rects[0].w, 30,
            "{n} children: the first is held to its most"
        );
        let rest = &rects[1..];
        let (least, most) = (
            rest.iter().map(|r| r.w).min().unwrap(),
            rest.iter().map(|r| r.w).max().unwrap(),
        );
        assert!(most - least <= 1, "{n} children: {least}..{most}");
        for pair in rects.windows(2) {
            assert_eq!(pair[1].x, pair[0].x + pair[0].w as i32 + 3, "{n} children");
        }
        assert_eq!(tree.nodes[pinned].rect, Rect::new(695, 0, 5, 5));
    }
}

#[test]
fn a_tree_of_any_depth_is_laid_out_on_a_small_stack() {
    // 200 000 boxes, each inside the one before: a walk that called itself for every level would need tens of megabytes.
    let mut tree = Tree::new();
    let mut at = tree.add(
        None,
        Style {
            padding: [0, 1, 0, 0],
            ..Style::DEFAULT
        },
    );
    for _ in 1..200_000 {
        at = tree.add(
            Some(at),
            Style {
                padding: [0, 1, 0, 0],
                ..Style::DEFAULT
            },
        );
    }
    tree.nodes[at].content = Size::new(30, 10);
    let tree = std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(move || {
            layout(&mut tree, 0, Rect::new(0, 0, 4000, 4000));
            tree
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(tree.nodes[0].rect, Rect::new(0, 0, 30, 200_010));
    assert_eq!(tree.nodes[at].rect, Rect::new(0, 199_999, 30, 11));
}

#[test]
fn a_wrapping_row_breaks_at_the_width_its_parent_gives_it() {
    let mut tree = Tree::new();
    let page = tree.add(
        None,
        Style {
            width: Length::Fixed(100),
            align: CrossAlign::Stretch,
            ..Style::DEFAULT
        },
    );
    let row = tree.add(
        Some(page),
        Style {
            wrap: true,
            ..Style::DEFAULT
        },
    );
    let chips: Vec<usize> = (0..5)
        .map(|_| {
            tree.add(
                Some(row),
                Style {
                    width: Length::Fixed(40),
                    height: Length::Fixed(10),
                    ..Style::DEFAULT
                },
            )
        })
        .collect();
    let under = tree.add(
        Some(page),
        Style {
            height: Length::Fixed(7),
            ..Style::DEFAULT
        },
    );
    layout(&mut tree, 0, BOUNDS);
    // Two to a line of 100: three lines, and what is under the row is under all three.
    assert_eq!(tree.nodes[row].rect, Rect::new(0, 0, 100, 30));
    assert_eq!(tree.nodes[chips[1]].rect, Rect::new(40, 0, 40, 10));
    assert_eq!(tree.nodes[chips[2]].rect, Rect::new(0, 10, 40, 10));
    assert_eq!(tree.nodes[chips[4]].rect, Rect::new(0, 20, 40, 10));
    assert_eq!(tree.nodes[under].rect, Rect::new(0, 30, 100, 7));
    assert_eq!(tree.nodes[page].rect.h, 37);
    // The row is stretched in a page with a width of its own: its width was known before it was placed, so it was measured
    // once. Where it is stays marked, on it and above; nothing is left to do, so the next layout looks at nothing.
    assert_eq!(tree.measured, 8, "every node once");
    assert_eq!(tree.nodes[row].dirty, Dirty::FLOWS);
    assert_eq!(tree.nodes[page].dirty, Dirty::FLOWS);
    assert_eq!(tree.nodes[chips[0]].dirty, Dirty::CLEAN);
    (tree.measured, tree.placed) = (0, 0);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!((tree.measured, tree.placed), (0, 0));

    // The page gets wider: four to a line now.
    tree.nodes[page].style.width = Length::Fixed(170);
    tree.touch(page);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[row].rect, Rect::new(0, 0, 170, 20));
    assert_eq!(tree.nodes[chips[4]].rect, Rect::new(0, 10, 40, 10));
    assert_eq!(tree.nodes[under].rect.y, 20);
}

#[test]
fn wrapping_rows_in_a_column_agree_with_taffy() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let mut bad = Vec::new();
    for n in 0..cases {
        let (w, gap, pad) = (80 + r.next(300), r.next(8), r.next(6));
        let stretch = r.next(2) == 0;
        // Each row: whether it wraps at the page's width (a fill) or at its own, its gap, and its children's sizes.
        let rows: Vec<Row> = (0..1 + r.next(3))
            .map(|_| {
                (
                    r.next(4) != 0,
                    r.next(8),
                    (0..1 + r.next(9))
                        .map(|_| (10 + r.next(70), 5 + r.next(30)))
                        .collect(),
                )
            })
            .collect();
        let mut tree = Tree::new();
        let page = tree.add(
            None,
            Style {
                width: Length::Fixed(w),
                gap,
                padding: [pad; 4],
                align: if stretch {
                    CrossAlign::Stretch
                } else {
                    CrossAlign::Start
                },
                ..Style::DEFAULT
            },
        );
        let mut taffy: t::TaffyTree<()> = t::TaffyTree::new();
        let len = t::LengthPercentage::from_length;
        let (mut ours, mut theirs, mut lines) = (Vec::new(), Vec::new(), Vec::new());
        for (fills, row_gap, kids) in &rows {
            let row = tree.add(
                Some(page),
                Style {
                    wrap: true,
                    width: if *fills && !stretch {
                        Length::Percent(100)
                    } else if *fills {
                        Length::Content
                    } else {
                        Length::Fixed(w / 2)
                    },
                    gap: *row_gap,
                    ..Style::DEFAULT
                },
            );
            let mut ids = Vec::new();
            for &(kw, kh) in kids {
                ours.push(tree.add(
                    Some(row),
                    Style {
                        width: Length::Fixed(kw),
                        height: Length::Fixed(kh),
                        ..Style::DEFAULT
                    },
                ));
                ids.push(
                    taffy
                        .new_leaf(t::Style {
                            size: t::Size {
                                width: t::Dimension::from_length(kw as f32),
                                height: t::Dimension::from_length(kh as f32),
                            },
                            flex_shrink: 0.0,
                            ..Default::default()
                        })
                        .unwrap(),
                );
            }
            theirs.extend(ids.iter().copied());
            ours.push(row);
            let line = taffy
                .new_with_children(
                    t::Style {
                        display: t::Display::Flex,
                        flex_wrap: t::FlexWrap::Wrap,
                        flex_shrink: 0.0,
                        size: t::Size {
                            width: if *fills && !stretch {
                                t::Dimension::percent(1.0)
                            } else if *fills {
                                t::Dimension::AUTO
                            } else {
                                t::Dimension::from_length((w / 2) as f32)
                            },
                            height: t::Dimension::AUTO,
                        },
                        align_items: t::AlignItems::START,
                        gap: t::Size {
                            width: len(*row_gap as f32),
                            height: len(*row_gap as f32),
                        },
                        ..Default::default()
                    },
                    &ids,
                )
                .unwrap();
            theirs.push(line);
            lines.push(line);
        }
        let root = taffy
            .new_with_children(
                t::Style {
                    display: t::Display::Flex,
                    flex_direction: t::FlexDirection::Column,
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
                        height: len(gap as f32),
                    },
                    align_items: if stretch {
                        t::AlignItems::STRETCH
                    } else {
                        t::AlignItems::START
                    },
                    ..Default::default()
                },
                &lines,
            )
            .unwrap();
        taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
        layout(&mut tree, 0, Rect::new(0, 0, 4000, 4000));
        // Every box inside its parent.
        let same = ours.iter().zip(&theirs).all(|(&o, &th)| {
            let l = taffy.layout(th).unwrap();
            let (a, p) = (
                tree.nodes[o].rect,
                tree.nodes[tree.nodes[o].parent.unwrap()].rect,
            );
            (a.x - p.x, a.y - p.y, a.w, a.h)
                == (
                    l.location.x as i32,
                    l.location.y as i32,
                    l.size.width as u32,
                    l.size.height as u32,
                )
        });
        if !same {
            if bad.is_empty() {
                eprintln!("#{n}: w {w} gap {gap} pad {pad} stretch {stretch}\nrows {rows:?}");
                for (&o, &th) in ours.iter().zip(&theirs) {
                    let l = taffy.layout(th).unwrap();
                    let (a, p) = (
                        tree.nodes[o].rect,
                        tree.nodes[tree.nodes[o].parent.unwrap()].rect,
                    );
                    eprintln!(
                        "  ours {:?}  taffy {:?} {:?}",
                        (a.x - p.x, a.y - p.y, a.w, a.h),
                        l.location,
                        l.size
                    );
                }
            }
            bad.push(n);
        }
    }
    eprintln!(
        "{} of {cases} columns of wrapping rows differ (seed {seed})",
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
fn a_pinned_child_is_out_of_the_flow_at_its_corner() {
    let mut tree = Tree::new();
    let card = tree.add(
        None,
        Style {
            width: Length::Fixed(200),
            padding: [10; 4],
            gap: 5,
            ..Style::DEFAULT
        },
    );
    let fixed = |h: u32| Style {
        width: Length::Fixed(50),
        height: Length::Fixed(h),
        ..Style::DEFAULT
    };
    let a = tree.add(Some(card), fixed(20));
    let badge = tree.add(
        Some(card),
        Style {
            pin: Pin::TopRight,
            at: (2, 3),
            ..fixed(8)
        },
    );
    let b = tree.add(Some(card), fixed(30));
    let bar = tree.add(
        Some(card),
        Style {
            pin: Pin::BottomLeft,
            width: Length::Fill(1),
            ..fixed(4)
        },
    );
    layout(&mut tree, 0, BOUNDS);
    // The card is as tall as the two in the flow and the gap between them: the pinned ones take no room.
    assert_eq!(tree.nodes[card].rect, Rect::new(0, 0, 200, 75));
    assert_eq!(tree.nodes[a].rect, Rect::new(10, 10, 50, 20));
    assert_eq!(tree.nodes[b].rect, Rect::new(10, 35, 50, 30));
    assert_eq!(tree.nodes[badge].rect, Rect::new(138, 13, 50, 8));
    assert_eq!(tree.nodes[bar].rect, Rect::new(10, 61, 180, 4));
}

#[test]
fn a_dense_grid_fills_its_holes_when_the_tree_lends_the_bytes() {
    let build = |dense: bool, bytes: usize| {
        let mut tree = Tree::new();
        tree.rows = vec![0; bytes];
        let grid = tree.add(
            None,
            Style {
                cols: 3,
                width: Length::Fixed(300),
                dense,
                ..Style::DEFAULT
            },
        );
        let cell = |span: u8| Style {
            height: Length::Fixed(10),
            span,
            ..Style::DEFAULT
        };
        let kids = [2, 2, 1, 1].map(|s| tree.add(Some(grid), cell(s)));
        layout(&mut tree, 0, BOUNDS);
        (kids.map(|k| tree.nodes[k].rect), tree.nodes[grid].rect.h)
    };
    // In order: the second wide one starts a row, and the small ones follow it.
    let (plain, h) = build(false, 64);
    assert_eq!(plain[2], Rect::new(200, 10, 100, 10));
    assert_eq!(plain[3], Rect::new(0, 20, 100, 10));
    assert_eq!(h, 30);
    // Dense: the first small one goes back up next to the first wide one.
    let (dense, h) = build(true, 64);
    assert_eq!(dense[0], Rect::new(0, 0, 200, 10));
    assert_eq!(dense[1], Rect::new(0, 10, 200, 10));
    assert_eq!(dense[2], Rect::new(200, 0, 100, 10));
    assert_eq!(dense[3], Rect::new(200, 10, 100, 10));
    assert_eq!(h, 20);
    // With too few bytes for its rows it places in order, rather than half of each.
    assert_eq!(build(true, 1), build(false, 64));
    assert_eq!(build(true, 0), build(false, 64));
}

/// A dense grid of any length puts each child where a plain search for the first free place puts it: the walk finds its
/// children a few at a time, and a long grid takes many such looks.
#[test]
fn a_long_dense_grid_puts_every_child_in_the_first_free_place() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    for n in 0..cases / 20 {
        let cols = 2 + r.next(7);
        let count = 1 + r.next(120) as usize;
        let mut tree = Tree::new();
        tree.rows = vec![0; 3 * count];
        let grid = tree.add(
            None,
            Style {
                cols: cols as u8,
                width: Length::Fixed(cols * 100),
                dense: true,
                ..Style::DEFAULT
            },
        );
        let mut taken: Vec<Vec<bool>> = Vec::new();
        let mut want = Vec::new();
        for _ in 0..count {
            let (span, rows) = (1 + r.next(cols.min(3)), 1 + r.next(3));
            let id = tree.add(
                Some(grid),
                Style {
                    height: Length::Fixed(10),
                    span: span as u8,
                    row_span: rows as u8,
                    ..Style::DEFAULT
                },
            );
            // The first place from the top left where every cell it covers is free.
            let free = |taken: &Vec<Vec<bool>>, row: usize, col: usize| {
                (row..row + rows as usize).all(|y| {
                    (col..col + span as usize).all(|x| !taken.get(y).is_some_and(|line| line[x]))
                })
            };
            let (row, col) = (0..)
                .flat_map(|row| (0..=(cols - span) as usize).map(move |col| (row, col)))
                .find(|&(row, col)| free(&taken, row, col))
                .unwrap();
            if taken.len() < row + rows as usize {
                taken.resize(row + rows as usize, vec![false; cols as usize]);
            }
            for line in &mut taken[row..row + rows as usize] {
                line[col..col + span as usize].fill(true);
            }
            want.push((id, col as i32 * 100, row));
        }
        layout(&mut tree, 0, BOUNDS);
        // Every row with a child that ends in it is 10 high, and one that only holds the middle of taller children is 0:
        // so where a row starts is counted, not multiplied.
        let ys: Vec<i32> = want
            .iter()
            .map(|&(id, _, _)| tree.nodes[id].rect.y)
            .collect();
        for (k, &(id, x, row)) in want.iter().enumerate() {
            assert_eq!(
                tree.nodes[id].rect.x, x,
                "case {n} (seed {seed}), child {k}: its column"
            );
            for (other, &(_, _, their_row)) in want.iter().enumerate() {
                // A row that only holds the middle of taller children has no height: two rows may start at one place.
                let fits = match row.cmp(&their_row) {
                    std::cmp::Ordering::Less => ys[k] <= ys[other],
                    std::cmp::Ordering::Equal => ys[k] == ys[other],
                    std::cmp::Ordering::Greater => ys[k] >= ys[other],
                };
                assert!(
                    fits,
                    "case {n} (seed {seed}), children {k} and {other}: which row is above"
                );
            }
        }
        // And it is as tall as its rows that have a height.
        let bottom = want
            .iter()
            .map(|&(id, _, _)| tree.nodes[id].rect.bottom())
            .max()
            .unwrap();
        assert_eq!(
            tree.nodes[grid].rect.h as i32, bottom,
            "case {n} (seed {seed})"
        );
    }
}

#[test]
fn a_grid_cell_sits_in_its_row_by_its_own_align_self_and_not_only_the_grids() {
    // A card with a fixed height 10 and one without: the row is 40 high (the tall neighbour). The grid starts its cells at the
    // top; the second cell asks to stretch, the third to sit at the bottom.
    let mut tree = Tree::new();
    let grid = tree.add(
        None,
        Style {
            cols: 3,
            width: Length::Fixed(300),
            ..Style::DEFAULT
        },
    );
    let cell = |h: u32, align_self: SelfAlign| Style {
        height: Length::Fixed(h),
        align_self,
        ..Style::DEFAULT
    };
    let a = tree.add(Some(grid), cell(40, SelfAlign::Auto));
    let b = tree.add(
        Some(grid),
        Style {
            height: Length::Content,
            align_self: SelfAlign::Stretch,
            ..Style::DEFAULT
        },
    );
    let c = tree.add(Some(grid), cell(10, SelfAlign::End));
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[a].rect.h, 40);
    assert_eq!(tree.nodes[b].rect.h, 40, "stretched to the row");
    assert_eq!(tree.nodes[c].rect.y, 30, "at the bottom of the row");
}

#[test]
fn a_clamped_wrapping_row_gives_the_children_after_its_lines_no_room() {
    let run = |lines: u8| {
        let mut tree = Tree::new();
        let page = tree.add(None, Style::DEFAULT);
        let row = tree.add(
            Some(page),
            Style {
                wrap: true,
                gap: 4,
                width: Length::Fixed(100),
                ..Style::DEFAULT
            },
        );
        let kids: Vec<usize> = (0..5)
            .map(|_| {
                tree.add(
                    Some(row),
                    Style {
                        width: Length::Fixed(40),
                        height: Length::Fixed(10),
                        ..Style::DEFAULT
                    },
                )
            })
            .collect();
        // Laid out with every line first, so a child that is cut off later has a place to lose.
        layout(&mut tree, page, BOUNDS);
        tree.nodes[row].style.max_lines = lines;
        tree.touch(row);
        layout(&mut tree, page, BOUNDS);
        let shown = kids.iter().filter(|&&k| tree.nodes[k].rect.w > 0).count();
        (tree.nodes[row].rect.h, shown)
    };
    // Two to a line (40 + 4 + 40), three lines.
    assert_eq!(run(0), (10 * 3 + 4 * 2, 5));
    assert_eq!(run(2), (10 * 2 + 4, 4));
    assert_eq!(run(1), (10, 2));
}

#[test]
fn regression_a_box_whose_padding_reaches_the_limit_is_not_moved_with_what_is_in_it() {
    // Found by the `tree` fuzz target. The padding puts the inside of the page at the far limit of an `i32`, where it is held:
    // when the page moves by 12, what is in it does not, so it cannot be carried along.
    let mut tree = Tree::new();
    let outer = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(39),
            height: Length::Fixed(39),
            padding: [i32::MAX as u32, 0, 0, 0],
            max: Size::new(39, 39),
            reverse: true,
            ..Style::DEFAULT
        },
    );
    let kid = tree.add(
        Some(outer),
        Style {
            width: Length::Fixed(150),
            height: Length::Fixed(10),
            // Its own edges are short of the limit, so only the page says that it is held.
            margin: [72; 4],
            ..Style::DEFAULT
        },
    );
    let inside = tree.add(Some(kid), Style::DEFAULT);
    layout(&mut tree, 0, Rect::new(0, 0, 39, 39));
    let before = tree.nodes[kid].rect;
    let moved = Rect::new(12, 12, 39, 39);
    layout(&mut tree, 0, moved);
    let mut scratch = tree.fresh();
    layout(&mut scratch, 0, moved);
    assert_eq!(tree.rects(), scratch.rects());
    assert_eq!(tree.nodes[kid].rect.x, before.x, "held at the limit");
    assert_eq!(tree.nodes[inside].rect.y, 12 + 72);

    // The usual case: a page that only moves takes everything along, and no style under it is read.
    let (mut tree, _) = page(50);
    layout(&mut tree, 0, BOUNDS);
    (tree.measured, tree.placed) = (0, 0);
    tree.looked.set(0);
    layout(&mut tree, 0, Rect::new(5, 7, 800, 600));
    assert_eq!((tree.measured, tree.placed), (0, 201));
    assert!(tree.looked.get() < 60, "{} styles read", tree.looked.get());
    let mut scratch = tree.fresh();
    layout(&mut scratch, 0, Rect::new(5, 7, 800, 600));
    assert_eq!(tree.rects(), scratch.rects());
}

/// What a change costs next to a layout from scratch, on a page of 400 cards. Run by hand:
/// `cargo test --release -p tsubo --test walk -- --ignored --nocapture`.
#[test]
#[ignore = "a benchmark, run by hand"]
fn speed_of_a_change() {
    let (mut tree, leaves) = page(400);
    let rounds = 2_000u32;
    let time = |tree: &mut Tree, all: bool, grows: bool| {
        let start = std::time::Instant::now();
        for k in 0..rounds {
            let leaf = leaves[if grows { 0 } else { leaves.len() - 1 }];
            tree.nodes[leaf].content =
                Size::new(60 + k % 2 * 20, 10 + u32::from(grows) * (k % 2) * 6);
            if all {
                (0..tree.nodes.len()).for_each(|id| mark(tree, id));
            } else {
                tree.touch(leaf);
            }
            layout(tree, 0, BOUNDS);
        }
        start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds)
    };
    layout(&mut tree, 0, BOUNDS);
    let scratch = time(&mut tree, true, false);
    let wider = time(&mut tree, false, false);
    let taller = time(&mut tree, false, true);
    eprintln!(
        "{} boxes: from scratch {scratch:.1} us; a text that changed in its card {wider:.2} us ({:.0}x); one that got taller, moving \
         every card under it {taller:.1} us ({:.1}x)",
        tree.nodes.len(),
        scratch / wider,
        scratch / taller
    );
    assert!(wider * 20.0 < scratch);
}

/// A page of `cards` cards, each a label, a text that wraps and a label; the cards and the texts are stretched down from
/// the page, which is `width` wide (a fill of the bounds with `None`). Gives the labels and the texts.
fn page_of_texts(cards: usize, width: Option<u32>) -> (Tree, Vec<usize>, Vec<usize>) {
    let (mut tree, leaves) = page(cards);
    tree.nodes[0].style.width = width.map_or(Length::Fill(1), Length::Fixed);
    let mut texts = Vec::new();
    for card in leaves.chunks(3) {
        tree.nodes[card[1]].flows = true;
        tree.nodes[card[1]].content = Size::new(900, 10);
        texts.push(card[1]);
    }
    for id in 0..tree.nodes.len() {
        if tree.nodes[id].parent == Some(0) {
            tree.nodes[id].style.align = CrossAlign::Stretch;
        }
        mark(&mut tree, id);
    }
    (tree, leaves, texts)
}

#[test]
fn a_text_whose_width_the_styles_above_give_is_measured_once_and_again_only_when_they_change() {
    let (mut tree, leaves, texts) = page_of_texts(50, Some(400));
    layout(&mut tree, 0, BOUNDS);
    // 900 of text in a card 400 wide with 4 of padding: three lines of 392, known before anything was placed.
    assert_eq!(tree.measured, 201, "every node once");
    assert_eq!(tree.nodes[texts[7]].rect.w, 392);
    assert_eq!(tree.nodes[texts[7]].rect.h, 30);
    assert_eq!(tree.nodes[texts[7]].asked.get(), 392);
    assert!(tree.nodes[texts[7]].dirty == Dirty::FLOWS && tree.nodes[0].dirty == Dirty::FLOWS);

    // A label changes: it, its card and the page, and no text.
    (tree.measured, tree.placed) = (0, 0);
    tree.looked.set(0);
    tree.nodes[leaves[0]].content = Size::new(90, 16);
    tree.touch(leaves[0]);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 3, "the label, its card, the page");
    assert_eq!(tree.rects(), {
        let mut scratch = tree.fresh();
        layout(&mut scratch, 0, BOUNDS);
        scratch.rects()
    });

    // The page gets narrower: every text is measured again, at the width it now gets.
    tree.measured = 0;
    tree.nodes[0].style.width = Length::Fixed(308);
    tree.touch(0);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 101, "the texts, their cards, the page");
    assert_eq!(tree.nodes[texts[7]].rect.w, 300);
    assert_eq!(tree.nodes[texts[7]].rect.h, 30);
    assert_eq!(tree.nodes[texts[49]].asked.get(), 300);

    // The padding of one card changes: its text is measured again, and no other.
    tree.measured = 0;
    let card = tree.nodes[texts[7]].parent.unwrap();
    tree.nodes[card].style.padding = [54, 4, 54, 4];
    tree.touch(card);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 3, "the text, its card, the page");
    assert_eq!(tree.nodes[texts[7]].rect.w, 200);
    assert_eq!(tree.nodes[texts[7]].rect.h, 50);
    assert_eq!(tree.nodes[texts[8]].asked.get(), 300);
    assert_eq!(tree.rects(), {
        let mut scratch = tree.fresh();
        layout(&mut scratch, 0, BOUNDS);
        scratch.rects()
    });
}

#[test]
fn a_text_in_a_page_that_fills_the_screen_is_measured_again_when_the_screen_changes_width() {
    let (mut tree, _, texts) = page_of_texts(50, None);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 201, "every node once");
    assert_eq!(tree.nodes[texts[3]].rect.w, 792);
    assert_eq!(tree.nodes[texts[3]].rect.h, 20);

    // Only taller: nothing wraps anywhere else.
    tree.measured = 0;
    layout(&mut tree, 0, Rect::new(0, 0, 800, 900));
    assert_eq!(tree.measured, 0);

    // Narrower: the texts wrap at the new width.
    layout(&mut tree, 0, Rect::new(0, 0, 308, 900));
    assert_eq!(tree.measured, 101, "the texts, their cards, the page");
    assert_eq!(tree.nodes[texts[3]].rect.w, 300);
    assert_eq!(tree.nodes[texts[3]].rect.h, 30);
    assert_eq!(tree.rects(), {
        let mut scratch = tree.fresh();
        layout(&mut scratch, 0, Rect::new(0, 0, 308, 900));
        scratch.rects()
    });
}

/// A box is never narrower than its padding, and a text in it is measured at what that leaves.
#[test]
fn a_text_in_a_box_narrower_than_its_padding_is_measured_at_the_width_that_leaves() {
    let column = Style {
        align: CrossAlign::Stretch,
        ..Style::DEFAULT
    };
    let mut tree = Tree::new();
    let page = tree.add(
        None,
        Style {
            width: Length::Fixed(300),
            ..column
        },
    );
    let narrow = tree.add(
        Some(page),
        Style {
            width: Length::Fixed(10),
            padding: [12, 0, 12, 0],
            ..column
        },
    );
    let held = tree.add(
        Some(page),
        Style {
            max: Size::new(20, u32::MAX),
            padding: [13, 0, 13, 0],
            ..column
        },
    );
    let texts = [narrow, held].map(|parent| {
        let text = tree.add(Some(parent), Style::DEFAULT);
        (tree.nodes[text].content, tree.nodes[text].flows) = (Size::new(90, 10), true);
        text
    });
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.measured, 5, "every node once");
    assert_eq!(tree.nodes[narrow].rect.w, 24);
    assert_eq!(tree.nodes[held].rect.w, 20);
    for text in texts {
        assert_eq!(tree.nodes[text].dirty, Dirty::FLOWS);
        assert_eq!(tree.nodes[text].asked.get(), tree.nodes[text].rect.w);
    }
    assert_eq!(tree.nodes[texts[0]].rect.w, 0);
}

/// A text that is moved keeps the mark that says its width is known: the boxes it is now under have to get it too, or a
/// later change of their width would pass the text by.
#[test]
fn regression_a_text_moved_under_another_box_is_measured_again_when_that_box_changes_width() {
    let column = |w: Length| Style {
        width: w,
        align: CrossAlign::Stretch,
        ..Style::DEFAULT
    };
    let mut tree = Tree::new();
    let page = tree.add(None, column(Length::Fixed(400)));
    let left = tree.add(Some(page), column(Length::Fixed(300)));
    let right = tree.add(Some(page), column(Length::Fixed(200)));
    let inner = tree.add(Some(right), column(Length::Content));
    let text = tree.add(Some(left), Style::DEFAULT);
    (tree.nodes[text].content, tree.nodes[text].flows) = (Size::new(600, 10), true);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[text].rect, Rect::new(0, 0, 300, 20));
    assert_eq!(tree.nodes[inner].dirty, Dirty::CLEAN);

    tree.move_to(text, inner);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[text].rect, Rect::new(0, 0, 200, 30));
    assert_eq!(tree.nodes[left].rect.h, 0);
    for id in [inner, right, page] {
        assert!(tree.nodes[id].dirty.any(Dirty::FLOWS), "node {id}");
    }

    tree.nodes[right].style.width = Length::Fixed(100);
    tree.touch(right);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[text].rect, Rect::new(0, 0, 100, 60));

    // And a box with a text in it, moved whole.
    tree.move_to(inner, left);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[text].rect, Rect::new(0, 0, 300, 20));
    tree.nodes[left].style.width = Length::Fixed(150);
    tree.touch(left);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[text].rect, Rect::new(0, 0, 150, 40));
    assert_eq!(tree.rects(), {
        let mut scratch = tree.fresh();
        layout(&mut scratch, 0, BOUNDS);
        scratch.rects()
    });
}

/// A row with a box and a text that fills what the box leaves; `side` is the width of the box.
fn row_of_a_box_and_a_text(side: Length) -> (Tree, usize, usize, usize) {
    let mut tree = Tree::new();
    let row = tree.add(
        None,
        Style {
            axis: Axis::Row,
            width: Length::Fixed(200),
            gap: 10,
            ..Style::DEFAULT
        },
    );
    let side = tree.add(
        Some(row),
        Style {
            width: side,
            height: Length::Fixed(10),
            ..Style::DEFAULT
        },
    );
    tree.nodes[side].content = Size::new(40, 10);
    let text = tree.add(
        Some(row),
        Style {
            width: Length::Fill(1),
            ..Style::DEFAULT
        },
    );
    (tree.nodes[text].content, tree.nodes[text].flows) = (Size::new(400, 10), true);
    (tree, row, side, text)
}

#[test]
fn a_text_that_fills_a_row_beside_boxes_with_widths_of_their_own_is_measured_once() {
    let (mut tree, row, side, text) = row_of_a_box_and_a_text(Length::Fixed(50));
    layout(&mut tree, 0, BOUNDS);
    // 200 less the box and the gap: known before the row is placed.
    assert_eq!(tree.measured, 3, "every node once");
    assert_eq!(tree.nodes[text].rect, Rect::new(60, 0, 140, 30));
    assert_eq!(tree.nodes[text].asked.get(), 140);
    assert_eq!(tree.nodes[text].dirty, Dirty::FLOWS);
    assert_eq!(tree.nodes[side].dirty, Dirty::CLEAN);

    // The box gets wider: the text has less, and is measured again though nothing above it changed.
    tree.nodes[side].style.width = Length::Fixed(90);
    tree.touch(side);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[text].rect, Rect::new(100, 0, 100, 40));
    assert_eq!(tree.nodes[text].asked.get(), 100);

    // Another box comes into the row.
    let more = tree.add(
        Some(row),
        Style {
            width: Length::Fixed(40),
            ..Style::DEFAULT
        },
    );
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(tree.nodes[text].rect, Rect::new(100, 0, 50, 80));
    assert_eq!(tree.nodes[more].rect.x, 160);
    assert_eq!(tree.nodes[text].asked.get(), 50);

    // Boxes that leave no room: the text is not said to have a width, and gets none.
    tree.nodes[side].style.width = Length::Fixed(190);
    tree.touch(side);
    layout(&mut tree, 0, BOUNDS);
    assert_eq!(width_given(&tree, text, 0, Some(BOUNDS.w)), None);
    assert_eq!(tree.rects(), {
        let mut scratch = tree.fresh();
        layout(&mut scratch, 0, BOUNDS);
        scratch.rects()
    });
}

/// The room beside the boxes is the text's only while they do not have to give: not when it starts from more than that
/// room, or may not be as narrow.
#[test]
fn a_text_that_asks_for_more_than_the_boxes_beside_it_leave_waits_for_its_width() {
    type Edit = fn(&mut Style);
    let asks: [(Edit, u32); 4] = [
        (|st| st.basis = 170, 146),
        (|st| st.min = Size::new(180, 0), 180),
        (|st| st.basis = 30, 140),
        (|st| st.max = Size::new(90, u32::MAX), 90),
    ];
    for (n, (ask, wide)) in asks.into_iter().enumerate() {
        let (mut tree, _, side, text) = row_of_a_box_and_a_text(Length::Fixed(50));
        tree.nodes[side].style.shrink = 1;
        tree.nodes[text].style.shrink = 1;
        ask(&mut tree.nodes[text].style);
        layout(&mut tree, 0, BOUNDS);
        let known = n >= 2;
        assert_eq!(tree.nodes[text].rect.w, wide, "case {n}");
        assert_eq!(tree.nodes[text].asked.get(), wide, "case {n}");
        assert_eq!(
            width_given(&tree, text, 0, Some(BOUNDS.w)),
            known.then_some(wide),
            "case {n}"
        );
        assert_eq!(tree.nodes[text].dirty == Dirty::FLOWS, known, "case {n}");
    }
}

#[test]
fn a_text_beside_a_box_as_wide_as_its_content_still_waits_for_its_width() {
    let (mut tree, row, side, text) = row_of_a_box_and_a_text(Length::Content);
    layout(&mut tree, 0, BOUNDS);
    // What is left beside the box is known only once the row is placed.
    assert_eq!(tree.nodes[text].rect, Rect::new(50, 0, 150, 30));
    assert_eq!(tree.nodes[text].dirty, Dirty::SOFT);
    assert_eq!(tree.nodes[row].dirty, Dirty::SOFT);
    assert_eq!(tree.nodes[side].dirty, Dirty::CLEAN);
}

/// What a change costs on a page where every card has a text that wraps (400 cards): the texts take their width from the
/// page, so each is a soft row. Run by hand: `cargo test --release -p tsubo --test walk -- --ignored --nocapture`.
#[test]
#[ignore = "a benchmark, run by hand"]
fn speed_of_a_change_among_texts_that_wrap() {
    let (mut tree, leaves, _) = page_of_texts(400, Some(400));
    layout(&mut tree, 0, BOUNDS);
    let rounds = 2_000u32;
    let mut time = |all: bool, grows: bool| {
        (tree.measured, tree.placed) = (0, 0);
        let start = std::time::Instant::now();
        for k in 0..rounds {
            let leaf = leaves[if grows { 0 } else { leaves.len() - 1 }];
            tree.nodes[leaf].content =
                Size::new(60 + k % 2 * 20, 10 + u32::from(grows) * (k % 2) * 6);
            if all {
                (0..tree.nodes.len()).for_each(|id| mark(&mut tree, id));
            } else {
                tree.touch(leaf);
            }
            layout(&mut tree, 0, BOUNDS);
        }
        (
            start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds),
            tree.measured / rounds as usize,
            tree.placed / rounds as usize,
        )
    };
    let scratch = time(true, false);
    let wider = time(false, false);
    let taller = time(false, true);
    eprintln!(
        "texts that wrap, (us, measured, placed): from scratch {scratch:.1?}; a text that changed in its card {wider:.1?}; one \
         that got taller {taller:.1?}"
    );
}

/// A text that wraps is as tall as the width it is given makes it, and what is under it moves down: in a column that
/// stretches it and beside a box in a row, as Taffy lays it out with a measure function.
#[test]
fn a_text_that_wraps_is_measured_at_the_width_it_is_given_as_taffy_does() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let px = t::LengthPercentage::from_length;
    for n in 0..cases {
        let width = 100 + r.next(400);
        let gap = r.next(8);
        let mut tree = Tree::new();
        let root = tree.add(
            None,
            Style {
                width: Length::Fixed(width),
                gap,
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            },
        );
        let mut theirs: t::TaffyTree<Size> = t::TaffyTree::new();
        // Their text: no least width of its own (CSS would ask for its narrowest word).
        let their_text = |grow: f32| t::Style {
            flex_grow: grow,
            flex_basis: if grow > 0.0 {
                t::Dimension::from_length(0.0)
            } else {
                t::Dimension::AUTO
            },
            min_size: t::Size {
                width: t::LengthPercentageAuto::from_length(0.0),
                height: t::LengthPercentageAuto::AUTO,
            },
            ..Default::default()
        };
        let fixed = |w: u32, h: u32| t::Style {
            size: t::Size {
                width: t::Dimension::from_length(w as f32),
                height: t::Dimension::from_length(h as f32),
            },
            flex_shrink: 0.0,
            ..Default::default()
        };
        let (mut pairs, mut kids) = (Vec::new(), Vec::new());
        for _ in 0..1 + r.next(6) {
            let one = Size::new(1 + r.next(900), 8 + r.next(10));
            let pad = if r.next(3) == 0 { 1 + r.next(6) } else { 0 };
            match r.next(3) {
                0 => {
                    let id = tree.add(
                        Some(root),
                        Style {
                            padding: [pad; 4],
                            ..Style::DEFAULT
                        },
                    );
                    (tree.nodes[id].content, tree.nodes[id].flows) = (one, true);
                    let mut st = their_text(0.0);
                    st.padding = t::Rect {
                        left: px(pad as f32),
                        right: px(pad as f32),
                        top: px(pad as f32),
                        bottom: px(pad as f32),
                    };
                    let node = theirs.new_leaf_with_context(st, one).unwrap();
                    pairs.push((id, node));
                    kids.push(node);
                }
                1 => {
                    let (w, h) = (5 + r.next(80), 5 + r.next(40));
                    let id = tree.add(
                        Some(root),
                        Style {
                            width: Length::Fixed(w),
                            height: Length::Fixed(h),
                            align_self: SelfAlign::Start,
                            ..Style::DEFAULT
                        },
                    );
                    let mut st = fixed(w, h);
                    st.align_self = Some(t::AlignSelf::START);
                    let node = theirs.new_leaf(st).unwrap();
                    pairs.push((id, node));
                    kids.push(node);
                }
                _ => {
                    let (w, h) = (5 + r.next(80), 5 + r.next(40));
                    let row = tree.add(
                        Some(root),
                        Style {
                            axis: Axis::Row,
                            gap,
                            ..Style::DEFAULT
                        },
                    );
                    let side = tree.add(
                        Some(row),
                        Style {
                            width: Length::Fixed(w),
                            height: Length::Fixed(h),
                            ..Style::DEFAULT
                        },
                    );
                    let text = tree.add(
                        Some(row),
                        Style {
                            width: Length::Fill(1),
                            ..Style::DEFAULT
                        },
                    );
                    (tree.nodes[text].content, tree.nodes[text].flows) = (one, true);
                    let their_side = theirs.new_leaf(fixed(w, h)).unwrap();
                    let their_text = theirs.new_leaf_with_context(their_text(1.0), one).unwrap();
                    let their_row = theirs
                        .new_with_children(
                            t::Style {
                                align_items: t::AlignItems::START,
                                gap: t::Size {
                                    width: px(gap as f32),
                                    height: px(0.0),
                                },
                                ..Default::default()
                            },
                            &[their_side, their_text],
                        )
                        .unwrap();
                    pairs.extend([(row, their_row), (side, their_side), (text, their_text)]);
                    kids.push(their_row);
                }
            }
        }
        let troot = theirs
            .new_with_children(
                t::Style {
                    flex_direction: t::FlexDirection::Column,
                    size: t::Size {
                        width: t::Dimension::from_length(width as f32),
                        height: t::Dimension::AUTO,
                    },
                    gap: t::Size {
                        width: px(0.0),
                        height: px(gap as f32),
                    },
                    ..Default::default()
                },
                &kids,
            )
            .unwrap();
        theirs
            .compute_layout_with_measure(troot, t::Size::MAX_CONTENT, |inputs, _, one, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.0,
                    |known, room| {
                        let Some(one) = one else {
                            return t::Size::ZERO;
                        };
                        // The room is what is inside the padding; a known width is the whole box.
                        let width = match room.width {
                            t::AvailableSpace::Definite(w) => w,
                            _ if known.width.is_some() => known.width.unwrap_or(0.0),
                            t::AvailableSpace::MinContent => 1.0,
                            t::AvailableSpace::MaxContent => f32::MAX,
                        };
                        let size = flowed(*one, width.min(4e9) as u32);
                        t::Size {
                            width: size.w as f32,
                            height: size.h as f32,
                        }
                    },
                )
            })
            .unwrap();
        layout(&mut tree, 0, BOUNDS);
        // Where each box is on the page: Taffy says where it is in its parent.
        for &(id, node) in &pairs {
            let (mine, l) = (tree.nodes[id].rect, theirs.layout(node).unwrap());
            let up = tree.nodes[id]
                .parent
                .map_or((0, 0), |p| (tree.nodes[p].rect.x, tree.nodes[p].rect.y));
            let flows = tree.nodes[id].flows;
            // A text is as wide as its lines here and as its cell there: only where it starts and how tall it is are held.
            let same = mine.x - up.0 == l.location.x as i32
                && mine.y - up.1 == l.location.y as i32
                && mine.h == l.size.height as u32
                && (flows || mine.w == l.size.width as u32);
            assert!(
                same,
                "case {n} (seed {seed}), node {id}: {mine:?} against {:?} {:?}",
                l.location, l.size
            );
        }
        assert_eq!(
            tree.nodes[root].rect.h,
            theirs.layout(troot).unwrap().size.height as u32,
            "case {n} (seed {seed}): the page"
        );
    }
}

/// What a wrapping row of 600 boxes costs when its width changes, against Taffy with the same row:
/// `cargo test --release -p tsubo --test walk -- --ignored --nocapture`.
#[test]
#[ignore = "a benchmark, run by hand"]
fn speed_of_a_wrapping_row() {
    let row = |w: u32| Style {
        axis: Axis::Row,
        wrap: true,
        width: Length::Fixed(w),
        gap: 4,
        ..Style::DEFAULT
    };
    let mut tree = Tree::new();
    let root = tree.add(None, row(600));
    let mut theirs: t::TaffyTree<()> = t::TaffyTree::new();
    let their_row = |w: f32| t::Style {
        display: t::Display::Flex,
        flex_wrap: t::FlexWrap::Wrap,
        align_items: t::AlignItems::START,
        size: t::Size {
            width: t::Dimension::from_length(w),
            height: t::Dimension::AUTO,
        },
        gap: t::Size {
            width: t::LengthPercentage::from_length(4.0),
            height: t::LengthPercentage::from_length(4.0),
        },
        ..Default::default()
    };
    let mut kids = Vec::new();
    for k in 0..600u32 {
        let (w, h) = (20 + k % 7 * 6, 12 + k % 3 * 4);
        tree.add(
            Some(root),
            Style {
                width: Length::Fixed(w),
                height: Length::Fixed(h),
                ..Style::DEFAULT
            },
        );
        kids.push(
            theirs
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::from_length(w as f32),
                        height: t::Dimension::from_length(h as f32),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let troot = theirs.new_with_children(their_row(600.0), &kids).unwrap();
    layout(&mut tree, 0, BOUNDS);
    theirs.compute_layout(troot, t::Size::MAX_CONTENT).unwrap();
    assert_eq!(
        tree.nodes[root].rect.h,
        theirs.layout(troot).unwrap().size.height as u32,
        "the same row on both sides"
    );
    let rounds = 2_000u32;
    let start = std::time::Instant::now();
    for k in 0..rounds {
        tree.nodes[root].style = row(if k % 2 == 0 { 608 } else { 808 });
        tree.touch(root);
        layout(&mut tree, 0, BOUNDS);
    }
    let ours = start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);
    let start = std::time::Instant::now();
    for k in 0..rounds {
        theirs
            .set_style(troot, their_row(if k % 2 == 0 { 608.0 } else { 808.0 }))
            .unwrap();
        theirs.compute_layout(troot, t::Size::MAX_CONTENT).unwrap();
    }
    let taffy = start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);
    eprintln!(
        "600 boxes in a wrapping row that changes width: tsubo {ours:.1} us, Taffy {taffy:.1} us ({:.1}x)",
        taffy / ours
    );
}

#[test]
fn regression_ordered_dense_grid_does_not_rescan_siblings_per_batch() {
    let n = 1600usize;
    let mut tree = Tree::new();
    tree.rows = vec![0; n];
    let root = tree.add(
        None,
        Style {
            cols: 4,
            dense: true,
            width: Length::Fixed(400),
            rows: Track::fixed(10),
            align: CrossAlign::Stretch,
            ..Style::DEFAULT
        },
    );
    for _ in 0..n {
        tree.add(
            Some(root),
            Style {
                height: Length::Fixed(10),
                ..Style::DEFAULT
            },
        );
    }
    tree.looked.set(0);
    layout(&mut tree, root, BOUNDS);
    for i in 0..n {
        assert_eq!(
            tree.nodes[i + 1].rect,
            Rect::new((i % 4 * 100) as i32, (i / 4 * 10) as i32, 100, 10)
        );
    }
    assert!(
        tree.looked.get() < n * 80,
        "{} style reads for {n} children",
        tree.looked.get()
    );
    let mut indexed = tree.fresh();
    indexed.dense_indexes[root] = vec![None; n];
    layout(&mut indexed, root, BOUNDS);
    assert_eq!(indexed.rects(), tree.rects());
    assert!(
        indexed.dense_indexes[root].iter().all(Option::is_none),
        "ordered children need no index"
    );
}

#[test]
fn regression_dense_index_matches_fallback_and_rebuilds_after_changes() {
    fn grid(capacity: usize) -> Tree {
        let n = 160usize;
        let mut tree = Tree::new();
        tree.rows = vec![0; n * 3];
        let root = tree.add(
            None,
            Style {
                cols: 4,
                dense: true,
                width: Length::Fixed(400),
                rows: Track::fixed(10),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            },
        );
        tree.dense_indexes[root] = vec![None; capacity];
        for k in 0..n {
            tree.add(
                Some(root),
                Style {
                    span: if k % 3 == 0 { 2 } else { 1 },
                    row_span: if k % 11 == 0 { 2 } else { 1 },
                    ..Style::DEFAULT
                },
            );
        }
        tree
    }
    let mut reference = grid(0);
    let mut exact = grid(160);
    let mut oversized = grid(180);
    let mut short = grid(159);
    for round in 0..3 {
        for tree in [&mut reference, &mut exact, &mut oversized, &mut short] {
            if round > 0 {
                tree.nodes[1].style.span = if round == 1 { 1 } else { 2 };
                tree.touch(1);
            }
            tree.looked.set(0);
            layout(tree, 0, BOUNDS);
        }
        assert_eq!(exact.rects(), reference.rects());
        assert_eq!(oversized.rects(), reference.rects());
        assert_eq!(short.rects(), reference.rects());
        assert!(short.dense_indexes[0].iter().all(Option::is_none));
        let cells: Vec<_> = exact.dense_indexes[0]
            .iter()
            .flatten()
            .map(|(at, _)| *at)
            .collect();
        assert_eq!(cells.len(), 160);
        assert!(cells.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            oversized.dense_indexes[0][160..]
                .iter()
                .all(Option::is_none)
        );
        assert!(
            exact.looked.get() < reference.looked.get(),
            "index must avoid repeated scans"
        );
    }
}

#[test]
fn regression_dense_index_handles_nested_grids_and_scratch_exhaustion() {
    fn grid(indexed: bool) -> (Tree, [usize; 2]) {
        let mut tree = Tree::new();
        tree.rows = vec![0; 128];
        let root = tree.add(
            None,
            Style {
                width: Length::Fixed(400),
                ..Style::DEFAULT
            },
        );
        let mut grids = [0; 2];
        for g in &mut grids {
            *g = tree.add(
                Some(root),
                Style {
                    cols: 4,
                    dense: true,
                    width: Length::Fixed(400),
                    rows: Track::fixed(10),
                    ..Style::DEFAULT
                },
            );
            if indexed {
                tree.dense_indexes[*g] = vec![None; 80];
            }
            for k in 0..50 {
                tree.add(
                    Some(*g),
                    Style {
                        span: [3, 2, 1][k % 3],
                        row_span: if k % 5 == 0 { 2 } else { 1 },
                        height: Length::Fixed(10),
                        ..Style::DEFAULT
                    },
                );
            }
        }
        (tree, grids)
    }
    let (mut reference, grids) = grid(false);
    let (mut indexed, _) = grid(true);
    for capacity in [128, 1, 128] {
        reference.rows.resize(capacity, 0);
        indexed.rows.resize(capacity, 0);
        for g in grids {
            reference.touch(g);
            indexed.touch(g);
        }
        layout(&mut reference, 0, BOUNDS);
        layout(&mut indexed, 0, BOUNDS);
        assert_eq!(
            indexed.rects(),
            reference.rects(),
            "scratch rows={capacity}"
        );
        for g in grids {
            let index = &indexed.dense_indexes[g];
            if capacity == 1 {
                assert!(index.iter().all(Option::is_none));
                assert_eq!(indexed.nodes[indexed.nodes[g].first.unwrap()].cell, None);
            } else {
                assert_eq!(index.iter().flatten().count(), 50);
            }
        }
    }
}

#[test]
fn regression_random_dense_index_matches_bounded_fallback() {
    let mut r = Rng(31337);
    for _ in 0..100 {
        let mut tree = Tree::new();
        tree.rows = vec![0; 512];
        let root = tree.add(
            None,
            Style {
                cols: 2 + r.next(7) as u8,
                dense: true,
                width: Length::Fixed(336),
                rows: Track::fixed(10),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            },
        );
        let n = 20 + r.next(100) as usize;
        for _ in 0..n {
            tree.add(
                Some(root),
                Style {
                    span: 1 + r.next(4) as u8,
                    row_span: 1 + r.next(3) as u8,
                    height: if r.next(2) == 0 {
                        Length::Content
                    } else {
                        Length::Fixed(10)
                    },
                    pin: if r.next(12) == 0 {
                        Pin::TopLeft
                    } else {
                        Pin::Flow
                    },
                    ..Style::DEFAULT
                },
            );
        }
        let mut indexed = tree.clone();
        indexed.dense_indexes[root] = vec![None; n];
        layout(&mut tree, root, BOUNDS);
        layout(&mut indexed, root, BOUNDS);
        assert_eq!(indexed.rects(), tree.rects());
        for (a, b) in indexed.nodes.iter().zip(&tree.nodes) {
            assert_eq!(a.cell, b.cell);
        }
    }
}

/// Median full-layout time on the same span workload, including packing and reading-order traversal.
#[test]
#[ignore = "a benchmark, run by hand"]
fn speed_of_dense_grid_median() {
    eprintln!(
        "index: {} bytes per entry on this host",
        core::mem::size_of::<Option<DenseEntry<usize>>>()
    );
    for (name, n, dense, backfill, row_spans, indexed) in [
        ("plain-matched", 6400, false, true, true, false),
        ("dense-ordered", 6400, true, false, false, false),
        ("dense-holes-fallback", 6400, true, true, true, false),
        ("dense-holes-indexed", 1600, true, true, true, true),
        ("dense-holes-indexed", 6400, true, true, true, true),
    ] {
        let mut tree = Tree::new();
        tree.rows = vec![0; n * 2];
        let root = tree.add(
            None,
            Style {
                cols: 4,
                dense,
                width: Length::Fixed(400),
                align: CrossAlign::Stretch,
                ..Style::DEFAULT
            },
        );
        if indexed {
            tree.dense_indexes[root] = vec![None; n];
        }
        for k in 0..n {
            tree.add(
                Some(root),
                Style {
                    height: if row_spans && k % 5 == 0 {
                        Length::Content
                    } else {
                        Length::Fixed(10 + (k % 3) as u32)
                    },
                    span: if backfill { [3, 2, 1][k % 3] } else { 1 },
                    row_span: if row_spans && k % 5 == 0 { 2 } else { 1 },
                    ..Style::DEFAULT
                },
            );
        }
        let mut times = Vec::new();
        for _ in 0..7 {
            let start = std::time::Instant::now();
            for _ in 0..10 {
                tree.touch(root);
                layout(&mut tree, root, BOUNDS);
            }
            times.push(start.elapsed());
            std::hint::black_box(tree.nodes[root].rect);
        }
        times.sort_unstable();
        eprintln!(
            "{name} {n} median {:.3} ms/layout (7 samples of 10)",
            times[3].as_secs_f64() * 100.0
        );
    }
}

/// What a grid costs for each child as it gets longer: dense, with stretched children over two rows, and plain. A cost that
/// stays the same for each child is a walk that does not look at the grid again for every one of them.
#[test]
#[ignore = "a benchmark, run by hand"]
fn speed_of_a_long_grid() {
    let time = |n: u32, dense: bool, spans: bool| {
        let mut tree = Tree::new();
        tree.rows = vec![0; 2 * n as usize];
        let grid = Style {
            cols: 4,
            width: Length::Fixed(400),
            align: CrossAlign::Stretch,
            dense,
            ..Style::DEFAULT
        };
        let root = tree.add(None, grid);
        for k in 0..n {
            tree.add(
                Some(root),
                Style {
                    height: if spans && k % 5 == 0 {
                        Length::Content
                    } else {
                        Length::Fixed(10 + k % 3)
                    },
                    span: if dense { 1 + (k % 3 == 0) as u8 } else { 1 },
                    row_span: if spans && k % 5 == 0 { 2 } else { 1 },
                    ..Style::DEFAULT
                },
            );
        }
        let rounds = (400_000 / n).max(3);
        let start = std::time::Instant::now();
        for _ in 0..rounds {
            tree.touch(root);
            layout(&mut tree, 0, BOUNDS);
        }
        start.elapsed().as_secs_f64() * 1e9 / f64::from(rounds) / f64::from(n)
    };
    for (name, dense, spans) in [
        ("plain", false, false),
        ("dense", true, false),
        ("row spans", false, true),
        ("dense, row spans", true, true),
    ] {
        let at: Vec<String> = [100, 400, 1600, 6400]
            .iter()
            .map(|&n| format!("{:.0}", time(n, dense, spans)))
            .collect();
        eprintln!(
            "{name}: {} ns a child at 100, 400, 1600, 6400 children",
            at.join(", ")
        );
    }
}

/// Found by holding this walk to the toolkit's (`walks_agree` in `fusuma-ui`): a side made by a ratio was measured under
/// the padding and placed at the padding, so the box above was smaller than what is in it.
#[test]
fn regression_a_side_made_by_a_ratio_is_never_under_its_padding() {
    let mut tree = Tree::new();
    let page = tree.add(None, Style::DEFAULT);
    let wide = tree.add(
        Some(page),
        Style {
            width: Length::Fixed(32),
            padding: [6; 4],
            ratio: 4096,
            ..Style::DEFAULT
        },
    );
    layout(&mut tree, 0, BOUNDS);
    // 32 over 4 is 8, and the padding alone is 12.
    assert_eq!(tree.nodes[wide].rect, Rect::new(0, 0, 32, 12));
    assert_eq!(tree.nodes[page].rect.h, 12);
}

#[test]
fn regression_column_wrap_restyles_and_falls_back_when_height_is_indefinite() {
    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Fixed(100),
            ..Style::DEFAULT
        },
    );
    let children: Vec<_> = (0..3)
        .map(|_| {
            tree.add(
                Some(root),
                Style {
                    width: Length::Fixed(20),
                    height: Length::Fixed(40),
                    ..Style::DEFAULT
                },
            )
        })
        .collect();
    let bounds = Rect::new(0, 0, 100, 100);
    layout(&mut tree, root, bounds);
    let positions = |tree: &Tree| {
        children
            .iter()
            .map(|&id| (tree.nodes[id].rect.x, tree.nodes[id].rect.y))
            .collect::<Vec<_>>()
    };
    assert_eq!(positions(&tree), [(0, 0), (0, 40), (20, 0)]);

    // Content is intrinsic and has no wrapping limit. At this layout root,
    // fill and percentages instead resolve against the 100px-tall bounds.
    for (height, root_height, expected) in [
        (Length::Content, 120, [(0, 0), (0, 40), (0, 80)]),
        (Length::Fill(1), 100, [(0, 0), (0, 40), (20, 0)]),
        (Length::Percent(50), 50, [(0, 0), (20, 0), (40, 0)]),
        (
            Length::PercentBasisPoints(5000),
            50,
            [(0, 0), (20, 0), (40, 0)],
        ),
    ] {
        tree.nodes[root].style.height = height;
        tree.touch(root);
        layout(&mut tree, root, bounds);
        assert_eq!(
            tree.nodes[root].rect,
            Rect::new(0, 0, 100, root_height),
            "{height:?}"
        );
        assert_eq!(positions(&tree), expected, "{height:?}");
        let mut fresh = tree.fresh();
        layout(&mut fresh, root, bounds);
        assert_eq!(tree.rects(), fresh.rects(), "{height:?}");
    }

    tree.nodes[root].style.height = Length::Fixed(120);
    tree.touch(root);
    layout(&mut tree, root, bounds);
    assert_eq!(positions(&tree), [(0, 0), (0, 40), (0, 80)]);

    tree.nodes[root].style.height = Length::Fixed(80);
    tree.touch(root);
    layout(&mut tree, root, bounds);
    assert_eq!(positions(&tree), [(0, 0), (0, 40), (20, 0)]);
    let mut fresh = tree.fresh();
    layout(&mut fresh, root, bounds);
    assert_eq!(tree.rects(), fresh.rects());

    tree.nodes[children[0]].style.height = Length::Fixed(50);
    tree.touch(children[0]);
    layout(&mut tree, root, bounds);
    assert_eq!(positions(&tree), [(0, 0), (20, 0), (20, 40)]);
    let mut fresh = tree.fresh();
    layout(&mut fresh, root, bounds);
    assert_eq!(tree.rects(), fresh.rects());
}

#[test]
fn regression_column_wrap_measures_with_clamped_definite_height() {
    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            wrap: true,
            column_wrap: true,
            height: Length::Fixed(120),
            max: Size::new(u32::MAX, 80),
            ..Style::DEFAULT
        },
    );
    for _ in 0..3 {
        tree.add(
            Some(root),
            Style {
                width: Length::Fixed(20),
                height: Length::Fixed(40),
                ..Style::DEFAULT
            },
        );
    }
    layout(&mut tree, root, Rect::new(0, 0, 400, 400));
    assert_eq!(tree.rect(root), Rect::new(0, 0, 40, 80));
}

#[test]
fn regression_column_cross_percent_remeasures_width_dependent_content() {
    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fixed(100),
            height: Length::Fixed(100),
            ..Style::DEFAULT
        },
    );
    let child = tree.add(
        Some(root),
        Style {
            width: Length::Percent(50),
            ..Style::DEFAULT
        },
    );
    tree.nodes[child].flows = true;
    tree.nodes[child].content = Size::new(100, 10);
    mark(&mut tree, child);
    layout(&mut tree, root, Rect::new(0, 0, 400, 400));
    assert_eq!(tree.rect(child).w, 50);
    assert_eq!(tree.rect(child).h, 20);
    assert_eq!(tree.nodes[child].asked.get(), 50);
    for (width, child_width, child_height) in [(200, 100, 10), (60, 30, 40)] {
        tree.nodes[root].style.width = Length::Fixed(width);
        tree.touch(root);
        layout(&mut tree, root, Rect::new(0, 0, 400, 400));
        assert_eq!(
            (tree.rect(child).w, tree.rect(child).h),
            (child_width, child_height)
        );
        assert_eq!(tree.nodes[child].asked.get(), child_width);
        let mut fresh = tree.fresh();
        layout(&mut fresh, root, Rect::new(0, 0, 400, 400));
        assert_eq!(tree.rects(), fresh.rects());
    }
}

#[test]
fn regression_column_fill_cross_percent_remeasures_width_dependent_content() {
    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            width: Length::Fixed(200),
            height: Length::Fixed(300),
            ..Style::DEFAULT
        },
    );
    let flow = tree.add(
        Some(root),
        Style {
            wrap: true,
            column_wrap: true,
            width: Length::Fill(1),
            height: Length::Fixed(100),
            ..Style::DEFAULT
        },
    );
    let child = tree.add(
        Some(flow),
        Style {
            width: Length::Percent(50),
            ..Style::DEFAULT
        },
    );
    tree.nodes[child].flows = true;
    tree.nodes[child].content = Size::new(100, 10);
    mark(&mut tree, child);
    for (width, child_width, child_height) in [(200, 100, 10), (100, 50, 20), (60, 30, 40)] {
        tree.nodes[root].style.width = Length::Fixed(width);
        tree.touch(root);
        layout(&mut tree, root, Rect::new(0, 0, 400, 400));
        assert_eq!(
            (tree.rect(child).w, tree.rect(child).h),
            (child_width, child_height)
        );
        assert_eq!(tree.nodes[child].asked.get(), child_width);
        let mut fresh = tree.fresh();
        layout(&mut fresh, root, Rect::new(0, 0, 400, 400));
        assert_eq!(tree.rects(), fresh.rects());
    }
}

/// Reproducible, bounded root-dirty samples; this is not a full from-scratch or latency-tail benchmark.
#[test]
#[ignore = "a benchmark: run by hand"]
fn lay04_standalone_fixture_samples() {
    for (name, cols, dense, indexed, row_capacity, column, cross) in [
        ("grid-15-boundary", 15, false, false, 128, false, true),
        ("grid-16-boundary", 16, false, false, 128, false, true),
        ("grid-17-ordinary", 17, false, false, 128, false, false),
        ("grid-17-crossing", 17, false, false, 128, false, true),
        ("dense-3-indexed", 3, true, true, 128, false, false),
        ("dense-3-no-index", 3, true, false, 128, false, false),
        ("dense-3-no-rows", 3, true, false, 0, false, false),
        ("column-wrap-fixed", 0, false, false, 128, true, false),
    ] {
        let mut tree = Tree::new();
        tree.rows = vec![0; row_capacity];
        let root = tree.add(
            None,
            Style {
                cols,
                dense,
                wrap: column,
                column_wrap: column,
                width: Length::Fixed(if column { 100 } else { u32::from(cols) * 10 }),
                height: if column {
                    Length::Fixed(100)
                } else {
                    Length::Content
                },
                ..Style::DEFAULT
            },
        );
        let count = if column {
            4
        } else if dense {
            7
        } else {
            usize::from(cols) * 2
        };
        if indexed {
            tree.dense_indexes[root] = vec![None; count];
        }
        for i in 0..count {
            tree.add(
                Some(root),
                Style {
                    width: if column {
                        Length::Fixed(20)
                    } else {
                        Length::Content
                    },
                    height: Length::Fixed(if column { 40 } else { 10 }),
                    span: if dense { [2, 2, 1, 1, 2, 1, 1][i] } else { 1 },
                    row_span: if cross && i == usize::from(cols) - 1 {
                        2
                    } else {
                        1
                    },
                    ..Style::DEFAULT
                },
            );
        }
        let bounds = Rect::new(0, 0, if column { 100 } else { u32::from(cols) * 10 }, 300);
        layout(&mut tree, root, bounds);
        let expected = tree.rects();
        let mut samples = [0u128; 7];
        for sample in &mut samples {
            let start = std::time::Instant::now();
            for _ in 0..100 {
                tree.touch(root);
                layout(&mut tree, root, bounds);
                std::hint::black_box(tree.nodes[root].rect);
            }
            *sample = start.elapsed().as_nanos() / 100;
            assert_eq!(
                tree.rects(),
                expected,
                "root-dirty geometry changed: {name}"
            );
        }
        println!(
            "sample case={name} mode=root-dirty samples=7 layouts_per_sample=100 unit=ns rows={row_capacity} index_entries={} values={samples:?}",
            if indexed { count } else { 0 }
        );
    }
}

#[test]
fn regression_grid_ratio_relayouts_parent_after_descendant_change() {
    let mut tree = Tree::new();
    let root = tree.add(
        None,
        Style {
            axis: Axis::Column,
            width: Length::Fixed(135),
            height: Length::Fixed(132),
            align: CrossAlign::End,
            justify: Justify::Center,
            gap: 7,
            ..Style::DEFAULT
        },
    );
    let mut tracks = [Track::EQUAL; 8];
    tracks[..3].copy_from_slice(&[Track::fixed(20), Track::fill(1), Track::AUTO]);
    let grid = tree.add(
        Some(root),
        Style {
            cols: 3,
            tracks,
            height: Length::Fixed(76),
            ratio: 1068,
            margin: [3, 0, 0, 5],
            gap: 1,
            shrink: 0,
            ..Style::DEFAULT
        },
    );
    let first = tree.add(
        Some(grid),
        Style {
            width: Length::Percent(68),
            height: Length::Fixed(65),
            margin: [4, 1, 5, 1],
            ..Style::DEFAULT
        },
    );
    tree.nodes[first].content = Size::new(1, 13);
    let child = tree.add(
        Some(grid),
        Style {
            width: Length::Fixed(194),
            wrap: true,
            ..Style::DEFAULT
        },
    );
    tree.nodes[child].content = Size::new(16, 25);
    let last = tree.add(
        Some(grid),
        Style {
            width: Length::Fixed(269),
            height: Length::Fill(1),
            ..Style::DEFAULT
        },
    );
    tree.nodes[last].content = Size::new(12, 29);
    tree.nodes[grid].flows = true;
    tree.nodes[grid].content = Size::new(185, 7);
    layout(&mut tree, root, BOUNDS);
    let original = tree.nodes[child].style;
    assert_eq!(tree.measured(grid).w, 79);
    assert_eq!(tree.rect(grid).w, 291);
    let changed = Style {
        width: Length::Fixed(254),
        height: Length::Percent(55),
        span: 3,
        wrap: true,
        ..Style::DEFAULT
    };
    // The grid's ratio holds its measured width at 79, while the placement
    // minimum falls from 291 to 79 and then rises again when the edit is undone.
    for (style, width) in [(changed, 79), (original, 291)] {
        tree.nodes[child].style = style;
        tree.touch(child);
        let mut fresh = tree.fresh();
        layout(&mut fresh, root, BOUNDS);
        layout(&mut tree, root, BOUNDS);
        assert_eq!(tree.measured(grid).w, 79);
        assert_eq!(tree.rect(grid).w, width);
        assert_eq!(tree.rects(), fresh.rects());
    }
}
