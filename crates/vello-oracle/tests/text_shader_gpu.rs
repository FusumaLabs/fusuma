//! Test-only execution of the checked TextShader source emitter, not a renderer route.
#![cfg(feature = "gpu")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use fusuma_render::{
    Color, Shader, ShaderCx, TextShader,
    shader_text::lowering::{Domain, Program},
};
use sumie::gpu::{Gpu, wgpu};

#[derive(Clone, Copy)]
struct Input {
    x: u32,
    y: u32,
    cx: ShaderCx,
}

struct Fixture {
    wgsl: String,
    words: Vec<u32>,
    expected: Vec<[u32; 4]>,
}

fn fixture(expression: &str, ranges: [(i32, i32); 9], inputs: &[Input]) -> Fixture {
    assert!(!inputs.is_empty());
    let shader = TextShader::parse(expression).expect("valid text shader");
    assert!(
        shader.wgsl().is_none(),
        "the CPU fallback must remain the runtime route"
    );
    let program = Program::new(shader, Domain::new(ranges).expect("valid domain"))
        .expect("range-proven expression");
    let mut wgsl =
        String::from("struct ShaderCx { w: u32, h: u32, time_ms: u32, params: vec4<i32> }\n");
    program.write_wgsl(&mut wgsl).expect("source emission");
    // Values come from a GPU storage buffer, not source literals: the compiler cannot
    // constant-fold the shader's integer expressions from the test inputs.
    wgsl.push_str("@group(0) @binding(0) var<storage, read_write> output: array<vec4<u32>>;\n@group(0) @binding(1) var<storage, read> inputs: array<u32>;\n@compute @workgroup_size(1) fn main(@builtin(global_invocation_id) id: vec3<u32>) {\n  let i = id.x * 9u;\n  let cx = ShaderCx(inputs[i+2u], inputs[i+3u], inputs[i+4u], vec4<i32>(bitcast<i32>(inputs[i+5u]), bitcast<i32>(inputs[i+6u]), bitcast<i32>(inputs[i+7u]), bitcast<i32>(inputs[i+8u])));\n  output[id.x] = text_shader(inputs[i], inputs[i+1u], cx);\n}\n");
    let mut expected = Vec::new();
    let mut words = Vec::new();
    for input in inputs {
        assert!(program.contains(input.x, input.y, &input.cx));
        let c = input.cx;
        words.extend([input.x, input.y, c.w, c.h, c.time_ms]);
        words.extend(
            c.params
                .map(|value| u32::from_ne_bytes(value.to_ne_bytes())),
        );
        let Color { r, g, b, a } = shader.shade(input.x, input.y, &c);
        expected.push([u32::from(r), u32::from(g), u32::from(b), u32::from(a)]);
    }
    Fixture {
        wgsl,
        words,
        expected,
    }
}

fn input(x: u32, y: u32, w: u32, h: u32, time_ms: u32, params: [i32; 4]) -> Input {
    Input {
        x,
        y,
        cx: ShaderCx {
            w,
            h,
            time_ms,
            params,
        },
    }
}

fn cases() -> Vec<Fixture> {
    let mixed = fixture(
        "min(x+p0,255),max(y-p1,0),-(p2*2)+w-h,t+p3",
        [
            (0, 1000),
            (0, 1000),
            (0, 1024),
            (0, 1024),
            (0, 1000),
            (-300, 300),
            (-300, 300),
            (-300, 300),
            (-1000, 1000),
        ],
        &[
            input(0, 0, 0, 1024, 0, [-300, 300, 300, -1000]),
            input(1000, 1000, 1024, 0, 1000, [300, -300, -300, 1000]),
            input(255, 254, 200, 150, 128, [-1, -1, -20, -1]),
            input(256, 255, 151, 200, 0, [0, 1, 25, 255]),
            input(1, 1, 1, 1, 1, [0, 0, 0, 0]),
        ],
    );
    let extrema = fixture(
        "p0+1,p1-1,p2",
        [
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
            (i32::MAX - 1, i32::MAX - 1),
            (i32::MIN + 1, i32::MIN + 1),
            (-1, 256),
            (0, 0),
        ],
        &[
            input(0, 0, 0, 0, 0, [i32::MAX - 1, i32::MIN + 1, -1, 0]),
            input(0, 0, 0, 0, 0, [i32::MAX - 1, i32::MIN + 1, 255, 0]),
            input(0, 0, 0, 0, 0, [i32::MAX - 1, i32::MIN + 1, 256, 0]),
        ],
    );
    // Dynamic storage inputs prevent constant folding. Test all sign pairings,
    // including nonzero remainders and quotients truncated toward zero.
    let mut cases = vec![mixed, extrema];
    for (lo, hi) in [(1, 7), (-7, -1)] {
        let mut inputs = Vec::new();
        for a in -150..=150 {
            for b in lo..=hi {
                inputs.push(input(0, 0, 1, 1, 0, [a, b, 0, 0]));
            }
        }
        cases.push(fixture(
            "p0/p1+128,p0%p1+128,p0,255",
            [
                (0, 0),
                (0, 0),
                (1, 1),
                (1, 1),
                (0, 0),
                (-150, 150),
                (lo, hi),
                (0, 0),
                (0, 0),
            ],
            &inputs,
        ));
    }
    cases.push(fixture(
        "p0/65536%100+150,p0%255+255,p0/p1%200+50",
        [
            (0, 0),
            (0, 0),
            (1, 1),
            (1, 1),
            (0, 0),
            (i32::MIN, i32::MAX),
            (-3, -2),
            (0, 0),
            (0, 0),
        ],
        &[
            input(0, 0, 1, 1, 0, [i32::MIN, -2, 0, 0]),
            input(0, 0, 1, 1, 0, [i32::MIN, -3, 0, 0]),
            input(0, 0, 1, 1, 0, [i32::MAX, -2, 0, 0]),
            input(0, 0, 1, 1, 0, [i32::MAX, -3, 0, 0]),
        ],
    ));
    // Independent dynamic lower/upper bounds include reversed bounds, which
    // must use the CPU's lower-bound-wins semantics rather than WGSL clamp.
    let mut clamp_inputs = Vec::new();
    for value in -3..=3 {
        for lower in -3..=3 {
            for upper in -3..=3 {
                clamp_inputs.push(input(0, 0, 1, 1, 0, [value, lower, upper, 0]));
            }
        }
    }
    cases.push(fixture(
        "clamp(p0,p1,p2)+100,abs(p0)+10,clamp(abs(p0),p1,p2)+100",
        [
            (0, 0),
            (0, 0),
            (1, 1),
            (1, 1),
            (0, 0),
            (-3, 3),
            (-3, 3),
            (-3, 3),
            (0, 0),
        ],
        &clamp_inputs,
    ));
    cases.push(fixture(
        "abs(p0)-2147483500,clamp(p1,p2,p3)/10000000+150,abs(p1/10000000)",
        [
            (0, 0),
            (0, 0),
            (1, 1),
            (1, 1),
            (0, 0),
            (i32::MIN + 1, i32::MIN + 1),
            (i32::MIN, i32::MAX),
            (i32::MIN, i32::MAX),
            (i32::MIN, i32::MAX),
        ],
        &[
            input(0, 0, 1, 1, 0, [i32::MIN + 1, i32::MIN, i32::MAX, i32::MIN]),
            input(0, 0, 1, 1, 0, [i32::MIN + 1, i32::MAX, i32::MIN, i32::MAX]),
            input(0, 0, 1, 1, 0, [i32::MIN + 1, -1, 0, 255]),
        ],
    ));
    let mut ramp = Vec::new();
    for y in 0..16 {
        for x in 0..32 {
            ramp.push(input(x, y, 32, 16, 20, [0; 4]));
        }
    }
    cases.push(fixture(
        "x*255/w,y*255/h,t",
        [
            (0, 31),
            (0, 15),
            (32, 32),
            (16, 16),
            (20, 20),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
        ],
        &ramp,
    ));
    cases
}

#[test]
fn text_shader_fixtures_are_domain_checked_and_have_expected_cpu_edges() {
    let cases = cases();
    assert_eq!(
        cases[0].expected,
        [
            [0, 0, 0, 0],
            [255, 255, 255, 255],
            [254, 255, 90, 127],
            [255, 254, 0, 255],
            [1, 1, 0, 1]
        ]
    );
    assert_eq!(
        cases[1].expected,
        [[255, 0, 0, 255], [255, 0, 255, 255], [255, 0, 255, 255]]
    );
    assert!(
        cases
            .iter()
            .all(|case| case.wgsl.contains("fn text_shader") && case.wgsl.contains("inputs[i]"))
    );
    let shader = TextShader::parse("x,p0,0").expect("valid shader");
    let mut ranges = [(0, 0); 9];
    ranges[0] = (0, 5);
    ranges[5] = (-1, 1);
    let program =
        Program::new(shader, Domain::new(ranges).expect("valid domain")).expect("eligible");
    assert!(program.contains(5, 0, &input(0, 0, 0, 0, 0, [-1, 0, 0, 0]).cx));
    assert!(!program.contains(6, 0, &input(0, 0, 0, 0, 0, [-1, 0, 0, 0]).cx));
    assert!(!program.contains(0, 0, &input(0, 0, 0, 0, 0, [-2, 0, 0, 0]).cx));
}

#[test]
fn checked_text_shader_compute_matches_cpu_integer_channels() {
    let gpu = match Gpu::new(1, 1) {
        Ok(gpu) => gpu,
        Err(error) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => {
            panic!("GPU adapter required: {error}");
        }
        Err(error) => {
            eprintln!("no GPU adapter, skipped: {error}");
            return;
        }
    };
    let device = gpu.device();
    let queue = gpu.queue();
    eprintln!("checked text shader adapter: {:?}", device.adapter_info());
    for Fixture {
        wgsl,
        words,
        expected,
    } in cases()
    {
        let size = u64::try_from(expected.len() * 16).expect("small fixed fixture");
        let storage = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("checked text shader output"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let input_size = u64::try_from(words.len() * 4).expect("small fixed fixture");
        let input = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("checked text shader inputs"),
            size: input_size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: true,
        });
        {
            let mut mapped = input
                .slice(..)
                .get_mapped_range_mut()
                .expect("mapped input");
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            mapped.copy_from_slice(&bytes);
        }
        input.unmap();
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("checked text shader readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("checked text shader output layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(size),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(input_size),
                    },
                    count: None,
                },
            ],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("checked text shader output binding"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: storage.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: input.as_entire_binding(),
                },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("checked text shader compute module"),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("checked text shader compute layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("checked text shader compute pipeline"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("checked text shader compute"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("checked text shader"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(u32::try_from(expected.len()).expect("small fixture"), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&storage, 0, &readback, 0, size);
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                tx.send(result).expect("map receiver")
            });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("GPU completion");
        rx.recv().expect("map callback").expect("readback map");
        let mapped = readback.slice(..).get_mapped_range().expect("mapped bytes");
        let mut actual = Vec::new();
        let (pixels, remainder) = mapped.as_chunks::<16>();
        assert!(remainder.is_empty());
        for pixel in pixels {
            let mut channels = [0; 4];
            for (out, bytes) in channels.iter_mut().zip(pixel.as_chunks::<4>().0) {
                *out = u32::from_le_bytes(*bytes);
            }
            actual.push(channels);
        }
        assert_eq!(actual, expected, "exact integer output differs from CPU");
        drop(mapped);
        readback.unmap();
    }
}
