//! The grid the styles draw on, and the face the robots and creatures share.

use crate::Mood;
use crate::rng::Rng;

/// The largest side of an avatar, in cells.
pub const MAX: usize = 32;

/// What a cell is: its colour comes from the [`Palette`](crate::Palette).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Role {
    /// Nothing (transparent, or the background).
    #[default]
    None,
    /// The main colour.
    Body,
    /// The darker tone.
    Shade,
    /// The lighter tone.
    Light,
    /// The contrasting colour.
    Accent,
    /// An eye.
    Eye,
    /// A mouth or an outline.
    Line,
}

impl Role {
    /// Whether the cell is part of the figure (anything but nothing).
    #[must_use]
    pub const fn is_some(self) -> bool {
        !matches!(self, Self::None)
    }

    /// Whether the cell is part of the body (any tone of it, or an accent).
    pub(crate) const fn is_flesh(self) -> bool {
        matches!(self, Self::Body | Self::Shade | Self::Light | Self::Accent)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Canvas {
    pub(crate) cells: [Role; MAX * MAX],
    pub(crate) n: i32,
}

impl Canvas {
    pub(crate) const fn new(n: i32) -> Self {
        Self {
            cells: [Role::None; MAX * MAX],
            n,
        }
    }

    pub(crate) const fn get(&self, x: i32, y: i32) -> Role {
        if x < 0 || y < 0 || x >= self.n || y >= self.n {
            Role::None
        } else {
            self.cells[(y * self.n + x) as usize]
        }
    }

    pub(crate) fn put(&mut self, x: i32, y: i32, r: Role) {
        if x >= 0 && y >= 0 && x < self.n && y < self.n {
            self.cells[(y * self.n + x) as usize] = r;
        }
    }

    /// Puts `r` at `(x, y)` and at its mirror.
    pub(crate) fn sym(&mut self, x: i32, y: i32, r: Role) {
        self.put(x, y, r);
        self.put(self.n - 1 - x, y, r);
    }

    /// Fills `x0..=x1` by `y0..=y1`, and the mirror of it.
    pub(crate) fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, r: Role) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.sym(x, y, r);
            }
        }
    }

    /// Paints `(x, y)` and its mirror, only where there already is something.
    pub(crate) fn paint(&mut self, x: i32, y: i32, r: Role) {
        for x in [x, self.n - 1 - x] {
            if self.get(x, y).is_some() {
                self.put(x, y, r);
            }
        }
    }

    /// The columns `x0..=x1` of a stretch that is `w` wide (or one wider, to be in the middle) and symmetric.
    pub(crate) const fn centered(&self, w: i32) -> (i32, i32) {
        let w = if (self.n - w) % 2 != 0 { w + 1 } else { w };
        let x0 = (self.n - w) / 2;
        (x0, x0 + w - 1)
    }
}

/// The eyes and the mouth: a head spans columns `hl..=hr`, eyes sit at `eye_y` and the mouth at `mouth_y`.
pub(crate) fn face(
    c: &mut Canvas,
    t: &mut Rng,
    hl: i32,
    hr: i32,
    eye_y: i32,
    mouth_y: i32,
    mood: Mood,
) {
    let n = c.n;
    let ew = 1 + n / 12;
    let mut eh = 1 + n / 12;
    let mut kind = t.below(4);
    let spread = t.next();
    let mouth_t = t.below(5);
    let fits = |extra: i32, eh: i32| eye_y + eh + extra < mouth_y;
    let role = match mood {
        Mood::Alert => Role::Accent,
        Mood::Sleepy => Role::Shade,
        Mood::Off => Role::Line,
        _ => Role::Eye,
    };
    match mood {
        Mood::Busy => kind = 1,
        Mood::Alert if fits(1, eh) => eh += 1,
        Mood::Sleepy => eh = 1,
        _ => {
            if kind == 3 && fits(1, eh) {
                eh += 1;
            }
        }
    }
    let lo = hl + 1;
    let xmax = n / 2 - 2;
    match kind {
        1 => c.rect(lo, eye_y, (n - 1) / 2, eye_y + eh - 1, role),
        2 => {
            let (x0, x1) = c.centered(ew);
            c.rect(x0, eye_y, x1, eye_y + eh - 1, role);
        }
        _ => {
            let room = (xmax - (ew - 1) - lo).max(0);
            let x0 = (lo + (spread % u64::try_from(room + 1).unwrap_or(1)) as i32)
                .min(xmax - (ew - 1))
                .max(0);
            c.rect(x0, eye_y, x0 + ew - 1, eye_y + eh - 1, role);
        }
    }
    let iw = hr - hl - 1;
    let mh = 1 + n / 24;
    let mouth = match mood {
        Mood::Happy => 2,
        Mood::Busy => 3,
        Mood::Alert => 4,
        Mood::Sleepy | Mood::Off => 0,
        Mood::Neutral => mouth_t,
    };
    let line = |c: &mut Canvas, w: i32| {
        let (x0, x1) = c.centered(w.clamp(1, iw.max(1)));
        c.rect(x0, mouth_y, x1, mouth_y + mh - 1, Role::Line);
        (x0, x1)
    };
    match mouth {
        1 => {
            line(c, (iw / 2).clamp(1, 3 + n / 8));
        }
        2 => {
            let (x0, _) = line(c, (iw / 2).clamp(1, 3 + n / 8));
            if x0 - 1 > hl {
                c.sym(x0 - 1, mouth_y - 1, Role::Line);
            }
        }
        3 => {
            let w = (iw - 2 * (n / 8)).max(1);
            let (x0, x1) = c.centered(w);
            for x in x0..=x1 {
                if x.min(n - 1 - x) % 2 == 0 {
                    for k in 0..mh {
                        c.put(x, mouth_y + k, Role::Line);
                    }
                }
            }
        }
        4 => {
            let (x0, x1) = c.centered(1 + n / 16);
            c.rect(x0, mouth_y, x1, mouth_y + mh - 1, Role::Line);
        }
        _ => {}
    }
}
