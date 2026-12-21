//! ENG-04: independent scalar formulae against row shaders and radial threshold pixels.
#![allow(clippy::unwrap_used)]

use fusuma_render::effects::Gradient;
use fusuma_render::{Color, Probe, Rect, Renderer, Shader, ShaderCx, TextShader, Uniforms};
use sumie::{Embedded, Frame, Frame32};

const W: usize = 260;
const H: usize = 19;
const BG: Color = Color::rgb(20, 40, 60);
const EXPR: &str = "(x*3+y*5+t/8)%256, (x+p0*y)%256, x/(y-y), clamp(x+y,0,255)";

// Hand-evaluated expression, deliberately independent of the TextShader interpreter.
fn scalar(x: u32, y: u32, cx: &ShaderCx) -> Color {
    Color::rgba(
        ((x * 3 + y * 5 + cx.time_ms / 8) % 256) as u8,
        ((x + cx.params[0] as u32 * y) % 256) as u8,
        0, // Division by zero.
        (x + y).min(255) as u8,
    )
}

fn compare_pixels<R: Probe>(a: &R, b: &R, label: &str) {
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            assert_eq!(a.pixel(x, y), b.pixel(x, y), "{label}: ({x},{y})");
        }
    }
}

fn row_pixels<R: Renderer + Probe>(mut row: R, mut reference: R)
where
    R::Error: core::fmt::Debug,
{
    let shader = TextShader::parse(EXPR).unwrap();
    let uniforms = Uniforms::at(40).param(0, 7);
    let cx = ShaderCx::new(267, 13, &uniforms);
    for y in [0, 5, 12] {
        for x in [0, 1, 127, 128, 255] {
            let mut out = [Color::BLACK; 5];
            shader.shade_row(x, y, &cx, &mut out);
            for (i, color) in out.into_iter().enumerate() {
                let x = x + i as u32;
                assert_eq!(color, scalar(x, y, &cx));
                assert_eq!(shader.shade(x, y, &cx), scalar(x, y, &cx));
            }
        }
    }
    let rect = Rect::new(-7, 2, 267, 13);
    for r in [&mut row, &mut reference] {
        r.clear(BG).unwrap();
        r.clip(Rect::new(3, 3, 254, 11)).unwrap();
    }
    row.draw_shader(rect, 0, &shader, uniforms).unwrap();
    reference.draw_shader(rect, 0, &scalar, uniforms).unwrap();
    compare_pixels(&row, &reference, "shader row pixels");
}

fn radial_pixels<R: Renderer + Probe>(mut actual: R, mut reference: R, rect: Rect)
where
    R::Error: core::fmt::Debug,
{
    let gradient = Gradient::radial(Color::rgba(250, 120, 20, 200), Color::rgba(10, 30, 200, 30))
        .stop(470, Color::rgba(30, 220, 100, 120));
    for r in [&mut actual, &mut reference] {
        r.clear(BG).unwrap();
        r.clip(Rect::new(3, 1, 254, 17)).unwrap();
    }
    actual.fill_gradient(rect, 0, gradient).unwrap();
    let (w, h) = (u64::from(rect.w), u64::from(rect.h));
    let scale = ((255u64 * 255) << 32) / (w * w + h * h).max(1);
    let (mx, my) = (
        i64::from(rect.x) * 2 + w as i64,
        i64::from(rect.y) * 2 + h as i64,
    );
    let mut threshold_witnesses = [0usize; 3];
    for y in 0..H as i32 {
        for x in 0..W as i32 {
            if x < rect.x
                || y < rect.y
                || i64::from(x) >= i64::from(rect.x) + w as i64
                || i64::from(y) >= i64::from(rect.y) + h as i64
            {
                continue;
            }
            let dx = (i64::from(x) * 2 + 1 - mx).unsigned_abs();
            let dy = (i64::from(y) * 2 + 1 - my).unsigned_abs();
            let q = (((dx * dx + dy * dy) * scale) >> 32).min(255 * 255);
            // Standard integer square root, independent of both Sumie's threshold
            // carry and its private scalar isqrt9 helper.
            let index = q.isqrt() as u32;
            if (3..257).contains(&x) && (1..18).contains(&y) {
                let square = u64::from(index) * u64::from(index);
                threshold_witnesses[0] += usize::from(q == square);
                threshold_witnesses[1] += usize::from(q == square + 1);
                threshold_witnesses[2] += usize::from(q + 1 == u64::from(index + 1).pow(2));
            }
            reference
                .fill_rect(Rect::new(x, y, 1, 1), 0, gradient.at(index, 256))
                .unwrap();
        }
    }
    if rect.w == 263 {
        assert!(threshold_witnesses.into_iter().all(|count| count > 0));
    }
    compare_pixels(&actual, &reference, "radial pixels");
}

#[test]
fn independent_scalar_row_and_radial_pixels_in_both_formats() {
    let rgb = || Embedded::new(Frame::new(W as u16, H as u16, [0u16; W * H]).unwrap());
    let rgba = || Embedded::new(Frame32::new(W as u16, H as u16, [0u32; W * H]).unwrap());
    row_pixels(rgb(), rgb());
    row_pixels(rgba(), rgba());
    for rect in [
        Rect::new(5, 4, 1, 1),
        Rect::new(-3, 1, 37, 15),
        Rect::new(2, 2, 128, 12),
        Rect::new(-5, 2, 263, 13),
    ] {
        radial_pixels(rgb(), rgb(), rect);
        radial_pixels(rgba(), rgba(), rect);
    }
}
