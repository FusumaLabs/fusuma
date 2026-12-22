//! The [`Renderer`] trait: what a backend must draw.

use crate::color::Color;
use crate::effects::{self, BlendMode, Gradient, Shadow};
use crate::geometry::{Point, Rect, Size};
use crate::image::Image;
use crate::path::PathCmd;
use crate::shader::{self, Shader, Uniforms};
use crate::shape::{self, Affine, Border, Paint, Shape};
use crate::text::TextStyle;

/// The smallest depth of the `save` stack every backend supports.
pub const MIN_STATE_DEPTH: usize = 4;

/// What a backend can do beyond the common ground; widgets can adapt (for example skip a shadow).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Colors with alpha below 255 are blended with what is already drawn.
    pub alpha: bool,
    /// Edges of curves and diagonals are anti-aliased.
    pub antialiasing: bool,
    /// Gradients and shadows are drawn natively and smoothly (every backend can draw them, from rectangles, with bands and steps).
    pub effects: bool,
    /// A group can be faded as one ([`Renderer::push_layer`] returns true where there is room for it).
    pub layers: bool,
    /// What was drawn stays until it is drawn over: a frame that draws only the changed parts leaves the rest of the
    /// picture as it was. A backend that starts every frame from nothing (a GPU scene) says false, and the toolkit
    /// then draws the whole screen each frame.
    pub retains_picture: bool,
    /// [`Renderer::transform`] takes a scale, a turn or a fraction of a pixel, not only a whole move.
    pub transforms: bool,
    /// [`Shape::Squircle`] is drawn as a superellipse, not as round corners.
    pub squircle: bool,
}

/// Why a drawing call failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// The target (display, buffer) reported an error.
    Target(E),
    /// `save` was called more often than the backend's state stack allows.
    StackFull,
    /// `restore` was called without a matching `save`.
    StackEmpty,
    /// A path had more points than the backend can handle without allocating.
    TooComplex,
}

/// A 2D renderer.
///
/// All coordinates are whole pixels in the *current* space: the origin is moved by
/// [`translate`](Self::translate) and drawing is limited to the current clip. `save` pushes the
/// clip and the translation, `restore` brings them back; every backend supports at least
/// [`MIN_STATE_DEPTH`] nested saves.
///
/// Backends differ in quality, not in what they draw: lines, rectangles, circles, paths, text and
/// images land on the same pixels give or take anti-aliasing. The `conformance` feature has the
/// test-suite that holds them to that.
pub trait Renderer {
    /// The error a drawing call can return.
    type Error: core::fmt::Debug;

    /// Size of the drawing surface in pixels.
    fn size(&self) -> Size;

    /// What this backend can do beyond the basics.
    fn capabilities(&self) -> Capabilities;

    /// Remembers the clip and translation.
    ///
    /// # Errors
    /// [`Error::StackFull`] when the stack is full.
    fn save(&mut self) -> Result<(), Self::Error>;

    /// Restores the clip and translation of the matching [`save`](Self::save).
    ///
    /// # Errors
    /// [`Error::StackEmpty`] without a matching `save`.
    fn restore(&mut self) -> Result<(), Self::Error>;

    /// Limits drawing to `rect` (in the current space) intersected with the current clip.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn clip(&mut self, rect: Rect) -> Result<(), Self::Error>;

    /// Moves the pixels already drawn inside `rect` (in the current space) down by `dy` rows (up when negative), the
    /// way a scroll does, and returns true. What comes into view at the top or bottom edge is left unspecified: the
    /// caller draws it. Returns false, and changes nothing, when this backend cannot (the default), and then the
    /// caller redraws the whole area instead. It ignores the clip, and `rect` must lie inside the surface.
    fn shift_area(&mut self, rect: Rect, dy: i32) -> bool {
        let _ = (rect, dy);
        false
    }

    /// Says that this frame will draw only inside `rect` (in the current space), so a backend that renders lazily
    /// can rasterise just that. Call it once for each area, before drawing in it. It is a hint: ignoring it is always
    /// correct, and the default does.
    fn will_draw(&mut self, rect: Rect) {
        let _ = rect;
    }

    /// Moves the origin by `(dx, dy)`.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn translate(&mut self, dx: i32, dy: i32) -> Result<(), Self::Error>;

    /// Limits drawing to `rect` with its corners rounded by `radius` (cut to half the shorter side), intersected with the current
    /// clip: what a card, an avatar or a picture with round corners needs. Where a backend can smooth the edge it does; one
    /// that cannot clip to a curve (the default) clips to `rect`. sumie on a chip holds two rounded clips in a state, a
    /// third is a rectangle.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn clip_rounded(&mut self, rect: Rect, radius: u32) -> Result<(), Self::Error> {
        let _ = radius;
        self.clip(rect)
    }

    /// Limits drawing to the inside of `path` (even-odd rule, open sub-paths closed), intersected with the current clip: a
    /// circle, a leaf, a speech bubble, a ticket stub. The edge is smoothed where the backend can.
    ///
    /// Returns false, and changes nothing, when this backend cannot clip to a path (the default, and `sumie` without its
    /// `alloc` feature, which holds no mask): the caller then clips to the path's bounding box with [`clip`](Self::clip), or draws without. Where it
    /// returns true the clip ends with the matching [`restore`](Self::restore), like any other.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn clip_path(&mut self, path: &[PathCmd]) -> Result<bool, Self::Error> {
        let _ = path;
        Ok(false)
    }

    /// Fills `rect` (corners of `radius`) with what `shader` makes of each pixel: see [`crate::shader`]. Colours with alpha are blended
    /// where the backend blends and drawn as they are where it does not. The default asks the shader for a row at a time and fills runs
    /// of one colour (up to [`shader::MAX_AREA`] pixels; a backend that knows its clip does better); sumie on a chip does it in
    /// one pass.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn draw_shader(
        &mut self,
        rect: Rect,
        radius: u32,
        shader: &dyn Shader,
        uniforms: Uniforms,
    ) -> Result<(), Self::Error> {
        self.save()?;
        let drawn = self.clip_rounded(rect, radius).and_then(|()| {
            shader::paint_runs(rect, shader, &uniforms, |strip, color| {
                self.fill_rect(strip, 0, color)
            })
        });
        let restored = self.restore();
        drawn.and(restored)
    }

    /// Replaces every pixel inside the current clip with `color` (alpha is ignored).
    ///
    /// # Errors
    /// Returns the backend's error.
    fn clear(&mut self, color: Color) -> Result<(), Self::Error>;

    /// Fills a rectangle; `radius` rounds the corners (clamped to half the shorter side).
    ///
    /// # Errors
    /// Returns the backend's error.
    fn fill_rect(&mut self, rect: Rect, radius: u32, color: Color) -> Result<(), Self::Error>;

    /// Outlines a rectangle with a stroke of `width` that lies *inside* the rectangle.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn stroke_rect(
        &mut self,
        rect: Rect,
        radius: u32,
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error>;

    /// Fills a rectangle with a [`Gradient`]; `radius` rounds the corners. The default draws strips of flat colour (at most
    /// [`effects::MAX_BANDS`]) with the corners cut by the circle, which any backend can do; a backend with
    /// real gradients overrides it and sets [`Capabilities::effects`].
    ///
    /// # Errors
    /// Returns the backend's error.
    fn fill_gradient(
        &mut self,
        rect: Rect,
        radius: u32,
        gradient: Gradient,
    ) -> Result<(), Self::Error> {
        let gradient = gradient.straight();
        if gradient.direction == effects::Direction::Radial {
            return effects::rings(self, rect, radius, &gradient);
        }
        effects::bands(rect, radius, &gradient, |strip, color| {
            self.fill_rect(strip, 0, color)
        })
    }

    /// Draws a soft [`Shadow`] of a box with corners of `radius`: under what is drawn next, so draw it first. The default stacks a
    /// few translucent rounded rectangles and draws nothing where colours with alpha are not blended
    /// ([`Capabilities::alpha`] false); a backend with real blur overrides it.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn draw_shadow(&mut self, rect: Rect, radius: u32, shadow: Shadow) -> Result<(), Self::Error> {
        if !self.capabilities().alpha {
            return Ok(());
        }
        effects::shadow_layers(rect, radius, &shadow, |r, radius, color| {
            self.fill_rect(r, radius, color)
        })
    }

    /// Draws the two shadows of a level of elevation under a box of `shape` in `rect`: `ambient` (wide and faint) and then `key`
    /// (the one the light casts). With `cut`, nothing is drawn inside the box itself, so a translucent box does not show its own
    /// shadow through it.
    ///
    /// The default casts both with [`draw_shadow`](Self::draw_shadow) and the shape's largest radius, and cuts the box out with
    /// an even-odd [`clip_path`](Self::clip_path) where the backend clips paths (where it does not, the box is drawn over its
    /// shadow and hides it only when opaque). A backend with real shadows draws both in one pass.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn draw_elevation(
        &mut self,
        rect: Rect,
        shape: Shape,
        key: Shadow,
        ambient: Shadow,
        cut: bool,
    ) -> Result<(), Self::Error> {
        let b = shape.bounds(rect);
        let radius = shape.radius(rect);
        if !cut {
            self.draw_shadow(b, radius, ambient)?;
            return self.draw_shadow(b, radius, key);
        }
        // The ring between everything either shadow can reach and the box. The outside runs against the box's outline, so the
        // ring is the same by the even-odd rule and the non-zero one.
        let reach = effects::shadow_reach(b, &ambient).union(&effects::shadow_reach(b, &key));
        let mut ring = [PathCmd::Close; 2 * shape::MAX_OUTLINE + 6];
        let outer = [
            PathCmd::MoveTo(Point::new(reach.x, reach.y)),
            PathCmd::LineTo(Point::new(reach.x, reach.bottom())),
            PathCmd::LineTo(Point::new(reach.right(), reach.bottom())),
            PathCmd::LineTo(Point::new(reach.right(), reach.y)),
            PathCmd::Close,
        ];
        let inner = shape.outline(rect);
        let n = outer.len() + inner.as_slice().len();
        ring[..outer.len()].copy_from_slice(&outer);
        ring[outer.len()..n].copy_from_slice(inner.as_slice());
        self.save()?;
        let drawn = (|| {
            let _ = self.clip_path(&ring[..n])?;
            self.draw_shadow(b, radius, ambient)?;
            self.draw_shadow(b, radius, key)
        })();
        let back = self.restore();
        drawn?;
        back
    }

    /// Draws `shadow` inside a box of `shape` in `rect`, as if the box were a well and the page around it cast the
    /// shadow: darkest along the edges the offset points away from, nothing outside the box. A positive spread draws
    /// it farther in. What a pressed field or a sunken panel shows (`inset` of an elevation level).
    ///
    /// The default clips to the box and casts the shadows of the four slabs of page around it with
    /// [`draw_shadow`](Self::draw_shadow), so the corners are a little darker than one blurred frame would make them.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn draw_inner_shadow(
        &mut self,
        rect: Rect,
        shape: Shape,
        shadow: Shadow,
    ) -> Result<(), Self::Error> {
        shape::inner_shadow(self, rect, shape, shadow)
    }

    /// Fills a box of `shape` in `rect` with `paint`. The default draws a shape whose corners are alike with
    /// [`fill_rect`](Self::fill_rect) or [`fill_gradient`](Self::fill_gradient) and one whose corners differ as a path (a
    /// gradient inside a clip of it); a squircle as round corners.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn fill_shape(&mut self, rect: Rect, shape: Shape, paint: Paint) -> Result<(), Self::Error> {
        shape::fill(self, rect, shape, paint)
    }

    /// Draws `border` just inside the edge of a box of `shape` in `rect`. The default uses
    /// [`stroke_rect`](Self::stroke_rect) where the corners are alike and fills the even-odd ring where they differ.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn stroke_shape(
        &mut self,
        rect: Rect,
        shape: Shape,
        border: Border,
    ) -> Result<(), Self::Error> {
        shape::stroke(self, rect, shape, border)
    }

    /// Transforms what is drawn next, after the current translation, until the matching [`restore`](Self::restore): a scale, a
    /// turn, a move by a fraction of a pixel. Returns false, and changes nothing, when this backend cannot draw `to`; the
    /// default can only move by whole pixels (through [`translate`](Self::translate)) and refuses the rest, and
    /// [`Capabilities::transforms`] says whether a backend takes more.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn transform(&mut self, to: Affine) -> Result<bool, Self::Error> {
        match to.as_translation() {
            Some((dx, dy)) => self.translate(dx, dy).map(|()| true),
            None => Ok(false),
        }
    }

    /// Begins a group that is faded as one: what is drawn until the matching [`pop_layer`](Self::pop_layer) shows through at
    /// `alpha` (255: as drawn), so two shapes of the group that overlap are not darker where they do. `rect` (in the current
    /// space) is the area the group draws in: what it draws outside may be left as drawn or cut off, so draw inside. Begin and
    /// end a group between the same `save` and `restore`.
    ///
    /// Returns false when this backend cannot (the default), or has no room for this area: the group is then drawn as it is, at
    /// full strength, and the caller may fade each colour itself instead. Call `pop_layer` either way: `true` and `false`
    /// both open a group (only an error opens none), so every push that returned `Ok` is ended by exactly one pop.
    ///
    /// # Errors
    /// [`Error::StackFull`] when layers are nested deeper than the backend allows.
    fn push_layer(&mut self, rect: Rect, alpha: u8) -> Result<bool, Self::Error> {
        let _ = (rect, alpha);
        Ok(false)
    }

    /// Like [`push_layer`](Self::push_layer), and the group is mixed with the picture under it the way `mode` says
    /// ([`BlendMode`]) before it is faded by `alpha`: a multiplied shadow, a screened glow. Where the group draws opaque pixels
    /// the result is the same on every backend; where it draws translucent ones sumie on a chip, which keeps the picture
    /// and not the group, takes each pixel it changed as the group's own. The default can do [`BlendMode::Normal`] (that is
    /// `push_layer`) and nothing else.
    ///
    /// Returns false when this backend cannot (or has no room): the group is drawn as it is. Call `pop_layer` either way.
    ///
    /// # Errors
    /// [`Error::StackFull`] when layers are nested deeper than the backend allows.
    fn push_layer_blend(
        &mut self,
        rect: Rect,
        alpha: u8,
        mode: BlendMode,
    ) -> Result<bool, Self::Error> {
        if mode == BlendMode::Normal {
            return self.push_layer(rect, alpha);
        }
        // A group this backend cannot mix is still a group to end.
        let _ = self.push_layer(rect, 255)?;
        Ok(false)
    }

    /// Blurs what is already drawn inside `rect` (with corners of `radius`): frosted glass behind a panel drawn after it.
    /// `blur` is the radius in pixels (a backend may cap it; 0 does nothing). Colour is averaged over a square window, so the
    /// result is soft but not a true Gaussian.
    ///
    /// Only what is inside the clip is read: a repaint of a part (damage) clipped through the frosted box blurs less of the
    /// picture than the whole frame does, so it must take the box and the blur's reach around it whole (the toolkit's
    /// `grown_for_frost`). Layers that blur or cast a shadow (`push_blur_layer`, `push_filter_layer`) need nothing: their
    /// group is drawn as far past the clip as it reaches.
    ///
    /// Returns false, and changes nothing, when this backend cannot (the default), or has no room or no way to read the
    /// pixels back (sumie needs room for a layer to keep the picture under it): the caller draws its panel a little more
    /// opaque instead.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn blur_backdrop(
        &mut self,
        _rect: Rect,
        _radius: u32,
        _blur: u32,
    ) -> Result<bool, Self::Error> {
        Ok(false)
    }

    /// Changes the saturation of what is already drawn inside `rect`, clipped to its rounded corners and the current
    /// clip. `amount` is in thousandths (1000 leaves the picture unchanged), as in [`effects::Filter::Saturate`].
    /// Alpha is preserved; partially covered pixels interpolate between the original and the filtered picture.
    ///
    /// Returns false without changing the picture when the backend cannot do this. The default does nothing.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn saturate_backdrop(
        &mut self,
        _rect: Rect,
        _radius: u32,
        amount: u16,
    ) -> Result<bool, Self::Error> {
        Ok(amount == 1000)
    }

    /// Begins a group that is blurred as one (a Gaussian of standard deviation `sigma` pixels) when it ends: a glow, a frosted
    /// icon, a focus pull. Ended by [`pop_layer`](Self::pop_layer), called either way. Returns false when this backend cannot (the
    /// default, and sumie on a chip): the group is then drawn sharp, in place.
    ///
    /// # Errors
    /// [`Error::StackFull`] when layers are nested deeper than the backend allows.
    fn push_blur_layer(&mut self, rect: Rect, sigma: u32) -> Result<bool, Self::Error> {
        let _ = (rect, sigma);
        Ok(false)
    }

    /// Begins a group that is put together with the picture under it by `compose` when it ends ([`Compose`](effects::Compose)):
    /// cut a hole with `DestOut`, keep a picture inside a shape with `DestIn`. It acts over all of `rect` (inside the clip),
    /// also where the group draws nothing. Ended by [`pop_layer`](Self::pop_layer), called either way.
    ///
    /// Returns false when this backend cannot: the group is then drawn over the picture as it is. The default can do
    /// [`Compose::SrcOver`](effects::Compose::SrcOver) (that is `push_layer`) and nothing else.
    ///
    /// # Errors
    /// [`Error::StackFull`] when layers are nested deeper than the backend allows.
    fn push_compose_layer(
        &mut self,
        rect: Rect,
        compose: effects::Compose,
    ) -> Result<bool, Self::Error> {
        self.push_layer(rect, 255)?;
        Ok(compose == effects::Compose::SrcOver)
    }

    /// Begins a group that `filter` is put on when it ends ([`Filter`](effects::Filter)): blurred, over its own shadow, its
    /// colours changed. `rect` is the area the group draws in; a blur and a shadow reach past it. Ended by
    /// [`pop_layer`](Self::pop_layer), called either way.
    ///
    /// Returns false when this backend cannot: the group is then drawn as it is. The default does a blur by
    /// [`push_blur_layer`](Self::push_blur_layer) and an opacity by [`push_layer`](Self::push_layer), and nothing else.
    ///
    /// # Errors
    /// [`Error::StackFull`] when layers are nested deeper than the backend allows.
    fn push_filter_layer(
        &mut self,
        rect: Rect,
        filter: effects::Filter,
    ) -> Result<bool, Self::Error> {
        match filter {
            effects::Filter::Blur(sigma) => self.push_blur_layer(rect, sigma),
            effects::Filter::Opacity(a) => {
                let alpha = (u32::from(a.min(1000)) * 255 + 500) / 1000;
                self.push_layer(rect, alpha as u8)
            }
            _ => self.push_layer(rect, 255).map(|_| false),
        }
    }

    /// Begins a group that shows through a mask: `alpha` is `rect.w * rect.h` coverage values, row by row, 255 for fully shown and
    /// 0 for not at all (a soft edge is the values between). What is outside `rect` is not shown. Ended by
    /// [`pop_layer`](Self::pop_layer), called either way. Returns false when this backend cannot, or `alpha` is not the size of
    /// `rect` (the default, and sumie on a chip, which would have to keep the mask): the group is then drawn without it.
    ///
    /// # Errors
    /// [`Error::StackFull`] when layers are nested deeper than the backend allows.
    fn push_mask_layer(&mut self, rect: Rect, alpha: &[u8]) -> Result<bool, Self::Error> {
        let _ = (rect, alpha);
        Ok(false)
    }

    /// Ends the group of the matching [`push_layer`](Self::push_layer) and fades it.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn pop_layer(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Fills the disc around `center` that covers the pixels within `radius` of it.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn fill_circle(&mut self, center: Point, radius: u32, color: Color) -> Result<(), Self::Error>;

    /// Fills a path (even-odd rule; open sub-paths are closed).
    ///
    /// # Errors
    /// [`Error::TooComplex`] when the path is too big for the backend.
    fn fill_path(&mut self, path: &[PathCmd], color: Color) -> Result<(), Self::Error>;

    /// Strokes a path with a line `width` centered on it.
    ///
    /// # Errors
    /// [`Error::TooComplex`] when the path is too big for the backend.
    fn stroke_path(
        &mut self,
        path: &[PathCmd],
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error>;

    /// Attempts a round-capped, straight stroke whose center is aligned to the device pixel grid.
    ///
    /// For an even-width, nondegenerate horizontal or vertical line under a translation-only transform,
    /// the complete legacy stroke outline is translated uniformly so its center lies on the nearest
    /// device pixel edge in both axes; exact half-pixel ties go toward negative infinity. The current
    /// clip applies and the outline is composited once. Backends may decline any request. `false`
    /// means no pixels or renderer state changed, so the caller may use [`stroke_path`](Self::stroke_path).
    /// The default declines; this operation never changes ordinary path stroke semantics.
    ///
    /// # Errors
    /// Returns the backend's error. On error the caller must not draw a fallback; a target error can
    /// leave partial pixels, and this method does not promise rollback.
    fn try_stroke_axis_pixel_aligned(
        &mut self,
        from: Point,
        to: Point,
        width: u32,
        color: Color,
    ) -> Result<bool, Self::Error> {
        let _ = (from, to, width, color);
        Ok(false)
    }

    /// Strokes a path using a typed style. Returns `false` without drawing if the backend cannot implement it.
    /// The default supports only the legacy solid, round-capped miter stroke.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn stroke_path_styled(
        &mut self,
        path: &[PathCmd],
        style: &crate::StrokeStyle<'_>,
        color: Color,
    ) -> Result<bool, Self::Error> {
        if style.cap == crate::StrokeCap::Round
            && style.join == (crate::StrokeJoin::Miter { limit: 4000 })
            && style.is_solid()
        {
            self.stroke_path(path, style.width, color)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Strokes a path as dashes: [`Dash::on`](crate::dash::Dash) pixels drawn, `off` left, along each sub-path. Every backend
    /// draws it the same way (each dash through [`stroke_path`](Self::stroke_path); see [`dash`](crate::dash)), so none
    /// needs to override it.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn stroke_path_dashed(
        &mut self,
        path: &[PathCmd],
        width: u32,
        dash: crate::dash::Dash,
        color: Color,
    ) -> Result<(), Self::Error> {
        crate::dash::stroke_dashed(self, path, width, dash, color)
    }

    /// Draws a single line of text. `at` is the top of the line and, depending on the alignment of
    /// `style`, its left edge, center or right edge.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn draw_text(&mut self, text: &str, at: Point, style: &TextStyle) -> Result<(), Self::Error>;

    /// The layout width and line height of the text, not necessarily its ink bounds.
    fn measure_text(&self, text: &str, style: &TextStyle) -> Size;

    /// Measures actual glyph-mask coverage alongside the layout advance, when supported.
    ///
    /// `at` is the same anchor, in current coordinates, as [`draw_text`](Self::draw_text).
    /// Bounds are in the same caller coordinates as `at`, before clipping. They are measured at
    /// the actual device placement, including the current translation and its effect on glyph
    /// snapping, then expressed back in caller coordinates. They describe nonzero glyph-mask
    /// coverage, not necessarily changed pixels after alpha rounding or compositing.
    /// A run skipped because it is empty or its foreground is fully transparent may report no ink.
    /// A supported empty run has `Some(metrics)` with `metrics.ink == None`; the outer `None`
    /// means unavailable, including backends or text paths that do not provide these metrics.
    /// Arbitrary transforms may be unsupported. A query may allocate, rasterize and scan glyphs,
    /// and populate backend text caches, but does not draw. Callers must not use an unavailable
    /// result as empty damage.
    fn measure_text_ink(
        &mut self,
        text: &str,
        at: Point,
        style: &TextStyle,
    ) -> Option<crate::TextInkMetrics> {
        let _ = (text, at, style);
        None
    }

    /// Where a caret before byte `at` of `text` stands, in pixels from the left of the text. The default measures the text
    /// before it; a renderer that shapes text answers by its clusters (right-to-left text, ligatures).
    fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
        crate::measure::prefix_caret_x(&|s| self.measure_text(s, style).w, text, at)
    }

    /// The byte of `text` whose caret stands nearest to `x` pixels from the left of the text.
    fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
        crate::measure::prefix_index_at(&|s| self.measure_text(s, style).w, text, x)
    }

    /// Calls `out(left, right)` for each stretch bytes `lo..hi` cover (pixels from the left of the text): one by
    /// default, several where a shaped text changes direction.
    fn selection_spans(
        &self,
        text: &str,
        style: &TextStyle,
        lo: usize,
        hi: usize,
        out: &mut dyn FnMut(i32, i32),
    ) {
        let (a, b) = (self.caret_x(text, style, lo), self.caret_x(text, style, hi));
        out(
            i32::try_from(a).unwrap_or(i32::MAX),
            i32::try_from(b).unwrap_or(i32::MAX),
        );
    }

    /// Draws `image` with its top-left corner at `at`; transparent pixels leave the target alone.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn draw_image(&mut self, image: &Image<'_>, at: Point) -> Result<(), Self::Error>;

    /// Draws `image` over `rect`, made bigger or smaller to fill it: each pixel of `rect` shows the pixel of the image
    /// under its middle ([`source_of`](crate::source_of), nearest neighbour; nothing is smoothed). Transparent pixels leave
    /// the target alone.
    ///
    /// The default draws a rectangle for each pixel of the image, which every backend can do; a backend overrides it to
    /// go row by row.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn draw_image_in(&mut self, image: &Image<'_>, rect: Rect) -> Result<(), Self::Error> {
        let (w, h) = (image.width(), image.height());
        if (rect.w, rect.h) == (w, h) {
            return self.draw_image(image, Point::new(rect.x, rect.y));
        }
        for sy in 0..h {
            let (y0, y1) = crate::shown_at(sy, h, rect.h);
            let Ok(dy) = i32::try_from(y0) else { break };
            if y0 == y1 {
                continue;
            }
            for sx in 0..w {
                let (x0, x1) = crate::shown_at(sx, w, rect.w);
                let Ok(dx) = i32::try_from(x0) else { break };
                let Some([r, g, b, a]) = image.pixel(sx, sy) else {
                    continue;
                };
                if x0 == x1 || a == 0 {
                    continue;
                }
                let at = Rect::new(
                    rect.x.saturating_add(dx),
                    rect.y.saturating_add(dy),
                    x1 - x0,
                    y1 - y0,
                );
                self.fill_rect(at, 0, Color::rgba(r, g, b, a))?;
            }
        }
        Ok(())
    }

    /// Fills `rect` with `image` placed over `place` (made bigger or smaller to fill it, as
    /// [`draw_image_in`](Self::draw_image_in)) and carried on past it by `extend`: a tiled background, a stretched edge.
    /// Its sampling is the image's own ([`Image::sampling`]).
    ///
    /// The default cuts to `rect` and draws the picture over `place`, then: [`Extend::Pad`](crate::Extend::Pad) its edge pixels as strips
    /// and its corners as boxes, [`Extend::Repeat`](crate::Extend::Repeat) and
    /// [`Extend::Reflect`](crate::Extend::Reflect) a picture for each tile that `rect` touches,
    /// a mirrored one pixel by pixel. It draws at most 64 tiles along each side from the first one in `rect`.
    ///
    /// # Errors
    /// Returns the backend's error.
    fn fill_image(
        &mut self,
        rect: Rect,
        image: &Image<'_>,
        place: Rect,
        extend: crate::Extend,
    ) -> Result<(), Self::Error> {
        if rect.is_empty() || place.is_empty() || image.width() == 0 || image.height() == 0 {
            return Ok(());
        }
        self.save()?;
        let drawn = (|| {
            self.clip(rect)?;
            crate::image::tiles(self, rect, image, place, extend)
        })();
        let back = self.restore();
        drawn?;
        back
    }
}

/// Reads back what was drawn, for tests and screenshots.
pub trait Probe {
    /// The color shown at `(x, y)` in device space (not the translated space), `None` outside.
    fn pixel(&self, x: i32, y: i32) -> Option<Color>;
}
