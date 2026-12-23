//! Uncaptured Chromium inputs for the intrinsic partial-span grid slice.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{CrossAlign, Length, SelfAlign, Style, Theme, Tree};
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Axis, Track};

#[derive(Debug)]
struct Second {
    width: u16,
    left: u8,
    right: u8,
    span: u8,
}
#[derive(Debug)]
struct Case {
    id: String,
    fixed: u16,
    fr1: u16,
    fr2: u16,
    width: u16,
    gap: u8,
    left: u8,
    right: u8,
    span: u8,
    last_auto: bool,
    percent_height: u8,
    intrinsic_height: u8,
    second: Option<Second>,
}
impl Case {
    fn tracks(&self) -> [Track; 3] {
        [
            Track::fixed(self.fixed),
            Track::fill(self.fr1),
            if self.last_auto {
                Track::AUTO
            } else {
                Track::fill(self.fr2)
            },
        ]
    }
}
fn parse(input: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    for line in input.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [
            id,
            fixed,
            fr1,
            fr2,
            width,
            gap,
            left,
            right,
            span,
            last_auto,
            logical,
            percent_height,
            intrinsic_height,
            second_width,
            second_left,
            second_right,
            second_span,
        ] = fields.as_slice()
        else {
            panic!("invalid case: {line}")
        };
        assert!(
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        );
        assert!(!cases.iter().any(|c: &Case| c.id == *id), "duplicate case");
        let span: u8 = span.parse().unwrap();
        assert!((1..=3).contains(&span), "invalid span");
        let last_auto = match *last_auto {
            "0" => false,
            "1" => true,
            _ => panic!("invalid auto selector"),
        };
        // CSS inline-start/end map to physical left/right only in the template's
        // explicit horizontal-tb LTR mode. Do not mirror unsupported RTL here.
        assert!(matches!(*logical, "0" | "1"), "invalid logical selector");
        let percent_height: u8 = percent_height.parse().unwrap();
        let intrinsic_height: u8 = intrinsic_height.parse().unwrap();
        let gap: u8 = gap.parse().unwrap();
        let left: u8 = left.parse().unwrap();
        let right: u8 = right.parse().unwrap();
        assert!(
            (percent_height == 0 && intrinsic_height == 0)
                || (percent_height > 0
                    && percent_height <= 100
                    && intrinsic_height > 0
                    && intrinsic_height <= 100
                    && span == 1
                    && last_auto
                    && gap == 0
                    && left == 0
                    && right == 0
                    && *logical == "0"),
            "invalid auto-row case"
        );
        let second_span: u8 = second_span.parse().unwrap();
        let second_width: u16 = second_width.parse().unwrap();
        let second_left: u8 = second_left.parse().unwrap();
        let second_right: u8 = second_right.parse().unwrap();
        assert!(
            second_width <= 255 && second_span <= 3,
            "invalid second child"
        );
        let second = if second_span == 0 {
            assert_eq!((second_width, second_left, second_right), (0, 0, 0));
            None
        } else {
            assert_eq!(percent_height, 0, "second child cannot be an auto-row leaf");
            Some(Second {
                width: second_width,
                left: second_left,
                right: second_right,
                span: second_span,
            })
        };
        cases.push(Case {
            id: (*id).into(),
            fixed: fixed.parse().unwrap(),
            fr1: fr1.parse().unwrap(),
            fr2: fr2.parse().unwrap(),
            width: width.parse().unwrap(),
            gap,
            left,
            right,
            span,
            last_auto,
            percent_height,
            intrinsic_height,
            second,
        });
    }
    assert!(!cases.is_empty());
    cases
}

#[test]
fn grid_fixture_parser_preserves_track_type_and_span() {
    let cases = parse(
        "partial_weighted\t20\t2\t1\t80\t0\t0\t0\t2\t0\t0\t0\t0\t0\t0\t0\t0\n\
         full_auto_tail\t20\t1\t1\t90\t2\t0\t0\t3\t1\t0\t0\t0\t0\t0\t0\t0\n\
         auto_row\t100\t1\t1\t20\t0\t0\t0\t1\t1\t0\t50\t40\t0\t0\t0\t0\n",
    );
    assert_eq!(cases[0].span, 2);
    assert_eq!(cases[0].tracks()[2], Track::fill(1));
    assert_eq!(cases[1].span, 3);
    assert_eq!(cases[1].tracks()[2], Track::AUTO);
    assert_eq!(
        (cases[2].percent_height, cases[2].intrinsic_height),
        (50, 40)
    );
}

#[test]
fn competing_spans_keep_both_children_and_offset_placement() {
    let cases = parse(
        "offset\t20\t2\t1\t30\t2\t0\t0\t1\t0\t0\t0\t0\t90\t2\t1\t2\n\
         reversed\t20\t2\t1\t90\t2\t2\t1\t2\t0\t0\t0\t0\t30\t0\t0\t1\n",
    );
    for c in &cases {
        let a = toolkit(c);
        let b = generic(c);
        assert_eq!(a, b, "{}: walks must agree", c.id);
        assert_eq!(a.len(), 4, "both contributors are observed");
        assert!(
            a[3].x > a[2].x,
            "the second item must start in a later track"
        );
        assert_eq!(a[2].y, a[3].y, "both items must occupy the same row");
    }
}

#[test]
#[should_panic(expected = "invalid second child")]
fn grid_fixture_parser_rejects_invalid_second_span() {
    parse("bad\t20\t1\t1\t60\t0\t0\t0\t2\t0\t0\t0\t0\t60\t0\t0\t4\n");
}

#[test]
#[should_panic(expected = "invalid span")]
fn grid_fixture_parser_rejects_out_of_range_span() {
    parse("bad\t20\t1\t1\t60\t0\t0\t0\t4\t0\t0\t0\t0\t0\t0\t0\t0\n");
}

#[test]
#[should_panic(expected = "invalid auto selector")]
fn grid_fixture_parser_rejects_unknown_track_kind() {
    parse("bad\t20\t1\t1\t60\t0\t0\t0\t2\t2\t0\t0\t0\t0\t0\t0\t0\n");
}

#[test]
#[should_panic(expected = "invalid logical selector")]
fn grid_fixture_parser_rejects_unknown_logical_selector() {
    parse("bad\t20\t1\t1\t60\t0\t0\t0\t2\t0\t2\t0\t0\t0\t0\t0\t0\n");
}
#[test]
#[should_panic(expected = "invalid auto-row case")]
fn grid_fixture_parser_rejects_missing_intrinsic_child() {
    parse("bad\t100\t1\t1\t20\t0\t0\t0\t1\t1\t0\t50\t0\t0\t0\t0\t0\n");
}
struct Fake;
impl Measure for Fake {
    fn measure_text(&self, _: &str, _: &TextStyle) -> Size {
        Size::default()
    }
}
fn toolkit(c: &Case) -> Vec<Rect> {
    let mut t = Tree::<8>::new();
    let root = t
        .column(
            None,
            Style::new()
                .width(Length::Fixed(200))
                .height(Length::Fixed(100))
                .align(CrossAlign::Start),
        )
        .unwrap();
    if c.percent_height != 0 {
        let grid = t
            .grid_tracks(
                Some(root),
                &[Track::fixed(c.fixed)],
                Style::new()
                    .width(Length::Fixed(u32::from(c.fixed)))
                    .rows(Track::AUTO)
                    .align(CrossAlign::Stretch),
            )
            .unwrap();
        let child = t
            .column(
                Some(grid),
                Style::new()
                    .width(Length::Fixed(u32::from(c.width)))
                    .height(Length::Percent(c.percent_height))
                    .align_self(SelfAlign::Start),
            )
            .unwrap();
        let leaf = t
            .spacer(
                Some(child),
                Style::new()
                    .width(Length::Fixed(10))
                    .height(Length::Fixed(u32::from(c.intrinsic_height))),
            )
            .unwrap();
        t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
        return [root, grid, child, leaf]
            .into_iter()
            .map(|id| t.rect(id).unwrap())
            .collect();
    }
    let grid = t
        .grid_tracks(Some(root), &c.tracks(), Style::new().gap(u32::from(c.gap)))
        .unwrap();
    let child = t
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(u32::from(c.width)))
                .height(Length::Fixed(10))
                .span(c.span)
                .margin_sides(c.left, 0, c.right, 0),
        )
        .unwrap();
    let second = c.second.as_ref().map(|ch| {
        t.spacer(
            Some(grid),
            Style::new()
                .width(Length::Fixed(u32::from(ch.width)))
                .height(Length::Fixed(10))
                .span(ch.span)
                .margin_sides(ch.left, 0, ch.right, 0),
        )
        .unwrap()
    });
    t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
    [root, grid, child]
        .into_iter()
        .chain(second)
        .map(|id| t.rect(id).unwrap())
        .collect()
}
struct Flat {
    styles: [Plain; 4],
    measured: [Size; 4],
    rects: [Rect; 4],
    has_leaf: bool,
    has_second: bool,
}
impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        match id {
            1 => Some(0),
            2 => Some(1),
            3 if self.has_leaf => Some(2),
            3 if self.has_second => Some(1),
            _ => None,
        }
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        match id {
            0 => Some(1),
            1 => Some(2),
            2 if self.has_leaf => Some(3),
            _ => None,
        }
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id == 2 && self.has_second).then_some(3)
    }
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, s: Size) {
        self.measured[id] = s;
    }
    fn rect(&self, id: usize) -> Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, r: Rect) {
        self.rects[id] = r;
    }
}
fn generic(c: &Case) -> Vec<Rect> {
    let mut tracks = [Track::EQUAL; 8];
    tracks[..3].copy_from_slice(&c.tracks());
    let has_leaf = c.percent_height != 0;
    let mut t = Flat {
        styles: [
            Plain {
                axis: Axis::Column,
                width: Length::Fixed(200),
                height: Length::Fixed(100),
                align: CrossAlign::Start,
                ..Plain::DEFAULT
            },
            Plain {
                wrap: true,
                cols: if has_leaf { 1 } else { 3 },
                tracks,
                width: if has_leaf {
                    Length::Fixed(u32::from(c.fixed))
                } else {
                    Length::Content
                },
                rows: Track::AUTO,
                align: if has_leaf {
                    CrossAlign::Stretch
                } else {
                    Plain::DEFAULT.align
                },
                gap: u32::from(c.gap),
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(u32::from(c.width)),
                height: if has_leaf {
                    Length::Percent(c.percent_height)
                } else {
                    Length::Fixed(10)
                },
                align_self: if has_leaf {
                    SelfAlign::Start
                } else {
                    Plain::DEFAULT.align_self
                },
                axis: Axis::Column,
                span: c.span,
                margin: [u32::from(c.left), 0, u32::from(c.right), 0],
                ..Plain::DEFAULT
            },
            if let Some(ch) = &c.second {
                Plain {
                    width: Length::Fixed(u32::from(ch.width)),
                    height: Length::Fixed(10),
                    span: ch.span,
                    margin: [u32::from(ch.left), 0, u32::from(ch.right), 0],
                    ..Plain::DEFAULT
                }
            } else {
                Plain {
                    width: Length::Fixed(10),
                    height: Length::Fixed(u32::from(c.intrinsic_height)),
                    ..Plain::DEFAULT
                }
            },
        ],
        measured: [Size::default(); 4],
        rects: [Rect::default(); 4],
        has_leaf,
        has_second: c.second.is_some(),
    };
    layout(&mut t, 0, Rect::new(0, 0, 200, 100));
    t.rects[..if has_leaf || c.second.is_some() { 4 } else { 3 }].to_vec()
}
#[test]
fn auto_row_percent_case_has_intrinsic_content_and_exact_walk_parity() {
    let c = parse("auto_row\t100\t1\t1\t20\t0\t0\t0\t1\t1\t0\t50\t40\t0\t0\t0\t0\n");
    let toolkit = toolkit(&c[0]);
    let generic = generic(&c[0]);
    assert_eq!(toolkit, generic, "both walks must agree exactly");
    assert_eq!(toolkit.len(), 4);
    assert_eq!(toolkit[1].h, 40, "auto row must see intrinsic content");
    assert_eq!(toolkit[2].h, 20, "percentage resolves against sized row");
    assert_eq!(toolkit[3].h, 40, "in-flow child remains non-shrinking");
}
fn output(cases: &[Case], which: fn(&Case) -> Vec<Rect>) -> String {
    let items = cases
        .iter()
        .map(|c| {
            let rects = which(c)
                .iter()
                .map(|r| format!("[{},{},{},{}]", r.x, r.y, r.w, r.h))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{\"id\":\"{}\",\"rects\":[{}]}}", c.id, rects)
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{{\"schema\":1,\"cases\":[{items}]}}")
}
#[test]
#[ignore = "external browser fixture: LAYOUT_BROWSER_CASES and LAYOUT_BROWSER_WALKS required"]
fn browser_grid_fixture_walks() {
    let input =
        std::fs::read_to_string(std::env::var("LAYOUT_BROWSER_CASES").expect("case TSV path"))
            .unwrap();
    let out = std::env::var("LAYOUT_BROWSER_WALKS").expect("walk output path");
    let cases = parse(&input);
    let escaped = input
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    let mode = if cfg!(feature = "alloc") {
        "box-model,alloc"
    } else {
        "box-model"
    };
    let result = format!(
        "{{\"feature_mode\":\"{mode}\",\"cases_tsv\":\"{escaped}\",\"toolkit\":{},\"tsubo\":{}}}\n",
        output(&cases, toolkit),
        output(&cases, generic)
    );
    std::fs::write(out, result).unwrap();
}
