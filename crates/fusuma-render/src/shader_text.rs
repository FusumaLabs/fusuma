//! A shader written as text: `"x*255/w, y*255/h, 128"` (red, green, blue, and optionally alpha).
//!
//! The text is read once into a fixed-size program ([`TextShader`]; no allocation, so it parses on a microcontroller too) and run for
//! each pixel with integer maths. A channel is an expression of whole numbers:
//!
//! - numbers, and the names `x` `y` (the pixel), `w` `h` (the box), `t` (time in ms) and `p0` to `p3` ([`Uniforms`](crate::Uniforms));
//! - `+ - * / %` with the usual precedence, unary `-`, and parentheses;
//! - `abs(a)`, `min(a, b)`, `max(a, b)`, `clamp(a, lo, hi)`, and `sin(a)`, where `a` is an angle in 256ths of a turn and the answer runs
//!   from -255 to 255.
//!
//! A channel is cut to 0..=255. Dividing by zero gives 0, and a sum that does not fit saturates, so no text can panic a frame.

use crate::{Color, Shader, ShaderCx};

/// Experimental checked WGSL emission; it does not select a GPU renderer.
pub mod lowering;

/// The most steps of one channel's program.
pub const MAX_OPS: usize = 40;
/// How deep parentheses and calls may nest.
pub const MAX_DEPTH: usize = 12;

/// What is wrong with a text, and where (a byte offset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// Nothing, or an empty channel.
    Empty,
    /// Not what was expected at this byte.
    Unexpected(usize),
    /// A name that is not a variable or a function, at this byte.
    Unknown(usize),
    /// A channel needs more than [`MAX_OPS`] steps.
    TooLong,
    /// Parentheses nest deeper than [`MAX_DEPTH`].
    TooDeep,
    /// Not three or four channels.
    Channels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Num(i32),
    /// 0 x, 1 y, 2 w, 3 h, 4 t, 5..=8 p0..p3
    Var(u8),
    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Abs,
    Sin,
    Min,
    Max,
    Clamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Expr {
    ops: [Op; MAX_OPS],
    len: usize,
}

// A row program has its frame- and y-dependent subexpressions already evaluated.
#[derive(Clone, Copy)]
enum RowOp {
    Value(i64),
    X,
    Apply(Op),
}

#[derive(Clone, Copy)]
struct Part {
    start: usize,
    value: Option<i64>,
}

fn arity(op: Op) -> usize {
    match op {
        Op::Neg | Op::Abs | Op::Sin => 1,
        Op::Clamp => 3,
        _ => 2,
    }
}

// Keep the arithmetic shared by scalar and row evaluation, including exceptional division.
fn apply(op: Op, a: i64, b: i64, c: i64) -> i64 {
    match op {
        Op::Neg => a.saturating_neg(),
        Op::Abs => a.saturating_abs(),
        Op::Sin => sin256(a),
        Op::Add => a.saturating_add(b),
        Op::Sub => a.saturating_sub(b),
        Op::Mul => a.saturating_mul(b),
        Op::Div => a.checked_div(b).unwrap_or(0),
        Op::Rem => a.checked_rem(b).unwrap_or(0),
        Op::Min => a.min(b),
        Op::Max => a.max(b),
        Op::Clamp => a.max(b).min(c.max(b)),
        Op::Num(_) | Op::Var(_) => unreachable!(),
    }
}

/// A shader read from text; see the [module](self).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextShader {
    channels: [Expr; 4],
    count: usize,
}

struct Parser<'a> {
    src: &'a [u8],
    at: usize,
    out: Expr,
    depth: usize,
}

impl Parser<'_> {
    fn skip(&mut self) {
        while self.src.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.src.get(self.at).copied()
    }

    fn emit(&mut self, op: Op) -> Result<(), ParseError> {
        if self.out.len == MAX_OPS {
            return Err(ParseError::TooLong);
        }
        self.out.ops[self.out.len] = op;
        self.out.len += 1;
        Ok(())
    }

    fn sum(&mut self) -> Result<(), ParseError> {
        self.product()?;
        while let Some(c @ (b'+' | b'-')) = self.peek() {
            self.at += 1;
            self.product()?;
            self.emit(if c == b'+' { Op::Add } else { Op::Sub })?;
        }
        Ok(())
    }

    fn product(&mut self) -> Result<(), ParseError> {
        self.unary()?;
        while let Some(c @ (b'*' | b'/' | b'%')) = self.peek() {
            self.at += 1;
            self.unary()?;
            self.emit(match c {
                b'*' => Op::Mul,
                b'/' => Op::Div,
                _ => Op::Rem,
            })?;
        }
        Ok(())
    }

    fn unary(&mut self) -> Result<(), ParseError> {
        if self.peek() == Some(b'-') {
            self.at += 1;
            self.nested(Self::unary)?;
            return self.emit(Op::Neg);
        }
        self.atom()
    }

    fn nested(&mut self, f: fn(&mut Self) -> Result<(), ParseError>) -> Result<(), ParseError> {
        if self.depth == MAX_DEPTH {
            return Err(ParseError::TooDeep);
        }
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        r
    }

    fn atom(&mut self) -> Result<(), ParseError> {
        match self.peek() {
            Some(b'(') => {
                self.at += 1;
                self.nested(Self::sum)?;
                self.expect(b')')
            }
            Some(c) if c.is_ascii_digit() => {
                let mut n: i32 = 0;
                while let Some(d) = self.src.get(self.at).filter(|d| d.is_ascii_digit()) {
                    n = n.saturating_mul(10).saturating_add(i32::from(d - b'0'));
                    self.at += 1;
                }
                self.emit(Op::Num(n))
            }
            Some(c) if c.is_ascii_alphabetic() => self.name(),
            _ => Err(ParseError::Unexpected(self.at)),
        }
    }

    fn expect(&mut self, c: u8) -> Result<(), ParseError> {
        if self.peek() == Some(c) {
            self.at += 1;
            Ok(())
        } else {
            Err(ParseError::Unexpected(self.at))
        }
    }

    fn name(&mut self) -> Result<(), ParseError> {
        let start = self.at;
        while self
            .src
            .get(self.at)
            .is_some_and(|c| c.is_ascii_alphanumeric())
        {
            self.at += 1;
        }
        let word = &self.src[start..self.at];
        let var = match word {
            b"x" => Some(0),
            b"y" => Some(1),
            b"w" => Some(2),
            b"h" => Some(3),
            b"t" => Some(4),
            b"p0" => Some(5),
            b"p1" => Some(6),
            b"p2" => Some(7),
            b"p3" => Some(8),
            _ => None,
        };
        if let Some(v) = var {
            return self.emit(Op::Var(v));
        }
        let (arity, op) = match word {
            b"abs" => (1, Op::Abs),
            b"sin" => (1, Op::Sin),
            b"min" => (2, Op::Min),
            b"max" => (2, Op::Max),
            b"clamp" => (3, Op::Clamp),
            _ => return Err(ParseError::Unknown(start)),
        };
        self.expect(b'(')?;
        for i in 0..arity {
            if i > 0 {
                self.expect(b',')?;
            }
            self.nested(Self::sum)?;
        }
        self.expect(b')')?;
        self.emit(op)
    }
}

impl TextShader {
    /// Reads `src`: three channels (red, green, blue) or four (and alpha), separated by commas.
    ///
    /// # Errors
    /// A [`ParseError`] with the byte where the text stopped making sense.
    pub fn parse(src: &str) -> Result<Self, ParseError> {
        if src.trim().is_empty() {
            return Err(ParseError::Empty);
        }
        let empty = Expr {
            ops: [Op::Num(0); MAX_OPS],
            len: 0,
        };
        let mut channels = [empty; 4];
        let mut p = Parser {
            src: src.as_bytes(),
            at: 0,
            out: empty,
            depth: 0,
        };
        let mut count = 0;
        loop {
            p.out = empty;
            p.sum()?;
            if count == 4 {
                return Err(ParseError::Channels);
            }
            channels[count] = p.out;
            count += 1;
            match p.peek() {
                Some(b',') => p.at += 1,
                None => break,
                Some(_) => return Err(ParseError::Unexpected(p.at)),
            }
        }
        if count < 3 {
            return Err(ParseError::Channels);
        }
        Ok(Self { channels, count })
    }

    /// The value of one channel at a pixel, before it is cut to a byte.
    fn run(e: &Expr, vars: &[i64; 9]) -> i64 {
        let mut st = [0i64; MAX_OPS];
        let mut n = 0;
        for op in &e.ops[..e.len] {
            let pop = |n: &mut usize| {
                *n -= 1;
                st[*n]
            };
            let v = match *op {
                Op::Num(v) => i64::from(v),
                Op::Var(i) => vars[usize::from(i)],
                op => {
                    let count = arity(op);
                    let c = if count == 3 { pop(&mut n) } else { 0 };
                    let b = if count >= 2 { pop(&mut n) } else { 0 };
                    let a = pop(&mut n);
                    apply(op, a, b, c)
                }
            };
            st[n] = v;
            n += 1;
        }
        st[0]
    }
    fn prepare(e: &Expr, vars: &[i64; 9]) -> ([RowOp; MAX_OPS], usize) {
        let mut out = [RowOp::Value(0); MAX_OPS];
        let mut parts = [Part {
            start: 0,
            value: None,
        }; MAX_OPS];
        let (mut len, mut depth) = (0, 0);
        for &op in &e.ops[..e.len] {
            match op {
                Op::Num(v) => {
                    out[len] = RowOp::Value(i64::from(v));
                    parts[depth] = Part {
                        start: len,
                        value: Some(i64::from(v)),
                    };
                    len += 1;
                    depth += 1;
                }
                Op::Var(i) => {
                    let value = (i != 0).then(|| vars[usize::from(i)]);
                    out[len] = value.map_or(RowOp::X, RowOp::Value);
                    parts[depth] = Part { start: len, value };
                    len += 1;
                    depth += 1;
                }
                op => {
                    let count = arity(op);
                    depth -= count;
                    let start = parts[depth].start;
                    let a = parts[depth].value;
                    let b = if count >= 2 {
                        parts[depth + 1].value
                    } else {
                        Some(0)
                    };
                    let c = if count == 3 {
                        parts[depth + 2].value
                    } else {
                        Some(0)
                    };
                    let value = match (a, b, c) {
                        (Some(a), Some(b), Some(c)) => Some(apply(op, a, b, c)),
                        _ => None,
                    };
                    if let Some(value) = value {
                        len = start;
                        out[len] = RowOp::Value(value);
                    } else {
                        out[len] = RowOp::Apply(op);
                    }
                    len += 1;
                    parts[depth] = Part { start, value };
                    depth += 1;
                }
            }
        }
        (out, len)
    }

    fn run_row(ops: &[RowOp], x: u32) -> i64 {
        let mut stack = [0i64; MAX_OPS];
        let mut n = 0;
        for &op in ops {
            let value = match op {
                RowOp::Value(v) => v,
                RowOp::X => i64::from(x),
                RowOp::Apply(op) => {
                    let count = arity(op);
                    n -= count;
                    let a = stack[n];
                    let b = if count >= 2 { stack[n + 1] } else { 0 };
                    let c = if count == 3 { stack[n + 2] } else { 0 };
                    apply(op, a, b, c)
                }
            };
            stack[n] = value;
            n += 1;
        }
        stack[0]
    }
}

/// A sine of an angle in 256ths of a turn, from -255 to 255 (a parabola, which is within 2 % of the curve).
fn sin256(a: i64) -> i64 {
    let a = a.rem_euclid(256);
    if a < 128 {
        16 * a * (128 - a) / 257
    } else {
        -(16 * (a - 128) * (256 - a) / 257)
    }
}

impl Shader for TextShader {
    fn shade_row(&self, x: u32, y: u32, f: &ShaderCx, out: &mut [Color]) {
        let vars = [
            i64::from(x),
            i64::from(y),
            i64::from(f.w),
            i64::from(f.h),
            i64::from(f.time_ms),
            i64::from(f.params[0]),
            i64::from(f.params[1]),
            i64::from(f.params[2]),
            i64::from(f.params[3]),
        ];
        let programs = self.channels.map(|e| Self::prepare(&e, &vars));
        for (i, color) in out.iter_mut().enumerate() {
            let x = x.saturating_add(i as u32);
            let c = |channel: usize| {
                let (ops, len) = &programs[channel];
                let value = match (&ops[0], *len) {
                    (RowOp::Value(value), 1) => *value,
                    _ => Self::run_row(&ops[..*len], x),
                };
                value.clamp(0, 255) as u8
            };
            *color = Color::rgba(c(0), c(1), c(2), if self.count == 4 { c(3) } else { 255 });
        }
    }

    fn shade(&self, x: u32, y: u32, f: &ShaderCx) -> Color {
        let vars = [
            i64::from(x),
            i64::from(y),
            i64::from(f.w),
            i64::from(f.h),
            i64::from(f.time_ms),
            i64::from(f.params[0]),
            i64::from(f.params[1]),
            i64::from(f.params[2]),
            i64::from(f.params[3]),
        ];
        let c = |i: usize| Self::run(&self.channels[i], &vars).clamp(0, 255) as u8;
        let a = if self.count == 4 { c(3) } else { 255 };
        Color::rgba(c(0), c(1), c(2), a)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::Uniforms;
    use std::format;

    fn at(src: &str, x: u32, y: u32) -> Color {
        let f = ShaderCx::new(10, 20, &Uniforms::at(7).param(2, 9));
        TextShader::parse(src).expect(src).shade(x, y, &f)
    }

    // Independent copy of the pre-optimization stack evaluator. Do not share `apply` with
    // the implementation: the scalar entry point and the row compiler must both match it.
    fn reference(e: &Expr, vars: &[i64; 9]) -> i64 {
        let mut st = [0i64; MAX_OPS];
        let mut n = 0;
        for op in &e.ops[..e.len] {
            let pop = |n: &mut usize| {
                *n -= 1;
                st[*n]
            };
            let value = match *op {
                Op::Num(v) => i64::from(v),
                Op::Var(i) => vars[usize::from(i)],
                Op::Neg => pop(&mut n).saturating_neg(),
                Op::Abs => pop(&mut n).saturating_abs(),
                Op::Sin => sin256(pop(&mut n)),
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Min | Op::Max => {
                    let b = pop(&mut n);
                    let a = pop(&mut n);
                    match op {
                        Op::Add => a.saturating_add(b),
                        Op::Sub => a.saturating_sub(b),
                        Op::Mul => a.saturating_mul(b),
                        Op::Div => a.checked_div(b).unwrap_or(0),
                        Op::Rem => a.checked_rem(b).unwrap_or(0),
                        Op::Min => a.min(b),
                        _ => a.max(b),
                    }
                }
                Op::Clamp => {
                    let hi = pop(&mut n);
                    let lo = pop(&mut n);
                    let a = pop(&mut n);
                    a.max(lo).min(hi.max(lo))
                }
            };
            st[n] = value;
            n += 1;
        }
        st[0]
    }

    #[test]
    fn regression_shade_row_matches_scalar_with_changing_frame_and_extreme_inputs() {
        let expressions = [
            "x*255/w, y*255/h, 128 + sin(x*2 + t/8) / 2",
            "x/(y-y), p0%p1, clamp(-p2, p3, -p3), abs(-2147483647*x*x)",
            "min(x,y), max(w,h), sin(t), x + y",
            "(0-2147483647*x*x)/(-1), (0-2147483647*x*x)%(-1), abs(0-2147483647*x*x)",
            "clamp(x,p0,p1), clamp(y,p1,p0), min(x+y,w-h), max(p2*x,p3*y)",
            "sin(x+y+t), (x+w)/(y+1), (h+x)%(p0+1), 255",
            "1+2*3, 5/0, 5%0, clamp(5,5,2)",
        ];
        for src in expressions {
            let shader = TextShader::parse(src).expect(src);
            for uniforms in [
                Uniforms::at(0),
                Uniforms::at(13)
                    .param(0, 5)
                    .param(1, 150)
                    .param(2, 2)
                    .param(3, 10),
                Uniforms::at(u32::MAX)
                    .param(0, i32::MIN)
                    .param(1, -1)
                    .param(2, i32::MIN)
                    .param(3, i32::MAX),
            ] {
                let frame = ShaderCx::new(0, u32::MAX, &uniforms);
                for x in [0, 7, u32::MAX - 2, u32::MAX] {
                    for y in [0, 1, u32::MAX] {
                        let mut row = [Color::BLACK; 9];
                        shader.shade_row(x, y, &frame, &mut row);
                        for (i, actual) in row.into_iter().enumerate() {
                            let x = x.saturating_add(i as u32);
                            let vars = [
                                i64::from(x),
                                i64::from(y),
                                i64::from(frame.w),
                                i64::from(frame.h),
                                i64::from(frame.time_ms),
                                i64::from(frame.params[0]),
                                i64::from(frame.params[1]),
                                i64::from(frame.params[2]),
                                i64::from(frame.params[3]),
                            ];
                            let c = |channel: usize| {
                                reference(&shader.channels[channel], &vars).clamp(0, 255) as u8
                            };
                            let expected = Color::rgba(
                                c(0),
                                c(1),
                                c(2),
                                if shader.count == 4 { c(3) } else { 255 },
                            );
                            assert_eq!(
                                shader.shade(x, y, &frame),
                                expected,
                                "scalar: {src}, x={x}, y={y}"
                            );
                            assert_eq!(actual, expected, "row: {src}, x={x}, y={y}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn regression_row_program_folds_invariant_subexpressions() {
        let shader = TextShader::parse("x+(w+h)*2, clamp(y,2,5), abs(-3)+x").unwrap();
        let vars = [0, 9, 10, 20, 0, 0, 0, 0, 0];
        let (first, n) = TextShader::prepare(&shader.channels[0], &vars);
        assert_eq!(n, 3);
        assert!(matches!(first[0], RowOp::X));
        assert!(matches!(first[1], RowOp::Value(60)));
        assert!(matches!(first[2], RowOp::Apply(Op::Add)));
        let (second, n) = TextShader::prepare(&shader.channels[1], &vars);
        assert_eq!(n, 1);
        assert!(matches!(second[0], RowOp::Value(5)));
        let (third, n) = TextShader::prepare(&shader.channels[2], &vars);
        assert_eq!(n, 3);
        assert!(matches!(third[0], RowOp::Value(3)));
    }

    #[test]
    fn the_names_the_numbers_and_the_precedence_mean_what_they_say() {
        assert_eq!(at("1, 2, 3", 0, 0), Color::rgb(1, 2, 3));
        assert_eq!(at("x, y, w", 4, 5), Color::rgb(4, 5, 10));
        assert_eq!(at("h, t, p2", 0, 0), Color::rgb(20, 7, 9));
        assert_eq!(at("2+3*4, (2+3)*4, 100-10-5", 0, 0), Color::rgb(14, 20, 85));
        assert_eq!(at("17/5, 17%5, -3+10", 0, 0), Color::rgb(3, 2, 7));
        assert_eq!(at("--4, 2*-3+9, 10 - -1", 0, 0), Color::rgb(4, 3, 11));
        assert_eq!(at("1,2,3,4", 0, 0), Color::rgba(1, 2, 3, 4));
    }

    #[test]
    fn the_functions_work_and_a_channel_is_cut_to_a_byte() {
        assert_eq!(
            at("abs(0-9), min(3,8), max(3,8)", 0, 0),
            Color::rgb(9, 3, 8)
        );
        assert_eq!(
            at("clamp(x,2,5), clamp(1,2,5), clamp(9,2,5)", 8, 0),
            Color::rgb(5, 2, 5)
        );
        assert_eq!(
            at("clamp(5,5,2), clamp(0,5,2), 1", 0, 0),
            Color::rgb(5, 5, 1)
        );
        assert_eq!(at("300, 0-5, 255", 0, 0), Color::rgb(255, 0, 255));
        // sin: a quarter turn is the top, three quarters the bottom, a half is zero; a turn later is the same.
        assert_eq!(at("sin(0), sin(64), sin(128)", 0, 0), Color::rgb(0, 255, 0));
        assert_eq!(
            at("sin(192)+255, sin(320), sin(0-64)+255", 0, 0),
            Color::rgb(0, 255, 0)
        );
    }

    #[test]
    fn nothing_the_text_says_can_panic_a_frame() {
        assert_eq!(at("5/0, 5%0, 1", 0, 0), Color::rgb(0, 0, 1));
        assert_eq!(
            at(
                "99999999999*99999999999*99999999999*99999999999*99999999999, 0-99999999999*99999999999*99999999999*99999999999*99999999999, 7",
                0,
                0
            ),
            Color::rgb(255, 0, 7)
        );
    }

    #[test]
    fn a_text_that_is_wrong_says_where() {
        use ParseError::*;
        let e = |s: &str| TextShader::parse(s).unwrap_err();
        assert_eq!(e(""), Empty);
        assert_eq!(e("  "), Empty);
        assert_eq!(e("1, 2"), Channels);
        assert_eq!(e("1, 2, 3, 4, 5"), Channels);
        assert_eq!(e("1, 2, , 4"), Unexpected(6));
        assert_eq!(e("1, 2, 3 4"), Unexpected(8));
        assert_eq!(e("1, 2, (3"), Unexpected(8));
        assert_eq!(e("1, 2, foo"), Unknown(6));
        assert_eq!(e("1, 2, min(3)"), Unexpected(11));
        assert_eq!(e("1, 2, $"), Unexpected(6));
        let nest = |n: usize| format!("{}1{},1,1", "(".repeat(n), ")".repeat(n));
        assert!(TextShader::parse(&nest(MAX_DEPTH)).is_ok());
        assert_eq!(e(&nest(MAX_DEPTH + 1)), TooDeep);
        let long = "1+".repeat(MAX_OPS);
        assert_eq!(e(&format!("{long}1,1,1")), TooLong);
    }

    #[test]
    fn a_text_is_a_shader_a_box_can_draw() {
        let s = TextShader::parse("x*255/w, y*255/h, 128").unwrap();
        let f = ShaderCx::new(10, 10, &Uniforms::default());
        let mut row = [Color::BLACK; 10];
        s.shade_row(0, 5, &f, &mut row);
        assert_eq!(row[0], Color::rgb(0, 127, 128));
        assert_eq!(row[9], Color::rgb(229, 127, 128));
    }
}
