//! The Animation page's picture: a curve drawn as a graph, with a dot that runs along it on the frame clock and another that
//! shows the same value on a track. One widget draws every easing and spring, so they can be compared side by side.

use fusuma::anim::{Easing, Fx, Spring, SpringConfig};
use fusuma::render::{PathCmd, Point, Rect, Size};
use fusuma::{Canvas, Description, EventCx, MeasureCx, PaintCx, Role, Widget};

/// How long a run takes, and how long the end holds before it starts over.
const RUN_MS: u32 = 1600;
const LOOP_MS: u32 = 2400;
/// Segments in the graph. The integer renderer outlines a stroke in at most 160 edges: more than about 20 segments is `TooComplex`
/// and the frame fails on a chip.
const STEPS: usize = 20;

/// What moves the dot.
#[derive(Clone, Copy, Debug)]
enum Curve {
    Ease(Easing),
    /// Response in milliseconds and damping in hundredths (100 never overshoots).
    Spring(u32, i32),
}

/// Every curve the page shows: the name and how it moves.
const CURVES: [(&str, Curve); 12] = [
    ("Linear", Curve::Ease(Easing::Linear)),
    ("Quad out", Curve::Ease(Easing::QuadOut)),
    ("Cubic out", Curve::Ease(Easing::CubicOut)),
    ("Cubic in-out", Curve::Ease(Easing::CubicInOut)),
    ("Quart out", Curve::Ease(Easing::QuartOut)),
    ("Smooth", Curve::Ease(Easing::Smooth)),
    ("Back out", Curve::Ease(Easing::BackOut)),
    ("Back in-out", Curve::Ease(Easing::BackInOut)),
    ("Bounce out", Curve::Ease(Easing::BounceOut)),
    ("Spring, settled", Curve::Spring(400, 100)),
    ("Spring, lively", Curve::Spring(500, 50)),
    ("Spring, loose", Curve::Spring(700, 30)),
];

/// How many curves there are.
pub const COUNT: usize = CURVES.len();

/// The name of curve `i` (the last one for a number too big).
#[must_use]
pub fn name(i: usize) -> &'static str {
    CURVES[i.min(COUNT - 1)].0
}

/// How far along curve `i` is `t_ms` into a run: 0 at the start, 1 at the end (a back or a spring goes past 1 on the way).
#[must_use]
pub fn value(i: usize, t_ms: u32) -> Fx {
    let t = t_ms.min(RUN_MS);
    match CURVES[i.min(COUNT - 1)].1 {
        Curve::Ease(e) => e.apply(Fx::from_ratio(t as i32, RUN_MS as i32)),
        Curve::Spring(response, damping) => {
            let mut s = Spring::new(
                SpringConfig::from_response(response, Fx::from_ratio(damping, 100)),
                Fx::ZERO,
            );
            s.set_target(Fx::ONE);
            let mut at = 0;
            while at < t {
                let dt = (t - at).min(16);
                s.step(dt);
                at += dt;
            }
            s.position()
        }
    }
}

/// A graph of one curve with a dot running on it. The prop is the curve's number; the state is the clock.
#[derive(Clone, Copy, Debug)]
pub struct MotionBox;

impl Widget for MotionBox {
    type Props = u8;
    /// The clock in milliseconds, kept inside one loop.
    type State = u32;
    const ANIMATED: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, _: &u8, _: &u32) -> Size {
        Size::new(120, 96)
    }

    fn paint(&self, cx: &PaintCx<'_, u8, u32>, canvas: &mut dyn Canvas) {
        let c = &cx.theme.colors;
        let (w, h) = (cx.size.w as i32, cx.size.h as i32);
        let i = usize::from(*cx.props);
        let pad = 10;
        let track = 12;
        // The graph spans 0 to 1 with room above and below for a curve that overshoots.
        let (gx, gw) = (pad, (w - 2 * pad).max(1));
        let (gy, gh) = (pad, (h - 2 * pad - track - 6).max(1));
        let x_at = |t: i32| gx + t * gw / RUN_MS as i32;
        // y for a value in Q16: 1.0 is at three quarters down the graph, 0.0 at the bottom, so there is room above 1 and below 0.
        let y_at = |v: Fx| {
            let top = gy + gh / 6;
            let bottom = gy + gh * 5 / 6;
            bottom - (Fx::from_int(bottom - top) * v).round()
        };
        canvas.fill_rect(Rect::new(0, 0, cx.size.w, cx.size.h), 8, c.surface_raised);
        for v in [Fx::ZERO, Fx::ONE] {
            canvas.fill_rect(Rect::new(gx, y_at(v), gw as u32, 1), 0, c.border);
        }
        let mut path = [PathCmd::Close; STEPS + 1];
        for (k, cmd) in path.iter_mut().enumerate() {
            let t = (k as u32 * RUN_MS) / STEPS as u32;
            let p = Point::new(x_at(t as i32), y_at(value(i, t)));
            *cmd = if k == 0 {
                PathCmd::MoveTo(p)
            } else {
                PathCmd::LineTo(p)
            };
        }
        canvas.stroke_path(&path, 2, c.text_muted);
        let t = (*cx.state % LOOP_MS).min(RUN_MS);
        let v = value(i, t);
        canvas.fill_circle(Point::new(x_at(t as i32), y_at(v)), 4, c.primary);
        // The track: the same value as a position.
        let ty = h - pad - track / 2;
        canvas.fill_rect(Rect::new(gx, ty, gw as u32, 2), 1, c.border);
        let tx = gx + (Fx::from_int(gw) * v).round();
        canvas.fill_circle(Point::new(tx, ty + 1), 5, c.primary);
    }

    fn tick(&self, cx: &mut EventCx<'_, u8, u32>, dt_ms: u32) -> bool {
        *cx.state = (*cx.state + dt_ms) % LOOP_MS;
        true
    }

    fn describe(&self, props: &u8, _: &u32) -> Description {
        Description::new(Role::Group).label(name(usize::from(*props)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curve_starts_at_zero_and_ends_at_one() {
        for i in 0..COUNT {
            assert_eq!(value(i, 0), Fx::ZERO, "{} start", name(i));
            let end = value(i, RUN_MS).to_f32();
            assert!((end - 1.0).abs() < 0.05, "{} ends at {end}", name(i));
        }
    }

    #[test]
    fn a_bouncy_spring_goes_past_the_end_and_a_settled_one_does_not() {
        let top = |i| {
            (0..=RUN_MS)
                .step_by(16)
                .map(|t| value(i, t).to_f32())
                .fold(0.0, f32::max)
        };
        assert!(top(10) > 1.05, "lively overshoots: {}", top(10));
        assert!(top(9) < 1.02, "settled does not: {}", top(9));
    }

    #[test]
    fn a_number_too_big_is_the_last_curve() {
        assert_eq!(name(99), name(COUNT - 1));
        assert_eq!(value(99, 700), value(COUNT - 1, 700));
    }
}
