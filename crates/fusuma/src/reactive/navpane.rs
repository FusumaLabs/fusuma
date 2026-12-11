//! A navigation pane that opens and closes on a spring and can be pulled out or in by hand.
//!
//! The app keeps a [`NavPane`] in its model. Three messages drive it: a press on the button calls
//! [`toggle`](NavPane::toggle), the bar's drag calls [`drag`](NavPane::drag), and its release calls
//! [`release`](NavPane::release); a frame subscription calls [`tick`](NavPane::tick) while
//! [`is_moving`](NavPane::is_moving). [`nav_pane`] lays out the pane, the draggable bar and the page.
//!
//! While a finger holds the bar the pane follows it (with a rubber band beyond the two ends). When it lets go, the pane keeps
//! the speed the finger had: a flick throws it open or shut, a slow pull settles on the nearer end, always on a spring, so a
//! new target in mid-flight bends the motion and never jumps.

use core::cell::Cell;

use fusuma_anim::{Fx, Spring, SpringConfig};

use super::View;
use super::components::splitter;
use super::container::{column, row};
use crate::Length;

/// The room a [`NavPane`] works in, in pixels (nothing, until a view gives it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavSpan {
    /// The width of the row the pane and the page share.
    pub total: u32,
    /// The width of the closed pane (a rail of icons; 0 hides it).
    pub rail: u32,
    /// The width of the open pane.
    pub full: u32,
}

/// How far, in thousandths of the way from closed to open.
const OPEN: i32 = 1000;
/// A projected throw this far on (milliseconds of the finger's speed) decides which end a release goes to.
const THROW_MS: i32 = 220;
/// The width, in pixels, a pane is drawn from when it is pushed in from the edge.
const PUSH_MIN: u32 = 24;
/// Past an end the pane follows the finger a third as far.
const RESISTANCE: i32 = 3;

/// The state of a pane that opens, closes and is pulled: where it is, how fast, and whether a hand holds it.
#[derive(Clone, Debug)]
pub struct NavPane {
    spring: Spring,
    /// The room the last view laid it out in: the bar's position is a share of the row, and this turns it into a width.
    span: Cell<NavSpan>,
    open: bool,
    held: bool,
    /// Where the hand last put it, and how far it moved since the last tick (thousandths).
    at: i32,
    moved: i32,
    /// The hand's speed, thousandths per second (smoothed).
    speed: i32,
}

impl PartialEq for NavPane {
    fn eq(&self, other: &Self) -> bool {
        // The span is what the last view saw, not part of the state.
        (self.open, self.held, self.openness()) == (other.open, other.held, other.openness())
    }
}

impl Eq for NavPane {}

impl NavPane {
    /// The spring a pane settles on.
    pub const SPRING: SpringConfig = SpringConfig::SPATIAL;

    /// A pane at rest, open or closed.
    #[must_use]
    pub fn new(open: bool) -> Self {
        let at = if open { OPEN } else { 0 };
        Self {
            spring: Spring::new(Self::SPRING, Fx::from_int(at)),
            span: Cell::new(NavSpan::default()),
            open,
            held: false,
            at,
            moved: 0,
            speed: 0,
        }
    }

    /// Whether it is, or is going to be, open.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Whether a hand holds it.
    #[must_use]
    pub const fn is_held(&self) -> bool {
        self.held
    }

    /// Whether it has to be ticked: it is held or still on its way.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.held || !self.spring.is_at_rest()
    }

    /// How open it is now: 0 closed, 1000 open; a little beyond either end while it overshoots or is pulled past.
    #[must_use]
    pub fn openness(&self) -> i32 {
        self.spring.position().round()
    }

    /// Whether it is nearer the rail than the full pane (what to draw in it: the icons, or the labels).
    #[must_use]
    pub fn is_rail(&self) -> bool {
        self.openness() < OPEN / 2
    }

    /// Tells it the room it works in. [`nav_pane`] does this at every view, so the bar's drag, which arrives as a share of the
    /// row, can be turned into a width; call it by hand only to drive a pane without the view.
    pub fn set_span(&self, span: NavSpan) {
        self.span.set(span);
    }

    /// The width in pixels now, in the room the last view gave it.
    #[must_use]
    pub fn width(&self) -> u32 {
        let span = self.span.get();
        let (rail, full) = (i64::from(span.rail), i64::from(span.full));
        let w = rail + (full - rail) * i64::from(self.openness()) / i64::from(OPEN);
        w.clamp(0, i64::from(span.total)) as u32
    }

    /// Opens it if it is shut and shuts it if it is open, from wherever it is and at whatever speed it has.
    pub fn toggle(&mut self) {
        self.go(!self.open);
    }

    /// Goes to open or closed on the spring.
    pub fn go(&mut self, open: bool) {
        self.open = open;
        self.held = false;
        let end = if open { OPEN } else { 0 };
        // Already there and still: nothing to move, and nothing to wake a frame for.
        if self.spring.is_at_rest() && self.openness() == end {
            return;
        }
        self.spring.set_target(Fx::from_int(end));
    }

    /// The bar was dragged to `permille` thousandths of the row: the pane follows the hand.
    pub fn drag(&mut self, permille: u16) {
        let span = self.span.get();
        if span.total == 0 || span.full <= span.rail {
            return;
        }
        let w = i64::from(permille) * i64::from(span.total) / 1000;
        let span_px = i64::from(span.full - span.rail);
        let mut x = ((w - i64::from(span.rail)) * i64::from(OPEN) / span_px) as i32;
        if x < 0 {
            x /= RESISTANCE;
        } else if x > OPEN {
            x = OPEN + (x - OPEN) / RESISTANCE;
        }
        // The first place of a hold is where the hand landed, not a move.
        if self.held {
            self.moved += x - self.at;
        } else {
            self.speed = 0;
            self.moved = 0;
        }
        self.held = true;
        self.at = x;
        self.spring.snap_to(Fx::from_int(x));
    }

    /// The hand let go: it keeps the speed the hand had, and settles on the end that speed and place point to.
    pub fn release(&mut self) {
        let was_held = self.held;
        self.held = false;
        let x = if was_held { self.at } else { self.openness() };
        let v = if was_held { self.speed } else { 0 };
        self.open = x + v * THROW_MS / 1000 >= OPEN / 2;
        self.spring.snap_to(Fx::from_int(x));
        let end = if self.open { OPEN } else { 0 };
        if x != end || v != 0 {
            self.spring.set_target(Fx::from_int(end));
            self.spring.impulse(Fx::from_int(v));
        }
        self.speed = 0;
        self.moved = 0;
    }

    /// Advances `dt_ms` milliseconds. Returns whether it is still moving.
    pub fn tick(&mut self, dt_ms: u32) -> bool {
        if self.held {
            if dt_ms > 0 {
                let now = self.moved * 1000 / dt_ms.min(100) as i32;
                self.speed = (self.speed * 6 + now * 4) / 10;
            }
            self.moved = 0;
            return true;
        }
        self.spring.step(dt_ms)
    }

    /// Stops where it is going without the motion (a person who asked for none).
    pub fn settle(&mut self) {
        self.held = false;
        self.speed = 0;
        self.spring
            .snap_to(Fx::from_int(if self.open { OPEN } else { 0 }));
    }
}

/// The pane, a bar to pull it by, and the page. `side(width, rail)` builds the pane at the `width` it has now (`rail` says which
/// of its two faces to draw); `on_drag` and `on_release` are the messages the bar sends, which the app gives to
/// [`NavPane::drag`] and [`NavPane::release`].
///
/// # Example
///
/// ```
/// use fusuma::{column, nav_pane, text, NavPane, NavSpan};
/// let pane = NavPane::new(true);
/// let span = NavSpan { total: 800, rail: 80, full: 240 };
/// let view = nav_pane(
///     &pane,
///     span,
///     i32::from,
///     -1,
///     |width, _rail| column((text("Menu"),)).width(fusuma::Length::Fixed(width)),
///     column((text("Page"),)),
/// );
/// # fusuma::doc::picture::<i32, _>("nav_pane", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["Menu", "Page"]);
/// ```
#[must_use]
pub fn nav_pane<'a, M, S, P>(
    pane: &NavPane,
    span: NavSpan,
    on_drag: fn(u16) -> M,
    on_release: M,
    side: impl FnOnce(u32, bool) -> S,
    page: P,
) -> impl View<M> + 'a
where
    M: Clone + 'a,
    S: View<M> + 'a,
    P: View<M> + 'a,
{
    pane.set_span(span);
    let width = pane.width();
    row((
        side(width, pane.is_rail()),
        splitter(share(width, span), on_drag).on_release(on_release),
        column((page,))
            .width(Length::Fill(1))
            .align(crate::CrossAlign::Stretch),
    ))
    .gap(0)
    .align(crate::CrossAlign::Stretch)
    .width(Length::Fill(1))
    .height(Length::Fill(1))
}

/// A pane for a phone: the same as [`nav_pane`], but the page keeps the whole width of the row and the pane pushes it
/// aside, off the screen's right edge, as it opens. Closed, the pane is nothing (`span.rail` 0) and its bar sits at the left
/// edge, where its wide hold lets a finger pull the pane out with an edge swipe; a pull back, a flick or a tap on the
/// page's button shuts it. (The example shows it open.) The same messages and the same [`NavPane`] drive it.
///
/// # Example
///
/// ```
/// use fusuma::{column, nav_pane_push, text, NavPane, NavSpan};
/// let pane = NavPane::new(true);
/// let span = NavSpan { total: 360, rail: 0, full: 280 };
/// let view = nav_pane_push(
///     &pane,
///     span,
///     i32::from,
///     -1,
///     |width, _| column((text("Menu"),)).width(fusuma::Length::Fixed(width)),
///     column((text("Page"),)),
/// );
/// # fusuma::doc::picture::<i32, _>("nav_pane_push", &view);
/// let built = fusuma::doc::built::<i32, _>(&view);
/// assert_eq!(built.texts(), ["Menu", "Page"]);
/// ```
#[must_use]
pub fn nav_pane_push<'a, M, S, P>(
    pane: &NavPane,
    span: NavSpan,
    on_drag: fn(u16) -> M,
    on_release: M,
    side: impl FnOnce(u32, bool) -> S,
    page: P,
) -> impl View<M> + 'a
where
    M: Clone + 'a,
    S: View<M> + 'a,
    P: View<M> + 'a,
{
    pane.set_span(span);
    let width = pane.width();
    row((
        // A pane narrower than its own padding would take that much room: until it is wider than that, an empty strip.
        if width < PUSH_MIN {
            super::Either::First(column(()).width(Length::Fixed(width)))
        } else {
            super::Either::Second(side(width, pane.is_rail()))
        },
        // No width of its own: the page keeps the whole row. The bar's hold reaches out to both sides of the edge.
        super::styled(
            crate::Style::new().width(Length::Fixed(0)),
            splitter(share(width, span), on_drag).on_release(on_release),
        ),
        column((page,))
            .width(Length::Fixed(span.total))
            .align(crate::CrossAlign::Stretch),
    ))
    .gap(0)
    .align(crate::CrossAlign::Stretch)
    .width(Length::Fill(1))
    .height(Length::Fill(1))
}

/// The bar's place as thousandths of the row.
fn share(width: u32, span: NavSpan) -> u16 {
    if span.total == 0 {
        0
    } else {
        (u64::from(width) * 1000 / u64::from(span.total)).min(1000) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPAN: NavSpan = NavSpan {
        total: 1000,
        rail: 100,
        full: 300,
    };

    fn settle(p: &mut NavPane) -> u32 {
        let mut ms = 0;
        while p.tick(8) {
            ms += 8;
            assert!(ms < 5000, "never settles");
        }
        ms
    }

    #[test]
    fn a_toggle_carries_the_pane_to_the_other_end_on_a_spring() {
        let mut p = NavPane::new(true);
        p.set_span(SPAN);
        assert_eq!((p.openness(), p.width(), p.is_moving()), (1000, 300, false));
        p.toggle();
        assert!(p.is_moving() && !p.is_open());
        p.tick(40);
        let mid = p.width();
        assert!(mid < 300 && mid > 100, "on the way, not jumped: {mid}");
        settle(&mut p);
        assert_eq!((p.width(), p.is_rail()), (100, true));
    }

    #[test]
    fn a_new_target_in_flight_bends_the_motion() {
        let mut p = NavPane::new(true);
        p.set_span(SPAN);
        p.toggle();
        p.tick(50);
        let at = p.openness();
        p.toggle();
        p.tick(8);
        assert!(
            (p.openness() - at).abs() < 150,
            "no jump: {at} -> {}",
            p.openness()
        );
        settle(&mut p);
        assert_eq!(p.openness(), 1000);
    }

    #[test]
    fn the_pane_follows_the_hand_and_resists_past_the_ends() {
        let mut p = NavPane::new(false);
        p.set_span(SPAN);
        // 200 px: halfway between the rail (100) and the full pane (300).
        p.drag(200);
        assert_eq!((p.openness(), p.width(), p.is_held()), (500, 200, true));
        // 600 px is 2.5 times as far as the full pane: held back to a third of the excess.
        p.drag(600);
        assert_eq!(p.openness(), 1000 + (2500 - 1000) / 3);
        p.drag(0);
        assert_eq!(p.openness(), -500 / 3);
    }

    #[test]
    fn a_slow_pull_settles_on_the_nearer_end_and_a_flick_throws_it_the_other_way() {
        let mut p = NavPane::new(false);
        p.set_span(SPAN);
        p.drag(150);
        p.tick(16);
        p.release();
        settle(&mut p);
        assert!(
            !p.is_open() && p.openness() == 0,
            "a quarter of the way goes back"
        );

        // A flick: the hand moves 300 thousandths in 50 ms, from a quarter of the way, and lets go still short of half.
        let mut p = NavPane::new(false);
        p.set_span(SPAN);
        for permille in [130u16, 150, 170, 190] {
            p.drag(permille);
            p.tick(8);
        }
        p.release();
        assert!(p.is_open(), "a flick opens it");
        settle(&mut p);
        assert_eq!(p.openness(), 1000);

        // The same flick the other way shuts an open pane.
        let mut p = NavPane::new(true);
        p.set_span(SPAN);
        for permille in [270u16, 250, 230, 210] {
            p.drag(permille);
            p.tick(8);
        }
        p.release();
        assert!(!p.is_open());
    }

    #[test]
    fn a_release_with_no_hand_on_it_settles_where_it_is() {
        let mut p = NavPane::new(true);
        p.release();
        assert!(p.is_open());
        assert!(!p.is_moving());
        let mut p = NavPane::new(false);
        p.settle();
        assert_eq!(p.openness(), 0);
    }

    #[test]
    fn the_pane_view_has_the_pane_a_bar_and_the_page() {
        let mut p = NavPane::new(false);
        let v = nav_pane(
            &p,
            SPAN,
            i32::from,
            -1,
            |w, rail| {
                assert_eq!((w, rail), (100, true));
                column((crate::text("R"),))
            },
            crate::text("Page"),
        );
        let built = crate::doc::built::<i32, _>(&v);
        assert_eq!(built.texts(), ["R", "Page"]);
        p.go(true);
        p.settle();
        assert_eq!(p.width(), 300);
    }
}
