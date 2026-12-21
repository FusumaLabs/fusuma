//! LAY-06: retained settling and dense scratch observability.
use tsubo::tree::{DenseEntry, Dirty, Nodes, Style, layout, mark};
use tsubo::{Axis, Length, Rect, Size, Track};

#[derive(Clone, Default)]
struct Node {
    style: Style,
    parent: Option<usize>,
    first: Option<usize>,
    last: Option<usize>,
    next: Option<usize>,
    size: Size,
    rect: Rect,
    dirty: Dirty,
    cell: Option<(u32, u32)>,
}
#[derive(Clone, Default)]
struct Harness {
    nodes: Vec<Node>,
    scratch: Vec<u8>,
    index: Vec<Option<DenseEntry<usize>>>,
}
impl Nodes for Harness {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
        self.nodes[id].style
    }
    fn parent(&self, id: usize) -> Option<usize> {
        self.nodes[id].parent
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        self.nodes[id].first
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        self.nodes[id].next
    }
    fn measured(&self, id: usize) -> Size {
        self.nodes[id].size
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.nodes[id].size = size;
    }
    fn rect(&self, id: usize) -> Rect {
        self.nodes[id].rect
    }
    fn set_rect(&mut self, id: usize, r: Rect) {
        self.nodes[id].rect = r;
    }
    fn dirty(&self, id: usize) -> Dirty {
        self.nodes[id].dirty
    }
    fn set_dirty(&mut self, id: usize, d: Dirty) {
        self.nodes[id].dirty = d;
    }
    fn cell(&self, id: usize) -> Option<(u32, u32)> {
        self.nodes[id].cell
    }
    fn set_cell(&mut self, id: usize, c: Option<(u32, u32)>) {
        self.nodes[id].cell = c;
    }
    fn scratch(&mut self) -> &mut [u8] {
        &mut self.scratch
    }
    fn dense_index(&self, _: usize) -> &[Option<DenseEntry<usize>>] {
        &self.index
    }
    fn dense_index_mut(&mut self, _: usize) -> &mut [Option<DenseEntry<usize>>] {
        &mut self.index
    }
}
impl Harness {
    fn add(&mut self, parent: Option<usize>, style: Style) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node {
            style,
            parent,
            ..Node::default()
        });
        if let Some(p) = parent {
            if let Some(last) = self.nodes[p].last {
                self.nodes[last].next = Some(id)
            } else {
                self.nodes[p].first = Some(id)
            }
            self.nodes[p].last = Some(id);
        }
        mark(self, id);
        id
    }
    fn change(&mut self, id: usize, style: Style) {
        self.nodes[id].style = style;
        mark(self, id);
    }
    fn force_all(&mut self) {
        for id in 0..self.nodes.len() {
            mark(self, id);
        }
    }
    fn rects(&self) -> Vec<Rect> {
        self.nodes.iter().map(|n| n.rect).collect()
    }
    fn cells(&self) -> Vec<Option<(u32, u32)>> {
        self.nodes.iter().skip(1).map(|n| n.cell).collect()
    }
    fn fresh(&self) -> Self {
        let mut t = self.clone();
        for n in &mut t.nodes {
            n.size = Size::default();
            n.rect = Rect::default();
            n.dirty = Dirty::CLEAN;
            n.cell = None;
        }
        t.index.fill(None);
        t.force_all();
        t
    }
}
fn check_dense_scratch(indexed: bool) {
    let mut t = Harness {
        scratch: vec![0; 8],
        index: if indexed { vec![None; 4] } else { vec![] },
        ..Harness::default()
    };
    let root = t.add(
        None,
        Style {
            axis: Axis::Row,
            wrap: true,
            cols: 3,
            dense: true,
            width: Length::Fixed(90),
            height: Length::Fixed(40),
            rows: Track::fixed(10),
            ..Style::DEFAULT
        },
    );
    for span in [1, 1, 2, 1] {
        t.add(
            Some(root),
            Style {
                width: Length::Fixed(10),
                height: Length::Fixed(10),
                span,
                ..Style::DEFAULT
            },
        );
    }
    let bounds = Rect::new(0, 0, 90, 40);
    layout(&mut t, root, bounds);
    let large = t.rects();
    let large_cells = t.cells();
    let large_index = t.index.clone();
    if indexed {
        assert_eq!(
            large_index,
            [
                Some(((0, 0), 1)),
                Some(((0, 1), 2)),
                Some(((0, 2), 4)),
                Some(((1, 0), 3))
            ]
        );
    }
    assert_eq!(
        large_cells,
        [Some((0, 0)), Some((0, 1)), Some((1, 0)), Some((0, 2))]
    );
    assert_eq!(large[4].y, 0, "dense backfill must be visible");
    t.scratch.resize(1, 0);
    // Changing caller-owned bytes does not dirty the retained tree by itself.
    layout(&mut t, root, bounds);
    assert_eq!(
        t.cells(),
        large_cells,
        "clean tree does not repack just because scratch changed"
    );
    assert_eq!(t.rects(), large);
    mark(&mut t, root);
    layout(&mut t, root, bounds);
    assert_eq!(
        t.cells(),
        [None; 4],
        "no partial cell assignment may be observable on fallback, indexed={indexed}"
    );
    assert!(
        t.index.iter().all(Option::is_none),
        "short scratch invalidates index"
    );
    let fallback = t.rects();
    assert_eq!(fallback[4].y, 10, "fallback uses source-order rows");
    let mut fresh = t.fresh();
    layout(&mut fresh, root, bounds);
    assert_eq!(fallback, fresh.rects());
    assert_eq!(t.cells(), fresh.cells());
    t.scratch.resize(8, 0);
    layout(&mut t, root, bounds);
    assert_eq!(
        t.cells(),
        [None; 4],
        "restoring scratch also requires a mark"
    );
    assert_eq!(t.rects(), fallback);
    mark(&mut t, root);
    layout(&mut t, root, bounds);
    assert_eq!(t.cells(), large_cells);
    assert_eq!(t.rects(), large);
    assert_eq!(t.index, large_index, "reading-order index recovers");
    let mut fresh = t.fresh();
    layout(&mut fresh, root, bounds);
    assert_eq!(t.rects(), fresh.rects());
    assert_eq!(t.cells(), fresh.cells());
}
#[test]
fn dense_cells_short_scratch_without_index() {
    check_dense_scratch(false);
}
#[test]
fn dense_cells_short_scratch_with_index() {
    check_dense_scratch(true);
}
fn nested(width: u32) -> (Harness, usize, usize) {
    let mut t = Harness::default();
    let root = t.add(
        None,
        Style {
            width: Length::Fixed(240),
            height: Length::Fixed(400),
            ..Style::DEFAULT
        },
    );
    let a = t.add(
        Some(root),
        Style {
            width: Length::Percent(90),
            ..Style::DEFAULT
        },
    );
    let b = t.add(
        Some(a),
        Style {
            axis: Axis::Row,
            width: Length::Fill(1),
            ..Style::DEFAULT
        },
    );
    let c = t.add(
        Some(b),
        Style {
            width: Length::Fill(1),
            ..Style::DEFAULT
        },
    );
    let d = t.add(
        Some(c),
        Style {
            width: Length::PercentBasisPoints(8_000),
            ..Style::DEFAULT
        },
    );
    let ratio = t.add(
        Some(d),
        Style {
            width: Length::Fixed(width),
            height: Length::Content,
            ratio: 1024,
            ..Style::DEFAULT
        },
    );
    let flow = t.add(
        Some(ratio),
        Style {
            wrap: true,
            width: Length::Fill(1),
            ..Style::DEFAULT
        },
    );
    for w in [40, 40, 40] {
        t.add(
            Some(flow),
            Style {
                width: Length::Fixed(w),
                height: Length::Fixed(10),
                ..Style::DEFAULT
            },
        );
    }
    t.add(
        Some(d),
        Style {
            width: Length::Fixed(10),
            height: Length::Fixed(10),
            ..Style::DEFAULT
        },
    );
    (t, ratio, d)
}
#[test]
fn deep_wrap_percent_ratio_retained_fresh_and_extra_full_pass_agree() {
    let bounds = Rect::new(0, 0, 240, 400);
    let (mut t, id, percent_id) = nested(96);
    for (width, percent) in [
        (96, 8_000),
        (60, 8_000),
        (110, 6_000),
        (60, 9_000),
        (96, 8_000),
    ] {
        let mut st = t.nodes[id].style;
        st.width = Length::Fixed(width);
        t.change(id, st);
        let mut st = t.nodes[percent_id].style;
        st.width = Length::PercentBasisPoints(percent);
        t.change(percent_id, st);
        layout(&mut t, 0, bounds);
        let actual = t.rects();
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
            "generic width={width}, percent={percent}: flow={:?}, children={:?}",
            actual[6],
            &actual[7..10]
        );
        let mut fresh = t.fresh();
        layout(&mut fresh, 0, bounds);
        assert_eq!(actual, fresh.rects(), "retained vs fresh width={width}");
        t.force_all();
        layout(&mut t, 0, bounds);
        assert_eq!(actual, t.rects(), "extra full pass width={width}");
    }
}

#[test]
fn width_chain_beyond_eight_with_ratio_leaf_settles_after_edits() {
    let mut t = Harness::default();
    let root = t.add(
        None,
        Style {
            width: Length::Fixed(240),
            height: Length::Fixed(400),
            ..Style::DEFAULT
        },
    );
    let mut parent = t.add(
        Some(root),
        Style {
            width: Length::Percent(90),
            ..Style::DEFAULT
        },
    );
    for _ in 0..9 {
        parent = t.add(
            Some(parent),
            Style {
                width: Length::Fill(1),
                ..Style::DEFAULT
            },
        );
    }
    let percent_node = t.add(
        Some(parent),
        Style {
            width: Length::PercentBasisPoints(8_000),
            ..Style::DEFAULT
        },
    );
    let flow = t.add(
        Some(percent_node),
        Style {
            wrap: true,
            width: Length::Fill(1),
            ..Style::DEFAULT
        },
    );
    let ratio = t.add(
        Some(flow),
        Style {
            width: Length::Fixed(96),
            height: Length::Content,
            ratio: 1024,
            ..Style::DEFAULT
        },
    );
    for _ in 0..2 {
        t.add(
            Some(flow),
            Style {
                width: Length::Fixed(70),
                height: Length::Fixed(10),
                ..Style::DEFAULT
            },
        );
    }
    let tail = t.add(
        Some(percent_node),
        Style {
            width: Length::Fixed(10),
            height: Length::Fixed(10),
            ..Style::DEFAULT
        },
    );
    assert_eq!(
        tsubo::tree::width_given(&t, flow, root, Some(240)),
        None,
        "more than eight relative-width ancestors must use settling rather than the bounded width shortcut"
    );
    let bounds = Rect::new(0, 0, 240, 400);
    for (width, percent, expected_flow) in [
        (96, 8_000, 106),
        (60, 8_000, 70),
        (110, 6_000, 130),
        (60, 9_000, 70),
        (96, 8_000, 106),
    ] {
        let mut st = t.nodes[ratio].style;
        st.width = Length::Fixed(width);
        t.change(ratio, st);
        let mut st = t.nodes[percent_node].style;
        st.width = Length::PercentBasisPoints(percent);
        t.change(percent_node, st);
        layout(&mut t, root, bounds);
        let got = t.rects();
        eprintln!(
            "deep generic width={width}, percent={percent}: flow={:?}, ratio={:?}, tail={:?}",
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
        let mut fresh = t.fresh();
        layout(&mut fresh, root, bounds);
        assert_eq!(
            got,
            fresh.rects(),
            "retained vs fresh width={width}, percent={percent}"
        );
        t.force_all();
        layout(&mut t, root, bounds);
        assert_eq!(
            got,
            t.rects(),
            "extra full pass width={width}, percent={percent}"
        );
    }
}
