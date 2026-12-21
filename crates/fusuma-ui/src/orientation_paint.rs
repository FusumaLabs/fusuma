//! Native canvas painting for the host-controlled orientation geometry.
//!
//! This is a painting primitive, not a complete interactive widget. The caller must pass the
//! same immutable `PixelGeometry` snapshot to paint and hit testing.

use fusuma_render::{PathCmd, Point, Rect, TextStyle};

use crate::custom::StemCanvas;
use crate::orientation::{Axis, Hit, PixelGeometry};
use crate::{Canvas, Colors, Theme};

/// Pointer and keyboard state supplied by the control, not by the camera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaintState {
    /// Target under the pointer.
    pub hovered: Option<Hit>,
    /// Target currently pressed.
    pub pressed: Option<Hit>,
    /// Target showing keyboard focus.
    pub focused: Option<Hit>,
    /// Whether the whole control is disabled.
    pub disabled: bool,
}

/// Paint a single geometry snapshot. The canvas is expected to be the geometry's square, and
/// clips anything outside it. Axes are painted back to front, and Home is painted last, exactly
/// matching [`PixelGeometry::hit`]. The host must arrange for repaint when its basis changes.
/// This direct canvas painter keeps legacy stem strokes. [`OrientationBox`](crate::orientation_widget::OrientationBox)
/// in a tree may instead request device-aligned orthogonal stems where its renderer supports them.
pub fn paint(canvas: &mut dyn Canvas, geometry: &PixelGeometry, theme: &Theme, state: PaintState) {
    paint_internal(&mut Direct(canvas), geometry, theme, state);
}

/// The public canvas path keeps the legacy stroke on any renderer.
pub(crate) struct Direct<'a>(pub(crate) &'a mut dyn Canvas);

impl StemCanvas for Direct<'_> {
    fn canvas(&mut self) -> &mut dyn Canvas {
        self.0
    }

    fn stem(&mut self, from: Point, to: Point, width: u32, color: fusuma_render::Color) {
        self.0
            .stroke_path(&[PathCmd::MoveTo(from), PathCmd::LineTo(to)], width, color);
    }
}

pub(crate) fn paint_internal(
    canvas: &mut dyn StemCanvas,
    geometry: &PixelGeometry,
    theme: &Theme,
    state: PaintState,
) {
    let colors = theme.colors;
    let point = |p: [i32; 2]| Point::new(p[0], p[1]);
    let centre = point(geometry.body_centre());
    let radius = geometry.body_radius();
    // The Bevy reference layers the disc over the scene instead of clearing it first.
    canvas
        .canvas()
        .fill_circle(centre, radius, colors.surface.with_alpha(184)); // 0.72
    let border = ((geometry.size() + 65) / 130).max(1);
    outline(
        canvas.canvas(),
        geometry.body_centre(),
        radius,
        border,
        colors.border_strong,
    );

    // Draw the stems first so a stem never obscures another axis's ball.
    for axis in geometry.placed() {
        let ink = match axis.axis {
            Axis::PosX | Axis::NegX => colors.danger,
            Axis::PosY | Axis::NegY => colors.success,
            Axis::PosZ | Axis::NegZ => colors.primary,
        };
        let ink = if matches!(axis.axis, Axis::NegX | Axis::NegY | Axis::NegZ) {
            ink.with_alpha(140) // 0.55
        } else {
            ink
        };
        let stem = ((u64::from(geometry.size()) * 3 + 50) / 100).max(3) as u32;
        canvas.stem(centre, point(axis.centre), stem, ink);
    }

    for axis in geometry.placed() {
        let target = Hit::Axis(axis.axis);
        let ink = if state.disabled {
            colors.text_disabled
        } else {
            match axis.axis {
                Axis::PosX | Axis::NegX => colors.danger,
                Axis::PosY | Axis::NegY => colors.success,
                Axis::PosZ | Axis::NegZ => colors.primary,
            }
        };
        let label = match axis.axis {
            Axis::PosX => Some("X"),
            Axis::PosY => Some("Y"),
            Axis::PosZ => Some("Z"),
            Axis::NegX | Axis::NegY | Axis::NegZ => None,
        };
        if let Some(label) = label {
            // Positive axes are filled and lettered; choose readable ink for each theme's tone.
            let fill = if state.pressed == Some(target) {
                colors.primary_active
            } else {
                ink
            };
            canvas
                .canvas()
                .fill_circle(point(axis.centre), axis.radius, fill);
            let text = TextStyle::new((axis.radius * 3 / 2).max(8), Colors::on(fill));
            let measured = canvas.canvas().measure_text(label, &text);
            canvas.canvas().draw_text(
                label,
                Point::new(
                    axis.centre[0].saturating_sub((measured.w / 2) as i32),
                    axis.centre[1].saturating_sub((measured.h / 2) as i32),
                ),
                &text,
            );
        } else {
            // Negative axes are hollow rings: the scene beneath is not knocked out.
            if state.hovered == Some(target) || state.pressed == Some(target) {
                canvas
                    .canvas()
                    .fill_circle(point(axis.centre), axis.radius, ink);
            }
            let r = axis.radius.min(i32::MAX as u32) as i32;
            let diameter = axis.radius.saturating_mul(2);
            let width = ((u64::from(axis.radius) * 34 + 50) / 100).max(2) as u32;
            canvas.canvas().stroke_rect(
                Rect::new(
                    axis.centre[0].saturating_sub(r),
                    axis.centre[1].saturating_sub(r),
                    diameter,
                    diameter,
                ),
                axis.radius,
                width,
                ink,
            );
        }
    }

    let home = geometry.home_centre();
    let radius = geometry.home_radius();
    let home_fill = if state.hovered == Some(Hit::Home) || state.pressed == Some(Hit::Home) {
        colors.surface_raised
    } else {
        colors.surface_raised.with_alpha(217) // 0.85
    };
    canvas.canvas().fill_circle(point(home), radius, home_fill);
    outline(canvas.canvas(), home, radius, border, colors.border);
    // A house outline works even when an icon font is unavailable.
    let r = (radius / 2).max(1) as i32;
    let path = [
        PathCmd::MoveTo(Point::new(home[0] - r, home[1])),
        PathCmd::LineTo(Point::new(home[0], home[1] - r)),
        PathCmd::LineTo(Point::new(home[0] + r, home[1])),
        PathCmd::LineTo(Point::new(home[0] + r, home[1] + r)),
        PathCmd::LineTo(Point::new(home[0] - r, home[1] + r)),
        PathCmd::Close,
    ];
    let home_ink = if state.disabled {
        colors.text_disabled
    } else if state.pressed == Some(Hit::Home) {
        colors.on_primary
    } else {
        colors.text
    };
    canvas.canvas().stroke_path(&path, 1, home_ink);
    // Draw focus last, including for an axis hidden behind another ball.
    match state.focused {
        Some(Hit::Home) => focus(canvas.canvas(), home, radius, colors.primary),
        Some(Hit::Body) => focus(
            canvas.canvas(),
            geometry.body_centre(),
            geometry.body_radius(),
            colors.primary,
        ),
        Some(Hit::Axis(which)) => {
            if let Some(axis) = geometry.placed().iter().find(|axis| axis.axis == which) {
                focus(canvas.canvas(), axis.centre, axis.radius, colors.primary);
            }
        }
        Some(Hit::Outside) | None => {}
    }
}

fn outline(
    canvas: &mut dyn Canvas,
    centre: [i32; 2],
    radius: u32,
    width: u32,
    color: fusuma_render::Color,
) {
    let r = radius.min(i32::MAX as u32) as i32;
    let side = radius.saturating_mul(2);
    canvas.stroke_rect(
        Rect::new(
            centre[0].saturating_sub(r),
            centre[1].saturating_sub(r),
            side,
            side,
        ),
        radius,
        width,
        color,
    );
}

pub(crate) fn focus(
    canvas: &mut dyn Canvas,
    centre: [i32; 2],
    radius: u32,
    color: fusuma_render::Color,
) {
    let r = radius.min(i32::MAX as u32) as i32;
    let side = radius.saturating_mul(2);
    canvas.stroke_rect(
        Rect::new(
            centre[0].saturating_sub(r),
            centre[1].saturating_sub(r),
            side,
            side,
        ),
        radius,
        2,
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orientation::{Axis, Basis};
    use crate::{MeasureCx, PaintCx, Style, Tree, Widget};
    use fusuma_render::{Probe, Size};

    struct Draw;
    static DRAW: Draw = Draw;

    impl Widget for Draw {
        type Props = ();
        type State = ();

        fn measure(&self, _: &MeasureCx<'_>, _: &(), _: &()) -> Size {
            Size::new(130, 130)
        }

        fn paint(&self, cx: &PaintCx<'_, (), ()>, canvas: &mut dyn Canvas) {
            let basis = Basis {
                right: [0.0, 1.0, 0.0],
                up: [0.0, 0.0, 1.0],
                back: [1.0, 0.0, 0.0],
            };
            let geometry = PixelGeometry::new(130, basis, Axis::ALL).unwrap();
            paint(canvas, &geometry, cx.theme, PaintState::default());
        }
    }

    #[test]
    fn translucent_disc_stems_and_home_preserve_scene_beneath() {
        use fusuma_render::{Color, Renderer};
        fn render(background: Color) -> (Color, Color, Color) {
            let mut tree = Tree::<4>::new();
            let root = tree.column(None, Style::new()).unwrap();
            tree.custom(Some(root), &DRAW, (), Style::new()).unwrap();
            let mut screen = sumie::new(140, 140).unwrap();
            screen.clear(background).unwrap();
            tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 140, 140));
            tree.paint(&mut screen, &Theme::DARK).unwrap();
            (
                screen.pixel(80, 100).unwrap(),
                screen.pixel(45, 65).unwrap(),
                screen.pixel(19, 9).unwrap(),
            )
        }
        let dark = render(Color::BLACK);
        let light = render(Color::WHITE);
        fn over(src: Color, dst: Color, alpha: u16) -> Color {
            let channel = |s: u8, d: u8| {
                ((u16::from(s) * alpha + u16::from(d) * (255 - alpha) + 127) / 255) as u8
            };
            Color::rgb(
                channel(src.r, dst.r),
                channel(src.g, dst.g),
                channel(src.b, dst.b),
            )
        }
        let c = Theme::DARK.colors;
        let dark_disc = over(c.surface, Color::BLACK, 184);
        let light_disc = over(c.surface, Color::WHITE, 184);
        assert_eq!(
            (dark.0, light.0),
            (dark_disc, light_disc),
            "0.72 backdrop over scene"
        );
        assert_eq!(
            (dark.1, light.1),
            (
                over(c.success, dark_disc, 140),
                over(c.success, light_disc, 140)
            ),
            "0.55 negative stem over disc"
        );
        assert_eq!(
            (dark.2, light.2),
            (
                over(c.surface_raised, Color::BLACK, 217),
                over(c.surface_raised, Color::WHITE, 217)
            ),
            "0.85 Home over scene outside the disc"
        );
    }

    #[test]
    fn canvas_paint_reaches_the_tree_renderer() {
        let mut tree = Tree::<4>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let control = tree.custom(Some(root), &DRAW, (), Style::new()).unwrap();
        let mut screen = sumie::new(140, 140).unwrap();
        tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 140, 140));
        let bounds = tree.rect(control).unwrap();
        assert_eq!((bounds.w, bounds.h), (130, 130));
        tree.paint(&mut screen, &Theme::DARK).unwrap();
        assert_ne!(
            screen.pixel(bounds.x + 65, bounds.y + 65),
            screen.pixel(bounds.x, bounds.y)
        );
    }
}
