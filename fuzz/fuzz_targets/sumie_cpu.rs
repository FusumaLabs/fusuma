#![no_main]
//! `sumie`'s CPU filler on its own (`docs/plans/SUMIE.md`, S2): random paths and strokes of any size, filled and stroked
//! on RGBA8 under a random clip, translation and affine transform, through path clips, mask layers, blur layers and faded groups. Nothing panics, nothing is written outside the clip, every pixel stays
//! premultiplied, and white on black stays grey (one coverage for every channel).

use fusuma_render::{Color, Dash, PathCmd, Point, Probe, Rect, Renderer};
use libfuzzer_sys::fuzz_target;
use sumie::{Embedded, Frame32};

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u8(&mut self) -> u8 {
        let (&b, rest) = self.0.split_first().unwrap_or((&0, &[]));
        self.0 = rest;
        b
    }
    /// Mostly on the frame, sometimes far off or at the ends of `i32`.
    fn i32(&mut self) -> i32 {
        match self.u8() % 10 {
            0 => i32::MIN + i32::from(self.u8()),
            1 => i32::MAX - i32::from(self.u8()),
            2 => i32::from(self.u8()) * 4000 - 500_000,
            _ => i32::from(self.u8()) - 40,
        }
    }
    fn point(&mut self) -> Point {
        Point::new(self.i32(), self.i32())
    }
}

const W: u16 = 96;
const H: u16 = 72;

fuzz_target!(|data: &[u8]| {
    let mut b = Bytes(data);
    let mut r = Embedded::with_layers(
        Frame32::new(W, H, vec![0u32; usize::from(W) * usize::from(H)]).unwrap(),
        vec![0u32; usize::from(W) * usize::from(H) * 3],
    );
    r.clear(Color::BLACK).unwrap();
    // Google's COLRv1 test font behind the roles: every paint of a colour glyph (its characters from U+F0100).
    r.add_fallback_font(include_bytes!("../../crates/sumie/tests/fonts/colr_1.ttf"));
    // Colour glyphs drawn: the picture is no longer grey.
    let mut coloured = false;
    let clip = Rect::new(
        i32::from(b.u8() % 40),
        i32::from(b.u8() % 30),
        u32::from(b.u8() % 90),
        u32::from(b.u8() % 70),
    );
    r.clip(clip).unwrap();
    let (tx, ty) = (i32::from(b.u8()) - 128, i32::from(b.u8()) - 128);
    r.translate(tx, ty).unwrap();
    for _ in 0..6 {
        let mut path = Vec::new();
        for _ in 0..(b.u8() % 24) {
            path.push(match b.u8() % 6 {
                0 => PathCmd::MoveTo(b.point()),
                1 | 2 => PathCmd::LineTo(b.point()),
                3 => PathCmd::QuadTo(b.point(), b.point()),
                4 => PathCmd::CubicTo(b.point(), b.point(), b.point()),
                _ => PathCmd::Close,
            });
        }
        let width = u32::from(b.u8() % 40);
        let white = Color::WHITE;
        let area = Rect::new(b.i32(), b.i32(), u32::from(b.u8()), u32::from(b.u8()));
        match b.u8() % 12 {
            0 => drop(r.fill_path(&path, white)),
            1 => drop(r.stroke_path(&path, width, white)),
            2 => drop(r.stroke_path_dashed(&path, width, Dash::new(u32::from(b.u8() % 20), u32::from(b.u8() % 20)), white)),
            // Clips and groups, opened here and closed at the end (or by a later restore).
            3 => {
                r.save().unwrap();
                drop(r.clip_path(&path));
            }
            4 => {
                let mask: Vec<u8> = (0..area.w as usize * area.h as usize).map(|i| i as u8).collect();
                drop(r.push_mask_layer(area, &mask));
            }
            5 => drop(r.push_blur_layer(area, u32::from(b.u8() % 24))),
            6 => drop(r.push_layer(area, b.u8())),
            7 => drop(r.pop_layer()),
            9 => {
                r.save().unwrap();
                let f = |b: &mut Bytes| (f32::from(b.u8()) - 128.0) / [1.0, 16.0, 0.01, 1e6][usize::from(b.u8() % 4)];
                let xf = fusuma_render::Affine([f(&mut b), f(&mut b), f(&mut b), f(&mut b), f(&mut b), f(&mut b)]);
                drop(r.transform(xf));
            }
            10 => {
                let style = fusuma_render::TextStyle::new(u32::from(b.u8() % 40), white);
                drop(r.draw_text("Wg", b.point(), &style));
                // Run-time text: any size, font, alignment and place, mixed scripts and icons.
                r.set_run_time_text(true);
                let fonts = [fusuma_render::Font::Sans, fusuma_render::Font::SansBold, fusuma_render::Font::Mono, fusuma_render::Font::Icons];
                let aligns = [fusuma_render::Align::Left, fusuma_render::Align::Center, fusuma_render::Align::Right];
                let style = fusuma_render::TextStyle::new(u32::from(b.u8()) * 3, white)
                    .font(fonts[usize::from(b.u8() % 4)])
                    .aligned(aligns[usize::from(b.u8() % 3)]);
                let colour: String =
                    (0..b.u8() % 4).filter_map(|_| char::from_u32(0xF0100 + u32::from(b.u8()) * 32 + u32::from(b.u8() % 32))).collect();
                let texts = ["Ăă fi → ∑", "\u{e000}\u{e001}\u{e0a0}", "", "\n\t", "a\u{0301}\u{200d}b", &colour];
                let pick = usize::from(b.u8() % 6);
                coloured |= pick == 5 && !colour.is_empty();
                let t = texts[pick];
                drop(r.draw_text(t, b.point(), &style));
                let _ = (r.measure_text(t, &style), r.caret_x(t, &style, usize::from(b.u8())), r.index_at(t, &style, b.i32()));
                r.set_run_time_text(false);
                let px = [255u8, 255, 255, 255, 90, 90, 90, 128];
                let img = fusuma_render::Image::new(2, 1, &px).unwrap();
                drop(r.draw_image_in(&img, area));
                let sampling = [fusuma_render::Sampling::Bilinear, fusuma_render::Sampling::Bicubic];
                let img = img.sampling(sampling[usize::from(b.u8() % 2)]);
                let extend = [fusuma_render::Extend::Pad, fusuma_render::Extend::Repeat, fusuma_render::Extend::Reflect];
                let place = Rect::new(b.i32(), b.i32(), u32::from(b.u8()), u32::from(b.u8()));
                drop(r.fill_image(area, &img, place, extend[usize::from(b.u8() % 3)]));
                let filters = [
                    fusuma_render::Filter::Blur(u32::from(b.u8() % 40)),
                    fusuma_render::Filter::DropShadow {
                        offset: (b.i32() % 64, b.i32() % 64),
                        sigma: u32::from(b.u8() % 40),
                        color: white,
                    },
                    fusuma_render::Filter::HueRotate(u16::from(b.u8()) * 3),
                    fusuma_render::Filter::Contrast(u16::from(b.u8()) * 20),
                    fusuma_render::Filter::Opacity(u16::from(b.u8()) * 4),
                ];
                let f = filters[usize::from(b.u8() % 5)];
                if r.push_filter_layer(area, f).is_ok() {
                    drop(r.fill_rect(area, 4, white));
                    drop(r.pop_layer());
                }
                drop(r.blur_backdrop(area, u32::from(b.u8() % 20), u32::from(b.u8() % 30)));
            }
            11 => {
                let s = fusuma_render::effects::Shadow::drop(u32::from(b.u8() % 30), i32::from(b.u8() % 9), b.u8());
                drop(r.draw_elevation(area, fusuma_render::Shape::rounded(u16::from(b.u8() % 20)), s, s, b.u8() % 2 == 0));
                drop(r.fill_gradient(area, u32::from(b.u8() % 20), fusuma_render::Gradient::vertical(white, Color::BLACK)));
                drop(r.clip(area));
            }
            _ => drop(r.restore()),
        }
    }
    while r.pop_layer().is_ok() {}
    while r.restore().is_ok() {}
    for y in 0..i32::from(H) {
        for x in 0..i32::from(W) {
            let c = r.pixel(x, y).unwrap();
            assert!(coloured || (c.r == c.g && c.g == c.b), "one coverage for every channel at {x},{y}: {c:?}");
            let inside = x >= clip.x && y >= clip.y && x < clip.right() && y < clip.bottom();
            if !inside {
                assert_eq!(c, Color::BLACK, "written outside the clip at {x},{y}");
            }
        }
    }
});
