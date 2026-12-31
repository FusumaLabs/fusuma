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

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::Color;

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
