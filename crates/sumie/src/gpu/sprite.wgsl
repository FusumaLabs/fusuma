// A sprite: a box of the atlas put on the target at a place, multiplied by a tint; or a box of one colour.
struct Size { size: vec2<f32>, pad: vec2<f32> };
@group(0) @binding(0) var<uniform> u: Size;
@group(0) @binding(1) var atlas: texture_2d<f32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    // Where it goes (x, y, w, h); where it comes from (x, y, and 1 for a colour); the tint, premultiplied.
    @location(0) @interpolate(flat) dst: vec4<f32>,
    @location(1) @interpolate(flat) src: vec4<f32>,
    @location(2) @interpolate(flat) tint: vec4<f32>,
};

@vertex fn vs(
    @builtin(vertex_index) i: u32,
    @location(0) dst: vec4<f32>,
    @location(1) src: vec4<f32>,
    @location(2) tint: vec4<f32>,
) -> Out {
    // The four corners of a strip: (0, 0), (1, 0), (0, 1), (1, 1).
    let corner = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u));
    let p = dst.xy + corner * dst.zw;
    let clip = vec2<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0);
    return Out(vec4<f32>(clip, 0.0, 1.0), dst, src, tint);
}

@fragment fn fs(v: Out) -> @location(0) vec4<f32> {
    if v.src.z > 0.5 {
        return v.tint;
    }
    // Pixel for pixel: the pixel's corner, moved from the place to the atlas.
    let at = vec2<i32>(floor(v.src.xy + v.pos.xy - v.dst.xy));
    return textureLoad(atlas, at, 0) * v.tint;
}
