// The end of a faded layer: each pixel of its area the mix of what was under the group (`kept`) and what the group
// left (`now`), `k`/255 of the way to the latter, channel by channel and rounded as the CPU engine does.
struct Area { area: vec4<f32>, size: vec4<f32>, k: vec4<u32> };
@group(0) @binding(0) var<uniform> u: Area;
@group(0) @binding(1) var kept: texture_2d<f32>;
@group(0) @binding(2) var now: texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u));
    let p = u.area.xy + corner * u.area.zw;
    return vec4<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0, 0.0, 1.0);
}

@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(floor(pos.xy - u.area.xy));
    let b = vec4<u32>(round(textureLoad(kept, at, 0) * 255.0));
    let g = vec4<u32>(round(textureLoad(now, at, 0) * 255.0));
    let k = u.k.x;
    return vec4<f32>((b * (255u - k) + g * k + 127u) / 255u) / 255.0;
}
