//! A node that moves by a spring: it is told where it should be, and the toolkit carries it there with physics (stiffness,
//! damping, mass), from wherever it is and at whatever speed it has, so a new target in mid-flight bends the motion and never
//! jumps. The node owns the spring: the app's `view` runs once for the new target, not once a frame.

use fusuma_anim::{Fx, Spring, SpringConfig};
use fusuma_render::{Measure, Rect};

use crate::theme::Theme;
use crate::tree::{NodeId, Tree};

/// How many nodes can be on a spring at once.
pub const MAX_SPRINGS: usize = 8;

/// How long a node takes to fade as it arrives or leaves, in milliseconds.
const FADE_MS: u32 = 200;

/// The longest a spring is stepped in one go, in milliseconds (the spring itself takes at most this much per call).
const STEP_MS: u32 = 50;

/// Where some children were: see [`Tree::flip_begin`].
#[derive(Clone, Copy, Debug)]
pub struct Flip {
    at: [Option<(NodeId, i32, i32)>; MAX_SPRINGS],
}

/// A node on a spring.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeSpring {
    node: NodeId,
    x: Spring,
    y: Spring,
    to: (i32, i32),
    /// Hide the node when it has arrived (it is leaving).
    hide_after: bool,
}

impl<const N: usize> Tree<N> {
    /// Moves node `id` to `target` (pixels from where its parent puts it) on a spring made from `config`: from where it is
    /// now, with the speed it has if it is already moving. A node whose target is where it is does not start.
    pub fn animate_to(&mut self, id: NodeId, target: (i32, i32), config: SpringConfig) {
        let Some(i) = self.slot(id) else { return };
        if let Some(s) = self.springs.iter_mut().flatten().find(|s| s.node == id) {
            s.x.set_target(Fx::from_int(target.0));
            s.y.set_target(Fx::from_int(target.1));
            s.to = target;
            // Called again, it is going somewhere to stay.
            s.hide_after = false;
            return;
        }
        let now = {
            let (x, y) = self.nodes[i].shift;
            (i32::from(x), i32::from(y))
        };
        if now == target {
            return;
        }
        let slot = self
            .springs
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| {
                // All busy: the oldest is put where it was going, and its place taken.
                if let Some(old) = self.springs[0].take() {
                    self.arrive(old.node, old.to, old.hide_after);
                }
                0
            });
        let mut x = Spring::new(config, Fx::from_int(now.0));
        let mut y = Spring::new(config, Fx::from_int(now.1));
        x.set_target(Fx::from_int(target.0));
        y.set_target(Fx::from_int(target.1));
        self.springs[slot] = Some(NodeSpring {
            node: id,
            x,
            y,
            to: target,
            hide_after: false,
        });
    }

    /// Shows node `id` and brings it in: from `from` (pixels from where its parent puts it) to its place, on a spring made from
    /// `config`. A node that is already shown starts from where it is, as [`animate_to`](Self::animate_to) does not jump.
    pub fn animate_in(&mut self, id: NodeId, from: (i32, i32), config: SpringConfig) {
        self.set_hidden(id, false);
        self.fade_from_to(id, 0, 255, FADE_MS);
        self.set_offset(id, from);
        self.animate_to(id, (0, 0), config);
    }

    /// Takes node `id` away: to `to` on a spring made from `config`, and hidden when it has got there (it keeps what it holds,
    /// and [`animate_in`](Self::animate_in) brings it back). Moving it again with [`animate_to`](Self::animate_to) before it has
    /// got there keeps it.
    pub fn animate_out(&mut self, id: NodeId, to: (i32, i32), config: SpringConfig) {
        self.animate_to(id, to, config);
        self.fade_to(id, 0, FADE_MS);
        match self.springs.iter_mut().flatten().find(|s| s.node == id) {
            Some(s) => s.hide_after = true,
            // It is there already: nothing to wait for.
            None => self.arrive(id, to, true),
        }
    }

    /// Whether node `id` is on its way out ([`animate_out`](Self::animate_out)) and not yet hidden.
    #[must_use]
    pub fn is_leaving(&self, id: NodeId) -> bool {
        self.springs
            .iter()
            .flatten()
            .any(|s| s.node == id && s.hide_after)
    }

    /// Puts node `id` where it was going; hidden, and back in its place, when it was leaving.
    fn arrive(&mut self, id: NodeId, at: (i32, i32), hide: bool) {
        if hide {
            self.set_offset(id, (0, 0));
            self.set_hidden(id, true);
            // Back to full for when it is shown again.
            self.drop_fade(id);
        } else {
            self.set_offset(id, at);
        }
    }

    /// Notes where the children of `parent` are (the first [`MAX_SPRINGS`] of them), before something changes their order or
    /// size. Then change the tree and call [`flip_end`](Self::flip_end).
    #[must_use]
    pub fn flip_begin(&self, parent: NodeId) -> Flip {
        let mut f = Flip {
            at: [None; MAX_SPRINGS],
        };
        for (slot, c) in f.at.iter_mut().zip(self.children(parent)) {
            if let Some(r) = self.rect(c) {
                *slot = Some((c, r.x, r.y));
            }
        }
        f
    }

    /// Lays the tree out again and slides every noted node that has moved from where it was to where it is now, on a spring
    /// made from `config` (a layout animation, "FLIP": first, last, invert, play).
    pub fn flip_end<M: Measure>(
        &mut self,
        flip: &Flip,
        renderer: &M,
        theme: &Theme,
        bounds: Rect,
        config: SpringConfig,
    ) {
        self.update(renderer, theme, bounds);
        self.flip_pending = Some((*flip, config));
        self.flip_apply();
        self.update(renderer, theme, bounds);
    }

    /// Notes where these nodes are (the first [`MAX_SPRINGS`] of them), wherever they are in the tree: the start of a move that
    /// changes their parent, as [`flip_begin`](Self::flip_begin) is for one that changes their order.
    #[must_use]
    pub fn flip_begin_nodes(&self, ids: &[NodeId]) -> Flip {
        let mut f = Flip {
            at: [None; MAX_SPRINGS],
        };
        for (slot, id) in f.at.iter_mut().zip(ids) {
            if let Some(r) = self.rect(*id) {
                *slot = Some((*id, r.x, r.y));
            }
        }
        f
    }

    /// A shared element: moves node `id` into `parent` before `before` (see [`reparent`](Self::reparent)) and has it **travel**
    /// there from where it was on a spring made from `config`, instead of appearing in its new place. The next
    /// [`update`](Self::update) starts it. Returns false, and changes nothing, when it cannot be moved. While it travels it is
    /// drawn inside its new parent (and clipped by it).
    pub fn move_shared(
        &mut self,
        id: NodeId,
        parent: NodeId,
        before: Option<NodeId>,
        config: SpringConfig,
    ) -> bool {
        let flip = self.flip_begin_nodes(&[id]);
        if !self.reparent(id, parent, before) {
            return false;
        }
        self.flip_pending = Some((flip, config));
        true
    }

    /// Like [`flip_begin`](Self::flip_begin) and [`flip_end`](Self::flip_end) in one step for a tree that is rebuilt from a
    /// description (a reactive view): notes the children of `parent` now, and the next [`update`](Self::update), after the
    /// tree has been changed, slides the ones that moved. One parent at a time can wait; a second call replaces the first.
    pub fn flip_arm(&mut self, parent: NodeId, config: SpringConfig) {
        self.flip_pending = Some((self.flip_begin(parent), config));
    }

    /// Slides the nodes of an armed flip from where they were to where the layout has put them. True when there was one.
    pub(crate) fn flip_apply(&mut self) -> bool {
        let Some((flip, config)) = self.flip_pending.take() else {
            return false;
        };
        for &(id, x, y) in flip.at.iter().flatten() {
            let Some(r) = self.rect(id) else { continue };
            let (sx, sy) = self.slide_offset(id).unwrap_or((0, 0));
            let from = (x - (r.x - sx), y - (r.y - sy));
            if from == (sx, sy) {
                continue;
            }
            self.set_offset(id, from);
            self.animate_to(id, (0, 0), config);
        }
        true
    }

    /// Puts node `id` at `offset` at once, and stops any spring it was on.
    pub fn set_offset(&mut self, id: NodeId, offset: (i32, i32)) {
        let Some(i) = self.slot(id) else { return };
        for s in &mut self.springs {
            if s.is_some_and(|s| s.node == id) {
                *s = None;
            }
        }
        self.set_shift(i, offset);
    }

    /// Moves the springs on by `dt_ms`. True while one is moving.
    pub(crate) fn advance_springs(&mut self, theme: &Theme, dt_ms: u32) -> bool {
        // With no motion (a budget of none) everything is where it is going, at once.
        let instant = theme.motion.normal_ms == 0;
        for k in 0..MAX_SPRINGS {
            let Some(mut s) = self.springs[k] else {
                continue;
            };
            let Some(i) = self.slot(s.node) else {
                self.springs[k] = None;
                continue;
            };
            let mut moving = !instant;
            if moving {
                let mut left = dt_ms;
                while left > 0 && moving {
                    let step = left.min(STEP_MS);
                    let (a, b) = (s.x.step(step), s.y.step(step));
                    moving = a || b;
                    left -= step;
                }
            }
            if moving {
                let round = |v: Fx| v.round();
                self.set_shift(i, (round(s.x.position()), round(s.y.position())));
                self.springs[k] = Some(s);
            } else {
                // At rest: exactly on the target, and done.
                self.springs[k] = None;
                self.arrive(s.node, s.to, s.hide_after);
            }
        }
        self.springs.iter().any(Option::is_some)
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::{Probe, Rect, Renderer};
    use fusuma_render_vello_cpu::VelloCpu;

    use super::*;
    use crate::theme::ButtonVariant;
    use crate::tree::{CrossAlign, Style};

    const THEME: Theme = crate::theme::BITMAP_TEST;
    const BOUNDS: Rect = Rect::new(0, 0, 200, 120);

    fn screen() -> VelloCpu {
        fusuma_render_vello_cpu::new(200, 120).unwrap()
    }

    fn page() -> (Tree<8>, NodeId) {
        let mut t = Tree::<8>::new();
        let root = t
            .column(None, Style::new().padding(10).align(CrossAlign::Start))
            .unwrap();
        let b = t.button(Some(root), "Go", ButtonVariant::Primary).unwrap();
        t.update(&screen(), &THEME, BOUNDS);
        (t, b)
    }

    fn x_of(t: &mut Tree<8>, b: NodeId) -> i32 {
        t.update(&screen(), &THEME, BOUNDS);
        t.rect(b).unwrap().x
    }

    #[test]
    fn a_node_is_carried_to_its_target_and_ends_exactly_on_it_and_asks_for_no_more_frames() {
        let (mut t, b) = page();
        let home = x_of(&mut t, b);
        t.animate_to(b, (80, 0), SpringConfig::STIFF);
        assert!(t.needs_frame());
        let mut xs = vec![home];
        for _ in 0..400 {
            if !t.advance(&THEME, 16) {
                break;
            }
            xs.push(x_of(&mut t, b));
        }
        let end = x_of(&mut t, b);
        assert_eq!(end, home + 80, "exactly on the target");
        assert!(xs.len() > 4, "it took several frames: {xs:?}");
        assert!(
            xs[1] > home && xs[1] < home + 80,
            "a spring starts moving at once: {xs:?}"
        );
        t.paint_frame(&mut screen(), &THEME, BOUNDS).unwrap();
        assert!(
            !t.needs_frame() && !t.advance(&THEME, 16),
            "and then nothing is moving"
        );
    }

    #[test]
    fn a_bouncy_spring_overshoots_and_a_stiff_one_does_not() {
        let peak = |cfg: SpringConfig| {
            let (mut t, b) = page();
            let home = x_of(&mut t, b);
            t.animate_to(b, (60, 0), cfg);
            let mut peak = 0;
            while t.advance(&THEME, 16) {
                peak = peak.max(x_of(&mut t, b) - home);
            }
            peak
        };
        assert!(
            peak(SpringConfig::WOBBLY) > 66,
            "wobbly overshoots: {}",
            peak(SpringConfig::WOBBLY)
        );
        assert!(
            peak(SpringConfig::EFFECTS) <= 61,
            "effects do not: {}",
            peak(SpringConfig::EFFECTS)
        );
    }

    #[test]
    fn a_new_target_in_flight_bends_the_motion_and_never_jumps() {
        let (mut t, b) = page();
        let home = x_of(&mut t, b);
        t.animate_to(b, (100, 0), SpringConfig::GENTLE);
        for _ in 0..10 {
            t.advance(&THEME, 16);
        }
        let before = x_of(&mut t, b);
        assert!(before > home + 5 && before < home + 100);
        t.animate_to(b, (0, 0), SpringConfig::GENTLE);
        assert_eq!(
            x_of(&mut t, b),
            before,
            "the target changed, the node did not"
        );
        // The node was moving right: with its speed kept it carries on for a moment before it turns round.
        t.advance(&THEME, 16);
        assert!(
            x_of(&mut t, b) >= before,
            "momentum is kept: {} after {before}",
            x_of(&mut t, b)
        );
        let mut last = x_of(&mut t, b);
        let mut max_jump = 0;
        while t.advance(&THEME, 16) {
            let x = x_of(&mut t, b);
            max_jump = max_jump.max((x - last).abs());
            last = x;
        }
        assert!(max_jump < 25, "no frame jumps: {max_jump}");
        assert_eq!(x_of(&mut t, b), home, "and it came back");
    }

    #[test]
    fn what_is_drawn_on_the_way_is_what_a_full_redraw_draws() {
        let (mut t, b) = page();
        let mut s = screen();
        s.clear(THEME.colors.background).unwrap();
        t.paint(&mut s, &THEME).unwrap();
        let _ = t.take_damage();
        t.animate_to(b, (70, 30), SpringConfig::SPATIAL);
        let mut frames = 0;
        loop {
            let moving = t.advance(&THEME, 16);
            t.update(&s, &THEME, BOUNDS);
            if let Some(d) = t.take_damage_in(BOUNDS) {
                s.save().unwrap();
                s.clip(d).unwrap();
                s.clear(THEME.colors.background).unwrap();
                t.paint_region(&mut s, &THEME, d).unwrap();
                s.restore().unwrap();
            }
            let mut full = screen();
            full.clear(THEME.colors.background).unwrap();
            t.paint(&mut full, &THEME).unwrap();
            for y in (0..120).step_by(3) {
                for x in (0..200).step_by(3) {
                    assert_eq!(
                        s.pixel(x, y),
                        full.pixel(x, y),
                        "frame {frames} at ({x}, {y})"
                    );
                }
            }
            frames += 1;
            if !moving || frames > 300 {
                break;
            }
        }
        assert!(frames > 5);
    }

    #[test]
    fn a_paint_nobody_can_see_is_answered_and_asks_for_no_more_frames() {
        // A button below the bottom edge: a change to it (a focus ring) asks for a paint but damages nothing on the screen.
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new().gap(4)).unwrap();
        let top = t.button(Some(root), "top", ButtonVariant::Primary).unwrap();
        let below = t
            .button(Some(root), "below", ButtonVariant::Primary)
            .unwrap();
        let small = Rect::new(0, 0, 200, 40);
        t.update(&screen(), &THEME, small);
        t.paint_frame(&mut screen(), &THEME, small).unwrap();
        assert!(!t.needs_frame());
        let seen = t.rect(top).unwrap();
        let hidden = t.rect(below).unwrap();
        assert!(hidden.y >= 40 && seen.y < 40, "{seen:?} {hidden:?}");
        t.set_variant(below, ButtonVariant::Secondary);
        assert!(t.needs_frame(), "the change asked for a paint");
        t.update(&screen(), &THEME, small);
        let shown = t.paint_frame(&mut screen(), &THEME, small).unwrap();
        assert_eq!(shown, None, "nothing on the screen changed");
        assert!(
            !t.needs_frame(),
            "and the request is answered: no frame for ever"
        );
    }

    #[test]
    fn no_motion_budget_puts_it_there_at_once_and_odd_calls_are_harmless() {
        let (mut t, b) = page();
        let home = x_of(&mut t, b);
        let off = THEME.with_motion(crate::MotionBudget::Off);
        t.animate_to(b, (40, 0), SpringConfig::WOBBLY);
        assert!(!t.advance(&off, 0));
        assert_eq!(x_of(&mut t, b), home + 40);
        // A target where it already is does not start a spring; a stale handle is ignored; set_offset stops one.
        t.paint_frame(&mut screen(), &THEME, BOUNDS).unwrap();
        t.animate_to(b, (40, 0), SpringConfig::WOBBLY);
        assert!(!t.needs_frame());
        t.animate_to(b, (0, 0), SpringConfig::WOBBLY);
        t.set_offset(b, (9, 0));
        assert!(!t.advance(&THEME, 16));
        assert_eq!(x_of(&mut t, b), home + 9);
        let gone = b;
        t.remove(gone);
        t.animate_to(gone, (5, 5), SpringConfig::GENTLE);
        t.set_offset(gone, (1, 1));
        assert!(!t.advance(&THEME, 16));
    }

    #[test]
    fn more_springs_than_room_finish_the_oldest_where_it_was_going() {
        let mut t = Tree::<16>::new();
        let root = t.column(None, Style::new()).unwrap();
        let nodes: Vec<NodeId> = (0..MAX_SPRINGS + 2)
            .map(|_| t.button(Some(root), "x", ButtonVariant::Primary).unwrap())
            .collect();
        for (k, n) in nodes.iter().enumerate() {
            t.animate_to(*n, (10 + k as i32, 0), SpringConfig::STIFF);
        }
        assert_eq!(
            t.slide_offset(nodes[0]),
            Some((10, 0)),
            "the first was put at its target"
        );
        while t.advance(&THEME, 16) {}
        for (k, n) in nodes.iter().enumerate() {
            assert_eq!(t.slide_offset(*n), Some((10 + k as i32, 0)));
        }
    }

    fn row() -> (Tree<8>, NodeId, [NodeId; 3]) {
        let mut t = Tree::<8>::new();
        let root = t.row(None, Style::new().padding(4).gap(6)).unwrap();
        let ids = ["A", "B", "C"].map(|l| t.button(Some(root), l, ButtonVariant::Primary).unwrap());
        t.update(&screen(), &THEME, BOUNDS);
        (t, root, ids)
    }

    #[test]
    fn a_reordered_row_slides_from_the_old_places_and_ends_in_the_new_ones() {
        let (mut t, root, [a, b, c]) = row();
        let old = [a, b, c].map(|n| t.rect(n).unwrap().x);
        let flip = t.flip_begin(root);
        t.move_before(c, Some(a));
        t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::SPATIAL);
        // Nothing has moved on screen yet.
        assert_eq!([a, b, c].map(|n| t.rect(n).unwrap().x), old);
        assert!(t.needs_frame());
        let mut mid = false;
        for _ in 0..600 {
            if !t.advance(&THEME, 16) {
                break;
            }
            t.update(&screen(), &THEME, BOUNDS);
            mid |= t.rect(c).unwrap().x < old[2] && t.rect(c).unwrap().x > old[0];
        }
        assert!(mid, "c travelled through the places between");
        t.update(&screen(), &THEME, BOUNDS);
        let (xa, xb, xc) = (
            t.rect(a).unwrap().x,
            t.rect(b).unwrap().x,
            t.rect(c).unwrap().x,
        );
        assert!(xc < xa && xa < xb, "c, a, b: {xc} {xa} {xb}");
        assert_eq!(xc, old[0], "c is first now");
        assert_eq!(t.slide_offset(c), Some((0, 0)));
        assert!(!t.advance(&THEME, 16));
    }

    #[test]
    fn nodes_that_did_not_move_do_not_start_and_a_change_of_size_slides_the_ones_after() {
        let (mut t, root, [a, b, c]) = row();
        let flip = t.flip_begin(root);
        t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::SPATIAL);
        assert!(!t.advance(&THEME, 16), "nothing changed");
        let flip = t.flip_begin(root);
        t.set_text(a, "A much longer label");
        t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::SPATIAL);
        assert_eq!(t.slide_offset(a), Some((0, 0)));
        let (ob, oc) = (t.slide_offset(b).unwrap().0, t.slide_offset(c).unwrap().0);
        assert!(
            ob < 0 && oc < 0 && oc == ob,
            "b and c start where they were: {ob} {oc}"
        );
        while t.advance(&THEME, 16) {}
        assert_eq!(t.slide_offset(b), Some((0, 0)));
    }

    #[test]
    fn more_children_than_springs_are_only_noted_up_to_the_limit() {
        let mut t = Tree::<16>::new();
        let root = t.row(None, Style::new()).unwrap();
        let ids: Vec<NodeId> = (0..MAX_SPRINGS + 3)
            .map(|_| t.button(Some(root), "x", ButtonVariant::Primary).unwrap())
            .collect();
        t.update(&screen(), &THEME, BOUNDS);
        let flip = t.flip_begin(root);
        t.move_before(ids[ids.len() - 1], Some(ids[0]));
        t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::STIFF);
        assert!(t.slide_offset(ids[1]).unwrap().0 != 0);
        assert!(
            t.slide_offset(ids[7]).unwrap().0 != 0,
            "the eighth is noted"
        );
        assert_eq!(
            t.slide_offset(*ids.last().unwrap()),
            Some((0, 0)),
            "the ninth and after are not noted"
        );
    }

    #[test]
    fn a_second_flip_in_mid_flight_starts_from_where_the_nodes_are_and_a_no_op_flip_changes_nothing()
     {
        let run = |noop: bool| {
            let (mut t, root, [a, b, c]) = row();
            let flip = t.flip_begin(root);
            t.move_before(c, Some(a));
            t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::SPATIAL);
            for _ in 0..5 {
                t.advance(&THEME, 16);
                t.update(&screen(), &THEME, BOUNDS);
            }
            let before = [a, b, c].map(|n| t.rect(n).unwrap().x);
            if noop {
                let flip = t.flip_begin(root);
                t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::SPATIAL);
                assert_eq!([a, b, c].map(|n| t.rect(n).unwrap().x), before, "no jump");
            }
            let mut xs = vec![];
            for _ in 0..8 {
                t.advance(&THEME, 16);
                t.update(&screen(), &THEME, BOUNDS);
                xs.push([a, b, c].map(|n| t.rect(n).unwrap().x));
            }
            // And a real second change, in mid-flight, does not jump either.
            let flip = t.flip_begin(root);
            t.move_before(b, Some(c));
            t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::SPATIAL);
            let after = [a, b, c].map(|n| t.rect(n).unwrap().x);
            assert_eq!(after, *xs.last().unwrap(), "no jump at the second change");
            xs
        };
        assert_eq!(
            run(true),
            run(false),
            "the same path with or without a no-op flip"
        );
    }

    #[test]
    fn a_column_slides_up_and_down() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new().padding(4)).unwrap();
        let [a, b] = ["A", "B"].map(|l| t.button(Some(root), l, ButtonVariant::Primary).unwrap());
        t.update(&screen(), &THEME, BOUNDS);
        let (ya, yb) = (t.rect(a).unwrap().y, t.rect(b).unwrap().y);
        let flip = t.flip_begin(root);
        t.move_before(b, Some(a));
        t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::SPATIAL);
        assert_eq!((t.rect(a).unwrap().y, t.rect(b).unwrap().y), (ya, yb));
        assert_eq!(t.slide_offset(a).unwrap().0, 0);
        assert!(t.slide_offset(a).unwrap().1 < 0 && t.slide_offset(b).unwrap().1 > 0);
        for _ in 0..4 {
            t.advance(&THEME, 16);
            t.update(&screen(), &THEME, BOUNDS);
        }
        let mid = (t.rect(a).unwrap().y, t.rect(b).unwrap().y);
        let flip = t.flip_begin(root);
        t.move_before(a, Some(b));
        t.flip_end(&flip, &screen(), &THEME, BOUNDS, SpringConfig::SPATIAL);
        assert_eq!((t.rect(a).unwrap().y, t.rect(b).unwrap().y), mid, "no jump");
        t.move_before(b, Some(a));
        t.update(&screen(), &THEME, BOUNDS);
        while t.advance(&THEME, 16) {}
        t.update(&screen(), &THEME, BOUNDS);
        assert_eq!((t.rect(b).unwrap().y, t.rect(a).unwrap().y), (ya, yb));
    }

    #[test]
    fn a_node_that_leaves_slides_off_and_is_hidden_when_it_has_gone_and_comes_back_in() {
        let (mut t, root, [a, b, c]) = row();
        let home = t.rect(c).unwrap().x;
        t.animate_out(c, (120, 0), SpringConfig::STIFF);
        assert!(!t.is_hidden(c), "it is on its way, not gone");
        t.advance(&THEME, 16);
        t.update(&screen(), &THEME, BOUNDS);
        assert!(t.rect(c).unwrap().x > home, "it slides");
        while t.advance(&THEME, 16) {}
        assert!(t.is_hidden(c), "gone");
        assert!(!t.is_hidden(a) && !t.is_hidden(b) && !t.is_hidden(root));
        assert_eq!(
            t.slide_offset(c),
            Some((0, 0)),
            "and back in its place for later"
        );
        // It comes in from the side and ends where it was.
        t.animate_in(c, (-100, 0), SpringConfig::STIFF);
        assert!(!t.is_hidden(c));
        t.update(&screen(), &THEME, BOUNDS);
        assert!(
            t.rect(c).unwrap().x < home,
            "it starts at the left: {}",
            t.rect(c).unwrap().x
        );
        while t.advance(&THEME, 16) {}
        t.update(&screen(), &THEME, BOUNDS);
        assert_eq!(t.rect(c).unwrap().x, home);
    }

    #[test]
    fn a_leaving_node_that_is_called_back_stays_and_one_that_is_already_there_goes_at_once() {
        let (mut t, _, [a, b, _]) = row();
        t.animate_out(a, (200, 0), SpringConfig::GENTLE);
        for _ in 0..5 {
            t.advance(&THEME, 16);
        }
        t.animate_to(a, (0, 0), SpringConfig::GENTLE);
        while t.advance(&THEME, 16) {}
        assert!(!t.is_hidden(a), "called back, it did not go");
        t.animate_out(b, (0, 0), SpringConfig::GENTLE);
        assert!(t.is_hidden(b), "nowhere to slide to: gone at once");
    }

    #[test]
    fn a_leaving_node_whose_spring_is_taken_for_another_still_goes() {
        let mut t = Tree::<16>::new();
        let root = t.row(None, Style::new()).unwrap();
        let ids: Vec<NodeId> = (0..MAX_SPRINGS + 1)
            .map(|_| t.button(Some(root), "x", ButtonVariant::Primary).unwrap())
            .collect();
        t.animate_out(ids[0], (50, 0), SpringConfig::STIFF);
        for n in &ids[1..MAX_SPRINGS] {
            t.animate_to(*n, (5, 0), SpringConfig::STIFF);
        }
        // The ninth takes the first one's spring.
        t.animate_to(ids[MAX_SPRINGS], (5, 0), SpringConfig::STIFF);
        assert!(t.is_hidden(ids[0]), "put where it was going: gone");
    }

    #[test]
    fn with_no_motion_a_leaving_node_is_gone_at_the_next_frame() {
        let (mut t, _, [a, ..]) = row();
        let mut calm = THEME;
        calm.motion.normal_ms = 0;
        t.animate_out(a, (90, 0), SpringConfig::STIFF);
        t.advance(&calm, 16);
        assert!(t.is_hidden(a));
    }

    #[test]
    fn a_node_that_leaves_dissolves_as_it_slides_and_one_that_arrives_comes_up_from_nothing() {
        let (mut t, _, [a, ..]) = row();
        let i = t.slot(a).unwrap();
        t.animate_out(a, (200, 0), SpringConfig::GENTLE);
        t.advance(&THEME, 100);
        let mid = t.fade_of(i).unwrap();
        assert!(mid < 255 && mid > 0, "half way: {mid}");
        while t.advance(&THEME, 16) {}
        assert!(t.is_hidden(a));
        assert_eq!(
            t.fade_of(i),
            None,
            "full again for the next time it is shown"
        );
        t.animate_in(a, (-50, 0), SpringConfig::GENTLE);
        assert_eq!(t.fade_of(i), Some(0), "it starts from nothing");
        while t.advance(&THEME, 16) {}
        assert_eq!(t.fade_of(i), None, "and ends as it is");
    }

    fn two_columns() -> (Tree<16>, NodeId, [NodeId; 2], NodeId, NodeId) {
        let mut t = Tree::<16>::new();
        let root = t.row(None, Style::new().padding(4).gap(40)).unwrap();
        let left = t.column(Some(root), Style::new().gap(4)).unwrap();
        let right = t.column(Some(root), Style::new().gap(4)).unwrap();
        let a = t.button(Some(left), "A", ButtonVariant::Primary).unwrap();
        let b = t.button(Some(left), "B", ButtonVariant::Primary).unwrap();
        let c = t.button(Some(right), "C", ButtonVariant::Primary).unwrap();
        t.update(&screen(), &THEME, BOUNDS);
        (t, root, [a, b], c, left)
    }

    #[test]
    fn a_node_moves_to_another_parent_in_the_right_place_and_both_parents_are_laid_out_again() {
        let (mut t, _, [a, b], c, left) = two_columns();
        let right = t.parent(c).unwrap();
        let before = (t.rect(a).unwrap(), t.rect(c).unwrap());
        assert!(t.reparent(a, right, Some(c)), "before the first");
        t.update(&screen(), &THEME, BOUNDS);
        assert_eq!(t.children(right).collect::<Vec<_>>(), vec![a, c]);
        assert_eq!(t.children(left).collect::<Vec<_>>(), vec![b]);
        assert_eq!(t.parent(a), Some(right));
        assert!(
            t.rect(a).unwrap().x > before.0.x + 20,
            "it is in the right column now"
        );
        assert_eq!(t.rect(a).unwrap().y, before.1.y, "at the top where C was");
        assert!(t.rect(c).unwrap().y > before.1.y, "and C made room");
        assert_eq!(
            t.rect(b).unwrap().y,
            before.0.y,
            "B moved up into A's place"
        );
        // To the end.
        assert!(t.reparent(a, left, None));
        t.update(&screen(), &THEME, BOUNDS);
        assert_eq!(t.children(left).collect::<Vec<_>>(), vec![b, a]);
        assert_eq!(t.children(right).collect::<Vec<_>>(), vec![c]);
        // Into the middle.
        assert!(t.reparent(c, left, Some(a)));
        assert_eq!(t.children(left).collect::<Vec<_>>(), vec![b, c, a]);
        assert_eq!(t.children(right).count(), 0);
        // Reaching the ends and the middle through both links.
        assert_eq!(t.parent(b), Some(left));
    }

    #[test]
    fn a_move_that_cannot_be_made_changes_nothing() {
        let (mut t, root, [a, b], c, left) = two_columns();
        let right = t.parent(c).unwrap();
        assert!(
            !t.reparent(root, left, None),
            "the root has no parent to leave"
        );
        assert!(!t.reparent(left, left, None), "into itself");
        assert!(!t.reparent(a, b, None), "a button is not a container");
        assert!(!t.reparent(left, a, None));
        assert!(
            !t.reparent(a, right, Some(b)),
            "before something that is not in that parent"
        );
        assert!(!t.reparent(a, right, Some(a)), "before itself");
        assert_eq!(t.children(left).collect::<Vec<_>>(), vec![a, b]);
        assert_eq!(t.children(right).collect::<Vec<_>>(), vec![c]);
        // A parent inside what moves is refused.
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let outer = t.column(Some(root), Style::new()).unwrap();
        let inner = t.column(Some(outer), Style::new()).unwrap();
        assert!(!t.reparent(outer, inner, None));
        assert_eq!(t.children(root).collect::<Vec<_>>(), vec![outer]);
        // A node that is gone is nothing to move, or to move into.
        let leaf = t.button(Some(root), "x", ButtonVariant::Primary).unwrap();
        t.remove(leaf);
        assert!(!t.reparent(leaf, inner, None));
        assert!(!t.reparent(inner, leaf, None));
    }

    #[test]
    fn what_is_disabled_follows_a_node_into_its_new_parent() {
        let (mut t, _, [a, _], c, _) = two_columns();
        let right = t.parent(c).unwrap();
        t.set_enabled(right, false);
        t.update(&screen(), &THEME, BOUNDS);
        assert!(!t.is_disabled(a));
        assert!(t.reparent(a, right, None));
        t.update(&screen(), &THEME, BOUNDS);
        assert!(t.is_disabled(a), "inside a disabled parent it is disabled");
        assert!(t.reparent(a, t.parent(right).unwrap(), None));
        t.update(&screen(), &THEME, BOUNDS);
        assert!(!t.is_disabled(a), "and not when it is out of it again");
    }

    #[test]
    fn a_shared_element_travels_from_where_it_was_to_where_it_lands_and_ends_there() {
        let (mut t, _, [a, _], c, left) = two_columns();
        let right = t.parent(c).unwrap();
        let from = t.rect(a).unwrap();
        assert!(t.move_shared(a, right, Some(c), SpringConfig::STIFF));
        t.update(&screen(), &THEME, BOUNDS);
        let start = t.rect(a).unwrap();
        assert_eq!(
            (start.x, start.y),
            (from.x, from.y),
            "the first frame has it where it was"
        );
        let mut seen_between = false;
        while t.advance(&THEME, 16) {
            t.update(&screen(), &THEME, BOUNDS);
            let x = t.rect(a).unwrap().x;
            seen_between |= x > from.x + 5 && x < t.rect(c).unwrap().x - 5;
        }
        t.update(&screen(), &THEME, BOUNDS);
        assert!(seen_between, "it was seen on the way");
        let end = t.rect(a).unwrap();
        assert_eq!(end.x, t.rect(c).unwrap().x, "and ends in the right column");
        assert_eq!(end.y, from.y.min(t.rect(c).unwrap().y), "at the top");
        assert_eq!(t.parent(a), Some(right));
        assert_eq!(t.children(left).count(), 1);
        // One that cannot move does not start anything.
        let before = t.needs_frame();
        assert!(!t.move_shared(a, a, None, SpringConfig::STIFF));
        assert_eq!(t.needs_frame(), before);
    }
}
