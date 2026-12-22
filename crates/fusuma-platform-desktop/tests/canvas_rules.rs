#![cfg(feature = "gpu")]
#![allow(clippy::unwrap_used)]
//! Pixel-area rules through the real custom-widget canvas and both Sumie backends.

use fusuma::render::{Affine, Color, Point, Probe, Rect, Renderer, Size};
use fusuma::{Canvas, MeasureCx, PaintCx, Style, Theme, Tree, Widget};

struct Rules;
static RULES: Rules = Rules;

impl Widget for Rules {
    type Props = ();
    type State = ();

    fn measure(&self, _: &MeasureCx<'_>, _: &(), _: &()) -> Size {
        Size::new(12, 12)
    }

    fn paint(&self, _: &PaintCx<'_, (), ()>, canvas: &mut dyn Canvas) {
        canvas.save();
        canvas.translate(2, 1);
        canvas.clip(Rect::new(1, 1, 6, 6));
        canvas.horizontal_rule(Point::new(0, 2), 10, 2, Color::rgb(255, 0, 0));
        canvas.vertical_rule(Point::new(4, 0), 10, 2, Color::rgb(0, 255, 0));
        // Both must be no-ops, rather than a one-pixel cap.
        canvas.horizontal_rule(Point::new(0, 0), 0, 4, Color::WHITE);
        canvas.vertical_rule(Point::new(0, 0), 4, 0, Color::WHITE);
        canvas.restore();
    }
}

// Independent caller-side construction of the requested half-open areas. The
// transformed device edges need not be integer aligned and retain renderer AA.
struct RuleAreas;
static RULE_AREAS: RuleAreas = RuleAreas;

impl Widget for RuleAreas {
    type Props = ();
    type State = ();

    fn measure(&self, _: &MeasureCx<'_>, _: &(), _: &()) -> Size {
        Size::new(12, 12)
    }

    fn paint(&self, _: &PaintCx<'_, (), ()>, canvas: &mut dyn Canvas) {
        canvas.save();
        canvas.translate(2, 1);
        canvas.clip(Rect::new(1, 1, 6, 6));
        canvas.fill_rect(Rect::new(0, 2, 10, 2), 0, Color::rgb(255, 0, 0));
        canvas.fill_rect(Rect::new(4, 0, 2, 10), 0, Color::rgb(0, 255, 0));
        canvas.restore();
    }
}

fn scaled_rule_matches_areas<R: Renderer + Probe>(r: &mut R, scale: f32, bounds: Rect)
where
    R::Error: core::fmt::Debug,
{
    // Layout independently of the transformed target, as a host would in
    // logical coordinates. Both widgets have the same box and paint order.
    let measure = fusuma::sumie::new(12, 12).unwrap();
    let mut rules = Tree::<4>::new();
    let root = rules.column(None, Style::new()).unwrap();
    rules.custom(Some(root), &RULES, (), Style::new()).unwrap();
    rules.update(&measure, &Theme::DARK, Rect::new(0, 0, 12, 12));
    let mut areas = Tree::<4>::new();
    let root = areas.column(None, Style::new()).unwrap();
    areas
        .custom(Some(root), &RULE_AREAS, (), Style::new())
        .unwrap();
    areas.update(&measure, &Theme::DARK, Rect::new(0, 0, 12, 12));

    r.clear(Color::BLACK).unwrap();
    r.save().unwrap();
    assert!(r.transform(Affine::scale(scale, scale)).unwrap());
    rules.paint(r, &Theme::DARK).unwrap();
    r.restore().unwrap();
    let actual: Vec<_> = (0..24)
        .flat_map(|y| (0..24).map(move |x| (x, y)))
        .map(|(x, y)| r.pixel(x, y).expect("target pixel"))
        .collect();

    r.clear(Color::BLACK).unwrap();
    r.save().unwrap();
    assert!(r.transform(Affine::scale(scale, scale)).unwrap());
    areas.paint(r, &Theme::DARK).unwrap();
    r.restore().unwrap();
    let mut red = 0;
    let mut green = 0;
    for y in 0..24 {
        for x in 0..24 {
            let got = actual[(y * 24 + x) as usize];
            assert_eq!(Some(got), r.pixel(x, y), "scale={scale} ({x},{y})");
            if !bounds.contains(Point::new(x, y)) {
                assert_eq!(got, Color::BLACK, "outside clip: scale={scale} ({x},{y})");
            }
            red += usize::from(got.r > got.g);
            green += usize::from(got.g > got.r);
        }
    }
    assert!(
        red > 0 && green > 0,
        "both rules must paint at scale={scale}"
    );
}

fn scaled_rules<R: Renderer + Probe>(r: &mut R)
where
    R::Error: core::fmt::Debug,
{
    // The logical canvas clip is [3,9) x [2,8). These are conservative
    // device-pixel enclosures, not a claim that fractional edges are snapped.
    for (scale, bounds) in [(1.25, Rect::new(3, 2, 9, 8)), (1.5, Rect::new(4, 3, 10, 9))] {
        scaled_rule_matches_areas(r, scale, bounds);
    }
}

#[test]
fn canvas_square_rules_preserve_fractional_scale_and_clip_cpu() {
    scaled_rules(&mut fusuma::sumie::new(24, 24).unwrap());
}

#[test]
fn canvas_square_rules_preserve_fractional_scale_and_clip_gpu() {
    let mut gpu = match fusuma::sumie::gpu::Gpu::new(24, 24) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("a GPU adapter is required: {error}")
        }
        Err(error) => {
            eprintln!("no GPU adapter; scaled rule parity not run: {error}");
            return;
        }
    };
    scaled_rules(&mut gpu);
}

#[test]
fn canvas_square_rules_match_cpu_and_gpu_with_translation_and_clip() {
    let mut gpu = match fusuma::sumie::gpu::Gpu::new(12, 12) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("a GPU adapter is required: {error}")
        }
        Err(error) => {
            eprintln!("no GPU adapter; rule parity not run: {error}");
            return;
        }
    };
    let mut cpu = fusuma::sumie::new(12, 12).unwrap();
    let mut tree = Tree::<4>::new();
    let root = tree.column(None, Style::new()).unwrap();
    tree.custom(Some(root), &RULES, (), Style::new()).unwrap();
    tree.update(&cpu, &Theme::DARK, Rect::new(0, 0, 12, 12));
    cpu.clear(Color::BLACK).unwrap();
    gpu.clear(Color::BLACK).unwrap();
    tree.paint(&mut cpu, &Theme::DARK).unwrap();
    tree.paint(&mut gpu, &Theme::DARK).unwrap();
    for y in 0..12 {
        for x in 0..12 {
            let expected = if (6..8).contains(&x) && (2..8).contains(&y) {
                Color::rgb(0, 255, 0)
            } else if (3..9).contains(&x) && (3..5).contains(&y) {
                Color::rgb(255, 0, 0)
            } else {
                Color::BLACK
            };
            assert_eq!(cpu.pixel(x, y), Some(expected), "CPU ({x},{y})");
            assert_eq!(gpu.pixel(x, y), Some(expected), "GPU ({x},{y})");
        }
    }
}
