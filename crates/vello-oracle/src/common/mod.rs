//! What the CPU backend shares with the GPU one it came with: the `Renderer` implementation, generic over a recording
//! scene.

mod font;

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::convert::Infallible;

use embedded_graphics::{
    Pixel,
    geometry::{OriginDimensions, Size as EgSize},
    mono_font::MonoTextStyle,
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Drawable, Point as EgPoint},
    text::{Baseline, Text},
};
pub use font::{MAX_SCALE, font_for, font_for_char, runs, scaled_text_size, text_scale, text_size};
pub use fusuma_render::BlendMode;

/// A clip or group still open: its rect, the transform it began under, its fade and blend mode if it is a group, and its corner radius.
pub type OpenClip = (kurbo::Rect, kurbo::Affine, Option<Layer>, Edge);

/// A group of drawing that is composed as one when it ends.
#[derive(Clone, Debug)]
pub enum Layer {
    /// Shown at this opacity (0 to 1) with this blend mode.
    Fade(f32, BlendMode),
    /// Blurred, with this standard deviation in pixels.
    Blur(f32),
    /// Shown through a mask the size of the surface, in device pixels.
    Mask(vello_common::mask::Mask),
}

/// The arguments of a context's `push_layer` for `layer` cut to `rect`: the clip path, the blend mode, the opacity, the mask
/// and the filter.
#[must_use]
pub fn layer_args(
    rect: &kurbo::Rect,
    layer: &Layer,
) -> (
    BezPath,
    Option<peniko::BlendMode>,
    Option<f32>,
    Option<vello_common::mask::Mask>,
    Option<vello_common::filter_effects::Filter>,
) {
    let path = kurbo::Shape::to_path(rect, 0.1);
    match layer {
        Layer::Fade(o, mode) => (path, Some(peniko_blend(*mode)), Some(*o), None, None),
        Layer::Blur(sigma) => (
            path,
            None,
            None,
            None,
            Some(vello_common::filter_effects::Filter::from_function(
                vello_common::filter_effects::FilterFunction::Blur { radius: *sigma },
            )),
        ),
        Layer::Mask(m) => (path, None, None, Some(m.clone()), None),
    }
}

/// The edge of a clip: straight, with rounded corners, or following a path.
#[derive(Clone, Debug, PartialEq)]
pub enum Edge {
    /// The rectangle itself.
    Square,
    /// The rectangle with its corners rounded by this radius.
    Round(f64),
    /// A path (the rectangle is its bounding box).
    Path(alloc::sync::Arc<BezPath>),
}

/// The path a clip of this rectangle and edge cuts to, or `None` for a plain rectangle.
#[must_use]
pub fn clip_path_of(rect: &kurbo::Rect, edge: &Edge) -> Option<BezPath> {
    match edge {
        Edge::Square => None,
        Edge::Round(r) if *r > 0.0 => Some(kurbo::RoundedRect::from_rect(*rect, *r).to_path(0.1)),
        Edge::Round(_) => None,
        Edge::Path(p) => Some((**p).clone()),
    }
}
use fusuma_render::{
    Capabilities, Color, Error, Image, PathCmd, Point, Probe, Rect, Renderer, Size, TextStyle,
    left_edge,
};
pub use vello_common::{
    color, kurbo,
    paint::{ImageSource, PaintType},
    peniko,
    pixmap::Pixmap,
};
use vello_common::{
    kurbo::{Affine, BezPath, Circle, Join, RoundedRect, Shape, Stroke},
    paint::Image as PaintImage,
    peniko::{ImageAlphaType, ImageQuality, ImageSampler},
    pixmap::PixelMetadata,
};

/// Shapes reaching farther than this many pixels from the origin (after the translation) are not
/// drawn, except plain rectangles, which are clipped exactly. Vello rasterizes in `f32`, which loses
/// all precision at huge coordinates; no surface is anywhere near this size.
const BAND: i64 = 1 << 20;

/// Surfaces are at most this many pixels on a side (Vello uses `u16`).
pub const MAX_SIDE: u32 = u16::MAX as u32;

/// How many nested `save` calls the renderer allows.
pub const STATE_DEPTH: usize = 64;

/// How many layers ([`Renderer::push_layer`]) may be open at once.
pub const LAYER_DEPTH: usize = 16;

/// A layer that was begun and not yet ended.
#[derive(Clone, Copy, Debug)]
struct Group {
    /// Whether the scene has a group for it (not for one at full strength, out of sight, or that a `restore` ended).
    open: bool,
    /// How many clips the state had pushed when it began: the clips after it end before it does.
    pushed: u32,
    /// How deep the `save` stack was when it began.
    depth: usize,
}

fn in_band(v: i64) -> bool {
    (-BAND..=BAND).contains(&v)
}

/// A recording drawing surface: what a Vello context can do, as seen by the shared backend.
///
/// The CPU and the GPU contexts have the same drawing methods, so implementing this is a thin layer.
/// Every method that changes the picture must make the next [`pixels`](Self::pixels) call redraw.
pub trait Scene {
    /// Width and height in pixels.
    fn size(&self) -> (u16, u16);

    /// Forgets everything drawn so far and resets the transform, the paint and the stroke.
    fn reset(&mut self);

    /// Whether the pixels survive a [`reset`](Self::reset), so the next frame can draw only what changed over them
    /// (the CPU scene). False when every frame is rendered from nothing (the GPU scene).
    fn retains_picture(&self) -> bool {
        true
    }

    /// Moves the origin: everything drawn afterwards, and clips pushed afterwards, are shifted.
    fn set_translation(&mut self, dx: f64, dy: f64);

    /// What the next shapes are painted with.
    fn set_paint(&mut self, paint: PaintType);

    /// A transform of the paint (an image or a gradient) relative to the shape, replacing any
    /// earlier one; `Affine::IDENTITY` resets it.
    fn set_paint_transform(&mut self, transform: Affine);

    /// How an image is handed to the renderer. A CPU scene takes the pixels as they are (the
    /// default); a GPU scene uploads them to a texture and returns a handle to it.
    fn image_source(&mut self, pixmap: Arc<Pixmap>) -> ImageSource {
        ImageSource::Pixmap(pixmap)
    }

    /// Fills a rectangle.
    fn fill_rect(&mut self, rect: &kurbo::Rect);

    /// Fills a path with the even-odd rule.
    fn fill_path(&mut self, path: &BezPath);

    /// Strokes a path, `width` pixels wide, with mitered joins and flat ends.
    fn stroke_path(&mut self, path: &BezPath, width: f64);

    /// Limits drawing to `rect` (in the current translated space) until the matching
    /// [`pop_clip`](Self::pop_clip).
    fn push_clip(&mut self, rect: &kurbo::Rect);

    /// Ends the innermost clip.
    fn pop_clip(&mut self);

    /// Like [`push_clip`](Self::push_clip), with the corners rounded by `radius`; ended by [`pop_clip`](Self::pop_clip). The
    /// default clips to the rectangle.
    fn push_rounded_clip(&mut self, rect: &kurbo::Rect, radius: f64) {
        let _ = radius;
        self.push_clip(rect);
    }

    /// Like [`push_clip`](Self::push_clip), cut to the inside of `path`; ended by [`pop_clip`](Self::pop_clip). The default clips
    /// to the path's bounding box.
    fn push_path_clip(&mut self, path: &alloc::sync::Arc<BezPath>) {
        self.push_clip(&kurbo::Shape::bounding_box(&**path));
    }

    /// Whether [`push_group`](Self::push_group) works. The default cannot.
    fn has_groups(&self) -> bool {
        false
    }

    /// Begins a group that is cut to `rect` (in the current translated space) and shows at `opacity` (0 to 1) as one,
    /// until the matching [`pop_group`](Self::pop_group). Clips and groups end in the order they began, last first.
    /// Returns false when this scene cannot (the default), and then nothing was begun.
    fn push_group(
        &mut self,
        rect: &kurbo::Rect,
        opacity: f32,
        mode: fusuma_render::BlendMode,
    ) -> bool {
        let _ = (rect, opacity, mode);
        false
    }

    /// Begins a group like [`push_group`](Self::push_group) that is blurred or shown through a mask instead of faded. Returns
    /// false when this scene cannot (the default).
    fn push_special(&mut self, rect: &kurbo::Rect, layer: &Layer) -> bool {
        let _ = (rect, layer);
        false
    }

    /// Ends the innermost group.
    fn pop_group(&mut self) {}

    /// Whether this scene can draw glyph runs. Vector text is used (for measuring as well as drawing) only when
    /// it can, so the size a text was measured at is the size it is drawn at. The default cannot.
    #[cfg(feature = "text")]
    fn can_draw_glyphs(&self) -> bool {
        false
    }

    /// Fills glyphs of `font` at `size` pixels per em with the current paint, `glyphs` placed relative to
    /// `origin` (in the current translated space). Returns false when this scene cannot draw glyphs, and the
    /// caller draws the bitmap font instead. The default cannot.
    #[cfg(feature = "text")]
    fn draw_glyphs(
        &mut self,
        font: &fusuma_text::FontData,
        size: f32,
        glyphs: &[fusuma_text::Glyph],
        origin: (f64, f64),
    ) -> bool {
        let _ = (font, size, glyphs, origin);
        false
    }

    /// Says that only `region` (x, y, width, height) of the next frame matters: a frame that redraws one button does
    /// not need the rest of the surface rasterised. A scene that can render a part of itself then does only that, and
    /// [`pixels`](Self::pixels) is valid inside the region (what is outside it is left as the last frame had it, or
    /// empty if it never was drawn). The hint lasts for one frame: [`reset`](Self::reset) forgets it. The default
    /// ignores it, which is always correct, only slower.
    fn set_damage(&mut self, region: (i32, i32, u32, u32)) {
        let _ = region;
    }

    /// Adds `region` to the parts of the next frame that matter (see [`set_damage`](Self::set_damage), which only
    /// applies when nothing was added). The default ignores it.
    fn add_damage(&mut self, region: (i32, i32, u32, u32)) {
        let _ = region;
    }

    /// Moves the picture already rendered inside `region` down by `dy` rows before this frame's damage is
    /// rendered, and returns true; false when the scene cannot, and then nothing was changed. It is only valid
    /// together with [`add_damage`](Self::add_damage) for the parts that moved in, so the default cannot.
    fn shift(&mut self, region: (i32, i32, u32, u32), dy: i32) -> bool {
        let _ = (region, dy);
        false
    }

    /// The whole surface as premultiplied RGBA, 4 bytes per pixel, row by row, rendering first if
    /// anything changed since the last call.
    fn pixels(&mut self) -> &[u8];
}

#[derive(Clone, Copy, Debug)]
struct State {
    /// The visible area in device space.
    clip: Rect,
    tx: i32,
    ty: i32,
    /// How many clips this state has pushed on the scene.
    pushed: u32,
}

#[derive(Debug)]
struct Inner<S> {
    scene: S,
    size: Size,
    state: State,
    stack: Vec<State>,
    groups: Vec<Group>,
    /// Vector fonts, set up on first use.
    #[cfg(feature = "text")]
    text: Option<fusuma_text::TextEngine>,
    /// Which linked family draws each font role.
    #[cfg(feature = "text")]
    fonts: fusuma_text::FontSet,
}

/// The Fusuma renderer on a Vello scene.
#[derive(Debug)]
pub struct Backend<S: Scene> {
    inner: RefCell<Inner<S>>,
}

fn kurbo_rect(r: Rect) -> kurbo::Rect {
    kurbo::Rect::new(
        f64::from(r.x),
        f64::from(r.y),
        f64::from(r.x) + f64::from(r.w),
        f64::from(r.y) + f64::from(r.h),
    )
}

fn solid(c: Color) -> PaintType {
    PaintType::Solid(color::AlphaColor::from_rgba8(c.r, c.g, c.b, c.a))
}

fn rounded(rect: Rect, r: u32) -> BezPath {
    RoundedRect::new(
        f64::from(rect.x),
        f64::from(rect.y),
        f64::from(rect.x) + f64::from(rect.w),
        f64::from(rect.y) + f64::from(rect.h),
        f64::from(r),
    )
    .to_path(0.1)
}

/// Converts a path. A path that draws before its first `MoveTo`, or after a `Close`, starts at the
/// point where the last one ended (the origin at first), as in the integer backend; `kurbo`
/// panics on such a path, so the start is made explicit.
fn to_path(path: &[PathCmd], shift: f64) -> BezPath {
    let f = |p: Point| kurbo::Point::new(f64::from(p.x) + shift, f64::from(p.y) + shift);
    let mut b = BezPath::new();
    let mut cur = f(Point::new(0, 0));
    let mut start = cur;
    let mut open = false;
    for cmd in path {
        if !open && !matches!(cmd, PathCmd::MoveTo(_) | PathCmd::Close) {
            b.move_to(cur);
            open = true;
        }
        match *cmd {
            PathCmd::MoveTo(p) => {
                cur = f(p);
                start = cur;
                b.move_to(cur);
                open = true;
            }
            PathCmd::LineTo(p) => {
                cur = f(p);
                b.line_to(cur);
            }
            PathCmd::QuadTo(c, p) => {
                cur = f(p);
                b.quad_to(f(c), cur);
            }
            PathCmd::CubicTo(c1, c2, p) => {
                cur = f(p);
                b.curve_to(f(c1), f(c2), cur);
            }
            PathCmd::Close => {
                if open {
                    b.close_path();
                }
                cur = start;
                open = false;
            }
        }
    }
    b
}

impl<S: Scene> Backend<S> {
    /// Draws on `scene`.
    pub fn new(scene: S) -> Self {
        let (w, h) = scene.size();
        let size = Size::new(u32::from(w), u32::from(h));
        let state = State {
            clip: Rect::new(0, 0, size.w, size.h),
            tx: 0,
            ty: 0,
            pushed: 0,
        };
        Self {
            inner: RefCell::new(Inner {
                scene,
                size,
                state,
                stack: Vec::new(),
                groups: Vec::new(),
                #[cfg(feature = "text")]
                text: None,
                #[cfg(feature = "text")]
                fonts: fusuma_text::FontSet::default_set(),
            }),
        }
    }

    /// Draws the font roles with `set`'s families from now on; a role without one is the bitmap font.
    #[cfg(feature = "text")]
    pub fn set_fonts(&mut self, set: fusuma_text::FontSet) {
        let i = self.inner.get_mut();
        i.fonts = set;
        if let Some(engine) = i.text.as_mut() {
            engine.set_fonts(set);
        }
    }

    /// Adds the font file `data` behind every font role (see `fusuma_text::TextEngine::add_fallback`); false when it
    /// holds no font.
    #[cfg(feature = "text")]
    pub fn add_fallback_font(&mut self, data: &'static [u8]) -> bool {
        self.inner.get_mut().engine().add_fallback(data)
    }

    /// Runs `f` on the scene, for what is specific to it: a PNG, a GPU texture, a render setting.
    pub fn with_scene<T>(&self, f: impl FnOnce(&mut S) -> T) -> T {
        f(&mut self.inner.borrow_mut().scene)
    }

    /// Draws an image the scene already holds (`source`, `size` pixels: a GPU texture made by the host, see
    /// `GpuScene::external_texture`) stretched over `rect`, with no copy of its pixels through the CPU. `smooth` blends
    /// neighbouring pixels when the size differs; otherwise the nearest one is taken. The clip and the translation
    /// apply, like for [`Renderer::draw_image`].
    ///
    /// # Errors
    /// Never fails today; the result matches the other drawing calls.
    pub fn draw_source(
        &mut self,
        source: ImageSource,
        size: (u32, u32),
        rect: Rect,
        smooth: bool,
    ) -> Result<(), Error<Infallible>> {
        let i = self.inner.get_mut();
        if i.hidden() || rect.is_empty() || size.0 == 0 || size.1 == 0 || !i.rect_ok(rect) {
            return Ok(());
        }
        let paint = PaintImage {
            image: source,
            sampler: ImageSampler {
                quality: if smooth {
                    ImageQuality::Medium
                } else {
                    ImageQuality::Low
                },
                ..ImageSampler::default()
            },
        };
        let (x, y) = (f64::from(rect.x), f64::from(rect.y));
        let to = Affine::translate((x, y))
            * Affine::scale_non_uniform(
                f64::from(rect.w) / f64::from(size.0),
                f64::from(rect.h) / f64::from(size.1),
            );
        i.scene.set_paint(PaintType::Image(paint));
        i.scene.set_paint_transform(to);
        i.scene.fill_rect(&kurbo::Rect::new(
            x,
            y,
            x + f64::from(rect.w),
            y + f64::from(rect.h),
        ));
        i.scene.set_paint_transform(Affine::IDENTITY);
        Ok(())
    }

    /// Gives the scene back.
    pub fn into_scene(self) -> S {
        self.inner.into_inner().scene
    }
}

/// Explicit em and tracking share one request across drawing, measurement and editing.
/// Legacy styles ignore tracking as specified by `TextStyle`. An icon keeps the icon grid its
/// face asks for (one line-height square per glyph, as `TextStyle` allows an icon backend):
/// the shaper refuses explicit metrics for icons, so asking for them would silently drop the
/// icon font and draw the characters with the bitmap font instead.
#[cfg(feature = "text")]
fn text_spacing(style: &TextStyle) -> Option<fusuma_text::TextSpacing> {
    if style.font == fusuma_render::Font::Icons {
        return None;
    }
    style.font_size.map(|em| {
        fusuma_text::TextSpacing::new(
            fusuma_text::TextMetrics::new(em, style.size),
            style.tracking_64,
        )
    })
}

impl<S: Scene> Inner<S> {
    fn sync_transform(&mut self) {
        self.scene
            .set_translation(f64::from(self.state.tx), f64::from(self.state.ty));
    }

    fn hidden(&self) -> bool {
        self.state.clip.is_empty()
    }

    /// The text engine, made on first use.
    #[cfg(feature = "text")]
    fn engine(&mut self) -> &mut fusuma_text::TextEngine {
        let fonts = self.fonts;
        self.text.get_or_insert_with(|| {
            let mut engine = fusuma_text::TextEngine::new();
            engine.set_fonts(fonts);
            engine
        })
    }

    /// The size of `text` in a vector font, if the style asks for one that is bundled.
    #[cfg(feature = "text")]
    fn measure_vector_text(&mut self, text: &str, style: &TextStyle) -> Option<Size> {
        if !self.scene.can_draw_glyphs() {
            return None;
        }
        match text_spacing(style) {
            Some(spacing) => self
                .engine()
                .measure_with_spacing(text, style.font, spacing),
            None => self.engine().measure(text, style.font, style.size),
        }
    }

    /// The shaped answers for the caret and selection: `None` when the text is drawn with the bitmap font.
    #[cfg(feature = "text")]
    fn shaped<T>(
        &mut self,
        ask: impl FnOnce(&mut fusuma_text::TextEngine) -> Option<T>,
    ) -> Option<T> {
        if !self.scene.can_draw_glyphs() {
            return None;
        }
        ask(self.engine())
    }

    /// Draws `text` with a vector font when the style asks for one that is bundled and the scene can draw
    /// glyphs; false means the caller draws the bitmap font.
    #[cfg(feature = "text")]
    fn draw_vector_text(&mut self, text: &str, at: Point, style: &TextStyle) -> bool {
        // Glyph positions are `f32`, which keeps whole pixels only up to about 16 million.
        let far = |v: i32| i64::from(v).abs() > 1 << 22;
        if !self.scene.can_draw_glyphs() {
            return false;
        }
        let laid = match text_spacing(style) {
            Some(spacing) => self.engine().layout_with_spacing(text, style.font, spacing),
            None => self.engine().layout(text, style.font, style.size),
        };
        let Some(laid) = laid.cloned() else {
            return false;
        };
        let left = left_edge(at.x, laid.size.w, style.align);
        if far(left) || far(at.y) {
            return true;
        }
        self.scene.set_paint(solid(style.color));
        let origin = (f64::from(left), f64::from(at.y));
        laid.runs
            .iter()
            .all(|r| self.scene.draw_glyphs(&r.font, r.size, &r.glyphs, origin))
    }

    /// Fills in the closed shapes of the icons of `text` that ask to be filled (the font drew their strokes).
    #[cfg(feature = "icons")]
    fn fill_icons(&mut self, text: &str, at: Point, style: &TextStyle) {
        use fusuma_icons::{Cmd, GRID, Icon, Part, Pt, STROKE};
        let n = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
        let size = f64::from(style.size);
        let left = left_edge(at.x, n.saturating_mul(style.size), style.align);
        if i64::from(left).abs() > 1 << 22 || i64::from(at.y).abs() > 1 << 22 {
            return;
        }
        let k = size / f64::from(GRID);
        for (j, c) in text.chars().enumerate() {
            if !Icon::is_filled_glyph(c) {
                continue;
            }
            let Some(shapes) = Icon::from_glyph(c).and_then(Icon::shapes) else {
                continue;
            };
            let (ox, oy) = (f64::from(left) + size * j as f64, f64::from(at.y));
            let pt = |p: Pt| kurbo::Point::new(ox + f64::from(p.x) * k, oy + f64::from(p.y) * k);
            let path = |shape: fusuma_icons::Shape<'_>| {
                let mut path = BezPath::new();
                for cmd in shape {
                    match cmd {
                        Cmd::Move(p) => path.move_to(pt(p)),
                        Cmd::Line(p) => path.line_to(pt(p)),
                        Cmd::Cubic(a, b, p) => path.curve_to(pt(a), pt(b), pt(p)),
                        Cmd::Close => path.close_path(),
                    }
                }
                path
            };
            // The font drew every stroke in the colour; fill the solid shapes, then cut the details out in the colour
            // behind (an icon with details and no such colour stays an outline).
            self.scene.set_paint(solid(style.color));
            for (shape, part) in shapes.parts() {
                if let Part::Solid { holes } = part
                    && (!holes || style.knockout.is_some())
                {
                    self.scene.fill_path(&path(shape));
                }
            }
            let Some(knock) = style.knockout else {
                continue;
            };
            self.scene.set_paint(solid(knock));
            for (shape, part) in shapes.parts() {
                if part == Part::Detail {
                    let p = path(shape.clone());
                    if shape.is_closed() {
                        self.scene.fill_path(&p);
                    }
                    self.scene.stroke_path(&p, f64::from(STROKE) * k);
                }
            }
        }
    }

    /// Whether a local point, once translated, is inside the safe band.
    fn point_ok(&self, x: i64, y: i64) -> bool {
        in_band(x + i64::from(self.state.tx)) && in_band(y + i64::from(self.state.ty))
    }

    fn rect_ok(&self, r: Rect) -> bool {
        self.point_ok(i64::from(r.x), i64::from(r.y))
            && self.point_ok(i64::from(r.right()), i64::from(r.bottom()))
    }

    fn path_ok(&self, path: &[PathCmd]) -> bool {
        path.iter().all(|cmd| {
            let ok = |p: &Point| self.point_ok(i64::from(p.x), i64::from(p.y));
            match cmd {
                PathCmd::MoveTo(a) | PathCmd::LineTo(a) => ok(a),
                PathCmd::QuadTo(a, b) => ok(a) && ok(b),
                PathCmd::CubicTo(a, b, c) => ok(a) && ok(b) && ok(c),
                PathCmd::Close => true,
            }
        })
    }

    /// The part of `rect` (local space) that is visible, in local space.
    /// A mask the size of the surface, of `alpha` (`rect.w * rect.h` coverage values, row by row) placed where `rect` is on the
    /// device, and nothing anywhere else; `None` when `alpha` is not that size or the surface has none.
    fn mask_of(&self, rect: Rect, alpha: &[u8]) -> Option<vello_common::mask::Mask> {
        let (w, h) = self.scene.size();
        let (rw, rh) = (rect.w as usize, rect.h as usize);
        if rw == 0 || rh == 0 || alpha.len() != rw * rh || w == 0 || h == 0 {
            return None;
        }
        let mut data = alloc::vec![0u8; usize::from(w) * usize::from(h)];
        let (ox, oy) = (
            i64::from(rect.x) + i64::from(self.state.tx),
            i64::from(rect.y) + i64::from(self.state.ty),
        );
        for (row, line) in alpha.chunks_exact(rw).enumerate() {
            let y = oy + row as i64;
            if !(0..i64::from(h)).contains(&y) {
                continue;
            }
            for (col, a) in line.iter().enumerate() {
                let x = ox + col as i64;
                if (0..i64::from(w)).contains(&x) {
                    data[y as usize * usize::from(w) + x as usize] = *a;
                }
            }
        }
        Some(vello_common::mask::Mask::from_parts(data, w, h))
    }

    /// Begins a group of `layer` (none: one that is what it draws) over `rect`, and records it so `pop_layer` ends it.
    fn begin_layer(
        &mut self,
        rect: Rect,
        layer: Option<Layer>,
    ) -> Result<bool, fusuma_render::Error<core::convert::Infallible>> {
        if self.groups.len() >= LAYER_DEPTH {
            return Err(Error::StackFull);
        }
        let mut group = Group {
            open: false,
            pushed: self.state.pushed,
            depth: self.stack.len(),
        };
        if let Some(layer) = layer
            && !self.visible(rect).is_empty()
            && self.rect_ok(rect)
        {
            group.open = match layer {
                Layer::Fade(o, mode) => self.scene.push_group(&kurbo_rect(rect), o, mode),
                other => self.scene.push_special(&kurbo_rect(rect), &other),
            };
        }
        self.groups.push(group);
        Ok(group.open)
    }

    fn visible(&self, rect: Rect) -> Rect {
        let local = self.state.clip.translate(
            self.state.tx.saturating_neg(),
            self.state.ty.saturating_neg(),
        );
        rect.intersect(&local)
    }

    fn fill_solid_rect(&mut self, rect: Rect, color: Color) {
        let visible = self.visible(rect);
        if visible.is_empty() {
            return;
        }
        self.scene.set_paint(solid(color));
        self.scene.fill_rect(&kurbo_rect(visible));
    }
}

type Res = Result<(), Error<Infallible>>;

impl<S: Scene> Renderer for Backend<S> {
    type Error = Error<Infallible>;

    fn size(&self) -> Size {
        self.inner.borrow().size
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            alpha: true,
            antialiasing: true,
            effects: true,
            layers: self.inner.borrow().scene.has_groups(),
            retains_picture: self.inner.borrow().scene.retains_picture(),
            transforms: false,
            squircle: false,
        }
    }

    fn save(&mut self) -> Res {
        let i = self.inner.get_mut();
        if i.stack.len() >= STATE_DEPTH {
            return Err(Error::StackFull);
        }
        i.stack.push(i.state);
        Ok(())
    }

    fn restore(&mut self) -> Res {
        let i = self.inner.get_mut();
        let saved = i.stack.pop().ok_or(Error::StackEmpty)?;
        // The clips of this state end, and with them a layer that was begun in it and not ended (it should have been): the
        // scene ends clips and groups in the order they began, so the layer goes when the clips after it have gone.
        loop {
            let depth = i.stack.len();
            let late = i
                .groups
                .iter_mut()
                .rev()
                .find(|g| g.open)
                .filter(|g| g.depth > depth);
            match late {
                Some(g) if g.pushed >= i.state.pushed => {
                    g.open = false;
                    i.scene.pop_group();
                }
                _ if i.state.pushed > saved.pushed => {
                    i.scene.pop_clip();
                    i.state.pushed -= 1;
                }
                _ => break,
            }
        }
        i.state = saved;
        i.sync_transform();
        Ok(())
    }

    fn clip_rounded(&mut self, rect: Rect, radius: u32) -> Res {
        let i = self.inner.get_mut();
        let r = radius.min(rect.w / 2).min(rect.h / 2);
        let device = rect.translate(i.state.tx, i.state.ty);
        i.state.clip = i.state.clip.intersect(&device);
        // An empty rectangle hides everything and needs no clip on the scene.
        if !rect.is_empty() && i.rect_ok(rect) {
            i.scene.push_rounded_clip(&kurbo_rect(rect), f64::from(r));
            i.state.pushed += 1;
        } else {
            i.state.clip = Rect::new(i.state.clip.x, i.state.clip.y, 0, 0);
        }
        Ok(())
    }

    fn clip_path(&mut self, path: &[PathCmd]) -> Result<bool, Self::Error> {
        let i = self.inner.get_mut();
        let bounds = to_path(path, 0.0);
        let bb = kurbo::Shape::bounding_box(&bounds);
        // The box in whole pixels, widened so the edge's smoothing is inside it.
        // (`f64::floor` is `std`; a cast truncates towards zero, so a negative one is stepped down.)
        let floor = |v: f64| {
            let t = v as i32;
            if f64::from(t) > v {
                t.saturating_sub(1)
            } else {
                t
            }
        };
        let ceil = |v: f64| {
            let t = v as i32;
            if f64::from(t) < v {
                t.saturating_add(1)
            } else {
                t
            }
        };
        let (x0, y0) = (floor(bb.x0), floor(bb.y0));
        let (x1, y1) = (ceil(bb.x1), ceil(bb.y1));
        let hull = Rect::new(
            x0,
            y0,
            u32::try_from(x1.saturating_sub(x0)).unwrap_or(0),
            u32::try_from(y1.saturating_sub(y0)).unwrap_or(0),
        );
        let device = hull.translate(i.state.tx, i.state.ty);
        i.state.clip = i.state.clip.intersect(&device);
        // A path with no area, or too far away to be exact, hides everything and needs no clip on the scene.
        if !hull.is_empty() && i.path_ok(path) {
            i.scene.push_path_clip(&alloc::sync::Arc::new(bounds));
            i.state.pushed += 1;
        } else {
            i.state.clip = Rect::new(i.state.clip.x, i.state.clip.y, 0, 0);
        }
        Ok(true)
    }

    fn clip(&mut self, rect: Rect) -> Res {
        let i = self.inner.get_mut();
        let device = rect.translate(i.state.tx, i.state.ty);
        i.state.clip = i.state.clip.intersect(&device);
        // An empty rectangle hides everything and needs no clip on the scene.
        if !rect.is_empty() && i.rect_ok(rect) {
            i.scene.push_clip(&kurbo_rect(rect));
            i.state.pushed += 1;
        } else {
            i.state.clip = Rect::new(i.state.clip.x, i.state.clip.y, 0, 0);
        }
        Ok(())
    }

    fn shift_area(&mut self, rect: Rect, dy: i32) -> bool {
        let i = self.inner.get_mut();
        let device = rect.translate(i.state.tx, i.state.ty);
        // Only a rectangle wholly inside the surface can be shifted as asked.
        let surface = Rect::new(0, 0, i.size.w, i.size.h);
        if device.is_empty() || device.intersect(&surface) != device {
            return false;
        }
        i.scene.shift((device.x, device.y, device.w, device.h), dy)
    }

    fn will_draw(&mut self, rect: Rect) {
        let i = self.inner.get_mut();
        let device = rect
            .translate(i.state.tx, i.state.ty)
            .intersect(&Rect::new(0, 0, i.size.w, i.size.h));
        i.scene.add_damage((device.x, device.y, device.w, device.h));
    }

    fn translate(&mut self, dx: i32, dy: i32) -> Res {
        let i = self.inner.get_mut();
        i.state.tx = i.state.tx.saturating_add(dx);
        i.state.ty = i.state.ty.saturating_add(dy);
        i.sync_transform();
        Ok(())
    }

    fn clear(&mut self, color: Color) -> Res {
        let i = self.inner.get_mut();
        if i.hidden() {
            return Ok(());
        }
        let full = Rect::new(0, 0, i.size.w, i.size.h);
        // Nothing before this can show any more, so the scene can forget it and stay small.
        if i.stack.is_empty() && i.groups.is_empty() && i.state.pushed == 0 && i.state.clip == full
        {
            i.scene.reset();
            i.sync_transform();
        }
        let local = full.translate(i.state.tx.saturating_neg(), i.state.ty.saturating_neg());
        i.fill_solid_rect(local, color.with_alpha(255));
        Ok(())
    }

    fn fill_rect(&mut self, rect: Rect, radius: u32, color: Color) -> Res {
        let i = self.inner.get_mut();
        if rect.is_empty() || color.a == 0 || i.hidden() {
            return Ok(());
        }
        let r = radius.min(rect.w / 2).min(rect.h / 2);
        if r == 0 {
            i.fill_solid_rect(rect, color);
        } else if i.rect_ok(rect) {
            i.scene.set_paint(solid(color));
            i.scene.fill_path(&rounded(rect, r));
        }
        Ok(())
    }

    fn fill_gradient(&mut self, rect: Rect, radius: u32, g: fusuma_render::Gradient) -> Res {
        let i = self.inner.get_mut();
        if rect.is_empty() || i.hidden() || !i.rect_ok(rect) {
            return Ok(());
        }
        let (x0, y0) = (f64::from(rect.x), f64::from(rect.y));
        let (x1, y1) = (x0 + f64::from(rect.w), y0 + f64::from(rect.h));
        let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (start, end) = match g.direction {
            fusuma_render::Direction::Horizontal => ((x0, y0), (x1, y0)),
            // CSS's line: through the middle at the angle, as long as the box's shadow on it.
            fusuma_render::Direction::Angle(deg) => {
                // Through kurbo, which takes them from `libm` in a build without `std`.
                let unit = kurbo::Vec2::from_angle(f64::from(deg).to_radians());
                let (sin, cos) = (unit.y, unit.x);
                let half = ((x1 - x0) * sin.abs() + (y1 - y0) * cos.abs()) / 2.0;
                (
                    (mx - sin * half, my + cos * half),
                    (mx + sin * half, my - cos * half),
                )
            }
            _ => ((x0, y0), (x0, y1)),
        };
        let stop = |c: Color| color::AlphaColor::from_rgba8(c.r, c.g, c.b, c.a);
        let mut stops: [(f32, color::AlphaColor<color::Srgb>); fusuma_render::MAX_STOPS + 2] =
            [(0.0, stop(g.from)); fusuma_render::MAX_STOPS + 2];
        let used = usize::from(g.stops).min(fusuma_render::MAX_STOPS);
        for (i, (at, c)) in g.middle[..used].iter().enumerate() {
            stops[i + 1] = (f32::from(*at) / 1000.0, stop(*c));
        }
        stops[used + 1] = (1.0, stop(g.to));
        let gradient = match g.direction {
            fusuma_render::Direction::Radial => {
                let reach = (kurbo::Vec2::new(x1 - x0, y1 - y0).hypot() / 2.0) as f32;
                peniko::Gradient::new_radial((mx, my), reach)
            }
            fusuma_render::Direction::Sweep(_) => {
                peniko::Gradient::new_sweep((mx, my), 0.0, core::f32::consts::TAU)
            }
            _ => peniko::Gradient::new_linear(start, end),
        }
        .with_stops(&stops[..used + 2]);
        i.scene.set_paint(PaintType::Gradient(gradient));
        let sweep = if let fusuma_render::Direction::Sweep(deg) = g.direction {
            // Peniko's full turn starts at +x. Rotate the paint (not the shape)
            // so its wrap seam falls at the CSS angle measured from north.
            i.scene.set_paint_transform(Affine::rotate_about(
                (f64::from(deg % 360) - 90.0).to_radians(),
                (mx, my),
            ));
            true
        } else {
            false
        };
        let r = radius.min(rect.w / 2).min(rect.h / 2);
        if r == 0 {
            i.scene.fill_rect(&kurbo::Rect::new(x0, y0, x1, y1));
        } else {
            i.scene.fill_path(&rounded(rect, r));
        }
        if sweep {
            i.scene.set_paint_transform(Affine::IDENTITY);
        }
        Ok(())
    }

    fn stroke_rect(&mut self, rect: Rect, radius: u32, width: u32, color: Color) -> Res {
        let i = self.inner.get_mut();
        if rect.is_empty() || width == 0 || color.a == 0 || i.hidden() || !i.rect_ok(rect) {
            return Ok(());
        }
        if width.saturating_mul(2) >= rect.w.min(rect.h) {
            return self.fill_rect(rect, radius, color);
        }
        let i = self.inner.get_mut();
        let half = f64::from(width) / 2.0;
        let r = (f64::from(radius.min(rect.w / 2).min(rect.h / 2)) - half).max(0.0);
        let (x, y) = (f64::from(rect.x) + half, f64::from(rect.y) + half);
        let (w, h) = (
            f64::from(rect.w) - f64::from(width),
            f64::from(rect.h) - f64::from(width),
        );
        let path = if r > 0.0 {
            RoundedRect::new(x, y, x + w, y + h, r).to_path(0.1)
        } else {
            kurbo::Rect::new(x, y, x + w, y + h).to_path(0.1)
        };
        i.scene.set_paint(solid(color));
        i.scene.stroke_path(&path, f64::from(width));
        Ok(())
    }

    fn push_layer(&mut self, rect: Rect, alpha: u8) -> Result<bool, Self::Error> {
        self.push_layer_blend(rect, alpha, BlendMode::Normal)
    }

    fn push_layer_blend(
        &mut self,
        rect: Rect,
        alpha: u8,
        mode: BlendMode,
    ) -> Result<bool, Self::Error> {
        // At full strength a group is what it draws.
        let layer = (alpha < 255 || mode != BlendMode::Normal)
            .then(|| Layer::Fade(f32::from(alpha) / 255.0, mode));
        self.inner.get_mut().begin_layer(rect, layer)
    }

    fn push_blur_layer(&mut self, rect: Rect, sigma: u32) -> Result<bool, Self::Error> {
        let layer = (sigma > 0).then_some(Layer::Blur(sigma as f32));
        self.inner.get_mut().begin_layer(rect, layer)
    }

    fn push_mask_layer(&mut self, rect: Rect, alpha: &[u8]) -> Result<bool, Self::Error> {
        let i = self.inner.get_mut();
        let layer = i.mask_of(rect, alpha).map(Layer::Mask);
        i.begin_layer(rect, layer)
    }

    fn pop_layer(&mut self) -> Res {
        let i = self.inner.get_mut();
        let group = i.groups.pop().ok_or(Error::StackEmpty)?;
        if !group.open {
            return Ok(());
        }
        // Clips begun in the group and still open (they should not be) end first; the states that began them forget them.
        while i.state.pushed > group.pushed {
            i.scene.pop_clip();
            i.state.pushed -= 1;
        }
        for s in i.stack.iter_mut().skip(group.depth) {
            s.pushed = s.pushed.min(group.pushed);
        }
        i.scene.pop_group();
        Ok(())
    }

    fn fill_circle(&mut self, center: Point, radius: u32, color: Color) -> Res {
        let i = self.inner.get_mut();
        let near = i.point_ok(i64::from(center.x), i64::from(center.y));
        if color.a == 0 || i.hidden() || !near || i64::from(radius) > BAND {
            return Ok(());
        }
        // The pixel at `center` is the middle of the disc.
        let c = kurbo::Point::new(f64::from(center.x) + 0.5, f64::from(center.y) + 0.5);
        i.scene.set_paint(solid(color));
        i.scene
            .fill_path(&Circle::new(c, f64::from(radius) + 0.5).to_path(0.1));
        Ok(())
    }

    fn fill_path(&mut self, path: &[PathCmd], color: Color) -> Res {
        let i = self.inner.get_mut();
        if color.a == 0 || i.hidden() || !i.path_ok(path) {
            return Ok(());
        }
        i.scene.set_paint(solid(color));
        i.scene.fill_path(&to_path(path, 0.0));
        Ok(())
    }

    fn stroke_path(&mut self, path: &[PathCmd], width: u32, color: Color) -> Res {
        let i = self.inner.get_mut();
        if width == 0 || color.a == 0 || i.hidden() || i64::from(width) > BAND || !i.path_ok(path) {
            return Ok(());
        }
        // Through pixel centers, so a line at an integer coordinate is crisp.
        i.scene.set_paint(solid(color));
        i.scene.stroke_path(&to_path(path, 0.5), f64::from(width));
        Ok(())
    }

    fn draw_text(&mut self, text: &str, at: Point, style: &TextStyle) -> Res {
        let i = self.inner.get_mut();
        if text.is_empty() || style.color.a == 0 || i.hidden() {
            return Ok(());
        }
        #[cfg(feature = "text")]
        if i.draw_vector_text(text, at, style) {
            #[cfg(feature = "icons")]
            if style.font == fusuma_render::Font::Icons {
                i.fill_icons(text, at, style);
            }
            return Ok(());
        }
        let font = font_for(style.size);
        let k = text_scale(style.size);
        let left = left_edge(at.x, scaled_text_size(style.size, text).w, style.align);
        // `embedded-graphics` lays glyphs out in `i32` and overflows near its ends.
        let far = |v: i32| i64::from(v).abs() > 1 << 24;
        if far(left) || far(at.y) {
            return Ok(());
        }
        // The built-in bitmap fonts are drawn as horizontal runs of lit pixels, laid out at the origin and
        // then magnified by a whole number and moved to place.
        let mut lit = Runs::default();
        let advance =
            i32::try_from(font.character_size.width + font.character_spacing).unwrap_or(i32::MAX);
        for run in font::runs(text, style.size) {
            let x = advance.saturating_mul(i32::try_from(run.before).unwrap_or(i32::MAX));
            let mono = MonoTextStyle::new(run.font, Rgb888::new(255, 255, 255));
            let _ = Text::with_baseline(run.text, EgPoint::new(x, 0), mono, Baseline::Top)
                .draw(&mut lit);
        }
        lit.finish();
        i.scene.set_paint(solid(style.color));
        let (kf, ox, oy) = (f64::from(k), f64::from(left), f64::from(at.y));
        for run in lit.done {
            i.scene.fill_rect(&kurbo::Rect::new(
                ox + run.x0 * kf,
                oy + run.y0 * kf,
                ox + run.x1 * kf,
                oy + run.y1 * kf,
            ));
        }
        Ok(())
    }

    fn measure_text(&self, text: &str, style: &TextStyle) -> Size {
        #[cfg(feature = "text")]
        if let Some(s) = self.inner.borrow_mut().measure_vector_text(text, style) {
            return s;
        }
        scaled_text_size(style.size, text)
    }

    fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
        #[cfg(feature = "text")]
        if let Some(x) = self
            .inner
            .borrow_mut()
            .shaped(|e| match text_spacing(style) {
                Some(spacing) => e.caret_x_with_spacing(text, style.font, spacing, at),
                None => e.caret_x(text, style.font, style.size, at),
            })
        {
            return x.max(0.0).round() as u32;
        }
        // The default for a style this backend cannot shape (an icon, the bitmap font, a face it has not):
        // the width before the caret, measured the way this backend paints that style.
        fusuma_render::measure::prefix_caret_x(&|s| self.measure_text(s, style).w, text, at)
    }

    fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
        #[cfg(feature = "text")]
        if let Some(i) = self
            .inner
            .borrow_mut()
            .shaped(|e| match text_spacing(style) {
                Some(spacing) => e.index_at_with_spacing(text, style.font, spacing, x as f32),
                None => e.index_at(text, style.font, style.size, x as f32),
            })
        {
            return i;
        }
        fusuma_render::measure::prefix_index_at(&|s| self.measure_text(s, style).w, text, x)
    }

    fn selection_spans(
        &self,
        text: &str,
        style: &TextStyle,
        lo: usize,
        hi: usize,
        out: &mut dyn FnMut(i32, i32),
    ) {
        #[cfg(feature = "text")]
        if let Some(spans) = self
            .inner
            .borrow_mut()
            .shaped(|e| match text_spacing(style) {
                Some(spacing) => e.selection_spans_with_spacing(text, style.font, spacing, lo, hi),
                None => e.selection_spans(text, style.font, style.size, lo, hi),
            })
        {
            for (a, b) in spans {
                out(a.round() as i32, b.round() as i32);
            }
            return;
        }
        let (a, b) = (self.caret_x(text, style, lo), self.caret_x(text, style, hi));
        out(a as i32, b as i32);
    }

    fn blur_backdrop(&mut self, rect: Rect, radius: u32, blur: u32) -> Result<bool, Self::Error> {
        if blur == 0 || rect.is_empty() {
            return Ok(true);
        }
        self.save()?;
        let done = self.blur_saved(rect, radius, blur);
        self.restore()?;
        done
    }

    fn draw_image(&mut self, image: &Image<'_>, at: Point) -> Res {
        self.draw_image_in(image, Rect::new(at.x, at.y, image.width(), image.height()))
    }

    fn draw_image_in(&mut self, image: &Image<'_>, rect: Rect) -> Res {
        let at = Point::new(rect.x, rect.y);
        let i = self.inner.get_mut();
        let (w, h) = (image.width(), image.height());
        // `at` on its own must be small too: the rasterizer adds the image size to it.
        let near = in_band(i64::from(at.x)) && in_band(i64::from(at.y));
        let (Ok(pw), Ok(ph)) = (u16::try_from(w), u16::try_from(h)) else {
            return Ok(());
        };
        if i.hidden() || w == 0 || h == 0 || rect.is_empty() || !near || !i.rect_ok(rect) {
            return Ok(());
        }
        let pixmap = Pixmap::from_parts(
            image.rgba().to_vec(),
            pw,
            ph,
            PixelMetadata {
                may_have_transparency: true,
                alpha_type: ImageAlphaType::Alpha,
            },
        );
        let paint = PaintImage {
            image: i.scene.image_source(Arc::new(pixmap)),
            // Nearest neighbor (an image is drawn pixel for pixel), or bilinear when it asks for smoothing.
            sampler: ImageSampler {
                quality: if image.is_smooth() {
                    ImageQuality::Medium
                } else {
                    ImageQuality::Low
                },
                ..ImageSampler::default()
            },
        };
        let (x, y) = (f64::from(at.x), f64::from(at.y));
        i.scene.set_paint(PaintType::Image(paint));
        // The picture is stretched over the rectangle; pixel for pixel when that is its own size.
        let (sx, sy) = (
            f64::from(rect.w) / f64::from(w),
            f64::from(rect.h) / f64::from(h),
        );
        i.scene
            .set_paint_transform(Affine::translate((x, y)) * Affine::scale_non_uniform(sx, sy));
        i.scene.fill_rect(&kurbo::Rect::new(
            x,
            y,
            x + f64::from(rect.w),
            y + f64::from(rect.h),
        ));
        i.scene.set_paint_transform(Affine::IDENTITY);
        Ok(())
    }
}

impl<S: Scene> Backend<S> {
    /// The body of `blur_backdrop`, inside a save and a restore: the picture so far is rendered and read back, the part
    /// inside `rect` is blurred, and drawn again over it through the corners of `radius`. The picture is read as
    /// premultiplied colour; a target that is see-through gets its blur drawn over what it had, so the box should lie over an
    /// opaque page (the toolkit clears to the page colour).
    fn blur_saved(
        &mut self,
        rect: Rect,
        radius: u32,
        blur: u32,
    ) -> Result<bool, Error<Infallible>> {
        self.clip_rounded(rect, radius)?;
        let i = self.inner.get_mut();
        let surface = Rect::new(0, 0, i.size.w, i.size.h);
        let area = i.state.clip.intersect(&surface);
        if area.is_empty() {
            return Ok(true);
        }
        let (w, h) = (area.w as usize, area.h as usize);
        if w * h > BLUR_MAX_AREA {
            return Ok(false);
        }
        let stride = i.size.w as usize * 4;
        let all = i.scene.pixels();
        let mut px = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let at = (area.y as usize + y) * stride + area.x as usize * 4;
            let Some(row) = all.get(at..at + w * 4) else {
                return Ok(false);
            };
            px.extend_from_slice(row);
        }
        blur_premultiplied(&mut px, w, h, blur);
        // Back to straight colour for the image.
        for c in px.as_chunks_mut::<4>().0 {
            let a = u32::from(c[3]);
            if a != 0 && a != 255 {
                for v in &mut c[..3] {
                    *v = ((u32::from(*v) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        let Some(image) = Image::new(area.w, area.h, &px) else {
            return Ok(false);
        };
        let (tx, ty) = (i.state.tx, i.state.ty);
        self.draw_image_in(&image, area.translate(-tx, -ty))?;
        Ok(true)
    }
}

/// The largest area (in pixels) a backdrop blur reads back and draws again.
const BLUR_MAX_AREA: usize = 1 << 22;

/// Blurs `rgba` (premultiplied, `w` x `h`, 4 bytes a pixel) the way every backend does: the window of `2 * reach + 1` pixels
/// along the rows, then down the columns, with the first and last pixel of a line repeated past its ends, drawn again for a
/// bigger blur.
fn blur_premultiplied(rgba: &mut [u8], w: usize, h: usize, blur: u32) {
    let (passes, reach) = fusuma_render::blur_passes(blur);
    let reach = reach as usize;
    if reach == 0 {
        return;
    }
    let mut line: Vec<[u8; 4]> = Vec::with_capacity(w.max(h));
    for _ in 0..passes {
        for y in 0..h {
            blur_line(rgba, y * w * 4, 4, w, reach, &mut line);
        }
        for x in 0..w {
            blur_line(rgba, x * 4, w * 4, h, reach, &mut line);
        }
    }
}

/// One line of `n` pixels that start at byte `base` and are `step` bytes apart, averaged over `2 * reach + 1` around each.
fn blur_line(
    data: &mut [u8],
    base: usize,
    step: usize,
    n: usize,
    reach: usize,
    line: &mut Vec<[u8; 4]>,
) {
    if n < 2 {
        return;
    }
    line.clear();
    for k in 0..n {
        let at = base + k * step;
        line.push([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    }
    let get = |i: isize| line[i.clamp(0, n as isize - 1) as usize];
    let window = 2 * reach as u32 + 1;
    let mut sum = [0u32; 4];
    for j in -(reach as isize)..=reach as isize {
        for (s, v) in sum.iter_mut().zip(get(j)) {
            *s += u32::from(v);
        }
    }
    for i in 0..n {
        let at = base + i * step;
        for c in 0..4 {
            data[at + c] = ((sum[c] + window / 2) / window) as u8;
        }
        let (gone, came) = (
            get(i as isize - reach as isize),
            get(i as isize + reach as isize + 1),
        );
        for c in 0..4 {
            sum[c] = sum[c] + u32::from(came[c]) - u32::from(gone[c]);
        }
    }
}

impl<S: Scene> Probe for Backend<S> {
    fn pixel(&self, x: i32, y: i32) -> Option<Color> {
        let mut i = self.inner.borrow_mut();
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        if x >= i.size.w || y >= i.size.h {
            return None;
        }
        let at = (y as usize * i.size.w as usize + x as usize) * 4;
        let px: [u8; 4] = i.scene.pixels().get(at..at + 4)?.try_into().ok()?;
        let [r, g, b, a] = px;
        if a == 0 {
            return Some(Color::rgba(0, 0, 0, 0));
        }
        // Premultiplied to straight, rounding to nearest.
        let un = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
        Some(Color::rgba(un(r), un(g), un(b), a))
    }
}

/// Collects the lit pixels of a bitmap glyph run as horizontal rectangles.
#[derive(Default)]
struct Runs {
    done: Vec<kurbo::Rect>,
    open: Option<(i32, i32, i32)>,
}

impl Runs {
    fn finish(&mut self) {
        if let Some((y, x0, x1)) = self.open.take() {
            self.done.push(kurbo::Rect::new(
                f64::from(x0),
                f64::from(y),
                f64::from(x1),
                f64::from(y + 1),
            ));
        }
    }
}

impl OriginDimensions for Runs {
    fn size(&self) -> EgSize {
        EgSize::new(u32::MAX >> 2, u32::MAX >> 2)
    }
}

impl DrawTarget for Runs {
    type Color = Rgb888;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb888>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Infallible> {
        for Pixel(p, _) in pixels {
            match self.open {
                Some((y, x0, x1)) if y == p.y && x1 == p.x => self.open = Some((y, x0, x1 + 1)),
                _ => {
                    self.finish();
                    self.open = Some((p.y, p.x, p.x + 1));
                }
            }
        }
        Ok(())
    }
}

/// A plain stroke style for scenes that need one: flat ends and mitered joins.
#[must_use]
pub fn stroke(width: f64) -> Stroke {
    Stroke::new(width).with_join(Join::Miter)
}

/// Vello's name for a blend mode: the mode, composed over what is under it.
#[must_use]
pub fn peniko_blend(mode: BlendMode) -> peniko::BlendMode {
    use peniko::{Compose, Mix};
    let mix = match mode {
        BlendMode::Normal => Mix::Normal,
        BlendMode::Multiply => Mix::Multiply,
        BlendMode::Screen => Mix::Screen,
        BlendMode::Overlay => Mix::Overlay,
        BlendMode::Darken => Mix::Darken,
        BlendMode::Lighten => Mix::Lighten,
    };
    peniko::BlendMode::new(mix, Compose::SrcOver)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(px: &[[u8; 4]]) -> Vec<u8> {
        px.iter().flatten().copied().collect()
    }

    #[test]
    fn a_blur_keeps_flat_colour_softens_an_edge_and_keeps_the_sum_across_it() {
        // Flat stays flat, at any blur.
        let mut flat = line(&[[90, 40, 10, 255]; 12]);
        let before = flat.clone();
        blur_premultiplied(&mut flat, 12, 1, 20);
        assert_eq!(flat, before);
        // An edge: black then white, 20 wide. Soft in the middle, whole at the ends, and monotone.
        let mut edge = Vec::new();
        for x in 0..20 {
            edge.extend_from_slice(&[if x < 10 { 0 } else { 255 }; 3]);
            edge.push(255);
        }
        blur_premultiplied(&mut edge, 20, 1, 2);
        let r = |x: usize| edge[x * 4];
        assert_eq!((r(0), r(19)), (0, 255), "far from the edge it is as it was");
        assert!(
            r(9) > 20 && r(9) < 235 && r(10) > 20 && r(10) < 235,
            "soft: {} {}",
            r(9),
            r(10)
        );
        assert!((0..19).all(|x| r(x) <= r(x + 1)), "still black to white");
        assert!((0..20).all(|x| edge[x * 4 + 3] == 255), "alpha is kept");
        assert_eq!(
            u32::from(r(9)) + u32::from(r(10)),
            255,
            "the two sides of a centred edge are mirrors"
        );
    }

    #[test]
    fn a_blur_goes_down_the_columns_too_and_more_than_the_widest_window_is_drawn_again() {
        // A bright pixel in a dark 21 x 21 square spreads to the rows and columns around it.
        let mut px = vec![0u8; 21 * 21 * 4];
        let at = |x: usize, y: usize| (y * 21 + x) * 4;
        px[at(10, 10)] = 255;
        px[at(10, 10) + 3] = 255;
        let mut one = px.clone();
        blur_premultiplied(&mut one, 21, 21, 2);
        assert!(
            one[at(10, 12)] > 0 && one[at(12, 10)] > 0,
            "along both axes"
        );
        assert_eq!(one[at(10, 13)], 0, "no further than the window");
        assert_eq!(
            one[at(10, 10)],
            one[at(12, 12)],
            "a square window: the corner is as bright as the middle"
        );
        // A blur of 16 is two windows of 8: a lit block of 9 x 9 in 41 x 41 reaches further than with one window.
        let at = |x: usize, y: usize| (y * 41 + x) * 4;
        let mut block = vec![0u8; 41 * 41 * 4];
        for y in 16..25 {
            for x in 16..25 {
                block[at(x, y)] = 255;
                block[at(x, y) + 3] = 255;
            }
        }
        let (mut wide, mut narrow) = (block.clone(), block);
        blur_premultiplied(&mut wide, 41, 41, 16);
        blur_premultiplied(&mut narrow, 41, 41, 8);
        assert!(
            wide[at(20, 20)] < narrow[at(20, 20)],
            "the same light, spread wider"
        );
        assert_eq!(
            narrow[at(38, 20)],
            0,
            "one window stops at 8 from the block"
        );
        assert!(wide[at(38, 20)] > 0, "two windows reach further");
    }

    #[test]
    fn a_blur_rounds_to_the_nearest_and_repeats_the_last_pixel_past_each_end() {
        let mut row = line(&[[0; 4], [0; 4], [2, 2, 2, 2], [0; 4], [0; 4]]);
        blur_premultiplied(&mut row, 5, 1, 1);
        let reds: Vec<u8> = row.chunks(4).map(|p| p[0]).collect();
        assert_eq!(reds, [0, 1, 1, 1, 0], "two thirds rounds up");
        let mut left = line(&[[255; 4], [0; 4], [0; 4], [0; 4], [0; 4], [0; 4]]);
        blur_premultiplied(&mut left, 6, 1, 1);
        assert_eq!(left[0], 170, "the first pixel is repeated before the start");
        let mut right = line(&[[0; 4], [0; 4], [0; 4], [0; 4], [255; 4]]);
        blur_premultiplied(&mut right, 5, 1, 1);
        assert_eq!(right[16], 170, "and the last one after the end");
        assert_eq!(right[12], 85);
    }

    #[test]
    fn a_blur_of_nothing_a_single_pixel_or_a_one_pixel_line_is_left_alone() {
        let mut one = vec![5u8, 6, 7, 255];
        blur_premultiplied(&mut one, 1, 1, 6);
        assert_eq!(one, [5, 6, 7, 255]);
        let mut row = line(&[[0, 0, 0, 255], [255, 255, 255, 255], [0, 0, 0, 255]]);
        let before = row.clone();
        blur_premultiplied(&mut row, 3, 1, 0);
        assert_eq!(row, before, "a radius of 0 does nothing");
        blur_premultiplied(&mut [], 0, 0, 3);
    }

    /// A scene that only records what it was told, to test the mapping without a rasterizer.
    #[derive(Default, Debug)]
    struct Log {
        ops: Vec<String>,
        px: Vec<u8>,
    }
    impl Scene for Log {
        fn size(&self) -> (u16, u16) {
            (32, 32)
        }
        fn reset(&mut self) {
            self.ops.push("reset".into());
        }
        fn set_translation(&mut self, dx: f64, dy: f64) {
            self.ops.push(format!("move {dx} {dy}"));
        }
        fn set_paint(&mut self, _: PaintType) {
            self.ops.push("paint".into());
        }
        fn set_paint_transform(&mut self, _: Affine) {
            self.ops.push("paint-transform".into());
        }
        fn fill_rect(&mut self, r: &kurbo::Rect) {
            self.ops
                .push(format!("rect {} {} {} {}", r.x0, r.y0, r.x1, r.y1));
        }
        fn fill_path(&mut self, _: &BezPath) {
            self.ops.push("fill-path".into());
        }
        fn stroke_path(&mut self, _: &BezPath, w: f64) {
            self.ops.push(format!("stroke {w}"));
        }
        fn push_clip(&mut self, _: &kurbo::Rect) {
            self.ops.push("push-clip".into());
        }
        fn pop_clip(&mut self) {
            self.ops.push("pop-clip".into());
        }
        fn pixels(&mut self) -> &[u8] {
            self.px = vec![0; 32 * 32 * 4];
            &self.px
        }
    }

    fn backend() -> Backend<Log> {
        Backend::new(Log::default())
    }

    fn ops(b: &Backend<Log>) -> Vec<String> {
        b.with_scene(|s| s.ops.clone())
    }

    #[test]
    fn every_clip_is_popped_by_its_restore_and_only_those() {
        let mut b = backend();
        b.clip(Rect::new(0, 0, 20, 20)).unwrap();
        b.save().unwrap();
        b.clip(Rect::new(2, 2, 5, 5)).unwrap();
        b.clip(Rect::new(3, 3, 1, 1)).unwrap();
        b.restore().unwrap();
        let pops = ops(&b).iter().filter(|o| *o == "pop-clip").count();
        let pushes = ops(&b).iter().filter(|o| *o == "push-clip").count();
        assert_eq!((pushes, pops), (3, 2));
    }

    #[test]
    fn an_empty_clip_hides_everything_without_touching_the_scene() {
        let mut b = backend();
        b.clip(Rect::new(5, 5, 0, 9)).unwrap();
        b.fill_rect(Rect::new(0, 0, 30, 30), 0, Color::WHITE)
            .unwrap();
        b.fill_circle(Point::new(10, 10), 5, Color::WHITE).unwrap();
        b.draw_text("x", Point::new(0, 0), &TextStyle::new(10, Color::WHITE))
            .unwrap();
        assert!(
            !ops(&b)
                .iter()
                .any(|o| o.starts_with("rect") || o == "fill-path")
        );
    }

    #[test]
    fn a_plain_rect_is_cut_to_the_clip_before_it_reaches_the_scene() {
        let mut b = backend();
        b.save().unwrap();
        b.translate(10, 10).unwrap();
        b.clip(Rect::new(0, 0, 5, 5)).unwrap();
        b.fill_rect(Rect::new(-100, -100, 500, 500), 0, Color::WHITE)
            .unwrap();
        assert_eq!(ops(&b).last().unwrap(), "rect 0 0 5 5");
    }

    #[test]
    fn clearing_the_whole_surface_forgets_the_scene_but_not_inside_a_clip() {
        let mut b = backend();
        b.clear(Color::BLACK).unwrap();
        assert!(ops(&b).contains(&"reset".to_owned()));
        let mut b = backend();
        b.save().unwrap();
        b.clear(Color::BLACK).unwrap();
        assert!(
            !ops(&b).contains(&"reset".to_owned()),
            "inside a save the scene may be needed"
        );
        let mut b = backend();
        b.clip(Rect::new(0, 0, 10, 10)).unwrap();
        b.clear(Color::BLACK).unwrap();
        assert!(!ops(&b).contains(&"reset".to_owned()));
    }

    #[test]
    fn the_translation_follows_translate_and_restore() {
        let mut b = backend();
        b.save().unwrap();
        b.translate(4, 5).unwrap();
        b.translate(1, 1).unwrap();
        b.restore().unwrap();
        assert_eq!(ops(&b), ["move 4 5", "move 5 6", "move 0 0"]);
    }

    #[test]
    fn the_save_stack_is_bounded() {
        let mut b = backend();
        for _ in 0..STATE_DEPTH {
            b.save().unwrap();
        }
        assert_eq!(b.save(), Err(Error::StackFull));
        for _ in 0..STATE_DEPTH {
            b.restore().unwrap();
        }
        assert_eq!(b.restore(), Err(Error::StackEmpty));
    }

    #[test]
    fn text_becomes_runs_of_lit_pixels_not_one_rect_per_pixel() {
        let mut b = backend();
        b.draw_text("Hi", Point::new(0, 0), &TextStyle::new(10, Color::WHITE))
            .unwrap();
        let rects = ops(&b).iter().filter(|o| o.starts_with("rect")).count();
        assert!(rects > 0 && rects < 6 * 10 * 2, "{rects}");
    }

    #[test]
    fn premultiplied_pixels_are_returned_as_straight_colors() {
        struct One;
        impl Scene for One {
            fn size(&self) -> (u16, u16) {
                (1, 1)
            }
            fn reset(&mut self) {}
            fn set_translation(&mut self, _: f64, _: f64) {}
            fn set_paint(&mut self, _: PaintType) {}
            fn set_paint_transform(&mut self, _: Affine) {}
            fn fill_rect(&mut self, _: &kurbo::Rect) {}
            fn fill_path(&mut self, _: &BezPath) {}
            fn stroke_path(&mut self, _: &BezPath, _: f64) {}
            fn push_clip(&mut self, _: &kurbo::Rect) {}
            fn pop_clip(&mut self) {}
            fn pixels(&mut self) -> &[u8] {
                &[64, 32, 0, 128]
            }
        }
        let b = Backend::new(One);
        assert_eq!(b.pixel(0, 0), Some(Color::rgba(128, 64, 0, 128)));
        assert_eq!(
            (b.pixel(1, 0), b.pixel(0, 1), b.pixel(-1, 0)),
            (None, None, None)
        );
    }

    #[test]
    fn regression_a_path_without_a_move_to_does_not_panic_kurbo() {
        // Found by the draw fuzz target: kurbo panics on "uninitialized subpath".
        for path in [
            vec![PathCmd::LineTo(Point::new(5, 5))],
            vec![PathCmd::Close],
            vec![
                PathCmd::QuadTo(Point::new(1, 1), Point::new(2, 2)),
                PathCmd::Close,
                PathCmd::LineTo(Point::new(3, 3)),
            ],
            vec![
                PathCmd::MoveTo(Point::new(1, 1)),
                PathCmd::Close,
                PathCmd::CubicTo(Point::new(0, 0), Point::new(1, 1), Point::new(2, 2)),
            ],
            vec![],
        ] {
            let _ = to_path(&path, 0.5);
        }
        // Drawing before a MoveTo starts at the origin, like the integer backend.
        let p = to_path(&[PathCmd::LineTo(Point::new(4, 0))], 0.0);
        assert_eq!(p.elements().len(), 2);
    }

    #[test]
    fn the_stroke_helper_is_mitered() {
        let s = stroke(3.0);
        assert_eq!(s.width, 3.0);
        assert_eq!(s.join, Join::Miter);
    }

    #[test]
    fn absurd_coordinates_do_not_reach_the_scene() {
        let mut b = backend();
        b.translate(i32::MAX, i32::MIN).unwrap();
        b.fill_circle(Point::new(i32::MAX, 0), u32::MAX, Color::WHITE)
            .unwrap();
        b.fill_rect(Rect::new(0, 0, 9, 9), 3, Color::WHITE).unwrap();
        b.stroke_rect(Rect::new(0, 0, 9, 9), 3, 2, Color::WHITE)
            .unwrap();
        assert!(
            !ops(&b)
                .iter()
                .any(|o| o == "fill-path" || o.starts_with("stroke"))
        );
    }
}
