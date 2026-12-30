//! The rewrite passes: disabled state flowing down, then layout, then hover against the new layout.

use fusuma_render::{Rect, Size};

use crate::theme::Theme;
use crate::tree::{Axis, CrossAlign, Flags, Kind, Length, NOT_PLACED, Node, Sheet, Style, Tree};
use tsubo::wrap::{Cell, Cells, Cols, ColumnCells, Cursor, GridView, LineShifts, Slot, Wrap};
use tsubo::{Child, Cross, Extent, Item, Line, Stick, Sums, Track};
use tsubo::{Intrinsic, SelfAlign};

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

/// A least and a most that hold a box to no less than its padding: a most under it gives way (CSS: the content box stops at
/// nothing, so the box is as wide as what is around it).
#[inline]
fn over_padding((lo, hi): (u32, u32), pad: u32) -> (u32, u32) {
    (lo.max(pad), hi.max(pad))
}

/// The live children of a flow or grid, in the order a walk takes them, for `tsubo` to set out.
struct Kids<'a, const N: usize> {
    tree: &'a Tree<N>,
    i: usize,
}

impl<const N: usize> Kids<'_, N> {
    /// The shared adaptive policy for the two associated direct children.
    fn adaptive_pair(&self, id: u16, line: &Line) -> Option<(tsubo::wrap::AdaptivePair, bool)> {
        let parent = &self.tree.nodes[self.i];
        let Kind::LabelledStack {
            label: Some(label),
            target: Some(target),
            adaptive: Some(_),
            ..
        } = parent.kind
        else {
            return None;
        };
        let li = self.tree.slot(label)?;
        let ti = self.tree.slot(target)?;
        if self.tree.nodes[li].parent != Some(self.i as u16)
            || self.tree.nodes[ti].parent != Some(self.i as u16)
            || self.first() != Some(li as u16)
            || self.after(li as u16) != Some(ti as u16)
            || self.after(ti as u16).is_some()
        {
            return None;
        }
        let is_label = usize::from(id) == li;
        if !is_label && usize::from(id) != ti {
            return None;
        }
        let label_node = &self.tree.nodes[li];
        let label_child = Tree::<N>::flex_child(
            label_node,
            self.tree.effective_style(label_node),
            line,
            self.tree.effective_style(parent).align,
            self.row_flipped(),
            Some(line.main),
        );
        let target_node = &self.tree.nodes[ti];
        let target_style = self.tree.effective_style(target_node);
        let target_child = Tree::<N>::flex_child(
            target_node,
            target_style,
            line,
            self.tree.effective_style(parent).align,
            self.row_flipped(),
            Some(line.main),
        );
        Some((
            tsubo::wrap::AdaptivePair::new(
                line.main,
                &self.cell(li as u16),
                &self.cell(ti as u16),
                u32::from(parent.style.gap),
                &label_child,
                &target_child,
                target_style.width,
            ),
            is_label,
        ))
    }

    /// A reversed wrapping row and RTL cancel; grids keep their existing RTL direction.
    fn row_flipped(&self) -> bool {
        let parent = &self.tree.nodes[self.i];
        let reverse = matches!(
            parent.kind,
            Kind::Flow { cols: 0, .. }
                | Kind::LabelledStack {
                    adaptive: Some(_),
                    ..
                }
        ) && parent.style.is_reverse();
        self.tree.rtl != reverse
    }
}

impl<const N: usize> Cells for Kids<'_, N> {
    type Id = u16;

    #[inline]
    fn first(&self) -> Option<u16> {
        self.tree.first_in(self.i)
    }

    #[inline]
    fn after(&self, id: u16) -> Option<u16> {
        self.tree.after(self.i, id)
    }

    #[inline]
    fn cell(&self, id: u16) -> Cell {
        let n = &self.tree.nodes[usize::from(id)];
        let size = n.size;
        Cell {
            size,
            margin: n.style.margins(),
            span: n.style.span_of(),
            rows: n.style.rspan_of(),
        }
    }

    fn column_width(&self, id: Self::Id, natural: u32, room: u32) -> u32 {
        let n = &self.tree.nodes[usize::from(id)];
        if !n.style.width.is_percent() {
            return natural;
        }
        let style = self.tree.effective_style(n);
        #[cfg(feature = "box-model")]
        let style = style.with_bounds_in((Some(room), None));
        tsubo::wrap::column_cross_width(
            style.width,
            natural,
            Some(room),
            style.bounds(Axis::Row),
            style.pad_w(),
        )
    }

    fn column_height(&self, id: Self::Id, natural: u32, room: u32) -> u32 {
        let n = &self.tree.nodes[usize::from(id)];
        let style = self.tree.effective_style(n);
        #[cfg(feature = "box-model")]
        let style = style.with_bounds_in((None, Some(room)));
        tsubo::wrap::column_cross_width(
            style.height,
            natural,
            Some(room),
            style.bounds(Axis::Column),
            style.pad_h(),
        )
    }

    fn column_height_fraction(&self, id: Self::Id, room: u32) -> Option<u64> {
        let n = &self.tree.nodes[usize::from(id)];
        let style = self.tree.effective_style(n);
        #[cfg(feature = "box-model")]
        let style = style.with_bounds_in((None, Some(room)));
        tsubo::wrap::column_height_fraction(
            style.height,
            room,
            style.bounds(Axis::Column),
            style.pad_h(),
        )
    }

    fn flow_child(&self, id: u16, cell: &Cell, line: &Line) -> Child {
        let node = &self.tree.nodes[usize::from(id)];
        let parent = self.tree.effective_style(&self.tree.nodes[self.i]);
        let mut child = Tree::<N>::flex_child(
            node,
            self.tree.effective_style(node),
            line,
            parent.align,
            if line.axis == Axis::Row {
                self.row_flipped()
            } else {
                self.tree.rtl
            },
            Some(line.main),
        );
        let main = if line.axis == Axis::Column {
            node.style.height
        } else {
            node.style.width
        };
        let adaptive = self.adaptive_pair(id, line);
        if main.is_percent() && adaptive.is_none() {
            child.item.natural = cell.size.w;
        }
        if let Some((pair, is_label)) = adaptive {
            child = pair.child(child, is_label);
        }
        child
    }

    #[inline]
    fn flow_hint(&self, id: u16, cell: &Cell, line: &Line) -> (u32, bool, bool) {
        let style = &self.tree.nodes[usize::from(id)].style;
        if self.adaptive_pair(id, line).is_some() {
            let child = self.flow_child(id, cell, line);
            let item = child.item;
            let base = item.base().min(item.hi).max(item.lo);
            return (
                base,
                item.fill.is_some()
                    || child.auto_main.0
                    || child.auto_main.1
                    || base != cell.size.w,
                item.shrink > 0,
            );
        }
        if matches!(style.width, Length::Fill(_)) || style.has_percent_bounds() {
            let child = self.flow_child(id, cell, line);
            let item = child.item;
            let base = item.base().min(item.hi).max(item.lo);
            (
                base,
                base != cell.size.w
                    || item.fill.is_some()
                    || child.auto_main.0
                    || child.auto_main.1,
                item.shrink > 0,
            )
        } else {
            let (before, after) = style.autos(true, self.row_flipped()).0;
            (cell.size.w, before || after, style.shrink_of() > 0)
        }
    }

    #[inline]
    fn placed(&self, id: u16) -> Option<(u32, u32)> {
        self.tree.dense_place(id)
    }
}

/// How many children of a line are kept while it is placed (some 100 bytes each, on the stack).
const KEPT: usize = 8;

fn weight(w: u16) -> u32 {
    u32::from(w.max(1))
}

/// `n * num / den`, without overflowing.
/// How `child` sits across its line: its own `align_self` (with `box-model`), else what the container says.
#[cfg(feature = "box-model")]
fn across(child: &Style, parent: CrossAlign) -> CrossAlign {
    tsubo::tree::align_of(child.align_self_of(), parent)
}

/// How `child` sits across its line: what the container says (no `align_self` without `box-model`).
#[cfg(not(feature = "box-model"))]
const fn across(_child: &Style, parent: CrossAlign) -> CrossAlign {
    parent
}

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
        if let Some(id) = self.pending_focus.take() {
            self.focus(id);
        }
        if self.flat_cards != theme.decor.flat_cards {
            self.flat_cards = theme.decor.flat_cards;
            self.invalidate();
        }
        self.select_fx = theme.decor.select_fx;
        self.hit_min = if theme.density == crate::Density::Comfortable {
            theme.m3.map_or(0, |m| theme.m3_px(m.size.touch_target))
        } else {
            0
        };
        self.shadow_reach = theme.elevation.saturating_mul(2).max(
            if theme.elevation_style == crate::elevation::ElevationStyle::Off {
                0
            } else {
                crate::elevation::Elevation::Lifted.margin()
            },
        );
        if let Some(m) = theme.m3 {
            let max_reach = m
                .elevation
                .blur
                .iter()
                .zip(m.elevation.offset.iter())
                .map(|(&blur, &offset)| blur.div_ceil(2).saturating_add(offset))
                .max()
                .unwrap_or(0);
            self.shadow_reach = self.shadow_reach.max(theme.m3_px(max_reach));
        }
        self.layout(renderer, theme, bounds);
        // A flip armed before this change slides what moved; the shifts it sets are laid out in a second pass.
        if self.flip_apply() {
            self.layout(renderer, theme, bounds);
        }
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
                    self.nodes[i].set_bit(Node::HOVERED, false);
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
                    match &mut n.kind {
                        Kind::Flow { wrap_w, .. }
                        | Kind::LabelledStack {
                            adaptive: Some(wrap_w),
                            ..
                        } => *wrap_w = NOT_PLACED,
                        _ => {}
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
            // Only those and what is above them are measured again, and only what they moved is placed: a flow is placed
            // at the width it has whatever it was measured at, so one that comes out the same height moves nothing.
            for _ in 0..2 {
                if !self.settle_paragraphs() {
                    break;
                }
                let mut cur = Some(self.first_changed_leaf(root));
                while let Some(i) = cur {
                    let before = (self.nodes[i].size, self.nodes[i].base());
                    self.remeasure(i, renderer, theme);
                    if (self.nodes[i].size, self.nodes[i].base()) != before
                        && let Some(p) = self.nodes[i].parent
                    {
                        self.request_quiet(usize::from(p), Flags::PLACE);
                    }
                    cur = if i == root {
                        None
                    } else {
                        self.post_next_changed(i)
                    };
                }
                self.place_dirty(bounds, margin);
                self.place_overlays(bounds, margin);
                #[cfg(any(test, feature = "check-layout"))]
                self.assert_placed_like_a_full_layout(root, bounds, margin);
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
        match self.full_layout_mismatch(root, bounds, margin) {
            None => {}
            Some((i, None)) => panic!("node {i} is still marked as moved with its parent"),
            Some((i, Some(expected))) => assert_eq!(
                self.nodes[i].rect, expected,
                "node {i} ({:?}) is not where a full layout puts it",
                self.nodes[i].kind
            ),
        }
    }

    // Return the first mismatch so negative controls don't require panic unwinding.
    #[cfg(any(test, feature = "check-layout"))]
    fn full_layout_mismatch(
        &self,
        root: usize,
        bounds: Rect,
        margin: u32,
    ) -> Option<(usize, Option<Rect>)> {
        #[cfg(test)]
        let counted = PLACED.with(core::cell::Cell::get);
        let mut full = self.clone();
        full.place_all(root, bounds, margin);
        #[cfg(test)]
        PLACED.with(|c| c.set(counted));
        for i in 0..self.nodes.len() {
            // A root that is hidden is not placed by anything, so it is wherever it was; a full layout puts it on the screen.
            if self.nodes[i].alive() && !(i == root && self.nodes[i].hidden()) {
                if self.nodes[i].own.has(Flags::KEPT) {
                    return Some((i, None));
                }
                if self.nodes[i].rect != full.nodes[i].rect {
                    return Some((i, Some(full.nodes[i].rect)));
                }
            }
        }
        None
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
    /// widest it can be, or the width it was last placed at (`wrap_w`), else the most it can be given
    /// ([`Self::room_above`]); a fit-content one is held to its limit. A wrapping row never stands past the room it
    /// has unless it is asked to be as wide as it can be ([`Intrinsic::MaxContent`]).
    fn wrap_at(&self, n: &Node, wrap_w: u32) -> u32 {
        let pad = self.effective_style(n).pad_w();
        if let Length::Fixed(w) = n.style.width {
            return w.saturating_sub(pad);
        }
        let room = if wrap_w != NOT_PLACED {
            wrap_w
        } else {
            self.room_above(n).saturating_sub(pad)
        };
        match n.style.wrapping() {
            Intrinsic::Auto => room,
            Intrinsic::MinContent => 1,
            Intrinsic::MaxContent => u32::MAX,
            Intrinsic::FitContent => room.min(n.style.bounds(Axis::Row).1.saturating_sub(pad)),
        }
    }

    /// The most width `n` can be given before anything is placed: the screen's, or that of the nearest node above with a
    /// width of its own, less the padding and margins on the way down. In a page of padded columns that is the width it
    /// does get, so it is measured once. In a row, what the boxes beside it with widths of their own take, and the gaps,
    /// come off too (an icon and a text); beside one as wide as its content it gets less, and is measured again.
    fn room_above(&self, n: &Node) -> u32 {
        let [l, _, r, _] = n.style.margins();
        let mut less = l.saturating_add(r);
        let mut above = n.parent;
        while let Some(p) = above {
            let p = &self.nodes[usize::from(p)];
            if matches!(
                p.kind,
                Kind::Stack(Axis::Row, _)
                    | Kind::LabelledStack {
                        axis: Axis::Row,
                        ..
                    }
            ) {
                less = less.saturating_add(self.taken_beside(p));
            }
            let [l, _, r, _] = p.style.margins();
            let pad = self.effective_style(p).pad_w();
            if let Length::Fixed(w) = p.style.width {
                return w.saturating_sub(pad).saturating_sub(less);
            }
            less = less.saturating_add(pad).saturating_add(l).saturating_add(r);
            above = p.parent;
        }
        self.bounds.map_or(u32::MAX, |b| b.w).saturating_sub(less)
    }

    /// What the children of the row `row` with widths of their own take of its width, with their margins, and the gaps
    /// between all of its children: what is left is for the others. (The one that asks has no width of its own, or the
    /// walk up would have stopped at it.)
    fn taken_beside(&self, row: &Node) -> u32 {
        let (mut taken, mut count) = (0u32, 0u32);
        let mut c = row.first;
        while let Some(ci) = c {
            let other = &self.nodes[usize::from(ci)];
            c = other.next;
            if other.skipped() {
                continue;
            }
            count += 1;
            if let Length::Fixed(w) = other.style.width {
                let [l, _, r, _] = other.style.margins();
                taken = taken.saturating_add(w).saturating_add(l).saturating_add(r);
            }
        }
        taken.saturating_add(u32::from(row.style.gap).saturating_mul(count.saturating_sub(1)))
    }

    /// Remembers for every paragraph and flow the width it was placed at, and marks the ones where that changed to be
    /// measured again; true when one changed.
    fn settle_paragraphs(&mut self) -> bool {
        if self.wrapped == 0 {
            return false;
        }
        let mut changed = false;
        for i in 0..self.nodes.len() {
            let n = &self.nodes[i];
            let (Kind::Paragraph { wrap_w: was, .. }
            | Kind::Flow { wrap_w: was, .. }
            | Kind::LabelledStack {
                adaptive: Some(was),
                ..
            }) = n.kind
            else {
                continue;
            };
            if self.column_wrap(i) {
                continue;
            }
            let width = n.rect.w.saturating_sub(self.effective_style(n).pad_w());
            if !n.alive() || was == width {
                continue;
            }
            // Measured at this very width already (the first guess was right, or its width is its own): nothing to do
            // again.
            let same = self.wrap_at(n, was) == self.wrap_at(n, width);
            if let Kind::Paragraph { wrap_w, .. }
            | Kind::Flow { wrap_w, .. }
            | Kind::LabelledStack {
                adaptive: Some(wrap_w),
                ..
            } = &mut self.nodes[i].kind
            {
                *wrap_w = width;
                if !same {
                    if !changed {
                        // What the pass before asked for is done: from here the marks are of what has to be measured again.
                        self.clear_requests(Flags::LAYOUT);
                        self.clear_requests(Flags::PLACE);
                    }
                    changed = true;
                    self.request_quiet(i, Flags::LAYOUT);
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
                } else if sheet == Sheet::Bottom {
                    let s = self.nodes[i].size;
                    let h = s.h.min(bounds.h / 4 * 3);
                    Rect::new(
                        bounds.x,
                        offset(bounds.bottom(), -i64::from(h)),
                        bounds.w,
                        h,
                    )
                } else if matches!(sheet, Sheet::Left | Sheet::Right) {
                    let w = self.nodes[i].size.w.min(bounds.w / 5 * 4);
                    let x = if sheet == Sheet::Left {
                        bounds.x
                    } else {
                        offset(bounds.right(), -i64::from(w))
                    };
                    Rect::new(x, bounds.y, w, bounds.h)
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
        let top = self.effective_style(n).pads()[1];
        match n.kind {
            // The height measured already, less what is around it: no second measuring of the text.
            Kind::Label { .. } => top.saturating_add(share(
                size.h.saturating_sub(self.effective_style(n).pad_h()),
                4,
                5,
            )),
            Kind::Paragraph { role, .. } => {
                top.saturating_add(share(Self::line_metrics(renderer, theme, role).0, 4, 5))
            }
            Kind::Button { .. } => {
                let text = size.h.saturating_sub(theme.pad_sm().saturating_mul(2));
                (size.h / 2).saturating_add(share(text, 3, 10))
            }
            Kind::Stack(_, _)
            | Kind::LabelledStack { .. }
            | Kind::Flow { .. }
            | Kind::Scroll { .. }
            | Kind::Dialog { .. }
            | Kind::Surface { .. } => match self.live(n.first) {
                Some(c) => {
                    let child = &self.nodes[usize::from(c)];
                    top.saturating_add(child.style.margins()[1])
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
        let style = self.effective_style(n);
        let (pad_w, pad_h) = (style.pad_w(), style.pad_h());
        let content = match n.kind {
            Kind::Label { text, role } => {
                renderer.measure_text(text.as_str(), &theme.text_style(role))
            }
            Kind::Button { text, icon, .. } => {
                let t = Self::measure_icon_text(renderer, theme, icon, false, text.as_str()).size();
                if theme.density == crate::Density::Compact
                    && icon.is_some()
                    && text.as_str().is_empty()
                {
                    let side = theme
                        .text
                        .icon
                        .saturating_add(theme.spacing.sm.saturating_mul(2))
                        .max(theme.compact_min_target());
                    Size::new(side, side)
                } else {
                    // In cells a button has brackets and a space inside each.
                    let extra = if theme.cells { 2 } else { 0 };
                    let side = theme
                        .m3
                        .map_or(theme.pad_md(), |m| theme.m3_px(m.size.button_padding));
                    Size::new(
                        t.w.saturating_add(side.saturating_mul(2))
                            .saturating_add(extra)
                            .max(theme.compact_min_target()),
                        t.h.saturating_add(theme.pad_sm().saturating_mul(2))
                            .max(theme.control()),
                    )
                }
            }
            Kind::Paragraph {
                text,
                role,
                wrap_w,
                max_lines,
            } => {
                // Wrapped to the width it was given, its own if that is fixed, else the last one it got, else the
                // screen's.
                let wrap = self.wrap_at(n, wrap_w);
                Self::measure_paragraph(renderer, theme, text.as_str(), role, wrap, max_lines)
            }
            Kind::Flow { wrap_w, cols, .. } => {
                // A grid without a width of its own is as wide as its columns ask, whatever width it is then given: how
                // tall its rows are does not hang on that, and what is above it counts with what it asks for.
                if cols > 0 && !matches!(n.style.width, Length::Fixed(_)) {
                    let most = n.style.bounds(Axis::Row).1;
                    self.flow_size(i, most.saturating_sub(style.pad_w()), true)
                } else {
                    // Wrapped to its own width if that is fixed, else the one it was last placed at, else the screen's.
                    // (The grid that gets here has a width of its own, and its columns share that.)
                    let avail = self.wrap_at(n, wrap_w);
                    self.flow_size(i, avail, false)
                }
            }
            Kind::LabelledStack {
                adaptive: Some(wrap_w),
                ..
            } => self.flow_size(i, self.wrap_at(n, wrap_w), false),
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
            Kind::Stack(_, _)
            | Kind::LabelledStack { .. }
            | Kind::Scroll { .. }
            | Kind::Dialog { .. }
            | Kind::Surface { .. } => {
                let axis = match n.kind {
                    Kind::Stack(axis, _) | Kind::LabelledStack { axis, .. } => axis,
                    Kind::Scroll { x: true, .. } => Axis::Row,
                    _ => Axis::Column,
                };
                let mut all = Extent::default();
                let mut c = n.first;
                while let Some(ci) = c {
                    let child = &self.nodes[usize::from(ci)];
                    c = child.next;
                    // A dialog under this container is out of its flow: it takes no room here.
                    if child.skipped() {
                        continue;
                    }
                    // Children lined up by baseline take what is above it and what is below it, not the tallest of them.
                    let row = axis == Axis::Row;
                    let (_, across) = child.style.autos(row, false);
                    let lined =
                        tsubo::flex::lined(row, child.style.align_in(n.style.align), across);
                    all.add(
                        axis,
                        child.size,
                        child.style.margins(),
                        lined.then(|| child.base()),
                    );
                }
                all.size(axis, u32::from(n.style.gap))
            }
        };
        // (A length under its padding is the padding, here already: a ratio makes the other side from it.)
        let mut w = match n.style.width {
            Length::Fixed(w) => w.max(pad_w),
            _ => content.w.saturating_add(pad_w),
        };
        let mut h = match n.style.height {
            Length::Fixed(h) => h.max(pad_h),
            _ => content.h.saturating_add(pad_h),
        };
        // One side with a length and the other without: the ratio says what the other is.
        match (n.style.width, n.style.height) {
            (Length::Fixed(_), Length::Content) => h = n.style.by_ratio(w, true).unwrap_or(h),
            (Length::Content, Length::Fixed(_)) => w = n.style.by_ratio(h, false).unwrap_or(w),
            _ => {}
        }
        // A box is never smaller than its own padding, whatever length or most it was given (CSS: the content box stops at
        // nothing).
        let held = n.style.clamp(Size::new(w, h));
        Size::new(held.w.max(pad_w), held.h.max(pad_h))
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

    /// The children of flow or grid `i`, for `tsubo`.
    const fn kids(&self, i: usize) -> Kids<'_, N> {
        Kids { tree: self, i }
    }

    /// A column flow stays vertical even without a definite wrapping limit.
    fn column_wrap(&self, i: usize) -> bool {
        matches!(
            self.nodes[i].kind,
            Kind::Flow {
                cols: 0,
                column_wrap: true,
                ..
            }
        )
    }

    /// A percentage is definite only when its ancestor chain supplies a
    /// definite height; a finite maximum or intrinsic rectangle is not one.
    pub(crate) fn column_height_is_definite(&self, mut i: usize) -> bool {
        loop {
            let height = self.nodes[i].style.height;
            if matches!(height, Length::Fixed(_)) {
                return true;
            }
            // The toolkit root is always assigned the supplied viewport bounds,
            // irrespective of its style's requested height.
            let Some(parent) = self.nodes[i].parent else {
                return true;
            };
            if !height.is_percent() {
                return false;
            }
            i = usize::from(parent);
        }
    }

    /// A changed basis can alter descendants without changing their rectangles.
    /// Request placement only for column flows reached through percent heights.
    pub(crate) fn invalidate_percent_height_columns(&mut self, top: usize) {
        let mut cur = self.nodes[top].first.map(usize::from);
        while let Some(i) = cur {
            if self.nodes[i].style.height.is_percent() {
                if self.column_wrap(i) {
                    self.request(i, Flags::PLACE);
                }
                cur = self.nodes[i]
                    .first
                    .map(usize::from)
                    .or_else(|| self.after_subtree(i, top));
            } else {
                cur = self.after_subtree(i, top);
            }
        }
    }

    /// How flow or grid `i` sets its children out, in `tsubo`'s words.
    fn wrap_of(&self, i: usize) -> Wrap {
        let n = &self.nodes[i];
        let st = &n.style;
        let (cols, tracks, max_lines) = match n.kind {
            Kind::Flow {
                cols,
                tracks,
                max_lines,
                ..
            } => (cols, tracks, max_lines),
            _ => (0, [Track::EQUAL; 8], 0),
        };
        #[cfg(feature = "box-model")]
        let (rows, first_row) = (st.rows.size(), st.first_row.size());
        #[cfg(not(feature = "box-model"))]
        let (rows, first_row) = (tsubo::TrackSize::Auto, tsubo::TrackSize::Auto);
        Wrap {
            cols,
            tracks,
            gap: u32::from(st.gap),
            row_gap: st.row_gap_px(),
            rows,
            first_row,
            own_height: st.height != Length::Content,
            dense: self.dense_grid(i),
            max_lines,
        }
    }

    /// The size of flow `i` wrapped at `avail`: the widest line and the height of all lines.
    fn flow_size(&self, i: usize, avail: u32, natural: bool) -> Size {
        if self.column_wrap(i) {
            return self.column_flow_size(i);
        }
        let wrap = self.wrap_of(i);
        let grid = wrap.cols(&self.kids(i), avail, natural, None);
        self.flow_size_in(i, avail, GridView::compact(&grid))
    }

    /// Measure through the same resolved view as placement. The production
    /// walk supplies compact tracks; callers of a future extended walk must
    /// preflight the view and all templates before changing any geometry.
    fn flow_size_in(&self, i: usize, avail: u32, view: GridView<'_>) -> Size {
        self.wrap_of(i).size_in(&self.kids(i), avail, view)
    }

    /// Measures a column flow against its resolved outer block limit.
    #[inline(never)]
    fn column_flow_size(&self, i: usize) -> Size {
        let style = self.effective_style(&self.nodes[i]);
        let (min, max) = style.bounds(Axis::Column);
        let height = tsubo::wrap::column_wrap_limit(style.height, min, max).unwrap_or(u32::MAX);
        let padding = style.pad_h();
        let height = style.clamp(Size::new(0, height.max(padding))).h;
        // A definite cross width is imposed on the container, so only the
        // indefinite-width case contributes to its measured size here.
        let size = self.wrap_of(i).size(
            &ColumnCells::new(&self.kids(i), None)
                .with_height(
                    matches!(style.height, Length::Fixed(_))
                        .then_some(height.saturating_sub(padding)),
                )
                .with_fractional(style.justify_of() == tsubo::Justify::Start),
            height.saturating_sub(padding),
            false,
        );
        Size::new(size.h, size.w)
    }

    /// A child that spans rows was put at the size it asks for; now its last row is known, it reaches down to the bottom of it.
    fn stretch_spanning(
        &mut self,
        i: usize,
        inner: Rect,
        cur: &mut Cursor<u16>,
        lines: LineShifts,
        (grid, row_gap): (&Cols, u32),
    ) {
        while let Some((kid, bottom)) = cur.take_ended() {
            let k = usize::from(kid);
            let (st, r) = (self.nodes[k].style, self.nodes[k].rect);
            let auto = st.autos(true, false).1;
            if (auto.0 || auto.1)
                && let Some(shift) = lines.span_end_shift(grid, bottom, row_gap)
            {
                let bottom = i64::from(inner.y)
                    + i64::from(bottom)
                    + i64::from(shift)
                    + i64::from(self.nodes[k].shift.1);
                let y = tsubo::wrap::grid_span_auto_top(r.y, r.h, bottom, st.margins()[3], auto);
                self.set_rect(k, Rect::new(r.x, y, r.w, r.h));
                continue;
            }
            if across(&st, self.nodes[i].style.align) != CrossAlign::Stretch
                || st.height != Length::Content
            {
                continue;
            }
            let bottom = offset(inner.y, i64::from(bottom) - i64::from(st.margins()[3]));
            let h = (i64::from(bottom) - i64::from(r.y)).max(i64::from(r.h)) as u32;
            self.set_rect(k, Rect::new(r.x, r.y, r.w, h));
        }
    }

    /// A fixed-height column flow, using the shared transposed wrapping cursor.
    #[inline(never)]
    fn place_column_flow(&mut self, i: usize, inner: Rect, st: Style) {
        let wrap = self.wrap_of(i);
        let cross = (!matches!(st.width, Length::Content)).then_some(inner.w);
        let height = self.column_height_is_definite(i).then_some(inner.h);
        let (grid, lines) = {
            let kids = self.kids(i);
            let columns = ColumnCells::new(&kids, cross)
                .with_height(height)
                .with_fractional(st.justify_of() == tsubo::Justify::Start);
            let grid = wrap.cols(&columns, inner.h, false, None);
            let lines = wrap.shifts(&columns, (inner.h, inner.w), &grid, st.content_align());
            (grid, lines)
        };
        let reverse_cross = matches!(
            self.nodes[i].kind,
            Kind::Flow {
                wrap_reverse: true,
                ..
            }
        );
        let mut cur = Cursor::new();
        let mut flow = None;
        let mut flow_row = 0;
        loop {
            let kids = self.kids(i);
            let columns = ColumnCells::new(&kids, cross)
                .with_height(height)
                .with_fractional(st.justify_of() == tsubo::Justify::Start);
            let Some(slot) = wrap.next(&columns, inner.h, &grid, &mut cur) else {
                break;
            };
            let ci = usize::from(slot.id);
            let n = &self.nodes[ci];
            let (size, style) = (n.size, n.style);
            let cell = columns.cell(slot.id);
            let cross_width = cell.size.h;
            let [ml, mt, mr, mb] = style.margins();
            let (height, y) = if st.justify_of() == tsubo::Justify::Start && !cur.flexible() {
                (
                    if cur.zero_fill() {
                        0
                    } else if cur.fractional()
                        && style.height.is_percent()
                        && slot.x.saturating_add(slot.w) < u32::MAX
                    {
                        slot.w.saturating_sub(mt).saturating_sub(mb)
                    } else {
                        cell.size.w
                    },
                    i64::from(slot.x.saturating_add(mt)),
                )
            } else {
                let line = Line {
                    axis: Axis::Column,
                    main: inner.h,
                    cross: slot.line_h,
                    gap: wrap.gap,
                    justify: st.justify_of(),
                    safe: false,
                    scrolls: false,
                };
                if cur.lines() != flow_row {
                    flow = None;
                    flow_row = cur.lines();
                }
                let run = flow.get_or_insert_with(|| {
                    wrap.flow_run(&columns, slot.id, cur.remaining() + 1, &line)
                });
                let placed = run.place(&columns.flow_child(slot.id, &columns.cell(slot.id), &line));
                (placed.main, placed.at)
            };
            let fixed = if matches!(style.width, Length::Fixed(_)) {
                Some(size.w)
            } else if style.width.is_percent() && cross.is_some() {
                Some(cross_width)
            } else {
                None
            };
            let (width, dx) = tsubo::wrap::in_line(
                across(&style, st.align),
                fixed,
                cross_width,
                slot.line_h,
                ml.saturating_add(mr),
            );
            let x = slot
                .y
                .saturating_add(lines.shift(cur.lines().saturating_sub(1)))
                .saturating_add(if reverse_cross { mr } else { ml })
                .saturating_add(dx);
            let x = tsubo::tree::reverse_cross(reverse_cross, inner.w, i64::from(x), width);
            let (sx, sy) = n.shift;
            let rect = Rect::new(offset(inner.x, x), offset(inner.y, y), width, height);
            self.put_child(ci, rect.translate(i32::from(sx), i32::from(sy)));
        }
        let mut left = cur.left_out();
        while let Some(id) = left {
            let ci = usize::from(id);
            self.put_child(ci, Rect::new(inner.x, inner.y, 0, 0));
            left = self.nodes[ci].next;
        }
    }

    /// Puts the children of a flow inside it, line by line.
    fn place_flow(&mut self, i: usize) {
        let st = self.effective_style(&self.nodes[i]);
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
        if self.column_wrap(i) {
            self.place_column_flow(i, inner, st);
            return;
        }
        let wrap = self.wrap_of(i);
        let kids = self.kids(i);
        // Auto rows share the room left over only when `align-content` is the default; any other value keeps them as
        // tall as they are and moves them.
        let room = (st.content_align() == tsubo::Justify::Start).then_some(inner.h);
        let grid = wrap.cols(&kids, inner.w, false, room);
        self.place_flow_in(i, &grid, GridView::compact(&grid));
    }

    /// Place through the same borrowed-track cursor as the generic walk. The compact view is the production path;
    /// the borrowed view is tested here, but a full toolkit extended-template entry point also needs preflight,
    /// measurement and dirty-walk integration before it can be exposed.
    fn place_flow_in(&mut self, i: usize, grid: &Cols, view: GridView<'_>) {
        let st = self.effective_style(&self.nodes[i]);
        let inner = st.inner(self.nodes[i].rect);
        let wrap = self.wrap_of(i);
        let lines = wrap.shifts_in(&self.kids(i), (inner.w, inner.h), view, st.content_align());
        // Reverse affects wrapping rows, not grids; RTL and reverse cancel as for a row.
        let flip = self.rtl != (grid.count() == 0 && st.is_reverse());
        let reverse_cross = grid.count() == 0
            && matches!(
                self.nodes[i].kind,
                Kind::Flow {
                    wrap_reverse: true,
                    ..
                }
            );
        let mut cur = Cursor::new();
        let mut flow = None;
        let mut flow_row = 0;
        loop {
            let next = wrap.next_in(&self.kids(i), inner.w, view, &mut cur);
            self.stretch_spanning(i, inner, &mut cur, lines, (grid, wrap.row_gap));
            let Some(Slot {
                id,
                x,
                y,
                line_h,
                w,
            }) = next
            else {
                break;
            };
            let ci = usize::from(id);
            let y = y.saturating_add(lines.shift(cur.lines().saturating_sub(1)));
            let n = &self.nodes[ci];
            let (s, style) = (n.size, n.style);
            let [ml, mt, mr, mb] = style.margins();
            // Along the line, margins are of the near and far side: a mirrored row measures from the right.
            let m = if flip { mr } else { ml };
            let (m2w, m2h) = (ml.saturating_add(mr), mt.saturating_add(mb));
            let (bw, x) = if grid.count() > 0 {
                let (bw, dx) = Self::in_cell(&style, &st, s.w, (w, m2w), self.rtl);
                (bw, i64::from(x) + i64::from(m) + dx)
            } else if st.justify_of() == tsubo::Justify::Start && !cur.flexible() {
                (s.w, i64::from(x) + i64::from(m))
            } else {
                let line = Line {
                    axis: Axis::Row,
                    main: inner.w,
                    cross: line_h,
                    gap: wrap.gap,
                    justify: st.justify_of(),
                    safe: false,
                    scrolls: false,
                };
                let kids = self.kids(i);
                if cur.lines() != flow_row {
                    flow = None;
                    flow_row = cur.lines();
                }
                let run = flow
                    .get_or_insert_with(|| wrap.flow_run(&kids, id, cur.remaining() + 1, &line));
                let placed = run.place(&kids.flow_child(id, &kids.cell(id), &line));
                (placed.main, placed.at)
            };
            let explicit_span =
                if grid.count() > 0 && style.rspan_of() > 1 && cur.tracked_grid_span() {
                    view.explicit_row_span(
                        cur.lines().saturating_sub(1),
                        style.rspan_of(),
                        wrap.row_gap,
                    )
                } else {
                    None
                };
            let cross_span = explicit_span.unwrap_or(line_h);
            let fixed = match style.height {
                Length::Fixed(f) => Some(f),
                height @ (Length::Percent(_) | Length::PercentBasisPoints(_))
                    if grid.count() > 0 && (style.rspan_of() == 1 || explicit_span.is_some()) =>
                {
                    #[cfg(feature = "box-model")]
                    let resolved = style.with_bounds_in((None, Some(cross_span)));
                    #[cfg(not(feature = "box-model"))]
                    let resolved = style;
                    tsubo::wrap::grid_percent_height(
                        height,
                        cross_span,
                        resolved.bounds(Axis::Column),
                        style.pad_h(),
                    )
                }
                _ => None,
            };
            let align = across(&style, st.align);
            let auto = style.autos(true, false).1;
            let span_auto = grid.count() > 0
                && style.rspan_of() > 1
                && cur.tracked_grid_span()
                && (auto.0 || auto.1)
                && lines.span_start_safe(
                    grid,
                    cur.lines().saturating_sub(1),
                    style.rspan_of(),
                    wrap.row_gap,
                );
            let (h, dy) = if span_auto {
                tsubo::wrap::in_line(CrossAlign::Start, fixed, s.h, cross_span, m2h)
            } else if grid.count() > 0 && style.rspan_of() == 1 {
                tsubo::wrap::grid_block_with_auto(
                    align,
                    fixed,
                    s.h,
                    cross_span,
                    m2h,
                    style.autos(true, false).1,
                )
            } else {
                tsubo::wrap::in_line(align, fixed, s.h, cross_span, m2h)
            };
            let (sx, sy) = self.nodes[ci].shift;
            let left = if flip {
                offset(inner.right(), -(x + i64::from(bw)))
            } else {
                offset(inner.x, x)
            };
            let near_margin = if reverse_cross { mb } else { mt };
            let at = if reverse_cross {
                i64::from(y.saturating_add(near_margin).saturating_add(dy))
            } else {
                i64::from(y) + i64::from(near_margin) + i64::from(dy)
            };
            let cross = tsubo::tree::reverse_cross(reverse_cross, inner.h, at, h);
            let rect = Rect::new(left, offset(inner.y, cross), bw, h);
            self.put_child(ci, rect.translate(i32::from(sx), i32::from(sy)));
        }
        // The lines a clamp cut off have no room: their children are given none.
        let mut left = cur.left_out();
        while let Some(id) = left {
            let ci = usize::from(id);
            self.put_child(ci, Rect::new(inner.x, inner.y, 0, 0));
            left = self.nodes[ci].next;
        }
    }

    /// How wide a child of a grid is in its cell and how far from the start of the cell it begins. A child with a width of its
    /// own (fixed, or a percent) keeps it, and one without fills the cell, as in CSS. With the box model `justify-self` (or the
    /// grid's `justify-items`) changes that: `Start`, `Center` and `End` give any child its own width at that place in the cell.
    /// `own` is the width the child asks for; `area` is the width of the cell with the margins of the child, and `margins` both of
    /// them. A percent is a share of the cell, as in CSS.
    fn in_cell(
        child: &Style,
        grid: &Style,
        own: u32,
        (area, margins): (u32, u32),
        rtl: bool,
    ) -> (u32, i64) {
        let (explicit, sized, own) = match child.width {
            Length::Fixed(_) => (true, true, own),
            p @ (Length::Percent(_) | Length::PercentBasisPoints(_)) => {
                (true, true, p.percent_of(area).unwrap_or(0))
            }
            _ if child.wrapping() != Intrinsic::Auto => (false, true, own),
            _ => (false, false, own),
        };
        let auto = child.autos(true, rtl).0;
        let place = Self::cell_place(child, grid);
        if explicit {
            tsubo::tree::grid_explicit_cell_with_auto(place, own, area, margins, auto)
        } else {
            let (w, dx) = tsubo::tree::grid_cell_with_auto(place, sized, own, area, margins, auto);
            (w, i64::from(dx))
        }
    }

    /// Where a child of `grid` sits in its cell: its own `justify-self`, else the grid's `justify-items`.
    #[cfg(feature = "box-model")]
    fn cell_place(child: &Style, grid: &Style) -> SelfAlign {
        match child.justify_self_of() {
            SelfAlign::Auto => grid.justify_items_of(),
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
        if matches!(
            self.nodes[i].kind,
            Kind::Flow { .. }
                | Kind::LabelledStack {
                    adaptive: Some(_),
                    ..
                }
        ) {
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
        if !matches!(
            self.nodes[i].kind,
            Kind::Stack(_, _)
                | Kind::LabelledStack { .. }
                | Kind::Scroll { .. }
                | Kind::Dialog { .. }
                | Kind::Surface { .. }
                | Kind::Flow { .. }
        ) {
            return;
        }
        let area = self
            .effective_style(&self.nodes[i])
            .inner(self.nodes[i].rect);
        let mut c = self.nodes[i].first;
        while let Some(ci) = c {
            let ci = usize::from(ci);
            c = self.nodes[ci].next;
            let n = &self.nodes[ci];
            if !n.style.pinned() || n.hidden() || n.kind.out_of_flow() {
                continue;
            }
            let (st, size, (sx, sy)) = (n.style, n.size, n.shift);
            #[cfg(feature = "box-model")]
            let st = st.with_bounds_in((Some(area.w), Some(area.h)));
            let at = (i32::from(st.at.0), i32::from(st.at.1));
            let held = st.clamp(tsubo::pin::size(
                st.pin,
                st.width,
                st.height,
                size,
                Size::new(area.w, area.h),
                at,
            ));
            let at = tsubo::pin::rect(st.pin, at, area, held);
            self.set_rect(ci, at.translate(i32::from(sx), i32::from(sy)));
        }
    }

    /// Puts the children of a stack, a scroll area, a dialog or a surface inside it, along its direction.
    fn place_in_flow(&mut self, i: usize) {
        let (axis, scrolls) = match self.nodes[i].kind {
            Kind::Stack(axis, _) | Kind::LabelledStack { axis, .. } => (axis, false),
            Kind::Scroll { x, .. } => (if x { Axis::Row } else { Axis::Column }, true),
            Kind::Dialog { .. } | Kind::Surface { .. } => (Axis::Column, false),
            _ => return,
        };
        let st = self.effective_style(&self.nodes[i]);
        let inner = st.inner(self.nodes[i].rect);
        let (main_total, cross_total) = match axis {
            Axis::Column => (inner.h, inner.w),
            Axis::Row => (inner.w, inner.h),
        };
        let room_main = if scrolls { None } else { Some(main_total) };
        let row = axis == Axis::Row;
        // The flow runs from the right (a row, right to left) or from the bottom (a column, reversed): its positions are mirrored.
        // Reversed and right to left together are the usual way again.
        let reversed = st.is_reverse() && !scrolls;
        // (A row that scrolls is left to right.)
        let flip = if row {
            (self.rtl && !scrolls) != reversed
        } else {
            reversed
        };
        let line = Line {
            axis,
            main: main_total,
            cross: cross_total,
            gap: u32::from(st.gap),
            justify: st.justify_of(),
            safe: st.is_safe(),
            scrolls,
        };
        // In one look at the children: how much the fixed and content-sized ones take, how many shares there are, how many auto
        // margins along the flow will take what `justify` would have spread, and, along a row, where the lowest first line of text
        // is among the children that are aligned by their baseline (they hang from it).
        // What the first children ask is kept, so that a short line (most are) reads each child once and not again to place it.
        let mut sums = Sums::default();
        let mut kept = [None::<Child>; KEPT];
        let mut count = 0;
        let mut needs_final_baseline = false;
        let mut baseline_ownership_known = true;
        let request = |tree: &Self, ci: usize| {
            let node = &tree.nodes[ci];
            let style = tree.effective_style(node);
            let mut child = Self::flex_child(node, style, &line, st.align, flip, room_main);
            if axis == Axis::Column
                && style.width == Length::Content
                && !style.is_dense()
                && matches!(node.kind, Kind::Flow { cols: 1.., .. })
            {
                let min = tree
                    .wrap_of(ci)
                    .minimum_grid_width(&tree.kids(ci))
                    .saturating_add(style.pad_w());
                let (lo, hi) = child.cross_bounds;
                child.cross_bounds = (lo.max(min.min(hi)), hi);
            }
            child
        };
        let mut c = self.nodes[i].first;
        while let Some(ci) = c {
            let child = &self.nodes[usize::from(ci)];
            if !child.skipped() {
                let asks = request(self, usize::from(ci));
                // An intrinsic cross size was measured before flexing; defer that separate measurement problem.
                if !scrolls
                    && matches!(st.height, Length::Fixed(_))
                    && asks.needs_final_baseline(axis)
                {
                    needs_final_baseline = true;
                    // `flex_child` represents an explicit baseline equal to measured height as `None` too. Only a spacer is
                    // unambiguously synthetic here; a text or container baseline may happen to equal that same height.
                    baseline_ownership_known &= matches!(child.kind, Kind::Spacer);
                }
                sums.add(&line, &asks);
                if let Some(slot) = kept.get_mut(count) {
                    *slot = Some(asks);
                }
                count += 1;
            }
            c = child.next;
        }
        // A scroll container: how tall the content is, and where the window onto it starts.
        let mut start: i64 = 0;
        if scrolls {
            let content = sums.content(&line);
            let max = content.saturating_sub(main_total);
            if let Kind::Scroll {
                offset,
                content: c,
                over,
                ..
            } = &mut self.nodes[i].kind
            {
                *offset = (*offset).clamp(0, i32::try_from(max).unwrap_or(i32::MAX));
                *c = content;
                let reach = i32::try_from(main_total).unwrap_or(i32::MAX);
                *over = (*over).clamp(-reach, reach);
                start = -(i64::from(*offset) + i64::from(*over));
            }
        }
        let mut run = if count <= KEPT {
            let each = |f: &mut dyn FnMut(&Item)| {
                for child in kept.iter().flatten() {
                    f(&child.item);
                }
            };
            line.run(&sums, &each, start)
        } else {
            let first = self.nodes[i].first;
            let nodes = &self.nodes;
            let each = |f: &mut dyn FnMut(&Item)| {
                let mut c = first;
                while let Some(ci) = c {
                    let child = &nodes[usize::from(ci)];
                    if !child.skipped() {
                        let (style, size) = Self::resolve_percent(
                            child,
                            self.effective_style(child),
                            axis,
                            room_main,
                            cross_total,
                        );
                        f(&Self::flex_item(axis, &style, size));
                    }
                    c = child.next;
                }
            };
            line.run(&sums, &each, start)
        };
        if needs_final_baseline && baseline_ownership_known {
            let each_child = |f: &mut dyn FnMut(&Child)| {
                if count <= KEPT {
                    for child in kept.iter().flatten() {
                        f(child);
                    }
                } else {
                    let mut c = self.nodes[i].first;
                    while let Some(ci) = c {
                        let child = &self.nodes[usize::from(ci)];
                        if !child.skipped() {
                            f(&request(self, usize::from(ci)));
                        }
                        c = child.next;
                    }
                }
            };
            run.resolve_final_baselines(&each_child);
        }
        let mut at = 0;
        let mut c = self.nodes[i].first;
        while let Some(ci) = c {
            let ci = usize::from(ci);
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
            let child = match kept.get(at).copied().flatten() {
                Some(child) if count <= KEPT => child,
                _ => request(self, ci),
            };
            at += 1;
            let rect = run.place(&child).rect(inner, axis, flip);
            let (sx, sy) = self.nodes[ci].shift;
            self.put_child(ci, rect.translate(i32::from(sx), i32::from(sy)));
            c = next;
        }
    }
}

impl<const N: usize> Tree<N> {
    /// A child's style and size with its percent lengths turned into pixels of the room in its parent (`main` is `None` where the
    /// parent has no room along its direction to measure against).
    #[inline(always)]
    fn resolve_percent(
        child: &Node,
        style: Style,
        axis: Axis,
        main: Option<u32>,
        cross: u32,
    ) -> (Style, Size) {
        // Most children have no percent: they are what they are.
        if !child.style.width.is_percent()
            && !child.style.height.is_percent()
            && !child.style.has_percent_bounds()
        {
            return (style, child.size);
        }
        Self::resolve_percent_of(child, style, axis, main, cross)
    }

    /// [`resolve_percent`](Self::resolve_percent) for a child that has a percent.
    #[inline(never)]
    fn resolve_percent_of(
        child: &Node,
        style: Style,
        axis: Axis,
        main: Option<u32>,
        cross: u32,
    ) -> (Style, Size) {
        let (mut st, mut size) = (style, child.size);
        // Never under its padding, as a box with a width of its own is not: else it is counted narrower than it is placed.
        let part = |len: Length, total: Option<u32>, own: u32, pad: u32| match (len, total) {
            (p @ (Length::Percent(_) | Length::PercentBasisPoints(_)), Some(t)) => {
                let px = p.percent_of(t).unwrap_or(0).max(pad);
                (Length::Fixed(px), px)
            }
            (Length::Percent(_) | Length::PercentBasisPoints(_), None) => (Length::Content, own),
            (other, _) => (other, own),
        };
        let (wt, ht) = match axis {
            Axis::Row => (main, Some(cross)),
            Axis::Column => (Some(cross), main),
        };
        (st.width, size.w) = part(st.width, wt, size.w, st.pad_w());
        (st.height, size.h) = part(st.height, ht, size.h, st.pad_h());
        #[cfg(feature = "box-model")]
        {
            st = st.with_bounds_in((wt, ht));
        }
        (st, size)
    }

    /// What the child `child` asks for along `axis`, for the solver in `tsubo`.
    fn flex_item(axis: Axis, style: &Style, size: Size) -> Item {
        let (lo, hi) = style.bounds(axis);
        // A child that asks to keep what its content needs holds that much, as the least (a fixed length is its own content).
        let lo = if style.floors_at_content() && !matches!(main_len(axis, style), Length::Fixed(_))
        {
            lo.max(main_of(axis, size).min(hi))
        } else {
            lo
        };
        // A box is never smaller than its own padding (CSS: the sizes a flex container works with are those of the content box,
        // which stops at nothing): a fill starts from at least that, nothing is squeezed under it, and what gives way is weighed
        // without it.
        let pad = match axis {
            Axis::Row => style.pad_w(),
            Axis::Column => style.pad_h(),
        };
        Item {
            fill: match main_len(axis, style) {
                Length::Fill(w) => Some(weight(w)),
                _ => None,
            },
            natural: main_of(axis, size),
            lo: lo.max(pad),
            hi: hi.max(pad),
            basis: style.basis_of().max(pad),
            shrink: style.shrink_of(),
            rigid: pad,
        }
    }

    /// What `child` asks of the line `line` it sits in, for `tsubo` to place it: `align` is how the container lines its children
    /// up, `flip` whether the line runs from its far end, `room_main` the room along it (none where it scrolls).
    #[inline(always)]
    fn flex_child(
        child: &Node,
        style: Style,
        line: &Line,
        align: CrossAlign,
        flip: bool,
        room_main: Option<u32>,
    ) -> Child {
        let axis = line.axis;
        let row = axis == Axis::Row;
        let (style, size) = Self::resolve_percent(child, style, axis, room_main, line.cross);
        let mut item = Self::flex_item(axis, &style, size);
        // In a scroll container a fill is its natural size.
        if line.scrolls {
            item.fill = None;
        }
        let (auto_main, auto_cross) = style.autos(row, flip);
        let (main_margin, cross_margin) = style.margins_in(row, flip);
        let (pad_main, pad_cross) = match axis {
            Axis::Row => (style.pad_w(), style.pad_h()),
            Axis::Column => (style.pad_h(), style.pad_w()),
        };
        // A label's text is drawn from its left edge, so stretching it across a column changes nothing that is
        // seen: it keeps its text width, which is also all that needs redrawing when the text changes.
        // (A child that is as wide as its text, by its own say, is not stretched either.)
        let text_in_column = !row
            && (matches!(child.kind, Kind::Label { .. }) || style.wrapping() != Intrinsic::Auto);
        Child {
            item,
            main_margin,
            cross_margin,
            auto_main,
            auto_cross,
            align: style.align_in(align),
            cross: match cross_len(axis, &style) {
                Length::Fill(_) => Cross::Fill,
                Length::Fixed(f) => Cross::Fixed(f),
                Length::Percent(_) | Length::PercentBasisPoints(_) => Cross::Natural,
                Length::Content => Cross::Content {
                    stretches: !text_in_column,
                    // Not wrapped at all (`max-content`), it overflows its container as CSS does, rather than being cut to it.
                    uncut: !row && style.wrapping() == Intrinsic::MaxContent,
                },
            },
            cross_natural: cross_of(axis, size),
            ratio: style.ratio_of(),
            main_bounds: over_padding(style.bounds(axis), pad_main),
            cross_bounds: over_padding(
                style.bounds(match axis {
                    Axis::Row => Axis::Column,
                    Axis::Column => Axis::Row,
                }),
                pad_cross,
            ),
            baseline: (child.base() != child.size.h).then(|| child.base()),
            stick: if !style.is_sticky() {
                Stick::No
            } else if style.sticks_to_bottom() {
                Stick::End
            } else {
                Stick::Start
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ButtonVariant, Surface, TextRole};
    #[cfg(feature = "box-model")]
    use crate::tree::Justify;
    use fusuma_render::Renderer;
    use sumie::Rgba;
    #[cfg(feature = "box-model")]
    use tsubo::Track;

    type Screen = Rgba;

    fn screen() -> Screen {
        sumie::new(8, 8).unwrap()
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

    // A small independent adapter exercises the generic tree walk, rather than a second call to the toolkit walk.
    #[cfg(feature = "box-model")]
    struct PlainGrid {
        styles: [tsubo::tree::Style; 5],
        measured: [Size; 5],
        rects: [Rect; 5],
    }

    #[cfg(feature = "box-model")]
    impl tsubo::tree::Nodes for PlainGrid {
        type Id = usize;
        fn style(&self, id: usize) -> tsubo::tree::Style {
            self.styles[id]
        }
        fn parent(&self, id: usize) -> Option<usize> {
            match id {
                0 => None,
                1 => Some(0),
                _ => Some(1),
            }
        }
        fn first_child(&self, id: usize) -> Option<usize> {
            match id {
                0 => Some(1),
                1 => Some(2),
                _ => None,
            }
        }
        fn next_sibling(&self, id: usize) -> Option<usize> {
            match id {
                2 | 3 => Some(id + 1),
                _ => None,
            }
        }
        fn measured(&self, id: usize) -> Size {
            self.measured[id]
        }
        fn set_measured(&mut self, id: usize, size: Size) {
            self.measured[id] = size;
        }
        fn rect(&self, id: usize) -> Rect {
            self.rects[id]
        }
        fn set_rect(&mut self, id: usize, rect: Rect) {
            self.rects[id] = rect;
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn borrowed_track_placement_matches_generic_nested_grid_and_rejects_short_view() {
        use tsubo::extended_grid::{Scratch, Track as ExtendedTrack};
        use tsubo::tree::{
            ExtendedTemplate, ExtendedTracks, ExtendedWorkspace, layout_extended_many,
        };
        let bounds = Rect::new(0, 0, 240, 300);
        let mut t = Tree::<8>::new();
        let root = t.column(None, fixed(240, 300)).unwrap();
        let g = t.grid(Some(root), 2, fixed(240, 300).gap(8)).unwrap();
        let a = t
            .spacer(
                Some(g),
                Style::new()
                    .height(Length::Percent(50))
                    .row_span(2)
                    .align_self(SelfAlign::Center),
            )
            .unwrap();
        let b = t.spacer(Some(g), fixed(12, 20)).unwrap();
        let c = t.spacer(Some(g), fixed(10, 10)).unwrap();
        t.update(&screen(), &THEME, bounds);

        let mut plain = PlainGrid {
            styles: [tsubo::tree::Style::DEFAULT; 5],
            measured: [Size::new(0, 0); 5],
            rects: [Rect::new(0, 0, 0, 0); 5],
        };
        plain.styles[0].width = Length::Fixed(240);
        plain.styles[0].height = Length::Fixed(300);
        plain.styles[1].width = Length::Fixed(240);
        plain.styles[1].height = Length::Fixed(300);
        plain.styles[1].wrap = true;
        plain.styles[1].cols = 2;
        plain.styles[1].gap = 8;
        plain.styles[2].height = Length::Percent(50);
        plain.styles[2].row_span = 2;
        plain.styles[2].align_self = SelfAlign::Center;
        plain.styles[3].width = Length::Fixed(12);
        plain.styles[3].height = Length::Fixed(20);
        plain.styles[4].width = Length::Fixed(10);
        plain.styles[4].height = Length::Fixed(10);
        let columns = [ExtendedTrack::Fixed(80), ExtendedTrack::Fixed(120)];
        let rows = [ExtendedTrack::Fixed(40), ExtendedTrack::Fixed(180)];
        let templates = [ExtendedTemplate {
            node: 1,
            tracks: ExtendedTracks {
                columns: &columns,
                rows: &rows,
            },
        }];
        let mut output = [0; 4];
        let mut scratch = [Scratch::default(); 4];
        layout_extended_many(
            &mut plain,
            0,
            bounds,
            &templates,
            ExtendedWorkspace {
                output: &mut output,
                scratch: &mut scratch,
            },
        )
        .unwrap();
        assert_eq!(output, [80, 120, 40, 180]);

        let i = t.slot(g).unwrap();
        let wrap = t.wrap_of(i);
        let st = t.effective_style(&t.nodes[i]);
        let inner = st.inner(t.nodes[i].rect);
        let grid = wrap.cols(&t.kids(i), inner.w, false, Some(inner.h));
        let before = [rect(&t, a), rect(&t, b), rect(&t, c)];
        assert!(GridView::borrowed(&grid, &output[..1]).is_err());
        assert_eq!([rect(&t, a), rect(&t, b), rect(&t, c)], before);
        let view = GridView::borrowed(&grid, &output[..2])
            .unwrap()
            .with_rows(&output[2..]);
        t.place_flow_in(i, &grid, view);
        assert_eq!(
            [
                rect(&t, root),
                rect(&t, g),
                rect(&t, a),
                rect(&t, b),
                rect(&t, c)
            ],
            plain.rects
        );
        assert_eq!(rect(&t, a), Rect::new(0, 57, 80, 114));
    }

    #[test]
    fn borrowed_track_placement_uses_all_twelve_columns_and_independent_rows() {
        let mut t = Tree::<20>::new();
        let root = t.grid(None, 12, fixed(200, 80).gap(2)).unwrap();
        let kids: std::vec::Vec<_> = (0..13)
            .map(|_| {
                t.spacer(Some(root), Style::new().height(Length::Fixed(6)))
                    .unwrap()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 80));
        let i = t.slot(root).unwrap();
        let wrap = t.wrap_of(i);
        let st = t.effective_style(&t.nodes[i]);
        let inner = st.inner(t.nodes[i].rect);
        let grid = wrap.cols(&t.kids(i), inner.w, false, Some(inner.h));
        let widths = [10; 12];
        let heights = [20, 30];
        let measured_grid = wrap.cols(&t.kids(i), inner.w, false, None);
        assert_eq!(
            t.flow_size(i, inner.w, false),
            wrap.size(&t.kids(i), inner.w, false)
        );
        assert_eq!(
            t.flow_size_in(i, inner.w, GridView::compact(&measured_grid)),
            wrap.size(&t.kids(i), inner.w, false)
        );
        let before = rect(&t, kids[0]);
        assert!(GridView::borrowed(&grid, &widths[..11]).is_err());
        assert_eq!(rect(&t, kids[0]), before);
        let view = GridView::borrowed(&grid, &widths)
            .unwrap()
            .with_rows(&heights);
        assert_eq!(t.flow_size_in(i, inner.w, view), Size::new(142, 52));
        assert_eq!(rect(&t, kids[0]), before);
        t.place_flow_in(i, &grid, view);
        assert_eq!(rect(&t, kids[0]), Rect::new(0, 0, 10, 6));
        assert_eq!(rect(&t, kids[11]), Rect::new(132, 0, 10, 6));
        assert_eq!(rect(&t, kids[12]), Rect::new(0, 22, 10, 6));
    }

    #[test]
    fn regression_movement_rejects_each_saturated_edge_before_and_after() {
        let lo = i32::MIN;
        let hi = i32::MAX;
        let moved = Tree::<1>::moved;
        assert_eq!(
            moved(Rect::new(10, -20, 7, 9), 3, 5),
            Some(Rect::new(13, -15, 7, 9))
        );
        for (r, dx, dy) in [
            (Rect::new(lo, 10, 1, 1), 1, 0),
            (Rect::new(10, lo, 1, 1), 0, 1),
            (Rect::new(lo + 1, 10, 1, 1), -1, 0),
            (Rect::new(10, lo + 1, 1, 1), 0, -1),
            (Rect::new(hi - 5, 10, 5, 1), -1, 0),
            (Rect::new(10, hi - 5, 1, 5), 0, -1),
            (Rect::new(hi - 6, 10, 5, 1), 1, 0),
            (Rect::new(10, hi - 6, 1, 5), 0, 1),
            (Rect::new(1, 10, 1, 1), hi, 0),
            (Rect::new(10, 1, 1, 1), 0, hi),
        ] {
            assert_eq!(moved(r, dx, dy), None, "{r:?} by {dx},{dy}");
        }
        assert_eq!(
            moved(Rect::new(hi - 7, 10, 5, 1), 1, 0),
            Some(Rect::new(hi - 6, 10, 5, 1))
        );
        assert_eq!(
            moved(Rect::new(lo + 2, 10, 1, 1), -1, 0),
            Some(Rect::new(lo + 1, 10, 1, 1))
        );
    }

    #[test]
    fn regression_move_under_skips_hidden_and_overlay_descendants() {
        let mut tree = Tree::<16>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let hidden = tree.column(Some(root), Style::new()).unwrap();
        let hidden_child = tree.spacer(Some(hidden), Style::new()).unwrap();
        let overlay = tree.dialog(Some(root), Style::new()).unwrap();
        let overlay_child = tree.spacer(Some(overlay), Style::new()).unwrap();
        let visible = tree.spacer(Some(root), Style::new()).unwrap();
        tree.set_hidden(hidden, true);
        let slot = |tree: &Tree<16>, id| tree.slot(id).unwrap();
        for id in [hidden, visible] {
            let index = slot(&tree, id);
            tree.nodes[index].rect = Rect::new(10, 20, 1, 1);
        }
        for id in [overlay, hidden_child, overlay_child] {
            let index = slot(&tree, id);
            tree.nodes[index].rect = Rect::new(i32::MIN, 0, 1, 1);
        }
        let root_slot = slot(&tree, root);
        assert!(tree.can_move_under(root_slot, 3, 5));
        // Descendants that could move still remain at their old coordinates.
        for id in [overlay, hidden_child, overlay_child] {
            let index = slot(&tree, id);
            tree.nodes[index].rect = Rect::new(30, 40, 1, 1);
        }
        tree.move_under(root_slot, 3, 5);
        assert_eq!(rect(&tree, hidden), Rect::new(13, 25, 1, 1));
        assert_eq!(rect(&tree, visible), Rect::new(13, 25, 1, 1));
        assert_eq!(rect(&tree, overlay), Rect::new(30, 40, 1, 1));
        for id in [hidden_child, overlay_child] {
            assert_eq!(rect(&tree, id), Rect::new(30, 40, 1, 1));
        }
        let index = slot(&tree, hidden);
        tree.nodes[index].rect = Rect::new(i32::MIN, 0, 1, 1);
        assert!(!tree.can_move_under(root_slot, 3, 5));
    }

    #[test]
    fn regression_dirty_subtrees_are_never_moved_as_unchanged() {
        for (own, sub) in [
            (0, 0),
            (Flags::PLACE, 0),
            (Flags::LAYOUT, 0),
            (0, Flags::PLACE),
            (0, Flags::LAYOUT),
        ] {
            let mut tree = Tree::<8>::new();
            let root = tree.column(None, Style::new()).unwrap();
            let group = tree.column(Some(root), Style::new()).unwrap();
            let child = tree.spacer(Some(group), Style::new()).unwrap();
            let group_slot = tree.slot(group).unwrap();
            let child_slot = tree.slot(child).unwrap();
            tree.nodes[group_slot].rect = Rect::new(0, 0, 10, 10);
            tree.nodes[child_slot].rect = Rect::new(2, 2, 2, 2);
            tree.nodes[group_slot].own = Flags::default();
            tree.nodes[group_slot].sub = Flags::default();
            tree.nodes[group_slot].own.insert(own);
            tree.nodes[group_slot].sub.insert(sub);
            tree.reuse = true;
            tree.put_child(group_slot, Rect::new(5, 0, 10, 10));
            let clean = own == 0 && sub == 0;
            assert_eq!(
                rect(&tree, child).x,
                if clean { 7 } else { 2 },
                "own={own}, sub={sub}"
            );
            assert_eq!(tree.nodes[group_slot].own.has(Flags::KEPT), clean);
        }
    }

    #[test]
    fn regression_move_under_refuses_an_open_anchored_menu() {
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let anchor = tree.spacer(Some(root), Style::new()).unwrap();
        let menu = tree.menu(Some(root), Style::new()).unwrap();
        tree.open_menu(menu, anchor);
        let root = tree.slot(root).unwrap();
        assert!(!tree.can_move_under(root, 1, 1));
    }

    #[cfg(not(feature = "box-model"))]
    #[test]
    fn regression_alignment_without_box_model_uses_the_container() {
        for align in [
            CrossAlign::Start,
            CrossAlign::Center,
            CrossAlign::End,
            CrossAlign::Stretch,
            CrossAlign::Baseline,
        ] {
            assert_eq!(across(&Style::new(), align), align);
        }
        assert_eq!(
            Tree::<1>::cell_place(&Style::new(), &Style::new()),
            SelfAlign::Auto
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_grid_alignment_and_intrinsic_cell_width_are_not_defaults() {
        let parent = Style::new().justify_items(SelfAlign::Center);
        let child = Style::new()
            .justify_self(SelfAlign::End)
            .align_self(SelfAlign::End);
        assert_eq!(across(&child, CrossAlign::Start), CrossAlign::End);
        assert_eq!(
            across(&Style::new(), CrossAlign::Stretch),
            CrossAlign::Stretch
        );
        assert_eq!(
            Tree::<1>::cell_place(&Style::new(), &parent),
            SelfAlign::Center
        );
        assert_eq!(Tree::<1>::cell_place(&child, &parent), SelfAlign::End);
        let intrinsic = Style::new().wrap_to(Intrinsic::MaxContent);
        assert_eq!(
            Tree::<1>::in_cell(&intrinsic, &Style::new(), 30, (100, 0), false),
            (30, 0)
        );
        assert_eq!(
            Tree::<1>::in_cell(&Style::new(), &Style::new(), 30, (100, 0), false),
            (100, 0)
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_baseline_share_multiplies_before_dividing() {
        assert_eq!(share(100, 3, 10), 30);
        assert_eq!(share(u32::MAX, 2, 2), u32::MAX);
        assert_eq!(share(8, 3, 0), 24);
    }

    #[test]
    fn regression_disabled_node_only_clears_its_own_hover_and_focus() {
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let first = tree.spacer(Some(root), Style::new()).unwrap();
        let second = tree.spacer(Some(root), Style::new()).unwrap();
        tree.hovered = Some(second);
        tree.focus = Some(second);
        tree.captured = Some(second);
        tree.set_enabled(first, false);
        tree.update_disabled();
        assert_eq!(tree.hovered, Some(second));
        assert_eq!(tree.focus, Some(second));
        assert_eq!(tree.captured, Some(second));
        let first_slot = tree.slot(first).unwrap();
        assert!(tree.nodes[first_slot].own.has(Flags::PAINT));
        assert!(tree.nodes[first_slot].own.has(Flags::ANIM));
        tree.set_enabled(first, true);
        tree.update_disabled();
        tree.hovered = Some(first);
        tree.focus = Some(first);
        tree.captured = Some(first);
        tree.set_enabled(first, false);
        tree.update_disabled();
        assert_eq!(
            (tree.hovered, tree.focus, tree.captured),
            (None, None, None)
        );
    }

    #[test]
    fn regression_shadow_damage_reach_depends_on_elevation_style() {
        let mut tree = Tree::<4>::new();
        tree.column(None, Style::new()).unwrap();
        let mut theme = THEME;
        theme.elevation = 0;
        theme.elevation_style = crate::ElevationStyle::Off;
        tree.update(&screen(), &theme, Rect::new(0, 0, 100, 100));
        assert_eq!(tree.shadow_reach, 0);
        theme.elevation_style = crate::ElevationStyle::Blur;
        tree.update(&screen(), &theme, Rect::new(0, 0, 100, 100));
        assert_eq!(tree.shadow_reach, crate::Elevation::Lifted.margin());
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_baselines_follow_text_button_and_first_child() {
        let mut tree = Tree::<16>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let label = tree.label(Some(root), "x", TextRole::Body).unwrap();
        let paragraph = tree.paragraph(Some(root), "x", TextRole::Body).unwrap();
        let button = tree
            .button(Some(root), "x", ButtonVariant::Primary)
            .unwrap();
        let group = tree.flow(Some(root), Style::new().padding(2)).unwrap();
        let child = tree
            .spacer(Some(group), Style::new().margin_sides(0, 3, 0, 0))
            .unwrap();
        tree.set_style(label, Style::new().padding(2));
        tree.set_style(paragraph, Style::new().padding(2));
        let child_slot = tree.slot(child).unwrap();
        tree.nodes[child_slot].baseline = 7;
        let size = Size::new(100, 40);
        let base = |id| tree.measure_baseline(tree.slot(id).unwrap(), size, &screen(), &THEME);
        assert_eq!(base(label), 2 + 36 * 4 / 5);
        let line = Tree::<16>::line_metrics(&screen(), &THEME, TextRole::Body).0;
        assert_eq!(base(paragraph), 2 + line * 4 / 5);
        let text = 40u32.saturating_sub(THEME.pad_sm().saturating_mul(2));
        assert_eq!(base(button), 20 + text * 3 / 10);
        assert_eq!(base(group), 2 + 3 + 7);
    }

    #[test]
    fn regression_overlay_pass_only_repositions_live_overlays() {
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new()).unwrap();
        tree.spacer(Some(root), fixed(3, 3)).unwrap();
        let bounds = Rect::new(0, 0, 100, 100);
        PLACED.with(|c| c.set(0));
        tree.place_overlays(bounds, 0);
        assert_eq!(PLACED.with(core::cell::Cell::get), 0);
        let dialog = tree.dialog(Some(root), fixed(20, 10)).unwrap();
        tree.spacer(Some(dialog), fixed(2, 2)).unwrap();
        tree.open_dialog(dialog);
        tree.update(&screen(), &THEME, bounds);
        let expected = rect(&tree, dialog);
        let index = tree.slot(dialog).unwrap();
        tree.nodes[index].rect = Rect::new(1, 1, 20, 10);
        PLACED.with(|c| c.set(0));
        tree.place_overlays(bounds, 0);
        assert_eq!(rect(&tree, dialog), expected);
        assert_eq!(PLACED.with(core::cell::Cell::get), 2);
    }

    #[test]
    fn regression_full_layout_checker_detects_changed_rectangles_and_kept_flags() {
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let child = tree.spacer(Some(root), fixed(10, 10)).unwrap();
        let bounds = Rect::new(0, 0, 100, 100);
        tree.update(&screen(), &THEME, bounds);
        let root_slot = tree.slot(root).unwrap();
        let child_slot = tree.slot(child).unwrap();
        tree.assert_placed_like_a_full_layout(root_slot, bounds, 0);
        let root_rect = tree.nodes[root_slot].rect;
        tree.nodes[root_slot].rect.x += 1;
        assert_eq!(
            tree.full_layout_mismatch(root_slot, bounds, 0),
            Some((root_slot, Some(root_rect)))
        );
        tree.nodes[root_slot].rect = root_rect;
        let old = tree.nodes[child_slot].rect;
        tree.nodes[child_slot].rect.x += 1;
        assert_eq!(
            tree.full_layout_mismatch(root_slot, bounds, 0),
            Some((child_slot, Some(old)))
        );
        tree.nodes[child_slot].rect = old;
        tree.nodes[child_slot].own.insert(Flags::KEPT);
        assert_eq!(
            tree.full_layout_mismatch(root_slot, bounds, 0),
            Some((child_slot, None))
        );
        tree.nodes[child_slot].own.remove(Flags::KEPT);
        tree.set_hidden(root, true);
        tree.nodes[root_slot].rect.x += 1;
        tree.assert_placed_like_a_full_layout(root_slot, bounds, 0);
    }

    #[test]
    fn regression_settling_ignores_removed_flows_when_another_is_live() {
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let removed = tree
            .flow(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        let live = tree
            .flow(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        tree.spacer(Some(removed), fixed(10, 10)).unwrap();
        tree.spacer(Some(live), fixed(10, 10)).unwrap();
        tree.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        let dead_slot = tree.slot(removed).unwrap();
        assert!(tree.remove(removed));
        tree.nodes[dead_slot].rect.w += 10;
        assert!(!tree.settle_paragraphs());
        assert!(!tree.nodes[dead_slot].own.has(Flags::LAYOUT));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_baseline_row_measures_maximum_ascent_and_descent() {
        let mut tree = Tree::<8>::new();
        let root = tree
            .row(None, Style::new().align(CrossAlign::Baseline))
            .unwrap();
        let a = tree.spacer(Some(root), Style::new()).unwrap();
        let b = tree.spacer(Some(root), Style::new()).unwrap();
        let a = tree.slot(a).unwrap();
        let b = tree.slot(b).unwrap();
        tree.nodes[a].size = Size::new(10, 10);
        tree.nodes[a].baseline = 1;
        tree.nodes[b].size = Size::new(10, 20);
        tree.nodes[b].baseline = 19;
        assert_eq!(
            tree.measure(tree.slot(root).unwrap(), &screen(), &THEME),
            Size::new(20, 28)
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_pinning_skips_hidden_children_and_overlays_independently() {
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let pin = fixed(10, 10).pin(crate::Pin::TopLeft, 2, 3);
        let hidden = tree.spacer(Some(root), pin).unwrap();
        let dialog = tree.dialog(Some(root), pin).unwrap();
        let visible = tree.spacer(Some(root), pin).unwrap();
        tree.set_hidden(hidden, true);
        let root_slot = tree.slot(root).unwrap();
        tree.nodes[root_slot].rect = Rect::new(0, 0, 100, 100);
        for id in [hidden, dialog, visible] {
            let index = tree.slot(id).unwrap();
            tree.nodes[index].rect = Rect::new(66, 66, 10, 10);
            tree.nodes[index].size = Size::new(10, 10);
        }
        tree.place_pinned(root_slot);
        assert_eq!(rect(&tree, hidden), Rect::new(66, 66, 10, 10));
        assert_eq!(rect(&tree, dialog), Rect::new(66, 66, 10, 10));
        assert_eq!(rect(&tree, visible), Rect::new(2, 3, 10, 10));
    }

    #[test]
    fn regression_flat_card_policy_resolves_flow_and_scroll_padding_after_theme_switch() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new().gap(4)).unwrap();
        let style = fixed(100, 60)
            .padding(8)
            .elevation(crate::Elevation::Raised);
        let flow = t.flow(Some(root), style).unwrap();
        let scroll = t.scroll(Some(root), style).unwrap();
        let a = t.spacer(Some(flow), fixed(20, 20)).unwrap();
        let b = t.spacer(Some(scroll), fixed(20, 20)).unwrap();
        for (theme, margin) in [(Theme::FUSUMA, 0), (Theme::GLASS, 5), (Theme::FUSUMA, 0)] {
            t.update(&screen(), &theme, Rect::new(0, 0, 200, 200));
            for (parent, child) in [(flow, a), (scroll, b)] {
                let (p, c) = (rect(&t, parent), rect(&t, child));
                assert_eq!((c.x - p.x, c.y - p.y), (8 + margin, 8 + margin));
                assert_eq!(
                    t.nodes[t.slot(parent).unwrap()].style.elevation,
                    crate::Elevation::Raised
                );
            }
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_flow_zero_basis_fill_still_grows_on_its_line() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let flow = t
            .flow(Some(root), Style::new().width(Length::Fixed(100)))
            .unwrap();
        let a = t
            .spacer(
                Some(flow),
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fixed(10)),
            )
            .unwrap();
        let b = t.spacer(Some(flow), fixed(80, 10)).unwrap();
        let c = t.spacer(Some(flow), fixed(40, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert_eq!(
            [rect(&t, a), rect(&t, b), rect(&t, c)],
            [
                Rect::new(0, 0, 20, 10),
                Rect::new(20, 0, 80, 10),
                Rect::new(0, 10, 40, 10)
            ]
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_flow_percent_bounds_do_not_disable_oversize_shrink() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let flow = t
            .flow(Some(root), Style::new().width(Length::Fixed(100)))
            .unwrap();
        let a = t
            .spacer(Some(flow), fixed(150, 10).min_percent(10, 0).shrink(1))
            .unwrap();
        let b = t.spacer(Some(flow), fixed(40, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert_eq!(
            [rect(&t, a), rect(&t, b)],
            [Rect::new(0, 0, 100, 10), Rect::new(0, 10, 40, 10)]
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_flow_percent_bounds_preserve_a_right_auto_margin() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let flow = t
            .flow(Some(root), Style::new().width(Length::Fixed(100)))
            .unwrap();
        let a = t
            .spacer(
                Some(flow),
                fixed(20, 10)
                    .min_percent(10, 0)
                    .margin_auto(false, false, true, false),
            )
            .unwrap();
        let b = t.spacer(Some(flow), fixed(20, 10)).unwrap();
        let c = t.spacer(Some(flow), fixed(80, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        assert_eq!(
            [rect(&t, a), rect(&t, b), rect(&t, c)],
            [
                Rect::new(0, 0, 20, 10),
                Rect::new(80, 0, 20, 10),
                Rect::new(0, 10, 80, 10)
            ]
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_flow_percent_minimum_affects_breaks_and_placed_widths() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let flow = t
            .flow(Some(root), Style::new().width(Length::Fixed(100)))
            .unwrap();
        let kids: std::vec::Vec<_> = (0..3)
            .map(|_| {
                t.spacer(Some(flow), fixed(20, 10).min_percent(40, 0))
                    .unwrap()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 100));
        let boxes: std::vec::Vec<_> = kids.iter().map(|&id| rect(&t, id)).collect();
        assert_eq!(
            boxes,
            [
                Rect::new(0, 0, 40, 10),
                Rect::new(40, 0, 40, 10),
                Rect::new(0, 10, 40, 10)
            ]
        );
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

    /// A line gives its room out the same whether what its children ask was kept while it was placed (up to `KEPT` of them)
    /// or read from each of them again (a longer line).
    #[test]
    fn a_line_shares_its_room_the_same_whether_its_children_are_kept_or_read_again() {
        for n in 2..=20u32 {
            let mut t = Tree::<64>::new();
            let row = t
                .row(None, Style::new().width(Length::Fixed(700)).gap(3))
                .unwrap();
            let kids: std::vec::Vec<_> = (0..n)
                .map(|k| {
                    let st = if k == 1 {
                        fixed(31, 10)
                    } else {
                        Style::new()
                            .width(Length::Fill(1))
                            .height(Length::Fixed(10))
                    };
                    t.spacer(Some(row), st).unwrap()
                })
                .collect();
            t.update(&screen(), &THEME, Rect::new(0, 0, 700, 400));
            // The fills share what the fixed one and the gaps leave, the pixels left over going to the first of them.
            let room = 700 - 31 - 3 * (n - 1);
            let mut x = 0;
            let mut given = 0;
            for (k, &id) in kids.iter().enumerate() {
                let r = rect(&t, id);
                assert_eq!(r.x, x, "{n} children, child {k}");
                if k == 1 {
                    assert_eq!(r.w, 31, "{n} children");
                } else {
                    assert!(
                        r.w.abs_diff(room / (n - 1)) <= 1,
                        "{n} children, child {k}: {}",
                        r.w
                    );
                    given += r.w;
                }
                x += r.w as i32 + 3;
            }
            assert_eq!(given, room, "{n} children: all the room is given out");
        }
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

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_rtl_and_reverse_cancel_for_each_wrapped_line() {
        for (rtl, reverse, first, second) in [
            (false, false, 0, 40),
            (true, false, 60, 20),
            (false, true, 60, 20),
            (true, true, 0, 40),
        ] {
            let mut t = Tree::<8>::new();
            t.set_rtl(rtl);
            let flow = t.flow(None, fixed(100, 50).reverse(reverse)).unwrap();
            let a = t.spacer(Some(flow), fixed(40, 10)).unwrap();
            let b = t.spacer(Some(flow), fixed(40, 10)).unwrap();
            let c = t.spacer(Some(flow), fixed(40, 10)).unwrap();
            t.update(&screen(), &THEME, Rect::new(0, 0, 100, 50));
            assert_eq!(
                rect(&t, a),
                Rect::new(first, 0, 40, 10),
                "rtl={rtl} reverse={reverse}"
            );
            assert_eq!(
                rect(&t, b),
                Rect::new(second, 0, 40, 10),
                "rtl={rtl} reverse={reverse}"
            );
            assert_eq!(
                rect(&t, c),
                Rect::new(first, 10, 40, 10),
                "rtl={rtl} reverse={reverse}"
            );
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_rtl_reversed_flow_keeps_physical_margins_and_updates() {
        let mut t = Tree::<8>::new();
        let flow = t.flow(None, fixed(100, 40).reverse(true)).unwrap();
        let a = t
            .spacer(Some(flow), fixed(40, 10).margin_sides(3, 0, 7, 0))
            .unwrap();
        let b = t
            .spacer(Some(flow), fixed(40, 10).margin_sides(3, 0, 7, 0))
            .unwrap();
        let bounds = Rect::new(0, 0, 100, 40);
        t.update(&screen(), &THEME, bounds);
        assert_eq!((rect(&t, a).x, rect(&t, b).x), (53, 3));
        t.set_rtl(true);
        t.update(&screen(), &THEME, bounds);
        assert_eq!((rect(&t, a).x, rect(&t, b).x), (3, 53));
        t.set_rtl(false);
        t.update(&screen(), &THEME, bounds);
        assert_eq!((rect(&t, a).x, rect(&t, b).x), (53, 3));
    }

    /// Centering is independent of direction: physical margins stay on their sides,
    /// and RTL and row reverse cancel instead of reversing the margin properties.
    #[cfg(feature = "box-model")]
    #[test]
    fn regression_rtl_centered_wrapping_flow_keeps_asymmetric_margins() {
        for (rtl, reverse, first, second) in [
            (false, false, 9, 54),
            (true, false, 56, 5),
            (false, true, 56, 5),
            (true, true, 9, 54),
        ] {
            let mut t = Tree::<8>::new();
            t.set_rtl(rtl);
            let flow = t
                .flow(
                    None,
                    fixed(100, 30).justify(Justify::Center).reverse(reverse),
                )
                .unwrap();
            let a = t
                .spacer(Some(flow), fixed(40, 10).margin_sides(7, 0, 2, 0))
                .unwrap();
            let b = t
                .spacer(Some(flow), fixed(40, 10).margin_sides(3, 0, 4, 0))
                .unwrap();
            t.update(&screen(), &THEME, Rect::new(0, 0, 100, 30));
            assert_eq!(
                rect(&t, a),
                Rect::new(first, 0, 40, 10),
                "rtl={rtl} reverse={reverse}"
            );
            assert_eq!(
                rect(&t, b),
                Rect::new(second, 0, 40, 10),
                "rtl={rtl} reverse={reverse}"
            );
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_rtl_reversed_flow_keeps_auto_margin_physical() {
        for (rtl, reverse, first, second) in [
            (false, false, 60, 80),
            (true, false, 80, 0),
            (false, true, 80, 0),
            (true, true, 60, 80),
        ] {
            let mut t = Tree::<8>::new();
            t.set_rtl(rtl);
            let flow = t.flow(None, fixed(100, 40).reverse(reverse)).unwrap();
            let a = t
                .spacer(
                    Some(flow),
                    fixed(20, 10).margin_auto(true, false, false, false),
                )
                .unwrap();
            let b = t.spacer(Some(flow), fixed(20, 10)).unwrap();
            t.update(&screen(), &THEME, Rect::new(0, 0, 100, 40));
            assert_eq!(
                (rect(&t, a).x, rect(&t, b).x),
                (first, second),
                "rtl={rtl} reverse={reverse}"
            );
        }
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

    /// A wrapping row in a row too narrow for it wraps at the room it has, with and without `box-model`, and stands past its
    /// parent only when it is asked to be as wide as it can be. (For one commit it stood past it whenever its `shrink` was 0,
    /// which is every row without `box-model`.)
    #[test]
    fn regression_a_wrapping_row_wraps_at_the_room_it_has_unless_asked_to_be_as_wide_as_it_can() {
        let flow = |style: Style| {
            let mut t = Tree::<16>::new();
            let root = t.row(None, Style::new()).unwrap();
            let f = t.flow(Some(root), style).unwrap();
            for _ in 0..5 {
                t.spacer(Some(f), fixed(40, 10)).unwrap();
            }
            t.update(&screen(), &THEME, Rect::new(0, 0, 130, 100));
            (rect(&t, f).w, rect(&t, f).h)
        };
        assert_eq!(flow(Style::new()), (120, 20), "three to a line");
        #[cfg(feature = "box-model")]
        assert_eq!(
            flow(Style::new().wrap_to(Intrinsic::MaxContent)),
            (200, 10),
            "one line"
        );
    }

    /// Giving way is for a wrapping row in a row. In a column that is too short it would take from the height of the
    /// wrapping row, and cut its lines. (Found by a desktop test when every wrapping row was made to give way.)
    #[cfg(feature = "box-model")]
    #[test]
    fn regression_a_wrapping_row_in_a_column_that_is_too_short_keeps_its_height() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let f = t.flow(Some(root), Style::new()).unwrap();
        for _ in 0..5 {
            t.spacer(Some(f), fixed(40, 10)).unwrap();
        }
        t.spacer(Some(root), fixed(40, 90)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 130, 100));
        assert_eq!(
            (rect(&t, f).w, rect(&t, f).h),
            (120, 20),
            "two lines, both whole"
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

    #[test]
    fn a_clamped_flow_shows_its_first_lines_and_gives_the_rest_no_room() {
        // Five boxes of 40x10 in 130 wide: three to a line, so two lines (the gap is 4).
        let run = |lines: u8| {
            let mut t = Tree::<16>::new();
            let root = t.column(None, Style::new()).unwrap();
            let f = t.flow(Some(root), Style::new().gap(4)).unwrap();
            t.set_flow_lines(f, lines);
            let kids: Vec<_> = (0..7)
                .map(|_| t.spacer(Some(f), fixed(40, 10)).unwrap())
                .collect();
            t.update(&screen(), &THEME, Rect::new(0, 0, 130, 200));
            let shown: Vec<bool> = kids.iter().map(|&k| rect(&t, k).w > 0).collect();
            (rect(&t, f).h, shown.iter().filter(|&&s| s).count())
        };
        // 7 boxes: 3 + 3 + 1, three lines of 10 with two gaps.
        assert_eq!(run(0), (10 * 3 + 4 * 2, 7));
        assert_eq!(run(2), (10 * 2 + 4, 6));
        assert_eq!(run(1), (10, 3));
        // More lines than there are changes nothing.
        assert_eq!(run(9), (10 * 3 + 4 * 2, 7));
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn the_rows_of_a_taller_grid_sit_as_align_content_says() {
        // Two rows of 10 with a gap of 4 (24) in a grid 100 tall: 76 is left.
        let ys = |how: Justify| {
            let mut t = Tree::<16>::new();
            let root = t.column(None, Style::new()).unwrap();
            let g = t
                .grid(
                    Some(root),
                    2,
                    Style::new()
                        .gap(4)
                        .height(Length::Fixed(100))
                        .align_content(how),
                )
                .unwrap();
            let kids: Vec<_> = (0..4)
                .map(|_| t.spacer(Some(g), fixed(20, 10)).unwrap())
                .collect();
            t.update(&screen(), &THEME, Rect::new(0, 0, 130, 200));
            (rect(&t, kids[0]).y, rect(&t, kids[3]).y)
        };
        assert_eq!(ys(Justify::Center), (38, 52));
        assert_eq!(ys(Justify::End), (76, 90));
        assert_eq!(ys(Justify::SpaceBetween), (0, 90));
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

    #[cfg(feature = "box-model")]
    #[test]
    fn a_sticky_child_of_a_scrolling_row_holds_at_its_left_or_right_edge() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new()).unwrap();
        let area = t
            .scroll_x(Some(root), Style::new().width(Length::Fixed(60)))
            .unwrap();
        let kids: Vec<_> = (0..6)
            .map(|n| {
                let st = match n {
                    1 => fixed(20, 20).sticky(true),
                    4 => fixed(20, 20).sticky_bottom(true),
                    _ => fixed(20, 20),
                };
                t.spacer(Some(area), st).unwrap()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        let left = rect(&t, area).x;
        let at = |t: &Tree<32>, k: usize| rect(t, kids[k]).x - left;
        assert_eq!((at(&t, 0), at(&t, 1), at(&t, 2)), (0, 20, 40), "in order");
        t.scroll_to(area, 35);
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        assert_eq!(at(&t, 0), -35);
        assert_eq!(at(&t, 1), 0, "held at the left edge (it would be at -15)");
        assert_eq!(
            at(&t, 4),
            40,
            "the one for the far edge is still in the window: in place (it would be at 45)"
        );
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
    fn regression_dense_grid_rows_past_u16_do_not_overlap() {
        let mut t = Tree::<0>::new();
        let root = t.column(None, Style::new()).unwrap();
        let g = t
            .grid(
                Some(root),
                2,
                Style::new()
                    .width(Length::Fixed(20))
                    .rows(Track::fixed(1))
                    .align(CrossAlign::Stretch)
                    .dense(true),
            )
            .unwrap();
        let kids: Vec<_> = (0..4373)
            .map(|_| {
                t.spacer(Some(g), Style::new().span(2).row_span(15))
                    .unwrap()
            })
            .collect();
        t.update(&screen(), &THEME, Rect::new(0, 0, 20, 70_000));
        for i in [4368usize, 4369, 4370, 4372] {
            assert_eq!(
                t.dense_place(kids[i].index),
                Some(((i * 15) as u32, 0)),
                "child {i}"
            );
        }
        assert_eq!(rect(&t, g).h, 4373 * 15);
        for (i, &id) in kids.iter().enumerate() {
            let r = rect(&t, id);
            assert_eq!(r.y, (i * 15) as i32, "child {i}: {r:?}");
            assert_eq!(r.h, 15, "child {i}: {r:?}");
            if i > 0 {
                assert!(rect(&t, kids[i - 1]).bottom() <= r.y);
            }
        }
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

    // The toolkit has no wide cursor workspace. This explicitly compares its
    // documented compact boundary with the separate caller-owned wide walk.
    #[cfg(feature = "box-model")]
    #[test]
    fn nested_wide_root_toolkit_boundary_matches_or_caps_row_span() {
        use tsubo::extended_grid::{Scratch, Track as ExtendedTrack};
        use tsubo::tree::{ExtendedTracks, ExtendedWorkspace, Nodes, WideWorkspace};
        use tsubo::wrap::WideSpanSlot;

        struct Peer {
            styles: [tsubo::tree::Style; 42],
            sizes: [Size; 42],
            rects: [Rect; 42],
        }
        impl Nodes for Peer {
            type Id = usize;
            fn style(&self, id: usize) -> tsubo::tree::Style {
                self.styles[id]
            }
            fn parent(&self, id: usize) -> Option<usize> {
                match id {
                    0 => None,
                    1..=37 => Some(0),
                    _ => Some(16),
                }
            }
            fn first_child(&self, id: usize) -> Option<usize> {
                match id {
                    0 => Some(1),
                    16 => Some(38),
                    _ => None,
                }
            }
            fn next_sibling(&self, id: usize) -> Option<usize> {
                match id {
                    1..=36 | 38..=40 => Some(id + 1),
                    _ => None,
                }
            }
            fn measured(&self, id: usize) -> Size {
                self.sizes[id]
            }
            fn set_measured(&mut self, id: usize, size: Size) {
                self.sizes[id] = size;
            }
            fn rect(&self, id: usize) -> Rect {
                self.rects[id]
            }
            fn set_rect(&mut self, id: usize, rect: Rect) {
                self.rects[id] = rect;
            }
        }
        let nested_style = |span| {
            Style::new()
                .span(2)
                .row_span(span)
                .rows(Track::fixed(10))
                .align(CrossAlign::Stretch)
        };
        let mut ui = Tree::<64>::new();
        let root = ui
            .grid(
                None,
                20,
                fixed(200, 30)
                    .rows(Track::fixed(10))
                    .align(CrossAlign::Stretch),
            )
            .unwrap();
        let mut children = Vec::new();
        let mut nested = None;
        let mut leaves = Vec::new();
        for i in 0..37 {
            if i == 15 {
                let g = ui.grid(Some(root), 2, nested_style(2)).unwrap();
                nested = Some(g);
                children.push(g);
                for j in 0..4 {
                    leaves.push(
                        ui.spacer(Some(g), Style::new().row_span(if j == 0 { 2 } else { 1 }))
                            .unwrap(),
                    );
                }
            } else {
                children.push(ui.spacer(Some(root), Style::new()).unwrap());
            }
        }
        let nested = nested.unwrap();
        let mut peer = Peer {
            styles: [tsubo::tree::Style::DEFAULT; 42],
            sizes: [Size::new(0, 0); 42],
            rects: [Rect::new(0, 0, 0, 0); 42],
        };
        peer.styles[0] = tsubo::tree::Style {
            width: Length::Fixed(200),
            height: Length::Fixed(30),
            cols: 20,
            align: CrossAlign::Stretch,
            ..tsubo::tree::Style::DEFAULT
        };
        peer.styles[16] = tsubo::tree::Style {
            cols: 2,
            span: 2,
            row_span: 2,
            rows: Track::fixed(10),
            align: CrossAlign::Stretch,
            ..tsubo::tree::Style::DEFAULT
        };
        peer.styles[38].row_span = 2;
        let columns = [ExtendedTrack::Fixed(10); 20];
        let rows = [ExtendedTrack::Fixed(10); 3];
        let mut output = [0; 23];
        let mut scratch = [Scratch::default(); 23];
        let mut slots = [WideSpanSlot::EMPTY; 20];
        let mut ended = [None; 20];
        let mut ahead = [WideSpanSlot::EMPTY; 20];
        let mut ahead_ended = [None; 20];
        for span in [2, 1, 2] {
            ui.set_style(nested, nested_style(span));
            ui.update(&screen(), &THEME, Rect::new(11, 13, 200, 30));
            peer.styles[16].row_span = span;
            tsubo::tree::layout_extended_wide(
                &mut peer,
                0,
                Rect::new(11, 13, 200, 30),
                ExtendedTracks {
                    columns: &columns,
                    rows: &rows,
                },
                ExtendedWorkspace {
                    output: &mut output,
                    scratch: &mut scratch,
                },
                WideWorkspace {
                    columns: &mut slots,
                    ended: &mut ended,
                    ahead_columns: &mut ahead,
                    ahead_ended: &mut ahead_ended,
                },
            )
            .unwrap();
            assert_eq!(rect(&ui, root), peer.rects[0]);
            if span == 1 {
                // Independent coordinates keep a shared cursor defect in both
                // walks from being mistaken for agreement.
                assert_eq!(peer.rects[16], Rect::new(161, 13, 20, 10));
                assert_eq!(
                    &peer.rects[38..42],
                    &[
                        Rect::new(161, 13, 10, 20),
                        Rect::new(171, 13, 10, 10),
                        Rect::new(171, 23, 10, 10),
                        Rect::new(161, 33, 10, 10),
                    ]
                );
                for (i, id) in children.iter().enumerate() {
                    assert_eq!(rect(&ui, *id), peer.rects[i + 1], "child {i}");
                }
                for (i, id) in leaves.iter().enumerate() {
                    assert_eq!(rect(&ui, *id), peer.rects[i + 38], "nested {i}");
                }
            } else {
                // The wide cursor tracks column 16; the toolkit compact cursor
                // intentionally treats this crossing as a single-row placement.
                assert_eq!(peer.rects[16], Rect::new(161, 13, 20, 20));
                assert_eq!(rect(&ui, nested), Rect::new(161, 13, 20, 10));
                assert_eq!(peer.rects[35], Rect::new(181, 23, 10, 10));
                assert_eq!(rect(&ui, children[34]), Rect::new(161, 23, 10, 10));
            }
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_wide_grid_row_span_boundary_in_toolkit_walk() {
        for spanning in [15, 16, 17] {
            let mut t = Tree::<64>::new();
            let root = t.column(None, Style::new()).unwrap();
            let g = t
                .grid(
                    Some(root),
                    20,
                    Style::new()
                        .width(Length::Fixed(200))
                        .rows(Track::fixed(10))
                        .align(CrossAlign::Stretch),
                )
                .unwrap();
            let ids: Vec<_> = (0..40)
                .map(|i| {
                    t.spacer(
                        Some(g),
                        Style::new().row_span(if i == spanning { 2 } else { 1 }),
                    )
                    .unwrap()
                })
                .collect();
            t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
            assert_eq!(rect(&t, ids[19]).y, 0);
            let span = rect(&t, ids[spanning]);
            assert_eq!(
                (span.x, span.y, span.h),
                (
                    (spanning * 10) as i32,
                    0,
                    if spanning == 15 { 20 } else { 10 }
                )
            );
            for (i, &id) in ids.iter().enumerate() {
                let a = rect(&t, id);
                for &other in &ids[i + 1..] {
                    let b = rect(&t, other);
                    assert!(
                        a.right() <= b.x
                            || b.right() <= a.x
                            || a.bottom() <= b.y
                            || b.bottom() <= a.y,
                        "{a:?} {b:?}"
                    );
                }
            }
        }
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
    fn an_explicit_grid_width_can_overflow_and_auto_width_fills_the_cell() {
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
        assert_eq!((rect(&t, wide).x, rect(&t, wide).w), (50, 90));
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
    fn a_child_pinned_to_the_middle_or_an_edge_is_centred_in_the_padding_box() {
        use crate::tree::Pin;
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
        let mid = t
            .spacer(Some(root), fixed(20, 10).pin(Pin::Center, 0, 0))
            .unwrap();
        let top = t
            .spacer(Some(root), fixed(20, 10).pin(Pin::Top, 3, 5))
            .unwrap();
        let right = t
            .spacer(Some(root), fixed(20, 10).pin(Pin::Right, 6, 0))
            .unwrap();
        // CSS `inset: 8px`: a fill in the middle keeps its offset free on both sides.
        let inset = t
            .spacer(
                Some(root),
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fill(1))
                    .pin(Pin::Center, 8, 8),
            )
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 100, 80));
        // The padding box is 92 by 72 at (4, 4).
        assert_eq!(rect(&t, mid), Rect::new(4 + 36, 4 + 31, 20, 10));
        assert_eq!(rect(&t, top), Rect::new(4 + 36, 4 + 5, 20, 10));
        assert_eq!(rect(&t, right), Rect::new(100 - 4 - 6 - 20, 4 + 31, 20, 10));
        assert_eq!(rect(&t, inset), Rect::new(12, 12, 76, 56));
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
    fn a_margin_can_differ_on_each_side() {
        // A row: the margins on its line are the left and the right, the ones across it the top and the bottom.
        let mut t = Tree::<16>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let row = t.row(Some(root), Style::new()).unwrap();
        let a = t
            .spacer(Some(row), fixed(20, 10).margin_sides(7, 2, 3, 5))
            .unwrap();
        let b = t.spacer(Some(row), fixed(20, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        assert_eq!(rect(&t, a), Rect::new(7, 2, 20, 10));
        assert_eq!(rect(&t, b).x, 7 + 20 + 3);
        // The row is as tall as the tallest child with its margins (17), and as wide as they are together.
        assert_eq!((rect(&t, row).w, rect(&t, row).h), (7 + 20 + 3 + 20, 17));
        // Reversed, the row runs from the right and the margins turn with it.
        let mut t = Tree::<16>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let row = t
            .row(
                Some(root),
                Style::new().width(Length::Fixed(100)).reverse(true),
            )
            .unwrap();
        let a = t
            .spacer(Some(row), fixed(20, 10).margin_sides(7, 0, 3, 0))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        assert_eq!(
            rect(&t, a).x,
            100 - 3 - 20,
            "the right margin is on the start side"
        );
        // A column: the top and the bottom are on the line, the left and the right across it.
        let mut t = Tree::<16>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let col = t.column(Some(root), Style::new()).unwrap();
        let a = t
            .spacer(Some(col), fixed(20, 10).margin_sides(4, 6, 8, 1))
            .unwrap();
        let b = t.spacer(Some(col), fixed(20, 10)).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        assert_eq!(rect(&t, a), Rect::new(4, 6, 20, 10));
        assert_eq!(rect(&t, b).y, 6 + 10 + 1);
        assert_eq!(
            (rect(&t, col).w, rect(&t, col).h),
            (4 + 20 + 8, 6 + 10 + 1 + 10)
        );
        // A wrapping row: two of 30 with 3 and 9 around them fill 84 of 100, so the third goes to the next line.
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let flow = t
            .flow(Some(root), Style::new().width(Length::Fixed(100)).gap(0))
            .unwrap();
        let kid = |t: &mut Tree<16>| {
            t.spacer(Some(flow), fixed(30, 10).margin_sides(3, 1, 9, 4))
                .unwrap()
        };
        let (a, b, c) = (kid(&mut t), kid(&mut t), kid(&mut t));
        t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
        assert_eq!(rect(&t, a), Rect::new(3, 1, 30, 10));
        assert_eq!(rect(&t, b).x, 42 + 3);
        assert_eq!(rect(&t, c), Rect::new(3, 15 + 1, 30, 10));
        // A grid: a cell of 50 holds the child less its margins, and a mirrored grid counts them from the other side.
        for rtl in [false, true] {
            let mut t = Tree::<16>::new();
            t.set_rtl(rtl);
            let root = t.column(None, Style::new()).unwrap();
            let g = t
                .grid(Some(root), 2, Style::new().width(Length::Fixed(100)).gap(0))
                .unwrap();
            let x = t
                .spacer(
                    Some(g),
                    Style::new()
                        .height(Length::Fixed(10))
                        .margin_sides(10, 3, 2, 0),
                )
                .unwrap();
            t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
            let at = if rtl { 100 - 2 - 38 } else { 10 };
            assert_eq!(rect(&t, x).w, 38, "rtl {rtl}");
            assert_eq!(rect(&t, x).x - rect(&t, g).x, at, "rtl {rtl}");
            assert_eq!(rect(&t, x).y - rect(&t, g).y, 3, "rtl {rtl}");
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_top_margin_moves_a_baseline_aligned_child_down() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let row = t
            .row(Some(root), Style::new().align(CrossAlign::Baseline))
            .unwrap();
        let a = t.label(Some(row), "one", TextRole::Body).unwrap();
        let b = t.label(Some(row), "two", TextRole::Body).unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 100));
        let line = rect(&t, row).h;
        t.set_style(b, Style::new().margin_sides(0, 9, 0, 0));
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 100));
        // Same text, so one baseline each: `b` has 9 more above it, so `a` is let down by 9 to meet it.
        assert_eq!(rect(&t, b).y, 9);
        assert_eq!(
            rect(&t, a).y,
            9,
            "a's top margin is none, its baseline meets b's"
        );
        // A bottom margin changes the height of the line only.
        t.set_style(b, Style::new().margin_sides(0, 0, 0, 9));
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 100));
        assert_eq!((rect(&t, a).y, rect(&t, b).y), (0, 0));
        assert_eq!(rect(&t, row).h, line + 9);
    }

    /// A row lined up by the baseline and as tall as its children: a box of 50 with 10 below it and one of 80 with an
    /// auto margin above. The second is placed by its margin, not by the baseline, so the row is 80, not 90.
    #[cfg(feature = "box-model")]
    #[test]
    fn an_auto_margin_across_takes_a_child_out_of_the_baseline_when_measuring() {
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().align(CrossAlign::Start))
            .unwrap();
        let row = t
            .row(Some(root), Style::new().align(CrossAlign::Baseline))
            .unwrap();
        let fixed = |h| {
            Style::new()
                .width(Length::Fixed(20))
                .height(Length::Fixed(h))
        };
        let a = t
            .spacer(Some(row), fixed(50).margin_sides(0, 0, 0, 10))
            .unwrap();
        let b = t
            .spacer(Some(row), fixed(80).margin_auto(false, true, false, false))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 300));
        assert_eq!(rect(&t, row).h, 80);
        assert_eq!((rect(&t, a).y, rect(&t, b).y), (0, 0));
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
    fn a_fill_is_never_squeezed_under_its_own_padding() {
        // CSS: a flex item's content box stops at nothing, so the box stops at its padding. Two fills in 30 px: the padded one
        // starts from its 2 x 12, and the 6 that are left are shared. In 20 px it keeps its padding and the other has nothing.
        let mut t: Tree<8> = Tree::new();
        let root = t.row(None, Style::new().height(Length::Fixed(20))).unwrap();
        let padded = t
            .column(Some(root), Style::new().width(Length::Fill(1)).padding(12))
            .unwrap();
        let plain = t
            .spacer(Some(root), Style::new().width(Length::Fill(1)))
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 30, 20));
        assert_eq!(t.rect(padded).unwrap().w, 27);
        assert_eq!(t.rect(plain).unwrap().w, 3);
        assert_eq!(t.rect(plain).unwrap().x, 27);
        t.update(&screen(), &THEME, Rect::new(0, 0, 20, 20));
        assert_eq!(t.rect(padded).unwrap().w, 24);
        assert_eq!(t.rect(plain).unwrap().w, 0);
    }

    #[test]
    fn a_box_is_never_smaller_than_its_padding_whatever_length_or_most_it_has() {
        // Found by the flex oracle once children had padding: a fixed length, or a most, under the padding won.
        for axis in [Axis::Row, Axis::Column] {
            let mut t = Tree::<8>::new();
            let root = match axis {
                Axis::Row => t.row(None, fixed(200, 200)),
                Axis::Column => t.column(None, fixed(200, 200)),
            }
            .unwrap();
            let short = t.spacer(Some(root), fixed(17, 9).padding(11)).unwrap();
            // A most under the padding (the box model has one; without it, a length under the padding again).
            #[cfg(feature = "box-model")]
            let capped = fixed(60, 60).padding(12).max_size(21, 20);
            #[cfg(not(feature = "box-model"))]
            let capped = fixed(21, 20).padding(12);
            let capped = t.spacer(Some(root), capped).unwrap();
            let next = t.spacer(Some(root), fixed(5, 5)).unwrap();
            t.update(&screen(), &THEME, Rect::new(0, 0, 200, 200));
            let (a, b, c) = (rect(&t, short), rect(&t, capped), rect(&t, next));
            assert_eq!((a.w, a.h), (22, 22), "{axis:?}");
            assert_eq!((b.w, b.h), (24, 24), "{axis:?}");
            // And what follows starts after what they really take.
            match axis {
                Axis::Row => assert_eq!(c.x, 22 + 24),
                Axis::Column => assert_eq!(c.y, 22 + 24),
            }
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
                    && matches!(t.nodes[t.slot(id).unwrap()].kind, Kind::Stack(_, _))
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
                let Kind::Stack(axis, _) = t.nodes[i].kind else {
                    continue;
                };
                let (st, rect) = (t.nodes[i].style, t.nodes[i].rect);
                // (Inside the padding also where the padding takes all of one side: see `Style::inner`.)
                let inner = st.inner(rect);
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
                // A fill is never squeezed under its own padding, as in CSS: where one is held there, they take more than the room.
                let held = kids.iter().any(|&k| {
                    let pad = match axis {
                        Axis::Column => t.nodes[k].style.pad_h(),
                        Axis::Row => t.nodes[k].style.pad_w(),
                    };
                    is_fill(k) && pad > 0 && main(k).0 <= pad
                });
                if held {
                    assert!(
                        shared >= room,
                        "round {round}: held fills take at least the room"
                    );
                } else {
                    assert_eq!(
                        shared,
                        if any_fill { room } else { 0 },
                        "round {round}: fill children share exactly the room that is left"
                    );
                }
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
                        // Never under its own padding, though: with no room across it is as wide as that.
                        let pad = match axis {
                            Axis::Column => t.nodes[k].style.pad_w(),
                            Axis::Row => t.nodes[k].style.pad_h(),
                        };
                        assert_eq!(
                            cross,
                            cross_total.max(pad),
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
        inner: Rgba,
        measured: core::cell::Cell<u32>,
    }

    impl Counting {
        fn new() -> Self {
            Self {
                inner: sumie::new(8, 8).unwrap(),
                measured: core::cell::Cell::new(0),
            }
        }

        /// How many measurements since the last call.
        fn take(&self) -> u32 {
            self.measured.replace(0)
        }
    }

    impl Renderer for Counting {
        type Error = <Rgba as Renderer>::Error;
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

    /// A flow is measured before its parent has given it a width, at the most it can get: the screen less the padding above
    /// it. Where that is what it gets, it is measured and the page placed once; where it gets less (beside another in a row),
    /// it is measured again, and what it moved is placed again.
    #[test]
    fn a_flow_measured_at_the_width_it_gets_does_not_lay_the_page_out_twice() {
        // Six boxes, 34 wide, in a flow inside a page 100 wide: with `beside`, a box 40 wide stands next to the flow.
        let page = |beside: bool| {
            let mut t = Tree::<64>::new();
            let root = t.column(None, Style::new().padding(4)).unwrap();
            let row = t
                .row(Some(root), Style::new().width(Length::Fill(1)))
                .unwrap();
            if beside {
                t.spacer(Some(row), fixed(40, 10)).unwrap();
            }
            let f = t
                .flow(Some(row), Style::new().width(Length::Fill(1)))
                .unwrap();
            for _ in 0..6 {
                t.spacer(Some(f), fixed(34, 10)).unwrap();
            }
            let below: std::vec::Vec<_> = (0..40)
                .map(|_| t.spacer(Some(root), fixed(10, 2)).unwrap())
                .collect();
            PLACED.with(|c| c.set(0));
            t.update(&screen(), &THEME, Rect::new(0, 0, 108, 400));
            (
                PLACED.with(|c| c.replace(0)),
                rect(&t, f),
                rect(&t, below[0]),
            )
        };
        // Two to a line at 100, which the screen's 108 would have made three: right the first time.
        let (placed, flow, below) = page(false);
        assert_eq!((flow.w, flow.h, below.y), (100, 30, 34));
        assert_eq!(placed, 49, "every node once");
        // 60 is left beside the box, which has a width of its own: one to a line, and that too is right the first time.
        let (placed, flow, below) = page(true);
        assert_eq!((flow.w, flow.h, below.y), (60, 60, 64));
        assert_eq!(placed, 50, "every node once");
    }

    /// A grid as wide as what is in it was measured again at the width it was placed at, with columns that share it: with
    /// one child in two columns it came out narrower each time. It is as wide as its columns ask, at whatever width it is placed.
    #[test]
    fn regression_a_grid_without_a_width_is_as_wide_as_its_columns_ask() {
        let page = |width: Length| {
            let mut t = Tree::<64>::new();
            let root = t.row(None, Style::new()).unwrap();
            let g = t.grid(Some(root), 2, Style::new().width(width)).unwrap();
            let cell = t.spacer(Some(g), fixed(124, 10)).unwrap();
            PLACED.with(|c| c.set(0));
            t.update(&screen(), &THEME, Rect::new(0, 0, 400, 300));
            (
                PLACED.with(|c| c.replace(0)),
                rect(&t, g).w,
                rect(&t, cell).w,
            )
        };
        assert_eq!(page(Length::Content), (3, 248, 124));
        // One that fills is given its width, and its columns share that.
        assert_eq!(page(Length::Fill(1)), (3, 400, 124));
    }

    /// A paragraph is shaped once where the first guess of its width is right, and where its width is its own.
    #[test]
    fn a_paragraph_is_measured_once_when_it_gets_the_width_it_was_measured_at() {
        const TEXT: &str = "a few words that do not fit one line of a narrow page and so wrap";
        let measured = |style: Style, beside: Option<Style>| {
            let r = Counting::new();
            let mut t = Tree::<64>::new();
            let root = t.column(None, Style::new().padding(4)).unwrap();
            let row = t
                .row(
                    Some(root),
                    Style::new().padding(3).gap(2).width(Length::Fill(1)),
                )
                .unwrap();
            if let Some(beside) = beside {
                t.spacer(Some(row), beside).unwrap();
            }
            let p = t
                .paragraph_static(Some(row), TEXT, crate::TextRole::Body)
                .unwrap();
            t.set_style(p, style);
            t.update(&r, &THEME, Rect::new(0, 0, 160, 400));
            r.take()
        };
        // 160 less the padding of the page and of the row.
        let once = measured(Style::new().width(Length::Fixed(146)), None);
        assert!(once > 0);
        assert_eq!(measured(Style::new().width(Length::Fill(1)), None), once);
        // Beside a box with a width of its own, what that leaves is known too.
        let narrow = measured(Style::new().width(Length::Fixed(114)), Some(fixed(30, 10)));
        assert_eq!(
            measured(Style::new().width(Length::Fill(1)), Some(fixed(30, 10))),
            narrow
        );
        assert!(
            measured(
                Style::new().width(Length::Fill(1)),
                Some(Style::new().padding(15))
            ) > once,
            "beside a box as wide as what is in it, it gets less than the guess and is measured at that"
        );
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
    #[test]
    fn regression_column_flow_percent_paragraph_settles_after_width_changes() {
        let renderer = screen();
        let bounds = Rect::new(0, 0, 400, 300);
        let text = "alpha beta gamma delta epsilon zeta eta theta";
        let mut tree = Tree::<16>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let flow = tree.column_flow(Some(root), fixed(100, 200)).unwrap();
        let paragraph = tree.paragraph(Some(flow), text, TextRole::Body).unwrap();
        tree.set_style(paragraph, Style::new().width(Length::Percent(50)));
        let mut last = 0;
        for (outer, width) in [(200, 100), (100, 50), (60, 30)] {
            tree.set_style(flow, fixed(outer, 200));
            tree.update(&renderer, &THEME, bounds);
            let actual = tree.rect(paragraph).unwrap();
            assert_eq!(actual.w, width);
            let mut reference = Tree::<16>::new();
            let parent = reference.column(None, Style::new()).unwrap();
            let p = reference
                .paragraph(Some(parent), text, TextRole::Body)
                .unwrap();
            reference.set_style(p, Style::new().width(Length::Fixed(width)));
            reference.update(&renderer, &THEME, bounds);
            assert_eq!(actual.h, reference.rect(p).unwrap().h, "outer {outer}");
            assert!(actual.h >= last);
            last = actual.h;
            let mut fresh = tree.clone();
            fresh.invalidate();
            fresh.update(&renderer, &THEME, bounds);
            assert_eq!(tree.rect(paragraph), fresh.rect(paragraph));
        }
    }
    #[test]
    fn regression_column_flow_fill_percent_paragraph_settles() {
        let renderer = screen();
        let bounds = Rect::new(0, 0, 400, 300);
        let text = "alpha beta gamma delta epsilon zeta eta theta";
        let mut tree = Tree::<16>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let parent = tree.column(Some(root), fixed(200, 300)).unwrap();
        let flow = tree
            .column_flow(
                Some(parent),
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fixed(200)),
            )
            .unwrap();
        let paragraph = tree.paragraph(Some(flow), text, TextRole::Body).unwrap();
        tree.set_style(paragraph, Style::new().width(Length::Percent(50)));
        for (outer, width) in [(200, 100), (100, 50), (60, 30)] {
            tree.set_style(parent, fixed(outer, 300));
            tree.update(&renderer, &THEME, bounds);
            let actual = tree.rect(paragraph).unwrap();
            assert_eq!(actual.w, width);
            let mut reference = Tree::<16>::new();
            let parent = reference.column(None, Style::new()).unwrap();
            let p = reference
                .paragraph(Some(parent), text, TextRole::Body)
                .unwrap();
            reference.set_style(p, Style::new().width(Length::Fixed(width)));
            reference.update(&renderer, &THEME, bounds);
            assert_eq!(actual.h, reference.rect(p).unwrap().h, "outer {outer}");
            let mut fresh = tree.clone();
            fresh.invalidate();
            fresh.update(&renderer, &THEME, bounds);
            assert_eq!(tree.rect(paragraph), fresh.rect(paragraph));
        }
    }
    #[cfg(feature = "box-model")]
    #[test]
    fn regression_column_flow_percent_width_aligns_wrapped_columns() {
        let renderer = screen();
        let mut tree = Tree::<16>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let flow = tree
            .column_flow(Some(root), fixed(200, 40).align_content(Justify::End))
            .unwrap();
        let mut children = std::vec::Vec::new();
        for _ in 0..3 {
            children.push(
                tree.spacer(
                    Some(flow),
                    Style::new()
                        .width(Length::Percent(25))
                        .height(Length::Fixed(30)),
                )
                .unwrap(),
            );
        }
        tree.update(&renderer, &THEME, Rect::new(0, 0, 400, 300));
        for (i, child) in children.into_iter().enumerate() {
            let rect = tree.rect(child).unwrap();
            assert_eq!(rect.w, 50);
            assert_eq!(rect.x, 50 + i as i32 * 50);
        }
    }
}
