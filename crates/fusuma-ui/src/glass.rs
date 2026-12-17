//! The `glass` design: a deep indigo page with a glow, cards of tinted glass that let it show through, pill-shaped controls,
//! large corners and a soft shadow under what floats.
//!
//! The colours (`design/palettes/glass`) and the numbers (`design/systems/glass.toml`) are the design's source; `nu
//! scripts/design.nu generate` writes them to `generated.rs`. Here are [`PALETTE`], which lets the surfaces through (they have
//! an alpha), [`THEME`], and the [`hooks`](HOOKS) that shape the widgets: the only code of the design.

use fusuma_render::Color;

use crate::theme::{
    ButtonState, ButtonStyle, ButtonVariant, Class, Colors, Hooks, ItemStyle, Palette, PanelKind,
    PanelStyle, TabStyle, Theme,
};

/// Glass: the surfaces and the raised surfaces of the colours are partly see-through, a little less in the light mode.
const fn glassy(c: Colors, surface: u8, raised: u8) -> Colors {
    Colors {
        surface: c.surface.with_alpha(surface),
        surface_raised: c.surface_raised.with_alpha(raised),
        ..c
    }
}

/// The colours, dark and light, with the surfaces see-through.
pub(crate) const PALETTE: Palette = Palette {
    name: crate::generated::GLASS.name,
    dark: glassy(crate::generated::GLASS.dark, 110, 150),
    light: glassy(crate::generated::GLASS.light, 150, 200),
    m3: None,
};

/// The hooks that shape the widgets.
pub(crate) const HOOKS: Hooks = Hooks {
    button: Some(button),
    item: Some(item),
    tab: Some(tab),
    panel: Some(panel),
    ..Hooks::NONE
};

/// The theme: the numbers and choices of `design/systems/glass.toml` (generated) with this design's palette and hooks.
pub(crate) const THEME: Theme = Theme {
    colors: PALETTE.dark,
    hooks: HOOKS,
    ..crate::generated::GLASS_THEME
};

/// The same colour with its alpha as high as `a`, for a fill that has to be read over.
fn at_least(c: Color, a: u8) -> Color {
    c.with_alpha(c.a.max(a))
}

/// A pill: round to the half of the height of a control.
fn pill(t: &Theme) -> u32 {
    t.control() / 2
}

fn button(t: &Theme, _: Class, variant: ButtonVariant, state: ButtonState) -> ButtonStyle {
    let c = &t.colors;
    let r = pill(t);
    match (state, variant) {
        (ButtonState::Disabled, _) => ButtonStyle {
            background: c.surface,
            border: Some(c.border),
            text: c.text_disabled,
            radius: r,
        },
        (s, ButtonVariant::Primary) => ButtonStyle {
            background: match s {
                ButtonState::Hovered => c.primary_hover,
                ButtonState::Pressed => c.primary_active,
                _ => c.primary,
            },
            border: None,
            text: c.on_primary,
            radius: r,
        },
        (s, ButtonVariant::Secondary) => ButtonStyle {
            background: match s {
                ButtonState::Hovered => at_least(c.surface_raised, 190),
                ButtonState::Pressed => at_least(c.border, 120),
                _ => c.surface,
            },
            border: Some(c.border),
            text: c.text,
            radius: r,
        },
        (s, ButtonVariant::Ghost) => ButtonStyle {
            background: match s {
                ButtonState::Hovered => c.surface_raised,
                ButtonState::Pressed => c.border.with_alpha(120),
                _ => c.surface_raised.with_alpha(0),
            },
            border: None,
            text: c.text,
            radius: r,
        },
        (s, v) => t.tinted_button(v, s, r),
    }
}

/// The chosen row is a pill of the accent, thinned so the page glows through.
fn item(t: &Theme, _: Class, state: ButtonState, selected: bool) -> ItemStyle {
    let c = &t.colors;
    let (fill, text) = match (state, selected) {
        (ButtonState::Disabled, _) => (None, c.text_disabled),
        (_, true) => (Some(c.primary.with_alpha(70)), c.text),
        (ButtonState::Pressed, _) => (Some(c.border.with_alpha(120)), c.text),
        (ButtonState::Hovered, _) => (Some(c.surface_raised), c.text),
        (ButtonState::Idle, _) => (None, c.text),
    };
    ItemStyle {
        fill,
        text,
        radius: t.radii.md,
    }
}

fn tab(t: &Theme, _: Class, state: ButtonState, selected: bool) -> TabStyle {
    let c = &t.colors;
    let (fill, text) = match (state, selected) {
        (ButtonState::Disabled, _) => (None, c.text_disabled),
        (_, true) => (Some(c.primary.with_alpha(70)), c.text),
        (ButtonState::Pressed, _) => (Some(c.border.with_alpha(120)), c.text),
        (ButtonState::Hovered, _) => (Some(c.surface_raised), c.text),
        (ButtonState::Idle, _) => (None, c.text_muted),
    };
    TabStyle {
        fill,
        text,
        indicator: None,
        radius: pill(t),
    }
}

/// What floats is solid enough to read over whatever is under it: a card of the raised colour, an outline of the border.
fn panel(t: &Theme, _: Class, kind: PanelKind) -> PanelStyle {
    let c = &t.colors;
    PanelStyle {
        fill: c.surface_raised.with_alpha(255),
        border: Some(match kind {
            PanelKind::Toast => c.primary,
            PanelKind::Dialog | PanelKind::Menu => c.border,
        }),
        text: c.text,
        radius: t.radii.md,
        shadow: None,
    }
}
