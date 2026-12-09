//! A whole pixshade chain (a generator, then post effects) as a widget.
//!
//! A post effect reads the picture before it, so a chain cannot be drawn a pixel at a time the way [`PixShader`](crate::PixShader)
//! draws a generator: [`ChainBox`] renders the chain to a small picture and samples it up over its box, at most
//! [`LIGHT_HZ`](crate::LIGHT_HZ) times a second, on the CPU.

use core::cell::RefCell;

use fusuma_render::shader::{Shader, ShaderCx, Uniforms};
use fusuma_render::{Color, Rect, Size};
use fusuma_ui::{Canvas, Colors, Description, EventCx, MeasureCx, PaintCx, Role, Widget};
use pixshade::{Chain, Info, ShaderPalette, Vec3, cpu};

use crate::light::{sample, solved_at};
use crate::palette;

/// The most shaders in a [`ChainBox`]: a generator and three post effects (a node's props hold four numbers).
pub const CHAIN_MAX: usize = 4;

/// The most rendered pixels along one side: a box is rendered at a coarser grid than its own.
const MAX_SIDE: u32 = 160;

/// How many boxes keep their last picture: more chain boxes than this on one screen render on every frame.
const KEPT: usize = 8;

/// The props of a [`ChainBox`] that plays `chain`: each shader's place in pixshade's catalogue, counted from 1, then zeros.
/// `None` for a chain of more than [`CHAIN_MAX`] shaders.
#[must_use]
pub fn chain_props(chain: &Chain) -> Option<[u16; CHAIN_MAX]> {
    let shaders = chain.shaders();
    if shaders.len() > CHAIN_MAX {
        return None;
    }
    let mut out = [0u16; CHAIN_MAX];
    for (slot, s) in out.iter_mut().zip(shaders) {
        let at = pixshade::catalog().iter().position(|i| i.id == s.id)?;
        *slot = u16::try_from(at + 1).ok()?;
    }
    Some(out)
}

/// The chain `props` mean, or `None` when they are no chain (all zeros, a number past the catalogue, a post effect first).
fn chain_of(props: &[u16; CHAIN_MAX]) -> Option<Chain> {
    let mut shaders: Vec<&'static Info> = Vec::with_capacity(CHAIN_MAX);
    for n in props.iter().take_while(|n| **n != 0) {
        shaders.push(pixshade::catalog().get(usize::from(*n) - 1)?);
    }
    Chain::of(&shaders).ok()
}

/// What a picture depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    props: [u16; CHAIN_MAX],
    w: u32,
    h: u32,
    ms: u32,
    pal: ShaderPalette,
}

impl Key {
    fn new(props: [u16; CHAIN_MAX], box_w: u32, box_h: u32, ms: u32, colors: &Colors) -> Self {
        let step = box_w.max(box_h).div_ceil(MAX_SIDE).max(1);
        Self {
            props,
            w: (box_w / step).max(1),
            h: (box_h / step).max(1),
            ms,
            pal: palette(colors),
        }
    }

    /// The same box playing the same chain, at whatever time.
    fn same_box(&self, o: &Self) -> bool {
        Self { ms: 0, ..*self } == Self { ms: 0, ..*o }
    }
}

/// A rendered chain: a picture a shader can sample.
#[derive(Clone, Debug, Default, PartialEq)]
struct Picture {
    w: u32,
    h: u32,
    px: Vec<Vec3>,
}

impl Shader for Picture {
    fn shade(&self, x: u32, y: u32, frame: &ShaderCx) -> Color {
        sample(&self.px, self.w, self.h, x, y, frame)
    }
}

/// The pictures of the chain boxes on screen, newest last, kept by the thread that paints.
#[derive(Debug, Default)]
struct Work {
    kept: Vec<(Key, Picture)>,
    /// Renders so far (tests count them).
    renders: u32,
}

impl Work {
    /// The picture of `key`, rendered only when its box does not show it already. `None` when the props are no chain.
    fn picture(&mut self, key: Key) -> Option<&Picture> {
        let at = self.kept.iter().position(|(k, _)| k.same_box(&key));
        let fresh = at.is_some_and(|i| self.kept[i].0 == key);
        if !fresh {
            let chain = chain_of(&key.props)?;
            let secs = key.ms as f32 / 1000.0;
            let px = cpu::render_float(&chain, key.w, key.h, secs, 1.0, &key.pal);
            let picture = Picture {
                w: key.w,
                h: key.h,
                px,
            };
            self.renders += 1;
            if let Some(i) = at {
                self.kept.remove(i);
            } else if self.kept.len() >= KEPT {
                self.kept.remove(0);
            }
            self.kept.push((key, picture));
        }
        let i = self.kept.iter().position(|(k, _)| *k == key)?;
        Some(&self.kept[i].1)
    }
}

thread_local! {
    static WORK: RefCell<Work> = RefCell::new(Work::default());
}

/// A widget that plays a pixshade chain over its box, in the colours of the theme it is drawn in: a generator and up to three
/// post effects, `neon_grid|crt|vignette`. Props: [`chain_props`] of the chain (props that are no chain paint nothing).
///
/// ```
/// use fusuma_pixshade::ChainBox;
///
/// static CHAIN: ChainBox = ChainBox;
/// let props = ChainBox::parse("neon_grid|crt|vignette").expect("a chain of four shaders at most");
/// // in a view: widget::<ChainBox, Msg>(&CHAIN, props)
/// assert_ne!(props[0], 0);
/// assert_eq!(ChainBox::parse("crt"), None, "a post effect cannot come first");
/// ```
///
/// It renders on the CPU (all cores), at no more than 160 pixels a side and 30 times a second, and only while it is shown; a
/// generator alone is cheaper as a [`PixBox`](crate::PixBox), which renders only the pixels that are drawn. 64 by 64 unless the
/// style says otherwise.
#[derive(Clone, Copy, Debug)]
pub struct ChainBox;

impl ChainBox {
    /// The props for a chain written as text (`"neon_grid|crt"`): [`chain_props`] of what [`Chain::parse`] reads. `None` when
    /// the text is no chain or names more than [`CHAIN_MAX`] shaders.
    #[must_use]
    pub fn parse(text: &str) -> Option<[u16; CHAIN_MAX]> {
        chain_props(&Chain::parse(text).ok()?)
    }
}

impl Widget for ChainBox {
    type Props = [u16; CHAIN_MAX];
    /// The clock in milliseconds.
    type State = u32;
    const ANIMATED: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, _: &Self::Props, _: &u32) -> Size {
        Size::new(64, 64)
    }

    fn paint(&self, cx: &PaintCx<'_, Self::Props, u32>, canvas: &mut dyn Canvas) {
        let at = solved_at(*cx.state);
        let key = Key::new(*cx.props, cx.size.w, cx.size.h, at, &cx.theme.colors);
        let rect = Rect::new(0, 0, cx.size.w, cx.size.h);
        WORK.with(|work| {
            // a chain box painted from inside another one's paint gets a picture of its own
            let mut own = Work::default();
            let mut shared = work.try_borrow_mut();
            let work = shared.as_deref_mut().unwrap_or(&mut own);
            if let Some(picture) = work.picture(key) {
                canvas.draw_shader(rect, 8, picture, Uniforms::at(0));
            }
        });
    }

    fn tick(&self, cx: &mut EventCx<'_, Self::Props, u32>, dt_ms: u32) -> bool {
        *cx.state = cx.state.wrapping_add(dt_ms);
        true
    }

    fn describe(&self, _: &Self::Props, _: &u32) -> Description {
        Description::new(Role::Group)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_ui::Theme;

    fn props(text: &str) -> [u16; CHAIN_MAX] {
        chain_props(&Chain::parse(text).unwrap()).unwrap()
    }

    #[test]
    fn props_name_a_chain_and_come_back_as_the_same_chain() {
        for text in ["bars", "neon_grid|crt", "plasma|crt|vignette|negative"] {
            assert_eq!(chain_of(&props(text)).unwrap().text(), text);
        }
        assert_eq!(props("bars")[1..], [0, 0, 0]);
        // five shaders do not fit; nothing, a number past the catalogue and a post effect first are no chain
        let five = Chain::parse("plasma|crt|vignette|negative|dither").unwrap();
        assert_eq!(chain_props(&five), None);
        assert!(chain_of(&[0; CHAIN_MAX]).is_none());
        assert!(chain_of(&[u16::MAX, 0, 0, 0]).is_none());
        let crt = props("bars|crt")[1];
        assert!(chain_of(&[crt, 0, 0, 0]).is_none());
        // what follows the first zero is not read
        let bars = props("bars")[0];
        assert_eq!(chain_of(&[bars, 0, crt, 0]).unwrap().text(), "bars");
        assert_eq!(
            ChainBox::parse("neon_grid|crt"),
            Some(props("neon_grid|crt"))
        );
        assert_eq!(ChainBox::parse("nope"), None);
        assert_eq!(ChainBox::parse("plasma|crt|vignette|negative|dither"), None);
        static BOX: ChainBox = ChainBox;
        let _ = fusuma_ui::Handle::new(&BOX);
    }

    #[test]
    fn it_shows_what_pixshade_renders_in_the_theme_s_colours() {
        let colors = Theme::DARK.colors;
        let mut work = Work::default();
        let chain = Chain::parse("neon_grid|crt").unwrap();
        let key = Key::new(props("neon_grid|crt"), 48, 30, 1500, &colors);
        let want = cpu::render(&chain, 48, 30, 1.5, 1.0, &palette(&colors));
        let frame = ShaderCx::new(48, 30, &Uniforms::at(0));
        let picture = work.picture(key).unwrap().clone();
        for (x, y) in [(0, 0), (7, 3), (47, 29), (24, 15)] {
            let i = ((y * 48 + x) * 4) as usize;
            let c = picture.shade(x, y, &frame);
            assert_eq!(
                [c.b, c.g, c.r],
                [want[i], want[i + 1], want[i + 2]],
                "{x},{y}"
            );
        }
        // the post effect is in the picture: it is not the generator alone
        let alone = Key::new(props("neon_grid"), 48, 30, 1500, &colors);
        assert_ne!(*work.picture(alone).unwrap(), picture);
        // and another theme is another picture
        let light = Key::new(props("neon_grid|crt"), 48, 30, 1500, &Theme::LIGHT.colors);
        assert_ne!(*work.picture(light).unwrap(), picture);
    }

    #[test]
    fn a_big_box_is_rendered_small_and_each_box_at_its_own_rate() {
        let colors = Theme::DARK.colors;
        let key = |text: &str, ms| Key::new(props(text), 1600, 900, solved_at(ms), &colors);
        assert_eq!((key("bars", 0).w, key("bars", 0).h), (160, 90));
        let mut work = Work::default();
        // two boxes, three frames inside one step of the clock, then one frame in the next step
        for ms in [1000, 1008, 1016, 1040] {
            for text in ["bars", "plasma|vignette"] {
                assert!(work.picture(key(text, ms)).is_some());
            }
        }
        assert_eq!(work.renders, 4);
        assert_eq!(work.kept.len(), 2);
        // props that are no chain render nothing and keep nothing
        let none = Key::new([0; CHAIN_MAX], 64, 64, 0, &colors);
        assert!(work.picture(none).is_none());
        assert_eq!((work.renders, work.kept.len()), (4, 2));
        // more boxes than are kept still paint
        for n in 0..(KEPT as u32 + 3) {
            let k = Key::new(props("bars"), 40 + n, 30, 0, &colors);
            assert!(work.picture(k).is_some());
        }
        assert_eq!(work.kept.len(), KEPT);
    }
}
