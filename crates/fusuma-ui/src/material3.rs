//! Material 3 baseline tokens and the existing widgets' Material looks.

use fusuma_render::Color;

use crate::{
    ButtonState, ButtonStyle, ButtonVariant, Hooks, ItemStyle, Palette, PanelKind, PanelStyle,
    StyleClass, TabStyle, Theme, mix,
};

/// The baseline Material 3 shape scale, in pixels (full is clamped by the box).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M3Shape {
    /// No rounding.
    pub none: u32,
    /// Extra small.
    pub extra_small: u32,
    /// Small.
    pub small: u32,
    /// Medium.
    pub medium: u32,
    /// Large.
    pub large: u32,
    /// Extra large.
    pub extra_large: u32,
    /// Fully round.
    pub full: u32,
}

/// Opacity of an interaction state layer in thousandths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M3States {
    /// Hover opacity.
    pub hover: u32,
    /// Focus opacity.
    pub focus: u32,
    /// Press opacity.
    pub press: u32,
    /// Drag opacity.
    pub drag: u32,
    /// Disabled container opacity.
    pub disabled_container: u32,
    /// Disabled content opacity.
    pub disabled_content: u32,
}

/// Material dimensions that differ from the generic theme's control size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M3Sizes {
    /// Single-line field height.
    pub field_height: u32,
    /// Minimum interactive target in comfortable density.
    pub touch_target: u32,
    /// Button label padding on each side.
    pub button_padding: u32,
    /// Checkbox mark side.
    pub checkbox: u32,
    /// Checkbox corner radius.
    pub checkbox_radius: u32,
    /// Radio mark diameter.
    pub radio: u32,
    /// Switch track width.
    pub switch_width: u32,
    /// Switch track height.
    pub switch_height: u32,
    /// Off thumb diameter.
    pub switch_thumb_off: u32,
    /// On thumb diameter.
    pub switch_thumb_on: u32,
    /// Pressed thumb diameter.
    pub switch_thumb_pressed: u32,
    /// Chip height.
    pub chip_height: u32,
    /// Navigation bar height.
    pub navigation_bar: u32,
    /// Navigation rail width.
    pub navigation_rail: u32,
    /// Navigation drawer width.
    pub drawer: u32,
}

/// Elevation level data (0–5): z distance, blur and vertical offset. Surface roles are independent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M3Elevation {
    /// Elevation distances.
    pub levels: [u32; 6],
    /// Shadow blur widths.
    pub blur: [u32; 6],
    /// Shadow vertical offsets.
    pub offset: [u32; 6],
    /// Shadow alpha.
    pub shadow_alpha: u8,
    /// Fusuma flat level.
    pub flat_level: usize,
    /// Fusuma raised level.
    pub raised_level: usize,
    /// Fusuma lifted level.
    pub lifted_level: usize,
    /// Dialog elevation level.
    pub dialog_level: usize,
    /// Menu elevation level.
    pub menu_level: usize,
    /// Snackbar elevation level.
    pub toast_level: usize,
}

/// A surface role, selected independently of the elevation level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum M3Surface {
    /// Surface container.
    Container,
    /// High surface container.
    ContainerHigh,
    /// Inverse surface, for a snackbar.
    Inverse,
}

/// The independently selected roles of floating components.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M3Surfaces {
    /// Dialog surface.
    pub dialog: M3Surface,
    /// Menu surface.
    pub menu: M3Surface,
    /// Snackbar surface.
    pub toast: M3Surface,
}

impl M3Elevation {
    /// Map Fusuma's existing levels to M3 levels without changing its public enum.
    #[must_use]
    pub const fn level(&self, level: crate::Elevation) -> usize {
        match level {
            crate::Elevation::Flat => self.flat_level,
            crate::Elevation::Raised => self.raised_level,
            crate::Elevation::Lifted => self.lifted_level,
        }
    }
}

/// Material 3 tokens generated from the system TOML.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M3Tokens {
    /// Corner sizes.
    pub shape: M3Shape,
    /// State-layer opacities.
    pub state: M3States,
    /// Sizes.
    pub size: M3Sizes,
    /// Elevation levels (surface colors remain independent).
    pub elevation: M3Elevation,
    /// Component surface roles.
    pub surface: M3Surfaces,
}

/// State-layer over an opaque container, using the content color as the overlay.
#[must_use]
pub const fn state_layer(base: Color, content: Color, opacity: u32) -> Color {
    mix(base, content, opacity)
}

/// The Material theme with its Material-only hooks.
pub(crate) const THEME: Theme = Theme {
    hooks: Hooks {
        button: Some(button),
        item: Some(item),
        tab: Some(tab),
        panel: Some(panel),
        ..Hooks::NONE
    },
    m3: Some(&crate::generated::MATERIAL3_TOKENS),
    ..crate::generated::MATERIAL3_THEME
};

pub(crate) fn roles(t: &Theme) -> crate::M3Roles {
    let palette = Palette::MATERIAL3;
    if t.colors == palette.dark {
        palette
            .m3
            .map_or_else(|| crate::M3Roles::derive(&t.colors), |pair| pair.dark)
    } else if t.colors == palette.light {
        palette
            .m3
            .map_or_else(|| crate::M3Roles::derive(&t.colors), |pair| pair.light)
    } else {
        crate::M3Roles::derive(&t.colors)
    }
}

fn button(t: &Theme, _: StyleClass, variant: ButtonVariant, state: ButtonState) -> ButtonStyle {
    let m = t.m3.unwrap_or(&crate::generated::MATERIAL3_TOKENS);
    if state == ButtonState::Disabled {
        return ButtonStyle {
            background: state_layer(
                t.colors.background,
                t.colors.text,
                m.state.disabled_container,
            ),
            border: None,
            text: state_layer(t.colors.background, t.colors.text, m.state.disabled_content),
            radius: t.m3_px(m.shape.full),
        };
    }
    let opacity = match state {
        ButtonState::Hovered => m.state.hover,
        ButtonState::Pressed => m.state.press,
        _ => 0,
    };
    button_layer(t, variant, opacity)
}

/// The same content-color layer on a focused or dragged button.
pub(crate) fn button_layer(t: &Theme, variant: ButtonVariant, opacity: u32) -> ButtonStyle {
    let c = &t.colors;
    let m = t.m3.unwrap_or(&crate::generated::MATERIAL3_TOKENS);
    let roles = roles(t);
    let (base, text, border, transparent) = match variant {
        ButtonVariant::Primary => (c.primary, c.on_primary, None, false),
        ButtonVariant::Tonal => (
            roles.secondary_container,
            roles.on_secondary_container,
            None,
            false,
        ),
        ButtonVariant::Secondary => (c.background, c.primary, Some(c.border_strong), true),
        ButtonVariant::Ghost => (c.background, c.primary, None, true),
        ButtonVariant::Danger => (c.danger, roles.on_error, None, false),
    };
    let background = if transparent {
        text.with_alpha(((opacity.min(1000) * 255 + 500) / 1000) as u8)
    } else {
        state_layer(base, text, opacity)
    };
    ButtonStyle {
        background,
        border,
        text,
        radius: t.m3_px(m.shape.full),
    }
}

fn item(t: &Theme, _: StyleClass, state: ButtonState, selected: bool) -> ItemStyle {
    let m = t.m3.unwrap_or(&crate::generated::MATERIAL3_TOKENS);
    let roles = roles(t);
    let text = if state == ButtonState::Disabled {
        t.colors.text_disabled
    } else if selected {
        roles.on_secondary_container
    } else {
        t.colors.text
    };
    let opacity = match state {
        ButtonState::Hovered => m.state.hover,
        ButtonState::Pressed => m.state.press,
        _ => 0,
    };
    let fill = if selected {
        Some(state_layer(roles.secondary_container, text, opacity))
    } else if opacity > 0 {
        Some(text.with_alpha(((opacity.min(1000) * 255 + 500) / 1000) as u8))
    } else {
        None
    };
    ItemStyle {
        fill,
        text,
        radius: t.m3_px(m.shape.small),
    }
}

fn tab(t: &Theme, _: StyleClass, state: ButtonState, selected: bool) -> TabStyle {
    let m = t.m3.unwrap_or(&crate::generated::MATERIAL3_TOKENS);
    let text = if state == ButtonState::Disabled {
        t.colors.text_disabled
    } else if selected {
        t.colors.primary
    } else {
        t.colors.text_muted
    };
    let opacity = match state {
        ButtonState::Hovered => m.state.hover,
        ButtonState::Pressed => m.state.press,
        _ => 0,
    };
    let fill =
        (opacity > 0).then(|| text.with_alpha(((opacity.min(1000) * 255 + 500) / 1000) as u8));
    TabStyle {
        fill,
        text,
        indicator: (selected && state != ButtonState::Disabled).then_some(t.colors.primary),
        radius: t.m3_px(m.shape.small),
    }
}

fn panel(t: &Theme, _: StyleClass, kind: PanelKind) -> PanelStyle {
    let m = t.m3.unwrap_or(&crate::generated::MATERIAL3_TOKENS);
    let roles = roles(t);
    let (surface, radius, level) = match kind {
        PanelKind::Dialog => (
            m.surface.dialog,
            m.shape.extra_large,
            m.elevation.dialog_level,
        ),
        PanelKind::Menu => (m.surface.menu, m.shape.extra_small, m.elevation.menu_level),
        PanelKind::Toast => (
            m.surface.toast,
            m.shape.extra_small,
            m.elevation.toast_level,
        ),
    };
    let (fill, text) = match surface {
        M3Surface::Container => (roles.surface_container, t.colors.text),
        M3Surface::ContainerHigh => (roles.surface_container_high, t.colors.text),
        M3Surface::Inverse => (roles.inverse_surface, roles.inverse_on_surface),
    };
    let shadow = m
        .elevation
        .blur
        .get(level)
        .zip(m.elevation.offset.get(level))
        .map(|(&blur, &offset)| {
            fusuma_render::Shadow::drop(
                t.m3_px(blur),
                i32::try_from(t.m3_px(offset)).unwrap_or(i32::MAX),
                m.elevation.shadow_alpha,
            )
        });
    PanelStyle {
        fill,
        border: None,
        text,
        radius: t.m3_px(radius),
        shadow,
    }
}
