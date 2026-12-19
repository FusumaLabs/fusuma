//! How long sumie in RGB565 takes for what a screen is made of, on the host. Run by hand:
//! `cargo test --release -p sumie --test speed -- --ignored --nocapture`. The numbers are for comparing a change
//! with what was before on the same machine (machine noise is large, so run it a few times); a chip is slower by its clock.
#![allow(clippy::unwrap_used)]

use fusuma_render::effects::{Gradient, Shadow};
use fusuma_render::{Color, PathCmd, Point, Rect, Renderer, Uniforms};
use sumie::{Embedded, Frame};

type Screen = Embedded<Frame<Vec<u16>>, Vec<u16>>;

fn time(name: &str, rounds: u32, mut f: impl FnMut(&mut Screen)) {
    let frame = Frame::new(480, 480, vec![0x39e7u16; 480 * 480]).unwrap();
    let mut s: Screen = Embedded::with_layers(frame, vec![0u16; 240 * 120]);
    f(&mut s);
    // The best of five batches: the machine is rarely quiet, and the fastest batch is the one least disturbed.
    let mut us = f64::MAX;
    for _ in 0..5 {
        let start = std::time::Instant::now();
        for _ in 0..rounds {
            f(&mut s);
        }
        us = us.min(start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds));
    }
    // A checksum, so the work cannot be optimised away and a change of picture shows.
    let sum = s
        .target()
        .pixels()
        .iter()
        .fold(0u64, |a, &p| a.wrapping_mul(31).wrapping_add(u64::from(p)));
    println!("{name:<34}{us:>9.1} us   {sum:016x}");
}

#[test]
#[ignore = "a benchmark, run by hand"]
fn speed() {
    let blob = [
        PathCmd::MoveTo(Point::new(240, 40)),
        PathCmd::CubicTo(
            Point::new(420, 40),
            Point::new(440, 220),
            Point::new(400, 400),
        ),
        PathCmd::QuadTo(Point::new(240, 460), Point::new(80, 400)),
        PathCmd::CubicTo(Point::new(40, 220), Point::new(60, 40), Point::new(240, 40)),
        PathCmd::Close,
    ];
    let tick = [
        PathCmd::MoveTo(Point::new(100, 240)),
        PathCmd::LineTo(Point::new(200, 340)),
        PathCmd::LineTo(Point::new(380, 120)),
    ];
    let wash = Color::rgba(20, 120, 220, 96);
    time("translucent rect 400x400", 200, |s| {
        s.fill_rect(Rect::new(40, 40, 400, 400), 0, wash).unwrap();
    });
    time("translucent round rect 400x400", 200, |s| {
        s.fill_rect(Rect::new(40, 40, 400, 400), 48, wash).unwrap();
    });
    time("opaque round rect 400x400", 200, |s| {
        s.fill_rect(Rect::new(40, 40, 400, 400), 48, Color::rgb(200, 60, 40))
            .unwrap();
    });
    time("opaque path, 360 px blob", 100, |s| {
        s.fill_path(&blob, Color::rgb(40, 200, 90)).unwrap();
    });
    time("translucent path, 360 px blob", 100, |s| {
        s.fill_path(&blob, wash).unwrap();
    });
    time("stroke 12 px, a tick", 200, |s| {
        s.stroke_path(&tick, 12, Color::WHITE).unwrap();
    });
    time("dashed stroke 6 px, the blob (12 on, 8 off)", 100, |s| {
        s.stroke_path_dashed(&blob, 6, fusuma_render::Dash::new(12, 8), Color::WHITE)
            .unwrap();
    });
    time(
        "translucent rect 400x400 through a rounded clip",
        200,
        |s| {
            s.save().unwrap();
            s.clip_rounded(Rect::new(40, 40, 400, 400), 48).unwrap();
            s.fill_rect(Rect::new(0, 0, 480, 480), 0, wash).unwrap();
            s.restore().unwrap();
        },
    );
    time("gradient 400x400, round", 100, |s| {
        s.fill_gradient(
            Rect::new(40, 40, 400, 400),
            32,
            Gradient::vertical(Color::rgb(20, 30, 90), Color::rgb(220, 120, 40)),
        )
        .unwrap();
    });
    time("gradient 400x400, across", 100, |s| {
        s.fill_gradient(
            Rect::new(40, 40, 400, 400),
            32,
            Gradient::horizontal(Color::rgb(20, 30, 90), Color::rgb(220, 120, 40)),
        )
        .unwrap();
    });
    time("gradient 400x400, radial, round", 20, |s| {
        s.fill_gradient(
            Rect::new(40, 40, 400, 400),
            32,
            Gradient::radial(Color::rgb(220, 120, 40), Color::rgb(20, 30, 90)),
        )
        .unwrap();
    });
    time("gradient 400x400, across, 3 stops", 100, |s| {
        s.fill_gradient(
            Rect::new(40, 40, 400, 400),
            32,
            Gradient::horizontal(Color::rgb(20, 30, 90), Color::rgb(220, 120, 40))
                .stop(300, Color::rgb(200, 30, 90))
                .stop(600, Color::rgb(30, 200, 90)),
        )
        .unwrap();
    });
    time("gradient 400x400, across, fading", 100, |s| {
        s.fill_gradient(
            Rect::new(40, 40, 400, 400),
            32,
            Gradient::horizontal(Color::rgb(20, 30, 90), Color::rgba(220, 120, 40, 0)),
        )
        .unwrap();
    });
    time("shadow 300x200, blur 24", 100, |s| {
        s.draw_shadow(Rect::new(90, 140, 300, 200), 16, Shadow::drop(24, 8, 120))
            .unwrap();
    });
    time("backdrop blur 240x120, 8", 100, |s| {
        assert!(
            s.blur_backdrop(Rect::new(120, 180, 240, 120), 0, 8)
                .unwrap()
        );
    });
    time("backdrop blur 240x120, round, 8", 100, |s| {
        assert!(
            s.blur_backdrop(Rect::new(120, 180, 240, 120), 16, 8)
                .unwrap()
        );
    });
    time("shader 240x120, plasma-ish integer maths", 100, |s| {
        let shade = |x: u32, y: u32, f: &fusuma_render::ShaderCx| {
            let v = (x * 3 + y * 5 + f.time_ms / 8) as u8;
            Color::rgb(v, v ^ 0x55, 255 - v)
        };
        s.draw_shader(Rect::new(120, 180, 240, 120), 0, &shade, Uniforms::at(40))
            .unwrap();
    });
    time("shader 240x120, round, with alpha", 100, |s| {
        let shade = |x: u32, y: u32, _: &fusuma_render::ShaderCx| {
            Color::rgba(x as u8, y as u8, 200, 128 + (x & 63) as u8)
        };
        s.draw_shader(Rect::new(120, 180, 240, 120), 16, &shade, Uniforms::at(0))
            .unwrap();
    });
    time("a faded group, 240x120", 200, |s| {
        s.push_layer(Rect::new(120, 180, 240, 120), 128).unwrap();
        s.fill_rect(Rect::new(120, 180, 240, 120), 12, Color::rgb(30, 30, 40))
            .unwrap();
        s.fill_rect(Rect::new(140, 200, 80, 80), 8, Color::rgb(220, 60, 60))
            .unwrap();
        s.pop_layer().unwrap();
    });
    time("a multiplied group, 240x120", 200, |s| {
        s.push_layer_blend(
            Rect::new(120, 180, 240, 120),
            200,
            fusuma_render::BlendMode::Multiply,
        )
        .unwrap();
        s.fill_rect(Rect::new(140, 200, 80, 80), 8, Color::rgb(220, 60, 60))
            .unwrap();
        s.pop_layer().unwrap();
    });
    let text =
        fusuma_render::TextShader::parse("x*255/w, y*255/h, 128 + sin(x*2 + t/8) / 2").unwrap();
    time("a reused text shader 240x120", 100, |s| {
        s.draw_shader(Rect::new(120, 180, 240, 120), 0, &text, Uniforms::at(40))
            .unwrap();
    });
    let photo: Vec<u8> = (0..32 * 20 * 4).map(|i| (i * 7 % 251) as u8).collect();
    for (name, smooth) in [
        ("a picture stretched 240x120", false),
        ("a picture smoothed 240x120", true),
    ] {
        time(name, 100, |s| {
            let img = fusuma_render::Image::new(32, 20, &photo)
                .unwrap()
                .smooth(smooth);
            s.draw_image_in(&img, Rect::new(120, 180, 240, 120))
                .unwrap();
        });
    }
}

#[test]
#[ignore = "a benchmark, run by hand"]
fn reused_text_shader_distribution() {
    let frame = Frame::new(480, 480, vec![0x39e7u16; 480 * 480]).unwrap();
    let mut s: Screen = Embedded::with_layers(frame, vec![0u16; 240 * 120]);
    let shader =
        fusuma_render::TextShader::parse("x*255/w, y*255/h, 128 + sin(x*2 + t/8) / 2").unwrap();
    let mut samples = Vec::new();
    for i in 0..110 {
        let start = std::time::Instant::now();
        s.draw_shader(Rect::new(120, 180, 240, 120), 0, &shader, Uniforms::at(40))
            .unwrap();
        let elapsed = start.elapsed().as_secs_f64() * 1e6;
        if i >= 10 {
            samples.push(elapsed);
        }
    }
    samples.sort_by(f64::total_cmp);
    let sum = s
        .target()
        .pixels()
        .iter()
        .fold(0u64, |a, &p| a.wrapping_mul(31).wrapping_add(u64::from(p)));
    println!(
        "reused text shader 240x120 median {:.1} us p95 {:.1} us checksum {sum:016x}",
        samples[50], samples[94]
    );
}

#[test]
#[ignore = "a benchmark, run by hand"]
fn radial_gradient_distribution() {
    let frame = Frame::new(480, 480, vec![0x39e7u16; 480 * 480]).unwrap();
    let mut s: Screen = Embedded::with_layers(frame, vec![0u16; 240 * 120]);
    let mut samples = Vec::new();
    for i in 0..110 {
        let start = std::time::Instant::now();
        s.fill_gradient(
            Rect::new(40, 40, 400, 400),
            32,
            Gradient::radial(Color::rgb(220, 120, 40), Color::rgb(20, 30, 90)),
        )
        .unwrap();
        let elapsed = start.elapsed().as_secs_f64() * 1e6;
        if i >= 10 {
            samples.push(elapsed);
        }
    }
    samples.sort_by(f64::total_cmp);
    let sum = s
        .target()
        .pixels()
        .iter()
        .fold(0u64, |a, &p| a.wrapping_mul(31).wrapping_add(u64::from(p)));
    println!(
        "radial gradient 400x400 median {:.1} us p95 {:.1} us checksum {sum:016x}",
        samples[50], samples[94]
    );
}
