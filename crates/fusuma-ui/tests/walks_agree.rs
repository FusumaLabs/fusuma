//! The two layout walks against each other: `fusuma-ui` lays its tree out with a walk of its own over `tsubo`'s lines, wraps
//! and grids, and `tsubo::tree` is the walk any other tree uses. What a child asks of its line, percents, pins, dense
//! grids and wrapping at a width only the parent knows are written in both. The same random trees, laid out by both, must
//! put every box at the same place, to the pixel.
#![cfg(feature = "box-model")]
#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use fusuma_render::Rect;
use fusuma_ui::{Axis, CrossAlign, Justify, Length, NodeId, Pin, SelfAlign, Style, Theme, Tree};
use sumie::{Embedded, Frame};
use tsubo::Size;
use tsubo::tree::{DenseEntry, Nodes, Style as Plain, layout};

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

    fn one_in(&mut self, n: u32) -> bool {
        self.next(n) == 0
    }
}

/// What a box is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Row,
    Column,
    /// A row that wraps.
    Flow,
    /// An explicitly vertical wrapping flow.
    ColumnFlow,
    /// A grid of so many equal columns.
    Grid(u8),
    /// Nothing in it.
    Leaf,
}

/// One box, said once for both trees.
#[derive(Clone, Copy, Debug)]
struct Spec {
    what: What,
    parent: Option<usize>,
    width: Length,
    height: Length,
    padding: u8,
    gap: u8,
    row_gap: Option<u8>,
    align: CrossAlign,
    justify: Justify,
    reverse: bool,
    align_self: SelfAlign,
    margin: [u8; 4],
    auto: [bool; 4],
    min: (u16, u16),
    max: Option<(u16, u16)>,
    shrink: u8,
    basis: u16,
    aspect: Option<(u16, u16)>,
    span: u8,
    row_span: u8,
    dense: bool,
    pin: Pin,
    at: (i16, i16),
}

const SCREEN: (u32, u32) = (400, 300);

fn length(r: &mut Rng, most: u32) -> Length {
    match r.next(8) {
        0 | 1 => Length::Fill(1 + r.next(3) as u16),
        2 | 3 => Length::Content,
        4 => Length::Percent(10 + r.next(90) as u8),
        5 => Length::PercentBasisPoints((1 + r.next(9_999)) as u16),
        _ => Length::Fixed(5 + r.next(most)),
    }
}

fn spec(r: &mut Rng, parent: Option<usize>, what: What) -> Spec {
    let mut s = Spec {
        what,
        parent,
        width: length(r, 120),
        height: length(r, 60),
        padding: if r.one_in(3) { r.next(9) as u8 } else { 0 },
        gap: r.next(7) as u8,
        row_gap: r.one_in(6).then(|| r.next(9) as u8),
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
        reverse: r.one_in(8),
        align_self: SelfAlign::Auto,
        margin: [0; 4],
        auto: [false; 4],
        min: (0, 0),
        max: None,
        shrink: if r.one_in(3) { 1 + r.next(2) as u8 } else { 0 },
        basis: 0,
        aspect: None,
        span: 1,
        row_span: 1,
        dense: false,
        pin: Pin::Flow,
        at: (0, 0),
    };
    if r.one_in(5) {
        s.align_self = [
            SelfAlign::Start,
            SelfAlign::Center,
            SelfAlign::End,
            SelfAlign::Stretch,
        ][r.next(4) as usize];
    }
    if r.one_in(4) {
        s.margin = [0; 4].map(|_| r.next(6) as u8);
    }
    if r.one_in(12) {
        s.auto = [r.one_in(2), r.one_in(2), r.one_in(2), r.one_in(2)];
    }
    if r.one_in(8) {
        s.min = (r.next(80) as u16, r.next(40) as u16);
    }
    if r.one_in(8) {
        s.max = Some((20 + r.next(150) as u16, 20 + r.next(90) as u16));
    }
    if r.one_in(10) {
        s.basis = 5 + r.next(120) as u16;
    }
    if r.one_in(14) {
        s.aspect = Some((1 + r.next(4) as u16, 1 + r.next(4) as u16));
    }
    if r.one_in(5) {
        s.span = 1 + r.next(3) as u8;
    }
    if r.one_in(10) {
        s.row_span = 1 + r.next(2) as u8;
    }
    if let What::Grid(cols) = what {
        s.dense = cfg!(feature = "alloc") && cols >= 2 && r.one_in(2);
    }
    if parent.is_some() && r.one_in(12) {
        s.pin = [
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
        s.at = (r.next(20) as i16 - 5, r.next(20) as i16 - 5);
    }
    s
}

/// A random tree of up to 40 boxes: the first is the screen, a column or row as wide and tall as it.
fn case(r: &mut Rng) -> Vec<Spec> {
    let top = if r.one_in(2) { What::Row } else { What::Column };
    let mut all = vec![spec(r, None, top)];
    all[0].width = Length::Fixed(SCREEN.0);
    all[0].height = Length::Fixed(SCREEN.1);
    all[0].margin = [0; 4];
    all[0].auto = [false; 4];
    all[0].min = (0, 0);
    all[0].max = None;
    all[0].aspect = None;
    let count = 2 + r.next(38) as usize;
    let mut boxes = vec![0usize];
    while all.len() < count {
        let parent = boxes[r.next(boxes.len() as u32) as usize];
        let what = match r.next(12) {
            0 | 1 => What::Row,
            2 | 3 => What::Column,
            4 => What::Flow,
            5 => What::Grid(1 + r.next(4) as u8),
            _ => What::Leaf,
        };
        if what != What::Leaf {
            boxes.push(all.len());
        }
        let one = spec(r, Some(parent), what);
        all.push(one);
    }
    for i in 0..all.len() {
        while let Some(change) = left_out(&all, i) {
            match change {
                Change::Width(u, to) => all[u].width = to,
                Change::Height(u, to) => all[u].height = to,
            }
        }
    }
    all
}

/// What to change in a tree for a box to be let in.
enum Change {
    Width(usize, Length),
    Height(usize, Length),
}

/// Where the two walks are known to differ, so that the rest can be held: the change that lets box `i` in.
fn left_out(all: &[Spec], i: usize) -> Option<Change> {
    let s = &all[i];
    let wraps = |s: &Spec| matches!(s.what, What::Flow | What::Grid(_));
    // KNOWN: a wrapping row as wide as what is in it, or under a box that is.
    if s.what == What::Flow {
        let mut up = Some(i);
        while let Some(u) = up {
            if all[u].width == Length::Content {
                return Some(Change::Width(u, Length::Fill(1)));
            }
            up = all[u].parent;
        }
    }
    // KNOWN: a wrapping row or a grid under another, without a width of its own or a box with one between them.
    if s.what == What::Flow && !matches!(s.width, Length::Fixed(_)) {
        let mut up = s.parent;
        while let Some(u) = up {
            if wraps(&all[u]) {
                return Some(Change::Width(i, Length::Fixed(60)));
            }
            up = all[u]
                .parent
                .filter(|_| !matches!(all[u].width, Length::Fixed(_)));
        }
    }
    let parent = &all[s.parent?];
    // KNOWN: a percent of a box that is as big as what is in it.
    if s.width.is_percent() && parent.width == Length::Content {
        return Some(Change::Width(i, Length::Fixed(30)));
    }
    if s.height.is_percent() && parent.height == Length::Content {
        return Some(Change::Height(i, Length::Fixed(20)));
    }
    None
}

fn let_in(all: &[Spec]) -> bool {
    (0..all.len()).all(|i| left_out(all, i).is_none())
}

fn ui_style(s: &Spec) -> Style {
    let mut st = Style::new()
        .width(s.width)
        .height(s.height)
        .padding(u32::from(s.padding))
        .gap(u32::from(s.gap))
        .align(s.align)
        .justify(s.justify)
        .reverse(s.reverse)
        .align_self(s.align_self)
        .margin_sides(s.margin[0], s.margin[1], s.margin[2], s.margin[3])
        .margin_auto(s.auto[0], s.auto[1], s.auto[2], s.auto[3])
        .min_size(s.min.0, s.min.1)
        .shrink(s.shrink)
        .basis(s.basis)
        .span(s.span)
        .row_span(s.row_span)
        .dense(s.dense);
    if let Some(gap) = s.row_gap {
        st = st.row_gap(u32::from(gap));
    }
    if let Some((w, h)) = s.max {
        st = st.max_size(w, h);
    }
    if let Some((w, h)) = s.aspect {
        st = st.aspect(w, h);
    }
    if s.pin != Pin::Flow {
        st = st.pin(s.pin, s.at.0, s.at.1);
    }
    st
}

fn build_toolkit(all: &[Spec]) -> (Tree<64>, Vec<NodeId>) {
    let mut tree = Tree::<64>::new();
    let mut ids: Vec<NodeId> = Vec::new();
    for s in all {
        let st = ui_style(s);
        let parent = s.parent.map(|p| ids[p]);
        ids.push(
            match s.what {
                What::Row => tree.row(parent, st),
                What::Column => tree.column(parent, st),
                What::Flow => tree.flow(parent, st),
                What::ColumnFlow => tree.column_flow(parent, st),
                What::Grid(cols) => tree.grid(parent, cols, st),
                What::Leaf => tree.spacer(parent, st),
            }
            .unwrap(),
        );
    }
    (tree, ids)
}

fn ours(all: &[Spec]) -> Vec<Rect> {
    let (mut tree, ids) = build_toolkit(all);
    let mut px = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut px[..]).unwrap());
    tree.update(
        &screen,
        &Theme::CYBERDECK,
        Rect::new(0, 0, SCREEN.0, SCREEN.1),
    );
    ids.iter().map(|&id| tree.rect(id).unwrap()).collect()
}

/// The tree `tsubo::tree` lays out: the specs, and what it keeps for each.
struct Flat {
    style: Vec<Plain>,
    parent: Vec<Option<usize>>,
    first: Vec<Option<usize>>,
    next: Vec<Option<usize>>,
    measured: Vec<Size>,
    rect: Vec<tsubo::Rect>,
    cell: Vec<Option<(u32, u32)>>,
    order: Vec<Vec<Option<DenseEntry<usize>>>>,
    rows: [u8; 128],
    row_capacity: usize,
}

impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.style[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        self.parent[id]
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        self.first[id]
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        self.next[id]
    }
    fn content(&self, _: usize) -> Size {
        Size::default()
    }
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.measured[id] = size;
    }
    fn rect(&self, id: usize) -> tsubo::Rect {
        self.rect[id]
    }
    fn set_rect(&mut self, id: usize, rect: tsubo::Rect) {
        self.rect[id] = rect;
    }
    fn cell(&self, id: usize) -> Option<(u32, u32)> {
        self.cell[id]
    }
    fn set_cell(&mut self, id: usize, cell: Option<(u32, u32)>) {
        self.cell[id] = cell;
    }
    fn scratch(&mut self) -> &mut [u8] {
        &mut self.rows[..self.row_capacity]
    }
    fn dense_index(&self, id: usize) -> &[Option<DenseEntry<usize>>] {
        &self.order[id]
    }
    fn dense_index_mut(&mut self, id: usize) -> &mut [Option<DenseEntry<usize>>] {
        &mut self.order[id]
    }
}

fn theirs(all: &[Spec]) -> Vec<Rect> {
    theirs_with_index(all, true)
}

fn theirs_with_index(all: &[Spec], indexed: bool) -> Vec<Rect> {
    theirs_with_storage(all, indexed, 128)
}

fn theirs_with_storage(all: &[Spec], indexed: bool, row_capacity: usize) -> Vec<Rect> {
    let mut flat = build_flat(all, indexed, row_capacity);
    layout(&mut flat, 0, tsubo::Rect::new(0, 0, SCREEN.0, SCREEN.1));
    flat.rect
        .iter()
        .map(|r| Rect::new(r.x, r.y, r.w, r.h))
        .collect()
}

fn build_flat(all: &[Spec], indexed: bool, row_capacity: usize) -> Flat {
    assert!(row_capacity <= 128);
    let n = all.len();
    let mut flat = Flat {
        style: Vec::new(),
        parent: all.iter().map(|s| s.parent).collect(),
        first: vec![None; n],
        next: vec![None; n],
        measured: vec![Size::default(); n],
        rect: vec![tsubo::Rect::default(); n],
        cell: vec![None; n],
        order: all
            .iter()
            .map(|s| {
                if s.dense && indexed {
                    vec![None; n]
                } else {
                    Vec::new()
                }
            })
            .collect(),
        rows: [0; 128],
        row_capacity,
    };
    let mut last = vec![None::<usize>; n];
    for (i, s) in all.iter().enumerate() {
        if let Some(p) = s.parent {
            match last[p] {
                Some(l) => flat.next[l] = Some(i),
                None => flat.first[p] = Some(i),
            }
            last[p] = Some(i);
        }
        let pad = u32::from(s.padding);
        flat.style.push(Plain {
            axis: if s.what == What::Row {
                Axis::Row
            } else {
                Axis::Column
            },
            width: s.width,
            height: s.height,
            padding: [pad; 4],
            gap: u32::from(s.gap),
            align: s.align,
            justify: s.justify,
            reverse: s.reverse,
            align_self: s.align_self,
            margin: s.margin.map(u32::from),
            auto_margin: s.auto,
            min: Size::new(u32::from(s.min.0), u32::from(s.min.1)),
            max: s.max.map_or(Size::new(u32::MAX, u32::MAX), |(w, h)| {
                Size::new(u32::from(w), u32::from(h))
            }),
            // The toolkit's wrapping row in a row always gives way, as a flex item does in CSS unless told not to.
            shrink: u32::from(
                if s.what == What::Flow && s.parent.is_some_and(|p| all[p].what == What::Row) {
                    s.shrink.max(1)
                } else {
                    s.shrink
                },
            ),
            basis: u32::from(s.basis),
            ratio: s
                .aspect
                .map_or(0, |(w, h)| Style::new().aspect(w, h).ratio_of()),
            wrap: matches!(s.what, What::Flow | What::ColumnFlow),
            column_wrap: s.what == What::ColumnFlow,
            cols: if let What::Grid(cols) = s.what {
                cols
            } else {
                0
            },
            row_gap: s.row_gap.map(u32::from),
            span: s.span,
            row_span: s.row_span,
            dense: s.dense,
            pin: s.pin,
            at: (i32::from(s.at.0), i32::from(s.at.1)),
            ..Plain::DEFAULT
        });
    }
    flat
}

/// Only horizontal positions of children on distributed wrapping lines may differ by one pixel.
fn same_walk_box(a: Rect, b: Rect, distributed_wrap: bool) -> bool {
    a.w == b.w
        && a.h == b.h
        && a.y == b.y
        && if distributed_wrap {
            a.x.abs_diff(b.x) <= 1
        } else {
            a.x == b.x
        }
}

fn distributed_wrapped_child(all: &[Spec], i: usize) -> bool {
    all[i].pin == Pin::Flow
        && all[i].parent.is_some_and(|p| {
            all[p].what == What::Flow
                && matches!(
                    all[p].justify,
                    Justify::SpaceBetween | Justify::SpaceAround | Justify::SpaceEvenly
                )
        })
}

fn differs(all: &[Spec]) -> Option<usize> {
    let (a, b) = (ours(all), theirs(all));
    (0..all.len()).find(|&i| !same_walk_box(a[i], b[i], distributed_wrapped_child(all, i)))
}

#[test]
fn regression_walk_tolerance_never_accepts_two_pixels_or_a_size_difference() {
    let a = Rect::new(10, 20, 14, 10);
    assert!(same_walk_box(a, Rect::new(11, 20, 14, 10), true));
    assert!(!same_walk_box(a, Rect::new(12, 20, 14, 10), true));
    assert!(!same_walk_box(a, Rect::new(10, 21, 14, 10), true));
    assert!(!same_walk_box(a, Rect::new(10, 20, 15, 10), true));
    assert!(!same_walk_box(a, Rect::new(10, 20, 14, 11), true));
    assert!(!same_walk_box(a, Rect::new(11, 20, 14, 10), false));
}

#[test]
fn regression_walk_tolerance_is_restricted_to_in_flow_distributed_wrapping_rows() {
    let mut all = [plain(What::Flow, None), plain(What::Leaf, Some(0))];
    for how in [
        Justify::SpaceBetween,
        Justify::SpaceAround,
        Justify::SpaceEvenly,
    ] {
        all[0].justify = how;
        assert!(distributed_wrapped_child(&all, 1));
    }
    for how in [Justify::Start, Justify::Center, Justify::End] {
        all[0].justify = how;
        assert!(!distributed_wrapped_child(&all, 1));
    }
    all[0].justify = Justify::SpaceAround;
    for what in [What::Row, What::Column, What::Grid(2)] {
        all[0].what = what;
        assert!(!distributed_wrapped_child(&all, 1));
    }
    all[0].what = What::Flow;
    all[1].pin = Pin::TopLeft;
    assert!(!distributed_wrapped_child(&all, 1));
    assert!(!distributed_wrapped_child(&all, 0));
}

/// A box with nothing said.
fn plain(what: What, parent: Option<usize>) -> Spec {
    Spec {
        what,
        parent,
        width: Length::Content,
        height: Length::Content,
        padding: 0,
        gap: 0,
        row_gap: None,
        align: CrossAlign::Start,
        justify: Justify::Start,
        reverse: false,
        align_self: SelfAlign::Auto,
        margin: [0; 4],
        auto: [false; 4],
        min: (0, 0),
        max: None,
        shrink: 0,
        basis: 0,
        aspect: None,
        span: 1,
        row_span: 1,
        dense: false,
        pin: Pin::Flow,
        at: (0, 0),
    }
}

/// The fields of a box that say something, each with a way to take it back.
fn said(s: &Spec) -> Vec<(&'static str, Spec)> {
    let d = plain(s.what, s.parent);
    let mut out = Vec::new();
    macro_rules! field {
        ($($f:ident),*) => {$(
            if format!("{:?}", s.$f) != format!("{:?}", d.$f) {
                let mut t = *s;
                t.$f = d.$f;
                out.push((stringify!($f), t));
            }
        )*};
    }
    field!(
        width, height, padding, gap, row_gap, align, justify, reverse, align_self, margin, auto,
        min, max, shrink, basis, aspect, span, row_span, dense, pin, at
    );
    if s.what != What::Leaf && s.what != What::Column && s.parent.is_some() {
        let mut t = *s;
        t.what = What::Column;
        out.push(("what", t));
    }
    out
}

/// The smallest tree found that still differs: boxes with nothing under them taken out and fields taken back, one at a time.
fn smallest(mut all: Vec<Spec>) -> Vec<Spec> {
    loop {
        let mut smaller = false;
        let mut i = all.len();
        while i > 1 {
            i -= 1;
            if all.iter().any(|s| s.parent == Some(i)) {
                continue;
            }
            let mut t = all.clone();
            t.remove(i);
            for s in &mut t {
                s.parent = s.parent.map(|p| if p > i { p - 1 } else { p });
            }
            if let_in(&t) && differs(&t).is_some() {
                all = t;
                smaller = true;
            }
        }
        for i in 0..all.len() {
            for (name, back) in said(&all[i]) {
                // The screen stays as wide and tall as it is.
                if i == 0 && matches!(name, "width" | "height") {
                    continue;
                }
                let mut t = all.clone();
                t[i] = back;
                if let_in(&t) && differs(&t).is_some() {
                    all = t;
                    smaller = true;
                }
            }
        }
        if !smaller {
            return all;
        }
    }
}

fn show(all: &[Spec]) -> String {
    let (a, b) = (ours(all), theirs(all));
    let mut out = String::new();
    for (k, s) in all.iter().enumerate() {
        let d = plain(s.what, s.parent);
        let mut line = format!("  {k}: {:?} in {:?}", s.what, s.parent);
        macro_rules! field {
            ($($f:ident),*) => {$(
                if format!("{:?}", s.$f) != format!("{:?}", d.$f) {
                    line += &format!(" {}={:?}", stringify!($f), s.$f);
                }
            )*};
        }
        field!(
            width, height, padding, gap, row_gap, align, justify, reverse, align_self, margin,
            auto, min, max, shrink, basis, aspect, span, row_span, dense, pin, at
        );
        let mark = if a[k] == b[k] { "" } else { "   <-- differs" };
        out += &format!(
            "{line}\n       toolkit {:?} tree {:?}{mark}\n",
            (a[k].x, a[k].y, a[k].w, a[k].h),
            (b[k].x, b[k].y, b[k].w, b[k].h)
        );
    }
    out
}

/// What kind of tree it is, to count the kinds: the boxes and what each says, without the numbers.
fn kind(all: &[Spec]) -> String {
    all.iter()
        .map(|s| {
            let names: Vec<_> = said(s)
                .into_iter()
                .map(|(n, _)| n)
                .filter(|n| *n != "what")
                .collect();
            let what = match s.what {
                What::Grid(_) => "Grid".to_string(),
                w => format!("{w:?}"),
            };
            format!("{what}[{}]", names.join(","))
        })
        .collect::<Vec<_>>()
        .join(" > ")
}

#[test]
fn the_toolkit_walk_and_the_tree_walk_put_every_box_at_the_same_place() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let mut wrong = 0u32;
    let mut kinds = std::collections::BTreeMap::<String, (u32, String)>::new();
    for _ in 0..cases {
        let all = case(&mut r);
        if differs(&all).is_some() {
            wrong += 1;
            let small = smallest(all);
            let e = kinds
                .entry(kind(&small))
                .or_insert_with(|| (0, show(&small)));
            e.0 += 1;
        }
    }
    let mut by: Vec<_> = kinds.into_iter().collect();
    by.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
    for (k, (n, shown)) in by.iter().take(25) {
        eprintln!("{n} x {k}\n{shown}");
    }
    assert_eq!(
        wrong,
        0,
        "{wrong} of {cases} trees differ, {} kinds",
        by.len()
    );
}

/// Wrapped lines exercise grow, shrink and justify in both walks, not just ordinary rows.
#[test]
fn regression_wrapped_flex_lines_agree() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let flow = Spec {
        width: Length::Fixed(100),
        ..plain(What::Flow, Some(0))
    };
    for (widths, grow, shrink, justify, expected) in [
        (
            [40, 40, 40],
            true,
            0,
            Justify::Start,
            [(0, 0, 50), (50, 0, 50), (0, 10, 100)],
        ),
        (
            [140, 40, 40],
            false,
            1,
            Justify::Start,
            [(0, 0, 100), (0, 10, 40), (40, 10, 40)],
        ),
        (
            [40, 40, 40],
            false,
            0,
            Justify::Center,
            [(10, 0, 40), (50, 0, 40), (30, 10, 40)],
        ),
    ] {
        let mut all = vec![top, Spec { justify, ..flow }];
        for width in widths {
            all.push(Spec {
                width: if grow {
                    Length::Fill(1)
                } else {
                    Length::Fixed(width)
                },
                height: Length::Fixed(10),
                basis: if grow { width as u16 } else { 0 },
                shrink,
                ..plain(What::Leaf, Some(1))
            });
        }
        for got in [ours(&all), theirs(&all)] {
            for (r, (x, y, w)) in got[2..].iter().zip(expected) {
                assert_eq!((r.x, r.y, r.w, r.h), (x, y, w, 10), "{}", show(&all));
            }
        }
    }
}

/// Reverse changes the inline start of each wrapping line, including physical margins.
/// The 100px line holds two 50px outer boxes; the third starts a second line.
#[test]
fn regression_wrapped_reverse_preserves_physical_margins_in_both_walks() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let flow = Spec {
        width: Length::Fixed(100),
        reverse: true,
        ..plain(What::Flow, Some(0))
    };
    let child = Spec {
        width: Length::Fixed(40),
        height: Length::Fixed(10),
        margin: [3, 0, 7, 0],
        ..plain(What::Leaf, Some(1))
    };
    let all = [top, flow, child, child, child];
    for got in [ours(&all), theirs(&all)] {
        assert_eq!(
            got[2..],
            [
                Rect::new(53, 0, 40, 10),
                Rect::new(3, 0, 40, 10),
                Rect::new(53, 10, 40, 10)
            ]
        );
    }
}

/// The physical left auto margin of the first child consumes space toward the second.
#[test]
fn regression_wrapped_reverse_auto_margin_in_both_walks() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let flow = Spec {
        width: Length::Fixed(100),
        reverse: true,
        ..plain(What::Flow, Some(0))
    };
    let first = Spec {
        width: Length::Fixed(20),
        height: Length::Fixed(10),
        auto: [true, false, false, false],
        ..plain(What::Leaf, Some(1))
    };
    let second = Spec {
        width: Length::Fixed(20),
        height: Length::Fixed(10),
        ..plain(What::Leaf, Some(1))
    };
    let all = [top, flow, first, second];
    for got in [ours(&all), theirs(&all)] {
        assert_eq!(
            got[2..],
            [Rect::new(80, 0, 20, 10), Rect::new(0, 0, 20, 10)]
        );
    }
}

/// The flow direction flag must not reverse independent grid columns.
#[test]
fn regression_wrapped_reverse_does_not_reverse_grid_in_either_walk() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let grid = Spec {
        width: Length::Fixed(100),
        reverse: true,
        ..plain(What::Grid(2), Some(0))
    };
    let child = Spec {
        width: Length::Fixed(20),
        height: Length::Fixed(10),
        ..plain(What::Leaf, Some(1))
    };
    let all = [top, grid, child, child];
    for got in [ours(&all), theirs(&all)] {
        assert_eq!(
            got[2..],
            [Rect::new(0, 0, 20, 10), Rect::new(50, 0, 20, 10)]
        );
    }
}

/// A percent in a flow retains the documented content-sized behavior.
#[test]
#[expect(
    non_snake_case,
    reason = "KNOWN_ marks an intentional Taffy divergence"
)]
fn KNOWN_wrapped_percent_keeps_its_content_size() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let flow = Spec {
        width: Length::Fixed(100),
        ..plain(What::Flow, Some(0))
    };
    let child = Spec {
        width: Length::Percent(50),
        height: Length::Fixed(10),
        ..plain(What::Leaf, Some(1))
    };
    let all = [top, flow, child, child];
    for got in [ours(&all), theirs(&all)] {
        assert_eq!((got[2].w, got[3].w), (0, 0), "{}", show(&all));
    }
}

/// Ensure random cases contain several lines, including flexible children and all justifications.
#[test]
fn wrapped_flex_lines_of_both_walks_agree() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    for case in 0..cases {
        let mut top = plain(What::Column, None);
        (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
        let mut flow = spec(&mut r, Some(0), What::Flow);
        flow.width = Length::Fixed(80 + r.next(80));
        flow.height = Length::Content;
        flow.pin = Pin::Flow;
        flow.padding = 0;
        flow.min = (0, 0);
        flow.max = None;
        flow.aspect = None;
        flow.reverse = false;
        let mut all = vec![top, flow];
        for _ in 0..3 + r.next(8) {
            let mut child = spec(&mut r, Some(1), What::Leaf);
            child.width = if r.one_in(3) {
                Length::Fill(1 + r.next(3) as u16)
            } else {
                Length::Fixed(20 + r.next(160))
            };
            child.height = Length::Fixed(10);
            child.basis = if matches!(child.width, Length::Fill(_)) {
                (20 + r.next(100)) as u16
            } else {
                0
            };
            child.pin = Pin::Flow;
            child.aspect = None;
            all.push(child);
        }
        assert!(
            differs(&all).is_none(),
            "seed={seed} case={case}\n{}",
            show(&all)
        );
    }
}

/// Generate a populated wide grid, placing a row span at a known zero-based column near the tracking boundary.
fn wide_grid_case(r: &mut Rng) -> (Vec<Spec>, u8, usize) {
    let cols = 17 + r.next(24) as u8;
    let target = 14 + r.next(u32::from(cols.min(21) - 14)) as usize;
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let mut grid = plain(What::Grid(cols), Some(0));
    grid.width = Length::Fixed(u32::from(cols) * 10);
    grid.align = CrossAlign::Stretch;
    grid.row_gap = Some(r.next(4) as u8);
    let mut all = vec![top, grid];
    let count = (usize::from(cols) + 22).min(60);
    for i in 0..count {
        let mut child = plain(What::Leaf, Some(1));
        child.height = Length::Fixed(10);
        if i == target {
            child.height = Length::Content;
            child.row_span = 2 + r.next(2) as u8;
            child.span = if target + 1 < usize::from(cols) && r.one_in(2) {
                2
            } else {
                1
            };
        } else if i > target && r.one_in(12) {
            child.row_span = 2;
        }
        all.push(child);
    }
    (all, cols, target)
}

#[test]
fn wide_grids_of_both_walks_agree() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    let mut columns = [false; 24];
    let mut targets = [false; 7];
    for case in 0..cases {
        let (all, cols, target) = wide_grid_case(&mut r);
        columns[usize::from(cols - 17)] = true;
        targets[target - 14] = true;
        assert!(
            differs(&all).is_none(),
            "seed={seed} case={case} cols={cols} target={target}\n{}",
            show(&all)
        );
    }
    if cases >= 1_000 {
        assert!(
            columns.into_iter().all(|seen| seen),
            "every column count 17..=40"
        );
        assert!(
            targets.into_iter().all(|seen| seen),
            "every target column 14..=20"
        );
    }
}

/// The screen and the boxes given under it, each under the one before it; both walks must put the last one at `at`.
fn chain(top: What, under: &[Spec], at: (i32, i32, u32, u32)) {
    let mut all = vec![plain(top, None)];
    (all[0].width, all[0].height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    for (i, s) in under.iter().enumerate() {
        all.push(Spec {
            parent: Some(i),
            ..*s
        });
    }
    let want = Rect::new(at.0, at.1, at.2, at.3);
    assert_eq!(ours(&all).last(), Some(&want), "the toolkit");
    assert_eq!(theirs(&all).last(), Some(&want), "the tree");
}

/// Found by the test above: the toolkit took the inside of a box with no height to have no width either, so what was in
/// it came out 0 wide.
#[test]
fn regression_a_box_with_no_height_still_gives_its_children_its_width() {
    let fill = Spec {
        width: Length::Fill(1),
        ..plain(What::Column, None)
    };
    chain(What::Column, &[fill, fill], (0, 0, 400, 0));
    // And one that is all padding puts what is in it inside the padding.
    let padded = Spec {
        padding: 8,
        ..plain(What::Column, None)
    };
    chain(What::Row, &[padded, plain(What::Leaf, None)], (8, 8, 0, 0));
}

/// Found by the test above: the toolkit counted a percent that comes out under the padding as that narrow, and placed it
/// as wide as its padding, so it stood past the end of its row.
#[test]
fn regression_a_percent_under_its_padding_is_counted_as_wide_as_it_is_placed() {
    let row = Spec {
        width: Length::Fixed(48),
        justify: Justify::End,
        ..plain(What::Row, None)
    };
    let small = Spec {
        width: Length::Percent(15),
        padding: 6,
        ..plain(What::Column, None)
    };
    chain(What::Row, &[row, small], (36, 0, 12, 12));
}

/// Found by the test above: a length under the padding is the padding, and the toolkit made the other side from the
/// length as written.
#[test]
fn regression_a_ratio_makes_the_other_side_from_the_padding_when_the_length_is_under_it() {
    let tall = Spec {
        width: Length::Fixed(10),
        padding: 8,
        aspect: Some((1, 4)),
        ..plain(What::Leaf, None)
    };
    chain(
        What::Row,
        &[plain(What::Column, None), tall],
        (0, 0, 16, 64),
    );
}

/// Found by the test above: the toolkit kept 0 for "not placed yet", so a wrapping row placed with no width inside was
/// taken for one not placed, and kept the height of its first guess: one line, with its children on two.
#[test]
fn regression_a_wrapping_row_with_no_width_inside_is_as_tall_as_the_lines_it_places() {
    let mut top = plain(What::Row, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let flow = Spec {
        width: Length::Fill(1),
        padding: 8,
        max: Some((16, 200)),
        ..plain(What::Flow, Some(0))
    };
    let leaf = Spec {
        width: Length::Fixed(20),
        height: Length::Fixed(10),
        ..plain(What::Leaf, Some(1))
    };
    let all = [top, flow, leaf, leaf];
    let want = Rect::new(0, 0, 16, 36);
    assert_eq!(ours(&all)[1], want, "the toolkit");
    assert_eq!(theirs(&all)[1], want, "the tree");
}

/// A wrapping row as wide as its children, in a row that is too narrow for it, is wrapped by the toolkit at the room it
/// has, whatever `shrink` its style has: the toolkit makes every wrapping row a flex item that may shrink (`shrink` 1, the
/// default in CSS), and the tree given the same gives the same, down to the widest child.
#[test]
fn a_wrapping_row_is_wrapped_at_the_room_it_has_by_both_walks() {
    let mut row = plain(What::Row, Some(0));
    row.width = Length::Fixed(111);
    let leaf = |w| Spec {
        width: Length::Fixed(w),
        height: Length::Fixed(10),
        ..plain(What::Leaf, Some(2))
    };
    let mut top = plain(What::Row, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    for shrink in [0, 1] {
        let flow = Spec {
            shrink,
            ..plain(What::Flow, Some(1))
        };
        let all = [top, row, flow, leaf(53), leaf(110)];
        let want = Rect::new(0, 0, 110, 20);
        assert_eq!(ours(&all)[2], want, "the toolkit, shrink {shrink}");
        assert_eq!(theirs(&all)[2], want, "the tree, shrink {shrink}");
    }
}

/// Found by the test above: a wrapping row with a `max` width under the room it has did not wrap at the `max`, as the
/// tree does, but at the room.
#[test]
fn regression_a_wrapping_row_wraps_at_its_max_width_when_that_is_under_the_room() {
    let mut top = plain(What::Row, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let flow = Spec {
        max: Some((94, 58)),
        ..plain(What::Flow, Some(0))
    };
    let leaf = |w| Spec {
        width: Length::Fixed(w),
        height: Length::Fixed(10),
        ..plain(What::Leaf, Some(1))
    };
    let all = [top, flow, leaf(49), leaf(54)];
    let want = Rect::new(0, 0, 54, 20);
    assert_eq!(ours(&all)[1], want, "the toolkit");
    assert_eq!(theirs(&all)[1], want, "the tree");
}

#[test]
fn regression_fractional_percent_in_both_walks() {
    for what in [What::Row, What::Column, What::Grid(2)] {
        let mut top = plain(What::Column, None);
        (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
        let mut parent = plain(what, Some(0));
        (parent.width, parent.height) = (Length::Fixed(200), Length::Fixed(80));
        let mut child = plain(What::Leaf, Some(1));
        (child.width, child.height) = (
            Length::PercentBasisPoints(1250),
            Length::PercentBasisPoints(2500),
        );
        let all = [top, parent, child];
        let ours = ours(&all);
        let theirs = theirs(&all);
        assert_eq!(ours, theirs, "{}", show(&all));
        assert_eq!(
            ours[2].w,
            if matches!(what, What::Grid(_)) {
                13
            } else {
                25
            }
        );
        // A single row in this definite-height grid has 80px available, so
        // 25% resolves to 20px just as it does for the other parent types.
        assert_eq!(ours[2].h, 20, "{}", show(&all));
    }
}

#[test]
fn regression_fractional_half_percent_in_wrapped_flow_keeps_legacy_size() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let mut flow = plain(What::Flow, Some(0));
    flow.width = Length::Fixed(100);
    let mut child = plain(What::Leaf, Some(1));
    child.width = Length::PercentBasisPoints(5000);
    child.height = Length::Fixed(10);
    let all = [top, flow, child, child];
    for got in [ours(&all), theirs(&all)] {
        assert_eq!((got[2].w, got[3].w), (0, 0), "{}", show(&all));
    }
}

#[test]
fn regression_column_flow_both_walks_agree() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let mut flow = plain(What::ColumnFlow, Some(0));
    (flow.width, flow.height) = (Length::Fixed(100), Length::Fixed(100));
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Fixed(20), Length::Fixed(40));
    let all = [top, flow, child, child, child];
    let actual = ours(&all);
    assert_eq!(actual, theirs(&all));
    assert_eq!((actual[2].x, actual[2].y), (0, 0));
    assert_eq!((actual[3].x, actual[3].y), (0, 40));
    assert_eq!((actual[4].x, actual[4].y), (20, 0));
}

#[test]
fn regression_fractional_column_fit_and_real_overflow_both_walks() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let mut flow = plain(What::ColumnFlow, Some(0));
    (flow.width, flow.height) = (Length::Fixed(100), Length::Fixed(101));
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(50));
    let all = [top, flow, child, child, child];
    let rects = ours(&all);
    assert_eq!(rects, theirs(&all));
    assert_eq!(rects[2], Rect::new(0, 0, 20, 51));
    assert_eq!(rects[3], Rect::new(0, 51, 20, 50));
    assert_eq!(rects[4], Rect::new(20, 0, 20, 51));
}

#[test]
fn regression_fractional_column_followed_by_fill_both_walks() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(SCREEN.0), Length::Fixed(SCREEN.1));
    let mut flow = plain(What::ColumnFlow, Some(0));
    (flow.width, flow.height) = (Length::Fixed(100), Length::Fixed(101));
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(50));
    let mut fill = child;
    fill.height = Length::Fill(1);
    for (basis, expected) in [
        (0, Rect::new(0, 101, 20, 0)),
        (20, Rect::new(20, 0, 20, 101)),
    ] {
        fill.basis = basis;
        let all = [top, flow, child, child, fill];
        let rects = ours(&all);
        assert_eq!(rects, theirs(&all), "basis={basis}");
        assert_eq!(rects[2], Rect::new(0, 0, 20, 51), "basis={basis}");
        assert_eq!(rects[3], Rect::new(0, 51, 20, 50), "basis={basis}");
        assert_eq!(rects[4], expected, "basis={basis}");
    }
}

#[test]
fn regression_fractional_column_zero_fill_at_saturated_extent() {
    let mut px = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut px[..]).unwrap());
    for height in [101, u32::MAX - 1, u32::MAX] {
        let mut flow = plain(What::ColumnFlow, None);
        (flow.width, flow.height) = (Length::Fixed(100), Length::Fixed(height));
        let mut half = plain(What::Leaf, Some(0));
        (half.width, half.height) = (Length::Fixed(20), Length::Percent(50));
        let mut fill = plain(What::Column, Some(0));
        (fill.width, fill.height) = (Length::Fixed(20), Length::Fill(1));
        let mut inner = plain(What::Leaf, Some(3));
        (inner.width, inner.height) = (Length::Fixed(20), Length::Fixed(20));
        let all = [flow, half, half, fill, inner];
        let bounds = Rect::new(0, 0, 100, height);
        let (mut ui, ids) = build_toolkit(&all);
        ui.update(&screen, &Theme::CYBERDECK, bounds);
        let mut flat = build_flat(&all, true, 128);
        layout(&mut flat, 0, bounds);
        assert_eq!(ui.rect(ids[3]).unwrap().h, 0, "toolkit height={height}");
        assert_eq!(flat.rect[3].h, 0, "tsubo height={height}");
    }
}

#[test]
fn regression_column_flow_style_edits_match_fresh_walks() {
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(
            None,
            Style::new()
                .width(Length::Fixed(400))
                .height(Length::Fixed(300)),
        )
        .unwrap();
    let flow = tree
        .column_flow(
            Some(root),
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(100)),
        )
        .unwrap();
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(
            tree.spacer(
                Some(flow),
                Style::new()
                    .width(Length::Fixed(20))
                    .height(Length::Fixed(40)),
            )
            .unwrap(),
        );
    }
    let mut px = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut px[..]).unwrap());
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut parent = plain(What::ColumnFlow, Some(0));
    parent.width = Length::Fixed(100);
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Fixed(20), Length::Fixed(40));
    for height in [
        Length::Fixed(100),
        Length::Content,
        Length::Fixed(120),
        Length::Fixed(80),
    ] {
        tree.set_style(flow, Style::new().width(Length::Fixed(100)).height(height));
        tree.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, 400, 300));
        parent.height = height;
        let all = [top, parent, child, child, child];
        let actual: Vec<_> = [root, flow]
            .into_iter()
            .chain(ids.iter().copied())
            .map(|id| tree.rect(id).unwrap())
            .collect();
        assert_eq!(
            actual,
            ours(&all),
            "incremental differs from fresh for {height:?}"
        );
        assert_eq!(actual, theirs(&all), "walks disagree for {height:?}");
    }
}

#[test]
fn column_flows_of_both_walks_agree() {
    let (seed, cases) = plan();
    let mut r = Rng(seed);
    for case in 0..cases {
        let mut top = plain(What::Column, None);
        (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
        let mut flow = plain(What::ColumnFlow, Some(0));
        (flow.width, flow.height) = (Length::Fixed(200), Length::Fixed(40 + r.next(120)));
        flow.gap = r.next(6) as u8;
        flow.row_gap = Some(r.next(6) as u8);
        flow.justify = [Justify::Start, Justify::Center, Justify::End][r.next(3) as usize];
        flow.align = [
            CrossAlign::Start,
            CrossAlign::Center,
            CrossAlign::End,
            CrossAlign::Stretch,
        ][r.next(4) as usize];
        let mut all = vec![top, flow];
        for _ in 0..1 + r.next(8) {
            let mut child = plain(What::Leaf, Some(1));
            child.width = if r.one_in(3) {
                Length::PercentBasisPoints((1 + r.next(9999)) as u16)
            } else {
                Length::Fixed(5 + r.next(60))
            };
            if r.one_in(3) {
                child.height = Length::Fill(1 + r.next(3) as u16);
                child.basis = (5 + r.next(80)) as u16;
            } else if r.one_in(3) {
                child.height = Length::PercentBasisPoints((1 + r.next(9999)) as u16);
            } else {
                child.height = Length::Fixed(5 + r.next(80));
            }
            child.margin = [0; 4].map(|_| r.next(5) as u8);
            if r.one_in(5) {
                child.auto = [false, r.one_in(2), false, r.one_in(2)];
            }
            if r.one_in(4) {
                child.shrink = 1;
            }
            all.push(child);
        }
        assert_eq!(
            ours(&all),
            theirs(&all),
            "seed={seed} case={case}\n{}",
            show(&all)
        );
    }
}

/// Percentages greater than 100% can overflow their u32 geometry, but must never wrap around.
#[test]
fn regression_integer_percentage_overflow_in_both_walks() {
    let mut root = plain(What::Row, None);
    (root.width, root.height) = (Length::Fill(1), Length::Fixed(10));
    let mut child = plain(What::Leaf, Some(0));
    child.height = Length::Fixed(10);
    let mut px = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut px[..]).unwrap());
    for (room, expected) in [
        (2_147_483_647, 4_294_967_294),
        (2_147_483_648, u32::MAX),
        (3_000_000_000, u32::MAX),
    ] {
        for width in [Length::Percent(200), Length::PercentBasisPoints(20_000)] {
            child.width = width;
            let all = [root, child];
            let (mut tree, ids) = build_toolkit(&all);
            tree.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, room, 10));
            let mut flat = build_flat(&all, true, 128);
            layout(&mut flat, 0, tsubo::Rect::new(0, 0, room, 10));
            assert_eq!(
                tree.rect(ids[1]).unwrap().w,
                expected,
                "toolkit: {room}, {width:?}"
            );
            assert_eq!(flat.rect[1].w, expected, "standalone: {room}, {width:?}");
        }
    }
}

/// Exact rectangles captured from HeadlessChrome 158 by run 52350366102.
/// The outer element is a separate ancestor: the percentage case must not
/// be reduced to the already-covered fixed-height flow case.
fn ancestor_column_case(
    outer_height: Length,
    flow_height: Length,
    max_height: Option<u16>,
    height: u32,
) {
    let mut root = plain(What::Column, None);
    (root.width, root.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut outer = plain(What::Column, Some(0));
    (outer.width, outer.height) = (Length::Fixed(100), outer_height);
    let mut flow = plain(What::ColumnFlow, Some(1));
    (flow.width, flow.height) = (Length::Fixed(100), flow_height);
    flow.max = max_height.map(|h| (u16::MAX, h));
    let mut child = plain(What::Leaf, Some(2));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(50));
    let all = [root, outer, flow, child, child];
    let expected = [
        Rect::new(0, 0, 100, height),
        Rect::new(0, 0, 20, height / 2),
        Rect::new(0, (height / 2) as i32, 20, height / 2),
    ];
    let relative = |boxes: Vec<Rect>| {
        let parent = boxes[2];
        let rel =
            |actual: Rect| Rect::new(actual.x - parent.x, actual.y - parent.y, actual.w, actual.h);
        [
            Rect::new(0, 0, parent.w, parent.h),
            rel(boxes[3]),
            rel(boxes[4]),
        ]
    };
    assert_eq!(
        [relative(ours(&all)), relative(theirs(&all))],
        [expected, expected],
        "toolkit and generic versus Chrome: {}",
        show(&all)
    );
}

/// Chrome 154: two 51% children genuinely exceed a 101px parent. This
/// prevents a fix from silently granting an unconditional pixel of overflow.
#[test]
fn browser_fractional_column_overflow_control() {
    let mut outer = plain(What::Column, None);
    (outer.width, outer.height) = (Length::Fixed(100), Length::Fixed(202));
    let mut flow = plain(What::ColumnFlow, Some(0));
    (flow.width, flow.height) = (Length::Fixed(100), Length::Fixed(101));
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(51));
    let all = [outer, flow, child, child];
    let expected = [Rect::new(0, 0, 20, 52), Rect::new(20, 0, 20, 52)];
    for (walk, rects) in [("toolkit", ours(&all)), ("generic", theirs(&all))] {
        assert_eq!(&rects[2..], &expected, "{walk}");
    }
}

#[test]
fn browser_column_fixed_height() {
    ancestor_column_case(Length::Fixed(200), Length::Fixed(100), None, 100);
}

#[test]
fn browser_column_ancestor_derived_percent_height() {
    ancestor_column_case(Length::Fixed(200), Length::Percent(50), None, 100);
}

#[test]
fn ancestor_fractional_column_combines_definiteness_and_edge_rounding() {
    let mut outer = plain(What::Column, None);
    (outer.width, outer.height) = (Length::Fixed(100), Length::Fixed(202));
    let mut flow = plain(What::ColumnFlow, Some(0));
    (flow.width, flow.height) = (Length::Fixed(100), Length::Percent(50));
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(50));
    let all = [outer, flow, child, child];
    let expected = [
        Rect::new(0, 0, 100, 202),
        Rect::new(0, 0, 100, 101),
        Rect::new(0, 0, 20, 51),
        Rect::new(0, 51, 20, 50),
    ];
    let (mut tree, ids) = build_toolkit(&all);
    let mut px = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut px[..]).unwrap());
    tree.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, 100, 202));
    let toolkit: Vec<_> = ids.iter().map(|&id| tree.rect(id).unwrap()).collect();
    let mut flat = build_flat(&all, true, 128);
    layout(&mut flat, 0, tsubo::Rect::new(0, 0, 100, 202));
    let generic: Vec<_> = flat
        .rect
        .iter()
        .map(|r| Rect::new(r.x, r.y, r.w, r.h))
        .collect();
    assert_eq!(toolkit, expected);
    assert_eq!(generic, expected);
}

#[test]
fn browser_column_intrinsic_height_is_indefinite() {
    ancestor_column_case(Length::Content, Length::Content, None, 0);
}

#[test]
fn browser_column_finite_max_is_not_definite() {
    ancestor_column_case(Length::Content, Length::Content, Some(100), 0);
}

#[test]
fn regression_column_percent_chain_uses_placed_inner_height() {
    let mut root = plain(What::Column, None);
    (root.width, root.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut outer = plain(What::Column, Some(0));
    (outer.width, outer.height, outer.padding) = (Length::Fixed(100), Length::Fixed(200), 10);
    let mut middle = plain(What::Column, Some(1));
    (middle.width, middle.height) = (Length::Fixed(80), Length::Percent(50));
    let mut flow = plain(What::ColumnFlow, Some(2));
    (flow.width, flow.height) = (Length::Fixed(80), Length::Percent(50));
    let mut child = plain(What::Leaf, Some(3));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(40));
    let all = [root, outer, middle, flow, child, child];
    for boxes in [ours(&all), theirs(&all)] {
        assert_eq!(boxes[2].h, 90);
        assert_eq!(boxes[3].h, 45);
        assert_eq!((boxes[4].h, boxes[5].h), (18, 18));
        assert_eq!(boxes[5].y - boxes[4].y, 18);
    }
}

#[test]
fn regression_column_percent_ancestor_resize_matches_fresh() {
    let mut root = plain(What::Column, None);
    (root.width, root.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut outer = plain(What::Column, Some(0));
    (outer.width, outer.height) = (Length::Fixed(100), Length::Fixed(200));
    let mut flow = plain(What::ColumnFlow, Some(1));
    (flow.width, flow.height) = (Length::Fixed(100), Length::Percent(50));
    let mut child = plain(What::Leaf, Some(2));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(50));
    let specs = [root, outer, flow, child, child];
    let (mut tree, ids) = build_toolkit(&specs);
    let mut generic = BenchFlat {
        flat: build_flat(&specs, true, 128),
        dirty: vec![tsubo::tree::Dirty::ALL; specs.len()],
    };
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels[..]).unwrap());
    for (height, expected) in [(200, 50), (100, 25), (200, 50)] {
        tree.set_style(
            ids[1],
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(height)),
        );
        tree.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, 400, 300));
        outer.height = Length::Fixed(height);
        generic.flat.style[1].height = Length::Fixed(height);
        tsubo::tree::mark(&mut generic, 1);
        layout(&mut generic, 0, tsubo::Rect::new(0, 0, 400, 300));
        let generic_retained: Vec<_> = generic
            .flat
            .rect
            .iter()
            .map(|r| Rect::new(r.x, r.y, r.w, r.h))
            .collect();
        let all = [root, outer, flow, child, child];
        let retained: Vec<_> = ids.iter().map(|&id| tree.rect(id).unwrap()).collect();
        assert_eq!(retained[3].h, expected);
        assert_eq!(retained[4].y - retained[3].y, expected as i32);
        assert_eq!(retained, ours(&all), "retained toolkit versus fresh");
        assert_eq!(retained, theirs(&all), "retained toolkit versus generic");
        assert_eq!(
            generic_retained,
            theirs(&all),
            "retained generic versus fresh"
        );
    }
}

#[test]
fn regression_column_intrinsic_fixed_children_stay_vertical() {
    let mut root = plain(What::Column, None);
    (root.width, root.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut flow = plain(What::ColumnFlow, Some(0));
    flow.width = Length::Fixed(100);
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Fixed(20), Length::Fixed(15));
    let all = [root, flow, child, child];
    for boxes in [ours(&all), theirs(&all)] {
        assert_eq!((boxes[1].w, boxes[1].h), (100, 30));
        assert_eq!(
            (boxes[2].x, boxes[2].y, boxes[3].x, boxes[3].y),
            (0, 0, 0, 15)
        );
    }
}

#[test]
fn regression_root_column_percent_or_fill_uses_layout_bounds() {
    let mut root = plain(What::ColumnFlow, None);
    root.width = Length::Fixed(100);
    let mut child = plain(What::Leaf, Some(0));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(50));
    for (height, parent_height, child_height) in [
        (Length::Percent(50), 150, 75),
        (Length::Fill(1), 300, 150),
        (Length::Content, 0, 0),
    ] {
        root.height = height;
        let all = [root, child, child];
        // Toolkit assigns the viewport directly to its root; the generic
        // tree resolves the root style against the supplied bounds.
        let toolkit = ours(&all);
        assert_eq!(toolkit[0].h, 300);
        assert_eq!(toolkit[1].h, 150);
        assert_eq!(toolkit[2].y - toolkit[1].y, 150);
        let generic = theirs(&all);
        assert_eq!(generic[0].h, parent_height);
        assert_eq!(generic[1].h, child_height);
        assert_eq!(generic[2].y - generic[1].y, child_height as i32);
    }
}

#[test]
fn regression_column_ancestor_definiteness_changes_without_resize() {
    let mut root = plain(What::Column, None);
    (root.width, root.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut outer = plain(What::Column, Some(0));
    (outer.width, outer.height) = (Length::Fixed(100), Length::Fixed(200));
    let mut flow = plain(What::ColumnFlow, Some(1));
    (flow.width, flow.height) = (Length::Fixed(100), Length::Percent(50));
    let mut child = plain(What::Leaf, Some(2));
    (child.width, child.height) = (Length::Fixed(20), Length::Percent(50));
    let specs = [root, outer, flow, child, child];
    let (mut tree, ids) = build_toolkit(&specs);
    let mut generic = BenchFlat {
        flat: build_flat(&specs, true, 128),
        dirty: vec![tsubo::tree::Dirty::ALL; specs.len()],
    };
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels[..]).unwrap());
    for (height, min, expected) in [
        (Length::Fixed(200), 0, 50),
        (Length::Content, 200, 0),
        (Length::Fixed(200), 200, 50),
    ] {
        tree.set_style(
            ids[1],
            Style::new()
                .width(Length::Fixed(100))
                .height(height)
                .min_size(0, min),
        );
        tree.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, 400, 300));
        outer.height = height;
        outer.min = (0, min);
        generic.flat.style[1].height = height;
        generic.flat.style[1].min.h = u32::from(min);
        tsubo::tree::mark(&mut generic, 1);
        layout(&mut generic, 0, tsubo::Rect::new(0, 0, 400, 300));
        let retained: Vec<_> = ids.iter().map(|&id| tree.rect(id).unwrap()).collect();
        let generic_retained: Vec<_> = generic
            .flat
            .rect
            .iter()
            .map(|r| Rect::new(r.x, r.y, r.w, r.h))
            .collect();
        let fresh = [root, outer, flow, child, child];
        assert_eq!(retained[1].h, 200);
        assert_eq!(retained[3].h, expected);
        assert_eq!(retained, ours(&fresh), "retained toolkit versus fresh");
        assert_eq!(
            generic_retained,
            theirs(&fresh),
            "retained generic versus fresh"
        );
        assert_eq!(retained, generic_retained, "both retained walks");
    }
}

#[test]
fn regression_column_cross_percent_padding_bounds_and_indefinite_width() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut flow = plain(What::ColumnFlow, Some(0));
    (flow.width, flow.height, flow.padding) = (Length::Fixed(100), Length::Fixed(100), 10);
    let mut child = plain(What::Leaf, Some(1));
    child.height = Length::Fixed(20);
    child.min = (45, 0);
    child.max = Some((55, 500));
    for (width, length, want) in [
        (Length::Fixed(100), Length::Percent(50), 45),
        (Length::Fixed(100), Length::PercentBasisPoints(7500), 55),
        (Length::Content, Length::Percent(50), 45),
    ] {
        flow.width = width;
        child.width = length;
        let all = [top, flow, child];
        let actual = ours(&all);
        assert_eq!(actual, theirs(&all), "{}", show(&all));
        assert_eq!(actual[2].w, want, "{}", show(&all));
    }
}

#[test]
fn regression_column_cross_percent_restyle_matches_fresh_walks() {
    let mut tree = Tree::<8>::new();
    let root = tree
        .column(
            None,
            Style::new()
                .width(Length::Fixed(400))
                .height(Length::Fixed(300)),
        )
        .unwrap();
    let flow = tree
        .column_flow(
            Some(root),
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(100))
                .padding(10),
        )
        .unwrap();
    let child = tree
        .spacer(
            Some(flow),
            Style::new()
                .width(Length::Percent(50))
                .height(Length::Fixed(20))
                .min_size(25, 0)
                .max_size(80, 500),
        )
        .unwrap();
    let mut px = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut px[..]).unwrap());
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut parent = plain(What::ColumnFlow, Some(0));
    (parent.height, parent.padding) = (Length::Fixed(100), 10);
    let mut leaf = plain(What::Leaf, Some(1));
    (leaf.width, leaf.height, leaf.min, leaf.max) = (
        Length::Percent(50),
        Length::Fixed(20),
        (25, 0),
        Some((80, 500)),
    );
    for (width, want) in [
        (Length::Fixed(100), 40),
        (Length::Fixed(200), 80),
        (Length::Fixed(60), 25),
        (Length::Content, 25),
        (Length::Fixed(100), 40),
    ] {
        tree.set_style(
            flow,
            Style::new()
                .width(width)
                .height(Length::Fixed(100))
                .padding(10),
        );
        tree.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, 400, 300));
        parent.width = width;
        let all = [top, parent, leaf];
        let actual: Vec<_> = [root, flow, child]
            .into_iter()
            .map(|id| tree.rect(id).unwrap())
            .collect();
        assert_eq!(actual[2].w, want, "{width:?}");
        assert_eq!(
            actual,
            ours(&all),
            "incremental differs from fresh for {width:?}"
        );
        assert_eq!(actual, theirs(&all), "walks disagree for {width:?}");
    }
}

#[test]
fn regression_column_cross_percent_fills_definite_parent() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut flow = plain(What::ColumnFlow, Some(0));
    (flow.width, flow.height) = (Length::Fill(1), Length::Fixed(100));
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Percent(50), Length::Fixed(20));
    let all = [top, flow, child];
    let actual = ours(&all);
    assert_eq!(actual, theirs(&all), "{}", show(&all));
    assert_eq!(actual[2].w, 200, "{}", show(&all));
}

#[test]
fn regression_column_cross_percent_and_content_stretch_both_walks() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut flow = plain(What::ColumnFlow, Some(0));
    (flow.height, flow.align) = (Length::Fixed(100), CrossAlign::Stretch);
    let mut percent = plain(What::Leaf, Some(1));
    (percent.width, percent.height) = (Length::Percent(50), Length::Fixed(20));
    let mut content = plain(What::Leaf, Some(1));
    content.height = Length::Fixed(20);
    let mut fixed = plain(What::Leaf, Some(1));
    (fixed.width, fixed.height) = (Length::Fixed(90), Length::Fixed(20));
    for (width, expected) in [
        (Length::Fixed(100), [50, 90, 90]),
        (Length::Content, [90, 90, 90]),
    ] {
        flow.width = width;
        let all = [top, flow, percent, content, fixed];
        let actual = ours(&all);
        assert_eq!(actual, theirs(&all), "{}", show(&all));
        assert_eq!(
            [actual[2].w, actual[3].w, actual[4].w],
            expected,
            "{}",
            show(&all)
        );
    }
}

#[test]
fn regression_column_content_width_measures_wrapped_columns() {
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut flow = plain(What::ColumnFlow, Some(0));
    flow.height = Length::Fixed(100);
    let mut child = plain(What::Leaf, Some(1));
    (child.width, child.height) = (Length::Fixed(20), Length::Fixed(40));
    let all = [top, flow, child, child, child, child];
    let actual = ours(&all);
    assert_eq!(actual, theirs(&all), "{}", show(&all));
    assert_eq!(actual[1].w, 40, "{}", show(&all));
}

/// Only distributed wrapped-line x positions have the existing one-pixel allowance.
fn score_comparison(actual: &[Rect], reference: &[Rect], distributed_wrap: bool) -> usize {
    if actual == reference {
        0
    } else if distributed_wrap
        && actual.len() == reference.len()
        && actual
            .iter()
            .zip(reference)
            .all(|(&a, &b)| same_walk_box(a, b, true))
    {
        1
    } else {
        4
    }
}

#[test]
fn regression_scoreboard_rounding_never_hides_size_or_non_wrapped_differences() {
    let a = [Rect::new(10, 20, 14, 10)];
    assert_eq!(score_comparison(&a, &a, true), 0);
    assert_eq!(score_comparison(&a, &[Rect::new(11, 20, 14, 10)], true), 1);
    assert_eq!(score_comparison(&a, &[Rect::new(11, 20, 14, 10)], false), 4);
    assert_eq!(score_comparison(&a, &[Rect::new(12, 20, 14, 10)], true), 4);
    assert_eq!(score_comparison(&a, &[Rect::new(10, 20, 15, 10)], true), 4);
    assert_eq!(score_comparison(&a, &[], true), 4);
}

/// A deterministic flex/percentage fixture shared by the scorer and timing harness.
struct FlexFixture {
    name: &'static str,
    specs: Vec<Spec>,
    oracle: taffy::TaffyTree<()>,
    root: taffy::NodeId,
    children: Vec<taffy::NodeId>,
    unsupported: bool,
}

fn flex_fixture(name: &'static str) -> FlexFixture {
    use taffy::prelude as t;
    use taffy::prelude::{FromLength as _, TaffyAuto as _};
    assert!(matches!(
        name,
        "fractional-column-wrap"
            | "fractional-column-half"
            | "fractional-legacy-row"
            | "row-wrap-flex-grow"
            | "row-wrap-flex-shrink"
            | "column-wrap-flex-grow"
            | "column-wrap-flex-shrink"
    ));
    let column = matches!(
        name,
        "fractional-column-wrap"
            | "fractional-column-half"
            | "column-wrap-flex-grow"
            | "column-wrap-flex-shrink"
    );
    let fractional = matches!(
        name,
        "fractional-column-wrap" | "fractional-column-half" | "fractional-legacy-row"
    );
    let grow = matches!(name, "row-wrap-flex-grow" | "column-wrap-flex-grow");
    let shrink = matches!(name, "row-wrap-flex-shrink" | "column-wrap-flex-shrink");
    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut flow = plain(if column { What::ColumnFlow } else { What::Flow }, Some(0));
    let width_px = if name == "fractional-column-half" {
        196
    } else if fractional {
        200
    } else {
        100
    };
    flow.width = Length::Fixed(width_px);
    if column {
        flow.height = Length::Fixed(100);
    }
    let mut specs = vec![top, flow];
    let mut oracle = t::TaffyTree::<()>::new();
    let mut children = Vec::new();
    let count = if grow {
        3
    } else if shrink {
        2
    } else {
        1
    };
    for i in 0..count {
        let mut child = plain(What::Leaf, Some(1));
        let main = if shrink && i == 0 { 140 } else { 40 };
        if column {
            child.width = if fractional {
                Length::PercentBasisPoints(1250)
            } else {
                Length::Fixed(20)
            };
            child.height = if grow {
                Length::Fill(1)
            } else {
                Length::Fixed(main)
            };
        } else {
            child.width = if fractional {
                Length::PercentBasisPoints(1250)
            } else if grow {
                Length::Fill(1)
            } else {
                Length::Fixed(main)
            };
            child.height = Length::Fixed(10);
        }
        if grow {
            child.basis = 40;
        }
        if shrink {
            child.shrink = 1;
        }
        specs.push(child);
        let width = if fractional {
            t::Dimension::percent(0.125)
        } else if column {
            t::Dimension::from_length(20.0)
        } else if grow {
            t::Dimension::AUTO
        } else {
            t::Dimension::from_length(main as f32)
        };
        children.push(
            oracle
                .new_leaf(t::Style {
                    size: t::Size {
                        width,
                        height: if column && grow {
                            t::Dimension::AUTO
                        } else {
                            t::Dimension::from_length(if column { main as f32 } else { 10.0 })
                        },
                    },
                    min_size: t::Size {
                        width: t::LengthPercentageAuto::from_length(0.0),
                        height: t::LengthPercentageAuto::from_length(0.0),
                    },
                    flex_basis: if grow {
                        t::Dimension::from_length(40.0)
                    } else {
                        t::Dimension::AUTO
                    },
                    flex_grow: f32::from(grow),
                    flex_shrink: f32::from(shrink),
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = oracle
        .new_with_children(
            t::Style {
                display: t::Display::Flex,
                flex_wrap: t::FlexWrap::Wrap,
                flex_direction: if column {
                    t::FlexDirection::Column
                } else {
                    t::FlexDirection::Row
                },
                size: t::Size {
                    width: t::Dimension::from_length(width_px as f32),
                    height: if column {
                        t::Dimension::from_length(100.0)
                    } else {
                        t::Dimension::AUTO
                    },
                },
                align_items: t::AlignItems::START,
                align_content: t::AlignContent::START,
                ..Default::default()
            },
            &children,
        )
        .unwrap();
    FlexFixture {
        name,
        specs,
        oracle,
        root,
        children,
        unsupported: name == "fractional-legacy-row",
    }
}

#[test]
fn regression_scoreboard_flex_fixtures_exercise_expected_geometry() {
    use taffy::prelude::{Size as TSize, TaffyMaxContent as _};
    for (name, expected) in [
        ("fractional-column-wrap", vec![Rect::new(0, 0, 25, 40)]),
        ("fractional-column-half", vec![Rect::new(0, 0, 25, 40)]),
        (
            "column-wrap-flex-grow",
            vec![
                Rect::new(0, 0, 20, 50),
                Rect::new(0, 50, 20, 50),
                Rect::new(20, 0, 20, 100),
            ],
        ),
        ("fractional-legacy-row", vec![Rect::new(0, 0, 25, 10)]),
        (
            "row-wrap-flex-grow",
            vec![
                Rect::new(0, 0, 50, 10),
                Rect::new(50, 0, 50, 10),
                Rect::new(0, 10, 100, 10),
            ],
        ),
        (
            "row-wrap-flex-shrink",
            vec![Rect::new(0, 0, 100, 10), Rect::new(0, 10, 40, 10)],
        ),
        (
            "column-wrap-flex-shrink",
            vec![Rect::new(0, 0, 20, 100), Rect::new(20, 0, 20, 40)],
        ),
    ] {
        let mut fixture = flex_fixture(name);
        fixture
            .oracle
            .compute_layout(fixture.root, TSize::MAX_CONTENT)
            .unwrap();
        let actual: Vec<Rect> = fixture
            .children
            .iter()
            .map(|&id| {
                let r = fixture.oracle.layout(id).unwrap();
                Rect::new(
                    r.location.x as i32,
                    r.location.y as i32,
                    r.size.width as u32,
                    r.size.height as u32,
                )
            })
            .collect();
        assert_eq!(actual, expected, "Taffy fixture {name}");
        let standalone = theirs(&fixture.specs);
        assert_eq!(ours(&fixture.specs), standalone, "walk parity {name}");
        if fixture.unsupported {
            assert_eq!(
                standalone[2].w, 0,
                "legacy wrapped-row percentage is content-sized"
            );
        } else {
            assert_eq!(standalone[2..], expected, "standalone fixture {name}");
        }
    }
}

/// A small, named compatibility baseline; this is not Taffy's full browser fixture suite.
#[test]
fn layout_compatibility_scoreboard() {
    use taffy::prelude as t;
    use taffy::prelude::{FromLength as _, TaffyAuto as _, TaffyMaxContent as _};

    #[derive(Clone, Copy)]
    struct Case {
        name: &'static str,
        cols: u8,
        column: bool,
        dense: bool,
        span_col: Option<usize>,
        unsupported: bool,
    }
    let cases = [
        Case {
            name: "grid-15-boundary",
            cols: 15,
            column: false,
            dense: false,
            span_col: Some(14),
            unsupported: false,
        },
        Case {
            name: "grid-16-boundary",
            cols: 16,
            column: false,
            dense: false,
            span_col: Some(15),
            unsupported: false,
        },
        Case {
            name: "grid-17-ordinary",
            cols: 17,
            column: false,
            dense: false,
            span_col: None,
            unsupported: false,
        },
        Case {
            name: "grid-17-crossing",
            cols: 17,
            column: false,
            dense: false,
            span_col: Some(16),
            unsupported: true,
        },
        Case {
            name: "dense-3-no-index",
            cols: 3,
            column: false,
            dense: true,
            span_col: None,
            unsupported: false,
        },
        Case {
            name: "column-wrap-fixed",
            cols: 0,
            column: true,
            dense: false,
            span_col: None,
            unsupported: false,
        },
    ];
    let mut totals = [[0u32; 5]; 4]; // exact, rounded, unsupported, skipped, failed
    let mut parity_failures = 0;
    for case in cases {
        let mut top = plain(What::Column, None);
        (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
        let mut parent = plain(
            if case.column {
                What::ColumnFlow
            } else {
                What::Grid(case.cols)
            },
            Some(0),
        );
        parent.width = Length::Fixed(if case.column {
            100
        } else {
            u32::from(case.cols) * 10
        });
        parent.height = if case.column {
            Length::Fixed(100)
        } else {
            Length::Content
        };
        parent.dense = case.dense;
        let mut all = vec![top, parent];
        let count = if case.column {
            4
        } else if case.dense {
            7
        } else {
            usize::from(case.cols) * 2
        };
        let mut taffy = t::TaffyTree::<()>::new();
        let mut children = Vec::new();
        for i in 0..count {
            let mut child = plain(What::Leaf, Some(1));
            child.height = Length::Fixed(if case.column { 40 } else { 10 });
            if case.column {
                child.width = Length::Fixed(20);
            }
            child.row_span = if case.span_col == Some(i) { 2 } else { 1 };
            if case.dense {
                child.span = [2, 2, 1, 1, 2, 1, 1][i];
            }
            all.push(child);
            children.push(
                taffy
                    .new_leaf(t::Style {
                        size: t::Size {
                            width: if case.column {
                                t::Dimension::from_length(20.0)
                            } else {
                                t::Dimension::AUTO
                            },
                            height: t::Dimension::from_length(if case.column {
                                40.0
                            } else {
                                10.0
                            }),
                        },
                        grid_row: t::span(u16::from(child.row_span)),
                        grid_column: t::span(u16::from(child.span)),
                        flex_shrink: 0.0,
                        ..Default::default()
                    })
                    .unwrap(),
            );
        }
        let root = taffy
            .new_with_children(
                t::Style {
                    display: if case.column {
                        t::Display::Flex
                    } else {
                        t::Display::Grid
                    },
                    size: t::Size {
                        width: t::Dimension::from_length(if case.column {
                            100.0
                        } else {
                            f32::from(case.cols) * 10.0
                        }),
                        height: if case.column {
                            t::Dimension::from_length(100.0)
                        } else {
                            t::Dimension::AUTO
                        },
                    },
                    flex_direction: t::FlexDirection::Column,
                    flex_wrap: t::FlexWrap::Wrap,
                    align_items: t::AlignItems::START,
                    align_content: t::AlignContent::START,
                    grid_auto_flow: if case.dense {
                        t::GridAutoFlow::RowDense
                    } else {
                        t::GridAutoFlow::Row
                    },
                    grid_template_columns: vec![t::fr(1.0); usize::from(case.cols)],
                    grid_auto_rows: vec![t::length(10.0)],
                    ..Default::default()
                },
                &children,
            )
            .unwrap();
        taffy.compute_layout(root, t::Size::MAX_CONTENT).unwrap();
        let reference: Vec<Rect> = children
            .iter()
            .map(|&id| {
                let r = taffy.layout(id).unwrap();
                Rect::new(
                    r.location.x as i32,
                    r.location.y as i32,
                    r.size.width as u32,
                    r.size.height as u32,
                )
            })
            .collect();
        let walks = [
            ours(&all),
            theirs_with_index(&all, true),
            theirs_with_index(&all, false),
            theirs_with_storage(&all, false, 0),
        ];
        let names = [
            "toolkit",
            "standalone-indexed",
            "standalone-no-index",
            "standalone-no-row-scratch",
        ];
        for (i, rectangles) in walks.iter().enumerate() {
            let observed = &rectangles[2..];
            let no_alloc_dense = i == 0 && case.dense && !cfg!(feature = "alloc");
            let no_rows_dense = i == 3 && case.dense;
            let category = if case.unsupported || no_alloc_dense || no_rows_dense {
                2
            } else {
                // None of this first fixture slice uses distributed wrap justification.
                score_comparison(observed, &reference, false)
            };
            totals[i][category] += 1;
            println!(
                "case={} walk={} result={} reason={}",
                case.name,
                names[i],
                ["exact", "rounded", "unsupported", "skipped", "failed"][category],
                if case.unsupported {
                    "row-span-at-column-16"
                } else if no_alloc_dense {
                    "toolkit-dense-requires-alloc"
                } else if no_rows_dense {
                    "dense-needs-row-scratch"
                } else {
                    "none"
                }
            );
            if category == 4 {
                eprintln!(
                    "case={} walk={} actual={observed:?} taffy={reference:?}",
                    case.name, names[i]
                );
            }
        }
        if case.unsupported && walks[1][2..] == reference {
            eprintln!("unsupported fixture no longer diverges: {}", case.name);
            parity_failures += 1;
        }
        if (!case.dense || cfg!(feature = "alloc")) && walks[0] != walks[1] {
            eprintln!("two walks disagree: {}", case.name);
            parity_failures += 1;
        }
        if walks[1] != walks[2] {
            eprintln!("indexed/no-index disagree: {}", case.name);
            parity_failures += 1;
        }
        if case.dense {
            let mut ordinary = all.clone();
            ordinary[1].dense = false;
            if walks[3] != theirs_with_storage(&ordinary, false, 0) {
                eprintln!(
                    "short row scratch did not fall back to ordinary grid: {}",
                    case.name
                );
                parity_failures += 1;
            }
        } else if walks[1] != walks[3] {
            eprintln!("ordinary layout depended on row scratch: {}", case.name);
            parity_failures += 1;
        }
    }
    for name in [
        "fractional-column-wrap",
        "fractional-column-half",
        "fractional-legacy-row",
        "row-wrap-flex-grow",
        "row-wrap-flex-shrink",
        "column-wrap-flex-shrink",
        "column-wrap-flex-grow",
    ] {
        let mut case = flex_fixture(name);
        case.oracle
            .compute_layout(case.root, t::Size::MAX_CONTENT)
            .unwrap();
        let reference: Vec<Rect> = case
            .children
            .iter()
            .map(|&id| {
                let r = case.oracle.layout(id).unwrap();
                Rect::new(
                    r.location.x as i32,
                    r.location.y as i32,
                    r.size.width as u32,
                    r.size.height as u32,
                )
            })
            .collect();
        let walks = [
            ours(&case.specs),
            theirs_with_index(&case.specs, true),
            theirs_with_index(&case.specs, false),
            theirs_with_storage(&case.specs, false, 0),
        ];
        for (i, (walk, counts)) in [
            "toolkit",
            "standalone-indexed",
            "standalone-no-index",
            "standalone-no-row-scratch",
        ]
        .into_iter()
        .zip(totals.iter_mut())
        .enumerate()
        {
            let observed = &walks[i][2..];
            let category = if case.unsupported {
                2
            } else {
                score_comparison(observed, &reference, false)
            };
            counts[category] += 1;
            println!(
                "case={} walk={walk} result={} reason={}",
                case.name,
                ["exact", "rounded", "unsupported", "skipped", "failed"][category],
                if case.unsupported {
                    "legacy-row-percent-content-sized"
                } else {
                    "none"
                }
            );
            if category == 4 {
                eprintln!(
                    "case={} walk={walk} actual={observed:?} taffy={reference:?}",
                    case.name
                );
            }
        }
        if case.unsupported && walks[1][2..] == reference {
            eprintln!("unsupported fixture no longer diverges: {}", case.name);
            parity_failures += 1;
        }
        if walks[0] != walks[1] || walks[1] != walks[2] || walks[1] != walks[3] {
            eprintln!("walks disagree: {} {:?}", case.name, walks);
            parity_failures += 1;
        }
    }
    let mut compatibility_failures = 0;
    for (name, counts) in [
        "toolkit",
        "standalone-indexed",
        "standalone-no-index",
        "standalone-no-row-scratch",
    ]
    .into_iter()
    .zip(totals)
    {
        println!(
            "total walk={name} exact={} rounded={} unsupported={} skipped={} failed={}",
            counts[0], counts[1], counts[2], counts[3], counts[4]
        );
        assert_eq!(counts.iter().sum::<u32>(), 13);
        compatibility_failures += counts[4];
    }
    assert_eq!(
        compatibility_failures, 0,
        "compatibility failures reported above"
    );
    assert_eq!(
        parity_failures, 0,
        "parity/fallback failures reported above"
    );
}

#[path = "support/lay04_construction.rs"]
mod lay04_construction;
#[path = "support/lay04_matched.rs"]
mod lay04_matched;

/// The same retained flat tree with dirty state, so a style edit is not an unconditional full walk.
struct BenchFlat {
    flat: Flat,
    dirty: Vec<tsubo::tree::Dirty>,
}

impl Nodes for BenchFlat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.flat.style(id)
    }
    fn parent(&self, id: usize) -> Option<usize> {
        self.flat.parent(id)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        self.flat.first_child(id)
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        self.flat.next_sibling(id)
    }
    fn content(&self, id: usize) -> Size {
        self.flat.content(id)
    }
    fn measured(&self, id: usize) -> Size {
        self.flat.measured(id)
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.flat.set_measured(id, size);
    }
    fn rect(&self, id: usize) -> tsubo::Rect {
        self.flat.rect(id)
    }
    fn set_rect(&mut self, id: usize, rect: tsubo::Rect) {
        self.flat.set_rect(id, rect);
    }
    fn dirty(&self, id: usize) -> tsubo::tree::Dirty {
        self.dirty[id]
    }
    fn set_dirty(&mut self, id: usize, dirty: tsubo::tree::Dirty) {
        self.dirty[id] = dirty;
    }
    fn cell(&self, id: usize) -> Option<(u32, u32)> {
        self.flat.cell(id)
    }
    fn set_cell(&mut self, id: usize, cell: Option<(u32, u32)>) {
        self.flat.set_cell(id, cell);
    }
    fn scratch(&mut self) -> &mut [u8] {
        self.flat.scratch()
    }
    fn dense_index(&self, id: usize) -> &[Option<DenseEntry<usize>>] {
        self.flat.dense_index(id)
    }
    fn dense_index_mut(&mut self, id: usize) -> &mut [Option<DenseEntry<usize>>] {
        self.flat.dense_index_mut(id)
    }
}

/// A supported row-major grid: four equal tracks, twelve fixed-height children.
/// The grid width edit changes track widths while leaving topology unchanged.
fn grid_bench_fixture() -> FlexFixture {
    use taffy::prelude as t;
    use taffy::prelude::{FromLength as _, TaffyAuto as _};

    let mut top = plain(What::Column, None);
    (top.width, top.height) = (Length::Fixed(400), Length::Fixed(300));
    let mut grid = plain(What::Grid(4), Some(0));
    grid.width = Length::Fixed(120);
    let mut specs = vec![top, grid];
    let mut oracle = t::TaffyTree::<()>::new();
    let mut children = Vec::new();
    for _ in 0..12 {
        let mut child = plain(What::Leaf, Some(1));
        child.height = Length::Fixed(10);
        specs.push(child);
        children.push(
            oracle
                .new_leaf(t::Style {
                    size: t::Size {
                        width: t::Dimension::AUTO,
                        height: t::Dimension::from_length(10.0),
                    },
                    ..Default::default()
                })
                .unwrap(),
        );
    }
    let root = oracle
        .new_with_children(
            t::Style {
                display: t::Display::Grid,
                size: t::Size {
                    width: t::Dimension::from_length(120.0),
                    height: t::Dimension::AUTO,
                },
                align_items: t::AlignItems::START,
                grid_template_columns: vec![t::fr(1.0); 4],
                grid_auto_rows: vec![t::length(10.0)],
                ..Default::default()
            },
            &children,
        )
        .unwrap();
    FlexFixture {
        name: "grid-equal-four",
        specs,
        oracle,
        root,
        children,
        unsupported: false,
    }
}

/// Reject Taffy geometry that cannot be represented exactly by the matched integer fixture.
fn lay04_checked_taffy_rect(r: &taffy::Layout) -> Rect {
    let (x, y, w, h) =
        lay04_matched::exact_rect(r.location.x, r.location.y, r.size.width, r.size.height)
            .expect("Taffy benchmark geometry must be finite exact integers");
    Rect::new(x, y, w, h)
}

/// Every retained edit is checked against an independently rebuilt tree for each walk.
fn grid_scratch_rects(width: u32) -> (Vec<Rect>, Vec<Rect>, Vec<Rect>) {
    use taffy::prelude as t;
    use taffy::prelude::{FromLength as _, TaffyMaxContent as _};
    let mut f = grid_bench_fixture();
    f.specs[1].width = Length::Fixed(width);
    let mut style = f.oracle.style(f.root).unwrap().clone();
    style.size.width = t::Dimension::from_length(width as f32);
    f.oracle.set_style(f.root, style).unwrap();
    let viewport = f
        .oracle
        .new_with_children(
            t::Style {
                size: t::Size {
                    width: t::Dimension::from_length(400.0),
                    height: t::Dimension::from_length(300.0),
                },
                flex_direction: t::FlexDirection::Column,
                align_items: t::AlignItems::START,
                ..Default::default()
            },
            &[f.root],
        )
        .unwrap();
    f.oracle
        .compute_layout(viewport, t::Size::MAX_CONTENT)
        .unwrap();
    let reference = std::iter::once(viewport)
        .chain(std::iter::once(f.root))
        .chain(f.children.iter().copied())
        .map(|id| lay04_checked_taffy_rect(f.oracle.unrounded_layout(id)))
        .collect();
    (ours(&f.specs), theirs(&f.specs), reference)
}

#[test]
fn lay04_grid_scratch_geometry() {
    for width in [120, 160] {
        let (toolkit, standalone, oracle) = grid_scratch_rects(width);
        assert_eq!(toolkit, oracle, "toolkit grid width {width}");
        assert_eq!(standalone, oracle, "standalone grid width {width}");
        assert_eq!(oracle.len(), 14);
        assert_eq!(oracle[1], Rect::new(0, 0, width, 30));
    }
}

/// A shrinkable first child must remain correct when its column is resized and restored.
#[test]
fn regression_column_shrink_retained_matches_fresh_and_taffy() {
    use taffy::prelude as t;
    use taffy::prelude::{FromLength as _, TaffyMaxContent as _};

    let mut fixture = flex_fixture("column-wrap-flex-shrink");
    let (mut tree, ids) = build_toolkit(&fixture.specs);
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels[..]).unwrap());
    let bounds = Rect::new(0, 0, SCREEN.0, SCREEN.1);
    let mut standalone = BenchFlat {
        dirty: vec![tsubo::tree::Dirty::ALL; fixture.specs.len()],
        flat: build_flat(&fixture.specs, false, 128),
    };
    let mut oracle_style = fixture.oracle.style(fixture.root).unwrap().clone();
    for height in [100, 120, 100] {
        fixture.specs[1].height = Length::Fixed(height);
        tree.set_style(ids[1], ui_style(&fixture.specs[1]));
        tree.update(&screen, &Theme::CYBERDECK, bounds);
        standalone.flat.style[1].height = Length::Fixed(height);
        tsubo::tree::mark(&mut standalone, 1);
        layout(&mut standalone, 0, bounds);
        let ui: Vec<_> = ids.iter().map(|&id| tree.rect(id).unwrap()).collect();
        let plain: Vec<_> = standalone
            .flat
            .rect
            .iter()
            .map(|r| Rect::new(r.x, r.y, r.w, r.h))
            .collect();
        assert_eq!(ui, ours(&fixture.specs), "toolkit retained height {height}");
        assert_eq!(
            plain,
            theirs(&fixture.specs),
            "standalone retained height {height}"
        );
        assert_eq!(ui, plain, "walk parity height {height}");
        oracle_style.size.height = t::Dimension::from_length(height as f32);
        fixture
            .oracle
            .set_style(fixture.root, oracle_style.clone())
            .unwrap();
        fixture
            .oracle
            .compute_layout(fixture.root, t::Size::MAX_CONTENT)
            .unwrap();
        for (index, &id) in fixture.children.iter().enumerate() {
            let rect = fixture.oracle.layout(id).unwrap();
            assert_eq!(
                ui[index + 2],
                Rect::new(
                    rect.location.x as i32,
                    rect.location.y as i32,
                    rect.size.width as u32,
                    rect.size.height as u32
                ),
                "Taffy child {index}, height {height}"
            );
        }
    }
}

/// Alternating a flow width or height in three retained trees. Batch averages are not per-layout p95.
#[test]
#[ignore = "a benchmark: run by hand"]
#[allow(clippy::needless_range_loop)] // Sample-major iteration alternates engine order.
fn lay04_retained_flex_samples() {
    lay04_retained_samples(false, false);
}

#[test]
#[ignore = "a benchmark: run by hand"]
fn lay04_retained_grid_samples() {
    lay04_retained_samples(true, false);
}

#[test]
fn lay04_matched_geometry_preflight() {
    use taffy::prelude as t;
    use taffy::prelude::{FromLength as _, TaffyMaxContent as _};

    // Separate the harness's `test ...` prefix from standalone receipt lines.
    println!();
    // Taffy normally returns rounded layouts. A real half pixel must be
    // rejected from an exact comparison, not hidden by that rounding.
    for (name, width, expected) in [
        ("fractional-column-half", 196, 24.5),
        ("fractional-column-half", 212, 26.5),
    ] {
        let mut fixture = flex_fixture(name);
        let mut style = fixture.oracle.style(fixture.root).unwrap().clone();
        style.size.width = t::Dimension::from_length(width as f32);
        fixture.oracle.set_style(fixture.root, style).unwrap();
        fixture
            .oracle
            .compute_layout(fixture.root, t::Size::MAX_CONTENT)
            .unwrap();
        let r = fixture.oracle.unrounded_layout(fixture.children[0]);
        assert_eq!(
            r.size.width, expected,
            "fractional rejection control {name}"
        );
        assert_eq!(
            lay04_matched::exact_rect(r.location.x, r.location.y, r.size.width, r.size.height),
            None
        );
        println!("LAY04_REJECT case={name} width={width}");
    }
    lay04_retained_samples(false, true);
    lay04_retained_samples(true, true);
}

#[allow(clippy::needless_range_loop)]
fn lay04_retained_samples(grid_only: bool, geometry_only: bool) {
    use std::{fmt::Write as _, hint::black_box, time::Instant};
    use taffy::prelude as t;
    use taffy::prelude::{FromLength as _, TaffyMaxContent as _};
    let mut json = format!(
        "{{\"schema_version\":4,\"toolkit_alloc_feature\":{},\"fixture_set\":\"{}\",\"scope\":\"setup_first_layout_retained_edit\",\"unit\":\"nanoseconds_per_operation\",\"timing_allocator_instrumented\":true,\"samples_per_engine\":12,\"edits_per_sample\":200,\"retained_raw_unit\":\"nanoseconds_per_batch\",\"retained_engine_order\":{:?},\"standalone_row_scratch_bytes\":128,\"standalone_index_entries\":0,\"cases\":[",
        cfg!(feature = "alloc"),
        if grid_only {
            "lay04-grid-exact-v2"
        } else {
            "lay04-flex-exact-v2"
        },
        lay04_matched::ORDER
    );
    let names: &[&str] = if grid_only {
        &["grid-equal-four"]
    } else {
        &[
            "fractional-column-wrap",
            "row-wrap-flex-grow",
            "row-wrap-flex-shrink",
            "column-wrap-flex-grow",
            "column-wrap-flex-shrink",
        ]
    };
    for (case_index, &name) in names.iter().enumerate() {
        let mut fixture = if grid_only {
            grid_bench_fixture()
        } else {
            flex_fixture(name)
        };
        let edit_height = matches!(name, "column-wrap-flex-grow" | "column-wrap-flex-shrink");
        let original = if edit_height {
            fixture.specs[1].height
        } else {
            fixture.specs[1].width
        };
        let initial = match original {
            Length::Fixed(n) => n,
            _ => unreachable!(),
        };
        let widths = [
            initial,
            initial
                + if grid_only {
                    40
                } else if initial >= 190 {
                    16
                } else {
                    20
                },
        ];
        let set_taffy = |style: &mut t::Style, value: u32| {
            if edit_height {
                style.size.height = t::Dimension::from_length(value as f32);
            } else {
                style.size.width = t::Dimension::from_length(value as f32);
            }
        };
        let set_plain = |style: &mut Plain, value: u32| {
            if edit_height {
                style.height = Length::Fixed(value);
            } else {
                style.width = Length::Fixed(value);
            }
        };
        let viewport = fixture
            .oracle
            .new_with_children(
                t::Style {
                    size: t::Size {
                        width: t::Dimension::from_length(400.0),
                        height: t::Dimension::from_length(300.0),
                    },
                    flex_direction: t::FlexDirection::Column,
                    align_items: t::AlignItems::START,
                    ..Default::default()
                },
                &[fixture.root],
            )
            .unwrap();
        let mut taffy_style = fixture.oracle.style(fixture.root).unwrap().clone();
        taffy_style.flex_shrink = 0.0;
        let mut reference = [Vec::new(), Vec::new()];
        for (i, &width) in widths.iter().enumerate() {
            set_taffy(&mut taffy_style, width);
            fixture
                .oracle
                .set_style(fixture.root, taffy_style.clone())
                .unwrap();
            fixture
                .oracle
                .compute_layout(viewport, t::Size::MAX_CONTENT)
                .unwrap();
            let flow = fixture.oracle.layout(fixture.root).unwrap();
            assert_eq!((flow.location.x, flow.location.y), (0.0, 0.0));
            reference[i] = std::iter::once(viewport)
                .chain(std::iter::once(fixture.root))
                .chain(fixture.children.iter().copied())
                .map(|id| lay04_checked_taffy_rect(fixture.oracle.unrounded_layout(id)))
                .collect();
            assert_eq!(reference[i].len(), fixture.specs.len());
            assert_eq!(reference[i].len(), fixture.children.len() + 2);
            assert!(reference[i].len() >= 3);
        }
        let (mut tree, ids) = build_toolkit(&fixture.specs);
        let mut pixels = [0u16; 1];
        let screen = Embedded::new(Frame::new(1, 1, &mut pixels[..]).unwrap());
        let bounds = Rect::new(0, 0, SCREEN.0, SCREEN.1);
        let flat = build_flat(&fixture.specs, false, 128);
        let mut standalone = BenchFlat {
            dirty: vec![tsubo::tree::Dirty::ALL; fixture.specs.len()],
            flat,
        };
        let mut flow_spec = fixture.specs[1];
        let width_styles = widths.map(|width| {
            if edit_height {
                flow_spec.height = Length::Fixed(width);
            } else {
                flow_spec.width = Length::Fixed(width);
            }
            ui_style(&flow_spec)
        });
        // Both styles are checked against Taffy before timing, including a return to the first value.
        for (edit, i) in [0, 1, 0].into_iter().enumerate() {
            tree.set_style(ids[1], width_styles[i]);
            tree.update(&screen, &Theme::CYBERDECK, bounds);
            set_plain(&mut standalone.flat.style[1], widths[i]);
            tsubo::tree::mark(&mut standalone, 1);
            assert!(
                standalone.dirty[1].any(tsubo::tree::Dirty::OWN),
                "flow style edit must mark the flow"
            );
            assert!(
                standalone.dirty[0].any(tsubo::tree::Dirty::BELOW),
                "flow style edit must reach the root"
            );
            layout(&mut standalone, 0, bounds);
            assert!(
                !standalone.dirty[1].any(tsubo::tree::Dirty::OWN),
                "layout must settle the flow"
            );
            let ui: Vec<_> = ids.iter().map(|&id| tree.rect(id).unwrap()).collect();
            let plain: Vec<_> = standalone.flat.rect[..]
                .iter()
                .map(|r| Rect::new(r.x, r.y, r.w, r.h))
                .collect();
            if grid_only {
                let (fresh_ui, fresh_plain, fresh_oracle) = grid_scratch_rects(widths[i]);
                assert_eq!(reference[i], fresh_oracle, "retained Taffy versus rebuild");
                assert_eq!(ui, fresh_ui, "retained toolkit versus rebuild");
                assert_eq!(plain, fresh_plain, "retained standalone versus rebuild");
            }
            assert_eq!(ui, reference[i], "toolkit value {} case {name}", widths[i]);
            assert_eq!(
                plain, reference[i],
                "standalone value {} case {name}",
                widths[i]
            );
            if geometry_only {
                println!(
                    "LAY04_MATCH case={name} edit={edit} nodes={}",
                    reference[i].len()
                );
            }
        }
        if geometry_only {
            continue;
        }
        let dimension = if edit_height { "height" } else { "width" };
        let construction = lay04_construction::sample(&fixture, dimension, widths, &reference);
        // Start every timed batch at the second value so all 200 edits change it.
        tree.set_style(ids[1], width_styles[1]);
        tree.update(&screen, &Theme::CYBERDECK, bounds);
        set_plain(&mut standalone.flat.style[1], widths[1]);
        tsubo::tree::mark(&mut standalone, 1);
        layout(&mut standalone, 0, bounds);
        let mut times = [[0u128; 12]; 3];
        let mut raw = [[0u128; 12]; 3];
        for (sample, order) in lay04_matched::ORDER.iter().copied().enumerate() {
            for engine in order {
                let start = Instant::now();
                match engine {
                    0 => {
                        for k in 0..200 {
                            tree.set_style(ids[1], width_styles[k % 2]);
                            tree.update(&screen, &Theme::CYBERDECK, bounds);
                            black_box(tree.rect(ids[1]));
                        }
                    }
                    1 => {
                        for k in 0..200 {
                            set_plain(&mut standalone.flat.style[1], widths[k % 2]);
                            tsubo::tree::mark(&mut standalone, 1);
                            layout(&mut standalone, 0, bounds);
                            black_box(standalone.flat.rect[1]);
                        }
                    }
                    2 => {
                        for k in 0..200 {
                            set_taffy(&mut taffy_style, widths[k % 2]);
                            fixture
                                .oracle
                                .set_style(fixture.root, taffy_style.clone())
                                .unwrap();
                            fixture
                                .oracle
                                .compute_layout(viewport, t::Size::MAX_CONTENT)
                                .unwrap();
                            black_box(fixture.oracle.layout(fixture.root).unwrap());
                        }
                    }
                    _ => unreachable!(),
                }
                raw[engine][sample] = start.elapsed().as_nanos();
                times[engine][sample] = raw[engine][sample] / 200;
                let actual: Vec<Rect> = match engine {
                    0 => ids.iter().map(|&id| tree.rect(id).unwrap()).collect(),
                    1 => standalone.flat.rect[..]
                        .iter()
                        .map(|r| Rect::new(r.x, r.y, r.w, r.h))
                        .collect(),
                    2 => std::iter::once(viewport)
                        .chain(std::iter::once(fixture.root))
                        .chain(fixture.children.iter().copied())
                        .map(|id| lay04_checked_taffy_rect(fixture.oracle.unrounded_layout(id)))
                        .collect(),
                    _ => unreachable!(),
                };
                assert_eq!(
                    actual, reference[1],
                    "case {name}, engine {engine}, sample {sample}"
                );
            }
        }
        if case_index != 0 {
            json.push(',');
        }
        write!(
            json,
            "{{\"case\":\"{name}\",\"dimension\":\"{}\",\"values\":[{},{}],\"geometry\":[",
            if edit_height { "height" } else { "width" },
            widths[0],
            widths[1]
        )
        .unwrap();
        for (i, rectangles) in reference.iter().enumerate() {
            if i != 0 {
                json.push(',');
            }
            json.push('[');
            for (j, r) in rectangles.iter().enumerate() {
                if j != 0 {
                    json.push(',');
                }
                write!(json, "[{},{},{},{}]", r.x, r.y, r.w, r.h).unwrap();
            }
            json.push(']');
        }
        write!(
            json,
            "],\"toolkit\":{:?},\"standalone\":{:?},\"taffy\":{:?},\"retained_raw_ns\":{{\"toolkit\":{:?},\"standalone\":{:?},\"taffy\":{:?}}},\"construction\":{construction}}}",
            times[0], times[1], times[2], raw[0], raw[1], raw[2]
        )
        .unwrap();
    }
    if geometry_only {
        return;
    }
    json.push_str("]}");
    if let Some(path) = std::env::var_os("LAY04_BENCH_JSON") {
        std::fs::write(path, format!("{json}\n")).unwrap();
    }
    println!("{json}");
}

/// Separate browser replay: dense backfilling after fixed-height overflow.
/// A no-alloc toolkit and insufficient row scratch use different semantics and
/// are intentionally not reported as dense results.
#[cfg(feature = "alloc")]
#[test]
#[ignore = "requires an operator-generated case file and output path"]
fn browser_dense_overflow_walks() {
    use std::{fmt::Write as _, fs};
    let input = fs::read_to_string(std::env::var("DENSE_CASES").unwrap()).unwrap();
    let mut toolkit = Vec::new();
    let mut generic = Vec::new();
    let mut unindexed = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for line in input.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [id, cols, width, height, gap, spans] = fields.as_slice() else {
            panic!("bad fixture line")
        };
        assert!(
            !id.is_empty()
                && id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        );
        assert!(!seen.iter().any(|s| s == id));
        seen.push((*id).into());
        let cols: u8 = cols.parse().unwrap();
        let width: u32 = width.parse().unwrap();
        let height: u32 = height.parse().unwrap();
        let gap: u8 = gap.parse().unwrap();
        assert!(
            (2..=16).contains(&cols)
                && (1..=200).contains(&width)
                && (1..=50).contains(&height)
                && gap <= 10
        );
        let spans: Vec<u8> = spans.split(',').map(|s| s.parse().unwrap()).collect();
        assert!((2..=16).contains(&spans.len()) && spans.iter().all(|&s| (1..=cols).contains(&s)));
        let mut top = plain(What::Column, None);
        top.width = Length::Fixed(SCREEN.0);
        top.height = Length::Fixed(SCREEN.1);
        let mut grid = plain(What::Grid(cols), Some(0));
        grid.width = Length::Fixed(width);
        grid.height = Length::Fixed(height);
        grid.gap = gap;
        grid.dense = true;
        let mut all = vec![top, grid];
        for span in spans {
            let mut child = plain(What::Leaf, Some(1));
            child.height = Length::Fixed(10);
            child.width = Length::Fill(1);
            child.span = span;
            all.push(child);
        }
        let record = |rects: Vec<Rect>| {
            let mut s = format!("{{\"id\":\"{id}\",\"rects\":[");
            for (i, r) in rects.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                write!(s, "[{},{},{},{}]", r.x, r.y, r.w, r.h).unwrap();
            }
            s.push_str("]}");
            s
        };
        toolkit.push(record(ours(&all)));
        generic.push(record(theirs_with_index(&all, true)));
        unindexed.push(record(theirs_with_index(&all, false)));
    }
    assert!(!seen.is_empty());
    let file = std::env::var("DENSE_WALKS").unwrap();
    assert!(!std::path::Path::new(&file).exists());
    fs::write(file, format!("{{\"schema\":1,\"toolkit\":{{\"schema\":1,\"cases\":[{}]}},\"tsubo\":{{\"schema\":1,\"cases\":[{}]}},\"unindexed\":{{\"schema\":1,\"cases\":[{}]}}}}", toolkit.join(","), generic.join(","), unindexed.join(","))).unwrap();
}
