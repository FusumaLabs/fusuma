// The end of a layer: each pixel of its area what was under the group (`kept`) and what the group left (`now`) put
// together as the CPU engine does, by the kind `k.z`:
// 0: `k.x`/255 of the way to the group, in the blend mode `k.y` (0 normal, then multiply, screen, overlay, darken,
//    lighten), as `Embedded::pop_layer` and `mix_back`;
// 1: by the Porter-Duff operator `k.w` (`Compose::apply`, in the order of its variants);
// 2: the group times the mask over the device box `at`, then over what was kept;
// 4: the group (blurred, for a blur) over the shadow in `mask` when `k.w` is 1 (a drop shadow), over what was kept;
// 5: the blurred backdrop in `mask` over what was kept, by the coverage of the clip in the group's alpha;
// 6: the backdrop through the colour matrix, interpolated by the clip coverage in the group's alpha;
// 3: the group through the colour matrix `m` (`filter::Matrix::apply`; the alpha kept, as every filter but opacity,
//    which is a faded layer, keeps it), then over what was kept.
// Only inside `put` (the clip, for a group drawn past it to be read): past it, what was kept.
struct Area {
    area: vec4<f32>, size: vec4<f32>, k: vec4<u32>, at: vec4<i32>, m: array<vec4<i32>, 3>, put: vec4<i32>,
};
@group(0) @binding(0) var<uniform> u: Area;
@group(0) @binding(1) var kept: texture_2d<f32>;
@group(0) @binding(2) var now: texture_2d<f32>;
@group(0) @binding(3) var mask: texture_2d<f32>;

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

// The group `s` and what was kept `d` by the operator `op`: `s * fa + d * fb`, the factors in 255ths.
fn compose(op: u32, s: vec4<u32>, d: vec4<u32>) -> vec4<u32> {
    let sa = s.a;
    let da = d.a;
    // Source over (3) is a plain layer and never comes here.
    var f = vec2<u32>(0u, 0u);
    switch op {
        case 1u: { f = vec2<u32>(255u, 0u); }
        case 2u: { f = vec2<u32>(0u, 255u); }
        case 4u: { f = vec2<u32>(255u - da, 255u); }
        case 5u: { f = vec2<u32>(da, 0u); }
        case 6u: { f = vec2<u32>(0u, sa); }
        case 7u: { f = vec2<u32>(255u - da, 0u); }
        case 8u: { f = vec2<u32>(0u, 255u - sa); }
        case 9u: { f = vec2<u32>(da, 255u - sa); }
        case 10u: { f = vec2<u32>(255u - da, sa); }
        case 11u: { f = vec2<u32>(255u - da, 255u - sa); }
        case 12u: { f = vec2<u32>(255u, 255u); }
        default: {}
    }
    // Plus may pass 255: the picture's format clamps it as `Compose::apply` does.
    return (s * f.x + d * f.y + vec4<u32>(127u)) / 255u;
}

// A premultiplied pixel through the colour matrix: its straight colours mapped, the alpha scaled, premultiplied again.
// A pixel with no alpha comes out clear: its colours are 0, so dividing them by 1 gives 0. A premultiplied colour is
// at most its alpha, so the straight one is at most 255. Unsigned divisions and no loop: Direct3D's older shader
// compiler (FXC) gave up on the signed ones in a loop that wrote a vector's parts by index.
fn colour(p: vec4<u32>) -> vec4<u32> {
    let c = vec3<i32>((p.rgb * 255u + vec3<u32>(p.a / 2u)) / max(p.a, 1u));
    let sum = vec3<i32>(dot(u.m[0].xyz, c), dot(u.m[1].xyz, c), dot(u.m[2].xyz, c))
        + vec3<i32>(u.m[0].w, u.m[1].w, u.m[2].w) + vec3<i32>(32768);
    let v = vec3<u32>(clamp(sum >> vec3<u32>(16u), vec3<i32>(0), vec3<i32>(255)));
    return vec4<u32>((v * p.a + vec3<u32>(127u)) / 255u, p.a);
}

@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(floor(pos.xy - u.area.xy));
    let b = vec4<u32>(round(textureLoad(kept, at, 0) * 255.0));
    let g = vec4<u32>(round(textureLoad(now, at, 0) * 255.0));
    let p = vec2<i32>(floor(pos.xy));
    if any(p < u.put.xy) || any(p >= u.put.xy + u.put.zw) {
        return vec4<f32>(b) / 255.0;
    }
    switch u.k.z {
        case 1u: { return vec4<f32>(compose(u.k.w, g, b)) / 255.0; }
        case 2u: {
            // The area is the mask's box cut by the clip: every pixel of it is in the box.
            let m = u32(round(textureLoad(mask, vec2<i32>(floor(pos.xy)) - u.at.xy, 0).r * 255.0));
            return vec4<f32>(over(b, (g * m + vec4<u32>(127u)) / 255u, 255u)) / 255.0;
        }
        case 3u: { return vec4<f32>(over(b, colour(g), 255u)) / 255.0; }
        case 4u: {
            var under = b;
            if u.k.w == 1u {
                under = over(b, vec4<u32>(round(textureLoad(mask, at, 0) * 255.0)), 255u);
            }
            return vec4<f32>(over(under, g, 255u)) / 255.0;
        }
        case 5u: {
            let blurred = vec4<u32>(round(textureLoad(mask, at, 0) * 255.0));
            return vec4<f32>(over(b, blurred, g.a)) / 255.0;
        }
        case 6u: {
            return vec4<f32>((b * (255u - g.a) + colour(b) * g.a + vec4<u32>(127u)) / 255u) / 255.0;
        }
        default: {}
    }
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
