//! Theme tokens: everything a widget needs to look like something, as plain data.

use fusuma_render::{Color, Font, TextStyle};

/// Colours as semantic roles, never as brand values: a widget asks for "the text colour", not for
/// a grey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    /// The page behind everything.
    pub background: Color,
    /// Cards and panels.
    pub surface: Color,
    /// Things lifted above a surface, such as a secondary button.
    pub surface_raised: Color,
    /// Quiet lines.
    pub border: Color,
    /// Stronger lines, such as a hovered outline.
    pub border_strong: Color,
    /// Body text.
    pub text: Color,
    /// Secondary text.
    pub text_muted: Color,
    /// Text of something that cannot be used.
    pub text_disabled: Color,
    /// The brand colour of the main action.
    pub primary: Color,
    /// The main action under the pointer.
    pub primary_hover: Color,
    /// The main action while pressed.
    pub primary_active: Color,
    /// Text and icons on a primary background.
    pub on_primary: Color,
    /// Destructive or erroneous.
    pub danger: Color,
    /// Done, good, allowed.
    pub success: Color,
    /// Careful: something may go wrong.
    pub warning: Color,
    /// Neutral news.
    pub info: Color,
}

/// What a message is about, which gives it a colour (an alert, a tag, a banner): the same four on every theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tone {
    /// Neutral news.
    #[default]
    Info,
    /// Done, good.
    Success,
    /// Careful.
    Warning,
    /// Wrong or destructive.
    Danger,
}

impl Tone {
    /// All four, in order of urgency.
    pub const ALL: [Self; 4] = [Self::Info, Self::Success, Self::Warning, Self::Danger];
}

impl Colors {
    /// The colour of a [`Tone`].
    #[must_use]
    pub const fn tone(&self, tone: Tone) -> Color {
        match tone {
            Tone::Info => self.info,
            Tone::Success => self.success,
            Tone::Warning => self.warning,
            Tone::Danger => self.danger,
        }
    }

    /// Black or white, whichever reads better on `fill` (for text on a colour that is not one of the theme's own).
    #[must_use]
    pub const fn on(fill: Color) -> Color {
        // Relative luminance, with sRGB's curve approximated as x^2.2 = x^2 * (0.7 + 0.3 x) in integers: black reads better
        // above 0.179, where the contrasts with black and with white are equal.
        const fn lin(c: u8) -> u64 {
            let c = c as u64;
            c * c * (178_500 + 300 * c)
        }
        let l = 2126 * lin(fill.r) + 7152 * lin(fill.g) + 722 * lin(fill.b);
        if l > 29_680_000_000_000 {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }
}

/// Distances in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spacing {
    /// Hairline gaps.
    pub xs: u32,
    /// Between related items.
    pub sm: u32,
    /// Around content.
    pub md: u32,
    /// Between sections.
    pub lg: u32,
}

/// Corner radii in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radii {
    /// Small controls.
    pub sm: u32,
    /// Buttons and cards.
    pub md: u32,
    /// Large panels.
    pub lg: u32,
}

/// Independent font em, line height, and letter spacing for a text role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleMetrics {
    /// Font size in pixels per em.
    pub font_size: u32,
    /// Requested line height in pixels.
    pub line_height: u32,
    /// Additional nonnegative letter spacing in 1/64 pixels.
    pub tracking_64: u16,
}

impl RoleMetrics {
    /// A role's font size, line height and additional spacing in 1/64 pixels.
    #[must_use]
    pub const fn new(font_size: u32, line_height: u32, tracking_64: u16) -> Self {
        Self {
            font_size,
            line_height,
            tracking_64,
        }
    }

    const fn scaled(self, percent: u32) -> Self {
        const fn scale(v: u32, p: u32, min: u32, max: u32) -> u32 {
            let n = (v as u64 * p as u64 + 50) / 100;
            if n > max as u64 {
                max
            } else if n < min as u64 {
                min
            } else {
                n as u32
            }
        }
        Self::new(
            scale(self.font_size, percent, 1, u32::MAX),
            scale(self.line_height, percent, 1, u32::MAX),
            scale(self.tracking_64 as u32, percent, 0, u16::MAX as u32) as u16,
        )
    }
}

/// The text roles. Code uses body metrics with the mono font; icons use a square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSizes {
    /// Captions and hints.
    pub caption: RoleMetrics,
    /// Body text and button labels.
    pub body: RoleMetrics,
    /// Headings.
    pub title: RoleMetrics,
    /// Icons ([`TextRole::Icon`]): the side of their square.
    pub icon: u32,
}

/// Durations of motion, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionTimes {
    /// Hovers and presses.
    pub fast_ms: u32,
    /// Most transitions.
    pub normal_ms: u32,
    /// Large moves and page changes.
    pub slow_ms: u32,
    /// How long a scrollbar stays after the content stopped moving, before it fades.
    pub bar_hold_ms: u32,
    /// How long a scrollbar takes to fade out. 0 hides it at once.
    pub bar_fade_ms: u32,
}

/// How much motion a screen can afford: a chip that redraws slowly looks worse animating than standing still.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MotionBudget {
    /// Every transition at its full length.
    #[default]
    Full,
    /// Transitions at half the length: fewer frames to draw.
    Reduced,
    /// No transitions: everything is there at once.
    Off,
}

/// The size of controls for touch or pointer input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    /// Larger targets for touch.
    #[default]
    Comfortable,
    /// Smaller controls for a pointer.
    Compact,
}

/// The pointer-density numbers of a design system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompactDensity {
    /// Minimum height of controls.
    pub control_height: u32,
    /// Minimum height of list, tab and menu rows.
    pub row_height: u32,
    /// Minimum natural side of an interactive control.
    pub min_target: u32,
    /// Whether to reduce padding by one spacing step (0 or 1).
    pub padding_step: u8,
}

/// A complete theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// Colour roles.
    pub colors: Colors,
    /// Material-only tokens; other designs leave this unset.
    pub m3: Option<&'static crate::M3Tokens>,
    /// Display scale in percent for Material-only dimensions; text scaling does not change it.
    pub m3_scale: u32,
    /// Spacing scale.
    pub spacing: Spacing,
    /// Corner radii.
    pub radii: Radii,
    /// Text sizes.
    pub text: TextSizes,
    /// Which font each kind of text uses.
    pub fonts: Fonts,
    /// Comfortable height of a button or input, in pixels; also the smallest touch target.
    pub control_height: u32,
    /// The current density; existing themes default to comfortable.
    pub density: Density,
    /// Compact-density values from the design system.
    pub compact: CompactDensity,
    /// How far a floating panel (a dialog, a menu, a toast) lifts off the page, in pixels: the blur of its shadow, 0 for none.
    /// A reflective screen (e-paper) takes it away, a shadow of grays is not a thing it can show.
    pub elevation: u32,
    /// How the elevation of a box (and of the floating panels) is drawn (see [`ElevationStyle`](crate::ElevationStyle)).
    pub elevation_style: crate::elevation::ElevationStyle,
    /// How soft a blurred elevation is, in thousandths: 1000 is the full blur, 0 a hard edge.
    pub elevation_blur: u16,
    /// Width of outlines, in pixels.
    pub border_width: u32,
    /// Side of the box of a checkbox and the diameter of a radio button, in pixels.
    pub indicator: u32,
    /// Height of a progress bar, in pixels.
    pub track_height: u32,
    /// Motion durations.
    pub motion: MotionTimes,
    /// Functions that replace how a kind of widget looks (see [`Hooks`]).
    pub hooks: Hooks,
    /// Lengths are in character cells, not pixels (see [`Theme::CELLS`]): a few widgets measure themselves in cells.
    pub cells: bool,
    /// Corner ticks, hatch, dotted tracks and a frame progress bar ([`Decor::NONE`](crate::decor::Decor::NONE) in the defaults).
    pub decor: crate::decor::Decor,
    /// How the corners of boxes are shaped: rounded, cut off or scooped, and which of the four (see [`Theme::corners`]).
    pub corner_style: fusuma_render::CornerStyle,
}

/// A style class: a number a view gives a widget (`.class(..)` in `fusuma`) that the hooks of a design system map to a
/// look, so a widget is restyled by name and not by changing the widget. 0 is the default look.
pub type Class = u8;

/// The class of one choice of a segmented control: the chosen one is a raised sheet in the bar, not a bar on the edge of a row.
pub const SEGMENT: Class = 250;

/// A function that decides how a button looks.
pub type ButtonHook = fn(&Theme, Class, ButtonVariant, ButtonState) -> ButtonStyle;
/// A function that decides the colour of a container background.
pub type SurfaceHook = fn(&Theme, Class, Surface) -> Option<Color>;
/// A function that decides how a list item or menu row looks.
pub type ItemHook = fn(&Theme, Class, ButtonState, bool) -> ItemStyle;
/// A function that decides how a tab looks.
pub type TabHook = fn(&Theme, Class, ButtonState, bool) -> TabStyle;
/// A function that decides how a floating panel looks.
pub type PanelHook = fn(&Theme, Class, PanelKind) -> PanelStyle;
/// A function that decides the outline of an idle text field.
pub type FieldBorderHook = fn(&Theme, Class) -> Color;

/// Where a design system plugs in. Tokens (colours, radii, sizes) restyle most of what a theme says; a hook is a
/// function that decides one kind of widget's look itself, in every state, and takes the place of the default. A hook
/// gets the theme it is called for, so it can still use the tokens. Each is `None` in the defaults.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hooks {
    /// How a button looks in a variant and a state.
    pub button: Option<ButtonHook>,
    /// The colour of a container background.
    pub surface: Option<SurfaceHook>,
    /// How a list item or a menu row looks in a state, chosen or not.
    pub item: Option<ItemHook>,
    /// How a tab looks in a state, chosen or not.
    pub tab: Option<TabHook>,
    /// How a dialog, a menu or a toast panel looks.
    pub panel: Option<PanelHook>,
    /// Idle text field outline; focus and hover remain distinct.
    pub field_border: Option<FieldBorderHook>,
}

impl Hooks {
    /// No hooks: every widget looks as the theme's tokens say.
    pub const NONE: Self = Self {
        button: None,
        surface: None,
        item: None,
        tab: None,
        panel: None,
        field_border: None,
    };
}

/// Two sets of hooks are the same when they hold the same functions.
impl PartialEq for Hooks {
    fn eq(&self, other: &Self) -> bool {
        self.button.map(|f| f as usize) == other.button.map(|f| f as usize)
            && self.surface.map(|f| f as usize) == other.surface.map(|f| f as usize)
            && self.item.map(|f| f as usize) == other.item.map(|f| f as usize)
            && self.tab.map(|f| f as usize) == other.tab.map(|f| f as usize)
            && self.panel.map(|f| f as usize) == other.panel.map(|f| f as usize)
            && self.field_border.map(|f| f as usize) == other.field_border.map(|f| f as usize)
    }
}

impl Eq for Hooks {}

/// How a list item or a menu row looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemStyle {
    /// Fill, if any.
    pub fill: Option<Color>,
    /// Text colour.
    pub text: Color,
    /// Corner radius in pixels.
    pub radius: u32,
}

/// How a tab looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStyle {
    /// Fill, if any.
    pub fill: Option<Color>,
    /// Text and icon colour.
    pub text: Color,
    /// The bar along the bottom edge of the chosen tab, if any.
    pub indicator: Option<Color>,
    /// Corner radius of the fill in pixels.
    pub radius: u32,
}

/// Which floating panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    /// A modal dialog.
    Dialog,
    /// A menu.
    Menu,
    /// A toast.
    Toast,
}

/// How a floating panel looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelStyle {
    /// Fill.
    pub fill: Color,
    /// Outline, if any.
    pub border: Option<Color>,
    /// Text colour (a toast's message).
    pub text: Color,
    /// Corner radius in pixels.
    pub radius: u32,
    /// A soft shadow under the panel, if any (drawn where the renderer blends colours with alpha).
    pub shadow: Option<fusuma_render::Shadow>,
}

/// The font of each kind of text. A backend without that font (or built without vector fonts) draws its bitmap
/// font instead, so the choice is safe everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fonts {
    /// Ordinary and small text, and what widgets show: buttons, lists, fields.
    pub body: Font,
    /// Headings.
    pub title: Font,
    /// Fixed-width text: [`TextRole::Code`].
    pub mono: Font,
    /// Icons: [`TextRole::Icon`].
    pub icons: Font,
}

impl Fonts {
    /// The Fusuma design's font roles, generated from `design/systems/fusuma.toml`. The linked fonts may substitute
    /// another family for a role; a backend without vector fonts uses its bitmap font.
    pub const DEFAULT: Self = crate::generated::FUSUMA_THEME.fonts;
}

const fn scaled(radius: u32, permille: u32) -> u32 {
    (radius as u64 * permille as u64 / 1000) as u32
}

impl Theme {
    /// The corners of a box whose radius is `radius` pixels, shaped as this design says: what a widget draws its box with
    /// ([`Corners::fill`](fusuma_render::Corners::fill) and the like).
    #[must_use]
    pub const fn corners(&self, radius: u32) -> fusuma_render::Corners {
        self.corner_style.of(radius)
    }

    /// The corners of a box of the [`Round`] `round`.
    #[must_use]
    pub const fn corners_of(&self, round: Round) -> fusuma_render::Corners {
        self.corner_style.of(self.radius(round))
    }

    /// This theme with its corners shaped as `style`: [`CornerStyle::CYBER`](fusuma_render::CornerStyle::CYBER) cuts the top
    /// right and bottom left corners, [`CornerStyle::TICKET`](fusuma_render::CornerStyle::TICKET) scoops all four.
    #[must_use]
    pub const fn with_corner_style(self, style: fusuma_render::CornerStyle) -> Self {
        Self {
            corner_style: style,
            ..self
        }
    }

    /// This theme with the highlight lines in the corners of cards and dialogs `arm` pixels long: 0 turns them off. They follow
    /// the design's corners: straight in a square corner, an arc in a round one, none in a cut one.
    #[must_use]
    pub const fn with_ticks(mut self, arm: u32) -> Self {
        self.decor.ticks = arm;
        self
    }

    /// This theme with frosted glass that blurs `blur` pixels and lets `tint` of 255 of the card colour lie over it: a lower
    /// tint is clearer glass, 0 blur is clear.
    #[must_use]
    pub const fn with_frost(mut self, blur: u8, tint: u8) -> Self {
        self.decor.frost_blur = blur;
        self.decor.frost_tint = tint;
        self
    }

    /// This theme with `fx` played on the item just chosen (a list row, a tab), `SelectFx::None` for still.
    #[must_use]
    pub const fn with_select_fx(mut self, fx: crate::SelectFx) -> Self {
        self.decor.select_fx = fx;
        self
    }

    /// This theme with every radius `permille` thousandths of what it was: 0 for square boxes, 2000 for twice as round.
    /// Apply it to the design's own theme; applied twice it multiplies twice.
    #[must_use]
    pub const fn with_roundness(self, permille: u32) -> Self {
        Self {
            radii: Radii {
                sm: scaled(self.radii.sm, permille),
                md: scaled(self.radii.md, permille),
                lg: scaled(self.radii.lg, permille),
            },
            ..self
        }
    }

    /// The corners of this design that are cut off or scooped, where the plain ticks of a card would stick out into the cut.
    #[must_use]
    pub const fn shaped_corners(&self) -> fusuma_render::CornerSet {
        match self.corner_style.kind {
            fusuma_render::CornerKind::Round => fusuma_render::CornerSet::NONE,
            _ => self.corner_style.set,
        }
    }

    /// Resolves a requested elevation for the design's card policy. Floating panels retain their requested level.
    /// `flat_cards` is the current theme's [`Decor::flat_cards`](crate::Decor::flat_cards) setting.
    #[must_use]
    pub const fn resolve_elevation(
        requested: crate::Elevation,
        floating: bool,
        flat_cards: bool,
    ) -> crate::Elevation {
        if flat_cards && !floating && matches!(requested, crate::Elevation::Raised) {
            crate::Elevation::Flat
        } else {
            requested
        }
    }

    /// This theme with a blurred elevation `permille` thousandths as soft as the full blur.
    #[must_use]
    pub const fn with_elevation_blur(self, permille: u16) -> Self {
        Self {
            elevation_blur: permille,
            ..self
        }
    }

    /// This theme with elevation drawn as `style` (see [`ElevationStyle`](crate::ElevationStyle)).
    #[must_use]
    pub const fn with_elevation_style(self, style: crate::ElevationStyle) -> Self {
        Self {
            elevation_style: style,
            ..self
        }
    }

    /// This theme with its motion cut to `budget`: half the durations, or none. Apply it to the base theme.
    #[must_use]
    pub const fn with_motion(self, budget: MotionBudget) -> Self {
        let f = match budget {
            MotionBudget::Full => 100,
            MotionBudget::Reduced => 50,
            MotionBudget::Off => 0,
        };
        let m = self.motion;
        Self {
            motion: MotionTimes {
                fast_ms: m.fast_ms * f / 100,
                normal_ms: m.normal_ms * f / 100,
                slow_ms: m.slow_ms * f / 100,
                ..m
            },
            ..self
        }
    }

    /// An opt-in pixel typography preset: caption 12/16, body 14/20 and title 20/26
    /// (em/line height). Existing tracking, fonts, icons, controls and other tokens
    /// are unchanged. Apply this before [`with_text_scale`](Self::with_text_scale)
    /// or [`scaled`](Self::scaled) so those settings scale the preset. Cell themes
    /// are returned unchanged because their dimensions are in character cells.
    ///
    /// Larger text can wrap or clip in fixed-size containers; choosing this preset
    /// is not a substitute for checking each application's layout and accessibility.
    #[must_use]
    pub const fn with_comfortable_typography(self) -> Self {
        if self.cells {
            return self;
        }
        Self {
            text: TextSizes {
                caption: RoleMetrics::new(12, 16, self.text.caption.tracking_64),
                body: RoleMetrics::new(14, 20, self.text.body.tracking_64),
                title: RoleMetrics::new(20, 26, self.text.title.tracking_64),
                icon: self.text.icon,
            },
            ..self
        }
    }

    /// This theme with its text scaled by `percent` (the person's font-size setting, 50 to 400, 100 unchanged) and nothing else:
    /// the text sizes are multiplied, and a control grows with them so its label still fits (it never shrinks: a small touch
    /// target is not made smaller by small text). Spacing, radii and colours stay. Apply it to the base theme and
    /// [`scaled`](Self::scaled) for the display on the result: the two multiply.
    #[must_use]
    pub const fn with_text_scale(self, percent: u32) -> Self {
        let p = if percent < 50 {
            50
        } else if percent > 400 {
            400
        } else {
            percent
        };
        if p == 100 {
            return self;
        }
        const fn s(v: u32, p: u32) -> u32 {
            let r = (v as u64 * p as u64 + 50) / 100;
            if r > u32::MAX as u64 {
                u32::MAX
            } else if r < 1 {
                1
            } else {
                r as u32
            }
        }
        let grown = s(self.control_height, p);
        Self {
            text: TextSizes {
                caption: self.text.caption.scaled(p),
                body: self.text.body.scaled(p),
                title: self.text.title.scaled(p),
                icon: s(self.text.icon, p),
            },
            control_height: if grown > self.control_height {
                grown
            } else {
                self.control_height
            },
            compact: CompactDensity {
                control_height: if p > 100 {
                    s(self.compact.control_height, p)
                } else {
                    self.compact.control_height
                },
                row_height: if p > 100 {
                    s(self.compact.row_height, p)
                } else {
                    self.compact.row_height
                },
                ..self.compact
            },
            ..self
        }
    }

    /// This theme for a display at `percent` scale (100 is one pixel per logical pixel, 200 a 2x screen): every
    /// length is multiplied and rounded, and nothing that was visible disappears (a 1 pixel outline stays at
    /// least 1). Colours and motion are unchanged. `percent` is held between 50 and 800, and 100 returns the
    /// theme as it is. Apply it to the base theme each time, not to an already scaled one.
    #[must_use]
    pub const fn scaled(self, percent: u32) -> Self {
        let p = if percent < 50 {
            50
        } else if percent > 800 {
            800
        } else {
            percent
        };
        if p == 100 {
            return self;
        }
        // Rounded to the nearest pixel, and never below `min`.
        const fn s(v: u32, p: u32, min: u32) -> u32 {
            let r = (v as u64 * p as u64 + 50) / 100;
            let r = if r > u32::MAX as u64 {
                u32::MAX
            } else {
                r as u32
            };
            if r < min { min } else { r }
        }
        Self {
            spacing: Spacing {
                xs: s(self.spacing.xs, p, 1),
                sm: s(self.spacing.sm, p, 1),
                md: s(self.spacing.md, p, 1),
                lg: s(self.spacing.lg, p, 1),
            },
            radii: Radii {
                sm: s(self.radii.sm, p, 0),
                md: s(self.radii.md, p, 0),
                lg: s(self.radii.lg, p, 0),
            },
            text: TextSizes {
                caption: self.text.caption.scaled(p),
                body: self.text.body.scaled(p),
                title: self.text.title.scaled(p),
                icon: s(self.text.icon, p, 1),
            },
            control_height: s(self.control_height, p, 1),
            m3_scale: s(self.m3_scale, p, 1),
            compact: CompactDensity {
                control_height: s(self.compact.control_height, p, 1),
                row_height: s(self.compact.row_height, p, 1),
                ..self.compact
            },
            elevation: s(self.elevation, p, 0),
            elevation_style: self.elevation_style,
            elevation_blur: self.elevation_blur,
            border_width: s(self.border_width, p, 1),
            indicator: s(self.indicator, p, 1),
            track_height: s(self.track_height, p, 1),
            ..self
        }
    }
}

/// The dark theme drawn with the built-in bitmap font, whatever fonts the build bundles: tests that count
/// pixels or check text metrics must not change with a cargo feature another crate turns on.
/// The four colours of the main action: at rest, hovered, pressed, and the text on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccentColors {
    /// At rest.
    pub primary: Color,
    /// Under the pointer.
    pub hover: Color,
    /// Pressed.
    pub active: Color,
    /// Text and icons on it.
    pub on: Color,
}

/// A main-action colour for the dark and the light theme, to put on any palette ([`Palette::with_accent`]). Every
/// palette's own main action is one ([`Accent::ALL`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    /// The name settings use (`"forest"`).
    pub name: &'static str,
    /// For the dark theme.
    pub dark: AccentColors,
    /// For the light theme.
    pub light: AccentColors,
}

/// A whole set of colours, for the dark and the light theme: what a theme switcher switches. Named, so settings
/// (`[theme] palette` in `fusuma.toml`) can pick one; every one keeps text readable on every surface and in every
/// state of the main action (the tests check the contrast).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The name settings use (`"forest"`).
    pub name: &'static str,
    /// The dark theme's colours.
    pub dark: Colors,
    /// The light theme's colours.
    pub light: Colors,
    /// Optional static Material roles. Palettes without them can use [`crate::M3Roles::derive`].
    /// A shared pair keeps this value small enough to pass as an input without allocation.
    pub m3: Option<&'static crate::M3Pair>,
}

impl Palette {
    /// Fusuma's neutral blue-grey with a blue main action: the colours of [`Theme::DARK`] and [`Theme::LIGHT`].
    pub const FUSUMA: Self = crate::generated::FUSUMA;

    /// Baseline Material 3 palette.
    pub const MATERIAL3: Self = crate::generated::MATERIAL3;

    /// Black on white for a panel that shows no grays well (e-ink, a memory LCD): every surface is plain white (or black in
    /// the dark theme), edges and text are black (white), and the greys left are dark enough to stay ink after a
    /// threshold. Not in [`ALL`](Self::ALL): a screen with a reflective glass is given it
    /// ([`Screen::palette`](crate::Screen::palette)), nobody picks it from a switcher.
    pub const PAPER: Self = Self {
        name: "paper",
        m3: None,
        dark: Colors {
            background: Color::rgb(0, 0, 0),
            surface: Color::rgb(0, 0, 0),
            surface_raised: Color::rgb(0, 0, 0),
            border: Color::rgb(255, 255, 255),
            border_strong: Color::rgb(255, 255, 255),
            text: Color::rgb(255, 255, 255),
            text_muted: Color::rgb(220, 220, 220),
            text_disabled: Color::rgb(170, 170, 170),
            primary: Color::rgb(255, 255, 255),
            primary_hover: Color::rgb(255, 255, 255),
            primary_active: Color::rgb(255, 255, 255),
            on_primary: Color::rgb(0, 0, 0),
            danger: Color::rgb(255, 255, 255),
            success: Color::rgb(255, 255, 255),
            warning: Color::rgb(255, 255, 255),
            info: Color::rgb(255, 255, 255),
        },
        light: Colors {
            background: Color::rgb(255, 255, 255),
            surface: Color::rgb(255, 255, 255),
            surface_raised: Color::rgb(255, 255, 255),
            border: Color::rgb(0, 0, 0),
            border_strong: Color::rgb(0, 0, 0),
            text: Color::rgb(0, 0, 0),
            text_muted: Color::rgb(35, 35, 35),
            text_disabled: Color::rgb(85, 85, 85),
            primary: Color::rgb(0, 0, 0),
            primary_hover: Color::rgb(0, 0, 0),
            primary_active: Color::rgb(0, 0, 0),
            on_primary: Color::rgb(255, 255, 255),
            danger: Color::rgb(0, 0, 0),
            success: Color::rgb(0, 0, 0),
            warning: Color::rgb(0, 0, 0),
            info: Color::rgb(0, 0, 0),
        },
    };

    /// Greens from dark pine to sage, on a warm cream (light) or a near-black green (dark).
    pub const FOREST: Self = crate::generated::FOREST;
    /// A bright, clear blue on blue-tinted surfaces.
    pub const OCEAN: Self = crate::generated::OCEAN;
    /// Deep teal, between blue and green.
    pub const PETROL: Self = crate::generated::PETROL;
    /// Purple, from deep plum to lavender.
    pub const VIOLET: Self = crate::generated::VIOLET;

    /// Warm amber and burnt orange on charcoal brown (dark) or warm paper (light).
    pub const EMBER: Self = crate::generated::EMBER;
    /// Neutral greys with a soft white main action: no hue, for a design that brings its own accent.
    pub const GRAPHITE: Self = crate::generated::GRAPHITE;

    /// A warm pink-red on rose-tinted surfaces.
    pub const ROSE: Self = crate::generated::ROSE;
    /// Golden amber on warm brown-black surfaces.
    pub const AMBER: Self = crate::generated::AMBER;
    /// A fresh green-teal on cool green-tinted surfaces.
    pub const MINT: Self = crate::generated::MINT;
    /// A light, open blue on blue-tinted surfaces.
    pub const SKY: Self = crate::generated::SKY;
    /// Deep blue-violet on indigo-tinted surfaces.
    pub const INDIGO: Self = crate::generated::INDIGO;
    /// A quiet blue-grey with the faintest tint, for a calm tool.
    pub const SLATE: Self = crate::generated::SLATE;
    /// A strong red on red-tinted surfaces.
    pub const CRIMSON: Self = crate::generated::CRIMSON;
    /// A sharp yellow-green on green-tinted surfaces.
    pub const LIME: Self = crate::generated::LIME;

    /// Near-black with white text and one vermilion main action: see [`Theme::CYBERDECK`].
    pub const CYBERDECK: Self = crate::cyberdeck::PALETTE;
    /// Cyberdeck with the first accent it had, an orange.
    pub const CYBERDECK_ORANGE: Self = crate::cyberdeck::ORANGE;
    /// Cyberdeck with a cyan accent.
    pub const CYBERDECK_CYAN: Self = crate::cyberdeck::CYAN;
    /// Cyberdeck with an acid-lime accent.
    pub const CYBERDECK_LIME: Self = crate::cyberdeck::LIME;
    /// Cyberdeck with a magenta accent.
    pub const CYBERDECK_MAGENTA: Self = crate::cyberdeck::MAGENTA;
    /// Cyberdeck with an amber accent.
    pub const CYBERDECK_AMBER: Self = crate::cyberdeck::AMBER;
    /// Cyberdeck with a violet accent.
    pub const CYBERDECK_VIOLET: Self = crate::cyberdeck::VIOLET;

    /// Sumi ink and washi paper with a vermilion main action: see [`Theme::FUSUMA`].
    pub const WASHI: Self = crate::fusuma::PALETTE;
    /// Washi with an indigo (ai-iro) accent.
    pub const WASHI_INDIGO: Self = crate::fusuma::INDIGO;
    /// Washi with a matcha green accent.
    pub const WASHI_MATCHA: Self = crate::fusuma::MATCHA;
    /// Washi with a gold (kincha) accent.
    pub const WASHI_KINCHA: Self = crate::fusuma::KINCHA;
    /// Washi with a cherry blossom (sakura) accent.
    pub const WASHI_SAKURA: Self = crate::fusuma::SAKURA;

    /// Deep indigo with a periwinkle main action, on tinted glass: see [`Theme::GLASS`].
    pub const GLASS: Self = crate::glass::PALETTE;

    /// Every palette, the blue one first and the cyberdeck and washi families last: the order a switcher steps through.
    pub const ALL: [Self; 29] = [
        Self::FUSUMA,
        Self::FOREST,
        Self::OCEAN,
        Self::PETROL,
        Self::VIOLET,
        Self::EMBER,
        Self::GRAPHITE,
        Self::ROSE,
        Self::AMBER,
        Self::MINT,
        Self::SKY,
        Self::INDIGO,
        Self::SLATE,
        Self::CRIMSON,
        Self::LIME,
        Self::CYBERDECK,
        Self::CYBERDECK_ORANGE,
        Self::CYBERDECK_CYAN,
        Self::CYBERDECK_LIME,
        Self::CYBERDECK_MAGENTA,
        Self::CYBERDECK_AMBER,
        Self::CYBERDECK_VIOLET,
        Self::WASHI,
        Self::WASHI_INDIGO,
        Self::WASHI_MATCHA,
        Self::WASHI_KINCHA,
        Self::WASHI_SAKURA,
        Self::GLASS,
        Self::MATERIAL3,
    ];
    /// The palette called `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<&'static Self> {
        Self::ALL.iter().find(|p| p.name == name)
    }

    /// The palette after this one in [`ALL`](Self::ALL), back to the first after the last: a switcher's next step.
    /// One that is not in the list (made by an app) steps to the first.
    #[must_use]
    pub fn next(&self) -> &'static Self {
        let at = Self::ALL.iter().position(|p| p.name == self.name);
        &Self::ALL[at.map_or(0, |i| (i + 1) % Self::ALL.len())]
    }

    /// The colours of the dark or the light theme.
    #[must_use]
    pub const fn colors(&self, dark: bool) -> Colors {
        if dark { self.dark } else { self.light }
    }

    /// Whether this is a cyberdeck palette (`cyberdeck` or `cyberdeck-<accent>`), which comes with a design of its own ([`Theme::CYBERDECK`]: ticks, hatch, mono
    /// text) and not only colours.
    #[must_use]
    pub const fn is_cyberdeck(&self) -> bool {
        let (a, b) = (self.name.as_bytes(), Self::CYBERDECK.name.as_bytes());
        if a.len() < b.len() {
            return false;
        }
        let mut i = 0;
        while i < b.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        // "cyberdeck" itself or "cyberdeck-<accent>".
        a.len() == b.len() || a[b.len()] == b'-'
    }

    /// Whether this is the glass palette, which comes with a design of its own ([`Theme::GLASS`]).
    #[must_use]
    pub const fn is_glass(&self) -> bool {
        let (a, b) = (self.name.as_bytes(), Self::GLASS.name.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < b.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Whether this palette uses the Material 3 design.
    #[must_use]
    pub const fn is_material3(&self) -> bool {
        let (a, b) = (self.name.as_bytes(), Self::MATERIAL3.name.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < b.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }

    /// The design this palette belongs to: the cyberdeck palettes have the cyberdeck design, every other one the fusuma
    /// design (its shapes with that palette's colours).
    #[must_use]
    pub const fn design(&self) -> Design {
        if self.is_material3() {
            Design::Material3
        } else if self.is_glass() {
            Design::Glass
        } else if self.is_cyberdeck() {
            Design::Cyberdeck
        } else {
            Design::Fusuma
        }
    }

    /// The next palette of the same design in [`ALL`](Self::ALL), back to the first after the last: what a switcher inside
    /// one design steps through.
    #[must_use]
    pub fn next_in_design(&self) -> &'static Self {
        let design = self.design();
        let n = Self::ALL.len();
        let at = Self::ALL.iter().position(|p| p.name == self.name);
        for step in 1..=n {
            let p = &Self::ALL[(at.unwrap_or(n - 1) + step) % n];
            if p.design() == design {
                return p;
            }
        }
        &Self::ALL[0]
    }

    /// This palette's own main action, as an accent.
    #[must_use]
    pub const fn accent(&self) -> Accent {
        const fn of(c: &Colors) -> AccentColors {
            AccentColors {
                primary: c.primary,
                hover: c.primary_hover,
                active: c.primary_active,
                on: c.on_primary,
            }
        }
        Accent {
            name: self.name,
            dark: of(&self.dark),
            light: of(&self.light),
        }
    }

    /// This palette with `accent`'s main action instead of its own. Changing it clears explicit M3 roles.
    #[must_use]
    pub const fn with_accent(self, accent: &Accent) -> Self {
        const fn same(a: Color, b: Color) -> bool {
            a.r == b.r && a.g == b.g && a.b == b.b && a.a == b.a
        }
        const fn matches(c: &Colors, a: &AccentColors) -> bool {
            same(c.primary, a.primary)
                && same(c.primary_hover, a.hover)
                && same(c.primary_active, a.active)
                && same(c.on_primary, a.on)
        }
        const fn put(mut c: Colors, a: &AccentColors) -> Colors {
            c.primary = a.primary;
            c.primary_hover = a.hover;
            c.primary_active = a.active;
            c.on_primary = a.on;
            c
        }
        Self {
            name: self.name,
            dark: put(self.dark, &accent.dark),
            light: put(self.light, &accent.light),
            // Explicit tonal roles would no longer describe a changed accent.
            m3: if matches(&self.dark, &accent.dark) && matches(&self.light, &accent.light) {
                self.m3
            } else {
                None
            },
        }
    }
}

/// A palette or accent name that does not exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeError<'a> {
    /// No palette has this name.
    UnknownPalette(&'a str),
    /// No accent has this name.
    UnknownAccent(&'a str),
}

impl core::fmt::Display for ThemeError<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let names = |f: &mut core::fmt::Formatter<'_>| {
            for (i, p) in Palette::ALL.iter().enumerate() {
                write!(f, "{}{}", if i == 0 { "" } else { ", " }, p.name)?;
            }
            Ok(())
        };
        match self {
            Self::UnknownPalette(n) => write!(f, "no palette '{n}'; there are ")?,
            Self::UnknownAccent(n) => write!(f, "no accent '{n}'; there are ")?,
        }
        names(f)
    }
}

impl Palette {
    /// The palette the settings ask for (`[theme] palette`, default [`FUSUMA`](Self::FUSUMA)) with the accent
    /// they ask for (`[theme] accent`) on it.
    ///
    /// # Errors
    /// [`ThemeError`] naming an unknown palette or accent.
    pub fn choose<'a>(
        palette: Option<&'a str>,
        accent: Option<&'a str>,
    ) -> Result<Self, ThemeError<'a>> {
        let p = match palette {
            None => Self::WASHI,
            Some(n) => *Self::named(n).ok_or(ThemeError::UnknownPalette(n))?,
        };
        Ok(match accent {
            None => p,
            Some(n) => p.with_accent(Accent::named(n).ok_or(ThemeError::UnknownAccent(n))?),
        })
    }
}

/// A complete look: shapes, sizes, fonts and decoration, with a family of palettes that go with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Design {
    /// Sumi ink and washi paper, vermilion, small corners, a lattice line and a seal bar ([`Theme::FUSUMA`]).
    Fusuma,
    /// Near-black, mono text, outlines, ticks, hatch and dots ([`Theme::CYBERDECK`]).
    Cyberdeck,
    /// Deep indigo, tinted glass over a glow, pill controls, large corners ([`Theme::GLASS`]).
    Glass,
    /// Material 3 baseline shapes, states and colors ([`Theme::MATERIAL3`]).
    Material3,
}

impl Design {
    /// Every design.
    pub const ALL: [Self; 4] = [Self::Fusuma, Self::Cyberdeck, Self::Glass, Self::Material3];

    /// The name settings use.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Fusuma => "fusuma",
            Self::Cyberdeck => "cyberdeck",
            Self::Glass => "glass",
            Self::Material3 => "material3",
        }
    }

    /// The name to show.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Fusuma => "Fusuma",
            Self::Cyberdeck => "Cyberdeck",
            Self::Glass => "Glass",
            Self::Material3 => "Material 3",
        }
    }

    /// The design called `id`.
    #[must_use]
    pub fn named(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.id() == id)
    }

    /// The next design, back to the first after the last.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Fusuma => Self::Cyberdeck,
            Self::Cyberdeck => Self::Glass,
            Self::Glass => Self::Material3,
            Self::Material3 => Self::Fusuma,
        }
    }

    /// The dark theme of this design, in the default palette's colours.
    #[must_use]
    pub const fn theme(self) -> Theme {
        match self {
            Self::Fusuma => Theme::FUSUMA,
            Self::Cyberdeck => Theme::CYBERDECK,
            Self::Glass => Theme::GLASS,
            Self::Material3 => Theme::MATERIAL3,
        }
    }

    /// The palette a design starts with.
    #[must_use]
    pub const fn palette(self) -> Palette {
        match self {
            Self::Fusuma => Palette::WASHI,
            Self::Cyberdeck => Palette::CYBERDECK,
            Self::Glass => Palette::GLASS,
            Self::Material3 => Palette::MATERIAL3,
        }
    }

    /// The palettes that go with this design, in [`Palette::ALL`]'s order.
    pub fn palettes(self) -> impl Iterator<Item = &'static Palette> {
        Palette::ALL.iter().filter(move |p| p.design() == self)
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::WASHI
    }
}

impl Accent {
    /// Every palette's main action, in the palettes' order.
    pub const ALL: [Self; 28] = [
        Palette::FUSUMA.accent(),
        Palette::FOREST.accent(),
        Palette::OCEAN.accent(),
        Palette::PETROL.accent(),
        Palette::VIOLET.accent(),
        Palette::EMBER.accent(),
        Palette::GRAPHITE.accent(),
        Palette::ROSE.accent(),
        Palette::AMBER.accent(),
        Palette::MINT.accent(),
        Palette::SKY.accent(),
        Palette::INDIGO.accent(),
        Palette::SLATE.accent(),
        Palette::CRIMSON.accent(),
        Palette::LIME.accent(),
        Palette::CYBERDECK.accent(),
        Palette::CYBERDECK_ORANGE.accent(),
        Palette::CYBERDECK_CYAN.accent(),
        Palette::CYBERDECK_LIME.accent(),
        Palette::CYBERDECK_MAGENTA.accent(),
        Palette::CYBERDECK_AMBER.accent(),
        Palette::CYBERDECK_VIOLET.accent(),
        Palette::WASHI.accent(),
        Palette::WASHI_INDIGO.accent(),
        Palette::WASHI_MATCHA.accent(),
        Palette::WASHI_KINCHA.accent(),
        Palette::WASHI_SAKURA.accent(),
        Palette::GLASS.accent(),
    ];
    /// The accent called `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<&'static Self> {
        Self::ALL.iter().find(|a| a.name == name)
    }
}

#[cfg(test)]
pub(crate) const BITMAP_TEST: Theme = Theme {
    fonts: Fonts {
        body: Font::Bitmap,
        title: Font::Bitmap,
        mono: Font::Bitmap,
        icons: Font::Bitmap,
    },
    ..Theme::DARK
};

/// What a text is for; decides its size and colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextRole {
    /// A heading.
    Title,
    /// Ordinary text.
    #[default]
    Body,
    /// Small, muted text.
    Caption,
    /// Fixed-width text, for a log or code.
    Code,
    /// An icon: a character of the icon font ([`Tree::icon`](crate::Tree::icon)).
    Icon,
}

/// `a` with `b` mixed in, `permille` thousandths of it (0 gives `a`, 1000 gives `b`); opaque.
#[must_use]
pub const fn mix(a: Color, b: Color, permille: u32) -> Color {
    let p = if permille > 1000 { 1000 } else { permille };
    const fn ch(x: u8, y: u8, p: u32) -> u8 {
        ((x as u32 * (1000 - p) + y as u32 * p + 500) / 1000) as u8
    }
    Color::rgb(ch(a.r, b.r, p), ch(a.g, b.g, p), ch(a.b, b.b, p))
}

/// The background of a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Surface {
    /// Transparent: whatever is behind shows.
    #[default]
    None,
    /// The page colour.
    Background,
    /// A card.
    Surface,
    /// Something lifted above a card.
    Raised,
    /// The outline colour, for a divider.
    Border,
    /// The main action's colour, for a badge or an avatar (put text on it in `on_primary`).
    Primary,
    /// A tone's colour, solid (text on it is black or white, whichever reads: see [`Theme::text_on`]).
    Tone(Tone),
    /// A tone's colour thinned out into a card: a tinted background for a message, with ordinary text on it.
    ToneSoft(Tone),
    /// Frosted glass: what is behind the box is blurred and the card colour laid over it, a little see-through. On a
    /// renderer that cannot blur (no room for a layer, or a GPU) the card colour is nearly solid instead. The box is
    /// always drawn whole when anything under it changes, so the blur never reads its own earlier picture.
    Frost,
    /// A colour that fades down the box (see [`Fade`]); the surface colour of it is where it starts.
    Gradient(Fade),
}

/// A fade from the top to the bottom of a box, made of the theme's colours: [`Surface::Gradient`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fade {
    /// From a lifted card's colour to a card's: a sheen.
    #[default]
    Sheen,
    /// From the main action's colour to the page colour, as a hero or a header.
    Primary,
    /// From the page colour lit with the main action's, to the page colour: the glow behind glass.
    Glow,
    /// From a tone's colour to the page colour.
    Tone(Tone),
}

/// How round a container's corners are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Round {
    /// Square.
    #[default]
    None,
    /// The small radius.
    Small,
    /// The medium radius.
    Medium,
    /// The large radius.
    Large,
    /// As round as the box allows: a pill, or a circle for a square.
    Full,
}

/// Which look a button has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// The main action: filled with the brand colour.
    #[default]
    Primary,
    /// An ordinary action: a raised surface with an outline.
    Secondary,
    /// A quiet action in a grid or a toolbar: no fill and no outline until it is under the pointer.
    Ghost,
    /// An action that cannot be taken back (delete, leave): filled with the danger colour.
    Danger,
    /// A main action that is not the one of the page: the brand colour thinned out, with the brand colour for its text.
    Tonal,
}

/// The state of a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    /// At rest.
    Idle,
    /// Under the pointer.
    Hovered,
    /// Being pressed.
    Pressed,
    /// Cannot be used.
    Disabled,
}

/// How a button looks in one state and variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonStyle {
    /// Fill.
    pub background: Color,
    /// Outline, if any.
    pub border: Option<Color>,
    /// Label colour.
    pub text: Color,
    /// Corner radius in pixels.
    pub radius: u32,
}

impl Theme {
    /// Apply the theme's display scale to a Material dimension from the system data.
    pub(crate) const fn m3_px(&self, value: u32) -> u32 {
        let scaled = (value as u64 * self.m3_scale as u64 + 50) / 100;
        if scaled > u32::MAX as u64 {
            u32::MAX
        } else {
            scaled as u32
        }
    }

    /// This theme with the requested density.
    #[must_use]
    pub const fn with_density(self, density: Density) -> Self {
        Self { density, ..self }
    }

    /// The minimum height of a control at this density.
    #[must_use]
    pub const fn control(&self) -> u32 {
        match self.density {
            Density::Comfortable => self.control_height,
            Density::Compact => self.compact.control_height,
        }
    }

    /// The minimum height of a list, tab or menu row at this density.
    #[must_use]
    pub const fn row(&self) -> u32 {
        match self.density {
            Density::Comfortable => self.control_height,
            Density::Compact => self.compact.row_height,
        }
    }

    /// The minimum natural side of an interactive control (zero in Comfortable).
    #[must_use]
    pub const fn compact_min_target(&self) -> u32 {
        match self.density {
            Density::Comfortable => 0,
            Density::Compact => self.compact.min_target,
        }
    }

    /// A medium component padding, reduced by the compact padding step.
    #[must_use]
    pub const fn pad_md(&self) -> u32 {
        match (self.density, self.compact.padding_step) {
            (Density::Compact, 1..) => self.spacing.sm,
            _ => self.spacing.md,
        }
    }

    /// A small component padding, reduced by the compact padding step.
    #[must_use]
    pub const fn pad_sm(&self) -> u32 {
        match (self.density, self.compact.padding_step) {
            (Density::Compact, 1..) => self.spacing.xs,
            _ => self.spacing.sm,
        }
    }

    /// Spacing tokens as component padding at this density.
    #[must_use]
    pub const fn component_spacing(&self) -> Spacing {
        match (self.density, self.compact.padding_step) {
            (Density::Compact, 1..) => Spacing {
                xs: self.spacing.xs,
                sm: self.spacing.xs,
                md: self.spacing.sm,
                lg: self.spacing.md,
            },
            _ => self.spacing,
        }
    }

    /// The fusuma design: sumi ink and washi paper, a vermilion main action, small corners, no shadow, a lattice line
    /// inside cards and a bar on the chosen item. Colours are [`Palette::WASHI`]'s dark ones; use
    /// [`with_colors`](Self::with_colors) for the light.
    pub const FUSUMA: Self = crate::fusuma::THEME;

    /// Material 3 baseline colours with the current Fusuma numbers; Material hooks arrive later.
    pub const MATERIAL3: Self = crate::material3::THEME;

    /// The dark default: a neutral blue-grey with a blue main action.
    pub const DARK: Self = Self {
        colors: crate::generated::FUSUMA.dark,
        spacing: Spacing {
            xs: 2,
            sm: 6,
            md: 12,
            lg: 20,
        },
        radii: Radii {
            sm: 4,
            md: 10,
            lg: 16,
        },
        // Use the named Fusuma design's generated typography, not a second hand-maintained scale.
        text: crate::generated::FUSUMA_THEME.text,
        fonts: Fonts::DEFAULT,
        m3: None,
        m3_scale: 100,
        control_height: 44,
        density: Density::Comfortable,
        compact: crate::generated::FUSUMA_THEME.compact,
        elevation: 8,
        elevation_style: crate::elevation::ElevationStyle::Off,
        elevation_blur: 1000,
        border_width: 1,
        indicator: 20,
        track_height: 8,
        motion: MotionTimes {
            fast_ms: 100,
            normal_ms: 220,
            slow_ms: 400,
            // Android's scrollbar delay and fade (ViewConfiguration), the behaviour Material shows.
            bar_hold_ms: 300,
            bar_fade_ms: 250,
        },
        hooks: Hooks::NONE,
        cells: false,
        decor: crate::decor::Decor::NONE,
        corner_style: fusuma_render::CornerStyle::ROUND,
    };

    /// The cyberdeck design: near-black, mono text, one orange accent, outlines and decoration, cut corners. Colours are
    /// [`Palette::CYBERDECK`]'s dark ones; use [`with_colors`](Self::with_colors) for the light.
    pub const CYBERDECK: Self = crate::cyberdeck::THEME;

    /// The glass design: deep indigo, a periwinkle main action, see-through cards, pill controls and large corners. Colours are
    /// [`Palette::GLASS`]'s dark ones; use [`with_colors`](Self::with_colors) for the light.
    pub const GLASS: Self = crate::glass::THEME;

    /// The dark default measured in character cells, for a text UI: a cell is the unit of every length (a line is 1,
    /// a gap is 1 column), outlines are a cell, corners are square. Draw it with
    /// [`Tree::paint_cells`](crate::Tree::paint_cells).
    pub const CELLS: Self = Self {
        spacing: Spacing {
            xs: 0,
            sm: 0,
            md: 1,
            lg: 1,
        },
        radii: Radii {
            sm: 0,
            md: 0,
            lg: 0,
        },
        text: TextSizes {
            title: RoleMetrics::new(1, 1, 0),
            body: RoleMetrics::new(1, 1, 0),
            caption: RoleMetrics::new(1, 1, 0),
            icon: 1,
        },
        fonts: Fonts {
            body: Font::Bitmap,
            title: Font::Bitmap,
            mono: Font::Bitmap,
            icons: Font::Bitmap,
        },
        control_height: 1,
        elevation: 0,
        elevation_style: crate::elevation::ElevationStyle::Off,
        elevation_blur: 1000,
        border_width: 1,
        indicator: 3,
        track_height: 1,
        motion: MotionTimes {
            fast_ms: 0,
            normal_ms: 0,
            slow_ms: 0,
            bar_hold_ms: 0,
            bar_fade_ms: 0,
        },
        cells: true,
        ..Self::DARK
    };

    /// The light default: the same shapes with light colours.
    pub const LIGHT: Self = Self {
        colors: crate::generated::FUSUMA.light,
        ..Self::DARK
    };

    /// This theme with `colors`: how a palette is put on a theme (`theme.with_colors(palette.colors(dark))`).
    #[must_use]
    pub const fn with_colors(self, colors: Colors) -> Self {
        Self { colors, ..self }
    }

    /// The colour of a container background; `None` for [`Surface::None`].
    #[must_use]
    pub fn surface(&self, surface: Surface) -> Option<Color> {
        self.surface_in(0, surface)
    }

    /// [`surface`](Self::surface) for a widget of style class `class`.
    #[must_use]
    pub fn surface_in(&self, class: Class, surface: Surface) -> Option<Color> {
        match self.hooks.surface {
            Some(f) => f(self, class, surface),
            None => self.default_surface(surface),
        }
    }

    /// What [`surface`](Self::surface) gives without a hook.
    #[must_use]
    pub const fn default_surface(&self, surface: Surface) -> Option<Color> {
        match surface {
            Surface::None => None,
            Surface::Background => Some(self.colors.background),
            Surface::Surface => Some(self.colors.surface),
            Surface::Raised => Some(self.colors.surface_raised),
            Surface::Border => Some(self.colors.border),
            Surface::Primary => Some(self.colors.primary),
            Surface::Tone(t) => Some(self.colors.tone(t)),
            Surface::ToneSoft(t) => Some(mix(self.colors.surface, self.colors.tone(t), 160)),
            Surface::Gradient(f) => Some(self.fade_ends(f).0),
            Surface::Frost => Some(self.colors.surface),
        }
    }

    /// The two colours of a [`Fade`], top and bottom.
    #[must_use]
    pub const fn fade_ends(&self, fade: Fade) -> (Color, Color) {
        match fade {
            Fade::Sheen => (self.colors.surface_raised, self.colors.surface),
            Fade::Primary => (self.colors.primary, self.colors.background),
            Fade::Glow => (
                mix(self.colors.background, self.colors.primary, 330),
                self.colors.background,
            ),
            Fade::Tone(t) => (self.colors.tone(t), self.colors.background),
        }
    }

    /// The gradient a [`Surface::Gradient`] paints, `None` for any other surface (which is one colour).
    #[must_use]
    pub const fn gradient(&self, surface: Surface) -> Option<fusuma_render::effects::Gradient> {
        match surface {
            Surface::Gradient(f) => {
                let (a, b) = self.fade_ends(f);
                Some(fusuma_render::effects::Gradient::vertical(a, b))
            }
            _ => None,
        }
    }

    /// The colour of text that sits directly on `surface`, when that is not the ordinary text colour: `on_primary` on
    /// the main action's colour, black or white on a solid tone.
    #[must_use]
    pub const fn text_on(&self, surface: Surface) -> Option<Color> {
        match surface {
            Surface::Primary => Some(self.colors.on_primary),
            Surface::Tone(t) => Some(Colors::on(self.colors.tone(t))),
            Surface::Gradient(Fade::Primary) => Some(self.colors.on_primary),
            Surface::Gradient(Fade::Tone(t)) => Some(Colors::on(self.colors.tone(t))),
            _ => None,
        }
    }

    /// The radius of a [`Round`], in pixels.
    #[must_use]
    pub const fn radius(&self, round: Round) -> u32 {
        match round {
            Round::None => 0,
            Round::Small => self.radii.sm,
            Round::Medium => self.radii.md,
            Round::Large => self.radii.lg,
            Round::Full => 4096,
        }
    }

    /// The text style of a role.
    #[must_use]
    pub const fn text_style(&self, role: TextRole) -> TextStyle {
        let (metrics, color, font) = match role {
            TextRole::Title => (self.text.title, self.colors.text, self.fonts.title),
            TextRole::Body => (self.text.body, self.colors.text, self.fonts.body),
            TextRole::Caption => (self.text.caption, self.colors.text_muted, self.fonts.body),
            TextRole::Code => (self.text.body, self.colors.text, self.fonts.mono),
            TextRole::Icon => {
                return TextStyle::new(self.text.icon, self.colors.text).font(self.fonts.icons);
            }
        };
        TextStyle::new(metrics.line_height, color)
            .font(font)
            .typography(metrics.font_size, metrics.tracking_64)
    }

    /// How a button looks.
    #[must_use]
    pub fn button(&self, variant: ButtonVariant, state: ButtonState) -> ButtonStyle {
        self.button_in(0, variant, state)
    }

    /// [`button`](Self::button) for a widget of style class `class`.
    #[must_use]
    pub fn button_in(
        &self,
        class: Class,
        variant: ButtonVariant,
        state: ButtonState,
    ) -> ButtonStyle {
        match self.hooks.button {
            Some(f) => f(self, class, variant, state),
            None => self.default_button(variant, state),
        }
    }

    /// How a list item or a menu row looks in `state`, chosen (`selected`) or not.
    #[must_use]
    pub fn item(&self, state: ButtonState, selected: bool) -> ItemStyle {
        self.item_in(0, state, selected)
    }

    /// [`item`](Self::item) for a widget of style class `class`.
    #[must_use]
    pub fn item_in(&self, class: Class, state: ButtonState, selected: bool) -> ItemStyle {
        if let Some(f) = self.hooks.item {
            return f(self, class, state, selected);
        }
        let c = &self.colors;
        let (fill, text) = match (state, selected) {
            (ButtonState::Disabled, sel) => (sel.then_some(c.border), c.text_disabled),
            (_, true) => (Some(c.primary), c.on_primary),
            (ButtonState::Pressed, _) => (Some(c.border), c.text),
            (ButtonState::Hovered, _) => (Some(c.surface_raised), c.text),
            (ButtonState::Idle, _) => (None, c.text),
        };
        ItemStyle {
            fill,
            text,
            radius: self.radii.sm,
        }
    }

    /// How a tab looks in `state`, chosen (`selected`) or not.
    #[must_use]
    pub fn tab(&self, state: ButtonState, selected: bool) -> TabStyle {
        self.tab_in(0, state, selected)
    }

    /// [`tab`](Self::tab) for a widget of style class `class`.
    #[must_use]
    pub fn tab_in(&self, class: Class, state: ButtonState, selected: bool) -> TabStyle {
        if let Some(f) = self.hooks.tab {
            return f(self, class, state, selected);
        }
        let c = &self.colors;
        let (fill, text) = match state {
            ButtonState::Disabled => (None, c.text_disabled),
            ButtonState::Pressed => (Some(c.border), c.text),
            ButtonState::Hovered => (
                Some(c.surface_raised),
                if selected { c.primary } else { c.text },
            ),
            ButtonState::Idle => (None, if selected { c.primary } else { c.text_muted }),
        };
        let indicator = selected.then_some(if state == ButtonState::Disabled {
            c.border
        } else {
            c.primary
        });
        TabStyle {
            fill,
            text,
            indicator,
            radius: self.radii.sm,
        }
    }

    /// How a floating panel looks.
    #[must_use]
    pub fn panel(&self, kind: PanelKind) -> PanelStyle {
        self.panel_in(0, kind)
    }

    /// [`panel`](Self::panel) for a widget of style class `class`.
    #[must_use]
    pub fn panel_in(&self, class: Class, kind: PanelKind) -> PanelStyle {
        if let Some(f) = self.hooks.panel {
            return f(self, class, kind);
        }
        let c = &self.colors;
        // Darker on a light page would be too heavy and fainter on a dark one would not show: by the page's brightness.
        let dark =
            u32::from(c.background.r) + u32::from(c.background.g) + u32::from(c.background.b) < 384;
        let shadow = if self.elevation == 0 {
            None
        } else {
            Some(fusuma_render::Shadow::drop(
                self.elevation,
                i32::try_from(self.elevation / 3).unwrap_or(0),
                if dark { 130 } else { 60 },
            ))
        };
        match kind {
            PanelKind::Dialog => PanelStyle {
                fill: c.surface_raised,
                border: Some(c.border_strong),
                text: c.text,
                radius: self.radius(Round::Large),
                shadow,
            },
            PanelKind::Menu => PanelStyle {
                fill: c.surface_raised,
                border: Some(c.border_strong),
                text: c.text,
                radius: self.radius(Round::Medium),
                shadow,
            },
            // The reverse of the page, so it stands out on either.
            PanelKind::Toast => PanelStyle {
                fill: c.text,
                border: None,
                text: c.background,
                radius: self.radius(Round::Medium),
                shadow,
            },
        }
    }

    /// What [`button`](Self::button) gives without a hook.
    #[must_use]
    pub const fn default_button(&self, variant: ButtonVariant, state: ButtonState) -> ButtonStyle {
        let c = &self.colors;
        let radius = self.radii.md;
        if matches!(state, ButtonState::Disabled) {
            return ButtonStyle {
                background: c.surface,
                border: Some(c.border),
                text: c.text_disabled,
                radius,
            };
        }
        match variant {
            ButtonVariant::Primary => ButtonStyle {
                background: match state {
                    ButtonState::Hovered => c.primary_hover,
                    ButtonState::Pressed => c.primary_active,
                    _ => c.primary,
                },
                border: None,
                text: c.on_primary,
                radius,
            },
            ButtonVariant::Secondary => ButtonStyle {
                background: match state {
                    ButtonState::Pressed => c.surface,
                    _ => c.surface_raised,
                },
                border: Some(match state {
                    ButtonState::Hovered | ButtonState::Pressed => c.border_strong,
                    _ => c.border,
                }),
                text: c.text,
                radius,
            },
            ButtonVariant::Ghost => ButtonStyle {
                background: match state {
                    ButtonState::Hovered => c.surface_raised,
                    ButtonState::Pressed => c.border,
                    _ => c.surface_raised.with_alpha(0),
                },
                border: None,
                text: c.text,
                radius,
            },
            ButtonVariant::Danger | ButtonVariant::Tonal => {
                self.tinted_button(variant, state, radius)
            }
        }
    }

    /// The two buttons that every design draws the same way, from its colours: [`ButtonVariant::Danger`] and
    /// [`ButtonVariant::Tonal`] (any other variant gives the secondary look).
    #[must_use]
    pub const fn tinted_button(
        &self,
        variant: ButtonVariant,
        state: ButtonState,
        radius: u32,
    ) -> ButtonStyle {
        let c = &self.colors;
        match variant {
            ButtonVariant::Danger => ButtonStyle {
                background: match state {
                    ButtonState::Hovered => mix(c.danger, c.text, 120),
                    ButtonState::Pressed => mix(c.danger, c.background, 250),
                    _ => c.danger,
                },
                border: None,
                text: match self.text_on(Surface::Tone(Tone::Danger)) {
                    Some(t) => t,
                    None => c.on_primary,
                },
                radius,
            },
            ButtonVariant::Tonal => ButtonStyle {
                background: match state {
                    ButtonState::Hovered => mix(c.surface, c.primary, 300),
                    ButtonState::Pressed => mix(c.surface, c.primary, 400),
                    _ => mix(c.surface, c.primary, 200),
                },
                border: None,
                // Accent-colored ink loses contrast as the fill approaches the accent on hover and press.
                text: c.text,
                radius,
            },
            _ => ButtonStyle {
                background: c.surface_raised,
                border: Some(c.border),
                text: c.text,
                radius,
            },
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::DARK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundness_scales_the_radii_and_the_corner_style_decides_their_shape() {
        use fusuma_render::{CornerKind, CornerSet, CornerStyle};
        let t = Theme::DARK;
        let r = t.radii;
        let twice = t.with_roundness(2000).radii;
        assert_eq!(
            (twice.sm, twice.md, twice.lg),
            (r.sm * 2, r.md * 2, r.lg * 2)
        );
        let half = Theme {
            radii: Radii {
                sm: 3,
                md: 5,
                lg: 9,
            },
            ..t
        }
        .with_roundness(500)
        .radii;
        assert_eq!((half.sm, half.md, half.lg), (1, 2, 4), "rounded down");
        let flat = t.with_roundness(0).radii;
        assert_eq!((flat.sm, flat.md, flat.lg), (0, 0, 0));
        // The default shape is a round corner on all four.
        assert_eq!(t.corner_style, CornerStyle::ROUND);
        assert_eq!(
            t.shaped_corners(),
            CornerSet::NONE,
            "a round corner leaves the ticks alone"
        );
        let c = t.corners(7);
        assert_eq!((c.size, c.style), (7, CornerStyle::ROUND));
        assert_eq!(t.corners_of(Round::Medium).size, t.radii.md);
        assert_eq!(t.corners_of(Round::None).size, 0);
        let cut = t.with_corner_style(CornerStyle::CYBER);
        assert_eq!(cut.corners(5).style.kind, CornerKind::Chamfer);
        assert_eq!(cut.shaped_corners(), CornerSet::DIAGONAL);
        assert_eq!(cut.radii, t.radii, "the shape leaves the size alone");
    }

    /// WCAG relative luminance of an sRGB colour.
    fn luminance(c: Color) -> f64 {
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    #[test]
    fn every_tone_of_every_palette_stands_out_of_its_pages_and_text_on_it_reads() {
        for (name, c) in every_palette() {
            for t in Tone::ALL {
                let fill = c.tone(t);
                for (what, page) in [
                    ("page", c.background),
                    ("surface", c.surface),
                    ("raised", c.surface_raised),
                ] {
                    assert!(
                        contrast(fill, page) >= 3.0,
                        "{name}: {t:?} on {what} {:.2}",
                        contrast(fill, page)
                    );
                }
                let ink = Colors::on(fill);
                assert!(
                    contrast(ink, fill) >= 4.5,
                    "{name}: text on {t:?} {:.2}",
                    contrast(ink, fill)
                );
            }
            // The four are four colours (not the paper palette, which is ink).
            if !name.starts_with("paper") {
                for (i, a) in Tone::ALL.iter().enumerate() {
                    for b in &Tone::ALL[i + 1..] {
                        assert_ne!(c.tone(*a), c.tone(*b), "{name}: {a:?} and {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_tone_has_a_solid_surface_with_readable_text_and_a_soft_one_that_keeps_ordinary_text() {
        let t = Theme::DARK;
        for tone in Tone::ALL {
            assert_eq!(
                t.default_surface(Surface::Tone(tone)),
                Some(t.colors.tone(tone))
            );
            let soft = t.default_surface(Surface::ToneSoft(tone)).unwrap();
            assert!(contrast(t.colors.text, soft) >= 7.0, "{tone:?}");
            assert_ne!(soft, t.colors.surface, "{tone:?} tints the card");
            assert!(t.text_on(Surface::Tone(tone)).is_some());
            assert_eq!(t.text_on(Surface::ToneSoft(tone)), None, "ordinary text");
        }
        assert_eq!(t.text_on(Surface::Primary), Some(t.colors.on_primary));
        assert_eq!(t.text_on(Surface::Raised), None);
        // Mixing: the ends, the middle and an over-large share.
        let (a, b) = (Color::rgb(0, 0, 0), Color::rgb(200, 100, 50));
        assert_eq!(mix(a, b, 0), a);
        assert_eq!(mix(a, b, 1000), b);
        assert_eq!(mix(a, b, 500), Color::rgb(100, 50, 25));
        assert_eq!(mix(a, b, 5000), b, "held to 1000");
        assert_eq!(Colors::on(Color::rgb(255, 230, 100)), Color::BLACK);
        assert_eq!(Colors::on(Color::rgb(20, 60, 160)), Color::WHITE);
    }

    #[test]
    fn text_scaling_changes_only_the_text_and_lets_controls_grow_but_never_shrink() {
        let t = Theme::DARK;
        assert_eq!(t.with_text_scale(100), t);
        let big = t.with_text_scale(200);
        assert_eq!(big.text.body.line_height, t.text.body.line_height * 2);
        assert_eq!(big.text.title.line_height, t.text.title.line_height * 2);
        assert_eq!(
            big.control_height,
            t.control_height * 2,
            "a control grows with its label"
        );
        assert_eq!(
            (big.spacing, big.radii, big.colors),
            (t.spacing, t.radii, t.colors)
        );
        let small = t.with_text_scale(50);
        assert_eq!(
            small.text.body.line_height,
            t.text.body.line_height.div_ceil(2)
        );
        assert_eq!(
            small.control_height, t.control_height,
            "a touch target is not made smaller"
        );
        // Held to 50 to 400, and the two scales multiply in either order.
        assert_eq!(t.with_text_scale(1), t.with_text_scale(50));
        assert_eq!(t.with_text_scale(9000), t.with_text_scale(400));
        let both = t.with_text_scale(150).scaled(200);
        assert!(
            both.text
                .body
                .line_height
                .abs_diff(t.text.body.line_height * 3)
                <= 2,
            "rounded twice: {}",
            both.text.body.line_height
        );
        assert!(both.control_height >= t.control_height * 3);
    }

    #[test]
    fn the_paper_palette_is_ink_or_paper_after_a_threshold_and_still_readable() {
        for (name, c) in [
            ("dark", Palette::PAPER.dark),
            ("light", Palette::PAPER.light),
        ] {
            let paper = c.background;
            for (what, bg) in [("surface", c.surface), ("raised", c.surface_raised)] {
                assert_eq!(
                    bg, paper,
                    "{name}: a {what} is the paper, so a card is told apart by its edge"
                );
            }
            for (what, ink) in [
                ("text", c.text),
                ("muted", c.text_muted),
                ("disabled", c.text_disabled),
                ("border", c.border),
            ] {
                assert!(
                    contrast(ink, paper) >= 4.5,
                    "{name}: {what} {:.2}",
                    contrast(ink, paper)
                );
            }
            // After a threshold at the middle, the main action is ink and its text paper.
            assert_ne!(c.primary, paper, "{name}");
            assert!(contrast(c.on_primary, c.primary) >= 7.0, "{name}");
            assert!(contrast(c.danger, paper) >= 7.0, "{name}");
            assert!(contrast(c.text, paper) >= 7.0 && contrast(c.text_muted, paper) >= 7.0);
        }
    }

    /// Every palette in both modes, and every palette with every other's accent on it.
    fn every_palette() -> std::vec::Vec<(std::string::String, Colors)> {
        let mut out = std::vec::Vec::new();
        for p in Palette::ALL {
            for a in Accent::ALL {
                let q = p.with_accent(&a);
                out.push((std::format!("{} with {} dark", p.name, a.name), q.dark));
                out.push((std::format!("{} with {} light", p.name, a.name), q.light));
            }
        }
        out
    }

    #[test]
    fn the_main_action_stands_out_from_the_page() {
        for (name, c) in every_palette() {
            assert!(
                contrast(c.primary, c.background) >= 3.0,
                "{name}: {:.2}",
                contrast(c.primary, c.background)
            );
        }
    }

    #[test]
    fn a_choice_from_the_settings_names_a_mistake() {
        assert_eq!(Palette::choose(None, None), Ok(Palette::WASHI));
        assert_eq!(Palette::choose(Some("ocean"), None), Ok(Palette::OCEAN));
        let p = Palette::choose(Some("petrol"), Some("violet")).unwrap();
        assert_eq!(
            (p.light.background, p.light.primary),
            (
                Palette::PETROL.light.background,
                Palette::VIOLET.light.primary
            )
        );
        assert_eq!(
            Palette::choose(Some("green"), None),
            Err(ThemeError::UnknownPalette("green"))
        );
        assert_eq!(
            Palette::choose(None, Some("red")),
            Err(ThemeError::UnknownAccent("red"))
        );
        let e = std::format!("{}", ThemeError::UnknownPalette("green"));
        assert_eq!(
            e,
            "no palette 'green'; there are fusuma, forest, ocean, petrol, violet, ember, graphite, rose, amber, mint, sky, indigo, slate, crimson, lime, cyberdeck, cyberdeck-orange, cyberdeck-cyan, cyberdeck-lime, cyberdeck-magenta, cyberdeck-amber, cyberdeck-violet, washi, washi-indigo, washi-matcha, washi-kincha, washi-sakura, glass, material3"
        );
    }

    #[test]
    fn palettes_are_named_step_round_and_take_an_accent() {
        assert_eq!(Palette::default(), Palette::WASHI);
        assert_eq!(Palette::FUSUMA.colors(true), Theme::DARK.colors);
        assert_eq!(Palette::FUSUMA.colors(false), Theme::LIGHT.colors);
        assert_eq!(Palette::named("forest"), Some(&Palette::FOREST));
        assert_eq!(Palette::named("Forest"), None);
        let names: std::vec::Vec<&str> = Palette::ALL.iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            [
                "fusuma",
                "forest",
                "ocean",
                "petrol",
                "violet",
                "ember",
                "graphite",
                "rose",
                "amber",
                "mint",
                "sky",
                "indigo",
                "slate",
                "crimson",
                "lime",
                "cyberdeck",
                "cyberdeck-orange",
                "cyberdeck-cyan",
                "cyberdeck-lime",
                "cyberdeck-magenta",
                "cyberdeck-amber",
                "cyberdeck-violet",
                "washi",
                "washi-indigo",
                "washi-matcha",
                "washi-kincha",
                "washi-sakura",
                "glass",
                "material3"
            ]
        );
        let mut p = &Palette::ALL[0];
        for want in [
            "forest",
            "ocean",
            "petrol",
            "violet",
            "ember",
            "graphite",
            "rose",
            "amber",
            "mint",
            "sky",
            "indigo",
            "slate",
            "crimson",
            "lime",
            "cyberdeck",
            "cyberdeck-orange",
            "cyberdeck-cyan",
            "cyberdeck-lime",
            "cyberdeck-magenta",
            "cyberdeck-amber",
            "cyberdeck-violet",
            "washi",
            "washi-indigo",
            "washi-matcha",
            "washi-kincha",
            "washi-sakura",
            "glass",
            "material3",
            "fusuma",
        ] {
            p = p.next();
            assert_eq!(p.name, want);
        }
        // Inside a design the switcher stays in its family.
        let mut d = &Palette::WASHI;
        for want in [
            "washi-indigo",
            "washi-matcha",
            "washi-kincha",
            "washi-sakura",
            "fusuma",
            "forest",
        ] {
            d = d.next_in_design();
            assert_eq!(d.name, want);
        }
        assert_eq!(Palette::CYBERDECK_VIOLET.next_in_design().name, "cyberdeck");
        assert_eq!(Palette::WASHI.design(), Design::Fusuma);
        assert_eq!(Palette::CYBERDECK_CYAN.design(), Design::Cyberdeck);
        assert_eq!(Design::Cyberdeck.palettes().count(), 7);
        assert_eq!(Design::Fusuma.palettes().count(), 20);
        assert_eq!(
            Design::Fusuma.other().other().other().other(),
            Design::Fusuma
        );
        assert_eq!(Palette::GLASS.design(), Design::Glass);
        assert_eq!(Design::Glass.palettes().count(), 1);
        assert!(
            !Palette::GLASS.dark.surface.is_opaque(),
            "glass lets the page show through"
        );
        assert_eq!(Design::named("cyberdeck"), Some(Design::Cyberdeck));
        assert!(Design::ALL.iter().all(|d| d.palette().design() == *d));
        let own = Palette {
            name: "mine",
            ..Palette::OCEAN
        };
        assert_eq!(
            own.next().name,
            "fusuma",
            "an app's own palette steps to the first"
        );
        let green = Palette::FUSUMA.with_accent(Accent::named("forest").unwrap());
        assert_eq!(green.dark.primary, Palette::FOREST.dark.primary);
        assert_eq!(green.light.on_primary, Palette::FOREST.light.on_primary);
        assert_eq!(
            green.dark.background,
            Palette::FUSUMA.dark.background,
            "only the main action changes"
        );
        assert_eq!(
            Palette::VIOLET.with_accent(&Palette::VIOLET.accent()),
            Palette::VIOLET
        );
        let t = Theme::LIGHT.with_colors(Palette::PETROL.light);
        assert_eq!(
            (t.colors, t.control_height),
            (Palette::PETROL.light, Theme::LIGHT.control_height)
        );
        assert_eq!(
            Accent::ALL.map(|a| a.name),
            [
                "fusuma",
                "forest",
                "ocean",
                "petrol",
                "violet",
                "ember",
                "graphite",
                "rose",
                "amber",
                "mint",
                "sky",
                "indigo",
                "slate",
                "crimson",
                "lime",
                "cyberdeck",
                "cyberdeck-orange",
                "cyberdeck-cyan",
                "cyberdeck-lime",
                "cyberdeck-magenta",
                "cyberdeck-amber",
                "cyberdeck-violet",
                "washi",
                "washi-indigo",
                "washi-matcha",
                "washi-kincha",
                "washi-sakura",
                "glass"
            ]
        );
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn text_is_readable_on_every_surface_in_both_themes() {
        for (name, c) in every_palette() {
            let c = &c;
            for (what, bg) in [
                ("background", c.background),
                ("surface", c.surface),
                ("raised", c.surface_raised),
            ] {
                assert!(
                    contrast(c.text, bg) >= 7.0,
                    "{name}: text on {what}: {:.2}",
                    contrast(c.text, bg)
                );
                assert!(
                    contrast(c.text_muted, bg) >= 4.5,
                    "{name}: muted text on {what}: {:.2}",
                    contrast(c.text_muted, bg)
                );
            }
            assert!(
                contrast(c.danger, c.surface) >= 3.0,
                "{name}: danger on surface"
            );
        }
    }

    #[test]
    fn text_on_the_main_action_is_readable_in_every_state() {
        for (name, c) in every_palette() {
            let c = &c;
            for (state, bg) in [
                ("rest", c.primary),
                ("hover", c.primary_hover),
                ("active", c.primary_active),
            ] {
                assert!(
                    contrast(c.on_primary, bg) >= 4.5,
                    "{name}: on_primary on {state}: {:.2}",
                    contrast(c.on_primary, bg)
                );
            }
        }
    }

    #[test]
    fn disabled_text_is_visibly_weaker_than_body_text() {
        for (_, c) in every_palette() {
            let c = &c;
            assert!(contrast(c.text_disabled, c.surface) < contrast(c.text_muted, c.surface));
            assert_ne!(c.text_disabled, c.surface);
        }
    }

    #[test]
    fn the_touch_target_is_at_least_44_pixels_and_scales_are_ordered() {
        for t in [Theme::DARK, Theme::LIGHT] {
            assert!(t.control_height >= 44);
            assert!(
                t.spacing.xs < t.spacing.sm
                    && t.spacing.sm < t.spacing.md
                    && t.spacing.md < t.spacing.lg
            );
            assert!(t.radii.sm < t.radii.md && t.radii.md < t.radii.lg);
            assert!(
                t.text.caption.line_height < t.text.body.line_height
                    && t.text.body.line_height < t.text.title.line_height
            );
            assert!(
                t.text.icon >= t.text.body.line_height,
                "an icon is not smaller than the text beside it"
            );
            assert!(t.motion.fast_ms < t.motion.normal_ms && t.motion.normal_ms < t.motion.slow_ms);
        }
        assert_eq!(Theme::default(), Theme::DARK);
    }

    #[test]
    fn roles_resolve_to_tokens() {
        let t = Theme::DARK;
        assert_eq!(t.surface(Surface::None), None);
        assert_eq!(t.surface(Surface::Surface), Some(t.colors.surface));
        assert_eq!(t.radius(Round::None), 0);
        assert_eq!(t.radius(Round::Large), t.radii.lg);
        assert_eq!(t.text_style(TextRole::Title).size, t.text.title.line_height);
        assert_eq!(t.text_style(TextRole::Caption).color, t.colors.text_muted);
        assert_eq!(t.text_style(TextRole::Body).color, t.colors.text);
    }

    #[test]
    fn regression_tonal_button_ink_reads_in_every_registered_palette_and_state() {
        for palette in Palette::ALL {
            for colors in [palette.dark, palette.light] {
                for base in [Theme::DARK, Theme::FUSUMA, Theme::CYBERDECK, Theme::GLASS] {
                    let theme = base.with_colors(colors);
                    for (state, mix_amount) in [
                        (ButtonState::Idle, 200),
                        (ButtonState::Hovered, 300),
                        (ButtonState::Pressed, 400),
                    ] {
                        let look = theme.button(ButtonVariant::Tonal, state);
                        assert_eq!(
                            look.background,
                            mix(colors.surface, colors.primary, mix_amount)
                        );
                        assert_eq!(look.text, colors.text);
                        assert!(
                            contrast(look.text, look.background) >= 4.5,
                            "{} {state:?}: {:.2}",
                            palette.name,
                            contrast(look.text, look.background)
                        );
                    }
                    let rest = theme.button(ButtonVariant::Tonal, ButtonState::Idle);
                    let hover = theme.button(ButtonVariant::Tonal, ButtonState::Hovered);
                    for blend in (0..=1000).step_by(10) {
                        let ink = mix(rest.text, hover.text, blend);
                        let fill = mix(rest.background, hover.background, blend);
                        assert!(
                            contrast(ink, fill) >= 4.5,
                            "{} hover blend {blend}: {:.2}",
                            palette.name,
                            contrast(ink, fill)
                        );
                    }
                    let disabled = theme.button(ButtonVariant::Tonal, ButtonState::Disabled);
                    assert_eq!(
                        (disabled.text, disabled.background),
                        (colors.text_disabled, colors.surface)
                    );
                }
            }
        }
    }

    #[test]
    fn button_looks_follow_state_and_variant() {
        let t = Theme::DARK;
        let p = |s| t.button(ButtonVariant::Primary, s);
        assert_eq!(p(ButtonState::Idle).background, t.colors.primary);
        assert_eq!(p(ButtonState::Hovered).background, t.colors.primary_hover);
        assert_eq!(p(ButtonState::Pressed).background, t.colors.primary_active);
        assert_eq!(p(ButtonState::Idle).border, None);
        let s = |st| t.button(ButtonVariant::Secondary, st);
        assert_eq!(s(ButtonState::Idle).background, t.colors.surface_raised);
        assert_eq!(s(ButtonState::Pressed).background, t.colors.surface);
        assert_eq!(s(ButtonState::Hovered).border, Some(t.colors.border_strong));
        for variant in [ButtonVariant::Primary, ButtonVariant::Secondary] {
            let d = t.button(variant, ButtonState::Disabled);
            assert_eq!(
                (d.text, d.background),
                (t.colors.text_disabled, t.colors.surface),
                "disabled looks the same for every variant"
            );
        }
    }

    #[test]
    fn scaling_multiplies_lengths_keeps_colours_and_never_loses_an_outline() {
        let base = Theme::DARK;
        assert_eq!(base.scaled(100), base);
        let big = base.scaled(200);
        assert_eq!(big.control_height, base.control_height * 2);
        assert_eq!(big.spacing.md, base.spacing.md * 2);
        assert_eq!(big.text.body.line_height, base.text.body.line_height * 2);
        assert_eq!(big.border_width, 2);
        assert_eq!((big.colors, big.motion), (base.colors, base.motion));
        let small = base.scaled(50);
        assert_eq!(small.border_width, 1, "a 1 px outline stays visible");
        assert!(small.spacing.xs >= 1 && small.text.caption.line_height >= 1);
        assert_eq!(base.scaled(150).control_height, 66);
    }

    #[test]
    fn scaling_is_held_to_a_sane_range_and_does_not_overflow() {
        let base = Theme::DARK;
        assert_eq!(base.scaled(0), base.scaled(50));
        assert_eq!(base.scaled(u32::MAX), base.scaled(800));
        let mut huge = base;
        huge.control_height = u32::MAX;
        assert_eq!(huge.scaled(800).control_height, u32::MAX);
        assert!(base.scaled(125).radii.sm <= base.scaled(125).radii.md);
    }

    #[test]
    fn default_typography_is_the_generated_fusuma_design() {
        let named = Theme::FUSUMA;
        assert_eq!(
            (
                named.text.caption.line_height,
                named.text.body.line_height,
                named.text.title.line_height,
                named.text.icon
            ),
            (12, 15, 20, 20)
        );
        assert_eq!(named.fonts.title, Font::SansBold);
        assert_eq!(named.text.caption, RoleMetrics::new(10, 12, 0));
        assert_eq!(named.text.body, RoleMetrics::new(12, 15, 0));
        assert_eq!(named.text.title, RoleMetrics::new(17, 20, 0));
        assert_eq!(Fonts::DEFAULT, named.fonts);
        for theme in [Theme::default(), Theme::DARK, Theme::LIGHT] {
            assert_eq!(theme.text, named.text);
            assert_eq!(theme.fonts, named.fonts);
            for role in [
                TextRole::Caption,
                TextRole::Body,
                TextRole::Title,
                TextRole::Code,
                TextRole::Icon,
            ] {
                let a = theme.text_style(role);
                let b = named.text_style(role);
                assert_eq!((a.font, a.size), (b.font, b.size));
                let a = theme.scaled(150).text_style(role);
                let b = named.scaled(150).text_style(role);
                assert_eq!((a.font, a.size), (b.font, b.size));
            }
        }
        // A cell theme remains a distinct fixed-size bitmap design.
        assert_eq!(Theme::CELLS.text.caption.line_height, 1);
        assert_eq!(Theme::CELLS.fonts.title, Font::Bitmap);
    }

    #[test]
    fn role_metrics_drive_styles_and_scale_all_three_dimensions() {
        let mut theme = Theme::FUSUMA;
        theme.text.body = RoleMetrics::new(12, 19, 32);
        for role in [TextRole::Body, TextRole::Code] {
            let style = theme.text_style(role);
            assert_eq!(
                (style.size, style.font_size, style.tracking_64),
                (19, Some(12), 32)
            );
            let scaled = theme.scaled(200).text_style(role);
            assert_eq!(
                (scaled.size, scaled.font_size, scaled.tracking_64),
                (38, Some(24), 64)
            );
            let scaled = theme.with_text_scale(200).text_style(role);
            assert_eq!(
                (scaled.size, scaled.font_size, scaled.tracking_64),
                (38, Some(24), 64)
            );
        }
        let icon = theme.text_style(TextRole::Icon);
        assert_eq!(
            (icon.size, icon.font_size, icon.tracking_64),
            (theme.text.icon, None, 0)
        );
        theme.text.body = RoleMetrics::new(u32::MAX, u32::MAX, u16::MAX);
        assert_eq!(theme.scaled(800).text.body, theme.text.body);
        assert_eq!(
            RoleMetrics::new(1, 1, 0).scaled(50),
            RoleMetrics::new(1, 1, 0)
        );
    }

    #[test]
    fn each_text_role_has_its_font_and_scaling_keeps_the_fonts() {
        use fusuma_render::Font;
        let th = Theme::DARK;
        assert_eq!(th.text_style(TextRole::Title).font, Font::SansBold);
        assert_eq!(th.text_style(TextRole::Body).font, Font::Sans);
        assert_eq!(th.text_style(TextRole::Caption).font, Font::Sans);
        assert_eq!(th.text_style(TextRole::Code).font, Font::Mono);
        assert_eq!(th.text_style(TextRole::Code).size, th.text.body.line_height);
        assert_eq!(
            th.scaled(200).fonts,
            th.fonts,
            "scaling changes lengths, not fonts"
        );
        assert_eq!(Theme::LIGHT.fonts, Fonts::DEFAULT);
        let mut mono_body = th;
        mono_body.fonts.body = Font::Mono;
        assert_eq!(
            mono_body.text_style(TextRole::Body).font,
            Font::Mono,
            "a theme can pick any font"
        );
    }
}

#[cfg(test)]
mod hook_tests {
    use fusuma_render::{Color, Point, Probe, Rect, Renderer};
    use sumie::Rgba;

    use super::*;
    use crate::event::Pointer;
    use crate::tree::{CrossAlign, Style, Tree};

    const PINK: Color = Color::rgb(250, 40, 160);
    const LIME: Color = Color::rgb(160, 250, 40);
    const TEAL: Color = Color::rgb(30, 200, 210);
    const GOLD: Color = Color::rgb(240, 190, 20);

    fn button(_: &Theme, _: Class, v: ButtonVariant, s: ButtonState) -> ButtonStyle {
        ButtonStyle {
            background: match (v, s) {
                (_, ButtonState::Pressed) => LIME,
                (ButtonVariant::Primary, _) => PINK,
                _ => TEAL,
            },
            border: None,
            text: Color::WHITE,
            radius: 3,
        }
    }

    fn item(t: &Theme, _: Class, s: ButtonState, selected: bool) -> ItemStyle {
        ItemStyle {
            fill: if selected { Some(GOLD) } else { None },
            text: if s == ButtonState::Disabled {
                t.colors.text_disabled
            } else {
                Color::BLACK
            },
            radius: 0,
        }
    }

    fn tab(_: &Theme, _: Class, _: ButtonState, selected: bool) -> TabStyle {
        TabStyle {
            fill: None,
            text: Color::WHITE,
            indicator: selected.then_some(LIME),
            radius: 0,
        }
    }

    fn panel(t: &Theme, _: Class, kind: PanelKind) -> PanelStyle {
        PanelStyle {
            fill: GOLD,
            border: None,
            text: Color::BLACK,
            radius: t.radii.sm,
            shadow: None,
        }
        .tap(kind)
    }

    trait Tap: Sized {
        fn tap(self, _: PanelKind) -> Self {
            self
        }
    }
    impl Tap for PanelStyle {}

    fn surface(_: &Theme, _: Class, s: Surface) -> Option<Color> {
        match s {
            Surface::None => None,
            _ => Some(PINK),
        }
    }

    fn hooked() -> Theme {
        let mut t = crate::theme::BITMAP_TEST;
        t.hooks = Hooks {
            button: Some(button),
            surface: Some(surface),
            item: Some(item),
            tab: Some(tab),
            panel: Some(panel),
            field_border: None,
        };
        t
    }

    fn screen() -> Rgba {
        sumie::new(220, 260).unwrap()
    }

    #[test]
    fn without_hooks_the_defaults_are_the_tokens_and_a_hook_set_compares_by_its_functions() {
        let plain = crate::theme::BITMAP_TEST;
        assert_eq!(plain.hooks, Hooks::NONE);
        assert_eq!(
            plain.button(ButtonVariant::Primary, ButtonState::Idle),
            plain.default_button(ButtonVariant::Primary, ButtonState::Idle)
        );
        assert_eq!(
            plain.surface(Surface::Raised),
            plain.default_surface(Surface::Raised)
        );
        assert_eq!(
            plain.panel(PanelKind::Toast).fill,
            plain.colors.text,
            "the reverse of the page"
        );
        assert_ne!(hooked(), plain);
        assert_eq!(hooked(), hooked());
        // The theme keeps its hooks through the changes an app makes to it.
        assert_eq!(hooked().scaled(200).hooks, hooked().hooks);
        assert_eq!(
            hooked().with_motion(MotionBudget::Off).hooks,
            hooked().hooks
        );
        let big = hooked().scaled(200);
        assert_eq!(
            big.panel(PanelKind::Menu).radius,
            big.radii.sm,
            "a hook sees the scaled tokens"
        );
    }

    #[test]
    fn a_hook_replaces_how_each_kind_of_widget_is_drawn_in_every_state() {
        let t = hooked();
        let mut tree = Tree::<24>::new();
        let root = tree
            .column(
                None,
                Style::new()
                    .gap(6)
                    .padding(6)
                    .align(CrossAlign::Start)
                    .background(Surface::Surface),
            )
            .unwrap();
        let primary = tree
            .button(Some(root), "Go", ButtonVariant::Primary)
            .unwrap();
        let secondary = tree
            .button(Some(root), "No", ButtonVariant::Secondary)
            .unwrap();
        let row = tree.list_item(Some(root), "Chosen", true).unwrap();
        let plain_row = tree.list_item(Some(root), "Other", false).unwrap();
        let bar = tree.tab_bar(Some(root), Style::new()).unwrap();
        let on = tree.tab(Some(bar), None, "A", true).unwrap();
        let off = tree.tab(Some(bar), None, "B", false).unwrap();
        let dialog = tree.dialog(Some(root), Style::new().padding(10)).unwrap();
        tree.label(Some(dialog), "Hello", crate::theme::TextRole::Body)
            .unwrap();
        let toast = tree.toast(Some(root)).unwrap();
        let mut s = screen();
        let b = Rect::new(0, 0, 220, 260);
        tree.update(&s, &t, b);
        s.clear(t.colors.background).unwrap();
        tree.paint(&mut s, &t).unwrap();
        let at = |tree: &Tree<24>, id, dx: i32, dy: i32| {
            let r = tree.rect(id).unwrap();
            Point::new(r.x + dx, r.y + dy)
        };
        // The page itself: the container's surface comes from the hook.
        assert_eq!(s.pixel(2, 2), Some(PINK), "a container");
        let p = at(&tree, primary, 4, 4);
        assert_eq!(s.pixel(p.x, p.y), Some(PINK));
        let p = at(&tree, secondary, 4, 4);
        assert_eq!(s.pixel(p.x, p.y), Some(TEAL), "the other variant");
        let p = at(&tree, row, 3, 3);
        assert_eq!(s.pixel(p.x, p.y), Some(GOLD), "the chosen row");
        let p = at(&tree, plain_row, 3, 3);
        assert_eq!(
            s.pixel(p.x, p.y),
            Some(PINK),
            "an unchosen row has no fill: the container shows"
        );
        let (ron, roff) = (tree.rect(on).unwrap(), tree.rect(off).unwrap());
        assert_eq!(
            s.pixel(ron.x + (ron.w / 2) as i32, ron.bottom() - 1),
            Some(LIME),
            "the chosen tab's bar"
        );
        assert_eq!(
            s.pixel(roff.x + (roff.w / 2) as i32, roff.bottom() - 1),
            Some(PINK),
            "none under the other"
        );
        // A press shows the hook's pressed look.
        let c = at(&tree, primary, 4, 4);
        tree.pointer(Pointer::Down(c));
        tree.update(&s, &t, b);
        s.clear(t.colors.background).unwrap();
        tree.paint(&mut s, &t).unwrap();
        assert_eq!(s.pixel(c.x, c.y), Some(LIME), "pressed");
        tree.pointer(Pointer::Up(Point::new(0, 250)));
        tree.pointer(Pointer::Leave);
        // The panels: a dialog and a toast, from the panel hook.
        tree.open_dialog(dialog);
        tree.show_toast(toast, "Saved", 1000);
        tree.advance(&t, 500);
        tree.update(&s, &t, b);
        s.clear(t.colors.background).unwrap();
        tree.paint(&mut s, &t).unwrap();
        let d = tree.rect(dialog).unwrap();
        assert_eq!(
            s.pixel(d.x + (d.w / 2) as i32, d.y + 4),
            Some(GOLD),
            "the dialog panel"
        );
        assert_ne!(
            s.pixel(d.x, d.y + (d.h / 2) as i32),
            Some(t.colors.border_strong),
            "and it has no outline"
        );
        let r = tree.rect(toast).unwrap();
        assert_eq!(
            s.pixel(r.x + (r.w / 2) as i32, r.y + 2),
            Some(GOLD),
            "the toast panel"
        );
    }

    const DANGER: Class = 1;

    fn classed_button(t: &Theme, class: Class, v: ButtonVariant, s: ButtonState) -> ButtonStyle {
        let mut look = t.default_button(v, s);
        if class == DANGER {
            look.background = t.colors.danger;
            look.text = Color::WHITE;
        }
        look
    }

    fn classed_surface(t: &Theme, class: Class, s: Surface) -> Option<Color> {
        match (class, s) {
            (DANGER, Surface::Raised) => Some(Color::rgb(90, 20, 20)),
            _ => t.default_surface(s),
        }
    }

    /// A design system maps a class to a look: a widget in class 1 is a danger button, one in class 0 is as before, and a
    /// hook that ignores the class does what it always did.
    #[test]
    fn a_class_restyles_the_widgets_that_carry_it_and_no_others() {
        let mut t = crate::theme::BITMAP_TEST;
        t.hooks = Hooks {
            button: Some(classed_button),
            surface: Some(classed_surface),
            ..Hooks::NONE
        };
        let mut tree = Tree::<8>::new();
        let root = tree
            .column(
                None,
                Style::new().padding(10).gap(6).align(CrossAlign::Start),
            )
            .unwrap();
        let plain = tree
            .button(Some(root), "Plain", ButtonVariant::Secondary)
            .unwrap();
        let danger = tree
            .button(Some(root), "Delete", ButtonVariant::Secondary)
            .unwrap();
        let panel = tree
            .column(
                Some(root),
                Style::new().padding(8).background(Surface::Raised),
            )
            .unwrap();
        tree.label(Some(panel), "in a danger panel", TextRole::Body)
            .unwrap();
        tree.set_class(danger, DANGER);
        tree.set_class(panel, DANGER);
        assert_eq!((tree.class_of(plain), tree.class_of(danger)), (0, DANGER));
        let mut s = sumie::new(200, 160).unwrap();
        tree.update(&s, &t, Rect::new(0, 0, 200, 160));
        s.clear(t.colors.background).unwrap();
        tree.paint(&mut s, &t).unwrap();
        let (a, b, p) = (
            tree.rect(plain).unwrap(),
            tree.rect(danger).unwrap(),
            tree.rect(panel).unwrap(),
        );
        let secondary = t
            .default_button(ButtonVariant::Secondary, ButtonState::Idle)
            .background;
        assert_eq!(
            s.pixel(a.x + (a.w / 2) as i32, a.y + (a.h / 2) as i32 - 6),
            Some(secondary),
            "no class: the default look"
        );
        assert_eq!(
            s.pixel(b.x + (b.w / 2) as i32, b.y + (b.h / 2) as i32 - 6),
            Some(t.colors.danger),
            "class 1: the danger look"
        );
        assert_eq!(
            s.pixel(p.x + 2, p.y + 4),
            Some(Color::rgb(90, 20, 20)),
            "a container too"
        );
        // Back to class 0: the default look returns, and it asks for a repaint.
        let _ = tree.take_damage();
        tree.set_class(danger, 0);
        assert!(tree.take_damage().is_some() || tree.needs_frame());
        tree.update(&s, &t, Rect::new(0, 0, 200, 160));
        s.clear(t.colors.background).unwrap();
        tree.paint(&mut s, &t).unwrap();
        assert_eq!(
            s.pixel(b.x + (b.w / 2) as i32, b.y + (b.h / 2) as i32 - 6),
            Some(secondary)
        );
        // A stale handle has class 0 and cannot be given one.
        tree.remove(danger);
        tree.set_class(danger, 3);
        assert_eq!(tree.class_of(danger), 0);
    }
}
