//! Pinned children: out of the flow, at a corner of their container (CSS `position: absolute` with `top`, `left`, `right`,
//! `bottom`). [`size`] says how big one is, [`rect`] where it goes.

use crate::{Length, Pin, Rect, Size};

fn offset(base: i32, by: i64) -> i32 {
    (i64::from(base) + by).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// How big a pinned child is in a container whose inside is `room`: a fixed length is itself, a percent a share of the room, a
/// fill the room from its offset `at` on, and anything else what it asks for (`natural`). Hold it to its least and most after.
#[must_use]
pub fn size(width: Length, height: Length, natural: Size, room: Size, at: (i32, i32)) -> Size {
    let along = |len: Length, own: u32, room: u32, at: i32| match len {
        Length::Fixed(f) => f,
        Length::Fill(_) => i64::from(room).saturating_sub(i64::from(at).abs()).max(0) as u32,
        Length::Percent(p) => ((u64::from(room) * u64::from(p) + 50) / 100) as u32,
        Length::Content => own,
    };
    Size::new(
        along(width, natural.w, room.w, at.0),
        along(height, natural.h, room.h, at.1),
    )
}

/// Where a pinned child of `size` goes in `area` (the inside of its container): `at` is counted from the corner `pin` names,
/// inwards. [`Pin::Flow`] counts from the top left.
#[must_use]
pub fn rect(pin: Pin, at: (i32, i32), area: Rect, size: Size) -> Rect {
    let (ax, ay) = (i64::from(at.0), i64::from(at.1));
    let x = match pin {
        Pin::TopLeft | Pin::BottomLeft | Pin::Flow => offset(area.x, ax),
        Pin::TopRight | Pin::BottomRight => offset(area.right(), -(ax + i64::from(size.w))),
    };
    let y = match pin {
        Pin::TopLeft | Pin::TopRight | Pin::Flow => offset(area.y, ay),
        Pin::BottomLeft | Pin::BottomRight => offset(area.bottom(), -(ay + i64::from(size.h))),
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
            Length::Fill(1),
            Length::Percent(50),
            Size::new(7, 7),
            room,
            (20, 0),
        );
        assert_eq!(got, Size::new(180, 50));
        let got = size(
            Length::Content,
            Length::Fixed(9),
            Size::new(7, 7),
            room,
            (-300, 0),
        );
        assert_eq!(got, Size::new(7, 9));
        assert_eq!(
            size(
                Length::Fill(1),
                Length::Fill(1),
                Size::default(),
                room,
                (-300, i32::MIN)
            ),
            Size::new(0, 0)
        );
    }
}
