//! Allocation and first-layout phases for the matching retained flex fixtures.
use super::*;
use allocation_counter::{AllocationInfo, measure};
use std::{fmt::Write as _, hint::black_box, time::Instant};
use taffy::prelude as t;
use taffy::prelude::{FromLength as _, TaffyMaxContent as _};

struct OracleInput {
    leaves: Vec<t::Style>,
    flow: t::Style,
    viewport: t::Style,
}
struct OracleTree {
    tree: t::TaffyTree<()>,
    viewport: t::NodeId,
    flow: t::NodeId,
    leaves: Vec<t::NodeId>,
}
fn oracle_input(f: &FlexFixture) -> OracleInput {
    let mut flow = f.oracle.style(f.root).unwrap().clone();
    flow.flex_shrink = 0.0;
    OracleInput {
        leaves: f
            .children
            .iter()
            .map(|&id| f.oracle.style(id).unwrap().clone())
            .collect(),
        flow,
        viewport: t::Style {
            size: t::Size {
                width: t::Dimension::from_length(400.0),
                height: t::Dimension::from_length(300.0),
            },
            flex_direction: t::FlexDirection::Column,
            align_items: t::AlignItems::START,
            ..Default::default()
        },
    }
}
fn build_oracle(input: &OracleInput) -> OracleTree {
    let mut tree = t::TaffyTree::new();
    let leaves: Vec<_> = input
        .leaves
        .iter()
        .map(|style| tree.new_leaf(style.clone()).unwrap())
        .collect();
    let flow = tree.new_with_children(input.flow.clone(), &leaves).unwrap();
    let viewport = tree
        .new_with_children(input.viewport.clone(), &[flow])
        .unwrap();
    OracleTree {
        tree,
        viewport,
        flow,
        leaves,
    }
}
fn oracle_layout(tree: &mut OracleTree) {
    tree.tree
        .compute_layout(tree.viewport, t::Size::MAX_CONTENT)
        .unwrap();
}
fn oracle_rects(tree: &OracleTree) -> Vec<Rect> {
    std::iter::once(tree.viewport)
        .chain(std::iter::once(tree.flow))
        .chain(tree.leaves.iter().copied())
        .map(|id| lay04_checked_taffy_rect(tree.tree.unrounded_layout(id)))
        .collect()
}
fn flat_rects(tree: &BenchFlat) -> Vec<Rect> {
    tree.flat
        .rect
        .iter()
        .map(|r| Rect::new(r.x, r.y, r.w, r.h))
        .collect()
}
fn toolkit_rects(tree: &Tree<64>, ids: &[NodeId]) -> Vec<Rect> {
    ids.iter().map(|&id| tree.rect(id).unwrap()).collect()
}
fn build_standalone(specs: &[Spec]) -> BenchFlat {
    BenchFlat {
        flat: build_flat(specs, false, 128),
        dirty: vec![tsubo::tree::Dirty::ALL; specs.len()],
    }
}
fn edit_spec(fixture: &FlexFixture, dimension: &str, value: u32) -> Spec {
    let mut flow = fixture.specs[1];
    if dimension == "height" {
        flow.height = Length::Fixed(value);
    } else {
        assert_eq!(dimension, "width");
        flow.width = Length::Fixed(value);
    }
    flow
}
fn edit_flat(tree: &mut BenchFlat, dimension: &str, value: u32) {
    if dimension == "height" {
        tree.flat.style[1].height = Length::Fixed(value);
    } else {
        tree.flat.style[1].width = Length::Fixed(value);
    }
    tsubo::tree::mark(tree, 1);
}
fn edit_oracle(tree: &mut OracleTree, style: &mut t::Style, dimension: &str, value: u32) {
    if dimension == "height" {
        style.size.height = t::Dimension::from_length(value as f32);
    } else {
        style.size.width = t::Dimension::from_length(value as f32);
    }
    tree.tree.set_style(tree.flow, style.clone()).unwrap();
}
fn alloc_json(a: AllocationInfo) -> String {
    format!(
        "{{\"calls\":{},\"bytes\":{},\"peak_calls\":{},\"peak_bytes\":{}}}",
        a.count_total, a.bytes_total, a.count_max, a.bytes_max
    )
}

#[test]
fn allocation_counter_detects_real_allocation_and_empty_scope() {
    let empty = measure(|| black_box(()));
    assert_eq!((empty.count_total, empty.bytes_total), (0, 0));
    let allocated = measure(|| {
        black_box(Box::new(42_u64));
    });
    assert!(
        allocated.count_total >= 1 && allocated.bytes_total >= 8,
        "{allocated:?}"
    );
}

#[test]
fn oracle_rects_reject_unrounded_fractional_geometry() {
    let mut fractional = build_oracle(&oracle_input(&flex_fixture("fractional-column-half")));
    oracle_layout(&mut fractional);
    assert!(std::panic::catch_unwind(|| oracle_rects(&fractional)).is_err());

    let mut integral = build_oracle(&oracle_input(&flex_fixture("fractional-column-wrap")));
    oracle_layout(&mut integral);
    assert_eq!(oracle_rects(&integral).len(), 3);
}

#[test]
fn full_construction_and_edits_match_known_geometry() {
    let mut fixture = flex_fixture("row-wrap-flex-grow");
    let mut later = fixture.oracle.style(fixture.root).unwrap().clone();
    later.size.width = t::Dimension::from_length(120.0);
    fixture.oracle.set_style(fixture.root, later).unwrap();
    let reference = [
        vec![
            Rect::new(0, 0, 400, 300),
            Rect::new(0, 0, 100, 20),
            Rect::new(0, 0, 50, 10),
            Rect::new(50, 0, 50, 10),
            Rect::new(0, 10, 100, 10),
        ],
        vec![
            Rect::new(0, 0, 400, 300),
            Rect::new(0, 0, 120, 10),
            Rect::new(0, 0, 40, 10),
            Rect::new(40, 0, 40, 10),
            Rect::new(80, 0, 40, 10),
        ],
    ];
    let mut built = None;
    let setup = measure(|| {
        built = Some(build_standalone(&fixture.specs));
    });
    assert!(
        setup.count_total > 0 && setup.bytes_total > 0,
        "harness construction must be counted"
    );
    let mut tree = built.unwrap();
    let first = measure(|| layout(&mut tree, 0, Rect::new(0, 0, SCREEN.0, SCREEN.1)));
    assert_eq!(
        (first.count_total, first.bytes_total),
        (0, 0),
        "first layout should not allocate in this caller-owned flex fixture"
    );
    assert_eq!(flat_rects(&tree), reference[0]);
    let result = sample(&fixture, "width", [100, 120], &reference);
    for key in [
        "\"setup_ns\"",
        "\"first_layout_ns\"",
        "\"setup_alloc\"",
        "\"first_layout_alloc\"",
        "\"retained_edit_alloc\"",
    ] {
        assert_eq!(result.matches(key).count(), 3, "missing phase {key}");
    }
}

/// Inputs and exact references were built outside the measured regions. Timing and allocation
/// passes are separate, and the engine trees remain alive until after both measured phases.
pub(super) fn sample(
    fixture: &FlexFixture,
    dimension: &str,
    values: [u32; 2],
    reference: &[Vec<Rect>; 2],
) -> String {
    let mut input = oracle_input(fixture);
    if dimension == "height" {
        input.flow.size.height = t::Dimension::from_length(values[0] as f32);
    } else {
        assert_eq!(dimension, "width");
        input.flow.size.width = t::Dimension::from_length(values[0] as f32);
    }
    let bounds = Rect::new(0, 0, SCREEN.0, SCREEN.1);
    let mut pixels = [0u16; 1];
    let screen = Embedded::new(Frame::new(1, 1, &mut pixels[..]).unwrap());
    let mut result = String::new();
    result.push_str("{\"iterations_per_sample\":100,\"engines\":{");
    for (engine, name) in ["toolkit", "standalone", "taffy"].into_iter().enumerate() {
        // Separately count one complete setup, one first layout, and one retained edit.
        let (setup_alloc, layout_alloc, edit_alloc) = match engine {
            0 => {
                let mut built = None;
                let setup = measure(|| {
                    built = Some(build_toolkit(&fixture.specs));
                });
                let (mut tree, ids) = built.unwrap();
                let first = measure(|| tree.update(&screen, &Theme::CYBERDECK, bounds));
                assert_eq!(toolkit_rects(&tree, &ids), reference[0]);
                let edited = ui_style(&edit_spec(fixture, dimension, values[1]));
                let edit = measure(|| {
                    tree.set_style(ids[1], edited);
                    tree.update(&screen, &Theme::CYBERDECK, bounds);
                });
                assert_eq!(toolkit_rects(&tree, &ids), reference[1]);
                (setup, first, edit)
            }
            1 => {
                let mut built = None;
                let setup = measure(|| {
                    built = Some(build_standalone(&fixture.specs));
                });
                let mut tree = built.unwrap();
                let first = measure(|| layout(&mut tree, 0, bounds));
                assert_eq!(flat_rects(&tree), reference[0]);
                let edit = measure(|| {
                    edit_flat(&mut tree, dimension, values[1]);
                    layout(&mut tree, 0, bounds);
                });
                assert_eq!(flat_rects(&tree), reference[1]);
                (setup, first, edit)
            }
            2 => {
                let mut built = None;
                let setup = measure(|| {
                    built = Some(build_oracle(&input));
                });
                let mut tree = built.unwrap();
                let first = measure(|| oracle_layout(&mut tree));
                assert_eq!(oracle_rects(&tree), reference[0]);
                let mut style = tree.tree.style(tree.flow).unwrap().clone();
                let edit = measure(|| {
                    edit_oracle(&mut tree, &mut style, dimension, values[1]);
                    oracle_layout(&mut tree);
                });
                assert_eq!(oracle_rects(&tree), reference[1]);
                (setup, first, edit)
            }
            _ => unreachable!(),
        };
        let mut setup_ns = [0u128; 7];
        let mut layout_ns = [0u128; 7];
        for sample in 0..7 {
            let (mut setup_sum, mut layout_sum) = (0u128, 0u128);
            for _ in 0..100 {
                match engine {
                    0 => {
                        let start = Instant::now();
                        let (mut tree, ids) = build_toolkit(&fixture.specs);
                        setup_sum += start.elapsed().as_nanos();
                        let start = Instant::now();
                        tree.update(&screen, &Theme::CYBERDECK, bounds);
                        layout_sum += start.elapsed().as_nanos();
                        assert_eq!(toolkit_rects(&tree, &ids), reference[0]);
                        black_box(&tree);
                    }
                    1 => {
                        let start = Instant::now();
                        let mut tree = build_standalone(&fixture.specs);
                        setup_sum += start.elapsed().as_nanos();
                        let start = Instant::now();
                        layout(&mut tree, 0, bounds);
                        layout_sum += start.elapsed().as_nanos();
                        assert_eq!(flat_rects(&tree), reference[0]);
                        black_box(&tree);
                    }
                    2 => {
                        let start = Instant::now();
                        let mut tree = build_oracle(&input);
                        setup_sum += start.elapsed().as_nanos();
                        let start = Instant::now();
                        oracle_layout(&mut tree);
                        layout_sum += start.elapsed().as_nanos();
                        assert_eq!(oracle_rects(&tree), reference[0]);
                        black_box(&tree);
                    }
                    _ => unreachable!(),
                }
            }
            setup_ns[sample] = setup_sum / 100;
            layout_ns[sample] = layout_sum / 100;
        }
        if engine != 0 {
            result.push(',');
        }
        write!(result, "\"{name}\":{{\"setup_ns\":{:?},\"first_layout_ns\":{:?},\"setup_alloc\":{},\"first_layout_alloc\":{},\"retained_edit_alloc\":{}}}", setup_ns, layout_ns, alloc_json(setup_alloc), alloc_json(layout_alloc), alloc_json(edit_alloc)).unwrap();
    }
    result.push_str("}}");
    result
}
