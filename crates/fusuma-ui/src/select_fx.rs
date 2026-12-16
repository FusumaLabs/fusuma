//! A burst of effect on the item that has just been chosen (a list row, a tab): a glitch, a neon flicker, a scan line or a
//! split of colour that settles in a third of a second. Optional: a design says which one with `decor.select_fx`, and
//! [`SelectFx::None`] (every design's default) draws nothing and costs nothing. Integer arithmetic only, the same frame on every
//! renderer that blends, and no motion where the theme has none (an e-paper panel).

use fusuma_render::{Color, Rect, Renderer};

use crate::fx_tex::noise;
use crate::theme::Theme;
use crate::tree::{NodeId, Tree};

/// How long a burst lasts, in milliseconds.
pub const BURST_MS: u32 = 360;

/// How many bursts can run at once (a quick hand on a tab bar moves faster than the eye).
pub const MAX_BURSTS: usize = 4;

/// How many containers can have their own say (on or off) about the effect.
pub const MAX_SAYS: usize = 4;

/// What the chosen item does when it is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectFx {
    /// Nothing.
    #[default]
    None,
    /// The outline splits in two colours and slices of the item jump sideways, in bursts that die away.
    Glitch,
    /// The item blinks off and on like a failing neon sign, with a bright outline while it is on.
    Flicker,
    /// A bright line runs down the item once, trailing a fading glow.
    Scan,
    /// Two outlines in two colours start apart and slide together onto the item.
    Split,
}

impl SelectFx {
    /// Every one, for a picker.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Glitch,
        Self::Flicker,
        Self::Scan,
        Self::Split,
    ];

    /// The name to show.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Glitch => "Glitch",
            Self::Flicker => "Flicker",
            Self::Scan => "Scan",
            Self::Split => "Split",
        }
    }
}

/// A burst that is running: which node and how long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Burst {
    node: NodeId,
    fx: SelectFx,
    age_ms: u32,
}

impl<const N: usize> Tree<N> {
    /// Starts a burst on node `i` that has just been chosen, when the theme asks for one and has motion.
    pub(crate) fn start_burst(&mut self, i: usize) {
        let fx = self.fx_for(i);
        if fx == SelectFx::None {
            return;
        }
        let node = self.id_of(i);
        let entry = Some(Burst {
            node,
            fx,
            age_ms: 0,
        });
        let at = self
            .bursts
            .iter()
            .position(|b| b.is_some_and(|b| b.node == node))
            .or_else(|| self.bursts.iter().position(Option::is_none))
            .unwrap_or(0);
        self.bursts[at] = entry;
        self.request(i, crate::tree::Flags::PAINT);
    }

    /// Sets the effect for everything chosen inside `container`, whatever the theme says: `Some(fx)` plays `fx`
    /// (`Some(SelectFx::None)` plays nothing), `None` goes back to the theme. The nearest container above an item has the say.
    /// Returns false when the node is gone or all 4 places are taken.
    pub fn set_select_fx(&mut self, container: NodeId, fx: Option<SelectFx>) -> bool {
        let Some(i) = self.slot(container) else {
            return false;
        };
        let id = self.id_of(i);
        let had = self.says.iter().flatten().any(|s| s.0 == id);
        if fx.is_none() && !had {
            return true;
        }
        let at = self
            .says
            .iter()
            .position(|s| s.is_some_and(|s| s.0 == id))
            .or_else(|| self.says.iter().position(Option::is_none));
        let Some(at) = at else {
            return false;
        };
        self.says[at] = fx.map(|fx| (id, fx));
        true
    }

    /// The effect that would play for `item` when chosen: the nearest container's, else the theme's (as of the last layout).
    #[must_use]
    pub fn select_fx_of(&self, item: NodeId) -> SelectFx {
        self.slot(item).map_or(SelectFx::None, |i| self.fx_for(i))
    }

    /// The effect for item `i`: the say of its nearest container, else the theme's.
    fn fx_for(&self, i: usize) -> SelectFx {
        let mut up = self.nodes[i].parent;
        while let Some(p) = up {
            let p = usize::from(p);
            let id = self.id_of(p);
            if let Some((_, fx)) = self.says.iter().flatten().find(|s| s.0 == id) {
                return *fx;
            }
            up = self.nodes[p].parent;
        }
        self.select_fx
    }

    /// How long ago node `i` was chosen and with which effect, while its burst runs.
    pub(crate) fn burst_of(&self, i: usize) -> Option<(SelectFx, u32)> {
        let id = self.id_of(i);
        self.bursts
            .iter()
            .flatten()
            .find(|b| b.node == id)
            .map(|b| (b.fx, b.age_ms))
    }

    /// How long ago node `i` was chosen, while its burst runs.
    #[cfg(test)]
    pub(crate) fn burst_age(&self, i: usize) -> Option<u32> {
        self.burst_of(i).map(|b| b.1)
    }

    /// Moves the bursts on by `dt_ms` and draws their next frame. True while one runs.
    pub(crate) fn advance_bursts(&mut self, theme: &Theme, dt_ms: u32) -> bool {
        self.select_fx = theme.decor.select_fx;
        let on = theme.motion.normal_ms != 0;
        let mut any = false;
        for k in 0..MAX_BURSTS {
            let Some(mut b) = self.bursts[k] else {
                continue;
            };
            b.age_ms = b.age_ms.saturating_add(dt_ms);
            let live = on && b.age_ms < BURST_MS;
            self.bursts[k] = live.then_some(b);
            any |= live;
            // One last frame without the burst when it ends.
            if let Some(i) = self.slot(b.node) {
                self.request(i, crate::tree::Flags::PAINT);
            }
        }
        any
    }

    /// Whether a burst is running.
    pub(crate) fn bursting(&self) -> bool {
        self.bursts.iter().any(Option::is_some)
    }
}

/// Draws the burst of `fx` `age` milliseconds in, over the item in `rect` with corners of `radius`.
pub(crate) fn paint<R: Renderer>(
    r: &mut R,
    theme: &Theme,
    fx: SelectFx,
    rect: Rect,
    radius: u32,
    age: u32,
) -> Result<(), R::Error> {
    if fx == SelectFx::None || age >= BURST_MS {
        return Ok(());
    }
    // How much is left of the burst, 0 to 255.
    let left = (BURST_MS - age) * 255 / BURST_MS;
    let c = &theme.colors;
    let weak = |col: Color, a: u32| col.with_alpha((a.min(255)) as u8);
    let (w, h) = (rect.w as i32, rect.h as i32);
    r.save()?;
    let drawn = (|| {
        r.clip(rect)?;
        match fx {
            SelectFx::None => {}
            SelectFx::Glitch => {
                let frame = (age / 42) as i32;
                let dx = 1 + (3 * left / 255) as i32;
                let [a, b] = [c.primary, c.info];
                r.stroke_rect(shift(rect, -dx), radius, 1, weak(a, 200))?;
                r.stroke_rect(shift(rect, dx), radius, 1, weak(b, 200))?;
                for k in 0..3 {
                    let y = noise(frame, k) as i32 * (h - 3).max(1) / 1000;
                    let th = 2 + (noise(k, frame) * 4 / 1000) as i32;
                    let range = 4 + (12 * left / 255) as i32;
                    let off = (noise(frame + 1, k) as i32 - 500) * 2 * range / 1000;
                    let col = if k % 2 == 0 { a } else { b };
                    r.fill_rect(
                        Rect::new(rect.x + off, rect.y + y, rect.w, th as u32),
                        0,
                        weak(col, 110 * left / 255 + 40),
                    )?;
                }
            }
            SelectFx::Flicker => {
                // 30 ms steps.
                let step = (age / 30) as i32;
                let off = noise(step, 7) < 420;
                if off {
                    r.fill_rect(rect, radius, weak(c.background, 120 + left / 3))?;
                } else {
                    r.stroke_rect(rect, radius, 2, weak(c.primary, 100 + left / 2))?;
                }
            }
            SelectFx::Scan => {
                let y = rect.y + h * age as i32 / BURST_MS as i32;
                for (k, a) in [230u32, 150, 90, 50, 25].into_iter().enumerate() {
                    let row = Rect::new(rect.x, y - k as i32, rect.w, 1);
                    r.fill_rect(row, 0, weak(c.primary, a * (left / 2 + 128) / 255))?;
                }
            }
            SelectFx::Split => {
                let gap = 1 + (w.min(24) * left as i32 / 255 / 3);
                r.stroke_rect(shift(rect, -gap), radius, 1, weak(c.info, 200))?;
                r.stroke_rect(shift(rect, gap), radius, 1, weak(c.danger, 200))?;
            }
        }
        Ok(())
    })();
    r.restore()?;
    drawn
}

/// `rect` moved `dx` pixels sideways.
const fn shift(rect: Rect, dx: i32) -> Rect {
    Rect::new(rect.x + dx, rect.y, rect.w, rect.h)
}

#[cfg(test)]
mod tests {
    use fusuma_render::{Probe, Renderer};
    use sumie::Rgba;

    use super::*;
    use crate::tree::Style;

    const BOUNDS: Rect = Rect::new(0, 0, 160, 120);

    fn theme(fx: SelectFx) -> Theme {
        let mut t = crate::theme::BITMAP_TEST;
        t.motion.normal_ms = 200;
        t.decor.select_fx = fx;
        t
    }

    fn screen() -> Rgba {
        let mut s: Rgba = sumie::new(160, 120).unwrap();
        s.clear(Color::rgb(10, 10, 20)).unwrap();
        s
    }

    fn picture(s: &Rgba) -> Vec<Color> {
        (0..120)
            .flat_map(|y| (0..160).map(move |x| (x, y)))
            .map(|(x, y)| s.pixel(x, y).unwrap())
            .collect()
    }

    /// Three tabs with the first chosen, laid out under `th`.
    fn tabs(th: &Theme) -> (Tree<8>, [NodeId; 3]) {
        let mut t = Tree::<8>::new();
        let row = t.row(None, Style::new().padding(8)).unwrap();
        let ids = ["One", "Two", "Three"].map(|s| t.tab(Some(row), None, s, false).unwrap());
        t.update(&screen(), th, BOUNDS);
        t.set_checked(ids[0], true);
        for _ in 0..60 {
            t.advance(th, 16);
        }
        (t, ids)
    }

    fn drawn(t: &mut Tree<8>, th: &Theme) -> Vec<Color> {
        let mut s = screen();
        t.invalidate();
        t.paint_frame(&mut s, th, BOUNDS).unwrap();
        picture(&s)
    }

    #[test]
    fn nothing_moves_when_the_design_asks_for_nothing() {
        let th = theme(SelectFx::None);
        let (mut t, ids) = tabs(&th);
        t.set_checked(ids[1], true);
        assert!(t.burst_age(t.slot(ids[1]).unwrap()).is_none() && !t.bursting());
        assert!(!t.advance(&th, 16));
    }

    #[test]
    fn a_chosen_tab_bursts_for_the_time_and_then_is_as_it_would_have_been() {
        for fx in [
            SelectFx::Glitch,
            SelectFx::Flicker,
            SelectFx::Scan,
            SelectFx::Split,
        ] {
            let th = theme(fx);
            let plain = theme(SelectFx::None);
            let (mut t, ids) = tabs(&th);
            let (mut p, pids) = tabs(&plain);
            t.set_checked(ids[1], true);
            p.set_checked(pids[1], true);
            assert!(t.bursting() && t.needs_frame(), "{fx:?} starts");
            assert_eq!(t.burst_age(t.slot(ids[1]).unwrap()), Some(0));
            // Mid burst the picture is not the plain one (the effect is on it).
            t.advance(&th, 60);
            p.advance(&plain, 60);
            assert_ne!(drawn(&mut t, &th), drawn(&mut p, &plain), "{fx:?} shows");
            assert!(t.advance(&th, 60), "{fx:?} goes on");
            let mut frames = 0;
            while t.advance(&th, 16) {
                frames += 1;
                assert!(frames < 40, "{fx:?} ends");
            }
            for _ in 0..60 {
                p.advance(&plain, 16);
            }
            // The frame after the last step draws the item clean.
            t.paint_frame(&mut screen(), &th, BOUNDS).unwrap();
            assert!(!t.bursting(), "{fx:?} bursts");
            t.paint_frame(&mut screen(), &th, BOUNDS).unwrap();
            p.paint_frame(&mut screen(), &plain, BOUNDS).unwrap();
            assert_eq!(t.needs_frame(), p.needs_frame(), "{fx:?} leaves nothing");
            assert_eq!(drawn(&mut t, &th), drawn(&mut p, &plain), "{fx:?} settles");
        }
    }

    #[test]
    fn choosing_the_one_already_chosen_or_building_it_chosen_is_no_burst() {
        let th = theme(SelectFx::Glitch);
        let (mut t, ids) = tabs(&th);
        t.set_checked(ids[0], true);
        assert!(!t.bursting(), "already chosen");
        t.set_checked(ids[1], false);
        assert!(!t.bursting(), "unchosen is not chosen");
    }

    #[test]
    fn no_motion_no_burst() {
        let mut th = theme(SelectFx::Glitch);
        let (mut t, ids) = tabs(&th);
        th.motion.normal_ms = 0;
        t.set_checked(ids[1], true);
        assert!(
            !t.advance(&th, 16),
            "an e-paper panel is not refreshed for a flourish"
        );
        assert!(!t.bursting());
    }

    #[test]
    fn a_quick_hand_gives_each_tab_its_burst_and_a_full_table_takes_the_newest() {
        let th = theme(SelectFx::Scan);
        let (mut t, ids) = tabs(&th);
        t.set_checked(ids[1], true);
        t.advance(&th, 40);
        t.set_checked(ids[2], true);
        assert_eq!(
            t.burst_age(t.slot(ids[1]).unwrap()),
            Some(40),
            "the older goes on"
        );
        assert_eq!(
            t.burst_age(t.slot(ids[2]).unwrap()),
            Some(0),
            "the newer starts"
        );
        t.set_checked(ids[1], true);
        assert_eq!(
            t.burst_age(t.slot(ids[1]).unwrap()),
            Some(0),
            "a node has one entry, started again"
        );
    }

    #[test]
    fn each_effect_draws_inside_the_item_and_ends_at_the_time() {
        let rect = Rect::new(40, 40, 60, 24);
        let blank = {
            let s = screen();
            picture(&s)
        };
        for fx in [
            SelectFx::Glitch,
            SelectFx::Flicker,
            SelectFx::Scan,
            SelectFx::Split,
        ] {
            let th = theme(fx);
            for age in [0, 90, 200, 340] {
                let mut s = screen();
                paint(&mut s, &th, fx, rect, 4, age).unwrap();
                let got = picture(&s);
                assert_ne!(got, blank, "{fx:?} at {age}");
                for (i, c) in got.iter().enumerate() {
                    let (x, y) = ((i % 160) as i32, (i / 160) as i32);
                    let inside = x >= rect.x
                        && x < rect.x + rect.w as i32
                        && y >= rect.y
                        && y < rect.y + rect.h as i32;
                    assert!(inside || *c == blank[i], "{fx:?} at {age} leaks to {x},{y}");
                }
            }
            let mut s = screen();
            paint(&mut s, &th, fx, rect, 4, BURST_MS).unwrap();
            assert_eq!(picture(&s), blank, "{fx:?} is over at {BURST_MS}");
        }
        let mut s = screen();
        paint(&mut s, &theme(SelectFx::None), SelectFx::None, rect, 4, 10).unwrap();
        assert_eq!(picture(&s), blank);
    }

    #[test]
    fn the_scan_line_runs_down_and_the_glitch_is_a_new_picture_every_frame() {
        let rect = Rect::new(40, 40, 60, 24);
        let th = theme(SelectFx::Scan);
        let row = |age| {
            let mut s = screen();
            paint(&mut s, &th, SelectFx::Scan, rect, 0, age).unwrap();
            (40..64)
                .find(|&y| s.pixel(50, y).unwrap() != Color::rgb(10, 10, 20))
                .unwrap()
        };
        assert!(row(40) < row(150) && row(150) < row(300));
        let g = theme(SelectFx::Glitch);
        let frame = |age| {
            let mut s = screen();
            paint(&mut s, &g, SelectFx::Glitch, rect, 0, age).unwrap();
            picture(&s)
        };
        assert_ne!(frame(0), frame(50));
        assert_ne!(frame(50), frame(100));
    }

    #[test]
    fn the_outlines_start_apart_and_come_together() {
        let rect = Rect::new(40, 40, 60, 24);
        for fx in [SelectFx::Split, SelectFx::Glitch] {
            let th = theme(fx);
            let at = |age| {
                let mut s = screen();
                paint(&mut s, &th, fx, rect, 0, age).unwrap();
                s.pixel(rect.x + 2, rect.y).unwrap()
            };
            assert_ne!(at(0), at(300), "{fx:?}");
        }
    }

    /// A tab bar of three tabs inside a column, the bar being the container that can have a say.
    fn bar(th: &Theme) -> (Tree<8>, NodeId, [NodeId; 3]) {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let bar = t.row(Some(root), Style::new().padding(8)).unwrap();
        let ids = ["One", "Two", "Three"].map(|s| t.tab(Some(bar), None, s, false).unwrap());
        t.update(&screen(), th, BOUNDS);
        t.set_checked(ids[0], true);
        (t, bar, ids)
    }

    fn fx_of<const N: usize>(t: &Tree<N>, id: NodeId) -> Option<SelectFx> {
        t.burst_of(t.slot(id).unwrap()).map(|b| b.0)
    }

    #[test]
    fn a_container_turns_the_effect_off_where_the_theme_has_it() {
        let th = theme(SelectFx::Scan);
        let (mut t, bar, ids) = bar(&th);
        t.set_checked(ids[1], true);
        assert_eq!(fx_of(&t, ids[1]), Some(SelectFx::Scan), "the theme's");
        assert!(t.set_select_fx(bar, Some(SelectFx::None)));
        t.set_checked(ids[2], true);
        assert_eq!(fx_of(&t, ids[2]), None, "off for this bar");
        assert!(t.set_select_fx(bar, None));
        t.set_checked(ids[0], true);
        assert_eq!(fx_of(&t, ids[0]), Some(SelectFx::Scan), "back to the theme");
    }

    #[test]
    fn a_container_names_its_own_effect() {
        let th = theme(SelectFx::None);
        let (mut t, bar, ids) = bar(&th);
        assert!(t.set_select_fx(bar, Some(SelectFx::Glitch)));
        t.set_checked(ids[1], true);
        assert_eq!(fx_of(&t, ids[1]), Some(SelectFx::Glitch));
        let th = theme(SelectFx::Split);
        let (mut t, bar, ids) = self::bar(&th);
        t.set_select_fx(bar, Some(SelectFx::Flicker));
        t.set_checked(ids[1], true);
        assert_eq!(
            fx_of(&t, ids[1]),
            Some(SelectFx::Flicker),
            "the container's, not the theme's"
        );
    }

    #[test]
    fn the_nearest_container_has_the_say_and_a_gone_one_has_none() {
        let th = theme(SelectFx::Flicker);
        let (mut t, bar, ids) = bar(&th);
        let root = t.root().unwrap();
        t.set_select_fx(root, Some(SelectFx::None));
        t.set_select_fx(bar, Some(SelectFx::Scan));
        t.set_checked(ids[1], true);
        assert_eq!(
            fx_of(&t, ids[1]),
            Some(SelectFx::Scan),
            "the bar, not the root"
        );
        let mut gone = Tree::<8>::new();
        let c = gone.column(None, Style::new()).unwrap();
        gone.remove(c);
        assert!(!gone.set_select_fx(c, Some(SelectFx::Glitch)));
    }

    #[test]
    fn a_container_higher_up_has_the_say_when_the_near_ones_have_none() {
        let th = theme(SelectFx::None);
        let (mut t, _, ids) = bar(&th);
        let root = t.root().unwrap();
        t.set_select_fx(root, Some(SelectFx::Glitch));
        t.set_checked(ids[1], true);
        assert_eq!(fx_of(&t, ids[1]), Some(SelectFx::Glitch));
    }

    #[test]
    fn only_a_few_containers_can_have_a_say() {
        let th = theme(SelectFx::None);
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new()).unwrap();
        let cols: Vec<_> = (0..MAX_SAYS)
            .map(|_| t.column(Some(root), Style::new()).unwrap())
            .collect();
        t.update(&screen(), &th, BOUNDS);
        assert!(
            cols.iter()
                .all(|&c| t.set_select_fx(c, Some(SelectFx::Glitch)))
        );
        assert!(
            !t.set_select_fx(root, Some(SelectFx::Glitch)),
            "no place left"
        );
        assert!(
            t.set_select_fx(cols[0], None),
            "one that has a place can go"
        );
        assert!(
            t.set_select_fx(root, Some(SelectFx::Glitch)),
            "and the place is free"
        );
    }

    #[test]
    fn a_burst_in_the_air_keeps_the_effect_it_began_with() {
        let th = theme(SelectFx::Glitch);
        let (mut t, ids) = tabs(&th);
        t.set_checked(ids[1], true);
        t.advance(&theme(SelectFx::None), 16);
        assert!(t.bursting());
        assert_eq!(fx_of(&t, ids[1]), Some(SelectFx::Glitch));
    }

    #[test]
    fn a_burst_keeps_the_frames_coming_after_a_paint() {
        let th = theme(SelectFx::Glitch);
        let (mut t, ids) = tabs(&th);
        t.set_checked(ids[1], true);
        t.paint_frame(&mut screen(), &th, BOUNDS).unwrap();
        assert!(t.needs_frame());
    }

    #[test]
    fn there_is_a_name_for_each_effect() {
        let names: Vec<_> = SelectFx::ALL.iter().map(|f| f.label()).collect();
        assert_eq!(names, ["None", "Glitch", "Flicker", "Scan", "Split"]);
        assert_eq!(SelectFx::default(), SelectFx::None);
    }
}
