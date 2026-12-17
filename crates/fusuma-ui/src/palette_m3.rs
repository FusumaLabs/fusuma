//! Optional Material colour roles. Derived values are a Fusuma fallback, not an M3 scheme.

use fusuma_render::Color;

use crate::theme::{Colors, mix};

/// The extra Material 3 roles beyond [`Colors`]; fixed roles are reserved for dynamic colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M3Roles {
    /// Primary container.
    pub primary_container: Color,
    /// Content on the primary container.
    pub on_primary_container: Color,
    /// Secondary accent.
    pub secondary: Color,
    /// Content on secondary.
    pub on_secondary: Color,
    /// Secondary container.
    pub secondary_container: Color,
    /// Content on the secondary container.
    pub on_secondary_container: Color,
    /// Tertiary accent.
    pub tertiary: Color,
    /// Content on tertiary.
    pub on_tertiary: Color,
    /// Tertiary container.
    pub tertiary_container: Color,
    /// Content on the tertiary container.
    pub on_tertiary_container: Color,
    /// Content on error (`Colors::danger`).
    pub on_error: Color,
    /// Error container.
    pub error_container: Color,
    /// Content on the error container.
    pub on_error_container: Color,
    /// Inverse surface.
    pub inverse_surface: Color,
    /// Content on the inverse surface.
    pub inverse_on_surface: Color,
    /// Primary on the inverse surface.
    pub inverse_primary: Color,
    /// Dim surface.
    pub surface_dim: Color,
    /// Bright surface.
    pub surface_bright: Color,
    /// Lowest surface container.
    pub surface_container_lowest: Color,
    /// Low surface container.
    pub surface_container_low: Color,
    /// Default surface container.
    pub surface_container: Color,
    /// High surface container.
    pub surface_container_high: Color,
    /// Highest surface container.
    pub surface_container_highest: Color,
}

/// Material roles in both palette modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M3Pair {
    /// Dark mode.
    pub dark: M3Roles,
    /// Light mode.
    pub light: M3Roles,
}

impl M3Roles {
    /// Fallback for non-Material palettes: container accents are 20% over the surface;
    /// content uses the better of black and white. This is not an M3 tonal scheme.
    #[must_use]
    pub const fn derive(c: &Colors) -> Self {
        let primary = mix(c.surface, c.primary, 200);
        let secondary = mix(c.surface, c.text_muted, 200);
        let tertiary = mix(c.surface, c.info, 200);
        let error = mix(c.surface, c.danger, 200);
        Self {
            primary_container: primary,
            on_primary_container: Colors::on(primary),
            secondary: c.text_muted,
            on_secondary: Colors::on(c.text_muted),
            secondary_container: secondary,
            on_secondary_container: Colors::on(secondary),
            tertiary: c.info,
            on_tertiary: Colors::on(c.info),
            tertiary_container: tertiary,
            on_tertiary_container: Colors::on(tertiary),
            on_error: Colors::on(c.danger),
            error_container: error,
            on_error_container: Colors::on(error),
            inverse_surface: c.text,
            inverse_on_surface: c.background,
            inverse_primary: c.primary,
            surface_dim: c.background,
            surface_bright: c.surface_raised,
            surface_container_lowest: c.background,
            surface_container_low: c.surface,
            surface_container: mix(c.surface, c.surface_raised, 500),
            surface_container_high: c.surface_raised,
            surface_container_highest: mix(c.surface_raised, c.border, 500),
        }
    }
}
