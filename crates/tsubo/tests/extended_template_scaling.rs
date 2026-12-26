//! Opt-in scaling probe for caller-owned extended templates. This is not a timing gate.
#![allow(clippy::unwrap_used)]

use std::hint::black_box;
use std::time::Instant;
use tsubo::extended_grid::{BatchError, Scratch, Track};
use tsubo::tree::{
    ExtendedIndexSlot, ExtendedLayoutError, ExtendedTemplate, ExtendedTracks, ExtendedWorkspace,
    Nodes, Style, layout_extended_many, layout_extended_many_indexed,
};
use tsubo::{Length, Rect, Size};

struct Fixture {
    root_children: usize,
    templates: usize,
    measured: Vec<Size>,
    rects: Vec<Rect>,
}

impl Fixture {
    fn first_grid(&self) -> usize {
        self.root_children - self.templates + 1
    }
}

impl Nodes for Fixture {
    type Id = usize;

    fn style(&self, id: usize) -> Style {
        Style {
            width: if id > self.root_children {
                Length::Content
            } else {
                Length::Fixed(120)
            },
            height: Length::Fixed(10),
            cols: if (self.first_grid()..=self.root_children).contains(&id) {
                12
            } else {
                0
            },
            shrink: 0,
            ..Style::DEFAULT
        }
    }

    fn parent(&self, id: usize) -> Option<usize> {
        match id {
            0 => None,
            id if id <= self.root_children => Some(0),
            id => Some(id - self.templates),
        }
    }

    fn first_child(&self, id: usize) -> Option<usize> {
        match id {
            0 => Some(1),
            id if (self.first_grid()..=self.root_children).contains(&id) => {
                Some(id + self.templates)
            }
            _ => None,
        }
    }

    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id > 0 && id < self.root_children).then_some(id + 1)
    }

    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.measured[id] = size;
    }
    fn rect(&self, id: usize) -> Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, rect: Rect) {
        self.rects[id] = rect;
    }
}

#[test]
#[ignore = "manual release-mode extended-template scaling probe"]
fn extended_template_scaling() {
    let columns = [Track::Fixed(10); 12];
    let rows = [Track::Fixed(10)];
    for (nodes, grids) in [(100, 1), (1_000, 8), (5_000, 32), (10_000, 128)] {
        let mut fixture = Fixture {
            root_children: nodes - grids - 1,
            templates: grids,
            measured: vec![Size::default(); nodes],
            rects: vec![Rect::default(); nodes],
        };
        // Place templates late in the walk to expose repeated lookup cost.
        let templates: Vec<_> = (fixture.first_grid()..=fixture.root_children)
            .map(|node| ExtendedTemplate {
                node,
                tracks: ExtendedTracks {
                    columns: &columns,
                    rows: &rows,
                },
            })
            .collect();
        let bounds = Rect::new(0, 0, 120, 10);
        let mut output = vec![0; 13 * grids];
        let mut scratch = vec![Scratch::default(); output.len()];
        let mut index = vec![ExtendedIndexSlot::default(); grids];
        // Short scratch gives a real preflight prefix: duplicate checks, node lookups,
        // per-template constraints and axis validation. It excludes coverage/span checks.
        let mut baseline_rects = Vec::new();
        let mut baseline_output = Vec::new();
        for indexed in [false, true] {
            for (phase, scratch_len) in [
                ("preflight_prefix", output.len() - 1),
                ("end_to_end", output.len()),
            ] {
                let mut timings = Vec::new();
                let expected = if phase == "end_to_end" {
                    Ok(())
                } else {
                    Err(ExtendedLayoutError::Workspace(BatchError::ScratchTooShort))
                };
                for i in 0..110 {
                    let start = Instant::now();
                    let workspace = ExtendedWorkspace {
                        output: &mut output,
                        scratch: &mut scratch[..scratch_len],
                    };
                    let result = black_box(if indexed {
                        layout_extended_many_indexed(
                            &mut fixture,
                            0,
                            bounds,
                            &templates,
                            workspace,
                            &mut index,
                        )
                        .map_err(|error| match error {
                            tsubo::tree::IndexedExtendedLayoutError::Layout(error) => error,
                            tsubo::tree::IndexedExtendedLayoutError::IndexTooShort => {
                                panic!("index capacity")
                            }
                        })
                    } else {
                        layout_extended_many(&mut fixture, 0, bounds, &templates, workspace)
                    });
                    let elapsed = start.elapsed().as_nanos();
                    assert_eq!(result, expected);
                    if i >= 10 {
                        timings.push(elapsed);
                    }
                }
                timings.sort_unstable();
                println!(
                    "extended_templates indexed={indexed} nodes={nodes} templates={grids} phase={phase} p50_ns={} p95_ns={}",
                    timings[49], timings[94]
                );
            }
            assert_eq!(fixture.rects[fixture.root_children + 1].w, 10);
            if indexed {
                assert_eq!(fixture.rects, baseline_rects);
                assert_eq!(output, baseline_output);
            } else {
                baseline_rects.clone_from(&fixture.rects);
                baseline_output.clone_from(&output);
            }
        }
    }
}
