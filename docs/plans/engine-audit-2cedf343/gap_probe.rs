//! Diagnostic only: print observed geometry, do not bless discrepancies.
use fusuma_render::Rect;
use fusuma_ui::{Length, SelfAlign, Style, Theme, Tree};
use taffy::prelude as t;
use taffy::prelude::{FromLength as _, TaffyMaxContent as _};
#[test]
fn edges() {
    let screen = sumie::new(8, 8).unwrap();
    for (n, w) in [(16, 168), (16, 160), (1, 120)] {
        let mut a = Tree::<32>::new();
        let root = a
            .row(
                None,
                Style::new()
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(100)),
            )
            .unwrap();
        let mut b = t::TaffyTree::<()>::new();
        let mut x = vec![];
        let mut y = vec![];
        for _ in 0..n {
            let mut s = t::Style {
                flex_shrink: 0.,
                ..Default::default()
            };
            let st = if n == 1 {
                s.size.width = t::Dimension::from_length(40.);
                s.aspect_ratio = Some(1.);
                s.align_self = Some(t::AlignSelf::STRETCH);
                Style::new()
                    .width(Length::Fixed(40))
                    .aspect(1, 1)
                    .align_self(SelfAlign::Stretch)
            } else {
                s.align_self = Some(t::AlignSelf::FLEX_START);
                s.flex_grow = 1.;
                s.flex_basis = t::Dimension::from_length(0.);
                Style::new()
                    .width(Length::Fill(1))
                    .align_self(SelfAlign::Start)
            };
            x.push(a.spacer(Some(root), st).unwrap());
            y.push(b.new_leaf(s).unwrap());
        }
        let r = b
            .new_with_children(
                t::Style {
                    size: t::Size {
                        width: t::Dimension::from_length(w as f32),
                        height: t::Dimension::from_length(100.),
                    },
                    ..Default::default()
                },
                &y,
            )
            .unwrap();
        a.update(&screen, &Theme::CYBERDECK, Rect::new(0, 0, w, 100));
        b.compute_layout(r, t::Size::MAX_CONTENT).unwrap();
        for (i, j) in x.iter().zip(y) {
            let u = a.rect(*i).unwrap();
            let v = b.layout(j).unwrap();
            println!(
                "{w}: {} {} {} vs {} {} {}",
                u.x, u.w, u.h, v.location.x, v.size.width, v.size.height
            );
        }
    }
}
