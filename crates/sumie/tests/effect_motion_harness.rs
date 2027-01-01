//! A realistic CPU partial-redraw harness for isolated effect motion.
//!
//! A frame is a UI-like scene: a gradient window, a panel with static rows, three
//! filtered groups that move, and a floating chip painted *over* them. The harness
//! keeps the picture between frames, asks [`plan_motion`] for the union of the
//! damage of the groups that changed, and then repaints only that damage: the
//! original background, every overlapping row and chip, and the new filtered
//! groups, all clipped to the damage. Every frame is held to a full reference
//! render of the same scene, byte for byte.
//!
//! Scope: every group is one untransformed item, not nested, with no backdrop read,
//! inside an origin-zero surface. Nothing here claims nested, backdrop, transformed
//! or off-surface support; the harness repaints the whole surface whenever
//! `plan_motion` declines. Sibling content is replayable because the background and
//! the siblings are untransformed, unfiltered draws.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Filter, Gradient, Point, Rect, Renderer};
use sumie::effect_bounds::{Frame, Ink, Scope, plan_motion};

const W: u32 = 200;
const H: u32 = 140;
const SURFACE: Rect = Rect::new(0, 0, W, H);
const PIXELS: u64 = W as u64 * H as u64;

// The static parts of the frame, in destination pixels. `RAIL` and `ROW` lie under
// the moving groups; `CHIP` is painted after them, so a partial redraw has to
// replay it above the new groups as well.
const PANEL: Rect = Rect::new(8, 20, 184, 112);
const RAIL: Rect = Rect::new(16, 34, 118, 14);
const ROW: Rect = Rect::new(24, 62, 126, 12);
const RULE: Rect = Rect::new(0, 18, W, 1);
const CHIP: Rect = Rect::new(138, 44, 54, 22);

/// One isolated, filtered group.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Item {
    /// Complete painted bounds, before padding and before the clip.
    ink: Rect,
    /// Extra ink allowed on the left, top, right and bottom (a glyph's overhang).
    pad: [u32; 4],
    /// The group's corner radius.
    radius: u32,
    filter: Filter,
    /// The group's final, rectangular output clip.
    clip: Rect,
    body: Color,
    /// A translucent panel inside the body: overlapping content in one group.
    gloss: Color,
}

/// A whole frame, with three slots so one group can enter and leave.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scene {
    items: [Option<Item>; 3],
}

/// The complete ink with its padding: the rectangle the caller hands to
/// `push_filter_layer` and the one `plan_motion` bounds the filter's output from.
fn layer(item: &Item) -> Rect {
    let [left, top, right, bottom] = item.pad.map(i64::from);
    let (x, y) = (i64::from(item.ink.x) - left, i64::from(item.ink.y) - top);
    let (w, h) = (
        i64::from(item.ink.w) + left + right,
        i64::from(item.ink.h) + top + bottom,
    );
    Rect::new(
        i32::try_from(x).unwrap(),
        i32::try_from(y).unwrap(),
        u32::try_from(w).unwrap(),
        u32::try_from(h).unwrap(),
    )
}

/// The original background: what a redrawn damage region has to reproduce first.
fn background(r: &mut sumie::Rgba) {
    r.fill_gradient(
        SURFACE,
        0,
        Gradient::vertical(Color::rgb(24, 30, 44), Color::rgb(54, 42, 72)),
    )
    .unwrap();
    r.fill_rect(PANEL, 10, Color::rgba(10, 12, 18, 205))
        .unwrap();
    r.fill_rect(RULE, 0, Color::rgba(255, 255, 255, 38))
        .unwrap();
    r.fill_rect(RAIL, 4, Color::rgb(92, 112, 142)).unwrap();
    r.fill_rect(ROW, 3, Color::rgb(70, 80, 100)).unwrap();
}

/// A sibling drawn over every group, overlapping the moving card.
fn sibling(r: &mut sumie::Rgba) {
    r.fill_rect(CHIP, 8, Color::rgba(255, 206, 120, 190))
        .unwrap();
    r.stroke_rect(CHIP, 8, 1, Color::rgba(255, 240, 200, 220))
        .unwrap();
}

fn group(r: &mut sumie::Rgba, card: &Item, damage: Option<Rect>) {
    r.save().unwrap();
    r.clip(card.clip).unwrap();
    // The complete ink before the clip bounds the group: for a group of one ink this
    // is exactly the plan's `after.input`. A partial redraw leaves the filter free to
    // read ink outside the damage, which is why the damage is the filter output and
    // not just the ink.
    let filtered = r.push_filter_layer(layer(card), card.filter).unwrap();
    // A backend that cannot open the filter group here draws the group as it is, so a
    // partial redraw may only take that path where the group's ink misses the damage.
    assert!(
        filtered || damage.is_none_or(|damage| damage.intersect(&card.ink).is_empty()),
        "{card:?} could not be filtered on a frame that shows it"
    );
    r.fill_rect(card.ink, card.radius, card.body).unwrap();
    r.fill_rect(
        card.ink.inset_by(3, 3, 3, 3),
        card.radius.saturating_sub(2),
        card.gloss,
    )
    .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
}

fn paint(r: &mut sumie::Rgba, scene: &Scene, damage: Option<Rect>) {
    background(r);
    for card in scene.items.iter().flatten() {
        group(r, card, damage);
    }
    sibling(r);
}

/// Repaint only `damage`, replaying the background, new groups and overlapping
/// siblings in their original draw order.
fn paint_clipped(r: &mut sumie::Rgba, scene: &Scene, damage: Rect) {
    r.save().unwrap();
    r.clip(damage).unwrap();
    paint(r, scene, Some(damage));
    r.restore().unwrap();
}

/// Compares a kept picture with the reference, naming the first pixel that differs.
fn assert_same(got: &[u8], want: &[u8], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: different picture sizes");
    let (got, rest) = got.as_chunks::<4>();
    let (want, want_rest) = want.as_chunks::<4>();
    assert!(
        rest.is_empty() && want_rest.is_empty(),
        "{what}: not whole pixels"
    );
    for (at, (a, b)) in got.iter().zip(want).enumerate() {
        if a != b {
            panic!(
                "{what}: pixel ({}, {}) is {a:?}, the reference is {b:?}",
                at % W as usize,
                at / W as usize
            );
        }
    }
}

/// The full reference: the same scene drawn over the whole surface.
fn render(scene: &Scene) -> sumie::Rgba {
    let mut r = sumie::new(W, H).unwrap();
    paint(&mut r, scene, None);
    r
}

fn describe<'a>(card: &Item, ink: &'a [Ink], scope: Scope) -> Frame<'a> {
    Frame {
        ink,
        filter: card.filter,
        clip: card.clip,
        scope,
    }
}

/// The damage one group asks for: `None` when the scope is declined, `Some(None)`
/// when it shows nothing, and otherwise the union of its old and new visible output.
fn plan_item(before: Option<&Item>, after: Option<&Item>, scope: Scope) -> Option<Option<Rect>> {
    let before_ink = before.map(|card| {
        [Ink {
            rect: card.ink,
            padding: card.pad,
        }]
    });
    let after_ink = after.map(|card| {
        [Ink {
            rect: card.ink,
            padding: card.pad,
        }]
    });
    let old = before
        .zip(before_ink.as_ref())
        .map(|(card, ink)| describe(card, ink, scope));
    let new = after
        .zip(after_ink.as_ref())
        .map(|(card, ink)| describe(card, ink, scope));
    plan_motion(old, new, (W, H)).map(|motion| motion.damage)
}

/// What the harness must do for one transition. `None` means a plan was declined
/// (repaint the whole surface); `Some(None)` means nothing changed (draw nothing);
/// `Some(Some(..))` is the union over the groups that changed.
///
/// `plan_motion` has no notion of "unchanged", so the harness compares the groups
/// itself instead of relying on an empty damage.
fn plan_scene(before: &Scene, after: &Scene, scope: Scope) -> Option<Option<Rect>> {
    let mut union: Option<Rect> = None;
    for (old, new) in before.items.iter().zip(after.items.iter()) {
        if old == new {
            continue;
        }
        if let Some(rect) = plan_item(old.as_ref(), new.as_ref(), scope)? {
            union = Some(match union {
                Some(covered) => covered.union(&rect),
                None => rect,
            });
        }
    }
    Some(union)
}

fn card_style(ink: Rect, clip: Rect, filter: Filter, body: Color, radius: u32) -> Item {
    Item {
        ink,
        pad: [1, 2, 1, 2],
        radius,
        filter,
        clip,
        body,
        gloss: Color::rgba(255, 255, 255, 58),
    }
}

/// Five frames of realistic motion: a card travelling across a viewport that cuts
/// its shadow, a badge whose panel scrolls and then closes over it (its clip changes
/// while it holds its place), a toast that enters and leaves, and a last frame that
/// changes nothing.
fn frames() -> [Scene; 5] {
    let shadow = Filter::DropShadow {
        offset: (5, -3),
        sigma: 3,
        color: Color::rgba(2, 4, 8, 190),
    };
    // The card's viewport stays the same in every frame and cuts the top of its
    // shadow, so the plan has to clamp both positions to one unchanged clip.
    let viewport = Rect::new(12, 28, 176, 100);
    let card = |x, y| {
        card_style(
            Rect::new(x, y, 64, 38),
            viewport,
            shadow,
            Color::rgb(214, 226, 244),
            6,
        )
    };
    // The badge's panel scrolls and then closes over it: its clip and its blur change
    // between frames while its position holds still.
    let badge = |x, y, clip, sigma| Item {
        pad: [0; 4],
        ..card_style(
            Rect::new(x, y, 34, 18),
            clip,
            Filter::Blur(sigma),
            Color::rgba(120, 220, 200, 210),
            9,
        )
    };
    let toast = |x, y| Item {
        pad: [1, 2, 1, 2],
        ..card_style(
            Rect::new(x, y, 52, 26),
            Rect::new(96, 24, 96, 60),
            shadow,
            Color::rgb(250, 176, 90),
            8,
        )
    };
    [
        Scene {
            items: [
                Some(card(24, 40)),
                Some(badge(58, 84, Rect::new(40, 70, 90, 46), 2)),
                None,
            ],
        },
        Scene {
            items: [
                Some(card(96, 56)),
                Some(badge(70, 92, Rect::new(60, 84, 90, 50), 3)),
                Some(toast(112, 30)),
            ],
        },
        Scene {
            items: [
                Some(card(96, 56)),
                Some(badge(70, 92, Rect::new(60, 84, 90, 50), 3)),
                Some(toast(118, 38)),
            ],
        },
        Scene {
            items: [
                Some(card(96, 56)),
                Some(badge(70, 92, Rect::new(74, 96, 60, 26), 3)),
                None,
            ],
        },
        Scene {
            items: [
                Some(card(96, 56)),
                Some(badge(70, 92, Rect::new(74, 96, 60, 26), 3)),
                None,
            ],
        },
    ]
}

#[test]
fn partial_redraw_replays_background_and_siblings_under_isolated_motion() {
    let frames = frames();
    let reference: Vec<Vec<u8>> = frames
        .iter()
        .map(|scene| sumie::rgba8(&render(scene)))
        .collect();
    // The harness starts from one full frame and keeps the picture afterwards.
    let mut retained = render(&frames[0]);
    assert_same(&sumie::rgba8(&retained), &reference[0], "the first frame");

    let mut areas = Vec::new();
    for (index, pair) in frames.windows(2).enumerate() {
        let (before, after) = (&pair[0], &pair[1]);
        let previous = sumie::rgba8(&retained);
        let planned = plan_scene(before, after, Scope::Isolated).expect("every group is isolated");
        let Some(damage) = planned else {
            // Nothing changed: the kept picture is already the reference.
            assert_same(
                &sumie::rgba8(&retained),
                &reference[index + 1],
                &format!("unchanged frame {}", index + 1),
            );
            continue;
        };
        assert!(!damage.is_empty());
        areas.push(u64::from(damage.w) * u64::from(damage.h));

        paint_clipped(&mut retained, after, damage);
        let repainted = sumie::rgba8(&retained);
        eprintln!(
            "frame {} -> {}: damage {damage:?}, {} px of {PIXELS}",
            index,
            index + 1,
            areas[areas.len() - 1]
        );
        assert_same(
            &repainted,
            &reference[index + 1],
            &format!("frame {}", index + 1),
        );

        // A partial redraw writes nothing outside its own damage.
        for (at, (old, new)) in previous.iter().zip(&repainted).enumerate() {
            if old == new {
                continue;
            }
            let pixel = at / 4;
            let point = Point::new(
                i32::try_from(pixel % W as usize).unwrap(),
                i32::try_from(pixel / W as usize).unwrap(),
            );
            assert!(
                damage.contains(point),
                "frame {} wrote {point:?} outside {damage:?}",
                index + 1
            );
        }
    }

    // Three of the four transitions move something; the last frame changes nothing,
    // so the harness draws nothing at all for it.
    assert_eq!(areas.len(), 3, "the unchanged frame must be skipped");
    // Each plan is narrower than the surface, and the toast alone is a small part of
    // it: the harness is a partial redraw, not a full repaint with extra steps.
    assert!(
        areas.iter().all(|&area| area * 3 < PIXELS * 2),
        "every damage is narrower than the surface: {areas:?}"
    );
    assert!(
        areas.iter().any(|&area| area * 4 < PIXELS),
        "the toast alone repaints under a quarter: {areas:?}"
    );
}

#[test]
fn clip_only_changes_plan_both_visible_outputs_and_equal_groups_plan_their_own() {
    let frames = frames();
    let (before, after) = (&frames[2], &frames[3]);
    let old = before.items[1].unwrap();
    let new = after.items[1].unwrap();
    assert_eq!(old.ink, new.ink, "the badge holds its place");
    assert_eq!(old.filter, new.filter);
    assert_ne!(old.clip, new.clip, "its panel scrolled");

    let ink = |card: &Item| {
        [Ink {
            rect: card.ink,
            padding: card.pad,
        }]
    };
    let (old_ink, new_ink) = (ink(&old), ink(&new));
    let motion = plan_motion(
        Some(describe(&old, &old_ink, Scope::Isolated)),
        Some(describe(&new, &new_ink, Scope::Isolated)),
        (W, H),
    )
    .unwrap();
    // Both clips' output is owed: the old clip's pixels are under the new one.
    let old_visible = motion.before.unwrap().output.intersect(&old.clip);
    let new_visible = motion.after.unwrap().output.intersect(&new.clip);
    assert!(!old_visible.is_empty() && !new_visible.is_empty());
    assert_eq!(motion.damage, Some(old_visible.union(&new_visible)));

    // The same group twice still plans its own visible bounds, so a caller that
    // wants a frame with no damage has to compare the groups itself.
    let still = plan_motion(
        Some(describe(&new, &new_ink, Scope::Isolated)),
        Some(describe(&new, &new_ink, Scope::Isolated)),
        (W, H),
    )
    .unwrap();
    assert_eq!(still.damage, Some(new_visible));
    let scene = Scene {
        items: [None, Some(new), None],
    };
    assert_eq!(plan_scene(&scene, &scene, Scope::Isolated), Some(None));
}

#[test]
fn unsupported_scope_repaints_the_whole_surface_instead_of_narrowing() {
    let frames = frames();
    let reference: Vec<Vec<u8>> = frames
        .iter()
        .map(|scene| sumie::rgba8(&render(scene)))
        .collect();
    for (index, pair) in frames.windows(2).enumerate() {
        let (before, after) = (&pair[0], &pair[1]);
        // A nested group, a transform or a backdrop read: the caller cannot promise
        // isolation, so no damage is claimed for any group of that frame.
        let narrowed = match plan_scene(before, after, Scope::Unsupported) {
            Some(Some(damage)) => Some(damage),
            _ => None,
        };
        assert_eq!(narrowed, None, "an unsupported scope must not narrow");
        // The conservative path: the whole surface again, over the picture as it is.
        let repainted = render(after);
        assert_same(
            &sumie::rgba8(&repainted),
            &reference[index + 1],
            &format!("conservative frame {}", index + 1),
        );
    }

    // An unsupported group is declined on its own, with its ink well inside the
    // surface: the surface fence is not what stops it.
    let card = frames[1].items[0].unwrap();
    let ink = [Ink {
        rect: card.ink,
        padding: card.pad,
    }];
    assert!(SURFACE.contains(Point::new(card.ink.right() - 1, card.ink.bottom() - 1)));
    assert_eq!(
        plan_motion(
            Some(describe(&card, &ink, Scope::Unsupported)),
            None,
            (W, H)
        ),
        None
    );
}
