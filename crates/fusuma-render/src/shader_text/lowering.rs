//! Checked, allocation-free WGSL emission for a restricted text-shader subset.
//!
//! This is an experimental source emitter, not a GPU execution route. The caller must
//! check [`Program::contains`] for **every** invocation, and use the CPU when it is false.
//! The generated function has no fallback and must not be used outside its domain. In
//! particular, proving one frame does not prove a later animation frame. A [`Shader`](crate::Shader)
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
    /// An operation has not been implemented with equivalent semantics.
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
        Op::Add => (a0 + b0, a1 + b1),
        Op::Sub => (a0 - b1, a1 - b0),
        Op::Mul => {
            let v = [a0 * b0, a0 * b1, a1 * b0, a1 * b1];
            (
                v.into_iter().min().unwrap_or(0),
                v.into_iter().max().unwrap_or(0),
            )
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
                    Op::Neg => {
                        depth -= 1;
                        bounds(op, stack[depth], (0, 0))?
                    }
                    Op::Add | Op::Sub | Op::Mul | Op::Min | Op::Max => {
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

    /// Writes a WGSL function named `text_shader`, in the form expected by the
    /// `ShaderCx` prelude of [`Wgsl`](crate::Wgsl). The source is not executed here.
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
                    Op::Neg => {
                        depth -= 1;
                        write!(out, "-c{channel}_{}", stack[depth])?;
                    }
                    Op::Add | Op::Sub | Op::Mul | Op::Min | Op::Max => {
                        depth -= 2;
                        let (a, b) = (stack[depth], stack[depth + 1]);
                        match op {
                            Op::Add => write!(out, "c{channel}_{a} + c{channel}_{b}")?,
                            Op::Sub => write!(out, "c{channel}_{a} - c{channel}_{b}")?,
                            Op::Mul => write!(out, "c{channel}_{a} * c{channel}_{b}")?,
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
        for source in [
            "1/1,0,0",
            "1%1,0,0",
            "sin(0),0,0",
            "abs(0),0,0",
            "clamp(0,0,1),0,0",
        ] {
            assert_eq!(
                Program::new(TextShader::parse(source).expect("shader"), domain()).unwrap_err(),
                Ineligible::Unsupported,
                "{source}"
            );
        }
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
