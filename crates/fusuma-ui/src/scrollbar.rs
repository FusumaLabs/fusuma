//! The scrollbar of a scroll container, as Material and Android show it: hidden at rest, there at once while the
//! content moves (a drag, a fling, a bounce, the wheel, the keyboard) and while a finger drags it, then gone after
//! [`MotionTimes::bar_hold_ms`](crate::theme::MotionTimes) with a fade of `bar_fade_ms`. A fade step redraws only the
//! bar's column, not the window.

use fusuma_render::{Color, Rect};

use crate::theme::Theme;
use crate::tree::{BAR_HIDDEN, Kind, Tree};

/// How far a fade at a cut end reaches into the container, at most (it is also at most a third of the view).
pub(crate) const FADE_LEN: u32 = 28;

/// Which part of a child a snapping scroll container brings to a rest place (CSS `scroll-snap-align`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SnapAlign {
    /// The child's start at the start of the window.
    #[default]
    Start,
    /// The child's middle at the window's middle.
    Center,
    /// The child's end at the window's end.
    End,
}

/// What a scroll container shows at rest to say that there is more than fits (`Tree::set_scroll_cue`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cue {
    /// Nothing: the bar shows while the content moves and is gone after.
    #[default]
    None,
    /// A faint bar stays.
    Bar,
    /// The content fades into the container's colour at each end that is cut off. Needs a renderer that blends; without
    /// one nothing is drawn.
    Fade,
    /// Both: the fade and the faint bar.
    Both,
}

impl Cue {
    /// Whether a faint bar stays at rest.
    #[must_use]
    pub const fn bar(self) -> bool {
        matches!(self, Self::Bar | Self::Both)
    }

    /// Whether the ends that are cut off fade.
    #[must_use]
    pub const fn fade(self) -> bool {
        matches!(self, Self::Fade | Self::Both)
    }
}

/// The column a scrollbar is drawn in, inside container rect `r`, with a pixel of room on each side: what has to be
/// drawn anew when the bar moves or fades.
pub(crate) fn bar_column(r: Rect, theme: &Theme) -> Rect {
    let w = (theme.track_height.clamp(2, 6) + 2).min(r.w);
    Rect::new(r.right() - w as i32, r.y, w, r.h)
}

/// The row the scrollbar of a container that scrolls sideways is drawn in (along its bottom edge).
pub(crate) fn bar_row(r: Rect, theme: &Theme) -> Rect {
    let h = (theme.track_height.clamp(2, 6) + 2).min(r.h);
    Rect::new(r.x, r.bottom() - h as i32, r.w, h)
}

/// How strongly a bar of a container with a resting cue shows once it has faded: faint, but there, and past the half that a
/// panel that cannot blend still draws whole.
pub(crate) const CUE_ALPHA: u8 = 140;

/// How strongly a bar `ms` milliseconds after the last move shows, 0 (gone) to 255. With a `cue` it never goes below
/// [`CUE_ALPHA`]: that is what says at rest that there is more than shows.
pub(crate) fn bar_alpha(ms: u16, cue: Cue, theme: &Theme) -> u8 {
    let floor = if cue.bar() { CUE_ALPHA } else { 0 };
    if ms == BAR_HIDDEN {
        return floor;
    }
    let (hold, fade) = (theme.motion.bar_hold_ms, theme.motion.bar_fade_ms);
    let ms = u32::from(ms);
    let alpha = if ms < hold {
        255
    } else if ms >= hold.saturating_add(fade) {
        0
    } else {
        (255 - (ms - hold) * 255 / fade) as u8
    };
    alpha.max(floor)
}

/// The colour of a bar at full strength: between the hairline and the strong ink.
pub(crate) fn bar_base(theme: &Theme) -> Color {
    crate::theme::mix(theme.colors.border, theme.colors.border_strong, 450)
}

/// The colour a bar at `alpha` is drawn in: the theme's strong border, faded; without blending (`can_blend` false)
/// it is drawn whole until half faded, then not at all. `None` when nothing is drawn.
pub(crate) fn bar_color(theme: &Theme, alpha: u8, can_blend: bool) -> Option<Color> {
    let base = bar_base(theme);
    match (alpha, can_blend) {
        (0, _) => None,
        (a, true) => Some(base.with_alpha((u16::from(base.a) * u16::from(a) / 255) as u8)),
        (a, false) if a >= 128 => Some(base),
        _ => None,
    }
}

impl<const N: usize> Tree<N> {
    /// Container `i`'s content moved: its bar shows at full strength from now. The move itself redraws the bar.
    pub(crate) fn wake_bar(&mut self, i: usize) {
        if let Kind::Scroll { bar, .. } = &mut self.nodes[i].kind {
            *bar = 0;
            self.bars_awake = true;
        }
    }

    /// Steps every showing scrollbar by `dt_ms`, redrawing the column of each one whose strength changed. True while
    /// one is still showing, or changed in this step (its last redraw needs a frame).
    pub(crate) fn advance_bars(&mut self, theme: &Theme, dt_ms: u32) -> bool {
        if !self.bars_awake {
            return false;
        }
        let held = self
            .drag
            .filter(|d| d.moving)
            .and_then(|d| self.slot(d.scroll));
        let shifting = self.shift.and_then(|s| self.slot(s.scroll));
        let step = u16::try_from(dt_ms).unwrap_or(u16::MAX - 1);
        let (mut awake, mut changed) = (false, false);
        for i in 0..self.nodes.len() {
            if !self.nodes[i].alive() {
                continue;
            }
            let Kind::Scroll { bar, cue, .. } = self.nodes[i].kind else {
                continue;
            };
            if bar == BAR_HIDDEN {
                continue;
            }
            let next = if held == Some(i) {
                0
            } else {
                let t = bar.saturating_add(step);
                let end = theme
                    .motion
                    .bar_hold_ms
                    .saturating_add(theme.motion.bar_fade_ms);
                if u32::from(t) >= end { BAR_HIDDEN } else { t }
            };
            if let Kind::Scroll { bar, .. } = &mut self.nodes[i].kind {
                *bar = next;
            }
            if bar_alpha(bar, cue, theme) != bar_alpha(next, cue, theme) {
                changed = true;
                // A container whose pixels are being moved redraws its bar column anyway (see `shift_plan`).
                if shifting != Some(i) {
                    let rect = self.nodes[i].rect;
                    self.add_damage(if self.nodes[i].kind.scrolls_x() {
                        bar_row(rect, theme)
                    } else {
                        bar_column(rect, theme)
                    });
                }
            }
            awake |= next != BAR_HIDDEN;
        }
        self.bars_awake = awake;
        awake || changed
    }

    /// Sets what scroll container `id` shows at rest to say that there is more than fits ([`Cue`]); by default the bar fades away
    /// after a move and nothing says the container scrolls. Does nothing for another kind of node.
    pub fn set_scroll_cue(&mut self, id: crate::NodeId, on: Cue) {
        let Some(i) = self.slot(id) else { return };
        let rect = self.nodes[i].rect;
        if let Kind::Scroll { cue, .. } = &mut self.nodes[i].kind
            && *cue != on
        {
            *cue = on;
            self.add_damage(rect);
        }
    }

    /// Sets which part of its children a snapping container `id` rests on ([`SnapAlign`]; start by default). Only a container made
    /// with `Style::snap(true)` snaps; does nothing for another kind of node.
    pub fn set_snap_align(&mut self, id: crate::NodeId, how: SnapAlign) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Scroll { snap, .. } = &mut self.nodes[i].kind {
            *snap = how;
        }
    }

    /// Makes a snapping container `id` snap only when a rest place is near where the content would stop (about a third of the
    /// window; CSS `scroll-snap-type: proximity`), and let it stop anywhere else. Off by default (`mandatory`: always snaps).
    pub fn set_snap_proximity(&mut self, id: crate::NodeId, on: bool) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Scroll { proximity, .. } = &mut self.nodes[i].kind {
            *proximity = on;
        }
    }

    /// Sets how much room `id` keeps at each end of its window when it rests on a child (CSS `scroll-padding`): a child that
    /// rests at the start sits `px` in from the top (or left) edge, one that rests at the end `px` in from the other edge.
    pub fn set_scroll_padding(&mut self, id: crate::NodeId, px: u8) {
        let Some(i) = self.slot(id) else { return };
        if let Kind::Scroll { snap_pad, .. } = &mut self.nodes[i].kind {
            *snap_pad = px;
        }
    }

    /// How strongly container `id`'s scrollbar shows now, 0 (hidden) to 255; `None` for a stale handle or another
    /// kind of node.
    #[must_use]
    pub fn scrollbar_alpha(&self, id: crate::NodeId, theme: &Theme) -> Option<u8> {
        let i = self.slot(id)?;
        match self.nodes[i].kind {
            Kind::Scroll { bar, cue, .. } => Some(bar_alpha(bar, cue, theme)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;

    const T: Theme = crate::theme::BITMAP_TEST;

    #[test]
    fn a_bar_holds_then_fades_then_is_gone() {
        let (hold, fade) = (T.motion.bar_hold_ms as u16, T.motion.bar_fade_ms as u16);
        assert_eq!(bar_alpha(BAR_HIDDEN, Cue::None, &T), 0);
        assert_eq!(bar_alpha(0, Cue::None, &T), 255);
        assert_eq!(bar_alpha(hold - 1, Cue::None, &T), 255);
        assert!((100..160).contains(&bar_alpha(hold + fade / 2, Cue::None, &T)));
        assert_eq!(bar_alpha(hold + fade, Cue::None, &T), 0);
        let mut instant = T;
        instant.motion.bar_fade_ms = 0;
        assert_eq!(
            bar_alpha(hold, Cue::None, &instant),
            0,
            "no fade: gone at once, no division by zero"
        );
    }

    #[test]
    fn a_cue_keeps_a_faint_bar_at_rest_that_still_shows_without_blending() {
        let (hold, fade) = (T.motion.bar_hold_ms as u16, T.motion.bar_fade_ms as u16);
        assert_eq!(bar_alpha(BAR_HIDDEN, Cue::Bar, &T), CUE_ALPHA);
        assert_eq!(bar_alpha(hold + fade, Cue::Bar, &T), CUE_ALPHA);
        assert_eq!(
            bar_alpha(0, Cue::Bar, &T),
            255,
            "a move still shows it whole"
        );
        assert!(bar_color(&T, CUE_ALPHA, true).is_some());
        assert!(bar_color(&T, CUE_ALPHA, false).is_some());
    }

    #[test]
    fn without_blending_a_bar_is_whole_until_half_faded() {
        let full = super::bar_base(&T);
        assert_eq!(bar_color(&T, 255, true), Some(full));
        assert_eq!(bar_color(&T, 0, true), None);
        assert!(bar_color(&T, 100, true).is_some_and(|c| c.a < full.a));
        assert_eq!(bar_color(&T, 128, false), Some(full));
        assert_eq!(bar_color(&T, 127, false), None);
    }

    #[test]
    fn the_column_is_at_the_right_edge_and_never_wider_than_the_container() {
        let c = bar_column(Rect::new(10, 20, 100, 50), &T);
        assert_eq!((c.right(), c.y, c.h), (110, 20, 50));
        assert!(c.w >= T.track_height.clamp(2, 6));
        assert!(bar_column(Rect::new(0, 0, 3, 9), &T).w <= 3);
    }
}
