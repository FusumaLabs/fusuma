//! Checked, allocation-free WGSL emission for a restricted text-shader subset.
//!
//! This is an experimental source emitter, not a GPU execution route. The caller must
//! check [`crate::shader_text::lowering::Program::contains`] for **every** invocation, and use the CPU when it is false.
//! The generated function has no fallback and must not be used outside its domain. In
//! particular, proving one frame does not prove a later animation frame. A [`crate::Shader`]
//! still reports no WGSL for a [`TextShader`]; dynamic shader compilation and GPU parity
//! are not yet qualified.

use core::fmt::{self, Write};

use super::{MAX_OPS, Op, TextShader};
use crate::ShaderCx;

/// Inclusive ranges for x, y, w, h, time and the four signed parameters, in that order.
///
/// Bounds for x, y, w, h and time must also be non-negative. Values outside `i32`
/// are not representable: those pixels or frames must use the CPU implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Domain {
    ranges: [(i32, i32); 9],
}

impl Domain {
    /// Constructs a domain, rejecting inverted ranges and negative unsigned inputs.
    #[must_use]
    pub fn new(ranges: [(i32, i32); 9]) -> Option<Self> {
        if ranges
            .iter()
            .enumerate()
            .any(|(i, &(lo, hi))| lo > hi || (i < 5 && lo < 0))
        {
            return None;
        }
        Some(Self { ranges })
    }
}

/// Why a text expression cannot be emitted with the supplied domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ineligible {
    /// An operation is unsupported, or its divisor could be zero.
    Unsupported,
    /// An intermediate value could overflow `i32`, even if the final value is small.
    Overflow,
}

/// A shader together with its proved input domain.
///
/// Proof is conservative: correlations between inputs and between expression operands
/// are not assumed. It guarantees `i32` arithmetic agrees with the CPU's saturating
/// `i64` arithmetic for the accepted operations and values inside the domain.
#[derive(Clone, Copy, Debug)]
pub struct Program {
    shader: TextShader,
    domain: Domain,
}

fn bounds(op: Op, a: (i32, i32), b: (i32, i32)) -> Result<(i32, i32), Ineligible> {
    let (a0, a1, b0, b1) = (
        i64::from(a.0),
        i64::from(a.1),
        i64::from(b.0),
        i64::from(b.1),
    );
    let (lo, hi) = match op {
        Op::Neg => (-a1, -a0),
        Op::Abs => {
            let lo = if a0 <= 0 && a1 >= 0 {
                0
            } else {
                a0.abs().min(a1.abs())
            };
            (lo, a0.abs().max(a1.abs()))
        }
        Op::Add => (a0 + b0, a1 + b1),
        Op::Sub => (a0 - b1, a1 - b0),
        Op::Mul => {
            let v = [a0 * b0, a0 * b1, a1 * b0, a1 * b1];
            (
                v.into_iter().min().unwrap_or(0),
                v.into_iter().max().unwrap_or(0),
            )
        }
        Op::Div | Op::Rem => {
            // WGSL does not give the CPU's checked-divide-by-zero result. Also
            // exclude i32::MIN / -1 (and %) even though the CPU uses i64: the
            // WGSL operation cannot represent that quotient. Independent input
            // ranges deliberately do not assume correlations between operands.
            if b0 <= 0 && b1 >= 0 {
                return Err(Ineligible::Unsupported);
            }
            if a0 == i64::from(i32::MIN) && b0 <= -1 && b1 >= -1 {
                return Err(Ineligible::Overflow);
            }
            if op == Op::Div {
                // The divisor has one sign, so extrema occur at the corners.
                let v = [a0 / b0, a0 / b1, a1 / b0, a1 / b1];
                (
                    v.into_iter().min().unwrap_or(0),
                    v.into_iter().max().unwrap_or(0),
                )
            } else {
                // Remainder follows the dividend's sign and has magnitude less
                // than the divisor's. This conservative interval can include 0.
                let magnitude = a0.abs().max(a1.abs()).min(b0.abs().max(b1.abs()) - 1);
                (
                    if a0 < 0 { -magnitude } else { 0 },
                    if a1 > 0 { magnitude } else { 0 },
                )
            }
        }
        Op::Min => (a0.min(b0), a1.min(b1)),
        Op::Max => (a0.max(b0), a1.max(b1)),
        _ => return Err(Ineligible::Unsupported),
    };
    Ok((
        i32::try_from(lo).map_err(|_| Ineligible::Overflow)?,
        i32::try_from(hi).map_err(|_| Ineligible::Overflow)?,
    ))
}

impl Program {
    /// Checks every intermediate operation before constructing a program.
    ///
    /// Division and remainder are emitted only when the divisor cannot be zero
    /// and `i32::MIN` with `-1` is impossible throughout the domain. Absolute
    /// values must fit in `i32`. Clamp uses the CPU's lower-bound-wins rule,
    /// including when bounds are reversed. Otherwise
    /// use the CPU shader, which has defined `i64`/zero-divisor behavior.
    ///
    /// # Errors
    /// Returns [`Ineligible`] if any operation is unsupported or could overflow.
    pub fn new(shader: TextShader, domain: Domain) -> Result<Self, Ineligible> {
        for expr in &shader.channels[..shader.count] {
            let mut stack = [(0, 0); MAX_OPS];
            let mut depth = 0;
            for &op in &expr.ops[..expr.len] {
                let result = match op {
                    Op::Num(v) => (v, v),
                    Op::Var(i) => domain.ranges[usize::from(i)],
                    Op::Neg | Op::Abs => {
                        depth -= 1;
                        bounds(op, stack[depth], (0, 0))?
                    }
                    Op::Clamp => {
                        depth -= 3;
                        // CPU: max(a, b).min(max(c, b)), even if c < b.
                        let lower = bounds(Op::Max, stack[depth], stack[depth + 1])?;
                        let upper = bounds(Op::Max, stack[depth + 2], stack[depth + 1])?;
                        bounds(Op::Min, lower, upper)?
                    }
                    Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Min | Op::Max => {
                        depth -= 2;
                        bounds(op, stack[depth], stack[depth + 1])?
                    }
                    _ => return Err(Ineligible::Unsupported),
                };
                stack[depth] = result;
                depth += 1;
            }
        }
        Ok(Self { shader, domain })
    }

    /// Whether this pixel and frame satisfy the proof used for this program.
    #[must_use]
    pub fn contains(&self, x: u32, y: u32, cx: &ShaderCx) -> bool {
        let values = [
            i64::from(x),
            i64::from(y),
            i64::from(cx.w),
            i64::from(cx.h),
            i64::from(cx.time_ms),
            i64::from(cx.params[0]),
            i64::from(cx.params[1]),
            i64::from(cx.params[2]),
            i64::from(cx.params[3]),
        ];
        values
            .iter()
            .zip(self.domain.ranges)
            .all(|(&v, (lo, hi))| (i64::from(lo)..=i64::from(hi)).contains(&v))
    }

    /// Whether a nonempty whole box is inside this program's proved domain.
    ///
    /// This checks the coordinate extrema and all frame values, not just one
    /// pixel. The proof uses independent inclusive ranges, so the two corners
    /// cover every pixel in `0..cx.w` by `0..cx.h`. Empty boxes return `false`.
    /// Recheck for every frame and every change to uniforms or dimensions.
    /// This does not select a GPU route or establish backend pixel equivalence.
    #[must_use]
    pub fn contains_frame(&self, cx: &ShaderCx) -> bool {
        if cx.w == 0 || cx.h == 0 {
            return false;
        }
        self.contains(0, 0, cx) && self.contains(cx.w - 1, cx.h - 1, cx)
    }

    /// Writes a WGSL function named `text_shader`, in the form expected by the
    /// `ShaderCx` prelude of [`crate::Wgsl`]. The source is not executed here.
    ///
    /// # Errors
    /// Returns a formatting error if `out` cannot hold the full source; any partial
    /// output must be discarded. The caller must enforce [`Self::contains`].
    pub fn write_wgsl(&self, out: &mut impl Write) -> fmt::Result {
        writeln!(
            out,
            "fn text_shader(x: u32, y: u32, cx: ShaderCx) -> vec4<u32> {{"
        )?;
        let mut results = [0; 4];
        for (channel, expr) in self.shader.channels[..self.shader.count].iter().enumerate() {
            let mut stack = [0; MAX_OPS];
            let mut depth = 0;
            for (index, &op) in expr.ops[..expr.len].iter().enumerate() {
                write!(out, "  let c{channel}_{index}: i32 = ")?;
                match op {
                    Op::Num(v) => write!(out, "{v}i")?,
                    Op::Var(v) => {
                        let name = [
                            "i32(x)",
                            "i32(y)",
                            "i32(cx.w)",
                            "i32(cx.h)",
                            "i32(cx.time_ms)",
                            "cx.params.x",
                            "cx.params.y",
                            "cx.params.z",
                            "cx.params.w",
                        ][usize::from(v)];
                        write!(out, "{name}")?;
                    }
                    Op::Neg | Op::Abs => {
                        depth -= 1;
                        if op == Op::Neg {
                            write!(out, "-c{channel}_{}", stack[depth])?;
                        } else {
                            write!(out, "abs(c{channel}_{})", stack[depth])?;
                        }
                    }
                    Op::Clamp => {
                        depth -= 3;
                        let (a, b, c) = (stack[depth], stack[depth + 1], stack[depth + 2]);
                        // WGSL clamp has undefined results for reversed bounds.
                        write!(
                            out,
                            "min(max(c{channel}_{a}, c{channel}_{b}), max(c{channel}_{c}, c{channel}_{b}))"
                        )?;
                    }
                    Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Min | Op::Max => {
                        depth -= 2;
                        let (a, b) = (stack[depth], stack[depth + 1]);
                        match op {
                            Op::Add => write!(out, "c{channel}_{a} + c{channel}_{b}")?,
                            Op::Sub => write!(out, "c{channel}_{a} - c{channel}_{b}")?,
                            Op::Mul => write!(out, "c{channel}_{a} * c{channel}_{b}")?,
                            Op::Div => write!(out, "c{channel}_{a} / c{channel}_{b}")?,
                            Op::Rem => write!(out, "c{channel}_{a} % c{channel}_{b}")?,
                            Op::Min => write!(out, "min(c{channel}_{a}, c{channel}_{b})")?,
                            Op::Max => write!(out, "max(c{channel}_{a}, c{channel}_{b})")?,
                            _ => unreachable!(),
                        }
                    }
                    _ => unreachable!("program eligibility excludes unsupported operations"),
                }
                writeln!(out, ";")?;
                stack[depth] = index;
                depth += 1;
            }
            results[channel] = stack[0];
        }
        write!(out, "  return vec4<u32>(")?;
        for (channel, &index) in results.iter().take(self.shader.count).enumerate() {
            if channel != 0 {
                write!(out, ", ")?;
            }
            write!(out, "u32(clamp(c{channel}_{index}, 0i, 255i))")?;
        }
        if self.shader.count == 3 {
            write!(out, ", 255u")?;
        }
        writeln!(out, ");\n}}")
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::{Shader, Uniforms};
    use std::string::String;

    fn domain() -> Domain {
        Domain::new([
            (0, 100),
            (0, 100),
            (0, 100),
            (0, 100),
            (0, 100),
            (-20, 20),
            (0, 0),
            (0, 0),
            (0, 0),
        ])
        .expect("valid domain")
    }

    #[test]
    fn bounds_reject_overflow_even_if_final_value_would_fit() {
        assert_eq!(
            Program::new(
                TextShader::parse("2147483647+1-1,0,0").expect("shader"),
                domain()
            )
            .unwrap_err(),
            Ineligible::Overflow
        );
        assert_eq!(
            Program::new(
                TextShader::parse("p0*p0,0,0").expect("shader"),
                Domain::new([
                    (0, 0),
                    (0, 0),
                    (0, 0),
                    (0, 0),
                    (0, 0),
                    (i32::MIN, i32::MAX),
                    (0, 0),
                    (0, 0),
                    (0, 0)
                ])
                .expect("domain")
            )
            .unwrap_err(),
            Ineligible::Overflow
        );
        let mut ranges = [(0, 0); 9];
        ranges[5] = (0, i32::MAX);
        assert_eq!(
            Program::new(
                TextShader::parse("p0+1,0,0").expect("shader"),
                Domain::new(ranges).expect("domain")
            )
            .unwrap_err(),
            Ineligible::Overflow
        );
        ranges[5] = (i32::MIN, 0);
        assert_eq!(
            Program::new(
                TextShader::parse("p0-1,0,0").expect("shader"),
                Domain::new(ranges).expect("domain")
            )
            .unwrap_err(),
            Ineligible::Overflow
        );
        assert!(Domain::new([(-1, 0); 9]).is_none());
        assert!(Domain::new([(1, 0); 9]).is_none());
    }

    #[test]
    fn unsupported_operations_never_emit() {
        for source in ["sin(0),0,0", "abs(sin(0)),0,0", "clamp(0,0,sin(1)),0,0"] {
            assert_eq!(
                Program::new(TextShader::parse(source).expect("shader"), domain()).unwrap_err(),
                Ineligible::Unsupported,
                "{source}"
            );
        }
    }

    #[test]
    fn abs_bounds_and_overflow_match_cpu() {
        for lo in -12i32..=12 {
            for hi in lo..=12 {
                let (out_lo, out_hi) = bounds(Op::Abs, (lo, hi), (0, 0)).unwrap();
                for value in lo..=hi {
                    assert!((out_lo..=out_hi).contains(&value.abs()));
                }
            }
        }
        assert_eq!(
            bounds(Op::Abs, (i32::MIN, 0), (0, 0)),
            Err(Ineligible::Overflow)
        );
        assert_eq!(
            bounds(Op::Abs, (i32::MIN + 1, i32::MIN + 1), (0, 0)),
            Ok((i32::MAX, i32::MAX))
        );
        let mut ranges = [(0, 0); 9];
        ranges[5] = (i32::MIN, i32::MIN);
        assert_eq!(
            Program::new(
                TextShader::parse("abs(p0),0,0").unwrap(),
                Domain::new(ranges).unwrap()
            )
            .unwrap_err(),
            Ineligible::Overflow
        );
    }

    #[test]
    fn clamp_bounds_cover_all_small_independent_intervals() {
        for a0 in -3..=3 {
            for a1 in a0..=3 {
                for b0 in -3..=3 {
                    for b1 in b0..=3 {
                        for c0 in -3..=3 {
                            for c1 in c0..=3 {
                                let lower = bounds(Op::Max, (a0, a1), (b0, b1)).unwrap();
                                let upper = bounds(Op::Max, (c0, c1), (b0, b1)).unwrap();
                                let (lo, hi) = bounds(Op::Min, lower, upper).unwrap();
                                for a in a0..=a1 {
                                    for b in b0..=b1 {
                                        for c in c0..=c1 {
                                            let value = a.max(b).min(c.max(b));
                                            assert!((lo..=hi).contains(&value), "{a} {b} {c}");
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn clamp_and_abs_emit_and_keep_intermediate_overflow_checks() {
        let mut ranges = [(0, 0); 9];
        ranges[5] = (-255, 255);
        ranges[6] = (-255, 255);
        ranges[7] = (-255, 255);
        let d = Domain::new(ranges).unwrap();
        let shader = TextShader::parse("clamp(p0,p1,p2),abs(p0),clamp(abs(p0),p1,p2)").unwrap();
        let program = Program::new(shader, d).unwrap();
        let mut out = String::new();
        program.write_wgsl(&mut out).unwrap();
        assert!(out.contains("min(max("));
        assert!(out.contains("abs("));
        ranges[5] = (i32::MIN, i32::MAX);
        assert_eq!(
            Program::new(
                TextShader::parse("clamp(abs(p0),0,255),0,0").unwrap(),
                Domain::new(ranges).unwrap()
            )
            .unwrap_err(),
            Ineligible::Overflow
        );
    }

    #[test]
    fn divide_and_remainder_bounds_cover_every_small_interval() {
        // Independent exhaustive intervals catch mixed signs and truncation toward
        // zero. The CPU evaluator uses i64, not the emitted i32 operators.
        for a0 in -8..=8 {
            for a1 in a0..=8 {
                for b0 in -8..=8 {
                    for b1 in b0..=8 {
                        for op in [Op::Div, Op::Rem] {
                            let range = bounds(op, (a0, a1), (b0, b1));
                            if b0 <= 0 && b1 >= 0 {
                                assert_eq!(range, Err(Ineligible::Unsupported));
                                continue;
                            }
                            let (lo, hi) = range.expect("nonzero safe divisor");
                            for a in a0..=a1 {
                                for b in b0..=b1 {
                                    let value =
                                        super::super::apply(op, i64::from(a), i64::from(b), 0);
                                    assert!(
                                        i64::from(lo) <= value && value <= i64::from(hi),
                                        "{op:?} [{a0},{a1}] [{b0},{b1}]: {a} and {b} gave {value} outside [{lo},{hi}]"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn divide_zero_and_signed_overflow_stay_on_cpu() {
        for op in [Op::Div, Op::Rem] {
            assert_eq!(
                bounds(op, (i32::MIN, 0), (-1, -1)),
                Err(Ineligible::Overflow)
            );
            assert_eq!(bounds(op, (-10, 10), (-1, 1)), Err(Ineligible::Unsupported));
            assert_eq!(bounds(op, (-10, 10), (0, 0)), Err(Ineligible::Unsupported));
            assert!(bounds(op, (i32::MIN, i32::MIN), (1, 2)).is_ok());
            assert!(bounds(op, (i32::MIN, i32::MIN), (-3, -2)).is_ok());
            assert!(bounds(op, (i32::MIN + 1, i32::MAX), (-1, -1)).is_ok());
        }
        for source in ["1/0,0,0", "1%0,0,0", "x/w,0,0", "x%w,0,0"] {
            assert_eq!(
                Program::new(TextShader::parse(source).expect("shader"), domain()).unwrap_err(),
                Ineligible::Unsupported,
                "{source}"
            );
        }
        let mut ranges = [(0, 0); 9];
        ranges[5] = (i32::MIN, 0);
        ranges[6] = (-1, -1);
        for source in ["p0/p1,0,0", "p0%p1,0,0"] {
            assert_eq!(
                Program::new(
                    TextShader::parse(source).expect("shader"),
                    Domain::new(ranges).expect("domain")
                )
                .unwrap_err(),
                Ineligible::Overflow,
                "{source}"
            );
        }
    }

    #[test]
    fn nonzero_dimension_ramp_is_eligible_and_emits_division() {
        let shader = TextShader::parse("x*255/w,y*255/h,t").expect("shader");
        let domain = Domain::new([
            (0, 319),
            (0, 191),
            (1, 320),
            (1, 192),
            (0, 1000),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
        ])
        .expect("domain");
        let program = Program::new(shader, domain).expect("nonzero dimensions");
        let mut source = String::new();
        program.write_wgsl(&mut source).expect("write");
        assert!(source.contains("c0_2 / c0_3"));
        assert!(source.contains("c1_2 / c1_3"));
        assert!(program.contains_frame(&ShaderCx::new(320, 192, &Uniforms::at(20))));
        assert!(!program.contains_frame(&ShaderCx::new(0, 192, &Uniforms::at(20))));
        assert!(shader.wgsl().is_none());
    }

    #[test]
    fn source_fixture_and_cpu_agree_on_small_domain() {
        let shader = TextShader::parse("min(x*2+3,255),max(y-p0,0),-p0,200").expect("shader");
        let program = Program::new(shader, domain()).expect("eligible");
        let mut source = String::new();
        program.write_wgsl(&mut source).expect("write");
        assert!(source.contains("fn text_shader(x: u32, y: u32, cx: ShaderCx) -> vec4<u32>"));
        assert!(source.contains("min(c0_4, c0_5)"));
        assert!(source.contains("max(c1_2, c1_3)"));
        assert!(source.contains("-c2_0"));
        let u = Uniforms::at(3).param(0, -7);
        let cx = ShaderCx::new(100, 100, &u);
        for x in 0..=100 {
            for y in 0..=100 {
                assert!(program.contains(x, y, &cx));
                let expected =
                    crate::Color::rgba((x * 2 + 3).min(255) as u8, (y + 7).min(255) as u8, 7, 200);
                assert_eq!(shader.shade(x, y, &cx), expected);
            }
        }
        assert!(!program.contains(101, 0, &cx));
        assert!(!program.contains(u32::MAX, 0, &cx));
        assert!(!program.contains(0, 0, &ShaderCx::new(101, 100, &u)));
        assert!(!program.contains(
            0,
            0,
            &ShaderCx::new(100, 100, &Uniforms::at(3).param(0, -21))
        ));
        assert!(shader.wgsl().is_none());
    }

    #[test]
    fn frame_eligibility_matches_all_pixels_in_small_boxes() {
        let shader = TextShader::parse("x+y,p0,p1").expect("shader");
        for xmin in 0..=2 {
            for xmax in xmin..=3 {
                for ymin in 0..=2 {
                    for ymax in ymin..=3 {
                        let d = Domain::new([
                            (xmin, xmax),
                            (ymin, ymax),
                            (0, 4),
                            (0, 4),
                            (1, 2),
                            (-1, 1),
                            (-1, 1),
                            (0, 0),
                            (0, 0),
                        ])
                        .expect("domain");
                        let p = Program::new(shader, d).expect("eligible");
                        for w in 0..=4 {
                            for h in 0..=4 {
                                for time in 0..=3 {
                                    for param in -2..=2 {
                                        let cx = ShaderCx::new(
                                            w,
                                            h,
                                            &Uniforms::at(time).param(0, param),
                                        );
                                        let all = w != 0
                                            && h != 0
                                            && (0..w)
                                                .all(|x| (0..h).all(|y| p.contains(x, y, &cx)));
                                        assert_eq!(p.contains_frame(&cx), all, "{d:?} {cx:?}");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(shader.wgsl().is_none());
    }

    #[test]
    fn frame_eligibility_rechecks_every_uniform_and_large_unsigned_values() {
        let p =
            Program::new(TextShader::parse("x,y,0").expect("shader"), domain()).expect("eligible");
        let cx = ShaderCx::new(1, 1, &Uniforms::at(100).param(0, 20));
        assert!(p.contains_frame(&cx));
        for i in 0..4 {
            let mut changed = cx;
            changed.params[i] = if i == 0 { 21 } else { 1 };
            assert!(!p.contains_frame(&changed), "parameter {i}");
        }
        for changed in [
            ShaderCx { w: 0, ..cx },
            ShaderCx { h: 0, ..cx },
            ShaderCx { w: u32::MAX, ..cx },
            ShaderCx { h: u32::MAX, ..cx },
            ShaderCx { time_ms: 101, ..cx },
            ShaderCx {
                time_ms: u32::MAX,
                ..cx
            },
        ] {
            assert!(!p.contains_frame(&changed), "{changed:?}");
        }
    }

    #[test]
    fn frame_eligibility_handles_i32_and_u32_edges() {
        let d = Domain::new([
            (0, i32::MAX),
            (0, i32::MAX),
            (1, i32::MAX),
            (1, i32::MAX),
            (0, i32::MAX),
            (i32::MIN, i32::MAX),
            (0, 0),
            (0, 0),
            (0, 0),
        ])
        .expect("domain");
        let p = Program::new(TextShader::parse("x,y,p0").expect("shader"), d).expect("eligible");
        let cx = ShaderCx {
            w: i32::MAX as u32,
            h: i32::MAX as u32,
            time_ms: i32::MAX as u32,
            params: [i32::MIN, 0, 0, 0],
        };
        assert!(p.contains_frame(&cx));
        for changed in [
            ShaderCx {
                w: i32::MAX as u32 + 1,
                ..cx
            },
            ShaderCx {
                h: i32::MAX as u32 + 1,
                ..cx
            },
            ShaderCx {
                time_ms: i32::MAX as u32 + 1,
                ..cx
            },
        ] {
            assert!(!p.contains_frame(&changed), "{changed:?}");
        }
        assert!(p.contains_frame(&ShaderCx {
            params: [i32::MAX, 0, 0, 0],
            ..cx
        }));
    }

    #[test]
    fn implicit_alpha_and_partial_writer_failure() {
        struct Short;
        impl Write for Short {
            fn write_str(&mut self, _: &str) -> fmt::Result {
                Err(fmt::Error)
            }
        }
        let shader = TextShader::parse("1,2,3").expect("shader");
        let p = Program::new(shader, domain()).expect("eligible");
        let mut text = String::new();
        p.write_wgsl(&mut text).expect("write");
        assert!(text.contains(", 255u)"));
        assert!(p.write_wgsl(&mut Short).is_err());
    }
}
