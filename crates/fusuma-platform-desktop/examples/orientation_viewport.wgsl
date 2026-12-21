// A camera-oriented coordinate diagram, not a 3D scene renderer.
struct Camera {
    right: vec4<f32>,
    up: vec4<f32>,
    params: vec4<f32>, // width, height, zoom, unused
};
@group(0) @binding(0) var<uniform> camera: Camera;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(p[i], 0.0, 1.0);
}

fn project(p: vec3<f32>) -> vec2<f32> {
    return vec2(dot(p, camera.right.xyz), dot(p, camera.up.xyz)) * 0.65 * camera.params.z;
}
fn line_distance(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let d = b - a;
    let t = clamp(dot(p - a, d) / max(dot(d, d), 0.00001), 0.0, 1.0);
    return length(p - a - t * d);
}
@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = camera.params.xy;
    let p = vec2((position.x - size.x * 0.5) / size.y, (size.y * 0.5 - position.y) / size.y) * 2.0;
    var color = vec3<f32>(0.075, 0.10, 0.15);
    let x = project(vec3(1.0, 0.0, 0.0));
    let y = project(vec3(0.0, 1.0, 0.0));
    let z = project(vec3(0.0, 0.0, 1.0));
    if line_distance(p, -x, x) < 0.012 { color = vec3(0.82, 0.25, 0.26); }
    if line_distance(p, -y, y) < 0.012 { color = vec3(0.25, 0.72, 0.42); }
    if line_distance(p, -z, z) < 0.012 { color = vec3(0.30, 0.55, 0.91); }
    if length(p - x) < 0.055 { color = vec3(1.0, 0.36, 0.36); }
    if length(p - y) < 0.055 { color = vec3(0.36, 0.95, 0.53); }
    if length(p - z) < 0.055 { color = vec3(0.45, 0.72, 1.0); }
    if length(p) < 0.03 { color = vec3(0.9, 0.93, 1.0); }
    return vec4(color, 1.0);
}
