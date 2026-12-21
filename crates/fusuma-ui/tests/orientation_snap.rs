//! Orientation-only device stroke dispatch and damage regressions.
#![allow(clippy::unwrap_used)]
#![cfg(feature = "box-model")]
use fusuma_render::{
    Capabilities, Color, Image, PathCmd, Point, Probe, Rect, Renderer, Size, TextStyle,
};
use fusuma_ui::orientation::{Action, Axis, Basis, PixelGeometry};
use fusuma_ui::orientation_paint::{self, PaintState};
use fusuma_ui::orientation_widget::{OrientationBox, Parts, Snapshot, Source};
use fusuma_ui::{Canvas, Length, MeasureCx, PaintCx, Style, Theme, Tree, Widget};

const BASIS: Basis = Basis {
    right: [0.0, 1.0, 0.0],
    up: [0.0, 0.0, 1.0],
    back: [1.0, 0.0, 0.0],
};
const SNAPSHOT: Snapshot = Snapshot {
    basis: BASIS,
    axes: 0x3f,
    zoom: true,
};
struct Host;
impl Source for Host {
    fn snapshot(&self, _: u16, _: u16) -> Option<Snapshot> {
        Some(SNAPSHOT)
    }
    fn action(&self, _: u16, _: Action) {}
}
static HOST: Host = Host;
static WIDGET: OrientationBox = OrientationBox::new(&HOST);
struct Direct;
impl Widget for Direct {
    type Props = ();
    type State = ();
    fn measure(&self, _: &MeasureCx<'_>, _: &(), _: &()) -> Size {
        Size::new(130, 130)
    }
    fn paint(&self, cx: &PaintCx<'_, (), ()>, c: &mut dyn Canvas) {
        let g = PixelGeometry::new(130, BASIS, Axis::ALL).unwrap();
        orientation_paint::paint(c, &g, cx.theme, PaintState::default());
    }
}
static DIRECT: Direct = Direct;
#[derive(Clone, Copy)]
enum Mode {
    Delegate,
    Decline,
    Fail,
}
struct Count {
    inner: sumie::Rgba,
    mode: Mode,
    tries: usize,
    legacy: usize,
    restores: usize,
}
impl Count {
    fn new(mode: Mode) -> Self {
        Self {
            inner: sumie::new(130, 130).unwrap(),
            mode,
            tries: 0,
            legacy: 0,
            restores: 0,
        }
    }
}
impl Renderer for Count {
    type Error = &'static str;
    fn size(&self) -> Size {
        self.inner.size()
    }
    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }
    fn save(&mut self) -> Result<(), Self::Error> {
        self.inner.save().map_err(|_| "inner")
    }
    fn restore(&mut self) -> Result<(), Self::Error> {
        self.restores += 1;
        self.inner.restore().map_err(|_| "inner")
    }
    fn clip(&mut self, r: Rect) -> Result<(), Self::Error> {
        self.inner.clip(r).map_err(|_| "inner")
    }
    fn translate(&mut self, x: i32, y: i32) -> Result<(), Self::Error> {
        self.inner.translate(x, y).map_err(|_| "inner")
    }
    fn clear(&mut self, c: Color) -> Result<(), Self::Error> {
        self.inner.clear(c).map_err(|_| "inner")
    }
    fn fill_rect(&mut self, r: Rect, rad: u32, c: Color) -> Result<(), Self::Error> {
        self.inner.fill_rect(r, rad, c).map_err(|_| "inner")
    }
    fn stroke_rect(&mut self, r: Rect, rad: u32, w: u32, c: Color) -> Result<(), Self::Error> {
        self.inner.stroke_rect(r, rad, w, c).map_err(|_| "inner")
    }
    fn fill_circle(&mut self, p: Point, rad: u32, c: Color) -> Result<(), Self::Error> {
        self.inner.fill_circle(p, rad, c).map_err(|_| "inner")
    }
    fn fill_path(&mut self, p: &[PathCmd], c: Color) -> Result<(), Self::Error> {
        self.inner.fill_path(p, c).map_err(|_| "inner")
    }
    fn stroke_path(&mut self, p: &[PathCmd], w: u32, c: Color) -> Result<(), Self::Error> {
        self.legacy += 1;
        self.inner.stroke_path(p, w, c).map_err(|_| "inner")
    }
    fn try_stroke_axis_pixel_aligned(
        &mut self,
        a: Point,
        b: Point,
        w: u32,
        c: Color,
    ) -> Result<bool, Self::Error> {
        self.tries += 1;
        match self.mode {
            Mode::Delegate => self
                .inner
                .try_stroke_axis_pixel_aligned(a, b, w, c)
                .map_err(|_| "inner"),
            Mode::Decline => Ok(false),
            Mode::Fail => Err("stop"),
        }
    }
    fn draw_text(&mut self, s: &str, p: Point, t: &TextStyle) -> Result<(), Self::Error> {
        self.inner.draw_text(s, p, t).map_err(|_| "inner")
    }
    fn measure_text(&self, s: &str, t: &TextStyle) -> Size {
        self.inner.measure_text(s, t)
    }
    fn draw_image(&mut self, i: &Image<'_>, p: Point) -> Result<(), Self::Error> {
        self.inner.draw_image(i, p).map_err(|_| "inner")
    }
}
fn tree(direct: bool) -> Tree<4> {
    let mut t = Tree::<4>::new();
    let root = t.column(None, Style::new()).unwrap();
    let style = Style::new()
        .width(Length::Fixed(130))
        .height(Length::Fixed(130));
    if direct {
        t.custom(Some(root), &DIRECT, (), style).unwrap();
    } else {
        let parts = Parts::new(1, 1, 130, SNAPSHOT).unwrap();
        t.custom(Some(root), &WIDGET, parts.as_slice()[0], style)
            .unwrap();
    }
    t
}
fn paint(direct: bool, mode: Mode) -> (Result<(), &'static str>, Count) {
    let mut t = tree(direct);
    let mut r = Count::new(mode);
    t.update(&r, &Theme::DARK, Rect::new(0, 0, 130, 130));
    let result = t.paint(&mut r, &Theme::DARK);
    (result, r)
}
#[test]
fn private_tree_dispatch_changes_only_opted_in_orientation_stems() {
    let (a, aligned) = paint(false, Mode::Delegate);
    a.unwrap();
    let (b, direct) = paint(true, Mode::Delegate);
    b.unwrap();
    assert!(aligned.tries > 0);
    assert_eq!(
        direct.tries, 0,
        "ordinary public Canvas is never reinterpreted"
    );
    assert_ne!(
        aligned.inner.pixel(45, 63),
        direct.inner.pixel(45, 63),
        "sharp stem is visibly different"
    );
}
#[test]
fn unsupported_renderer_falls_back_to_public_direct_pixels() {
    let (a, decline) = paint(false, Mode::Decline);
    a.unwrap();
    let (b, direct) = paint(true, Mode::Delegate);
    b.unwrap();
    assert!(decline.tries > 0);
    assert_eq!(direct.tries, 0);
    for y in 0..130 {
        for x in 0..130 {
            assert_eq!(
                decline.inner.pixel(x, y),
                direct.inner.pixel(x, y),
                "{x},{y}"
            );
        }
    }
}
#[test]
fn renderer_error_never_draws_a_fallback_stem_and_restores() {
    let (result, r) = paint(false, Mode::Fail);
    assert_eq!(result, Err("stop"));
    assert_eq!(r.tries, 1);
    assert_eq!(r.legacy, 0);
    assert!(r.restores >= 1);
}

#[test]
fn hosted_clipped_hover_and_capture_incremental_match_full_pixels() {
    use fusuma_ui::{Pin, Pointer};
    let bg = Color::rgb(38, 51, 65);
    for size in [130_u32, 260] {
        let geometry = PixelGeometry::new(size, BASIS, Axis::ALL).unwrap();
        let axis = geometry
            .placed()
            .iter()
            .find(|p| p.axis == Axis::PosY)
            .unwrap();
        let clip = (axis.centre[0] + (axis.radius / 2) as i32) as u32;
        let at = Point::new(clip as i32 - 1, axis.centre[1]);
        assert_eq!(
            geometry.hit([at.x, at.y]),
            fusuma_ui::orientation::Hit::Axis(Axis::PosY)
        );
        let bounds = Rect::new(0, 0, size, size);
        let mut t = Tree::<12>::new();
        let root = t.column(None, Style::new()).unwrap();
        let surface = t
            .surface(
                Some(root),
                17,
                Style::new()
                    .width(Length::Fixed(clip))
                    .height(Length::Fixed(size)),
            )
            .unwrap();
        let parent = t
            .column(
                Some(surface),
                Style::new()
                    .width(Length::Fixed(size))
                    .height(Length::Fixed(size)),
            )
            .unwrap();
        for part in Parts::new(1, 1, size as u16, SNAPSHOT).unwrap().as_slice() {
            let r = part.bounds();
            t.custom(
                Some(parent),
                &WIDGET,
                *part,
                Style::new()
                    .width(Length::Fixed(r.w))
                    .height(Length::Fixed(r.h))
                    .pin(Pin::TopLeft, r.x as i16, r.y as i16),
            )
            .unwrap();
        }
        t.set_host_surfaces(true);
        let mut incremental = sumie::new(size, size).unwrap();
        t.update(&incremental, &Theme::DARK, bounds);
        t.paint(&mut incremental, &Theme::DARK).unwrap();
        incremental.clear(bg).unwrap();
        t.paint_over(&mut incremental, &Theme::DARK, 17, bounds)
            .unwrap();
        let _ = t.take_damage();
        for (i, event) in [
            Pointer::Move(at),
            Pointer::Down(at),
            Pointer::Move(Point::new(clip as i32 + 1, at.y)),
            Pointer::Up(Point::new(clip as i32 + 1, at.y)),
        ]
        .into_iter()
        .enumerate()
        {
            t.pointer(event);
            if i == 1 {
                assert!(t.captured().is_some());
            }
            if i == 3 {
                assert!(t.captured().is_none());
            }
            if let Some(damage) = t.take_damage() {
                let damage = damage.intersect(&bounds);
                incremental.fill_rect(damage, 0, bg).unwrap();
                t.paint_over(&mut incremental, &Theme::DARK, 17, damage)
                    .unwrap();
            } else {
                assert_ne!(i, 0, "hover should damage the axis");
            }
            let mut full = sumie::new(size, size).unwrap();
            full.clear(bg).unwrap();
            t.paint_over(&mut full, &Theme::DARK, 17, bounds).unwrap();
            for y in 0..size {
                for x in 0..size {
                    assert_eq!(
                        incremental.pixel(x as i32, y as i32),
                        full.pixel(x as i32, y as i32),
                        "size {size} event {i} pixel {x},{y}"
                    );
                }
            }
        }
    }
}
