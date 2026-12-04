//! The five styles. Each takes two random streams: `t` draws the traits (what shape it is, shared in a family) and `d` draws
//! the details (where the marks go, which colour a block has).

use crate::Mood;
use crate::canvas::{Canvas, Role, face};
use crate::rng::Rng;

fn isqrt(v: i32) -> i32 {
    let mut r = 0;
    while (r + 1) * (r + 1) <= v {
        r += 1;
    }
    r
}

pub(crate) fn robot(c: &mut Canvas, t: &mut Rng, d: &mut Rng, mood: Mood) {
    let n = c.n;
    let m = n / 8;
    let antenna = t.below(4) as i32;
    let shape = t.below(4);
    let ears = t.chance(40);
    let a_h = 1 + n / 12;
    let pattern = d.below(4);
    let top = m + if antenna > 0 { a_h } else { 0 };
    let bottom = n - 1 - m;
    let mut hl = m;
    if shape == 2 {
        hl += 1 + n / 16;
    }
    let hr = n - 1 - hl;
    let il = hl + i32::from(ears);
    let h = bottom - top + 1;
    let eye_y = top + h / 3;
    let mouth_y = (bottom - 1 - i32::from(h >= 7)).max(eye_y + 2);
    c.rect(il, top, hr - (il - hl), bottom, Role::Body);
    if h >= 5 {
        c.rect(il, bottom, hr - (il - hl), bottom, Role::Shade);
    }
    if ears {
        c.rect(hl, eye_y, hl, eye_y + n / 12 + 1, Role::Shade);
    }
    match pattern {
        1 if h >= 5 => c.rect(il + 1, top, (n - 1) / 2, top + n / 16, Role::Accent),
        2 => {
            let (x0, x1) = c.centered(1 + n / 16);
            c.rect(x0, top, x1, bottom - 1, Role::Accent);
        }
        3 => c.rect(
            il + 1,
            eye_y + 1 + n / 12,
            il + 1 + n / 16,
            eye_y + 1 + n / 12 + n / 16,
            Role::Accent,
        ),
        _ => {}
    }
    match shape {
        1 => {
            for k in 0..=(n / 12) {
                for (x, y) in [
                    (il + k, top),
                    (il, top + k),
                    (il + k, bottom),
                    (il, bottom - k),
                ] {
                    c.sym(x, y, Role::None);
                }
            }
        }
        3 => {
            for k in 0..=(n / 12) {
                c.sym(il + k, top, Role::None);
                c.sym(il, top + k, Role::None);
            }
        }
        _ => {}
    }
    if antenna > 0 {
        let w = 1 + n / 16;
        let stalk = |c: &mut Canvas, x0: i32, x1: i32| {
            c.rect(x0, m, x1, top - 1, Role::Shade);
            c.rect(
                x0 - i32::from(antenna == 3),
                m,
                x1 + i32::from(antenna == 3),
                m,
                Role::Accent,
            );
        };
        if antenna == 2 {
            stalk(c, il + 1, il + w);
        } else {
            let (x0, x1) = c.centered(w);
            stalk(c, x0, x1);
        }
    }
    face(c, d, il, hr - (il - hl), eye_y, mouth_y, mood);
}

pub(crate) fn creature(c: &mut Canvas, t: &mut Rng, d: &mut Rng, mood: Mood) {
    let n = c.n;
    let m = n / 8;
    let shape = t.below(4);
    let pattern = d.below(4);
    let e = match shape {
        1 => 1 + n / 12,
        3 => 1 + n / 6,
        _ => 0,
    };
    let y0 = m + if shape == 0 { n / 8 } else { e };
    let y1 = n - 1 - m;
    let (cx2, cy2) = (n, y0 + y1 + 1);
    let (rx2, ry2) = (n - 2 * m, y1 - y0 + 1);
    let mid = (y0 + y1) / 2;
    for y in y0..=y1 {
        for x in m..=n - 1 - m {
            let (dx, dy) = (2 * x + 1 - cx2, 2 * y + 1 - cy2);
            let inside = dx * dx * ry2 * ry2 + dy * dy * rx2 * rx2 <= rx2 * rx2 * ry2 * ry2;
            let body = if shape == 2 && y > mid { true } else { inside };
            if body {
                c.put(x, y, Role::Body);
            }
        }
    }
    let ex = m + 1 + n / 16;
    match shape {
        1 => {
            for k in 0..=e {
                c.rect(ex, y0 - k, ex + e - k, y0 - k, Role::Body);
            }
        }
        3 => {
            let w = 1 + n / 12;
            c.rect(ex, y0 - e, ex + w - 1, y0, Role::Body);
            c.rect(ex + w / 2, y0 - e + 1, ex + w / 2, y0 - 1, Role::Shade);
        }
        2 => {
            for x in m..n / 2 {
                if (x - m) % 2 == 1 {
                    c.sym(x, y1, Role::None);
                }
            }
        }
        _ => {}
    }
    let eye_y = y0 + (y1 - y0 + 1) * 2 / 5;
    let mouth_y = (eye_y + 2 + i32::from(y1 - y0 >= 6))
        .min(y1 - 1)
        .max(eye_y + 1);
    match pattern {
        1 if y1 - 1 > mid => {
            let (x0, x1) = c.centered((n / 2).max(2));
            c.rect(x0, mid + 1, x1, y1 - 1, Role::Shade);
        }
        2 => c.paint(m + 1, eye_y + 1, Role::Accent),
        3 => {
            let (x0, x1) = c.centered(2);
            c.rect(x0, y0 + n / 16, x1, y0 + n / 16, Role::Shade);
        }
        _ => {}
    }
    face(c, d, m, n - 1 - m, eye_y, mouth_y, mood);
}

pub(crate) fn identicon(c: &mut Canvas, t: &mut Rng, d: &mut Rng) {
    let n = c.n;
    let m = n / 8;
    let bs = (n / 16).max(1);
    let side = n - 2 * m;
    let blocks = (side / bs).max(1);
    let half = (blocks + 1) / 2;
    let off = m + (side - blocks * bs) / 2;
    let mut on = [false; 32 * 16];
    let mut count = 0;
    for by in 0..blocks {
        for bx in 0..half {
            let v = t.chance(55);
            on[(by * 16 + bx) as usize] = v;
            count += i32::from(v);
        }
    }
    if count < blocks * half / 4 {
        for by in 0..blocks {
            on[(by * 16 + half - 1) as usize] = true;
        }
    }
    for by in 0..blocks {
        for bx in 0..half {
            let role = if d.chance(25) {
                Role::Accent
            } else {
                Role::Body
            };
            if on[(by * 16 + bx) as usize] {
                let (x, y) = (off + bx * bs, off + by * bs);
                c.rect(x, y, x + bs - 1, y + bs - 1, role);
            }
        }
    }
}

pub(crate) fn glyph(c: &mut Canvas, t: &mut Rng, d: &mut Rng) {
    let n = c.n;
    let m = n / 8;
    let walkers = 2 + n / 4;
    let th = 1 + n / 24;
    let (lo, hi) = (m, n - 1 - m - (th - 1));
    for _ in 0..walkers {
        let mut x = m + d.below(((n - 1) / 2 - m + 1) as u32) as i32;
        let mut y = m + d.below((hi - lo + 1) as u32) as i32;
        let mut dir = d.below(4);
        let len = 2 + d.below(n as u32 / 2 + 1);
        let _ = t.next();
        for _ in 0..len {
            c.rect(x, y, x + th - 1, y + th - 1, Role::Body);
            if d.chance(25) {
                c.sym(x, y, Role::Accent);
                dir = (dir + 1 + d.below(3)) % 4;
            }
            let (dx, dy) = [(1, 0), (0, 1), (-1, 0), (0, -1)][dir as usize];
            let (nx, ny) = (x + dx, y + dy);
            if nx < lo || nx > hi || ny < lo || ny > hi {
                dir = (dir + 2) % 4;
            } else {
                (x, y) = (nx, ny);
            }
        }
        c.sym(x, y, Role::Eye);
    }
    let (x0, x1) = c.centered(th);
    c.rect(x0, (n - th) / 2, x1, (n - th) / 2 + th - 1, Role::Accent);
}

pub(crate) fn orbit(c: &mut Canvas, t: &mut Rng, d: &mut Rng) {
    let n = c.n;
    let m = n / 8;
    let th = 1 + n / 16;
    let rings = ((n / 2 - m) / th).max(2);
    let mut present = [false; 32];
    let mut full = [false; 32];
    let mut mask = [0u32; 32];
    let mut role = [Role::Body; 32];
    for k in 0..rings as usize {
        present[k] = k == 0 || t.chance(70);
        full[k] = t.chance(40);
        mask[k] = 1 + t.below(15);
        role[k] = [Role::Body, Role::Accent, Role::Shade, Role::Eye][d.below(4) as usize];
    }
    // The first ring is always there and whole, so the core is never alone.
    present[1] = true;
    full[1] = true;
    role[0] = Role::Accent;
    full[0] = true;
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (2 * x + 1 - n, 2 * y + 1 - n);
            let k = (isqrt(dx * dx + dy * dy) / 2 / th) as usize;
            if k >= rings as usize || !present[k] {
                continue;
            }
            let s = u32::from(dx.abs() > dy.abs()) + 2 * u32::from(dy < 0);
            if full[k] || mask[k] >> s & 1 == 1 {
                c.put(x, y, role[k]);
            }
        }
    }
}
