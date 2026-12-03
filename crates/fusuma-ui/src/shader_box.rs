//! A box that a [`Shader`] paints: the shader contract of `fusuma_render::shader` as a widget.
//!
//! ```
//! use fusuma_render::{Color, Rect, ShaderCx, Size};
//! use fusuma_ui::{ShaderBox, ShaderProps, Style, Tree};
//!
//! /// Stripes that move: the colour is the place plus the time.
//! fn stripes(x: u32, y: u32, f: &ShaderCx) -> Color {
//!     let v = ((x + y + f.time_ms / 16) % 32) as u8 * 8;
//!     Color::rgb(v, 40, 255 - v)
//! }
//! static STRIPES: ShaderBox<fn(u32, u32, &ShaderCx) -> Color> = ShaderBox::new(stripes);
//!
//! let mut tree = Tree::<4>::new();
//! let root = tree.column(None, Style::new()).unwrap();
//! tree.custom(Some(root), &STRIPES, ShaderProps::new().radius(8).animated(), Style::new()).unwrap();
//! ```

use fusuma_render::{Rect, Shader, Size, Uniforms};

use crate::custom::{Canvas, Description, EventCx, MeasureCx, PaintCx, Widget};
use crate::semantic::Role;

/// What the view says about a [`ShaderBox`]: the corner radius, whether the clock runs, and three numbers the shader reads
/// as [`ShaderCx::params`] (0 to 2; the fourth is 0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShaderProps {
    look: u32,
    params: [i32; 3],
}

crate::pack_struct!(ShaderProps {
    look: u32,
    params: [i32; 3]
});

const ANIMATED: u32 = 1 << 31;

impl ShaderProps {
    /// Square corners, a stopped clock (the time is 0), no parameters.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            look: 0,
            params: [0; 3],
        }
    }

    /// With corners of `radius` pixels (at most 2^31 - 1).
    #[must_use]
    pub const fn radius(mut self, radius: u32) -> Self {
        self.look = (self.look & ANIMATED) | (radius & !ANIMATED);
        self
    }

    /// With the clock running: the time the shader sees counts the milliseconds the box has been shown and asks for a frame each
    /// time.
    #[must_use]
    pub const fn animated(mut self) -> Self {
        self.look |= ANIMATED;
        self
    }

    /// With parameter `index` (0 to 2) set; another index is ignored.
    #[must_use]
    pub const fn param(mut self, index: usize, value: i32) -> Self {
        if index < 3 {
            self.params[index] = value;
        }
        self
    }

    const fn corner(&self) -> u32 {
        self.look & !ANIMATED
    }

    const fn runs(&self) -> bool {
        self.look & ANIMATED != 0
    }
}

/// A widget that draws `S` over its whole box. Keep it in a `static` (`static FIRE: ShaderBox<Fire> = ShaderBox::new(Fire);`) and
/// put it in a tree with [`Tree::custom`](crate::Tree::custom) or a view's `widget`. Its size is 64 by 64 unless the style says
/// otherwise. It has no text form: in a text UI it is not drawn, and a screen reader hears a group.
#[derive(Debug)]
pub struct ShaderBox<S>(S);

impl<S> ShaderBox<S> {
    /// A box painted by `shader`.
    pub const fn new(shader: S) -> Self {
        Self(shader)
    }
}

impl<S: Shader + Sync + 'static> Widget for ShaderBox<S> {
    type Props = ShaderProps;
    /// The clock in milliseconds.
    type State = u32;
    const ANIMATED: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, _: &ShaderProps, _: &u32) -> Size {
        Size::new(64, 64)
    }

    fn paint(&self, cx: &PaintCx<'_, ShaderProps, u32>, canvas: &mut dyn Canvas) {
        let [a, b, c] = cx.props.params;
        let uniforms = Uniforms {
            time_ms: *cx.state,
            params: [a, b, c, 0],
        };
        canvas.draw_shader(
            Rect::new(0, 0, cx.size.w, cx.size.h),
            cx.props.corner(),
            &self.0,
            uniforms,
        );
    }

    fn tick(&self, cx: &mut EventCx<'_, ShaderProps, u32>, dt_ms: u32) -> bool {
        if !cx.props.runs() {
            return false;
        }
        *cx.state = cx.state.wrapping_add(dt_ms);
        true
    }

    fn describe(&self, _: &ShaderProps, _: &u32) -> Description {
        Description::new(Role::Group)
    }
}

// What the unused imports are for in the doc test above.

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use fusuma_render::{Color, Probe, Renderer, ShaderCx};
    use fusuma_render_vello_cpu::VelloCpu;

    use super::*;
    use crate::theme::Theme;
    use crate::tree::{Length, Style, Tree};

    const THEME: Theme = Theme::DARK;

    /// Red the time (a step of 10 ms a unit), green the first number, blue the second, and the third is the column.
    fn paint(x: u32, _y: u32, f: &ShaderCx) -> Color {
        Color::rgb(
            (f.time_ms / 10) as u8,
            f.params[0] as u8,
            (f.params[1] + f.params[2] * x as i32) as u8,
        )
    }
    static BOX: ShaderBox<fn(u32, u32, &ShaderCx) -> Color> = ShaderBox::new(paint);

    fn screen() -> VelloCpu {
        fusuma_render_vello_cpu::new(60, 60).unwrap()
    }

    fn build(props: ShaderProps) -> (Tree<4>, crate::NodeId) {
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        let id = t
            .custom(
                Some(root),
                &BOX,
                props,
                Style::new()
                    .width(Length::Fixed(20))
                    .height(Length::Fixed(20)),
            )
            .unwrap();
        (t, id)
    }

    fn draw(t: &mut Tree<4>, s: &mut VelloCpu) {
        t.update(s, &THEME, Rect::new(0, 0, 60, 60));
        s.clear(Color::BLACK).unwrap();
        t.paint(s, &THEME).unwrap();
    }

    #[test]
    fn the_props_are_the_radius_the_clock_and_three_numbers_and_nothing_leaks_between_them() {
        let p = ShaderProps::new()
            .radius(9)
            .animated()
            .param(0, -5)
            .param(2, 7)
            .param(3, 99);
        assert_eq!((p.corner(), p.runs(), p.params), (9, true, [-5, 0, 7]));
        // Setting the radius again keeps the clock; the biggest radius is cut to 31 bits.
        let q = p.radius(u32::MAX);
        assert_eq!((q.corner(), q.runs()), (u32::MAX >> 1, true));
        assert!(!ShaderProps::new().radius(3).runs());
        assert_eq!(ShaderProps::new(), ShaderProps::default());
        // It fits in a node.
        let mut words = [0u32; crate::PROPS_WORDS];
        crate::Pack::pack(&p, &mut words[..<ShaderProps as crate::Pack>::WORDS]);
        assert_eq!(
            <ShaderProps as crate::Pack>::unpack(&words[..<ShaderProps as crate::Pack>::WORDS]),
            p
        );
    }

    #[test]
    fn it_paints_the_shader_over_its_box_with_the_numbers_and_stands_still_unless_animated() {
        let (mut t, id) = build(ShaderProps::new().param(0, 200).param(1, 10).param(2, 5));
        let mut s = screen();
        draw(&mut t, &mut s);
        let at = t.rect(id).unwrap();
        assert_eq!((at.w, at.h), (20, 20));
        let c = s.pixel(at.x + 4, at.y + 3).unwrap();
        assert!(
            c.r < 3 && c.g.abs_diff(200) < 5 && c.b.abs_diff(30) < 9,
            "{c:?}"
        );
        assert!(
            s.pixel(at.x + 20, at.y + 3)
                .is_some_and(|c| c == Color::BLACK || c != Color::rgb(0, 200, 30))
        );
        // Time does not move it.
        assert!(!t.advance(&THEME, 500));
        assert_eq!(t.custom_state(id, &BOX), Some(0));
    }

    #[test]
    fn an_animated_box_counts_time_and_asks_for_frames_and_the_picture_follows() {
        let (mut t, id) = build(ShaderProps::new().animated());
        let mut s = screen();
        draw(&mut t, &mut s);
        let at = t.rect(id).unwrap();
        assert_eq!(s.pixel(at.x + 2, at.y + 2).unwrap().r, 0);
        assert!(t.advance(&THEME, 400));
        assert!(t.advance(&THEME, 100));
        assert_eq!(t.custom_state(id, &BOX), Some(500));
        assert!(t.needs_frame());
        draw(&mut t, &mut s);
        let c = s.pixel(at.x + 2, at.y + 2).unwrap();
        assert!(c.r.abs_diff(50) < 4, "500 ms is 50: {c:?}");
    }

    #[test]
    fn round_corners_show_what_is_behind_the_box() {
        let (mut t, id) = build(ShaderProps::new().radius(8).param(0, 255));
        let mut s = screen();
        draw(&mut t, &mut s);
        let at = t.rect(id).unwrap();
        assert_eq!(s.pixel(at.x, at.y).unwrap(), Color::BLACK);
        assert_ne!(
            s.pixel(at.x + 10, at.y + 10).unwrap(),
            THEME.colors.background
        );
    }
}
