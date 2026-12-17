//! Elevation: how far a box lifts off the page, and how that is drawn.
//!
//! The level ([`Elevation`]) is the box's; how it is shown is the theme's ([`ElevationStyle`]): stacked sheets of paper (hard
//! one-pixel edges under the box, drawn by every renderer, e-paper too), a soft blurred shadow, or nothing. So an app picks
//! how high things sit, and the user (or the design) picks how that looks. A design may resolve a raised page card to flat
//! while leaving floating panels raised (see [`Theme::resolve_elevation`](crate::Theme::resolve_elevation)).
//!
//! A box that is lifted keeps room for what is drawn under it: [`Elevation::margin`] on every side of its effective level. The box is drawn inside
//! that room, so the room is part of its place in the layout and a redraw of the box repaints its shadow too.

use fusuma_render::{Color, Rect, Renderer, Shadow};

use crate::theme::{Colors, mix};

/// How far a box lifts off what is under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Elevation {
    /// On the page: nothing under it.
    #[default]
    Flat,
    /// A card or a tile: one sheet over the page, unless the design makes page cards flat.
    Raised,
    /// Something that floats over the rest, like a menu or a dialog.
    Lifted,
}

impl Elevation {
    /// The room kept on every side for what is drawn under the box, in pixels.
    #[must_use]
    pub const fn margin(self) -> u32 {
        match self {
            Self::Flat => 0,
            Self::Raised => 5,
            Self::Lifted => 10,
        }
    }

    /// How many sheets show under the box (and so how many pixels the lowest one sticks out): 0, 3 or 7.
    #[must_use]
    pub const fn depth(self) -> u32 {
        match self {
            Self::Flat => 0,
            Self::Raised => 3,
            Self::Lifted => 7,
        }
    }

    /// The blurred shadow of this level: `(blur, pixels below the box)`. Its reach (half the blur and the offset) is inside
    /// [`margin`](Self::margin).
    const fn blur(self) -> (u32, i32) {
        match self {
            Self::Flat => (0, 0),
            Self::Raised => (6, 2),
            Self::Lifted => (12, 4),
        }
    }
}

/// How a theme draws the elevation of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ElevationStyle {
    /// Not at all: a box's level is ignored and the floating panels use their own shadow (see
    /// [`PanelStyle::shadow`](crate::PanelStyle::shadow)), as every theme did before elevation.
    #[default]
    Off,
    /// Sheets of paper stacked under the box, hard one-pixel edges and no blur.
    Sheets,
    /// A soft blurred shadow. Where the renderer cannot blend colours (e-paper, a few-colour panel) it is
    /// [`Sheets`](Self::Sheets).
    Blur,
}

impl ElevationStyle {
    /// The style called `name` (`"sheets"`, `"blur"` or `"off"`, in any case), for a settings file.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [
            ("sheets", Self::Sheets),
            ("blur", Self::Blur),
            ("off", Self::Off),
        ]
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, s)| s)
    }

    /// This style for a glass that shows no greys: a shadow is only greys, so a blur becomes sheets.
    #[must_use]
    pub const fn flat(self) -> Self {
        match self {
            Self::Blur => Self::Sheets,
            s => s,
        }
    }
}

/// Draws what lifts a box of `rect` with corners of `radius` to `level`, under it: draw this first, then the box. `soft` is how
/// soft a blurred shadow is, in thousandths of the full softness (see [`Theme::elevation_blur`](crate::Theme::elevation_blur)).
///
/// # Errors
/// What the renderer returns.
pub fn paint_elevation<R: Renderer>(
    r: &mut R,
    rect: Rect,
    radius: u32,
    level: Elevation,
    style: ElevationStyle,
    soft: u16,
    colors: &Colors,
) -> Result<(), R::Error> {
    if level == Elevation::Flat || rect.is_empty() {
        return Ok(());
    }
    let style = if r.capabilities().alpha {
        style
    } else {
        style.flat()
    };
    match style {
        ElevationStyle::Off => Ok(()),
        ElevationStyle::Blur => {
            let (blur, dy) = level.blur();
            let soft = u32::from(soft.min(1000));
            let blur = (blur * soft / 1000).max(1);
            let dy = dy * i32::try_from(soft).unwrap_or(1000) / 1000;
            let c = colors.background;
            let dark = u32::from(c.r) + u32::from(c.g) + u32::from(c.b) < 384;
            r.draw_shadow(
                rect,
                radius,
                Shadow::drop(blur, dy, if dark { 140 } else { 56 }),
            )
        }
        ElevationStyle::Sheets => sheets(r, rect, radius, level, colors),
    }
}

/// The sheets: from the deepest, each one pixel lower on each step and a little narrower, alternating the outline's colour with
/// a shade between it and the page, as the edges of stacked paper look.
fn sheets<R: Renderer>(
    r: &mut R,
    rect: Rect,
    radius: u32,
    level: Elevation,
    colors: &Colors,
) -> Result<(), R::Error> {
    let edge = colors.border;
    let shade = mix(colors.background, colors.border, 750);
    let steps = level.depth().div_ceil(2);
    for k in (0..steps).rev() {
        let dy = 2 * k + 1;
        let inset = k;
        let color: Color = if k % 2 == 0 { edge } else { shade };
        let w = rect.w.saturating_sub(2 * inset);
        if w == 0 {
            continue;
        }
        let at = Rect::new(
            rect.x.saturating_add(inset as i32),
            rect.y.saturating_add(dy as i32),
            w,
            rect.h,
        );
        r.fill_rect(at, radius, color)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_flat_card_policy_preserves_floating_levels() {
        use crate::Theme;
        for flat_cards in [false, true] {
            for level in [Elevation::Flat, Elevation::Raised, Elevation::Lifted] {
                assert_eq!(Theme::resolve_elevation(level, true, flat_cards), level);
                assert_eq!(
                    Theme::resolve_elevation(level, false, flat_cards),
                    if flat_cards && level == Elevation::Raised {
                        Elevation::Flat
                    } else {
                        level
                    }
                );
            }
        }
        const { assert!(Theme::FUSUMA.decor.flat_cards) };
        const { assert!(!Theme::GLASS.decor.flat_cards) };
        const { assert!(!Theme::CYBERDECK.decor.flat_cards) };
    }

    #[test]
    fn a_level_keeps_room_for_everything_drawn_under_it() {
        for level in [Elevation::Raised, Elevation::Lifted] {
            let (blur, dy) = level.blur();
            let reach = blur / 2 + dy as u32;
            assert!(
                reach <= level.margin(),
                "{level:?}: the blur reaches {reach}"
            );
            assert!(level.depth() <= level.margin(), "{level:?}: the sheets");
        }
        assert_eq!(Elevation::Flat.margin(), 0);
        assert!(Elevation::Raised.margin() < Elevation::Lifted.margin());
    }

    #[test]
    fn a_style_is_found_by_name() {
        assert_eq!(ElevationStyle::named("Blur"), Some(ElevationStyle::Blur));
        assert_eq!(
            ElevationStyle::named("sheets"),
            Some(ElevationStyle::Sheets)
        );
        assert_eq!(ElevationStyle::named("soft"), None);
    }

    #[test]
    fn on_a_glass_without_greys_a_blur_is_sheets() {
        assert_eq!(ElevationStyle::Blur.flat(), ElevationStyle::Sheets);
        assert_eq!(ElevationStyle::Sheets.flat(), ElevationStyle::Sheets);
        assert_eq!(ElevationStyle::Off.flat(), ElevationStyle::Off);
    }
}
