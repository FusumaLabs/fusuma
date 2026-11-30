//! How the room along a flex container's direction is settled between its children.
//!
//! The container hands over its children as [`Item`]s (what each one asks for along the axis) and gets a [`Plan`] back, which
//! says what each child takes. Nothing here knows what a child is, so the same solver serves any tree.

/// Calls its argument once for every child of the container.
pub type Each<'a> = dyn Fn(&mut dyn FnMut(&Item)) + 'a;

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
}

/// How the room along a container's direction is settled: shared among `Fill` children (held between their least and most) or,
/// when nothing fills and the children do not fit, taken back from those that shrink.
///
/// CSS freezes a child that the share would push out of its bounds and shares again among the rest. This finds the same
/// outcome without remembering which children are frozen: `lambda` is the one level (room per weight, or the fraction taken
/// back) at which the bounded sizes add up to the room, found by bisection, and a child is frozen when its own size at that
/// level is out of bounds. No allocation, and nothing at all when no child has bounds or shrinks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Plan {
    /// Whether the level applies (some child has bounds, or the children shrink).
    pub bounded: bool,
    /// Whether the children give way (nothing fills and they do not fit).
    pub shrinks: bool,
    lambda: u64,
    /// For the children that are not frozen: the room to share (grow) and the sum of weights.
    pub room: u32,
    /// The sum of the weights of the children that are not frozen.
    pub weights: u32,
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
        let v = u64::from(item.basis) + ((u64::from(w) * self.lambda) >> 8);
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
        let v = i64::from(base)
            - i64::try_from((u64::from(base) * s * self.lambda) >> 16).unwrap_or(i64::MAX);
        (v < i64::from(item.lo)).then_some(item.lo.min(base))
    }

    /// Settles `total` between the children. `each` calls its argument for every child; `used` is the gaps and what every child
    /// that is not a fill takes, `fills` the sum of the fills' weights, and `scrolls` says the container has no room to share.
    pub fn solve(each: &Each<'_>, total: u32, used: u32, fills: u32, scrolls: bool) -> Self {
        let room = total.saturating_sub(used);
        let mut plan = Self {
            room,
            weights: fills,
            left: if fills == 0 && !scrolls { room } else { 0 },
            ..Self::default()
        };
        if scrolls {
            return plan;
        }
        // What the children take when a fill counts for its least (its base is 0): if that is more than there is, the ones that
        // shrink give way, fills or not.
        let mut least = 0u32;
        each(&mut |s| {
            if s.fill.is_some() {
                least = least.saturating_add(s.lo.saturating_sub(s.basis));
            }
        });
        let used_base = used;
        let used = used.saturating_add(least);
        // Whether the children fit is judged by the sizes the bases are held to: a fill with a most under its basis takes less.
        let mut held = i64::from(used);
        each(&mut |s| {
            if s.fill.is_some() {
                held += i64::from(s.basis.min(s.hi).max(s.lo)) - i64::from(s.basis.max(s.lo));
            }
        });
        let mut any = false;
        each(&mut |s| {
            any |= s.shrink > 0 && (s.fill.is_none() || s.basis > 0);
        });
        if fills > 0 && !(any && held > i64::from(total)) {
            let mut bounded = false;
            each(&mut |s| {
                if s.fill.is_some() {
                    bounded |= s.lo > 0 || s.hi < u32::MAX;
                }
            });
            if !bounded {
                return plan;
            }
            // The most `lambda` (a fixed-point share of room per weight, 8 bits) at which the bounded fills fit in the room.
            let sum = |lambda: u64| {
                // What the fills take beyond their bases (less, when a most holds one under its base).
                let mut t = 0i64;
                each(&mut |s| {
                    if let Some(w) = s.fill {
                        let base = u64::from(s.basis);
                        let v = (base + ((u64::from(w) * lambda) >> 8))
                            .min(u64::from(s.hi))
                            .max(u64::from(s.lo));
                        t += v as i64 - base as i64;
                    }
                });
                t
            };
            // The room can be below nothing when the bases are more than there is: a fill held under its base gives it back.
            let room_signed = i64::from(total) - i64::from(used_base);
            let (mut lo, mut hi) = (0u64, u64::from(total) << 8);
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
            let (mut frozen, mut weights) = (0i64, 0u32);
            each(&mut |s| {
                if let Some(w) = s.fill {
                    match plan.frozen_grow(s) {
                        Some(v) => frozen += i64::from(v) - i64::from(s.basis),
                        None => weights = weights.saturating_add(w),
                    }
                }
            });
            plan.room = u32::try_from((room_signed - frozen).max(0)).unwrap_or(u32::MAX);
            plan.weights = weights;
            plan.left = if weights == 0 { plan.room } else { 0 };
            return plan;
        }
        // Nothing fills. When the children do not fit, those that shrink give way, in proportion to their size.
        if used <= total || !any {
            return plan;
        }
        let over = u64::from(used - total);
        // The least `lambda` (a fraction of the size, 16 bits) at which what is left of the children fits.
        let kept = |lambda: u64| {
            let mut t = 0u64;
            let at = Self { lambda, ..plan };
            each(&mut |s| {
                let base = s.base();
                let v = at.frozen_shrink(s).unwrap_or_else(|| {
                    base.saturating_sub(
                        ((u64::from(base) * u64::from(s.shrink) * lambda) >> 16) as u32,
                    )
                });
                t += u64::from(base) - u64::from(v.min(base));
            });
            t
        };
        let (mut lo, mut hi) = (0u64, 1u64 << 24);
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
        let (mut taken_back, mut weights) = (0u64, 0u64);
        each(&mut |s| {
            let base = s.base();
            match plan.frozen_shrink(s) {
                Some(v) => taken_back += u64::from(base - v.min(base)),
                None => weights += u64::from(s.shrink) * u64::from(base),
            }
        });
        plan.cut = u32::try_from(over.saturating_sub(taken_back)).unwrap_or(u32::MAX);
        plan.weights = u32::try_from(weights).unwrap_or(u32::MAX);
        plan.room = 0;
        plan.left = 0;
        plan
    }
}
