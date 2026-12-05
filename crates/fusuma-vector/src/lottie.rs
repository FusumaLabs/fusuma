//! A subset of Lottie (the JSON of Bodymovin / After Effects): shape layers and null layers with their transforms and parents, and
//! in them groups, rectangles, ellipses, paths, fills, strokes and transforms, every number animated by keyframes (linear, held or
//! with a cubic-bezier easing). Precompositions, images, text, solids, masks, mattes, trim paths, gradients, repeaters, effects and
//! expressions are skipped, not refused.

use fusuma_render::{Color, Rect, Renderer};

use crate::paths::{OnRenderer, Paths};

use crate::geom::{self, Affine, Seg};
use crate::json::{self, Value};

/// The most layers and the most items in a group that are read.
pub const MAX_ITEMS: usize = 4096;
/// The deepest nesting of groups that is followed.
const MAX_DEPTH: usize = 16;

/// One keyframe: the time, the value, and how to get to the next.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    t: f32,
    v: [f32; 4],
    n: usize,
    hold: bool,
    /// The bezier handles `(out.x, out.y, in.x, in.y)`.
    bez: [f32; 4],
}

/// A number or a few numbers that may be animated.
#[derive(Clone, Debug, PartialEq)]
struct Prop {
    keys: Vec<Key>,
}

impl Prop {
    fn fixed(v: &[f32]) -> Self {
        let mut a = [0.0; 4];
        for (d, s) in a.iter_mut().zip(v) {
            *d = *s;
        }
        Self {
            keys: vec![Key {
                t: 0.0,
                v: a,
                n: v.len().min(4),
                hold: true,
                bez: [0.0; 4],
            }],
        }
    }

    /// The value at `frame`.
    fn at(&self, frame: f32) -> [f32; 4] {
        let Some(first) = self.keys.first() else {
            return [0.0; 4];
        };
        if self.keys.len() == 1 || frame <= first.t {
            return first.v;
        }
        let Some(last) = self.keys.last() else {
            return first.v;
        };
        if frame >= last.t {
            return last.v;
        }
        let k = self.keys.iter().rposition(|k| k.t <= frame).unwrap_or(0);
        let (a, b) = (&self.keys[k], &self.keys[k + 1]);
        if a.hold || b.t <= a.t {
            return a.v;
        }
        let x = (frame - a.t) / (b.t - a.t);
        let e = ease(a.bez, x);
        let mut out = a.v;
        for i in 0..a.n.min(b.n) {
            out[i] = a.v[i] + (b.v[i] - a.v[i]) * e;
        }
        out
    }

    fn one(&self, frame: f32, default: f32) -> f32 {
        if self.keys.is_empty() {
            default
        } else {
            self.at(frame)[0]
        }
    }
}

/// The cubic-bezier easing `(x1, y1, x2, y2)` at `x` (0 to 1): solves for the curve's parameter, then reads its height.
fn ease(h: [f32; 4], x: f32) -> f32 {
    let [x1, y1, x2, y2] = h;
    if x1 == y1 && x2 == y2 {
        return x;
    }
    let bez = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

/// A bezier path of vertices with the handles in and out of each.
#[derive(Clone, Debug, PartialEq)]
struct BezPath {
    closed: bool,
    v: Vec<[f32; 2]>,
    i: Vec<[f32; 2]>,
    o: Vec<[f32; 2]>,
}

impl BezPath {
    fn segs(&self) -> Vec<Seg> {
        let n = self.v.len().min(self.i.len()).min(self.o.len());
        if n == 0 {
            return Vec::new();
        }
        let mut out = vec![Seg::Move(self.v[0][0], self.v[0][1])];
        let curve = |from: usize, to: usize| {
            Seg::Cubic(
                self.v[from][0] + self.o[from][0],
                self.v[from][1] + self.o[from][1],
                self.v[to][0] + self.i[to][0],
                self.v[to][1] + self.i[to][1],
                self.v[to][0],
                self.v[to][1],
            )
        };
        for k in 0..n - 1 {
            out.push(curve(k, k + 1));
        }
        if self.closed && n > 1 {
            out.push(curve(n - 1, 0));
            out.push(Seg::Close);
        }
        out
    }

    fn lerp(&self, to: &Self, e: f32) -> Self {
        let mix = |a: &[[f32; 2]], b: &[[f32; 2]]| -> Vec<[f32; 2]> {
            a.iter()
                .zip(b)
                .map(|(p, q)| [p[0] + (q[0] - p[0]) * e, p[1] + (q[1] - p[1]) * e])
                .collect()
        };
        Self {
            closed: self.closed,
            v: mix(&self.v, &to.v),
            i: mix(&self.i, &to.i),
            o: mix(&self.o, &to.o),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct PathKey {
    t: f32,
    path: BezPath,
    hold: bool,
    bez: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
struct PathProp {
    keys: Vec<PathKey>,
}

impl PathProp {
    fn at(&self, frame: f32) -> Option<BezPath> {
        let first = self.keys.first()?;
        let last = self.keys.last()?;
        if self.keys.len() == 1 || frame <= first.t {
            return Some(first.path.clone());
        }
        if frame >= last.t {
            return Some(last.path.clone());
        }
        let k = self.keys.iter().rposition(|k| k.t <= frame).unwrap_or(0);
        let (a, b) = (&self.keys[k], &self.keys[k + 1]);
        if a.hold || b.t <= a.t {
            return Some(a.path.clone());
        }
        Some(
            a.path
                .lerp(&b.path, ease(a.bez, (frame - a.t) / (b.t - a.t))),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Transform {
    anchor: Prop,
    pos: Prop,
    scale: Prop,
    rot: Prop,
    opacity: Prop,
}

impl Transform {
    fn identity() -> Self {
        Self {
            anchor: Prop::fixed(&[0.0, 0.0]),
            pos: Prop::fixed(&[0.0, 0.0]),
            scale: Prop::fixed(&[100.0, 100.0]),
            rot: Prop::fixed(&[0.0]),
            opacity: Prop::fixed(&[100.0]),
        }
    }

    fn matrix(&self, frame: f32) -> Affine {
        let (a, p, s) = (
            self.anchor.at(frame),
            self.pos.at(frame),
            self.scale.at(frame),
        );
        Affine::translate(p[0], p[1])
            .then_after(Affine::rotate(self.rot.one(frame, 0.0)))
            .then_after(Affine::scale(s[0] / 100.0, s[1] / 100.0))
            .then_after(Affine::translate(-a[0], -a[1]))
    }

    fn alpha(&self, frame: f32) -> f32 {
        (self.opacity.one(frame, 100.0) / 100.0).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Item {
    Group(Vec<Item>),
    Rect { p: Prop, s: Prop, r: Prop },
    Ellipse { p: Prop, s: Prop },
    Path(PathProp),
    Fill { c: Prop, o: Prop },
    Stroke { c: Prop, o: Prop, w: Prop },
    Transform(Transform),
}

#[derive(Clone, Debug, PartialEq)]
struct Layer {
    ind: i64,
    parent: Option<i64>,
    ip: f32,
    op: f32,
    ks: Transform,
    items: Vec<Item>,
}

/// A parsed animation.
#[derive(Clone, Debug, PartialEq)]
pub struct Lottie {
    /// The width of the composition.
    pub width: f32,
    /// The height of the composition.
    pub height: f32,
    /// Frames per second.
    pub frame_rate: f32,
    /// The first frame.
    pub in_point: f32,
    /// The frame it ends before.
    pub out_point: f32,
    layers: Vec<Layer>,
}

impl Lottie {
    /// Reads an animation from its JSON.
    ///
    /// # Errors
    /// A message when the text is not JSON or has no size, frame rate or frames.
    pub fn parse(text: &str) -> Result<Self, String> {
        let doc = json::parse(text)?;
        let n = |k: &str| doc.get(k).and_then(Value::num).map(|v| v as f32);
        let (Some(width), Some(height), Some(fr), Some(ip), Some(op)) =
            (n("w"), n("h"), n("fr"), n("ip"), n("op"))
        else {
            return Err("an animation needs w, h, fr, ip and op".into());
        };
        if width <= 0.0 || height <= 0.0 || fr <= 0.0 || op <= ip {
            return Err("the size, the frame rate and the frames must be positive".into());
        }
        let mut layers = Vec::new();
        for l in doc
            .get("layers")
            .and_then(Value::arr)
            .unwrap_or(&[])
            .iter()
            .take(MAX_ITEMS)
        {
            if let Some(layer) = layer_of(l, ip, op) {
                layers.push(layer);
            }
        }
        Ok(Self {
            width,
            height,
            frame_rate: fr,
            in_point: ip,
            out_point: op,
            layers,
        })
    }

    /// How long it plays, in milliseconds.
    #[must_use]
    pub fn duration_ms(&self) -> u32 {
        ((self.out_point - self.in_point) / self.frame_rate * 1000.0).round() as u32
    }

    /// The frame at `time_ms` after the start; with `looped` it starts again at the end, otherwise it stays on the last frame.
    #[must_use]
    pub fn frame_at(&self, time_ms: u32, looped: bool) -> f32 {
        let span = self.out_point - self.in_point;
        let f = time_ms as f32 * self.frame_rate / 1000.0;
        let f = if looped {
            f % span
        } else {
            f.min(span - 0.001)
        };
        self.in_point + f
    }

    /// Draws `frame` to fit in `rect` (the whole composition, centred, the proportions kept).
    ///
    /// # Errors
    /// The renderer's error.
    pub fn draw<R: Renderer>(&self, r: &mut R, rect: Rect, frame: f32) -> Result<(), R::Error> {
        self.draw_paths(&mut OnRenderer(r), rect, frame)
    }

    /// Like [`draw`](Self::draw), onto anything that takes paths (see [`Paths`]).
    ///
    /// # Errors
    /// The target's error.
    pub fn draw_paths<P: Paths>(&self, r: &mut P, rect: Rect, frame: f32) -> Result<(), P::Error> {
        if rect.is_empty() {
            return Ok(());
        }
        let k = (rect.w as f32 / self.width).min(rect.h as f32 / self.height);
        let (ox, oy) = (
            rect.x as f32 + (rect.w as f32 - self.width * k) / 2.0,
            rect.y as f32 + (rect.h as f32 - self.height * k) / 2.0,
        );
        let fit = Affine::translate(ox, oy).then_after(Affine::scale(k, k));
        // The first layer is on top: draw from the last.
        for layer in self.layers.iter().rev() {
            if frame < layer.ip || frame >= layer.op {
                continue;
            }
            let at = fit.then_after(self.chain(layer, frame));
            draw_items(r, &layer.items, frame, &at, layer.ks.alpha(frame), 0)?;
        }
        Ok(())
    }

    /// The layer's transform with its parents' (a chain no longer than 8 is followed).
    fn chain(&self, layer: &Layer, frame: f32) -> Affine {
        let mut at = layer.ks.matrix(frame);
        let mut parent = layer.parent;
        for _ in 0..8 {
            let Some(p) = parent.and_then(|id| self.layers.iter().find(|l| l.ind == id)) else {
                break;
            };
            at = p.ks.matrix(frame).then_after(at);
            parent = p.parent;
        }
        at
    }
}

fn draw_items<P: Paths>(
    r: &mut P,
    items: &[Item],
    frame: f32,
    at: &Affine,
    alpha: f32,
    depth: usize,
) -> Result<(), P::Error> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    // The group's own transform and opacity come from its `tr`.
    let (at, alpha) = match items.iter().find_map(|i| match i {
        Item::Transform(t) => Some(t),
        _ => None,
    }) {
        Some(t) => (at.then_after(t.matrix(frame)), alpha * t.alpha(frame)),
        None => (*at, alpha),
    };
    let mut shapes: Vec<Vec<Seg>> = Vec::new();
    for it in items {
        match it {
            Item::Rect { p, s, r } => {
                let (p, s) = (p.at(frame), s.at(frame));
                shapes.push(geom::rounded_rect(
                    p[0] - s[0] / 2.0,
                    p[1] - s[1] / 2.0,
                    s[0],
                    s[1],
                    r.one(frame, 0.0),
                    r.one(frame, 0.0),
                ));
            }
            Item::Ellipse { p, s } => {
                let (p, s) = (p.at(frame), s.at(frame));
                shapes.push(geom::ellipse(p[0], p[1], s[0] / 2.0, s[1] / 2.0));
            }
            Item::Path(path) => {
                if let Some(b) = path.at(frame) {
                    shapes.push(b.segs());
                }
            }
            _ => {}
        }
    }
    let cmds: Vec<Vec<fusuma_render::PathCmd>> =
        shapes.iter().map(|s| geom::to_cmds(s, &at)).collect();
    // The last item is the bottom one.
    for it in items.iter().rev() {
        match it {
            Item::Fill { c, o } => {
                let color = color_of(c.at(frame), alpha * o.one(frame, 100.0) / 100.0);
                for p in &cmds {
                    r.fill_path(p, color)?;
                }
            }
            Item::Stroke { c, o, w } => {
                let color = color_of(c.at(frame), alpha * o.one(frame, 100.0) / 100.0);
                let width = geom::round(w.one(frame, 1.0) * at.mean_scale()).max(1) as u32;
                for p in &cmds {
                    r.stroke_path(p, width, color)?;
                }
            }
            Item::Group(inner) => draw_items(r, inner, frame, &at, alpha, depth + 1)?,
            _ => {}
        }
    }
    Ok(())
}

fn color_of(c: [f32; 4], alpha: f32) -> Color {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgba(b(c[0]), b(c[1]), b(c[2]), b(alpha))
}

fn layer_of(v: &Value, ip: f32, op: f32) -> Option<Layer> {
    // 4 is a shape layer, 3 a null (only a parent for the others); the rest are not drawn.
    let ty = v.get("ty")?.num()? as i64;
    if ty != 4 && ty != 3 {
        return None;
    }
    let f = |k: &str, d: f32| v.get(k).and_then(Value::num).map_or(d, |n| n as f32);
    let items = match v.get("shapes").and_then(Value::arr) {
        Some(s) if ty == 4 => items_of(s, 0),
        _ => Vec::new(),
    };
    Some(Layer {
        ind: v.get("ind").and_then(Value::num).map_or(-1, |n| n as i64),
        parent: v.get("parent").and_then(Value::num).map(|n| n as i64),
        ip: f("ip", ip),
        op: f("op", op),
        ks: v.get("ks").map_or_else(Transform::identity, transform_of),
        items,
    })
}

fn items_of(list: &[Value], depth: usize) -> Vec<Item> {
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    list.iter()
        .take(MAX_ITEMS)
        .filter_map(|v| item_of(v, depth))
        .collect()
}

fn item_of(v: &Value, depth: usize) -> Option<Item> {
    let prop = |k: &str, d: &[f32]| v.get(k).and_then(prop_of).unwrap_or_else(|| Prop::fixed(d));
    Some(match v.get("ty")?.str()? {
        "gr" => Item::Group(items_of(v.get("it")?.arr()?, depth + 1)),
        "rc" => Item::Rect {
            p: prop("p", &[0.0, 0.0]),
            s: prop("s", &[0.0, 0.0]),
            r: prop("r", &[0.0]),
        },
        "el" => Item::Ellipse {
            p: prop("p", &[0.0, 0.0]),
            s: prop("s", &[0.0, 0.0]),
        },
        "sh" => Item::Path(path_prop_of(v.get("ks")?)?),
        "fl" => Item::Fill {
            c: prop("c", &[0.0, 0.0, 0.0, 1.0]),
            o: prop("o", &[100.0]),
        },
        "st" => Item::Stroke {
            c: prop("c", &[0.0, 0.0, 0.0, 1.0]),
            o: prop("o", &[100.0]),
            w: prop("w", &[1.0]),
        },
        "tr" => Item::Transform(transform_of(v)),
        _ => return None,
    })
}

fn transform_of(v: &Value) -> Transform {
    let id = Transform::identity();
    let prop = |k: &str, d: Prop| v.get(k).and_then(prop_of).unwrap_or(d);
    Transform {
        anchor: prop("a", id.anchor),
        pos: prop("p", id.pos),
        scale: prop("s", id.scale),
        rot: prop("r", id.rot),
        opacity: prop("o", id.opacity),
    }
}

fn floats(v: &Value) -> Option<Vec<f32>> {
    match v {
        Value::Num(n) => Some(vec![*n as f32]),
        Value::Arr(a) => a.iter().map(|x| x.num().map(|n| n as f32)).collect(),
        _ => None,
    }
}

/// The first number of a handle that is a number or an array of them.
fn handle(v: Option<&Value>, key: &str, d: f32) -> f32 {
    v.and_then(|h| h.get(key))
        .and_then(|x| match x {
            Value::Num(n) => Some(*n as f32),
            Value::Arr(a) => a.first().and_then(Value::num).map(|n| n as f32),
            _ => None,
        })
        .unwrap_or(d)
}

fn bez_of(k: &Value) -> [f32; 4] {
    let (o, i) = (k.get("o"), k.get("i"));
    [
        handle(o, "x", 0.0),
        handle(o, "y", 0.0),
        handle(i, "x", 1.0),
        handle(i, "y", 1.0),
    ]
}

/// A property: `{ "a": 0, "k": value }` or `{ "a": 1, "k": [keyframes] }`.
fn prop_of(v: &Value) -> Option<Prop> {
    let k = v.get("k")?;
    let animated = v.get("a").and_then(Value::num).is_some_and(|a| a != 0.0)
        && k.arr()
            .is_some_and(|a| a.first().is_some_and(|f| f.get("t").is_some()));
    if !animated {
        return Some(Prop::fixed(&floats(k)?));
    }
    let list = k.arr()?;
    let mut keys = Vec::new();
    for (idx, key) in list.iter().enumerate().take(MAX_ITEMS) {
        let t = key.get("t")?.num()? as f32;
        // The last keyframe of older files has no start value: the end of the one before is used.
        let s = key.get("s").and_then(floats).or_else(|| {
            idx.checked_sub(1)
                .and_then(|p| list[p].get("e"))
                .and_then(floats)
        })?;
        let mut a = [0.0; 4];
        for (d, x) in a.iter_mut().zip(&s) {
            *d = *x;
        }
        keys.push(Key {
            t,
            v: a,
            n: s.len().min(4),
            hold: key.get("h").and_then(Value::num).is_some_and(|h| h != 0.0),
            bez: bez_of(key),
        });
    }
    (!keys.is_empty()).then_some(Prop { keys })
}

fn pairs(v: Option<&Value>) -> Option<Vec<[f32; 2]>> {
    v?.arr()?
        .iter()
        .take(MAX_ITEMS)
        .map(|p| {
            let a = p.arr()?;
            Some([a.first()?.num()? as f32, a.get(1)?.num()? as f32])
        })
        .collect()
}

fn bez_path_of(v: &Value) -> Option<BezPath> {
    Some(BezPath {
        closed: matches!(v.get("c"), Some(Value::Bool(true))),
        v: pairs(v.get("v"))?,
        i: pairs(v.get("i"))?,
        o: pairs(v.get("o"))?,
    })
}

fn path_prop_of(v: &Value) -> Option<PathProp> {
    let k = v.get("k")?;
    let animated = v.get("a").and_then(Value::num).is_some_and(|a| a != 0.0)
        && k.arr()
            .is_some_and(|a| a.first().is_some_and(|f| f.get("t").is_some()));
    if !animated {
        return Some(PathProp {
            keys: vec![PathKey {
                t: 0.0,
                path: bez_path_of(k)?,
                hold: true,
                bez: [0.0; 4],
            }],
        });
    }
    let mut keys = Vec::new();
    for key in k.arr()?.iter().take(MAX_ITEMS) {
        let s = key.get("s")?.arr()?.first()?;
        keys.push(PathKey {
            t: key.get("t")?.num()? as f32,
            path: bez_path_of(s)?,
            hold: key.get("h").and_then(Value::num).is_some_and(|h| h != 0.0),
            bez: bez_of(key),
        });
    }
    (!keys.is_empty()).then_some(PathProp { keys })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prop(json: &str) -> Prop {
        prop_of(&json::parse(json).unwrap()).unwrap()
    }

    #[test]
    fn a_fixed_value_is_a_number_or_an_array() {
        assert_eq!(prop(r#"{"a":0,"k":50}"#).at(7.0)[0], 50.0);
        assert_eq!(prop(r#"{"a":0,"k":[1,2,3]}"#).at(7.0), [1.0, 2.0, 3.0, 0.0]);
        assert_eq!(
            prop(r#"{"a":1,"k":[1,2]}"#).at(0.0)[1],
            2.0,
            "marked animated but no keyframes: fixed"
        );
        assert!(prop_of(&json::parse(r#"{"a":0}"#).unwrap()).is_none());
        assert!(prop_of(&json::parse(r#"{"a":0,"k":"x"}"#).unwrap()).is_none());
    }

    #[test]
    fn keyframes_interpolate_linearly_hold_and_clamp_at_the_ends() {
        let p = prop(
            r#"{"a":1,"k":[{"t":10,"s":[0,100]},{"t":20,"s":[10,0],"h":1},{"t":30,"s":[50,50]}]}"#,
        );
        assert_eq!(p.at(0.0), [0.0, 100.0, 0.0, 0.0], "before the first");
        assert_eq!(p.at(15.0)[..2], [5.0, 50.0], "half way, linear");
        assert_eq!(p.at(25.0)[..2], [10.0, 0.0], "held until the next");
        assert_eq!(p.at(30.0)[..2], [50.0, 50.0], "at the last");
        assert_eq!(p.at(99.0)[..2], [50.0, 50.0], "after the last");
        assert_eq!(p.at(10.0)[..2], [0.0, 100.0], "at a key it is the key");
        assert!(p.at(19.999)[0] > 9.9);
    }

    #[test]
    fn easing_curves_start_slow_or_end_slow_and_linear_handles_are_linear() {
        let slow_start = prop(
            r#"{"a":1,"k":[{"t":0,"s":[0],"o":{"x":[0.8],"y":[0]},"i":{"x":[1],"y":[1]}},{"t":10,"s":[100]}]}"#,
        );
        let fast_start = prop(
            r#"{"a":1,"k":[{"t":0,"s":[0],"o":{"x":0,"y":1},"i":{"x":0.2,"y":1}},{"t":10,"s":[100]}]}"#,
        );
        assert!(slow_start.at(3.0)[0] < 10.0, "{}", slow_start.at(3.0)[0]);
        assert!(fast_start.at(3.0)[0] > 60.0, "{}", fast_start.at(3.0)[0]);
        assert!((slow_start.at(9.99)[0] - 100.0).abs() < 2.0);
        assert!(
            (ease([0.3, 0.3, 0.7, 0.7], 0.4) - 0.4).abs() < 1e-6,
            "equal handles are the diagonal"
        );
        assert!(
            (ease([0.42, 0.0, 0.58, 1.0], 0.5) - 0.5).abs() < 0.01,
            "ease in out is 0.5 in the middle"
        );
        assert!(ease([0.42, 0.0, 0.58, 1.0], 0.2) < 0.2);
        assert!(ease([0.0, 1.0, 1.0, 0.0], 0.0).abs() < 1e-3);
    }

    #[test]
    fn a_key_with_fewer_numbers_than_the_next_keeps_the_extra_ones() {
        let p = prop(r#"{"a":1,"k":[{"t":0,"s":[0,80]},{"t":10,"s":[10]}]}"#);
        assert_eq!(
            p.at(5.0)[..2],
            [5.0, 80.0],
            "the second number has nothing to go to"
        );
        let p = prop(r#"{"a":1,"k":[{"t":0,"s":[0]},{"t":10,"s":[10,99]}]}"#);
        assert_eq!(p.at(5.0)[..2], [5.0, 0.0], "and the other way round");
    }

    #[test]
    fn the_end_value_of_an_older_file_is_the_last_keys_start() {
        let p = prop(r#"{"a":1,"k":[{"t":0,"s":[0],"e":[40]},{"t":10}]}"#);
        assert_eq!(p.at(10.0)[0], 40.0);
        assert_eq!(p.at(5.0)[0], 20.0);
    }

    #[test]
    fn a_transform_is_anchor_scale_rotation_then_position_and_opacity_is_a_fraction() {
        let t = transform_of(
            &json::parse(
                r#"{"a":{"a":0,"k":[10,10]},"p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[200,200]},"r":{"a":0,"k":90},"o":{"a":0,"k":25}}"#,
            )
            .unwrap(),
        );
        // The anchor is taken to the origin, scaled by 2, turned a quarter, moved to the position.
        let (x, y) = t.matrix(0.0).apply(10.0, 10.0);
        assert!(
            (x - 50.0).abs() < 1e-3 && (y - 50.0).abs() < 1e-3,
            "the anchor lands on the position: {x} {y}"
        );
        let (x, y) = t.matrix(0.0).apply(11.0, 10.0);
        assert!(
            (x - 50.0).abs() < 1e-3 && (y - 52.0).abs() < 1e-3,
            "one unit right is two units down: {x} {y}"
        );
        assert_eq!(t.alpha(0.0), 0.25);
        assert_eq!(Transform::identity().matrix(3.0), Affine::IDENTITY);
        assert_eq!(Transform::identity().alpha(0.0), 1.0);
    }

    #[test]
    fn a_bezier_path_is_a_curve_per_edge_and_closes_back() {
        let p = bez_path_of(
            &json::parse(r#"{"c":true,"v":[[0,0],[10,0],[10,10]],"i":[[0,0],[-1,0],[0,-1]],"o":[[1,0],[0,1],[0,0]]}"#).unwrap(),
        )
        .unwrap();
        let s = p.segs();
        assert_eq!(s[0], Seg::Move(0.0, 0.0));
        assert_eq!(s[1], Seg::Cubic(1.0, 0.0, 9.0, 0.0, 10.0, 0.0));
        assert_eq!(
            s[3],
            Seg::Cubic(10.0, 10.0, 0.0, 0.0, 0.0, 0.0),
            "the closing edge"
        );
        assert_eq!(*s.last().unwrap(), Seg::Close);
        let open = BezPath {
            closed: false,
            ..p.clone()
        };
        assert_eq!(
            open.segs().len(),
            3,
            "an open path has no closing edge or Close"
        );
        assert!(
            BezPath {
                closed: true,
                v: vec![],
                i: vec![],
                o: vec![]
            }
            .segs()
            .is_empty()
        );
        assert_eq!(
            BezPath {
                closed: true,
                v: vec![[1.0, 1.0]],
                i: vec![[0.0, 0.0]],
                o: vec![[0.0, 0.0]]
            }
            .segs()
            .len(),
            1
        );
    }

    #[test]
    fn the_frame_at_a_time_loops_or_stays_and_the_duration_is_in_milliseconds() {
        let l = Lottie::parse(r#"{"fr":10,"ip":5,"op":25,"w":10,"h":10,"layers":[]}"#).unwrap();
        assert_eq!(l.duration_ms(), 2000);
        assert_eq!(l.frame_at(0, false), 5.0);
        assert_eq!(l.frame_at(500, false), 10.0);
        assert!(l.frame_at(9999, false) < 25.0 && l.frame_at(9999, false) > 24.9);
        assert_eq!(
            l.frame_at(2500, true),
            10.0,
            "looped: 2.5 s is half a second in"
        );
        assert_eq!(l.frame_at(2000, true), 5.0);
    }

    #[test]
    fn layers_and_items_that_are_not_understood_are_skipped_and_the_depth_is_bounded() {
        let l = Lottie::parse(
            r#"{"fr":10,"ip":0,"op":10,"w":10,"h":10,"layers":[{"ty":0},{"ty":4,"shapes":[{"ty":"tm"},{"ty":"gr"}]},{"ty":4},{"nope":1}]}"#,
        )
        .unwrap();
        assert_eq!(
            l.layers.len(),
            2,
            "two shape layers; the precomp and the nameless one are out"
        );
        let nest = |n: usize| {
            let mut deep = String::from(r#"{"ty":"rc"}"#);
            for _ in 0..n {
                deep = format!(r#"{{"ty":"gr","it":[{deep}]}}"#);
            }
            format!(
                r#"{{"fr":10,"ip":0,"op":10,"w":10,"h":10,"layers":[{{"ty":4,"shapes":[{deep}]}}]}}"#
            )
        };
        assert!(
            Lottie::parse(&nest(20)).is_ok(),
            "deeper than the items are followed, but within what JSON reads"
        );
        assert!(
            Lottie::parse(&nest(40)).is_err(),
            "deeper than JSON is read"
        );
    }
}
