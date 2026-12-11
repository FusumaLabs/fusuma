//! `sumie` held to Vello: the same scene drawn by both, and how far apart the pictures are.
//!
//! Vello (`vello_cpu`, through `fusuma-render-vello-cpu`) is the reference the plan names
//! (`docs/plans/SUMIE.md`, S2): a mean error under 1/255 a channel over the picture, and no pixel more than 8/255 off
//! away from an edge. Shadows are held to Vello's blurred rounded box (`fill_blurred_rounded_rect`), not to the
//! stacked boxes the toolkit's Vello adapter draws.

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]

use fusuma_render::effects::Shadow;
use fusuma_render::{Color, Probe, Rect, Renderer};
use fusuma_render_vello_common::{color::AlphaColor, kurbo::Rect as K};
use sumie::{Embedded, Frame32};

type Sumie = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

fn sumie(w: u16, h: u16) -> Sumie {
    let frame = Frame32::new(w, h, vec![0u32; usize::from(w) * usize::from(h)]).unwrap();
    Embedded::with_layers(frame, vec![0u32; usize::from(w) * usize::from(h) * 2])
}

fn vello(w: u16, h: u16) -> fusuma_render_vello_cpu::VelloCpu {
    fusuma_render_vello_cpu::new(w.into(), h.into()).unwrap()
}

/// How far apart two pictures are: the mean and the largest difference of a channel, in 255ths.
#[derive(Debug)]
struct Apart {
    mean: f64,
    max: u8,
    /// Where the largest is.
    #[allow(dead_code)]
    at: (i32, i32),
}

fn apart(a: &impl Probe, b: &impl Probe, w: i32, h: i32) -> Apart {
    let (mut sum, mut max, mut at) = (0u64, 0u8, (0, 0));
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
            for (u, v) in [(p.r, q.r), (p.g, q.g), (p.b, q.b)] {
                let d = u.abs_diff(v);
                sum += u64::from(d);
                if d > max {
                    (max, at) = (d, (x, y));
                }
            }
        }
    }
    Apart {
        mean: sum as f64 / (f64::from(w) * f64::from(h) * 3.0),
        max,
        at,
    }
}

/// The shadow Vello draws for `s` under a box of `rect` with corners of `radius`: its blurred rounded box, with the
/// deviation `sumie` keeps to (3/8 of the blur).
fn vello_shadow(r: &mut fusuma_render_vello_cpu::VelloCpu, rect: Rect, radius: u32, s: Shadow) {
    let spread = f64::from(s.spread);
    let k = K::new(
        f64::from(rect.x + s.offset.0) - spread,
        f64::from(rect.y + s.offset.1) - spread,
        f64::from(rect.right() + s.offset.0) + spread,
        f64::from(rect.bottom() + s.offset.1) + spread,
    );
    r.with_scene(|scene| {
        let ctx = scene.context_mut();
        let c = s.color;
        ctx.set_paint(AlphaColor::from_rgba8(c.r, c.g, c.b, c.a));
        ctx.fill_blurred_rounded_rect(
            &k,
            (radius as f32 + s.spread as f32).max(0.0),
            s.blur as f32 * 0.375,
        );
    });
}

/// The true picture of a black shadow at `alpha` on white: a rounded box (sampled 4 by 4 a pixel) blurred by a Gaussian
/// of deviation `sd / sqrt(2)` (Vello's `erf(d / sd)` edge), worked out in `f64`. What both renderers approximate.
#[allow(clippy::too_many_arguments)]
fn true_shadow(w: usize, h: usize, b: [f64; 4], radius: f64, sd: f64, alpha: u8) -> Vec<u8> {
    const S: usize = 4;
    let [x0, y0, x1, y1] = b;
    let (sw, sh) = (w * S, h * S);
    let radius = radius.min(0.5 * (x1 - x0).min(y1 - y0)).max(0.0);
    let inside = |x: f64, y: f64| {
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return false;
        }
        let cx = x.clamp(x0 + radius, x1 - radius);
        let cy = y.clamp(y0 + radius, y1 - radius);
        (x - cx).hypot(y - cy) <= radius
    };
    let mut m = vec![0f64; sw * sh];
    for j in 0..sh {
        for i in 0..sw {
            let (x, y) = ((i as f64 + 0.5) / S as f64, (j as f64 + 0.5) / S as f64);
            m[j * sw + i] = f64::from(u8::from(inside(x, y)));
        }
    }
    let sigma = sd / 2f64.sqrt() * S as f64;
    let reach = (sigma * 4.0).ceil() as isize;
    let k: Vec<f64> = (-reach..=reach)
        .map(|t| (-(t as f64).powi(2) / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f64 = k.iter().sum();
    // One pass of the kernel along lines `n` long, `step` apart within a line and `line` apart between lines.
    let blur = |src: &[f64], step: usize, n: usize, lines: usize, line: usize| {
        let mut out = vec![0f64; src.len()];
        for l in 0..lines {
            for i in 0..n {
                let mut acc = 0.0;
                for (t, kv) in k.iter().enumerate() {
                    let at = i as isize + t as isize - reach;
                    if at >= 0 && (at as usize) < n {
                        acc += kv * src[l * line + at as usize * step];
                    }
                }
                out[l * line + i * step] = acc / total;
            }
        }
        out
    };
    let m = blur(&m, 1, sw, sh, sw);
    let m = blur(&m, sw, sh, sw, 1);
    let mut px = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut c = 0.0;
            for j in 0..S {
                for i in 0..S {
                    c += m[(y * S + j) * sw + x * S + i];
                }
            }
            let a = c / (S * S) as f64 * f64::from(alpha) / 255.0;
            px[y * w + x] = (255.0 * (1.0 - a)).round() as u8;
        }
    }
    px
}

/// How far a picture is from the true one: the mean and the largest difference, in 255ths.
fn off_truth(r: &impl Probe, t: &[u8], w: i32, h: i32) -> (f64, u8) {
    let (mut sum, mut max) = (0u64, 0u8);
    for y in 0..h {
        for x in 0..w {
            let d = r.pixel(x, y).unwrap().g.abs_diff(t[(y * w + x) as usize]);
            sum += u64::from(d);
            max = max.max(d);
        }
    }
    (sum as f64 / (f64::from(w) * f64::from(h)), max)
}

#[test]
fn shadows_are_vellos_blurred_rounded_box() {
    let (w, h) = (200, 160);
    let mut worst = 0.0f64;
    for (rect, radius, blur, spread, offset, alpha) in [
        (Rect::new(50, 40, 100, 70), 0, 16, 0, (0, 0), 255),
        (Rect::new(50, 40, 100, 70), 12, 24, 0, (0, 6), 200),
        (Rect::new(60, 50, 80, 60), 8, 40, 4, (3, 10), 120),
        (Rect::new(40, 30, 120, 90), 20, 8, -2, (-4, 2), 255),
        (Rect::new(80, 60, 30, 30), 15, 30, 0, (0, 0), 255),
        (Rect::new(30, 30, 140, 100), 4, 60, 0, (0, 12), 90),
    ] {
        let s = Shadow {
            offset,
            blur,
            spread,
            color: Color::rgba(0, 0, 0, alpha),
        };
        let mut a = sumie(w, h);
        a.clear(Color::WHITE).unwrap();
        a.draw_shadow(rect, radius, s).unwrap();
        let mut b = vello(w, h);
        b.clear(Color::WHITE).unwrap();
        vello_shadow(&mut b, rect, radius, s);
        let d = apart(&a, &b, i32::from(w), i32::from(h));
        eprintln!("{rect:?} r{radius} blur {blur} spread {spread}: {d:?}");
        let sp = f64::from(spread);
        let t = true_shadow(
            usize::from(w),
            usize::from(h),
            [
                f64::from(rect.x + offset.0) - sp,
                f64::from(rect.y + offset.1) - sp,
                f64::from(rect.right() + offset.0) + sp,
                f64::from(rect.bottom() + offset.1) + sp,
            ],
            f64::from(radius) + sp,
            f64::from(blur) * 0.375,
            alpha,
        );
        let (ta, tb) = (
            off_truth(&a, &t, i32::from(w), i32::from(h)),
            off_truth(&b, &t, i32::from(w), i32::from(h)),
        );
        eprintln!("  from the true blur: sumie {ta:?} vello {tb:?}");
        assert!(d.mean < 1.0 && d.max <= 8, "from Vello: {d:?}");
        // And as near the true blur as Vello is, give or take a 255th.
        assert!(
            ta.0 < tb.0 + 0.1 && ta.1 <= tb.1 + 1,
            "from the true blur: {ta:?} against {tb:?}"
        );
        worst = worst.max(d.mean);
    }
    eprintln!("worst mean {worst:.3}");
}
