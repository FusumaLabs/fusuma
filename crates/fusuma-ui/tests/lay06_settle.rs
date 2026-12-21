//! LAY-06: nested wrapping under percentage and ratio ancestors after retained changes.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used)]
use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{Length, NodeId, Style, Theme, Tree};
struct Fake;
impl Measure for Fake {
    fn measure_text(&self, _: &str, _: &TextStyle) -> Size {
        Size::new(0, 0)
    }
}
fn ratio_style(width: u32) -> Style {
    Style::new()
        .width(Length::Fixed(width))
        .height(Length::Content)
        .aspect(1, 1)
}
fn percent_style(p: u16) -> Style {
    Style::new().width(Length::PercentBasisPoints(p))
}
fn nested(width: u32, percent: u16) -> (Tree<16>, Vec<NodeId>) {
    let mut t = Tree::<16>::new();
    let root = t
        .column(
            None,
            Style::new()
                .width(Length::Fixed(240))
                .height(Length::Fixed(400)),
        )
        .unwrap();
    let a = t
        .column(Some(root), Style::new().width(Length::Percent(90)))
        .unwrap();
    let b = t.row(Some(a), Style::new().width(Length::Fill(1))).unwrap();
    let c = t
        .column(Some(b), Style::new().width(Length::Fill(1)))
        .unwrap();
    let d = t.column(Some(c), percent_style(percent)).unwrap();
    let ratio = t.column(Some(d), ratio_style(width)).unwrap();
    let flow = t
        .flow(Some(ratio), Style::new().width(Length::Fill(1)))
        .unwrap();
    let mut ids = vec![root, a, b, c, d, ratio, flow];
    for _ in 0..3 {
        ids.push(
            t.spacer(
                Some(flow),
                Style::new()
                    .width(Length::Fixed(40))
                    .height(Length::Fixed(10)),
            )
            .unwrap(),
        );
    }
    ids.push(
        t.spacer(
            Some(d),
            Style::new()
                .width(Length::Fixed(10))
                .height(Length::Fixed(10)),
        )
        .unwrap(),
    );
    (t, ids)
}
fn rects(t: &Tree<16>, ids: &[NodeId]) -> Vec<Rect> {
    ids.iter().map(|&id| t.rect(id).unwrap()).collect()
}
#[test]
fn deep_wrap_percent_ratio_retained_fresh_and_extra_full_pass_agree() {
    let bounds = Rect::new(0, 0, 240, 400);
    let (mut t, ids) = nested(96, 8_000);
    for (width, percent) in [
        (96, 8_000),
        (60, 8_000),
        (110, 6_000),
        (60, 9_000),
        (96, 8_000),
    ] {
        t.set_style(ids[5], ratio_style(width));
        t.set_style(ids[4], percent_style(percent));
        t.update(&Fake, &Theme::DARK, bounds);
        let actual = rects(&t, &ids);
        let expected_percent = (216 * u32::from(percent) + 5_000) / 10_000;
        let expected_flow_height = if width < 80 { 30 } else { 20 };
        assert_eq!(actual[4].w, expected_percent, "percent ancestor");
        assert_eq!(
            (actual[5].w, actual[5].h),
            (width, width),
            "1:1 ratio ancestor"
        );
        assert_eq!(
            (actual[6].w, actual[6].h),
            (width, expected_flow_height),
            "three 40px children wrap"
        );
        eprintln!(
            "UI width={width}, percent={percent}: percent_parent={:?}, ratio={:?}, flow={:?}, children={:?}",
            actual[4],
            actual[5],
            actual[6],
            &actual[7..10]
        );
        let (mut fresh, fresh_ids) = nested(width, percent);
        fresh.update(&Fake, &Theme::DARK, bounds);
        assert_eq!(
            actual,
            rects(&fresh, &fresh_ids),
            "retained vs fresh width={width}, percent={percent}"
        );
        t.invalidate();
        t.update(&Fake, &Theme::DARK, bounds);
        assert_eq!(
            actual,
            rects(&t, &ids),
            "extra full pass width={width}, percent={percent}"
        );
    }
}

fn deep<const N: usize>(
    width: u32,
    percent: u16,
) -> (Tree<N>, Vec<NodeId>, usize, usize, usize, usize) {
    let mut t = Tree::<N>::new();
    let root = t
        .column(
            None,
            Style::new()
                .width(Length::Fixed(240))
                .height(Length::Fixed(400)),
        )
        .unwrap();
    let a = t
        .column(Some(root), Style::new().width(Length::Percent(90)))
        .unwrap();
    let mut ids = vec![root, a];
    let mut parent = a;
    for _ in 0..9 {
        parent = t
            .column(Some(parent), Style::new().width(Length::Fill(1)))
            .unwrap();
        ids.push(parent);
    }
    let pct = ids.len();
    let d = t.column(Some(parent), percent_style(percent)).unwrap();
    ids.push(d);
    let f = ids.len();
    let flow = t
        .flow(Some(d), Style::new().width(Length::Fill(1)))
        .unwrap();
    ids.push(flow);
    let r = ids.len();
    ids.push(t.spacer(Some(flow), ratio_style(width)).unwrap());
    for _ in 0..2 {
        ids.push(
            t.spacer(
                Some(flow),
                Style::new()
                    .width(Length::Fixed(70))
                    .height(Length::Fixed(10)),
            )
            .unwrap(),
        );
    }
    let tail = ids.len();
    ids.push(
        t.spacer(
            Some(d),
            Style::new()
                .width(Length::Fixed(10))
                .height(Length::Fixed(10)),
        )
        .unwrap(),
    );
    (t, ids, pct, f, r, tail)
}
fn check_deep<const N: usize>() {
    let bounds = Rect::new(0, 0, 240, 400);
    let (mut t, ids, pct, flow, ratio, tail) = deep::<N>(96, 8_000);
    for (width, percent, expected_flow) in [
        (96, 8_000, 106),
        (60, 8_000, 70),
        (110, 6_000, 130),
        (60, 9_000, 70),
        (96, 8_000, 106),
    ] {
        t.set_style(ids[ratio], ratio_style(width));
        t.set_style(ids[pct], percent_style(percent));
        t.update(&Fake, &Theme::DARK, bounds);
        let got: Vec<_> = ids.iter().map(|&id| t.rect(id).unwrap()).collect();
        eprintln!(
            "deep UI width={width}, percent={percent}: flow={:?}, ratio={:?}, tail={:?}",
            got[flow], got[ratio], got[tail]
        );
        assert_eq!((got[ratio].w, got[ratio].h), (width, width));
        assert_eq!(got[flow].w, (216 * u32::from(percent) + 5_000) / 10_000);
        assert_eq!(
            got[flow].h, expected_flow,
            "wrap must reflect the final given width"
        );
        assert_eq!(
            got[tail].y,
            got[flow].y + i32::try_from(expected_flow).unwrap(),
            "following sibling moves with the settled flow"
        );
        let (mut fresh, fresh_ids, _, _, _, _) = deep::<N>(width, percent);
        fresh.update(&Fake, &Theme::DARK, bounds);
        let fresh_rects: Vec<_> = fresh_ids
            .iter()
            .map(|&id| fresh.rect(id).unwrap())
            .collect();
        assert_eq!(
            got, fresh_rects,
            "retained vs fresh width={width}, percent={percent}"
        );
        t.invalidate();
        t.update(&Fake, &Theme::DARK, bounds);
        let full: Vec<_> = ids.iter().map(|&id| t.rect(id).unwrap()).collect();
        assert_eq!(
            got, full,
            "extra full pass width={width}, percent={percent}"
        );
    }
}
#[test]
fn width_chain_beyond_eight_with_ratio_leaf_settles_after_edits() {
    check_deep::<32>();
}
#[cfg(feature = "alloc")]
#[test]
fn deep_settling_after_alloc_growth() {
    check_deep::<1>();
}
