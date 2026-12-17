//! Decoration a theme asks for besides colours and shapes: corner ticks, a diagonal hatch, a dotted track and a
//! progress bar that runs round the edge of a frame. All integers and straight lines, so it draws the same on every
//! renderer, and each piece has a plain form for a screen that shows no greys (see [`Decor::flat`]).

use fusuma_render::{Color, PathCmd, Point, Rect, Renderer};

/// A deterministic scene behind the page. A host may leave it absent or opt into the design's soft colour blobs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    /// No scene is painted.
    #[default]
    None,
    /// Soft blobs derived from the theme's colours.
    Blobs,
}

/// Which decorations a theme draws. A length of 0 switches that one off, so [`Decor::NONE`] draws nothing and every
/// other theme is unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decor {
    /// Length in pixels of each arm of the corner ticks drawn on panels, cards and dialogs; 0 for none.
    pub ticks: u32,
    /// Distance in pixels between the lines of the diagonal hatch on the chosen item or tab; 0 for a plain fill.
    pub hatch: u32,
    /// Distance in pixels between the dots of the unfilled part of a progress bar; 0 for a plain track.
    pub dots: u32,
    /// A progress widget that has room on all four sides (taller than twice the track) is drawn round its edge,
    /// clockwise from the top left, instead of along its middle.
    pub frame: bool,
    /// Distance in pixels from the edge of a card or dialog to a second, thin outline inside it, like the frame of a
    /// shoji screen; 0 for none.
    pub lattice: u32,
    /// Width in pixels of the bar on the left edge of the chosen list item, in the main action's colour; 0 for none.
    pub bar: u32,
    /// Cards (a surface or a raised surface) get a thin outline even without ticks or a lattice.
    pub outline: bool,
    /// Hide splitter lines at rest; hover, drag and keyboard focus still reveal the handle.
    pub quiet_splitter: bool,
    /// Flatten raised page cards while retaining elevation on floating panels.
    pub flat_cards: bool,
    /// Scene suggested to a host; the tree paints none until the host opts in with `Tree::set_backdrop`.
    pub backdrop: Backdrop,
    /// Treat ordinary page cards as frosted surfaces.
    pub frost_panels: bool,
    /// Minimum tint opacity on frosted surfaces, in 255ths.
    pub frost_floor: u8,
    /// Saturation of the backdrop in thousandths (1000 is unchanged).
    pub frost_saturation: u16,
    /// Opacity of the 1 px upper-left edge light; zero switches it and the inner glow off.
    pub edge_light: u8,
    /// How far frosted glass blurs what is behind it, in pixels (`Surface::Frost`); 0 is clear glass.
    pub frost_blur: u8,
    /// How much of the card colour lies over the blur, 0 to 255 (255 is solid, no glass).
    pub frost_tint: u8,
    /// Whether a loading placeholder (`FxKind::Loading`) is the chase around the border (true) or the shimmer band (false).
    pub chase_loading: bool,
    /// What the item just chosen (a list row, a tab) does for a third of a second; `SelectFx::None` (every design's default)
    /// leaves it still.
    pub select_fx: crate::select_fx::SelectFx,
}

impl Decor {
    /// No decoration: every widget is as the tokens say.
    pub const NONE: Self = Self {
        ticks: 0,
        hatch: 0,
        dots: 0,
        frame: false,
        lattice: 0,
        bar: 0,
        outline: false,
        quiet_splitter: false,
        flat_cards: false,
        backdrop: Backdrop::None,
        frost_panels: false,
        frost_floor: 0,
        frost_saturation: 1000,
        edge_light: 0,
        frost_blur: 6,
        frost_tint: 140,
        chase_loading: false,
        select_fx: crate::select_fx::SelectFx::None,
    };

    /// This decoration for a glass that shows no greys (e-paper, a memory LCD): what is made of lines (ticks, the frame)
    /// stays, what needs a fine pattern (hatch, dots) becomes a solid fill.
    #[must_use]
    pub const fn flat(self) -> Self {
        Self {
            hatch: 0,
            dots: 0,
            ..self
        }
    }
}

/// The two arms of a tick at each corner of `r`, `arm` long and `w` thick, inside the rectangle. A square corner gets two
/// straight arms; a round one gets the arms along the edges and, between them, an arc that follows the curve, so the highlight
/// is a line that runs round the corner; a cut or scooped corner gets none.
pub(crate) fn ticks<R: Renderer>(
    r: &mut R,
    rect: Rect,
    arm: u32,
    w: u32,
    color: Color,
    corners: fusuma_render::Corners,
) -> Result<(), R::Error> {
    use fusuma_render::{CornerKind, CornerSet as C};
    if arm == 0 || rect.w < arm.saturating_mul(2) || rect.h < arm.saturating_mul(2) {
        return Ok(());
    }
    let w = w.max(1);
    let size = corners.size.min(rect.w / 2).min(rect.h / 2);
    let (x0, y0) = (i64::from(rect.x), i64::from(rect.y));
    let (x1, y1) = (x0 + i64::from(rect.w), y0 + i64::from(rect.h));
    let (wi, ai, si) = (i64::from(w), i64::from(arm), i64::from(size));
    // Each corner: the point, the direction of travel arriving at it and leaving it (clockwise), as in `Corners`.
    let all = [
        (C::TOP_LEFT, (x0, y0), (0, -1), (1, 0)),
        (C::TOP_RIGHT, (x1, y0), (1, 0), (0, 1)),
        (C::BOTTOM_RIGHT, (x1, y1), (0, 1), (-1, 0)),
        (C::BOTTOM_LEFT, (x0, y1), (-1, 0), (0, -1)),
    ];
    let pt = |x: i64, y: i64| Point::new(x as i32, y as i32);
    // A bar from `p` along `d` for `len`, `w` thick towards `n`.
    let bar = |r: &mut R, p: (i64, i64), d: (i64, i64), n: (i64, i64), len: i64| {
        let q = (p.0 + d.0 * len + n.0 * wi, p.1 + d.1 * len + n.1 * wi);
        let (xa, xb) = (p.0.min(q.0), p.0.max(q.0));
        let (ya, yb) = (p.1.min(q.1), p.1.max(q.1));
        r.fill_rect(
            Rect::new(xa as i32, ya as i32, (xb - xa) as u32, (yb - ya) as u32),
            0,
            color,
        )
    };
    for (flag, c, u, v) in all {
        let shaped = corners.style.set.has(flag);
        let round = shaped && size > 0 && matches!(corners.style.kind, CornerKind::Round);
        if shaped && !round {
            continue;
        }
        let s = if round { si } else { 0 };
        if round && (rect.w < 2 * (arm + size) || rect.h < 2 * (arm + size)) {
            continue;
        }
        // The arm on the edge that arrives at the corner starts `s` before it, the other `s` after it, both reaching away.
        // The arriving edge runs along `u`, so its arm goes back; its inside is `v`, and the other way round.
        let a = (c.0 - u.0 * s, c.1 - u.1 * s);
        let b = (c.0 + v.0 * s, c.1 + v.1 * s);
        let nv = (-u.0, -u.1);
        let a_far = (a.0 - u.0 * ai, a.1 - u.1 * ai);
        bar(r, a_far, u, v, ai)?;
        bar(r, b, v, nv, ai)?;
        if round {
            // The ring of the curve: the outer arc, the inner one back.
            let k = si * 5523 / 10_000;
            let si2 = (si - wi).max(0);
            let k2 = si2 * 5523 / 10_000;
            let a2 = (a.0 + v.0 * wi, a.1 + v.1 * wi);
            let b2 = (b.0 + nv.0 * wi, b.1 + nv.1 * wi);
            let path = [
                PathCmd::MoveTo(pt(a.0, a.1)),
                PathCmd::CubicTo(
                    pt(a.0 + u.0 * k, a.1 + u.1 * k),
                    pt(b.0 - v.0 * k, b.1 - v.1 * k),
                    pt(b.0, b.1),
                ),
                PathCmd::LineTo(pt(b2.0, b2.1)),
                PathCmd::CubicTo(
                    pt(b2.0 - v.0 * k2, b2.1 - v.1 * k2),
                    pt(a2.0 + u.0 * k2, a2.1 + u.1 * k2),
                    pt(a2.0, a2.1),
                ),
                PathCmd::Close,
            ];
            r.fill_path(&path, color)?;
        }
    }
    Ok(())
}

/// A thin outline `inset` pixels inside `rect`, one pixel wide; nothing when it would not fit.
pub(crate) fn lattice<R: Renderer>(
    r: &mut R,
    rect: Rect,
    inset: u32,
    color: Color,
) -> Result<(), R::Error> {
    let twice = inset.saturating_mul(2);
    if inset == 0 || rect.w <= twice + 2 || rect.h <= twice + 2 {
        return Ok(());
    }
    let inner = Rect::new(
        rect.x + inset as i32,
        rect.y + inset as i32,
        rect.w - twice,
        rect.h - twice,
    );
    r.stroke_rect(inner, 0, 1, color)
}

/// The bar on the left edge of a chosen item: `w` wide, inset from the top and bottom by a sixth of the height.
pub(crate) fn side_bar<R: Renderer>(
    r: &mut R,
    rect: Rect,
    w: u32,
    color: Color,
) -> Result<(), R::Error> {
    if w == 0 || rect.is_empty() {
        return Ok(());
    }
    let pad = rect.h / 6;
    r.fill_rect(
        Rect::new(rect.x, rect.y + pad as i32, w.min(rect.w), rect.h - 2 * pad),
        0,
        color,
    )
}

/// Lines at 45 degrees, `step` pixels apart, inside `rect`.
pub(crate) fn hatch<R: Renderer>(
    r: &mut R,
    rect: Rect,
    step: u32,
    color: Color,
) -> Result<(), R::Error> {
    if step == 0 || rect.is_empty() {
        return Ok(());
    }
    let (w, h) = (rect.w as i32, rect.h as i32);
    let step = step as i32;
    // Each line runs from the bottom-left towards the top-right, `x + k - t, y + t`. Only its part inside the rectangle
    // is stroked, a pixel longer at each end so its ends fall outside, where the clip cuts them: the same picture as
    // the whole line cut by the clip, without filling rows the clip hides. Inside one clip, up to `LINES` of them
    // stroked as one path (they never touch, so it is the same picture as one at a time). Eight fit the fixed storage
    // of a renderer on a chip; a path that does not fit is drawn a line at a time.
    const LINES: usize = 8;
    let mut path = [PathCmd::Close; 2 * LINES];
    r.save()?;
    let drawn = (|| {
        r.clip(rect)?;
        let mut k = 0;
        while k < w + h {
            let mut n = 0;
            while n < LINES && k < w + h {
                // Inside the rectangle while `0 <= k - t < w` and `0 <= t <= h`.
                let (t0, t1) = ((k - w).max(0) - 1, k.min(h) + 1);
                path[2 * n] = PathCmd::MoveTo(Point::new(rect.x + k - t0, rect.y + t0));
                path[2 * n + 1] = PathCmd::LineTo(Point::new(rect.x + k - t1, rect.y + t1));
                n += 1;
                k += step;
            }
            if r.stroke_path(&path[..2 * n], 1, color).is_err() {
                for line in path[..2 * n].chunks(2) {
                    r.stroke_path(line, 1, color)?;
                }
            }
        }
        Ok(())
    })();
    r.restore()?;
    drawn
}

/// The unfilled part of a track as dots: a 1 pixel column every `step` pixels, `height` tall.
pub(crate) fn dotted<R: Renderer>(
    r: &mut R,
    track: Rect,
    from: i32,
    step: u32,
    color: Color,
) -> Result<(), R::Error> {
    let step = step.max(2) as i32;
    let mut x = from;
    while x < track.right() {
        r.fill_rect(Rect::new(x, track.y, 1, track.h), 0, color)?;
        x += step;
    }
    Ok(())
}

/// A progress bar round the edge of `rect`: the track all the way round in `track`, then `permille` thousandths of the
/// way round clockwise from the top left in `fill`, `t` pixels thick.
pub(crate) fn frame_progress<R: Renderer>(
    r: &mut R,
    rect: Rect,
    permille: u16,
    t: u32,
    fill: Color,
    track: Color,
) -> Result<(), R::Error> {
    let t = t.max(1).min(rect.w / 2).min(rect.h / 2);
    if t == 0 {
        return Ok(());
    }
    r.stroke_rect(rect, 0, t, track)?;
    let (w, h) = (i64::from(rect.w), i64::from(rect.h));
    let total = 2 * (w + h) - 4 * i64::from(t);
    let mut left = total * i64::from(permille.min(1000)) / 1000;
    let (x, y, t) = (i64::from(rect.x), i64::from(rect.y), i64::from(t));
    // (start x, start y, direction x, direction y, length) of the four sides, clockwise.
    let sides = [
        (x, y, 1, 0, w),
        (x + w - t, y + t, 0, 1, h - t),
        (x + w - t - 1, y + h - t, -1, 0, w - t),
        (x, y + h - t - 1, 0, -1, h - 2 * t),
    ];
    for (sx, sy, dx, dy, len) in sides {
        if left <= 0 {
            break;
        }
        let n = left.min(len);
        left -= n;
        // The run of `n` pixels from the start, as one rectangle.
        let (rx, ry, rw, rh) = match (dx, dy) {
            (1, _) => (sx, sy, n, t),
            (-1, _) => (sx - n + 1, sy, n, t),
            (_, 1) => (sx, sy, t, n),
            _ => (sx, sy - n + 1, t, n),
        };
        r.fill_rect(
            Rect::new(rx as i32, ry as i32, rw as u32, rh as u32),
            0,
            fill,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::Probe;

    /// The hatch as meant: each line running far past the rectangle, cut by the clip. (It used to end on the
    /// rectangle's sides, and its ends left a notch in the pixels along them.)
    fn whole_lines(r: &mut sumie::Rgba, rect: Rect, step: i32, color: Color) {
        r.save().unwrap();
        r.clip(rect).unwrap();
        let (w, h) = (rect.w as i32, rect.h as i32);
        let mut k = 0;
        while k < w + h {
            let line = [
                PathCmd::MoveTo(Point::new(rect.x + k + h, rect.y - h)),
                PathCmd::LineTo(Point::new(rect.x + k - 2 * h, rect.y + 2 * h)),
            ];
            r.stroke_path(&line, 1, color).unwrap();
            k += step;
        }
        r.restore().unwrap();
    }

    #[test]
    fn the_hatch_strokes_only_what_shows_and_draws_the_same_picture() {
        let color = Color::rgb(200, 40, 90);
        for (rect, step) in [
            (Rect::new(3, 5, 40, 17), 6),
            (Rect::new(0, 0, 17, 40), 4),
            (Rect::new(-4, 2, 30, 30), 5),
            (Rect::new(10, 1, 1, 50), 3),
        ] {
            let mut a = sumie::new(64, 64).unwrap();
            let mut b = sumie::new(64, 64).unwrap();
            hatch(&mut a, rect, step, color).unwrap();
            whole_lines(&mut b, rect, step as i32, color);
            for y in 0..64 {
                for x in 0..64 {
                    assert_eq!(
                        a.pixel(x, y),
                        b.pixel(x, y),
                        "{rect:?} step {step} at {x},{y}"
                    );
                }
            }
        }
    }
}
