//! Pinned children: out of the flow, at a corner, an edge or the middle of their container (CSS `position: absolute` with
//! `top`, `left`, `right`, `bottom`, or with `inset` and `margin: auto`). [`size`] says how big one is, [`rect`] where it goes.

use crate::{Length, Pin, Rect, Size};

fn offset(base: i32, by: i64) -> i32 {
    (i64::from(base) + by).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// How big a pinned child is in a container whose inside is `room`: a fixed length is itself, a percent a share of the room, a
/// fill the room from its offset `at` on (the room less the offset on both sides where `pin` puts it in the middle), and
/// anything else what it asks for (`natural`). Hold it to its least and most after.
#[must_use]
pub fn size(
    pin: Pin,
    width: Length,
    height: Length,
    natural: Size,
    room: Size,
    at: (i32, i32),
) -> Size {
    let along = |len: Length, own: u32, room: u32, at: i32, middle: bool| match len {
        Length::Fixed(f) => f,
        Length::Fill(_) => {
            let off = i64::from(at).abs() * if middle { 2 } else { 1 };
            i64::from(room).saturating_sub(off).max(0) as u32
        }
        p @ (Length::Percent(_) | Length::PercentBasisPoints(_)) => p.percent_of(room).unwrap_or(0),
        Length::Content => own,
    };
    let (mid_x, mid_y) = pin.centred();
    Size::new(
        along(width, natural.w, room.w, at.0, mid_x),
        along(height, natural.h, room.h, at.1, mid_y),
    )
}

/// Where a pinned child of `size` goes in `area` (the inside of its container): `at` is counted from the corner or the edge
/// `pin` names, inwards. On an axis where `pin` puts the child in the middle, `at` is not a way to go: it is the room a child
/// that fills keeps free on both sides (see [`size`]), and the middle of what is left is the middle of the area.
/// [`Pin::Flow`] counts from the top left.
#[must_use]
pub fn rect(pin: Pin, at: (i32, i32), area: Rect, size: Size) -> Rect {
    let (ax, ay) = (i64::from(at.0), i64::from(at.1));
    // The middle rounds down, as a centred child of a row does.
    let middle = |start: i32, room: u32, own: u32| {
        offset(start, (i64::from(room) - i64::from(own)).div_euclid(2))
    };
    let x = match pin {
        Pin::TopLeft | Pin::BottomLeft | Pin::Left | Pin::Flow => offset(area.x, ax),
        Pin::TopRight | Pin::BottomRight | Pin::Right => {
            offset(area.right(), -(ax + i64::from(size.w)))
        }
        Pin::Center | Pin::Top | Pin::Bottom => middle(area.x, area.w, size.w),
    };
    let y = match pin {
        Pin::TopLeft | Pin::TopRight | Pin::Top | Pin::Flow => offset(area.y, ay),
        Pin::BottomLeft | Pin::BottomRight | Pin::Bottom => {
            offset(area.bottom(), -(ay + i64::from(size.h)))
        }
        Pin::Center | Pin::Left | Pin::Right => middle(area.y, area.h, size.h),
    };
    Rect::new(x, y, size.w, size.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pinned_child_is_counted_from_its_corner() {
        let area = Rect::new(10, 20, 200, 100);
        let s = Size::new(30, 10);
        assert_eq!(
            rect(Pin::TopLeft, (4, 6), area, s),
            Rect::new(14, 26, 30, 10)
        );
        assert_eq!(
            rect(Pin::TopRight, (4, 6), area, s),
            Rect::new(176, 26, 30, 10)
        );
        assert_eq!(
            rect(Pin::BottomLeft, (4, 6), area, s),
            Rect::new(14, 104, 30, 10)
        );
        assert_eq!(
            rect(Pin::BottomRight, (4, 6), area, s),
            Rect::new(176, 104, 30, 10)
        );
    }

    #[test]
    fn a_pinned_fill_takes_the_room_from_its_offset_on() {
        let room = Size::new(200, 100);
        let got = size(
            Pin::TopLeft,
            Length::Fill(1),
            Length::Percent(50),
            Size::new(7, 7),
            room,
            (20, 0),
        );
        assert_eq!(got, Size::new(180, 50));
        let got = size(
            Pin::BottomRight,
            Length::Content,
            Length::Fixed(9),
            Size::new(7, 7),
            room,
            (-300, 0),
        );
        assert_eq!(got, Size::new(7, 9));
        assert_eq!(
            size(
                Pin::TopLeft,
                Length::Fill(1),
                Length::Fill(1),
                Size::default(),
                room,
                (-300, i32::MIN)
            ),
            Size::new(0, 0)
        );
    }

    #[test]
    fn a_child_pinned_to_the_middle_sits_in_the_middle_whatever_its_offset() {
        let area = Rect::new(10, 20, 200, 100);
        let s = Size::new(30, 10);
        // Middle of both: (200 - 30) / 2 = 85 across, (100 - 10) / 2 = 45 down.
        assert_eq!(
            rect(Pin::Center, (0, 0), area, s),
            Rect::new(95, 65, 30, 10)
        );
        assert_eq!(
            rect(Pin::Center, (4, -6), area, s),
            Rect::new(95, 65, 30, 10)
        );
        // An edge: in the middle along it, the offset inwards across it.
        assert_eq!(rect(Pin::Top, (4, 6), area, s), Rect::new(95, 26, 30, 10));
        assert_eq!(
            rect(Pin::Bottom, (4, 6), area, s),
            Rect::new(95, 104, 30, 10)
        );
        assert_eq!(rect(Pin::Left, (4, 6), area, s), Rect::new(14, 65, 30, 10));
        assert_eq!(
            rect(Pin::Right, (4, 6), area, s),
            Rect::new(176, 65, 30, 10)
        );
        // A child bigger than its container hangs over both sides alike, and an odd rest rounds down.
        assert_eq!(
            rect(
                Pin::Center,
                (0, 0),
                Rect::new(0, 0, 10, 9),
                Size::new(20, 4)
            ),
            Rect::new(-5, 2, 20, 4)
        );
        // At the ends of what a rectangle holds nothing overflows.
        let far = rect(
            Pin::Center,
            (i32::MAX, i32::MIN),
            Rect::new(i32::MAX, i32::MIN, u32::MAX, 0),
            Size::new(0, u32::MAX),
        );
        assert_eq!((far.x, far.y), (i32::MAX, i32::MIN));
    }

    #[test]
    fn a_fill_pinned_to_the_middle_keeps_its_offset_free_on_both_sides() {
        let room = Size::new(200, 100);
        let fill = Length::Fill(1);
        // CSS `inset: 8px`.
        let all = size(Pin::Center, fill, fill, Size::default(), room, (8, 8));
        assert_eq!(all, Size::new(184, 84));
        assert_eq!(
            rect(Pin::Center, (8, 8), Rect::new(0, 0, 200, 100), all),
            Rect::new(8, 8, 184, 84)
        );
        // An edge is in the middle along itself only: the other way the offset is counted once.
        assert_eq!(
            size(Pin::Top, fill, fill, Size::default(), room, (8, 8)),
            Size::new(184, 92)
        );
        assert_eq!(
            size(Pin::Right, fill, fill, Size::default(), room, (8, -8)),
            Size::new(192, 84)
        );
        assert_eq!(
            size(
                Pin::Center,
                fill,
                fill,
                Size::default(),
                room,
                (i32::MIN, 150)
            ),
            Size::new(0, 0)
        );
    }
}
