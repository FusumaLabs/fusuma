//! A test-only tile-aligned damage control for two widely separated isolated
//! moving filter groups on the CPU engine.
//!
//! A frame is a UI-like scene: a gradient window, a panel and a rail, two filtered
//! cards that move, and two chips painted *over* them. For every card that changed,
//! the control takes [`plan_motion`]'s damage, rounds it up to whole [`TILE`]s (a
//! tile boundary never crops a damage, so it never crops the card's visible ink or
//! its effect reach), coalesces the tiles that share a pixel or an edge into one
//! repaint region, and then repaints the scene in its own draw order inside each
//! region: the background, both cards, and the chips above them. Every frame is
//! held to a full reference render of the same scene, byte for byte, and every
//! damage is held to one region that contains it whole.
//!
//! It reports the damage area and fails closed: when a plan declines for any card
//! (`Scope::Unsupported`, or ink off the surface) the whole surface becomes the
//! damage instead of a narrower claim. Nothing here is wired into the renderer.
//!
//! Scope: every card is one untransformed item, not nested, with no backdrop read
//! and complete padded ink inside an origin-zero surface. Adjacent tiles and an
//! effect reach that over another card are covered; transforms, nesting,
//! off-surface capture and background changes are not.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Filter, Gradient, Point, Rect, Renderer};
use sumie::effect_bounds::{Frame, Ink, Scope, plan, plan_motion};

const W: u32 = 320;
const H: u32 = 192;
const SURFACE: Rect = Rect::new(0, 0, W, H);
const PIXELS: u64 = W as u64 * H as u64;
/// The control repaints whole tiles of this size, never a part of one.
const TILE: u32 = 16;

// The static parts of the frame, in destination pixels. The panel lies under the
// left card, the rail under the right one; the chips are painted after both, so a
// partial redraw has to replay them above the new cards as well.
const PANEL: Rect = Rect::new(16, 32, 128, 80);
const RAIL: Rect = Rect::new(112, 72, 192, 12);
const RULE: Rect = Rect::new(0, 150, W, 2);
const CHIP_L: Rect = Rect::new(76, 44, 44, 20);
const CHIP_R: Rect = Rect::new(226, 44, 36, 16);

/// The left card's shadow: four pixels across and three up, a two-pixel blur.
const SHADOW: Filter = Filter::DropShadow {
    offset: (4, -3),
    sigma: 2,
    color: Color::rgba(4, 6, 10, 185),
};
/// The right card's blur.
const BLUR: Filter = Filter::Blur(2);

/// One isolated, filtered card.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Card {
    /// Complete painted bounds, before padding and before the clip.
    ink: Rect,
    /// Extra ink allowed on the left, top, right and bottom.
    pad: [u32; 4],
    /// The card's corner radius.
    radius: u32,
    filter: Filter,
    /// The card's final, rectangular output clip.
    clip: Rect,
    body: Color,
    /// A translucent panel inside the body.
    gloss: Color,
}

impl Card {
    /// The complete ink with its padding: the rectangle the caller hands to
    /// `push_filter_layer`, and the one a plan must not narrow.
    fn layer(&self) -> Rect {
        let [left, top, right, bottom] = self.pad.map(i64::from);
        let (x, y) = (i64::from(self.ink.x) - left, i64::from(self.ink.y) - top);
        let (w, h) = (
            i64::from(self.ink.w) + left + right,
            i64::from(self.ink.h) + top + bottom,
        );
        Rect::new(
            i32::try_from(x).unwrap(),
            i32::try_from(y).unwrap(),
            u32::try_from(w).unwrap(),
            u32::try_from(h).unwrap(),
        )
    }

    /// The one ink bound a plan is built from.
    fn ink_bounds(&self) -> [Ink; 1] {
        [Ink {
            rect: self.ink,
            padding: self.pad,
        }]
    }
}

/// A whole frame: the two widely separated cards, each able to leave.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scene {
    left: Option<Card>,
    right: Option<Card>,
}

impl Scene {
    /// The cards in draw order.
    fn cards(&self) -> impl Iterator<Item = &Card> {
        self.left.iter().chain(self.right.iter())
    }

    /// The slots, so old and new frames pair up card by card.
    fn slots(&self) -> [Option<Card>; 2] {
        [self.left, self.right]
    }
}

fn left_at(x: i32, y: i32) -> Card {
    Card {
        ink: Rect::new(x, y, 56, 32),
        pad: [1, 2, 1, 2],
        radius: 7,
        filter: SHADOW,
        clip: Rect::new(16, 32, 128, 80),
        body: Color::rgb(214, 226, 244),
        gloss: Color::rgba(255, 255, 255, 58),
    }
}

fn right_at(x: i32, y: i32) -> Card {
    Card {
        ink: Rect::new(x, y, 48, 28),
        pad: [1, 2, 1, 2],
        radius: 9,
        filter: BLUR,
        clip: Rect::new(112, 40, 192, 72),
        body: Color::rgba(120, 220, 200, 210),
        gloss: Color::rgba(20, 40, 60, 90),
    }
}

// ---------------------------------------------------------------- the damage control

/// What a partial redraw covers. `Whole` is the fail-closed answer: a plan could
/// not be established for some card, so nothing narrower is claimed.
#[derive(Clone, Debug, PartialEq)]
enum Damage {
    /// Repaint the whole surface.
    Whole,
    /// Whole tiles, coalesced: no two regions share a pixel or an edge. Empty when
    /// nothing changed.
    Tiles(Vec<Rect>),
}

impl Damage {
    /// The pixels a redraw writes, before the surface is clipped.
    fn area(&self) -> u64 {
        match self {
            Damage::Whole => PIXELS,
            Damage::Tiles(regions) => regions
                .iter()
                .map(|r| u64::from(r.w) * u64::from(r.h))
                .sum(),
        }
    }

    fn regions(&self) -> &[Rect] {
        match self {
            Damage::Whole => &[],
            Damage::Tiles(regions) => regions,
        }
    }
}

/// `v` moved down to the start of its tile.
fn tile_start(v: i32) -> i32 {
    let tile = i64::from(TILE);
    i32::try_from(i64::from(v).div_euclid(tile) * tile).unwrap()
}

/// `v` moved up to the start of the next tile unless it is on a boundary already:
/// a tile edge never cuts a rectangle that runs to it.
fn tile_end(v: i32) -> i32 {
    let tile = i64::from(TILE);
    i32::try_from((i64::from(v) + tile - 1).div_euclid(tile) * tile).unwrap()
}

/// The whole tiles covering `r`, grown outward. A tile edge never crops `r`.
fn snap_out(r: Rect) -> Rect {
    let (x, y) = (tile_start(r.x), tile_start(r.y));
    let (right, bottom) = (tile_end(r.right()), tile_end(r.bottom()));
    Rect::new(
        x,
        y,
        u32::try_from(right - x).unwrap(),
        u32::try_from(bottom - y).unwrap(),
    )
}

/// The tiles covering `r` inward: the defect this control must not have.
fn snap_in(r: Rect) -> Rect {
    let (x, y) = (tile_start(r.x), tile_start(r.y));
    let (right, bottom) = (tile_start(r.right()), tile_start(r.bottom()));
    Rect::new(
        x,
        y,
        u32::try_from(right.saturating_sub(x)).unwrap(),
        u32::try_from(bottom.saturating_sub(y)).unwrap(),
    )
}

/// Whether two regions share a pixel or an edge: painting both writes the tile at
/// their boundary once, so the control makes them one region.
fn meets(a: Rect, b: Rect) -> bool {
    let grown = Rect::new(b.x - 1, b.y - 1, b.w + 2, b.h + 2);
    !a.intersect(&grown).is_empty()
}

/// Merges regions that meet, until no two of them do.
fn coalesce(mut regions: Vec<Rect>) -> Vec<Rect> {
    let mut merging = true;
    while merging {
        merging = false;
        'search: for i in 0..regions.len() {
            for j in (i + 1)..regions.len() {
                if meets(regions[i], regions[j]) {
                    regions[i] = regions[i].union(&regions[j]);
                    regions.remove(j);
                    merging = true;
                    break 'search;
                }
            }
        }
    }
    regions
}

/// Whether `outer` covers every pixel of `inner`.
fn covers(outer: Rect, inner: Rect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.right() >= inner.right()
        && outer.bottom() >= inner.bottom()
}

/// One frame of a card, as a planner sees it.
fn describe<'a>(card: &Card, ink: &'a [Ink], scope: Scope) -> Frame<'a> {
    Frame {
        ink,
        filter: card.filter,
        clip: card.clip,
        scope,
    }
}

/// The damage of every card that changed, or `None` when any plan declines.
fn planned(before: &Scene, after: &Scene, scope: Scope) -> Option<Vec<Rect>> {
    let mut damages = Vec::new();
    for (old, new) in before.slots().into_iter().zip(after.slots()) {
        if old == new {
            continue;
        }
        let old_ink = old.map(|card| card.ink_bounds());
        let new_ink = new.map(|card| card.ink_bounds());
        let old_frame = old
            .zip(old_ink.as_ref())
            .map(|(card, ink)| describe(&card, ink, scope));
        let new_frame = new
            .zip(new_ink.as_ref())
            .map(|(card, ink)| describe(&card, ink, scope));
        damages.extend(plan_motion(old_frame, new_frame, (W, H))?.damage);
    }
    Some(damages)
}

/// What a partial redraw may cover for this transition, and the per-card damages
/// it was grown from. `Damage::Whole` when any plan is declined; `Tiles` empty when
/// nothing changed.
fn plan_damage(before: &Scene, after: &Scene, scope: Scope) -> (Damage, Vec<Rect>) {
    let Some(damages) = planned(before, after, scope) else {
        return (Damage::Whole, Vec::new());
    };
    let regions = coalesce(damages.iter().copied().map(snap_out).collect());
    (Damage::Tiles(regions), damages)
}

/// Every damage lies inside one region, and no two regions meet.
///
/// A damage holds the card's visible ink and its whole effect reach, so a region
/// that holds the damage hands the filter every pixel of source it needs: the paint
/// clip is nowhere narrower than the card's ink.
fn holds(regions: &[Rect], damages: &[Rect]) -> bool {
    let held = damages
        .iter()
        .all(|&damage| regions.iter().filter(|&&r| covers(r, damage)).count() == 1);
    let apart = regions
        .iter()
        .enumerate()
        .all(|(i, &a)| regions.iter().skip(i + 1).all(|&b| !meets(a, b)));
    held && apart
}

// ---------------------------------------------------------------------- drawing

fn background(r: &mut sumie::Rgba) {
    r.fill_gradient(
        SURFACE,
        0,
        Gradient::vertical(Color::rgb(24, 30, 44), Color::rgb(54, 42, 72)),
    )
    .unwrap();
    r.fill_rect(PANEL, 10, Color::rgba(10, 12, 18, 205))
        .unwrap();
    r.fill_rect(RAIL, 5, Color::rgb(70, 80, 100)).unwrap();
    r.fill_rect(RULE, 0, Color::rgba(255, 255, 255, 38))
        .unwrap();
}

/// The siblings drawn over every card.
fn siblings(r: &mut sumie::Rgba) {
    r.fill_rect(CHIP_L, 6, Color::rgba(255, 206, 120, 190))
        .unwrap();
    r.stroke_rect(CHIP_L, 6, 1, Color::rgba(255, 240, 200, 220))
        .unwrap();
    r.fill_rect(CHIP_R, 6, Color::rgba(120, 220, 200, 190))
        .unwrap();
    r.stroke_rect(CHIP_R, 6, 1, Color::rgba(220, 255, 245, 220))
        .unwrap();
}

fn draw_card(r: &mut sumie::Rgba, card: &Card, damage: Option<Rect>) {
    r.save().unwrap();
    r.clip(card.clip).unwrap();
    // The complete ink before the clip bounds the card: pass it whole, never the
    // damage it is being repainted under.
    let filtered = r.push_filter_layer(card.layer(), card.filter).unwrap();
    // A backend that cannot open the filter group here draws the card as it is, so a
    // partial redraw may only take that path where the card's ink misses the region.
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
    for card in scene.cards() {
        draw_card(r, card, damage);
    }
    siblings(r);
}

/// Repaints only `regions`, replaying the whole scene in its own draw order under
/// each of them.
fn repaint_in(r: &mut sumie::Rgba, scene: &Scene, regions: &[Rect]) {
    for &region in regions {
        r.save().unwrap();
        r.clip(region).unwrap();
        paint(r, scene, Some(region));
        r.restore().unwrap();
    }
}

fn repaint(r: &mut sumie::Rgba, scene: &Scene, damage: &Damage) {
    match damage {
        Damage::Whole => paint(r, scene, None),
        Damage::Tiles(regions) => repaint_in(r, scene, regions),
    }
}

/// The full reference: the same scene drawn over the whole surface.
fn render(scene: &Scene) -> sumie::Rgba {
    let mut r = sumie::new(W, H).unwrap();
    paint(&mut r, scene, None);
    r
}

// ------------------------------------------------------------------- comparisons

/// The pixels where two pictures differ.
fn differing(got: &[u8], want: &[u8], what: &str) -> Vec<Point> {
    assert_eq!(got.len(), want.len(), "{what}: different picture sizes");
    let (got, rest) = got.as_chunks::<4>();
    let (want, want_rest) = want.as_chunks::<4>();
    assert!(
        rest.is_empty() && want_rest.is_empty(),
        "{what}: not whole pixels"
    );
    let mut writes = Vec::new();
    for (at, (a, b)) in got.iter().zip(want).enumerate() {
        if a != b {
            writes.push(Point::new(
                i32::try_from(at % W as usize).unwrap(),
                i32::try_from(at / W as usize).unwrap(),
            ));
        }
    }
    writes
}

/// Compares a kept picture with the reference, naming the first pixel that differs.
fn assert_same(got: &[u8], want: &[u8], what: &str) {
    if let Some(first) = differing(got, want, what).first() {
        let at = 4 * (first.x as usize + W as usize * first.y as usize);
        panic!(
            "{what}: pixel {first:?} is {:?}, the reference is {:?}",
            &got[at..at + 4],
            &want[at..at + 4]
        );
    }
}

/// Checks that a partial redraw wrote nothing outside its own regions.
fn assert_nothing_outside(previous: &[u8], repainted: &[u8], regions: &[Rect], what: &str) -> u64 {
    let writes = differing(previous, repainted, what);
    if let Some(&outside) = writes
        .iter()
        .find(|&&p| !regions.iter().any(|r| r.contains(p)))
    {
        panic!("{what} wrote {outside:?} outside {regions:?}");
    }
    writes.len() as u64
}

fn percent(area: u64) -> f64 {
    100.0 * area as f64 / PIXELS as f64
}

// ------------------------------------------------------------------------ frames

/// Five frames of realistic motion: both cards move, then the right one, then the
/// left one, and a last frame that changes nothing.
fn frames() -> [Scene; 5] {
    [
        Scene {
            left: Some(left_at(32, 48)),
            right: Some(right_at(208, 56)),
        },
        Scene {
            left: Some(left_at(40, 52)),
            right: Some(right_at(200, 60)),
        },
        Scene {
            left: Some(left_at(40, 52)),
            right: Some(right_at(192, 56)),
        },
        Scene {
            left: Some(left_at(48, 48)),
            right: Some(right_at(192, 56)),
        },
        Scene {
            left: Some(left_at(48, 48)),
            right: Some(right_at(192, 56)),
        },
    ]
}

// ------------------------------------------------------------------------- tests

#[test]
fn partial_repaint_of_two_widely_separated_groups_matches_the_full_render() {
    let frames = frames();
    let reference: Vec<Vec<u8>> = frames
        .iter()
        .map(|scene| sumie::rgba8(&render(scene)))
        .collect();
    // The control starts from one full frame and keeps the picture afterwards.
    let mut retained = render(&frames[0]);
    assert_same(&sumie::rgba8(&retained), &reference[0], "the first frame");

    let mut areas = Vec::new();
    let mut counts = Vec::new();
    for (index, pair) in frames.windows(2).enumerate() {
        let (before, after) = (&pair[0], &pair[1]);
        let (damage, damages) = plan_damage(before, after, Scope::Isolated);
        let Damage::Tiles(regions) = &damage else {
            panic!(
                "frame {}: both cards are isolated and inside the surface",
                index + 1
            );
        };
        assert!(
            holds(regions, &damages),
            "frame {}: {regions:?} must hold {damages:?} and not meet each other",
            index + 1
        );
        counts.push(regions.len());
        areas.push(damage.area());
        let what = format!("frame {}", index + 1);
        if regions.is_empty() {
            assert!(
                damages.is_empty(),
                "{what}: nothing changed, so nothing is owed"
            );
            assert_same(&sumie::rgba8(&retained), &reference[index + 1], &what);
            eprintln!("frame {index} -> {}: nothing changed, no paint", index + 1);
            continue;
        }
        let previous = sumie::rgba8(&retained);
        repaint(&mut retained, after, &damage);
        let repainted = sumie::rgba8(&retained);
        assert_same(&repainted, &reference[index + 1], &what);
        let wrote = assert_nothing_outside(&previous, &repainted, regions, &what);
        eprintln!(
            "frame {index} -> {}: {} region(s) {regions:?}, damage {} px of {PIXELS} ({:.1}%), \
             raw damages {} px, wrote {wrote} px",
            index + 1,
            regions.len(),
            damage.area(),
            percent(damage.area()),
            damages
                .iter()
                .map(|r| u64::from(r.w) * u64::from(r.h))
                .sum::<u64>(),
        );
    }

    // Two cards that both move are two regions; one card that moves is one; the
    // unchanged frame paints nothing at all.
    assert_eq!(counts, vec![2, 1, 1, 0], "one region per changed card");
    // The two cards are widely separated: the first frame's regions keep a gap far
    // wider than a tile, which is what makes the separation worth a control.
    let (first_damage, first_damages) = plan_damage(&frames[0], &frames[1], Scope::Isolated);
    let Damage::Tiles(first) = first_damage else {
        panic!("the first transition is planned");
    };
    assert_eq!(first.len(), 2);
    let gap = first[1].x - first[0].right();
    assert!(
        gap >= 4 * TILE as i32,
        "the regions are widely separated: {gap} px apart"
    );
    // Tiles beat one rectangle round both cards: the 80 px between them is never
    // painted, which is the whole point of not unioning the damages into one rect.
    let rectangle = first_damages
        .iter()
        .copied()
        .reduce(|a, b| a.union(&b))
        .unwrap();
    let rectangle_area = u64::from(rectangle.w) * u64::from(rectangle.h);
    let tiled: u64 = first.iter().map(|r| u64::from(r.w) * u64::from(r.h)).sum();
    assert_eq!(tiled, areas[0]);
    assert!(
        tiled < rectangle_area,
        "{tiled} px of tiles beat one rectangle of {rectangle_area} px round both cards"
    );
    eprintln!(
        "two separated cards: {tiled} px of tiles ({:.1}%) against one rectangle round \
         both of {rectangle_area} px ({:.1}%) over the gap",
        percent(tiled),
        percent(rectangle_area)
    );
    // Partial redraw, not a full repaint with extra steps.
    assert!(
        areas.iter().all(|&area| area * 3 < PIXELS),
        "every damage is under a third of the surface: {areas:?}"
    );
    assert!(
        areas.iter().any(|&area| area * 8 < PIXELS),
        "the single-card frame is under an eighth: {areas:?}"
    );
}

#[test]
fn adjacent_tiles_coalesce_into_one_region_without_changing_a_pixel() {
    let before = Scene {
        left: Some(left_at(54, 48)),
        right: Some(right_at(144, 56)),
    };
    let after = Scene {
        left: Some(left_at(62, 48)),
        right: Some(right_at(136, 56)),
    };
    let (damage, damages) = plan_damage(&before, &after, Scope::Isolated);
    let Damage::Tiles(regions) = &damage else {
        panic!("both cards are isolated and inside the surface");
    };
    assert_eq!(damages.len(), 2, "both cards changed");
    // The two cards' damages are separate on the surface ...
    assert!(
        damages[0].intersect(&damages[1]).is_empty(),
        "the damages do not overlap: {damages:?}"
    );
    let gap = damages[1].x - damages[0].right();
    assert!(gap > 0, "the damages keep {gap} px apart");
    // ... but they end and start in the same or adjacent tiles, so one repaint
    // covers both and no tile is painted twice.
    let (left_region, right_region) = (snap_out(damages[0]), snap_out(damages[1]));
    assert_eq!(
        left_region.right(),
        right_region.x,
        "the two tile rectangles abut at {}",
        left_region.right()
    );
    assert_eq!(*regions, vec![left_region.union(&right_region)]);
    assert!(holds(regions, &damages));

    // One region and the two abutting tiles paint the same pixels, and both are the
    // full reference.
    let reference = sumie::rgba8(&render(&after));
    let mut one = render(&before);
    repaint_in(&mut one, &after, regions);
    let one = sumie::rgba8(&one);
    assert_same(&one, &reference, "the coalesced region");
    let mut two = render(&before);
    repaint_in(&mut two, &after, &[left_region, right_region]);
    let two = sumie::rgba8(&two);
    assert_same(&two, &reference, "the two abutting tiles");
    assert_eq!(
        one, two,
        "coalescing changes the paint count, not the pixels"
    );
    eprintln!(
        "adjacent tiles: {gap} px apart raw, abut at {}, one region of {} px ({:.1}%)",
        left_region.right(),
        damage.area(),
        percent(damage.area())
    );
}

#[test]
fn an_effect_reach_over_the_other_card_coalesces_and_replays_it() {
    // Only the left card moves, and its shadow reaches 120..128 over the right
    // card's ink, which starts at 120: repainting the region has to put the right
    // card back over the new shadow.
    let before = Scene {
        left: Some(left_at(54, 48)),
        right: Some(right_at(120, 56)),
    };
    let after = Scene {
        left: Some(left_at(62, 48)),
        right: Some(right_at(120, 56)),
    };
    let right = after.right.unwrap();
    let (damage, damages) = plan_damage(&before, &after, Scope::Isolated);
    let Damage::Tiles(regions) = &damage else {
        panic!("both cards are isolated and inside the surface");
    };
    assert_eq!(damages.len(), 1, "only the left card changed");
    let region = regions[0];
    let over = region.intersect(&right.ink);
    assert!(
        !over.is_empty(),
        "the region {region:?} must reach the right card's ink {:?}",
        right.ink
    );

    let reference = sumie::rgba8(&render(&after));
    let mut retained = render(&before);
    repaint_in(&mut retained, &after, regions);
    assert_same(
        &sumie::rgba8(&retained),
        &reference,
        "the reach over the card",
    );

    // Dropping the untouched card from the replay leaves its ink under the new
    // shadow: the sibling is not optional.
    let mut replayed = render(&before);
    let only_left = Scene {
        left: after.left,
        right: None,
    };
    repaint_in(&mut replayed, &only_left, regions);
    // Where the card that did not move is visible: its complete layer, blurred, and
    // cut by its own clip. Nothing outside that can owe it a pixel.
    let seen = plan(right.layer(), right.filter, Scope::Isolated)
        .unwrap()
        .output
        .intersect(&right.clip);
    let writes = differing(&sumie::rgba8(&replayed), &reference, "the missing card");
    assert!(
        !writes.is_empty(),
        "the right card must be replayed over the left one's shadow"
    );
    assert!(
        writes.iter().all(|&p| seen.contains(p)),
        "every stale pixel is the right card's own output {seen:?}: {:?}",
        &writes[..writes.len().min(4)]
    );
    eprintln!(
        "reach over the other card: region {region:?} of {} px ({:.1}%), {} px owed to \
         the card that did not move",
        damage.area(),
        percent(damage.area()),
        writes.len()
    );
}

#[test]
fn overlapping_reaches_plan_one_region_under_both_cards() {
    // Both cards move towards each other until their haloes overlap: the left's
    // shadow ends past where the right's blur starts.
    let before = Scene {
        left: Some(left_at(54, 48)),
        right: Some(right_at(144, 56)),
    };
    let after = Scene {
        left: Some(left_at(62, 48)),
        right: Some(right_at(130, 56)),
    };
    let (damage, damages) = plan_damage(&before, &after, Scope::Isolated);
    let Damage::Tiles(regions) = &damage else {
        panic!("both cards are isolated and inside the surface");
    };
    assert_eq!(damages.len(), 2);
    assert!(
        !damages[0].intersect(&damages[1]).is_empty(),
        "the two haloes overlap: {damages:?}"
    );
    assert_eq!(regions.len(), 1, "overlapping tiles are one region");
    assert!(holds(regions, &damages));
    // The one region holds both cards' complete ink, so neither filter is cropped.
    for card in after.cards() {
        assert!(
            covers(regions[0], card.layer()),
            "the region {:?} holds the complete layer {:?}",
            regions[0],
            card.layer()
        );
    }

    let previous = sumie::rgba8(&render(&before));
    let reference = sumie::rgba8(&render(&after));
    let mut retained = render(&before);
    repaint(&mut retained, &after, &damage);
    let repainted = sumie::rgba8(&retained);
    assert_same(&repainted, &reference, "the overlapping reaches");
    assert_nothing_outside(&previous, &repainted, regions, "the overlapping reaches");
    eprintln!(
        "overlapping reaches: one region {regions:?} of {} px ({:.1}%)",
        damage.area(),
        percent(damage.area())
    );
}

#[test]
fn an_ink_only_damage_crops_the_effect_reach_and_leaves_haloes() {
    // The defect the control exists to avoid: claim the card's ink and not the
    // reach of its filter.
    let before = Scene {
        left: Some(left_at(32, 48)),
        right: None,
    };
    let after = Scene {
        left: Some(left_at(40, 52)),
        right: None,
    };
    let card = after.left.unwrap();
    let full = plan(card.layer(), card.filter, Scope::Isolated).unwrap();
    assert!(
        full.output.right() > full.input.right(),
        "the card's shadow reaches past its ink"
    );
    let ink_only = snap_out(card.ink.intersect(&card.clip));
    // The complete damage is wider than the ink on every side the shadow reaches.
    assert_eq!(ink_only, snap_out(card.ink), "the ink is tile aligned here");
    let (_, damages) = plan_damage(&before, &after, Scope::Isolated);
    assert!(
        !holds(&[ink_only], &damages),
        "an ink-only region holds no reach"
    );
    assert!(
        !covers(ink_only, damages[0]),
        "the ink-only region crops the damage {:?}",
        damages[0]
    );

    let reference = sumie::rgba8(&render(&after));
    let mut retained = render(&before);
    repaint_in(&mut retained, &after, &[ink_only]);
    let writes = differing(&sumie::rgba8(&retained), &reference, "the ink-only damage");
    assert!(
        !writes.is_empty(),
        "cropping the reach leaves pixels behind"
    );
    assert!(
        writes.iter().all(|&p| damages[0].contains(p)),
        "every stale pixel is inside the damage the control would have repainted"
    );
    eprintln!(
        "ink-only damage: {} px left of the {} px damage",
        writes.len(),
        damages[0].w as u64 * damages[0].h as u64
    );
}

#[test]
fn an_inward_tile_snap_crops_the_damage_and_leaves_pixels() {
    // The other defect: round the damage down to whole tiles.
    let before = Scene {
        left: Some(left_at(32, 48)),
        right: None,
    };
    let after = Scene {
        left: Some(left_at(40, 52)),
        right: None,
    };
    let (damage, damages) = plan_damage(&before, &after, Scope::Isolated);
    let Damage::Tiles(regions) = &damage else {
        panic!("the card is isolated and inside the surface");
    };
    let inward: Vec<Rect> = damages.iter().copied().map(snap_in).collect();
    assert!(
        covers(regions[0], damages[0]),
        "the reported region holds it"
    );
    assert!(
        !covers(inward[0], damages[0]),
        "the inward snap {:?} crops the damage {:?}",
        inward[0],
        damages[0]
    );
    assert!(!holds(&inward, &damages));

    let reference = sumie::rgba8(&render(&after));
    let mut retained = render(&before);
    repaint_in(&mut retained, &after, &inward);
    let writes = differing(&sumie::rgba8(&retained), &reference, "the inward snap");
    assert!(!writes.is_empty(), "a cropped damage leaves pixels behind");
    assert!(
        writes.iter().all(|&p| damages[0].contains(p)),
        "every stale pixel is inside the damage the control would have repainted"
    );
    eprintln!(
        "inward snap: {} px left of the {} px damage",
        writes.len(),
        damages[0].w as u64 * damages[0].h as u64
    );
}

#[test]
fn an_unsupported_scope_or_off_surface_ink_repaints_the_whole_surface() {
    let frames = frames();
    let reference: Vec<Vec<u8>> = frames
        .iter()
        .map(|scene| sumie::rgba8(&render(scene)))
        .collect();
    for (index, pair) in frames.windows(2).enumerate() {
        let (before, after) = (&pair[0], &pair[1]);
        if before == after {
            // Nothing changed: nothing is owed whatever the scope.
            assert_eq!(
                plan_damage(before, after, Scope::Unsupported).0,
                Damage::Tiles(Vec::new())
            );
            continue;
        }
        // A transformed, nested or backdrop-dependent group: the caller cannot
        // promise isolation, so the control claims nothing narrower than the surface.
        let (damage, damages) = plan_damage(before, after, Scope::Unsupported);
        assert_eq!(damage, Damage::Whole, "frame {}", index + 1);
        assert!(damages.is_empty());
        assert_eq!(damage.area(), PIXELS);
        assert!(damage.regions().is_empty());
        let repainted = render(after);
        assert_same(
            &sumie::rgba8(&repainted),
            &reference[index + 1],
            &format!("conservative frame {}", index + 1),
        );
    }

    // Ink off the surface: Sumie's filter groups capture only the target, so the
    // planner declines and the control repaints everything instead of narrowing.
    let off = Scene {
        left: Some(left_at(-12, 48)),
        right: Some(right_at(208, 56)),
    };
    let moved = Scene {
        left: Some(left_at(-4, 52)),
        right: Some(right_at(208, 56)),
    };
    let card = off.left.unwrap();
    assert!(card.layer().x < 0, "the ink starts off the surface");
    assert!(
        plan(card.layer(), card.filter, Scope::Isolated).is_some(),
        "the surface-agnostic plan alone would accept it"
    );
    let (damage, damages) = plan_damage(&off, &moved, Scope::Isolated);
    assert_eq!(damage, Damage::Whole, "off-surface ink fails closed");
    assert!(damages.is_empty());
    let reference = sumie::rgba8(&render(&moved));
    let mut retained = render(&off);
    repaint(&mut retained, &moved, &damage);
    assert_same(&sumie::rgba8(&retained), &reference, "the whole surface");
    eprintln!("fail closed: an off-surface card repaints all {PIXELS} px");
}
