#![allow(clippy::unwrap_used)]
//! Adaptive labelled stack layout, semantics and settling.
use fusuma_render::Rect;
use fusuma_ui::{Axis, CellMeasure, CrossAlign, Length, NodeId, Style, TextRole, Theme, Tree};
fn build(n: u32, paragraph: bool, rtl: bool) -> (Tree<12>, NodeId, NodeId, NodeId, NodeId, NodeId) {
    let mut t = Tree::<12>::new();
    t.set_rtl(rtl);
    let root = t
        .row(None, Style::new().align(CrossAlign::Stretch))
        .unwrap();
    let s = t
        .spacer(Some(root), Style::new().width(Length::Fixed(n)))
        .unwrap();
    let panel = t
        .column(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let pair = t
        .adaptive_labelled_stack(
            Some(panel),
            Style::new()
                .width(Length::Fill(1))
                .gap(1)
                .align(CrossAlign::Center),
        )
        .unwrap();
    let label = t.label(Some(pair), "Name", TextRole::Caption).unwrap();
    t.set_style(label, Style::new().width(Length::Fixed(8)));
    let editor = if paragraph {
        t.paragraph_static(Some(pair), "abcdefghijklmnopqrst", TextRole::Body)
            .unwrap()
    } else {
        t.text_input(Some(pair), "Ada").unwrap()
    };
    assert!(t.set_labelled_stack(pair, Axis::Row, label, editor));
    let error = t.label(Some(panel), "Error", TextRole::Caption).unwrap();
    if !paragraph {
        assert!(t.set_labelled_stack_error(pair, Some(error)));
    }
    (t, s, pair, label, editor, error)
}
#[test]
fn sibling_resize_agrees_with_fresh_and_preserves_focus_and_relations() {
    let bounds = Rect::new(0, 0, 70, 30);
    let (mut t, s, p, l, e, err) = build(10, false, false);
    t.update(&CellMeasure, &Theme::CELLS, bounds);
    assert!(t.focus(e));
    for n in [55, 53, 54, 10, 69, 70, 10] {
        t.set_style(s, Style::new().width(Length::Fixed(n)));
        t.update(&CellMeasure, &Theme::CELLS, bounds);
        let (mut fresh, _, fp, fl, fe, fer) = build(n, false, false);
        fresh.update(&CellMeasure, &Theme::CELLS, bounds);
        let got = [t.rect(p), t.rect(l), t.rect(e), t.rect(err)];
        let expected = [
            fresh.rect(fp),
            fresh.rect(fl),
            fresh.rect(fe),
            fresh.rect(fer),
        ];
        eprintln!("sibling {n}: {got:?}, fresh {expected:?}");
        assert_eq!(got, expected);
        assert_eq!(t.focused(), Some(e));
        assert_eq!(t.semantic(e).unwrap().accessible_label, "Name");
        assert_eq!(t.semantic(e).unwrap().error_message, Some(err));
        let (pair, label, editor, after) = (
            t.rect(p).unwrap(),
            t.rect(l).unwrap(),
            t.rect(e).unwrap(),
            t.rect(err).unwrap(),
        );
        assert!(after.y >= pair.bottom());
        assert!(label.w <= pair.w && editor.w <= pair.w);
        if pair.w < 17 {
            assert!(editor.y >= label.bottom());
        } else {
            assert_eq!(editor.y, label.y);
        }
    }
}
#[test]
fn width_dependent_paragraph_settles_and_matches_fresh() {
    let bounds = Rect::new(0, 0, 70, 30);
    let (mut t, s, p, l, e, err) = build(10, true, false);
    t.update(&CellMeasure, &Theme::CELLS, bounds);
    for n in [55, 53, 54, 10, 65, 10] {
        t.set_style(s, Style::new().width(Length::Fixed(n)));
        t.update(&CellMeasure, &Theme::CELLS, bounds);
        let (mut fresh, _, fp, fl, fe, fer) = build(n, true, false);
        fresh.update(&CellMeasure, &Theme::CELLS, bounds);
        let got = [t.rect(p), t.rect(l), t.rect(e), t.rect(err)];
        let expected = [
            fresh.rect(fp),
            fresh.rect(fl),
            fresh.rect(fe),
            fresh.rect(fer),
        ];
        eprintln!("paragraph sibling {n}: {got:?} fresh {expected:?}");
        assert_eq!(got, expected);
        let pair = t.rect(p).unwrap();
        let editor = t.rect(e).unwrap();
        let after = t.rect(err).unwrap();
        assert!(pair.bottom() >= editor.bottom() && after.y >= pair.bottom());
        assert_eq!(editor.h, 20u32.div_ceil(editor.w.max(1)));
    }
}
#[test]
fn rtl_preserves_reading_order_without_overflow() {
    let bounds = Rect::new(0, 0, 70, 30);
    let (mut t, s, p, l, e, _) = build(10, false, true);
    t.update(&CellMeasure, &Theme::CELLS, bounds);
    for n in [10, 55, 53] {
        t.set_style(s, Style::new().width(Length::Fixed(n)));
        t.update(&CellMeasure, &Theme::CELLS, bounds);
        let (p, l, e) = (t.rect(p).unwrap(), t.rect(l).unwrap(), t.rect(e).unwrap());
        eprintln!("rtl {n}: {p:?} {l:?} {e:?}");
        assert!(l.w <= p.w && e.w <= p.w);
        if p.w >= 17 {
            assert!(l.x > e.x)
        } else {
            assert!(e.y >= l.bottom())
        }
    }
}
#[test]
fn available_inner_width_not_outer_width_controls_breakpoint() {
    let mut t = Tree::<8>::new();
    let pair = t
        .adaptive_labelled_stack(None, Style::new().width(Length::Fill(1)).padding(2).gap(1))
        .unwrap();
    let label = t.label(Some(pair), "Name", TextRole::Caption).unwrap();
    t.set_style(label, Style::new().width(Length::Fixed(8)));
    let editor = t.text_input(Some(pair), "Ada").unwrap();
    assert!(t.set_labelled_stack(pair, Axis::Row, label, editor));
    for (width, stacked) in [(21, false), (20, true), (21, false)] {
        t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, width, 30));
        let (p, l, e) = (
            t.rect(pair).unwrap(),
            t.rect(label).unwrap(),
            t.rect(editor).unwrap(),
        );
        if stacked {
            assert!(e.y >= l.bottom());
        } else {
            assert_eq!(e.y, l.y);
        }
        assert!(l.x >= p.x + 2 && e.x >= p.x + 2);
        assert!(l.right() <= p.right() - 2 && e.right() <= p.right() - 2);
    }
}
#[test]
fn breakpoint_sum_above_u32_max_stacks_without_overlapping() {
    let mut t = Tree::<8>::new();
    let root = t
        .column(None, Style::new().align(CrossAlign::Stretch))
        .unwrap();
    let pair = t
        .adaptive_labelled_stack(Some(root), Style::new().width(Length::Fill(1)).gap(1))
        .unwrap();
    let label = t.label(Some(pair), "Name", TextRole::Caption).unwrap();
    t.set_style(label, Style::new().width(Length::Fixed(0x8000_0000)));
    let editor = t.text_input(Some(pair), "x").unwrap();
    assert!(t.set_labelled_stack(pair, Axis::Row, label, editor));
    t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, u32::MAX, 20));
    let (l, e) = (t.rect(label).unwrap(), t.rect(editor).unwrap());
    assert!(e.y >= l.bottom());
}

/// No-output renderer: exercises frame clearing, not visual correctness.
struct Null;
impl fusuma_render::Renderer for Null {
    type Error = core::convert::Infallible;
    fn size(&self) -> fusuma_render::Size {
        fusuma_render::Size::new(70, 30)
    }
    fn capabilities(&self) -> fusuma_render::Capabilities {
        Default::default()
    }
    fn save(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
    fn restore(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
    fn clip(&mut self, _: Rect) -> Result<(), Self::Error> {
        Ok(())
    }
    fn translate(&mut self, _: i32, _: i32) -> Result<(), Self::Error> {
        Ok(())
    }
    fn clear(&mut self, _: fusuma_render::Color) -> Result<(), Self::Error> {
        Ok(())
    }
    fn fill_rect(&mut self, _: Rect, _: u32, _: fusuma_render::Color) -> Result<(), Self::Error> {
        Ok(())
    }
    fn stroke_rect(
        &mut self,
        _: Rect,
        _: u32,
        _: u32,
        _: fusuma_render::Color,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn fill_circle(
        &mut self,
        _: fusuma_render::Point,
        _: u32,
        _: fusuma_render::Color,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn fill_path(
        &mut self,
        _: &[fusuma_render::PathCmd],
        _: fusuma_render::Color,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn stroke_path(
        &mut self,
        _: &[fusuma_render::PathCmd],
        _: u32,
        _: fusuma_render::Color,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn draw_text(
        &mut self,
        _: &str,
        _: fusuma_render::Point,
        _: &fusuma_render::TextStyle,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn measure_text(&self, text: &str, _: &fusuma_render::TextStyle) -> fusuma_render::Size {
        fusuma_render::Size::new(text.len() as u32, 1)
    }
    fn draw_image(
        &mut self,
        _: &fusuma_render::Image<'_>,
        _: fusuma_render::Point,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
}
#[test]
fn frame_clears_after_each_resize_and_stays_idle() {
    let (mut t, s, _, _, _, _) = build(10, true, false);
    let bounds = Rect::new(0, 0, 70, 30);
    for n in [10, 55, 53, 10] {
        t.set_style(s, Style::new().width(Length::Fixed(n)));
        t.update(&CellMeasure, &Theme::CELLS, bounds);
        t.paint(&mut Null, &Theme::CELLS).unwrap();
        assert!(!t.needs_frame());
        t.update(&CellMeasure, &Theme::CELLS, bounds);
        assert!(!t.needs_frame());
    }
}
#[cfg(feature = "box-model")]
#[test]
fn margins_participate_in_the_breakpoint_and_stacked_width() {
    let mut t = Tree::<8>::new();
    let pair = t
        .adaptive_labelled_stack(None, Style::new().width(Length::Fill(1)).gap(1))
        .unwrap();
    let label = t.label(Some(pair), "Name", TextRole::Caption).unwrap();
    t.set_style(
        label,
        Style::new()
            .width(Length::Fixed(8))
            .margin_sides(1, 0, 1, 0),
    );
    let editor = t.text_input(Some(pair), "Ada").unwrap();
    t.set_style(editor, Style::new().margin_sides(1, 0, 1, 0));
    assert!(t.set_labelled_stack(pair, Axis::Row, label, editor));
    for (width, stacked) in [(21, false), (20, true), (21, false)] {
        t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, width, 30));
        let (l, e) = (t.rect(label).unwrap(), t.rect(editor).unwrap());
        if stacked {
            assert!(e.y >= l.bottom());
        } else {
            assert_eq!(e.y, l.y);
        }
        assert!(l.x >= 1 && e.x >= 1);
        assert!(l.right() < width as i32 && e.right() < width as i32);
    }
}
