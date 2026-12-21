//! Chromium-oracle fixture output. The Python driver generates the case file from its checked-in manifest.
#![cfg(feature = "box-model")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Length, Style, Theme, Tree};
use sumie::{Embedded, Frame};
use tsubo::tree::{Nodes, Style as Plain, layout};
use tsubo::{Axis, Size};

#[derive(Debug)]
struct Child {
    width: Length,
    height: u32,
    grow: u16,
    basis: u16,
    shrink: u8,
}
#[derive(Debug)]
struct Case {
    id: String,
    width: u32,
    height: u32,
    wrap: bool,
    gap: u32,
    children: Vec<Child>,
}

fn parse(input: &str) -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    let mut open = false;
    for line in input.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        match fields.as_slice() {
            ["case", id, w, h, wrap, gap] if !open => {
                assert!(
                    id.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                );
                cases.push(Case {
                    id: (*id).into(),
                    width: w.parse().unwrap(),
                    height: h.parse().unwrap(),
                    wrap: match *wrap {
                        "0" => false,
                        "1" => true,
                        _ => panic!("wrap"),
                    },
                    gap: gap.parse().unwrap(),
                    children: Vec::new(),
                });
                open = true;
            }
            ["child", width, h, grow, basis, shrink] if open => {
                let (unit, number) = width.split_once(':').unwrap();
                let n: u16 = number.parse().unwrap();
                let width = match unit {
                    "px" => Length::Fixed(u32::from(n)),
                    "pc" => Length::PercentBasisPoints(n),
                    _ => panic!("width"),
                };
                cases.last_mut().unwrap().children.push(Child {
                    width,
                    height: h.parse().unwrap(),
                    grow: grow.parse().unwrap(),
                    basis: basis.parse().unwrap(),
                    shrink: shrink.parse().unwrap(),
                });
            }
            ["end"] if open => open = false,
            _ => panic!("invalid fixture line: {line}"),
        }
    }
    assert!(!open && !cases.is_empty());
    cases
}

fn toolkit(case: &Case) -> Vec<Rect> {
    let mut tree = Tree::<20>::new();
    let root_style = Style::new()
        .width(Length::Fixed(case.width))
        .height(Length::Fixed(case.height))
        .gap(case.gap)
        .align(CrossAlign::Start);
    let root = if case.wrap {
        tree.flow(None, root_style)
    } else {
        tree.row(None, root_style)
    }
    .unwrap();
    let mut ids = vec![root];
    for child in &case.children {
        let width = if child.grow > 0 {
            Length::Fill(child.grow)
        } else {
            child.width
        };
        let style = Style::new()
            .width(width)
            .height(Length::Fixed(child.height))
            .basis(child.basis)
            .shrink(child.shrink);
        ids.push(tree.spacer(Some(root), style).unwrap());
    }
    let mut pixel = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixel).unwrap());
    tree.update(
        &screen,
        &Theme::DARK,
        Rect::new(0, 0, case.width, case.height),
    );
    ids.into_iter().map(|id| tree.rect(id).unwrap()).collect()
}

struct Flat {
    styles: Vec<Plain>,
    measured: Vec<Size>,
    rects: Vec<tsubo::Rect>,
}
impl Nodes for Flat {
    type Id = usize;
    fn style(&self, id: usize) -> Plain {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        (id != 0).then_some(0)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id == 0 && self.styles.len() > 1).then_some(1)
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id != 0 && id + 1 < self.styles.len()).then_some(id + 1)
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
fn standalone(case: &Case) -> Vec<Rect> {
    let mut styles = vec![Plain {
        width: Length::Fixed(case.width),
        height: Length::Fixed(case.height),
        axis: Axis::Row,
        wrap: case.wrap,
        gap: case.gap,
        ..Plain::DEFAULT
    }];
    for child in &case.children {
        styles.push(Plain {
            width: if child.grow > 0 {
                Length::Fill(child.grow)
            } else {
                child.width
            },
            height: Length::Fixed(child.height),
            basis: u32::from(child.basis),
            shrink: u32::from(child.shrink),
            ..Plain::DEFAULT
        });
    }
    let n = styles.len();
    let mut tree = Flat {
        styles,
        measured: vec![Size::default(); n],
        rects: vec![tsubo::Rect::default(); n],
    };
    layout(
        &mut tree,
        0,
        tsubo::Rect::new(0, 0, case.width, case.height),
    );
    tree.rects
        .into_iter()
        .map(|r| Rect::new(r.x, r.y, r.w, r.h))
        .collect()
}
fn output(cases: &[Case], which: fn(&Case) -> Vec<Rect>) -> String {
    let items = cases
        .iter()
        .map(|case| {
            let rects = which(case)
                .iter()
                .map(|r| format!("[{},{},{},{}]", r.x, r.y, r.w, r.h))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{\"id\":\"{}\",\"rects\":[{}]}}", case.id, rects)
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("{{\"schema\":1,\"cases\":[{items}]}}")
}

/// Exact integer cases independently described and present in the preserved Chrome 154 capture.
/// Run under both `box-model` and `box-model,alloc`; do not infer coverage of unlisted cases.
#[test]
fn regression_q10_captured_integer_cases_replay_in_both_walks() {
    let child = |width, height| Child {
        width: Length::Fixed(width),
        height,
        grow: 0,
        basis: 0,
        shrink: 0,
    };
    let cases = [
        (
            Case {
                id: "percent_12_5".into(),
                width: 200,
                height: 80,
                wrap: false,
                gap: 0,
                children: vec![
                    Child {
                        width: Length::PercentBasisPoints(1250),
                        height: 20,
                        grow: 0,
                        basis: 0,
                        shrink: 0,
                    },
                    Child {
                        width: Length::PercentBasisPoints(2500),
                        height: 20,
                        grow: 0,
                        basis: 0,
                        shrink: 0,
                    },
                ],
            },
            vec![
                Rect::new(0, 0, 200, 80),
                Rect::new(0, 0, 25, 20),
                Rect::new(25, 0, 50, 20),
            ],
        ),
        (
            Case {
                id: "row_fixed".into(),
                width: 200,
                height: 60,
                wrap: false,
                gap: 3,
                children: vec![child(30, 20), child(40, 20), child(50, 20)],
            },
            vec![
                Rect::new(0, 0, 200, 60),
                Rect::new(0, 0, 30, 20),
                Rect::new(33, 0, 40, 20),
                Rect::new(76, 0, 50, 20),
            ],
        ),
        (
            Case {
                id: "wrap_fixed".into(),
                width: 100,
                height: 100,
                wrap: true,
                gap: 0,
                children: vec![child(40, 20), child(40, 20), child(40, 20)],
            },
            vec![
                Rect::new(0, 0, 100, 100),
                Rect::new(0, 0, 40, 20),
                Rect::new(40, 0, 40, 20),
                Rect::new(0, 20, 40, 20),
            ],
        ),
        (
            Case {
                id: "wrap_gap".into(),
                width: 100,
                height: 100,
                wrap: true,
                gap: 4,
                children: vec![child(45, 20), child(45, 20), child(45, 20)],
            },
            vec![
                Rect::new(0, 0, 100, 100),
                Rect::new(0, 0, 45, 20),
                Rect::new(49, 0, 45, 20),
                Rect::new(0, 24, 45, 20),
            ],
        ),
    ];
    for (case, expected) in cases {
        assert_eq!(toolkit(&case), expected, "{}: toolkit", case.id);
        assert_eq!(standalone(&case), expected, "{}: standalone", case.id);
    }
}

/// These expected rectangles follow integer flex arithmetic, not a browser capture.
/// The separate expanded fixture still needs an independent Chromium run.
#[test]
fn regression_q10_wrap_exact_fit_and_one_pixel_over_in_both_walks() {
    for (id, second, x, y) in [("exact_fit", 48, 52, 0), ("one_pixel_over", 49, 0, 24)] {
        let child = |width| Child {
            width: Length::Fixed(width),
            height: 20,
            grow: 0,
            basis: 0,
            shrink: 0,
        };
        let case = Case {
            id: id.into(),
            width: 100,
            height: 100,
            wrap: true,
            gap: 4,
            children: vec![child(48), child(second)],
        };
        let expected = vec![
            Rect::new(0, 0, 100, 100),
            Rect::new(0, 0, 48, 20),
            Rect::new(x, y, second, 20),
        ];
        assert_eq!(toolkit(&case), expected, "{id}: toolkit");
        assert_eq!(standalone(&case), expected, "{id}: standalone");
    }
}

/// Exact Fusuma whole-pixel expectations, independently calculated from the specified
/// 200px parent and nearest-pixel/half-up policy. These are not Chromium rectangles.
/// Both the original 0.01%/99.99% cases and the new half-pixel cases are uncaptured.
#[test]
fn regression_q10_fractional_percent_edges_in_both_walks() {
    // 0.02 -> 0; 199.98 -> 200; 0.48 -> 0; 0.50 -> 1.
    // The following fixed sibling checks that rounding also advances the next child's x.
    for (id, basis_points, has_sibling, width) in [
        ("percent_0_01", 1, true, 0),
        ("percent_99_99", 9_999, false, 200),
        ("percent_half_down", 24, true, 0),
        ("percent_half_up", 25, true, 1),
    ] {
        let mut children = vec![Child {
            width: Length::PercentBasisPoints(basis_points),
            height: 20,
            grow: 0,
            basis: 0,
            shrink: 0,
        }];
        let mut expected = vec![Rect::new(0, 0, 200, 60), Rect::new(0, 0, width, 20)];
        if has_sibling {
            children.push(Child {
                width: Length::Fixed(50),
                height: 20,
                grow: 0,
                basis: 0,
                shrink: 0,
            });
            expected.push(Rect::new(i32::try_from(width).unwrap(), 0, 50, 20));
        }
        let case = Case {
            id: id.into(),
            width: 200,
            height: 60,
            wrap: false,
            gap: 0,
            children,
        };
        assert_eq!(toolkit(&case), expected, "{id}: toolkit");
        assert_eq!(standalone(&case), expected, "{id}: standalone");
    }
}

#[test]
#[ignore = "external browser fixture: LAYOUT_BROWSER_CASES and LAYOUT_BROWSER_WALKS required"]
fn browser_fixture_walks() {
    let input = std::env::var("LAYOUT_BROWSER_CASES").expect("case TSV path");
    let out = std::env::var("LAYOUT_BROWSER_WALKS").expect("walk output path");
    let input = std::fs::read_to_string(input).unwrap();
    let cases = parse(&input);
    // The generator only emits this ASCII TSV grammar. Preserving its exact bytes lets the
    // comparison reject a stale or unrelated input, not just a matching set of case names.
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
        output(&cases, standalone)
    );
    std::fs::write(out, result).unwrap();
}
