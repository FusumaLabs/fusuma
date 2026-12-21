//! Percent block sizes in single-row grids: intrinsic row sizing followed by placement.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]
use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{CrossAlign, Length, SelfAlign, Style, Theme, Tree};
use taffy::prelude as css;
use taffy::prelude::TaffyMaxContent as _;
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Axis, Track};
struct Fake;
impl Measure for Fake {
    fn measure_text(&self, _: &str, _: &TextStyle) -> Size {
        Size::new(0, 0)
    }
}
#[derive(Clone, Copy, Debug)]
struct Case {
    row: Option<u16>,
    height: Length,
    align: SelfAlign,
    auto: (bool, bool),
    padding: u8,
}
impl Case {
    fn track(self) -> Track {
        self.row.map_or(Track::AUTO, Track::fixed)
    }
    fn percent(self) -> f32 {
        match self.height {
            Length::Percent(p) => f32::from(p) / 100.,
            Length::PercentBasisPoints(p) => f32::from(p) / 10_000.,
            _ => unreachable!(),
        }
    }
}
struct Flat {
    styles: [Plain; 4],
    measured: [Size; 4],
    rects: [Rect; 4],
}
impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        id.checked_sub(1)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id < 3).then_some(id + 1)
    }
    fn next_sibling(&self, _: usize) -> Option<usize> {
        None
    }
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, v: Size) {
        self.measured[id] = v;
    }
    fn rect(&self, id: usize) -> Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, v: Rect) {
        self.rects[id] = v;
    }
}
fn standalone(c: Case) -> (u32, i32, u32) {
    let mut t = Flat {
        styles: [
            Plain {
                axis: Axis::Column,
                width: Length::Fixed(100),
                height: Length::Fixed(200),
                ..Plain::DEFAULT
            },
            Plain {
                wrap: true,
                cols: 1,
                rows: c.track(),
                width: Length::Fixed(100),
                align: CrossAlign::Stretch,
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(20),
                height: c.height,
                align_self: c.align,
                auto_margin: [false, c.auto.0, false, c.auto.1],
                padding: [0, u32::from(c.padding), 0, u32::from(c.padding)],
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(10),
                height: Length::Fixed(40),
                ..Plain::DEFAULT
            },
        ],
        measured: [Size::default(); 4],
        rects: [Rect::default(); 4],
    };
    layout(&mut t, 0, Rect::new(0, 0, 100, 200));
    (t.rects[1].h, t.rects[2].y, t.rects[2].h)
}
fn toolkit(c: Case) -> (u32, i32, u32) {
    let mut t = Tree::<8>::new();
    let root = t
        .column(
            None,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(200)),
        )
        .unwrap();
    let grid = t
        .grid(
            Some(root),
            1,
            Style::new()
                .width(Length::Fixed(100))
                .rows(c.track())
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let child = t
        .column(
            Some(grid),
            Style::new()
                .width(Length::Fixed(20))
                .height(c.height)
                .align_self(c.align)
                .margin_auto(false, c.auto.0, false, c.auto.1)
                .padding_sides(0, c.padding, 0, c.padding),
        )
        .unwrap();
    t.spacer(
        Some(child),
        Style::new()
            .width(Length::Fixed(10))
            .height(Length::Fixed(40)),
    )
    .unwrap();
    t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 100, 200));
    let g = t.rect(grid).unwrap();
    let a = t.rect(child).unwrap();
    (g.h, a.y, a.h)
}
fn reference(c: Case) -> (u32, i32, u32) {
    let mut t: css::TaffyTree<()> = css::TaffyTree::new();
    let leaf = t
        .new_leaf(css::Style {
            size: css::Size {
                width: css::length(10.),
                height: css::length(40.),
            },
            flex_shrink: 0.,
            ..Default::default()
        })
        .unwrap();
    let align = match c.align {
        SelfAlign::Start => css::AlignSelf::START,
        SelfAlign::Center => css::AlignSelf::CENTER,
        SelfAlign::End => css::AlignSelf::END,
        SelfAlign::Stretch => css::AlignSelf::STRETCH,
        _ => unreachable!(),
    };
    let margin = |v: bool| if v { css::auto() } else { css::length(0.) };
    let child = t
        .new_with_children(
            css::Style {
                flex_direction: css::FlexDirection::Column,
                size: css::Size {
                    width: css::length(20.),
                    height: css::percent(c.percent()),
                },
                align_self: Some(align),
                margin: css::Rect {
                    left: css::length(0.),
                    top: margin(c.auto.0),
                    right: css::length(0.),
                    bottom: margin(c.auto.1),
                },
                padding: css::Rect {
                    left: css::length(0.),
                    top: css::length(f32::from(c.padding)),
                    right: css::length(0.),
                    bottom: css::length(f32::from(c.padding)),
                },
                ..Default::default()
            },
            &[leaf],
        )
        .unwrap();
    let grid = t
        .new_with_children(
            css::Style {
                display: css::Display::Grid,
                size: css::Size {
                    width: css::length(100.),
                    height: css::auto(),
                },
                grid_template_columns: vec![css::length(100.)],
                grid_auto_rows: c
                    .row
                    .map_or_else(Vec::new, |v| vec![css::length(f32::from(v))]),
                flex_shrink: 0.,
                ..Default::default()
            },
            &[child],
        )
        .unwrap();
    let root = t
        .new_with_children(
            css::Style {
                flex_direction: css::FlexDirection::Column,
                size: css::Size {
                    width: css::length(100.),
                    height: css::length(200.),
                },
                ..Default::default()
            },
            &[grid],
        )
        .unwrap();
    t.compute_layout(root, css::Size::MAX_CONTENT).unwrap();
    let g = t.layout(grid).unwrap();
    let a = t.layout(child).unwrap();
    (
        g.size.height as u32,
        a.location.y as i32,
        a.size.height as u32,
    )
}
type Walk = fn(Case) -> (u32, i32, u32);
fn check(walk: Walk) {
    let examples = [
        (
            Case {
                row: None,
                height: Length::Percent(50),
                align: SelfAlign::Start,
                auto: (false, false),
                padding: 0,
            },
            (40, 0, 20),
        ),
        (
            Case {
                row: None,
                height: Length::Percent(0),
                align: SelfAlign::Start,
                auto: (false, false),
                padding: 0,
            },
            (40, 0, 0),
        ),
        (
            Case {
                row: None,
                height: Length::PercentBasisPoints(2500),
                align: SelfAlign::Start,
                auto: (false, false),
                padding: 0,
            },
            (40, 0, 10),
        ),
        (
            Case {
                row: None,
                height: Length::Percent(100),
                align: SelfAlign::Stretch,
                auto: (false, false),
                padding: 0,
            },
            (40, 0, 40),
        ),
        (
            Case {
                row: None,
                height: Length::Percent(200),
                align: SelfAlign::Start,
                auto: (false, false),
                padding: 0,
            },
            (40, 0, 80),
        ),
        (
            Case {
                row: Some(40),
                height: Length::Percent(50),
                align: SelfAlign::Center,
                auto: (false, false),
                padding: 0,
            },
            (40, 10, 20),
        ),
        (
            Case {
                row: Some(40),
                height: Length::Percent(50),
                align: SelfAlign::End,
                auto: (false, false),
                padding: 0,
            },
            (40, 20, 20),
        ),
        (
            Case {
                row: Some(40),
                height: Length::Percent(50),
                align: SelfAlign::Center,
                auto: (true, false),
                padding: 0,
            },
            (40, 20, 20),
        ),
        (
            Case {
                row: Some(40),
                height: Length::Percent(50),
                align: SelfAlign::End,
                auto: (true, true),
                padding: 0,
            },
            (40, 10, 20),
        ),
        (
            Case {
                row: Some(0),
                height: Length::Percent(50),
                align: SelfAlign::Start,
                auto: (false, false),
                padding: 0,
            },
            (0, 0, 0),
        ),
        (
            Case {
                row: Some(40),
                height: Length::Percent(25),
                align: SelfAlign::Start,
                auto: (false, false),
                padding: 8,
            },
            (40, 0, 16),
        ),
    ];
    for (case, expected) in examples {
        assert_eq!(walk(case), expected, "case={case:?}");
    }
}
#[test]
fn reference_geometry() {
    check(reference)
}
#[test]
fn generic_geometry() {
    check(standalone)
}
#[test]
fn toolkit_geometry() {
    check(toolkit)
}
#[test]
fn toolkit_percent_restyle_is_recomputed() {
    let mut t = Tree::<8>::new();
    let root = t.column(None, Style::new()).unwrap();
    let grid = t
        .grid(Some(root), 1, Style::new().width(Length::Fixed(100)))
        .unwrap();
    let style = |p| {
        Style::new()
            .width(Length::Fixed(20))
            .height(Length::Percent(p))
            .align_self(SelfAlign::Start)
    };
    let child = t.column(Some(grid), style(50)).unwrap();
    t.spacer(Some(child), Style::new().height(Length::Fixed(40)))
        .unwrap();
    let bounds = Rect::new(0, 0, 100, 200);
    t.update(&Fake, &Theme::DARK, bounds);
    assert_eq!(
        (t.rect(grid).unwrap().h, t.rect(child).unwrap().h),
        (40, 20)
    );
    t.set_style(child, style(25));
    t.update(&Fake, &Theme::DARK, bounds);
    assert_eq!(
        (t.rect(grid).unwrap().h, t.rect(child).unwrap().h),
        (40, 10)
    );
}
