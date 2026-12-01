//! The rewrite passes: disabled state flowing down, then layout, then hover against the new layout.

use fusuma_render::{Rect, Size};

use crate::theme::Theme;
use crate::tree::{Axis, CrossAlign, Flags, Justify, Kind, Length, Node, Style, Tree};
use fusuma_layout::{Intrinsic, SelfAlign};
use fusuma_layout::{Item, Plan, Track, TrackSize};

fn main_of(axis: Axis, s: Size) -> u32 {
    match axis {
        Axis::Column => s.h,
        Axis::Row => s.w,
    }
}

fn cross_of(axis: Axis, s: Size) -> u32 {
    match axis {
        Axis::Column => s.w,
        Axis::Row => s.h,
    }
}

fn main_len(axis: Axis, st: &Style) -> Length {
    match axis {
        Axis::Column => st.height,
        Axis::Row => st.width,
    }
}

fn cross_len(axis: Axis, st: &Style) -> Length {
    match axis {
        Axis::Column => st.width,
        Axis::Row => st.height,
    }
}

fn size_of(axis: Axis, main: u32, cross: u32) -> Size {
    match axis {
        Axis::Column => Size::new(cross, main),
        Axis::Row => Size::new(main, cross),
    }
}

/// How `align-content` moves the lines of a wrapping flow: `free` is the room under them, `lines` how many there are.
#[derive(Clone, Copy)]
struct LineShifts {
    how: Justify,
    free: u32,
    lines: u32,
}

impl LineShifts {
    const NONE: Self = Self {
        how: Justify::Start,
        free: 0,
        lines: 0,
    };

    /// How far line `k` (from 0) moves down.
    fn shift(self, k: u32) -> u32 {
        let (free, n) = (u64::from(self.free), u64::from(self.lines));
        let k = u64::from(k);
        let moved = match self.how {
            Justify::Start => 0,
            Justify::Center => free / 2,
            Justify::End => free,
            Justify::SpaceBetween if n > 1 => free * k / (n - 1),
            Justify::SpaceBetween => 0,
            Justify::SpaceAround => free * (2 * k + 1) / (2 * n.max(1)),
            Justify::SpaceEvenly => free * (k + 1) / (n + 1),
        };
        moved as u32
    }
}

/// Where a walk over the lines of a flow is.
/// How wide the columns of a grid are: all the same (`cell`), or one width for each of the first eight (`tracks`).
#[derive(Clone, Copy)]
struct Cols {
    /// How many columns (0: not a grid).
    n: u8,
    cell: u32,
    w: [u32; 8],
    tracks: bool,
    /// How tall every row is, where the grid says (fixed rows, or equal rows sharing its height).
    row_h: Option<u32>,
    /// Or the room that `rows` equal rows share (the heights add up to it exactly).
    share: Option<(u32, u32)>,
    /// Or the room a grid with a height of its own has left over, which `rows` auto rows share (CSS `align-content: stretch`).
    extra: Option<(u32, u32)>,
    /// The height of a first row of its own.
    head: Option<u32>,
}

impl Cols {
    const NONE: Self = Self {
        n: 0,
        cell: 0,
        w: [0; 8],
        tracks: false,
        row_h: None,
        share: None,
        extra: None,
        head: None,
    };

    fn width(&self, col: u32) -> u32 {
        if self.tracks {
            self.w.get(col as usize).copied().unwrap_or(0)
        } else {
            self.cell
        }
    }

    /// Where column `col` starts, across the grid.
    fn start(&self, col: u32, gap: u32) -> u32 {
        (0..col).fold(0u32, |at, k| {
            at.saturating_add(self.width(k)).saturating_add(gap)
        })
    }

    /// How wide `span` columns from `col` are with the gaps between them.
    fn span(&self, col: u32, span: u32, gap: u32) -> u32 {
        (col..col + span)
            .fold(0u32, |w, k| w.saturating_add(self.width(k)))
            .saturating_add(gap.saturating_mul(span.saturating_sub(1)))
    }
}

/// The first column at or after `col` where `span` columns in a row of `cols` are all free (`occ` has a bit set for each column
/// a child from a row above still lies over), or none if the rest of the row has no such place.
fn free_run(col: u32, span: u32, cols: u32, occ: u8) -> Option<u32> {
    (col..=cols.checked_sub(span)?).find(|&c| (c..c + span).all(|k| k >= 8 || occ >> k & 1 == 0))
}

/// A child that lies over rows below the one it starts in, in one column.
#[cfg(feature = "box-model")]
#[derive(Clone, Copy, Debug, Default)]
struct Over {
    /// The rows it still lies over after the current one.
    left: u8,
    /// Whether this is the first of the columns it covers (the one that reports it).
    lead: bool,
    kid: u16,
    /// Where its row started and how tall it asks to be.
    y: u32,
    need: u32,
}

/// A spanning child whose last row is done: it is as tall as the rows from `y` to `bottom`.
#[cfg(feature = "box-model")]
#[derive(Clone, Copy, Debug, Default)]
struct Ended {
    kid: u16,
    bottom: u32,
}

/// What a grid walk remembers of the children that span rows: small, on the stack, nothing to allocate.
#[derive(Clone, Copy, Debug, Default)]
struct Spans {
    #[cfg(feature = "box-model")]
    over: [Over; 8],
    #[cfg(feature = "box-model")]
    ended: [Ended; 8],
    #[cfg(feature = "box-model")]
    ended_n: u8,
    /// The columns the current row has taken by children from above.
    occ: u8,
    /// How far down the current row must reach for a child that ends in it.
    floor: u32,
}

#[cfg(feature = "box-model")]
impl Spans {
    fn pending(&self) -> bool {
        self.over.iter().any(|o| o.left > 0)
    }

    /// A new row begins: note which columns are taken, which children end here, then use up a row of each.
    fn begin_row(&mut self) {
        self.occ = 0;
        self.floor = 0;
        for (k, o) in self.over.iter_mut().enumerate() {
            if o.left == 0 {
                continue;
            }
            self.occ |= 1 << k;
            if o.left == 1 {
                self.floor = self.floor.max(o.y.saturating_add(o.need));
                if o.lead && usize::from(self.ended_n) < self.ended.len() {
                    self.ended[usize::from(self.ended_n)] = Ended {
                        kid: o.kid,
                        bottom: 0,
                    };
                    self.ended_n += 1;
                }
            }
            o.left -= 1;
        }
    }

    /// The row is as tall as it will be: the children that end in it reach down to `bottom`.
    fn end_row(&mut self, bottom: u32) {
        for e in &mut self.ended[..usize::from(self.ended_n)] {
            if e.bottom == 0 {
                e.bottom = bottom;
            }
        }
    }

    fn lie_over(&mut self, col: u32, span: u32, rows: u32, kid: u16, y: u32, need: u32) {
        for k in col..(col + span).min(8) {
            self.over[k as usize] = Over {
                left: (rows - 1).min(255) as u8,
                lead: k == col,
                kid,
                y,
                need,
            };
        }
    }

    fn take_ended(&mut self) -> Option<Ended> {
        self.ended_n = self.ended_n.checked_sub(1)?;
        Some(self.ended[usize::from(self.ended_n)])
    }
}

#[cfg(not(feature = "box-model"))]
impl Spans {
    fn pending(&self) -> bool {
        false
    }
    fn begin_row(&mut self) {}
    fn end_row(&mut self, _: u32) {}
    fn lie_over(&mut self, _: u32, _: u32, _: u32, _: u16, _: u32, _: u32) {}
}

#[derive(Clone, Copy, Debug, Default)]
struct FlowCursor {
    spans: Spans,
    started: bool,
    left: u32,
    /// The column the next child of a grid goes in.
    col: u32,
    next: Option<u16>,
    after: Option<u16>,
    x: u32,
    y: u32,
    line_h: u32,
    widest: u32,
    /// How many lines have been started.
    row: u32,
}

fn weight(w: u16) -> u32 {
    u32::from(w.max(1))
}

/// `n * num / den`, without overflowing.
#[cfg(feature = "box-model")]
fn share(n: u32, num: u32, den: u32) -> u32 {
    (u64::from(n) * u64::from(num) / u64::from(den.max(1))) as u32
}

fn offset(base: i32, by: i64) -> i32 {
    (i64::from(base) + by).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(test)]
std::thread_local! {
    /// How many nodes `place_from` has visited on this thread, for the tests that count the work of a layout.
    static PLACED: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

impl<const N: usize> Tree<N> {
    /// Runs the rewrite passes after events and mutations: disabled state is passed down, the
    /// layout is redone if something asked for it (or `bounds` changed), and the hovered widget is
    /// refreshed against the new layout. Does nothing when nothing changed.
    ///
    /// Only what changed is laid out: a node is measured again when it or something under it asked for it, and a subtree
    /// is placed again when its arrangement can have changed (it was changed itself, a child changed size, or its length
    /// is shared out by a parent that was changed). A new screen size, theme or font measures and places everything.
    /// A paragraph or flow whose width came out other than the one it was measured at settles in a second, full pass.
    pub fn update<M: fusuma_render::Measure>(&mut self, renderer: &M, theme: &Theme, bounds: Rect) {
        self.update_disabled();
        self.shadow_reach = theme.elevation.saturating_mul(2).max(
            if theme.elevation_style == crate::elevation::ElevationStyle::Off {
                0
            } else {
                crate::elevation::Elevation::Lifted.margin()
            },
        );
        self.layout(renderer, theme, bounds);
    }

    /// Passes "disabled" down: a node is disabled if it or any ancestor is.
    fn update_disabled(&mut self) {
        if !self.disabled_dirty {
            return;
        }
        self.disabled_dirty = false;
        let Some(root) = self.root.map(usize::from) else {
            return;
        };
        let mut cur = Some(root);
        while let Some(i) = cur {
            let inherited = self.nodes[i]
                .parent
                .is_some_and(|p| self.nodes[usize::from(p)].disabled_eff);
            let now = self.nodes[i].disabled() || inherited;
            if now != self.nodes[i].disabled_eff {
                self.nodes[i].disabled_eff = now;
                self.request(i, Flags::PAINT | Flags::ANIM);
                if now {
                    // A widget that can no longer be used lets go of the pointer.
                    self.cancel_custom_press(i);
                    self.nodes[i].active = false;
                    self.nodes[i].hovered = false;
                    let id = self.id_of(i);
                    if self.captured == Some(id) {
                        self.captured = None;
                    }
                    if self.hovered == Some(id) {
                        self.hovered = None;
                    }
                    // Nor can it keep the keyboard.
                    if self.focus == Some(id) {
                        self.focus = None;
                        self.focus_visible = false;
                    }
                }
            }
            cur = self.preorder_next(i, root);
        }
    }

    fn layout<M: fusuma_render::Measure>(&mut self, renderer: &M, theme: &Theme, bounds: Rect) {
        let Some(root) = self.root.map(usize::from) else {
            return;
        };
        let full = self.nodes[root].sub.has(Flags::LAYOUT) || self.bounds != Some(bounds);
        if !full && !self.nodes[root].sub.has(Flags::PLACE) {
            return;
        }
        let moved = self.bounds != Some(bounds);
        self.bounds = Some(bounds);
        let margin = theme.spacing.lg;
        if full {
            // Measure: every node after its children, the ones whose subtree changed (a node that did not keeps its
            // size). A new size of the screen, a theme or a font changes them all.
            let all = core::mem::take(&mut self.measure_all) || moved;
            if all {
                // A new screen: a flow wraps at what the screen gives it again, not at the width it had (which could only ever
                // make it narrower).
                for n in &mut self.nodes {
                    if let Kind::Flow { wrap_w, .. } = &mut n.kind {
                        *wrap_w = 0;
                    }
                }
            }
            // Without `all`, only the nodes whose subtree changed, and the walk goes down only where something did.
            let mut cur = Some(if all {
                self.leftmost_leaf(root)
            } else {
                self.first_changed_leaf(root)
            });
            while let Some(i) = cur {
                if all || self.nodes[i].sub.has(Flags::LAYOUT) {
                    let before = (self.nodes[i].size, self.nodes[i].base());
                    self.remeasure(i, renderer, theme);
                    if !all {
                        self.mark_arrangement(i, before);
                    }
                }
                cur = if i == root {
                    None
                } else if all {
                    self.post_next(i)
                } else {
                    self.post_next_changed(i)
                };
            }
            // Place: every node before its children. When only some nodes changed, only the subtrees whose arrangement
            // can have changed are placed again (a node that kept its size and its place leaves its parent's other
            // children where they are).
            if all {
                self.place_all(root, bounds, margin);
            } else {
                self.place_dirty(bounds, margin);
                self.place_overlays(bounds, margin);
                #[cfg(any(test, feature = "check-layout"))]
                self.assert_placed_like_a_full_layout(root, bounds, margin);
            }
            // A paragraph wraps to the width its parent gave it, which is only known now: if that is not the width it
            // was measured at, measure again with it (a paragraph's height depends on its width). Twice is enough for
            // text nested in text-sized containers; more would only chase a layout that does not settle.
            for _ in 0..2 {
                if !self.settle_paragraphs() {
                    break;
                }
                let mut cur = Some(self.leftmost_leaf(root));
                while let Some(i) = cur {
                    self.remeasure(i, renderer, theme);
                    cur = if i == root { None } else { self.post_next(i) };
                }
                self.place_all(root, bounds, margin);
            }
        } else {
            // Only where children sit changed (a scroll moved, a node slid): sizes are the same, so place the
            // subtrees that asked and leave the rest of the tree alone.
            self.place_dirty(bounds, margin);
        }
        // A widget the keyboard moved to may be scrolled out of sight: scroll to it with the fresh
        // positions, then place again with the new offsets.
        if let Some(target) = self.pending_reveal.take().and_then(|id| self.slot(id)) {
            self.reveal(target);
            if self.nodes[root].sub.has(Flags::LAYOUT) {
                self.place_all(root, bounds, margin);
            } else if self.nodes[root].sub.has(Flags::PLACE) {
                self.place_dirty(bounds, margin);
            }
        }
        // The cursor of a text field a press landed on, and where the caret is.
        self.resolve_input(renderer, theme);
        self.clear_requests(Flags::LAYOUT);
        self.clear_requests(Flags::PLACE);
        // From here the rows are where they will be drawn, so a change in the shifting window can be drawn over it.
        self.shift_laid = self.shift.is_some();
        // Things may have moved under the pointer.
        if let Some(p) = self.pointer {
            let h = self.hit(p);
            self.set_hover(h);
        }
    }

    /// After node `i` was measured again (it was `before`): asks for the placing of what its change can move. A node
    /// that was changed itself (its children, its style) places its children again, and its parent too, because its
    /// length (fill, fixed, content) is the parent's to share out; a node whose size changed moves its siblings.
    fn mark_arrangement(&mut self, i: usize, before: (Size, u32)) {
        let changed = (self.nodes[i].size, self.nodes[i].base()) != before;
        let touched = self.nodes[i].own.has(Flags::LAYOUT);
        if !(changed || touched) {
            return;
        }
        if touched {
            self.request_quiet(i, Flags::PLACE);
        }
        if let Some(p) = self.nodes[i].parent {
            self.request_quiet(usize::from(p), Flags::PLACE);
        }
    }

    /// A dialog, a menu or a toast is placed by where something else is (the middle of the screen, a widget it hangs from),
    /// so it is placed again after the nodes that may have moved.
    fn place_overlays(&mut self, bounds: Rect, margin: u32) {
        if self.overlays == 0 {
            return;
        }
        for i in 0..self.nodes.len() {
            if self.nodes[i].alive()
                && matches!(self.nodes[i].kind, Kind::Dialog { .. } | Kind::Toast { .. })
            {
                self.place_from(i, i, bounds, margin);
            }
        }
    }

    /// For tests and the `check-layout` feature: lays the whole tree out from the root on a copy and requires the same places as
    /// the incremental pass gave. Every test that lays a tree out twice, and the fuzz targets, check that skipping the untouched
    /// subtrees is not visible.
    #[cfg(any(test, feature = "check-layout"))]
    fn assert_placed_like_a_full_layout(&self, root: usize, bounds: Rect, margin: u32) {
        #[cfg(test)]
        let counted = PLACED.with(core::cell::Cell::get);
        let mut full = self.clone();
        full.place_all(root, bounds, margin);
        #[cfg(test)]
        PLACED.with(|c| c.set(counted));
        for i in 0..self.nodes.len() {
            // A root that is hidden is not placed by anything, so it is wherever it was; a full layout puts it on the screen.
            if self.nodes[i].alive() && !(i == root && self.nodes[i].hidden()) {
                assert!(
                    !self.nodes[i].own.has(Flags::KEPT),
                    "node {i} is still marked as moved with its parent"
                );
                assert_eq!(
                    self.nodes[i].rect, full.nodes[i].rect,
                    "node {i} ({:?}) is not where a full layout puts it",
                    self.nodes[i].kind
                );
            }
        }
    }

    /// The first node, going down through the children that changed ([`Flags::LAYOUT`] in their subtree), after which `i` is
    /// the next to measure in the order children before parents.
    fn first_changed_leaf(&self, mut i: usize) -> usize {
        while let Some(c) = self.first_changed_child(self.nodes[i].first) {
            i = c;
        }
        i
    }

    /// The first of the siblings from `from` on whose subtree changed.
    fn first_changed_child(&self, mut from: Option<u16>) -> Option<usize> {
        while let Some(c) = from {
            if self.nodes[usize::from(c)].sub.has(Flags::LAYOUT) {
                return Some(usize::from(c));
            }
            from = self.nodes[usize::from(c)].next;
        }
        None
    }

    /// After `i`, the next node to measure when only what changed is measured: a later sibling that changed (and what changed
    /// under it), or the parent.
    fn post_next_changed(&self, i: usize) -> Option<usize> {
        match self.first_changed_child(self.nodes[i].next) {
            Some(n) => Some(self.first_changed_leaf(n)),
            None => self.nodes[i].parent.map(usize::from),
        }
    }

    /// Places the subtrees of the nodes that asked for it ([`Flags::PLACE`]), looking only where something asked. A node that
    /// asked is placed with everything under it, so what is under it is not looked at again.
    fn place_dirty(&mut self, bounds: Rect, margin: u32) {
        let Some(root) = self.root.map(usize::from) else {
            return;
        };
        self.reuse = true;
        let mut cur = Some(root);
        while let Some(i) = cur {
            if !self.nodes[i].sub.has(Flags::PLACE) {
                cur = self.after_subtree(i, root);
            } else if self.nodes[i].own.has(Flags::PLACE) {
                self.place_from(i, i, bounds, margin);
                cur = self.after_subtree(i, root);
            } else {
                cur = self.preorder_next(i, root);
            }
        }
        self.reuse = false;
    }

    /// The width a paragraph or flow `n` wraps at: its own if that is fixed, else (as its [`Intrinsic`] says) the narrowest or
    /// widest it can be, or the width it was last placed at (`wrap_w`), else the screen's; a fit-content one is held to its limit.
    fn wrap_at(&self, n: &Node, wrap_w: u32) -> u32 {
        let pad = n.style.pad_w();
        if let Length::Fixed(w) = n.style.width {
            return w.saturating_sub(pad);
        }
        let room = if wrap_w > 0 {
            wrap_w
        } else {
            self.bounds.map_or(u32::MAX, |b| b.w).saturating_sub(pad)
        };
        match n.style.wrapping() {
            Intrinsic::Auto => room,
            Intrinsic::MinContent => 1,
            Intrinsic::MaxContent => u32::MAX,
            Intrinsic::FitContent => room.min(n.style.bounds(Axis::Row).1.saturating_sub(pad)),
        }
    }

    /// Remembers for every paragraph and flow the width it was placed at; true when one changed.
    fn settle_paragraphs(&mut self) -> bool {
        if self.wrapped == 0 {
            return false;
        }
        let mut changed = false;
        for n in &mut self.nodes {
            let (alive, rect_w, pad) = (n.alive(), n.rect.w, n.style.pad_w());
            if let Kind::Paragraph { wrap_w, .. } | Kind::Flow { wrap_w, .. } = &mut n.kind
                && alive
            {
                let width = rect_w.saturating_sub(pad);
                if *wrap_w != width {
                    *wrap_w = width;
                    changed = true;
                }
            }
        }
        changed
    }

    /// Lays the tree out again at the same bounds, for a test that moves things between frames.
    #[cfg(test)]
    pub(crate) fn relayout<M: fusuma_render::Measure>(&mut self, renderer: &M, theme: &Theme) {
        if let Some(b) = self.bounds {
            self.update(renderer, theme, b);
        }
    }

    /// Puts every node where its parent says, from the root down.
    fn place_all(&mut self, root: usize, bounds: Rect, margin: u32) {
        self.set_rect(root, bounds);
        self.place_from(root, root, bounds, margin);
    }

    /// Puts node `start` and everything under it where its parent says (`top` is the node the walk stays inside).
    fn place_from(&mut self, start: usize, top: usize, bounds: Rect, margin: u32) {
        let mut cur = Some(start);
        while let Some(i) = cur {
            #[cfg(test)]
            PLACED.with(|c| c.set(c.get() + 1));
            // A hidden node is given no place and nothing in it is placed: it keeps what it had for when it is shown.
            if self.nodes[i].hidden() {
                cur = self.after_subtree(i, top);
                continue;
            }
            // Moved with its parent, as it was: what is under it is where it should be already.
            if self.nodes[i].own.has(Flags::KEPT) {
                self.nodes[i].own.remove(Flags::KEPT);
                cur = self.after_subtree(i, top);
                continue;
            }
            if let Kind::Dialog {
                open,
                popover,
                sheet,
                ..
            } = self.nodes[i].kind
            {
                // A dialog sits in the middle of the screen at its own size, kept `margin` from the edges; a closed
                // one takes no room at all (one that is closing still has its place until it is gone). A menu hangs
                // from its widget instead.
                let rect = if !(open || self.dialog_visible(i)) {
                    Rect::new(bounds.x, bounds.y, 0, 0)
                } else if let Some(p) = popover {
                    self.popover_rect(i, p, bounds, margin.min(4))
                } else if sheet {
                    let s = self.nodes[i].size;
                    let h = s.h.min(bounds.h / 4 * 3);
                    Rect::new(
                        bounds.x,
                        offset(bounds.bottom(), -i64::from(h)),
                        bounds.w,
                        h,
                    )
                } else {
                    let s = self.nodes[i].size;
                    let w = s.w.min(bounds.w.saturating_sub(margin.saturating_mul(2)));
                    let h = s.h.min(bounds.h.saturating_sub(margin.saturating_mul(2)));
                    let at = crate::paint::centred(bounds, fusuma_render::Size::new(w, h));
                    Rect::new(at.x, at.y, w, h)
                };
                self.set_rect(i, rect);
            }
            if matches!(self.nodes[i].kind, Kind::Toast { .. }) {
                let rect = self.toast_rect(i, bounds, margin);
                self.set_rect(i, rect);
            }
            self.place_children(i);
            cur = self.preorder_next(i, top);
        }
    }

    /// Measures node `i` and keeps its size and where its first line of text sits.
    fn remeasure<M: fusuma_render::Measure>(&mut self, i: usize, renderer: &M, theme: &Theme) {
        let size = self.measure(i, renderer, theme);
        #[cfg(feature = "box-model")]
        {
            let base = self.measure_baseline(i, size, renderer, theme);
            self.nodes[i].baseline = u16::try_from(base).unwrap_or(u16::MAX);
        }
        self.nodes[i].size = size;
    }

    /// How far down from its top the first line of text of node `i` (of `size`) sits: a line's ascent is taken as four fifths
    /// of its height, which holds across fonts well enough to line text of different sizes up. A container takes its first
    /// child's; a node with no text has its bottom edge.
    #[cfg(feature = "box-model")]
    fn measure_baseline<M: fusuma_render::Measure>(
        &self,
        i: usize,
        size: Size,
        renderer: &M,
        theme: &Theme,
    ) -> u32 {
        let n = &self.nodes[i];
        let top = n.style.pads()[1];
        match n.kind {
            // The height measured already, less what is around it: no second measuring of the text.
            Kind::Label { .. } => {
                top.saturating_add(share(size.h.saturating_sub(n.style.pad_h()), 4, 5))
            }
            Kind::Paragraph { role, .. } => {
                top.saturating_add(share(Self::line_metrics(renderer, theme, role).0, 4, 5))
            }
            Kind::Button { .. } => {
                let text = size.h.saturating_sub(theme.spacing.sm.saturating_mul(2));
                (size.h / 2).saturating_add(share(text, 3, 10))
            }
            Kind::Stack(_)
            | Kind::Flow { .. }
            | Kind::Scroll { .. }
            | Kind::Dialog { .. }
            | Kind::Surface { .. } => match self.live(n.first) {
                Some(c) => {
                    let child = &self.nodes[usize::from(c)];
                    top.saturating_add(child.style.margin_px())
                        .saturating_add(child.base())
                }
                None => size.h,
            },
            _ => size.h,
        }
    }

    /// The size node `i` wants, from its content and its style.
    fn measure<M: fusuma_render::Measure>(&self, i: usize, renderer: &M, theme: &Theme) -> Size {
        let n = &self.nodes[i];
        let (pad_w, pad_h) = (n.style.pad_w(), n.style.pad_h());
        let content = match n.kind {
            Kind::Label { text, role } => {
                renderer.measure_text(text.as_str(), &theme.text_style(role))
            }
            Kind::Button { text, icon, .. } => {
                let t = Self::measure_icon_text(renderer, theme, icon, false, text.as_str()).size();
                // In cells a button has brackets and a space inside each.
                let extra = if theme.cells { 2 } else { 0 };
                Size::new(
                    t.w.saturating_add(theme.spacing.md.saturating_mul(2))
                        .saturating_add(extra),
                    t.h.saturating_add(theme.spacing.sm.saturating_mul(2))
                        .max(theme.control_height),
                )
            }
            Kind::Paragraph { text, role, wrap_w } => {
                // Wrapped to the width it was given, its own if that is fixed, else the last one it got, else the
                // screen's.
                let wrap = self.wrap_at(n, wrap_w);
                Self::measure_paragraph(renderer, theme, text.as_str(), role, wrap)
            }
            Kind::Flow { wrap_w, cols, .. } => {
                // Wrapped to its own width if that is fixed, else the one it was last placed at, else the screen's.
                let avail = self.wrap_at(n, wrap_w);
                let _ = cols;
                self.flow_size(i, avail, n.style.width == Length::Content && wrap_w == 0)
            }
            Kind::Spacer => Size::new(0, 0),
            Kind::Checkbox { .. }
            | Kind::Radio { .. }
            | Kind::ListItem { .. }
            | Kind::Tab { .. }
            | Kind::Progress { .. }
            | Kind::Segments { .. }
            | Kind::Sprite { .. }
            | Kind::Gauge { .. }
            | Kind::Spinner { .. }
            | Kind::Switch { .. }
            | Kind::Slider { .. }
            | Kind::Splitter { .. }
            | Kind::Image { .. }
            | Kind::Chart { .. }
            | Kind::Toast { .. }
            | Kind::TextInput { .. } => self.measure_widget(i, renderer, theme),
            Kind::Custom { .. } => self.measure_custom(i, renderer, theme),
            Kind::Stack(_) | Kind::Scroll { .. } | Kind::Dialog { .. } | Kind::Surface { .. } => {
                let axis = match n.kind {
                    Kind::Stack(axis) => axis,
                    _ => Axis::Column,
                };
                let (mut main, mut cross, mut count) = (0u32, 0u32, 0u32);
                // Children lined up by baseline take what is above it and what is below it, not the tallest of them.
                let (mut above, mut below) = (0u32, 0u32);
                let mut c = n.first;
                while let Some(ci) = c {
                    let child = &self.nodes[usize::from(ci)];
                    // A dialog under this container is out of its flow: it takes no room here.
                    if child.skipped() {
                        c = child.next;
                        continue;
                    }
                    let m = child.style.margin_px().saturating_mul(2);
                    main = main.saturating_add(main_of(axis, child.size).saturating_add(m));
                    if axis == Axis::Row
                        && child.style.align_in(n.style.align) == CrossAlign::Baseline
                    {
                        let up = child.style.margin_px().saturating_add(child.base());
                        above = above.max(up);
                        below = below.max(child.size.h.saturating_add(m).saturating_sub(up));
                    } else {
                        cross = cross.max(cross_of(axis, child.size).saturating_add(m));
                    }
                    count += 1;
                    c = child.next;
                }
                cross = cross.max(above.saturating_add(below));
                main = main
                    .saturating_add(u32::from(n.style.gap).saturating_mul(count.saturating_sub(1)));
                size_of(axis, main, cross)
            }
        };
        let mut w = match n.style.width {
            Length::Fixed(w) => w,
            _ => content.w.saturating_add(pad_w),
        };
        let mut h = match n.style.height {
            Length::Fixed(h) => h,
            _ => content.h.saturating_add(pad_h),
        };
        // One side with a length and the other without: the ratio says what the other is.
        match (n.style.width, n.style.height) {
            (Length::Fixed(_), Length::Content) => h = n.style.by_ratio(w, true).unwrap_or(h),
            (Length::Content, Length::Fixed(_)) => w = n.style.by_ratio(h, false).unwrap_or(w),
            _ => {}
        }
        n.style.clamp(Size::new(w, h))
    }

    /// The next non-skipped child at or after `c`.
    pub(crate) fn live(&self, mut c: Option<u16>) -> Option<u16> {
        while let Some(ci) = c {
            if !self.nodes[usize::from(ci)].skipped() {
                break;
            }
            c = self.nodes[usize::from(ci)].next;
        }
        c
    }

    /// Visits the live children of grid `i` with the column each starts in, how many it covers and its row (a child that does not fit
    /// the rest of the row starts the next one), the way `flow_next` sets them out.
    fn grid_each(&self, i: usize, cols: u8, mut f: impl FnMut(&Node, u32, u32, u32)) {
        let cols = u32::from(cols.max(1));
        let mut walk = Spans::default();
        let (mut col, mut row) = (0, 0);
        let dense = self.dense_grid(i);
        let mut c = self.first_in(i);
        while let Some(ci) = c {
            let n = &self.nodes[usize::from(ci)];
            let span = n.style.span_of().min(cols);
            if dense {
                let (row, col) = self.dense_place(ci).unwrap_or_default();
                f(n, col, span, row);
                c = self.after(i, ci);
                continue;
            }
            // Past the end of the row, or no free place in it: the next row (children lying over it keep their columns).
            let at = loop {
                if let Some(at) = free_run(col, span, cols, walk.occ) {
                    break at;
                }
                walk.begin_row();
                row += 1;
                col = 0;
            };
            f(n, at, span, row);
            walk.lie_over(at, span, n.style.rspan_of(), ci, 0, 0);
            col = at + span;
            if col >= cols {
                walk.begin_row();
                row += 1;
                col = 0;
            }
            c = self.after(i, ci);
        }
    }

    /// How wide a grid's columns are at `avail`: each track as it says, or, with no tracks, equal columns that share the width.
    /// With no width of its own yet (`natural`) a column is as wide as its widest cell.
    fn grid_cols(&self, i: usize, avail: u32, natural: bool, avail_h: Option<u32>) -> Cols {
        let cols = self.grid_widths(i, avail, natural);
        self.grid_rows(i, cols, (avail, avail_h))
    }

    /// Adds how tall the rows are, where the grid says: all of one length, or equal shares of the height the grid has.
    #[cfg(feature = "box-model")]
    fn grid_rows(&self, i: usize, mut cols: Cols, (avail, avail_h): (u32, Option<u32>)) -> Cols {
        let st = &self.nodes[i].style;
        if cols.n == 0 {
            return cols;
        }
        if let TrackSize::Fixed(px) = st.first_row.size() {
            cols.head = Some(u32::from(px));
        }
        let (head, head_rows) = (cols.head.unwrap_or(0), u32::from(cols.head.is_some()));
        match (st.rows.size(), avail_h) {
            (TrackSize::Fixed(px), _) => cols.row_h = Some(u32::from(px)),
            // Equal rows share a height the grid has of its own (not one it takes from its rows).
            (TrackSize::Fill(_), Some(h)) if st.height != Length::Content => {
                let mut rows = 0u32;
                self.grid_each(i, cols.n, |n, _, _, row| {
                    rows = rows.max(row + n.style.rspan_of())
                });
                let gaps = st.row_gap_px().saturating_mul(rows.saturating_sub(1));
                let room = h.saturating_sub(gaps).saturating_sub(head);
                cols.share = Some((room, rows.saturating_sub(head_rows)));
            }
            // Auto rows in a grid taller than they are: they grow by an equal share each, as CSS does.
            (TrackSize::Auto, Some(h)) if st.height != Length::Content => {
                let used = self.flow_size(i, avail, false).h;
                let mut rows = 0u32;
                self.grid_each(i, cols.n, |n, _, _, row| {
                    rows = rows.max(row + n.style.rspan_of())
                });
                cols.extra = Some((h.saturating_sub(used), rows.saturating_sub(head_rows)));
            }
            _ => {}
        }
        cols
    }

    #[cfg(not(feature = "box-model"))]
    fn grid_rows(&self, _: usize, cols: Cols, _: (u32, Option<u32>)) -> Cols {
        cols
    }

    /// How wide the columns of grid `i` are (see `grid_cols`).
    fn grid_widths(&self, i: usize, avail: u32, natural: bool) -> Cols {
        let Kind::Flow { cols, tracks, .. } = self.nodes[i].kind else {
            return Cols::NONE;
        };
        if cols == 0 {
            return Cols::NONE;
        }
        let gap = u32::from(self.nodes[i].style.gap);
        let gaps = gap.saturating_mul(u32::from(cols).saturating_sub(1));
        let shared = avail.saturating_sub(gaps);
        let outer = |n: &Node| {
            n.size
                .w
                .saturating_add(n.style.margin_px().saturating_mul(2))
        };
        if tracks[0] == Track::EQUAL {
            let each = shared / u32::from(cols);
            let cell = if natural {
                let mut widest = 0;
                self.grid_each(i, cols, |n, _, span, _| {
                    let w = outer(n).saturating_sub(gap.saturating_mul(span - 1)) / span;
                    widest = widest.max(w);
                });
                widest.min(each)
            } else {
                each
            };
            return Cols {
                n: cols,
                cell,
                ..Cols::NONE
            };
        }
        let (mut widest, mut limited) = ([0u32; 8], [false; 8]);
        self.grid_each(i, cols, |n, col, span, _| {
            if span == 1 {
                widest[col as usize] = widest[col as usize].max(outer(n));
                // A column that nothing asks for anything of (a percent, an empty box) has no limit to how far it may grow.
                limited[col as usize] |= outer(n) > 0;
            }
        });
        // A child over several columns asks the auto ones it covers for what the columns it covers do not already give it, equally;
        // the shortest spans first, as CSS does. A column whose children ask for something is as wide as they ask and is only
        // widened when every column the spanning child covers is like that: the others take the need first.
        for sp in 2..=u32::from(cols.min(8)) {
            self.grid_each(i, cols, |n, col, span, _| {
                if span != sp {
                    return;
                }
                let range = col as usize..(col + span) as usize;
                let have = range
                    .clone()
                    .fold(0u32, |a, k| {
                        a.saturating_add(match tracks[k].size() {
                            TrackSize::Fixed(px) => u32::from(px),
                            _ => widest[k],
                        })
                    })
                    .saturating_add(gap.saturating_mul(span - 1));
                // One that covers a filling column leaves the auto ones alone: the fill takes what it needs.
                if range
                    .clone()
                    .any(|k| matches!(tracks[k].size(), TrackSize::Fill(_)))
                {
                    return;
                }
                let auto = |k: usize| tracks[k].size() == TrackSize::Auto;
                let free = |k: usize| auto(k) && !limited[k];
                let only_free = range.clone().any(free);
                let takes = |k: usize| if only_free { free(k) } else { auto(k) };
                let autos = range.clone().filter(|&k| takes(k)).count() as u32;
                let need = outer(n).saturating_sub(have);
                if autos > 0 && need > 0 {
                    let (each, mut extra) = (need / autos, need % autos);
                    for k in range {
                        if takes(k) {
                            widest[k] += each + u32::from(extra > 0);
                            extra = extra.saturating_sub(1);
                        }
                    }
                }
            });
        }
        let mut w = [0u32; 8];
        let (mut taken, mut weights) = (0u32, 0u32);
        for k in 0..usize::from(cols.min(8)) {
            match tracks[k].size() {
                TrackSize::Fixed(px) => w[k] = u32::from(px),
                TrackSize::Fill(f) if !natural => {
                    weights = weights.saturating_add(u32::from(f));
                    continue;
                }
                _ => w[k] = widest[k],
            }
            taken = taken.saturating_add(w[k]);
        }
        let (mut room, mut left) = (shared.saturating_sub(taken), weights);
        for k in 0..usize::from(cols.min(8)) {
            if let (TrackSize::Fill(f), false) = (tracks[k].size(), natural) {
                let f = u32::from(f);
                // To the nearest pixel; what is over or short is carried to the next, so the columns add up to the room.
                let share = ((u64::from(room) * u64::from(f) + u64::from(left) / 2)
                    .checked_div(u64::from(left))
                    .unwrap_or(0) as u32)
                    .min(room);
                w[k] = share;
                room = room.saturating_sub(share);
                left = left.saturating_sub(f);
            }
        }
        // With nothing to fill, what is left goes to the auto tracks, equally (CSS stretches them, `justify-content: normal`).
        if weights == 0 && !natural && room > 0 {
            let autos = (0..usize::from(cols.min(8)))
                .filter(|&k| tracks[k].size() == TrackSize::Auto)
                .count() as u32;
            if let Some(each) = room.checked_div(autos) {
                let mut extra = room % autos;
                for k in 0..usize::from(cols.min(8)) {
                    if tracks[k].size() == TrackSize::Auto {
                        w[k] += each + u32::from(extra > 0);
                        extra = extra.saturating_sub(1);
                    }
                }
            }
        }
        Cols {
            cell: 0,
            w,
            tracks: true,
            n: cols,
            row_h: None,
            share: None,
            extra: None,
            head: None,
        }
    }

    /// Begins the next line of flow `i`: how many children fit it and how tall it is, with the cursor left before its first child.
    /// False when there are no more lines. A line that no child fits (columns taken by children from above) is empty, and the
    /// next one begins.
    fn flow_line(&self, i: usize, avail: u32, grid: &Cols, cur: &mut FlowCursor) -> bool {
        let gap = u32::from(self.nodes[i].style.gap);
        let cols = u32::from(grid.n);
        let dense = cols > 0 && self.dense_grid(i);
        // Start a line: how many children fit it, and how tall it is. A line that no child fits (columns taken by
        // children from above) is empty, and the next one begins.
        loop {
            let at = if cur.started {
                cur.after
            } else {
                self.first_in(i)
            };
            if at.is_none() && !cur.spans.pending() {
                return false;
            }
            if cur.started {
                cur.y = cur
                    .y
                    .saturating_add(cur.line_h)
                    .saturating_add(self.nodes[i].style.row_gap_px());
            }
            cur.started = true;
            if cols > 0 {
                cur.spans.begin_row();
            }
            let (mut width, mut height, mut count, mut end) = (0u32, 0u32, 0u32, 0u32);
            let mut d = at;
            while let Some(di) = d {
                let n = &self.nodes[usize::from(di)];
                let m2 = n.style.margin_px().saturating_mul(2);
                if cols > 0 {
                    let span = n.style.span_of().min(cols);
                    let place = if dense {
                        // Where the table put it, if that is this row.
                        self.dense_place(di)
                            .filter(|&(row, _)| row == cur.row)
                            .map(|(_, col)| col)
                    } else {
                        free_run(end, span, cols, cur.spans.occ)
                    };
                    let Some(at) = place else {
                        break;
                    };
                    end = end.max(at + span);
                } else {
                    let add = if count > 0 {
                        gap.saturating_add(n.size.w).saturating_add(m2)
                    } else {
                        n.size.w.saturating_add(m2)
                    };
                    if count > 0 && width.saturating_add(add) > avail {
                        break;
                    }
                    width = width.saturating_add(add);
                }
                // A child that lies over rows below is as tall as them all: it does not set this row's height.
                if cols == 0 || n.style.rspan_of() == 1 {
                    height = height.max(n.size.h.saturating_add(m2));
                }
                count += 1;
                d = self.after(i, di);
            }
            if cols > 0 {
                width = grid.span(0, end, gap);
            }
            // The row reaches down to the bottom of any child that ends in it.
            height = height.max(cur.spans.floor.saturating_sub(cur.y));
            cur.left = count;
            // A first row of its own is what it says; the rows after it count from there.
            let k = cur.row.saturating_sub(u32::from(grid.head.is_some()));
            let slice = |room: u32, n: u32| {
                let at = |k: u32| (u64::from(room) * u64::from(k) / u64::from(n.max(1))) as u32;
                at(k + 1) - at(k)
            };
            cur.line_h = match (grid.head, grid.row_h, grid.share) {
                (Some(h), ..) if cur.row == 0 => h,
                (_, Some(h), _) => h,
                // Equal rows: the cumulative share, so they add up to the room exactly.
                (_, None, Some((room, n))) => slice(room, n),
                _ => height.saturating_add(grid.extra.map_or(0, |(room, n)| slice(room, n))),
            };
            cur.row += 1;
            if cols > 0 {
                cur.spans.end_row(cur.y.saturating_add(cur.line_h));
            }
            cur.x = 0;
            cur.col = 0;
            cur.next = at;
            cur.after = d;
            cur.widest = cur.widest.max(width);
            if count > 0 {
                break;
            }
        }
        true
    }

    /// Walks every line of flow `i` without handing out its children, leaving the cursor at the end. A grid has to see its children
    /// (the ones that lie over rows below take columns from the lines after), so it goes through them one by one.
    fn flow_lines(&self, i: usize, avail: u32, grid: &Cols, cur: &mut FlowCursor) {
        if grid.n > 0 {
            while self.flow_next(i, avail, grid, cur).is_some() {}
        } else {
            while self.flow_line(i, avail, grid, cur) {
                cur.left = 0;
            }
        }
    }

    /// The next child of flow `i` and where it goes, breaking lines at `avail` (a child wider than that has a line of its
    /// own) or, in a grid, when the columns are used up: `(child, x, y, line height, width)`, all of the child with its margins.
    /// `None` at the end. Nothing is allocated, so a layout walks the children once.
    fn flow_next(
        &self,
        i: usize,
        avail: u32,
        grid: &Cols,
        cur: &mut FlowCursor,
    ) -> Option<(usize, u32, u32, u32, u32)> {
        let gap = u32::from(self.nodes[i].style.gap);
        let cols = u32::from(grid.n);
        if cur.left == 0 && !self.flow_line(i, avail, grid, cur) {
            return None;
        }
        let ci = cur.next?;
        let n = &self.nodes[usize::from(ci)];
        let (x, w) = if cols > 0 {
            let span = n.style.span_of().min(cols);
            // The line was worked out with this same walk, so there is a place.
            let col = if self.dense_grid(i) {
                self.dense_place(ci).map_or(cur.col, |(_, col)| col)
            } else {
                free_run(cur.col, span, cols, cur.spans.occ).unwrap_or(cur.col)
            };
            let m2 = n.style.margin_px().saturating_mul(2);
            cur.spans.lie_over(
                col,
                span,
                n.style.rspan_of(),
                ci,
                cur.y,
                n.size.h.saturating_add(m2),
            );
            cur.col = col + span;
            (grid.start(col, gap), grid.span(col, span, gap))
        } else {
            (
                cur.x,
                n.size
                    .w
                    .saturating_add(n.style.margin_px().saturating_mul(2)),
            )
        };
        let out = (usize::from(ci), x, cur.y, cur.line_h, w);
        cur.x = cur.x.saturating_add(w).saturating_add(gap);
        cur.next = self.after(i, ci);
        cur.left -= 1;
        Some(out)
    }

    /// The size of flow `i` wrapped at `avail`: the widest line and the height of all lines.
    fn flow_size(&self, i: usize, avail: u32, natural: bool) -> Size {
        let grid = self.grid_cols(i, avail, natural, None);
        let mut cur = FlowCursor::default();
        self.flow_lines(i, avail, &grid, &mut cur);
        let h = if cur.started {
            cur.y.saturating_add(cur.line_h)
        } else {
            0
        };
        Size::new(cur.widest, h)
    }

    /// A child that spans rows was put at the size it asks for; now its last row is known, it reaches down to the bottom of it.
    #[cfg(feature = "box-model")]
    fn stretch_spanning(&mut self, i: usize, inner: Rect, spans: &mut Spans) {
        while let Some(e) = spans.take_ended() {
            let k = usize::from(e.kid);
            let (st, r) = (self.nodes[k].style, self.nodes[k].rect);
            if self.nodes[i].style.align != CrossAlign::Stretch || st.height != Length::Content {
                continue;
            }
            let bottom = offset(inner.y, i64::from(e.bottom) - i64::from(st.margin_px()));
            let h = (i64::from(bottom) - i64::from(r.y)).max(i64::from(r.h)) as u32;
            self.set_rect(k, Rect::new(r.x, r.y, r.w, h));
        }
    }

    #[cfg(not(feature = "box-model"))]
    fn stretch_spanning(&mut self, _: usize, _: Rect, _: &mut Spans) {}

    /// How far down each line of wrapping flow `i` is moved by its `align-content`: the room the flow has left under the lines,
    /// handed out as it says. Nothing for a grid or for lines packed at the start.
    fn line_shifts(&self, i: usize, inner: Rect, grid: &Cols) -> LineShifts {
        let how = self.nodes[i].style.content_align();
        if how == Justify::Start || grid.n > 0 {
            return LineShifts::NONE;
        }
        let mut cur = FlowCursor::default();
        self.flow_lines(i, inner.w, grid, &mut cur);
        let used = if cur.started {
            cur.y.saturating_add(cur.line_h)
        } else {
            0
        };
        LineShifts {
            how,
            free: inner.h.saturating_sub(used),
            lines: cur.row,
        }
    }

    /// Puts the children of a flow inside it, line by line.
    fn place_flow(&mut self, i: usize) {
        let st = self.nodes[i].style;
        let inner = st.inner(self.nodes[i].rect);
        let mut c = self.nodes[i].first;
        while let Some(ci) = c {
            let ci = usize::from(ci);
            if self.nodes[ci].hidden() {
                // No room, and no place: it keeps the state of what it holds for when it comes back.
                let at = self.nodes[i].rect;
                self.set_rect(ci, Rect::new(at.x, at.y, 0, 0));
            }
            c = self.nodes[ci].next;
        }
        let grid = self.grid_cols(i, inner.w, false, Some(inner.h));
        let lines = self.line_shifts(i, inner, &grid);
        let mut cur = FlowCursor::default();
        loop {
            let next = self.flow_next(i, inner.w, &grid, &mut cur);
            self.stretch_spanning(i, inner, &mut cur.spans);
            let Some((ci, x, y, line_h, w)) = next else {
                break;
            };
            let y = y.saturating_add(lines.shift(cur.row.saturating_sub(1)));
            let n = &self.nodes[ci];
            let (s, style) = (n.size, n.style);
            let m = style.margin_px();
            let m2 = m.saturating_mul(2);
            let (bw, dx) = if grid.n > 0 {
                Self::in_cell(&style, &st, s.w, (w, m2))
            } else {
                (s.w, 0)
            };
            let h = match (style.height, st.align) {
                (Length::Fixed(f), _) => f,
                (_, CrossAlign::Stretch) => line_h.saturating_sub(m2),
                _ => s.h,
            };
            let dy = match st.align {
                CrossAlign::Start | CrossAlign::Stretch | CrossAlign::Baseline => 0,
                CrossAlign::Center => line_h.saturating_sub(h.saturating_add(m2)) / 2,
                CrossAlign::End => line_h.saturating_sub(h.saturating_add(m2)),
            };
            let (sx, sy) = self.nodes[ci].shift;
            let x = i64::from(x) + i64::from(m) + i64::from(dx);
            let left = if self.rtl {
                offset(inner.right(), -(x + i64::from(bw)))
            } else {
                offset(inner.x, x)
            };
            let rect = Rect::new(
                left,
                offset(inner.y, i64::from(y) + i64::from(m) + i64::from(dy)),
                bw,
                h,
            );
            self.put_child(ci, rect.translate(i32::from(sx), i32::from(sy)));
        }
    }

    /// How wide a child of a grid is in its cell and how far from the start of the cell it begins. A child with a width of its
    /// own (fixed, or a percent) keeps it, and one without fills the cell, as in CSS. With the box model `justify-self` (or the
    /// grid's `justify-items`) changes that: `Start`, `Center` and `End` give any child its own width at that place in the cell.
    /// `own` is the width the child asks for; `area` is the width of the cell with the margins of the child, and `margins` both of
    /// them. A percent is a share of the cell, as in CSS.
    fn in_cell(child: &Style, grid: &Style, own: u32, (area, margins): (u32, u32)) -> (u32, u32) {
        let place = Self::cell_place(child, grid);
        let cell = area.saturating_sub(margins);
        let (sized, own) = match child.width {
            Length::Fixed(_) => (true, own),
            _ if child.wrapping() != Intrinsic::Auto => (true, own),
            Length::Percent(p) => (true, ((u64::from(area) * u64::from(p) + 50) / 100) as u32),
            _ => (false, own),
        };
        let width = match place {
            SelfAlign::Stretch | SelfAlign::Auto if !sized => cell,
            _ => own.min(cell),
        };
        let spare = cell - width;
        let dx = match place {
            SelfAlign::Center => spare / 2,
            SelfAlign::End => spare,
            _ => 0,
        };
        (width, dx)
    }

    /// Where a child of `grid` sits in its cell: its own `justify-self`, else the grid's `justify-items`.
    #[cfg(feature = "box-model")]
    fn cell_place(child: &Style, grid: &Style) -> SelfAlign {
        match child.justify_self {
            SelfAlign::Auto => grid.justify_items,
            other => other,
        }
    }

    /// Without the box model every child is placed as `Auto` says.
    #[cfg(not(feature = "box-model"))]
    fn cell_place(_: &Style, _: &Style) -> SelfAlign {
        SelfAlign::Auto
    }

    /// Puts child `ci` of a container at `rect`. When only what changed is being placed, and `ci` came out as big as it was
    /// with nothing under it asking for anything, what is under it is where it was relative to it: it is moved by as much as
    /// `ci` moved and marked [`Flags::KEPT`], so the walk does not place it again. That is what keeps a cell that grew from
    /// placing every card on the page again.
    fn put_child(&mut self, ci: usize, rect: Rect) {
        let old = self.nodes[ci].rect;
        self.set_rect(ci, rect);
        let n = &self.nodes[ci];
        let unchanged = !n.sub.has(Flags::PLACE | Flags::LAYOUT)
            && !n.own.has(Flags::PLACE | Flags::LAYOUT)
            && (old.w, old.h) == (rect.w, rect.h)
            && !n.hidden()
            && !matches!(n.kind, Kind::Dialog { .. } | Kind::Toast { .. });
        if !(self.reuse && unchanged) {
            return;
        }
        let (Some(dx), Some(dy)) = (rect.x.checked_sub(old.x), rect.y.checked_sub(old.y)) else {
            return;
        };
        if Self::moved(old, dx, dy).is_none() {
            return;
        }
        if dx != 0 || dy != 0 {
            // What cannot be moved is left as it is (all of it, so that `ci` is placed from the state it was in), and `ci` is
            // placed as usual.
            if !self.can_move_under(ci, dx, dy) {
                return;
            }
            self.move_under(ci, dx, dy);
        }
        self.nodes[ci].own.insert(Flags::KEPT);
    }

    /// Whether everything under `ci` can be moved by `(dx, dy)` and be where a placing would put it: false when a menu that hangs
    /// from a widget is under it (it is put under its widget, wherever that is), or a box has a position that is held at the
    /// edge of what an `i32` holds (see [`Self::moved`]). Then nothing is moved at all, so that `ci` and what is under it can be
    /// placed as usual from the state they had.
    fn can_move_under(&self, ci: usize, dx: i32, dy: i32) -> bool {
        let mut cur = self.preorder_next(ci, ci);
        while let Some(i) = cur {
            let (hidden, overlay) = (
                self.nodes[i].hidden(),
                matches!(self.nodes[i].kind, Kind::Dialog { .. } | Kind::Toast { .. }),
            );
            if !(overlay && !hidden) && Self::moved(self.nodes[i].rect, dx, dy).is_none() {
                return false;
            }
            if overlay && !hidden && self.hangs_from_a_widget(i) {
                return false;
            }
            cur = if hidden || overlay {
                self.after_subtree(i, ci)
            } else {
                self.preorder_next(i, ci)
            };
        }
        true
    }

    /// Moves everything under `ci` by `(dx, dy)` (after [`Self::can_move_under`] said it can be). A hidden node has no room but
    /// keeps a place in its parent's line, so that one moves, and what is in it stays as it is (it is placed when it is shown). A
    /// dialog or a toast is put by the screen, so it stays, with what is in it.
    fn move_under(&mut self, ci: usize, dx: i32, dy: i32) {
        let mut cur = self.preorder_next(ci, ci);
        while let Some(i) = cur {
            let hidden = self.nodes[i].hidden();
            let overlay = matches!(self.nodes[i].kind, Kind::Dialog { .. } | Kind::Toast { .. });
            if !(overlay && !hidden)
                && let Some(to) = Self::moved(self.nodes[i].rect, dx, dy)
            {
                self.set_rect(i, to);
            }
            cur = if hidden || overlay {
                self.after_subtree(i, ci)
            } else {
                self.preorder_next(i, ci)
            };
        }
    }

    /// `r` moved by `(dx, dy)`, or `None` when that is not exactly where a placing puts it. Positions are held to what an `i32`
    /// holds and so are the far edges of a box (`Rect::right`, which the children of a right-to-left row or a pinned one are put
    /// from): a box with any of them at that limit, before or after, has lost how far it really was, and moving it would carry
    /// the error to what is in it.
    fn moved(r: Rect, dx: i32, dy: i32) -> Option<Rect> {
        let limit = i64::from(i32::MAX);
        let within = |at: i32, len: u32| at > i32::MIN && i64::from(at) + i64::from(len) < limit;
        let (x, y) = (r.x.checked_add(dx)?, r.y.checked_add(dy)?);
        (within(r.x, r.w) && within(r.y, r.h) && within(x, r.w) && within(y, r.h))
            .then_some(Rect::new(x, y, r.w, r.h))
    }

    /// Whether node `i` is a menu or a popover that is on the screen: where it is depends on where its widget is.
    fn hangs_from_a_widget(&self, i: usize) -> bool {
        matches!(
            self.nodes[i].kind,
            Kind::Dialog { open, popover: Some(_), .. } if open || self.dialog_visible(i)
        )
    }

    /// Puts the children of a container inside it: those in the flow, then those pinned to a corner.
    fn place_children(&mut self, i: usize) {
        if matches!(self.nodes[i].kind, Kind::Flow { .. }) {
            self.place_flow(i);
        } else {
            self.place_in_flow(i);
        }
        #[cfg(feature = "box-model")]
        self.place_pinned(i);
    }

    /// Puts the children that are pinned (see [`Style::pin`]) at their corner of the padding box of `i`, at the size they ask for.
    #[cfg(feature = "box-model")]
    fn place_pinned(&mut self, i: usize) {
        use crate::tree::Pin;
        if !matches!(
            self.nodes[i].kind,
            Kind::Stack(_)
                | Kind::Scroll { .. }
                | Kind::Dialog { .. }
                | Kind::Surface { .. }
                | Kind::Flow { .. }
        ) {
            return;
        }
        let area = self.nodes[i].style.inner(self.nodes[i].rect);
        let mut c = self.nodes[i].first;
        while let Some(ci) = c {
            let ci = usize::from(ci);
            c = self.nodes[ci].next;
            let n = &self.nodes[ci];
            if !n.style.pinned() || n.hidden() || n.kind.out_of_flow() {
                continue;
            }
            let (st, size, (sx, sy)) = (n.style, n.size, n.shift);
            let (ax, ay) = (i64::from(st.at.0), i64::from(st.at.1));
            let along = |len: Length, own: u32, room: u32, at: i64| match len {
                Length::Fixed(f) => f,
                Length::Fill(_) => i64::from(room).saturating_sub(at.abs()).max(0) as u32,
                Length::Percent(p) => ((u64::from(room) * u64::from(p) + 50) / 100) as u32,
                Length::Content => own,
            };
            #[cfg(feature = "box-model")]
            let st = st.with_bounds_in((Some(area.w), Some(area.h)));
            let held = st.clamp(Size::new(
                along(st.width, size.w, area.w, ax),
                along(st.height, size.h, area.h, ay),
            ));
            let (w, h) = (held.w, held.h);
            let x = match st.pin {
                Pin::TopLeft | Pin::BottomLeft | Pin::Flow => offset(area.x, ax),
                Pin::TopRight | Pin::BottomRight => offset(area.right(), -(ax + i64::from(w))),
            };
            let y = match st.pin {
                Pin::TopLeft | Pin::TopRight | Pin::Flow => offset(area.y, ay),
                Pin::BottomLeft | Pin::BottomRight => offset(area.bottom(), -(ay + i64::from(h))),
            };
            self.set_rect(
                ci,
                Rect::new(x, y, w, h).translate(i32::from(sx), i32::from(sy)),
            );
        }
    }

    /// Puts the children of a stack, a scroll area, a dialog or a surface inside it, along its direction.
    fn place_in_flow(&mut self, i: usize) {
        let (axis, scrolls) = match self.nodes[i].kind {
            Kind::Stack(axis) => (axis, false),
            Kind::Scroll { .. } => (Axis::Column, true),
            Kind::Dialog { .. } | Kind::Surface { .. } => (Axis::Column, false),
            _ => return,
        };
        let st = self.nodes[i].style;
        let inner = st.inner(self.nodes[i].rect);
        // What a child's length means here: in a scroll container the height is the natural one, because
        // there is no fixed room to share out.
        let main_of_child = |style: &Style| match main_len(axis, style) {
            Length::Fill(_) if scrolls => Length::Content,
            other => other,
        };
        let (main_total, cross_total) = match axis {
            Axis::Column => (inner.h, inner.w),
            Axis::Row => (inner.w, inner.h),
        };
        let room_main = if scrolls { None } else { Some(main_total) };
        // In one look at the children: how much the fixed and content-sized ones take, how many shares there are, how many auto
        // margins along the flow will take what `justify` would have spread, and, along a row, where the lowest first line of text
        // is among the children that are aligned by their baseline (they hang from it).
        let row = axis == Axis::Row;
        // The flow runs from the right (a row, right to left) or from the bottom (a column, reversed): its positions are mirrored.
        // Reversed and right to left together are the usual way again.
        let reversed = st.is_reverse() && !scrolls;
        let flip = if row { self.rtl != reversed } else { reversed };
        let (mut count, mut taken, mut weights) = (0u32, 0u32, 0u32);
        let (mut slots, mut line_base) = (0u32, 0i64);
        let mut c = self.nodes[i].first;
        while let Some(ci) = c {
            let child = &self.nodes[usize::from(ci)];
            if child.skipped() {
                c = child.next;
                continue;
            }
            count += 1;
            let m = child.style.margin_px().saturating_mul(2);
            let (rstyle, rsize) = Self::resolve_percent(child, axis, room_main, cross_total);
            let ((a, b), _) = child.style.autos(row, flip);
            slots += u32::from(a) + u32::from(b);
            if row && child.style.align_in(st.align) == CrossAlign::Baseline {
                let size = rstyle.clamp(rsize);
                line_base = line_base.max(
                    i64::from(child.style.margin_px()) + i64::from(Self::base_in(child, size)),
                );
            }
            match main_of_child(&rstyle) {
                Length::Fill(w) => {
                    weights = weights.saturating_add(weight(w));
                    taken = taken
                        .saturating_add(m)
                        .saturating_add(child.style.basis_of());
                }
                _ => taken = taken.saturating_add(main_of(axis, rsize).saturating_add(m)),
            }
            c = child.next;
        }
        let gaps = u32::from(st.gap).saturating_mul(count.saturating_sub(1));
        // A scroll container: how tall the content is, and where the window onto it starts.
        let mut start: i64 = 0;
        let mut content_end = i64::MAX;
        if scrolls {
            let content = taken.saturating_add(gaps);
            let max = content.saturating_sub(inner.h);
            if let Kind::Scroll {
                offset,
                content: c,
                over,
                ..
            } = &mut self.nodes[i].kind
            {
                *offset = (*offset).clamp(0, i32::try_from(max).unwrap_or(i32::MAX));
                *c = content;
                let reach = i32::try_from(inner.h).unwrap_or(i32::MAX);
                *over = (*over).clamp(-reach, reach);
                start = -(i64::from(*offset) + i64::from(*over));
                content_end = start + i64::from(content);
            }
        }
        let plan = self.flex_plan(
            i,
            axis,
            scrolls,
            (main_total, cross_total),
            gaps.saturating_add(taken),
            weights,
        );
        let (mut room, mut weights_left, mut cut_left) = (plan.room, plan.weights, plan.cut);
        // With no fill to take the room that is left, `justify` spreads it.
        let justify = if plan.left > 0 {
            st.justify_of()
        } else {
            Justify::Start
        };
        let left = plan.left;
        // Auto margins along the flow take what `justify` would have spread.
        let (justify, auto_room) = if slots > 0 && left > 0 {
            (Justify::Start, left)
        } else {
            (justify, 0)
        };
        let mut slot = 0u32;
        let auto_at =
            |k: u32| (u64::from(auto_room) * u64::from(k) / u64::from(slots.max(1))) as i64;
        let mut index = 0u32;
        let mut pos: i64 = start;
        let mut c = self.nodes[i].first;
        while let Some(ci) = c {
            let ci = usize::from(ci);
            let (child_style, child_size) =
                Self::resolve_percent(&self.nodes[ci], axis, room_main, cross_total);
            let next = self.nodes[ci].next;
            if self.nodes[ci].skipped() {
                if self.nodes[ci].hidden() {
                    // No room, and no place: it keeps the state of what it holds for when it comes back.
                    let at = self.nodes[i].rect;
                    self.set_rect(ci, Rect::new(at.x, at.y, 0, 0));
                }
                c = next;
                continue;
            }
            let m = child_style.margin_px();
            let m2 = m.saturating_mul(2);
            let fill = match main_of_child(&child_style) {
                Length::Fill(w) => Some(weight(w)),
                _ => None,
            };
            let mut item = Self::flex_item(axis, &child_style, child_size);
            // In a scroll container a fill is its natural size.
            if fill.is_none() {
                item.fill = None;
            }
            let base = item.base();
            let inner_main = if plan.shrinks {
                match plan.frozen_shrink(&item) {
                    Some(v) => v,
                    None => {
                        // What the child gives up is its share of the weights that are left (a weight can be as much as a
                        // size times a shrink factor, so the product is taken wide).
                        let w = u64::from(child_style.shrink_of()) * u64::from(base);
                        let cut = (u128::from(cut_left) * u128::from(w))
                            .checked_div(u128::from(weights_left))
                            .map_or(0, |c| u32::try_from(c).unwrap_or(u32::MAX));
                        cut_left = cut_left.saturating_sub(cut);
                        weights_left = weights_left.saturating_sub(w);
                        base.saturating_sub(cut)
                    }
                }
            } else if let Some(w) = fill {
                match plan.frozen_grow(&item) {
                    Some(v) => v,
                    None => {
                        let share = (u64::from(room) * u64::from(w))
                            .checked_div(weights_left)
                            .unwrap_or(0) as u32;
                        room = room.saturating_sub(share);
                        weights_left = weights_left.saturating_sub(u64::from(w));
                        base.saturating_add(share)
                    }
                }
            } else {
                base
            };
            let main_px = inner_main;
            let ((auto_a, auto_b), (cross_a, cross_b)) = child_style.autos(row, flip);
            let align = match child_style.align_in(st.align) {
                // A column has no baseline to line up on.
                CrossAlign::Baseline if axis == Axis::Column => CrossAlign::Start,
                // An auto margin across the flow decides where the child sits, and it does not stretch.
                _ if cross_a || cross_b => CrossAlign::Start,
                other => other,
            };
            // A label's text is drawn from its left edge, so stretching it across a column changes nothing that is
            // seen: it keeps its text width, which is also all that needs redrawing when the text changes.
            // (A child that is as wide as its text, by its own say, is not stretched either.)
            let text_in_column = axis == Axis::Column
                && (matches!(self.nodes[ci].kind, Kind::Label { .. })
                    || child_style.wrapping() != Intrinsic::Auto);
            let cross_room = cross_total.saturating_sub(m2);
            // Along a row the width is the main side and the height follows it; along a column the other way round.
            let ratio = child_style.by_ratio(main_px, axis == Axis::Row);
            let cross_px = match (cross_len(axis, &child_style), align) {
                (Length::Fill(_), _) => cross_room,
                // A side that follows the other by the ratio is not stretched.
                (Length::Content, _) if ratio.is_some() => ratio.unwrap_or(0).min(cross_room),
                (Length::Content, CrossAlign::Stretch) if !text_in_column => cross_room,
                (Length::Fixed(f), _) => f,
                // Not wrapped at all (`max-content`), it overflows its container as CSS does, rather than being cut to it.
                (Length::Content, _)
                    if axis == Axis::Column && child_style.wrapping() == Intrinsic::MaxContent =>
                {
                    child_size.w
                }
                (Length::Content | Length::Percent(_), _) => {
                    cross_of(axis, child_size).min(cross_room)
                }
            };
            // Held between the least and the most the child asks for.
            let held = child_style.clamp(size_of(axis, main_px, cross_px));
            let (main_px, cross_px) = (main_of(axis, held), cross_of(axis, held));
            let outer_main = main_px.saturating_add(m2);
            let cross_free =
                (i64::from(cross_total) - i64::from(cross_px.saturating_add(m2))).max(0);
            let cross_off = match align {
                CrossAlign::Baseline => line_base - i64::from(Self::base_in(&self.nodes[ci], held)),
                _ => i64::from(m),
            } + match (cross_a, cross_b) {
                (true, true) => cross_free / 2,
                (true, false) => cross_free,
                (false, true) => 0,
                (false, false) => 0,
            } + match align {
                CrossAlign::Start | CrossAlign::Stretch | CrossAlign::Baseline => 0,
                CrossAlign::Center => {
                    let free = i64::from(cross_total) - i64::from(cross_px.saturating_add(m2));
                    (if st.is_safe() { free.max(0) } else { free }) / 2
                }
                CrossAlign::End => {
                    let free = i64::from(cross_total) - i64::from(cross_px.saturating_add(m2));
                    if st.is_safe() { free.max(0) } else { free }
                }
            };
            slot += u32::from(auto_a);
            let before = justify.before(left, count, index) + auto_at(slot);
            slot += u32::from(auto_b);
            index += 1;
            let mut at = pos + before + i64::from(m);
            // Sticky: held at the top of the window, until the end of the content pushes it up.
            if scrolls && child_style.is_sticky() {
                let (h, m) = (i64::from(main_px), i64::from(m));
                if child_style.sticks_to_bottom() {
                    // At the bottom edge of the window, but not above where the content starts.
                    let held = at.min(i64::from(inner.h) - h - m);
                    at = held.max(start.min(at));
                } else {
                    at = at.max(0).min((content_end - h - m).max(at));
                }
            }
            let rect = match axis {
                Axis::Column if flip => Rect::new(
                    offset(inner.x, cross_off),
                    offset(inner.bottom(), -(at + i64::from(main_px))),
                    cross_px,
                    main_px,
                ),
                Axis::Column => Rect::new(
                    offset(inner.x, cross_off),
                    offset(inner.y, at),
                    cross_px,
                    main_px,
                ),
                // Right to left or reversed: the row starts at its right edge, so a position along it is measured from there.
                Axis::Row if flip => Rect::new(
                    offset(inner.right(), -(at + i64::from(main_px))),
                    offset(inner.y, cross_off),
                    main_px,
                    cross_px,
                ),
                Axis::Row => Rect::new(
                    offset(inner.x, at),
                    offset(inner.y, cross_off),
                    main_px,
                    cross_px,
                ),
            };
            let (sx, sy) = self.nodes[ci].shift;
            self.put_child(ci, rect.translate(i32::from(sx), i32::from(sy)));
            pos += i64::from(outer_main) + i64::from(st.gap);
            c = next;
        }
    }
}

impl<const N: usize> Tree<N> {
    /// A child's baseline at `size` (the size its percent lengths come to): the bottom edge when it has no text to line up on.
    fn base_in(child: &Node, size: Size) -> u32 {
        if child.base() == child.size.h {
            size.h
        } else {
            child.base()
        }
    }

    /// A child's style and size with its percent lengths turned into pixels of the room in its parent (`main` is `None` where the
    /// parent has no room along its direction to measure against).
    #[inline(always)]
    fn resolve_percent(child: &Node, axis: Axis, main: Option<u32>, cross: u32) -> (Style, Size) {
        // Most children have no percent: they are what they are.
        if !matches!(child.style.width, Length::Percent(_))
            && !matches!(child.style.height, Length::Percent(_))
            && !child.style.has_percent_bounds()
        {
            return (child.style, child.size);
        }
        Self::resolve_percent_of(child, axis, main, cross)
    }

    /// [`resolve_percent`](Self::resolve_percent) for a child that has a percent.
    #[inline(never)]
    fn resolve_percent_of(
        child: &Node,
        axis: Axis,
        main: Option<u32>,
        cross: u32,
    ) -> (Style, Size) {
        let (mut st, mut size) = (child.style, child.size);
        let part = |len: Length, total: Option<u32>, own: u32| match (len, total) {
            (Length::Percent(p), Some(t)) => (
                Length::Fixed(((u64::from(t) * u64::from(p) + 50) / 100) as u32),
                ((u64::from(t) * u64::from(p) + 50) / 100) as u32,
            ),
            (Length::Percent(_), None) => (Length::Content, own),
            (other, _) => (other, own),
        };
        let (wt, ht) = match axis {
            Axis::Row => (main, Some(cross)),
            Axis::Column => (Some(cross), main),
        };
        (st.width, size.w) = part(st.width, wt, size.w);
        (st.height, size.h) = part(st.height, ht, size.h);
        #[cfg(feature = "box-model")]
        {
            st = st.with_bounds_in((wt, ht));
        }
        (st, size)
    }

    /// What the child `child` asks for along `axis`, for the solver in `fusuma-layout`.
    fn flex_item(axis: Axis, style: &Style, size: Size) -> Item {
        let (lo, hi) = style.bounds(axis);
        // A child that asks to keep what its content needs holds that much, as the least (a fixed length is its own content).
        let lo = if style.floors_at_content() && !matches!(main_len(axis, style), Length::Fixed(_))
        {
            lo.max(main_of(axis, size).min(hi))
        } else {
            lo
        };
        Item {
            fill: match main_len(axis, style) {
                Length::Fill(w) => Some(weight(w)),
                _ => None,
            },
            natural: main_of(axis, size),
            lo,
            hi,
            basis: style.basis_of(),
            shrink: style.shrink_of(),
        }
    }

    /// Settles the room along `i`'s direction (see [`Plan`]). `used` is the gaps and what every child that is not a fill takes.
    fn flex_plan(
        &self,
        i: usize,
        axis: Axis,
        scrolls: bool,
        (total, cross_total): (u32, u32),
        used: u32,
        fills: u32,
    ) -> Plan {
        let room_main = if scrolls { None } else { Some(total) };
        let first = self.nodes[i].first;
        let each = |f: &mut dyn FnMut(&Item)| {
            let mut c = first;
            while let Some(ci) = c {
                let child = &self.nodes[usize::from(ci)];
                if !child.skipped() {
                    let (style, size) = Self::resolve_percent(child, axis, room_main, cross_total);
                    f(&Self::flex_item(axis, &style, size));
                }
                c = child.next;
            }
        };
        Plan::solve(&each, total, used, fills, scrolls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ButtonVariant, Surface, TextRole};
    #[cfg(feature = "box-model")]
    use fusuma_layout::Track;
    use fusuma_render::Renderer;
    use fusuma_render_vello_cpu::VelloCpu;

    type Screen = VelloCpu;

    fn screen() -> Screen {
        fusuma_render_vello_cpu::new(8, 8).unwrap()
    }

    const THEME: Theme = crate::theme::BITMAP_TEST;

    fn rect<const N: usize>(t: &Tree<N>, id: crate::tree::NodeId) -> Rect {
        t.rect(id).unwrap()
    }

    fn fixed(w: u32, h: u32) -> Style {
        Style::new()
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
    }

    /// A flow of `n` boxes of `w` x `h` (heights `h + i % 3` when `ragged`) under a root of `room` wide.
    fn flow_of(
        n: usize,
        w: u32,
        h: u32,
        gap: u32,
        room: u32,
        align: CrossAlign,
        ragged: bool,
    ) -> (
        Tree<64>,
        std::vec::Vec<crate::tree::NodeId>,
        crate::tree::NodeId,
    ) {
        let mut t = Tree::<64>::new();
        let root = t.column(None, Style::new()).unwrap();
        let f = t
            .flow(
                Some(root),
                Style::new().width(Length::Fill(1)).gap(gap).align(align),
            )
            .unwrap();
        let kids = (0..n)
            .map(|i| {
                let extra = if ragged { (i % 3) as u32 } else { 0 };
                t.spacer(Some(f), fixed(w, h + extra)).unwrap()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, room, 400));
        (t, kids, f)
    }

    #[test]
    fn a_flow_wraps_at_its_width_with_gaps_between_children_and_lines() {
        // Three 30 wide boxes with a gap of 5 fit 100 (30+5+30+5+30 = 100): a line of three, then the rest.
        let (t, k, f) = flow_of(7, 30, 10, 5, 100, CrossAlign::Start, false);
        let at = |i: usize| rect(&t, k[i]);
        assert_eq!((at(0).x, at(0).y), (0, 0));
        assert_eq!((at(1).x, at(1).y), (35, 0));
        assert_eq!((at(2).x, at(2).y), (70, 0), "the third fits exactly");
        assert_eq!(
            (at(3).x, at(3).y),
            (0, 15),
            "the fourth starts the next line, a gap below"
        );
        assert_eq!((at(5).x, at(5).y), (70, 15));
        assert_eq!((at(6).x, at(6).y), (0, 30));
        assert_eq!(rect(&t, f).h, 10 * 3 + 5 * 2, "three lines and two gaps");
        // One pixel narrower: only two fit a line.
        let (t, k, _) = flow_of(7, 30, 10, 5, 99, CrossAlign::Start, false);
        assert_eq!((rect(&t, k[2]).x, rect(&t, k[2]).y), (0, 15));
        // Wide enough for everything: one line.
        let (t, k, f) = flow_of(7, 30, 10, 5, 1000, CrossAlign::Start, false);
        assert!(k.iter().all(|c| rect(&t, *c).y == 0));
        assert_eq!(rect(&t, f).h, 10);
    }

    fn grid_of(
        cols: u8,
        n: usize,
        gap: u32,
        width: Length,
        room: u32,
    ) -> (
        Tree<64>,
        std::vec::Vec<crate::tree::NodeId>,
        crate::tree::NodeId,
    ) {
        let mut t = Tree::<64>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(Some(root), cols, Style::new().width(width).gap(gap))
            .unwrap();
        let kids = (0..n)
            .map(|i| {
                let (w, h) = (10 + (i as u32 % 2) * 5, 8 + (i as u32 % 3) * 4);
                // Cells with no width of their own fill their column; a grid that is as wide as its cells needs them to say how wide.
                let cell = if width == Length::Content {
                    fixed(w, h)
                } else {
                    Style::new().height(Length::Fixed(h))
                };
                t.spacer(Some(g), cell).unwrap()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, room, 300));
        (t, kids, g)
    }

    #[test]
    fn a_grid_shares_its_width_in_equal_columns_and_each_row_is_as_tall_as_its_tallest_cell() {
        // 100 wide, 3 columns, gap 5: (100 - 10) / 3 = 30 each.
        let (t, k, g) = grid_of(3, 7, 5, Length::Fill(1), 100);
        let at = |i: usize| rect(&t, k[i]);
        for i in 0..7 {
            assert_eq!(at(i).w, 30, "cell {i} is a column wide");
            assert_eq!(at(i).x, (i as i32 % 3) * 35, "cell {i}");
        }
        // Row heights: cells 0..2 are 8, 12, 16 tall -> 16; cells 3..5 are 8, 12, 16 -> 16; cell 6 is 8.
        assert_eq!((at(0).y, at(3).y, at(6).y), (0, 21, 42));
        assert_eq!(rect(&t, g).h, 16 + 5 + 16 + 5 + 8);
        assert_eq!(rect(&t, g).w, 100);
        // A fixed width does the same; one column is a column of full-width cells.
        let (t, k, _) = grid_of(2, 4, 0, Length::Fixed(80), 300);
        assert!(k.iter().all(|c| rect(&t, *c).w == 40));
        let (t, k, _) = grid_of(1, 3, 2, Length::Fill(1), 60);
        assert!(
            k.iter()
                .all(|c| rect(&t, *c).w == 60 && rect(&t, *c).x == 0)
        );
        // Fewer cells than columns: the row is not stretched to fill, the cells keep their column width.
        let (t, k, _) = grid_of(4, 2, 0, Length::Fill(1), 100);
        assert_eq!((rect(&t, k[0]).w, rect(&t, k[1]).x), (25, 25));
    }

    #[test]
    fn a_grid_with_no_width_of_its_own_has_columns_as_wide_as_its_widest_cell_and_follows_the_screen()
     {
        let (t, k, g) = grid_of(3, 6, 4, Length::Content, 300);
        // Widest cell is 15: three columns and two gaps.
        assert_eq!(rect(&t, g).w, 15 * 3 + 4 * 2);
        // A cell with a width of its own keeps it, and the columns are as wide as the widest of theirs.
        for (i, c) in k.iter().enumerate() {
            let at = rect(&t, *c);
            assert_eq!((at.w, at.x), (10 + (i as u32 % 2) * 5, (i as i32 % 3) * 19));
        }
        // A screen narrower than that squeezes the columns.
        let (t, _, g) = grid_of(3, 6, 4, Length::Content, 30);
        assert!(rect(&t, g).w <= 30, "{}", rect(&t, g).w);
    }

    #[test]
    fn right_to_left_starts_rows_flows_and_grids_at_the_right_and_leaves_columns_alone() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new().padding(10).gap(6)).unwrap();
        let row = t
            .row(Some(root), Style::new().width(Length::Fill(1)).gap(5))
            .unwrap();
        let a = t.spacer(Some(row), fixed(30, 10)).unwrap();
        let b = t.spacer(Some(row), fixed(20, 10)).unwrap();
        let fill = t
            .spacer(
                Some(row),
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fixed(10)),
            )
            .unwrap();
        let flow = t
            .flow(Some(root), Style::new().width(Length::Fill(1)).gap(4))
            .unwrap();
        let f: std::vec::Vec<_> = (0..4)
            .map(|_| t.spacer(Some(flow), fixed(40, 8)).unwrap())
            .collect();
        let grid = t
            .grid(Some(root), 2, Style::new().width(Length::Fill(1)).gap(4))
            .unwrap();
        let g: std::vec::Vec<_> = (0..4)
            .map(|_| t.spacer(Some(grid), fixed(10, 6)).unwrap())
            .collect();
        let col = t
            .column(Some(root), Style::new().align(CrossAlign::Start))
            .unwrap();
        let c = t.spacer(Some(col), fixed(15, 5)).unwrap();
        let bounds = Rect::new(0, 0, 200, 200);
        t.update(&screen(), &THEME, bounds);
        // Left to right (what it always was).
        assert_eq!((rect(&t, a).x, rect(&t, b).x), (10, 45));
        assert_eq!(rect(&t, fill).x, 45 + 20 + 5);
        assert_eq!(rect(&t, f[0]).x, 10);
        assert_eq!(rect(&t, g[0]).x, 10);
        let ltr_col = rect(&t, c);
        let ltr_ys: std::vec::Vec<i32> = f.iter().map(|n| rect(&t, *n).y).collect();
        assert!(!t.is_rtl());
        // Right to left: the first child is the rightmost, order and gaps kept, and the fill takes what is left on the left.
        t.set_rtl(true);
        assert!(t.is_rtl());
        t.update(&screen(), &THEME, bounds);
        let right = 200 - 10;
        assert_eq!(rect(&t, a).right(), right);
        assert_eq!(rect(&t, b).right(), rect(&t, a).x - 5);
        assert_eq!(rect(&t, fill).right(), rect(&t, b).x - 5);
        assert_eq!(rect(&t, fill).x, 10, "the fill reaches the left edge");
        // The flow: the first of the line is at the right; the line breaks where it did.
        assert_eq!(rect(&t, f[0]).right(), right);
        assert!(rect(&t, f[1]).right() < rect(&t, f[0]).x + 1);
        let rtl_ys: std::vec::Vec<i32> = f.iter().map(|n| rect(&t, *n).y).collect();
        assert_eq!(rtl_ys, ltr_ys, "lines break at the same places");
        // The grid: the first column is the right one.
        assert!(rect(&t, g[0]).x > rect(&t, g[1]).x);
        assert_eq!(rect(&t, g[0]).right(), right);
        // A column is unchanged.
        assert_eq!(rect(&t, c), ltr_col);
        // Back again: exactly as before.
        t.set_rtl(false);
        t.update(&screen(), &THEME, bounds);
        assert_eq!((rect(&t, a).x, rect(&t, b).x), (10, 45));
        assert_eq!(rect(&t, g[0]).x, 10);
        t.set_rtl(false);
        assert!(!t.is_rtl());
    }

    #[test]
    fn a_flow_aligns_children_of_different_heights_on_each_line() {
        // Heights 10, 11, 12, 10, 11, 12: lines of three, 12 tall.
        for (align, dy1) in [
            (CrossAlign::Start, 0),
            (CrossAlign::Center, 0),
            (CrossAlign::End, 1),
            (CrossAlign::Stretch, 0),
        ] {
            let (t, k, _) = flow_of(6, 30, 10, 0, 90, align, true);
            let r1 = rect(&t, k[1]);
            assert_eq!(r1.y, dy1, "{align:?}: the 11 high one in a 12 high line");
            let r0 = rect(&t, k[0]);
            let want0 = match align {
                CrossAlign::Start => 0,
                CrossAlign::Center => 1,
                CrossAlign::End => 2,
                CrossAlign::Stretch | CrossAlign::Baseline => 0,
            };
            assert_eq!(r0.y, want0, "{align:?}");
            if align == CrossAlign::Stretch {
                assert_eq!((r0.h, r1.h), (10, 11), "a fixed height stays as it is");
            }
            assert!(rect(&t, k[3]).y >= 12, "the second line is below the first");
        }
    }

    #[test]
    fn a_flow_stretches_children_without_a_height_to_the_line() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let f = t
            .flow(
                Some(root),
                Style::new()
                    .width(Length::Fill(1))
                    .align(CrossAlign::Stretch),
            )
            .unwrap();
        let tall = t
            .spacer(
                Some(f),
                Style::new()
                    .width(Length::Fixed(20))
                    .height(Length::Fixed(60)),
            )
            .unwrap();
        let b = t.button(Some(f), "Ok", ButtonVariant::Primary).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 100));
        assert_eq!(rect(&t, b).h, 60, "a button takes the height of the line");
        assert_eq!(rect(&t, tall).h, 60);
    }

    #[test]
    fn a_flow_with_a_child_wider_than_it_gives_that_child_a_line_and_never_loops() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let f = t
            .flow(Some(root), Style::new().width(Length::Fill(1)).gap(2))
            .unwrap();
        let a = t.spacer(Some(f), fixed(20, 5)).unwrap();
        let big = t.spacer(Some(f), fixed(500, 7)).unwrap();
        let b = t.spacer(Some(f), fixed(20, 5)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert_eq!(rect(&t, a).y, 0);
        assert_eq!(rect(&t, big).y, 7, "on its own line");
        assert_eq!(rect(&t, big).w, 500);
        assert_eq!(
            rect(&t, b).y,
            7 + 7 + 2 - 5 + 5 - 5 + 5,
            "and the next after it"
        );
        // An empty flow and one of only hidden children take no height.
        let mut e = Tree::<4>::new();
        let r = e.column(None, Style::new()).unwrap();
        let f = e.flow(Some(r), Style::new()).unwrap();
        let h = e.spacer(Some(f), fixed(10, 10)).unwrap();
        e.set_hidden(h, true);
        e.update(&screen(), &THEME, Rect::new(0, 0, 50, 50));
        assert_eq!((rect(&e, f).w, rect(&e, f).h), (0, 0));
    }

    #[test]
    fn a_flow_of_content_width_is_as_wide_as_its_widest_line_and_follows_the_room_it_has() {
        // No width given: it wraps at the room the screen has, and is as wide as its widest line.
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let f = t.flow(Some(root), Style::new().gap(4)).unwrap();
        for _ in 0..5 {
            t.spacer(Some(f), fixed(40, 10)).unwrap();
        }
        t.update(&screen(), &THEME, Rect::new(0, 0, 130, 100));
        // 40+4+40+4+40 = 128 fits 130: lines of three and two.
        assert_eq!((rect(&t, f).w, rect(&t, f).h), (128, 24));
        // The screen narrows: it wraps again at the new width.
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert_eq!((rect(&t, f).w, rect(&t, f).h), (84, 10 * 3 + 4 * 2));
        t.update(&screen(), &THEME, Rect::new(0, 0, 130, 100));
        assert_eq!(
            (rect(&t, f).w, rect(&t, f).h),
            (128, 24),
            "and widens again"
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_flow_is_as_narrow_as_it_can_be_as_wide_as_it_can_be_or_fits_its_limit() {
        // Five boxes of 40 by 10 with a gap of 4, on a screen 130 wide: the room has three to a line.
        let flow = |wrap: Style| {
            let mut t = Tree::<16>::new();
            let root = t.column(None, Style::new()).unwrap();
            let f = t.flow(Some(root), wrap.gap(4)).unwrap();
            for _ in 0..5 {
                t.spacer(Some(f), fixed(40, 10)).unwrap();
            }
            t.update(&screen(), &THEME, Rect::new(0, 0, 130, 100));
            (rect(&t, f).w, rect(&t, f).h)
        };
        assert_eq!(flow(Style::new()), (128, 24), "wrapped at the room");
        assert_eq!(
            flow(Style::new().wrap_to(Intrinsic::MaxContent)),
            (216, 10),
            "one line"
        );
        assert_eq!(
            flow(Style::new().wrap_to(Intrinsic::MinContent)),
            (40, 66),
            "one in a line"
        );
        assert_eq!(
            flow(Style::new().fit_content(100)),
            (84, 38),
            "wrapped at its limit, as wide as its widest line"
        );
        assert_eq!(
            flow(Style::new().fit_content(500)),
            (128, 24),
            "a limit above the room is the room"
        );
        assert_eq!(
            flow(Style::new().fit_content(10)),
            (10, 66),
            "a limit below the narrowest cuts the box to it, as a most width does (CSS would keep the narrowest)"
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn the_lines_of_a_taller_flow_sit_as_align_content_says() {
        // Two lines of 10 with a gap of 4 (24) in a flow 100 tall: 76 is left.
        let ys = |how: Justify| {
            let mut t = Tree::<16>::new();
            let root = t.column(None, Style::new()).unwrap();
            let f = t
                .flow(
                    Some(root),
                    Style::new()
                        .gap(4)
                        .height(Length::Fixed(100))
                        .align_content(how),
                )
                .unwrap();
            let kids: Vec<_> = (0..5)
                .map(|_| t.spacer(Some(f), fixed(40, 10)).unwrap())
                .collect();
            t.update(&screen(), &THEME, Rect::new(0, 0, 130, 200));
            (rect(&t, kids[0]).y, rect(&t, kids[4]).y)
        };
        assert_eq!(ys(Justify::Start), (0, 14));
        assert_eq!(ys(Justify::Center), (38, 52));
        assert_eq!(ys(Justify::End), (76, 90));
        assert_eq!(ys(Justify::SpaceBetween), (0, 90));
        assert_eq!(ys(Justify::SpaceAround), (19, 71));
        assert_eq!(ys(Justify::SpaceEvenly), (25, 64));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_reversed_row_and_column_run_from_the_end() {
        let places = |axis: Axis, reverse: bool, justify: Justify| {
            let mut t = Tree::<16>::new();
            let st = Style::new()
                .gap(5)
                .padding(3)
                .justify(justify)
                .reverse(reverse)
                .width(Length::Fixed(200))
                .height(Length::Fixed(200));
            let root = match axis {
                Axis::Row => t.row(None, st),
                Axis::Column => t.column(None, st),
            }
            .unwrap();
            let kids: Vec<_> = [20, 30, 40]
                .iter()
                .map(|&n| t.spacer(Some(root), fixed(n, n)).unwrap())
                .collect();
            t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
            let o = rect(&t, root);
            kids.iter()
                .map(|&k| {
                    let r = rect(&t, k);
                    if axis == Axis::Row {
                        (r.x - o.x, r.w)
                    } else {
                        (r.y - o.y, r.h)
                    }
                })
                .collect::<Vec<_>>()
        };
        for axis in [Axis::Row, Axis::Column] {
            assert_eq!(
                places(axis, false, Justify::Start),
                [(3, 20), (28, 30), (63, 40)]
            );
            // The first child is at the far end, and `Start` packs there.
            assert_eq!(
                places(axis, true, Justify::Start),
                [(177, 20), (142, 30), (97, 40)]
            );
            assert_eq!(
                places(axis, true, Justify::End),
                [(83, 20), (48, 30), (3, 40)]
            );
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_child_as_wide_as_a_u32_with_a_margin_does_not_overflow_the_cross_size() {
        let mut t = Tree::<16>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Center))
            .unwrap();
        let st = Style::new()
            .width(Length::Fixed(u32::MAX - 3))
            .height(Length::Fixed(10))
            .margin(7);
        let b = t.spacer(Some(root), st).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert!(rect(&t, b).w > 0);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_sticky_child_at_the_bottom_stays_in_view_until_the_content_starts() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new()).unwrap();
        let area = t
            .scroll(Some(root), Style::new().height(Length::Fixed(60)))
            .unwrap();
        let kids: Vec<_> = (0..6)
            .map(|n| {
                let st = if n == 4 {
                    fixed(50, 20).sticky_bottom(true)
                } else {
                    fixed(50, 20)
                };
                t.spacer(Some(area), st).unwrap()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        let top = rect(&t, area).y;
        let at = |t: &Tree<32>, k: usize| rect(t, kids[k]).y - top;
        // Not scrolled: the fifth child is at 80, below the window of 60, so it is held at its bottom edge.
        assert_eq!(at(&t, 4), 40);
        assert_eq!(at(&t, 5), 100);
        t.scroll_to(area, 60);
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        assert_eq!(at(&t, 4), 20, "scrolled to the end: in its place (80 - 60)");
        assert_eq!(at(&t, 3), 0);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_sticky_child_stays_at_the_top_of_the_scroll_until_the_content_ends() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new()).unwrap();
        let area = t
            .scroll(Some(root), Style::new().height(Length::Fixed(60)))
            .unwrap();
        let kids: Vec<_> = (0..6)
            .map(|n| {
                let st = if n == 1 {
                    fixed(50, 20).sticky(true)
                } else {
                    fixed(50, 20)
                };
                t.spacer(Some(area), st).unwrap()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        let top = rect(&t, area).y;
        let at = |t: &Tree<32>, k: usize| rect(t, kids[k]).y - top;
        assert_eq!(
            (at(&t, 0), at(&t, 1), at(&t, 2)),
            (0, 20, 40),
            "not scrolled: in order"
        );
        t.scroll_to(area, 35);
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        assert_eq!(at(&t, 0), -35);
        assert_eq!(at(&t, 1), 0, "held at the top (it would be at -15)");
        assert_eq!(at(&t, 2), 5);
        // To the end: the content is 120 tall and the sticky child is the second of six, so it stays.
        t.scroll_to(area, 60);
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        assert_eq!(at(&t, 1), 0);
        assert_eq!(at(&t, 5), 40);
        assert!(t.is_sticky_child(t.slot(kids[1]).unwrap()));
    }

    #[cfg(all(feature = "box-model", feature = "alloc"))]
    #[test]
    fn a_dense_grid_fills_the_holes_the_plain_one_leaves() {
        // 3 columns of 100: A takes 2, B takes 2 (one is left in the row: it goes to the next), C takes 1.
        let build = |dense: bool| {
            let mut t = Tree::<16>::new();
            let root = t.column(None, Style::new()).unwrap();
            let g = t
                .grid(
                    Some(root),
                    3,
                    Style::new().width(Length::Fixed(300)).dense(dense),
                )
                .unwrap();
            let kids: Vec<_> = [2u8, 2, 1]
                .iter()
                .map(|&span| {
                    t.spacer(Some(g), Style::new().height(Length::Fixed(10)).span(span))
                        .unwrap()
                })
                .collect();
            t.update(&screen(), &THEME, Rect::new(0, 0, 400, 200));
            let o = rect(&t, g);
            kids.iter()
                .map(|&k| (rect(&t, k).x - o.x, rect(&t, k).y - o.y))
                .collect::<Vec<_>>()
        };
        // Plain: C comes after B, in the second row.
        assert_eq!(build(false), [(0, 0), (0, 10), (200, 10)]);
        // Dense: C goes back to the hole B left at the end of the first row.
        assert_eq!(build(true), [(0, 0), (0, 10), (200, 0)]);
    }

    #[cfg(all(feature = "box-model", feature = "alloc"))]
    #[test]
    fn a_dense_grid_keeps_the_order_of_the_view_for_everything_but_the_places() {
        // Hidden children are skipped, the view's order is what the tree keeps, and a changed span moves the others.
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                2,
                Style::new().width(Length::Fixed(200)).dense(true),
            )
            .unwrap();
        let mk = |t: &mut Tree<16>, span: u8| {
            t.spacer(Some(g), Style::new().height(Length::Fixed(10)).span(span))
                .unwrap()
        };
        let (a, b, c) = (mk(&mut t, 1), mk(&mut t, 2), mk(&mut t, 1));
        t.update(&screen(), &THEME, Rect::new(0, 0, 400, 200));
        let o = rect(&t, g);
        // C fills the hole next to A.
        assert_eq!((rect(&t, c).x - o.x, rect(&t, c).y - o.y), (100, 0));
        assert_eq!((rect(&t, b).x - o.x, rect(&t, b).y - o.y), (0, 10));
        assert_eq!(
            t.first_child(g),
            Some(a),
            "the tree itself is not reordered"
        );
        t.set_style(b, Style::new().height(Length::Fixed(10)).span(1));
        t.update(&screen(), &THEME, Rect::new(0, 0, 400, 200));
        assert_eq!((rect(&t, b).x - o.x, rect(&t, b).y - o.y), (100, 0));
        assert_eq!((rect(&t, c).x - o.x, rect(&t, c).y - o.y), (0, 10));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_paragraph_is_its_longest_word_its_text_on_a_line_or_wrapped_at_its_limit() {
        let para = |style: Style| {
            let mut t = Tree::<16>::new();
            let root = t
                .column(None, Style::new().align(CrossAlign::Stretch))
                .unwrap();
            let p = t
                .paragraph(Some(root), "alpha beta gamma delta", TextRole::Body)
                .unwrap();
            t.set_style(p, style);
            t.update(&screen(), &THEME, Rect::new(0, 0, 100, 400));
            (rect(&t, p).w, rect(&t, p).h)
        };
        let auto = para(Style::new());
        let one_line = para(Style::new().wrap_to(Intrinsic::MaxContent));
        let narrow = para(Style::new().wrap_to(Intrinsic::MinContent));
        let fit = para(Style::new().fit_content(60));
        assert_eq!(
            auto.0, 100,
            "a paragraph in a stretching column takes the width"
        );
        assert!(one_line.0 > narrow.0 && one_line.1 < narrow.1);
        assert!(narrow.1 >= auto.1 && one_line.1 <= auto.1);
        assert!(fit.0 <= 60 && fit.0 >= narrow.0, "{fit:?} {narrow:?}");
    }

    #[test]
    fn a_flow_keeps_its_place_in_a_scroll_and_with_padding_and_a_background() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let f = t
            .flow(
                Some(root),
                Style::new()
                    .width(Length::Fixed(100))
                    .padding(10)
                    .gap(5)
                    .background(Surface::Raised),
            )
            .unwrap();
        let a = t.spacer(Some(f), fixed(40, 10)).unwrap();
        let b = t.spacer(Some(f), fixed(40, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        // Inside 100 - 20 = 80: 40 + 5 + 40 = 85 does not fit, so two lines.
        assert_eq!((rect(&t, a).x, rect(&t, a).y), (10, 10));
        assert_eq!((rect(&t, b).x, rect(&t, b).y), (10, 25));
        assert_eq!((rect(&t, f).w, rect(&t, f).h), (100, 10 + 10 + 5 + 10 + 10));
    }

    #[test]
    fn a_column_stacks_fixed_children_with_gap_and_padding() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new().padding(5).gap(3)).unwrap();
        let a = t.spacer(Some(root), fixed(20, 10)).unwrap();
        let b = t.spacer(Some(root), fixed(30, 12)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert_eq!(rect(&t, root), Rect::new(0, 0, 100, 100));
        assert_eq!(rect(&t, a), Rect::new(5, 5, 20, 10));
        assert_eq!(rect(&t, b), Rect::new(5, 18, 30, 12));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn children_that_do_not_fit_give_way_in_proportion_to_their_size() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().width(Length::Fixed(100))).unwrap();
        let a = t.spacer(Some(root), fixed(80, 10).shrink(1)).unwrap();
        let b = t.spacer(Some(root), fixed(40, 10).shrink(1)).unwrap();
        let rigid = t.spacer(Some(root), fixed(20, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 40));
        // 140 asked, 100 there: 40 to give, 2/3 from the 80 and 1/3 from the 40 (the cuts add up to 40); the rigid one keeps its 20.
        assert_eq!(rect(&t, a).w, 54);
        assert_eq!(rect(&t, b).w, 26);
        assert_eq!(rect(&t, rigid).w, 20);
        assert_eq!(rect(&t, rigid).right(), 100);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_child_that_shrinks_stops_at_its_least_and_the_others_give_the_rest() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().width(Length::Fixed(100))).unwrap();
        let a = t
            .spacer(Some(root), fixed(80, 10).shrink(1).min_size(70, 0))
            .unwrap();
        let b = t.spacer(Some(root), fixed(40, 10).shrink(1)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 40));
        assert_eq!(rect(&t, a).w, 70);
        assert_eq!(rect(&t, b).w, 30);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_fill_held_by_its_most_hands_the_rest_to_the_others() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().width(Length::Fixed(100))).unwrap();
        let a = t
            .spacer(
                Some(root),
                Style::new().width(Length::Fill(1)).max_size(10, 0),
            )
            .unwrap();
        let b = t
            .spacer(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 40));
        assert_eq!((rect(&t, a).w, rect(&t, b).w), (10, 90));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn the_least_wins_over_the_most_and_nothing_panics() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().width(Length::Fixed(100))).unwrap();
        let a = t
            .spacer(
                Some(root),
                Style::new()
                    .width(Length::Fill(1))
                    .min_size(48, 0)
                    .max_size(37, 0),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 40));
        assert_eq!(rect(&t, a).w, 48);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_fill_with_a_basis_starts_from_it_and_takes_its_share_of_the_rest() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().width(Length::Fixed(200))).unwrap();
        let a = t
            .spacer(Some(root), Style::new().width(Length::Fill(1)).basis(40))
            .unwrap();
        let b = t
            .spacer(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 40));
        // 200 less the 40 basis leaves 160 to share, 80 each: 120 and 80.
        assert_eq!((rect(&t, a).w, rect(&t, b).w), (120, 80));
    }

    /// A row of 120 holding two fills, the first a column with a box of 100 in it.
    #[cfg(feature = "box-model")]
    fn two_fills_one_with_content(
        first: Style,
    ) -> (Tree<8>, crate::tree::NodeId, crate::tree::NodeId) {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().width(Length::Fixed(120))).unwrap();
        let a = t
            .column(Some(root), first.width(Length::Fill(1)).shrink(1))
            .unwrap();
        t.spacer(Some(a), fixed(100, 10)).unwrap();
        let b = t
            .spacer(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 120, 40));
        (t, a, b)
    }

    #[test]
    #[cfg(feature = "box-model")]
    fn a_fill_that_keeps_its_content_does_not_give_way_below_it() {
        // Alone, the fills share 120 equally and a column of 100 is held to 60 by nothing (it is a fill).
        let (t, a, b) = two_fills_one_with_content(Style::new());
        assert_eq!((rect(&t, a).w, rect(&t, b).w), (60, 60));
        // Keeping its content it takes 100 and the other gets what is left.
        let (t, a, b) = two_fills_one_with_content(Style::new().min_content(true));
        assert_eq!((rect(&t, a).w, rect(&t, b).w), (100, 20));
        assert_eq!(rect(&t, b).x, 100);
    }

    #[test]
    #[cfg(feature = "box-model")]
    fn a_child_that_keeps_its_content_stays_that_size_when_the_row_is_too_small() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().width(Length::Fixed(100))).unwrap();
        let wide = |keep| {
            Style::new()
                .width(Length::Content)
                .shrink(1)
                .min_content(keep)
        };
        let a = t.column(Some(root), wide(true)).unwrap();
        t.spacer(Some(a), fixed(80, 10)).unwrap();
        let b = t.column(Some(root), wide(false)).unwrap();
        t.spacer(Some(b), fixed(80, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 40));
        // 160 asked, 100 there: the one that keeps its content stays at 80, the other gives up all it can.
        assert_eq!((rect(&t, a).w, rect(&t, b).w), (80, 20));
    }

    #[test]
    #[cfg(feature = "box-model")]
    fn centered_across_a_row_a_child_too_tall_starts_at_the_edge_when_safe() {
        let build = |safe| {
            let mut t = Tree::<8>::new();
            let root = t
                .row(
                    None,
                    Style::new()
                        .width(Length::Fixed(100))
                        .height(Length::Fixed(20))
                        .align(CrossAlign::Center)
                        .safe(safe),
                )
                .unwrap();
            let a = t.spacer(Some(root), fixed(10, 50)).unwrap();
            let b = t.spacer(Some(root), fixed(10, 10)).unwrap();
            t.update(&screen(), &THEME, Rect::new(0, 0, 100, 20));
            (rect(&t, a).y, rect(&t, b).y)
        };
        // As in CSS the tall child spills out above and below, and a safe one starts at the top. What fits is centered either way.
        assert_eq!(build(false), (-15, 5));
        assert_eq!(build(true), (0, 5));
    }

    /// The width a child comes to in a row of `room`, with `style` over a column holding a box 150 wide.
    #[cfg(feature = "box-model")]
    fn width_in_row(room: u32, style: Style) -> u32 {
        let mut t = Tree::<8>::new();
        let root = t
            .row(None, Style::new().width(Length::Fixed(room)))
            .unwrap();
        let a = t.column(Some(root), style).unwrap();
        t.spacer(Some(a), fixed(150, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, room, 40));
        rect(&t, a).w
    }

    #[test]
    #[cfg(feature = "box-model")]
    fn a_most_that_is_a_percent_is_a_share_of_the_room_in_the_parent() {
        // `max-width: 50%` of 200 holds the 150 box to 100; of 400 it is 200 and the box is as wide as it is.
        let s = Style::new().max_percent(50, 0);
        assert_eq!(width_in_row(200, s), 100);
        assert_eq!(width_in_row(400, s), 150);
    }

    #[test]
    #[cfg(feature = "box-model")]
    fn a_least_that_is_a_percent_is_a_share_of_the_room_in_the_parent() {
        let s = Style::new().min_percent(80, 0);
        assert_eq!(width_in_row(100, s), 150);
        assert_eq!(width_in_row(300, s), 240);
    }

    #[test]
    #[cfg(feature = "box-model")]
    fn a_percent_with_a_least_and_a_most_in_pixels_is_css_clamp() {
        // clamp(60px, 50%, 120px)
        let s = Style::new()
            .width(Length::Percent(50))
            .min_size(60, 0)
            .max_size(120, 0);
        assert_eq!(width_in_row(100, s), 60);
        assert_eq!(width_in_row(200, s), 100);
        assert_eq!(width_in_row(400, s), 120);
        // clamp(30%, 50%, 40%) in the room: the most wins over the preferred, the least over the most.
        let s = Style::new()
            .width(Length::Percent(50))
            .min_percent(30, 0)
            .max_percent(40, 0);
        assert_eq!(width_in_row(200, s), 80);
    }

    #[test]
    #[cfg(feature = "box-model")]
    fn a_parent_as_big_as_its_content_is_measured_without_a_percent_bound_of_its_child() {
        let mut t = Tree::<8>::new();
        let page = t
            .column(None, Style::new().width(Length::Fixed(1000)))
            .unwrap();
        let root = t.row(Some(page), Style::new()).unwrap();
        let a = t
            .column(Some(root), Style::new().max_percent(10, 0))
            .unwrap();
        t.spacer(Some(a), fixed(150, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 1000, 40));
        // The row is as wide as its content asks, as the bound has nothing to measure against then; once the row is that wide the
        // bound is a tenth of it (CSS does the same: a percent maximum is no maximum to the parent's size, then it applies).
        assert_eq!(rect(&t, root).w, 150);
        assert_eq!(rect(&t, a).w, 15);
    }

    #[test]
    #[cfg(feature = "box-model")]
    fn a_pinned_child_with_a_percent_most_is_held_to_its_container() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(
                None,
                Style::new()
                    .width(Length::Fixed(200))
                    .height(Length::Fixed(100)),
            )
            .unwrap();
        let p = t
            .spacer(
                Some(root),
                fixed(180, 10)
                    .pin(crate::tree::Pin::TopLeft, 0, 0)
                    .max_percent(50, 0),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 100));
        assert_eq!(rect(&t, p).w, 100);
    }

    #[test]
    fn a_percent_is_a_share_of_the_room_inside_its_parent() {
        let mut t = Tree::<8>::new();
        let root = t
            .row(
                None,
                Style::new()
                    .width(Length::Fixed(200))
                    .height(Length::Fixed(100))
                    .padding(10)
                    .gap(4),
            )
            .unwrap();
        let a = t
            .spacer(
                Some(root),
                Style::new()
                    .width(Length::Percent(50))
                    .height(Length::Percent(25)),
            )
            .unwrap();
        let b = t
            .spacer(
                Some(root),
                Style::new().width(Length::Fill(1)).height(Length::Fixed(5)),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 100));
        // 180 wide and 80 tall inside the padding: half and a quarter; the fill takes the rest after the gap.
        assert_eq!((rect(&t, a).w, rect(&t, a).h), (90, 20));
        assert_eq!(rect(&t, b).w, 180 - 90 - 4);
    }

    #[test]
    fn a_percent_with_no_room_to_measure_against_is_its_content() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().height(Length::Fixed(100)))
            .unwrap();
        let scroll = t
            .scroll(Some(root), Style::new().height(Length::Fixed(50)))
            .unwrap();
        let a = t
            .spacer(
                Some(scroll),
                Style::new()
                    .height(Length::Percent(80))
                    .width(Length::Fixed(10)),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        // A scrolling parent has no height to take a share of: the child is as tall as its content (nothing).
        assert_eq!(rect(&t, a).h, 0);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn lines_and_rows_can_have_a_gap_of_their_own() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                2,
                Style::new().width(Length::Fixed(100)).gap(10).row_gap(3),
            )
            .unwrap();
        let a = t.spacer(Some(g), fixed(10, 10)).unwrap();
        let b = t.spacer(Some(g), fixed(10, 10)).unwrap();
        let c = t.spacer(Some(g), fixed(10, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        // Two columns of 45 with 10 between; the next row starts 10 + 3 down.
        assert_eq!(rect(&t, b).x - rect(&t, a).x, 55);
        assert_eq!(rect(&t, c).y - rect(&t, a).y, 13);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn an_auto_margin_takes_the_room_left_in_a_row_and_a_column() {
        let mut t = Tree::<16>::new();
        let root = t
            .row(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(60)),
            )
            .unwrap();
        let a = t.spacer(Some(root), fixed(10, 10)).unwrap();
        // Auto on the left pushes the child to the end of the row; auto above and below centres it across.
        let b = t
            .spacer(
                Some(root),
                fixed(10, 10).margin_auto(true, true, false, true),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 60));
        assert_eq!(rect(&t, a).x, 0);
        assert_eq!(rect(&t, b).x, 90);
        assert_eq!(rect(&t, b).y, 25);
        // Two autos share the room: the child sits in the middle.
        let mut t = Tree::<16>::new();
        let root = t
            .column(
                None,
                Style::new()
                    .width(Length::Fixed(60))
                    .height(Length::Fixed(100)),
            )
            .unwrap();
        let c = t
            .spacer(
                Some(root),
                fixed(10, 10).margin_auto(true, true, true, true),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 60, 100));
        assert_eq!((rect(&t, c).x, rect(&t, c).y), (25, 45));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn auto_columns_share_what_is_left_when_nothing_fills() {
        let mut t = Tree::<16>::new();
        let g = t
            .grid_tracks(
                None,
                &[Track::fixed(20), Track::AUTO, Track::AUTO],
                Style::new().width(Length::Fixed(100)),
            )
            .unwrap();
        // Cells that ask for 10 and fill the column they are given.
        let cell = Style::new().height(Length::Fixed(5)).min_size(10, 0);
        let a = t.spacer(Some(g), cell).unwrap();
        let b = t.spacer(Some(g), cell).unwrap();
        let c = t.spacer(Some(g), cell).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 50));
        // 100 - 20 fixed = 80 left over for the two auto columns (their content is 10 each): 40 each.
        assert_eq!((rect(&t, a).w, rect(&t, b).x, rect(&t, c).x), (20, 20, 60));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn grid_rows_can_be_fixed_or_share_the_height_equally() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                2,
                Style::new()
                    .width(Length::Fixed(100))
                    .rows(Track::fixed(20))
                    .row_gap(2),
            )
            .unwrap();
        let ids: Vec<_> = (0..4)
            .map(|_| t.spacer(Some(g), fixed(10, 5)).unwrap())
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 200));
        assert_eq!(rect(&t, ids[2]).y - rect(&t, ids[0]).y, 22);
        assert_eq!(rect(&t, g).h, 42);
        // Equal rows share the height of the grid, to the pixel.
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                1,
                Style::new()
                    .width(Length::Fixed(50))
                    .height(Length::Fixed(100))
                    .rows(Track::fill(1)),
            )
            .unwrap();
        let ids: Vec<_> = (0..3)
            .map(|_| t.spacer(Some(g), fixed(10, 5)).unwrap())
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 200));
        let sum: u32 = ids.iter().map(|&k| rect(&t, k).h.max(5)).sum();
        assert!(rect(&t, ids[2]).bottom() <= rect(&t, g).bottom());
        assert!(sum <= 100);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_child_over_rows_keeps_its_columns_and_later_children_go_round_it() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                2,
                Style::new().width(Length::Fixed(100)).row_gap(2).gap(0),
            )
            .unwrap();
        let tall = t.spacer(Some(g), fixed(40, 50).row_span(2)).unwrap();
        let a = t.spacer(Some(g), fixed(40, 10)).unwrap();
        let b = t.spacer(Some(g), fixed(40, 10)).unwrap();
        let c = t.spacer(Some(g), fixed(40, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 200));
        // `tall` takes the left column of two rows; a and b fill the right one; c starts the third row.
        assert_eq!((rect(&t, tall).x, rect(&t, tall).y), (0, 0));
        assert_eq!((rect(&t, a).x, rect(&t, a).y), (50, 0));
        assert_eq!((rect(&t, b).x, rect(&t, b).y), (50, 12));
        assert_eq!(
            (rect(&t, c).x, rect(&t, c).y),
            (0, 52),
            "tall needs 50: the last row it covers is 38 tall"
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn rows_below_the_last_child_are_made_for_a_child_that_covers_them() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                2,
                Style::new().width(Length::Fixed(100)).row_gap(4),
            )
            .unwrap();
        let tall = t.spacer(Some(g), fixed(10, 10).row_span(3)).unwrap();
        t.spacer(Some(g), fixed(10, 20)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 200));
        // One row of 20, then two empty rows with a gap each: 20 + 4 + 0 + 4 + 0.
        assert_eq!(rect(&t, g).h, 28);
        assert_eq!(rect(&t, tall).h, 10);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_stretched_child_over_rows_reaches_the_bottom_of_its_last_row() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                2,
                Style::new()
                    .width(Length::Fixed(100))
                    .row_gap(2)
                    .align(CrossAlign::Stretch),
            )
            .unwrap();
        let tall = t.column(Some(g), Style::new().row_span(2)).unwrap();
        t.spacer(Some(tall), fixed(10, 5)).unwrap();
        t.spacer(Some(g), fixed(10, 20)).unwrap();
        t.spacer(Some(g), fixed(10, 30)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 200));
        assert_eq!(rect(&t, tall).h, 20 + 2 + 30);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_freed_slot_is_used_again() {
        let mut t = Tree::<4>::new();
        let root = t.column(None, Style::new()).unwrap();
        let a = t.spacer(Some(root), fixed(1, 1)).unwrap();
        let b = t.spacer(Some(root), fixed(1, 1)).unwrap();
        t.remove(a);
        let c = t.spacer(Some(root), fixed(2, 2)).unwrap();
        assert_eq!(c.index, a.index, "the room the first one left");
        assert_ne!(
            c.generation, a.generation,
            "a handle to the old one finds nothing"
        );
        assert_ne!(c.index, b.index);
        assert_eq!(t.len(), 3);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn auto_rows_grow_to_fill_a_grid_with_a_height_of_its_own() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                1,
                Style::new()
                    .width(Length::Fixed(50))
                    .height(Length::Fixed(100))
                    .row_gap(2),
            )
            .unwrap();
        let a = t.spacer(Some(g), fixed(10, 10)).unwrap();
        let b = t.spacer(Some(g), fixed(10, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 200));
        // 100 - (10 + 10 + 2) = 78 left over: 39 for each row.
        assert_eq!(rect(&t, b).y - rect(&t, a).y, 10 + 39 + 2);
        // Taller than the grid: nothing to share.
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                1,
                Style::new()
                    .width(Length::Fixed(50))
                    .height(Length::Fixed(15)),
            )
            .unwrap();
        let a = t.spacer(Some(g), fixed(10, 10)).unwrap();
        let b = t.spacer(Some(g), fixed(10, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 200));
        assert_eq!(rect(&t, b).y - rect(&t, a).y, 10);
    }

    #[test]
    fn fill_columns_are_rounded_to_the_nearest_pixel_and_add_up_to_the_room() {
        let widths = |weights: &[u16], room: u32| {
            let mut t = Tree::<16>::new();
            let root = t.column(None, Style::new()).unwrap();
            let tracks: std::vec::Vec<_> = weights.iter().map(|&w| Track::fill(w)).collect();
            let g = t
                .grid_tracks(Some(root), &tracks, Style::new().width(Length::Fixed(room)))
                .unwrap();
            let cells: std::vec::Vec<_> = weights
                .iter()
                .map(|_| {
                    t.spacer(Some(g), Style::new().height(Length::Fixed(4)))
                        .unwrap()
                })
                .collect();
            t.update(&screen(), &THEME, Rect::new(0, 0, 300, 50));
            cells
                .iter()
                .map(|&c| rect(&t, c).w)
                .collect::<std::vec::Vec<_>>()
        };
        // 2.5 and 7.5 are 3 and 7 (a tie goes up), where cutting both down would give 2 and 8.
        assert_eq!(widths(&[1, 3], 10), [3, 7]);
        // 3.33, 3.33, 3.33: the pixel that is over is carried on, never lost.
        assert_eq!(widths(&[1, 1, 1], 10), [3, 4, 3]);
        for room in [97, 100, 331] {
            assert_eq!(widths(&[2, 3, 1, 3], room).iter().sum::<u32>(), room);
        }
    }

    #[test]
    fn a_child_with_a_width_of_its_own_keeps_it_in_its_cell_and_one_without_fills_it() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(Some(root), 2, Style::new().width(Length::Fixed(100)).gap(0))
            .unwrap();
        let own = t.spacer(Some(g), fixed(20, 5)).unwrap();
        let percent = t
            .spacer(
                Some(g),
                Style::new()
                    .width(Length::Percent(50))
                    .height(Length::Fixed(5)),
            )
            .unwrap();
        let fills = t
            .spacer(Some(g), Style::new().height(Length::Fixed(5)))
            .unwrap();
        // One wider than its cell is held to the cell.
        let wide = t.spacer(Some(g), fixed(90, 5)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 50));
        assert_eq!((rect(&t, own).x, rect(&t, own).w), (0, 20));
        assert_eq!(rect(&t, percent).w, 25);
        assert_eq!((rect(&t, fills).x, rect(&t, fills).w), (0, 50));
        assert_eq!((rect(&t, wide).x, rect(&t, wide).w), (50, 50));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn justify_self_and_justify_items_place_a_child_in_its_cell() {
        let cell = |own: SelfAlign, items: SelfAlign, width: Length, rtl: bool| {
            let mut t = Tree::<16>::new();
            t.set_rtl(rtl);
            let root = t.column(None, Style::new()).unwrap();
            let g = t
                .grid(
                    Some(root),
                    2,
                    Style::new()
                        .width(Length::Fixed(100))
                        .gap(0)
                        .justify_items(items),
                )
                .unwrap();
            let c = t
                .spacer(
                    Some(g),
                    Style::new()
                        .width(width)
                        .height(Length::Fixed(5))
                        .justify_self(own),
                )
                .unwrap();
            t.update(&screen(), &THEME, Rect::new(0, 0, 100, 50));
            let r = rect(&t, c);
            (r.x, r.w)
        };
        let (auto, own) = (SelfAlign::Auto, Length::Fixed(20));
        // The cell is 50 wide. A child of its own width goes to the start, the middle or the end of it.
        assert_eq!(cell(SelfAlign::Start, auto, own, false), (0, 20));
        assert_eq!(cell(SelfAlign::Center, auto, own, false), (15, 20));
        assert_eq!(cell(SelfAlign::End, auto, own, false), (30, 20));
        // The grid's `justify-items` is for every child that does not say; the child's own word comes first.
        assert_eq!(cell(auto, SelfAlign::End, own, false), (30, 20));
        assert_eq!(cell(SelfAlign::Start, SelfAlign::End, own, false), (0, 20));
        // Stretch does not change a width of its own; a child without one is made as wide as the cell unless it is placed.
        assert_eq!(cell(SelfAlign::Stretch, auto, own, false), (0, 20));
        assert_eq!(
            cell(SelfAlign::Stretch, auto, Length::Content, false),
            (0, 50)
        );
        // The start is the other side in a right-to-left tree.
        assert_eq!(cell(SelfAlign::Start, auto, own, true), (80, 20));
        assert_eq!(cell(SelfAlign::End, auto, own, true), (50, 20));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn children_too_big_for_a_u32_to_count_give_way_alike() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new()).unwrap();
        let big = Style::new()
            .width(Length::Fixed(u32::MAX - 1))
            .height(Length::Fixed(4))
            .shrink(255);
        let kids: std::vec::Vec<_> = (0..3).map(|_| t.spacer(Some(root), big).unwrap()).collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        let w: std::vec::Vec<_> = kids.iter().map(|&k| rect(&t, k).w).collect();
        // Alike, a pixel apart at most (the share that does not divide goes to the first).
        let (lo, hi) = (w.iter().min().unwrap(), w.iter().max().unwrap());
        assert!(hi - lo <= 1, "{w:?}");
        assert!(w[0] < u32::MAX - 1, "they gave way: {w:?}");
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_baseline_of_a_huge_box_saturates_instead_of_wrapping() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new()).unwrap();
        // Four times this is 2^32: a count that wraps comes out as 0.
        let big = Style::new().height(Length::Fixed(1 << 30));
        let label = t.label(Some(root), "tall", TextRole::Body).unwrap();
        t.set_style(label, big);
        let button = t
            .button(Some(root), "tall", ButtonVariant::Primary)
            .unwrap();
        t.set_style(button, big);
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        for id in [label, button] {
            let i = t.slot(id).unwrap();
            assert_eq!(t.nodes[i].baseline, u16::MAX, "{:?}", t.nodes[i].kind);
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_first_row_of_its_own_is_a_header_and_the_rest_share_what_is_left() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                1,
                Style::new()
                    .width(Length::Fixed(50))
                    .height(Length::Fixed(100))
                    .first_row(Track::fixed(20))
                    .rows(Track::fill(1))
                    .row_gap(0),
            )
            .unwrap();
        let ids: Vec<_> = (0..3)
            .map(|_| t.spacer(Some(g), fixed(10, 5)).unwrap())
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 200));
        // 20 for the header, 80 shared by two rows.
        let y: Vec<_> = ids.iter().map(|&k| rect(&t, k).y).collect();
        assert_eq!(y, [0, 20, 60]);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn padding_can_differ_on_each_side() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(60))
                    .padding_sides(1, 2, 3, 4),
            )
            .unwrap();
        let a = t
            .spacer(
                Some(root),
                Style::new().width(Length::Fill(1)).height(Length::Fill(1)),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 60));
        assert_eq!(rect(&t, a), Rect::new(1, 2, 96, 54));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_pinned_child_is_out_of_the_flow_and_sits_at_its_corner() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(80))
                    .padding(4),
            )
            .unwrap();
        let a = t.spacer(Some(root), fixed(20, 10)).unwrap();
        let badge = t
            .spacer(
                Some(root),
                fixed(12, 12).pin(crate::tree::Pin::TopRight, 2, 3),
            )
            .unwrap();
        let foot = t
            .spacer(
                Some(root),
                fixed(10, 6).pin(crate::tree::Pin::BottomLeft, 0, 0),
            )
            .unwrap();
        let wide = t
            .spacer(
                Some(root),
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fixed(5))
                    .pin(crate::tree::Pin::TopLeft, 10, 20),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 80));
        // The flow does not know of them: the first child is at the padding, and the root is as it was given.
        assert_eq!(rect(&t, a), Rect::new(4, 4, 20, 10));
        assert_eq!(rect(&t, badge), Rect::new(100 - 4 - 2 - 12, 4 + 3, 12, 12));
        assert_eq!(rect(&t, foot), Rect::new(4, 80 - 4 - 6, 10, 6));
        // A fill takes what is left of the padding box after its offset.
        assert_eq!(rect(&t, wide), Rect::new(14, 24, 82, 5));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_pinned_child_takes_no_room_in_what_its_container_wants() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let _ = t.spacer(Some(root), fixed(20, 10)).unwrap();
        let _ = t
            .spacer(
                Some(root),
                fixed(50, 50).pin(crate::tree::Pin::TopLeft, 0, 0),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        let r = t.rect(root).unwrap();
        assert_eq!((r.w, r.h), (200, 200));
        let want = t.nodes[usize::from(root.index)].size;
        assert_eq!((want.w, want.h), (20, 10));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_grid_with_tracks_and_spans() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid_tracks(
                Some(root),
                &[
                    Track::fixed(30),
                    Track::AUTO,
                    Track::fill(1),
                    Track::fill(3),
                ],
                Style::new().width(Length::Fixed(200)).gap(4),
            )
            .unwrap();
        let cell = |t: &mut Tree<16>, w: u32, span: u8| {
            // The cell asks for `w` and fills the columns it is given.
            let style = Style::new().height(Length::Fixed(10)).min_size(w as u16, 0);
            t.spacer(Some(g), style.span(span)).unwrap()
        };
        let a = cell(&mut t, 5, 1); // col 0, fixed 30
        let b = cell(&mut t, 20, 1); // col 1, auto: 20
        let c = cell(&mut t, 7, 1); // col 2 fill
        let d = cell(&mut t, 7, 1); // col 3 fill
        let e = cell(&mut t, 7, 2); // row 2: cols 0-1
        let f = cell(&mut t, 7, 3); // cols 2-3 only has 2: a span of 3 cannot start at col 2 so it starts a new row
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 200));
        // 200 less 3 gaps (12) less fixed 30 and auto 20 leaves 138 to share 1:3: 34.5 and 103.5, to the nearest pixel 35 and 103.
        assert_eq!(rect(&t, a).w, 30);
        assert_eq!(rect(&t, b).w, 20);
        assert_eq!(rect(&t, b).x, rect(&t, a).x + 34);
        assert_eq!(rect(&t, c).w, 35);
        assert_eq!(rect(&t, d).w, 103);
        assert_eq!(rect(&t, d).x, rect(&t, c).x + 35 + 4);
        // A span covers its columns and the gap between.
        assert_eq!(rect(&t, e).w, 30 + 4 + 20);
        assert_eq!(rect(&t, e).y, rect(&t, a).y + 14);
        assert_eq!(rect(&t, e).x, rect(&t, a).x);
        // One wider than what is left of the row goes to the next row, and one wider than the grid takes the grid.
        assert_eq!(rect(&t, f).x, rect(&t, a).x);
        assert_eq!(rect(&t, f).y, rect(&t, e).y + 14);
        assert_eq!(rect(&t, f).w, 30 + 4 + 20 + 4 + 35);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn margins_count_in_a_flow_and_a_grid() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let flow = t
            .flow(Some(root), Style::new().width(Length::Fixed(100)).gap(2))
            .unwrap();
        let a = t.spacer(Some(flow), fixed(30, 10).margin(3)).unwrap();
        let b = t.spacer(Some(flow), fixed(30, 10).margin(3)).unwrap();
        let c = t.spacer(Some(flow), fixed(30, 10).margin(3)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        // 36 wide each with its margin: two fit in 100 (36 + 2 + 36), the third wraps.
        assert_eq!(rect(&t, a), Rect::new(3, 3, 30, 10));
        assert_eq!(rect(&t, b), Rect::new(3 + 38, 3, 30, 10));
        assert_eq!(rect(&t, c), Rect::new(3, 3 + 16 + 2, 30, 10));
        let g = t
            .grid(Some(root), 2, Style::new().width(Length::Fixed(100)))
            .unwrap();
        let x = t
            .spacer(Some(g), Style::new().height(Length::Fixed(10)).margin(5))
            .unwrap();
        let y = t.spacer(Some(g), fixed(10, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        // Cells of 50: the margin is inside the cell.
        assert_eq!(rect(&t, x).w, 40);
        assert_eq!(rect(&t, x).x - rect(&t, g).x, 5);
        assert_eq!(rect(&t, y).x - rect(&t, g).x, 50);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn text_of_different_sizes_lines_up_on_its_baseline() {
        let mut t = Tree::<8>::new();
        let row = t
            .row(None, Style::new().align(CrossAlign::Baseline))
            .unwrap();
        let small = t.label(Some(row), "small", TextRole::Body).unwrap();
        let big = t.label(Some(row), "BIG", TextRole::Title).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 100));
        let (s, b) = (rect(&t, small), rect(&t, big));
        let base = |id: crate::tree::NodeId| t.nodes[usize::from(id.index)].base();
        let (sb, bb) = (
            t.nodes[usize::from(small.index)].size,
            t.nodes[usize::from(big.index)].size,
        );
        // Their baselines are on one line: the smaller is let down by the difference of their ascents.
        assert_eq!(s.y + base(small) as i32, b.y + base(big) as i32);
        assert!(bb.h >= sb.h);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn an_aspect_ratio_gives_the_side_without_a_length_its_size() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let wide = t
            .spacer(
                Some(root),
                Style::new().width(Length::Fixed(160)).aspect(16, 9),
            )
            .unwrap();
        let tall = t
            .spacer(
                Some(root),
                Style::new().height(Length::Fixed(90)).aspect(16, 9),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 400, 400));
        assert_eq!((rect(&t, wide).w, rect(&t, wide).h), (160, 90));
        assert_eq!((rect(&t, tall).w, rect(&t, tall).h), (160, 90));
    }

    #[test]
    fn a_row_shares_the_room_in_proportion_to_the_weights() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().gap(10)).unwrap();
        let fixed_child = t.spacer(Some(root), fixed(40, 5)).unwrap();
        let one = t
            .spacer(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        let two = t
            .spacer(Some(root), Style::new().width(Length::Fill(2)))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 250, 20));
        // 250 - 40 fixed - 2 gaps of 10 = 190 to share 1:2 -> 63 and 127 (the last takes the rest).
        assert_eq!(rect(&t, fixed_child).w, 40);
        let (a, b) = (rect(&t, one), rect(&t, two));
        assert_eq!((a.w, b.w), (63, 127));
        assert_eq!(a.x, 50);
        assert_eq!(b.x, a.x + 63 + 10);
        assert_eq!(a.w + b.w, 190, "nothing is lost to rounding");
    }

    #[test]
    fn weights_of_zero_count_as_one_and_no_room_gives_no_share() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new()).unwrap();
        let a = t
            .spacer(Some(root), Style::new().width(Length::Fill(0)))
            .unwrap();
        let b = t
            .spacer(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 101, 10));
        assert_eq!((rect(&t, a).w, rect(&t, b).w), (50, 51));
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new()).unwrap();
        t.spacer(Some(root), fixed(200, 5)).unwrap();
        let fill = t
            .spacer(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 10));
        assert_eq!(
            rect(&t, fill).w,
            0,
            "an overfull row leaves nothing to share"
        );
    }

    #[test]
    fn cross_alignment_places_and_stretches_children() {
        let build = |align| {
            let mut t = Tree::<8>::new();
            let root = t.column(None, Style::new().align(align)).unwrap();
            let small = t.spacer(Some(root), fixed(20, 10)).unwrap();
            let content = t.label(Some(root), "ab", TextRole::Body).unwrap();
            let fill = t
                .spacer(
                    Some(root),
                    Style::new().width(Length::Fill(1)).height(Length::Fixed(4)),
                )
                .unwrap();
            t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
            (rect(&t, small), rect(&t, content), rect(&t, fill))
        };
        let (s, c, f) = build(CrossAlign::Start);
        assert_eq!((s.x, c.x, f.w), (0, 0, 100));
        let (s, c, _) = build(CrossAlign::Center);
        assert_eq!((s.x, c.x), (40, (100 - c.w as i32) / 2));
        let (s, c, _) = build(CrossAlign::End);
        assert_eq!((s.x, c.x), (80, 100 - c.w as i32));
        let (s, c, _) = build(CrossAlign::Stretch);
        assert_eq!(s.w, 20, "a fixed size stays");
        assert!(
            c.w < 100,
            "a label keeps its text width: stretching it would change nothing that is seen"
        );
    }

    #[test]
    fn content_is_measured_through_the_renderer() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let title = t.label(Some(root), "Hello", TextRole::Title).unwrap();
        let body = t.label(Some(root), "Hello", TextRole::Body).unwrap();
        let ok = t.button(Some(root), "OK", ButtonVariant::Primary).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 300));
        // The built-in fonts: 10x20 for 20 px text and 9x15 for 15 px text.
        assert_eq!((rect(&t, title).w, rect(&t, title).h), (50, 20));
        assert_eq!((rect(&t, body).w, rect(&t, body).h), (45, 15));
        assert_eq!(rect(&t, body).y, 20);
        // A button is the label plus padding, and at least a touch target high.
        assert_eq!(
            (rect(&t, ok).w, rect(&t, ok).h),
            (18 + 24, THEME.control_height)
        );
        assert_eq!(rect(&t, ok).y, 35);
    }

    #[test]
    fn a_container_wants_the_size_of_its_children() {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().align(CrossAlign::Start)).unwrap();
        let col = t
            .column(Some(root), Style::new().padding(4).gap(2))
            .unwrap();
        t.spacer(Some(col), fixed(10, 6)).unwrap();
        t.spacer(Some(col), fixed(14, 8)).unwrap();
        t.spacer(Some(root), fixed(5, 5)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        // The column wants max(10, 14) + 8 by 6 + 2 + 8 + 8.
        assert_eq!((rect(&t, col).w, rect(&t, col).h), (22, 24));
    }

    #[test]
    fn nothing_is_laid_out_again_until_something_asks() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let child = t.spacer(Some(root), fixed(10, 10)).unwrap();
        let bounds = Rect::new(0, 0, 50, 50);
        t.update(&screen(), &THEME, bounds);
        // Move the child by hand: a second update with no request must not put it back.
        let i = t.slot(child).unwrap();
        t.nodes[i].rect.x = 99;
        t.update(&screen(), &THEME, bounds);
        assert_eq!(rect(&t, child).x, 99);
        t.set_style(child, fixed(11, 10));
        t.update(&screen(), &THEME, bounds);
        assert_eq!(rect(&t, child), Rect::new(0, 0, 11, 10));
        // New bounds are a reason too.
        t.update(&screen(), &THEME, Rect::new(5, 5, 50, 50));
        assert_eq!(rect(&t, child).x, 5);
        // And a change of text.
        let label = t.label(Some(root), "a", TextRole::Body).unwrap();
        t.update(&screen(), &THEME, Rect::new(5, 5, 50, 50));
        let w = rect(&t, label).w;
        t.set_text(label, "abcd");
        t.update(&screen(), &THEME, Rect::new(5, 5, 50, 50));
        assert!(rect(&t, label).w > w);
    }

    #[test]
    fn disabled_flows_down_and_back_up() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let group = t.row(Some(root), Style::new()).unwrap();
        let b = t.button(Some(group), "x", ButtonVariant::Primary).unwrap();
        let other = t.button(Some(root), "y", ButtonVariant::Primary).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        t.set_enabled(group, false);
        assert!(!t.is_disabled(b), "not until the update pass runs");
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert!(t.is_disabled(group) && t.is_disabled(b) && !t.is_disabled(other));
        t.set_enabled(group, true);
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert!(!t.is_disabled(group) && !t.is_disabled(b));
        // A node added under a disabled parent is disabled at once.
        t.set_enabled(root, false);
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        let late = t.label(Some(group), "late", TextRole::Body).unwrap();
        assert!(t.is_disabled(late));
    }

    #[test]
    fn extreme_sizes_and_empty_trees_do_not_panic() {
        let mut empty = Tree::<2>::new();
        empty.update(&screen(), &THEME, Rect::new(0, 0, 10, 10));
        let mut t = Tree::<8>::new();
        let root = t
            .row(None, Style::new().padding(u32::MAX).gap(u32::MAX))
            .unwrap();
        t.spacer(Some(root), fixed(u32::MAX, u32::MAX)).unwrap();
        t.spacer(Some(root), Style::new().width(Length::Fill(u16::MAX)))
            .unwrap();
        t.spacer(
            Some(root),
            Style::new()
                .width(Length::Fill(u16::MAX))
                .height(Length::Fill(1)),
        )
        .unwrap();
        t.label(Some(root), &"é".repeat(50), TextRole::Title)
            .unwrap();
        for bounds in [
            Rect::new(0, 0, 0, 0),
            Rect::new(i32::MIN, i32::MAX, u32::MAX, u32::MAX),
            Rect::new(i32::MAX, i32::MAX, 1, 1),
        ] {
            t.update(&screen(), &THEME, bounds);
        }
    }

    /// A small deterministic generator, so the property test needs no dependency.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self, n: u32) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) as u32) % n
        }
    }

    #[test]
    fn random_trees_share_exactly_the_room_that_is_left_and_follow_each_other() {
        let mut rng = Lcg(7);
        for round in 0..400 {
            let mut t = Tree::<40>::new();
            let mut containers = vec![
                t.column(None, Style::new().padding(rng.next(6)).gap(rng.next(5)))
                    .unwrap(),
            ];
            for _ in 0..rng.next(30) {
                let parent = containers[rng.next(containers.len() as u32) as usize];
                let length = |rng: &mut Lcg| match rng.next(3) {
                    0 => Length::Fill(rng.next(4) as u16),
                    1 => Length::Fixed(rng.next(60)),
                    _ => Length::Content,
                };
                let style = Style::new()
                    .width(length(&mut rng))
                    .height(length(&mut rng))
                    .padding(rng.next(4))
                    .gap(rng.next(4))
                    .align(
                        [
                            CrossAlign::Start,
                            CrossAlign::Center,
                            CrossAlign::End,
                            CrossAlign::Stretch,
                        ][rng.next(4) as usize],
                    );
                let id = match rng.next(4) {
                    0 => t.row(Some(parent), style),
                    1 => t.column(Some(parent), style),
                    2 => t.label(Some(parent), "ab", TextRole::Body),
                    _ => t.spacer(Some(parent), style),
                };
                if let Ok(id) = id
                    && matches!(t.nodes[t.slot(id).unwrap()].kind, Kind::Stack(_))
                {
                    containers.push(id);
                }
            }
            let bounds = Rect::new(
                rng.next(20) as i32,
                rng.next(20) as i32,
                rng.next(700),
                rng.next(700),
            );
            t.update(&screen(), &THEME, bounds);
            for &c in &containers {
                let i = t.slot(c).unwrap();
                let Kind::Stack(axis) = t.nodes[i].kind else {
                    continue;
                };
                let (st, rect) = (t.nodes[i].style, t.nodes[i].rect);
                let inner = rect.inset(st.pad());
                let (main_total, cross_total) = match axis {
                    Axis::Column => (inner.h, inner.w),
                    Axis::Row => (inner.w, inner.h),
                };
                let kids: Vec<usize> = t.children(c).map(|k| t.slot(k).unwrap()).collect();
                let main = |k: usize| match axis {
                    Axis::Column => (t.nodes[k].rect.h, t.nodes[k].rect.y),
                    Axis::Row => (t.nodes[k].rect.w, t.nodes[k].rect.x),
                };
                let is_fill =
                    |k: usize| matches!(main_len(axis, &t.nodes[k].style), Length::Fill(_));
                let gaps = u32::from(st.gap).saturating_mul(kids.len().saturating_sub(1) as u32);
                let taken: u32 = kids
                    .iter()
                    .filter(|&&k| !is_fill(k))
                    .map(|&k| main(k).0)
                    .sum();
                let room = main_total.saturating_sub(gaps).saturating_sub(taken);
                let shared: u32 = kids
                    .iter()
                    .filter(|&&k| is_fill(k))
                    .map(|&k| main(k).0)
                    .sum();
                let any_fill = kids.iter().any(|&k| is_fill(k));
                assert_eq!(
                    shared,
                    if any_fill { room } else { 0 },
                    "round {round}: fill children share exactly the room that is left"
                );
                let mut at = i64::from(match axis {
                    Axis::Column => inner.y,
                    Axis::Row => inner.x,
                });
                for &k in &kids {
                    let (len, pos) = main(k);
                    assert_eq!(
                        i64::from(pos),
                        at,
                        "round {round}: children follow each other along the main axis"
                    );
                    at += i64::from(len) + i64::from(st.gap);
                    let cross = match axis {
                        Axis::Column => t.nodes[k].rect.w,
                        Axis::Row => t.nodes[k].rect.h,
                    };
                    if matches!(cross_len(axis, &t.nodes[k].style), Length::Fill(_)) {
                        assert_eq!(
                            cross, cross_total,
                            "round {round}: a fill child spans the cross axis"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_button_in_a_stretching_column_still_stretches() {
        let mut t = Tree::<4>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Stretch))
            .unwrap();
        let b = t.button(Some(root), "OK", ButtonVariant::Primary).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert_eq!(
            rect(&t, b).w,
            100,
            "it draws a background, so the width is seen"
        );
    }

    /// A renderer that counts how often it was asked to measure text, so a test can see how much was laid out.
    struct Counting {
        inner: VelloCpu,
        measured: core::cell::Cell<u32>,
    }

    impl Counting {
        fn new() -> Self {
            Self {
                inner: fusuma_render_vello_cpu::new(8, 8).unwrap(),
                measured: core::cell::Cell::new(0),
            }
        }

        /// How many measurements since the last call.
        fn take(&self) -> u32 {
            self.measured.replace(0)
        }
    }

    impl Renderer for Counting {
        type Error = <VelloCpu as Renderer>::Error;
        fn size(&self) -> Size {
            self.inner.size()
        }
        fn capabilities(&self) -> fusuma_render::Capabilities {
            self.inner.capabilities()
        }
        fn save(&mut self) -> Result<(), Self::Error> {
            self.inner.save()
        }
        fn restore(&mut self) -> Result<(), Self::Error> {
            self.inner.restore()
        }
        fn clip(&mut self, r: Rect) -> Result<(), Self::Error> {
            self.inner.clip(r)
        }
        fn translate(&mut self, dx: i32, dy: i32) -> Result<(), Self::Error> {
            self.inner.translate(dx, dy)
        }
        fn clear(&mut self, c: fusuma_render::Color) -> Result<(), Self::Error> {
            self.inner.clear(c)
        }
        fn fill_rect(
            &mut self,
            r: Rect,
            rad: u32,
            c: fusuma_render::Color,
        ) -> Result<(), Self::Error> {
            self.inner.fill_rect(r, rad, c)
        }
        fn stroke_rect(
            &mut self,
            r: Rect,
            rad: u32,
            w: u32,
            c: fusuma_render::Color,
        ) -> Result<(), Self::Error> {
            self.inner.stroke_rect(r, rad, w, c)
        }
        fn fill_circle(
            &mut self,
            p: fusuma_render::Point,
            r: u32,
            c: fusuma_render::Color,
        ) -> Result<(), Self::Error> {
            self.inner.fill_circle(p, r, c)
        }
        fn fill_path(
            &mut self,
            p: &[fusuma_render::PathCmd],
            c: fusuma_render::Color,
        ) -> Result<(), Self::Error> {
            self.inner.fill_path(p, c)
        }
        fn stroke_path(
            &mut self,
            p: &[fusuma_render::PathCmd],
            w: u32,
            c: fusuma_render::Color,
        ) -> Result<(), Self::Error> {
            self.inner.stroke_path(p, w, c)
        }
        fn draw_text(
            &mut self,
            t: &str,
            p: fusuma_render::Point,
            s: &fusuma_render::TextStyle,
        ) -> Result<(), Self::Error> {
            self.inner.draw_text(t, p, s)
        }
        fn measure_text(&self, t: &str, s: &fusuma_render::TextStyle) -> Size {
            self.measured.set(self.measured.get() + 1);
            self.inner.measure_text(t, s)
        }
        fn draw_image(
            &mut self,
            i: &fusuma_render::Image<'_>,
            p: fusuma_render::Point,
        ) -> Result<(), Self::Error> {
            self.inner.draw_image(i, p)
        }
    }

    fn page(r: &Counting) -> (Tree<64>, Vec<crate::tree::NodeId>, crate::tree::NodeId) {
        let mut t = Tree::<64>::new();
        let root = t.column(None, Style::new().gap(4)).unwrap();
        let mut labels = Vec::new();
        for g in 0..4 {
            let group = t.column(Some(root), Style::new().gap(2)).unwrap();
            for k in 0..4 {
                labels.push(
                    t.label(Some(group), &format!("label {g} {k}"), TextRole::Body)
                        .unwrap(),
                );
            }
        }
        let list = t
            .scroll(Some(root), Style::new().height(Length::Fixed(60)))
            .unwrap();
        for k in 0..10 {
            t.list_item(Some(list), &format!("row {k}"), false).unwrap();
        }
        t.update(r, &THEME, Rect::new(0, 0, 300, 400));
        (t, labels, list)
    }

    #[test]
    fn a_change_measures_only_what_it_touches_and_a_scroll_measures_nothing() {
        let r = Counting::new();
        let (mut t, labels, list) = page(&r);
        assert!(r.take() >= 26, "the first layout measures everything");
        t.update(&r, &THEME, Rect::new(0, 0, 300, 400));
        assert_eq!(r.take(), 0, "nothing changed, nothing measured");
        // One label's text: that label, not the other fifteen and the ten rows.
        t.set_text(labels[5], "a changed label");
        t.update(&r, &THEME, Rect::new(0, 0, 300, 400));
        assert_eq!(r.take(), 1, "one label");
        // A scroll: the rows move, no size is asked for.
        t.scroll_to(list, 20);
        t.update(&r, &THEME, Rect::new(0, 0, 300, 400));
        assert_eq!(r.take(), 0, "a scroll only places");
        {
            let at = t.rect(list).unwrap();
            t.pointer(crate::event::Pointer::Wheel(
                fusuma_render::Point::new(at.x + 5, at.y + 5),
                9,
            ));
        }
        t.update(&r, &THEME, Rect::new(0, 0, 300, 400));
        assert_eq!(t.scroll_offset(list), Some(29));
        // A new size of the screen, or invalidate, measures all.
        t.update(&r, &THEME, Rect::new(0, 0, 280, 400));
        assert!(r.take() >= 26);
        t.invalidate();
        t.update(&r, &THEME, Rect::new(0, 0, 280, 400));
        assert!(r.take() >= 26, "a theme change measures all");
    }

    #[test]
    fn a_change_that_keeps_its_size_places_its_group_and_not_the_page() {
        let r = Counting::new();
        let (mut t, labels, _) = page(&r);
        let all = PLACED.with(|c| c.replace(0));
        assert!(all >= 26, "the first layout places everything ({all})");
        // Same length, same size: nothing moves, so only the label's group is placed again.
        t.set_text(labels[5], "label 9 9");
        t.update(&r, &THEME, Rect::new(0, 0, 300, 400));
        let placed = PLACED.with(|c| c.replace(0));
        assert!(placed > 0, "the changed group is placed");
        assert!(
            placed * 3 < all,
            "a group of five, not the page: placed {placed} of {all}"
        );
        // A label that grows moves what is below it in its group, and the groups after it keep their places: still
        // not the page (the page column is placed because the group's height changed).
        t.set_text(labels[5], "a much longer label than before, really");
        t.update(&r, &THEME, Rect::new(0, 0, 300, 400));
        assert!(PLACED.with(|c| c.replace(0)) > 0);
    }

    /// A page of `n` groups of five boxes under one column; the boxes of group `k` are `ids[k]`.
    fn groups(
        n: usize,
    ) -> (
        Tree<256>,
        crate::tree::NodeId,
        std::vec::Vec<std::vec::Vec<crate::tree::NodeId>>,
    ) {
        let mut t = Tree::<256>::new();
        let root = t.column(None, Style::new().gap(2)).unwrap();
        let ids = (0..n)
            .map(|_| {
                let g = t.column(Some(root), Style::new().padding(1)).unwrap();
                (0..5)
                    .map(|_| t.spacer(Some(g), fixed(20, 6)).unwrap())
                    .collect()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 2000));
        (t, root, ids)
    }

    #[test]
    fn a_box_that_grows_moves_the_groups_below_it_without_placing_them_again() {
        let (mut t, _, ids) = groups(20);
        let all = PLACED.with(|c| c.replace(0));
        let before: std::vec::Vec<_> = ids.iter().map(|g| rect(&t, g[4])).collect();
        t.set_style(ids[3][2], fixed(20, 10));
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 2000));
        let placed = PLACED.with(|c| c.replace(0));
        // The page, the group that changed and its boxes are placed; each of the other groups is visited once and moved whole
        // (the check against a full layout runs inside `update`).
        assert!(
            placed * 3 < all,
            "twenty groups moved, not placed: {placed} of {all}"
        );
        for (k, g) in ids.iter().enumerate() {
            let (was, now) = (before[k], rect(&t, g[4]));
            // The group of the box that grew, and everything after it, is 4 lower; the groups before it did not move.
            assert_eq!(now.y - was.y, if k >= 3 { 4 } else { 0 }, "group {k}");
            assert_eq!((now.x, now.w, now.h), (was.x, was.w, was.h));
        }
        // A shrink moves them back up, and a group that did not change keeps its boxes in the same order.
        t.set_style(ids[3][2], fixed(20, 6));
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 2000));
        assert_eq!(rect(&t, ids[19][4]), before[19]);
    }

    #[test]
    fn a_group_with_a_box_too_wide_to_be_moved_is_placed_again_whole() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let head = t.spacer(Some(root), fixed(10, 10)).unwrap();
        let group = t.column(Some(root), Style::new()).unwrap();
        let row = t.row(Some(group), Style::new()).unwrap();
        // So wide that its far edge is held at the limit of an `i32`: moving it is not the same as placing it.
        let wide = t.spacer(Some(row), fixed(4_000_000_000, 5)).unwrap();
        let near = t.spacer(Some(row), fixed(3, 5)).unwrap();
        let bounds = Rect::new(0, 0, 100, 100);
        t.update(&screen(), &THEME, bounds);
        // The group moves down by 7 (checked against a full layout inside `update`), and what is in it with it.
        let (was_wide, was_near) = (rect(&t, wide), rect(&t, near));
        t.set_style(head, fixed(10, 17));
        t.update(&screen(), &THEME, bounds);
        assert_eq!(rect(&t, wide).y, was_wide.y + 7);
        assert_eq!(rect(&t, near).y, was_near.y + 7);
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn what_changed_in_a_hidden_page_is_placed_when_it_is_shown_not_taken_as_it_was() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let group = t.column(Some(root), Style::new()).unwrap();
        t.spacer(Some(group), fixed(10, 10)).unwrap();
        // A pinned box takes no room, so its group is as big as it was whatever size it comes to.
        let pin = |w, h| fixed(w, h).pin(crate::tree::Pin::TopLeft, 1, 1);
        let pinned = t.spacer(Some(group), pin(8, 5)).unwrap();
        let bounds = Rect::new(0, 0, 100, 100);
        t.update(&screen(), &THEME, bounds);
        t.set_hidden(root, true);
        t.update(&screen(), &THEME, bounds);
        // While it is hidden nothing in it is placed, whatever changes.
        t.set_style(pinned, pin(20, 30));
        // The page asks to be placed too, which is skipped, with everything in it, as it is hidden.
        t.set_style(root, Style::new().padding(3));
        t.update(&screen(), &THEME, bounds);
        t.set_hidden(root, false);
        t.update(&screen(), &THEME, bounds);
        assert_eq!((rect(&t, pinned).w, rect(&t, pinned).h), (20, 30));
    }

    #[test]
    fn a_menu_under_a_group_that_moves_is_put_below_its_widget_again() {
        let (mut t, _, ids) = groups(6);
        let anchor = ids[4][1];
        // The menu is in the group that moves.
        let group = t.parent_of(anchor).unwrap();
        let menu = t.menu(Some(group), Style::new().padding(1)).unwrap();
        t.spacer(Some(menu), fixed(10, 6)).unwrap();
        t.open_menu(menu, anchor);
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 2000));
        let below = |t: &Tree<256>| rect(t, menu).y - rect(t, anchor).bottom();
        let gap = below(&t);
        // The group the anchor is in moves with the box that grew above it, and the menu goes with its anchor.
        t.set_style(ids[1][0], fixed(20, 30));
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 2000));
        assert_eq!(below(&t), gap);
    }

    #[test]
    fn a_menu_in_a_row_that_a_scroll_moves_follows_its_widget() {
        let mut t = Tree::<128>::new();
        let root = t.column(None, Style::new()).unwrap();
        let list = t
            .scroll(Some(root), Style::new().height(Length::Fixed(100)))
            .unwrap();
        let groups: std::vec::Vec<_> = (0..8)
            .map(|_| {
                let g = t.column(Some(list), Style::new().padding(1)).unwrap();
                (g, t.spacer(Some(g), fixed(20, 24)).unwrap())
            })
            .collect();
        let (group, anchor) = groups[2];
        let menu = t.menu(Some(group), Style::new().padding(1)).unwrap();
        t.spacer(Some(menu), fixed(10, 6)).unwrap();
        t.open_menu(menu, anchor);
        let bounds = Rect::new(0, 0, 100, 1000);
        t.update(&screen(), &THEME, bounds);
        let below = |t: &Tree<128>| rect(t, menu).y - rect(t, anchor).bottom();
        let (gap, was) = (below(&t), rect(&t, anchor).y);
        t.scroll_to(list, 20);
        t.update(&screen(), &THEME, bounds);
        assert_eq!(rect(&t, anchor).y, was - 20, "the row moved");
        assert_eq!(below(&t), gap, "and the menu went with it");
    }

    /// Boxes that grow, shrink, hide and show in nested groups, with a menu open on one and a scroll area around some: after every
    /// change, moving what did not change is the same as placing it (`update` checks it against a full layout).
    #[test]
    fn moving_what_did_not_change_gives_the_places_placing_it_gives() {
        let mut t = Tree::<512>::new();
        let root = t.column(None, Style::new().gap(3)).unwrap();
        let mut boxes = std::vec::Vec::new();
        let mut groups = std::vec::Vec::new();
        for g in 0..10 {
            let parent = if g % 3 == 0 {
                t.scroll(Some(root), Style::new().height(Length::Fixed(60)))
                    .unwrap()
            } else {
                root
            };
            let group = t.row(Some(parent), Style::new().gap(2).padding(1)).unwrap();
            groups.push(group);
            for _ in 0..3 {
                let inner = t.column(Some(group), Style::new().gap(1)).unwrap();
                for _ in 0..3 {
                    boxes.push(t.spacer(Some(inner), fixed(8, 5)).unwrap());
                }
            }
        }
        let menu = t.menu(Some(groups[4]), Style::new().padding(1)).unwrap();
        t.spacer(Some(menu), fixed(10, 6)).unwrap();
        t.open_menu(menu, boxes[4 * 9 + 2]);
        // A dialog in the middle of the screen, and a toast, in groups that move.
        let dialog = t.dialog(Some(groups[2]), Style::new().padding(2)).unwrap();
        t.spacer(Some(dialog), fixed(30, 12)).unwrap();
        t.open_dialog(dialog);
        t.toast(Some(groups[6])).unwrap();
        let bounds = Rect::new(0, 0, 200, 1500);
        t.update(&screen(), &THEME, bounds);
        let mut seed = 11u64;
        let mut next = |n: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) as usize) % n
        };
        for _ in 0..400 {
            match next(5) {
                0 | 1 => {
                    let b = boxes[next(boxes.len())];
                    t.set_style(b, fixed(4 + next(10) as u32, 3 + next(9) as u32));
                }
                2 => t.set_hidden(groups[next(groups.len())], next(2) == 0),
                3 => {
                    let b = boxes[next(boxes.len())];
                    t.set_hidden(b, next(3) == 0);
                }
                _ => t.scroll_to(groups[0], next(40) as i32),
            }
            t.update(&screen(), &THEME, bounds);
        }
    }

    /// Mixed changes, each followed by a layout of only what changed, give the same places as a layout from scratch.
    #[test]
    fn laying_out_only_what_changed_gives_the_places_a_full_layout_gives() {
        let r = Counting::new();
        let (mut t, labels, list) = page(&r);
        let mut seed = 5u64;
        let mut next = |n: u32| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) as u32) % n
        };
        let rows: Vec<_> = t.children(list).collect();
        for step in 0..80 {
            match next(6) {
                0 => t.set_text(
                    labels[next(16) as usize],
                    ["a", "much longer text than before", "mid length"][next(3) as usize],
                ),
                1 => t.set_text(
                    rows[next(10) as usize],
                    ["row", "a row with a longer name"][next(2) as usize],
                ),
                2 => t.scroll_to(list, next(200) as i32),
                3 => {
                    let g = t
                        .children(t.root_id().unwrap())
                        .nth(next(4) as usize)
                        .unwrap();
                    t.set_style(g, Style::new().gap(next(9)).padding(next(6)));
                }
                4 => {
                    let g = t
                        .children(t.root_id().unwrap())
                        .nth(next(4) as usize)
                        .unwrap();
                    let _ = t.label(Some(g), "added", TextRole::Caption);
                }
                _ => t.set_style(list, Style::new().height(Length::Fixed(30 + next(120)))),
            }
            t.update(&r, &THEME, Rect::new(0, 0, 300, 400));
            let mut fresh = t.clone();
            fresh.invalidate();
            fresh.update(&r, &THEME, Rect::new(0, 0, 300, 400));
            for i in 0..64 {
                assert_eq!(
                    t.nodes[i].rect, fresh.nodes[i].rect,
                    "step {step}, node {i}"
                );
                assert_eq!(
                    t.nodes[i].size, fresh.nodes[i].size,
                    "step {step}, node {i} size"
                );
            }
        }
    }
}
