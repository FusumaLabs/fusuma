// A quad: a rounded box, or the ring between two (a border), in one colour or in a gradient's colours, worked out
// pixel by pixel with the CPU engine's integer coverage (`raster/cover.rs`), so both draw the same picture.
struct Size { size: vec2<f32>, pad: vec2<f32> };
@group(0) @binding(0) var<uniform> u: Size;
@group(0) @binding(1) var atlas: texture_2d<f32>;
// Coverage the CPU worked out (of paths and glyphs), a byte a pixel, box after box, four to a word.
@group(0) @binding(4) var<storage, read> masks: array<u32>;
// The clips by a mask, each at its place in its layer.
@group(0) @binding(5) var clip_masks: texture_2d_array<f32>;
// A texture from outside, lent by id (a pixel of nothing for every other draw).
@group(0) @binding(6) var outside: texture_2d<f32>;
// The colours of the shaders drawn on the GPU, a word a pixel, straight `0xAARRGGBB` (`shade.rs`).
@group(0) @binding(7) var<storage, read> shaded: array<u32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    // The outer box and the hole (x0, y0, x1, y1, device pixels), their radii in 1/256 px (the hole's below 0 when
    // there is none), the kind of paint and of coverage (1 for a mask, whose box is `outer` and whose bytes start at
    // `inner.x`, rows `inner.y` apart), and the paint: a colour, a row of the atlas holding a gradient's colours, a
    // gradient's table and steps, or a picture.
    @location(0) @interpolate(flat) outer: vec4<i32>,
    @location(1) @interpolate(flat) inner: vec4<i32>,
    @location(2) @interpolate(flat) rads: vec4<i32>,
    @location(3) @interpolate(flat) paint: vec4<u32>,
    // Up to two rounded clips (x0, y0, x1, y1), their radii (below 0 for none), and how many clips by a mask.
    @location(4) @interpolate(flat) clip0: vec4<i32>,
    @location(5) @interpolate(flat) clip1: vec4<i32>,
    @location(6) @interpolate(flat) clip_rads: vec4<i32>,
};

fn quad_vertex(
    i: u32, area: vec4<i32>, outer: vec4<i32>, inner: vec4<i32>, rads: vec4<i32>,
    paint: vec4<u32>, clip0: vec4<i32>, clip1: vec4<i32>, clip_rads: vec4<i32>,
) -> Out {
    // The four corners of the part that shows: (x0, y0), (x1, y0), (x0, y1), (x1, y1).
    let corner = vec2<u32>(i & 1u, (i >> 1u) & 1u);
    let p = vec2<f32>(f32(select(area.x, area.z, corner.x == 1u)), f32(select(area.y, area.w, corner.y == 1u)));
    let clip = vec2<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0);
    return Out(vec4<f32>(clip, 0.0, 1.0), outer, inner, rads, paint, clip0, clip1, clip_rads);
}

@vertex fn vs(
    @builtin(vertex_index) i: u32,
    @location(0) area: vec4<i32>, @location(1) outer: vec4<i32>,
    @location(2) inner: vec4<i32>, @location(3) rads: vec4<i32>,
    @location(4) paint: vec4<u32>, @location(5) clip0: vec4<i32>,
    @location(6) clip1: vec4<i32>, @location(7) clip_rads: vec4<i32>,
) -> Out {
    return quad_vertex(i, area, outer, inner, rads, paint, clip0, clip1, clip_rads);
}

// Compact path quads reconstruct exactly the inputs of the regular vertex shader. `data` holds colour,
// byte address, stride and coverage kind. `tail` holds clip radii, mask depth and unused padding.
@vertex fn vs_path(
    @builtin(vertex_index) i: u32,
    @location(0) area: vec4<i32>,
    @location(1) data: vec4<u32>,
    @location(2) clip0: vec4<i32>,
    @location(3) clip1: vec4<i32>,
    @location(4) tail: vec4<i32>,
) -> Out {
    return quad_vertex(i, area, area, vec4<i32>(bitcast<i32>(data.y), bitcast<i32>(data.z), 0, 0),
              vec4<i32>(0, -1, 0, i32(data.w)), vec4<u32>(data.x, 0u, 0u, 0u),
              clip0, clip1, tail);
}

// A square as low and high 32-bit words. Inputs are at most sqrt(2) * MOST_RAD (under 2^23).
fn square_wide(n: u32) -> vec2<u32> {
    let lo = n & 65535u;
    let hi = n >> 16u;
    let cross = 2u * hi * lo;
    let low0 = lo * lo;
    let low = low0 + (cross << 16u);
    return vec2<u32>(low, hi * hi + (cross >> 16u) + select(0u, 1u, low < low0));
}

fn wide_le(a: vec2<u32>, b: vec2<u32>) -> bool {
    return a.y < b.y || (a.y == b.y && a.x <= b.x);
}

// The whole square root of `dx² + dy²`, corrected against the exact integer sum.
fn root(dx: i32, dy: i32) -> i32 {
    if max(dx, dy) > 46340 {
        let fx = f32(dx);
        let fy = f32(dy);
        var r = u32(sqrt(fx * fx + fy * fy));
        let a = square_wide(u32(dx));
        let b = square_wide(u32(dy));
        let low = a.x + b.x;
        let n = vec2<u32>(low, a.y + b.y + select(0u, 1u, low < a.x));
        while !wide_le(square_wide(r), n) {
            r -= 1u;
        }
        while wide_le(square_wide(r + 1u), n) {
            r += 1u;
        }
        return i32(r);
    }
    let n = u32(dx * dx) + u32(dy * dy);
    var r = u32(sqrt(f32(n)));
    // The float root is off by one at most: brought to the largest whose square is not past `n`. (Every distance a
    // box or a disc gives, a whole or a half pixel off the grid, was tried: the root is never one short there, so the
    // second correction is a guard no test reaches.)
    if r * r > n {
        r = r - 1u;
    }
    if (r + 1u) * (r + 1u) <= n {
        r = r + 1u;
    }
    return i32(r);
}

// The share of pixel (x, y) inside the box `r` with corners of `rad` (1/256 px), 0 to 255: `RoundRect::coverage`.
fn cover(r: vec4<i32>, rad: i32, x: i32, y: i32) -> i32 {
    if x < r.x || x >= r.z || y < r.y || y >= r.w {
        return 0;
    }
    let px = x * 256 + 128;
    let py = y * 256 + 128;
    let dx = max(max(r.x * 256 + rad - px, px - (r.z * 256 - rad)), 0);
    let dy = max(max(r.y * 256 + rad - py, py - (r.w * 256 - rad)), 0);
    if dx == 0 || dy == 0 {
        return 255;
    }
    let c = clamp(rad + 128 - root(dx, dy), 0, 256);
    return (c * 255 + 128) / 256;
}

// Pixel `at` (a word) of a picture in the masks' buffer, straight `[r, g, b, a]`.
fn texel(at: u32) -> vec4<u32> {
    let p = masks[at];
    return vec4<u32>(p & 255u, (p >> 8u) & 255u, (p >> 16u) & 255u, p >> 24u);
}

// Pixel (px, py) of the picture: from the texture from outside when the paint says so (its 8-bit channels exact),
// else from the masks' buffer, its rows `paint.z` wide from word `paint.x`.
fn pixel(v: Out, px: u32, py: u32) -> vec4<u32> {
    if (v.paint.w & 2u) != 0u {
        return vec4<u32>(round(textureLoad(outside, vec2<u32>(px, py), 0) * 255.0));
    }
    return texel(v.paint.x + py * v.paint.z + px);
}

// Bicubic, as `sample::sample`: the column's four pixels from word `col`, their weights (65536ths, signed) after them,
// the same for the row. The CPU sums `wx × wy × p` in 64 bits; here each row's `Σ wx × p` (below 2^25) is split at bit
// 14, so `wy` times either part stays inside 31 bits, and the sum is kept as `hi × 2^14 + lo` with `lo` in [0, 2^14):
// the same whole number. `(sum + 2^31) >> 32` is then `(hi + 2^17) >> 18`.
fn cubic(v: Out, col: u32, row: u32) -> vec4<u32> {
    var hi = vec4<i32>(0);
    var lo = vec4<i32>(0);
    for (var j = 0u; j < 4u; j++) {
        let py = masks[row + j];
        let wy = bitcast<i32>(masks[row + 4u + j]);
        var across = vec4<i32>(0);
        for (var i = 0u; i < 4u; i++) {
            let p = pixel(v, masks[col + i], py);
            // Premultiplied as `premultiplied` does.
            let pm = vec4<i32>(vec4<u32>((p.rgb * p.a + 127u) / 255u, p.a));
            across += bitcast<i32>(masks[col + 4u + i]) * pm;
        }
        lo += wy * (across & vec4<i32>(16383));
        hi += wy * (across >> vec4<u32>(14u));
        hi += lo >> vec4<u32>(14u);
        lo = lo & vec4<i32>(16383);
    }
    // The cubic can overshoot: each colour stays within the alpha.
    let ch = vec4<u32>(clamp((hi + vec4<i32>(131072)) >> vec4<u32>(18u), vec4<i32>(0), vec4<i32>(255)));
    // At alpha 0 the division is by 0 (its dividend, defined), and the pixel is not drawn.
    let a = ch.a;
    return vec4<u32>((min(ch.rgb, vec3<u32>(a)) * 255u + a / 2u) / a, a);
}

// A picture's colour at (x, y), as the CPU engine samples it (`cpu/sample.rs`): the columns' and rows' places after its
// pixels, two words each (eight bicubic); nearest the first word, bilinear the two pixels and the share in 256ths of
// the way to the second. Bilinear colours are weighted by their alpha; the sums stay below `255 × 65536 × 255`, inside
// 32 bits.
fn picture(v: Out, x: i32, y: i32) -> vec4<u32> {
    let w = u32(v.outer.z - v.outer.x);
    let s = select(2u, 8u, (v.paint.w & 4u) != 0u);
    let col = v.paint.y + s * u32(x - v.outer.x);
    let row = v.paint.y + s * w + s * u32(y - v.outer.y);
    if s == 8u {
        return cubic(v, col, row);
    }
    if (v.paint.w & 1u) == 0u {
        return pixel(v, masks[col], masks[row]);
    }
    let xs = vec2<u32>(masks[col], masks[col + 1u] & 0xffffffu);
    let ys = vec2<u32>(masks[row], masks[row + 1u] & 0xffffffu);
    let fx = masks[col + 1u] >> 24u;
    let fy = masks[row + 1u] >> 24u;
    let wxs = vec2<u32>(256u - fx, fx);
    let wys = vec2<u32>(256u - fy, fy);
    var sum = vec3<u32>(0u);
    var weight = 0u;
    for (var j = 0u; j < 2u; j++) {
        for (var i = 0u; i < 2u; i++) {
            let p = pixel(v, xs[i], ys[j]);
            let wa = wys[j] * wxs[i] * p.a;
            sum += wa * p.rgb;
            weight += wa;
        }
    }
    // No weight: the sums are 0 too, and an unsigned division by 0 is defined (its dividend), so this is clear.
    return vec4<u32>((sum + weight / 2u) / weight, (weight + 32768u) >> 16u);
}

@fragment fn fs(v: Out) -> @location(0) vec4<f32> {
    let x = i32(floor(v.pos.x));
    let y = i32(floor(v.pos.y));
    var cov: i32;
    if v.rads.w == 1 {
        let at = u32(v.inner.x) + u32(y - v.outer.y) * u32(v.inner.y) + u32(x - v.outer.x);
        cov = i32((masks[at >> 2u] >> ((at & 3u) * 8u)) & 255u);
    } else {
        cov = cover(v.outer, v.rads.x, x, y);
        if v.rads.y >= 0 {
            cov = max(cov - cover(v.inner, v.rads.y, x, y), 0);
        }
    }
    // The colour, straight, each channel 0 to 255.
    var c: vec4<u32>;
    switch v.rads.z {
        case 1: {
            // Down the box: a column of the atlas from its first row that shows.
            let at = vec2<i32>(i32(v.paint.x), i32(v.paint.y) + y - i32(v.paint.z));
            c = vec4<u32>(round(textureLoad(atlas, at, 0) * 255.0));
        }
        case 2: {
            // Across the box: a row of the atlas from its first column that shows.
            let at = vec2<i32>(i32(v.paint.x) + x - i32(v.paint.z), i32(v.paint.y));
            c = vec4<u32>(round(textureLoad(atlas, at, 0) * 255.0));
        }
        case 3: {
            c = picture(v, x, y);
        }
        case 4: {
            // A table of 256 colours, straight `0xAARRGGBB`, and each pixel's step in it, a byte a pixel (the
            // place is wrapped so that adding `y × w + x` brings it to the first).
            let at = v.paint.y + u32(y) * v.paint.z + u32(x);
            let p = masks[v.paint.x + ((masks[at >> 2u] >> ((at & 3u) * 8u)) & 255u)];
            c = vec4<u32>((p >> 16u) & 255u, (p >> 8u) & 255u, p & 255u, p >> 24u);
        }
        case 5: {
            // A colour glyph: a word a pixel from `paint.y`, rows `paint.z` apart, its coverage as its alpha.
            let p = masks[v.paint.y + u32(y - v.outer.y) * v.paint.z + u32(x - v.outer.x)];
            c = vec4<u32>((p >> 16u) & 255u, (p >> 8u) & 255u, p & 255u, p >> 24u);
        }
        case 6: {
            // A shader's colours: a word a pixel, rows `paint.z` apart, the outer box's corner at `paint.y`.
            let p = shaded[v.paint.y + u32(y - v.outer.y) * v.paint.z + u32(x - v.outer.x)];
            c = vec4<u32>((p >> 16u) & 255u, (p >> 8u) & 255u, p & 255u, p >> 24u);
        }
        default: {
            let p = v.paint.x;
            c = vec4<u32>((p >> 16u) & 255u, (p >> 8u) & 255u, p & 255u, p >> 24u);
        }
    }
    // Mixed in as the CPU engine mixes: the opaque colour at `coverage × alpha / 255` (rounded down), which the
    // blending puts on as `src × a + dst × (255 - a)`, to the nearest.
    var a = u32(cov) * c.a / 255u;
    // Then what the clips take, the masks first and the rounded ones after, each rounded: `clip_cover` and
    // `mask_alpha`. (255 first: the first clip is its own coverage, and no clip takes nothing.)
    var k = 255u;
    for (var i = 0; i < v.clip_rads.z; i++) {
        let m = u32(round(textureLoad(clip_masks, vec2<i32>(x, y), i, 0).r * 255.0));
        k = (k * m + 127u) / 255u;
    }
    if v.clip_rads.x >= 0 {
        k = (k * u32(cover(v.clip0, v.clip_rads.x, x, y)) + 127u) / 255u;
    }
    if v.clip_rads.y >= 0 {
        k = (k * u32(cover(v.clip1, v.clip_rads.y, x, y)) + 127u) / 255u;
    }
    a = (a * k + 127u) / 255u;
    if a == 0u {
        discard;
    }
    return vec4<f32>(vec3<f32>(c.rgb * a) / 65025.0, f32(a) / 255.0);
}
