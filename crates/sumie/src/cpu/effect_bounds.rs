//! Opt-in conservative bounds for a single isolated filter layer.
//!
//! This does not inspect a scene. A caller must know the complete painted
//! foreground bounds before clipping and opt in only for an untransformed,
//! non-nested group with no backdrop dependency. It is not damage tracking.

use fusuma_render::{Filter, Rect};

/// The situation the caller can establish for a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// A single isolated, untransformed group without backdrop reads.
    Isolated,
    /// Any transformed, nested, backdrop-dependent or otherwise unknown group.
    Unsupported,
}

/// Bounds for a single filter layer, before clipping to the destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Complete foreground bounds; pass this rectangle to `push_filter_layer`.
    pub input: Rect,
    /// Conservative affected bounds, using Sumie's symmetric filter reach.
    pub output: Rect,
}

/// Plans a blur or drop-shadow group, or returns `None` to retain the original
/// layer bounds. `input` must enclose *all* painted content, including ink
/// outside layout boxes. Never infer this promise from a clip or layout bounds.
///
/// The result covers the current group only: it does not calculate previous
/// position damage, backdrop input, nesting, scratch memory or retry behavior.
/// It does not check whether foreground pixels are outside the target surface;
/// for that narrower check, use [`plan_inside_surface`]. RGB565 and other
/// targets that cannot filter may use a different fallback.
#[must_use]
pub fn plan(input: Rect, filter: Filter, scope: Scope) -> Option<Plan> {
    if scope != Scope::Isolated || input.is_empty() {
        return None;
    }
    if !matches!(filter, Filter::Blur(_) | Filter::DropShadow { .. }) {
        return None;
    }
    let reach = super::filter::reach(filter);
    // Match the saturation guard in the actual layer implementation, but do
    // not silently accept the narrowed reach as a generally valid bound.
    if reach > i32::MAX as u32 / 4 {
        return None;
    }
    let reach = i64::from(reach);
    let left = i32::try_from(i64::from(input.x) - reach).ok()?;
    let top = i32::try_from(i64::from(input.y) - reach).ok()?;
    let right = i32::try_from(i64::from(input.x) + i64::from(input.w) + reach).ok()?;
    let bottom = i32::try_from(i64::from(input.y) + i64::from(input.h) + reach).ok()?;
    let width = u32::try_from(i64::from(right) - i64::from(left)).ok()?;
    let height = u32::try_from(i64::from(bottom) - i64::from(top)).ok()?;
    Some(Plan {
        input,
        output: Rect::new(left, top, width, height),
    })
}

/// Plans only when complete foreground ink is contained by the origin-zero
/// destination surface. The caller must pass the *actual* target dimensions.
///
/// Current Sumie filter groups capture pixels only inside the surface. Ink
/// outside it can still contribute to an on-surface shadow or blur in an
/// unbounded scene, so [`plan`] alone cannot certify that case. `None` here
/// declines the plan; falling back to another Sumie layer does not repair that
/// renderer limitation. This is not a nested-filter, clip, damage, scratch or
/// fallback qualification, and the complete-ink and scope promises still apply.
#[must_use]
pub fn plan_inside_surface(
    input: Rect,
    filter: Filter,
    scope: Scope,
    surface: (u32, u32),
) -> Option<Plan> {
    if input.x < 0
        || input.y < 0
        || i64::from(input.x) + i64::from(input.w) > i64::from(surface.0)
        || i64::from(input.y) + i64::from(input.h) > i64::from(surface.1)
    {
        return None;
    }
    plan(input, filter, scope)
}

/// One complete foreground ink bound and extra outsets on its four sides.
///
/// Bounds are in destination pixels, before output clipping. Include glyph
/// overhang and all ink from paths, decorations and children. Padding is
/// [left, top, right, bottom]; it is not inferred from layout or clip bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    /// Conservative bounds of this foreground item before padding.
    pub rect: Rect,
    /// Extra pixels of possible ink on the left, top, right and bottom.
    pub padding: [u32; 4],
}

/// The complete content and final clip for one position of an isolated group.
///
/// The caller must account for *all* painted ink. Use [`Scope::Unsupported`]
/// for transforms, nested effects, backdrop reads or any unknown dependency;
/// clipping the input here would lose samples needed by blur and shadows.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// Foreground items before the final clip is applied.
    pub ink: &'a [Ink],
    /// The group's only filter.
    pub filter: Filter,
    /// Final rectangular output clip in destination coordinates.
    pub clip: Rect,
    /// Whether the caller can establish isolation and no backdrop dependency.
    pub scope: Scope,
}

/// Checked plans for both states and a conservative rectangular repaint region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionPlan {
    /// Previous layer, or none if no ink was supplied.
    pub before: Option<Plan>,
    /// New layer, or none if no ink was supplied.
    pub after: Option<Plan>,
    /// Union of both outputs after their respective clips and surface bounds.
    /// `None` means neither state contributes visible output.
    pub damage: Option<Rect>,
}

// Convert through i64 without saturating: a narrow/wrapped layer is unsafe.
fn edges(rect: Rect) -> Option<(i64, i64, i64, i64)> {
    let (x, y) = (i64::from(rect.x), i64::from(rect.y));
    let (right, bottom) = (x + i64::from(rect.w), y + i64::from(rect.h));
    i32::try_from(right).ok()?;
    i32::try_from(bottom).ok()?;
    Some((x, y, right, bottom))
}

fn rect_from_edges((x, y, right, bottom): (i64, i64, i64, i64)) -> Option<Rect> {
    Some(Rect::new(
        i32::try_from(x).ok()?,
        i32::try_from(y).ok()?,
        u32::try_from(right.checked_sub(x)?).ok()?,
        u32::try_from(bottom.checked_sub(y)?).ok()?,
    ))
}

fn union(a: Rect, b: Rect) -> Option<Rect> {
    let (ax, ay, ar, ab) = edges(a)?;
    let (bx, by, br, bb) = edges(b)?;
    rect_from_edges((ax.min(bx), ay.min(by), ar.max(br), ab.max(bb)))
}

fn intersection(a: Rect, b: Rect) -> Option<Option<Rect>> {
    let (ax, ay, ar, ab) = edges(a)?;
    let (bx, by, br, bb) = edges(b)?;
    let (x, y, right, bottom) = (ax.max(bx), ay.max(by), ar.min(br), ab.min(bb));
    if x >= right || y >= bottom {
        return Some(None);
    }
    Some(Some(rect_from_edges((x, y, right, bottom))?))
}

fn frame_plan(frame: Frame<'_>, surface: (u32, u32)) -> Option<(Option<Plan>, Option<Rect>)> {
    if frame.scope != Scope::Isolated
        || !matches!(frame.filter, Filter::Blur(_) | Filter::DropShadow { .. })
    {
        return None;
    }
    // Validate the clip and destination even if the group has no ink.
    let surface = Rect::new(0, 0, surface.0, surface.1);
    let clip = intersection(frame.clip, surface)?;
    let mut input = None;
    for ink in frame.ink {
        if ink.rect.is_empty() {
            continue;
        }
        let (x, y, right, bottom) = edges(ink.rect)?;
        let [left, top, right_pad, bottom_pad] = ink.padding.map(i64::from);
        let padded = rect_from_edges((x - left, y - top, right + right_pad, bottom + bottom_pad))?;
        // Validate both endpoints, including padded far edges.
        edges(padded)?;
        input = Some(match input {
            Some(previous) => union(previous, padded)?,
            None => padded,
        });
    }
    let Some(input) = input else {
        return Some((None, None));
    };
    // Current Sumie groups capture only the target surface, so decline when
    // off-surface ink could contribute rather than claim a false reference.
    let plan = plan_inside_surface(input, frame.filter, frame.scope, (surface.w, surface.h))?;
    let visible = match clip {
        Some(clip) => intersection(plan.output, clip)?,
        None => None,
    };
    Some((Some(plan), visible))
}

/// Plans two positions of an isolated group, including changed clips and filter
/// parameters. Either state may be absent, for insertion or removal. Paint the
/// new group's `after.input` through `push_filter_layer` and repaint the full
/// `damage` over the real background, not only the new foreground.
///
/// The caller supplies complete pre-clip ink and the actual origin-zero target
/// size. This does not discover content, backdrop reads, transforms, nested
/// groups, unrelated scene damage or background changes. It returns `None` if
/// isolation, surface containment, filter support or checked bounds cannot be
/// established. A caller must then use its existing conservative repaint.
/// Only use partial redraw if the backend supports the filter and reconstructs
/// the same background and source content throughout the damage area.
#[must_use]
pub fn plan_motion(
    before: Option<Frame<'_>>,
    after: Option<Frame<'_>>,
    surface: (u32, u32),
) -> Option<MotionPlan> {
    let (before, old) = match before {
        Some(frame) => frame_plan(frame, surface)?,
        None => (None, None),
    };
    let (after, new) = match after {
        Some(frame) => frame_plan(frame, surface)?,
        None => (None, None),
    };
    let damage = match (old, new) {
        (Some(old), Some(new)) => Some(union(old, new)?),
        (Some(only), None) | (None, Some(only)) => Some(only),
        (None, None) => None,
    };
    Some(MotionPlan {
        before,
        after,
        damage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::Color;

    #[test]
    fn motion_unions_padded_ink_and_clips_old_and_new_independently() {
        let old = [
            Ink {
                rect: Rect::new(4, 8, 4, 5),
                padding: [1, 2, 3, 4],
            },
            Ink {
                rect: Rect::new(12, 4, 3, 4),
                padding: [0; 4],
            },
        ];
        let new = [Ink {
            rect: Rect::new(30, 20, 2, 3),
            padding: [0; 4],
        }];
        let frame = |ink, clip| Frame {
            ink,
            clip,
            filter: Filter::Blur(0),
            scope: Scope::Isolated,
        };
        let old_frame = frame(&old, Rect::new(0, 0, 8, 30));
        let new_frame = frame(&new, Rect::new(31, 0, 4, 30));
        let motion = plan_motion(Some(old_frame), Some(new_frame), (40, 30)).unwrap();
        assert_eq!(motion.before.unwrap().input, Rect::new(3, 4, 12, 13));
        assert_eq!(motion.after.unwrap().input, Rect::new(30, 20, 2, 3));
        // Previous visible bounds x=3..8,y=4..17; current x=31..32,y=20..23.
        assert_eq!(motion.damage, Some(Rect::new(3, 4, 29, 19)));
        assert_eq!(
            plan_motion(None, Some(new_frame), (40, 30)).unwrap().damage,
            Some(Rect::new(31, 20, 1, 3))
        );
        assert_eq!(
            plan_motion(Some(old_frame), None, (40, 30)).unwrap().damage,
            Some(Rect::new(3, 4, 5, 13))
        );
        assert_eq!(plan_motion(None, None, (40, 30)).unwrap().damage, None);
        let no_ink = [Ink {
            rect: Rect::new(1, 1, 0, 5),
            padding: [100; 4],
        }];
        assert_eq!(
            plan_motion(
                Some(frame(&no_ink, Rect::new(0, 0, 40, 30))),
                None,
                (40, 30)
            )
            .unwrap(),
            MotionPlan {
                before: None,
                after: None,
                damage: None
            }
        );
        assert_eq!(
            plan_motion(Some(frame(&new, Rect::new(0, 0, 1, 1))), None, (40, 30))
                .unwrap()
                .damage,
            None
        );
    }

    #[test]
    fn motion_declines_unsafe_scopes_filters_and_unrepresentable_bounds() {
        let good = [Ink {
            rect: Rect::new(2, 2, 3, 3),
            padding: [0; 4],
        }];
        fn make(ink: &[Ink], filter: Filter, scope: Scope, clip: Rect) -> Frame<'_> {
            Frame {
                ink,
                filter,
                scope,
                clip,
            }
        }
        let clip = Rect::new(0, 0, 32, 24);
        let valid = make(&good, Filter::Blur(2), Scope::Isolated, clip);
        for frame in [
            make(&good, Filter::Blur(2), Scope::Unsupported, clip),
            make(&good, Filter::Opacity(1), Scope::Isolated, clip),
            make(
                &good,
                Filter::Blur(2),
                Scope::Isolated,
                Rect::new(i32::MAX, 0, 1, 1),
            ),
        ] {
            assert!(plan_motion(Some(frame), Some(valid), (32, 24)).is_none());
            assert!(plan_motion(Some(valid), Some(frame), (32, 24)).is_none());
        }
        // Empty source does not prove a backdrop or unsupported operation safe.
        for frame in [
            make(&[], Filter::Blur(2), Scope::Unsupported, clip),
            make(&[], Filter::Opacity(1), Scope::Isolated, clip),
        ] {
            assert!(plan_motion(Some(frame), None, (32, 24)).is_none());
        }
        for bad in [
            Ink {
                rect: Rect::new(0, 0, 1, 1),
                padding: [1, 0, 0, 0],
            },
            Ink {
                rect: Rect::new(31, 0, 1, 1),
                padding: [0, 0, 1, 0],
            },
            Ink {
                rect: Rect::new(0, i32::MAX, 1, 1),
                padding: [0; 4],
            },
            Ink {
                rect: Rect::new(1, 1, 1, 1),
                padding: [u32::MAX, 0, 0, 0],
            },
        ] {
            let items = [bad];
            assert!(
                plan_motion(
                    Some(make(&items, Filter::Blur(1), Scope::Isolated, clip)),
                    None,
                    (32, 24)
                )
                .is_none(),
                "{bad:?}"
            );
        }
        assert!(plan_motion(Some(valid), None, (u32::MAX, 24)).is_none());
        let huge = Filter::DropShadow {
            offset: (i32::MIN, 0),
            sigma: 1,
            color: Color::BLACK,
        };
        assert!(
            plan_motion(
                Some(make(&good, huge, Scope::Isolated, clip)),
                None,
                (32, 24)
            )
            .is_none()
        );
    }

    #[test]
    fn isolated_effects_use_actual_filter_reach() {
        let input = Rect::new(10, 20, 30, 40);
        for filter in [
            Filter::Blur(0),
            Filter::Blur(5),
            Filter::DropShadow {
                offset: (-7, 3),
                sigma: 5,
                color: Color::rgba(0, 0, 0, 128),
            },
        ] {
            let p = plan(input, filter, Scope::Isolated).expect("representable");
            let r = super::super::filter::reach(filter) as i32;
            assert_eq!(p.input, input);
            assert_eq!(
                p.output,
                Rect::new(
                    input.x - r,
                    input.y - r,
                    input.w + 2 * r as u32,
                    input.h + 2 * r as u32
                )
            );
        }
    }

    #[test]
    fn surface_fence_checks_each_edge_and_retains_existing_scope_guards() {
        let surface = (32, 24);
        let filter = Filter::Blur(2);
        let plan_inside = |rect| plan_inside_surface(rect, filter, Scope::Isolated, surface);
        let inside = Rect::new(0, 0, 32, 24);
        assert_eq!(plan_inside(inside), plan(inside, filter, Scope::Isolated));
        for rect in [
            Rect::new(-1, 0, 1, 1),
            Rect::new(0, -1, 1, 1),
            Rect::new(31, 0, 2, 1),
            Rect::new(0, 23, 1, 2),
            Rect::new(i32::MAX, 0, u32::MAX, 1),
        ] {
            assert_eq!(plan_inside(rect), None, "{rect:?}");
        }
        assert_eq!(plan_inside(Rect::new(0, 0, 0, 1)), None);
        assert_eq!(
            plan_inside_surface(inside, filter, Scope::Unsupported, surface),
            None
        );
        assert_eq!(
            plan_inside_surface(inside, Filter::Opacity(500), Scope::Isolated, surface),
            None
        );
    }

    #[test]
    fn unsafe_or_unrepresentable_situations_fall_back() {
        let input = Rect::new(0, 0, 10, 10);
        assert_eq!(plan(input, Filter::Blur(2), Scope::Unsupported), None);
        assert_eq!(plan(input, Filter::Opacity(500), Scope::Isolated), None);
        assert_eq!(
            plan(Rect::new(0, 0, 0, 10), Filter::Blur(2), Scope::Isolated),
            None
        );
        assert_eq!(
            plan(
                Rect::new(i32::MIN, 0, 10, 10),
                Filter::Blur(2),
                Scope::Isolated
            ),
            None
        );
        assert_eq!(
            plan(
                Rect::new(i32::MAX - 5, 0, 10, 10),
                Filter::Blur(0),
                Scope::Isolated
            ),
            None
        );
        let huge = Filter::DropShadow {
            offset: (i32::MIN, 0),
            sigma: 1,
            color: Color::rgba(0, 0, 0, 128),
        };
        assert_eq!(plan(input, huge, Scope::Isolated), None);
    }
}
