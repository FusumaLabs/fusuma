//! The seed-42 retained-grid regression, in the production `--lib` mutation scope.
use crate::tree::{Dirty, Nodes, Style, layout, mark};
use crate::{Axis, CrossAlign, Justify, Length, Rect, Size, Track};

#[derive(Clone, Copy, Default)]
struct Node {
    style: Style,
    content: Size,
    measured: Size,
    rect: Rect,
    dirty: Dirty,
}

#[derive(Clone, Default)]
struct Tree([Node; 5]);

impl Nodes for Tree {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
        self.0[id].style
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
            1 => Some(2),
            _ => None,
        }
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        match id {
            2 | 3 => Some(id + 1),
            _ => None,
        }
    }
    fn content(&self, id: usize) -> Size {
        self.0[id].content
    }
    fn content_at(&self, id: usize, width: u32) -> Option<Size> {
        (id == 1).then(|| {
            let one = self.0[id].content;
            Size::new(
                one.w.min(width),
                one.h.saturating_mul(one.w.div_ceil(width.max(1)).max(1)),
            )
        })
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
    fn dirty(&self, id: usize) -> Dirty {
        self.0[id].dirty
    }
    fn set_dirty(&mut self, id: usize, dirty: Dirty) {
        self.0[id].dirty = dirty;
    }
}

impl Tree {
    fn fresh(&self) -> Self {
        let mut fresh = self.clone();
        for node in &mut fresh.0 {
            node.measured = Size::default();
            node.rect = Rect::default();
            node.dirty = Dirty::CLEAN;
        }
        for id in 0..5 {
            mark(&mut fresh, id);
        }
        fresh
    }
}

#[test]
fn retained_grid_ratio_relayouts_parent_after_descendant_change() {
    let mut tree = Tree::default();
    tree.0[0].style = Style {
        axis: Axis::Column,
        width: Length::Fixed(135),
        height: Length::Fixed(132),
        align: CrossAlign::End,
        justify: Justify::Center,
        gap: 7,
        ..Style::DEFAULT
    };
    let mut tracks = [Track::EQUAL; 8];
    tracks[..3].copy_from_slice(&[Track::fixed(20), Track::fill(1), Track::AUTO]);
    tree.0[1].style = Style {
        cols: 3,
        tracks,
        height: Length::Fixed(76),
        ratio: 1068,
        margin: [3, 0, 0, 5],
        gap: 1,
        shrink: 0,
        ..Style::DEFAULT
    };
    tree.0[2].style = Style {
        width: Length::Percent(68),
        height: Length::Fixed(65),
        margin: [4, 1, 5, 1],
        ..Style::DEFAULT
    };
    tree.0[3].style = Style {
        width: Length::Fixed(194),
        wrap: true,
        ..Style::DEFAULT
    };
    tree.0[4].style = Style {
        width: Length::Fixed(269),
        height: Length::Fill(1),
        ..Style::DEFAULT
    };
    for (id, content) in [
        (1, Size::new(185, 7)),
        (2, Size::new(1, 13)),
        (3, Size::new(16, 25)),
        (4, Size::new(12, 29)),
    ] {
        tree.0[id].content = content;
    }
    for id in 0..5 {
        mark(&mut tree, id);
    }
    let bounds = Rect::new(0, 0, 800, 600);
    layout(&mut tree, 0, bounds);
    let original = tree.0[3].style;
    assert_eq!(tree.measured(1).w, 79);
    assert_eq!(tree.rect(1).w, 291);
    let changed = Style {
        width: Length::Fixed(254),
        height: Length::Percent(55),
        span: 3,
        wrap: true,
        ..Style::DEFAULT
    };
    for (style, width) in [(changed, 79), (original, 291)] {
        tree.0[3].style = style;
        mark(&mut tree, 3);
        let mut fresh = tree.fresh();
        layout(&mut fresh, 0, bounds);
        layout(&mut tree, 0, bounds);
        assert_eq!(tree.measured(1).w, 79);
        assert_eq!(tree.rect(1).w, width);
        for id in 0..5 {
            assert_eq!(tree.rect(id), fresh.rect(id), "node {id}");
        }
    }
}
