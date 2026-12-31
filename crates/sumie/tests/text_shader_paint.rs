//! Production CPU paint for the clipped, nonzero-origin TextShader fixture.
//!
//! This exercises Sumie's CPU renderer, not its GPU fallback or native WGSL route.
#![allow(clippy::unwrap_used)]

use fusuma_render::shader_text::lowering::{Domain, Program};
use fusuma_render::{Color, Probe, Rect, Renderer, Shader, ShaderCx, TextShader, Uniforms};
use sumie::{Embedded, Frame32};

const BG: Color = Color::rgb(2, 3, 4);
const INSIDE: [Color; 24] = [
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    Color::rgb(13, 7, 6),
    Color::rgb(23, 7, 6),
    BG,
    BG,
    BG,
    BG,
    Color::rgb(13, 27, 6),
    Color::rgb(23, 27, 6),
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
];
const OUTSIDE: [Color; 24] = [
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    Color::rgb(17, 7, 6),
    Color::rgb(27, 7, 6),
    BG,
    BG,
    BG,
    BG,
    Color::rgb(17, 27, 6),
    Color::rgb(27, 27, 6),
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
];

#[test]
fn text_shader_cpu_paint_clips_and_uses_box_local_coordinates_outside_proof_domain() {
    let shader = TextShader::parse("x*10+p0,y*20+7,w+h,255").unwrap();
    let domain = Domain::new([
        (0, 3),
        (0, 1),
        (4, 4),
        (2, 2),
        (0, 0),
        (3, 3),
        (0, 0),
        (0, 0),
        (0, 0),
    ])
    .unwrap();
    let program = Program::new(shader, domain).unwrap();
    assert!(shader.wgsl().is_none());

    // Reuse the same CPU renderer to expose stale uniforms without conflating
    // the whole-frame proof check with a renderer dispatch decision.
    let mut renderer = Embedded::new(Frame32::new(6, 4, [0u32; 24]).unwrap());
    for (p0, expected, is_inside) in [(3, INSIDE, true), (7, OUTSIDE, false)] {
        let uniforms = Uniforms::at(0).param(0, p0);
        let cx = ShaderCx::new(4, 2, &uniforms);
        assert_eq!(program.contains_frame(&cx), is_inside);
        assert!(shader.kernel(&cx).is_none());

        renderer.clear(BG).unwrap();
        renderer.save().unwrap();
        renderer.clip(Rect::new(2, 1, 2, 2)).unwrap();
        renderer
            .draw_shader(Rect::new(1, 1, 4, 2), 0, &shader, uniforms)
            .unwrap();
        for (index, color) in expected.into_iter().enumerate() {
            let x = (index % 6) as i32;
            let y = (index / 6) as i32;
            assert_eq!(renderer.pixel(x, y), Some(color), "p0={p0}, ({x},{y})");
        }
        renderer.restore().unwrap();
    }
}
