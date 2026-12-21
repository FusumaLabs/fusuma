//! The event pass: pointer input goes to the widget under the pointer (or to the one that holds
//! the press), and an event nobody handles goes up to the parent.

use fusuma_render::Point;

use crate::tree::{Drag, Flags, Kind, NodeId, Tree};

/// A pointer event: a finger or a mouse, in tree coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// The pointer went down.
    Down(Point),
    /// The pointer moved, pressed or not.
    Move(Point),
    /// The pointer went up.
    Up(Point),
    /// The pointer left the tree. For a touch screen send this after every [`Pointer::Up`]: a
    /// finger that is lifted hovers over nothing.
    Leave,
    /// The mouse wheel (or a trackpad) turned over `Point`: `dy` pixels, positive to scroll the content
    /// up (see later content). A platform converts lines to pixels.
    Wheel(Point, i32),
    /// A sideways turn (a trackpad swipe, a tilt wheel) over `Point`: `dx` pixels, positive to scroll the content left (see
    /// later content). Only a container that runs along a row takes it.
    WheelX(Point, i32),
}

/// How far a press must travel before it is a scroll and not a click, in pixels.
pub(crate) const SCROLL_SLOP: i32 = 8;

/// How wide, in pixels, the hold of a splitter bar is at least (a finger is about this wide).
pub(crate) const SPLITTER_HIT: u32 = 36;

#[derive(Clone, Copy)]
enum Phase {
    Down,
    Up { inside: bool },
}

impl<const N: usize> Tree<N> {
    /// The index of the topmost enabled widget at `p` that reacts to the pointer.
    pub(crate) fn hit(&self, p: Point) -> Option<usize> {
        let root = usize::from(self.root?);
        let mut found = None;
        // A splitter's wide hold, where nothing else is: it never takes a press from a widget under the finger.
        let mut grip = None;
        // What sticks is drawn over the rest, so it is hit first.
        let mut on_top = false;
        let mut cur = Some(root);
        while let Some(i) = cur {
            let n = &self.nodes[i];
            if n.kind.pressable()
                && !n.disabled_eff
                && self.in_viewports(i, p)
                && self.in_host_surface(i, p)
                && !self.blocked(i)
            {
                let inside = n.rect.contains(p);
                if (inside || self.hit_rect(&n.kind, n.rect).contains(p)) && self.accepts_hit(i, p)
                {
                    if inside {
                        let sticky = self.in_sticky(i);
                        if sticky || !on_top {
                            found = Some(i);
                            on_top |= sticky;
                        }
                    } else {
                        grip = Some(i);
                    }
                }
            }
            cur = self.preorder_next(i, root);
        }
        found.or(grip)
    }

    /// Lets a custom widget reject a point within its rectangular target, including an enlarged target.
    fn accepts_hit(&self, i: usize, p: Point) -> bool {
        let n = &self.nodes[i];
        if let Kind::Custom {
            handle,
            props,
            state,
        } = &n.kind
        {
            let at = Point::new(p.x.saturating_sub(n.rect.x), p.y.saturating_sub(n.rect.y));
            handle.hit_test(
                props,
                state,
                at,
                fusuma_render::Size::new(n.rect.w, n.rect.h),
            )
        } else {
            true
        }
    }

    /// Hosted surface children are painted only inside their nearest surface. Dialogs
    /// are painted separately above it; nested surfaces have their own host layer.
    fn in_host_surface(&self, i: usize, p: Point) -> bool {
        if !self.host_surfaces {
            return true;
        }
        let mut cur = self.nodes[i].parent.map(usize::from);
        while let Some(parent) = cur {
            match self.nodes[parent].kind {
                Kind::Surface { .. } => {
                    return self.nodes[parent].rect.contains(p)
                        && self
                            .root
                            .is_some_and(|root| self.nodes[usize::from(root)].rect.contains(p));
                }
                Kind::Dialog { .. } | Kind::Toast { .. } => return true,
                _ => cur = self.nodes[parent].parent.map(usize::from),
            }
        }
        true
    }

    /// The area that takes a press: the node's own, except a splitter, whose thin bar gets a hold of at least
    /// [`SPLITTER_HIT`] pixels across so a finger can find it.
    fn hit_rect(&self, kind: &Kind, r: fusuma_render::Rect) -> fusuma_render::Rect {
        if !matches!(kind, Kind::Splitter { .. }) {
            if self.hit_min == 0 {
                return r;
            }
            let dx = self.hit_min.saturating_sub(r.w);
            let dy = self.hit_min.saturating_sub(r.h);
            return fusuma_render::Rect::new(
                r.x.saturating_sub((dx / 2) as i32),
                r.y.saturating_sub((dy / 2) as i32),
                r.w.saturating_add(dx),
                r.h.saturating_add(dy),
            );
        }
        let grow = |len: u32| SPLITTER_HIT.saturating_sub(len) / 2;
        // The bar is thin across and long along: widen the thin side.
        if r.w <= r.h {
            let g = grow(r.w);
            fusuma_render::Rect::new(
                r.x.saturating_sub(g as i32),
                r.y,
                r.w.saturating_add(2 * g),
                r.h,
            )
        } else {
            let g = grow(r.h);
            fusuma_render::Rect::new(
                r.x,
                r.y.saturating_sub(g as i32),
                r.w,
                r.h.saturating_add(2 * g),
            )
        }
    }

    /// Whether node `i` is, or is inside, a sticky child of a scroll container.
    fn in_sticky(&self, i: usize) -> bool {
        let mut cur = Some(i);
        while let Some(c) = cur {
            if self.is_sticky_child(c) {
                return true;
            }
            cur = self.nodes[c].parent.map(usize::from);
        }
        false
    }

    /// Whether `p` is inside the viewport of every scroll container above node `i`: a widget scrolled out of
    /// sight cannot be hit.
    pub(crate) fn in_viewports(&self, i: usize, p: Point) -> bool {
        let mut cur = self.nodes[i].parent.map(usize::from);
        while let Some(s) = cur {
            if matches!(self.nodes[s].kind, Kind::Scroll { .. }) && !self.nodes[s].rect.contains(p)
            {
                return false;
            }
            cur = self.nodes[s].parent.map(usize::from);
        }
        true
    }

    /// The container to scroll when the finger or wheel means a column (`x` false) or a row (`x` true), starting from `inner`
    /// and going outwards: the nearest of that kind, or `inner` itself when there is none.
    pub(crate) fn scroll_for(&self, inner: usize, x: bool) -> usize {
        let mut cur = Some(inner);
        while let Some(s) = cur {
            if matches!(self.nodes[s].kind, Kind::Scroll { .. })
                && self.nodes[s].kind.scrolls_x() == x
            {
                return s;
            }
            cur = self.nodes[s].parent.map(usize::from);
        }
        inner
    }

    /// The innermost scroll container under `p`, if any.
    pub(crate) fn scroll_at(&self, p: Point) -> Option<usize> {
        let root = usize::from(self.root?);
        let mut found = None;
        let mut cur = Some(root);
        while let Some(i) = cur {
            if matches!(self.nodes[i].kind, Kind::Scroll { .. })
                && self.nodes[i].rect.contains(p)
                && self.in_viewports(i, p)
                && !self.blocked(i)
            {
                found = Some(i);
            }
            cur = self.preorder_next(i, root);
        }
        found
    }

    /// Makes `new` the hovered widget, and tells the two that changed.
    pub(crate) fn set_hover(&mut self, new: Option<usize>) {
        let new_id = new.map(|i| self.id_of(i));
        if self.hovered == new_id {
            return;
        }
        if let Some(old) = self.hovered.and_then(|id| self.slot(id)) {
            self.nodes[old].set_bit(crate::tree::Node::HOVERED, false);
            self.request(old, Flags::PAINT | Flags::ANIM);
        }
        if let Some(i) = new {
            self.nodes[i].set_bit(crate::tree::Node::HOVERED, true);
            self.request(i, Flags::PAINT | Flags::ANIM);
        }
        self.hovered = new_id;
    }

    pub(crate) fn set_active(&mut self, i: usize, active: bool) {
        if !active {
            self.cancel_custom_press(i);
        }
        if self.nodes[i].active != active {
            self.nodes[i].active = active;
            self.request(i, Flags::PAINT | Flags::ANIM);
        }
    }

    /// What a widget does with an event; true when it took it and the event stops here.
    fn on_pointer(&mut self, i: usize, phase: Phase) -> bool {
        if !self.nodes[i].kind.pressable() {
            return false;
        }
        match phase {
            Phase::Down => {
                if self.nodes[i].disabled_eff {
                    return false;
                }
                self.set_active(i, true);
                self.hierarchy_pressed = self
                    .pointer
                    .filter(|&p| self.hierarchy_disclosure_at(i, p))
                    .map(|_| self.id_of(i));
                if let Some(p) = self.pointer {
                    self.custom_pointer_at(i, crate::custom::PointerEvent::Down(p));
                }
                if let (Some(p), true) = (self.pointer, self.is_slider(i)) {
                    self.slider_to(i, p);
                }
                if let Some(p) = self.pointer {
                    self.pending_y = p.y;
                    self.input_press(i, p.x);
                }
                true
            }
            Phase::Up { inside } => {
                if !self.nodes[i].active {
                    return false;
                }
                if matches!(self.nodes[i].kind, Kind::Custom { .. }) {
                    // The widget gets the release itself and decides what it means: no click is made for it. It lets go
                    // of the press without being told it was cancelled.
                    let at = self
                        .pointer
                        .unwrap_or(Point::new(self.nodes[i].rect.x, self.nodes[i].rect.y));
                    self.custom_pointer_at(i, crate::custom::PointerEvent::Up { at, inside });
                    self.nodes[i].active = false;
                    self.request(i, Flags::PAINT | Flags::ANIM);
                    return true;
                }
                self.set_active(i, false);
                let pressed_disclosure = self.hierarchy_pressed.take() == Some(self.id_of(i));
                if matches!(self.nodes[i].kind, Kind::Splitter { .. }) {
                    let source = self.id_of(i);
                    self.push_action(crate::Action {
                        source,
                        kind: crate::ActionKind::Released,
                    });
                }
                if inside
                    && !self.nodes[i].disabled_eff
                    && !self.is_slider(i)
                    && !matches!(self.nodes[i].kind, Kind::TextInput { .. })
                {
                    let released_disclosure = self
                        .pointer
                        .is_some_and(|p| self.hierarchy_disclosure_at(i, p));
                    if pressed_disclosure && released_disclosure {
                        self.hierarchy_disclose(i);
                    } else if !pressed_disclosure
                        && !released_disclosure
                        && !self.hierarchy_pointer_select(i)
                    {
                        self.activate(i);
                    }
                }
                true
            }
        }
    }

    /// Hands an event to `target`, then to each parent in turn until one takes it.
    fn dispatch(&mut self, target: usize, phase: Phase) {
        let mut cur = Some(target);
        while let Some(i) = cur {
            if self.on_pointer(i, phase) {
                return;
            }
            cur = self.nodes[i].parent.map(usize::from);
        }
    }

    /// The event pass for one pointer event. Changes only state (hover, pressed, queued actions)
    /// and marks what to redo; the passes after it ([`update`](Self::update),
    /// [`advance`](Self::advance), [`paint`](Self::paint)) do the work.
    pub fn pointer(&mut self, event: Pointer) {
        // A press outside an open dialog is a request to close it, and reaches nothing behind it.
        if let Pointer::Down(p) = event
            && let Some(m) = self.modal()
            && !self.nodes[m].rect.contains(p)
        {
            self.pointer = Some(p);
            self.dismiss_modal();
            return;
        }
        match event {
            Pointer::Move(p) => {
                self.pointer = Some(p);
                self.gesture_move(p);
                self.drag_to(p);
                self.drag_scroll(p);
                // A slider that holds the press follows the pointer, even outside its bounds.
                if let Some(held) = self.captured.and_then(|id| self.slot(id))
                    && self.nodes[held].active
                    && self.is_slider(held)
                {
                    self.slider_to(held, p);
                }
                // A custom widget that holds the press follows the pointer too.
                if let Some(held) = self.captured.and_then(|id| self.slot(id))
                    && self.nodes[held].active
                    && matches!(self.nodes[held].kind, Kind::Custom { .. })
                {
                    self.custom_pointer_at(held, crate::custom::PointerEvent::Move(p));
                }
                // A text field that holds the press extends its selection to the pointer.
                if let Some(held) = self.captured.and_then(|id| self.slot(id))
                    && self.nodes[held].active
                {
                    self.pending_y = p.y;
                    self.input_drag(held, p.x);
                }
                // While a scroll waits to be laid out the rows are not where they will be: the hover is worked out
                // after the layout, in `update`.
                if self.shift.is_none() {
                    let h = self.hit(p);
                    self.set_hover(h);
                }
            }
            Pointer::Down(p) => {
                self.pointer = Some(p);
                self.hover_press(p);
                self.gesture_down(p);
                // A press on a container that is flinging or bouncing stops it, and the lift is not a click.
                self.caught = self.catch_motion();
                self.drag = self.scroll_at(p).map(|s| {
                    let at = self.scroll_offset_at(s);
                    Drag {
                        scroll: self.id_of(s),
                        start: p,
                        offset0: at,
                        moving: false,
                        raw: at,
                        last_raw: at,
                        vel: 0,
                    }
                });
                let h = self.hit(p);
                self.set_hover(h);
                if let Some(t) = h {
                    // A touch or a click focuses without showing the ring; a key shows it.
                    self.set_focus(Some(t), false);
                    self.captured = Some(self.id_of(t));
                    self.dispatch(t, Phase::Down);
                }
            }
            Pointer::Up(p) => {
                self.pointer = Some(p);
                self.drag_drop(p);
                self.gesture_end();
                self.hover_release();
                let released = self.drag.take();
                let h = self.hit(p);
                let caught = core::mem::take(&mut self.caught);
                if let Some(held) = self.captured.take().and_then(|id| self.slot(id)) {
                    self.dispatch(
                        held,
                        Phase::Up {
                            inside: h == Some(held) && !caught,
                        },
                    );
                }
                if self.shift.is_none() {
                    self.set_hover(h);
                }
                // A scroll that was dragged goes on by itself, or bounces back from an end.
                if let Some(d) = released.filter(|d| d.moving) {
                    self.release_scroll(d);
                }
            }
            Pointer::Wheel(p, dy) => {
                // The wheel turns a column; a row takes it where no column is under the pointer.
                // (`scroll_for` gives back the one under the pointer when there is no column.)
                let found = self.scroll_at(p).map(|s| self.scroll_for(s, false));
                if let Some(s) = found {
                    self.cancel_motion(s);
                    let at = self.scroll_offset_at(s);
                    let to = self.snap_step(s, at, dy).unwrap_or(at.saturating_add(dy));
                    self.set_scroll(s, if dy == 0 { at } else { to });
                    if self.shift.is_none() {
                        let h = self.hit(p);
                        self.set_hover(h);
                    }
                }
            }
            Pointer::WheelX(p, dx) => {
                let found = self
                    .scroll_at(p)
                    .map(|s| self.scroll_for(s, true))
                    .filter(|&s| self.nodes[s].kind.scrolls_x());
                if let Some(s) = found {
                    self.cancel_motion(s);
                    let at = self.scroll_offset_at(s);
                    let to = self.snap_step(s, at, dx).unwrap_or(at.saturating_add(dx));
                    self.set_scroll(s, if dx == 0 { at } else { to });
                    if self.shift.is_none() {
                        let h = self.hit(p);
                        self.set_hover(h);
                    }
                }
            }
            Pointer::Leave => {
                self.pointer = None;
                self.hover_release();
                self.drag_cancel();
                self.gesture_end();
                self.drag = None;
                if let Some(held) = self.captured.take().and_then(|id| self.slot(id)) {
                    // A press that the pointer walks away from is cancelled, not a click.
                    self.dispatch(held, Phase::Up { inside: false });
                }
                self.set_hover(None);
            }
        }
    }

    /// Whether `id` is a scroll container that runs along a row ([`Tree::scroll_x`]); what it holds may lie past its edge.
    #[must_use]
    pub fn scrolls_along_row(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|i| {
            matches!(self.nodes[i].kind, Kind::Scroll { .. }) && self.nodes[i].kind.scrolls_x()
        })
    }

    /// Whether a wheel turn of `d` pixels over `p` would move something: down a column (`x` false) or along a row (`x` true). A
    /// page that frames the app uses it to keep the turn for itself when the app has nothing to scroll there.
    #[must_use]
    pub fn wheel_moves(&self, p: Point, x: bool, d: i32) -> bool {
        let Some(s) = self.scroll_at(p).map(|s| self.scroll_for(s, x)) else {
            return false;
        };
        // The up and down wheel turns a row where there is no column (as `Pointer::Wheel` does); a sideways one only a row.
        if !matches!(self.nodes[s].kind, Kind::Scroll { .. })
            || (x && !self.nodes[s].kind.scrolls_x())
        {
            return false;
        }
        let now = self.scroll_offset_at(s);
        now.saturating_add(d).clamp(0, self.scroll_max_at(s)) != now
    }

    /// The widget that holds the current press, if any.
    #[must_use]
    pub const fn captured(&self) -> Option<NodeId> {
        self.captured
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DefaultHit;
    struct HalfHit;
    static DEFAULT_HIT: DefaultHit = DefaultHit;
    static HALF_HIT: HalfHit = HalfHit;

    impl crate::Widget for DefaultHit {
        type Props = ();
        type State = ();
        const INTERACTIVE: bool = true;
        fn measure(&self, _: &crate::MeasureCx<'_>, _: &(), _: &()) -> fusuma_render::Size {
            fusuma_render::Size::new(20, 20)
        }
        fn paint(&self, _: &crate::PaintCx<'_, (), ()>, _: &mut dyn crate::Canvas) {}
    }

    impl crate::Widget for HalfHit {
        type Props = u8;
        type State = ();
        const INTERACTIVE: bool = true;
        fn measure(&self, _: &crate::MeasureCx<'_>, _: &u8, _: &()) -> fusuma_render::Size {
            fusuma_render::Size::new(20, 20)
        }
        fn paint(&self, _: &crate::PaintCx<'_, u8, ()>, _: &mut dyn crate::Canvas) {}
        fn hit_test(&self, limit: &u8, _: &(), at: Point, size: fusuma_render::Size) -> bool {
            assert_eq!(size, fusuma_render::Size::new(20, 20));
            at.x >= 0 && at.y >= 0 && at.x < i32::from(*limit) && at.y < 20
        }
    }

    #[test]
    fn custom_hit_shapes_keep_default_rectangles_and_fall_through_overlaps() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let back = t
            .custom(Some(root), &DEFAULT_HIT, (), Style::new())
            .unwrap();
        let front = t.custom(Some(root), &HALF_HIT, 10, Style::new()).unwrap();
        let (back_i, front_i) = (t.slot(back).unwrap(), t.slot(front).unwrap());
        t.nodes[back_i].rect = Rect::new(100, 40, 20, 20);
        t.nodes[front_i].rect = Rect::new(100, 40, 20, 20);
        assert_eq!(t.hit(Point::new(103, 45)), Some(front_i));
        assert_eq!(t.hit(Point::new(115, 45)), Some(back_i));
        t.nodes[front_i].disabled_eff = true;
        assert_eq!(t.hit(Point::new(103, 45)), Some(back_i));
        t.nodes[front_i].disabled_eff = false;
        t.hit_min = 40;
        // The rejected expanded target cannot steal the default target underneath it.
        assert_eq!(t.hit(Point::new(95, 45)), Some(back_i));
    }

    #[test]
    fn custom_hit_shape_never_escapes_its_scroll_viewport() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let back = t
            .custom(Some(root), &DEFAULT_HIT, (), Style::new())
            .unwrap();
        let scroll = t.scroll(Some(root), Style::new()).unwrap();
        let front = t.custom(Some(scroll), &HALF_HIT, 10, Style::new()).unwrap();
        let (back_i, scroll_i, front_i) = (
            t.slot(back).unwrap(),
            t.slot(scroll).unwrap(),
            t.slot(front).unwrap(),
        );
        t.nodes[back_i].rect = Rect::new(100, 40, 20, 20);
        t.nodes[scroll_i].rect = Rect::new(100, 40, 5, 20);
        t.nodes[front_i].rect = Rect::new(100, 40, 20, 20);
        assert_eq!(t.hit(Point::new(103, 45)), Some(front_i));
        assert_eq!(t.hit(Point::new(107, 45)), Some(back_i));
    }

    #[test]
    fn regression_expanded_targets_are_centered_on_both_axes() {
        let mut tree = Tree::<4>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let button = tree
            .button(Some(root), "A", ButtonVariant::Primary)
            .unwrap();
        let i = tree.slot(button).unwrap();
        let kind = tree.nodes[i].kind;
        let original = fusuma_render::Rect::new(100, 100, 30, 31);
        assert_eq!(tree.hit_rect(&kind, original), original);
        tree.hit_min = 48;
        assert_eq!(
            tree.hit_rect(&kind, original),
            fusuma_render::Rect::new(91, 92, 48, 48)
        );
    }

    #[test]
    fn a_splitter_at_the_end_of_the_coordinates_grows_without_overflow() {
        // Found by the `ui` fuzz target: a bar at the very left or top of `i32`.
        let k = Kind::Splitter { permille: 500 };
        let tree = Tree::<4>::new();
        let r = tree.hit_rect(&k, fusuma_render::Rect::new(i32::MIN, 0, 1, 40));
        assert_eq!(
            (r.x, r.w),
            (i32::MIN, 1 + 2 * (SPLITTER_HIT.saturating_sub(1) / 2))
        );
        let r = tree.hit_rect(&k, fusuma_render::Rect::new(0, i32::MIN, 40, 1));
        assert_eq!(r.y, i32::MIN);
    }
    use crate::theme::{ButtonVariant, TextRole, Theme};
    use crate::tree::{ActionKind, Style};
    use fusuma_render::Rect;
    use sumie::Rgba;

    fn screen() -> Rgba {
        sumie::new(8, 8).unwrap()
    }

    /// A column with a heading and two buttons, laid out in a 200 x 200 area.
    fn app() -> (Tree<8>, NodeId, NodeId, NodeId) {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new().gap(10)).unwrap();
        let title = t.label(Some(root), "Title", TextRole::Title).unwrap();
        let a = t.button(Some(root), "A", ButtonVariant::Primary).unwrap();
        let b = t.button(Some(root), "B", ButtonVariant::Secondary).unwrap();
        t.update(&screen(), &Theme::DARK, Rect::new(0, 0, 200, 200));
        (t, title, a, b)
    }

    fn centre<const N: usize>(t: &Tree<N>, id: NodeId) -> Point {
        let r = t.rect(id).unwrap();
        Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32)
    }

    #[test]
    fn a_press_and_release_on_a_button_is_a_click() {
        let (mut t, _, a, _) = app();
        let p = centre(&t, a);
        t.pointer(Pointer::Down(p));
        assert!(t.is_active(a) && t.is_hovered(a) && t.captured() == Some(a));
        assert_eq!(t.pop_action(), None, "nothing until the release");
        t.pointer(Pointer::Up(p));
        assert!(!t.is_active(a) && t.captured().is_none());
        let action = t.pop_action().unwrap();
        assert_eq!((action.source, action.kind), (a, ActionKind::Clicked));
        assert_eq!(t.pop_action(), None);
    }

    #[test]
    fn releasing_somewhere_else_is_not_a_click_and_still_lets_go() {
        let (mut t, _, a, b) = app();
        t.pointer(Pointer::Down(centre(&t, a)));
        t.pointer(Pointer::Move(centre(&t, b)));
        assert!(t.is_active(a), "the press stays on the button that got it");
        assert!(t.is_hovered(b) && !t.is_hovered(a));
        t.pointer(Pointer::Up(centre(&t, b)));
        assert!(!t.is_active(a) && !t.is_active(b));
        assert_eq!(
            t.pop_action(),
            None,
            "B did not get the press, A did not get the release"
        );
    }

    #[test]
    fn pressing_on_nothing_clicks_nothing() {
        let (mut t, title, _, _) = app();
        t.pointer(Pointer::Down(centre(&t, title)));
        t.pointer(Pointer::Up(centre(&t, title)));
        t.pointer(Pointer::Down(Point::new(-50, 900)));
        t.pointer(Pointer::Up(Point::new(-50, 900)));
        assert_eq!(t.pop_action(), None);
        assert!(t.captured().is_none());
    }

    #[test]
    fn hover_follows_the_pointer_and_leaving_clears_it() {
        let (mut t, _, a, b) = app();
        t.pointer(Pointer::Move(centre(&t, a)));
        assert!(t.is_hovered(a) && !t.is_hovered(b));
        t.pointer(Pointer::Move(centre(&t, b)));
        assert!(!t.is_hovered(a) && t.is_hovered(b));
        t.pointer(Pointer::Leave);
        assert!(!t.is_hovered(a) && !t.is_hovered(b));
    }

    #[test]
    fn leaving_during_a_press_cancels_it() {
        let (mut t, _, a, _) = app();
        t.pointer(Pointer::Down(centre(&t, a)));
        t.pointer(Pointer::Leave);
        assert!(!t.is_active(a) && t.captured().is_none());
        t.pointer(Pointer::Up(centre(&t, a)));
        assert_eq!(t.pop_action(), None);
    }

    #[test]
    fn a_touch_sequence_taps_a_button_and_leaves_nothing_hovered() {
        let (mut t, _, a, _) = app();
        let p = centre(&t, a);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            t.pointer(e);
        }
        assert!(t.pop_action().is_some());
        assert!(!t.is_hovered(a) && !t.is_active(a));
    }

    #[test]
    fn disabled_buttons_ignore_the_pointer() {
        let (mut t, _, a, b) = app();
        t.set_enabled(a, false);
        t.update(&screen(), &Theme::DARK, Rect::new(0, 0, 200, 200));
        t.pointer(Pointer::Move(centre(&t, a)));
        assert!(!t.is_hovered(a));
        t.pointer(Pointer::Down(centre(&t, a)));
        t.pointer(Pointer::Up(centre(&t, a)));
        assert_eq!(t.pop_action(), None);
        t.pointer(Pointer::Down(centre(&t, b)));
        t.pointer(Pointer::Up(centre(&t, b)));
        assert_eq!(t.pop_action().unwrap().source, b);
    }

    #[test]
    fn disabling_a_button_mid_press_cancels_the_press() {
        let (mut t, _, a, _) = app();
        let p = centre(&t, a);
        t.pointer(Pointer::Down(p));
        t.set_enabled(a, false);
        t.update(&screen(), &Theme::DARK, Rect::new(0, 0, 200, 200));
        assert!(!t.is_active(a) && t.captured().is_none());
        t.pointer(Pointer::Up(p));
        assert_eq!(t.pop_action(), None);
    }

    #[test]
    fn removing_the_pressed_button_is_harmless() {
        let (mut t, _, a, _) = app();
        let p = centre(&t, a);
        t.pointer(Pointer::Down(p));
        t.remove(a);
        assert!(t.captured().is_none());
        t.pointer(Pointer::Up(p));
        assert_eq!(t.pop_action(), None);
    }

    #[test]
    fn a_layout_change_under_a_still_pointer_moves_the_hover() {
        let (mut t, _, a, b) = app();
        let over_b = centre(&t, b);
        t.pointer(Pointer::Move(over_b));
        assert!(t.is_hovered(b));
        // Remove A: B moves up, so the pointer is now over empty space below it.
        t.remove(a);
        t.update(&screen(), &Theme::DARK, Rect::new(0, 0, 200, 200));
        assert!(!t.is_hovered(b), "B moved out from under the pointer");
        // Put a button under the pointer again.
        let root = t.root().unwrap();
        let c = t.button(Some(root), "C", ButtonVariant::Primary).unwrap();
        t.update(&screen(), &Theme::DARK, Rect::new(0, 0, 200, 200));
        t.pointer(Pointer::Move(centre(&t, c)));
        assert!(t.is_hovered(c));
    }

    #[test]
    fn events_on_an_empty_tree_do_nothing() {
        let mut t = Tree::<2>::new();
        for e in [
            Pointer::Down(Point::new(1, 1)),
            Pointer::Move(Point::new(1, 1)),
            Pointer::Up(Point::new(1, 1)),
            Pointer::Leave,
        ] {
            t.pointer(e);
        }
        assert_eq!(t.pop_action(), None);
    }

    #[test]
    fn an_unhandled_event_bubbles_to_the_parent_chain() {
        // Only buttons take pointer events today; this checks that the walk up ends at the root
        // without taking anything and without panicking, from a deep node.
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let row = t.row(Some(root), Style::new()).unwrap();
        let label = t.label(Some(row), "x", TextRole::Body).unwrap();
        let i = t.slot(label).unwrap();
        t.dispatch(i, Phase::Down);
        t.dispatch(i, Phase::Up { inside: true });
        assert_eq!(t.pop_action(), None);
    }
}
