//! The `fusuma` design, named for the sliding paper door of a Japanese house: sumi ink (a warm near-black) and washi paper
//! (a warm off-white), one vermilion accent, small corners, thin outlines. Things that float sit on stacked sheets of
//! paper, hard one-pixel edges and no blur ([`ElevationStyle::Sheets`](crate::ElevationStyle::Sheets); the theme can ask for a blurred shadow instead).
//! A bar on the left edge of the chosen list item is its seal mark ([`Decor::bar`](crate::Decor::bar)). Tabs are underlined in the accent.
//!
//! Made like [`cyberdeck`](crate::cyberdeck): the colours (`design/palettes/washi*`) and the numbers
//! (`design/systems/fusuma.toml`) are the source, `generated.rs` holds them as constants, and [`PALETTE`] and [`THEME`] here are
//! those plus the [`HOOKS`].

use crate::theme::{
    ButtonState, ButtonStyle, ButtonVariant, Class, Hooks, ItemStyle, Palette, PanelKind,
    PanelStyle, TabStyle, Theme,
};

/// Sumi (dark) and washi (light), with vermilion (urushi red) as the main action.
pub(crate) const PALETTE: Palette = crate::generated::WASHI;

/// Ai-iro, indigo.
pub(crate) const INDIGO: Palette = crate::generated::WASHI_INDIGO;
/// Matcha, powdered green tea.
pub(crate) const MATCHA: Palette = crate::generated::WASHI_MATCHA;
/// Kincha, gold.
pub(crate) const KINCHA: Palette = crate::generated::WASHI_KINCHA;
/// Sakura, cherry blossom.
pub(crate) const SAKURA: Palette = crate::generated::WASHI_SAKURA;

/// The hooks that put the palette on the widgets.
pub(crate) const HOOKS: Hooks = Hooks {
    button: Some(button),
    item: Some(item),
    tab: Some(tab),
    panel: Some(panel),
    field_border: Some(field_border),
    ..Hooks::NONE
};

/// The theme: the numbers and choices of `design/systems/fusuma.toml` (generated) with this design's hooks.
pub(crate) const THEME: Theme = Theme {
    hooks: HOOKS,
    ..crate::generated::FUSUMA_THEME
};

fn button(t: &Theme, _: Class, variant: ButtonVariant, state: ButtonState) -> ButtonStyle {
    let c = &t.colors;
    let radius = t.radii.sm;
    match (state, variant) {
        (ButtonState::Disabled, _) => ButtonStyle {
            background: c.surface,
            border: None,
            text: c.text_disabled,
            radius,
        },
        (s, ButtonVariant::Primary) => ButtonStyle {
            background: match s {
                ButtonState::Hovered => c.primary_hover,
                ButtonState::Pressed => c.primary_active,
                _ => c.primary,
            },
            border: None,
            text: c.on_primary,
            radius,
        },
        (s, ButtonVariant::Secondary) => ButtonStyle {
            background: match s {
                ButtonState::Hovered => c.surface_raised,
                ButtonState::Pressed => c.border,
                _ => c.surface,
            },
            border: None,
            text: c.text,
            radius,
        },
        (s, ButtonVariant::Ghost) => ButtonStyle {
            background: match s {
                ButtonState::Hovered => c.surface_raised,
                ButtonState::Pressed => c.border,
                _ => c.surface_raised.with_alpha(0),
            },
            border: None,
            text: c.text,
            radius,
        },
        (s, v) => t.tinted_button(v, s, radius),
    }
}

/// A field keeps a quiet edge at rest; the accent is reserved for hover and focus.
fn field_border(t: &Theme, _: Class) -> fusuma_render::Color {
    t.colors.border
}

/// The chosen row is a step lighter than the page with the bar of [`Decor::bar`] on its edge.
fn item(t: &Theme, _: Class, state: ButtonState, selected: bool) -> ItemStyle {
    let c = &t.colors;
    let (fill, text) = match (state, selected) {
        (ButtonState::Disabled, _) => (None, c.text_disabled),
        (_, true) => (Some(c.surface_raised), c.text),
        (ButtonState::Pressed, _) => (Some(c.border), c.text),
        (ButtonState::Hovered, _) => (Some(c.surface_raised), c.text),
        (ButtonState::Idle, _) => (None, c.text),
    };
    ItemStyle {
        fill,
        text,
        radius: t.radii.sm,
    }
}

/// Tabs have no idle fill; hover and press keep the chosen underline and full ink.
fn tab(t: &Theme, _: Class, state: ButtonState, selected: bool) -> TabStyle {
    let c = &t.colors;
    let (fill, text) = match (state, selected) {
        (ButtonState::Disabled, _) => (None, c.text_disabled),
        (ButtonState::Pressed, _) => (Some(c.border), c.text),
        (ButtonState::Hovered, _) => (Some(c.surface_raised), c.text),
        (ButtonState::Idle, true) => (None, c.text),
        (ButtonState::Idle, false) => (None, c.text_muted),
    };
    TabStyle {
        fill,
        text,
        indicator: (selected && state != ButtonState::Disabled).then_some(c.primary),
        radius: t.radii.sm,
    }
}

/// Panels are paper: a step lighter than the page, thin outline, no shadow.
fn panel(t: &Theme, _: Class, kind: PanelKind) -> PanelStyle {
    let c = &t.colors;
    match kind {
        PanelKind::Dialog | PanelKind::Menu => PanelStyle {
            fill: c.surface,
            border: Some(c.border_strong),
            text: c.text,
            radius: t.radii.md,
            shadow: None,
        },
        PanelKind::Toast => PanelStyle {
            fill: c.surface_raised,
            border: Some(c.primary),
            text: c.text,
            radius: t.radii.md,
            shadow: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elevation::ElevationStyle;
    use fusuma_render::Color;

    fn lum(c: Color) -> f64 {
        let f = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn every_washi_palette_reads_in_both_modes() {
        for p in [PALETTE, INDIGO, MATCHA, KINCHA, SAKURA] {
            for (mode, c) in [("dark", p.dark), ("light", p.light)] {
                for (what, ink, bg) in [
                    ("text", c.text, c.background),
                    ("text on a card", c.text, c.surface),
                    ("text on a raised card", c.text, c.surface_raised),
                    ("muted", c.text_muted, c.surface),
                    ("on primary", c.on_primary, c.primary),
                    ("on primary hovered", c.on_primary, c.primary_hover),
                    ("on primary pressed", c.on_primary, c.primary_active),
                    ("danger", c.danger, c.surface),
                    ("success", c.success, c.surface),
                    ("warning", c.warning, c.surface),
                    ("info", c.info, c.surface),
                ] {
                    let k = contrast(ink, bg);
                    assert!(k >= 4.5, "{} {mode}: {what} {k:.2}", p.name);
                }
                assert!(
                    contrast(c.background, c.surface) >= 1.1,
                    "{} {mode} panel surface",
                    p.name
                );
                assert!(
                    contrast(c.border_strong, c.surface) >= 3.0,
                    "{} {mode} outline",
                    p.name
                );
            }
        }
    }

    #[test]
    fn regression_selected_tab_responds_to_hover_and_press() {
        for palette in [PALETTE, INDIGO, MATCHA, KINCHA, SAKURA] {
            for colors in [palette.dark, palette.light] {
                let theme = THEME.with_colors(colors);
                for (state, fill) in [
                    (ButtonState::Idle, None),
                    (ButtonState::Hovered, Some(colors.surface_raised)),
                    (ButtonState::Pressed, Some(colors.border)),
                ] {
                    let selected = theme.tab(state, true);
                    let unselected = theme.tab(state, false);
                    assert_eq!(selected.fill, fill, "{} {state:?}", palette.name);
                    assert_eq!(selected.indicator, Some(colors.primary));
                    assert_eq!(selected.text, colors.text);
                    assert_eq!(unselected.fill, fill);
                    assert_eq!(unselected.indicator, None);
                    assert_eq!(
                        unselected.text,
                        if state == ButtonState::Idle {
                            colors.text_muted
                        } else {
                            colors.text
                        }
                    );
                }
                for selected in [false, true] {
                    let disabled = theme.tab(ButtonState::Disabled, selected);
                    assert_eq!(
                        (disabled.fill, disabled.text, disabled.indicator),
                        (None, colors.text_disabled, None)
                    );
                }
            }
        }
    }

    #[test]
    fn regression_secondary_and_disabled_buttons_have_no_outline() {
        for colors in [PALETTE.dark, PALETTE.light] {
            let t = THEME.with_colors(colors);
            for state in [
                ButtonState::Idle,
                ButtonState::Hovered,
                ButtonState::Pressed,
            ] {
                let look = t.button(ButtonVariant::Secondary, state);
                assert_eq!(look.border, None);
                assert_eq!(look.text, colors.text);
            }
            for variant in [
                ButtonVariant::Primary,
                ButtonVariant::Secondary,
                ButtonVariant::Ghost,
            ] {
                let look = t.button(variant, ButtonState::Disabled);
                assert_eq!(look.border, None);
                assert_eq!(look.text, colors.text_disabled);
            }
            assert_ne!(
                t.button(ButtonVariant::Secondary, ButtonState::Idle)
                    .background,
                t.button(ButtonVariant::Secondary, ButtonState::Hovered)
                    .background
            );
        }
    }

    #[test]
    fn regression_focus_ink_contrasts_with_surfaces() {
        for p in [PALETTE, INDIGO, MATCHA, KINCHA, SAKURA] {
            for colors in [p.dark, p.light] {
                for bg in [colors.background, colors.surface, colors.surface_raised] {
                    assert!(contrast(colors.text, bg) >= 3.0, "{} focus ring", p.name);
                }
                assert!(
                    contrast(colors.primary, colors.background) >= 3.0,
                    "{} field focus",
                    p.name
                );
            }
        }
    }

    #[test]
    fn the_accents_are_washi_palettes_and_only_the_main_action_differs() {
        for p in [INDIGO, MATCHA, KINCHA, SAKURA] {
            assert!(Palette::named(p.name) == Some(&p), "{}", p.name);
            assert_eq!(p.dark.background, PALETTE.dark.background);
            assert_ne!(p.dark.primary, PALETTE.dark.primary);
        }
    }

    #[test]
    fn the_accent_is_vermilion_and_the_error_is_not() {
        for c in [PALETTE.dark, PALETTE.light] {
            assert!(c.primary.r > 190 && c.primary.g < 100 && c.primary.b < 100);
            assert_ne!(c.danger, c.primary);
            assert!(c.danger.b > c.primary.b, "the error is pinker");
        }
    }

    #[test]
    fn the_shapes_are_small_flat_and_big_enough_to_touch() {
        assert_eq!((THEME.radii.sm, THEME.radii.md, THEME.radii.lg), (2, 3, 4));
        assert_eq!((THEME.elevation, THEME.border_width), (0, 1));
        const { assert!(THEME.control_height >= 44) };
        assert_eq!((THEME.decor.lattice, THEME.decor.bar), (0, 4));
        const { assert!(!THEME.decor.outline && THEME.decor.quiet_splitter) };
        assert_eq!(THEME.elevation_style, ElevationStyle::Sheets);
        assert_eq!((THEME.decor.ticks, THEME.decor.hatch), (0, 0));
        assert!(
            THEME.hooks.panel.unwrap()(&THEME, 0, PanelKind::Dialog)
                .shadow
                .is_none()
        );
    }
}
