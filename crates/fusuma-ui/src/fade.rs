//! A node that fades: it, and everything in it, is drawn at an opacity that moves to a new one over a time. With
//! [`Tree::animate_out`] and [`Tree::animate_in`] it makes a node that leaves and arrives dissolve as it slides.
//!
//! The node keeps no field for it (the tree's nodes are small, and few are fading): a short table holds the ones that are.

use crate::theme::Theme;
use crate::tree::{Flags, NodeId, Tree};

/// How many nodes can be fading at once.
pub const MAX_FADES: usize = 8;

/// A node's opacity and where it is heading.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeFade {
    node: NodeId,
    alpha: u8,
    to: u8,
    /// Opacity per second, in 1/255.
    rate: u32,
    /// What is left over from the milliseconds that moved less than a step.
    carry: u32,
}

impl NodeFade {
    /// Still on its way.
    pub(crate) const fn moving(&self) -> bool {
        self.alpha != self.to
    }
}

impl<const N: usize> Tree<N> {
    /// Fades node `id` (and what is in it) to `alpha` (0 is gone, 255 is as it is) over `ms` milliseconds, from the opacity it has
    /// now. A node at 255 that has finished leaves the table. Where the theme has no motion it is there at once.
    pub fn fade_to(&mut self, id: NodeId, alpha: u8, ms: u32) {
        let Some(i) = self.slot(id) else { return };
        let now = self.fade_of(i).unwrap_or(255);
        self.fade_from_to(id, now, alpha, ms);
    }

    /// Like [`fade_to`](Self::fade_to), starting from `from` instead of the opacity it has.
    pub fn fade_from_to(&mut self, id: NodeId, from: u8, alpha: u8, ms: u32) {
        let Some(i) = self.slot(id) else { return };
        let rate = 255_000 / ms.max(1);
        let now = from;
        let at = self
            .fades
            .iter()
            .position(|f| f.is_some_and(|f| f.node == id));
        let entry = NodeFade {
            node: id,
            alpha: now,
            to: alpha,
            rate,
            carry: 0,
        };
        match (at, now == alpha) {
            (Some(k), _) => self.fades[k] = Some(entry),
            (None, true) => return,
            (None, false) => {
                let k = self.fades.iter().position(Option::is_none).unwrap_or(0);
                self.fades[k] = Some(entry);
            }
        }
        let rect = self.nodes[i].rect;
        self.add_damage(rect);
        self.request(i, Flags::PAINT);
    }

    /// Forgets the fade of `id`: it is drawn as it is.
    pub(crate) fn drop_fade(&mut self, id: NodeId) {
        for f in &mut self.fades {
            if f.is_some_and(|f| f.node == id) {
                *f = None;
            }
        }
    }

    /// The opacity node `i` is drawn at, when it is fading.
    pub(crate) fn fade_of(&self, i: usize) -> Option<u8> {
        let id = self.id_of(i);
        self.fades
            .iter()
            .flatten()
            .find(|f| f.node == id)
            .map(|f| f.alpha)
    }

    /// Moves the fades on by `dt_ms`. True while one is moving.
    pub(crate) fn advance_fades(&mut self, theme: &Theme, dt_ms: u32) -> bool {
        let instant = theme.motion.normal_ms == 0;
        for k in 0..MAX_FADES {
            let Some(mut f) = self.fades[k] else { continue };
            let Some(i) = self.slot(f.node) else {
                self.fades[k] = None;
                continue;
            };
            let moved = {
                let total = f.rate * dt_ms + f.carry;
                f.carry = total % 1000;
                u8::try_from((total / 1000).min(255)).unwrap_or(255)
            };
            let before = f.alpha;
            f.alpha = if instant {
                f.to
            } else if f.alpha < f.to {
                f.alpha.saturating_add(moved).min(f.to)
            } else {
                f.alpha.saturating_sub(moved).max(f.to)
            };
            if f.alpha != before {
                let rect = self.nodes[i].rect;
                self.add_damage(rect);
                self.request(i, Flags::PAINT);
            }
            // Arrived: a node that is as it is needs no entry, one that is faded away keeps it.
            self.fades[k] = if f.alpha == f.to && f.to == 255 {
                None
            } else {
                Some(f)
            };
        }
        self.fades.iter().flatten().any(NodeFade::moving)
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::{Color, Probe, Rect, Renderer};
    use fusuma_render_vello_cpu::VelloCpu;

    use super::*;
    use crate::theme::ButtonVariant;
    use crate::tree::Style;

    const THEME: Theme = crate::theme::BITMAP_TEST;
    const BOUNDS: Rect = Rect::new(0, 0, 120, 80);

    fn screen() -> VelloCpu {
        fusuma_render_vello_cpu::new(120, 80).unwrap()
    }

    fn page() -> (Tree<8>, NodeId) {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new().padding(10)).unwrap();
        let b = t.button(Some(root), "Go", ButtonVariant::Primary).unwrap();
        t.update(&screen(), &THEME, BOUNDS);
        (t, b)
    }

    fn pixel_at_button(t: &mut Tree<8>, b: NodeId) -> Color {
        let mut s = screen();
        s.clear(Color::rgb(0, 0, 0)).unwrap();
        t.paint_frame(&mut s, &THEME, BOUNDS).unwrap();
        let r = t.rect(b).unwrap();
        s.pixel(r.x + 3, r.y + 3).unwrap()
    }

    fn backdrop() -> Color {
        let (mut t, _) = page();
        let mut s = screen();
        t.paint_frame(&mut s, &THEME, BOUNDS).unwrap();
        s.pixel(2, 2).unwrap()
    }

    #[test]
    fn a_node_dissolves_over_the_time_given_and_is_gone_at_the_end() {
        let (mut t, b) = page();
        let full = pixel_at_button(&mut t, b);
        t.fade_to(b, 0, 200);
        assert!(t.needs_frame());
        t.advance(&THEME, 100);
        let half = pixel_at_button(&mut t, b);
        assert!(
            half != full && half != backdrop(),
            "between: {half:?} and {full:?}"
        );
        assert!(t.advance(&THEME, 20), "still going at 120 ms");
        while t.advance(&THEME, 16) {}
        assert_eq!(
            pixel_at_button(&mut t, b),
            backdrop(),
            "gone: the page shows"
        );
        assert!(!t.needs_frame(), "and nothing is moving");
    }

    #[test]
    fn a_node_that_comes_back_ends_as_it_was_and_leaves_no_entry() {
        let (mut t, b) = page();
        let full = pixel_at_button(&mut t, b);
        t.fade_to(b, 0, 50);
        while t.advance(&THEME, 16) {}
        t.fade_to(b, 255, 50);
        while t.advance(&THEME, 16) {}
        assert_eq!(pixel_at_button(&mut t, b), full);
        assert!(
            t.fades.iter().all(Option::is_none),
            "a node at full opacity needs no entry"
        );
        // Asking for what it is does nothing.
        pixel_at_button(&mut t, b);
        t.fade_to(b, 255, 50);
        assert!(t.fades.iter().all(Option::is_none) && !t.needs_frame());
    }

    #[test]
    fn a_second_fade_in_flight_starts_from_where_it_is() {
        let (mut t, b) = page();
        t.fade_to(b, 0, 400);
        t.advance(&THEME, 200);
        let mid = t.fade_of(t.slot(b).unwrap()).unwrap();
        assert!(mid > 60 && mid < 200, "{mid}");
        t.fade_to(b, 255, 400);
        assert_eq!(t.fade_of(t.slot(b).unwrap()), Some(mid), "no jump");
        t.advance(&THEME, 16);
        assert!(t.fade_of(t.slot(b).unwrap()).is_none_or(|a| a >= mid));
    }

    #[test]
    fn with_no_motion_it_is_there_at_once_and_a_removed_node_drops_its_entry() {
        let (mut t, b) = page();
        let mut calm = THEME;
        calm.motion.normal_ms = 0;
        t.fade_to(b, 0, 500);
        t.advance(&calm, 16);
        assert_eq!(t.fade_of(t.slot(b).unwrap()), Some(0));
        assert!(!t.needs_frame() || !t.fades.iter().flatten().any(NodeFade::moving));
        t.remove(b);
        t.advance(&THEME, 16);
        assert!(
            t.fades.iter().all(Option::is_none),
            "the node is gone, its entry too"
        );
    }

    #[test]
    fn a_list_of_nodes_beyond_the_table_still_fades_the_newest() {
        let mut t = Tree::<32>::new();
        let root = t.column(None, Style::new()).unwrap();
        let ids: Vec<NodeId> = (0..MAX_FADES + 1)
            .map(|_| t.button(Some(root), "x", ButtonVariant::Primary).unwrap())
            .collect();
        for id in &ids {
            t.fade_to(*id, 100, 100);
        }
        let last = t.slot(ids[MAX_FADES]).unwrap();
        assert_eq!(
            t.fade_of(last),
            Some(255),
            "the table was full: it took a place and starts from full"
        );
        assert!(t.fades.iter().flatten().any(|f| f.node == ids[MAX_FADES]));
    }

    #[test]
    fn small_steps_add_up_and_it_stops_on_the_opacity_asked_for_going_down_or_up() {
        let (mut t, b) = page();
        let i = t.slot(b).unwrap();
        // 1 ms steps move a fraction of a level each: the fractions are kept.
        t.fade_to(b, 0, 1000);
        for _ in 0..500 {
            t.advance(&THEME, 1);
        }
        let half = t.fade_of(i).unwrap();
        assert!(
            (120..=135).contains(&half),
            "half way after half the time: {half}"
        );
        // Down to 100 in big steps: it stops there and does not go past.
        t.fade_to(b, 100, 100);
        t.advance(&THEME, 90);
        assert!(t.fade_of(i).unwrap() >= 100, "not past it");
        while t.advance(&THEME, 90) {}
        assert_eq!(t.fade_of(i), Some(100));
        // Up to 200 in big steps: the same.
        t.fade_to(b, 200, 100);
        t.advance(&THEME, 90);
        assert!(t.fade_of(i).unwrap() <= 200, "not past it");
        while t.advance(&THEME, 90) {}
        assert_eq!(t.fade_of(i), Some(200));
    }
}
