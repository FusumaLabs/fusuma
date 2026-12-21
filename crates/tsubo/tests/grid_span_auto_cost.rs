//! Operation-count stress: auto-margin spans must not add another grid walk per item.
use core::cell::Cell;
use tsubo::tree::{Nodes, Style, layout};
use tsubo::{Axis, Length, Rect, Size, Track};

struct Counted {
    n: usize,
    auto: bool,
    styles: Cell<usize>,
    siblings: Cell<usize>,
    sizes: Vec<Size>,
    rects: Vec<Rect>,
}
impl Nodes for Counted {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
        self.styles.set(self.styles.get() + 1);
        if id == 0 {
            Style {
                axis: Axis::Row,
                wrap: true,
                cols: 4,
                rows: Track::fixed(10),
                row_gap: Some(2),
                width: Length::Fixed(400),
                height: Length::Fixed((self.n as u32) * 20),
                ..Style::DEFAULT
            }
        } else {
            Style {
                width: Length::Fixed(10),
                height: Length::Fixed(1),
                row_span: 2,
                auto_margin: [false, self.auto, false, false],
                ..Style::DEFAULT
            }
        }
    }
    fn parent(&self, id: usize) -> Option<usize> {
        (id > 0).then_some(0)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id == 0 && self.n > 0).then_some(1)
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        self.siblings.set(self.siblings.get() + 1);
        (id > 0 && id < self.n).then_some(id + 1)
    }
    fn measured(&self, id: usize) -> Size {
        self.sizes[id]
    }
    fn set_measured(&mut self, id: usize, size: Size) {
        self.sizes[id] = size;
    }
    fn rect(&self, id: usize) -> Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, rect: Rect) {
        self.rects[id] = rect;
    }
}
fn run(n: usize, auto: bool) -> (usize, usize, i32, i32) {
    let mut t = Counted {
        n,
        auto,
        styles: Cell::new(0),
        siblings: Cell::new(0),
        sizes: vec![Size::default(); n + 1],
        rects: vec![Rect::default(); n + 1],
    };
    layout(&mut t, 0, Rect::new(0, 0, 400, (n as u32) * 20));
    (t.styles.get(), t.siblings.get(), t.rects[1].y, t.rects[n].y)
}
#[test]
fn spanning_auto_margins_do_not_add_per_item_walks() {
    for n in [1_000, 2_000, 4_000] {
        let plain = run(n, false);
        let auto = run(n, true);
        assert_eq!(plain.2, 0);
        assert_eq!(auto.2, 21);
        assert_eq!(
            auto.3,
            ((n / 4 - 1) * 24 + 21) as i32,
            "final empty row must flush its end event"
        );
        assert_eq!(auto.0, plain.0, "style reads n={n}");
        assert_eq!(auto.1, plain.1, "sibling walks n={n}");
        assert!(auto.0 <= 128 * n + 1024, "style reads n={n}: {}", auto.0);
        assert!(auto.1 <= 128 * n + 1024, "sibling walks n={n}: {}", auto.1);
        eprintln!("n={n}: style={}, sibling={}", auto.0, auto.1);
    }
}
