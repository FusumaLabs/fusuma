// The end of a layer: each pixel of its area the mix of what was under the group (`kept`) and what the group left
// (`now`), `k.x`/255 of the way to the latter, in the blend mode `k.y` (0 normal, then multiply, screen, overlay,
// darken, lighten), channel by channel and rounded as the CPU engine does (`Embedded::pop_layer`, `mix_back`).
struct Area { area: vec4<f32>, size: vec4<f32>, k: vec4<u32> };
@group(0) @binding(0) var<uniform> u: Area;
@group(0) @binding(1) var kept: texture_2d<f32>;
@group(0) @binding(2) var now: texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u));
    let p = u.area.xy + corner * u.area.zw;
    return vec4<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0, 0.0, 1.0);
}

// `t / 255` to the nearest, for `t` with the 128 that rounds added (`cpu/pixel.rs`).
fn div255(t: vec4<u32>) -> vec4<u32> {
    return (t + (t >> vec4<u32>(8u))) >> vec4<u32>(8u);
}

// `src` (premultiplied) over `dst` at `a`/255 (`Rgba8::mix`).
fn over(dst: vec4<u32>, src: vec4<u32>, a: u32) -> vec4<u32> {
    let keep = 255u - div255(vec4<u32>(src.a * a + 128u)).x;
    return min(div255(src * a + dst * keep + vec4<u32>(128u)), vec4<u32>(255u));
}

// One blend mode, channel by channel, of the source `s` over the backdrop `b` (`BlendMode::mix`).
fn blend(m: u32, b: vec4<u32>, s: vec4<u32>) -> vec4<u32> {
    let p = (b * s + vec4<u32>(127u)) / 255u;
    var r = s;
    switch m {
        case 1u: { r = p; }
        case 2u: { r = b + s - p; }
        case 3u: {
            let low = (2u * b * s + vec4<u32>(127u)) / 255u;
            let high = vec4<u32>(255u) - (2u * (vec4<u32>(255u) - b) * (vec4<u32>(255u) - s) + vec4<u32>(127u)) / 255u;
            r = select(high, low, b < vec4<u32>(128u));
        }
        case 4u: { r = min(b, s); }
        case 5u: { r = max(b, s); }
        default: {}
    }
    // No mode goes past 255: screen is at most the larger of the two, overlay its complement's twin.
    return r;
}

@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(floor(pos.xy - u.area.xy));
    let b = vec4<u32>(round(textureLoad(kept, at, 0) * 255.0));
    let g = vec4<u32>(round(textureLoad(now, at, 0) * 255.0));
    let k = u.k.x;
    if u.k.y == 0u {
        return vec4<f32>((b * (255u - k) + g * k + 127u) / 255u) / 255.0;
    }
    // A pixel the group left as it was stays; another is the mode's mix, faded, put over what the group drew.
    if all(b == g) {
        return vec4<f32>(b) / 255.0;
    }
    return vec4<f32>(over(g, over(b, blend(u.k.y, b, g), k), 255u)) / 255.0;
}
