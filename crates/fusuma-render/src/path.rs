//! Vector paths as a slice of commands, so they need no allocation (a `const` array works).

use crate::geometry::Point;

/// One path command. Coordinates are in pixels; a path normally starts with `MoveTo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathCmd {
    /// Starts a new sub-path.
    MoveTo(Point),
    /// A straight line to the point.
    LineTo(Point),
    /// A quadratic curve: control point, then end point.
    QuadTo(Point, Point),
    /// A cubic curve: two control points, then the end point.
    CubicTo(Point, Point, Point),
    /// Closes the current sub-path with a straight line to its start.
    Close,
}

/// The four commands of a closed triangle, as a convenience and a test fixture.
#[must_use]
pub const fn triangle(a: Point, b: Point, c: Point) -> [PathCmd; 4] {
    [
        PathCmd::MoveTo(a),
        PathCmd::LineTo(b),
        PathCmd::LineTo(c),
        PathCmd::Close,
    ]
}

/// The rectangle a path is, when it is exactly one: a start, three straight sides and the way back (closed or by the fourth
/// side), each side along an axis. A backend that cannot clip to a shape can still clip to this.
#[must_use]
pub fn as_rect(path: &[PathCmd]) -> Option<crate::Rect> {
    let mut pts = [Point::new(0, 0); 5];
    let mut n = 0;
    let mut closed = false;
    for (i, c) in path.iter().enumerate() {
        match (i, c) {
            (0, PathCmd::MoveTo(p)) => {
                pts[0] = *p;
                n = 1;
            }
            (1..=4, PathCmd::LineTo(p)) => {
                pts[i] = *p;
                n = i + 1;
            }
            (4 | 5, PathCmd::Close) if !closed => closed = true,
            _ => return None,
        }
    }
    // Four corners, or the start again as the fifth point.
    let ok = match n {
        4 => closed,
        5 => pts[4] == pts[0],
        _ => false,
    };
    if !ok {
        return None;
    }
    let (a, b, c, d) = (pts[0], pts[1], pts[2], pts[3]);
    let across = (a.y == b.y && b.x == c.x && c.y == d.y && d.x == a.x)
        || (a.x == b.x && b.y == c.y && c.x == d.x && d.y == a.y);
    if !across {
        return None;
    }
    let (x0, x1) = (a.x.min(c.x), a.x.max(c.x));
    let (y0, y1) = (a.y.min(c.y), a.y.max(c.y));
    Some(crate::Rect::new(
        x0,
        y0,
        u32::try_from(x1 - x0).ok()?,
        u32::try_from(y1 - y0).ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangle_is_closed() {
        let t = triangle(Point::new(0, 0), Point::new(4, 0), Point::new(2, 3));
        assert_eq!(t.len(), 4);
        assert_eq!(t[0], PathCmd::MoveTo(Point::new(0, 0)));
        assert_eq!(t[3], PathCmd::Close);
    }

    #[test]
    fn a_rectangle_path_is_its_rect_and_nothing_else_is() {
        let p = |x, y| Point::new(x, y);
        let closed = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::LineTo(p(50, 20)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(10, 40)),
            PathCmd::Close,
        ];
        assert_eq!(as_rect(&closed), Some(crate::Rect::new(10, 20, 40, 20)));
        let by_fourth_side = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::LineTo(p(10, 40)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(50, 20)),
            PathCmd::LineTo(p(10, 20)),
        ];
        assert_eq!(
            as_rect(&by_fourth_side),
            Some(crate::Rect::new(10, 20, 40, 20))
        );
        let backwards = [
            PathCmd::MoveTo(p(50, 40)),
            PathCmd::LineTo(p(10, 40)),
            PathCmd::LineTo(p(10, 20)),
            PathCmd::LineTo(p(50, 20)),
            PathCmd::Close,
        ];
        assert_eq!(as_rect(&backwards), Some(crate::Rect::new(10, 20, 40, 20)));
        // Not rectangles: a slanted side, a triangle, a curve, an open one, two sub-paths, nothing.
        let slanted = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::LineTo(p(50, 22)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(10, 40)),
            PathCmd::Close,
        ];
        let curved = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::QuadTo(p(30, 0), p(50, 20)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(10, 40)),
            PathCmd::Close,
        ];
        let open = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::LineTo(p(50, 20)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(10, 40)),
        ];
        let two = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::LineTo(p(50, 20)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(10, 40)),
            PathCmd::Close,
            PathCmd::MoveTo(p(0, 0)),
        ];
        let twice = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::LineTo(p(50, 20)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(10, 40)),
            PathCmd::Close,
            PathCmd::Close,
        ];
        let five_not_back = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::LineTo(p(50, 20)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(10, 40)),
            PathCmd::LineTo(p(10, 30)),
        ];
        let last_corner_off = [
            PathCmd::MoveTo(p(10, 20)),
            PathCmd::LineTo(p(50, 20)),
            PathCmd::LineTo(p(50, 40)),
            PathCmd::LineTo(p(12, 41)),
            PathCmd::Close,
        ];
        for bad in [
            &twice[..],
            &five_not_back,
            &last_corner_off,
            &slanted[..],
            &curved,
            &open,
            &two,
            &[],
            &triangle(p(0, 0), p(4, 0), p(2, 3)),
        ] {
            assert_eq!(as_rect(bad), None, "{bad:?}");
        }
    }
}
