//! Uncaptured Chromium inputs for the intrinsic partial-span grid slice.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_render::{Measure, Rect, Size, TextStyle};
use fusuma_ui::{CrossAlign, Length, Style, Theme, Tree};
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Axis, Track};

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
        cases.push(Case {
            id: (*id).into(),
            fixed: fixed.parse().unwrap(),
            fr1: fr1.parse().unwrap(),
            fr2: fr2.parse().unwrap(),
            width: width.parse().unwrap(),
            gap: gap.parse().unwrap(),
            left: left.parse().unwrap(),
            right: right.parse().unwrap(),
            span,
            last_auto,
        });
    }
    assert!(!cases.is_empty());
    cases
}

#[test]
fn grid_fixture_parser_preserves_track_type_and_span() {
    let cases = parse(
        "partial_weighted\t20\t2\t1\t80\t0\t0\t0\t2\t0\t0\n\
         full_auto_tail\t20\t1\t1\t90\t2\t0\t0\t3\t1\t0\n",
    );
    assert_eq!(cases[0].span, 2);
    assert_eq!(cases[0].tracks()[2], Track::fill(1));
    assert_eq!(cases[1].span, 3);
    assert_eq!(cases[1].tracks()[2], Track::AUTO);
}

#[test]
#[should_panic(expected = "invalid span")]
fn grid_fixture_parser_rejects_out_of_range_span() {
    parse("bad\t20\t1\t1\t60\t0\t0\t0\t4\t0\t0\n");
}

#[test]
#[should_panic(expected = "invalid auto selector")]
fn grid_fixture_parser_rejects_unknown_track_kind() {
    parse("bad\t20\t1\t1\t60\t0\t0\t0\t2\t2\t0\n");
}

#[test]
#[should_panic(expected = "invalid logical selector")]
fn grid_fixture_parser_rejects_unknown_logical_selector() {
    parse("bad\t20\t1\t1\t60\t0\t0\t0\t2\t0\t2\n");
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
    t.update(&Fake, &Theme::DARK, Rect::new(0, 0, 200, 100));
    [root, grid, child]
        .into_iter()
        .map(|id| t.rect(id).unwrap())
        .collect()
}
struct Flat {
    styles: [Plain; 3],
    measured: [Size; 3],
    rects: [Rect; 3],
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
            _ => None,
        }
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        match id {
            0 => Some(1),
            1 => Some(2),
            _ => None,
        }
    }
    fn next_sibling(&self, _: usize) -> Option<usize> {
        None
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
                cols: 3,
                tracks,
                gap: u32::from(c.gap),
                ..Plain::DEFAULT
            },
            Plain {
                width: Length::Fixed(u32::from(c.width)),
                height: Length::Fixed(10),
                span: c.span,
                margin: [u32::from(c.left), 0, u32::from(c.right), 0],
                ..Plain::DEFAULT
            },
        ],
        measured: [Size::default(); 3],
        rects: [Rect::default(); 3],
    };
    layout(&mut t, 0, Rect::new(0, 0, 200, 100));
    t.rects.to_vec()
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
