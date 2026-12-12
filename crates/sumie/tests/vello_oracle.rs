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

fn apart(a: &(impl Probe + ?Sized), b: &(impl Probe + ?Sized), w: i32, h: i32) -> Apart {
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
fn a_stroke_that_turns_straight_back_is_vellos() {
    use fusuma_render::{PathCmd, Point};
    // A miter join turning straight back is past the limit, a bevel, which leaves the end square at the turn; a round
    // cap at the start.
    let path = [
        PathCmd::MoveTo(Point::new(4, 10)),
        PathCmd::LineTo(Point::new(30, 10)),
        PathCmd::LineTo(Point::new(12, 10)),
    ];
    let mut a = sumie(40, 20);
    a.stroke_path(&path, 6, Color::WHITE).unwrap();
    let mut b = vello(40, 20);
    b.stroke_path(&path, 6, Color::WHITE).unwrap();
    let d = apart(&a, &b, 40, 20);
    assert!(d.max <= 2, "{d:?}");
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

/// A small seeded generator (SplitMix64), so a failing scene can be drawn again by its number.
struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number in `[lo, hi)`.
    fn int(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next() % (hi - lo) as u64) as i32
    }

    fn color(&mut self) -> Color {
        let v = self.next();
        Color::rgba(
            v as u8,
            (v >> 8) as u8,
            (v >> 16) as u8,
            [255, 255, 200, 120][(v >> 24) as usize % 4],
        )
    }

    fn point(&mut self, w: i32, h: i32) -> fusuma_render::Point {
        fusuma_render::Point::new(self.int(-10, w + 10), self.int(-10, h + 10))
    }
}

/// One random scene of `n` shapes, drawn on `r`.
fn random_scene<R: Renderer>(r: &mut R, seed: u64, n: usize, (w, h): (i32, i32)) {
    use fusuma_render::PathCmd;
    let mut s = Seed(seed);
    r.clear(Color::rgb(240, 240, 236)).unwrap();
    for _ in 0..n {
        let color = s.color();
        match s.int(0, 6) {
            0 => {
                let rect = Rect::new(
                    s.int(-10, w),
                    s.int(-10, h),
                    s.int(1, 120) as u32,
                    s.int(1, 90) as u32,
                );
                let _ = r.fill_rect(rect, s.int(0, 30) as u32, color);
            }
            1 => {
                let rect = Rect::new(
                    s.int(-10, w),
                    s.int(-10, h),
                    s.int(4, 120) as u32,
                    s.int(4, 90) as u32,
                );
                let _ = r.stroke_rect(rect, s.int(0, 20) as u32, s.int(1, 6) as u32, color);
            }
            2 => {
                let _ = r.fill_circle(s.point(w, h), s.int(1, 50) as u32, color);
            }
            k => {
                let mut path = vec![PathCmd::MoveTo(s.point(w, h))];
                for _ in 0..s.int(2, 7) {
                    path.push(match s.int(0, 3) {
                        0 => PathCmd::LineTo(s.point(w, h)),
                        1 => PathCmd::QuadTo(s.point(w, h), s.point(w, h)),
                        _ => PathCmd::CubicTo(s.point(w, h), s.point(w, h), s.point(w, h)),
                    });
                }
                if k == 5 {
                    let _ = r.stroke_path(&path, s.int(1, 8) as u32, color);
                } else {
                    path.push(PathCmd::Close);
                    let _ = r.fill_path(&path, color);
                }
            }
        }
    }
}

/// Like [`apart`], with the largest difference taken only away from edges: where in both pictures the 3 by 3 pixels
/// around are all one colour. A shape one draws and the other does not is still found (its inside is one colour in
/// both); a sliver between two strokes, an edge in one picture, is left to the mean.
fn apart_off_edges(a: &dyn Probe, b: &dyn Probe, w: i32, h: i32) -> Apart {
    let mut d = apart(a, b, w, h);
    let (mut max, mut at) = (0u8, (0, 0));
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
            let flat = |r: &dyn Probe, c: Color| {
                (-1..=1).all(|j| (-1..=1).all(|i| r.pixel(x + i, y + j).unwrap() == c))
            };
            if !flat(a, p) || !flat(b, q) {
                continue;
            }
            for (u, v) in [(p.r, q.r), (p.g, q.g), (p.b, q.b)] {
                if u.abs_diff(v) > max {
                    (max, at) = (u.abs_diff(v), (x, y));
                }
            }
        }
    }
    d.max = max;
    d.at = at;
    d
}

#[test]
fn random_scenes_are_vellos() {
    let (w, h) = (160u16, 120u16);
    let (mut worst, mut sum) = (0.0f64, 0.0);
    let mut failed = Vec::new();
    let scenes = 500;
    for seed in 0..scenes {
        let mut a = sumie(w, h);
        random_scene(&mut a, seed, 6, (i32::from(w), i32::from(h)));
        let mut b = vello(w, h);
        random_scene(&mut b, seed, 6, (i32::from(w), i32::from(h)));
        let d = apart_off_edges(&a, &b, i32::from(w), i32::from(h));
        if d.max > 8 {
            failed.push((seed, d.mean, d.max, d.at));
        }
        worst = worst.max(d.mean);
        sum += d.mean;
    }
    eprintln!(
        "{scenes} scenes: mean {:.3}, worst mean {worst:.3}, {} over: {:?}",
        sum / scenes as f64,
        failed.len(),
        &failed[..failed.len().min(12)]
    );
    // Off every edge each scene is Vello's; over the scenes the edges are within 1/255 on average. A scene dense with
    // curved strokes may be further from Vello than that, because Vello flattens a stroke's sides to 1/4 px and sumie to
    // 1/16 px (`curved_strokes_are_nearer_the_truth_than_vellos` holds both to the true picture).
    assert!(failed.is_empty());
    assert!(sum / (scenes as f64) < 1.0);
}

/// Writes scene `FUSUMA_SCENE` drawn by both side by side to `FUSUMA_SHOTS/scene.ppm`, with what each call returned.
#[test]
#[ignore = "writes a picture, run by hand"]
fn picture_of_a_scene() {
    let seed: u64 = std::env::var("FUSUMA_SCENE").map_or(0, |s| s.parse().unwrap());
    let (w, h) = (160u16, 120u16);
    let mut a = sumie(w, h);
    random_scene(&mut a, seed, 6, (i32::from(w), i32::from(h)));
    let mut b = vello(w, h);
    random_scene(&mut b, seed, 6, (i32::from(w), i32::from(h)));
    let mut out = format!("P6 {} {} 255\n", 2 * w + 4, h).into_bytes();
    for y in 0..i32::from(h) {
        for x in 0..2 * i32::from(w) + 4 {
            let c = if x < i32::from(w) {
                a.pixel(x, y).unwrap()
            } else if x >= i32::from(w) + 4 {
                b.pixel(x - i32::from(w) - 4, y).unwrap()
            } else {
                Color::rgb(255, 0, 0)
            };
            out.extend([c.r, c.g, c.b]);
        }
    }
    let dir = std::env::var("FUSUMA_SHOTS").unwrap_or_else(|_| "/tmp".into());
    std::fs::write(format!("{dir}/scene-{seed}.ppm"), out).unwrap();
}

/// The true picture of a black stroke `width` wide along one curve from `p0` (control points `c`, end `p3`; a quadratic
/// when `c` has one), round-capped, on white: 8 by 8 samples a pixel, each in the stroke when it is within half the width
/// of the curve (cut into 2000 pieces). Pixel centres are where Vello and sumie put a path's whole-pixel points.
fn true_stroke(w: i32, h: i32, pts: &[(f64, f64)], width: f64) -> Vec<u8> {
    let at = |t: f64| -> (f64, f64) {
        let u = 1.0 - t;
        let shift = |(x, y): (f64, f64)| (x + 0.5, y + 0.5);
        let p: Vec<(f64, f64)> = pts.iter().map(|&q| shift(q)).collect();
        if p.len() == 3 {
            (
                u * u * p[0].0 + 2.0 * u * t * p[1].0 + t * t * p[2].0,
                u * u * p[0].1 + 2.0 * u * t * p[1].1 + t * t * p[2].1,
            )
        } else {
            (
                u * u * u * p[0].0
                    + 3.0 * u * u * t * p[1].0
                    + 3.0 * u * t * t * p[2].0
                    + t * t * t * p[3].0,
                u * u * u * p[0].1
                    + 3.0 * u * u * t * p[1].1
                    + 3.0 * u * t * t * p[2].1
                    + t * t * t * p[3].1,
            )
        }
    };
    let line: Vec<(f64, f64)> = (0..=2000).map(|i| at(f64::from(i) / 2000.0)).collect();
    let distance = |x: f64, y: f64| {
        line.windows(2)
            .map(|s| {
                let ((ax, ay), (bx, by)) = (s[0], s[1]);
                let (dx, dy) = (bx - ax, by - ay);
                let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (x - ax - t * dx).hypot(y - ay - t * dy)
            })
            .fold(f64::MAX, f64::min)
    };
    let near = |x: f64, y: f64| distance(x, y) <= width / 2.0;
    let mut px = vec![255u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            // A pixel whose middle is farther than its half diagonal from the stroke is wholly in or wholly out.
            let d = distance(f64::from(x) + 0.5, f64::from(y) + 0.5) - width / 2.0;
            if d.abs() > 0.75 {
                px[(y * w + x) as usize] = if d < 0.0 { 0 } else { 255 };
                continue;
            }
            let mut c = 0;
            for j in 0..8 {
                for i in 0..8 {
                    c += u32::from(near(
                        f64::from(x) + (f64::from(i) + 0.5) / 8.0,
                        f64::from(y) + (f64::from(j) + 0.5) / 8.0,
                    ));
                }
            }
            px[(y * w + x) as usize] = (255.0 * (1.0 - f64::from(c) / 64.0)).round() as u8;
        }
    }
    px
}

#[test]
fn curved_strokes_are_nearer_the_truth_than_vellos() {
    use fusuma_render::{PathCmd, Point};
    let (w, h) = (80, 60);
    for (pts, width) in [
        (vec![(2.0, 2.0), (20.0, 30.0), (30.0, 2.0)], 3u32),
        (
            vec![(5.0, 40.0), (20.0, -10.0), (50.0, 60.0), (70.0, 10.0)],
            3,
        ),
        (vec![(5.0, 50.0), (75.0, 50.0), (5.0, 5.0), (70.0, 5.0)], 6),
        (vec![(10.0, 10.0), (70.0, 55.0), (12.0, 52.0)], 9),
        // Wide: its caps and the turns inside it are arcs of 15 px, which must be cut fine enough.
        (vec![(18.0, 18.0), (60.0, 40.0), (20.0, 44.0)], 30),
        // A cusp: the control points crossed, so the curve stops and turns back on itself.
        (
            vec![(10.0, 50.0), (70.0, 10.0), (10.0, 10.0), (70.0, 50.0)],
            12,
        ),
    ] {
        let p = |i: usize| {
            let (x, y): (f64, f64) = pts[i];
            Point::new(x as i32, y as i32)
        };
        let path = if pts.len() == 3 {
            vec![PathCmd::MoveTo(p(0)), PathCmd::QuadTo(p(1), p(2))]
        } else {
            vec![PathCmd::MoveTo(p(0)), PathCmd::CubicTo(p(1), p(2), p(3))]
        };
        let mut a = sumie(w, h);
        a.clear(Color::WHITE).unwrap();
        a.stroke_path(&path, width, Color::BLACK).unwrap();
        let mut b = vello(w, h);
        b.clear(Color::WHITE).unwrap();
        b.stroke_path(&path, width, Color::BLACK).unwrap();
        let t = true_stroke(i32::from(w), i32::from(h), &pts, f64::from(width));
        let (ta, tb) = (
            off_truth(&a, &t, i32::from(w), i32::from(h)),
            off_truth(&b, &t, i32::from(w), i32::from(h)),
        );
        eprintln!("{pts:?} width {width}: from the truth sumie {ta:?} vello {tb:?}");
        assert!(
            ta.0 <= tb.0 && ta.1 <= tb.1,
            "sumie {ta:?} against Vello {tb:?}"
        );
        // And near the truth in its own right: under half a 255th on average, no pixel half wrong.
        assert!(ta.0 < 0.45 && ta.1 < 128, "sumie {ta:?}");
    }
}

/// One scene of clips and groups on both: a path clip (a star), a mask layer (a soft ramp), a blur layer, a faded layer.
fn grouped_scene<R: Renderer>(r: &mut R) -> [bool; 3] {
    use fusuma_render::{PathCmd, Point};
    r.clear(Color::rgb(30, 34, 44)).unwrap();
    // A star, its points on two circles (no crossing: Vello clips by non-zero where the trait says even-odd, so a
    // crossing path would tell the two apart for that reason alone).
    let star: Vec<PathCmd> = (0..10)
        .map(|k| {
            let a = f64::from(k) * core::f64::consts::PI / 5.0 - core::f64::consts::FRAC_PI_2;
            let r = if k % 2 == 0 { 34.0 } else { 14.0 };
            let p = Point::new(
                50 + (r * a.cos()).round() as i32,
                46 + (r * a.sin()).round() as i32,
            );
            if k == 0 {
                PathCmd::MoveTo(p)
            } else {
                PathCmd::LineTo(p)
            }
        })
        .chain([PathCmd::Close])
        .collect();
    r.save().unwrap();
    let clipped = r.clip_path(&star).unwrap();
    r.fill_rect(Rect::new(0, 0, 100, 100), 0, Color::rgb(240, 180, 40))
        .unwrap();
    r.fill_circle(
        fusuma_render::Point::new(50, 46),
        14,
        Color::rgba(200, 40, 90, 180),
    )
    .unwrap();
    r.restore().unwrap();
    // A mask that fades from left to right.
    let mask: Vec<u8> = (0..60 * 30).map(|i| ((i % 60) * 255 / 59) as u8).collect();
    let masked = r
        .push_mask_layer(Rect::new(110, 10, 60, 30), &mask)
        .unwrap();
    r.fill_rect(Rect::new(100, 0, 90, 50), 6, Color::rgb(60, 200, 160))
        .unwrap();
    r.pop_layer().unwrap();
    // A blurred bar and a ring.
    let blurred = r.push_blur_layer(Rect::new(110, 60, 70, 50), 3).unwrap();
    r.fill_rect(Rect::new(125, 70, 14, 30), 0, Color::WHITE)
        .unwrap();
    r.stroke_rect(Rect::new(145, 70, 24, 24), 12, 3, Color::rgb(90, 140, 255))
        .unwrap();
    r.pop_layer().unwrap();
    // A faded group over everything.
    r.push_layer(Rect::new(20, 90, 160, 20), 120).unwrap();
    r.fill_rect(Rect::new(20, 90, 160, 20), 4, Color::rgb(255, 255, 255))
        .unwrap();
    r.pop_layer().unwrap();
    [clipped, masked, blurred]
}

#[test]
fn clips_masks_and_groups_are_vellos() {
    let (w, h) = (192u16, 120u16);
    let mut a = sumie(w, h);
    let can = grouped_scene(&mut a);
    let mut b = vello(w, h);
    assert_eq!(grouped_scene(&mut b), [true; 3], "Vello does all three");
    assert_eq!(can, [true; 3], "and so does sumie with alloc on RGBA8");
    let d = apart_off_edges(&a, &b, i32::from(w), i32::from(h));
    eprintln!("grouped scene: {d:?}");
    assert!(d.mean < 1.0 && d.max <= 8, "{d:?}");
}

/// The true picture of a black superellipse-cornered box (`|x|^n + |y|^n <= 1` in each corner, `n` = power / 10) on
/// white, 16 by 16 samples a pixel; `inset` draws only the ring that wide inside its edge.
fn true_squircle(w: i32, h: i32, b: Rect, radius: f64, n: f64, ring: Option<f64>) -> Vec<u8> {
    let inside = |x: f64, y: f64, d: f64| {
        let (x0, y0, x1, y1) = (
            f64::from(b.x) + d,
            f64::from(b.y) + d,
            f64::from(b.right()) - d,
            f64::from(b.bottom()) - d,
        );
        if x < x0 || x > x1 || y < y0 || y > y1 {
            return false;
        }
        let r = (radius - d).max(0.0).min((x1 - x0).min(y1 - y0) / 2.0);
        if r == 0.0 {
            return true;
        }
        let (cx, cy) = (x.clamp(x0 + r, x1 - r), y.clamp(y0 + r, y1 - r));
        ((x - cx).abs() / r).powf(n) + ((y - cy).abs() / r).powf(n) <= 1.0
    };
    let mut px = vec![255u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut c = 0;
            for j in 0..16 {
                for i in 0..16 {
                    let (sx, sy) = (
                        f64::from(x) + (f64::from(i) + 0.5) / 16.0,
                        f64::from(y) + (f64::from(j) + 0.5) / 16.0,
                    );
                    let hit = inside(sx, sy, 0.0) && ring.is_none_or(|wd| !inside(sx, sy, wd));
                    c += u32::from(hit);
                }
            }
            px[(y * w + x) as usize] = (255.0 * (1.0 - f64::from(c) / 256.0)).round() as u8;
        }
    }
    px
}

#[test]
fn a_squircle_is_not_a_round_box() {
    use fusuma_render::{Paint, Shape};
    let rect = Rect::new(6, 5, 76, 58);
    let draw = |shape| {
        let mut a = sumie(90, 70);
        a.clear(Color::WHITE).unwrap();
        a.fill_shape(rect, shape, Paint::Solid(Color::BLACK))
            .unwrap();
        a
    };
    let (round, squircle) = (
        draw(Shape::rounded(24)),
        draw(Shape::Squircle {
            radius: 24,
            power: 40,
        }),
    );
    // Out along the corner's diagonal the squircle fills more (it is squarer); along the sides both are straight.
    let diag = |r: &Sumie| r.pixel(6 + 6, 5 + 6).unwrap().g;
    assert!(
        diag(&squircle) + 100 < diag(&round),
        "{} {}",
        diag(&squircle),
        diag(&round)
    );
    assert_eq!(round.pixel(44, 5).unwrap(), squircle.pixel(44, 5).unwrap());
}

#[test]
fn squircles_are_superellipses() {
    use fusuma_render::{Border, Paint, Shape};
    let (w, h) = (90u16, 70u16);
    let rect = Rect::new(6, 5, 76, 58);
    for (radius, power) in [(20u16, 20u8), (24, 40), (28, 50), (14, 30), (29, 100)] {
        let shape = Shape::Squircle { radius, power };
        for ring in [None, Some(5u32)] {
            let mut a = sumie(w, h);
            a.clear(Color::WHITE).unwrap();
            match ring {
                None => a
                    .fill_shape(rect, shape, Paint::Solid(Color::BLACK))
                    .unwrap(),
                Some(wd) => a
                    .stroke_shape(rect, shape, Border::new(wd, Color::BLACK))
                    .unwrap(),
            }
            let t = true_squircle(
                i32::from(w),
                i32::from(h),
                rect,
                f64::from(radius),
                f64::from(power) / 10.0,
                ring.map(f64::from),
            );
            let d = off_truth(&a, &t, i32::from(w), i32::from(h));
            eprintln!("squircle {radius} power {power} ring {ring:?}: {d:?}");
            // A pixel the edge crosses is sampled 64 times in the truth, so it may be 4/255 off by that alone;
            // Vello's own round box is 0.58 and 52 off the circle-cornered truth.
            assert!(d.0 < 0.35 && d.1 <= 20, "{d:?}");
        }
    }
}

#[test]
fn a_shadow_follows_corners_that_differ() {
    use fusuma_render::{Shape, effects::Shadow};
    // A box round only at its top left: its shadow is round there and square at the other corners, as Vello's blurred
    // shadow of that box is (held to the true Gaussian of the box's own shape).
    let (w, h) = (120u16, 100u16);
    let rect = Rect::new(30, 25, 60, 50);
    let s = Shadow {
        offset: (0, 0),
        blur: 12,
        spread: 0,
        color: Color::rgba(0, 0, 0, 255),
    };
    let mut a = sumie(w, h);
    a.clear(Color::WHITE).unwrap();
    a.draw_elevation(
        rect,
        Shape::Rounded([24, 0, 0, 0]),
        s,
        Shadow::drop(0, 0, 0),
        false,
    )
    .unwrap();
    let corner = |r: &Sumie, x: i32, y: i32| r.pixel(x, y).unwrap().g;
    // Just outside each corner along its diagonal: the round one is lighter.
    let (tl, tr) = (corner(&a, 28, 23), corner(&a, 91, 23));
    let (br, bl) = (corner(&a, 91, 76), corner(&a, 28, 76));
    assert!(tl > tr + 30, "round top left {tl}, square top right {tr}");
    assert!(
        tr.abs_diff(br) <= 2 && br.abs_diff(bl) <= 2,
        "{tr} {br} {bl}"
    );
}

#[test]
fn angled_and_swept_gradients_are_vellos() {
    use fusuma_render::Gradient;
    let (w, h) = (120u16, 90u16);
    let (a0, b0) = (Color::rgb(250, 60, 30), Color::rgb(20, 90, 240));
    let cases = [
        Gradient::angle(a0, b0, 0),
        Gradient::angle(a0, b0, 90),
        Gradient::angle(a0, b0, 135),
        Gradient::angle(a0, b0, 200).stop(300, Color::rgb(240, 240, 20)),
        // Fading to nothing: sumie (as the trait's `Gradient::at`) mixes straight colours, Vello premultiplied ones, so
        // only the alpha is compared.
        Gradient::angle(
            Color::rgba(250, 250, 250, 255),
            Color::rgba(250, 250, 250, 0),
            315,
        ),
        Gradient::sweep(a0, b0, 90),
        Gradient::sweep(a0, b0, 90).stop(500, Color::WHITE),
    ];
    for g in cases {
        for radius in [0u32, 18] {
            let rect = Rect::new(10, 8, 100, 72);
            let mut a = sumie(w, h);
            a.clear(Color::rgb(30, 30, 30)).unwrap();
            a.fill_gradient(rect, radius, g).unwrap();
            let mut b = vello(w, h);
            b.clear(Color::rgb(30, 30, 30)).unwrap();
            b.fill_gradient(rect, radius, g).unwrap();
            // Inside the box away from its edge and corners, and (a sweep) off the seam where `to` meets `from`, the
            // row of pixels right of the middle.
            let inset = 2 + radius as i32 / 2;
            let (mut sum, mut most, mut n) = (0u64, 0u8, 0u64);
            for y in rect.y + inset..rect.bottom() - inset {
                for x in rect.x + inset..rect.right() - inset {
                    let seam = matches!(g.direction, fusuma_render::Direction::Sweep(_))
                        && (y - 44).abs() <= 1
                        && x >= 59;
                    if seam {
                        continue;
                    }
                    let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
                    for d in [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)] {
                        sum += u64::from(d);
                        most = most.max(d);
                        n += 1;
                    }
                }
            }
            let mean = sum as f64 / n as f64;
            eprintln!(
                "{:?} r{radius}: mean {mean:.3}, largest {most}",
                g.direction
            );
            assert!(
                mean < 1.0 && most <= 4,
                "{:?} r{radius}: mean {mean}, largest {most}",
                g.direction
            );
        }
    }
}

/// A border in a gradient is Vello's gradient over the box, through the true coverage of the ring. Vello's own way here
/// (the trait's default: the gradient clipped by the ring as a path) is printed beside it: its clip lands up to half a
/// pixel off, so it is not the reference.
#[test]
fn painted_borders_are_vellos() {
    use fusuma_render::{Border, Gradient, Paint, Shape};
    let (w, h) = (100u16, 80u16);
    let bg = Color::rgb(20, 20, 30);
    let g = Gradient::angle(Color::rgb(250, 200, 40), Color::rgb(120, 60, 20), 160);
    let rect = Rect::new(8, 6, 84, 66);
    let mut fill = vello(w, h);
    fill.clear(bg).unwrap();
    fill.fill_gradient(rect, 0, g).unwrap();
    for (shape, radius) in [(Shape::rounded(16), 16.0), (Shape::Pill, 33.0)] {
        for width in [1u32, 3, 8] {
            let border = Border::painted(width, Paint::Gradient(g));
            let truth = true_squircle(
                i32::from(w),
                i32::from(h),
                rect,
                radius,
                2.0,
                Some(f64::from(width)),
            );
            let off = |r: &dyn Probe| {
                let (mut sum, mut most, mut n) = (0u64, 0u8, 0u64);
                for y in 0..i32::from(h) {
                    for x in 0..i32::from(w) {
                        let k = 255 - u32::from(truth[(y * i32::from(w) + x) as usize]);
                        let (f, got) = (fill.pixel(x, y).unwrap(), r.pixel(x, y).unwrap());
                        let mix = |c: u8, b: u8| {
                            ((u32::from(c) * k + u32::from(b) * (255 - k) + 127) / 255) as u8
                        };
                        for (want, got) in [
                            (mix(f.r, bg.r), got.r),
                            (mix(f.g, bg.g), got.g),
                            (mix(f.b, bg.b), got.b),
                        ] {
                            let d = want.abs_diff(got);
                            sum += u64::from(d);
                            most = most.max(d);
                            n += 1;
                        }
                    }
                }
                (sum as f64 / n as f64, most)
            };
            let mut a = sumie(w, h);
            a.clear(bg).unwrap();
            a.stroke_shape(rect, shape, border).unwrap();
            let mut b = vello(w, h);
            b.clear(bg).unwrap();
            b.stroke_shape(rect, shape, border).unwrap();
            let ((mean, most), vello) = (off(&a), off(&b));
            eprintln!("{shape:?} {width}: sumie mean {mean:.3}, largest {most}; vello {vello:?}");
            assert!(
                mean < 0.5 && most <= 16,
                "{shape:?} {width}: mean {mean}, largest {most}"
            );
            assert!(
                mean <= vello.0,
                "{shape:?} {width}: nearer the truth than Vello"
            );
            // Vello clips by the non-zero rule: the ring's hole must run the other way for it to be a ring there.
            assert!(
                vello.0 < 1.5,
                "{shape:?} {width}: Vello draws the ring: {vello:?}"
            );
        }
    }
}

/// Vello filling `rect` with `image` over `place`, extended by `extend` and sampled by `sampling`, straight through
/// `vello_cpu` (the adapter has no extend modes).
fn vello_image(
    r: &mut fusuma_render_vello_cpu::VelloCpu,
    rect: Rect,
    image: &fusuma_render::Image<'_>,
    place: Rect,
    extend: fusuma_render::Extend,
) {
    use fusuma_render_vello_common::peniko;
    use vello_cpu::{
        Image as PaintImage, ImageSource, PaintType, PixelMetadata, Pixmap, kurbo::Affine,
    };
    let pixmap = Pixmap::from_parts(
        image.rgba().to_vec(),
        image.width() as u16,
        image.height() as u16,
        PixelMetadata {
            may_have_transparency: true,
            alpha_type: peniko::ImageAlphaType::Alpha,
        },
    );
    let e = match extend {
        fusuma_render::Extend::Pad => peniko::Extend::Pad,
        fusuma_render::Extend::Repeat => peniko::Extend::Repeat,
        fusuma_render::Extend::Reflect => peniko::Extend::Reflect,
    };
    let quality = match image.sampled() {
        fusuma_render::Sampling::Nearest => peniko::ImageQuality::Low,
        fusuma_render::Sampling::Bilinear => peniko::ImageQuality::Medium,
        fusuma_render::Sampling::Bicubic => peniko::ImageQuality::High,
    };
    let paint = PaintImage {
        image: ImageSource::Pixmap(std::sync::Arc::new(pixmap)),
        sampler: peniko::ImageSampler {
            x_extend: e,
            y_extend: e,
            quality,
            ..peniko::ImageSampler::default()
        },
    };
    r.with_scene(|scene| {
        let ctx = scene.context_mut();
        ctx.set_paint(PaintType::Image(paint));
        ctx.set_paint_transform(
            Affine::translate((f64::from(place.x), f64::from(place.y)))
                * Affine::scale_non_uniform(
                    f64::from(place.w) / f64::from(image.width()),
                    f64::from(place.h) / f64::from(image.height()),
                ),
        );
        ctx.fill_rect(&K::new(
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.right()),
            f64::from(rect.bottom()),
        ));
        ctx.set_paint_transform(Affine::IDENTITY);
    });
}

#[test]
fn images_are_sampled_and_extended_as_vello_does() {
    use fusuma_render::{Extend, Image, Sampling};
    // A small picture with colour, a see-through corner and hard steps: every sampler shows in it.
    let (iw, ih) = (7u32, 5u32);
    let mut rgba = Vec::new();
    for y in 0..ih {
        for x in 0..iw {
            let a = if x + y < 2 {
                0
            } else if x == 6 {
                128
            } else {
                255
            };
            rgba.extend([
                (x * 40) as u8,
                (y * 60) as u8,
                ((x * y * 17) % 256) as u8,
                a,
            ]);
        }
    }
    let (w, h) = (96u16, 72u16);
    let bg = Color::rgb(30, 30, 40);
    let rect = Rect::new(3, 2, 90, 68);
    let mut worst = 0.0f64;
    for sampling in [Sampling::Nearest, Sampling::Bilinear, Sampling::Bicubic] {
        for extend in [Extend::Pad, Extend::Repeat, Extend::Reflect] {
            // Bigger, smaller, and bigger by a share that is no whole number.
            for place in [
                Rect::new(20, 14, 35, 25),
                Rect::new(11, 9, 5, 4),
                Rect::new(-9, 7, 29, 23),
            ] {
                let image = Image::new(iw, ih, &rgba).unwrap().sampling(sampling);
                let mut a = sumie(w, h);
                a.clear(bg).unwrap();
                a.fill_image(rect, &image, place, extend).unwrap();
                let mut b = vello(w, h);
                b.clear(bg).unwrap();
                vello_image(&mut b, rect, &image, place, extend);
                let d = apart(&a, &b, i32::from(w), i32::from(h));
                eprintln!("{sampling:?} {extend:?} {place:?}: {d:?}");
                worst = worst.max(d.mean);
                assert!(
                    d.mean < 1.0 && d.max <= 4,
                    "{sampling:?} {extend:?} {place:?}: {d:?}"
                );
            }
        }
    }
    eprintln!("worst mean {worst:.3}");
}

/// The trait's default `fill_image` (what the Vello adapter draws: the picture, strips and tiles) and sumie's own are the
/// same picture for a picture drawn pixel by pixel, wherever it is placed.
#[test]
fn the_default_tiles_are_sumies_own() {
    use fusuma_render::{Extend, Image};
    let (iw, ih) = (5u32, 3u32);
    let rgba: Vec<u8> = (0..iw * ih)
        .flat_map(|i| {
            [
                (i * 37) as u8,
                (i * 91) as u8,
                (255 - i * 13) as u8,
                if i % 4 == 0 { 0 } else { 255 },
            ]
        })
        .collect();
    let image = Image::new(iw, ih, &rgba).unwrap();
    let mut seed = Seed(7);
    for _ in 0..60 {
        let mut n = |m: u32| (seed.next() % u64::from(m)) as u32;
        let rect = Rect::new(n(30) as i32 - 5, n(20) as i32 - 5, 10 + n(60), 10 + n(50));
        let place = Rect::new(n(70) as i32 - 20, n(50) as i32 - 15, 1 + n(20), 1 + n(14));
        let extend = [Extend::Pad, Extend::Repeat, Extend::Reflect][n(3) as usize];
        let mut a = sumie(64, 48);
        a.clear(Color::rgb(9, 9, 9)).unwrap();
        a.fill_image(rect, &image, place, extend).unwrap();
        let mut b = vello(64, 48);
        b.clear(Color::rgb(9, 9, 9)).unwrap();
        b.fill_image(rect, &image, place, extend).unwrap();
        let d = apart(&a, &b, 64, 48);
        assert_eq!(d.max, 0, "{rect:?} {place:?} {extend:?}: {d:?}");
    }
}

/// A group of square boxes (one opaque, one translucent over it), whose edges both renderers draw exactly: what differs
/// is the filter.
fn filter_group(r: &mut impl Renderer) {
    r.fill_rect(Rect::new(30, 24, 50, 34), 0, Color::rgb(240, 120, 30))
        .unwrap();
    r.fill_rect(Rect::new(56, 36, 30, 30), 0, Color::rgba(40, 120, 250, 200))
        .unwrap();
}

#[test]
fn blur_layers_are_vellos() {
    let (w, h) = (120u16, 96u16);
    for sigma in [2u32, 5, 9] {
        let mut a = sumie(w, h);
        a.clear(Color::rgb(230, 230, 220)).unwrap();
        assert!(a.push_blur_layer(Rect::new(30, 24, 56, 42), sigma).unwrap());
        filter_group(&mut a);
        a.pop_layer().unwrap();
        let mut b = vello(w, h);
        b.clear(Color::rgb(230, 230, 220)).unwrap();
        b.push_blur_layer(Rect::new(30, 24, 56, 42), sigma).unwrap();
        filter_group(&mut b);
        b.pop_layer().unwrap();
        // Vello's layer cuts the blurred group to its rect; sumie's spreads past it (as CSS's): inside the rect they
        // are the same blur.
        let (mut sum, mut most, mut n) = (0u64, 0u8, 0u64);
        for y in 24..66 {
            for x in 30..86 {
                let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
                for d in [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)] {
                    sum += u64::from(d);
                    most = most.max(d);
                    n += 1;
                }
            }
        }
        let mean = sum as f64 / n as f64;
        eprintln!("blur {sigma}: mean {mean:.3}, largest {most}");
        assert!(
            mean < 1.0 && most <= 6,
            "blur {sigma}: mean {mean}, largest {most}"
        );
    }
}

#[test]
fn drop_shadows_are_vellos() {
    use vello_cpu::color::{AlphaColor, Srgb};
    use vello_cpu::filter_effects::{EdgeMode, Filter as VFilter, FilterPrimitive};
    let (w, h) = (120u16, 96u16);
    for (offset, sigma, color) in [
        ((4, 6), 3u32, Color::rgba(0, 0, 0, 160)),
        ((-6, 3), 7, Color::rgba(20, 40, 160, 220)),
        ((0, 0), 4, Color::rgba(255, 0, 80, 255)),
    ] {
        let mut a = sumie(w, h);
        a.clear(Color::rgb(230, 230, 220)).unwrap();
        let f = fusuma_render::Filter::DropShadow {
            offset,
            sigma,
            color,
        };
        assert!(a.push_filter_layer(Rect::new(30, 24, 56, 42), f).unwrap());
        filter_group(&mut a);
        a.pop_layer().unwrap();
        let mut b = vello(w, h);
        b.clear(Color::rgb(230, 230, 220)).unwrap();
        b.with_scene(|s| {
            s.context_mut().push_filter_layer(VFilter::from_primitive(
                FilterPrimitive::DropShadow {
                    dx: offset.0 as f32,
                    dy: offset.1 as f32,
                    std_deviation: sigma as f32,
                    color: AlphaColor::<Srgb>::from_rgba8(color.r, color.g, color.b, color.a),
                    edge_mode: EdgeMode::None,
                },
            ));
        });
        filter_group(&mut b);
        b.with_scene(|s| s.context_mut().pop_layer());
        let d = apart(&a, &b, i32::from(w), i32::from(h));
        eprintln!("shadow {offset:?} {sigma}: {d:?}");
        assert!(
            d.mean < 1.0 && d.max <= 6,
            "shadow {offset:?} {sigma}: {d:?}"
        );
    }
}

#[test]
fn compose_layers_are_vellos() {
    use fusuma_render::Compose;
    use fusuma_render_vello_common::peniko;
    use vello_cpu::kurbo::Shape as _;
    let (w, h) = (100u16, 80u16);
    // A picture with a see-through part, so every operator shows: a box, and a translucent one.
    let under = |r: &mut dyn FnMut(Rect, Color)| {
        r(Rect::new(10, 10, 50, 40), Color::rgb(230, 60, 40));
        r(Rect::new(40, 30, 40, 40), Color::rgba(30, 90, 220, 150));
    };
    let group = |r: &mut dyn FnMut(Rect, Color)| {
        r(Rect::new(30, 20, 40, 30), Color::rgba(250, 210, 30, 200));
        r(Rect::new(20, 45, 20, 20), Color::rgb(40, 200, 90));
    };
    let ops = [
        (Compose::Clear, peniko::Compose::Clear),
        (Compose::Copy, peniko::Compose::Copy),
        (Compose::Dest, peniko::Compose::Dest),
        (Compose::SrcOver, peniko::Compose::SrcOver),
        (Compose::DestOver, peniko::Compose::DestOver),
        (Compose::SrcIn, peniko::Compose::SrcIn),
        (Compose::DestIn, peniko::Compose::DestIn),
        (Compose::SrcOut, peniko::Compose::SrcOut),
        (Compose::DestOut, peniko::Compose::DestOut),
        (Compose::SrcAtop, peniko::Compose::SrcAtop),
        (Compose::DestAtop, peniko::Compose::DestAtop),
        (Compose::Xor, peniko::Compose::Xor),
        (Compose::Plus, peniko::Compose::Plus),
    ];
    let layer = Rect::new(15, 15, 70, 55);
    for (ours, theirs) in ops {
        let mut a = sumie(w, h);
        under(&mut |r, c| a.fill_rect(r, 0, c).unwrap());
        assert!(a.push_compose_layer(layer, ours).unwrap(), "{ours:?}");
        group(&mut |r, c| a.fill_rect(r, 0, c).unwrap());
        a.pop_layer().unwrap();
        let mut b = vello(w, h);
        under(&mut |r, c| b.fill_rect(r, 0, c).unwrap());
        b.with_scene(|s| {
            let clip = vello_cpu::kurbo::Rect::new(15.0, 15.0, 85.0, 70.0).to_path(0.1);
            s.context_mut().push_layer(
                Some(&clip),
                Some(peniko::BlendMode::new(peniko::Mix::Normal, theirs)),
                None,
                None,
                None,
            );
        });
        group(&mut |r, c| b.fill_rect(r, 0, c).unwrap());
        b.with_scene(|s| s.context_mut().pop_layer());
        // Premultiplied, as both store them: a straight colour of a nearly clear pixel would magnify a rounding step.
        let pre = |c: Color| {
            [c.r, c.g, c.b]
                .map(|v| (u32::from(v) * u32::from(c.a) + 127) / 255)
                .into_iter()
                .chain([u32::from(c.a)])
        };
        let (mut sum, mut most, mut n) = (0u64, 0u32, 0u64);
        for y in 0..i32::from(h) {
            for x in 0..i32::from(w) {
                for (p, q) in pre(a.pixel(x, y).unwrap()).zip(pre(b.pixel(x, y).unwrap())) {
                    sum += u64::from(p.abs_diff(q));
                    most = most.max(p.abs_diff(q));
                    n += 1;
                }
            }
        }
        let mean = sum as f64 / n as f64;
        eprintln!("{ours:?}: mean {mean:.3}, largest {most}");
        assert!(
            mean < 0.1 && most <= 1,
            "{ours:?}: mean {mean}, largest {most}"
        );
    }
}
