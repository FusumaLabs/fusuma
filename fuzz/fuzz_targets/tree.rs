//! `tsubo::tree` on any tree and any change to it: no panic (overflow is checked here), and after every change the places a
//! layout from scratch gives, with nothing left marked.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tsubo::tree::{Dirty, Nodes, Style, layout, mark, width_given};
use tsubo::{Axis, CrossAlign, Justify, Length, Pin, Rect, SelfAlign, Size, Track};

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
}

#[derive(Clone)]
struct Tree {
    nodes: Vec<Node>,
    rows: [u8; 48],
}

impl Nodes for Tree {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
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
        // Some are a text that wraps: a line taller for every full width in it.
        let one = self.nodes[id].content;
        one.w.is_multiple_of(5).then(|| {
            let lines = one.w.div_ceil(width.max(1)).max(1);
            Size::new(one.w.min(width), one.h.saturating_mul(lines))
        })
    }
    fn baseline(&self, id: usize) -> Option<u32> {
        // Some nodes have a line of text, a little above the bottom of their content.
        let n = &self.nodes[id];
        n.content.w.is_multiple_of(3).then_some(n.content.h / 5 * 4)
    }
    fn measured(&self, id: usize) -> Size {
        self.nodes[id].measured
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.nodes[id].measured = size;
    }
    fn rect(&self, id: usize) -> Rect {
        self.nodes[id].rect
    }
    fn set_rect(&mut self, id: usize, rect: Rect) {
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
}

impl Tree {
    fn add(&mut self, parent: Option<usize>, style: Style, content: Size) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node {
            style,
            content,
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

    /// Takes `id` out of its parent and makes it the last child of `to`, unless `to` is in it. Only the two parents
    /// are marked.
    fn move_to(&mut self, id: usize, to: usize) {
        let mut up = Some(to);
        while let Some(u) = up {
            if u == id {
                return;
            }
            up = self.nodes[u].parent;
        }
        let Some(from) = self.nodes[id].parent else {
            return;
        };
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
}

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn byte(&mut self) -> u8 {
        let Some((&b, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        b
    }

    /// A size: mostly small, sometimes as big as it gets.
    fn px(&mut self) -> u32 {
        match self.byte() {
            b @ 0..=199 => u32::from(b),
            b @ 200..=239 => u32::from(b) * 37,
            250 => u32::MAX,
            251 => i32::MAX as u32,
            b => u32::from(b) << 20,
        }
    }

    fn length(&mut self) -> Length {
        match self.byte() % 6 {
            // Weights up to the largest: the solver's level is as fine as the largest weight needs.
            0 => Length::Fill(u16::from(self.byte()) << (self.byte() % 9)),
            1 => Length::Percent(self.byte()),
            2 | 3 => Length::Content,
            _ => Length::Fixed(self.px()),
        }
    }

    fn style(&mut self) -> Style {
        let flags = self.byte();
        let mut st = Style {
            axis: if flags & 1 == 0 {
                Axis::Row
            } else {
                Axis::Column
            },
            width: self.length(),
            height: self.length(),
            reverse: flags & 2 != 0,
            wrap: flags & 4 != 0,
            dense: flags & 8 != 0,
            safe: flags & 16 != 0,
            ..Style::DEFAULT
        };
        let more = self.byte();
        if more & 1 != 0 {
            st.padding = [self.px(), self.px(), self.px(), self.px()];
        }
        if more & 2 != 0 {
            st.gap = self.px();
            st.row_gap = self.byte().is_multiple_of(2).then(|| self.px());
        }
        if more & 4 != 0 {
            st.margin = [self.px(), self.px(), self.px(), self.px()];
            st.auto_margin = [
                more & 64 != 0,
                false,
                more & 128 != 0,
                self.byte().is_multiple_of(2),
            ];
        }
        if more & 8 != 0 {
            st.min = Size::new(self.px(), self.px());
            st.max = Size::new(self.px(), self.px());
        }
        if more & 16 != 0 {
            st.shrink = u32::from(self.byte() % 4) << (self.byte() % 31);
            st.basis = self.px();
            st.ratio = u16::from(self.byte()) * 64;
        }
        if more & 32 != 0 {
            let b = self.byte();
            st.align = [
                CrossAlign::Start,
                CrossAlign::Center,
                CrossAlign::End,
                CrossAlign::Stretch,
                CrossAlign::Baseline,
            ][usize::from(b % 5)];
            st.justify = [
                Justify::Start,
                Justify::Center,
                Justify::End,
                Justify::SpaceBetween,
                Justify::SpaceAround,
                Justify::SpaceEvenly,
            ][usize::from(b / 5 % 6)];
            st.align_content = st.justify;
            st.max_lines = b / 7 % 4;
            st.align_self =
                [SelfAlign::Auto, SelfAlign::Center, SelfAlign::Stretch][usize::from(b / 30 % 3)];
            st.justify_self =
                [SelfAlign::Auto, SelfAlign::End, SelfAlign::Center][usize::from(b / 90 % 3)];
            st.justify_items = st.justify_self;
        }
        let kind = self.byte();
        if kind.is_multiple_of(5) {
            // Exercise both sides of the span boundary and grids as wide as 51 columns.
            st.cols = kind / 5;
            st.span = self.byte() % 5;
            st.row_span = self.byte() % 5;
            for t in &mut st.tracks {
                *t = match self.byte() % 4 {
                    0 => Track::EQUAL,
                    1 => Track::AUTO,
                    2 => Track::fill(u16::from(self.byte())),
                    _ => Track::fixed(u16::from(self.byte()) * 3),
                };
            }
            st.rows = match self.byte() % 3 {
                0 => Track::AUTO,
                1 => Track::fill(1),
                _ => Track::fixed(u16::from(self.byte())),
            };
            st.first_row = if self.byte().is_multiple_of(3) {
                Track::fixed(u16::from(self.byte()))
            } else {
                Track::EQUAL
            };
        } else if kind % 5 == 1 {
            st.span = kind / 5 % 9;
            st.row_span = self.byte() % 9;
        }
        if kind.is_multiple_of(7) {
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
            ][usize::from(kind / 7 % 9)];
            let far = |b: u8| match b {
                255 => i32::MAX,
                254 => i32::MIN,
                b => i32::from(b) - 100,
            };
            st.at = (far(self.byte()), far(self.byte()));
        }
        st
    }
}

fn check(tree: &mut Tree, bounds: Rect) {
    let mut scratch = tree.fresh();
    layout(&mut scratch, 0, bounds);
    layout(tree, 0, bounds);
    for (i, (a, b)) in tree.nodes.iter().zip(&scratch.nodes).enumerate() {
        assert_eq!(
            a.rect, b.rect,
            "node {i} is not where a layout from scratch puts it"
        );
        // Where a wrapping row with a known width is, or was, stays marked: that mark is not a layout from scratch's.
        let waits = a.dirty.without(Dirty::FLOWS);
        assert_eq!(waits, b.dirty.without(Dirty::FLOWS), "node {i}: marks");
        assert!(
            waits == Dirty::CLEAN || waits == Dirty::SOFT,
            "node {i}: {:?}",
            a.dirty
        );
        assert!(
            a.dirty.any(Dirty::FLOWS) || !b.dirty.any(Dirty::FLOWS),
            "node {i}: a wrapping row with a known width is not marked"
        );
        // Where the styles say how wide a box is, that is how wide it is: what wraps in it was measured at that.
        if let Some(w) = width_given(&*tree, i, 0, Some(bounds.w)) {
            assert_eq!(a.rect.w, w, "node {i} is not as wide as its styles say");
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let mut b = Bytes(data);
    let mut tree = Tree {
        nodes: Vec::new(),
        rows: [0; 48],
    };
    let mut root = b.style();
    root.pin = Pin::Flow;
    tree.add(None, root, Size::default());
    let mut bounds = Rect::new(0, 0, 800, 600);
    let mut laid = false;
    while !b.0.is_empty() && tree.nodes.len() < 40 {
        match b.byte() % 9 {
            // A box goes under another parent, with what is in it.
            8 => {
                let id = usize::from(b.byte()) % tree.nodes.len();
                let to = usize::from(b.byte()) % tree.nodes.len();
                tree.move_to(id, to);
            }
            // A new node under any other.
            0..=3 => {
                let parent = usize::from(b.byte()) % tree.nodes.len();
                let style = b.style();
                let content = Size::new(b.px(), b.px());
                tree.add(Some(parent), style, content);
            }
            // Another style or another content.
            4 => {
                let id = usize::from(b.byte()) % tree.nodes.len();
                let pin = tree.nodes[id].style.pin;
                tree.nodes[id].style = b.style();
                if id == 0 {
                    tree.nodes[id].style.pin = pin;
                }
                mark(&mut tree, id);
            }
            5 => {
                let id = usize::from(b.byte()) % tree.nodes.len();
                tree.nodes[id].content = Size::new(b.px(), b.px());
                mark(&mut tree, id);
            }
            // Another screen, anywhere.
            6 => {
                let at = |v: u8| match v {
                    255 => i32::MAX,
                    254 => i32::MIN,
                    v => i32::from(v) * 8 - 300,
                };
                bounds = Rect::new(at(b.byte()), at(b.byte()), b.px(), b.px());
            }
            _ => {
                check(&mut tree, bounds);
                laid = true;
            }
        }
    }
    if !laid || !b.0.is_empty() {
        check(&mut tree, bounds);
    }
    check(&mut tree, bounds);
});
