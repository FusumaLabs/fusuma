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
            st[n] = v;
            n += 1;
        }
        st[0]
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
