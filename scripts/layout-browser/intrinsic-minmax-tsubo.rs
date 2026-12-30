// Compiled against this checkout's Tsubo library by intrinsic-minmax-capture.nu.
use tsubo::wrap::{Cell, Cells, Wrap};
use tsubo::{Size, Track};

struct Kids<'a>(&'a [Cell]);
impl Cells for Kids<'_> {
    type Id = usize;
    fn first(&self) -> Option<usize> {
        (!self.0.is_empty()).then_some(0)
    }
    fn after(&self, id: usize) -> Option<usize> {
        (id + 1 < self.0.len()).then_some(id + 1)
    }
    fn cell(&self, id: usize) -> Cell {
        self.0[id]
    }
}

fn main() {
    let mut tracks = [Track::AUTO; 8];
    tracks[..2].copy_from_slice(&[Track::minmax(20, 100).unwrap(), Track::fill(1)]);
    let wrap = Wrap {
        tracks,
        ..Wrap::grid(2, 0)
    };
    let separate = [Cell::new(Size::new(80, 10)), Cell::new(Size::new(10, 10))];
    let spanning = [Cell {
        span: 2,
        ..Cell::new(Size::new(150, 10))
    }];
    let a = wrap.cols(&Kids(&separate), 1000, true, None);
    let b = wrap.cols(&Kids(&spanning), 1000, true, None);
    println!(
        "{{\"separate\":[{},{}],\"spanning\":[{},{}]}}",
        a.width(0),
        a.width(1),
        b.width(0),
        b.width(1)
    );
}
