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
    let mut tracks = [Track::AUTO; 8];
    tracks[..3].copy_from_slice(&[Track::AUTO, Track::minmax(20, 100).unwrap(), Track::fill(1)]);
    let wrap = Wrap {
        tracks,
        ..Wrap::grid(3, 0)
    };
    let cells = [
        Cell::new(Size::new(80, 10)),
        Cell::new(Size::new(0, 10)),
        Cell::new(Size::new(10, 10)),
    ];
    let c = wrap.cols(&Kids(&cells), 1000, true, None);
    let mut tracks = [Track::AUTO; 8];
    tracks[..4].copy_from_slice(&[
        Track::AUTO,
        Track::minmax(20, 100).unwrap(),
        Track::fill(1),
        Track::fill(2),
    ]);
    let multi = Wrap {
        tracks,
        ..Wrap::grid(4, 0)
    };
    let cells = [
        Cell::new(Size::new(80, 10)),
        Cell::new(Size::new(0, 10)),
        Cell::new(Size::new(10, 10)),
        Cell::new(Size::new(30, 10)),
    ];
    let d = multi.cols(&Kids(&cells), 1000, true, None);
    let spanning = [
        Cell::new(Size::new(80, 10)),
        Cell::new(Size::new(0, 10)),
        Cell {
            span: 2,
            ..Cell::new(Size::new(90, 10))
        },
    ];
    let e = multi.cols(&Kids(&spanning), 1000, true, None);
    let mixed = [
        Cell::new(Size::new(80, 10)),
        Cell::new(Size::new(0, 10)),
        Cell::new(Size::new(10, 10)),
        Cell::new(Size::new(30, 10)),
        Cell {
            span: 2,
            ..Cell::new(Size::new(150, 10))
        },
    ];
    let f = multi.cols(&Kids(&mixed), 1000, true, None);
    println!(
        "{{\"separate\":[{},{}],\"spanning\":[{},{}],\"auto-separate\":[{},{},{}],\"auto-multi\":[{},{},{},{}],\"auto-flex-span\":[{},{},{},{}],\"auto-nonflex-span\":[{},{},{},{}]}}",
        a.width(0),
        a.width(1),
        b.width(0),
        b.width(1),
        c.width(0),
        c.width(1),
        c.width(2),
        d.width(0),
        d.width(1),
        d.width(2),
        d.width(3),
        e.width(0),
        e.width(1),
        e.width(2),
        e.width(3),
        f.width(0),
        f.width(1),
        f.width(2),
        f.width(3)
    );
}
