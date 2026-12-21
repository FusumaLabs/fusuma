//! Baselines of ratio-dependent leaves must use their final flexed height, not the pre-flex natural height.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]

use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Length, Style, Theme, Tree};
use sumie::{Embedded, Frame};
use taffy::prelude as css;
use taffy::prelude::{FromLength as _, TaffyAuto as _, TaffyMaxContent as _};
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Axis, Size};

struct Flat {
    styles: Vec<Plain>,
    sizes: Vec<Size>,
    rects: Vec<tsubo::Rect>,
    explicit: Option<(usize, u32)>,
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
        (id > 0 && id + 1 < self.styles.len()).then_some(id + 1)
    }
    fn baseline(&self, id: usize) -> Option<u32> {
        self.explicit
            .and_then(|(owner, value)| (id == owner).then_some(value))
    }
    fn measured(&self, id: usize) -> Size {
        self.sizes[id]
    }
    fn set_measured(&mut self, id: usize, s: Size) {
        self.sizes[id] = s;
    }
    fn rect(&self, id: usize) -> tsubo::Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, r: tsubo::Rect) {
        self.rects[id] = r;
    }
}
fn generic(shrinks: bool, extra: usize, explicit: Option<(usize, u32)>) -> [(i32, u32); 2] {
    let mut styles = vec![
        Plain {
            axis: Axis::Row,
            width: Length::Fixed(100),
            height: Length::Fixed(100),
            align: CrossAlign::Baseline,
            ..Plain::DEFAULT
        },
        Plain {
            width: Length::Fill(1),
            height: Length::Content,
            basis: if shrinks { 160 } else { 0 },
            shrink: u32::from(shrinks),
            ratio: 1024,
            ..Plain::DEFAULT
        },
        Plain {
            width: Length::Fixed(20),
            height: Length::Fixed(20),
            ..Plain::DEFAULT
        },
    ];
    styles.extend((0..extra).map(|_| Plain {
        width: Length::Fixed(0),
        height: Length::Fixed(0),
        ..Plain::DEFAULT
    }));
    let n = styles.len();
    let mut tree = Flat {
        styles,
        sizes: vec![Size::default(); n],
        rects: vec![tsubo::Rect::default(); n],
        explicit,
    };
    layout(&mut tree, 0, tsubo::Rect::new(0, 0, 100, 100));
    [
        (tree.rects[1].y, tree.rects[1].h),
        (tree.rects[2].y, tree.rects[2].h),
    ]
}
fn toolkit(shrinks: bool, extra: usize, rtl: bool) -> [(i32, u32); 2] {
    let mut tree = Tree::<16>::new();
    tree.set_rtl(rtl);
    let root = tree
        .row(
            None,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(100))
                .align(CrossAlign::Baseline),
        )
        .unwrap();
    let first = tree
        .spacer(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .height(Length::Content)
                .basis(if shrinks { 160 } else { 0 })
                .shrink(u8::from(shrinks))
                .aspect(1, 1),
        )
        .unwrap();
    let second = tree
        .spacer(
            Some(root),
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(20)),
        )
        .unwrap();
    for _ in 0..extra {
        tree.spacer(
            Some(root),
            Style::new()
                .width(Length::Fixed(0))
                .height(Length::Fixed(0)),
        )
        .unwrap();
    }
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 100));
    let (a, b) = (tree.rect(first).unwrap(), tree.rect(second).unwrap());
    [(a.y, a.h), (b.y, b.h)]
}
// Taffy 0.15.1 computes the auto-sized ratio leaf's height as zero after flex (characterized below).
// With `final_size`, independently check only the baseline placement of the resulting 80x80 and 20x20 leaves.
fn taffy(shrinks: bool, final_size: bool) -> [(i32, u32); 2] {
    let mut tree: css::TaffyTree<()> = css::TaffyTree::new();
    let first = tree
        .new_leaf(css::Style {
            size: if final_size {
                css::Size {
                    width: css::Dimension::from_length(80.0),
                    height: css::Dimension::from_length(80.0),
                }
            } else {
                css::Size {
                    width: css::Dimension::AUTO,
                    height: css::Dimension::AUTO,
                }
            },
            min_size: css::Size {
                width: css::LengthPercentageAuto::from_length(0.0),
                height: css::LengthPercentageAuto::from_length(0.0),
            },
            flex_grow: if final_size { 0.0 } else { 1.0 },
            flex_shrink: if shrinks { 1.0 } else { 0.0 },
            flex_basis: if final_size {
                css::Dimension::AUTO
            } else {
                css::Dimension::from_length(if shrinks { 160.0 } else { 0.0 })
            },
            aspect_ratio: if final_size { None } else { Some(1.0) },
            ..Default::default()
        })
        .unwrap();
    let second = tree
        .new_leaf(css::Style {
            size: css::Size {
                width: css::Dimension::from_length(20.0),
                height: css::Dimension::from_length(20.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .unwrap();
    let root = tree
        .new_with_children(
            css::Style {
                display: css::Display::Flex,
                size: css::Size {
                    width: css::Dimension::from_length(100.0),
                    height: css::Dimension::from_length(100.0),
                },
                align_items: css::AlignItems::BASELINE,
                ..Default::default()
            },
            &[first, second],
        )
        .unwrap();
    tree.compute_layout(root, css::Size::MAX_CONTENT).unwrap();
    let (a, b) = (tree.layout(first).unwrap(), tree.layout(second).unwrap());
    [
        (a.location.y as i32, a.size.height as u32),
        (b.location.y as i32, b.size.height as u32),
    ]
}
#[test]
fn final_flexed_ratio_sets_leaf_baseline() {
    for shrink in [false, true] {
        let expected = [(0, 80), (60, 20)];
        assert_eq!(
            taffy(shrink, true),
            expected,
            "Taffy fixed-size proxy shrink={shrink}"
        );
        for extra in [0, 7] {
            assert_eq!(
                generic(shrink, extra, None),
                expected,
                "generic shrink={shrink} extra={extra}"
            );
            for rtl in [false, true] {
                assert_eq!(
                    toolkit(shrink, extra, rtl),
                    expected,
                    "toolkit shrink={shrink} extra={extra} rtl={rtl}"
                );
            }
        }
    }
}
#[test]
fn taffy_auto_ratio_flex_case_is_not_the_final_size_reference() {
    // Taffy 0.15.1 calculates the 80px-wide auto ratio item at zero height in this setup; document rather than hide
    // the oracle difference. Its fixed-size proxy above only checks baseline placement, not post-flex ratio sizing.
    for shrink in [false, true] {
        assert_eq!(
            taffy(shrink, false),
            [(20, 0), (0, 20)],
            "Taffy auto ratio shrink={shrink}"
        );
    }
}

#[test]
fn generic_explicit_baseline_is_not_replaced_by_final_bottom() {
    assert_eq!(generic(false, 0, Some((1, 7))), [(13, 80), (0, 20)]);
    for extra in [0, 7] {
        // Here the ratio leaf triggers recollection, but its sibling's explicit baseline remains authoritative.
        assert_eq!(generic(false, extra, Some((2, 7))), [(0, 80), (73, 20)]);
    }
}

#[test]
fn toolkit_does_not_reinterpret_an_ambiguous_container_baseline_as_synthetic() {
    let mut tree = Tree::<8>::new();
    let root = tree
        .row(
            None,
            Style::new()
                .width(Length::Fixed(100))
                .height(Length::Fixed(100))
                .align(CrossAlign::Baseline),
        )
        .unwrap();
    let container = tree
        .row(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .height(Length::Content)
                .aspect(1, 1),
        )
        .unwrap();
    tree.spacer(
        Some(container),
        Style::new()
            .width(Length::Fixed(20))
            .height(Length::Fixed(20)),
    )
    .unwrap();
    let other = tree
        .spacer(
            Some(root),
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(20)),
        )
        .unwrap();
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels).unwrap());
    tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 100, 100));
    // The first child's 20px measured baseline equals its measured height. That equality does not prove it is synthetic:
    // this container owns the first descendant's baseline. The bounded fix must not push the sibling down to y=60.
    // This says nothing about the known, separate placement problem for the container itself.
    assert_eq!(tree.rect(other).unwrap().y, 0);
}

#[test]
fn final_flex_synthetic_baseline_preserves_toolkit_text_baseline() {
    use fusuma_render::{Measure, TextStyle};
    use fusuma_ui::TextRole;
    struct Fake;
    impl Measure for Fake {
        fn measure_text(&self, text: &str, _: &TextStyle) -> Size {
            if text.is_empty() {
                Size::new(0, 0)
            } else {
                Size::new(20, 20)
            }
        }
    }
    let extras: &[usize] = if cfg!(feature = "alloc") {
        &[0, 7, 15]
    } else {
        &[0, 7]
    };
    for shrink in [false, true] {
        for &extra in extras {
            for rtl in [false, true] {
                let mut tree = Tree::<16>::new();
                tree.set_rtl(rtl);
                let root = tree
                    .row(
                        None,
                        Style::new()
                            .width(Length::Fixed(100))
                            .height(Length::Fixed(100))
                            .align(CrossAlign::Baseline),
                    )
                    .unwrap();
                let ratio = tree
                    .spacer(
                        Some(root),
                        Style::new()
                            .width(Length::Fill(1))
                            .height(Length::Content)
                            .basis(if shrink { 160 } else { 0 })
                            .shrink(u8::from(shrink))
                            .aspect(1, 1),
                    )
                    .unwrap();
                let label = tree.label(Some(root), "text", TextRole::Body).unwrap();
                for _ in 0..extra {
                    tree.spacer(
                        Some(root),
                        Style::new()
                            .width(Length::Fixed(0))
                            .height(Length::Fixed(0)),
                    )
                    .unwrap();
                }
                tree.update(&Fake, &Theme::DARK, Rect::new(0, 0, 100, 100));
                let (a, b) = (tree.rect(ratio).unwrap(), tree.rect(label).unwrap());
                // The label's measured 20px text has an explicit 16px baseline; it must meet the spacer's final bottom at 80.
                assert_eq!(
                    [(a.y, a.h), (b.y, b.h)],
                    [(0, 80), (64, 20)],
                    "shrink={shrink}, extra={extra}, rtl={rtl}"
                );
            }
        }
    }
}
