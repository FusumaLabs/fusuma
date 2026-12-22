#![cfg(feature = "gpu")]
#![allow(clippy::unwrap_used)]
//! Pixel-area rules through the real custom-widget canvas and both Sumie backends.

use fusuma::render::{Color, Point, Probe, Rect, Renderer, Size};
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
