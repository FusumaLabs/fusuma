//! Separate-process ENG-04 parse, reused execution and parse-plus-execution workloads.
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Rect, Renderer, Shader, ShaderCx, TextShader, Uniforms};
use std::{hint::black_box, time::Instant};
use sumie::{Embedded, Frame};

const SOURCE: &str = "x*255/w, y*255/h, 128 + sin(x*2 + t/8) / 2";
const WARM: usize = 4;

#[test]
#[ignore = "manual process-isolated microbenchmark; not frame latency"]
fn shader_parse_execution() {
    let mode = std::env::var("SHADER_MODE").unwrap();
    assert!(matches!(mode.as_str(), "parse" | "reuse" | "parse-draw"));
    let batch: usize = std::env::var("SHADER_BATCH").unwrap().parse().unwrap();
    let samples: usize = std::env::var("SHADER_SAMPLES").unwrap().parse().unwrap();
    assert!((1..=1000).contains(&batch) && (20..=1000).contains(&samples));
    let uniforms = Uniforms::at(40);
    let shader = TextShader::parse(SOURCE).unwrap();
    let cx = ShaderCx::new(240, 120, &uniforms);
    assert_eq!(shader.shade(0, 0, &cx), Color::rgb(0, 0, 147));
    let mut screen = Embedded::new(Frame::new(240, 120, vec![0u16; 240 * 120]).unwrap());
    let rect = Rect::new(0, 0, 240, 120);
    let (mut parses, mut draws) = (0usize, 0usize);
    for i in 0..WARM + samples {
        let start = Instant::now();
        for _ in 0..batch {
            match mode.as_str() {
                "parse" => {
                    black_box(TextShader::parse(black_box(SOURCE)).unwrap());
                    parses += 1;
                }
                "reuse" => {
                    screen
                        .draw_shader(rect, 0, black_box(&shader), uniforms)
                        .unwrap();
                    draws += 1;
                }
                "parse-draw" => {
                    let parsed = TextShader::parse(black_box(SOURCE)).unwrap();
                    parses += 1;
                    screen
                        .draw_shader(rect, 0, black_box(&parsed), uniforms)
                        .unwrap();
                    draws += 1;
                }
                _ => unreachable!(),
            }
        }
        let elapsed = start.elapsed().as_nanos();
        if i >= WARM {
            println!("SHADER_SAMPLE sample={} elapsed_ns={elapsed}", i - WARM);
        }
    }
    // Draw once outside the timed interval even in parse-only mode. This is a
    // fixture/identity witness, not a timing sample or evidence of parse cost.
    screen.draw_shader(rect, 0, &shader, uniforms).unwrap();
    let checksum = screen
        .framebuffer()
        .pixels()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, &p| {
            (h ^ u64::from(p)).wrapping_mul(0x100_0000_01b3)
        });
    println!(
        "SHADER_META mode={mode} warm={WARM} batch={batch} samples={samples} parses={parses} draws={draws} checksum={checksum:016x}"
    );
}
