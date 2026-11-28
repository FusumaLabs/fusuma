//! An icon as shapes: Bézier paths in 1/64 of Lucide's 24-unit grid, for a renderer that draws vectors (a stroke
//! `STROKE` wide, round caps and joins, is how Lucide draws them).

/// How many path units one grid unit is.
pub const UNIT: i16 = 64;

/// The icons' grid is this many path units square: 24 units of 64.
pub const GRID: i16 = 24 * UNIT;

/// The width Lucide strokes its shapes with, in path units: 2 grid units.
pub const STROKE: i16 = 2 * UNIT;

/// A point of a path, in path units from the top left of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pt {
    /// To the right.
    pub x: i16,
    /// Downwards.
    pub y: i16,
}

/// One command of a shape. Every shape is moves, lines, cubic curves and closes (an arc or a circle is cut into
/// cubics when the icons are built).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    /// Starts a sub-path.
    Move(Pt),
    /// A straight line to the point.
    Line(Pt),
    /// A cubic curve: two control points, then the end point.
    Cubic(Pt, Pt, Pt),
    /// A straight line back to the start of the sub-path.
    Close,
}

/// One shape of an icon: stroked, and filled as well when `filled`. It is an iterator over its commands.
#[derive(Clone, Debug)]
pub struct Shape<'a> {
    bytes: &'a [u8],
    /// Whether the inside is filled in the colour of the stroke.
    pub filled: bool,
}

/// The shapes of an icon, in drawing order.
#[derive(Clone, Debug)]
pub struct Shapes<'a> {
    bytes: &'a [u8],
}

impl Shape<'_> {
    /// Whether the shape ends by closing itself (a circle, a polygon, a path ending in `z`): the ones an icon filled
    /// fills in.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.clone().last() == Some(Cmd::Close)
    }
}

impl Shape<'_> {
    /// The box around the shape's points, `[left, top, right, bottom]` in path units.
    #[must_use]
    pub fn bounds(&self) -> [i16; 4] {
        let mut b = [i16::MAX, i16::MAX, i16::MIN, i16::MIN];
        let mut add = |p: Pt| {
            b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
        };
        for cmd in self.clone() {
            match cmd {
                Cmd::Move(p) | Cmd::Line(p) => add(p),
                Cmd::Cubic(a, c, p) => {
                    add(a);
                    add(c);
                    add(p);
                }
                Cmd::Close => {}
            }
        }
        b
    }
}

/// What a shape is when its icon is filled in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Only an outline: stroked, as it always is.
    Outline,
    /// A closed shape: filled in. `holes` when other shapes of the icon lie inside it, which are cut out of the fill.
    Solid {
        /// Whether details lie inside.
        holes: bool,
    },
    /// Lies inside a closed shape: cut out of its fill (stroked, and filled too when closed, in the colour behind).
    Detail,
}

impl<'a> Shapes<'a> {
    /// The shapes with what each is when the icon is filled in. A shape whose box lies inside the box of a closed shape
    /// (and is not the same box) is a detail of it; a closed shape that is not a detail is solid.
    pub fn parts(&self) -> impl Iterator<Item = (Shape<'a>, Part)> + '_ {
        let inside = |a: [i16; 4], b: [i16; 4]| {
            a != b && a[0] >= b[0] && a[1] >= b[1] && a[2] <= b[2] && a[3] <= b[3]
        };
        self.clone().map(move |s| {
            let b = s.bounds();
            let detail = self.clone().any(|o| o.is_closed() && inside(b, o.bounds()));
            let part = if detail {
                Part::Detail
            } else if s.is_closed() {
                let holes = self
                    .clone()
                    .any(|o| o.bounds() != b && inside(o.bounds(), b));
                Part::Solid { holes }
            } else {
                Part::Outline
            };
            (s, part)
        })
    }
}

impl<'a> Shapes<'a> {
    #[cfg(any(feature = "paths", feature = "paths-used"))]
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }
}

/// The size in bytes of the command that starts with `tag`: the tag and its points.
const fn size(tag: u8) -> usize {
    match tag {
        0 | 1 => 5,
        2 => 13,
        _ => 1,
    }
}

impl<'a> Iterator for Shapes<'a> {
    type Item = Shape<'a>;

    fn next(&mut self) -> Option<Shape<'a>> {
        if self.bytes.is_empty() {
            return None;
        }
        let mut at = 0;
        loop {
            let tag = *self.bytes.get(at)?;
            if tag >= 4 {
                let (bytes, rest) = self.bytes.split_at(at);
                self.bytes = &rest[1..];
                return Some(Shape {
                    bytes,
                    filled: tag == 5,
                });
            }
            at += size(tag);
        }
    }
}

fn pt(b: &[u8], at: usize) -> Pt {
    Pt {
        x: i16::from_le_bytes([b[at], b[at + 1]]),
        y: i16::from_le_bytes([b[at + 2], b[at + 3]]),
    }
}

impl Iterator for Shape<'_> {
    type Item = Cmd;

    fn next(&mut self) -> Option<Cmd> {
        let b = self.bytes;
        let tag = *b.first()?;
        let cmd = match tag {
            0 => Cmd::Move(pt(b, 1)),
            1 => Cmd::Line(pt(b, 1)),
            2 => Cmd::Cubic(pt(b, 1), pt(b, 5), pt(b, 9)),
            _ => Cmd::Close,
        };
        self.bytes = &b[size(tag)..];
        Some(cmd)
    }
}
