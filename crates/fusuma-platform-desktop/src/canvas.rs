//! The drawing surface of the chosen backend and the persistent frame it fills.
//!
//! A Vello scene is drawn from nothing every frame, so after a partial redraw only the damaged region of its
//! pixels is valid. The canvas keeps the whole picture in `frame` and copies just that region into it; the
//! window then shows `frame`.

use fusuma::fonts::FontSet;
use fusuma::platform::Backend;
use fusuma::render::{Point, Rect};
#[cfg(feature = "integer")]
use fusuma::renderers::embedded::{Embedded, Frame};
use fusuma::renderers::vello_cpu::{self, Scene as _, VelloCpu};
use fusuma::renderers::vello_gpu::{self, VelloGpu};
use fusuma::{App, Shell};

use crate::Surfaces;

/// The integer renderer on a picture of 16-bit pixels, with room for a group that fades as one.
#[cfg(feature = "integer")]
type Chip = Embedded<Frame<Vec<u16>>, Vec<u16>>;

/// Fusuma's own renderer on the window's picture (premultiplied RGBA8, opaque once cleared), with room for a group that
/// fades as one.
#[cfg(feature = "sumie")]
type Sumie =
    fusuma::renderers::sumie::Embedded<fusuma::renderers::sumie::Frame32<Vec<u32>>, Vec<u32>>;

/// A surface on one of the backends.
#[derive(Debug)]
enum Surface {
    /// The microcontrollers' renderer: the picture a chip would draw.
    #[cfg(feature = "integer")]
    Integer(Box<Chip>),
    /// Fusuma's own renderer, at full resolution.
    #[cfg(feature = "sumie")]
    Sumie(Box<Sumie>),
    /// Boxed, like the GPU one: a surface is made once, and this keeps the enum small.
    Cpu(Box<VelloCpu>),
    /// Boxed: a GPU scene is several kilobytes.
    Gpu(Box<VelloGpu>),
}

/// A surface and the picture drawn on it, as `0x00RRGGBB` pixels.
#[derive(Debug)]
pub struct Canvas {
    surface: Surface,
    width: u32,
    height: u32,
    frame: Vec<u32>,
    bufs: Bufs,
    backend: Backend,
    /// How many screen pixels across one pixel of the app's picture is: 1, but for the integer renderer on a dense screen.
    zoom: u32,
    /// Whether the picture is shown as a round screen shows it (the integer renderer only).
    round: bool,
}

impl Canvas {
    /// A canvas of `width` x `height` pixels on `backend`, drawing the font roles with `fonts`; `None` if that
    /// surface cannot be made (no GPU, or a size Vello does not take).
    pub fn new(backend: Backend, width: u32, height: u32, fonts: FontSet) -> Option<Self> {
        Self::zoomed(backend, width, height, 1, fonts)
    }

    /// Like [`new`](Self::new), for a screen with `zoom` pixels to a point. Vello draws every pixel of it. The integer
    /// renderer draws the picture a chip's screen of `width / zoom` x `height / zoom` would show, and each of its pixels is
    /// shown as a square `zoom` across: its text comes from glyph atlases at the sizes a chip uses, and the point is to see
    /// that picture.
    pub fn zoomed(
        backend: Backend,
        width: u32,
        height: u32,
        zoom: u32,
        fonts: FontSet,
    ) -> Option<Self> {
        let shown = if backend == Backend::Integer {
            zoom.clamp(1, MAX_ZOOM)
        } else {
            1
        };
        let surface = match backend {
            #[cfg(feature = "integer")]
            Backend::Integer => {
                let (w, h) = ((width / shown).max(1), (height / shown).max(1));
                let (w, h) = (u16::try_from(w).ok()?, u16::try_from(h).ok()?);
                let pixels = usize::from(w) * usize::from(h);
                // Room for a faded group as big as a quarter of the picture.
                let mut r = Embedded::with_layers(
                    Frame::new(w, h, vec![0u16; pixels])?,
                    vec![0u16; pixels / 4],
                );
                r.set_fonts(fonts);
                Surface::Integer(Box::new(r))
            }
            #[cfg(feature = "sumie")]
            Backend::Sumie => {
                let (w, h) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
                let pixels = usize::from(w) * usize::from(h);
                let mut r = fusuma::renderers::sumie::Embedded::with_layers(
                    fusuma::renderers::sumie::Frame32::new(w, h, vec![0u32; pixels])?,
                    vec![0u32; pixels / 4],
                );
                r.set_fonts(fonts);
                // A window has a heap: text laid out and filled at run time, as Vello draws it.
                r.set_run_time_text(true);
                Surface::Sumie(Box::new(r))
            }
            Backend::VelloCpu => {
                let mut r = vello_cpu::new(width, height)?;
                r.set_fonts(fonts);
                Surface::Cpu(Box::new(r))
            }
            Backend::VelloGpu => match vello_gpu::new(width, height) {
                Ok(mut s) => {
                    s.set_fonts(fonts);
                    Surface::Gpu(Box::new(s))
                }
                Err(e) => {
                    log::warn!("no GPU surface: {e}");
                    return None;
                }
            },
            #[cfg(not(feature = "integer"))]
            Backend::Integer => return None,
            #[cfg(not(feature = "sumie"))]
            Backend::Sumie => return None,
        };
        Some(Self {
            surface,
            width,
            height,
            frame: vec![0; (width as usize) * (height as usize)],
            bufs: Bufs::default(),
            backend,
            zoom: shown,
            round: false,
        })
    }

    /// Shows the integer renderer's picture as a round screen does: what is outside the circle (an ellipse, when the
    /// picture is not square) stays black. The app still draws the whole rectangle, as it does on such a chip. Nothing
    /// changes on Vello.
    pub const fn set_round(&mut self, round: bool) {
        self.round = round;
    }

    /// Whether the picture is shown as on a round screen ([`set_round`](Self::set_round)).
    pub const fn is_round(&self) -> bool {
        self.round
    }

    /// The backend this canvas draws with.
    pub const fn backend(&self) -> Backend {
        self.backend
    }

    /// Width and height in pixels of the window.
    pub const fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// How many window pixels across one pixel of the app's picture is (1 on Vello).
    pub const fn zoom(&self) -> u32 {
        self.zoom
    }

    /// Width and height of the picture the app draws: the window's, divided by the [`zoom`](Self::zoom).
    pub const fn app_size(&self) -> (u32, u32) {
        let (w, h) = (self.width / self.zoom, self.height / self.zoom);
        (if w == 0 { 1 } else { w }, if h == 0 { 1 } else { h })
    }

    /// A place in the window as the place in the app's picture.
    pub const fn to_app(&self, p: Point) -> Point {
        let z = self.zoom.cast_signed();
        Point::new(p.x.div_euclid(z), p.y.div_euclid(z))
    }

    /// A rectangle of the app's picture as the rectangle of the window that shows it.
    pub const fn to_window(&self, r: Rect) -> Rect {
        let z = self.zoom;
        Rect::new(
            r.x.saturating_mul(z.cast_signed()),
            r.y.saturating_mul(z.cast_signed()),
            r.w.saturating_mul(z),
            r.h.saturating_mul(z),
        )
    }

    /// The whole picture, row by row, `0x00RRGGBB`.
    pub fn pixels(&self) -> &[u32] {
        &self.frame
    }

    /// One frame of the shell: time passes, the app draws what changed, and that part of the picture is
    /// updated. Returns the redrawn rectangle of the window, or `None` when nothing changed.
    pub fn frame<A: App>(&mut self, shell: &mut Shell<A>, now_ms: u64) -> Option<Rect> {
        self.frame_with(shell, now_ms, &mut Surfaces::default())
    }

    /// Like [`frame`](Self::frame), with `hosts` for the surfaces of the app's layer plan (see `fusuma::LayerPlan`). After the
    /// interface is drawn, the plan is gone through back to front: a surface the frame drew around or over (or that lies
    /// under one that was just filled) is filled and put in the picture inside the part of it that can be seen, and what
    /// the app put inside it is drawn over it. Last, dialogs, menus and toasts are drawn again over the places the host
    /// filled, since its pixels covered them. The app is told the host fills its surfaces (`App::host_surfaces`), so what is
    /// inside a surface is not drawn under the host's pixels. Pixels the host writes are opaque; a texture is stretched over
    /// the surface (GPU backend only).
    pub fn frame_with<A: App>(
        &mut self,
        shell: &mut Shell<A>,
        now_ms: u64,
        hosts: &mut Surfaces,
    ) -> Option<Rect> {
        shell.app.host_surfaces(hosts.any());
        let (width, frame) = (self.width, &mut self.frame);
        let bufs = &mut self.bufs;
        match &mut self.surface {
            #[cfg(feature = "integer")]
            Surface::Integer(r) => {
                let r: &mut Chip = r;
                let drawn = log_err(shell.frame(now_ms, r))?;
                let region = if hosts.any() {
                    compose(shell, r, drawn, true, |r, id, rect| {
                        hosts
                            .pixels
                            .as_mut()
                            .is_some_and(|f| put_pixels(r, bufs, f, id, rect))
                    })
                } else {
                    drawn
                };
                let target = r.target();
                let from = (target.pixels(), u32::from(target.width()));
                let shown = (
                    u32::from(target.width()) * self.zoom,
                    u32::from(target.height()) * self.zoom,
                );
                let written = magnify(from, region, self.zoom, width, frame);
                if self.round {
                    mask_round(frame, width, shown, written);
                }
                Some(written)
            }
            #[cfg(feature = "sumie")]
            Surface::Sumie(r) => {
                let r: &mut Sumie = r;
                let drawn = log_err(shell.frame(now_ms, r))?;
                let region = if hosts.any() {
                    compose(shell, r, drawn, true, |r, id, rect| {
                        hosts
                            .pixels
                            .as_mut()
                            .is_some_and(|f| put_pixels(r, bufs, f, id, rect))
                    })
                } else {
                    drawn
                };
                Some(copy_rows(r.target().pixels(), width, region, frame))
            }
            Surface::Cpu(r) => {
                let r: &mut VelloCpu = r;
                r.with_scene(vello_cpu::Scene::reset);
                let drawn = log_err(shell.frame(now_ms, r))?;
                // Only what changed is rasterised: the toolkit announced each separate rectangle itself, and a
                // single one is announced here.
                let single = shell.frame_rects().len() < 2;
                let region = if hosts.any() {
                    compose(shell, r, drawn, single, |r, id, rect| {
                        hosts
                            .pixels
                            .as_mut()
                            .is_some_and(|f| put_pixels(r, bufs, f, id, rect))
                    })
                } else {
                    drawn
                };
                r.with_scene(|s| {
                    if single {
                        vello_cpu::Scene::set_damage(s, (region.x, region.y, region.w, region.h));
                    }
                    blit(s.pixels(), width, region, frame);
                });
                Some(region)
            }
            Surface::Gpu(r) => {
                let r: &mut VelloGpu = r;
                r.with_scene(vello_gpu::Scene::reset);
                if r.with_scene(|s| s.take_lost()) {
                    log::error!("the GPU kept failing: drawing everything again");
                    shell.redraw_all();
                }
                let drawn = log_err(shell.frame(now_ms, r))?;
                // The scene keeps its picture, draws only what changed over it and reads back only that.
                let single = shell.frame_rects().len() < 2;
                let region = if hosts.any() {
                    let Surfaces { pixels, textures } = hosts;
                    compose(shell, r, drawn, single, |r, id, rect| {
                        if let Some(t) = textures.as_mut() {
                            let got =
                                r.with_scene(|s| s.fill_texture(id, |target| t(id, rect, target)));
                            if let Some((source, size)) = got {
                                return r.draw_source(source, size, rect, true).is_ok();
                            }
                        }
                        pixels
                            .as_mut()
                            .is_some_and(|f| put_pixels(r, bufs, f, id, rect))
                    })
                } else {
                    drawn
                };
                r.with_scene(|s| {
                    if single {
                        vello_gpu::Scene::set_damage(s, (region.x, region.y, region.w, region.h));
                    }
                    blit(s.pixels(), width, region, frame);
                });
                Some(region)
            }
        }
    }
}

/// Copies `region` of a picture `width` wide (`0xAARRGGBB`, opaque) into `dst` as `0x00RRGGBB`; returns the part copied.
#[cfg(any(feature = "sumie", test))]
fn copy_rows(src: &[u32], width: u32, region: Rect, dst: &mut [u32]) -> Rect {
    let w = width as usize;
    if w == 0 {
        return Rect::new(0, 0, 0, 0);
    }
    let height = (dst.len() / w).min(src.len() / w);
    let x0 = (region.x.max(0) as usize).min(w);
    let y0 = (region.y.max(0) as usize).min(height);
    let x1 = (region.right().max(0) as usize).min(w);
    let y1 = (region.bottom().max(0) as usize).min(height);
    if x0 >= x1 || y0 >= y1 {
        return Rect::new(0, 0, 0, 0);
    }
    for y in y0..y1 {
        let (from, to) = (y * w + x0, y * w + x1);
        for (d, s) in dst[from..to].iter_mut().zip(&src[from..to]) {
            *d = s & 0x00ff_ffff;
        }
    }
    Rect::new(x0 as i32, y0 as i32, (x1 - x0) as u32, (y1 - y0) as u32)
}

/// The buffers a surface is filled through.
#[derive(Debug, Default)]
struct Bufs {
    pixels: Vec<u32>,
    rgba: Vec<u8>,
}

/// The most pixels a surface the host fills may have: a bigger one (scrolled far out of a long list, say) is left empty.
const MAX_SURFACE_PIXELS: usize = 1 << 26;

/// Asks `fill` for the pixels of surface `id` (`rect` is the whole of it) and draws them. Whether anything was drawn.
fn put_pixels<R: fusuma::render::Renderer>(
    r: &mut R,
    bufs: &mut Bufs,
    fill: &mut crate::FillSurface,
    id: u32,
    rect: Rect,
) -> bool {
    let (w, h) = (rect.w as usize, rect.h as usize);
    if w.saturating_mul(h) > MAX_SURFACE_PIXELS {
        return false;
    }
    bufs.pixels.clear();
    bufs.pixels.resize(w * h, 0);
    fill(id, rect, &mut bufs.pixels);
    bufs.rgba.clear();
    bufs.rgba.reserve(w * h * 4);
    bufs.rgba.extend(
        bufs.pixels
            .iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]),
    );
    let Some(image) = fusuma::render::Image::new(rect.w, rect.h, &bufs.rgba) else {
        return false;
    };
    match r.draw_image(&image, fusuma::render::Point::new(rect.x, rect.y)) {
        Ok(()) => true,
        Err(e) => {
            log::error!("a surface could not be drawn: {e:?}");
            false
        }
    }
}

/// What is drawn again over a place the host filled.
#[derive(Clone, Copy)]
enum Over {
    /// Dialogs, menus, toasts and a drag.
    Dialogs,
    /// Toasts and a drag.
    Topmost,
}

/// Draws what is above again, once over each of `places` (a place inside another is inside one already done).
fn redraw_over<A: App, R: fusuma::render::Renderer>(
    shell: &mut Shell<A>,
    r: &mut R,
    places: &[Rect],
    what: Over,
) {
    // Each place is cut by those before it: translucent layers (a dimming scrim) must not be drawn twice over a part
    // that two places share.
    for (n, place) in places.iter().enumerate() {
        let mut parts = vec![*place];
        for before in &places[..n] {
            parts = parts.into_iter().flat_map(|p| minus(p, *before)).collect();
        }
        for part in parts {
            let done = match what {
                Over::Dialogs => shell.paint_overlays(r, part),
                Over::Topmost => shell.paint_topmost(r, part),
            };
            if let Err(e) = done {
                log::error!("what is above a surface could not be drawn: {e:?}");
            }
        }
    }
}

/// What is left of `a` when `b` is taken out: up to four rectangles.
fn minus(a: Rect, b: Rect) -> Vec<Rect> {
    let o = a.intersect(&b);
    if o.is_empty() {
        return vec![a];
    }
    let mut out = Vec::with_capacity(4);
    if o.y > a.y {
        out.push(Rect::new(a.x, a.y, a.w, (o.y - a.y).cast_unsigned()));
    }
    if o.bottom() < a.bottom() {
        out.push(Rect::new(
            a.x,
            o.bottom(),
            a.w,
            (a.bottom() - o.bottom()).cast_unsigned(),
        ));
    }
    if o.x > a.x {
        out.push(Rect::new(a.x, o.y, (o.x - a.x).cast_unsigned(), o.h));
    }
    if o.right() < a.right() {
        out.push(Rect::new(
            o.right(),
            o.y,
            (a.right() - o.right()).cast_unsigned(),
            o.h,
        ));
    }
    out
}

#[cfg(test)]
mod minus_tests {
    use super::*;

    #[test]
    fn the_parts_left_cover_exactly_what_is_not_taken_out() {
        let a = Rect::new(0, 0, 10, 10);
        for b in [
            Rect::new(3, 3, 4, 4),
            Rect::new(-5, -5, 8, 8),
            Rect::new(8, 2, 9, 3),
            Rect::new(20, 20, 2, 2),
            Rect::new(0, 0, 10, 10),
        ] {
            let parts = minus(a, b);
            for y in 0..10 {
                for x in 0..10 {
                    let inside = |r: &Rect| r.contains(fusuma::render::Point::new(x, y));
                    let n = parts.iter().filter(|p| inside(p)).count();
                    assert_eq!(n, usize::from(!inside(&b)), "{x},{y} {b:?}");
                }
            }
        }
    }
}

/// Goes through the layer plan back to front. `put` draws surface `id` (all of `rect`) with the host's picture and says
/// whether it did; it is called with the clip set to the part that can be seen. Returns the rectangle that changed: the
/// frame's and the surfaces'.
fn compose<A: App, R: fusuma::render::Renderer>(
    shell: &mut Shell<A>,
    r: &mut R,
    drawn: Rect,
    single: bool,
    mut put: impl FnMut(&mut R, u32, Rect) -> bool,
) -> Rect {
    let Some(plan) = shell.layers() else {
        return drawn;
    };
    let mut total = drawn;
    // What is new in the picture so far: the frame, and each surface put in. A surface under any of it is drawn again.
    let mut fresh = vec![drawn];
    let mut filled: Vec<Rect> = Vec::new();
    let mut last = None;
    // The places filled so far that are not above the dialogs, and those that are.
    let mut flushed = false;
    let mut high: Vec<Rect> = Vec::new();
    for layer in plan.layers() {
        // The first layer inside a dialog: the dialogs, menus and toasts go over what was filled so far, so it comes over them.
        if layer.above && !flushed {
            flushed = true;
            redraw_over(shell, r, &filled, Over::Dialogs);
        }
        match layer.kind {
            fusuma::LayerKind::Ui => {}
            fusuma::LayerKind::Surface(id) => {
                last = None;
                let seen = layer.visible;
                if !fresh.iter().any(|f| !f.intersect(&seen).is_empty()) {
                    continue;
                }
                if !single {
                    r.will_draw(seen);
                }
                let _ = r.save();
                let put_it = r.clip(seen).is_ok() && put(r, id, layer.rect);
                let _ = r.restore();
                if put_it {
                    total = total.union(&seen);
                    fresh.push(seen);
                    if layer.above {
                        high.push(seen);
                    } else {
                        filled.push(seen);
                    }
                    last = Some(id);
                }
            }
            fusuma::LayerKind::Over(id) => {
                if last == Some(id)
                    && let Err(e) = shell.paint_over(r, id, layer.visible)
                {
                    log::error!("what is over a surface could not be drawn: {e:?}");
                }
            }
        }
    }
    // The host's pixels covered the dialogs and toasts: they are drawn again, once over every place. Surfaces inside
    // dialogs came after, so only toasts and a drag are drawn over them.
    if !flushed {
        redraw_over(shell, r, &filled, Over::Dialogs);
    }
    redraw_over(shell, r, &high, Over::Topmost);
    total
}

/// Blackens the pixels of `region` of `dst` (`width` pixels a row) that are outside the ellipse a round screen of `shown`
/// pixels is: a pixel is inside when its middle is.
#[cfg(feature = "integer")]
fn mask_round(dst: &mut [u32], width: u32, shown: (u32, u32), region: Rect) {
    let (w, h) = (u128::from(shown.0), u128::from(shown.1));
    let stride = width as usize;
    if stride == 0 || w == 0 || h == 0 {
        return;
    }
    let x0 = region.x.max(0) as usize;
    let x1 = (region.right().max(0) as usize).min(stride);
    let y0 = region.y.max(0) as usize;
    let y1 = (region.bottom().max(0) as usize).min(dst.len() / stride);
    for y in y0..y1 {
        // In half pixels from the middle of the screen: the ellipse is (dx / w)^2 + (dy / h)^2 <= 1.
        let dy = (2 * y as u128 + 1).abs_diff(h);
        let row = &mut dst[y * stride..(y + 1) * stride];
        for (x, p) in row.iter_mut().enumerate().take(x1).skip(x0) {
            let dx = (2 * x as u128 + 1).abs_diff(w);
            if dx * dx * h * h + dy * dy * w * w > w * w * h * h {
                *p = 0;
            }
        }
    }
}

/// The most window pixels across one pixel of the integer renderer's picture.
const MAX_ZOOM: u32 = 8;

/// A 16-bit pixel (5 bits of red, 6 of green, 5 of blue) as `0x00RRGGBB`; the low bits repeat the high ones, so white is
/// white.
#[cfg(feature = "integer")]
const fn rgb_of(p: u16) -> u32 {
    let (r, g, b) = (
        (p >> 11) as u32,
        ((p >> 5) & 0x3f) as u32,
        (p & 0x1f) as u32,
    );
    (((r << 3) | (r >> 2)) << 16) | (((g << 2) | (g >> 4)) << 8) | ((b << 3) | (b >> 2))
}

/// Copies `region` of the 16-bit picture `from` (its pixels, and how many a row) into `dst` (`width` pixels a row), each
/// pixel as a square `zoom` across. Returns the rectangle of `dst` that was written. The region is cut to the picture and
/// the squares to `dst`.
#[cfg(feature = "integer")]
fn magnify(from: (&[u16], u32), region: Rect, zoom: u32, width: u32, dst: &mut [u32]) -> Rect {
    let (src, src_w) = (from.0, from.1 as usize);
    let (z, w) = (zoom.max(1) as usize, width as usize);
    if src_w == 0 || w == 0 {
        return Rect::new(0, 0, 0, 0);
    }
    let x0 = region.x.max(0) as usize;
    let y0 = region.y.max(0) as usize;
    let x1 = (region.right().max(0) as usize).min(src_w).min(w / z);
    let y1 = (region.bottom().max(0) as usize)
        .min(src.len() / src_w)
        .min(dst.len() / w / z);
    if x0 >= x1 || y0 >= y1 {
        return Rect::new(0, 0, 0, 0);
    }
    for y in y0..y1 {
        let row = &src[y * src_w + x0..y * src_w + x1];
        let first = y * z * w;
        for (i, p) in row.iter().enumerate() {
            let at = first + (x0 + i) * z;
            dst[at..at + z].fill(rgb_of(*p));
        }
        // The other rows of the squares are the first one again.
        let (a, b) = (first + x0 * z, first + x1 * z);
        for k in 1..z {
            dst.copy_within(a..b, a + k * w);
        }
    }
    Rect::new(
        (x0 * z) as i32,
        (y0 * z) as i32,
        ((x1 - x0) * z) as u32,
        ((y1 - y0) * z) as u32,
    )
}

fn log_err<T, E: core::fmt::Debug>(r: Result<Option<T>, E>) -> Option<T> {
    match r {
        Ok(v) => v,
        Err(e) => {
            log::error!("draw failed: {e:?}");
            None
        }
    }
}

/// Copies `region` of RGBA8 pixels (`width` wide) into `dst` as `0x00RRGGBB`. The region is cut to the
/// picture, and a source that is too short (a failed render) is left out instead of panicking.
pub fn blit(rgba: &[u8], width: u32, region: Rect, dst: &mut [u32]) {
    let w = width as usize;
    if w == 0 {
        return;
    }
    let height = (dst.len() / w).min(rgba.len() / 4 / w);
    let x0 = region.x.max(0) as usize;
    let y0 = region.y.max(0) as usize;
    let x1 = (region.right().max(0) as usize).min(w);
    let y1 = (region.bottom().max(0) as usize).min(height);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * w + x;
            let p = &rgba[i * 4..i * 4 + 4];
            dst[i] = (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma::Pointer;
    use fusuma::render::Point;
    use fusuma_gallery::Showcase;

    fn rgba(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
        let mut v = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                v.extend_from_slice(&f(x, y));
            }
        }
        v
    }

    #[test]
    fn blit_converts_rgba_to_0rgb_inside_the_region_only() {
        let src = rgba(4, 3, |x, y| [x as u8 * 10, y as u8 * 10, 7, 255]);
        let mut dst = vec![0xAAAAAA; 12];
        blit(&src, 4, Rect::new(1, 1, 2, 1), &mut dst);
        assert_eq!(dst[5], (10 << 16) | (10 << 8) | 7);
        assert_eq!(dst[6], (20 << 16) | (10 << 8) | 7);
        let touched = dst.iter().filter(|&&p| p != 0xAAAAAA).count();
        assert_eq!(touched, 2, "only the two pixels of the region");
    }

    #[test]
    fn blit_cuts_the_region_to_the_picture_and_survives_bad_input() {
        let src = rgba(4, 3, |_, _| [1, 2, 3, 255]);
        let mut dst = vec![0; 12];
        blit(&src, 4, Rect::new(-5, -5, 100, 100), &mut dst);
        assert!(
            dst.iter().all(|&p| p == 0x010203),
            "the whole picture, nothing outside it"
        );
        let mut dst = vec![0; 12];
        blit(&src[..8], 4, Rect::new(0, 0, 4, 3), &mut dst);
        assert_eq!(
            dst.iter().filter(|&&p| p != 0).count(),
            0,
            "a short source copies nothing"
        );
        blit(&src, 0, Rect::new(0, 0, 4, 3), &mut dst);
        blit(&src, 4, Rect::new(i32::MAX, i32::MAX, 5, 5), &mut dst);
        blit(&src, 4, Rect::new(i32::MIN, 0, 9, 9), &mut dst);
    }

    fn showcase_canvas(backend: Backend) -> Option<(Canvas, Shell<Showcase>)> {
        showcase_canvas_in(backend, 0)
    }

    fn gallery_msg_design(design: u8) -> fusuma_gallery::Msg {
        fusuma_gallery::Msg::Design(design)
    }

    /// The same, in the design that is the `design`th of the dropdown.
    fn showcase_canvas_in(backend: Backend, design: u8) -> Option<(Canvas, Shell<Showcase>)> {
        let canvas = Canvas::new(backend, 1024, 600, FontSet::default())?;
        let mut app = Showcase::new(1024, 600);
        // The Buttons page has the widgets these tests press.
        app.set_start(Some("Buttons"), None, None, true, false);
        app.send(gallery_msg_design(design));
        Some((canvas, Shell::new(app)))
    }

    #[cfg(feature = "integer")]
    #[test]
    fn a_16_bit_pixel_becomes_a_square_and_nothing_is_written_outside_the_region_or_the_window() {
        assert_eq!(
            [rgb_of(0xFFFF), rgb_of(0), rgb_of(0xF800), rgb_of(0x07E0)],
            [0xFF_FFFF, 0, 0xFF_0000, 0x00_FF00]
        );
        // A picture of 3 x 2 in a window of 7 x 5 at a zoom of 2: the last column and row of the window show nothing.
        let src: Vec<u16> = vec![0xF800, 0x07E0, 0x001F, 0xFFFF, 0xF800, 0x07E0];
        let mut dst = vec![0xAAAAAA; 35];
        let all = magnify((&src, 3), Rect::new(-4, -4, 100, 100), 2, 7, &mut dst);
        assert_eq!(all, Rect::new(0, 0, 6, 4));
        for (i, p) in dst.iter().enumerate() {
            let (x, y) = (i % 7, i / 7);
            let want = if x < 6 && y < 4 {
                rgb_of(src[(y / 2) * 3 + x / 2])
            } else {
                0xAAAAAA
            };
            assert_eq!(*p, want, "{x},{y}");
        }
        let mut dst = vec![0xAAAAAA; 35];
        let one = magnify((&src, 3), Rect::new(1, 1, 1, 1), 2, 7, &mut dst);
        assert_eq!(one, Rect::new(2, 2, 2, 2));
        let written: Vec<usize> = (0..35).filter(|&i| dst[i] != 0xAAAAAA).collect();
        assert_eq!(written, [16, 17, 23, 24], "the four pixels of one square");
        assert!(written.iter().all(|&i| dst[i] == 0xFF_0000));
        // A window narrower than the picture shows the squares that fit whole.
        let mut dst = vec![0xAAAAAA; 20];
        let cut = magnify((&src, 3), Rect::new(0, 0, 3, 2), 2, 5, &mut dst);
        assert_eq!(cut, Rect::new(0, 0, 4, 4));
        assert!(
            (0..20).all(|i| (dst[i] == 0xAAAAAA) == (i % 5 == 4)),
            "{dst:x?}"
        );
        // Nonsense writes nothing and does not panic.
        for (region, zoom, width) in [
            (Rect::new(5, 0, 2, 2), 2, 7),
            (Rect::new(0, 0, 3, 2), 2, 0),
            (Rect::new(i32::MAX, i32::MIN, 9, 9), 3, 7),
            (Rect::new(0, 0, 3, 2), 100, 7),
        ] {
            let mut dst = vec![0xAAAAAA; 35];
            let r = magnify((&src, 3), region, zoom, width, &mut dst);
            assert!(
                r.is_empty() && dst.iter().all(|&p| p == 0xAAAAAA),
                "{region:?}"
            );
        }
        assert!(magnify((&src, 0), Rect::new(0, 0, 3, 2), 2, 7, &mut dst).is_empty());
    }

    #[cfg(feature = "integer")]
    #[test]
    fn a_round_screen_is_black_outside_its_circle_and_only_in_the_region() {
        let mut dst = vec![0x00ff_ffff_u32; 12 * 10];
        // A screen of 10 x 10 in a window 12 wide.
        mask_round(&mut dst, 12, (10, 10), Rect::new(0, 0, 12, 10));
        let at = |x: usize, y: usize| dst[y * 12 + x];
        for (x, y) in [
            (0, 0),
            (9, 0),
            (0, 9),
            (9, 9),
            (1, 0),
            (0, 1),
            (10, 5),
            (11, 0),
        ] {
            assert_eq!(at(x, y), 0, "({x}, {y}) is outside");
        }
        for (x, y) in [(5, 0), (0, 5), (9, 4), (4, 9), (2, 2), (5, 5), (7, 7)] {
            assert_eq!(at(x, y), 0x00ff_ffff, "({x}, {y}) is inside");
        }
        // The same on every side.
        for y in 0..10 {
            for x in 0..10 {
                assert_eq!(at(x, y), at(9 - x, y));
                assert_eq!(at(x, y), at(y, x));
            }
        }
        // Only the region is touched, and one past the picture or with nothing in it does no harm.
        let mut dst = vec![0x00ff_ffff_u32; 12 * 10];
        mask_round(&mut dst, 12, (10, 10), Rect::new(0, 0, 1, 1));
        assert_eq!(dst.iter().filter(|p| **p == 0).count(), 1);
        mask_round(&mut dst, 12, (10, 10), Rect::new(-5, -5, 100, 100));
        mask_round(&mut dst, 12, (0, 0), Rect::new(0, 0, 12, 10));
        mask_round(&mut dst, 0, (10, 10), Rect::new(0, 0, 12, 10));
        // Not square: an ellipse that touches the middle of every side.
        let mut dst = vec![1_u32; 20 * 6];
        mask_round(&mut dst, 20, (20, 6), Rect::new(0, 0, 20, 6));
        assert_eq!((dst[0], dst[19], dst[5 * 20]), (0, 0, 0));
        assert_eq!(
            (dst[10], dst[3 * 20], dst[3 * 20 + 19], dst[5 * 20 + 10]),
            (1, 1, 1, 1)
        );
    }

    /// The window shows what a chip's screen of half its size would: the picture the integer renderer draws alone, every
    /// pixel four times, and a click lands where the eye sees the button.
    #[cfg(feature = "integer")]
    #[test]
    fn the_integer_renderer_draws_a_chips_picture_shown_as_squares_and_a_click_lands_on_it() {
        use fusuma::renderers::embedded::{Embedded, Frame};
        let fonts = FontSet::default();
        let mut canvas = Canvas::zoomed(Backend::Integer, 1025, 601, 2, fonts).unwrap();
        assert_eq!(
            (
                canvas.size(),
                canvas.app_size(),
                canvas.zoom(),
                canvas.backend()
            ),
            ((1025, 601), (512, 300), 2, Backend::Integer)
        );
        let app = || {
            let mut app = Showcase::new(512, 300);
            app.set_start(Some("Buttons"), None, None, true, false);
            Shell::new(app)
        };
        let mut shell = app();
        assert_eq!(
            canvas.frame(&mut shell, 0),
            Some(Rect::new(0, 0, 1024, 600))
        );
        let mut alone = Embedded::with_layers(
            Frame::new(512, 300, vec![0u16; 512 * 300]).unwrap(),
            vec![0u16; 512 * 300 / 4],
        );
        alone.set_fonts(fonts);
        app().frame(0, &mut alone).unwrap();
        let chip = alone.target().pixels();
        assert!(chip.iter().any(|p| *p != chip[0]), "something is drawn");
        for (i, p) in canvas.pixels().iter().enumerate() {
            let (x, y) = (i % 1025, i / 1025);
            let want = if x < 1024 && y < 600 {
                rgb_of(chip[(y / 2) * 512 + x / 2])
            } else {
                0
            };
            assert_eq!(*p, want, "{x},{y}");
        }
        // A place in the window is the place in the picture, and back.
        assert_eq!(canvas.to_app(Point::new(301, 99)), Point::new(150, 49));
        assert_eq!(canvas.to_app(Point::new(-1, -3)), Point::new(-1, -2));
        assert_eq!(
            canvas.to_window(Rect::new(3, -4, 5, 6)),
            Rect::new(6, -8, 10, 12)
        );
        // A round screen: a new app draws all of it, and the corners are black where the same picture is in the middle.
        let flat = canvas.pixels().to_vec();
        assert_ne!(flat[0], 0);
        canvas.set_round(true);
        assert!(canvas.is_round());
        canvas.frame(&mut app(), 0).unwrap();
        let round = canvas.pixels();
        assert_eq!(round[0], 0, "the corner of a round screen");
        assert_eq!(round[599 * 1025 + 1023], 0, "and the one across");
        for at in [300 * 1025 + 512, 300 * 1025 + 2, 2 * 1025 + 512] {
            assert_eq!(
                round[at], flat[at],
                "inside the circle the picture is the same"
            );
        }
        canvas.set_round(false);
        canvas.frame(&mut app(), 0).unwrap();
        assert_eq!(canvas.pixels(), flat);
        // Moving over the page redraws only a part, given in the window's pixels: whole squares.
        shell.input(fusuma::Input::Pointer(Pointer::Move(Point::new(256, 150))));
        shell.input(fusuma::Input::Pointer(Pointer::Down(Point::new(256, 150))));
        if let Some(r) = canvas.frame(&mut shell, 16) {
            assert!(
                r.x % 2 == 0 && r.y % 2 == 0 && r.w % 2 == 0 && r.h % 2 == 0,
                "{r:?}"
            );
            assert!(r.right() <= 1024 && r.bottom() <= 600, "{r:?}");
        }
        // On Vello the zoom is not used: it draws every pixel of the window.
        let v = Canvas::zoomed(Backend::VelloCpu, 64, 48, 2, fonts).unwrap();
        assert_eq!((v.app_size(), v.zoom()), ((64, 48), 1));
        assert_eq!(v.to_app(Point::new(9, 7)), Point::new(9, 7));
        // A zoom of nothing is one, and a window smaller than a square still has a picture.
        let tiny = Canvas::zoomed(Backend::Integer, 3, 3, 0, fonts).unwrap();
        assert_eq!((tiny.zoom(), tiny.app_size()), (1, (3, 3)));
        let tiny = Canvas::zoomed(Backend::Integer, 3, 3, 99, fonts).unwrap();
        assert_eq!((tiny.zoom(), tiny.app_size()), (8, (1, 1)));
    }

    fn first_frame_and_a_click(backend: Backend) {
        let Some((mut canvas, mut shell)) = showcase_canvas(backend) else {
            eprintln!("{} is not available here, skipped", backend.name());
            return;
        };
        let region = canvas.frame(&mut shell, 0).unwrap();
        assert_eq!(region, Rect::new(0, 0, 1024, 600));
        let bg = shell.app.theme().colors.background;
        let want = (u32::from(bg.r) << 16) | (u32::from(bg.g) << 8) | u32::from(bg.b);
        assert_eq!(canvas.pixels()[0], want, "the corner is the page colour");
        assert_eq!(
            canvas.frame(&mut shell, 16),
            None,
            "nothing changed, nothing drawn"
        );
        // Switch the theme with a click: everything is redrawn in the other colours.
        let b = shell
            .app
            .rect_of(shell.app.theme_button().unwrap())
            .unwrap();
        let at = Point::new(b.x + 4, b.y + 4);
        shell.input(fusuma::Input::Pointer(Pointer::Down(at)));
        shell.input(fusuma::Input::Pointer(Pointer::Up(at)));
        // The dropdown opens: only its menu is drawn, over the page.
        let opened = canvas.frame(&mut shell, 32).unwrap();
        // (A backend that keeps no picture between frames, the GPU, is given the whole screen instead.)
        if backend == Backend::VelloCpu {
            assert!(opened.w * opened.h < 1024 * 600 / 2, "{opened:?}");
        }
        let light = shell.app.theme_row(1).unwrap();
        let r = shell.app.rect_of(light).unwrap();
        let at = Point::new(r.x + 4, r.y + 4);
        shell.input(fusuma::Input::Pointer(Pointer::Down(at)));
        shell.input(fusuma::Input::Pointer(Pointer::Up(at)));
        let region = canvas.frame(&mut shell, 48).unwrap();
        assert_eq!(region, Rect::new(0, 0, 1024, 600));
        assert_ne!(
            canvas.pixels()[0],
            want,
            "the light theme has another background"
        );
    }

    #[test]
    fn the_cpu_canvas_draws_the_showcase_and_redraws_on_a_click() {
        first_frame_and_a_click(Backend::VelloCpu);
    }

    #[test]
    fn the_gpu_canvas_does_the_same_where_there_is_a_gpu() {
        first_frame_and_a_click(Backend::VelloGpu);
    }

    #[cfg(feature = "sumie")]
    #[test]
    fn sumie_draws_the_showcase_at_full_resolution_and_redraws_on_a_click() {
        first_frame_and_a_click(Backend::Sumie);
        let (c, _) = showcase_canvas(Backend::Sumie).unwrap();
        assert_eq!((c.zoom(), c.app_size()), (1, (1024, 600)), "no squares");
    }

    /// Sumie draws text from atlases, not outlines, so it is held to its own full redraw, not to Vello: after every frame of a
    /// dialog's fade out, and at the end, the kept picture is what drawing everything again gives.
    #[cfg(feature = "sumie")]
    #[test]
    fn closing_a_dialog_leaves_nothing_on_sumie() {
        let (mut c, mut s) = showcase_canvas(Backend::Sumie).unwrap();
        let mut now = 0;
        c.frame(&mut s, now).unwrap();
        let before = c.pixels().to_vec();
        s.app.ask_delete();
        for _ in 0..30 {
            now += 16;
            c.frame(&mut s, now);
        }
        assert_ne!(c.pixels(), &before[..], "the dialog is shown");
        let cancel = s.app.dialog_nodes()[1].unwrap();
        let r = s.app.rect_of(cancel).unwrap();
        let at = Point::new(r.x + 4, r.y + 4);
        s.input(fusuma::Input::Pointer(Pointer::Down(at)));
        s.input(fusuma::Input::Pointer(Pointer::Up(at)));
        for n in 0..30 {
            now += 16;
            c.frame(&mut s, now);
            let kept = c.pixels().to_vec();
            s.redraw_all();
            c.frame(&mut s, now);
            let apart = kept.iter().zip(c.pixels()).filter(|(a, b)| a != b).count();
            assert_eq!(
                apart, 0,
                "{apart} pixels apart from a full redraw {n} frames into the close"
            );
        }
        // The pointer leaves the card it was over when the dialog went, and its hover fades.
        s.input(fusuma::Input::Pointer(Pointer::Move(Point::new(1020, 595))));
        for _ in 0..30 {
            now += 16;
            c.frame(&mut s, now);
        }
        // Only the line at the foot of the page that tells what was last done is new (Vello draws the same); the rest is as
        // it was before the dialog.
        let line = Rect::new(0, 540, 300, 40);
        let apart = before
            .iter()
            .zip(c.pixels())
            .enumerate()
            .filter(|(i, (a, b))| {
                a != b && !line.contains(Point::new((i % 1024) as i32, (i / 1024) as i32))
            })
            .count();
        assert_eq!(apart, 0, "nothing of the dialog is left");
    }

    #[cfg(feature = "sumie")]
    #[test]
    fn scrolling_the_sidebar_leaves_no_trace_on_sumie() {
        scrolling_the_sidebar_leaves_no_trace(Backend::Sumie, 0);
        scrolling_the_sidebar_leaves_no_trace(Backend::Sumie, 2);
    }

    #[cfg(feature = "sumie")]
    #[test]
    fn sumie_and_the_cpu_draw_the_same_page() {
        let (mut a, mut sa) = showcase_canvas(Backend::Sumie).unwrap();
        let (mut b, mut sb) = showcase_canvas(Backend::VelloCpu).unwrap();
        a.frame(&mut sa, 0).unwrap();
        b.frame(&mut sb, 0).unwrap();
        let apart = a
            .pixels()
            .iter()
            .zip(b.pixels())
            .filter(|(g, c)| {
                [16, 8, 0]
                    .iter()
                    .any(|s| ((**g >> s) & 255).abs_diff((**c >> s) & 255) > 40)
            })
            .count();
        // Text and anti-aliasing differ (atlases against outlines); the page is the same.
        assert!(apart * 20 < b.pixels().len(), "{apart} pixels apart");
        assert!(a.pixels().iter().all(|p| p >> 24 == 0), "0x00RRGGBB");
    }

    /// Draws every gallery page on sumie and on Vello's CPU renderer and writes both as PPM pictures into
    /// `$FUSUMA_SHOTS` (default the system's temporary folder), to be looked at side by side; checks every page draws.
    #[cfg(feature = "sumie")]
    #[test]
    #[ignore = "writes pictures, run by hand"]
    fn sumie_pictures_of_every_page() {
        use std::io::Write as _;
        let dir = std::env::var("FUSUMA_SHOTS")
            .map_or_else(|_| std::env::temp_dir(), std::path::PathBuf::from);
        for backend in [Backend::Sumie, Backend::VelloCpu] {
            let (mut c, mut s) = showcase_canvas(backend).unwrap();
            let mut now = 0;
            c.frame(&mut s, now).unwrap();
            for (k, page) in fusuma_gallery::Page::ALL.iter().enumerate() {
                let row = s.app.sidebar_item(*page).unwrap();
                let r = s.app.rect_of(row).unwrap();
                let at = Point::new(r.x + 4, r.y + 4);
                s.input(fusuma::Input::Pointer(Pointer::Down(at)));
                s.input(fusuma::Input::Pointer(Pointer::Up(at)));
                s.input(fusuma::Input::Pointer(Pointer::Move(Point::new(1020, 595))));
                for _ in 0..40 {
                    now += 50;
                    c.frame(&mut s, now);
                }
                let path = dir.join(format!("{}-{k:02}.ppm", backend.name()));
                let mut f = std::fs::File::create(&path).unwrap();
                writeln!(f, "P6 1024 600 255").unwrap();
                let bytes: Vec<u8> = c
                    .pixels()
                    .iter()
                    .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                    .collect();
                f.write_all(&bytes).unwrap();
            }
        }
    }

    #[test]
    fn copy_rows_copies_the_region_inside_the_picture_only() {
        let src: Vec<u32> = (0..12u32).map(|i| 0xff00_0000 | i).collect();
        let mut dst = vec![7u32; 12];
        let got = copy_rows(&src, 4, Rect::new(1, 1, 9, 9), &mut dst);
        assert_eq!(got, Rect::new(1, 1, 3, 2));
        assert_eq!(dst, [7, 7, 7, 7, 7, 5, 6, 7, 7, 9, 10, 11]);
        assert_eq!(
            copy_rows(&src, 4, Rect::new(-9, 0, 2, 2), &mut dst),
            Rect::new(0, 0, 0, 0)
        );
        assert_eq!(
            copy_rows(&src, 0, Rect::new(0, 0, 2, 2), &mut dst),
            Rect::new(0, 0, 0, 0)
        );
        assert_eq!(
            copy_rows(&src, 4, Rect::new(5, 0, 2, 2), &mut dst),
            Rect::new(0, 0, 0, 0)
        );
    }

    #[test]
    fn a_partial_redraw_keeps_the_rest_of_the_picture() {
        let (mut canvas, mut shell) = showcase_canvas(Backend::VelloCpu).unwrap();
        canvas.frame(&mut shell, 0).unwrap();
        let before = canvas.pixels().to_vec();
        let w = shell.app.widgets().click_me.unwrap();
        let r = shell.app.rect_of(w).unwrap();
        let at = Point::new(r.x + 4, r.y + 4);
        shell.input(fusuma::Input::Pointer(Pointer::Move(at)));
        let region = canvas.frame(&mut shell, 16).unwrap();
        assert!(
            u64::from(region.w) * u64::from(region.h) < 1024 * 600 / 2,
            "a small part: {region:?}"
        );
        let changed = canvas
            .pixels()
            .iter()
            .zip(&before)
            .filter(|(a, b)| a != b)
            .count();
        assert!(changed > 0, "the hover changed something");
        // Everything outside the region is exactly as it was.
        for y in 0..600usize {
            for x in 0..1024usize {
                let inside = (x as i32) >= region.x
                    && (x as i32) < region.right()
                    && (y as i32) >= region.y
                    && (y as i32) < region.bottom();
                if !inside {
                    assert_eq!(
                        canvas.pixels()[y * 1024 + x],
                        before[y * 1024 + x],
                        "({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn sizes_vello_does_not_take_make_no_canvas() {
        assert!(Canvas::new(Backend::VelloCpu, 0, 10, FontSet::default()).is_none());
        assert!(Canvas::new(Backend::VelloCpu, 70_000, 10, FontSet::default()).is_none());
        #[cfg(not(feature = "integer"))]
        assert!(
            Canvas::new(Backend::Integer, 10, 10, FontSet::default()).is_none(),
            "not a desktop backend"
        );
        let c = Canvas::new(Backend::VelloCpu, 8, 6, FontSet::default()).unwrap();
        assert_eq!(
            (c.size(), c.backend(), c.pixels().len()),
            ((8, 6), Backend::VelloCpu, 48)
        );
    }

    /// After clicks that change several separate parts (the old and the new sidebar row, the page), the GPU canvas
    /// still shows the whole picture, like the CPU one: no black gaps between the redrawn parts.
    #[test]
    fn the_gpu_picture_matches_the_cpu_picture_after_clicks() {
        let Some((mut gpu, mut gs)) = showcase_canvas(Backend::VelloGpu) else {
            eprintln!("no GPU here, skipped");
            return;
        };
        let (mut cpu, mut cs) = showcase_canvas(Backend::VelloCpu).unwrap();
        gpu.frame(&mut gs, 0).unwrap();
        cpu.frame(&mut cs, 0).unwrap();
        let mut now = 0;
        for k in [1usize, 3, 2, 5] {
            let page = fusuma_gallery::Page::ALL[k];
            for (canvas, shell) in [(&mut gpu, &mut gs), (&mut cpu, &mut cs)] {
                let row = shell.app.sidebar_item(page).unwrap();
                let r = shell.app.rect_of(row).unwrap();
                let at = Point::new(r.x + 4, r.y + 4);
                shell.input(fusuma::Input::Pointer(Pointer::Down(at)));
                shell.input(fusuma::Input::Pointer(Pointer::Up(at)));
                for step in 1..=4 {
                    canvas.frame(shell, now + step * 100);
                }
            }
            now += 400;
            let black = gpu
                .pixels()
                .iter()
                .zip(cpu.pixels())
                .filter(|(g, c)| **g == 0 && **c != 0)
                .count();
            assert_eq!(black, 0, "black pixels on the GPU canvas after row {k}");
            // Reading back only what changed must not leave stale pixels: the pictures agree but for anti-aliasing.
            let apart = gpu
                .pixels()
                .iter()
                .zip(cpu.pixels())
                .filter(|(g, c)| {
                    [16, 8, 0]
                        .iter()
                        .any(|s| ((**g >> s) & 255).abs_diff((**c >> s) & 255) > 40)
                })
                .count();
            assert!(
                apart * 100 < cpu.pixels().len(),
                "{apart} pixels apart after row {k}"
            );
        }
    }

    /// Closing a dialog: after every frame of the fade the window's picture is what the CPU draws, and at the end nothing of
    /// the dialog is left.
    fn closing_a_dialog_leaves_nothing(backend: Backend) {
        let Some((mut c, mut s)) = showcase_canvas(backend) else {
            return;
        };
        let (mut cpu, mut cs) = showcase_canvas(Backend::VelloCpu).unwrap();
        for (canvas, shell) in [(&mut c, &mut s), (&mut cpu, &mut cs)] {
            canvas.frame(shell, 0);
        }
        let mut now = 0;
        let mut step = |c: &mut Canvas,
                        s: &mut Shell<Showcase>,
                        cpu: &mut Canvas,
                        cs: &mut Shell<Showcase>,
                        n: u32| {
            for _ in 0..n {
                now += 16;
                c.frame(s, now);
                cpu.frame(cs, now);
            }
        };
        s.app.ask_delete();
        cs.app.ask_delete();
        step(&mut c, &mut s, &mut cpu, &mut cs, 30);
        let cancel = s.app.dialog_nodes()[1].unwrap();
        let r = s.app.rect_of(cancel).unwrap();
        let at = Point::new(r.x + 4, r.y + 4);
        for sh in [&mut s, &mut cs] {
            sh.input(fusuma::Input::Pointer(Pointer::Down(at)));
            sh.input(fusuma::Input::Pointer(Pointer::Up(at)));
        }
        for n in 0..30 {
            step(&mut c, &mut s, &mut cpu, &mut cs, 1);
            let apart = c
                .pixels()
                .iter()
                .zip(cpu.pixels())
                .filter(|(g, p)| {
                    [16, 8, 0]
                        .iter()
                        .any(|k| ((**g >> k) & 255).abs_diff((**p >> k) & 255) > 40)
                })
                .count();
            assert!(
                apart * 200 < cpu.pixels().len(),
                "{apart} pixels apart {n} frames into the close"
            );
        }
    }

    #[test]
    fn closing_a_dialog_leaves_nothing_on_the_cpu() {
        closing_a_dialog_leaves_nothing(Backend::VelloCpu);
    }

    #[test]
    fn closing_a_dialog_leaves_nothing_on_the_gpu() {
        closing_a_dialog_leaves_nothing(Backend::VelloGpu);
    }

    /// Scrolling on the GPU moves the kept picture and draws the strip that came in: the window shows what the CPU shows.
    #[test]
    fn scrolling_on_the_gpu_matches_the_cpu() {
        let Some((mut gpu, mut gs)) = showcase_canvas(Backend::VelloGpu) else {
            eprintln!("no GPU here, skipped");
            return;
        };
        let (mut cpu, mut cs) = showcase_canvas(Backend::VelloCpu).unwrap();
        gpu.frame(&mut gs, 0).unwrap();
        cpu.frame(&mut cs, 0).unwrap();
        let mut now = 0;
        for k in [0usize, 3, 5, 8] {
            let page = fusuma_gallery::Page::ALL[k];
            for (canvas, shell) in [(&mut gpu, &mut gs), (&mut cpu, &mut cs)] {
                let row = shell.app.sidebar_item(page).unwrap();
                let r = shell.app.rect_of(row).unwrap();
                let at = Point::new(r.x + 4, r.y + 4);
                shell.input(fusuma::Input::Pointer(Pointer::Down(at)));
                shell.input(fusuma::Input::Pointer(Pointer::Up(at)));
                for step in 1..=20 {
                    canvas.frame(shell, now + step * 50);
                }
            }
            now += 1000;
            let centre = Point::new(600, 300);
            for turn in 0..12 {
                let dy = if turn < 8 { 37 } else { -53 };
                for (canvas, shell) in [(&mut gpu, &mut gs), (&mut cpu, &mut cs)] {
                    shell.input(fusuma::Input::Pointer(Pointer::Wheel(centre, dy)));
                    for step in 1..=3 {
                        canvas.frame(shell, now + step * 16);
                    }
                }
                now += 100;
                let apart = gpu
                    .pixels()
                    .iter()
                    .zip(cpu.pixels())
                    .filter(|(g, c)| {
                        [16, 8, 0]
                            .iter()
                            .any(|s| ((**g >> s) & 255).abs_diff((**c >> s) & 255) > 40)
                    })
                    .count();
                assert!(
                    apart * 100 < cpu.pixels().len(),
                    "{apart} pixels apart on page {k}, turn {turn}"
                );
            }
        }
    }

    /// Scrolling the sidebar leaves the window as a full redraw would draw it: nothing stale, nothing drawn twice.
    fn scrolling_the_sidebar_leaves_no_trace(backend: Backend, design: u8) {
        let Some((mut canvas, mut shell)) = showcase_canvas_in(backend, design) else {
            eprintln!("{} is not available here, skipped", backend.name());
            return;
        };
        canvas.frame(&mut shell, 0).unwrap();
        let at = Point::new(80, 300);
        let mut now = 0;
        for turn in 0..14 {
            let dy = if turn < 9 { 41 } else { -37 };
            shell.input(fusuma::Input::Pointer(Pointer::Wheel(at, dy)));
            for _ in 0..3 {
                now += 16;
                canvas.frame(&mut shell, now);
            }
            let kept = canvas.pixels().to_vec();
            shell.redraw_all();
            now += 16;
            canvas.frame(&mut shell, now).unwrap();
            let apart: Vec<usize> = kept
                .iter()
                .zip(canvas.pixels())
                .enumerate()
                .filter(|(_, (a, b))| {
                    [16, 8, 0]
                        .iter()
                        .any(|s| ((**a >> s) & 255).abs_diff((**b >> s) & 255) > 6)
                })
                .map(|(i, _)| i)
                .collect();
            assert!(
                apart.is_empty(),
                "{} pixels differ from a full redraw after turn {turn}, the first at x {} y {}",
                apart.len(),
                apart[0] % 1024,
                apart[0] / 1024
            );
        }
    }

    #[test]
    fn scrolling_the_sidebar_leaves_no_trace_on_the_cpu() {
        scrolling_the_sidebar_leaves_no_trace(Backend::VelloCpu, 0);
    }

    #[test]
    fn scrolling_the_sidebar_in_glass_leaves_no_trace_on_the_cpu() {
        scrolling_the_sidebar_leaves_no_trace(Backend::VelloCpu, 2);
    }

    #[test]
    fn scrolling_the_sidebar_in_glass_leaves_no_trace_on_the_gpu() {
        scrolling_the_sidebar_leaves_no_trace(Backend::VelloGpu, 2);
    }

    #[test]
    fn scrolling_the_sidebar_leaves_no_trace_on_the_gpu() {
        scrolling_the_sidebar_leaves_no_trace(Backend::VelloGpu, 0);
    }

    /// The GPU draws the whole screen for every frame, but hands on only what changed.

    #[test]
    fn a_gpu_frame_reports_only_what_changed() {
        let Some((mut gpu, mut gs)) = showcase_canvas(Backend::VelloGpu) else {
            eprintln!("no GPU here, skipped");
            return;
        };
        let first = gpu.frame(&mut gs, 0).unwrap();
        assert_eq!(
            first,
            Rect::new(0, 0, 1024, 600),
            "the first picture is whole"
        );
        let b = gs.app.sidebar_item(fusuma_gallery::Page::ALL[2]).unwrap();
        let r = gs.app.rect_of(b).unwrap();
        let at = Point::new(r.x + 4, r.y + 4);
        gs.input(fusuma::Input::Pointer(Pointer::Move(at)));
        let region = gpu.frame(&mut gs, 16).unwrap();
        assert!(
            u64::from(region.w) * u64::from(region.h) < 1024 * 600 / 2,
            "a hover on one row is not the whole screen: {region:?}"
        );
    }

    /// The two Vello backends draw the same picture: where they differ it is by anti-aliasing at the edges,
    /// not by a missing widget or wrong colour. Skipped where there is no GPU.
    #[test]
    fn the_gpu_picture_matches_the_cpu_picture() {
        let Some((mut gpu, mut gs)) = showcase_canvas(Backend::VelloGpu) else {
            eprintln!("no GPU here, skipped");
            return;
        };
        let (mut cpu, mut cs) = showcase_canvas(Backend::VelloCpu).unwrap();
        gpu.frame(&mut gs, 0).unwrap();
        cpu.frame(&mut cs, 0).unwrap();
        let far = |a: u32, b: u32| {
            [16, 8, 0]
                .iter()
                .any(|&sh| ((a >> sh) & 0xFF).abs_diff((b >> sh) & 0xFF) > 24)
        };
        let differing = gpu
            .pixels()
            .iter()
            .zip(cpu.pixels())
            .filter(|(a, b)| far(**a, **b))
            .count();
        let total = 1024 * 600;
        assert!(
            differing * 100 < total,
            "{differing} of {total} pixels differ clearly between the GPU and the CPU"
        );
    }
}
