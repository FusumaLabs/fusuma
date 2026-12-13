//! Text at run time (feature `text`) held to Vello drawing the same fonts laid out by the same engine.
// The helpers outside `#[test]` functions unwrap too; numbers are pixels and small.
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]

use fusuma_render::{Align, Color, Font, Point, Probe, Renderer, TextStyle};
use sumie::{Embedded, Frame32};

type Sumie = Embedded<Frame32<Vec<u32>>, Vec<u32>>;

fn sumie(w: u16, h: u16) -> Sumie {
    let frame = Frame32::new(w, h, vec![0u32; usize::from(w) * usize::from(h)]).unwrap();
    let mut r = Embedded::with_layers(frame, vec![0u32; usize::from(w) * usize::from(h)]);
    r.set_run_time_text(true);
    r
}

fn vello(w: u16, h: u16) -> vello_oracle::VelloCpu {
    vello_oracle::new(w.into(), h.into()).unwrap()
}

/// The mean and the largest difference of a channel between two pictures, in 255ths.
fn apart(a: &dyn Probe, b: &dyn Probe, w: i32, h: i32) -> (f64, u8, (i32, i32)) {
    let (mut sum, mut most, mut at, mut n) = (0u64, 0u8, (0, 0), 0u64);
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.pixel(x, y).unwrap(), b.pixel(x, y).unwrap());
            for d in [p.r.abs_diff(q.r), p.g.abs_diff(q.g), p.b.abs_diff(q.b)] {
                sum += u64::from(d);
                if d > most {
                    (most, at) = (d, (x, y));
                }
                n += 1;
            }
        }
    }
    (sum as f64 / n as f64, most, at)
}

const LINES: [&str; 4] = [
    "Hamburgefonstiv 0123456789",
    "Ăă Șș Țț — café, naïve “quotes”",
    "fi fl ffi AV Ty To kerning",
    "The quick brown fox jumps",
];

#[test]
fn text_is_vellos_text() {
    let (w, h) = (360u16, 64u16);
    let mut worst = 0.0f64;
    for font in [Font::Sans, Font::SansBold, Font::Mono] {
        for size in [11u32, 14, 17, 24, 40] {
            for (k, line) in LINES.iter().enumerate() {
                let style = TextStyle::new(size, Color::rgb(20, 20, 30)).font(font);
                let at = Point::new(3, 2 + (k as i32 % 2));
                let mut a = sumie(w, h);
                a.clear(Color::rgb(245, 243, 238)).unwrap();
                a.draw_text(line, at, &style).unwrap();
                let mut b = vello(w, h);
                b.clear(Color::rgb(245, 243, 238)).unwrap();
                b.draw_text(line, at, &style).unwrap();
                assert_eq!(
                    a.measure_text(line, &style),
                    b.measure_text(line, &style),
                    "{font:?} {size} measured"
                );
                let (mean, most, where_) = apart(&a, &b, i32::from(w), i32::from(h));
                worst = worst.max(mean);
                assert!(
                    mean < 1.0 && most <= 64,
                    "{font:?} {size} {line:?}: mean {mean:.3}, largest {most} at {where_:?}"
                );
            }
        }
    }
    eprintln!("worst mean {worst:.3}");
}

#[test]
fn aligned_and_translucent_text_is_vellos() {
    let (w, h) = (300u16, 40u16);
    for (align, color) in [
        (Align::Center, Color::rgba(200, 40, 20, 140)),
        (Align::Right, Color::rgb(20, 20, 30)),
        (Align::Left, Color::rgba(20, 20, 30, 60)),
    ] {
        let style = TextStyle::new(17, color).font(Font::Sans).aligned(align);
        let at = Point::new(150, 8);
        let mut a = sumie(w, h);
        a.clear(Color::rgb(245, 243, 238)).unwrap();
        a.draw_text("Centred, right, faint", at, &style).unwrap();
        let mut b = vello(w, h);
        b.clear(Color::rgb(245, 243, 238)).unwrap();
        b.draw_text("Centred, right, faint", at, &style).unwrap();
        let (mean, most, at) = apart(&a, &b, i32::from(w), i32::from(h));
        assert!(
            mean < 0.5 && most <= 48,
            "{align:?} {color:?}: mean {mean:.3}, largest {most} at {at:?}"
        );
    }
}

#[test]
fn text_aligns_measures_and_answers_carets_as_vello() {
    let style = TextStyle::new(17, Color::BLACK)
        .font(Font::Sans)
        .aligned(Align::Center);
    let (a, b) = (sumie(200, 40), vello(200, 40));
    let text = "Ligatures ffi and Ăă";
    for at in [0, 3, 10, text.len()] {
        assert_eq!(
            a.caret_x(text, &style, at),
            b.caret_x(text, &style, at),
            "caret {at}"
        );
    }
    for x in [-5, 0, 30, 77, 500] {
        assert_eq!(
            a.index_at(text, &style, x),
            b.index_at(text, &style, x),
            "index at {x}"
        );
    }
    let mut sa = Vec::new();
    a.selection_spans(text, &style, 2, 9, &mut |l, r| sa.push((l, r)));
    let mut sb = Vec::new();
    b.selection_spans(text, &style, 2, 9, &mut |l, r| sb.push((l, r)));
    assert_eq!(sa, sb);
}

#[test]
#[ignore = "timings"]
fn timings_of_cyberdeck_drawing() {
    use fusuma_render::{CornerStyle, PathCmd, Rect};
    let cut = CornerStyle::CYBER.of(10);
    fn time<R: Renderer + Probe>(r: &mut R, f: impl Fn(&mut R)) -> f64 {
        let mut best = f64::MAX;
        for _ in 0..7 {
            let t = std::time::Instant::now();
            for _ in 0..50 {
                f(r);
            }
            let _ = r.pixel(0, 0);
            best = best.min(t.elapsed().as_secs_f64() * 1e6 / 50.0);
        }
        best
    }
    macro_rules! both {
        ($name:expr, |$r:ident| $body:expr) => {{
            let mut a = sumie(1024, 600);
            let ta = time(&mut a, |$r| {
                $body;
            });
            let mut b = vello(1024, 600);
            let tb = time(&mut b, |$r| {
                $body;
            });
            eprintln!("{:36} sumie {:8.1} us  vello {:8.1} us", $name, ta, tb);
        }};
    }
    let c = Color::rgb(200, 90, 30);
    both!("cut ring 700x500, 1 px", |r| cut
        .stroke(r, Rect::new(10, 10, 700, 500), 1, c)
        .unwrap());
    both!("cut fill 700x500", |r| cut
        .fill(r, Rect::new(10, 10, 700, 500), c)
        .unwrap());
    both!("cut fill 200x36 x10", |r| for k in 0..10 {
        cut.fill(r, Rect::new(20, 10 + 40 * k, 200, 36), c).unwrap()
    });
    both!("hatch 200x36 step 4", |r| {
        let rect = Rect::new(20, 10, 200, 36);
        let mut k = 0;
        while k < 236 {
            r.save().unwrap();
            r.clip(rect).unwrap();
            r.stroke_path(
                &[
                    PathCmd::MoveTo(Point::new(20 + k, 10)),
                    PathCmd::LineTo(Point::new(20 + k - 36, 46)),
                ],
                1,
                c,
            )
            .unwrap();
            r.restore().unwrap();
            k += 4;
        }
    });
    let mono = TextStyle::new(14, Color::WHITE).font(Font::Mono);
    both!("hatch 200x36 one path", |r| {
        let rect = Rect::new(20, 10, 200, 36);
        let mut path = Vec::new();
        let mut k = 0;
        while k < 236 {
            path.push(PathCmd::MoveTo(Point::new(20 + k, 10)));
            path.push(PathCmd::LineTo(Point::new(20 + k - 36, 46)));
            k += 4;
        }
        r.save().unwrap();
        r.clip(rect).unwrap();
        r.stroke_path(&path, 1, c).unwrap();
        r.restore().unwrap();
    });
    both!("one diagonal line 36 tall", |r| r
        .stroke_path(
            &[
                PathCmd::MoveTo(Point::new(100, 10)),
                PathCmd::LineTo(Point::new(64, 46))
            ],
            1,
            c
        )
        .unwrap());
    both!("one diagonal fill 36 tall", |r| r
        .fill_path(
            &[
                PathCmd::MoveTo(Point::new(100, 10)),
                PathCmd::LineTo(Point::new(101, 10)),
                PathCmd::LineTo(Point::new(65, 46)),
                PathCmd::LineTo(Point::new(64, 46)),
                PathCmd::Close
            ],
            c
        )
        .unwrap());
    both!("mono text 14 x20 lines", |r| for k in 0..20 {
        r.draw_text(
            "SYSTEM STATUS // node-07 online",
            Point::new(10, 10 + 20 * k),
            &mono,
        )
        .unwrap()
    });
    let sans = TextStyle::new(14, Color::WHITE).font(Font::Sans);
    both!("sans text 14 x20 lines", |r| for k in 0..20 {
        r.draw_text(
            "System status, node seven online",
            Point::new(10, 10 + 20 * k),
            &sans,
        )
        .unwrap()
    });
    both!("clear", |r| r.clear(Color::BLACK).unwrap());
}

/// Google's COLRv1 test glyphs (see `tests/fonts/README.md`): every paint on a glyph of its own, from U+F0100.
static COLR: &[u8] = include_bytes!("fonts/colr_1.ttf");

/// Every character of the test font: gradients of each kind and extend, transforms, clip boxes, the 28 composite
/// modes, the foreground colour, nested glyphs.
fn colr_chars() -> Vec<char> {
    use skrifa::MetadataProvider;
    let face = skrifa::FontRef::new(COLR).unwrap();
    face.charmap()
        .mappings()
        .filter_map(|(c, _)| char::from_u32(c))
        .collect()
}

#[test]
fn colour_glyphs_are_vellos() {
    let (w, h) = (72u16, 72u16);
    let mut s = sumie(w, h);
    let mut v = vello(w, h);
    assert!(s.add_fallback_font(COLR));
    assert!(v.add_fallback_font(COLR));
    // Opaque text, and translucent: a colour glyph is not faded by it, only what it paints in the foreground is. The
    // same renderers, so a glyph kept in one colour is not drawn in another.
    for color in [Color::rgb(30, 90, 200), Color::rgba(200, 40, 30, 100)] {
        colour_glyphs_in(&mut s, &mut v, color);
    }
}

fn colour_glyphs_in(s: &mut Sumie, v: &mut vello_oracle::VelloCpu, color: Color) {
    let (w, h) = (72u16, 72u16);
    let style = TextStyle::new(56, color);
    let (mut worst, mut drawn) = ((0.0f64, 0u8, ' '), 0);
    let mut sheet: Vec<(Vec<Color>, Vec<Color>)> = Vec::new();
    let grab = |r: &dyn Probe| -> Vec<Color> {
        (0..i32::from(h))
            .flat_map(|y| (0..i32::from(w)).map(move |x| (x, y)))
            .map(|(x, y)| r.pixel(x, y).unwrap())
            .collect()
    };
    for c in colr_chars() {
        let text = c.to_string();
        s.clear(Color::WHITE).unwrap();
        s.draw_text(&text, Point::new(4, 2), &style).unwrap();
        v.clear(Color::WHITE).unwrap();
        v.draw_text(&text, Point::new(4, 2), &style).unwrap();
        // A character the font has not is drawn by neither (or as the same box): only the glyphs that paint count.
        let blank = (0..i32::from(h))
            .all(|y| (0..i32::from(w)).all(|x| v.pixel(x, y) == Some(Color::WHITE)));
        if blank {
            continue;
        }
        drawn += 1;
        let (mean, most, _) = apart(s, v, i32::from(w), i32::from(h));
        if std::env::var_os("SUMIE_SHOTS").is_some() {
            sheet.push((grab(s), grab(v)));
        }
        if mean > worst.0 {
            worst = (mean, most, c);
        }
    }
    println!(
        "{drawn} colour glyphs in {color:?}; worst mean {:.2}/255 (largest {}) at U+{:X}",
        worst.0, worst.1, worst.2 as u32
    );
    // `SUMIE_SHOTS=dir`: a sheet to look at, sumie above Vello for each glyph (a PPM file).
    if let Some(dir) = std::env::var_os("SUMIE_SHOTS") {
        let (w, h) = (usize::from(w), usize::from(h));
        let cols = 16;
        let (sw, sh) = (cols * w, sheet.len().div_ceil(cols) * h * 2);
        let mut px = vec![255u8; sw * sh * 3];
        for (k, (a, b)) in sheet.iter().enumerate() {
            let (cx, cy) = ((k % cols) * w, (k / cols) * h * 2);
            for (n, pic) in [a, b].into_iter().enumerate() {
                for (i, c) in pic.iter().enumerate() {
                    let at = ((cy + n * h + i / w) * sw + cx + i % w) * 3;
                    px[at..at + 3].copy_from_slice(&[c.r, c.g, c.b]);
                }
            }
        }
        let mut out = format!("P6 {sw} {sh} 255\n").into_bytes();
        out.extend_from_slice(&px);
        std::fs::write(std::path::Path::new(&dir).join("colr.ppm"), out).unwrap();
    }
    assert!(drawn >= 200, "{drawn}");
    assert!(worst.0 < 1.0, "{worst:?}");
}
