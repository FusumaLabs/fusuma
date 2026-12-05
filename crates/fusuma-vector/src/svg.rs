//! A subset of SVG: `svg` with a `viewBox`, `g`, `path`, `rect` (with `rx`/`ry`), `circle`, `ellipse`, `line`, `polyline` and
//! `polygon`, with `fill`, `stroke`, `stroke-width`, `opacity`, `fill-opacity`, `stroke-opacity`, `style="..."` and `transform`
//! (`matrix`, `translate`, `scale`, `rotate`, `skewX`, `skewY`). Gradients, text, images, clips, masks, filters, `use` and CSS
//! sheets are not read; what is in `defs`, `style`, `title` and the like is skipped.

use fusuma_render::{Color, Rect, Renderer};

use crate::paths::{OnRenderer, Paths};

use crate::geom::{self, Affine, ArcTo, Seg};

/// What fills or strokes a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// Nothing.
    None,
    /// A colour (straight alpha).
    Color(Color),
    /// `currentColor`: the one given when drawing.
    Current,
}

/// A shape: a path in the picture's coordinates and how it is painted.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// The outline, in the picture's own coordinates (the transforms are applied).
    pub path: Vec<Seg>,
    /// The fill.
    pub fill: Paint,
    /// The stroke.
    pub stroke: Paint,
    /// The stroke's width in the picture's coordinates.
    pub stroke_width: f32,
}

/// A parsed picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Svg {
    /// The width of the picture.
    pub width: f32,
    /// The height of the picture.
    pub height: f32,
    /// What is drawn, first to last.
    pub shapes: Vec<Shape>,
}

/// The most shapes that are kept (a picture with more is cut, not run out of memory on).
pub const MAX_SHAPES: usize = 20_000;

#[derive(Clone, Copy)]
struct Style {
    fill: Paint,
    stroke: Paint,
    width: f32,
    opacity: f32,
    fill_opacity: f32,
    stroke_opacity: f32,
    at: Affine,
}

impl Style {
    const ROOT: Self = Self {
        fill: Paint::Color(Color::BLACK),
        stroke: Paint::None,
        width: 1.0,
        opacity: 1.0,
        fill_opacity: 1.0,
        stroke_opacity: 1.0,
        at: Affine::IDENTITY,
    };
}

impl Svg {
    /// Reads a picture.
    ///
    /// # Errors
    /// A message when there is no `svg` element or its size cannot be told.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut svg = Self {
            width: 0.0,
            height: 0.0,
            shapes: Vec::new(),
        };
        let mut stack: Vec<(String, Style)> = Vec::new();
        let mut skip_depth: Option<usize> = None;
        let mut seen_root = false;
        for tag in Tags::new(text) {
            let Tag { name, attrs, kind } = tag;
            if kind == Kind::Close {
                if stack.last().is_some_and(|(n, _)| *n == name) {
                    stack.pop();
                }
                if skip_depth.is_some_and(|d| stack.len() <= d) {
                    skip_depth = None;
                }
                continue;
            }
            let parent = stack.last().map_or(Style::ROOT, |(_, s)| *s);
            let mut style = parent;
            apply(&mut style, &attrs);
            let skipping = skip_depth.is_some();
            if !skipping {
                match name.as_str() {
                    "svg" if !seen_root => {
                        seen_root = true;
                        let (minx, miny, w, h) = size_of(&attrs);
                        svg.width = w;
                        svg.height = h;
                        // The view box's corner is the origin; the root's own transform is not read.
                        style.at = Affine::translate(-minx, -miny);
                    }
                    "defs" | "style" | "title" | "desc" | "metadata" | "clipPath" | "mask"
                    | "linearGradient" | "radialGradient" | "pattern" | "filter" | "symbol"
                    | "text" | "image" | "foreignObject" | "script" => {
                        if kind == Kind::Open {
                            skip_depth = Some(stack.len());
                        }
                    }
                    _ => {
                        if svg.shapes.len() < MAX_SHAPES
                            && let Some(path) = shape_of(&name, &attrs)
                        {
                            svg.shapes.push(finish(path, &style));
                        }
                    }
                }
            }
            if kind == Kind::Open {
                stack.push((name, style));
            }
        }
        if !seen_root || svg.width <= 0.0 || svg.height <= 0.0 {
            return Err("no svg element with a size".into());
        }
        Ok(svg)
    }

    /// Draws the picture to fit in `rect` (the whole picture, centred, the proportions kept), the colour `current` for
    /// `currentColor`.
    ///
    /// # Errors
    /// The renderer's error.
    pub fn draw<R: Renderer>(&self, r: &mut R, rect: Rect, current: Color) -> Result<(), R::Error> {
        self.draw_paths(&mut OnRenderer(r), rect, current)
    }

    /// Like [`draw`](Self::draw), onto anything that takes paths (see [`Paths`]).
    ///
    /// # Errors
    /// The target's error.
    pub fn draw_paths<P: Paths>(
        &self,
        r: &mut P,
        rect: Rect,
        current: Color,
    ) -> Result<(), P::Error> {
        if rect.is_empty() || self.width <= 0.0 || self.height <= 0.0 {
            return Ok(());
        }
        let k = (rect.w as f32 / self.width).min(rect.h as f32 / self.height);
        let (ox, oy) = (
            rect.x as f32 + (rect.w as f32 - self.width * k) / 2.0,
            rect.y as f32 + (rect.h as f32 - self.height * k) / 2.0,
        );
        let fit = Affine::translate(ox, oy).then_after(Affine::scale(k, k));
        let pick = |p: Paint| match p {
            Paint::None => None,
            Paint::Color(c) => Some(c),
            Paint::Current => Some(current),
        };
        for s in &self.shapes {
            let cmds = geom::to_cmds(&s.path, &fit);
            if let Some(c) = pick(s.fill) {
                r.fill_path(&cmds, c)?;
            }
            if let Some(c) = pick(s.stroke) {
                let w = geom::round(s.stroke_width * k).max(1) as u32;
                r.stroke_path(&cmds, w, c)?;
            }
        }
        Ok(())
    }
}

fn finish(path: Vec<Seg>, style: &Style) -> Shape {
    // Move the outline into the picture's coordinates now, so a shape stands alone.
    let at = &style.at;
    let moved: Vec<Seg> = path
        .iter()
        .map(|s| match *s {
            Seg::Move(x, y) => {
                let (x, y) = at.apply(x, y);
                Seg::Move(x, y)
            }
            Seg::Line(x, y) => {
                let (x, y) = at.apply(x, y);
                Seg::Line(x, y)
            }
            Seg::Quad(a, b, x, y) => {
                let (a, b) = at.apply(a, b);
                let (x, y) = at.apply(x, y);
                Seg::Quad(a, b, x, y)
            }
            Seg::Cubic(a, b, c, d, x, y) => {
                let (a, b) = at.apply(a, b);
                let (c, d) = at.apply(c, d);
                let (x, y) = at.apply(x, y);
                Seg::Cubic(a, b, c, d, x, y)
            }
            Seg::Close => Seg::Close,
        })
        .collect();
    let with_alpha = |p: Paint, a: f32| match p {
        Paint::Color(c) => Paint::Color(Color::rgba(
            c.r,
            c.g,
            c.b,
            (f32::from(c.a) * (a * style.opacity).clamp(0.0, 1.0)).round() as u8,
        )),
        other => other,
    };
    Shape {
        path: moved,
        fill: with_alpha(style.fill, style.fill_opacity),
        stroke: with_alpha(style.stroke, style.stroke_opacity),
        stroke_width: style.width * at.mean_scale(),
    }
}

fn size_of(attrs: &[(String, String)]) -> (f32, f32, f32, f32) {
    let get = |k: &str| attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    if let Some(vb) = get("viewBox") {
        let n = numbers(vb);
        if n.len() == 4 && n[2] > 0.0 && n[3] > 0.0 {
            return (n[0], n[1], n[2], n[3]);
        }
    }
    let len = |k: &str| get(k).and_then(length).unwrap_or(0.0);
    (0.0, 0.0, len("width"), len("height"))
}

/// A length in user units: a number, `px` allowed; other units are not understood.
fn length(v: &str) -> Option<f32> {
    let v = v.trim();
    let v = v.strip_suffix("px").unwrap_or(v);
    v.trim().parse::<f32>().ok().filter(|n| n.is_finite())
}

fn numbers(v: &str) -> Vec<f32> {
    v.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse::<f32>().ok())
        .collect()
}

fn attr<'a>(attrs: &'a [(String, String)], k: &str) -> Option<&'a str> {
    attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

fn num(attrs: &[(String, String)], k: &str) -> f32 {
    attr(attrs, k).and_then(length).unwrap_or(0.0)
}

fn shape_of(name: &str, a: &[(String, String)]) -> Option<Vec<Seg>> {
    Some(match name {
        "path" => parse_path(attr(a, "d")?),
        "rect" => {
            let (w, h) = (num(a, "width"), num(a, "height"));
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            let rx = attr(a, "rx").and_then(length);
            let ry = attr(a, "ry").and_then(length);
            let (rx, ry) = match (rx, ry) {
                (Some(x), Some(y)) => (x, y),
                (Some(x), None) => (x, x),
                (None, Some(y)) => (y, y),
                (None, None) => (0.0, 0.0),
            };
            geom::rounded_rect(num(a, "x"), num(a, "y"), w, h, rx, ry)
        }
        "circle" => {
            let r = num(a, "r");
            if r <= 0.0 {
                return None;
            }
            geom::ellipse(num(a, "cx"), num(a, "cy"), r, r)
        }
        "ellipse" => {
            let (rx, ry) = (num(a, "rx"), num(a, "ry"));
            if rx <= 0.0 || ry <= 0.0 {
                return None;
            }
            geom::ellipse(num(a, "cx"), num(a, "cy"), rx, ry)
        }
        "line" => vec![
            Seg::Move(num(a, "x1"), num(a, "y1")),
            Seg::Line(num(a, "x2"), num(a, "y2")),
        ],
        "polyline" | "polygon" => {
            let n = numbers(attr(a, "points")?);
            if n.len() < 4 {
                return None;
            }
            let mut out = Vec::new();
            for (i, p) in n.as_chunks::<2>().0.iter().enumerate() {
                out.push(if i == 0 {
                    Seg::Move(p[0], p[1])
                } else {
                    Seg::Line(p[0], p[1])
                });
            }
            if name == "polygon" {
                out.push(Seg::Close);
            }
            out
        }
        _ => return None,
    })
}

fn apply(style: &mut Style, attrs: &[(String, String)]) {
    let mut set = |k: &str, v: &str| match k {
        "fill" => style.fill = paint(v, style.fill),
        "stroke" => style.stroke = paint(v, style.stroke),
        "stroke-width" => {
            if let Some(w) = length(v) {
                style.width = w.max(0.0);
            }
        }
        "opacity" => style.opacity *= v.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0),
        "fill-opacity" => {
            style.fill_opacity = v.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0)
        }
        "stroke-opacity" => {
            style.stroke_opacity = v.trim().parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0);
        }
        "transform" => style.at = style.at.then_after(transform(v)),
        _ => {}
    };
    for (k, v) in attrs {
        if k == "style" {
            for decl in v.split(';') {
                if let Some((dk, dv)) = decl.split_once(':') {
                    set(dk.trim(), dv.trim());
                }
            }
        } else {
            set(k, v);
        }
    }
}

fn paint(v: &str, inherited: Paint) -> Paint {
    let v = v.trim();
    match v {
        "none" | "transparent" => Paint::None,
        "currentColor" => Paint::Current,
        "inherit" => inherited,
        _ => color(v).map_or(inherited, Paint::Color),
    }
}

/// A colour: `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(r, g, b)` and a few names.
#[must_use]
pub fn color(v: &str) -> Option<Color> {
    let v = v.trim();
    if let Some(h) = v.strip_prefix('#') {
        let d = |i: usize| u8::from_str_radix(h.get(i..=i)?, 16).ok().map(|n| n * 17);
        let b = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        return match h.len() {
            3 => Some(Color::rgb(d(0)?, d(1)?, d(2)?)),
            6 => Some(Color::rgb(b(0)?, b(2)?, b(4)?)),
            8 => Some(Color::rgba(b(0)?, b(2)?, b(4)?, b(6)?)),
            _ => None,
        };
    }
    if let Some(inner) = v.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let n = numbers(inner);
        if n.len() == 3 {
            let c = |x: f32| x.round().clamp(0.0, 255.0) as u8;
            return Some(Color::rgb(c(n[0]), c(n[1]), c(n[2])));
        }
        return None;
    }
    Some(match v {
        "black" => Color::rgb(0, 0, 0),
        "white" => Color::rgb(255, 255, 255),
        "red" => Color::rgb(255, 0, 0),
        "green" => Color::rgb(0, 128, 0),
        "blue" => Color::rgb(0, 0, 255),
        "yellow" => Color::rgb(255, 255, 0),
        "orange" => Color::rgb(255, 165, 0),
        "gray" | "grey" => Color::rgb(128, 128, 128),
        _ => return None,
    })
}

/// An SVG `transform` list.
#[must_use]
pub fn transform(v: &str) -> Affine {
    let mut at = Affine::IDENTITY;
    let mut rest = v;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let n = numbers(&rest[open + 1..open + close]);
        let t = match (name, n.as_slice()) {
            ("matrix", [a, b, c, d, e, f]) => Affine::new(*a, *b, *c, *d, *e, *f),
            ("translate", [x]) => Affine::translate(*x, 0.0),
            ("translate", [x, y]) => Affine::translate(*x, *y),
            ("scale", [s]) => Affine::scale(*s, *s),
            ("scale", [x, y]) => Affine::scale(*x, *y),
            ("rotate", [a]) => Affine::rotate(*a),
            ("rotate", [a, x, y]) => Affine::translate(*x, *y)
                .then_after(Affine::rotate(*a))
                .then_after(Affine::translate(-*x, -*y)),
            ("skewX", [a]) => Affine::skew_x(*a),
            ("skewY", [a]) => Affine::skew_y(*a),
            _ => Affine::IDENTITY,
        };
        // Each one in the list is applied to what comes after it first.
        at = at.then_after(t);
        rest = &rest[open + close + 1..];
    }
    at
}

/// Path data (`d`) as segments. A command that is wrong ends the path where it is.
#[must_use]
pub fn parse_path(d: &str) -> Vec<Seg> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut last_ctrl: Option<(f32, f32, bool)> = None; // (x, y, was cubic)
    let mut cmd = b' ';
    let skip = |i: &mut usize| {
        while *i < b.len() && (b[*i].is_ascii_whitespace() || b[*i] == b',') {
            *i += 1;
        }
    };
    let number = |i: &mut usize| -> Option<f32> {
        skip(i);
        let start = *i;
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
            *i += 1;
        }
        let mut dot = false;
        while *i < b.len() {
            match b[*i] {
                b'0'..=b'9' => *i += 1,
                b'.' if !dot => {
                    dot = true;
                    *i += 1;
                }
                b'e' | b'E' if *i > start => {
                    *i += 1;
                    if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
                        *i += 1;
                    }
                }
                _ => break,
            }
        }
        d.get(start..*i)?
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
    };
    let flag = |i: &mut usize| -> Option<bool> {
        skip(i);
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    };
    loop {
        skip(&mut i);
        let Some(&c) = b.get(i) else { break };
        if c.is_ascii_alphabetic() {
            cmd = c;
            i += 1;
            if cmd == b'Z' || cmd == b'z' {
                out.push(Seg::Close);
                x = sx;
                y = sy;
                last_ctrl = None;
                continue;
            }
        } else if cmd == b' ' || cmd == b'Z' || cmd == b'z' {
            break;
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        macro_rules! n {
            () => {
                match number(&mut i) {
                    Some(v) => v,
                    None => return out,
                }
            };
        }
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (nx, ny) = (n!() + ox, n!() + oy);
                out.push(Seg::Move(nx, ny));
                (x, y, sx, sy) = (nx, ny, nx, ny);
                // More pairs after a move are lines.
                cmd = if rel { b'l' } else { b'L' };
                last_ctrl = None;
            }
            b'L' => {
                let (nx, ny) = (n!() + ox, n!() + oy);
                out.push(Seg::Line(nx, ny));
                (x, y) = (nx, ny);
                last_ctrl = None;
            }
            b'H' => {
                let nx = n!() + ox;
                out.push(Seg::Line(nx, y));
                x = nx;
                last_ctrl = None;
            }
            b'V' => {
                let ny = n!() + oy;
                out.push(Seg::Line(x, ny));
                y = ny;
                last_ctrl = None;
            }
            b'C' => {
                let (a, b2, c2, d2, nx, ny) = (
                    n!() + ox,
                    n!() + oy,
                    n!() + ox,
                    n!() + oy,
                    n!() + ox,
                    n!() + oy,
                );
                out.push(Seg::Cubic(a, b2, c2, d2, nx, ny));
                last_ctrl = Some((c2, d2, true));
                (x, y) = (nx, ny);
            }
            b'S' => {
                let (c2, d2, nx, ny) = (n!() + ox, n!() + oy, n!() + ox, n!() + oy);
                let (a, b2) = match last_ctrl {
                    Some((cx, cy, true)) => (2.0 * x - cx, 2.0 * y - cy),
                    _ => (x, y),
                };
                out.push(Seg::Cubic(a, b2, c2, d2, nx, ny));
                last_ctrl = Some((c2, d2, true));
                (x, y) = (nx, ny);
            }
            b'Q' => {
                let (a, b2, nx, ny) = (n!() + ox, n!() + oy, n!() + ox, n!() + oy);
                out.push(Seg::Quad(a, b2, nx, ny));
                last_ctrl = Some((a, b2, false));
                (x, y) = (nx, ny);
            }
            b'T' => {
                let (nx, ny) = (n!() + ox, n!() + oy);
                let (a, b2) = match last_ctrl {
                    Some((cx, cy, false)) => (2.0 * x - cx, 2.0 * y - cy),
                    _ => (x, y),
                };
                out.push(Seg::Quad(a, b2, nx, ny));
                last_ctrl = Some((a, b2, false));
                (x, y) = (nx, ny);
            }
            b'A' => {
                let (rx, ry, rot) = (n!(), n!(), n!());
                let (Some(large), Some(sweep)) = (flag(&mut i), flag(&mut i)) else {
                    return out;
                };
                let (nx, ny) = (n!() + ox, n!() + oy);
                out.extend(geom::arc(
                    x,
                    y,
                    ArcTo {
                        rx,
                        ry,
                        rotation: rot,
                        large,
                        sweep,
                        x: nx,
                        y: ny,
                    },
                ));
                (x, y) = (nx, ny);
                last_ctrl = None;
            }
            _ => return out,
        }
    }
    out
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    Open,
    Empty,
    Close,
}

struct Tag {
    name: String,
    attrs: Vec<(String, String)>,
    kind: Kind,
}

/// The tags of a document, in order (text, comments, processing instructions and doctypes are passed over).
struct Tags<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Tags<'a> {
    fn new(s: &'a str) -> Self {
        Self { s, i: 0 }
    }
}

impl Iterator for Tags<'_> {
    type Item = Tag;

    fn next(&mut self) -> Option<Tag> {
        loop {
            let rest = &self.s[self.i..];
            let lt = rest.find('<')?;
            self.i += lt;
            let rest = &self.s[self.i..];
            if let Some(after) = rest.strip_prefix("<!--") {
                let end = after.find("-->")?;
                self.i += 4 + end + 3;
                continue;
            }
            if rest.starts_with("<?") || rest.starts_with("<!") {
                let end = rest.find('>')?;
                self.i += end + 1;
                continue;
            }
            // The end of the tag, past any `>` inside a quoted value.
            let mut quote: Option<char> = None;
            let mut end = None;
            for (k, c) in rest.char_indices().skip(1) {
                match (quote, c) {
                    (None, '"' | '\'') => quote = Some(c),
                    (Some(q), c) if c == q => quote = None,
                    (None, '>') => {
                        end = Some(k);
                        break;
                    }
                    _ => {}
                }
            }
            let end = end?;
            let inner = &rest[1..end];
            self.i += end + 1;
            if let Some(name) = inner.strip_prefix('/') {
                return Some(Tag {
                    name: name.trim().to_owned(),
                    attrs: Vec::new(),
                    kind: Kind::Close,
                });
            }
            let (inner, kind) = match inner.strip_suffix('/') {
                Some(i) => (i, Kind::Empty),
                None => (inner, Kind::Open),
            };
            let name_end = inner
                .find(|c: char| c.is_whitespace())
                .unwrap_or(inner.len());
            return Some(Tag {
                name: inner[..name_end].to_owned(),
                attrs: attributes(&inner[name_end..]),
                kind,
            });
        }
    }
}

fn attributes(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = s.trim_start();
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim().to_owned();
        let after = rest[eq + 1..].trim_start();
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let Some(close) = after[1..].find(q) else {
            break;
        };
        out.push((key, after[1..1 + close].to_owned()));
        rest = after[close + 2..].trim_start();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn path_data_reads_every_command_absolute_and_relative_with_the_short_forms() {
        let p = parse_path("M10,20 l5 5 h10 v-5 H0 V0 Z m1 1 L3 3");
        assert_eq!(
            p,
            vec![
                Seg::Move(10.0, 20.0),
                Seg::Line(15.0, 25.0),
                Seg::Line(25.0, 25.0),
                Seg::Line(25.0, 20.0),
                Seg::Line(0.0, 20.0),
                Seg::Line(0.0, 0.0),
                Seg::Close,
                Seg::Move(11.0, 21.0),
                Seg::Line(3.0, 3.0),
            ],
            "a close goes back to the start of the sub-path, and a relative move after it is from there"
        );
        // Pairs after a move are lines (relative after a relative move).
        assert_eq!(
            parse_path("m1 1 2 2"),
            vec![Seg::Move(1.0, 1.0), Seg::Line(3.0, 3.0)]
        );
        // Numbers run together: signs, dots and exponents separate them.
        assert_eq!(
            parse_path("M1-2L.5.5 1e1-1e-1"),
            vec![
                Seg::Move(1.0, -2.0),
                Seg::Line(0.5, 0.5),
                Seg::Line(10.0, -0.1)
            ]
        );
    }

    #[test]
    fn curves_and_their_smooth_forms_reflect_the_last_control_point() {
        let p = parse_path("M0 0 C1 1 2 1 3 0 S5 -1 6 0 Q7 1 8 0 T10 0");
        assert_eq!(p[1], Seg::Cubic(1.0, 1.0, 2.0, 1.0, 3.0, 0.0));
        // S: the first control is the last one turned about the point: (2*3-2, 2*0-1).
        assert_eq!(p[2], Seg::Cubic(4.0, -1.0, 5.0, -1.0, 6.0, 0.0));
        assert_eq!(p[3], Seg::Quad(7.0, 1.0, 8.0, 0.0));
        // T: (2*8-7, 2*0-1).
        assert_eq!(p[4], Seg::Quad(9.0, -1.0, 10.0, 0.0));
        // With no curve before, S and T start from the point itself.
        let p = parse_path("M0 0 L2 2 S3 3 4 4 T6 6");
        assert_eq!(p[2], Seg::Cubic(2.0, 2.0, 3.0, 3.0, 4.0, 4.0));
        assert_eq!(p[3], Seg::Quad(4.0, 4.0, 6.0, 6.0));
        // A smooth curve after the other kind does not reflect it.
        let p = parse_path("M0 0 Q1 1 2 0 S4 -1 5 0");
        assert_eq!(p[2], Seg::Cubic(2.0, 0.0, 4.0, -1.0, 5.0, 0.0));
    }

    #[test]
    fn an_arc_ends_where_it_was_told_and_a_half_circle_has_its_radius() {
        let p = parse_path("M0 0 A5 5 0 0 1 10 0");
        let mut ends = p.iter().filter_map(|s| match s {
            Seg::Cubic(_, _, _, _, x, y) => Some((*x, *y)),
            _ => None,
        });
        assert_eq!(ends.next_back(), Some((10.0, 0.0)));
        // Sweep 1 goes clockwise on a screen, from the left point over the top; sweep 0 under.
        let top = geom::bounds(&p).unwrap();
        assert!(top.1 < -4.0 && top.3 < 0.5, "{top:?}");
        let under = geom::bounds(&parse_path("M0 0 A5 5 0 0 0 10 0")).unwrap();
        assert!(under.3 > 4.0 && under.1 > -0.5, "{under:?}");
        // The large arc of a circle through two points is the long way round.
        let large = geom::bounds(&parse_path("M0 0 A10 10 0 1 1 10 0")).unwrap();
        let small = geom::bounds(&parse_path("M0 0 A10 10 0 0 1 10 0")).unwrap();
        assert!(
            large.1 < small.1 - 5.0,
            "the long way round goes higher: {large:?} {small:?}"
        );
        // Radii too small are grown to reach, and flags may be run together.
        let p = parse_path("M0 0a1 1 0 00 10 0");
        assert!(matches!(p.last(), Some(Seg::Cubic(_, _, _, _, x, _)) if close(*x, 10.0)));
        // A zero radius is a line; the same point is nothing.
        assert_eq!(parse_path("M0 0 A0 5 0 0 1 4 4")[1], Seg::Line(4.0, 4.0));
        assert_eq!(parse_path("M2 2 A5 5 0 0 1 2 2")[1], Seg::Line(2.0, 2.0));
    }

    #[test]
    fn wrong_data_ends_the_path_where_it_is() {
        assert_eq!(parse_path("M1 1 L2"), vec![Seg::Move(1.0, 1.0)]);
        assert_eq!(parse_path("M1 1 X 5 5"), vec![Seg::Move(1.0, 1.0)]);
        assert!(parse_path("L 1 1 5").len() <= 1);
        assert_eq!(parse_path(""), vec![]);
        assert_eq!(parse_path("M1 1 A1 1 0 2 0 5 5"), vec![Seg::Move(1.0, 1.0)]);
    }

    #[test]
    fn transforms_apply_right_to_left_and_rotate_about_a_point() {
        let at = transform("translate(10 0) scale(2)");
        assert_eq!(at.apply(1.0, 1.0), (12.0, 2.0), "scaled first, then moved");
        let (x, y) = transform("rotate(90)").apply(1.0, 0.0);
        assert!(
            close(x, 0.0) && close(y, 1.0),
            "clockwise on a screen: {x} {y}"
        );
        let (x, y) = transform("rotate(180 5 5)").apply(6.0, 5.0);
        assert!(close(x, 4.0) && close(y, 5.0), "{x} {y}");
        assert_eq!(transform("matrix(1 0 0 1 3 4)").apply(0.0, 0.0), (3.0, 4.0));
        assert_eq!(transform("translate(5)").apply(0.0, 0.0), (5.0, 0.0));
        assert_eq!(transform("scale(3)").apply(1.0, 1.0), (3.0, 3.0));
        assert_eq!(transform("scale(2 3)").apply(1.0, 1.0), (2.0, 3.0));
        assert!(close(transform("skewX(45)").apply(0.0, 1.0).0, 1.0));
        assert!(close(transform("skewY(45)").apply(1.0, 0.0).1, 1.0));
        assert_eq!(transform("nonsense(1)"), Affine::IDENTITY);
        assert_eq!(transform("translate(1 2"), Affine::IDENTITY);
    }

    #[test]
    fn colours_in_every_form() {
        assert_eq!(color("#f00"), Some(Color::rgb(255, 0, 0)));
        assert_eq!(color("#00ff80"), Some(Color::rgb(0, 255, 128)));
        assert_eq!(color("#00ff8040"), Some(Color::rgba(0, 255, 128, 64)));
        assert_eq!(color("rgb(10, 20 ,30)"), Some(Color::rgb(10, 20, 30)));
        assert_eq!(color("rgb(300, -5, 0)"), Some(Color::rgb(255, 0, 0)));
        assert_eq!(color("orange"), Some(Color::rgb(255, 165, 0)));
        assert_eq!(color("#12"), None);
        assert_eq!(color("#gg0000"), None);
        assert_eq!(color("rgb(1 2)"), None);
        assert_eq!(color("nope"), None);
    }

    #[test]
    fn a_shape_with_a_stroke_scales_its_width_by_the_transform() {
        let s = Svg::parse(
            r##"<svg viewBox="0 0 10 10"><g transform="scale(3)"><line x2="1" stroke="#000" stroke-width="2"/></g></svg>"##,
        )
        .unwrap();
        assert!(close(s.shapes[0].stroke_width, 6.0));
        assert_eq!(
            s.shapes[0].fill,
            Paint::Color(Color::BLACK),
            "a line has the default fill"
        );
        assert_eq!(s.shapes[0].path[1], Seg::Line(3.0, 0.0));
    }

    #[test]
    fn what_is_skipped_draws_nothing_and_does_not_hide_what_follows() {
        let s = Svg::parse(
            r##"<svg viewBox="0 0 10 10"><defs><rect width="9" height="9"/><g><rect width="9" height="9"/></g></defs>
            <text>hi</text><rect width="1" height="1" fill="red"/><rect width="0" height="5"/><circle r="0"/><polygon points="1 1"/></svg>"##,
        )
        .unwrap();
        assert_eq!(s.shapes.len(), 1, "{:?}", s.shapes);
    }

    #[test]
    fn rects_with_one_radius_or_both_and_polylines_and_ellipses() {
        let s = Svg::parse(
            r##"<svg viewBox="0 0 10 10"><rect width="4" height="4" rx="1"/><rect width="4" height="4" ry="1"/>
            <rect width="4" height="4" rx="1" ry="2"/><polyline points="0,0 1,1 2,0" fill="none"/><ellipse rx="2" ry="1"/></svg>"##,
        )
        .unwrap();
        assert_eq!(s.shapes.len(), 5);
        assert_eq!(
            s.shapes[0].path,
            geom::rounded_rect(0.0, 0.0, 4.0, 4.0, 1.0, 1.0)
        );
        assert_eq!(
            s.shapes[1].path,
            geom::rounded_rect(0.0, 0.0, 4.0, 4.0, 1.0, 1.0)
        );
        assert_eq!(
            s.shapes[2].path,
            geom::rounded_rect(0.0, 0.0, 4.0, 4.0, 1.0, 2.0)
        );
        assert_eq!(s.shapes[3].path.len(), 3, "a polyline is not closed");
        assert_eq!(s.shapes[3].fill, Paint::None);
    }

    #[test]
    fn the_view_box_origin_moves_the_picture_and_quoted_greater_than_signs_are_text() {
        let s = Svg::parse(
            r##"<svg viewBox="10 20 30 40"><rect x="10" y="20" width="1" height="1" data-x='a>b' fill="#fff"/></svg>"##,
        )
        .unwrap();
        assert_eq!((s.width, s.height), (30.0, 40.0));
        assert_eq!(s.shapes[0].path[0], Seg::Move(0.0, 0.0));
        let s = Svg::parse(r##"<svg width="12px" height="8"><rect width="1" height="1"/></svg>"##)
            .unwrap();
        assert_eq!((s.width, s.height), (12.0, 8.0));
    }

    #[test]
    fn only_the_first_svg_sizes_the_picture_and_comments_may_hold_a_greater_than_sign() {
        let s = Svg::parse(r##"<svg viewBox="0 0 10 10"><svg viewBox="0 0 99 99"/><rect width="1" height="1"/></svg>"##)
            .unwrap();
        assert_eq!((s.width, s.height), (10.0, 10.0));
        let s = Svg::parse(
            r##"<svg viewBox="0 0 10 10"><!-- a > b <rect width="5" height="5"/> --><rect width="1" height="1"/></svg>"##,
        )
        .unwrap();
        assert_eq!(s.shapes.len(), 1, "what is in the comment is not drawn");
        let s = Svg::parse(r##"<svg viewBox="0 0 0 0" width="10" height="7"/>"##).unwrap();
        assert_eq!(
            (s.width, s.height),
            (10.0, 7.0),
            "an empty view box falls back to the size"
        );
    }

    #[test]
    fn opacity_multiplies_down_a_transform_composes_down_and_inherit_and_what_is_not_understood_keep_the_parents_fill()
     {
        let s = Svg::parse(
            r##"<svg viewBox="0 0 10 10"><g opacity="0.5" transform="translate(1 0)" fill="#f00">
              <rect width="1" height="1" opacity="0.5" transform="translate(0 2)"/>
              <rect width="1" height="1" fill="inherit"/><rect width="1" height="1" fill="url(#g)"/></g></svg>"##,
        )
        .unwrap();
        let a = match s.shapes[0].fill {
            Paint::Color(c) => c.a,
            p => panic!("{p:?}"),
        };
        assert_eq!(a, 64, "half of half of 255");
        assert_eq!(s.shapes[0].path[0], Seg::Move(1.0, 2.0), "both transforms");
        assert_eq!(
            s.shapes[1].fill,
            Paint::Color(Color::rgba(255, 0, 0, 128)),
            "inherit"
        );
        assert_eq!(
            s.shapes[2].fill,
            Paint::Color(Color::rgba(255, 0, 0, 128)),
            "a gradient is not read: the parent's fill"
        );
    }

    #[test]
    fn a_quoted_value_may_hold_either_quote_and_a_greater_than_sign() {
        let s = Svg::parse(r##"<svg viewBox="0 0 10 10"><rect width="1" height="1" data-x='a>b' fill="#fff"/></svg>"##)
            .unwrap();
        assert_eq!(
            s.shapes[0].fill,
            Paint::Color(Color::WHITE),
            "the attributes after it are read"
        );
        let s = Svg::parse(r##"<svg viewBox="0 0 10 10"><rect width="1" height="1" data-x="a>b" fill='#fff'/></svg>"##)
            .unwrap();
        assert_eq!(s.shapes[0].fill, Paint::Color(Color::WHITE));
    }
}
