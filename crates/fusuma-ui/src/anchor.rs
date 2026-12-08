//! Anchored panels: a panel that sits next to another widget (its anchor), on a side of it, and keeps on screen. A menu is one
//! (see `menu`); so are a tooltip and a hover card, which are not modal: they take no focus, dim nothing and let the page answer, and
//! open by themselves when the pointer rests on their anchor for a while and close when it leaves.
//!
//! The place is CSS anchor positioning's `position-area` with `position-try-fallbacks: flip-block, flip-inline`: the panel goes on the
//! `side` of the anchor, lined up by `align` along it; when it does not fit there it goes on the opposite side if that fits better,
//! and in the end it is shifted until it lies inside the screen.

use fusuma_render::{Point, Rect, Size};

use crate::theme::TextRole;
use crate::tree::{BuildError, Kind, NodeId, Popover, Sheet, Style, Tree};

/// How many popovers can open by themselves on a hover at once.
pub const MAX_HOVERS: usize = 8;

/// Space between the anchor and its panel.
const OFFSET: u32 = 2;

/// How long the pointer rests on the anchor before a tooltip opens, in milliseconds.
pub const TOOLTIP_DELAY_MS: u16 = 500;

pub use tsubo::anchor::{Align, Side};

/// A popover that opens when the pointer has rested on its anchor for `delay` milliseconds, and closes when it leaves both.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HoverLink {
    anchor: NodeId,
    panel: NodeId,
    delay: u16,
    /// Milliseconds the pointer has been over it (while it is closed).
    waited: u16,
    /// A press is down on the anchor (a finger, or a mouse button held).
    pressed: bool,
    /// The panel opened while the press was held (a long press on a touch screen, where nothing hovers): it stays after the
    /// lift, until a press lands outside the anchor and the panel.
    pinned: bool,
}

impl<const N: usize> Tree<N> {
    /// Adds a panel that is not modal, closed: a hover card (give it children) or the frame of a tooltip. It sits on `side` of
    /// the anchor, lined up by `align`. Open it by hand with [`open_popover`](Self::open_popover), or let a hover do it
    /// ([`open_on_hover`](Self::open_on_hover)).
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn popover(
        &mut self,
        parent: Option<NodeId>,
        side: Side,
        align: Align,
        style: Style,
    ) -> Result<NodeId, BuildError> {
        self.add(
            parent,
            Kind::Dialog {
                open: false,
                prev: None,
                popover: Some(Popover {
                    anchor: None,
                    side,
                    align,
                    modal: false,
                }),
                shown: 0,
                sheet: Sheet::No,
            },
            style,
        )
    }

    /// Adds a tooltip: a small panel with `text` on `side` of `anchor`, centred on it, that opens when the pointer rests on `anchor`
    /// for `TOOLTIP_DELAY_MS` and closes when it leaves. The anchor has to be a widget that answers the pointer, or the app has to
    /// open the tooltip itself.
    ///
    /// # Errors
    /// [`BuildError`] when the node cannot be added there.
    pub fn tooltip(
        &mut self,
        parent: Option<NodeId>,
        anchor: NodeId,
        text: &str,
        side: Side,
    ) -> Result<NodeId, BuildError> {
        let panel = self.popover(parent, side, Align::Center, Style::new().padding(6))?;
        self.label(Some(panel), text, TextRole::Caption)?;
        self.open_on_hover(panel, anchor, TOOLTIP_DELAY_MS);
        Ok(panel)
    }

    /// Makes `panel` (a [`popover`](Self::popover)) open after the pointer has rested on `anchor` for `delay_ms`, and close when it
    /// is on neither the anchor nor the panel (so the pointer can move onto a hover card). A new link for the same panel replaces
    /// the old one; when all [`MAX_HOVERS`] are taken the call does nothing.
    pub fn open_on_hover(&mut self, panel: NodeId, anchor: NodeId, delay_ms: u16) {
        let link = HoverLink {
            anchor,
            panel,
            delay: delay_ms,
            waited: 0,
            pressed: false,
            pinned: false,
        };
        let known = self
            .hovers
            .iter()
            .position(|h| h.is_some_and(|h| h.panel == panel));
        if let Some(k) = known {
            // Said again by a view that is built every frame: the wait that is running goes on.
            if let Some(old) = self.hovers[k]
                && old.anchor == anchor
            {
                self.hovers[k] = Some(HoverLink {
                    waited: old.waited,
                    pressed: old.pressed,
                    pinned: old.pinned,
                    ..link
                });
            } else {
                self.hovers[k] = Some(link);
            }
        } else if let Some(at) = self.hovers.iter().position(Option::is_none) {
            self.hovers[at] = Some(link);
        }
    }

    /// Where `panel` (a [`popover`](Self::popover)) sits: the side of its anchor and how it lines up.
    pub fn set_popover_side(&mut self, panel: NodeId, side: Side, align: Align) {
        let Some(i) = self.slot(panel) else { return };
        if let Kind::Dialog {
            popover: Some(p), ..
        } = &mut self.nodes[i].kind
            && (p.side, p.align) != (side, align)
        {
            (p.side, p.align) = (side, align);
            self.request(i, crate::tree::Flags::LAYOUT | crate::tree::Flags::PAINT);
        }
    }

    /// Opens a popover by hand on `anchor`, without the focus moving.
    pub fn open_popover(&mut self, panel: NodeId, anchor: NodeId) {
        if self.anchor_to(panel, anchor) {
            self.open_dialog(panel);
        }
    }

    /// Hangs popover `panel` from `anchor`; an anchor that is gone leaves it with none (it opens in the corner). Refused (false) when
    /// `panel` is not a popover or `anchor` is the panel or in it: the panel would be placed by where it is.
    pub(crate) fn anchor_to(&mut self, panel: NodeId, anchor: NodeId) -> bool {
        let Some(i) = self.slot(panel) else {
            return false;
        };
        let a = self.slot(anchor);
        if a.is_some_and(|a| self.is_in_or_self(a, i)) {
            return false;
        }
        let anchor = a.map(|a| self.id_of(a));
        if let Kind::Dialog {
            popover: Some(p), ..
        } = &mut self.nodes[i].kind
        {
            p.anchor = anchor;
            true
        } else {
            false
        }
    }

    /// A press began at `p`: marks the hover links whose anchor it is on, and closes a panel held open by an earlier long press when
    /// the press is outside both its anchor and the panel.
    pub(crate) fn hover_press(&mut self, p: Point) {
        for k in 0..MAX_HOVERS {
            let Some(mut link) = self.hovers[k] else {
                continue;
            };
            let (Some(a), Some(pa)) = (self.slot(link.anchor), self.slot(link.panel)) else {
                continue;
            };
            let on = |i: usize| !self.nodes[i].rect.is_empty() && self.nodes[i].rect.contains(p);
            link.pressed = on(a);
            if link.pinned && !(on(a) || on(pa)) {
                link.pinned = false;
                self.close_dialog(link.panel);
            }
            self.hovers[k] = Some(link);
        }
    }

    /// Closes the cards held open by a long press; whether there was one.
    pub(crate) fn hover_unpin(&mut self) -> bool {
        let mut any = false;
        for k in 0..MAX_HOVERS {
            let Some(mut link) = self.hovers[k] else {
                continue;
            };
            if link.pinned {
                link.pinned = false;
                any = true;
                self.close_dialog(link.panel);
                self.hovers[k] = Some(link);
            }
        }
        any
    }

    /// The press ended or the pointer left: the held press of every hover link is over (a panel it opened stays).
    pub(crate) fn hover_release(&mut self) {
        for link in self.hovers.iter_mut().flatten() {
            link.pressed = false;
        }
    }

    /// Moves the hover timers on by `dt_ms`: opens the panels whose anchor the pointer has rested on, closes the ones it left. True
    /// while one is waiting to open.
    pub(crate) fn advance_hovers(&mut self, dt_ms: u32) -> bool {
        let mut waiting = false;
        let blocked = self.modal().is_some();
        for k in 0..MAX_HOVERS {
            let Some(mut link) = self.hovers[k] else {
                continue;
            };
            let (Some(a), Some(p)) = (self.slot(link.anchor), self.slot(link.panel)) else {
                // One of them is gone: so is the link.
                self.hovers[k] = None;
                continue;
            };
            let open = self.is_dialog_open(link.panel);
            let over =
                |r: Rect, at: Option<Point>| at.is_some_and(|at| !r.is_empty() && r.contains(at));
            let on_anchor = !self.nodes[a].hidden() && over(self.nodes[a].rect, self.pointer);
            let on_panel = open && over(self.nodes[p].rect, self.pointer);
            if open && link.pinned && !blocked {
                // Held open by a long press: only a press elsewhere closes it ([`Tree::hover_press`]).
            } else if blocked || !(on_anchor || on_panel) {
                link.waited = 0;
                link.pinned = false;
                if open {
                    self.close_dialog(link.panel);
                }
            } else if !open {
                link.waited = link
                    .waited
                    .saturating_add(u16::try_from(dt_ms).unwrap_or(u16::MAX));
                if link.waited >= link.delay {
                    link.pinned = link.pressed;
                    self.open_popover(link.panel, link.anchor);
                } else {
                    waiting = true;
                }
            }
            self.hovers[k] = Some(link);
        }
        waiting
    }

    /// Milliseconds until the next panel is due to open.
    pub(crate) fn hover_deadline(&self) -> Option<u32> {
        self.hovers
            .iter()
            .flatten()
            .filter(|h| h.waited > 0 && h.waited < h.delay && !self.is_dialog_open(h.panel))
            .map(|h| u32::from(h.delay - h.waited))
            .min()
    }

    /// Where popover `i` goes: on its side of the anchor (the other side if only that one fits), lined up by its alignment, never
    /// outside `bounds` less `margin`.
    pub(crate) fn popover_rect(&self, i: usize, p: Popover, bounds: Rect, margin: u32) -> Rect {
        let inner = Rect::new(
            bounds.x.saturating_add(margin as i32),
            bounds.y.saturating_add(margin as i32),
            bounds.w.saturating_sub(margin.saturating_mul(2)),
            bounds.h.saturating_sub(margin.saturating_mul(2)),
        );
        let anchor = p
            .anchor
            .and_then(|a| self.slot(a))
            .map_or(Rect::new(inner.x, inner.y, 0, 0), |a| self.nodes[a].rect);
        let want: Size = self.nodes[i].size;
        let vertical = matches!(p.side, Side::Below | Side::Above);
        // A menu is at least as wide as its widget.
        let w = if p.modal && vertical {
            want.w.max(anchor.w)
        } else {
            want.w
        }
        .min(inner.w);
        let h = want.h.min(inner.h);
        tsubo::anchor::place(anchor, Size::new(w, h), inner, p.side, p.align, OFFSET)
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::Rect;
    use fusuma_render_vello_cpu::VelloCpu;

    use super::*;
    use crate::event::Pointer;
    use crate::theme::{ButtonVariant, Theme};
    use crate::tree::{ActionKind, CrossAlign, Length};

    const THEME: Theme = crate::theme::BITMAP_TEST;

    fn screen() -> VelloCpu {
        fusuma_render_vello_cpu::new(300, 300).unwrap()
    }

    #[test]
    fn a_panel_sits_on_its_side_lined_up_flipped_and_kept_inside() {
        let inner = Rect::new(0, 0, 300, 300);
        let anchor = Rect::new(100, 100, 40, 20);
        let size = Size::new(60, 30);
        let at =
            |side, align, anchor| tsubo::anchor::place(anchor, size, inner, side, align, OFFSET);
        assert_eq!(
            at(Side::Below, Align::Start, anchor),
            Rect::new(100, 122, 60, 30)
        );
        assert_eq!(
            at(Side::Below, Align::Center, anchor),
            Rect::new(90, 122, 60, 30)
        );
        assert_eq!(
            at(Side::Below, Align::End, anchor),
            Rect::new(80, 122, 60, 30)
        );
        assert_eq!(
            at(Side::Above, Align::Center, anchor),
            Rect::new(90, 68, 60, 30)
        );
        assert_eq!(
            at(Side::Right, Align::Center, anchor),
            Rect::new(142, 95, 60, 30)
        );
        assert_eq!(
            at(Side::Left, Align::Start, anchor),
            Rect::new(38, 100, 60, 30)
        );
        // No room below: it goes above. No room either side: it stays on its side, shifted in.
        let low = Rect::new(100, 270, 40, 20);
        assert_eq!(at(Side::Below, Align::Start, low).y, 270 - 2 - 30);
        assert_eq!(
            at(Side::Below, Align::Start, Rect::new(280, 100, 40, 20)).x,
            240
        );
        let tall = tsubo::anchor::place(
            Rect::new(0, 140, 300, 20),
            Size::new(60, 200),
            inner,
            Side::Below,
            Align::Start,
            OFFSET,
        );
        assert!(tall.y >= 0 && tall.bottom() <= 300);
        // Beside the anchor, flipped when the right side has no room.
        assert_eq!(
            at(Side::Right, Align::Start, Rect::new(250, 100, 40, 20)).x,
            250 - 2 - 60
        );
    }

    struct Ui {
        t: Tree<16>,
        button: NodeId,
        panel: NodeId,
        behind: NodeId,
    }

    fn ui() -> Ui {
        let mut t = Tree::<16>::new();
        let root = t
            .column(
                None,
                Style::new().gap(20).padding(20).align(CrossAlign::Start),
            )
            .unwrap();
        let button = t
            .button(Some(root), "Save", ButtonVariant::Primary)
            .unwrap();
        t.spacer(Some(root), Style::new().height(Length::Fixed(100)))
            .unwrap();
        let behind = t
            .button(Some(root), "Other", ButtonVariant::Secondary)
            .unwrap();
        let panel = t
            .tooltip(Some(root), button, "Save the file", Side::Below)
            .unwrap();
        t.update(&screen(), &THEME, Rect::new(0, 0, 300, 300));
        Ui {
            t,
            button,
            panel,
            behind,
        }
    }

    fn move_to(u: &mut Ui, id: NodeId) {
        let r = u.t.rect(id).unwrap();
        u.t.pointer(Pointer::Move(Point::new(r.x + 3, r.y + 3)));
    }

    fn wait(u: &mut Ui, ms: u32) {
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 300, 300));
        u.t.advance(&THEME, ms);
        u.t.update(&screen(), &THEME, Rect::new(0, 0, 300, 300));
    }

    #[test]
    fn a_tooltip_opens_after_the_pointer_rests_and_closes_when_it_leaves() {
        let mut u = ui();
        assert!(!u.t.is_dialog_open(u.panel));
        let b = u.button;
        move_to(&mut u, b);
        wait(&mut u, 200);
        assert!(!u.t.is_dialog_open(u.panel), "not yet");
        assert!(
            u.t.deadline().is_some_and(|d| d <= 300),
            "the platform is told when to wake: {:?}",
            u.t.deadline()
        );
        wait(&mut u, 400);
        assert!(u.t.is_dialog_open(u.panel));
        let (b, p) = (u.t.rect(u.button).unwrap(), u.t.rect(u.panel).unwrap());
        assert_eq!(p.y, b.bottom() + 2, "under the button");
        assert!(
            (p.x + p.w as i32 / 2 - (b.x + b.w as i32 / 2)).abs() <= 1,
            "centred on it"
        );
        // It takes nothing from the page: no focus, and the other button still answers.
        assert_eq!(u.t.focused(), None);
        let o = u.behind;
        move_to(&mut u, o);
        let r = u.t.rect(o).unwrap();
        let at = Point::new(r.x + 3, r.y + 3);
        u.t.pointer(Pointer::Down(at));
        u.t.pointer(Pointer::Up(at));
        let a = u.t.pop_action().unwrap();
        assert_eq!(
            (a.source, a.kind),
            (o, ActionKind::Clicked),
            "a press goes through to the page"
        );
        wait(&mut u, 16);
        assert!(
            !u.t.is_dialog_open(u.panel),
            "closed when the pointer is elsewhere"
        );
        // Leaving before the delay never opens it.
        let b = u.button;
        move_to(&mut u, b);
        wait(&mut u, 300);
        u.t.pointer(Pointer::Leave);
        wait(&mut u, 600);
        assert!(!u.t.is_dialog_open(u.panel));
    }

    #[test]
    fn a_hover_card_stays_open_while_the_pointer_is_on_it() {
        let mut u = ui();
        let root = u.t.root_id();
        let card =
            u.t.popover(root, Side::Below, Align::Start, Style::new().padding(6))
                .unwrap();
        u.t.label(Some(card), "Details", TextRole::Body).unwrap();
        u.t.open_on_hover(card, u.button, 100);
        wait(&mut u, 16);
        let b = u.button;
        move_to(&mut u, b);
        wait(&mut u, 120);
        assert!(u.t.is_dialog_open(card));
        // The pointer moves onto the card: it stays. Off both, it goes.
        let c = u.t.rect(card).unwrap();
        u.t.pointer(Pointer::Move(Point::new(c.x + 2, c.y + 2)));
        wait(&mut u, 50);
        assert!(u.t.is_dialog_open(card));
        u.t.pointer(Pointer::Move(Point::new(290, 290)));
        wait(&mut u, 50);
        assert!(!u.t.is_dialog_open(card));
    }

    #[test]
    fn a_press_held_on_the_anchor_opens_a_card_that_stays_after_the_lift_until_a_press_elsewhere() {
        let mut u = ui();
        let root = u.t.root_id();
        let card =
            u.t.popover(root, Side::Below, Align::Start, Style::new().padding(6))
                .unwrap();
        u.t.label(Some(card), "Details", TextRole::Body).unwrap();
        u.t.open_on_hover(card, u.button, 100);
        wait(&mut u, 16);
        let b = u.t.rect(u.button).unwrap();
        let on = Point::new(b.x + 3, b.y + 3);
        // A finger: down, held for the delay, up, away (a touch screen sends Leave after the lift).
        u.t.pointer(Pointer::Down(on));
        wait(&mut u, 120);
        assert!(u.t.is_dialog_open(card), "held: it opens");
        u.t.pointer(Pointer::Up(on));
        u.t.pointer(Pointer::Leave);
        wait(&mut u, 600);
        assert!(u.t.is_dialog_open(card), "lifted: it stays");
        // A press on the card does not close it; a press elsewhere does.
        let c = u.t.rect(card).unwrap();
        let inside = Point::new(c.x + 2, c.y + 2);
        u.t.pointer(Pointer::Down(inside));
        u.t.pointer(Pointer::Up(inside));
        u.t.pointer(Pointer::Leave);
        wait(&mut u, 50);
        assert!(u.t.is_dialog_open(card), "a press on the card keeps it");
        let away = Point::new(290, 290);
        u.t.pointer(Pointer::Down(away));
        u.t.pointer(Pointer::Up(away));
        u.t.pointer(Pointer::Leave);
        wait(&mut u, 50);
        assert!(!u.t.is_dialog_open(card), "a press elsewhere closes it");
    }

    #[test]
    fn escape_closes_a_pinned_card_and_only_that_one_first() {
        let mut u = ui();
        let root = u.t.root_id();
        let card =
            u.t.popover(root, Side::Below, Align::Start, Style::new().padding(6))
                .unwrap();
        u.t.label(Some(card), "Details", TextRole::Body).unwrap();
        u.t.open_on_hover(card, u.button, 100);
        wait(&mut u, 16);
        let b = u.t.rect(u.button).unwrap();
        let on = Point::new(b.x + 3, b.y + 3);
        u.t.pointer(Pointer::Down(on));
        wait(&mut u, 120);
        u.t.pointer(Pointer::Up(on));
        u.t.pointer(Pointer::Leave);
        wait(&mut u, 50);
        assert!(u.t.is_dialog_open(card));
        u.t.key(crate::focus::Key::Cancel);
        wait(&mut u, 16);
        assert!(!u.t.is_dialog_open(card), "Escape closes it");
        // Nothing pinned: Escape does nothing to the card (it is closed) and does not panic.
        u.t.key(crate::focus::Key::Cancel);
        // It does not come back by itself while nothing presses.
        wait(&mut u, 600);
        assert!(!u.t.is_dialog_open(card));
    }

    #[test]
    fn a_tap_on_the_anchor_shorter_than_the_delay_opens_nothing_and_a_mouse_hover_still_closes() {
        let mut u = ui();
        let root = u.t.root_id();
        let card =
            u.t.popover(root, Side::Below, Align::Start, Style::new().padding(6))
                .unwrap();
        u.t.label(Some(card), "Details", TextRole::Body).unwrap();
        u.t.open_on_hover(card, u.button, 100);
        wait(&mut u, 16);
        let b = u.t.rect(u.button).unwrap();
        let on = Point::new(b.x + 3, b.y + 3);
        u.t.pointer(Pointer::Down(on));
        wait(&mut u, 40);
        u.t.pointer(Pointer::Up(on));
        u.t.pointer(Pointer::Leave);
        wait(&mut u, 300);
        assert!(!u.t.is_dialog_open(card), "a tap is not a long press");
        // A mouse that only moves in is not pinned: it closes when it leaves.
        u.t.pointer(Pointer::Move(on));
        wait(&mut u, 150);
        assert!(u.t.is_dialog_open(card));
        u.t.pointer(Pointer::Leave);
        wait(&mut u, 50);
        assert!(!u.t.is_dialog_open(card), "hover, not a press: it goes");
        // A press that began elsewhere and is dragged onto the anchor did not press it: the card is not held open.
        let away = Point::new(290, 290);
        u.t.pointer(Pointer::Down(away));
        u.t.pointer(Pointer::Move(on));
        wait(&mut u, 150);
        assert!(u.t.is_dialog_open(card));
        u.t.pointer(Pointer::Up(on));
        u.t.pointer(Pointer::Leave);
        wait(&mut u, 50);
        assert!(
            !u.t.is_dialog_open(card),
            "not pressed on the anchor: not pinned"
        );
    }

    #[test]
    fn a_popover_cannot_hang_from_itself_or_from_what_is_in_it() {
        let mut u = ui();
        let label = u.t.first_child(u.panel).unwrap();
        u.t.open_popover(u.panel, u.panel);
        assert!(!u.t.is_dialog_open(u.panel), "from itself");
        u.t.open_popover(u.panel, label);
        assert!(!u.t.is_dialog_open(u.panel), "from its own label");
        wait(&mut u, 16);
        let b = u.button;
        u.t.open_popover(u.panel, b);
        assert!(u.t.is_dialog_open(u.panel));
    }
}
