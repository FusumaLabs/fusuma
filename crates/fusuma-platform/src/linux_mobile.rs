//! Identifying Linux phone sessions from desktop names, without a display-server connection.

/// The phone shell a session runs under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// Phosh (GNOME for phones): draws the status bar and the on-screen keyboard (Squeekboard).
    Phosh,
    /// Plasma Mobile.
    PlasmaMobile,
    /// Sxmo: a tiling window manager for phones, with a keyboard of its own.
    Sxmo,
    /// Lomiri, the shell used by Ubuntu Touch.
    Lomiri,
    /// Anything else: assume a desktop with a touch screen.
    Other,
}

/// The shell named by `XDG_CURRENT_DESKTOP` (a colon-separated list, compared without case).
#[must_use]
pub fn shell(xdg_current_desktop: &str) -> Shell {
    let has = |name: &str| {
        xdg_current_desktop
            .split(':')
            .any(|part| part.trim().eq_ignore_ascii_case(name))
    };
    if has("Phosh") {
        Shell::Phosh
    } else if has("Plasma-Mobile") || has("PlasmaMobile") {
        Shell::PlasmaMobile
    } else if has("sxmo") {
        Shell::Sxmo
    } else if has("Lomiri") {
        Shell::Lomiri
    } else {
        Shell::Other
    }
}

impl Shell {
    /// Whether a phone shell conventionally provides an on-screen keyboard.
    /// This does not establish that one is installed, enabled, or connected to the window.
    #[must_use]
    pub const fn has_virtual_keyboard(self) -> bool {
        !matches!(self, Self::Other)
    }

    /// Whether the shell conventionally shows a status bar. This does not report window insets.
    #[must_use]
    pub const fn draws_status_bar(self) -> bool {
        matches!(self, Self::Phosh | Self::PlasmaMobile | Self::Lomiri)
    }
}
