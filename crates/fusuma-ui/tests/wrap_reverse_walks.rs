//! Direct comparison with the generic Tsubo tree walk.
use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{Length, Style, Theme, Tree};
use tsubo::tree::{Nodes, Style as GenericStyle};

struct MeasureOnly;
impl Measure for MeasureOnly {
    fn measure_text(&self, _: &str, _: &TextStyle) -> Size {
        Size::new(0, 0)
    }
}
struct Three {
    style: [GenericStyle; 3],
    measured: [Size; 3],
    rect: [Rect; 3],
}
impl Nodes for Three {
    type Id = usize;
    fn style(&self, id: usize) -> GenericStyle {
        self.style[id]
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

#[test]
fn generic_and_toolkit_agree_for_both_wrap_axes() {
    for (column, reverse, capped) in [
        (false, false, false),
        (false, true, false),
        (true, false, false),
        (true, true, false),
        #[cfg(feature = "box-model")]
        (true, false, true),
        #[cfg(feature = "box-model")]
        (true, true, true),
    ] {
        let (w, h): (u16, u16) = if column { (100, 50) } else { (50, 100) };
        let (a, b) = if column {
            ((10, 30), (20, 40))
        } else {
            ((30, 10), (40, 20))
        };
        let style = |w, h| {
            Style::new()
                .width(Length::Fixed(w))
                .height(Length::Fixed(h))
        };
        let mut tree = Tree::<8>::new();
        let root_style = style(u32::from(w), u32::from(h)).gap(7);
        #[cfg(feature = "box-model")]
        let root_style = if capped {
            root_style.height(Length::Content).max_size(w, h)
        } else {
            root_style
        };
        let flow = if column {
            tree.column_flow(None, root_style)
        } else {
            tree.flow(None, root_style)
        }
        .unwrap();
        let first = tree.spacer(Some(flow), style(a.0, a.1)).unwrap();
        let second = tree.spacer(Some(flow), style(b.0, b.1)).unwrap();
        tree.set_wrap_reverse(flow, reverse);
        let (w, h) = (u32::from(w), u32::from(h));
        let bounds = Rect::new(3, 5, w, h);
        tree.update(&MeasureOnly, &Theme::default(), bounds);
        let mut generic = Three {
            style: [
                GenericStyle {
                    width: Length::Fixed(w),
                    height: if capped {
                        Length::Content
                    } else {
                        Length::Fixed(h)
                    },
                    max: if capped {
                        Size::new(w, h)
                    } else {
                        GenericStyle::DEFAULT.max
                    },
                    wrap: true,
                    column_wrap: column,
                    wrap_reverse: reverse,
                    gap: 7,
                    ..GenericStyle::DEFAULT
                },
                GenericStyle {
                    width: Length::Fixed(a.0),
                    height: Length::Fixed(a.1),
                    ..GenericStyle::DEFAULT
                },
                GenericStyle {
                    width: Length::Fixed(b.0),
                    height: Length::Fixed(b.1),
                    ..GenericStyle::DEFAULT
                },
            ],
            measured: [Size::new(0, 0); 3],
            rect: [Rect::new(0, 0, 0, 0); 3],
        };
        tsubo::tree::layout(&mut generic, 0, bounds);
        assert_eq!(
            tree.rect(first),
            Some(generic.rect[1]),
            "column={column} reverse={reverse}"
        );
        assert_eq!(
            tree.rect(second),
            Some(generic.rect[2]),
            "column={column} reverse={reverse}"
        );
    }
}

/// Both walks resolve a definite wrapped column height, including retained resizes.
#[test]
fn column_wrap_percent_height_fixed_parent_parity_on_resize() {
    let root_style = |h| {
        Style::new()
            .width(Length::Fixed(100))
            .height(Length::Fixed(h))
    };
    let child_style = || {
        Style::new()
            .width(Length::Fixed(20))
            .height(Length::Percent(50))
    };
    let mut toolkit = Tree::<8>::new();
    let root = toolkit.column_flow(None, root_style(100)).unwrap();
    let a = toolkit.spacer(Some(root), child_style()).unwrap();
    let b = toolkit.spacer(Some(root), child_style()).unwrap();
    let mut generic = Three {
        style: [
            GenericStyle {
                wrap: true,
                column_wrap: true,
                width: Length::Fixed(100),
                height: Length::Fixed(100),
                ..GenericStyle::DEFAULT
            },
            GenericStyle {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..GenericStyle::DEFAULT
            },
            GenericStyle {
                width: Length::Fixed(20),
                height: Length::Percent(50),
                ..GenericStyle::DEFAULT
            },
        ],
        measured: [Size::new(0, 0); 3],
        rect: [Rect::new(0, 0, 0, 0); 3],
    };
    for h in [100, 101, 100, 101, 80, 120] {
        let bounds = Rect::new(0, 0, 100, h);
        toolkit.set_style(root, root_style(h));
        toolkit.update(&MeasureOnly, &Theme::default(), bounds);
        generic.style[0].height = Length::Fixed(h);
        tsubo::tree::layout(&mut generic, 0, bounds);
        for (id, index) in [(a, 1), (b, 2)] {
            assert_eq!(toolkit.rect(id), Some(generic.rect[index]), "height={h}");
            assert_eq!(
                generic.rect[index],
                Rect::new(
                    0,
                    if index == 1 { 0 } else { h.div_ceil(2) as i32 },
                    20,
                    if index == 1 { h.div_ceil(2) } else { h / 2 }
                )
            );
        }
        let mut fresh = Tree::<8>::new();
        let r = fresh.column_flow(None, root_style(h)).unwrap();
        let x = fresh.spacer(Some(r), child_style()).unwrap();
        let y = fresh.spacer(Some(r), child_style()).unwrap();
        fresh.update(&MeasureOnly, &Theme::default(), bounds);
        assert_eq!(
            (toolkit.rect(a), toolkit.rect(b)),
            (fresh.rect(x), fresh.rect(y))
        );
    }
}
