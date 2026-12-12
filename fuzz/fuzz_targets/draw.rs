#![no_main]
//! Random drawing calls never panic on either backend, whatever the coordinates, and the save
//! stack, clip and translation stay consistent.

use fusuma_render::effects::{Gradient, Shadow};
use fusuma_render::{
    Align, Color, CornerKind, CornerSet, CornerStyle, Dash, Extend, Image, PathCmd, Point, Probe,
    Rect, Renderer, Sampling, TextStyle,
};
use fusuma_render_integer::{Dither, Embedded, Frame, Frame32, MonoFrame};
use libfuzzer_sys::fuzz_target;

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u8(&mut self) -> u8 {
        let (&b, rest) = self.0.split_first().unwrap_or((&0, &[]));
        self.0 = rest;
        b
    }
    /// Mostly small values, sometimes huge ones.
    fn i32(&mut self) -> i32 {
        let b = self.u8();
        match b % 8 {
            0 => i32::MIN + i32::from(self.u8()),
            1 => i32::MAX - i32::from(self.u8()),
            _ => i32::from(self.u8()) - 64 + (i32::from(self.u8() % 4) << 6),
        }
    }
    fn u32(&mut self) -> u32 {
        match self.u8() % 8 {
            0 => u32::MAX - u32::from(self.u8()),
            _ => u32::from(self.u8()) % 90,
        }
    }
    fn point(&mut self) -> Point {
        Point::new(self.i32(), self.i32())
    }
    fn rect(&mut self) -> Rect {
        Rect::new(self.i32(), self.i32(), self.u32(), self.u32())
    }
    fn color(&mut self) -> Color {
        Color::rgba(self.u8(), self.u8(), self.u8(), self.u8())
    }
}

fn run<R: Renderer + Probe>(r: &mut R, data: &[u8]) {
    let mut b = Bytes(data);
    let mut depth = 0usize;
    let mut layers = 0usize;
    for _ in 0..64 {
        match b.u8() % 21 {
            0 => {
                if r.save().is_ok() {
                    depth += 1;
                }
            }
            1 => {
                if r.restore().is_ok() {
                    depth -= 1;
                }
            }
            2 => {
                let rect = b.rect();
                if b.u8() % 2 == 0 {
                    drop(r.clip(rect));
                } else {
                    drop(r.clip_rounded(rect, b.u32()));
                }
            }
            3 => drop(r.translate(b.i32(), b.i32())),
            4 => drop(r.clear(b.color())),
            5 => drop(r.fill_rect(b.rect(), b.u32(), b.color())),
            6 => drop(r.stroke_rect(b.rect(), b.u32(), b.u32(), b.color())),
            7 => drop(r.fill_circle(b.point(), b.u32(), b.color())),
            8 | 9 => {
                let mut path = Vec::new();
                for _ in 0..(b.u8() % 12) {
                    path.push(match b.u8() % 5 {
                        0 => PathCmd::MoveTo(b.point()),
                        1 => PathCmd::LineTo(b.point()),
                        2 => PathCmd::QuadTo(b.point(), b.point()),
                        3 => PathCmd::CubicTo(b.point(), b.point(), b.point()),
                        _ => PathCmd::Close,
                    });
                }
                let (w, c) = (b.u32(), b.color());
                match b.u8() % 3 {
                    0 => drop(r.fill_path(&path, c)),
                    1 => drop(r.stroke_path(&path, w, c)),
                    _ => {
                        let dash = Dash {
                            on: b.u32(),
                            off: b.u32(),
                            phase: b.u32(),
                        };
                        drop(r.stroke_path_dashed(&path, w, dash, c));
                    }
                }
            }
            10 | 11 => {
                let text = ["", "Hi", "Hibari OS", "é€"][usize::from(b.u8() % 4)];
                let align = [Align::Left, Align::Center, Align::Right][usize::from(b.u8() % 3)];
                let style = TextStyle::new(b.u32(), b.color()).aligned(align);
                let at = b.point();
                let _ = r.measure_text(text, &style);
                drop(r.draw_text(text, at, &style));
            }
            12 => {
                let (w, h) = (u32::from(b.u8() % 5), u32::from(b.u8() % 5));
                let px: Vec<u8> = (0..w * h * 4).map(|_| b.u8()).collect();
                if let Some(img) = Image::new(w, h, &px) {
                    let sampling = [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic];
                    let img = img.sampling(sampling[usize::from(b.u8() % 3)]);
                    drop(r.draw_image(&img, b.point()));
                    // And made bigger or smaller, to any rectangle.
                    drop(r.draw_image_in(&img, b.rect()));
                    // And filling a box past where it is placed.
                    let extend = [Extend::Pad, Extend::Repeat, Extend::Reflect][usize::from(b.u8() % 3)];
                    drop(r.fill_image(b.rect(), &img, b.rect(), extend));
                }
            }
            13 => {
                let g = match b.u8() % 5 {
                    0 => Gradient::vertical(b.color(), b.color()),
                    1 => Gradient::horizontal(b.color(), b.color()),
                    2 => Gradient::angle(b.color(), b.color(), u16::from(b.u8()) * 3),
                    3 => Gradient::sweep(b.color(), b.color(), u16::from(b.u8()) * 3),
                    _ => Gradient::radial(b.color(), b.color()),
                };
                // With up to three stops between the ends, at any place (even out of order or past the end).
                let mut g = g;
                for _ in 0..b.u8() % 5 {
                    g = g.stop(u16::from(b.u8()) * 5, b.color());
                }
                drop(r.fill_gradient(b.rect(), b.u32(), g));
            }
            14 => {
                let shadow = Shadow {
                    offset: (b.i32(), b.i32()),
                    blur: b.u32(),
                    spread: b.i32(),
                    color: b.color(),
                };
                drop(r.draw_shadow(b.rect(), b.u32(), shadow));
            }
            15 => {
                use fusuma_render::BlendMode::{
                    Darken, Lighten, Multiply, Normal, Overlay, Screen,
                };
                let mode =
                    [Normal, Multiply, Screen, Overlay, Darken, Lighten][usize::from(b.u8() % 6)];
                let pushed = if b.u8() % 2 == 0 {
                    r.push_layer_blend(b.rect(), b.u8(), mode)
                } else {
                    use fusuma_render::Filter;
                    let f = match b.u8() % 5 {
                        0 => Filter::Blur(u32::from(b.u8())),
                        1 => Filter::DropShadow {
                            offset: (b.i32(), b.i32()),
                            sigma: b.u32(),
                            color: b.color(),
                        },
                        2 => Filter::HueRotate(b.u8().into()),
                        3 => Filter::Saturate(u16::from(b.u8()) * 40),
                        4 => Filter::Opacity(u16::from(b.u8()) * 5),
                        _ => unreachable!(),
                    };
                    if b.u8() % 2 == 0 {
                        use fusuma_render::Compose::*;
                        let ops = [Clear, Copy, Dest, SrcOver, DestOver, SrcIn, DestIn, SrcOut, DestOut, SrcAtop, DestAtop, Xor, Plus];
                        r.push_compose_layer(b.rect(), ops[usize::from(b.u8() % 13)])
                    } else {
                        r.push_filter_layer(b.rect(), f)
                    }
                };
                if pushed.is_ok() {
                    layers += 1;
                }
            }
            16 if b.u8() % 4 == 0 => {
                let (seed, time) = (b.u32(), b.u32());
                let shader = move |x: u32, y: u32, f: &fusuma_render::ShaderCx| {
                    let h = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503) ^ seed ^ f.w;
                    Color::rgba(h as u8, (h >> 8) as u8, (h >> 16) as u8, (h >> 24) as u8)
                };
                let u = fusuma_render::Uniforms::at(time).param(b.u8() as usize, b.i32());
                drop(r.draw_shader(b.rect(), b.u32(), &shader, u));
            }
            16 if b.u8() % 2 == 0 => {
                drop(r.blur_backdrop(b.rect(), b.u32(), u32::from(b.u8())));
            }
            16 => {
                if layers > 0 {
                    assert!(r.pop_layer().is_ok());
                    layers -= 1;
                }
            }
            17 if b.u8() % 2 == 0 => {
                // A text made of the pieces of the language, so many of them parse.
                const PIECES: [&str; 24] = [
                    "x",
                    "y",
                    "w",
                    "h",
                    "t",
                    "p1",
                    "0",
                    "7",
                    "255",
                    "99999999999",
                    "+",
                    "-",
                    "*",
                    "/",
                    "%",
                    "(",
                    ")",
                    ",",
                    ",",
                    " ",
                    "abs",
                    "min",
                    "sin",
                    "clamp",
                ];
                let mut text = String::new();
                for _ in 0..(b.u8() % 40) {
                    text.push_str(PIECES[usize::from(b.u8()) % PIECES.len()]);
                }
                if let Ok(shader) = fusuma_render::TextShader::parse(&text) {
                    let u = fusuma_render::Uniforms::at(b.u32()).param(1, b.i32());
                    drop(r.draw_shader(b.rect(), b.u32(), &shader, u));
                }
            }
            18 => {
                // A box with its corners cut, scooped or rounded, filled, bordered or clipped to.
                let style = CornerStyle {
                    kind: match b.u8() % 3 {
                        0 => CornerKind::Round,
                        1 => CornerKind::Chamfer,
                        _ => CornerKind::Scoop,
                    },
                    set: CornerSet::from_bits(b.u8()),
                };
                let corners = style.of(b.u32());
                let rect = b.rect();
                match b.u8() % 3 {
                    0 => drop(corners.fill(r, rect, b.color())),
                    1 => drop(corners.stroke(r, rect, b.u32(), b.color())),
                    _ => drop(
                        corners
                            .within(r, rect, |r, radius| r.fill_rect(rect, radius, Color::WHITE)),
                    ),
                }
            }
            19 => {
                // A shape filled, bordered or cast as a level of elevation.
                use fusuma_render::{Border, Paint, Shape};
                let shape = match b.u8() % 5 {
                    0 => Shape::Rect,
                    1 => Shape::Rounded([0; 4].map(|_: u8| u16::from(b.u8()))),
                    2 => Shape::Squircle {
                        radius: u16::from(b.u8()),
                        power: b.u8(),
                    },
                    3 => Shape::Circle,
                    _ => Shape::Pill,
                };
                let rect = b.rect();
                match b.u8() % 5 {
                    4 => {
                        let s = Shadow {
                            offset: (b.i32(), b.i32()),
                            blur: b.u32(),
                            spread: b.i32(),
                            color: b.color(),
                        };
                        drop(r.draw_inner_shadow(rect, shape, s));
                    }
                    0 => drop(r.fill_shape(rect, shape, Paint::Solid(b.color()))),
                    1 => {
                        let g = Gradient::vertical(b.color(), b.color());
                        drop(r.fill_shape(rect, shape, Paint::Gradient(g)));
                    }
                    2 if b.u8() % 2 == 0 => {
                        let g = match b.u8() % 3 {
                            0 => Gradient::radial(b.color(), b.color()),
                            1 => Gradient::angle(b.color(), b.color(), u16::from(b.u8()) * 3),
                            _ => Gradient::sweep(b.color(), b.color(), u16::from(b.u8()) * 3),
                        };
                        drop(r.stroke_shape(rect, shape, Border::painted(b.u32(), Paint::Gradient(g))));
                    }
                    2 => drop(r.stroke_shape(rect, shape, Border::new(b.u32(), b.color()))),
                    _ => {
                        let mut shadow = || Shadow {
                            offset: (b.i32(), b.i32()),
                            blur: b.u32(),
                            spread: b.i32(),
                            color: b.color(),
                        };
                        let (key, ambient) = (shadow(), shadow());
                        drop(r.draw_elevation(rect, shape, key, ambient, b.u8() % 2 == 0));
                    }
                }
            }
            20 => {
                // A transform, in a state of its own.
                if r.save().is_ok() {
                    depth += 1;
                    let t = [0.0; 6].map(|_: f32| f32::from(b.u8() as i8) / 8.0);
                    let _ = r.transform(fusuma_render::Affine(t));
                }
            }
            _ => {
                let _ = r.pixel(b.i32(), b.i32());
            }
        }
    }
    // Every layer that was begun ends.
    for _ in 0..layers {
        assert!(r.pop_layer().is_ok());
    }
    // Every save can be undone, and nothing remains.
    for _ in 0..depth {
        assert!(r.restore().is_ok());
    }
    assert!(r.restore().is_err());
}

fuzz_target!(|data: &[u8]| {
    let mut e = Embedded::new(Frame::new(48, 40, vec![0u16; 48 * 40]).unwrap());
    run(&mut e, data);
    // With room for layers (not for the whole screen, so some fit and some do not): what a faded group leaves outside its
    // area is what the same calls leave without it.
    let mut l = Embedded::with_layers(
        Frame::new(48, 40, vec![0u16; 48 * 40]).unwrap(),
        vec![0u16; 600],
    );
    run(&mut l, data);
    // The window's format (premultiplied RGBA8), with room for layers: every pixel stays premultiplied (no channel above
    // its alpha).
    let mut w = Embedded::with_layers(
        Frame32::new(48, 40, vec![0u32; 48 * 40]).unwrap(),
        vec![0u32; 600],
    );
    run(&mut w, data);
    for &p in w.target().pixels() {
        let a = p >> 24;
        assert!(
            (p >> 16) & 0xff <= a && (p >> 8) & 0xff <= a && p & 0xff <= a,
            "not premultiplied: {p:08x}"
        );
    }
    let mut s = fusuma_render_vello_cpu::new(48, 40).unwrap();
    run(&mut s, data);
    // The one-bit frame (e-paper), both ways of turning colours to black and white; 45 wide so the last byte of a row is partly
    // padding, which must stay white.
    for dither in [Dither::Threshold(170), Dither::Ordered] {
        let mut m = Embedded::new(MonoFrame::new(45, 40, vec![0xFFu8; 6 * 40], dither).unwrap());
        run(&mut m, data);
        for y in 0..40 {
            assert_eq!(
                m.target().bytes()[y * 6 + 5] & 0b0000_0111,
                0b0000_0111,
                "padding row {y}"
            );
        }
    }
});
