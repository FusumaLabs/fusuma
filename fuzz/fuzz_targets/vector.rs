#![no_main]
//! Any text given to the SVG reader, the Lottie reader and their small parsers (a colour, a transform, a path) is read or
//! refused without a panic, and whatever was read is drawn without one: at any frame, into any rectangle.

use fusuma_render::{Color, Rect};
use fusuma_render_integer::{Embedded, Frame};
use fusuma_vector::{Lottie, Svg, svg};
use libfuzzer_sys::fuzz_target;

/// A handful of rectangles a picture is asked to fit: small, empty, off the screen, at the ends of what an `i32` holds.
const RECTS: [Rect; 5] = [
    Rect::new(0, 0, 48, 48),
    Rect::new(-20, 7, 90, 13),
    Rect::new(3, 3, 0, 9),
    Rect::new(i32::MAX - 4, i32::MIN, 40, 40),
    Rect::new(0, 0, u32::MAX, u32::MAX),
];

fuzz_target!(|data: &[u8]| {
    let Some((&pick, rest)) = data.split_first() else {
        return;
    };
    let Ok(text) = core::str::from_utf8(rest) else {
        return;
    };
    let mut pixels = [0u16; 48 * 48];
    let Some(frame) = Frame::new(48, 48, &mut pixels[..]) else {
        return;
    };
    let mut r = Embedded::new(frame);
    let rect = RECTS[usize::from(pick) % RECTS.len()];
    let _ = svg::color(text);
    let _ = svg::transform(text);
    let _ = svg::parse_path(text);
    if let Ok(picture) = Svg::parse(text) {
        let _ = picture.draw(&mut r, rect, Color::rgb(200, 30, 30));
    }
    if let Ok(film) = Lottie::parse(text) {
        let _ = film.duration_ms();
        for ms in [0, 1, 500, u32::from(pick) * 997, u32::MAX] {
            for looped in [false, true] {
                let f = film.frame_at(ms, looped);
                let _ = film.draw(&mut r, rect, f);
            }
        }
        for f in [f32::MIN, -1.0, 0.0, 1e9, f32::MAX, f32::NAN, f32::INFINITY] {
            let _ = film.draw(&mut r, rect, f);
        }
    }
});
