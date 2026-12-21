//! Definite fixed/fixed minmax columns: both walks, hand-derived and Taffy geometry.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]

use fusuma_render::Rect;
use fusuma_ui::{Length, Style, Theme, Tree};
use sumie::{Embedded, Frame};
use taffy::prelude as css;
#[allow(unused_imports)]
use taffy::prelude::{FromLength as _, TaffyMaxContent as _};
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Size, Track};

#[derive(Clone, Copy, Debug)]
enum Col {
    Bound(u16, u16),
    Fixed(u16),
    Fill(u16),
    Auto,
}
impl Col {
    fn ours(self) -> Track {
        match self {
            Self::Bound(lo, hi) => Track::minmax(lo, hi).unwrap(),
            Self::Fixed(n) => Track::fixed(n),
            Self::Fill(n) => Track::fill(n),
            Self::Auto => Track::AUTO,
        }
    }
    fn css(self) -> css::GridTemplateComponent<String> {
        match self {
            Self::Bound(lo, hi) => {
                css::minmax(css::length(f32::from(lo)), css::length(f32::from(hi)))
            }
            Self::Fixed(n) => css::length(f32::from(n)),
            Self::Fill(n) => css::minmax(css::length(0.0), css::fr(f32::from(n))),
            Self::Auto => css::auto(),
        }
    }
}
struct Flat {
    styles: [Plain; 3],
    measured: [Size; 3],
    rects: [tsubo::Rect; 3],
}
impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        (id > 0).then_some(0)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id == 0).then_some(1)
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id == 1).then_some(2)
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
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, rect: tsubo::Rect) {
        self.rects[id] = rect;
    }
}
fn standalone(width: u32, gap: u32, columns: [Col; 2]) -> [(i32, u32); 2] {
    let mut tracks = [Track::EQUAL; 8];
    tracks[0] = columns[0].ours();
    tracks[1] = columns[1].ours();
    let mut t = Flat {
        styles: [
            Plain {
                wrap: true,
                cols: 2,
                tracks,
                gap,
                width: Length::Fixed(width),
                height: Length::Fixed(20),
                ..Plain::DEFAULT
            },
            Plain::DEFAULT,
            Plain::DEFAULT,
        ],
        measured: [Size::default(); 3],
        rects: [tsubo::Rect::default(); 3],
    };
    layout(&mut t, 0, tsubo::Rect::new(0, 0, width, 20));
    [(t.rects[1].x, t.rects[1].w), (t.rects[2].x, t.rects[2].w)]
}
fn toolkit(width: u32, gap: u32, columns: [Col; 2]) -> [(i32, u32); 2] {
    let mut t = Tree::<8>::new();
    let grid = t
        .grid_tracks(
            None,
            &[columns[0].ours(), columns[1].ours()],
            Style::new()
                .gap(gap)
                .width(Length::Fixed(width))
                .height(Length::Fixed(20)),
        )
        .unwrap();
    let a = t.spacer(Some(grid), Style::new()).unwrap();
    let b = t.spacer(Some(grid), Style::new()).unwrap();
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, width, 20));
    let (a, b) = (t.rect(a).unwrap(), t.rect(b).unwrap());
    [(a.x, a.w), (b.x, b.w)]
}
fn taffy(width: u32, gap: u32, columns: [Col; 2]) -> [(i32, u32); 2] {
    let mut tree: css::TaffyTree<()> = css::TaffyTree::new();
    let a = tree.new_leaf(css::Style::default()).unwrap();
    let b = tree.new_leaf(css::Style::default()).unwrap();
    let root = tree
        .new_with_children(
            css::Style {
                display: css::Display::Grid,
                size: css::Size {
                    width: css::Dimension::from_length(width as f32),
                    height: css::Dimension::from_length(20.0),
                },
                grid_template_columns: columns.into_iter().map(Col::css).collect(),
                gap: css::Size {
                    width: css::length(gap as f32),
                    height: css::length(0.0),
                },
                ..Default::default()
            },
            &[a, b],
        )
        .unwrap();
    tree.compute_layout(root, css::Size::MAX_CONTENT).unwrap();
    let read = |id| {
        let l = tree.layout(id).unwrap();
        (l.location.x as i32, l.size.width as u32)
    };
    [read(a), read(b)]
}
#[test]
fn definite_minmax_tracks_agree_with_hand_geometry_and_taffy() {
    use Col::{Auto, Bound, Fill, Fixed};
    // `minmax(20px,60px) 20px`: its minimum is preserved under overflow,
    // grows with free space, and stops at 60 rather than stretching to 80.
    let fixtures = [
        (30, 0, [Bound(20, 60), Fixed(20)], [(0, 20), (20, 20)]),
        (40, 0, [Bound(20, 60), Fixed(20)], [(0, 20), (20, 20)]),
        (60, 0, [Bound(20, 60), Fixed(20)], [(0, 40), (40, 20)]),
        (100, 0, [Bound(20, 60), Fixed(20)], [(0, 60), (60, 20)]),
        (100, 0, [Bound(20, 60), Fill(1)], [(0, 60), (60, 40)]),
        (100, 0, [Fill(1), Bound(20, 60)], [(0, 40), (40, 60)]),
        (100, 0, [Bound(20, 60), Auto], [(0, 60), (60, 40)]),
        (100, 0, [Bound(40, 20), Fixed(20)], [(0, 40), (40, 20)]),
        (20, 0, [Bound(0, 1), Fixed(20)], [(0, 0), (0, 20)]),
        (22, 0, [Bound(0, 1), Fixed(20)], [(0, 1), (1, 20)]),
        (80, 0, [Bound(20, 40), Bound(10, 60)], [(0, 40), (40, 40)]),
        (60, 10, [Bound(20, 60), Fixed(20)], [(0, 30), (40, 20)]),
    ];
    for (width, gap, tracks, expected) in fixtures {
        assert_eq!(
            taffy(width, gap, tracks),
            expected,
            "Taffy: {width} {tracks:?}"
        );
        assert_eq!(
            standalone(width, gap, tracks),
            expected,
            "standalone: {width} {tracks:?}"
        );
        assert_eq!(
            toolkit(width, gap, tracks),
            expected,
            "toolkit: {width} {tracks:?}"
        );
    }
}
#[test]
fn minmax_track_reacts_to_incremental_grid_width_changes() {
    let mut t = Tree::<8>::new();
    let grid = t
        .grid_tracks(
            None,
            &[Track::minmax(20, 60).unwrap(), Track::fixed(20)],
            Style::new()
                .width(Length::Fixed(40))
                .height(Length::Fixed(20)),
        )
        .unwrap();
    let a = t.spacer(Some(grid), Style::new()).unwrap();
    let b = t.spacer(Some(grid), Style::new()).unwrap();
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    for (width, first, second) in [(40, 20, 20), (100, 60, 60), (60, 40, 40), (40, 20, 20)] {
        t.set_style(
            grid,
            Style::new()
                .width(Length::Fixed(width))
                .height(Length::Fixed(20)),
        );
        t.update(&screen, &Theme::DARK, Rect::new(0, 0, width, 20));
        assert_eq!(
            (t.rect(a).unwrap().w, t.rect(b).unwrap().x),
            (first, second),
            "width={width}"
        );
    }
}

#[test]
fn minmax_encoding_is_lossless_and_rejects_out_of_range() {
    use tsubo::TrackSize;
    for min in 0..=127 {
        for max in min..=127 {
            assert_eq!(
                Track::minmax(min, max).unwrap().size(),
                TrackSize::MinMax(min, max)
            );
        }
    }
    assert_eq!(
        Track::minmax(80, 20).unwrap().size(),
        TrackSize::MinMax(80, 80)
    );
    assert_eq!(Track::minmax(128, 128), None);
    assert_eq!(Track::minmax(0, 128), None);
    assert_eq!(core::mem::size_of::<Track>(), 2);
}
