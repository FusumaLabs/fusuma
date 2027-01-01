//! Opt-in checked text paint uses ordered GPU quads or the original CPU shader.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use fusuma_render::{
    Affine, Color, PathCmd, Point, Probe, Rect, Renderer, TextShader, Uniforms,
    shader_text::lowering::Domain,
};
use sumie::{
    Embedded, Frame32,
    gpu::{
        Gpu,
        text_shader::{TextShaderPaint, TextShaderRoute},
    },
};

fn gpu() -> Option<Gpu> {
    match Gpu::new(96, 64) {
        Ok(gpu) => Some(gpu),
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{error}"),
        Err(error) => {
            eprintln!("no GPU adapter: {error}");
            None
        }
    }
}

fn domain() -> Domain {
    Domain::new([
        (0, 95),
        (0, 63),
        (1, 96),
        (1, 64),
        (0, 20),
        (0, 10),
        (0, 0),
        (0, 0),
        (0, 0),
    ])
    .unwrap()
}

fn scene<R: Renderer>(r: &mut R, mut paint: impl FnMut(&mut R, Rect, u32, Uniforms, u8))
where
    R::Error: core::fmt::Debug,
{
    r.clear(Color::rgb(20, 35, 60)).unwrap();
    r.fill_rect(Rect::new(1, 1, 85, 52), 3, Color::rgb(40, 100, 140))
        .unwrap();
    r.save().unwrap();
    r.translate(5, 3).unwrap();
    r.clip_rounded(Rect::new(2, 1, 76, 48), 9).unwrap();
    paint(
        r,
        Rect::new(-8, -4, 80, 48),
        12,
        Uniforms::at(5).param(0, 4),
        0,
    );
    r.fill_rect(Rect::new(11, 6, 40, 30), 4, Color::rgba(225, 40, 5, 149))
        .unwrap();
    paint(
        r,
        Rect::new(17, 7, 60, 40),
        6,
        Uniforms::at(7).param(0, 2),
        0,
    );
    r.restore().unwrap();
    r.save().unwrap();
    let path = [
        PathCmd::MoveTo(Point::new(8, 8)),
        PathCmd::LineTo(Point::new(90, 8)),
        PathCmd::LineTo(Point::new(48, 62)),
        PathCmd::Close,
    ];
    assert!(r.clip_path(&path).unwrap());
    paint(r, Rect::new(20, 12, 55, 40), 3, Uniforms::at(9), 0);
    r.restore().unwrap();
    assert!(r.push_layer(Rect::new(4, 3, 70, 50), 143).unwrap());
    paint(r, Rect::new(4, 6, 60, 38), 7, Uniforms::at(11), 0);
    r.fill_rect(Rect::new(40, 12, 20, 25), 3, Color::rgba(100, 4, 200, 190))
        .unwrap();
    r.pop_layer().unwrap();
    // Time outside the domain must fall back, as must an unsupported expression.
    paint(r, Rect::new(8, 30, 30, 20), 5, Uniforms::at(21), 1);
    paint(r, Rect::new(55, 32, 30, 20), 4, Uniforms::at(3), 2);
    r.save().unwrap();
    assert!(r.transform(Affine::rotate(0.2079, 0.9781)).unwrap());
    paint(r, Rect::new(2, 1, 32, 20), 4, Uniforms::at(3), 1);
    r.restore().unwrap();
    r.fill_rect(Rect::new(35, 22, 15, 20), 3, Color::rgba(8, 220, 32, 180))
        .unwrap();
}

#[test]
fn checked_text_shader_paints_ordered_clipped_pixels_and_falls_back() {
    let Some(mut gpu) = gpu() else { return };
    eprintln!("device: {:?}", gpu.device().adapter_info());
    // Exercise the checked division ramp through actual clipped, translated draws.
    let text = TextShader::parse("x*255/w,y*255/h,(x+p0+t)%17,127").unwrap();
    let other = TextShader::parse("sin(x),y+t,70,200").unwrap();
    let compiled = TextShaderPaint::new(&gpu, text, domain());
    let unsupported = TextShaderPaint::new(&gpu, other, domain());
    assert!(compiled.compiled());
    assert!(!unsupported.compiled());
    let overflow = TextShader::parse("x*2147483647,y,0").unwrap();
    assert!(!TextShaderPaint::new(&gpu, overflow, domain()).compiled());
    scene(&mut gpu, |r, rect, radius, uniforms, kind| {
        let actual = r
            .draw_text_shader(
                rect,
                radius,
                if kind == 2 { &unsupported } else { &compiled },
                uniforms,
            )
            .unwrap();
        assert_eq!(
            actual,
            if kind == 0 {
                TextShaderRoute::Gpu
            } else {
                TextShaderRoute::Cpu
            }
        );
    });
    assert_eq!(gpu.read_backs(), 0, "drawing must not read the target");
    // Jobs retain the pipeline even if its owner is dropped before submission.
    drop(compiled);
    drop(unsupported);
    gpu.flush();
    assert_eq!(gpu.read_backs(), 0);
    let mut cpu = Embedded::with_layers(
        Frame32::new(96, 64, vec![0u32; 96 * 64]).unwrap(),
        vec![0u32; 96 * 64],
    );
    scene(&mut cpu, |r, rect, radius, uniforms, kind| {
        r.draw_shader(
            rect,
            radius,
            if kind == 2 { &other } else { &text },
            uniforms,
        )
        .unwrap();
    });
    let mut most = 0u8;
    let mut sum = 0u64;
    for y in 0..64 {
        for x in 0..96 {
            let a = gpu.pixel(x, y).unwrap();
            let b = cpu.pixel(x, y).unwrap();
            for (u, v) in [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)] {
                let d = u.abs_diff(v);
                most = most.max(d);
                sum += u64::from(d);
            }
        }
    }
    if gpu.blends_exactly() == Some(true) {
        assert_eq!(most, 0);
    } else {
        assert!(
            (sum as f64) / (96.0 * 64.0 * 4.0) < 0.5,
            "largest {most}, sum {sum}"
        );
    }
}

#[test]
fn checked_paint_rejects_other_renderer_and_survives_repeated_buffer_flushes() {
    let Some(mut owner) = gpu() else { return };
    let Some(mut other) = gpu() else { return };
    let shader = TextShader::parse("x+t,y+p0,40,255").unwrap();
    let paint = TextShaderPaint::new(&owner, shader, domain());
    assert!(paint.compiled());
    let rect = Rect::new(0, 0, 96, 64);
    assert_eq!(
        other
            .draw_text_shader(rect, 0, &paint, Uniforms::at(1))
            .unwrap(),
        TextShaderRoute::Cpu
    );
    other.flush();
    assert_eq!(other.read_backs(), 0);
    owner.clear(Color::rgb(0, 0, 0)).unwrap();
    for k in 0..12 {
        assert_eq!(
            owner
                .draw_text_shader(rect, 0, &paint, Uniforms::at(k))
                .unwrap(),
            TextShaderRoute::Gpu
        );
    }
    drop(paint);
    owner.flush();
    assert_eq!(owner.read_backs(), 0);
    let mut cpu = Embedded::new(Frame32::new(96, 64, vec![0u32; 96 * 64]).unwrap());
    cpu.clear(Color::rgb(0, 0, 0)).unwrap();
    cpu.draw_shader(rect, 0, &shader, Uniforms::at(11)).unwrap();
    for (x, y) in [(0, 0), (95, 63), (43, 27)] {
        assert_eq!(owner.pixel(x, y), cpu.pixel(x, y));
    }
    let mut reference = Embedded::new(Frame32::new(96, 64, vec![0u32; 96 * 64]).unwrap());
    reference
        .draw_shader(rect, 0, &shader, Uniforms::at(1))
        .unwrap();
    for (x, y) in [(0, 0), (95, 63), (43, 27)] {
        assert_eq!(other.pixel(x, y), reference.pixel(x, y));
    }
}

#[test]
fn multiple_checked_pipelines_are_owned_in_each_queued_draw() {
    let Some(mut gpu) = gpu() else { return };
    let first = TextShader::parse("x+5,y,20,127").unwrap();
    let second = TextShader::parse("y+70,x+t,100,170").unwrap();
    let a = TextShaderPaint::new(&gpu, first, domain());
    let b = TextShaderPaint::new(&gpu, second, domain());
    assert!(a.compiled() && b.compiled());
    let mut cpu = Embedded::new(Frame32::new(96, 64, vec![0u32; 96 * 64]).unwrap());
    gpu.clear(Color::rgb(7, 30, 50)).unwrap();
    cpu.clear(Color::rgb(7, 30, 50)).unwrap();
    for i in 0..8 {
        let rect = Rect::new(i * 5, i * 3, 60, 38);
        let (paint, shader) = if i % 2 == 0 {
            (&a, &first)
        } else {
            (&b, &second)
        };
        let u = Uniforms::at(i as u32);
        assert_eq!(
            gpu.draw_text_shader(rect, 5, paint, u).unwrap(),
            TextShaderRoute::Gpu
        );
        cpu.draw_shader(rect, 5, shader, u).unwrap();
    }
    drop(a);
    drop(b);
    assert_eq!(gpu.read_backs(), 0);
    gpu.flush();
    let mut sum = 0u64;
    let mut most = 0u8;
    for y in 0..64 {
        for x in 0..96 {
            let a = gpu.pixel(x, y).unwrap();
            let b = cpu.pixel(x, y).unwrap();
            for (u, v) in [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)] {
                let d = u.abs_diff(v);
                most = most.max(d);
                sum += u64::from(d);
            }
        }
    }
    if gpu.blends_exactly() == Some(true) {
        assert_eq!(most, 0);
    } else {
        assert!((sum as f64) / (96.0 * 64.0 * 4.0) < 0.5);
    }
}

#[test]
fn checked_paint_survives_resize_and_rechecks_full_frame_bounds() {
    let Some(mut gpu) = gpu() else { return };
    let shader = TextShader::parse("x+5,y+t,120,255").unwrap();
    let paint = TextShaderPaint::new(&gpu, shader, domain());
    assert!(paint.compiled());
    gpu.resize(120, 80).unwrap();
    gpu.clear(Color::rgb(0, 0, 0)).unwrap();
    let valid = Rect::new(1, 1, 96, 64);
    assert_eq!(
        gpu.draw_text_shader(valid, 0, &paint, Uniforms::at(5))
            .unwrap(),
        TextShaderRoute::Gpu
    );
    // Width is outside the proof even if only a subset is visible.
    let invalid = Rect::new(90, 60, 97, 15);
    assert_eq!(
        gpu.draw_text_shader(invalid, 0, &paint, Uniforms::at(5))
            .unwrap(),
        TextShaderRoute::Cpu
    );
    gpu.flush();
    assert_eq!(gpu.read_backs(), 0);
    let mut cpu = Embedded::new(Frame32::new(120, 80, vec![0u32; 120 * 80]).unwrap());
    cpu.clear(Color::rgb(0, 0, 0)).unwrap();
    cpu.draw_shader(valid, 0, &shader, Uniforms::at(5)).unwrap();
    cpu.draw_shader(invalid, 0, &shader, Uniforms::at(5))
        .unwrap();
    for (x, y) in [(0, 0), (1, 1), (96, 63), (100, 70), (119, 74)] {
        assert_eq!(gpu.pixel(x, y), cpu.pixel(x, y), "at {x},{y}");
    }
}
