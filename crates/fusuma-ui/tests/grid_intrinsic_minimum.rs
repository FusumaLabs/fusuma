//! A content-sized grid is as wide as its own tracks ask, in the toolkit walk as in the generic
//! Tsubo walk: a parent's narrower room must not clamp it to itself.
//!
//! Both fixtures are Chromium 154 stress cases (`stress_31`, `stress_103`), reduced to margins of
//! zero and measured here without the browser. Only the toolkit-versus-Tsubo agreement is
//! asserted; the absolute widths come from the corpus capture, not from this test.
use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{Length, Style, Theme, Tree};
use tsubo::Track;
use tsubo::tree::{Nodes, Style as Plain};

struct MeasureOnly;

impl Measure for MeasureOnly {
    fn measure_text(&self, _: &str, _: &TextStyle) -> Size {
        Size::new(0, 0)
    }
}

struct Corpus {
    styles: [Plain; 4],
    measured: [Size; 4],
    rect: [Rect; 4],
}

impl Nodes for Corpus {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        (id != 0).then_some(0)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id == 0).then_some(1)
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id == 1).then_some(2)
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

/// The toolkit walk and the generic walk place the same tree at the same rectangles.
fn walks_agree(name: &str, fixed: u16, weight: u16, first: (u32, u8), second: (u32, u8)) {
    let mut tracks = [Track::AUTO; 8];
    tracks[0] = Track::fixed(fixed);
    tracks[1] = Track::fill(weight);
    let child = |(width, span): (u32, u8)| Plain {
        width: Length::Fixed(width),
        height: Length::Fixed(10),
        span,
        ..Plain::DEFAULT
    };
    let mut generic = Corpus {
        styles: [
            Plain {
                axis: tsubo::Axis::Column,
                width: Length::Fixed(200),
                height: Length::Fixed(100),
                ..Plain::DEFAULT
            },
            Plain {
                cols: 3,
                tracks,
                gap: 9,
                ..Plain::DEFAULT
            },
            child(first),
            child(second),
        ],
        measured: [Size::new(0, 0); 4],
        rect: [Rect::new(0, 0, 0, 0); 4],
    };
    let bounds = Rect::new(0, 0, 200, 100);
    tsubo::tree::layout(&mut generic, 0, bounds);

    let mut tree = Tree::<8>::new();
    let root = tree
        .column(
            None,
            Style::new()
                .width(Length::Fixed(200))
                .height(Length::Fixed(100)),
        )
        .unwrap();
    let grid = tree
        .grid_tracks(Some(root), &tracks[..3], Style::new().gap(9))
        .unwrap();
    let a = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(first.0))
                .height(Length::Fixed(10))
                .span(first.1),
        )
        .unwrap();
    let b = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(second.0))
                .height(Length::Fixed(10))
                .span(second.1),
        )
        .unwrap();
    tree.update(&MeasureOnly, &Theme::default(), bounds);

    assert_eq!(tree.rect(grid), Some(generic.rect[1]), "grid box, {name}");
    assert_eq!(tree.rect(a), Some(generic.rect[2]), "first child, {name}");
    assert_eq!(tree.rect(b), Some(generic.rect[3]), "second child, {name}");
    // The point of the fixture: the grid is wider than the 200 px parent in both walks.
    assert!(
        generic.rect[1].w > 200,
        "the corpus case asks for more than the parent: {name}"
    );
}

#[test]
fn content_sized_grid_keeps_its_auto_track_minimum() {
    walks_agree("stress_31", 25, 4, (227, 2), (213, 1));
    walks_agree("stress_103", 45, 4, (40, 2), (133, 1));
}
