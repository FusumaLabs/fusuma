//! Shaders: a function from a pixel of a box to a colour.
//!
//! A [`Shader`] is plain Rust, so it runs on every backend, the integer one on a microcontroller included, with no allocator
//! and no GPU. [`Renderer::draw_shader`](crate::Renderer::draw_shader) calls it for each pixel of a box (under the clip, with round
//! corners) and puts the colours it returns on the picture, blended where the colour has alpha. What a shader may read is its
//! place in the box, the size of the box and [`Uniforms`]: the time and a few numbers the caller sets.
//!
//! A closure `Fn(u32, u32, &ShaderCx) -> Color` is a shader. A shader may also give its GPU side, the same function in WGSL
//! ([`Shader::wgsl`]) or as a compute kernel ([`Shader::kernel`]): a backend with a GPU runs that instead, and every
//! other backend the Rust.

use crate::{Color, Point, Rect};

/// How many numbers a shader is given besides the time.
pub const PARAMS: usize = 4;

/// The most pixels the default [`Renderer::draw_shader`](crate::Renderer::draw_shader) goes through (it does not know the clip). A
/// backend that knows its clip, like sumie on a chip, has no such limit.
pub const MAX_AREA: u64 = 1 << 22;

/// What the caller gives a shader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uniforms {
    /// Time in milliseconds (an animation keeps its own clock and passes it here).
    pub time_ms: u32,
    /// Numbers the shader means what it likes by (a colour, an amount, a seed).
    pub params: [i32; PARAMS],
}

impl Uniforms {
    /// At `time_ms`, with no parameters.
    #[must_use]
    pub const fn at(time_ms: u32) -> Self {
        Self {
            time_ms,
            params: [0; PARAMS],
        }
    }

    /// With parameter `index` set (an index past the last is ignored).
    #[must_use]
    pub const fn param(mut self, index: usize, value: i32) -> Self {
        if index < PARAMS {
            self.params[index] = value;
        }
        self
    }
}

/// What a shader sees of the box it fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderCx {
    /// Width of the box in pixels.
    pub w: u32,
    /// Height of the box in pixels.
    pub h: u32,
    /// Time in milliseconds.
    pub time_ms: u32,
    /// The caller's numbers.
    pub params: [i32; PARAMS],
}

impl ShaderCx {
    /// The frame of a box `w` by `h`.
    #[must_use]
    pub const fn new(w: u32, h: u32, uniforms: &Uniforms) -> Self {
        Self {
            w,
            h,
            time_ms: uniforms.time_ms,
            params: uniforms.params,
        }
    }
}

/// A shader's GPU side: a WGSL module and the name of a function in it that is the shader,
///
/// ```wgsl
/// fn name(x: u32, y: u32, cx: ShaderCx) -> vec4<u32>
/// ```
///
/// returning the colour straight, each of `r`, `g`, `b` and `a` from 0 to 255 (more is 255). `ShaderCx` is given to the
/// module; it must not declare it, nor anything whose name starts with `sumie_`:
///
/// ```wgsl
/// struct ShaderCx { w: u32, h: u32, time_ms: u32, params: vec4<i32> }
/// ```
///
/// It has to give the colours [`Shader::shade`] gives, or the picture depends on the backend: integer arithmetic gives
/// the same on both, floating point as far as the two agree. A module is compiled once for each function used from it,
/// and a backend that cannot compile it draws the Rust.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wgsl {
    /// The WGSL source.
    pub module: &'static str,
    /// The name of the shader's function in it.
    pub function: &'static str,
}

/// A shader's GPU side as a compute kernel that draws its whole box at once (a rust-gpu library's kernels are these): an entry
/// point of a WGSL module, run in groups of 8 by 8 threads over the box, `w` by `h` ([`ShaderCx`]), with group 0 bound
/// as
///
/// ```wgsl
/// @group(0) @binding(0) var<storage> params: Params;                 // `Kernel::params`, 128 bytes
/// @group(0) @binding(1) var<storage> source: array<vec4<f32>>;       // nothing (a post effect's picture)
/// @group(0) @binding(2) var<storage, read_write> colours: array<vec4<f32>>;
/// @group(0) @binding(3) var<storage, read_write> packed: array<u32>; // nothing
/// ```
///
/// It writes the colour of pixel `(x, y)` to `colours[y * w + x]`, straight, each channel from 0 to 1, and nothing past
/// `w * h`; a channel `v` becomes `(clamp(v, 0, 1) * 255 + 0.5)` truncated, so a Rust side that rounds so gives the
/// same picture as far as the two compute the same floats. The module is compiled once however many entry points
/// are drawn from it, each entry point's pipeline the first time it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kernel {
    /// The WGSL source.
    pub module: &'static str,
    /// The name of the entry point.
    pub entry: &'static str,
    /// What binding 0 holds, as words.
    pub params: [u32; 32],
}

/// A colour for every pixel of a box. `x` and `y` count from the top left corner of the box.
pub trait Shader {
    /// The colour of the pixel at `x`, `y` (0 to `frame.w` and `frame.h`, exclusive).
    fn shade(&self, x: u32, y: u32, frame: &ShaderCx) -> Color;

    /// The colours of `out.len()` pixels of a row, from `x`. A shader that is cheaper by the row (a gradient, a pattern that repeats)
    /// overrides it.
    fn shade_row(&self, x: u32, y: u32, frame: &ShaderCx, out: &mut [Color]) {
        for (i, c) in out.iter_mut().enumerate() {
            *c = self.shade(x.saturating_add(i as u32), y, frame);
        }
    }

    /// The same shader in WGSL, for a backend with a GPU ([`Wgsl`]); `None` (the default) when it has none.
    fn wgsl(&self) -> Option<Wgsl> {
        None
    }

    /// The same shader as a compute kernel drawing its box `frame` describes ([`Kernel`]), for a backend with a GPU
    /// when it has no [`Shader::wgsl`]; `None` (the default) when it has none.
    fn kernel(&self, frame: &ShaderCx) -> Option<Kernel> {
        let _ = frame;
        None
    }
}

impl<F: Fn(u32, u32, &ShaderCx) -> Color> Shader for F {
    fn shade(&self, x: u32, y: u32, frame: &ShaderCx) -> Color {
        self(x, y, frame)
    }
}

/// How many pixels the default draws between two looks at the clip.
pub const CHUNK: usize = 64;

/// Draws `shader` over `rect` with fills of one pixel high: the default of [`Renderer::draw_shader`](crate::Renderer::draw_shader),
/// for a backend that has nothing quicker. A run of one colour is one fill.
///
/// # Errors
/// Returns the first error of `fill`.
pub fn paint_runs<E>(
    rect: Rect,
    shader: &dyn Shader,
    uniforms: &Uniforms,
    mut fill: impl FnMut(Rect, Color) -> Result<(), E>,
) -> Result<(), E> {
    // Over the area, or with an edge that is not a number any more: nothing (w and h are at most 2^22 here, so the casts are safe).
    if rect.is_empty()
        || u64::from(rect.w) * u64::from(rect.h) > MAX_AREA
        || rect.x.checked_add(rect.w as i32).is_none()
        || rect.y.checked_add(rect.h as i32).is_none()
    {
        return Ok(());
    }
    let frame = ShaderCx::new(rect.w, rect.h, uniforms);
    let mut colors = [Color::BLACK; CHUNK];
    for y in 0..rect.h {
        let mut x = 0;
        while x < rect.w {
            let n = (rect.w - x).min(CHUNK as u32) as usize;
            shader.shade_row(x, y, &frame, &mut colors[..n]);
            let mut i = 0;
            while i < n {
                let mut j = i + 1;
                while j < n && colors[j] == colors[i] {
                    j += 1;
                }
                let at = Point::new(rect.x + (x as usize + i) as i32, rect.y + y as i32);
                if colors[i].a > 0 {
                    fill(Rect::new(at.x, at.y, (j - i) as u32, 1), colors[i])?;
                }
                i = j;
            }
            x += n as u32;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_are_set_and_one_past_the_last_is_ignored() {
        let u = Uniforms::at(5)
            .param(0, 7)
            .param(PARAMS - 1, -2)
            .param(PARAMS, 99);
        assert_eq!(u.time_ms, 5);
        assert_eq!(u.params, [7, 0, 0, -2]);
        let f = ShaderCx::new(3, 4, &u);
        assert_eq!((f.w, f.h, f.time_ms, f.params), (3, 4, 5, u.params));
    }

    #[test]
    fn a_row_is_the_shader_pixel_by_pixel_from_where_it_starts() {
        let s = |x: u32, y: u32, _: &ShaderCx| Color::rgb(x as u8, y as u8, 0);
        let f = ShaderCx::new(10, 10, &Uniforms::default());
        let mut out = [Color::BLACK; 3];
        s.shade_row(4, 6, &f, &mut out);
        assert_eq!(
            out,
            [
                Color::rgb(4, 6, 0),
                Color::rgb(5, 6, 0),
                Color::rgb(6, 6, 0)
            ]
        );
        // At the end of the numbers it does not wrap.
        let mut end = [Color::BLACK; 2];
        s.shade_row(u32::MAX, 0, &f, &mut end);
        assert_eq!(end[1], s.shade(u32::MAX, 0, &f));
    }

    #[test]
    fn runs_of_one_colour_are_one_fill_and_clear_pixels_are_not_filled() {
        // Columns 0 to 4 red, 5 to 6 clear, 7 to 9 blue, and green to column 159, over three chunks of 64.
        let s = |x: u32, _: u32, _: &ShaderCx| match x {
            0..=4 => Color::rgb(255, 0, 0),
            5 | 6 => Color::TRANSPARENT,
            7..=9 => Color::rgb(0, 0, 255),
            _ => Color::rgb(0, 255, 0),
        };
        let mut fills = [(Rect::new(0, 0, 0, 0), Color::BLACK); 16];
        let mut n = 0;
        paint_runs(
            Rect::new(100, 50, 160, 1),
            &s,
            &Uniforms::default(),
            |r, c| {
                fills[n] = (r, c);
                n += 1;
                Ok::<(), ()>(())
            },
        )
        .unwrap();
        assert_eq!(n, 5, "{fills:?}");
        assert_eq!(fills[0], (Rect::new(100, 50, 5, 1), Color::rgb(255, 0, 0)));
        assert_eq!(fills[1], (Rect::new(107, 50, 3, 1), Color::rgb(0, 0, 255)));
        // The green run is cut where the row is cut into chunks, never joined across them.
        assert_eq!(fills[2].0, Rect::new(110, 50, 54, 1));
        assert_eq!(fills[3].0, Rect::new(164, 50, 64, 1));
        assert_eq!(fills[4].0, Rect::new(228, 50, 32, 1));
    }

    #[test]
    fn the_first_error_stops_the_drawing() {
        let s = |_: u32, y: u32, _: &ShaderCx| Color::rgb(y as u8 + 1, 0, 0);
        let mut calls = 0;
        let r = paint_runs(Rect::new(0, 0, 4, 9), &s, &Uniforms::default(), |_, _| {
            calls += 1;
            if calls == 3 { Err("full") } else { Ok(()) }
        });
        assert_eq!((r, calls), (Err("full"), 3));
    }

    #[test]
    fn a_box_at_the_end_of_the_numbers_is_nothing_and_not_an_overflow() {
        let s = |_: u32, _: u32, _: &ShaderCx| Color::WHITE;
        for rect in [
            Rect::new(i32::MAX - 3, 0, 9, 1),
            Rect::new(0, i32::MAX - 1, 1, 5),
            Rect::new(i32::MIN, i32::MIN, 40, 40),
        ] {
            let mut calls = 0;
            paint_runs(rect, &s, &Uniforms::default(), |_, _| {
                calls += 1;
                Ok::<(), ()>(())
            })
            .unwrap();
            // Only a box whose far edges fit draws.
            assert_eq!(
                calls > 0,
                rect.x.checked_add(rect.w as i32).is_some()
                    && rect.y.checked_add(rect.h as i32).is_some(),
                "{rect:?}"
            );
        }
    }
}
