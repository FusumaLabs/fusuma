//! How the room along a flex container's direction is settled between its children.
//!
//! The container hands over its children as [`Item`]s (what each one asks for along the axis) and gets a [`Plan`] back, which
//! says what each child takes. Nothing here knows what a child is, so the same solver serves any tree.

use crate::{Axis, CrossAlign, Justify, Rect, Size};

/// Calls its argument once for every child of the container.
pub type Each<'a> = dyn Fn(&mut dyn FnMut(&Item)) + 'a;

/// Calls its argument once for every full child of the container, in order.
pub type EachChild<'a> = dyn Fn(&mut dyn FnMut(&Child)) + 'a;

/// What one child asks for along the container's axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item {
    /// The share of what is left, if the child fills (its weight, at least 1).
    pub fill: Option<u32>,
    /// The size along the axis when it does not fill.
    pub natural: u32,
    /// The least size.
    pub lo: u32,
    /// The most size (`u32::MAX` for none).
    pub hi: u32,
    /// What a fill starts from.
    pub basis: u32,
    /// How much it gives up when the children do not fit (0: nothing).
    pub shrink: u32,
    /// The part of its size that does not count when it gives way (its padding: CSS weighs what shrinks by the size of the
    /// content box). 0 weighs it by all of its size.
    pub rigid: u32,
}

impl Item {
    /// The size it starts from before the room is shared: its basis when it fills, else its natural size.
    #[must_use]
    pub const fn base(&self) -> u32 {
        match self.fill {
            Some(_) => self.basis,
            None => self.natural,
        }
    }

    /// What it is weighed by when the children give way: its base without the part that is rigid.
    #[must_use]
    pub const fn soft(&self) -> u32 {
        self.base().saturating_sub(self.rigid)
    }
}

/// How the room along a container's direction is settled: shared among `Fill` children (held between their least and most) or,
/// when nothing fills and the children do not fit, taken back from those that shrink.
///
/// CSS freezes a child that the share would push out of its bounds and shares again among the rest. This finds the same
/// outcome without remembering which children are frozen: `lambda` is the one level (room per weight, or the fraction taken
/// back) at which the bounded sizes add up to the room, found by bisection, and a child is frozen when its own size at that
/// level is out of bounds. A trial skips bisection when bounds cannot freeze anything; it conservatively retains it when
/// rounding could change the result. No allocation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Plan {
    /// Whether the level applies (bounds may freeze a child, or the children shrink).
    pub bounded: bool,
    /// Whether the children give way (nothing fills and they do not fit).
    pub shrinks: bool,
    lambda: u128,
    /// The fraction bits of `lambda`: 8 more than the largest weight (grow) or shrink factor times soft size (shrink)
    /// has bits, so one step of the level moves no child by more than 1/256 of a pixel, whatever the weights.
    frac: u32,
    /// For the children that are not frozen: the room to share (grow) and the sum of weights.
    pub room: u32,
    /// The sum of the weights of the children that are not frozen.
    pub weights: u64,
    /// What is to be taken back from the children that are not frozen (shrink).
    pub cut: u32,
    /// Room left over after the children have what they take, for `justify`.
    pub left: u32,
}

impl Plan {
    /// The size of a `Fill` child when its bounds freeze it.
    #[must_use]
    pub fn frozen_grow(&self, item: &Item) -> Option<u32> {
        if !self.bounded || self.shrinks {
            return None;
        }
        let w = item.fill.unwrap_or(0);
        let v = u64::from(item.basis) + grown(w, self.lambda, self.frac);
        // The least wins over the most, as in CSS.
        let held = v.min(u64::from(item.hi)).max(u64::from(item.lo));
        (held != v).then_some(held as u32)
    }

    /// The size of a child that gives way when its bounds, or not shrinking at all, freeze it.
    #[must_use]
    pub fn frozen_shrink(&self, item: &Item) -> Option<u32> {
        let base = item.base();
        let s = u64::from(item.shrink);
        if s == 0 {
            // It does not give way, but its bounds hold it all the same.
            return Some(base.min(item.hi).max(item.lo));
        }
        // `base - taken < lo`, without going below nothing.
        let taken = taken(item, self.lambda, self.frac);
        (u128::from(base) < u128::from(item.lo) + taken).then(|| item.lo.min(base))
    }

    /// Settles `total` between the children. `each` calls its argument for every child; `used` is the gaps and what every child
    /// that is not a fill takes, `fills` the sum of the fills' weights, and `scrolls` says the container has no room to share.
    pub fn solve(each: &Each<'_>, total: u32, used: u32, fills: u32, scrolls: bool) -> Self {
        Self::solve_inner::<true>(each, total, used, fills, scrolls)
    }

    fn solve_inner<const TRIAL: bool>(
        each: &Each<'_>,
        total: u32,
        used: u32,
        fills: u32,
        scrolls: bool,
    ) -> Self {
        let room = total.saturating_sub(used);
        let mut plan = Self {
            room,
            weights: u64::from(fills),
            left: if fills == 0 && !scrolls { room } else { 0 },
            ..Self::default()
        };
        if scrolls {
            return plan;
        }
        // One look at the children for all four things the rest needs:
        // - what the fills take when each counts for its least (its base is 0): if that is more than there is, the ones that
        //   shrink give way, fills or not;
        // - how far the sizes the bases are held to are from the bases (a fill with a most under its basis takes less), which
        //   is how it is judged whether the children fit;
        // - whether any child gives way;
        // - whether any fill has bounds.
        let (mut least, mut held_by, mut any, mut bounded) = (0u32, 0i64, false, false);
        // The largest weight, the largest shrink factor times soft size (0 for a child that does not give way) and the
        // largest base: they set how fine the level is and how far it is looked for.
        let (mut most_w, mut most_s, mut most_base) = (0u32, 0u64, 0u32);
        let (mut trial_room, mut trial_weights) = (room, u64::from(fills));
        let (mut actual_weights, mut safe) = (0u64, true);
        each(&mut |s| {
            if let Some(w) = s.fill {
                if TRIAL {
                    actual_weights = actual_weights.saturating_add(u64::from(w));
                    let share = (u64::from(trial_room) * u64::from(w))
                        .checked_div(trial_weights)
                        .unwrap_or(0);
                    trial_room = trial_room.saturating_sub(share as u32);
                    trial_weights = trial_weights.saturating_sub(u64::from(w));
                    let lower = (u64::from(room) * u64::from(w))
                        .checked_div(u64::from(fills))
                        .unwrap_or(0);
                    // The old fixed-point solver may freeze a bound even when the rounded trial fits. Its unbounded
                    // level is at least room/weights and less than (room + number of fills)/weights. Each nonzero
                    // weight is at least one, so adding w+1 bounds that rounding error without another walk.
                    let upper = lower + u64::from(w) + 1;
                    let base = u64::from(s.basis);
                    safe &= base + share >= u64::from(s.lo)
                        && base + share <= u64::from(s.hi)
                        && base + lower >= u64::from(s.lo)
                        && base.saturating_add(upper) <= u64::from(s.hi);
                }
                most_w = most_w.max(w);
                least = least.saturating_add(s.lo.saturating_sub(s.basis));
                held_by += i64::from(s.basis.min(s.hi).max(s.lo)) - i64::from(s.basis.max(s.lo));
                bounded |= s.lo > 0 || s.hi < u32::MAX;
            }
            any |= s.shrink > 0 && (s.fill.is_none() || s.basis > 0);
            most_s = most_s.max(u64::from(s.shrink) * u64::from(s.soft()));
            most_base = most_base.max(s.base());
        });
        let used_base = used;
        let used = used.saturating_add(least);
        let held = i64::from(used) + held_by;
        // Without a fill nothing is bounded, so this also settles a line in which no child gives way, or all fit.
        if !(any && held > i64::from(total)) {
            if !bounded || (TRIAL && fills > 0 && actual_weights == u64::from(fills) && safe) {
                return plan;
            }
            // The most `lambda` (a fixed-point share of room per weight, `frac` bits) at which the bounded fills fit in the
            // room.
            let frac = 8 + bits(u64::from(most_w));
            let sum = |lambda: u128| {
                // What the fills take beyond their bases (less, when a most holds one under its base).
                let mut t = 0i64;
                each(&mut |s| {
                    if let Some(w) = s.fill {
                        let base = u64::from(s.basis);
                        let v = (base + grown(w, lambda, frac))
                            .min(u64::from(s.hi))
                            .max(u64::from(s.lo));
                        t += v as i64 - base as i64;
                    }
                });
                t
            };
            // The room can be below nothing when the bases are more than there is: a fill held under its base gives it back.
            let room_signed = i64::from(total) - i64::from(used_base);
            let (mut lo, mut hi) = (0u128, u128::from(total) << frac);
            while lo < hi {
                let mid = (lo + hi).div_ceil(2);
                if sum(mid) <= room_signed {
                    lo = mid;
                } else {
                    hi = mid - 1;
                }
            }
            plan.bounded = true;
            plan.lambda = lo;
            plan.frac = frac;
            let (mut frozen, mut weights) = (0i64, 0u64);
            each(&mut |s| {
                if let Some(w) = s.fill {
                    match plan.frozen_grow(s) {
                        Some(v) => frozen += i64::from(v) - i64::from(s.basis),
                        None => weights = weights.saturating_add(u64::from(w)),
                    }
                }
            });
            plan.room = u32::try_from((room_signed - frozen).max(0)).unwrap_or(u32::MAX);
            plan.weights = weights;
            plan.left = if weights == 0 { plan.room } else { 0 };
            return plan;
        }
        // The children do not fit and some give way, in proportion to their size (`held` is not above `used`, so `used` is
        // above `total`).
        let over = u64::from(used - total);
        // The least `lambda` (a fraction of the size per shrink factor, `frac` bits) at which what is left of the children
        // fits. At `most_base` whole every child that gives way has given all it has (its soft size times its shrink
        // factor is at least 1).
        let frac = 8 + bits(most_s);
        let kept = |lambda: u128| {
            let mut t = 0u64;
            let at = Self {
                lambda,
                frac,
                ..plan
            };
            each(&mut |s| {
                let base = s.base();
                let v = at.frozen_shrink(s).unwrap_or_else(|| {
                    base.saturating_sub(u32::try_from(taken(s, lambda, frac)).unwrap_or(u32::MAX))
                });
                t += u64::from(base) - u64::from(v.min(base));
            });
            t
        };
        let (mut lo, mut hi) = (0u128, u128::from(most_base) << frac);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if kept(mid) >= over {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        plan.shrinks = true;
        plan.bounded = true;
        plan.lambda = lo;
        plan.frac = frac;
        let (mut taken_back, mut weights) = (0u64, 0u64);
        each(&mut |s| {
            let base = s.base();
            match plan.frozen_shrink(s) {
                Some(v) => taken_back += u64::from(base - v.min(base)),
                None => weights = weights.saturating_add(u64::from(s.shrink) * u64::from(s.soft())),
            }
        });
        plan.cut = u32::try_from(over.saturating_sub(taken_back)).unwrap_or(u32::MAX);
        plan.weights = weights;
        plan.room = 0;
        plan.left = 0;
        plan
    }
}

/// Whether a child of a line lines up by the baseline: in a row, aligned so, and with no auto margin across (that
/// places it, as CSS). Measuring a line and placing it both ask this.
#[must_use]
pub const fn lined(row: bool, align: CrossAlign, auto_cross: (bool, bool)) -> bool {
    row && matches!(align, CrossAlign::Baseline) && !auto_cross.0 && !auto_cross.1
}

/// The bits `v` takes (0 for 0).
const fn bits(v: u64) -> u32 {
    u64::BITS - v.leading_zeros()
}

/// What a fill of weight `w` takes beyond its basis at the level `lambda` of `frac` fraction bits.
fn grown(w: u32, lambda: u128, frac: u32) -> u64 {
    u64::try_from((u128::from(w) * lambda) >> frac).unwrap_or(u64::MAX)
}

/// What a child gives up at the level `lambda` of `frac` fraction bits (as much as there is, past `u128`).
fn taken(item: &Item, lambda: u128, frac: u32) -> u128 {
    (u128::from(item.soft()) * u128::from(item.shrink)).saturating_mul(lambda) >> frac
}

/// How a child is sized across the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cross {
    /// All the room across the line.
    Fill,
    /// This many pixels.
    Fixed(u32),
    /// What its content asks for ([`Child::cross_natural`]), cut to the room across the line.
    #[default]
    Natural,
    /// What its content asks for, or the other side by its ratio, or all the room when it is stretched.
    Content {
        /// Whether `Stretch` makes it as big as the line (a label in a column keeps its text width).
        stretches: bool,
        /// Whether it keeps its natural size where that is more than the room (`max-content`).
        uncut: bool,
    },
}

/// Whether a child of a scrolling line holds at an edge of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stick {
    /// It scrolls with the rest.
    #[default]
    No,
    /// Held at the start of the window until the end of the content pushes it out.
    Start,
    /// Held at the end of the window until the start of the content pulls it away.
    End,
}

/// One child of a [`Line`]: all the line needs to know to give it a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Child {
    /// What it asks for along the line.
    pub item: Item,
    /// Room around it along the line (before, after).
    pub main_margin: (u32, u32),
    /// Room around it across the line (before, after).
    pub cross_margin: (u32, u32),
    /// Which of its margins along the line are `auto` (start, end).
    pub auto_main: (bool, bool),
    /// Which of its margins across the line are `auto` (start, end).
    pub auto_cross: (bool, bool),
    /// Where it sits across the line.
    pub align: CrossAlign,
    /// How it is sized across the line.
    pub cross: Cross,
    /// What its content asks for across the line.
    pub cross_natural: u32,
    /// Width over height times 1024 (0: none).
    pub ratio: u16,
    /// The least and the most along the line that the final size is held to.
    pub main_bounds: (u32, u32),
    /// The least and the most across the line.
    pub cross_bounds: (u32, u32),
    /// How far under its top its first line of text stands, if it has text (else its bottom edge is its baseline).
    pub baseline: Option<u32>,
    /// Whether it holds at an edge of a scrolling line.
    pub stick: Stick,
}

impl Child {
    /// Whether this row child needs its synthesized bottom baseline collected after flexing its ratio-dependent height.
    #[must_use]
    pub const fn needs_final_baseline(&self, axis: Axis) -> bool {
        matches!(axis, Axis::Row)
            && lined(true, self.align, self.auto_cross)
            && self.baseline.is_none()
            && self.ratio != 0
            && matches!(self.cross, Cross::Content { .. })
    }
}

impl Default for Child {
    fn default() -> Self {
        Self {
            item: Item {
                hi: u32::MAX,
                ..Item::default()
            },
            main_margin: (0, 0),
            cross_margin: (0, 0),
            auto_main: (false, false),
            auto_cross: (false, false),
            align: CrossAlign::Start,
            cross: Cross::Natural,
            cross_natural: 0,
            ratio: 0,
            main_bounds: (0, u32::MAX),
            cross_bounds: (0, u32::MAX),
            baseline: None,
            stick: Stick::No,
        }
    }
}

/// `v` held between `lo` and `hi`; the least wins over the most, as in CSS.
fn hold(v: u32, (lo, hi): (u32, u32)) -> u32 {
    v.min(hi).max(lo)
}

/// The other side of a box by its ratio (width over height times 1024): `from_width` says which side is `known`.
#[must_use]
pub const fn by_ratio(ratio: u16, known: u32, from_width: bool) -> Option<u32> {
    if ratio == 0 {
        return None;
    }
    let r = ratio as u64;
    Some(if from_width {
        ((known as u64 * 1024 + r / 2) / r) as u32
    } else {
        ((known as u64 * r + 512) / 1024) as u32
    })
}

/// The inside of a flex container, along which its children are put one after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// The direction the children follow.
    pub axis: Axis,
    /// The room along the direction.
    pub main: u32,
    /// The room across it.
    pub cross: u32,
    /// The room between two children.
    pub gap: u32,
    /// How the children spread along the direction when room is left over.
    pub justify: Justify,
    /// Whether `Center` and `End` across the line start at the edge when a child does not fit (CSS `safe`).
    pub safe: bool,
    /// Whether the line scrolls: the children keep their natural size and there is no room to share.
    pub scrolls: bool,
}

/// What the children of a row or a column come to before any room is shared out: the size a container asks for by its
/// content. Add every child, then ask for the [`size`](Self::size).
#[derive(Clone, Copy, Debug, Default)]
pub struct Extent {
    main: u32,
    cross: u32,
    above: u32,
    below: u32,
    count: u32,
}

impl Extent {
    /// Counts a child of `size` in, with `margin` (left, top, right, bottom) around it. `baseline` is how far under its top its first line of text
    /// stands, for a child of a row that is lined up by it: such children take what is above the line and what is below it,
    /// not the tallest of them.
    #[inline]
    pub fn add(&mut self, axis: Axis, size: Size, margin: [u32; 4], baseline: Option<u32>) {
        let [ml, mt, mr, mb] = margin;
        let (mw, mh) = (ml.saturating_add(mr), mt.saturating_add(mb));
        let (m_main, m_cross) = match axis {
            Axis::Row => (mw, mh),
            Axis::Column => (mh, mw),
        };
        let (main, cross) = match axis {
            Axis::Row => (size.w, size.h),
            Axis::Column => (size.h, size.w),
        };
        self.main = self.main.saturating_add(main.saturating_add(m_main));
        match baseline {
            Some(base) => {
                let up = mt.saturating_add(base);
                self.above = self.above.max(up);
                self.below = self.below.max(size.h.saturating_add(mh).saturating_sub(up));
            }
            None => self.cross = self.cross.max(cross.saturating_add(m_cross)),
        }
        self.count += 1;
    }

    /// What the children take together, with `gap` between them.
    #[must_use]
    pub fn size(&self, axis: Axis, gap: u32) -> Size {
        let cross = self.cross.max(self.above.saturating_add(self.below));
        let main = self
            .main
            .saturating_add(gap.saturating_mul(self.count.saturating_sub(1)));
        match axis {
            Axis::Row => Size::new(main, cross),
            Axis::Column => Size::new(cross, main),
        }
    }
}

/// What a first look at the children of a [`Line`] adds up: feed it every child, then ask the line for a [`Run`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Sums {
    /// How many children.
    pub count: u32,
    /// What the children that do not fill take, with every margin and the bases of the fills.
    pub taken: u32,
    /// The sum of the weights of the fills.
    pub weights: u32,
    slots: u32,
    line_base: i64,
}

impl Sums {
    /// Counts `child` in.
    #[inline]
    pub fn add(&mut self, line: &Line, child: &Child) {
        self.count += 1;
        self.slots += u32::from(child.auto_main.0) + u32::from(child.auto_main.1);
        if lined(line.axis == Axis::Row, child.align, child.auto_cross) {
            // Without text its bottom edge is its baseline: where `place` will put it, so the size it will give.
            let base = child.baseline.unwrap_or_else(|| {
                let room = line
                    .cross
                    .saturating_sub(child.cross_margin.0.saturating_add(child.cross_margin.1));
                let natural = match child.cross {
                    Cross::Fill => room,
                    Cross::Fixed(f) => f,
                    // Only a column has children that keep a natural size past the room (`uncut`), and a column
                    // has no baseline.
                    Cross::Natural | Cross::Content { .. } => child.cross_natural.min(room),
                };
                hold(natural, child.cross_bounds)
            });
            self.line_base = self
                .line_base
                .max(i64::from(child.cross_margin.0) + i64::from(base));
        }
        if let Some(w) = child.item.fill {
            self.weights = self.weights.saturating_add(w);
        }
        self.taken = self
            .taken
            .saturating_add(child.main_margin.0)
            .saturating_add(child.main_margin.1)
            .saturating_add(child.item.base());
    }

    /// The gaps between the children.
    #[must_use]
    pub const fn gaps(&self, line: &Line) -> u32 {
        line.gap.saturating_mul(self.count.saturating_sub(1))
    }

    /// How long the content is along the line: what a scrolling line scrolls over.
    #[must_use]
    pub const fn content(&self, line: &Line) -> u32 {
        self.taken.saturating_add(self.gaps(line))
    }
}

/// Where a child was put: `at` and `cross_at` are measured from the start of the line's inside, along and across it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// How far along the line it starts.
    pub at: i64,
    /// Its size along the line.
    pub main: u32,
    /// How far across the line it starts.
    pub cross_at: i64,
    /// Its size across the line.
    pub cross: u32,
}

fn offset(base: i32, by: i64) -> i32 {
    (i64::from(base) + by).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl Placed {
    /// The rectangle this is inside `inner` (the inside of the container). `flip` says the line runs from the far end (a row
    /// from the right, a column from the bottom), so positions along it are mirrored.
    #[must_use]
    pub fn rect(&self, inner: Rect, axis: Axis, flip: bool) -> Rect {
        let far = -(self.at + i64::from(self.main));
        match (axis, flip) {
            (Axis::Column, true) => Rect::new(
                offset(inner.x, self.cross_at),
                offset(inner.bottom(), far),
                self.cross,
                self.main,
            ),
            (Axis::Column, false) => Rect::new(
                offset(inner.x, self.cross_at),
                offset(inner.y, self.at),
                self.cross,
                self.main,
            ),
            (Axis::Row, true) => Rect::new(
                offset(inner.right(), far),
                offset(inner.y, self.cross_at),
                self.main,
                self.cross,
            ),
            (Axis::Row, false) => Rect::new(
                offset(inner.x, self.at),
                offset(inner.y, self.cross_at),
                self.main,
                self.cross,
            ),
        }
    }
}

/// A walk along a [`Line`] that gives each child its place, in order.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    line: Line,
    plan: Plan,
    room: u32,
    weights_left: u64,
    cut_left: u32,
    justify: Justify,
    left: u32,
    auto_room: u32,
    slots: u32,
    slot: u32,
    count: u32,
    index: u32,
    pos: i64,
    start: i64,
    content_end: i64,
    line_base: i64,
}

impl Line {
    /// Settles the room between the children that `sums` counted, and starts the walk that places them. `each` calls its
    /// argument with the [`Item`] of every child; `start` is where the content begins (not 0 in a line that has scrolled).
    pub fn run(&self, sums: &Sums, each: &Each<'_>, start: i64) -> Run {
        let used = sums.gaps(self).saturating_add(sums.taken);
        let plan = Plan::solve(each, self.main, used, sums.weights, self.scrolls);
        // With no fill to take the room that is left, `justify` spreads it; auto margins along the line take it first.
        let (justify, auto_room) = if plan.left == 0 {
            (Justify::Start, 0)
        } else if sums.slots > 0 {
            (Justify::Start, plan.left)
        } else {
            (self.justify, 0)
        };
        Run {
            line: *self,
            plan,
            room: plan.room,
            weights_left: plan.weights,
            cut_left: plan.cut,
            justify,
            left: plan.left,
            auto_room,
            slots: sums.slots,
            slot: 0,
            count: sums.count,
            index: 0,
            pos: start,
            start,
            content_end: if self.scrolls {
                start + i64::from(sums.content(self))
            } else {
                i64::MAX
            },
            line_base: sums.line_base,
        }
    }
}

impl Run {
    /// The plan the room was settled by.
    #[must_use]
    pub const fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Recollect a row's baselines from final flexed sizes before the first placement. `each` must visit the exact children
    /// counted by [`Sums`], in the same order. Explicit baselines stay owned by the caller; only a missing baseline uses the
    /// trial placement's final cross size. A copied run ensures the actual placement starts with the original flex state.
    pub fn resolve_final_baselines(&mut self, each: &EachChild<'_>) {
        let mut trial = *self;
        let mut base = 0i64;
        each(&mut |child| {
            let placed = trial.place(child);
            if lined(self.line.axis == Axis::Row, child.align, child.auto_cross) {
                base = base.max(
                    i64::from(child.cross_margin.0)
                        + i64::from(child.baseline.unwrap_or(placed.cross)),
                );
            }
        });
        self.line_base = base;
    }

    /// The place of the next child. Call it for every child the [`Sums`] counted, in the same order.
    #[inline]
    pub fn place(&mut self, child: &Child) -> Placed {
        let line = self.line;
        let row = line.axis == Axis::Row;
        let (mb, mm) = (child.main_margin.0, child.main_margin.1);
        let (cb, ca) = child.cross_margin;
        let m2 = cb.saturating_add(ca);
        let item = &child.item;
        let base = item.base();
        let main_px = if self.plan.shrinks {
            match self.plan.frozen_shrink(item) {
                Some(v) => v,
                None => {
                    // What the child gives up is its share of the weights that are left (a weight can be as much as a size
                    // times a shrink factor, so the product is taken wide).
                    let w = u64::from(item.shrink) * u64::from(item.soft());
                    let cut = (u128::from(self.cut_left) * u128::from(w))
                        .checked_div(u128::from(self.weights_left))
                        .map_or(0, |c| u32::try_from(c).unwrap_or(u32::MAX));
                    self.cut_left = self.cut_left.saturating_sub(cut);
                    self.weights_left = self.weights_left.saturating_sub(w);
                    base.saturating_sub(cut)
                }
            }
        } else if let Some(w) = item.fill {
            match self.plan.frozen_grow(item) {
                Some(v) => v,
                None => {
                    let share = (u64::from(self.room) * u64::from(w))
                        .checked_div(self.weights_left)
                        .unwrap_or(0) as u32;
                    self.room = self.room.saturating_sub(share);
                    self.weights_left = self.weights_left.saturating_sub(u64::from(w));
                    base.saturating_add(share)
                }
            }
        } else {
            base
        };
        // The ratio-dependent side follows the final main size, after its bounds are applied.
        let main_px = hold(main_px, child.main_bounds);
        let (cross_a, cross_b) = child.auto_cross;
        let align = match child.align {
            // A column has no baseline to line up on.
            CrossAlign::Baseline if !row => CrossAlign::Start,
            // An auto margin across the line decides where the child sits, and it does not stretch.
            _ if cross_a || cross_b => CrossAlign::Start,
            other => other,
        };
        let cross_room = line.cross.saturating_sub(m2);
        let cross_px = match (child.cross, align) {
            (Cross::Fill, _) => cross_room,
            (Cross::Fixed(f), _) => f,
            (Cross::Natural, _) => child.cross_natural.min(cross_room),
            (Cross::Content { stretches, uncut }, _) => {
                // Along a row the width is the main side and the height follows it; along a column the other way round.
                // A side that follows the other by the ratio is not stretched.
                if let Some(r) = by_ratio(child.ratio, main_px, row) {
                    r.min(cross_room)
                } else if align == CrossAlign::Stretch && stretches {
                    cross_room
                } else if uncut {
                    child.cross_natural
                } else {
                    child.cross_natural.min(cross_room)
                }
            }
        };
        // Held between the least and the most the child asks for.
        let cross_px = hold(cross_px, child.cross_bounds);
        let free = i64::from(line.cross) - i64::from(cross_px.saturating_add(m2));
        let cross_free = free.max(0);
        let safe = if line.safe { cross_free } else { free };
        let cross_at = match align {
            CrossAlign::Baseline => self.line_base - i64::from(child.baseline.unwrap_or(cross_px)),
            _ => i64::from(cb),
        } + match (cross_a, cross_b) {
            (true, true) => cross_free / 2,
            (true, false) => cross_free,
            (false, _) => 0,
        } + match align {
            CrossAlign::Start | CrossAlign::Stretch | CrossAlign::Baseline => 0,
            CrossAlign::Center => safe / 2,
            CrossAlign::End => safe,
        };
        self.slot += u32::from(child.auto_main.0);
        let auto = (u64::from(self.auto_room) * u64::from(self.slot) / u64::from(self.slots.max(1)))
            as i64;
        let before = self.justify.before(self.left, self.count, self.index) + auto;
        self.slot += u32::from(child.auto_main.1);
        self.index += 1;
        let mut at = self.pos + before + i64::from(mb);
        if line.scrolls && child.stick != Stick::No {
            let (len, m) = (i64::from(main_px), i64::from(mm));
            at = if child.stick == Stick::End {
                // At the far edge of the window, but not before where the content starts.
                at.min(i64::from(line.main) - len - m)
                    .max(self.start.min(at))
            } else {
                // At the near edge of the window, until the end of the content pushes it out.
                at.max(0).min((self.content_end - len - m).max(at))
            };
        }
        self.pos += i64::from(main_px.saturating_add(mb).saturating_add(mm)) + i64::from(line.gap);
        Placed {
            at,
            main: main_px,
            cross_at,
            cross: cross_px,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(px: u32) -> Child {
        Child {
            item: Item {
                natural: px,
                hi: u32::MAX,
                ..Item::default()
            },
            cross_natural: 10,
            ..Child::default()
        }
    }

    fn fill(weight: u32) -> Child {
        Child {
            item: Item {
                fill: Some(weight),
                hi: u32::MAX,
                ..Item::default()
            },
            cross: Cross::Fill,
            ..Child::default()
        }
    }

    fn row(main: u32) -> Line {
        Line {
            axis: Axis::Row,
            main,
            cross: 40,
            gap: 0,
            justify: Justify::Start,
            safe: false,
            scrolls: false,
        }
    }

    fn place(line: &Line, kids: &[Child], start: i64) -> [Placed; 4] {
        let mut sums = Sums::default();
        kids.iter().for_each(|k| sums.add(line, k));
        let each = |f: &mut dyn FnMut(&Item)| kids.iter().for_each(|k| f(&k.item));
        let mut run = line.run(&sums, &each, start);
        let mut out = [Placed {
            at: 0,
            main: 0,
            cross_at: 0,
            cross: 0,
        }; 4];
        for (o, k) in out.iter_mut().zip(kids) {
            *o = run.place(k);
        }
        out
    }

    #[test]
    fn final_flex_baseline_respects_margins_explicit_values_and_auto_exclusion() {
        let line = Line {
            cross: 100,
            ..row(100)
        };
        let ratio = Child {
            align: CrossAlign::Baseline,
            cross: Cross::Content {
                stretches: true,
                uncut: false,
            },
            cross_margin: (3, 0),
            ratio: 1024,
            ..fill(1)
        };
        let explicit = Child {
            align: CrossAlign::Baseline,
            cross: Cross::Fixed(20),
            baseline: Some(7),
            ..fixed(20)
        };
        let excluded = Child {
            align: CrossAlign::Baseline,
            cross: Cross::Fixed(100),
            auto_cross: (true, false),
            baseline: Some(95),
            ..fixed(0)
        };
        let kids = [ratio, explicit, excluded];
        let mut sums = Sums::default();
        kids.iter().for_each(|kid| sums.add(&line, kid));
        let each = |f: &mut dyn FnMut(&Item)| kids.iter().for_each(|kid| f(&kid.item));
        let mut run = line.run(&sums, &each, 0);
        assert!(ratio.needs_final_baseline(Axis::Row));
        assert!(!excluded.needs_final_baseline(Axis::Row));
        run.resolve_final_baselines(&|f| kids.iter().for_each(f));
        let a = run.place(&ratio);
        let b = run.place(&explicit);
        let c = run.place(&excluded);
        assert_eq!((a.main, a.cross, a.cross_at), (80, 80, 3));
        assert_eq!((b.cross, b.cross_at), (20, 76));
        assert_eq!((c.cross, c.cross_at), (100, 0));
    }

    #[test]
    fn final_flex_baseline_can_shrink_as_well_as_grow() {
        let line = Line {
            cross: 100,
            ..row(100)
        };
        let ratio = Child {
            item: Item {
                fill: Some(1),
                basis: 160,
                shrink: 1,
                hi: u32::MAX,
                ..Item::default()
            },
            align: CrossAlign::Baseline,
            cross: Cross::Content {
                stretches: true,
                uncut: false,
            },
            cross_natural: 100,
            ratio: 1024,
            ..Child::default()
        };
        let sibling = Child {
            align: CrossAlign::Baseline,
            cross: Cross::Fixed(20),
            ..fixed(20)
        };
        let kids = [ratio, sibling];
        let mut sums = Sums::default();
        kids.iter().for_each(|kid| sums.add(&line, kid));
        let each = |f: &mut dyn FnMut(&Item)| kids.iter().for_each(|kid| f(&kid.item));
        let mut run = line.run(&sums, &each, 0);
        run.resolve_final_baselines(&|f| kids.iter().for_each(f));
        let a = run.place(&ratio);
        let b = run.place(&sibling);
        assert_eq!((a.main, a.cross, a.cross_at), (80, 80, 0));
        assert_eq!((b.cross, b.cross_at), (20, 60));
    }

    #[test]
    fn fills_share_what_the_fixed_children_and_the_gaps_leave() {
        let line = Line {
            gap: 10,
            ..row(320)
        };
        let p = place(&line, &[fixed(100), fill(1), fill(2)], 0);
        assert_eq!((p[0].at, p[0].main, p[0].cross), (0, 100, 10));
        assert_eq!((p[1].at, p[1].main, p[1].cross), (110, 66, 40));
        // The last fill takes what is left, so the shares add up to the room exactly.
        assert_eq!((p[2].at, p[2].main), (186, 134));
    }

    #[test]
    fn justify_and_auto_margins_spread_the_room_left_over() {
        let line = Line {
            justify: Justify::SpaceBetween,
            ..row(300)
        };
        let p = place(&line, &[fixed(50), fixed(50), fixed(50)], 0);
        assert_eq!([p[0].at, p[1].at, p[2].at], [0, 125, 250]);
        // An auto margin takes the room before `justify` sees it.
        let pushed = Child {
            auto_main: (true, false),
            ..fixed(50)
        };
        let p = place(&line, &[fixed(50), pushed], 0);
        assert_eq!([p[0].at, p[1].at], [0, 250]);
    }

    #[test]
    fn children_hang_from_the_lowest_baseline_of_a_row() {
        let text = |h: u32, base: u32| Child {
            align: CrossAlign::Baseline,
            cross_natural: h,
            baseline: Some(base),
            ..fixed(20)
        };
        let p = place(&row(100), &[text(10, 8), text(30, 24)], 0);
        assert_eq!([p[0].cross_at, p[1].cross_at], [16, 0]);
    }

    #[test]
    fn across_the_line_center_end_stretch_and_safe() {
        let at = |align, safe| {
            let line = Line { safe, ..row(100) };
            let kid = Child {
                align,
                cross: Cross::Content {
                    stretches: true,
                    uncut: true,
                },
                cross_natural: 60,
                ..fixed(20)
            };
            let p = place(&line, &[kid], 0)[0];
            (p.cross_at, p.cross)
        };
        assert_eq!(at(CrossAlign::Stretch, false), (0, 40));
        // Too big for the line: it spills past both edges, or starts at the edge when `safe`.
        assert_eq!(at(CrossAlign::Center, false), (-10, 60));
        assert_eq!(at(CrossAlign::Center, true), (0, 60));
        assert_eq!(at(CrossAlign::End, false), (-20, 60));
    }

    #[test]
    fn a_sticky_child_holds_at_the_edge_of_a_scrolled_line() {
        let line = Line {
            axis: Axis::Column,
            main: 100,
            cross: 50,
            scrolls: true,
            ..row(0)
        };
        let head = Child {
            stick: Stick::Start,
            ..fixed(20)
        };
        let foot = Child {
            stick: Stick::End,
            ..fixed(20)
        };
        // Scrolled by 150 of 400: the head is at the top of the window and the foot at its bottom.
        let p = place(&line, &[fixed(100), head, fixed(260), foot], -150);
        assert_eq!([p[0].at, p[1].at, p[2].at, p[3].at], [-150, 0, -30, 80]);
    }

    #[test]
    fn a_flipped_line_is_mirrored_inside_its_container() {
        let p = Placed {
            at: 10,
            main: 30,
            cross_at: 5,
            cross: 20,
        };
        let inner = Rect::new(100, 200, 300, 400);
        assert_eq!(p.rect(inner, Axis::Row, false), Rect::new(110, 205, 30, 20));
        assert_eq!(p.rect(inner, Axis::Row, true), Rect::new(360, 205, 30, 20));
        assert_eq!(
            p.rect(inner, Axis::Column, true),
            Rect::new(105, 560, 20, 30)
        );
    }

    #[test]
    fn a_container_asks_for_what_its_children_take() {
        let mut e = Extent::default();
        e.add(Axis::Row, Size::new(30, 10), [2; 4], None);
        e.add(Axis::Row, Size::new(20, 40), [0; 4], None);
        assert_eq!(e.size(Axis::Row, 5), Size::new(34 + 20 + 5, 40));
        let mut e = Extent::default();
        e.add(Axis::Column, Size::new(30, 10), [2; 4], None);
        e.add(Axis::Column, Size::new(20, 40), [0; 4], None);
        assert_eq!(e.size(Axis::Column, 5), Size::new(34, 14 + 40 + 5));
        // By baseline: one stands 30 above the line and 10 below, the other 8 above and 22 below.
        let mut e = Extent::default();
        e.add(Axis::Row, Size::new(10, 40), [0; 4], Some(30));
        e.add(Axis::Row, Size::new(10, 30), [0; 4], Some(8));
        assert_eq!(e.size(Axis::Row, 0), Size::new(20, 30 + 22));
        assert_eq!(Extent::default().size(Axis::Row, 9), Size::new(0, 0));
    }

    #[test]
    fn the_ratio_gives_the_other_side() {
        assert_eq!(by_ratio(0, 100, true), None);
        // 2:1
        assert_eq!(by_ratio(2048, 100, true), Some(50));
        assert_eq!(by_ratio(2048, 50, false), Some(100));
    }

    #[test]
    fn the_ratio_rounds_to_the_nearest_pixel_with_halves_up() {
        // 2:1, from the width: 1.5 and 2.5 go up, 1.25 and 1.75 to the nearest.
        assert_eq!(by_ratio(2048, 3, true), Some(2));
        assert_eq!(by_ratio(2048, 5, true), Some(3));
        assert_eq!(by_ratio(4096, 5, true), Some(1));
        assert_eq!(by_ratio(4096, 7, true), Some(2));
        // 3:1, from the width: 1.33 down, 1.67 up.
        assert_eq!(by_ratio(3072, 4, true), Some(1));
        assert_eq!(by_ratio(3072, 5, true), Some(2));
        // From the height, 2:1: 1 high is 2 wide, and 3:2 (1536) of 1 is 1.5, up to 2.
        assert_eq!(by_ratio(2048, 1, false), Some(2));
        assert_eq!(by_ratio(1536, 1, false), Some(2));
    }

    /// A child of `px` along the line that gives way (shrink 1) but not below `lo`.
    fn gives_way(px: u32, lo: u32) -> Child {
        Child {
            item: Item {
                shrink: 1,
                lo,
                ..fixed(px).item
            },
            main_bounds: (lo, u32::MAX),
            ..fixed(px)
        }
    }

    /// A fill that starts from `basis` and is held to `hi` at most.
    fn capped(basis: u32, hi: u32) -> Child {
        Child {
            item: Item {
                basis,
                hi,
                ..fill(1).item
            },
            main_bounds: (0, hi),
            ..fill(1)
        }
    }

    fn sizes(p: &[Placed; 4]) -> [u32; 4] {
        [p[0].main, p[1].main, p[2].main, p[3].main]
    }

    #[test]
    fn a_fill_held_under_its_basis_by_its_most_gives_the_room_back() {
        let end = Line {
            justify: Justify::End,
            ..row(100)
        };
        // 30 + 20 held: 50 of 100 are left, and `justify` has them (the fill does not take them).
        let p = place(&end, &[gives_way(30, 0), capped(60, 20)], 0);
        assert_eq!(
            [(p[0].at, p[0].main), (p[1].at, p[1].main)],
            [(50, 30), (80, 20)]
        );
        // The bases add up to 120, more than the line, but held they fit: the child that gives way does not, and 20 are left.
        let p = place(&end, &[gives_way(60, 0), capped(60, 20)], 0);
        assert_eq!(
            [(p[0].at, p[0].main), (p[1].at, p[1].main)],
            [(20, 60), (80, 20)]
        );
    }

    #[test]
    fn a_fill_with_a_basis_gives_way_when_even_its_most_leaves_the_line_too_long() {
        // Held to 14 it would still be 24 with its margins in a line of 20: it gives way from its basis of 40, to 10.
        let kid = Child {
            item: Item {
                shrink: 1,
                ..capped(40, 14).item
            },
            main_margin: (5, 5),
            ..capped(40, 14)
        };
        let p = place(&row(20), &[kid], 0);
        assert_eq!((p[0].at, p[0].main), (5, 10));
    }

    #[test]
    fn a_fill_that_starts_from_nothing_has_nothing_to_give_up() {
        // It takes its least, 30, though the line is 20; the other side follows that size by the ratio (2:1).
        let kid = Child {
            item: Item {
                shrink: 1,
                lo: 30,
                ..fill(1).item
            },
            main_bounds: (30, u32::MAX),
            ratio: 2048,
            cross: Cross::Content {
                stretches: false,
                uncut: false,
            },
            ..fill(1)
        };
        let p = place(&row(20), &[kid], 0);
        assert_eq!((p[0].main, p[0].cross), (30, 15));
    }

    #[test]
    fn regression_a_non_shrinking_childs_ratio_follows_its_clamped_main_size() {
        // CSS Flexbox resolves the used main size first; CSS Sizing derives an auto side from that size by the ratio.
        // 60px capped to 20px at 2:1 yields 20px wide and 20 / 2 = 10px high, even without shrink.
        let kid = Child {
            item: Item {
                natural: 60,
                hi: 20,
                ..Item::default()
            },
            main_bounds: (0, 20),
            ratio: 2048,
            cross: Cross::Content {
                stretches: false,
                uncut: false,
            },
            ..Child::default()
        };
        let p = place(&row(50), &[kid], 0);
        assert_eq!((p[0].main, p[0].cross), (20, 10));
        // Also when a child that can give way is there and the line is just full (60 and 40 of 100): nobody gives way.
        let p = place(&row(100), &[kid, gives_way(40, 0)], 0);
        assert_eq!((p[0].main, p[0].cross), (20, 10));
        assert_eq!(p[1].main, 40);
    }

    #[test]
    fn a_plan_only_shrinks_when_something_can_give_way_and_the_line_is_overfull() {
        let no_shrink = [fixed(60).item];
        let each = |f: &mut dyn FnMut(&Item)| no_shrink.iter().for_each(f);
        let plan = Plan::solve(&each, 50, 60, 0, false);
        assert!(!plan.shrinks);
        assert!(!plan.bounded);

        let exactly_full = [fixed(60).item, gives_way(40, 0).item];
        let each = |f: &mut dyn FnMut(&Item)| exactly_full.iter().for_each(f);
        let plan = Plan::solve(&each, 100, 100, 0, false);
        assert!(!plan.shrinks);
        assert!(!plan.bounded);
    }

    #[test]
    fn padded_fills_take_one_solver_pass_when_bounds_cannot_bite() {
        let count = core::cell::Cell::new(0);
        let kids = [Item {
            fill: Some(1),
            lo: 10,
            hi: u32::MAX,
            ..Item::default()
        }; 3];
        let each = |f: &mut dyn FnMut(&Item)| {
            count.set(count.get() + 1);
            kids.iter().for_each(f);
        };
        let old = Plan::solve_inner::<false>(&each, 300, 0, 3, false);
        assert!(old.bounded);
        assert_eq!(count.get(), 20);
        count.set(0);
        let plan = Plan::solve(&each, 300, 0, 3, false);
        assert_eq!(count.get(), 1);
        assert_eq!((plan.room, plan.weights), (300, 3));
        assert!(!plan.bounded);
    }

    #[test]
    fn capped_fill_solver_pass_count() {
        let count = core::cell::Cell::new(0);
        let kids = [
            Item {
                fill: Some(1),
                hi: 20,
                ..Item::default()
            },
            Item {
                fill: Some(1),
                hi: u32::MAX,
                ..Item::default()
            },
            Item {
                fill: Some(1),
                hi: u32::MAX,
                ..Item::default()
            },
        ];
        let each = |f: &mut dyn FnMut(&Item)| {
            count.set(count.get() + 1);
            kids.iter().for_each(f);
        };
        let plan = Plan::solve(&each, 300, 0, 3, false);
        assert!(plan.bounded);
        assert_eq!((plan.room, plan.weights), (280, 2));
        assert_eq!(plan.frozen_grow(&kids[0]), Some(20));
        assert_eq!(plan.frozen_grow(&kids[1]), None);
        assert_eq!(plan.frozen_grow(&kids[2]), None);
        assert_eq!(count.get(), 19);
    }

    #[test]
    fn trial_uses_the_weight_when_a_fill_exactly_meets_its_minimum() {
        let item = Item {
            fill: Some(3),
            lo: 2,
            hi: u32::MAX,
            ..Item::default()
        };
        let plan = Plan::solve(&|f| f(&item), 2, 0, 3, false);
        assert!(!plan.bounded);
        assert_eq!((plan.room, plan.weights), (2, 3));
    }

    #[test]
    fn trial_defers_when_the_supplied_weight_sum_saturates_or_is_zero() {
        let kids = [
            Item {
                fill: Some(1 << 31),
                lo: 1,
                hi: u32::MAX,
                ..Item::default()
            },
            Item {
                fill: Some(1 << 31),
                hi: u32::MAX,
                ..Item::default()
            },
        ];
        let each = |f: &mut dyn FnMut(&Item)| kids.iter().for_each(f);
        let plan = Plan::solve(&each, 100, 0, u32::MAX, false);
        assert!(plan.bounded);
        assert_eq!(plan.weights, 1u64 << 32);
        let zero = Item {
            fill: Some(0),
            hi: 1,
            ..Item::default()
        };
        let plan = Plan::solve(&|f| f(&zero), 10, 0, 0, false);
        assert!(plan.bounded);
        assert_eq!((plan.weights, plan.left), (0, 10));
        // A caller can supply a saturated or inconsistent weight sum; the trial must not overflow before it defers.
        let huge = Item {
            fill: Some(u32::MAX),
            basis: u32::MAX,
            hi: u32::MAX,
            ..Item::default()
        };
        let plan = Plan::solve(&|f| f(&huge), u32::MAX, 0, 1, false);
        assert_eq!((plan.room, plan.weights), (u32::MAX, 1));
    }

    #[test]
    fn trial_keeps_bisection_when_the_fixed_point_rounding_envelope_touches_a_maximum() {
        let kids = [
            Item {
                fill: Some(1),
                hi: 51,
                ..Item::default()
            },
            Item {
                fill: Some(1),
                hi: u32::MAX,
                ..Item::default()
            },
        ];
        let each = |f: &mut dyn FnMut(&Item)| kids.iter().for_each(f);
        let plan = Plan::solve(&each, 100, 0, 2, false);
        // Both actual trial shares are 50, but the conservative upper envelope is 52.
        assert!(plan.bounded);
        assert_eq!((plan.room, plan.weights), (100, 2));
    }

    #[test]
    fn trial_matches_bisection_for_varied_bounds_and_bases() {
        let mut seed = 7u64;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((seed >> 32) as u32) % n
        };
        for _ in 0..20_000 {
            let line = row(next(200));
            let mut kids = [fill(1); 4];
            for k in &mut kids {
                k.item.fill = Some(1 + next(5));
                k.item.basis = next(30);
                k.item.lo = next(40);
                k.item.hi = if next(2) == 0 { u32::MAX } else { next(100) };
                k.item.shrink = next(2);
                k.main_bounds = (k.item.lo, k.item.hi);
            }
            let mut sums = Sums::default();
            kids.iter().for_each(|k| sums.add(&line, k));
            let each = |f: &mut dyn FnMut(&Item)| kids.iter().for_each(|k| f(&k.item));
            let mut actual = line.run(&sums, &each, 0);
            let old = Plan::solve_inner::<false>(&each, line.main, sums.taken, sums.weights, false);
            let mut reference = actual;
            reference.plan = old;
            reference.room = old.room;
            reference.weights_left = old.weights;
            reference.cut_left = old.cut;
            reference.left = old.left;
            for k in &kids {
                assert_eq!(
                    actual.place(k),
                    reference.place(k),
                    "line {line:?}, kids {kids:?}"
                );
            }
        }
    }

    #[test]
    fn regression_plain_shares_can_fit_when_the_old_solver_freezes_a_child() {
        let mut a = fill(2);
        a.item.lo = 0;
        let b = fill(1);
        let mut c = fill(1);
        c.item.lo = 1;
        c.main_bounds.0 = 1;
        let p = place(&row(2), &[a, b, c], 0);
        assert_eq!(sizes(&p), [0, 1, 1, 0]);
    }

    #[test]
    fn a_zero_basis_fill_does_not_make_an_overfull_line_shrink() {
        let item = Item {
            fill: Some(1),
            lo: 30,
            hi: u32::MAX,
            shrink: 1,
            ..Item::default()
        };
        let plan = Plan::solve(&|f| f(&item), 20, 0, 1, false);
        assert!(plan.bounded);
        assert!(!plan.shrinks);
    }

    #[test]
    fn shrink_level_precision_counts_the_product_of_factor_and_soft_size() {
        let item = Item {
            natural: 4000,
            hi: u32::MAX,
            shrink: 4000,
            ..Item::default()
        };
        let plan = Plan::solve(&|f| f(&item), 3999, 4000, 0, false);
        assert!(plan.shrinks);
        // 4000 × 4000 takes 24 bits; the level keeps another 8 fraction bits.
        assert_eq!(plan.frac, 32);
    }

    #[test]
    fn a_plan_that_shares_nothing_freezes_no_fill() {
        let held = Item {
            fill: Some(1),
            basis: 60,
            hi: 20,
            ..Item::default()
        };
        // Nothing is bounded in a plan that was not made.
        assert_eq!(Plan::default().frozen_grow(&held), None);
        // And a plan in which the children give way shares no room to grow in.
        let kids = [gives_way(60, 0).item, gives_way(60, 0).item];
        let each = |f: &mut dyn FnMut(&Item)| kids.iter().for_each(f);
        let plan = Plan::solve(&each, 100, 120, 0, false);
        assert!(plan.shrinks);
        assert_eq!(plan.frozen_grow(&held), None);
    }

    #[test]
    fn children_that_reach_their_least_hand_the_rest_to_the_others() {
        // Over by 70: the first can give 10 and the second 25, the third gives 35. The level that would split 70 three ways
        // (23) would not freeze the second, and it would be left 5 over.
        let p = place(
            &row(230),
            &[gives_way(100, 90), gives_way(100, 75), gives_way(100, 0)],
            0,
        );
        assert_eq!(sizes(&p), [90, 75, 65, 0]);
    }

    #[test]
    fn a_child_that_just_reaches_its_least_is_cut_by_its_share_like_the_rest() {
        // Over by 99, shared 101 : 899. The first's share is 9.999 and the level that gives 99 whole gives it 10, which is
        // its room: it is not frozen, so it is cut by its share rounded down (9) and the last takes the rest.
        // (CSS: 91.001 and 809.999, which Taffy rounds to 91 and 810.)
        let p = place(&row(901), &[gives_way(101, 91), gives_way(899, 0)], 0);
        assert_eq!(sizes(&p), [92, 809, 0, 0]);
    }

    #[test]
    fn huge_shrink_factors_are_shared_to_the_pixel() {
        // Both weigh 4000 x 4000. Over by 1: the first can give 2, its share is half a pixel, so it gives none and the
        // second gives the one. A level too coarse to see half a pixel would freeze the first at its least.
        let huge = |lo| Child {
            item: Item {
                shrink: 4000,
                ..gives_way(4000, lo).item
            },
            ..gives_way(4000, lo)
        };
        let p = place(&row(7999), &[huge(3998), huge(0)], 0);
        assert_eq!(sizes(&p), [4000, 3999, 0, 0]);
    }

    #[test]
    fn a_sticky_child_keeps_its_margin_inside_the_window() {
        let line = Line {
            axis: Axis::Column,
            main: 100,
            cross: 50,
            scrolls: true,
            ..row(0)
        };
        // At the end: the margin after it counts, so the box stands 5 above the window's end.
        let foot = Child {
            stick: Stick::End,
            main_margin: (0, 5),
            ..fixed(20)
        };
        let p = place(&line, &[fixed(200), foot], 0);
        assert_eq!(p[1].at, 75);
        // At the start, when the end of the content has come up to the window's top: the content ends 15 under it, the
        // head with its margin is pushed up to end there, and stands 10 above.
        let head = Child {
            stick: Stick::Start,
            main_margin: (0, 5),
            ..fixed(20)
        };
        let p = place(&line, &[fixed(100), head], -110);
        assert_eq!(p[1].at, -10);
    }
}
