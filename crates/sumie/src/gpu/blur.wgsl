// One pass of a layer's blur over a `w` x `h` box at the corner of the scratch textures, as the CPU engine makes it
// (`cpu::box_blur`, `filter::apply`), by `kind`:
// 0: a box along the rows, each pixel the rounded mean of the `2 reach + 1` round it, the ends repeated past;
// 1: the same down the columns;
// 2: a drop shadow's start, the group's alpha moved by `shift` in the premultiplied colour `color` (its alpha times
//    255), before it is blurred.
struct Pass { size: vec4<f32>, kind: u32, reach: u32, w: u32, h: u32, shift: vec4<i32>, color: vec4<u32> };
@group(0) @binding(0) var<uniform> u: Pass;
@group(0) @binding(1) var source: texture_2d<f32>;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u));
    let p = corner * vec2<f32>(f32(u.w), f32(u.h));
    return vec4<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0, 0.0, 1.0);
}

fn texel(at: vec2<i32>) -> vec4<u32> {
    return vec4<u32>(round(textureLoad(source, at, 0) * 255.0));
}

@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(floor(pos.xy));
    if u.kind == 2u {
        // Outside the box (a negative one is a large unsigned number) the group is clear.
        let s = vec2<u32>(at - u.shift.xy);
        if any(s >= vec2<u32>(u.w, u.h)) {
            return vec4<f32>(0.0);
        }
        // Where the group is clear this is 0: the colour times 0, and less than one 255 x 255 rounded away.
        let a = texel(vec2<i32>(s)).a;
        return vec4<f32>((u.color * a + vec4<u32>(255u * 127u)) / (255u * 255u)) / 255.0;
    }
    let r = i32(u.reach);
    let along = select(vec2<i32>(1, 0), vec2<i32>(0, 1), u.kind == 1u);
    let last = select(i32(u.w), i32(u.h), u.kind == 1u) - 1;
    let here = select(at.x, at.y, u.kind == 1u);
    var sum = vec4<u32>(0u);
    for (var j = -r; j <= r; j++) {
        let k = clamp(here + j, 0, last);
        sum += texel(at + along * (k - here));
    }
    let window = u32(2 * r + 1);
    return vec4<f32>((sum + vec4<u32>(window / 2u)) / window) / 255.0;
}
