//! A showcase of the Fusuma components: one small app that uses every widget there is.
//!
//! It is the same program everywhere, written the Elm way: [`Model`] is everything it knows, [`Msg`] everything that can
//! happen, [`Model::update`] the one place the state changes, and the screen a function of the state and the display
//! ([`Demo`]). A [`fusuma::Runner`] owns the tree and does the rest; [`Showcase`] wraps it for a host (a test, a window, a
//! board), which feeds in [`Pointer`] and [`Key`] events and the passing of time and calls [`Showcase::frame`] to have
//! what changed drawn on any [`Renderer`]. `no_std`, no allocator.
#![no_std]

#[cfg(all(feature = "q2-label-probe", not(test)))]
extern crate std;

#[cfg(feature = "charts")]
mod charts;
mod code;
mod effects;
mod motion;
mod pages;
#[cfg(feature = "code")]
mod snippets;
#[cfg(feature = "vector")]
mod vector;

use core::fmt::{self, Write};

use fusuma::render::{Rect, Renderer};
use fusuma::{
    App, Children, CrossAlign, Design, Either, Either3, Env, Id, Key, Length, NodeId, Palette,
    Pointer, Program, Round, Runner, Style, Sub, Surface, Task, Theme, Tree, View, bottom_sheet,
    button, column, dialog, item, lazy, menu, named, nav_row, row, scroll, section, spacer, styled,
    text, text_field, widget,
};
use pages::wid;

/// Nodes the tree can hold: the Pickers page, the busiest, with the sidebar of rows, uses about 400 with its closed overlays,
/// and about 40 more with its code open (a build with the `code` feature has room for that).
pub const NODES: usize = if cfg!(feature = "code") { 640 } else { 512 };

/// How long the progress bar takes to fill, in milliseconds.
const FILL_MS: u32 = 8000;

/// The theme the showcase uses: `palette`'s dark or light colours, sized for a 7" 1024 x 600 touch screen (bigger
/// controls and spacing than the phone-sized defaults).
#[must_use]
pub const fn theme(dark: bool, palette: &Palette) -> Theme {
    // Each design brings its own shapes, fonts and decoration: only the sizes are made for the big touch screen.
    match palette.design() {
        Design::Cyberdeck => Theme {
            spacing: fusuma::Spacing {
                xs: 4,
                sm: 8,
                md: 14,
                lg: 24,
            },
            text: fusuma::TextSizes {
                caption: fusuma::RoleMetrics::new(12, 14, 0),
                body: fusuma::RoleMetrics::new(15, 18, 0),
                title: fusuma::RoleMetrics::new(21, 26, 0),
                icon: 24,
            },
            control_height: 56,
            indicator: 24,
            track_height: 6,
            colors: palette.colors(dark),
            ..Theme::CYBERDECK
        },
        Design::Fusuma => Theme {
            colors: palette.colors(dark),
            ..Theme::FUSUMA
        },
        Design::Material3 => Theme {
            colors: palette.colors(dark),
            ..Theme::MATERIAL3
        },
        Design::Glass => Theme {
            text: fusuma::TextSizes {
                caption: fusuma::RoleMetrics::new(12, 15, 0),
                body: fusuma::RoleMetrics::new(17, 20, 0),
                title: fusuma::RoleMetrics::new(25, 30, 0),
                icon: 24,
            },
            control_height: 56,
            indicator: 26,
            track_height: 10,
            colors: palette.colors(dark),
            ..Theme::GLASS
        },
    }
}

/// `v` pixels at the display scale `percent`.
const fn scaled(v: u32, percent: u32) -> u32 {
    let r = v as u64 * percent as u64 / 100;
    if r > u32::MAX as u64 {
        u32::MAX
    } else {
        r as u32
    }
}

pub use fusuma::{Class, PHONE_BELOW, TABLET_BELOW, WATCH_BELOW};

/// How many logical pixels a column of a text UI counts for, when it picks a layout by width.
const CELL_PX: u32 = 9;

/// The text of the palette button: the palette's name.
fn palette_button_text(palette: &Palette) -> &'static str {
    match palette.name {
        "fusuma" => "Fusuma Blue",
        "forest" => "Forest",
        "ocean" => "Ocean",
        "petrol" => "Petrol",
        "violet" => "Violet",
        "ember" => "Ember",
        "graphite" => "Graphite",
        "rose" => "Rose",
        "amber" => "Amber",
        "mint" => "Mint",
        "sky" => "Sky",
        "indigo" => "Indigo",
        "slate" => "Slate",
        "crimson" => "Crimson",
        "lime" => "Lime",
        "cyberdeck" => "Cyberdeck",
        "cyberdeck-orange" => "Cyberdeck Orange",
        "cyberdeck-cyan" => "Cyberdeck Cyan",
        "cyberdeck-lime" => "Cyberdeck Lime",
        "cyberdeck-magenta" => "Cyberdeck Magenta",
        "cyberdeck-amber" => "Cyberdeck Amber",
        "cyberdeck-violet" => "Cyberdeck Violet",
        "washi" => "Washi",
        "washi-indigo" => "Washi Indigo",
        "washi-matcha" => "Washi Matcha",
        "washi-kincha" => "Washi Kincha",
        "washi-sakura" => "Washi Sakura",
        "glass" => "Glass",
        "material3" => "Material 3",
        _ => "Colours",
    }
}

/// Which look the app has: what the platform says, or one the person chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Dark or light as the platform says (the one the app starts in).
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl Mode {
    /// The three, in the order of the dropdown.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// The name in the dropdown.
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    /// The word a host keeps between runs (`system`, `light`, `dark`).
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// The mode a kept word names; `None` for anything else (a stale or edited value is ignored).
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }
}

/// The text of the theme dropdown's button: the palette and the mode that are on (a watch has the palette's short
/// name, as in the dropdown, because its header has less room).
fn theme_button_text(palette: &Palette, mode: Mode, watch: bool) -> Buf {
    let mut b = Buf::new();
    let mode = mode.name();
    if watch {
        let at = Palette::ALL.iter().position(|p| p.name == palette.name);
        let _ = write!(
            b,
            "{} \u{b7} {mode}",
            at.map_or("Colours", |i| PALETTE_NAMES[i])
        );
    } else {
        let _ = write!(b, "{} \u{b7} {mode}", palette_button_text(palette));
    }
    b
}

/// The name of a palette's row in the palette dropdown, in [`Palette::ALL`]'s order: short, because the design is
/// named by the group the row is in.
/// The most palettes one design has (the rows a watch's dropdown makes room for after the two designs).
const MAX_PALETTES: usize = 20;

const PALETTE_NAMES: [&str; 29] = [
    "Blue",
    "Forest",
    "Ocean",
    "Petrol",
    "Violet",
    "Ember",
    "Graphite",
    "Rose",
    "Amber",
    "Mint",
    "Sky",
    "Indigo",
    "Slate",
    "Crimson",
    "Lime",
    "Vermilion",
    "Orange",
    "Cyan",
    "Lime",
    "Magenta",
    "Amber",
    "Violet",
    "Washi",
    "Indigo",
    "Matcha",
    "Kincha",
    "Sakura",
    "Glass",
    "Material 3",
];

/// The rows of a design's palettes in the dropdown, as indexes into [`Palette::ALL`]: the fusuma design starts with its
/// own washi family.
fn palette_order(design: Design) -> impl Iterator<Item = usize> {
    let washi = |p: &Palette| p.name.starts_with("washi");
    let first = Palette::ALL
        .iter()
        .enumerate()
        .filter(move |(_, p)| design == Design::Fusuma && washi(p))
        .map(|(i, _)| i);
    let rest = Palette::ALL
        .iter()
        .enumerate()
        .filter(move |(_, p)| p.design() == design && !(design == Design::Fusuma && washi(p)))
        .map(|(i, _)| i);
    first.chain(rest)
}

/// The pages in the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// The landing page: what Fusuma is, in numbers, and a card for each section.
    Home,
    /// The colours, corners and type every widget is made from.
    Foundations,
    /// Buttons of both looks, enabled and disabled.
    Buttons,
    /// Checkboxes and radio buttons.
    Selection,
    /// A scrolling list to choose from.
    List,
    /// A progress bar that runs.
    Progress,
    /// A switch and a slider.
    Controls,
    /// A text field.
    Text,
    /// The corners of every box: round, cut or scooped, which of them, how big.
    Shape,
    /// How high a box sits and how the theme draws it.
    Elevation,
    /// The bundled fonts.
    Typography,
    /// Every Lucide icon, found by name.
    Icons,
    /// Tabs, a menu, a toast and gestures.
    Navigation,
    /// Wrapped text in a scrolling view.
    Reading,
    /// Alerts, tags, a segmented control, chips, breadcrumbs, pagination, steps, a stat card, a snackbar.
    Components,
    /// Charts, a table, a timeline, a carousel, a rating, a spinner and key caps.
    Data,
    /// A calendar, a time picker, a select, a tree, a fold and a split view.
    Pickers,
    /// Top bar, toolbar, navigation bar and rail, form field, toggle, chip and button groups, split button, floating action
    /// button, search bar and avatar group.
    Bars,
    /// Cards, badges, an avatar, a stepper and progress put together: what a screen made from the widgets looks like.
    Overview,
    /// Gradients, a dashed stroke and a shader that moves.
    Effects,
    /// A picture filled and placed in a box.
    Images,
    /// A Lottie animation that plays with the clock and SVG pictures (the `vector` feature).
    Vector,
    /// Line, area, bars, stacked bars, donut, gauge, scatter, heat map and sparkline (the `charts` feature).
    Charts,
    /// A calendar and a time picker, with the date and time they hold.
    DateTime,
    /// A box that suggests, tasks to drag between lanes, tiled panes, a layout by name, a panel that slides and a long list.
    Interaction,
    /// 2 000 rows from a pool, and a request answered later.
    LongList,
    /// Easings and springs as graphs with a dot that runs on them.
    Motion,
    /// A small control panel for a room: tabs, a reading, a list and tags.
    Climate,
    /// Empty states, loading skeletons, a dismissible alert, a sheet, a hover card, a rail, a sideways scroll and a vertical split.
    Patterns,
    /// A grid of tiles with pixel art and page dots.
    AgentGrid,
    /// One session in detail: a segmented level, numbers and buttons.
    AgentDetail,
    /// The same session on a watch.
    AgentWatch,
}

impl Page {
    /// How many pages there are: the Vector page needs the `vector` feature and the Charts page the `charts` feature.
    pub const COUNT: usize = 30
        + if cfg!(feature = "vector") { 1 } else { 0 }
        + if cfg!(feature = "charts") { 1 } else { 0 };

    /// Every page, in sidebar order.
    pub const ALL: [Self; Self::COUNT] = {
        let base = [
            Self::Home,
            Self::Foundations,
            Self::Typography,
            Self::Icons,
            Self::Shape,
            Self::Elevation,
            Self::Motion,
            Self::Effects,
            Self::Buttons,
            Self::List,
            Self::Reading,
            Self::Images,
            Self::Data,
            Self::LongList,
            Self::Navigation,
            Self::Bars,
            Self::Components,
            Self::Patterns,
            Self::Selection,
            Self::Controls,
            Self::Text,
            Self::DateTime,
            Self::Interaction,
            Self::Pickers,
            Self::Progress,
            Self::Overview,
            Self::Climate,
            Self::AgentGrid,
            Self::AgentDetail,
            Self::AgentWatch,
        ];
        let mut all = [Self::Home; Self::COUNT];
        let (mut i, mut j) = (0, 0);
        while i < base.len() {
            all[j] = base[i];
            j += 1;
            if cfg!(feature = "vector") && matches!(base[i], Self::Images) {
                all[j] = Self::Vector;
                j += 1;
            }
            if cfg!(feature = "charts") && matches!(base[i], Self::LongList) {
                all[j] = Self::Charts;
                j += 1;
            }
            i += 1;
        }
        all
    };

    /// The sections of the sidebar, in order.
    pub const SECTIONS: [&'static str; 9] = [
        "Foundations",
        "Effects",
        "Actions",
        "Data display",
        "Charts",
        "Navigation",
        "Inputs",
        "Loading",
        "Examples",
    ];
    /// The groups under Foundations, in order.
    pub const GROUPS: [&'static str; 3] = ["Tokens", "Shape", "Motion"];

    /// The parts of the page, the titles of its cards: what the jump rows under it in the sidebar scroll to.
    #[must_use]
    pub const fn parts(self) -> &'static [&'static str] {
        match self {
            Self::Foundations => &[
                "Colour",
                "Corners",
                "Spacing",
                "Screen edges",
                "Type",
                "Icons",
            ],
            Self::Shape => &["Corners", "Sizes", "On widgets"],
            Self::Elevation => &["Style", "On components"],
            Self::Components => &["Who and what", "Messages", "Choose", "Where you are"],
            Self::Data => &["Charts", "Table", "Timeline", "More"],
            Self::Effects => &["Gradients", "Strokes", "Frosted glass", "Light that moves"],
            Self::Images => &["Fit", "Anchor (the part that shows)"],
            Self::Pickers => &[
                "Select",
                "Tree",
                "Accordion",
                "Split view",
                "Tags",
                "One-time code",
                "Range",
                "Drop zone",
                "Overlays",
                "Markdown",
            ],
            Self::Interaction => &[
                "Combobox: a field that suggests",
                "Draggable and drop target: move a task",
                "Tiling: panes with bars to drag",
                "Grid areas: a layout by name",
            ],
            Self::DateTime => &["Date", "Time"],
            Self::Patterns => &[
                "Messages and cards",
                "Rail and a row that scrolls",
                "A split and aligned columns",
            ],
            Self::Bars => &[
                "Top bar and tools",
                "Fields",
                "Choose and act",
                "Bottom bar",
            ],
            Self::Typography => &["Title", "Body", "Caption", "Code"],
            _ => &[],
        }
    }

    /// The place of the page's section in [`Self::SECTIONS`].
    #[must_use]
    pub fn section_no(self) -> u8 {
        Self::SECTIONS
            .iter()
            .position(|s| *s == self.section())
            .unwrap_or(0) as u8
    }

    /// The place of the page's group in [`Self::GROUPS`], if it has one.
    #[must_use]
    pub fn group_no(self) -> Option<u8> {
        Self::GROUPS
            .iter()
            .position(|g| *g == self.group())
            .map(|n| n as u8)
    }

    /// The group under a section in the sidebar (Foundations has three), or "".
    #[must_use]
    pub const fn group(self) -> &'static str {
        match self {
            Self::Foundations | Self::Typography | Self::Icons => "Tokens",
            Self::Shape | Self::Elevation => "Shape",
            Self::Motion => "Motion",
            _ => "",
        }
    }

    /// The section of the sidebar the page is under, named as in the Dodai showcase.
    #[must_use]
    pub const fn section(self) -> &'static str {
        match self {
            Self::Home => "All",
            Self::Foundations | Self::Typography | Self::Icons => "Foundations",
            Self::Shape | Self::Elevation => "Foundations",
            Self::Motion => "Foundations",
            Self::Effects => "Effects",
            Self::Buttons => "Actions",
            Self::List
            | Self::Reading
            | Self::Images
            | Self::Vector
            | Self::Data
            | Self::LongList => "Data display",
            Self::Charts => "Charts",
            Self::Navigation | Self::Bars | Self::Components | Self::Patterns => "Navigation",
            Self::Selection
            | Self::Controls
            | Self::Text
            | Self::DateTime
            | Self::Interaction
            | Self::Pickers => "Inputs",
            Self::Progress => "Loading",
            Self::Overview
            | Self::Climate
            | Self::AgentGrid
            | Self::AgentDetail
            | Self::AgentWatch => "Examples",
        }
    }

    /// The name in the sidebar.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Home => "All",
            Self::Foundations => "Foundations",
            Self::Overview => "Account",
            Self::Climate => "Climate",
            Self::AgentGrid => "Agent grid",
            Self::AgentDetail => "Agent detail",
            Self::AgentWatch => "Agent watch",
            Self::Buttons => "Buttons",
            Self::Selection => "Selection",
            Self::List => "List",
            Self::Progress => "Progress",
            Self::Controls => "Controls",
            Self::Text => "Text",
            Self::Shape => "Shape",
            Self::Elevation => "Elevation",
            Self::Typography => "Typography",
            Self::Icons => "Icons",
            Self::Navigation => "Navigation",
            Self::Reading => "Reading",
            Self::Components => "Components",
            Self::Data => "Data",
            Self::Effects => "Effects",
            Self::Motion => "Motion",
            Self::Images => "Images",
            Self::Vector => "Vector",
            Self::Charts => "Charts",
            Self::DateTime => "Date and time",
            Self::Interaction => "Interaction",
            Self::LongList => "Long list",
            Self::Pickers => "Pickers",
            Self::Bars => "Bars",
            Self::Patterns => "Patterns",
        }
    }
}

/// A fixed-size text buffer to format numbers into without an allocator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Buf {
    bytes: [u8; 40],
    len: usize,
}

impl Buf {
    const fn new() -> Self {
        Self {
            bytes: [0; 40],
            len: 0,
        }
    }

    fn fmt(args: fmt::Arguments<'_>) -> Self {
        let mut b = Self::new();
        let _ = b.write_fmt(args);
        b
    }

    fn of(text: &str) -> Self {
        let mut b = Self::new();
        let _ = b.write_str(text);
        b
    }

    fn text(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

impl Write for Buf {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        if end > self.bytes.len() {
            return Err(fmt::Error);
        }
        self.bytes[self.len..end].copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

/// How many widgets of the screen can answer at once: the busiest page has about 160, and the sidebar, the theme
/// dropdown and the dialog about 60 more.
pub const HANDLERS: usize = 256;

/// What the pages and the screen around them send: the app's one kind of message.
pub use pages::PageMsg as Msg;

/// Everything the app knows. It changes in one place, [`Model::update`]; the screen is made from it by `screen`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// The page on show.
    pub page: Page,
    /// The sidebar rows folded shut: bit `n` of a section (see `Page::SECTIONS`), bit `9 + n` of a group (`Page::GROUPS`).
    pub fold: u16,
    /// The sidebar: open, or down to a rail of icons, on a spring, and pulled by its bar.
    pub nav: fusuma::NavPane,
    /// Whether the sidebar is a drawer pulled from the edge (a phone), shut until asked for.
    pub push: bool,
    /// The landing page's preferences: whether things move, how fast (an index of `pages::SPEEDS`), the direction, the patterns.
    pub animate: bool,
    /// The speed of the animations: an index of `pages::SPEEDS`.
    pub speed: u8,
    /// Whether the layout runs right to left.
    pub rtl: bool,
    /// Whether the patterns (hatch, dots) are the design's own (0), off (1) or on (2).
    pub patterns: u8,
    /// What the sidebar's filter box says: only the pages with it in their name, section or group are listed.
    pub side_filter: fusuma::InputText,
    /// Watch only: a page is open (otherwise the tile grid shows).
    pub open: bool,
    /// Dark or light, as the mode and the platform make it.
    pub dark: bool,
    /// Whether the dark look comes from the platform, or from the person.
    pub mode: Mode,
    /// What the platform said last: dark (`true`) or light.
    system_dark: bool,
    /// The colours: the settings' palette at start, then whatever the dropdown or the watch's tile chose.
    pub palette: Palette,
    /// The host's density override, if it has sent one.
    density: Option<fusuma::Density>,
    /// Only the page: no header, sidebar or status line, one scrolling column (a page that frames the gallery).
    pub embed: bool,
    /// A text UI: every length is in character cells (see [`Showcase::new_cells`]).
    pub cells: bool,
    /// Whether a page that is chosen slides in (off for a host that takes pictures).
    pub slide: bool,
    /// The class of screen the device last said it is, to close a watch's page when it changes.
    class: Option<Class>,
    /// What the status line says.
    status: Buf,
    /// What the theme dropdown's button says.
    theme_label: Buf,
    /// The same for a watch's header.
    theme_short: Buf,
    /// The theme dropdown (and, on a wide screen, the design dropdown) and the confirmation dialog are open.
    theme_open: bool,
    design_open: bool,
    dialog_open: bool,
    /// How many times the Buttons page's button was clicked.
    pub clicks: u32,
    /// The progress bar is running, and how far it is.
    pub running: bool,
    fill_ms: u32,
    volume: u16,
    /// What the text field holds, kept when the page is left.
    typed: fusuma::InputText,
    /// What the search field of the Icons page holds.
    icon_query: fusuma::InputText,
    /// The tab that is chosen, and how many swipes the card has seen.
    tab: u8,
    swipes: u32,
    /// The Examples page's stepper value.
    quantity: u32,
    /// The Components page: the segment, the page number, the step and the chips.
    segment: u8,
    page_no: u32,
    step: u8,
    chips: [bool; 3],
    /// What the Data and Pickers pages keep.
    x: pages::Extra,
    notify: bool,
    location: bool,
    size: u8,
    /// What the Foundations page does about the screen's edges (an index of `pages::EDGE_NAMES`).
    edges: u8,
    chosen: u8,
    wifi: bool,
    menu_open: bool,
    swiped: Option<fusuma::SwipeDir>,
}

/// What the Navigation page's toast says for each row of its menu.
const CHOSEN: [&str; 3] = ["Share chosen", "Edit chosen", "Delete chosen"];

impl Model {
    /// The state the app starts in: the first page, dark, in the washi colours.
    #[must_use]
    pub fn new() -> Self {
        Self {
            page: Page::Home,
            fold: 0,
            nav: fusuma::NavPane::new(true),
            push: false,
            animate: true,
            speed: 1,
            rtl: false,
            patterns: 0,
            side_filter: fusuma::InputText::new(""),
            open: false,
            dark: true,
            mode: Mode::System,
            system_dark: true,
            palette: Palette::WASHI,
            density: None,
            embed: false,
            cells: false,
            slide: true,
            class: None,
            status: Buf::of("Tap something"),
            theme_label: theme_button_text(&Palette::WASHI, Mode::System, false),
            theme_short: theme_button_text(&Palette::WASHI, Mode::System, true),
            theme_open: false,
            design_open: false,
            dialog_open: false,
            clicks: 0,
            running: false,
            fill_ms: 0,
            volume: 500,
            typed: fusuma::InputText::new("Hello"),
            icon_query: fusuma::InputText::new(""),
            tab: 0,
            swipes: 0,
            quantity: 2,
            segment: 0,
            page_no: 3,
            step: 1,
            chips: [true, false, false],
            x: pages::Extra::start(),
            notify: true,
            location: false,
            size: 1,
            edges: 0,
            chosen: 0,
            wifi: true,
            menu_open: false,
            swiped: None,
        }
    }

    /// A person who turned the animations off gets the sidebar where it is going, with no motion.
    fn nav_still(&mut self) {
        if !self.animate {
            self.nav.settle();
        }
    }

    /// The class of screen to lay out for: the device's, or for a text UI the one its columns count for.
    fn class(&self, env: &Env) -> Class {
        if self.cells {
            Class::of(env.width.saturating_mul(CELL_PX))
        } else {
            env.class()
        }
    }

    /// Whether this is a tiny board (a 128 px panel, a Micro form factor): a list and the keys, no palette switcher.
    fn micro(&self, env: &Env) -> bool {
        // A grid of text cells is counted in cells, not pixels: 40 of them is not a 40 px panel.
        !self.cells && env.form_factor() == fusuma::FormFactor::Micro
    }

    /// Elevation is Fusuma's: Cyberdeck is flat by design, so it has no such page.
    fn hidden(&self, page: Page) -> bool {
        (page == Page::Elevation && self.palette.design() == Design::Cyberdeck)
            || (page == Page::Home && self.class == Some(Class::Watch))
    }

    /// The pages in the order they are shown, and how many.
    fn shown(&self) -> ([Page; Page::COUNT], usize) {
        let mut out = [Page::Foundations; Page::COUNT];
        let mut n = 0;
        for p in Page::ALL {
            if !self.hidden(p) {
                out[n] = p;
                n += 1;
            }
        }
        (out, n)
    }

    fn permille(&self) -> u16 {
        (self.fill_ms.min(FILL_MS) * 1000 / FILL_MS) as u16
    }

    /// The values shown by the Effects controls, taking the Glass design's defaults until explicitly changed.
    fn frost_values(&self) -> (u16, u16) {
        if !self.cells && self.palette.design() == Design::Glass && !self.x.frost_custom {
            let d = Theme::GLASS.decor;
            (
                u16::from(d.frost_blur),
                (u32::from(d.frost_tint) * 1000).div_ceil(255) as u16,
            )
        } else {
            (self.x.frost_blur, self.x.frost_tint)
        }
    }

    /// The theme for the colours, the scale and the class: a watch redraws slowly, so it gets half the motion.
    fn theme(&self, env: &Env) -> Theme {
        if self.cells {
            return Theme::CELLS.with_colors(self.palette.colors(self.dark));
        }
        let watch = self.class(env) == Class::Watch;
        let budget = if env.is_reflective() {
            fusuma::MotionBudget::Off
        } else if watch {
            fusuma::MotionBudget::Reduced
        } else {
            fusuma::MotionBudget::Full
        };
        let density = self.density.unwrap_or_else(|| {
            if env.is_reflective()
                || matches!(env.screen.form, Some(form) if form != fusuma::FormFactor::Desktop)
                || (env.screen.form.is_none() && self.class(env).is_compact())
            {
                fusuma::Density::Comfortable
            } else {
                fusuma::Density::Compact
            }
        });
        let mut t = theme(self.dark, &self.palette).with_density(density);
        // A shadow is a dozen translucent layers over the page: more than a watch's chip should do for a dialog, and nothing a
        // reflective glass can show.
        if watch || env.is_reflective() {
            t.elevation = 0;
        }
        t.elevation_style = match self.x.shadows {
            1 => fusuma::ElevationStyle::Sheets,
            2 => fusuma::ElevationStyle::Blur,
            3 => fusuma::ElevationStyle::Off,
            _ => t.elevation_style,
        };
        t.elevation_blur = self.x.blur;
        t = t.with_roundness(u32::from(self.x.roundness) * 4);
        if let Some(style) = self.corner_style() {
            t = t.with_corner_style(style);
        }
        let (blur, tint) = self.frost_values();
        t = t.with_frost(blur as u8, (u32::from(tint) * 255 / 1000) as u8);
        t = t.with_select_fx(fusuma::SelectFx::ALL[usize::from(self.x.select_fx.min(4))]);
        t = match self.x.corner_lines {
            1 => t.with_ticks(0),
            2 => t.with_ticks(5),
            3 => t.with_ticks(14),
            _ => t,
        };
        t = match self.patterns {
            1 => {
                t.decor.hatch = 0;
                t.decor.dots = 0;
                t
            }
            2 => {
                t.decor.hatch = t.decor.hatch.max(6);
                t.decor.dots = t.decor.dots.max(4);
                t
            }
            _ => t,
        };
        let mut t = t
            .with_text_scale(u32::from(env.text_scale))
            .scaled(env.scale())
            .with_motion(if self.animate {
                budget
            } else {
                fusuma::MotionBudget::Off
            });
        // The speed: the lengths of the transitions, over the speed in percent.
        let pct = pages::SPEEDS[usize::from(self.speed)];
        t.motion.fast_ms = t.motion.fast_ms * 100 / pct;
        t.motion.normal_ms = t.motion.normal_ms * 100 / pct;
        t.motion.slow_ms = t.motion.slow_ms * 100 / pct;
        t
    }

    /// The corners the Foundations page chose, or None to keep the design's own.
    fn corner_style(&self) -> Option<fusuma::CornerStyle> {
        use fusuma::{CornerKind, CornerSet, CornerStyle};
        let kind = match self.x.corner_shape {
            1 => CornerKind::Round,
            2 => CornerKind::Chamfer,
            3 => CornerKind::Scoop,
            4 => return Some(CornerStyle::SQUARE),
            _ => return None,
        };
        let set = match self.x.corner_set {
            1 => CornerSet::DIAGONAL,
            2 => CornerSet::TOP,
            3 => CornerSet::TOP_LEFT,
            _ => CornerSet::ALL,
        };
        Some(CornerStyle { kind, set })
    }

    /// Shows `page`.
    fn show(&mut self, page: Page) {
        self.page = page;
        self.x.code.reset();
        // A drawer closes on its choice.
        if self.push {
            self.nav.go(false);
            self.nav_still();
        }
    }

    fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
        // The Elevation page comes and goes with the design.
        if self.hidden(self.page) {
            self.page = Page::Foundations;
        }
        self.refresh_labels();
    }

    fn refresh_labels(&mut self) {
        self.theme_label = theme_button_text(&self.palette, self.mode, false);
        self.theme_short = theme_button_text(&self.palette, self.mode, true);
    }

    /// Chooses the mode: `System` takes what the platform said last.
    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.dark = match mode {
            Mode::System => self.system_dark,
            Mode::Light => false,
            Mode::Dark => true,
        };
        self.refresh_labels();
    }

    /// The one place the state changes. Returns what should happen next (the Navigation page's toast).
    #[allow(clippy::too_many_lines)]
    pub fn update(&mut self, m: Msg) -> Task<Msg> {
        use pages::PageMsg as P;
        let on_off = |on: bool| if on { "on" } else { "off" };
        match m {
            P::Click => {
                self.clicks += 1;
                self.status = Buf::fmt(format_args!("Clicked {} times", self.clicks));
            }
            P::AskDelete => self.dialog_open = true,
            P::Notify(on) => {
                self.notify = on;
                self.status = Buf::fmt(format_args!("Notifications {}", on_off(on)));
            }
            P::Location(on) => {
                self.location = on;
                self.status = Buf::fmt(format_args!("Location {}", on_off(on)));
            }
            P::Size(i) => {
                self.size = i;
                self.status = Buf::fmt(format_args!(
                    "Size: {}",
                    pages::RADIO_NAMES[usize::from(i).min(2)]
                ));
            }
            P::Edges(i) => {
                self.edges = i.min(2);
                self.status = Buf::fmt(format_args!(
                    "Edges: {}",
                    pages::EDGE_NAMES[usize::from(self.edges)]
                ));
            }
            P::Pick(i) => {
                self.chosen = i;
                self.status = Buf::fmt(format_args!(
                    "Chosen: {}",
                    pages::ITEM_NAMES[usize::from(i).min(11)]
                ));
            }
            P::Wifi(on) => {
                self.wifi = on;
                self.status = Buf::fmt(format_args!("Wi-Fi {}", on_off(on)));
            }
            P::Volume(v) => {
                self.volume = v;
                self.status = Buf::fmt(format_args!("Volume: {}%", v / 10));
            }
            P::StartStop => {
                self.running = !self.running;
                if self.running && self.fill_ms >= FILL_MS {
                    self.fill_ms = 0;
                }
            }
            P::Reset => {
                self.running = false;
                self.fill_ms = 0;
            }
            P::Tick(dt) => {
                self.nav.tick(dt);
                if self.running {
                    self.fill_ms = self.fill_ms.saturating_add(dt);
                    if self.fill_ms >= FILL_MS {
                        self.fill_ms = FILL_MS;
                        self.running = false;
                    }
                }
            }
            P::Typed(text) => self.typed = text,
            P::Submit => {
                let typed = self.typed;
                self.status = Buf::fmt(format_args!("Submitted: {}", typed.as_str()));
            }
            P::Tab(i) => {
                self.tab = i.min(2);
                self.status = Buf::fmt(format_args!(
                    "{} tab",
                    pages::TAB_NAMES[usize::from(self.tab)]
                ));
            }
            P::MenuOpen => self.menu_open = true,
            P::MenuChoice(i) => {
                self.menu_open = false;
                let i = usize::from(i).min(2);
                self.status = Buf::fmt(format_args!("{}", pages::MENU_NAMES[i]));
                return Task::toast(pages::wid::TOAST, CHOSEN[i], 1500);
            }
            P::MenuDismiss => self.menu_open = false,
            P::Segment(i) => {
                self.segment = i.min(2);
                self.status = Buf::fmt(format_args!(
                    "{}",
                    pages::SEGMENT_NAMES[usize::from(self.segment)]
                ));
            }
            P::PageTo(p) => {
                self.page_no = p.clamp(1, pages::PAGES);
                self.status = Buf::fmt(format_args!("Page {}", self.page_no));
            }
            P::IconQuery(text) => {
                self.icon_query = text;
                self.x.icon_page = 1;
            }
            P::IconSubmit => self.x.icon_page = 1,
            P::IconPage(p) => self.x.icon_page = p.max(1),
            P::IconFill(f) => self.x.icon_filled = f == 1,
            P::Shadows(i) => self.x.shadows = i.min(3),
            P::LongPick(i) => self.x.long_pick = i,
            P::Load => {
                self.x.load = 1;
                return Task::after(1200, P::Loaded);
            }
            P::Loaded => {
                self.x.load = 2;
                self.x.loaded = self.x.loaded.saturating_add(1);
            }
            P::Blur(v) => self.x.blur = v.min(1000),
            P::CornerShape(i) => self.x.corner_shape = i.min(4),
            P::CornerSet(i) => self.x.corner_set = i.min(3),
            P::CornerLines(i) => self.x.corner_lines = i.min(3),
            P::ShimmerWay(i) => self.x.shimmer_way = i.min(3),
            P::ShimmerTenths(t) => self.x.shimmer_tenths = t.min(30),
            P::LiveEffects(on) => self.x.live_effects = on,
            P::SelectFx(i) => self.x.select_fx = i.min(4),
            #[cfg(feature = "code")]
            P::Code => self.x.code.open = !self.x.code.open,
            #[cfg(feature = "code")]
            P::CodePart(part) => self.x.code.show_part(part),
            #[cfg(feature = "code")]
            P::CodeTab(tab) => self.x.code.tab = tab,
            #[cfg(not(feature = "code"))]
            P::Code | P::CodePart(_) | P::CodeTab(_) => {}
            P::FrostBlur(b) => {
                let (_, tint) = self.frost_values();
                self.x.frost_blur = b.min(24);
                self.x.frost_tint = tint;
                self.x.frost_custom = true;
            }
            P::FrostTint(t) => {
                let (blur, _) = self.frost_values();
                self.x.frost_blur = blur;
                self.x.frost_tint = t.min(1000);
                self.x.frost_custom = true;
            }
            P::Roundness(v) => self.x.roundness = v.min(1000),
            P::IconPick(i) => {
                self.x.icon_pick = i;
                self.status = Buf::fmt(format_args!(
                    "{}",
                    fusuma::Icon::ALL[usize::from(i).min(fusuma::Icon::ALL.len() - 1)]
                ));
            }
            P::Chip(i) => {
                let i = usize::from(i).min(2);
                self.chips[i] ^= true;
                self.status = Buf::fmt(format_args!(
                    "{} {}",
                    pages::CHIP_NAMES[i],
                    on_off(self.chips[i])
                ));
            }
            P::StepTo(i) => {
                self.step = i.min(2);
                self.status = Buf::fmt(format_args!("Step {}", self.step + 1));
            }
            P::Crumb(i) => {
                self.status = Buf::fmt(format_args!(
                    "Back to {}",
                    pages::CRUMB_NAMES[usize::from(i).min(2)]
                ));
            }
            P::Undo => self.status = Buf::fmt(format_args!("Undone")),
            P::VSplit(p) => self.x.vsplit = p.clamp(100, 900),
            P::AlertDismiss(on) => self.x.alert_open = !on,
            P::Sheet(on) => self.x.sheet_open = on,
            P::TagInput(t) => self.x.tag_draft = t,
            P::TagAdd => {
                let draft = self.x.tag_draft.as_str().trim();
                let n = usize::from(self.x.tag_n);
                let taken = self.x.tags[..n].iter().any(|t| t.as_str() == draft);
                if !draft.is_empty() && n < self.x.tags.len() && !taken {
                    self.x.tags[n] = fusuma::InputText::new(draft);
                    self.x.tag_n += 1;
                    self.x.tag_draft = fusuma::InputText::EMPTY;
                }
            }
            P::TagRemove(t) => {
                let n = usize::from(self.x.tag_n);
                if let Some(at) = self.x.tags[..n]
                    .iter()
                    .position(|x| x.as_str() == t.as_str())
                {
                    self.x.tags.copy_within(at + 1..n, at);
                    self.x.tag_n -= 1;
                }
            }
            P::OtpInput(t) => {
                // Four boxes: what is typed past them is cut.
                let s = t.as_str();
                let end = s.char_indices().nth(4).map_or(s.len(), |(at, _)| at);
                self.x.otp = fusuma::InputText::new(&s[..end]);
            }
            P::RangeLow(v) => self.x.range.0 = v,
            P::RangeHigh(v) => self.x.range.1 = v,
            P::Swatch(i) => self.x.swatch = i.min(4),
            P::Dropped => self.x.dropped = self.x.dropped.saturating_add(1),
            P::CommandPalette(on) => {
                self.x.palette_open = on;
                self.x.palette_query = fusuma::InputText::EMPTY;
            }
            P::PaletteQuery(t) => self.x.palette_query = t,
            P::PalettePick(i) => {
                let shown = pages::commands_for(self.x.palette_query.as_str());
                if let Some(c) = shown.get(usize::from(i)) {
                    self.status = Buf::fmt(format_args!("Ran {c}"));
                }
                self.x.palette_open = false;
            }
            P::Drawer(on) => self.x.drawer_open = on,
            P::NavDrawer(on) => self.x.nav_open = on,
            P::Count(n) => self.x.count = n,
            P::CityInput(t) => self.x.city = t,
            P::CityPick(i) => {
                if let Some(c) = pages::cities_for(self.x.city.as_str()).get(usize::from(i)) {
                    self.x.city = fusuma::InputText::new(c);
                }
            }
            P::Carry(i) => self.x.carrying = i.min(2) + 1,
            P::DropIn(lane) => {
                if let Some(task) = self.x.carrying.checked_sub(1) {
                    self.x.lanes[usize::from(task.min(2))] = lane.min(1);
                    self.status = Buf::fmt(format_args!(
                        "{} moved to {}",
                        pages::TASKS[usize::from(task.min(2))],
                        pages::LANES[usize::from(lane.min(1))]
                    ));
                }
                self.x.carrying = 0;
            }
            P::DropEnd => self.x.carrying = 0,
            P::Shift => self.x.shifted = !self.x.shifted,
            P::TileResize(split, permille) => {
                self.x.tiles.resize(split, permille);
            }
            P::TileAdd => {
                if self.x.tiles.panes() < 4 {
                    let new = self.x.tiles.panes() as u16 + 1;
                    let _ = self.x.tiles.split(1, new.is_multiple_of(2), new);
                } else {
                    self.x.tiles = pages::Extra::start().tiles;
                }
            }
            P::Rail(i) => self.x.rail = i,
            P::Split(p) => {
                self.x.split = p.clamp(50, 950);
                self.status = Buf::fmt(format_args!("Split {}%", self.x.split / 10));
            }
            P::Day(d) => {
                self.x.day = d;
                self.status = Buf::fmt(format_args!(
                    "{} {} {}",
                    d,
                    fusuma::MONTHS[usize::from(self.x.month - 1)],
                    self.x.year
                ));
            }
            P::MonthBy(by) => {
                (self.x.year, self.x.month) = fusuma::shift_month(self.x.year, self.x.month, by);
                self.x.day = self
                    .x
                    .day
                    .min(fusuma::days_in_month(self.x.year, self.x.month));
                self.status = Buf::fmt(format_args!(
                    "{} {}",
                    fusuma::MONTHS[usize::from(self.x.month - 1)],
                    self.x.year
                ));
            }
            P::TimeStep(part, by) => {
                (self.x.hour, self.x.minute) =
                    fusuma::step_time(self.x.hour, self.x.minute, part, by);
                self.status = Buf::fmt(format_args!("{:02}:{:02}", self.x.hour, self.x.minute));
            }
            P::SelectToggle => self.x.size_open = !self.x.size_open,
            P::SelectClose => self.x.size_open = false,
            P::SelectPick(i) => {
                self.x.size = Some(i.min(2));
                self.x.size_open = false;
                self.status = Buf::fmt(format_args!("Size {}", pages::SIZES[i.min(2)]));
            }
            P::BarNav(i) => {
                self.x.bar_nav = i;
                self.status = Buf::fmt(format_args!("{}", pages::BAR_NAV[usize::from(i).min(2)]));
            }
            P::BarToggle(i) => {
                self.x.toggles[usize::from(i).min(2)] ^= true;
                self.status = Buf::fmt(format_args!(
                    "{}",
                    pages::BAR_TOGGLES[usize::from(i).min(2)]
                ));
            }
            P::BarChip(i) => {
                self.x.filters[usize::from(i).min(3)] ^= true;
                self.status = Buf::fmt(format_args!("{}", pages::BAR_CHIPS[usize::from(i).min(3)]));
            }
            P::BarAct(i) => {
                self.status = Buf::fmt(format_args!(
                    "{}",
                    pages::BAR_ACTIONS[usize::from(i).min(2)]
                ));
            }
            P::BarMain => self.status = Buf::fmt(format_args!("Charge")),
            P::BarMore => self.status = Buf::fmt(format_args!("More ways to charge")),
            P::BarAdd => {
                self.x.people = (self.x.people % 5) + 1;
                self.status = Buf::fmt(format_args!("{} people", self.x.people));
            }
            P::BarSearch | P::BarSubmit | P::Idle => {}
            P::Rate(n) => {
                self.x.rating = if self.x.rating == n { 0 } else { n };
                self.status = Buf::fmt(format_args!("{} of 5", self.x.rating));
            }
            P::Slide(i) => {
                self.x.slide = i.min(pages::SLIDES.len() - 1);
                self.status = Buf::fmt(format_args!("Slide {}", self.x.slide + 1));
            }
            P::Fold => {
                self.x.fold = !self.x.fold;
                self.status = Buf::fmt(format_args!(
                    "{}",
                    if self.x.fold { "Opened" } else { "Closed" }
                ));
            }
            P::TreeToggle => {
                self.x.tree_open = !self.x.tree_open;
                if !self.x.tree_open && self.x.tree_row > 0 {
                    self.x.tree_row = 0;
                }
            }
            P::TreeSelect(i) => {
                self.x.tree_row = i;
                self.status = Buf::fmt(format_args!(
                    "{}",
                    ["src", "lib.rs", "main.rs"][usize::from(i.min(2))]
                ));
            }
            P::Swiped(dir) => {
                self.swipes += 1;
                self.swiped = Some(dir);
                self.status = Buf::fmt(format_args!("Swiped {dir:?}"));
            }
            P::Held => {
                self.status = Buf::fmt(format_args!("Long press"));
                return Task::toast(pages::wid::TOAST, "Held for half a second", 1500);
            }
            P::Fewer => {
                self.quantity = self.quantity.saturating_sub(1);
                self.status = Buf::fmt(format_args!("Seats: {}", self.quantity));
            }
            P::More => {
                self.quantity = (self.quantity + 1).min(99);
                self.status = Buf::fmt(format_args!("Seats: {}", self.quantity));
            }
            P::Bench => {
                self.clicks = self.clicks.wrapping_add(1);
                self.quantity = (self.quantity + 1) % 100;
            }

            // The screen around the page.
            P::Go(page) => {
                self.show(page);
                self.status = Buf::fmt(format_args!("Page: {}", page.name()));
            }
            P::FoldRow(bit) => self.fold ^= 1 << bit,
            P::SideToggle => {
                self.nav.toggle();
                self.nav_still();
            }
            P::SideDrag(permille) => self.nav.drag(permille),
            P::SideRelease => {
                self.nav.release();
                self.nav_still();
            }
            P::Animate(on) => {
                self.animate = on;
                self.nav_still();
            }
            P::Speed(i) => self.speed = i.min(pages::SPEEDS.len() as u8 - 1),
            P::Rtl(on) => self.rtl = on,
            P::Patterns(i) => self.patterns = i.min(2),
            P::SideFilter(text) => self.side_filter = text,
            P::Jump(i) => {
                if let Some(title) = self.page.parts().get(usize::from(i)) {
                    // With the code open, it follows: it shows the part that was jumped to.
                    self.x.code.show_part(i);
                    return Task::scroll_to_text(wid::CONTENT, title);
                }
            }
            #[cfg(feature = "code")]
            P::JumpToCode => {
                self.x.code.open = true;
                return Task::scroll_to_text(wid::CONTENT, code::HEADING);
            }
            P::Show(page) => self.show(page),
            P::Open(page) => {
                self.show(page);
                self.open = true;
            }
            P::Back => self.open = false,
            P::Prev | P::Next => {
                let (shown, n) = self.shown();
                let at = shown[..n].iter().position(|&p| p == self.page).unwrap_or(0);
                let to = if m == P::Next {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                };
                self.show(shown[to]);
                self.status = Buf::fmt(format_args!("Page: {}", shown[to].name()));
            }
            P::ThemeMenu(open) => {
                self.theme_open = open;
                self.design_open &= !open;
            }
            P::DesignMenu(open) => {
                self.design_open = open;
                self.theme_open &= !open;
            }
            P::Mode(i) => {
                self.theme_open = false;
                let mode = Mode::ALL[usize::from(i).min(Mode::ALL.len() - 1)];
                self.set_mode(mode);
                self.status = Buf::fmt(format_args!("Theme: {}", mode.name()));
            }
            P::System(dark) => {
                self.system_dark = dark;
                if self.mode == Mode::System {
                    self.set_mode(Mode::System);
                }
            }
            P::Palette(i) => {
                self.theme_open = false;
                self.set_palette(Palette::ALL[usize::from(i).min(Palette::ALL.len() - 1)]);
                self.status = Buf::fmt(format_args!("Colours: {}", self.palette.name));
            }
            P::Design(i) => {
                // A design starts with its own palette.
                let design = Design::ALL[usize::from(i).min(Design::ALL.len() - 1)];
                self.theme_open = false;
                self.design_open = false;
                self.set_palette(design.palette());
                self.status = Buf::fmt(format_args!("Design: {}", design.title()));
            }
            P::UsePalette(base, accent) => {
                let base = Palette::ALL[usize::from(base).min(Palette::ALL.len() - 1)];
                self.set_palette(match fusuma::Accent::ALL.get(usize::from(accent)) {
                    Some(accent) => base.with_accent(accent),
                    None => base,
                });
            }
            P::UseDark(dark) => self.set_mode(if dark { Mode::Dark } else { Mode::Light }),
            P::DialogCancel | P::DialogDismiss => {
                self.dialog_open = false;
                self.status = Buf::fmt(format_args!("Cancelled"));
            }
            P::DialogDelete => {
                self.dialog_open = false;
                self.status = Buf::fmt(format_args!("Deleted"));
            }
            P::Density(density) => self.density = Some(density),
            P::Device(screen) => {
                // Black ink on white paper where the glass has too few levels for colour (and no dark mode: ink is dark).
                let palette = screen.palette(self.palette);
                if palette != self.palette {
                    self.set_palette(palette);
                    self.set_mode(Mode::Light);
                }
                // A page that was open on a watch is not open on the watch the window becomes again later.
                let class = screen.class();
                if !self.cells && self.class != Some(class) {
                    self.open = false;
                    self.class = Some(class);
                }
                // A phone has the sidebar as a drawer, shut; a wide screen has it open.
                let push = !self.cells && Env::new(screen).responsive().nav != fusuma::Nav::Sidebar;
                if push != self.push {
                    self.push = push;
                    self.nav.go(!push);
                    self.nav.settle();
                }
            }
            P::Sliding(on) => self.slide = on,
            P::Embed(on) => self.embed = on,
        }
        Task::none()
    }
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}

/// The showcase as an Elm program: [`Model`] is its state, [`Msg`] what can happen, and the screen a function of the two.
#[derive(Debug)]
pub struct Demo;

impl Program for Demo {
    type State = Model;
    type Msg = Msg;

    fn init() -> Model {
        Model::new()
    }

    fn update(state: &mut Model, msg: Msg) -> Task<Msg> {
        state.update(msg)
    }

    fn view<'a>(state: &'a Model, env: &Env) -> impl Children<Msg> + 'a {
        screen(state, *env)
    }

    fn theme(state: &Model, env: &Env) -> Option<Theme> {
        Some(state.theme(env))
    }

    fn on_screen(env: &Env) -> Option<Msg> {
        Some(Msg::Device(env.screen))
    }

    fn subscription(state: &Model) -> Sub<Msg> {
        // Time only matters while the bar fills.
        if state.running || state.nav.is_moving() {
            Sub::frames(1, Msg::Tick)
        } else {
            Sub::none()
        }
    }
}

/// A button as wide as the room it is given and `height` high: a tile.
fn tile<'a>(id: Id, label: &'a str, primary: bool, height: u32, msg: Msg) -> impl View<Msg> + 'a {
    let b = button(label).on_press(msg);
    named(
        id,
        styled(
            Style::new()
                .width(Length::Fill(1))
                .height(Length::Fixed(height)),
            if primary { b.primary() } else { b },
        ),
    )
}

/// A row of a list that fills its column.
fn wide_item<'a>(id: Id, label: &'a str, selected: bool, msg: Msg) -> impl View<Msg> + 'a {
    named(
        id,
        styled(
            Style::new().width(Length::Fill(1)),
            item(label, selected).on_select(msg),
        ),
    )
}

/// A watch's home screen: a window as big as the room there is, which scrolls.
fn grid<C>(window: fusuma::Special<C, Msg>, gap: u32) -> fusuma::Special<C, Msg> {
    window
        .width(Length::Fill(1))
        .height(Length::Fill(1))
        .gap(gap)
        .align(CrossAlign::Stretch)
}

/// A row of the sidebar that stands for a section (or all of them): its icon, its name, how many pages it holds and, for a
/// section that folds, a chevron that says whether it is open.
fn side_row<'a>(
    symbol: fusuma::Icon,
    label: &'a str,
    count: &'a str,
    open: Option<bool>,
    selected: bool,
    on_press: Msg,
) -> impl fusuma::View<Msg> + 'a {
    row((
        // As in a `nav_row`, where the indent is: the item is always the second child.
        fusuma::show(false, row(())),
        column((fusuma::item(label, selected)
            .icon(symbol)
            .on_select(on_press),))
        .width(Length::Fill(1))
        .align(CrossAlign::Stretch),
        text(count).caption(),
        open.map(|o| {
            fusuma::icon(if o {
                fusuma::Icon::ChevronDown
            } else {
                fusuma::Icon::ChevronRight
            })
        }),
    ))
    .gap(4)
    .align(CrossAlign::Center)
}

/// A name `i` places after `base`.
const fn nth(base: Id, i: usize) -> Id {
    Id::new(base.0 + i as u16)
}

/// The whole screen for this state on this display.
#[allow(clippy::too_many_lines)]
fn screen<'a>(m: &'a Model, env: Env) -> impl Children<Msg> + 'a {
    let theme = m.theme(&env);
    let sp = theme.component_spacing();
    let class = m.class(&env);
    let micro = m.micro(&env);
    let watch = class == Class::Watch;
    let (cells, scale) = (m.cells, env.scale());
    // How the app navigates comes from the toolkit's responsive rules (the size by width and by height); a grid of text cells
    // is counted in cells, so it keeps the class of its width.
    let rsp = env.responsive();
    let embed = m.embed && !watch;
    let compact = embed
        || if cells {
            class.is_compact()
        } else {
            rsp.nav != fusuma::Nav::Sidebar
        };
    let wide = move |px: u32| {
        if cells {
            px / CELL_PX
        } else {
            scaled(px, scale)
        }
    };
    let (shown, count) = m.shown();
    let design = m.palette.design();
    // A wide screen has a dropdown for the design and another for the theme; a phone and a watch have one for both.
    let split = !watch && !compact;

    // A phone held sideways has the width and not the height: the way between the pages shares the row of the title.
    let short = !cells && !watch && compact && matches!(rsp.height, fusuma::HeightClass::Short);
    // A very narrow phone has no room for the name of the colours: the mode only, as a watch page has.
    let narrow = !cells && env.width < wide(360);
    let header = (!embed).then(|| {
        row((
            (watch && m.open).then(|| named(wid::BACK, button("<").on_press(Msg::Back))),
            short.then(|| named(wid::PREV, button("Prev").on_press(Msg::Prev))),
            // Share only the space left by the buttons with the page name. Labels ellipsize at their assigned width.
            short.then(|| {
                named(
                    wid::NAV_LABEL,
                    styled(
                        Style::new().width(Length::Fill(1)),
                        text(m.page.name()).title(),
                    ),
                )
            }),
            (!short).then(|| {
                if watch && m.open {
                    let name = text(m.page.name());
                    if micro { name } else { name.title() }
                } else if compact {
                    text("Fusuma").title()
                } else {
                    text("Fusuma components").title()
                }
            }),
            (!short).then(|| styled(Style::new().width(Length::Fill(1)), spacer())),
            short.then(|| named(wid::NEXT, button("Next").on_press(Msg::Next))),
            (split && !micro).then(|| {
                named(
                    wid::DESIGN_BUTTON,
                    button(design.title())
                        .icon(fusuma::Icon::ChevronDown)
                        .on_press(Msg::DesignMenu(true)),
                )
            }),
            (!micro).then(|| {
                named(
                    wid::THEME_BUTTON,
                    button(if watch && m.open {
                        // On a page the header also holds the back button and the page's name: the mode only.
                        m.mode.name()
                    } else if narrow {
                        m.mode.name()
                    } else if watch {
                        m.theme_short.text()
                    } else {
                        m.theme_label.text()
                    })
                    .icon(fusuma::Icon::ChevronDown)
                    .on_press(Msg::ThemeMenu(true)),
                )
            }),
        ))
        .gap(sp.md)
        .align(CrossAlign::Center)
    });

    // The dropdowns are menus out of the flow that open under their button. A wide screen has one for the design and one
    // for the theme (the mode, then the colours of the design); a phone has one with both, and a watch a list that scrolls.
    //
    // The big parts of the screen (these, the sidebar, a watch's tiles) are made only when what they show changes: on any
    // other pass they are skipped, and the views of all three are never on the stack at once.
    let menu_height = theme.row().saturating_mul(5);
    let theme_menu = (!micro).then(|| {
        let key = (
            m.theme_open,
            m.mode,
            m.dark,
            m.palette.name,
            watch,
            split,
            sp.xs,
            menu_height,
        );
        named(
            wid::THEME_MENU,
            lazy(&key, move || {
                theme_menu(
                    m,
                    Parts {
                        watch,
                        designs: !split,
                    },
                    sp.xs,
                    menu_height,
                )
            }),
        )
    });
    let design_menu = (split && !micro).then(|| {
        let key = (m.design_open, design.title(), sp.xs);
        named(wid::DESIGN_MENU, lazy(&key, move || design_menu(m, sp.xs)))
    });

    let page = move || {
        named(
            wid::CONTENT,
            PageView {
                m,
                look: page_look(m, &theme, class, compact, micro, scale, rsp),
                // With the `code` feature every page has a panel of code under it, so every page scrolls (a watch has none).
                scrolls: compact
                    || (cfg!(feature = "code") && class != Class::Watch)
                    || matches!(
                        m.page,
                        Page::Components
                            | Page::Data
                            | Page::Effects
                            | Page::Motion
                            | Page::Images
                            | Page::Vector
                            | Page::Charts
                            | Page::DateTime
                            | Page::Interaction
                            | Page::LongList
                            | Page::Pickers
                            | Page::Bars
                            | Page::Patterns
                            | Page::Icons
                            | Page::Foundations
                            | Page::Shape
                            | Page::Elevation
                            | Page::Typography
                            | Page::AgentDetail
                            | Page::AgentWatch
                    ),
                padding: if micro { sp.xs } else { sp.md },
                gap: sp.md,
                slide: m.slide.then(|| wide(48)),
            },
        )
    };

    let side = if cells { wide(240) } else { rsp.sidebar };
    let fold = m.fold;
    let query = m.side_filter.as_str().trim();
    let key = (
        m.page.name(),
        design.title(),
        sp.sm,
        sp.xs,
        side,
        fold,
        query,
    );
    // The sidebar's room: the row of the page, which is the screen less its insets and margins.
    let inset = match m.edges {
        1 => fusuma::InsetsMode::EdgeToEdge.apply(env.raw_insets()),
        2 => fusuma::InsetsMode::Only(fusuma::Edges::VERTICAL).apply(env.raw_insets()),
        _ => env.insets(),
    };
    let total = env
        .width
        .saturating_sub(inset.left + inset.right)
        .saturating_sub(rsp.margin.saturating_mul(2));
    let span = fusuma::NavSpan {
        total,
        rail: theme.control().saturating_mul(2),
        full: side,
    };
    // On a phone the pane has no rail: it is out of sight until pulled from the edge or opened by the menu button.
    let push_span = fusuma::NavSpan {
        total,
        rail: 0,
        full: wide(300).min(total * 85 / 100),
    };
    let sidebar = move |w: u32, rail: bool| {
        lazy(&(key, w, rail), move || {
            // How many pages a row stands for, as text to put at its end.
            const NUMS: [&str; 24] = [
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15", "16", "17", "18", "19", "20", "21", "22", "23",
            ];
            // The pages listed: those the filter lets through. A filter opens every row, so nothing found is folded away.
            let listed = |p: Page| {
                !m.hidden(p)
                    && (pages::has(p.name(), query)
                        || pages::has(p.section(), query)
                        || pages::has(p.group(), query))
            };
            let mut found = [Page::Foundations; Page::COUNT];
            let mut n_found = 0;
            for p in Page::ALL {
                if listed(p) {
                    found[n_found] = p;
                    n_found += 1;
                }
            }
            let pages = &found[..n_found];
            let filtering = !query.is_empty();
            let in_section = |s: u8| pages.iter().filter(|p| p.section_no() == s).count();
            let in_group = |g: u8| pages.iter().filter(|p| p.group_no() == Some(g)).count();
            // The rows, top down: a section's, a group's, a page's, and under the page on show the jumps to its parts. One
            // kind of row for all of them, so the list stays small.
            #[derive(Clone, Copy)]
            enum Row {
                Section(u8),
                Group(u8),
                Page(Page),
                Jump(Page, u8),
                /// The row that opens the code under the page and scrolls to it.
                #[cfg(feature = "code")]
                Code(Page),
            }
            const ROWS: usize = 64;
            let mut rows = [None; ROWS];
            let mut at = 0;
            let mut push = |r: Row| {
                if at < ROWS {
                    rows[at] = Some(r);
                    at += 1;
                }
            };
            for (i, &p) in pages.iter().enumerate() {
                let before = i.checked_sub(1).map(|j| pages[j]);
                if p == Page::Home {
                    push(Row::Page(p));
                    continue;
                }
                let sec = p.section_no();
                let new_section = before.map(Page::section) != Some(p.section());
                if new_section {
                    push(Row::Section(sec));
                }
                if !filtering && fold & (1 << sec) != 0 {
                    continue;
                }
                if let Some(g) = p.group_no() {
                    if new_section || before.map(Page::group) != Some(p.group()) {
                        push(Row::Group(g));
                    }
                    if !filtering && fold & (1 << (9 + g)) != 0 {
                        continue;
                    }
                }
                push(Row::Page(p));
                if p == m.page {
                    for j in 0..p.parts().len().min(10) {
                        push(Row::Jump(p, j as u8));
                    }
                    #[cfg(feature = "code")]
                    push(Row::Code(p));
                }
            }
            let entries: [_; ROWS] = core::array::from_fn(|k| {
                rows[k].map(|r| match r {
                    Row::Section(sec) => named(
                        nth(wid::SIDE_ROW0, k),
                        Either::First(side_row(
                            pages::SECTION_INFO[usize::from(sec)].0,
                            Page::SECTIONS[usize::from(sec)],
                            NUMS[in_section(sec).min(23)],
                            Some(fold & (1 << sec) == 0 || filtering),
                            false,
                            Msg::FoldRow(sec),
                        )),
                    ),
                    Row::Group(g) => named(
                        nth(wid::SIDE_ROW0, k),
                        Either::Second(nav_row(
                            Page::GROUPS[usize::from(g)],
                            1,
                            Some(fold & (1 << (9 + g)) == 0 || filtering),
                            false,
                            NUMS[in_group(g).min(23)],
                            Msg::FoldRow(9 + g),
                        )),
                    ),
                    Row::Page(Page::Home) => named(
                        nth(wid::SIDEBAR0, 0),
                        Either::First(side_row(
                            fusuma::Icon::LayoutGrid,
                            "All",
                            pages::NUMS[Page::COUNT - 1],
                            None,
                            m.page == Page::Home,
                            Msg::Go(Page::Home),
                        )),
                    ),
                    Row::Page(p) => named(
                        nth(
                            wid::SIDEBAR0,
                            Page::ALL.iter().position(|x| *x == p).unwrap_or(0),
                        ),
                        Either::Second(nav_row(
                            p.name(),
                            match (p, p.group().is_empty()) {
                                (Page::Home, _) => 0,
                                (_, true) => 1,
                                _ => 2,
                            },
                            None,
                            p == m.page,
                            "",
                            Msg::Go(p),
                        )),
                    ),
                    Row::Jump(p, j) => named(
                        nth(wid::SIDE_ROW0, k),
                        Either::Second(nav_row(
                            p.parts()[usize::from(j)],
                            if p.group().is_empty() { 2 } else { 3 },
                            None,
                            false,
                            "",
                            Msg::Jump(j),
                        )),
                    ),
                    #[cfg(feature = "code")]
                    Row::Code(p) => named(
                        nth(wid::SIDE_ROW0, k),
                        Either::Second(nav_row(
                            "Code",
                            if p.group().is_empty() { 2 } else { 3 },
                            None,
                            false,
                            "",
                            Msg::JumpToCode,
                        )),
                    ),
                })
            });
            let brand = row((
                fusuma::icon(fusuma::Icon::Layers),
                text("Fusuma").title(),
                styled(Style::new().width(Length::Fill(1)), spacer()),
                named(
                    wid::SIDE_TOGGLE,
                    button("")
                        .icon(fusuma::Icon::ChevronsLeft)
                        .on_press(Msg::SideToggle),
                ),
            ))
            .gap(sp.sm)
            .align(CrossAlign::Center);
            if rail {
                // A rail: the way in to each section, as an icon.
                let rail: [_; 10] = core::array::from_fn(|i| {
                    let (symbol, target) = if i == 0 {
                        (fusuma::Icon::LayoutGrid, Page::Home)
                    } else {
                        let name = Page::SECTIONS[i - 1];
                        (
                            pages::SECTION_INFO[i - 1].0,
                            Page::ALL
                                .into_iter()
                                .find(|p| p.section() == name && *p != Page::Home)
                                .unwrap_or(Page::Foundations),
                        )
                    };
                    named(
                        fusuma::Id::new(wid::RAIL0.0 + i as u16),
                        button("").icon(symbol).on_press(Msg::Go(target)),
                    )
                });
                return Either::First(
                    column((
                        named(
                            wid::SIDE_TOGGLE,
                            button("")
                                .icon(fusuma::Icon::ChevronsRight)
                                .on_press(Msg::SideToggle),
                        ),
                        scroll(rail)
                            .width(Length::Fill(1))
                            .height(Length::Fill(1))
                            .gap(sp.xs)
                            .align(CrossAlign::Stretch),
                    ))
                    .width(Length::Fixed(w))
                    .height(Length::Fill(1))
                    .padding(sp.sm)
                    .gap(sp.sm)
                    .align(CrossAlign::Stretch)
                    .background(Surface::Surface)
                    .round(Round::Medium),
                );
            }
            Either::Second(
                column((
                    brand,
                    named(
                        wid::SIDE_FILTER,
                        text_field(m.side_filter.as_str())
                            .placeholder("Filter components")
                            .on_input(|t| Msg::SideFilter(fusuma::InputText::new(t))),
                    ),
                    scroll(entries)
                        .cue(fusuma::Cue::Bar)
                        .width(Length::Fill(1))
                        .height(Length::Fill(1))
                        .gap(sp.xs)
                        .align(CrossAlign::Stretch),
                    text("Up and down move, Enter opens").caption(),
                ))
                .width(Length::Fixed(w))
                .height(Length::Fill(1))
                .padding(sp.sm)
                .gap(sp.sm)
                .align(CrossAlign::Stretch)
                .background(Surface::Surface)
                .round(Round::Medium),
            )
        })
    };

    let body = if watch {
        Either3::First(
            column((if m.open {
                Either::First(page())
            } else {
                // The home screen: big tiles, two to a row, in a window that scrolls.
                let tile_h = theme.control().saturating_mul(3) / 2;
                let tile_of = move |p: Page| {
                    let i = Page::ALL.iter().position(|x| *x == p).unwrap_or(0);
                    tile(nth(wid::TILE0, i), p.name(), false, tile_h, Msg::Open(p))
                };
                let gap = sp.md;
                let key = (
                    micro,
                    tile_h,
                    theme.control(),
                    gap,
                    count,
                    m.palette.design().title(),
                );
                Either::Second(named(
                    wid::CONTENT,
                    lazy(&key, move || {
                        if micro {
                            // A tiny panel: one tile to a row, a list the keys walk through.
                            let tiles: [_; Page::COUNT] = core::array::from_fn(|i| {
                                let p = Page::ALL[i];
                                (!m.hidden(p)).then(|| {
                                    tile(
                                        nth(wid::TILE0, i),
                                        p.name(),
                                        false,
                                        theme.control(),
                                        Msg::Open(p),
                                    )
                                })
                            });
                            Either::First(grid(scroll(tiles), gap))
                        } else {
                            let rows: [_; Page::COUNT.div_ceil(2)] = core::array::from_fn(|r| {
                                let k = 2 * r;
                                // An odd number of pages leaves the last row half empty: a spacer keeps the tile as
                                // wide as the others.
                                (k < count).then(|| {
                                    row((
                                        tile_of(shown[k]),
                                        (k + 1 < count).then(|| tile_of(shown[k + 1])),
                                        (k + 1 == count).then(|| {
                                            styled(Style::new().width(Length::Fill(1)), spacer())
                                        }),
                                    ))
                                    .gap(sp.md)
                                    .align(CrossAlign::Stretch)
                                })
                            });
                            Either::Second(grid(scroll(rows), gap))
                        }
                    }),
                ))
            },))
            .height(Length::Fill(1))
            .gap(sp.md)
            .align(CrossAlign::Stretch),
        )
    } else if compact {
        let phone = column((
            (!short && !embed).then(|| {
                row((
                    // The drawer's button. A text UI has no finger, and a very narrow phone has no room: it pulls the drawer from the edge.
                    (!cells && env.width >= wide(320)).then(|| {
                        named(
                            wid::SIDE_OPEN,
                            button("")
                                .icon(fusuma::Icon::Menu)
                                .on_press(Msg::SideToggle),
                        )
                    }),
                    named(wid::PREV, button("Prev").on_press(Msg::Prev)),
                    named(
                        wid::NAV_LABEL,
                        styled(Style::new().width(Length::Fill(1)), text(m.page.name())),
                    ),
                    named(wid::NEXT, button("Next").on_press(Msg::Next)),
                ))
                .gap(sp.sm)
                .align(CrossAlign::Center)
            }),
            page(),
        ))
        .height(Length::Fill(1))
        .gap(sp.md)
        .align(CrossAlign::Stretch);
        Either3::Second(if embed || cells {
            Either::First(phone)
        } else {
            Either::Second(fusuma::nav_pane_push(
                &m.nav,
                push_span,
                Msg::SideDrag,
                Msg::SideRelease,
                sidebar,
                phone,
            ))
        })
    } else {
        Either3::Third(fusuma::nav_pane(
            &m.nav,
            span,
            Msg::SideDrag,
            Msg::SideRelease,
            sidebar,
            page(),
        ))
    };

    // The Glass theme paints its scene behind the transparent page; other designs keep their plain background.
    let backdrop = if design == Design::Glass {
        Surface::None
    } else {
        Surface::Background
    };
    let page_column = column((
        header,
        design_menu,
        theme_menu,
        body,
        (!watch && !embed).then(|| named(wid::STATUS, text(m.status.text()).caption())),
    ))
    // A tiny panel has no pixels to spend on margins.
    .padding(if micro {
        sp.xs
    } else if embed {
        sp.sm
    } else if watch || cells {
        sp.md
    } else {
        rsp.margin
    })
    .gap(sp.md)
    .align(CrossAlign::Stretch)
    .background(backdrop);
    // The showcase fills its window, however wide: the layout follows the window, with no column stopping in the middle.
    let page_column = page_column.width(Length::Fill(1)).height(Length::Fill(1));
    #[cfg(feature = "box-model")]
    let page_column = page_column.margin_auto(true, false, true, false);

    // On a screen with rounded corners the page sits inside a frame of the screen's own background, so nothing lands
    // where the corners cut it off. On a rectangle there is no frame.
    let ins = match m.edges {
        1 => fusuma::InsetsMode::EdgeToEdge.apply(env.raw_insets()),
        2 => fusuma::InsetsMode::Only(fusuma::Edges::VERTICAL).apply(env.raw_insets()),
        _ => env.insets(),
    };
    let fixed_h = |px: u32| styled(Style::new().height(Length::Fixed(px)), spacer());
    let fixed_w = |px: u32| styled(Style::new().width(Length::Fixed(px)), spacer());
    // Keep the frame mounted even when every inset is zero. Switching view variants
    // when an on-screen keyboard appears would replace the page subtree and blur
    // its focused editor; zero-sized spacers keep its identity across that change.
    let framed = column((
        fixed_h(ins.top),
        row((
            fixed_w(ins.left),
            page_column.width(Length::Fill(1)),
            fixed_w(ins.right),
        ))
        .height(Length::Fill(1))
        .align(CrossAlign::Stretch),
        fixed_h(ins.bottom),
    ))
    .width(Length::Fill(1))
    .height(Length::Fill(1))
    .align(CrossAlign::Stretch)
    .background(backdrop);

    // The confirmation dialog: closed until the Delete button opens it.
    let confirm = named(
        wid::DIALOG,
        dialog(
            m.dialog_open,
            (
                text("Delete item?").title(),
                text("This cannot be undone."),
                row((
                    named(
                        wid::DIALOG_CANCEL,
                        styled(
                            Style::new().width(Length::Fill(1)),
                            button("Cancel").on_press(Msg::DialogCancel),
                        ),
                    ),
                    named(
                        wid::DIALOG_OK,
                        styled(
                            Style::new().width(Length::Fill(1)),
                            button("Delete").primary().on_press(Msg::DialogDelete),
                        ),
                    ),
                ))
                .gap(sp.md)
                .align(CrossAlign::Stretch),
            ),
        )
        .width(Length::Fixed(wide(300)))
        .padding(sp.lg)
        .gap(sp.md)
        .align(CrossAlign::Stretch)
        .on_dismiss(Msg::DialogDismiss),
    );
    // The sheet the Patterns page opens: out of the page, which scrolls and would cut it off, as the dialog is.
    let sheet = bottom_sheet(
        m.x.sheet_open,
        (
            text("Share").title(),
            button("Copy link").on_press(Msg::Sheet(false)),
        ),
    )
    .padding(sp.md)
    .gap(sp.sm)
    .on_dismiss(Msg::Sheet(false));
    // The command palette and the side sheet the Pickers page opens, out of the page for the same reason.
    let commands = pages::commands_for(m.x.palette_query.as_str());
    let palette = fusuma::command_palette(
        m.x.palette_open,
        m.x.palette_query.as_str(),
        |t| Msg::PaletteQuery(fusuma::InputText::new(t)),
        Msg::PalettePick(0),
        commands,
        0,
        |i| Msg::PalettePick(i as u8),
        Msg::CommandPalette(false),
    );
    let drawer = fusuma::side_sheet(
        m.x.drawer_open,
        false,
        (
            text("Menu").title(),
            button("Settings").on_press(Msg::Drawer(false)),
            button("Close").on_press(Msg::Drawer(false)),
        ),
    )
    .padding(sp.md)
    .gap(sp.sm)
    .on_dismiss(Msg::Drawer(false));
    let nav = fusuma::navigation_drawer(
        m.x.nav_open,
        &["Home", "Search", "Library", "Settings"],
        0,
        |_| Msg::NavDrawer(false),
        Msg::NavDrawer(false),
    );
    (framed, confirm, sheet, palette, drawer, nav)
}

/// A colour as `0xRRGGBB`.
fn rgb(c: fusuma::render::Color) -> u32 {
    u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
}

/// What the theme dropdown holds besides the mode.
#[derive(Clone, Copy)]
struct Parts {
    /// A watch: one list that scrolls.
    watch: bool,
    /// The designs too (a screen with no dropdown of their own).
    designs: bool,
}

/// The rows of the designs: the one that is on is marked, apart from the palette that is on.
fn design_rows<'a>(design: Design, xs: u32) -> impl View<Msg> + 'a {
    let rows: [_; Design::ALL.len()] = core::array::from_fn(|k| {
        wide_item(
            nth(wid::DESIGN_ROW0, k),
            Design::ALL[k].title(),
            design == Design::ALL[k],
            Msg::Design(k as u8),
        )
    });
    column(rows).gap(xs).align(CrossAlign::Stretch)
}

/// The dropdown of the designs (a wide screen): each starts with a palette of its own.
fn design_menu<'a>(m: &'a Model, xs: u32) -> impl View<Msg> + 'a {
    menu(
        m.design_open,
        wid::DESIGN_BUTTON,
        (section("Design"), design_rows(m.palette.design(), xs)),
    )
    .padding(xs)
    .gap(xs)
    .on_dismiss(Msg::DesignMenu(false))
}

/// The dropdown of the theme: System, Light and Dark, and the palettes of the design that is on, each with a dot in its
/// colour; on a phone the designs come first, and on a watch everything is one list that scrolls.
fn theme_menu<'a>(m: &'a Model, parts: Parts, xs: u32, menu_height: u32) -> impl View<Msg> + 'a {
    let design = m.palette.design();
    let modes: [_; 3] = core::array::from_fn(|k| {
        wide_item(
            nth(wid::THEME_ROW0, k),
            Mode::ALL[k].name(),
            m.mode == Mode::ALL[k],
            Msg::Mode(k as u8),
        )
    });
    let palettes = move |d: Design| {
        let columns: [_; 3] = core::array::from_fn(|chunk| {
            (chunk < palette_order(d).count().div_ceil(7)).then(|| {
                let rows: [_; 7] = core::array::from_fn(|k| {
                    palette_order(d).nth(chunk * 7 + k).map(|i| {
                        row((
                            widget(&effects::DOT, rgb(Palette::ALL[i].colors(m.dark).primary))
                                .width(Length::Fixed(16))
                                .height(Length::Fixed(16)),
                            wide_item(
                                nth(wid::PALETTE_ROW0, i),
                                PALETTE_NAMES[i],
                                Palette::ALL[i].name == m.palette.name,
                                Msg::Palette(i as u8),
                            ),
                        ))
                        .gap(xs)
                        .width(Length::Fill(1))
                        .align(CrossAlign::Center)
                    })
                });
                column(rows).gap(xs).width(Length::Fill(1))
            })
        });
        row(columns).gap(xs)
    };
    // A watch has no room for the groups side by side: one column that scrolls, the designs first and then the palettes
    // of the design that is on.
    let list = move |height: u32| {
        // Each kind of row is a column of its own: the rows of one parent are one choice.
        let palettes: [_; MAX_PALETTES] = core::array::from_fn(|k| {
            palette_order(design).nth(k).map(|i| {
                wide_item(
                    nth(wid::PALETTE_ROW0, i),
                    PALETTE_NAMES[i],
                    Palette::ALL[i].name == m.palette.name,
                    Msg::Palette(i as u8),
                )
            })
        });
        scroll((
            design_rows(design, xs),
            column(palettes).gap(xs).align(CrossAlign::Stretch),
        ))
        .height(Length::Fixed(height))
        .gap(xs)
        .align(CrossAlign::Stretch)
    };
    menu(
        m.theme_open,
        wid::THEME_BUTTON,
        (
            (!parts.watch).then(|| section("Mode")),
            row(modes).gap(xs),
            (parts.watch && m.theme_open).then(|| list(menu_height)),
            (!parts.watch && parts.designs).then(|| section("Design")),
            (!parts.watch && parts.designs).then(|| design_rows(design, xs)),
            (!parts.watch).then(|| section("Colours")),
            // Only the palettes of the design that is on, and only while the menu is open: a row is three nodes.
            (!parts.watch && m.theme_open).then(|| palettes(design)),
        ),
    )
    .padding(xs)
    .gap(xs)
    .on_dismiss(Msg::ThemeMenu(false))
}

/// How a page is laid out on this screen.
fn page_look(
    m: &Model,
    theme: &Theme,
    class: Class,
    compact: bool,
    micro: bool,
    scale: u32,
    rsp: fusuma::Responsive,
) -> pages::Look {
    let sp = theme.component_spacing();
    let cells = m.cells;
    let wide = |px: u32| {
        if cells {
            px / CELL_PX
        } else {
            scaled(px, scale)
        }
    };
    let tall = |px: u32| if cells { px / 20 } else { scaled(px, scale) };
    // A watch shows a few things at a time: the header names the page, and the extras are left out.
    let lite = class == Class::Watch;
    let list_h = tall(if lite { 150 } else { 260 });
    // In compact density keep the last visible row whole rather than clipping its label.
    let list_h = if theme.density == fusuma::Density::Compact {
        let pitch = theme.row().saturating_add(sp.xs).max(1);
        let rows = (list_h.saturating_add(sp.xs) / pitch).max(1);
        rows.saturating_mul(pitch).saturating_sub(sp.xs)
    } else {
        list_h
    };
    // Page cards keep their breathing room in compact Fusuma; controls still use component spacing.
    let fusuma_panels = !cells && m.palette.design() == Design::Fusuma;
    let panel_padding = if fusuma_panels {
        theme.spacing.md
    } else {
        sp.md
    };
    let panel_gap = if fusuma_panels { panel_padding } else { sp.sm };
    let gutter = if cells {
        sp.sm
    } else if fusuma_panels {
        panel_padding
    } else {
        rsp.gutter
    };
    pages::Look {
        compact,
        lite,
        micro,
        xs: sp.xs,
        sm: sp.sm,
        md: sp.md,
        lg: sp.lg,
        list_w: wide(360),
        list_h,
        avatar: if cells { 3 } else { scaled(44, scale) },
        reading_h: tall(if lite { 150 } else { 120 }),
        row_h: if theme.density == fusuma::Density::Compact {
            theme.row()
        } else {
            theme.row() + sp.sm
        },
        columns: if cells { 1 } else { rsp.columns },
        fusuma_panels,
        frost_floor: theme.decor.frost_floor != 0,
        panel_padding,
        panel_gap,
        gutter,
        card_w: if cells {
            0
        } else {
            let cols = u32::from(rsp.columns.min(2));
            let one = (rsp.content.saturating_sub(gutter * (cols - 1))) / cols;
            one.saturating_sub(2 * panel_padding + sp.md + 4)
        },
    }
}

/// The page on show: a box (one that scrolls, on a small screen or for a long page) holding the page's view. Another page
/// is another box, which comes in from the right.
struct PageView<'a> {
    m: &'a Model,
    look: pages::Look,
    scrolls: bool,
    padding: u32,
    gap: u32,
    /// How far a new page slides in, when pages slide.
    slide: Option<u32>,
}

/// Where a page's view goes: under a parent, as a new node, or onto the node it has.
#[derive(Clone, Copy)]
enum At {
    Build(Option<NodeId>),
    Rebuild(NodeId),
}

impl PageView<'_> {
    /// What tells one page's box from another's.
    fn key(&self) -> u32 {
        let at = Page::ALL
            .iter()
            .position(|p| *p == self.m.page)
            .unwrap_or(0);
        // A watch has no code under the page: its box is another one.
        (at as u32 + 1) | (u32::from(self.scrolls) << 8) | (u32::from(self.look.lite) << 9)
    }

    /// The box, around `children`.
    fn put<C: Children<Msg>, const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, Msg, N, K>,
        at: At,
        children: C,
    ) -> Result<NodeId, fusuma::BuildError> {
        // The box is made by hand, a window that scrolls or a plain column, so that the page's view is compiled once and
        // not once for each kind of box.
        let style = Style::new()
            .width(Length::Fill(1))
            .height(Length::Fill(1))
            .padding(self.padding)
            .gap(self.gap)
            .align(CrossAlign::Stretch)
            .background(Surface::Surface)
            .round(Round::Medium);
        match at {
            At::Build(parent) => {
                // A small screen shows a window onto the page, which scrolls: the pages are taller than a watch.
                let node = if self.scrolls {
                    cx.tree.scroll(parent, style)?
                } else {
                    cx.tree.column(parent, style)?
                };
                children.build_all(cx, node)?;
                Ok(node)
            }
            At::Rebuild(node) => {
                cx.tree.set_style(node, style);
                children.rebuild_all(cx, node);
                Ok(node)
            }
        }
    }

    /// `page` and, under it, its code.
    fn coded<C: Children<Msg>>(&self, page: C) -> impl Children<Msg> {
        code::with_code(self.look, self.m.page, self.m.x.code, page)
    }

    /// Every page is a view of the app's state.
    fn page<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, Msg, N, K>,
        at: At,
    ) -> Result<NodeId, fusuma::BuildError> {
        let (m, look) = (self.m, self.look);
        let mut extra = m.x;
        (extra.frost_blur, extra.frost_tint) = m.frost_values();
        let tag_names = m.x.tags.each_ref().map(fusuma::InputText::as_str);
        let s = pages::State {
            clicks: m.clicks,
            notify: m.notify,
            location: m.location,
            size: m.size,
            edges: m.edges,
            animate: m.animate,
            speed: m.speed,
            rtl: m.rtl,
            patterns: m.patterns,
            chosen: m.chosen,
            wifi: m.wifi,
            volume: m.volume,
            permille: m.permille(),
            running: m.running,
            typed: m.typed.as_str(),
            icon_query: m.icon_query.as_str(),
            city: m.x.city.as_str(),
            tags: &tag_names[..usize::from(m.x.tag_n)],
            tag_draft: m.x.tag_draft.as_str(),
            otp: m.x.otp.as_str(),
            tiles: &m.x.tiles,
            tab: m.tab,
            menu_open: m.menu_open,
            swipes: m.swipes,
            swiped: m.swiped,
            quantity: m.quantity,
            segment: m.segment,
            page_no: m.page_no,
            step: m.step,
            chips: m.chips,
            x: extra,
        };
        match m.page {
            Page::Home => self.put(cx, at, pages::home(look, s)),
            Page::Foundations => self.put(cx, at, self.coded(pages::foundations(look, s))),
            Page::Overview => self.put(cx, at, self.coded(pages::overview(look, s))),
            Page::Climate => self.put(cx, at, self.coded(pages::climate(look, s))),
            Page::AgentGrid => self.put(cx, at, self.coded(pages::agent_grid(look, s))),
            Page::AgentDetail => self.put(cx, at, self.coded(pages::agent_detail(look, s))),
            Page::AgentWatch => self.put(cx, at, self.coded(pages::agent_watch(look, s))),
            Page::Buttons => self.put(cx, at, self.coded(pages::buttons(look, s))),
            Page::Selection => self.put(cx, at, self.coded(pages::selection(look, s))),
            Page::List => self.put(cx, at, self.coded(pages::list(look, s))),
            Page::Progress => self.put(cx, at, self.coded(pages::progress_page(look, s))),
            Page::Controls => self.put(cx, at, self.coded(pages::controls(look, s))),
            Page::Text => self.put(cx, at, self.coded(pages::text_page(look, s))),
            Page::Shape => self.put(cx, at, self.coded(pages::shape_page(look, s))),
            Page::Elevation => self.put(cx, at, self.coded(pages::elevation(look, s))),
            Page::Typography => self.put(cx, at, self.coded(pages::typography(look, s))),
            Page::Icons => self.put(cx, at, self.coded(pages::icons_page(look, s))),
            Page::Navigation => self.put(cx, at, self.coded(pages::navigation(look, s))),
            Page::Reading => self.put(cx, at, self.coded(pages::reading(look, s))),
            Page::Components => self.put(cx, at, self.coded(pages::components(look, s))),
            Page::Data => self.put(cx, at, self.coded(pages::data(look, s))),
            Page::Effects => self.put(cx, at, self.coded(pages::effects(look, s))),
            Page::Motion => self.put(cx, at, self.coded(pages::motion(look, s))),
            Page::Images => self.put(cx, at, self.coded(pages::images(look, s))),
            Page::Vector => self.put(cx, at, self.coded(pages::vector(look, s))),
            Page::Charts => self.put(cx, at, self.coded(pages::charts(look, s))),
            Page::DateTime => self.put(cx, at, self.coded(pages::date_time(look, s))),
            Page::Interaction => self.put(cx, at, self.coded(pages::interaction(look, s))),
            Page::LongList => self.put(cx, at, self.coded(pages::long_list(look, s))),
            Page::Pickers => self.put(cx, at, self.coded(pages::pickers(look, s))),
            Page::Bars => self.put(cx, at, self.coded(pages::bars(look, s))),
            Page::Patterns => self.put(cx, at, self.coded(pages::patterns(look, s))),
        }
    }
}

impl fusuma::ViewMarker for PageView<'_> {}

impl View<Msg> for PageView<'_> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, Msg, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, fusuma::BuildError> {
        let node = self.page(cx, At::Build(parent))?;
        cx.tree.set_memo(node, self.key());
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, Msg, N, K>,
        node: NodeId,
    ) {
        if cx.tree.memo_of(node) == self.key() {
            let _ = self.page(cx, At::Rebuild(node));
            return;
        }
        // Another page: its box takes the place of the old one, and comes in from the right.
        let (parent, next) = (cx.tree.parent_of(node), cx.tree.next_sibling(node));
        cx.tree.remove(node);
        if let Ok(new) = self.build(cx, parent) {
            cx.tree.move_before(new, next);
            if let Some(distance) = self.slide {
                cx.tree.slide_in(new, fusuma::Edge::Right, distance);
            }
            cx.publish(node, new);
        }
    }
}

/// The showcase app: the [`Demo`] program and the tree it runs on.
#[derive(Debug)]
pub struct Showcase {
    app: Runner<Demo, NODES, HANDLERS>,
}

impl Showcase {
    /// The app for a screen of `width` x `height` pixels, on the first page, dark.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self::with(Model::new(), width, height)
    }

    /// The app for a text UI of `cols` x `rows` character cells: the same widgets and pages, laid out in cells
    /// (`Theme::CELLS`) and drawn with [`frame_cells`](Self::frame_cells).
    #[must_use]
    pub fn new_cells(cols: u32, rows: u32) -> Self {
        let mut model = Model::new();
        model.cells = true;
        Self::with(model, cols, rows)
    }

    fn with(model: Model, width: u32, height: u32) -> Self {
        let mut s = Self {
            app: Runner::with_state(model, width, height),
        };
        // The app knows its device from the start, and the tree is there for a host that looks before it draws.
        let device = *s.app.screen();
        s.send(Msg::Device(device));
        #[cfg(feature = "q2-label-probe")]
        if let Some(scale) = q2_label::requested_text_scale() {
            s.set_text_scale(scale);
        }
        s
    }

    /// Makes the tree match the state. In one place, and not inside what is compiled again for every renderer, so the
    /// code of the views is in the program once.
    #[inline(never)]
    fn settle(&mut self) {
        self.app.settle();
        let rtl = self.model().rtl;
        let backdrop = self.app.theme().decor.backdrop;
        self.app.tree_mut().set_rtl(rtl);
        self.app.tree_mut().set_backdrop(backdrop);
    }

    /// Asks for the colours `palette`: one of [`Palette::ALL`], as it is or with the main action of another (what
    /// `Palette::choose` gives). Colours made any other way are taken as the palette of that name.
    fn use_palette(&mut self, palette: Palette) {
        let Some(base) = Palette::ALL.iter().position(|p| p.name == palette.name) else {
            return;
        };
        let accent = fusuma::Accent::ALL
            .iter()
            .position(|a| {
                Palette::ALL[base] != palette && Palette::ALL[base].with_accent(a) == palette
            })
            .unwrap_or(255);
        self.send(Msg::UsePalette(base as u8, accent as u8));
    }

    /// Sends the app a message, as a widget would.
    pub fn send(&mut self, msg: Msg) {
        self.app.send(msg);
        self.settle();
    }

    /// Everything the app knows.
    #[must_use]
    pub const fn model(&self) -> &Model {
        self.app.state()
    }

    fn find(&self, id: Id) -> Option<NodeId> {
        self.app.tree().find(id)
    }

    fn env(&self) -> Env {
        self.app.env()
    }

    /// Lays out in cells and draws the page, dialogs and toasts into `sink` (a text UI's frame). Call
    /// [`App::tick`] first for the time that passed.
    pub fn frame_cells<S: fusuma::CellSink>(&mut self, sink: &mut S, cells: &fusuma::CellTheme) {
        self.settle();
        self.app.paint_cells(sink, cells);
    }

    /// The page on show.
    #[must_use]
    pub const fn page(&self) -> Page {
        self.model().page
    }

    /// The mode the person chose (System until they pick Light or Dark).
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.model().mode
    }

    /// Starts in a mode a host kept from the last run.
    pub fn set_start_mode(&mut self, mode: Mode) {
        if mode != self.model().mode {
            self.send(Msg::Mode(
                Mode::ALL.iter().position(|m| *m == mode).unwrap_or(0) as u8,
            ));
        }
    }

    /// Whether the dark theme is on.
    #[must_use]
    pub const fn is_dark(&self) -> bool {
        self.model().dark
    }

    /// The theme in use.
    #[must_use]
    pub const fn theme(&self) -> &Theme {
        self.app.theme()
    }

    /// The widget tree, for a host that wants to look at it (a test, a debugger).
    #[must_use]
    pub const fn tree(&self) -> &Tree<NODES> {
        self.app.tree()
    }

    /// The bounds of a node, for a host that taps by position.
    #[must_use]
    pub fn rect_of(&self, id: NodeId) -> Option<Rect> {
        self.tree().rect(id)
    }

    /// The sidebar entry of `page`.
    #[must_use]
    pub fn sidebar_item(&self, page: Page) -> Option<NodeId> {
        // The id is on the row (indent, the item in a column, badge): the entry is the item in the column.
        let row = self.find(nth(
            wid::SIDEBAR0,
            Page::ALL.iter().position(|&p| p == page)?,
        ))?;
        let tree = self.app.tree();
        let column = tree.children(row).nth(1)?;
        tree.first_child(column)
    }

    /// Opens the confirmation dialog, as the Delete button does.
    pub fn ask_delete(&mut self) {
        self.send(Msg::AskDelete);
    }

    /// The dialog, its Cancel button and its Delete button.
    #[must_use]
    pub fn dialog_nodes(&self) -> [Option<NodeId>; 3] {
        [
            self.find(wid::DIALOG),
            self.find(wid::DIALOG_CANCEL),
            self.find(wid::DIALOG_OK),
        ]
    }

    /// The Previous and Next buttons of the compact layout; `None` in the wide one.
    #[must_use]
    pub fn nav_buttons(&self) -> Option<(NodeId, NodeId)> {
        Some((self.find(wid::PREV)?, self.find(wid::NEXT)?))
    }

    /// Whether the compact layout (a watch or a phone) is on.
    #[must_use]
    pub fn is_compact(&self) -> bool {
        self.class().is_compact()
    }

    /// The class of screen the layout is made for.
    #[must_use]
    pub fn class(&self) -> Class {
        self.model().class(&self.env())
    }

    /// Watch: the tile that opens `page`; `None` when the grid is not showing.
    #[must_use]
    pub fn tile(&self, page: Page) -> Option<NodeId> {
        self.find(nth(wid::TILE0, Page::ALL.iter().position(|&p| p == page)?))
    }

    /// Watch: the back button of an open page.
    #[must_use]
    pub fn back_button(&self) -> Option<NodeId> {
        self.find(wid::BACK)
    }

    /// Watch: whether a page is open (else the tile grid shows).
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.model().open
    }

    /// The button that opens the theme dropdown.
    #[must_use]
    pub fn theme_button(&self) -> Option<NodeId> {
        self.find(wid::THEME_BUTTON)
    }

    /// A row of the theme dropdown: 0 is System, 1 is Light, 2 is Dark.
    #[must_use]
    pub fn theme_row(&self, i: usize) -> Option<NodeId> {
        (i < 3).then(|| self.find(nth(wid::THEME_ROW0, i)))?
    }

    /// The button that opens the design dropdown (a wide screen has one; the others have the theme button only).
    #[must_use]
    pub fn design_button(&self) -> Option<NodeId> {
        self.find(wid::DESIGN_BUTTON)
    }

    /// The colours in use.
    #[must_use]
    pub const fn palette(&self) -> &Palette {
        &self.model().palette
    }

    /// The widgets of the page on show, by role: for tests and demos that tap them.
    #[must_use]
    pub fn widgets(&self) -> Widgets {
        let id = |name: Id| self.find(name);
        let at = |base: Id, i: usize| self.find(nth(base, i));
        Widgets {
            click_me: id(wid::CLICK_ME),
            checks: [id(wid::CHECK0), id(wid::CHECK1), id(wid::CHECK2)],
            radios: [at(wid::RADIO0, 0), at(wid::RADIO0, 1), at(wid::RADIO0, 2)],
            items: core::array::from_fn(|i| at(wid::ITEM0, i)),
            list: id(wid::LIST),
            bar: id(wid::BAR),
            start: id(wid::START),
            reset: id(wid::RESET),
            delete: id(wid::DELETE),
            switch: id(wid::SWITCH),
            slider: id(wid::SLIDER),
            field: id(wid::FIELD),
            tabs: [at(wid::TAB0, 0), at(wid::TAB0, 1), at(wid::TAB0, 2)],
            menu_button: id(wid::MENU_BUTTON),
            menu: id(wid::MENU),
            menu_items: [
                at(wid::MENU_ITEM0, 0),
                at(wid::MENU_ITEM0, 1),
                at(wid::MENU_ITEM0, 2),
            ],
            toast: id(wid::TOAST),
            card: id(wid::CARD),
            reading: [id(wid::READING), id(wid::READING_TEXT)],
        }
    }

    /// Whether the progress bar is running.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.model().running
    }

    /// How many times the page's button was clicked.
    #[must_use]
    pub const fn clicks(&self) -> u32 {
        self.model().clicks
    }

    /// Whether this is a tiny board (a 128 px panel, a Micro form factor): a list and the keys, no palette switcher.
    #[must_use]
    pub fn micro(&self) -> bool {
        self.model().micro(&self.env())
    }

    /// The person's font size, in percent (50 to 400): the text and the controls grow, everything else stays. The page is laid out
    /// again with it.
    pub fn set_text_scale(&mut self, percent: u32) {
        self.app.set_text_scale(percent);
        self.settle();
    }

    /// Lays the whole app out right to left (rows start at the right); the pages and the state are kept.
    pub fn set_rtl(&mut self, rtl: bool) {
        self.send(Msg::Rtl(rtl));
    }

    /// The font size setting in percent.
    #[must_use]
    pub fn text_scale(&self) -> u32 {
        u32::from(self.env().text_scale)
    }

    /// What the platform said the device is (a plain screen until it says).
    #[must_use]
    pub const fn device(&self) -> fusuma::Screen {
        *self.app.screen()
    }

    /// The names of the pages, in the order of the sidebar (those the design leaves out too).
    pub fn page_names() -> impl Iterator<Item = &'static str> {
        Page::ALL.iter().map(|p| p.name())
    }

    /// Whether the design in use lists the page named `name`.
    #[must_use]
    pub fn has_page(&self, name: &str) -> bool {
        Page::ALL
            .iter()
            .find(|p| p.name().eq_ignore_ascii_case(name))
            .is_some_and(|p| self.sidebar_item(*p).is_some())
    }

    /// Uses design `k` of the design menu (0 is Fusuma).
    pub fn set_design(&mut self, k: u8) {
        self.send(Msg::Design(k));
    }

    /// Starts in a given look, for a host that takes it from its address or its settings: `page`, dark or light and a
    /// palette by name (what is not known is left alone), pages not sliding in, and the theme dropdown open.
    pub fn set_start(
        &mut self,
        page: Option<&str>,
        dark: Option<bool>,
        palette: Option<&str>,
        still: bool,
        open_menu: bool,
    ) {
        if still {
            self.send(Msg::Sliding(false));
        }
        if let Some(p) = palette.and_then(Palette::named) {
            self.use_palette(*p);
        }
        // Always dark or always light, even when it already is: the system's appearance, told after the start (a
        // browser's `prefers-color-scheme`), must not undo what the address asked for.
        if let Some(d) = dark {
            self.send(Msg::UseDark(d));
        }
        if let Some(p) =
            page.and_then(|n| Page::ALL.iter().find(|p| p.name().eq_ignore_ascii_case(n)))
        {
            self.choose_page(*p);
        }
        if open_menu {
            self.send(Msg::ThemeMenu(true));
        }
    }

    /// Shows only the page (no header, sidebar or status line): for a page that frames the gallery to show one part of it.
    pub fn set_embed(&mut self, on: bool) {
        self.send(Msg::Embed(on));
    }

    /// Everything is drawn again at the next frame (a new surface, a new theme).
    pub fn invalidate(&mut self) {
        self.app.invalidate();
    }

    /// Shows `page` (the layout that has a sidebar or a Previous and Next row; on a watch's tile grid it opens the
    /// page). For a host that picks a page by name.
    pub fn choose_page(&mut self, page: Page) {
        if self.class() == Class::Watch {
            self.send(Msg::Open(page));
        } else {
            self.send(Msg::Show(page));
        }
    }

    /// Shows `page`, as choosing it in the sidebar does (which scrolls, so a page far down is not always a visible item);
    /// on a watch, as its tile does.
    pub fn set_page(&mut self, page: Page) {
        self.choose_page(page);
    }

    /// A pointer event (a finger or a mouse) in screen pixels.
    pub fn pointer(&mut self, event: Pointer) {
        self.app.pointer(event);
        self.settle();
    }

    /// A key.
    pub fn key(&mut self, key: Key) {
        self.app.key(key);
        self.settle();
    }

    /// One pass of the screen's view over its nodes, with nothing changed: what a benchmark times. Not part of the app.
    #[doc(hidden)]
    pub fn view_pass(&mut self) {
        self.send(Msg::Idle);
    }

    /// One pass after a value the page shows changed (a count, a quantity). Not part of the app.
    #[doc(hidden)]
    pub fn view_pass_changed(&mut self) {
        self.send(Msg::Bench);
    }

    /// How many nodes the tree holds now. Not part of the app.
    #[doc(hidden)]
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.tree().len()
    }

    /// Whether the Navigation page's toast is on the screen.
    #[must_use]
    pub fn toast_shown(&self) -> bool {
        self.find(wid::TOAST)
            .is_some_and(|t| self.tree().is_toast_shown(t))
    }

    /// Milliseconds until time has to pass for something that is not moving (a toast that hides, a long press).
    #[must_use]
    pub fn deadline(&self) -> Option<u32> {
        self.app.deadline()
    }

    /// Time passes by `dt_ms`: animations run and the progress bar fills while it is running. Returns
    /// whether anything wants a frame.
    pub fn tick(&mut self, dt_ms: u32) -> bool {
        let moving = self.app.tick(dt_ms);
        self.settle();
        moving
    }

    /// Lays out the widgets without drawing, so a pointer event right after a change (a new page) finds
    /// them where they will be drawn. [`frame`](Self::frame) does this too.
    pub fn layout<M: fusuma::render::Measure>(&mut self, renderer: &M) {
        self.settle();
        self.app.layout(renderer);
    }

    /// Lays out and draws what changed since the last frame, onto `renderer` (whose surface is the whole
    /// screen). Returns the rectangle that was redrawn, or `None` when nothing had changed: the host
    /// only has to send that part to the display.
    ///
    /// # Errors
    /// The renderer's error.
    pub fn frame<R: Renderer>(&mut self, renderer: &mut R) -> Result<Option<Rect>, R::Error> {
        self.settle();
        #[cfg(feature = "q2-label-probe")]
        if q2_label::enabled() {
            std::eprintln!(
                "Q2 gallery frame text_scale_percent={} display_scale_percent={} design={:?} dark={}",
                self.text_scale(),
                self.env().scale(),
                self.model().palette.design(),
                self.model().dark
            );
            return fusuma::q2_label_probe::with_label_observer(q2_label::observe, || {
                self.app.paint(renderer)
            });
        }
        self.app.paint(renderer)
    }
}

#[cfg(feature = "q2-label-probe")]
mod q2_label {
    use fusuma::q2_label_probe::LabelDraw;
    use std::sync::OnceLock;

    // This is the existing gallery title card's actual label, not a second sample.
    pub(super) const SAMPLE: &str = "Inter Bold: titles";

    pub(super) fn enabled() -> bool {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("FUSUMA_Q2_PROBE").is_some())
    }

    // The existing probe variable also accepts e.g. `scale:150` for a controlled
    // gallery text-scale comparison; other values retain their old enable-only meaning.
    fn parse_text_scale(value: &str) -> Option<u32> {
        value
            .strip_prefix("scale:")?
            .parse()
            .ok()
            .filter(|n| (50..=400).contains(n))
    }

    pub(super) fn requested_text_scale() -> Option<u32> {
        std::env::var("FUSUMA_Q2_PROBE")
            .ok()
            .and_then(|s| parse_text_scale(&s))
    }

    #[cfg(test)]
    #[test]
    fn scale_recipe_requires_an_explicit_valid_value() {
        assert_eq!(parse_text_scale("scale:150"), Some(150));
        for value in ["1", "", "scale:49", "scale:401", "scale:no"] {
            assert_eq!(parse_text_scale(value), None);
        }
    }

    pub(super) fn observe(draw: LabelDraw<'_>) {
        if draw.original == SAMPLE {
            std::eprintln!(
                "Q2 gallery label draw_attempt original={:?} shown={:?} role={:?} style={:?} measured={:?} label_clip={:?} at={:?} theme_text={:?} theme_fonts={:?}",
                draw.original,
                draw.shown,
                draw.role,
                draw.style,
                draw.measured,
                draw.label_clip,
                draw.at,
                draw.theme.text,
                draw.theme.fonts
            );
        }
    }
}

impl App for Showcase {
    fn appearance(&mut self, dark: bool) {
        if dark != self.model().system_dark {
            self.send(Msg::System(dark));
        }
    }

    fn deadline(&self) -> Option<u32> {
        Showcase::deadline(self)
    }

    fn frame_rects(&self) -> &[Rect] {
        self.app.frame_rects()
    }

    fn changed(&self) -> Option<Rect> {
        self.app.changed()
    }

    fn redraw_all(&mut self) {
        self.app.redraw_all();
    }

    fn scrolls_at(&self, at: fusuma::render::Point, horizontal: bool, delta: i32) -> bool {
        self.tree().wheel_moves(at, horizontal, delta)
    }

    fn host_surfaces(&mut self, on: bool) {
        self.app.host_surfaces(on);
    }

    fn paint_over<R: Renderer>(
        &mut self,
        renderer: &mut R,
        id: u32,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.app.paint_over(renderer, id, region)
    }

    fn paint_overlays<R: Renderer>(
        &mut self,
        renderer: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.app.paint_overlays(renderer, region)
    }

    fn paint_topmost<R: Renderer>(
        &mut self,
        renderer: &mut R,
        region: Rect,
    ) -> Result<(), R::Error> {
        self.app.paint_topmost(renderer, region)
    }

    fn layers(&self) -> Option<fusuma::LayerPlan> {
        self.app.layers()
    }

    fn semantics(&self, visit: &mut dyn FnMut(&fusuma::Semantic<'_>)) {
        self.app.semantics(visit);
    }

    fn assist(&mut self, request: fusuma::Assist<'_>) -> fusuma::Assisted {
        let r = self.app.assist(request);
        self.settle();
        r
    }

    fn pointer(&mut self, event: Pointer) {
        Self::pointer(self, event);
    }

    fn key(&mut self, key: Key) {
        Self::key(self, key);
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        Self::tick(self, dt_ms)
    }

    fn text(&mut self, text: &str) {
        self.app.text(text);
        self.settle();
    }

    fn edit(&mut self, edit: fusuma::Edit) {
        self.app.edit(edit);
        self.settle();
    }

    fn preedit(&mut self, text: &str) {
        self.app.preedit(text);
    }

    fn editor_state(&self) -> Option<fusuma::EditorState<'_>> {
        self.app.editor_state()
    }

    fn editor_caret<M: fusuma::render::Measure>(
        &self,
        measure: &M,
        guard: fusuma::EditorGuard<'_>,
        offset: usize,
    ) -> Option<Rect> {
        self.app.editor_caret(measure, guard, offset)
    }

    fn editor_range_rects<M: fusuma::render::Measure>(
        &self,
        measure: &M,
        guard: fusuma::EditorGuard<'_>,
        range: core::ops::Range<usize>,
        out: &mut [Rect],
    ) -> Option<usize> {
        self.app.editor_range_rects(measure, guard, range, out)
    }

    fn editor_hit_test<M: fusuma::render::Measure>(
        &self,
        measure: &M,
        guard: fusuma::EditorGuard<'_>,
        point: fusuma::render::Point,
    ) -> Option<usize> {
        self.app.editor_hit_test(measure, guard, point)
    }

    fn editor_select(&mut self, guard: fusuma::EditorGuard<'_>, selection: (usize, usize)) -> bool {
        self.app.editor_select(guard, selection)
    }

    fn editor_replace(
        &mut self,
        guard: fusuma::EditorGuard<'_>,
        range: core::ops::Range<usize>,
        text: &str,
    ) -> bool {
        let changed = self.app.editor_replace(guard, range, text);
        if changed {
            self.settle();
        }
        changed
    }

    fn editor_preedit(
        &mut self,
        guard: fusuma::EditorGuard<'_>,
        text: &str,
        selection: (usize, usize),
    ) -> bool {
        self.app.editor_preedit(guard, text, selection)
    }

    fn wants_text(&self) -> bool {
        self.app.wants_text()
    }

    fn text_cursor(&self) -> Option<Rect> {
        self.app.text_cursor()
    }

    fn selected_text(&self) -> Option<&str> {
        self.app.selected_text()
    }

    fn palette(&mut self, palette: Palette) {
        // The colours are the app's own state: its dropdown changes them too.
        self.use_palette(palette);
    }

    fn density(&mut self, density: fusuma::Density) {
        self.send(Msg::Density(density));
        App::density(&mut self.app, density);
        self.settle();
    }

    fn screen(&mut self, screen: fusuma::Screen) {
        App::screen(&mut self.app, screen);
        self.settle();
    }

    fn shape(&mut self, shape: fusuma::Shape) {
        self.app.shape(shape);
        self.settle();
    }

    fn resized(&mut self, width: u32, height: u32, scale_percent: u32) {
        self.app.resized(width, height, scale_percent);
        self.settle();
    }

    fn frame<R: Renderer>(&mut self, renderer: &mut R) -> Result<Option<Rect>, R::Error> {
        Self::frame(self, renderer)
    }
}

/// The widgets of the page on show, by role. A field is `None` when another page is on show.
#[derive(Clone, Copy, Debug)]
pub struct Widgets {
    /// The Buttons page's primary button.
    pub click_me: Option<NodeId>,
    /// The Selection page's checkboxes.
    pub checks: [Option<NodeId>; 3],
    /// The Selection page's radio buttons.
    pub radios: [Option<NodeId>; 3],
    /// The List page's rows.
    pub items: [Option<NodeId>; 12],
    /// The List page's scrolling window.
    pub list: Option<NodeId>,
    /// The Progress page's bar.
    pub bar: Option<NodeId>,
    /// The Progress page's start/pause button.
    pub start: Option<NodeId>,
    /// The Progress page's reset button.
    pub reset: Option<NodeId>,
    /// The Buttons page's Delete button, which opens the dialog.
    pub delete: Option<NodeId>,
    /// The Controls page's switch.
    pub switch: Option<NodeId>,
    /// The Controls page's slider.
    pub slider: Option<NodeId>,
    /// The Navigation page's tabs.
    pub tabs: [Option<NodeId>; 3],
    /// The Navigation page's button that opens the menu.
    pub menu_button: Option<NodeId>,
    /// The Navigation page's menu and its rows.
    pub menu: Option<NodeId>,
    /// The rows of the menu.
    pub menu_items: [Option<NodeId>; 3],
    /// The Navigation page's toast.
    pub toast: Option<NodeId>,
    /// The Navigation page's card that listens for a swipe and a long press.
    pub card: Option<NodeId>,
    /// The Reading page's text view and its paragraph.
    pub reading: [Option<NodeId>; 2],
    /// The Text page's text field.
    pub field: Option<NodeId>,
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma::Icon;
    use fusuma::render::{Point, Probe};

    #[cfg(feature = "q2-label-probe")]
    #[test]
    fn q2_live_label_follows_gallery_theme_and_text_scale() {
        use fusuma::q2_label_probe::{LabelDraw, with_label_observer};
        use fusuma::render::{Size, TextStyle};
        use std::{cell::RefCell, string::String, vec::Vec};
        std::thread_local! {
            static SEEN: RefCell<Vec<(String, fusuma::TextRole, TextStyle, Size)>> = const { RefCell::new(Vec::new()) };
        }
        fn capture(draw: LabelDraw<'_>) {
            if draw.original == super::q2_label::SAMPLE {
                SEEN.with(|s| {
                    s.borrow_mut()
                        .push((draw.shown.into(), draw.role, draw.style, draw.measured))
                });
            }
        }
        fn draw(
            s: &mut Showcase,
            r: &mut fusuma::sumie::Rgba,
        ) -> (String, fusuma::TextRole, TextStyle, Size) {
            SEEN.with(|v| v.borrow_mut().clear());
            s.invalidate();
            with_label_observer(capture, || s.frame(r).unwrap());
            SEEN.with(|v| {
                v.borrow()
                    .last()
                    .cloned()
                    .expect("existing Typography title label was painted")
            })
        }
        // The external probe is deliberately off here so it does not install its own observer.
        assert!(
            !super::q2_label::enabled(),
            "unset FUSUMA_Q2_PROBE for this test"
        );
        let mut s = Showcase::new(1600, 1000);
        s.set_start(Some("Typography"), Some(false), None, true, false);
        let mut r = fusuma::sumie::new(1600, 1000).unwrap();
        let light = draw(&mut s, &mut r);
        assert_eq!(light.1, fusuma::TextRole::Title);
        assert_eq!(light.2.size, s.theme().text_style(light.1).size);
        assert_eq!(light.2.font, s.theme().text_style(light.1).font);
        assert_eq!(light.3, r.measure_text(&light.0, &light.2));
        s.set_start(None, Some(true), None, true, false);
        let dark = draw(&mut s, &mut r);
        assert_ne!(
            light.2.color, dark.2.color,
            "actual resolved paint color follows light/dark"
        );
        s.set_text_scale(150);
        let scaled = draw(&mut s, &mut r);
        assert!(
            scaled.2.size > dark.2.size,
            "actual resolved title size follows text scale"
        );
        assert_eq!(scaled.2.size, s.theme().text_style(scaled.1).size);
        assert_eq!(scaled.3, r.measure_text(&scaled.0, &scaled.2));
        s.set_design(1);
        let design = draw(&mut s, &mut r);
        assert_eq!(design.2.font, s.theme().text_style(design.1).font);
        assert_eq!(design.2.size, s.theme().text_style(design.1).size);
        assert_ne!(s.model().palette.design(), Design::Fusuma);
    }

    fn app() -> (Showcase, fusuma::sumie::Rgba) {
        let mut s = Showcase::new(1024, 600);
        s.send(Msg::Sliding(false));
        s.set_page(Page::Buttons);
        let mut r = fusuma::sumie::new(1024, 600).unwrap();
        assert!(s.frame(&mut r).unwrap().is_some());
        (s, r)
    }

    // Only the three full-design render tests use this comparison flag; ordinary tests keep the gallery default.
    fn comparison_density(s: &mut Showcase) {
        if std::env::var_os("FUSUMA_SHOWCASE_COMFORTABLE").is_some() {
            App::density(s, fusuma::Density::Comfortable);
        }
    }

    /// The first widget that shows `icon`: an arrow with no letter in it is found by what it draws.
    fn by_icon(s: &Showcase, icon: Icon) -> NodeId {
        s.tree()
            .semantics()
            .find(|n| n.icon == Some(icon))
            .map(|n| n.id)
            .unwrap_or_else(|| panic!("no {icon:?} on the page"))
    }

    fn tap_icon(s: &mut Showcase, r: &mut fusuma::sumie::Rgba, icon: Icon) {
        let id = by_icon(s, icon);
        s.app.tree_mut().focus(id);
        s.frame(r).unwrap();
        tap(s, id);
    }

    fn tap(s: &mut Showcase, id: NodeId) {
        let measure = fusuma::sumie::new(8, 8).unwrap();
        s.layout(&measure);
        let r = s.rect_of(id).unwrap();
        let p = Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            s.pointer(e);
        }
    }

    fn go(s: &mut Showcase, page: Page) {
        let id = s.sidebar_item(page).unwrap();
        // The sidebar scrolls: bring the entry into view first.
        let _ = s.app.tree_mut().focus(id);
        tap(s, id);
        assert_eq!(s.page(), page);
    }

    #[test]
    fn the_first_frame_draws_everything_and_the_second_nothing() {
        let (mut s, mut r) = app();
        assert_eq!(s.frame(&mut r).unwrap(), None);
        assert_eq!(s.page(), Page::Buttons);
        assert!(s.is_dark());
        let bg = s.theme().colors.background;
        assert_eq!(r.pixel(0, 0).unwrap(), bg);
    }

    #[test]
    fn regression_sidebar_scroll_cue_does_not_fade_labels() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Components);
        s.frame(&mut r).unwrap();
        let filter = s.find(wid::SIDE_FILTER).unwrap();
        let scroll = s.tree().next_sibling(filter).unwrap();
        let bounds = s.rect_of(scroll).unwrap();
        let pixels: std::vec::Vec<_> = (bounds.y..bounds.bottom())
            .flat_map(|y| (bounds.x..bounds.right()).map(move |x| (x, y)))
            .map(|(x, y)| r.pixel(x, y))
            .collect();
        s.app.tree_mut().set_scroll_cue(scroll, fusuma::Cue::Bar);
        s.frame(&mut r).unwrap();
        let bar_pixels: std::vec::Vec<_> = (bounds.y..bounds.bottom())
            .flat_map(|y| (bounds.x..bounds.right()).map(move |x| (x, y)))
            .map(|(x, y)| r.pixel(x, y))
            .collect();
        assert_eq!(
            pixels, bar_pixels,
            "sidebar should use a bar without an overlaid fade"
        );
    }

    #[test]
    fn regression_sidebar_gap_has_no_line_at_rest() {
        let (mut s, mut r) = app();
        let sidebar = s.tree().parent(s.find(wid::SIDE_FILTER).unwrap()).unwrap();
        let splitter = s.tree().next_sibling(sidebar).unwrap();
        let rect = s.rect_of(splitter).unwrap();
        let gap = Point::new(rect.x + (rect.w / 2) as i32, rect.y + (rect.h / 2) as i32);
        assert_eq!(r.pixel(gap.x, gap.y), Some(s.theme().colors.background));
        s.pointer(Pointer::Move(gap));
        s.frame(&mut r).unwrap();
        assert_eq!(r.pixel(gap.x, gap.y), Some(s.theme().colors.primary_hover));
        s.pointer(Pointer::Leave);
        s.frame(&mut r).unwrap();
        assert_eq!(r.pixel(gap.x, gap.y), Some(s.theme().colors.background));
    }

    #[test]
    fn the_whole_app_fits_in_the_tree_on_every_page() {
        let (mut s, mut r) = app();
        for p in Page::ALL {
            go(&mut s, p);
            s.frame(&mut r).unwrap();
            assert!(
                s.tree().len() < NODES,
                "{p:?}: {} of {NODES}",
                s.tree().len()
            );
        }
    }

    #[test]
    fn clicking_counts_and_does_not_redraw_the_header_or_the_sidebar() {
        let (mut s, mut r) = app();
        let w = s.widgets().click_me.unwrap();
        tap(&mut s, w);
        tap(&mut s, w);
        assert_eq!(s.clicks(), 2);
        let region = s.frame(&mut r).unwrap().unwrap();
        // Damage is one bounding rectangle, so it spans from the button to the status line at the
        // bottom (and the status line sits under the sidebar, so it is as wide as the screen); the header is outside.
        assert!(region.y >= 100, "{region:?}");
        assert_eq!(s.frame(&mut r).unwrap(), None, "and then nothing is left");
    }

    #[test]
    fn choosing_a_page_swaps_the_content_and_says_so() {
        let (mut s, _) = app();
        go(&mut s, Page::Selection);
        assert!(s.widgets().radios[0].is_some() && s.widgets().click_me.is_none());
        go(&mut s, Page::Progress);
        assert!(s.widgets().bar.is_some() && s.widgets().radios[0].is_none());
        let status = s.tree().text(s.find(wid::STATUS).unwrap()).unwrap();
        assert_eq!(status, "Page: Progress");
    }

    #[test]
    fn radios_and_the_list_report_what_was_chosen() {
        let (mut s, _) = app();
        go(&mut s, Page::Selection);
        let w = s.widgets();
        tap(&mut s, w.radios[2].unwrap());
        assert_eq!(
            s.tree()
                .text(s.tree().find(pages::wid::RADIO_LABEL).unwrap()),
            Some("Size: Large")
        );
        assert!(
            s.tree().is_checked(w.radios[2].unwrap()) && !s.tree().is_checked(w.radios[1].unwrap())
        );
        tap(&mut s, w.checks[1].unwrap());
        assert_eq!(
            s.tree().text(s.find(wid::STATUS).unwrap()),
            Some("Location on")
        );
        tap(&mut s, w.checks[2].unwrap());
        assert!(
            !s.tree().is_checked(w.checks[2].unwrap()),
            "the disabled one stays off"
        );
        go(&mut s, Page::List);
        let w = s.widgets();
        tap(&mut s, w.items[3].unwrap());
        assert_eq!(
            s.tree()
                .text(s.tree().find(pages::wid::LIST_LABEL).unwrap()),
            Some("Chosen: Dune")
        );
    }

    #[test]
    fn the_progress_bar_runs_pauses_resets_and_stops_at_the_end() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Progress);
        let w = s.widgets();
        assert_eq!(s.tree().progress_value(w.bar.unwrap()), Some(0));
        tap(&mut s, w.start.unwrap());
        assert!(s.is_running());
        s.tick(4000);
        assert_eq!(s.tree().progress_value(w.bar.unwrap()), Some(500));
        assert_eq!(
            s.tree().text(s.tree().find(pages::wid::BAR_LABEL).unwrap()),
            Some("50%")
        );
        tap(&mut s, w.start.unwrap());
        s.tick(1000);
        assert_eq!(s.tree().progress_value(w.bar.unwrap()), Some(500), "paused");
        tap(&mut s, w.start.unwrap());
        s.tick(60_000);
        assert_eq!(s.tree().progress_value(w.bar.unwrap()), Some(1000));
        assert!(!s.is_running(), "stops at the end");
        assert_eq!(s.tree().text(w.start.unwrap()), Some("Start"));
        s.frame(&mut r).unwrap();
        tap(&mut s, w.reset.unwrap());
        assert_eq!(s.tree().progress_value(w.bar.unwrap()), Some(0));
        tap(&mut s, w.start.unwrap());
        s.tick(1);
        assert!(s.is_running(), "a finished bar starts again from zero");
    }

    #[test]
    fn progress_survives_a_page_change() {
        let (mut s, _) = app();
        go(&mut s, Page::Progress);
        let target = s.widgets().start.unwrap();
        tap(&mut s, target);
        s.tick(2000);
        go(&mut s, Page::Buttons);
        s.tick(2000);
        go(&mut s, Page::Progress);
        assert_eq!(s.tree().progress_value(s.widgets().bar.unwrap()), Some(500));
        assert_eq!(s.tree().text(s.widgets().start.unwrap()), Some("Pause"));
    }

    #[test]
    fn the_theme_button_switches_and_repaints_everything() {
        let (mut s, mut r) = app();
        let dark_bg = s.theme().colors.background;
        let target = s.theme_button().unwrap();
        tap(&mut s, target);
        assert!(s.is_dark(), "opening the dropdown changes nothing");
        assert!(s.tree().is_menu_open(s.find(wid::THEME_MENU).unwrap()));
        let light = s.theme_row(1).unwrap();
        tap(&mut s, light);
        assert!(!s.is_dark());
        assert!(
            !s.tree().is_menu_open(s.find(wid::THEME_MENU).unwrap()),
            "choosing closes it"
        );
        let region = s.frame(&mut r).unwrap().unwrap();
        assert_eq!(region, Rect::new(0, 0, 1024, 600));
        let light_bg = s.theme().colors.background;
        assert_ne!(dark_bg, light_bg);
        assert_eq!(r.pixel(0, 0).unwrap(), light_bg);
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Washi \u{b7} Light")
        );
        assert!(
            s.tree().is_checked(s.theme_row(1).unwrap())
                && !s.tree().is_checked(s.theme_row(0).unwrap())
        );
    }

    #[test]
    fn the_palette_button_steps_through_every_palette_and_keeps_dark_or_light() {
        let (mut s, mut r) = app();
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Washi \u{b7} System")
        );
        // The button steps through the palettes of the design that is on; a design row switches the design.
        let mut want_all: std::vec::Vec<&str> = Palette::ALL
            .iter()
            .filter(|p| p.design() == Design::Fusuma)
            .map(|p| p.name)
            .collect();
        let at = want_all.iter().position(|n| *n == "washi").unwrap();
        want_all.rotate_left(at + 1);
        want_all.push("cyberdeck");
        want_all.extend(
            Palette::ALL
                .iter()
                .filter(|p| p.design() == Design::Cyberdeck)
                .skip(1)
                .map(|p| p.name),
        );
        want_all.push("cyberdeck");
        for want in want_all {
            if want == "cyberdeck" && s.palette().design() == Design::Fusuma {
                choose_design(&mut s, Design::Cyberdeck);
                assert_eq!(s.palette().name, want);
                continue;
            }
            next_palette(&mut s);
            assert_eq!(s.palette().name, want);
            assert!(s.is_dark(), "the palette does not switch dark and light");
            let p = Palette::named(want).unwrap();
            assert_eq!(s.theme().colors, p.dark);
            let region = s.frame(&mut r).unwrap().unwrap();
            assert_eq!(
                region,
                Rect::new(0, 0, 1024, 600),
                "{want}: everything repaints"
            );
            assert_eq!(r.pixel(0, 0).unwrap(), p.dark.background, "{want}");
        }
        choose_design(&mut s, Design::Fusuma);
        next_palette(&mut s);
        toggle_theme(&mut s);
        assert_eq!(s.theme().colors, Palette::WASHI_INDIGO.light, "light washi");
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Washi Indigo \u{b7} Light")
        );
    }

    #[test]
    fn on_a_watch_the_designs_and_palettes_are_rows_of_the_dropdown_not_a_tile() {
        let (mut s, mut r) = watch();
        // The home screen is the pages only: every tile is a page.
        let tiles = Page::ALL.iter().filter(|p| s.tile(**p).is_some()).count();
        assert!(tiles > 0);
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Washi \u{b7} System")
        );
        // The dropdown has the two designs and the palettes of the one that is on, in a list that scrolls.
        let button = s.theme_button().unwrap();
        tap(&mut s, button);
        s.frame(&mut r).unwrap();
        for i in 0..2 {
            assert!(s.find(nth(wid::DESIGN_ROW0, i)).is_some(), "design {i}");
        }
        assert!(
            s.tree()
                .is_checked(s.find(nth(wid::DESIGN_ROW0, 0)).unwrap()),
            "the design that is on is marked, apart from the palette that is on"
        );
        let rows = |s: &Showcase| {
            (0..Palette::ALL.len())
                .filter(|i| s.find(nth(wid::PALETTE_ROW0, *i)).is_some())
                .count()
        };
        assert_eq!(rows(&s), palette_order(Design::Fusuma).count());
        // A palette row switches the palette and closes the menu; the button names it.
        if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
            let png = fusuma::sumie::png(&r).unwrap();
            std::fs::write(std::format!("{dir}/watch-theme-menu.png"), png).unwrap();
        }
        let ocean = Palette::ALL.iter().position(|p| p.name == "ocean").unwrap();
        let row = s.find(nth(wid::PALETTE_ROW0, ocean)).unwrap();
        s.app.tree_mut().scroll_to(row, 0);
        s.send(Msg::Palette(ocean as u8));
        assert_eq!(s.palette().name, "ocean");
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Ocean \u{b7} System")
        );
        assert!(!s.is_open(), "it switches colours, it opens no page");
        // Cyberdeck is a row too, and brings its own palettes.
        let button = s.theme_button().unwrap();
        tap(&mut s, button);
        s.frame(&mut r).unwrap();
        let cyber = s.find(nth(wid::DESIGN_ROW0, 1)).unwrap();
        s.app.tree_mut().focus(cyber);
        s.send(Msg::Design(1));
        assert_eq!(s.palette().design(), Design::Cyberdeck);
        assert_eq!(s.tile(Page::Elevation), None, "Cyberdeck has no such page");
        let button = s.theme_button().unwrap();
        tap(&mut s, button);
        s.frame(&mut r).unwrap();
        assert_eq!(rows(&s), palette_order(Design::Cyberdeck).count());
        assert!(rows(&s) <= MAX_PALETTES);
        assert!(palette_order(Design::Fusuma).count() <= MAX_PALETTES);
    }

    #[test]
    fn the_settings_palette_is_the_one_drawn_from_the_start() {
        let (mut s, mut r) = app();
        let green = Palette::choose(Some("petrol"), Some("forest")).unwrap();
        App::palette(&mut s, green);
        s.frame(&mut r).unwrap();
        assert_eq!(r.pixel(0, 0).unwrap(), Palette::PETROL.dark.background);
        assert_eq!(s.theme().colors.primary, Palette::FOREST.dark.primary);
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Petrol \u{b7} System")
        );
    }

    #[test]
    fn a_section_row_folds_its_pages_away_and_opens_them_again() {
        let (mut s, mut r) = app();
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Effects).is_some());
        // Effects is the second section; its row sends the bit of it.
        s.send(Msg::FoldRow(1));
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Effects).is_none(), "folded away");
        assert!(s.sidebar_item(Page::Buttons).is_some(), "the others stay");
        s.send(Msg::FoldRow(1));
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Effects).is_some(), "opened again");
        // A group of Foundations folds on its own.
        s.send(Msg::FoldRow(9 + 1));
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Shape).is_none());
        assert!(s.sidebar_item(Page::Typography).is_some());
    }

    #[test]
    fn the_filter_lists_only_the_pages_it_matches_and_opens_what_was_folded() {
        let (mut s, mut r) = app();
        s.frame(&mut r).unwrap();
        s.send(Msg::FoldRow(9 + 1));
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Shape).is_none(), "folded away");
        s.send(Msg::SideFilter(fusuma::InputText::new("shape")));
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Shape).is_some(), "a filter opens it");
        assert!(s.sidebar_item(Page::Typography).is_none(), "not a match");
        assert!(s.sidebar_item(Page::Buttons).is_none());
        s.send(Msg::SideFilter(fusuma::InputText::new("BUTT")));
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Buttons).is_some(), "whatever the case");
        s.send(Msg::SideFilter(fusuma::InputText::new("")));
        s.frame(&mut r).unwrap();
        assert!(
            s.sidebar_item(Page::Typography).is_some(),
            "empty: all again"
        );
    }

    #[test]
    fn every_part_a_jump_row_names_is_on_its_page() {
        for p in Page::ALL {
            let (mut s, mut r) = app();
            go(&mut s, p);
            s.frame(&mut r).unwrap();
            let content = s.find(wid::CONTENT).unwrap();
            for part in p.parts() {
                assert!(
                    s.tree().find_text(content, part).is_some(),
                    "no '{part}' on the {} page",
                    p.name()
                );
            }
        }
    }

    #[test]
    fn a_jump_row_scrolls_the_page_to_its_part() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Effects);
        s.frame(&mut r).unwrap();
        let content = s.find(wid::CONTENT).unwrap();
        assert_eq!(s.tree().scroll_offset(content), Some(0));
        let last = Page::Effects.parts().len() - 1;
        for part in Page::Effects.parts() {
            assert!(
                s.tree().find_text(content, part).is_some(),
                "no '{part}' on the Effects page"
            );
        }
        s.send(Msg::Jump(last as u8));
        s.frame(&mut r).unwrap();
        assert!(
            s.tree().scroll_offset(content).unwrap() > 100,
            "the page moved down to {}: {:?} {:?} max {:?}",
            Page::Effects.parts()[last],
            s.tree()
                .find_text(content, "Textures")
                .and_then(|t| s.tree().rect(t)),
            s.tree().rect(content),
            s.tree().scroll_max(content)
        );
        // The jump rows are under the page on show only.
        go(&mut s, Page::Buttons);
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Buttons).is_some());
    }

    #[test]
    fn the_keyboard_drives_the_whole_app() {
        let (mut s, _) = app();
        s.key(Key::Next);
        assert_eq!(
            s.tree().focused(),
            s.design_button(),
            "the header comes first, the design before the theme"
        );
        s.key(Key::Next);
        assert_eq!(s.tree().focused(), s.theme_button());
        // The sidebar's collapse button, the filter box, the section row and its Tokens group row come before the first page.
        s.key(Key::Next);
        assert_eq!(s.tree().focused(), s.find(wid::SIDE_TOGGLE));
        s.key(Key::Next);
        assert_eq!(s.tree().focused(), s.find(wid::SIDE_FILTER));
        s.key(Key::Next);
        s.key(Key::Next);
        s.key(Key::Next);
        s.key(Key::Next);
        assert_eq!(s.tree().focused(), s.sidebar_item(Page::Foundations));
        // Down walks the rows, the section and group rows among the pages.
        let mut downs = 0;
        while s.tree().focused() != s.sidebar_item(Page::Selection) {
            s.key(Key::Down);
            downs += 1;
            assert!(downs < 60, "Selection is in the list");
        }
        s.key(Key::Activate);
        assert_eq!(s.page(), Page::Selection);
    }

    #[test]
    fn every_page_draws_in_both_themes_and_the_png_is_written_when_asked() {
        for dark in [true, false] {
            for p in Page::ALL {
                let (mut s, mut r) = app();
                if !dark {
                    toggle_theme(&mut s);
                }
                go(&mut s, p);
                s.frame(&mut r).unwrap();
                assert_eq!(r.pixel(1023, 599).unwrap(), s.theme().colors.background);
                if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
                    let name = std::format!(
                        "{dir}/showcase-{}-{}.png",
                        if dark { "dark" } else { "light" },
                        p.name()
                    );
                    std::fs::write(name, fusuma::sumie::png(&r).unwrap()).unwrap();
                }
            }
        }
    }

    /// With the code open, every part and every tab of every page draws, within the node budget, in both designs.
    #[cfg(feature = "code")]
    #[test]
    fn the_code_of_every_part_of_every_page_draws() {
        for design in [0u8, 1] {
            for p in Page::ALL {
                let (mut s, mut r) = app();
                go(&mut s, p);
                s.send(Msg::Design(design));
                s.send(pages::PageMsg::Code);
                for part in 0..code::parts_of(p).len() {
                    s.send(pages::PageMsg::CodePart(part as u8));
                    let tabs =
                        code::find(p.name(), code::parts_of(p)[part]).map_or(1, |sn| sn.tabs.len());
                    for tab in 0..tabs {
                        s.send(pages::PageMsg::CodeTab(tab as u8));
                        s.frame(&mut r).unwrap();
                        assert!(
                            s.tree().len() < NODES,
                            "{} part {part} tab {tab}: {} nodes",
                            p.name(),
                            s.tree().len()
                        );
                    }
                }
            }
        }
    }

    /// The Code row of the sidebar opens the panel and scrolls to it; a page change closes it.
    #[cfg(feature = "code")]
    #[test]
    fn the_code_opens_from_the_sidebar_and_is_shut_on_the_next_page() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Buttons);
        s.frame(&mut r).unwrap();
        let content = s.find(wid::CONTENT).unwrap();
        assert!(
            s.tree().find_text(content, code::HEADING).is_some(),
            "the heading is there"
        );
        assert!(
            s.tree().find(pages::wid::CODE_TAB0).is_none(),
            "the code is shut"
        );
        s.send(Msg::JumpToCode);
        s.frame(&mut r).unwrap();
        assert!(
            s.tree().find(pages::wid::CODE_TAB0).is_some(),
            "the code is open"
        );
        if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
            // Wheel the page down to the panel.
            let content_id = s.find(wid::CONTENT).unwrap();
            let content = s.rect_of(content_id).unwrap();
            let head = s.tree().find_text(content_id, code::HEADING).unwrap();
            let by = s.rect_of(head).unwrap().y - content.y - 20;
            s.pointer(Pointer::Wheel(
                Point::new(content.x + 40, content.y + 40),
                by,
            ));
            s.frame(&mut r).unwrap();
            assert!(
                s.tree().scroll_offset(s.find(wid::CONTENT).unwrap()) > Some(0),
                "the page scrolled"
            );
            std::fs::write(
                std::format!("{dir}/code-buttons.png"),
                fusuma::sumie::png(&r).unwrap(),
            )
            .unwrap();
        }
        go(&mut s, Page::Controls);
        s.frame(&mut r).unwrap();
        assert!(s.tree().find(pages::wid::CODE_TAB0).is_none(), "shut again");
    }

    #[test]
    fn the_controls_page_has_a_working_switch_and_slider() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Controls);
        let w = s.widgets();
        let (sw, sl) = (w.switch.unwrap(), w.slider.unwrap());
        assert!(s.tree().is_checked(sw));
        tap(&mut s, sw);
        assert!(!s.tree().is_checked(sw));
        assert_eq!(
            s.tree().text(s.find(wid::STATUS).unwrap()),
            Some("Wi-Fi off")
        );
        s.frame(&mut r).unwrap();
        let rect = s.rect_of(sl).unwrap();
        let y = rect.y + (rect.h / 2) as i32;
        s.pointer(Pointer::Down(Point::new(rect.x + rect.w as i32 - 2, y)));
        s.pointer(Pointer::Up(Point::new(rect.x + rect.w as i32 - 2, y)));
        assert_eq!(s.tree().slider_value(sl), Some(1000));
        assert_eq!(
            s.tree()
                .text(s.tree().find(pages::wid::SLIDER_LABEL).unwrap()),
            Some("Volume: 100%")
        );
        go(&mut s, Page::Buttons);
        go(&mut s, Page::Controls);
        assert_eq!(
            s.tree().slider_value(s.widgets().slider.unwrap()),
            Some(1000),
            "the value is kept"
        );
        s.key(Key::Next);
        let slider = s.widgets().slider.unwrap();
        s.app.tree_mut().focus(slider);
        s.key(Key::Left);
        assert_eq!(
            s.tree().slider_value(s.widgets().slider.unwrap()),
            Some(950)
        );
    }

    /// The page on a big screen, drawn, with the rectangle of what is named `name` (the first, in document order).
    fn on_desktop(page: Page, name: &str) -> (Showcase, fusuma::render::Rect) {
        let mut s = Showcase::new(1280, 800);
        s.send(Msg::Sliding(false));
        s.set_page(page);
        let mut r = fusuma::sumie::new(1280, 800).unwrap();
        s.frame(&mut r).unwrap();
        let id = s
            .tree()
            .semantics()
            .find(|n| n.name == name)
            .unwrap_or_else(|| panic!("{name} is not on the {page:?} page"))
            .id;
        let rect = s.tree().rect(id).unwrap();
        (s, rect)
    }

    #[test]
    fn the_arrows_are_icons_a_screen_reader_can_name_not_letters() {
        // The split button's more, the pager's and the pagination's arrows, the tree's fold: each is an icon with no text.
        let (s, _) = on_desktop(Page::Buttons, "Send");
        assert!(
            s.tree()
                .semantics()
                .any(|n| n.icon == Some(Icon::ChevronDown) && n.name.is_empty())
        );
        let (s, _) = on_desktop(Page::Components, "Next step");
        for icon in [Icon::ChevronLeft, Icon::ChevronRight] {
            assert!(
                s.tree()
                    .semantics()
                    .any(|n| n.icon == Some(icon) && n.name.is_empty()),
                "{icon:?}"
            );
        }
        let (s, _) = on_desktop(Page::Pickers, "lib.rs");
        assert!(
            s.tree()
                .semantics()
                .filter(|n| n.icon == Some(Icon::ChevronDown) && n.name.is_empty())
                .count()
                >= 1
        );
    }

    #[test]
    fn regression_otp_boxes_follow_density_after_a_theme_update() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Pickers);
        for density in [fusuma::Density::Compact, fusuma::Density::Comfortable] {
            App::density(&mut s, density);
            s.frame(&mut r).unwrap();
            let title = s
                .tree()
                .find_text(s.find(wid::CONTENT).unwrap(), "One-time code")
                .unwrap();
            let heading = s.tree().parent(s.tree().parent(title).unwrap()).unwrap();
            let card = s.tree().parent(heading).unwrap();
            let digit = s
                .tree()
                .semantics()
                .find(|n| {
                    if n.name != "4" {
                        return false;
                    }
                    let mut ancestor = s.tree().parent(n.id);
                    while let Some(node) = ancestor {
                        if node == card {
                            return true;
                        }
                        ancestor = s.tree().parent(node);
                    }
                    false
                })
                .unwrap()
                .id;
            let cell = s.tree().parent(digit).unwrap();
            let rect = s.rect_of(cell).unwrap();
            assert_eq!(
                (rect.w, rect.h),
                (s.theme().control(), s.theme().control()),
                "{density:?}"
            );
        }
    }

    #[test]
    fn regression_component_tiles_share_a_row_and_size_at_both_densities() {
        for density in [fusuma::Density::Compact, fusuma::Density::Comfortable] {
            let (mut s, mut r) = app();
            App::density(&mut s, density);
            go(&mut s, Page::Components);
            s.frame(&mut r).unwrap();
            let tile = |name| {
                let title = s.tree().semantics().find(|n| n.name == name).unwrap().id;
                s.rect_of(s.tree().parent(title).unwrap()).unwrap()
            };
            let (wall, agents) = (tile("Wall Panel"), tile("Agents Deck"));
            assert_eq!(
                (wall.y, wall.w, wall.h),
                (agents.y, agents.w, agents.h),
                "{density:?}"
            );
            assert!(agents.x >= wall.right(), "{density:?}: {wall:?} {agents:?}");
        }
    }

    #[test]
    fn regression_panel_padding_and_gap_follow_the_same_token() {
        for density in [fusuma::Density::Compact, fusuma::Density::Comfortable] {
            let (mut s, mut r) = app();
            App::density(&mut s, density);
            go(&mut s, Page::List);
            s.frame(&mut r).unwrap();
            let tree = s.tree();
            let list = tree.find(pages::wid::LIST).unwrap();
            let content = tree.parent(list).unwrap();
            let card = tree.parent(content).unwrap();
            let heading = tree.first_child(card).unwrap();
            let label = tree.find(pages::wid::LIST_LABEL).unwrap();
            let title = tree
                .rect(tree.find_text(heading, "Items").unwrap())
                .unwrap();
            let (card, heading, list, label) = (
                tree.rect(card).unwrap(),
                tree.rect(heading).unwrap(),
                tree.rect(list).unwrap(),
                tree.rect(label).unwrap(),
            );
            let space = s.theme().spacing.md as i32;
            assert_eq!(heading.x - card.x, space, "{density:?}");
            assert_eq!(heading.y - card.y, space, "{density:?}");
            assert_eq!(list.y - heading.bottom(), space, "{density:?}");
            assert_eq!(label.y - list.bottom(), space, "{density:?}");
            assert!(title.y - card.y > list.y - heading.bottom(), "{density:?}");
        }
    }

    #[cfg(not(feature = "box-model"))]
    #[test]
    fn regression_featureless_heading_inset_follows_design() {
        for design in [Design::Fusuma, Design::Cyberdeck, Design::Glass] {
            let (mut s, mut r) = app();
            choose_design(&mut s, design);
            go(&mut s, Page::List);
            s.frame(&mut r).unwrap();
            let tree = s.tree();
            let list = tree.find(pages::wid::LIST).unwrap();
            let card = tree.parent(tree.parent(list).unwrap()).unwrap();
            let heading = tree.first_child(card).unwrap();
            let inset = tree.first_child(heading).unwrap();
            assert_eq!(
                tree.rect(inset).unwrap().h,
                if design == Design::Fusuma {
                    s.theme().spacing.xs
                } else {
                    0
                },
                "{design:?}"
            );
        }
    }

    #[test]
    fn compact_list_does_not_cut_a_visible_row() {
        let (mut s, mut r) = app();
        go(&mut s, Page::List);
        s.frame(&mut r).unwrap();
        assert_eq!(s.theme().density, fusuma::Density::Compact);
        let widgets = s.widgets();
        let window = s.rect_of(widgets.list.unwrap()).unwrap();
        for id in widgets.items.into_iter().flatten() {
            let row = s.rect_of(id).unwrap();
            if row.y < window.bottom() && row.bottom() > window.y {
                assert!(
                    row.y >= window.y && row.bottom() <= window.bottom(),
                    "{row:?} in {window:?}"
                );
            }
        }
    }

    #[test]
    fn host_density_survives_theme_and_page_changes() {
        let (mut s, _) = app();
        assert_eq!(s.theme().density, fusuma::Density::Compact);
        App::density(&mut s, fusuma::Density::Comfortable);
        assert_eq!(s.theme().density, fusuma::Density::Comfortable);
        go(&mut s, Page::Controls);
        toggle_theme(&mut s);
        assert_eq!(s.theme().density, fusuma::Density::Comfortable);
        App::density(&mut s, fusuma::Density::Compact);
        assert_eq!(s.theme().control(), 32);
        assert_eq!(s.theme().row(), 36);
    }

    #[test]
    fn gallery_keeps_touch_devices_comfortable_without_a_host_override() {
        for form in [
            fusuma::FormFactor::Micro,
            fusuma::FormFactor::Panel,
            fusuma::FormFactor::Watch,
            fusuma::FormFactor::Phone,
            fusuma::FormFactor::Tablet,
        ] {
            let mut s = Showcase::new(1024, 600);
            App::screen(
                &mut s,
                fusuma::Screen::new(1024, 600).with_form_factor(form),
            );
            assert_eq!(s.theme().density, fusuma::Density::Comfortable, "{form:?}");
        }
    }

    #[test]
    fn regression_split_button_halves_stay_aligned_in_both_densities() {
        for design in [Design::Fusuma, Design::Glass, Design::Cyberdeck] {
            for density in [fusuma::Density::Comfortable, fusuma::Density::Compact] {
                let (mut s, mut r) = app();
                choose_design(&mut s, design);
                App::density(&mut s, density);
                s.frame(&mut r).unwrap();
                let main = s.tree().semantics().find(|n| n.name == "Send").unwrap().id;
                let arrow = s.tree().next_sibling(main).unwrap();
                let main = s.rect_of(main).unwrap();
                let arrow = s.rect_of(arrow).unwrap();
                assert_eq!(
                    (main.y, main.h),
                    (arrow.y, arrow.h),
                    "{design:?} {density:?}"
                );
                if design == Design::Fusuma && density == fusuma::Density::Compact {
                    assert_eq!(
                        main.h,
                        s.theme().control(),
                        "split button exceeds its neighbours: icon {}, sm {}",
                        s.theme().text.icon,
                        s.theme().spacing.sm
                    );
                }
            }
        }
    }

    #[test]
    fn joined_buttons_keep_the_width_of_their_labels() {
        // Sharing one width they were squeezed and cut ("Und...", "Co...").
        let (_, bold) = on_desktop(Page::Bars, "Bold");
        let (_, underline) = on_desktop(Page::Bars, "Underline");
        let (s, copy) = on_desktop(Page::Bars, "Copy");
        assert!(underline.w > bold.w + 20, "{underline:?} {bold:?}");
        use fusuma::render::Measure;
        let measure = fusuma::sumie::new(8, 8).unwrap();
        let text = Measure::measure_text(
            &measure,
            "Copy",
            &s.theme().text_style(fusuma::TextRole::Body),
        );
        assert!(
            copy.w >= text.w + 2 * s.theme().pad_md(),
            "{copy:?} {text:?}"
        );
    }

    #[test]
    fn a_row_with_a_spring_puts_its_value_at_the_card_s_far_edge() {
        let (_, cost) = on_desktop(Page::Elevation, "$379.99");
        let (_, kyoto) = on_desktop(Page::Climate, "KYOTO");
        assert!(cost.x > 700, "the value sits at the right: {cost:?}");
        assert!(kyoto.x > 700, "{kyoto:?}");
    }

    #[test]
    fn the_bars_of_the_progress_page_fill_their_card() {
        // A bar that kept the width of its content was a few pixels long.
        let (s, _) = on_desktop(Page::Progress, "Start");
        let bar = s
            .tree()
            .rect(s.tree().find(pages::wid::BAR).unwrap())
            .unwrap();
        assert!(bar.w > 200, "{bar:?}");
    }

    #[test]
    fn a_screen_of_cards_shows_three_across_where_the_room_is() {
        let (s, _) = on_desktop(Page::Controls, "Notifications");
        let at = |n: &str| {
            let id = s.tree().semantics().find(|x| x.name == n).unwrap().id;
            s.tree().rect(id).unwrap()
        };
        let (a, b, c) = (at("Wi-Fi"), at("Volume: 50%"), at("Analytics"));
        assert!(a.x < b.x && b.x < c.x, "{a:?} {b:?} {c:?}");
        assert!((b.y - a.y).abs() < 80, "one row: {a:?} {b:?}");
    }

    #[test]
    fn the_app_says_where_a_turn_would_move_something_for_a_page_that_frames_it() {
        let (mut s, mut r) = app();
        go(&mut s, Page::List);
        s.frame(&mut r).unwrap();
        let view = s.rect_of(s.widgets().list.unwrap()).unwrap();
        let on = Point::new(view.x + 20, view.y + 20);
        assert!(App::scrolls_at(&s, on, false, 30), "the list scrolls down");
        let off = Point::new(-5, -5);
        assert!(
            !App::scrolls_at(&s, off, false, 30),
            "nothing under a point outside the screen"
        );
    }

    #[test]
    fn the_list_scrolls_by_wheel_and_by_drag_and_still_chooses() {
        let (mut s, mut r) = app();
        go(&mut s, Page::List);
        s.frame(&mut r).unwrap();
        let w = s.widgets();
        let list = w.list.unwrap();
        let view = s.rect_of(list).unwrap();
        assert!(
            s.tree().scroll_max(list).unwrap() > 0,
            "twelve rows do not fit 260 px"
        );
        s.pointer(Pointer::Wheel(Point::new(view.x + 20, view.y + 20), 150));
        assert_eq!(s.tree().scroll_offset(list), Some(150));
        s.frame(&mut r).unwrap();
        // A row that was out of sight is now at hand.
        let row = w.items[6].unwrap();
        tap(&mut s, row);
        assert_eq!(
            s.tree()
                .text(s.tree().find(pages::wid::LIST_LABEL).unwrap()),
            Some("Chosen: Glacier")
        );
        // Dragging scrolls back without choosing anything.
        let start = Point::new(view.x + 30, view.y + 30);
        s.pointer(Pointer::Down(start));
        s.pointer(Pointer::Move(Point::new(start.x, start.y + 200)));
        s.pointer(Pointer::Up(Point::new(start.x, start.y + 200)));
        s.pointer(Pointer::Leave);
        assert_eq!(s.tree().scroll_offset(list), Some(0));
        assert_eq!(
            s.tree()
                .text(s.tree().find(pages::wid::LIST_LABEL).unwrap()),
            Some("Chosen: Glacier")
        );
    }

    #[test]
    fn a_resize_lays_the_app_out_again_in_the_new_size() {
        let (mut s, mut r) = app();
        let before = s.rect_of(s.theme_button().unwrap()).unwrap();
        App::resized(&mut s, 800, 480, 100);
        let mut small = fusuma::sumie::new(800, 480).unwrap();
        let region = s.frame(&mut small).unwrap().unwrap();
        assert_eq!(
            region,
            Rect::new(0, 0, 800, 480),
            "everything is drawn again"
        );
        let after = s.rect_of(s.theme_button().unwrap()).unwrap();
        assert!(
            after.right() <= 800 && after.right() < before.right(),
            "the header button moved in"
        );
        // The same size again is nothing to do.
        App::resized(&mut s, 800, 480, 100);
        assert_eq!(s.frame(&mut small).unwrap(), None);
        let _ = &mut r;
    }

    #[test]
    fn a_2x_screen_gets_a_2x_ui_with_bigger_text_and_the_same_state() {
        let (mut s, _) = app();
        let w = s.widgets().click_me.unwrap();
        tap(&mut s, w);
        go(&mut s, Page::Controls);
        let (base_h, base_text) = (s.theme().control_height, s.theme().text.body.line_height);
        let base_row = s.theme().row();
        App::resized(&mut s, 2048, 1200, 200);
        assert_eq!(s.theme().control_height, base_h * 2);
        assert_eq!(s.theme().text.body.line_height, base_text * 2);
        assert_eq!(s.page(), Page::Controls, "the page on show is kept");
        assert_eq!(s.clicks(), 1, "so is the state");
        let mut big = fusuma::sumie::new(2048, 1200).unwrap();
        s.frame(&mut big).unwrap();
        let side = s.rect_of(s.sidebar_item(Page::Buttons).unwrap()).unwrap();
        assert!(side.w > 2 * 200, "the sidebar is twice as wide: {side:?}");
        assert!(
            side.h >= 2 * base_row - 2,
            "and a row twice as tall: {side:?}"
        );
        // Back to 1x restores the original sizes.
        App::resized(&mut s, 1024, 600, 100);
        assert_eq!(s.theme().control_height, base_h);
    }

    #[test]
    fn the_same_scale_again_does_not_rebuild_and_the_light_theme_keeps_the_scale() {
        let (mut s, mut r) = app();
        let base_height = s.theme().control_height;
        App::resized(&mut s, 1024, 600, 150);
        s.frame(&mut r).unwrap();
        let t = s.theme_button().unwrap();
        App::resized(&mut s, 1024, 600, 150);
        assert_eq!(s.theme_button(), Some(t), "no rebuild for the same scale");
        toggle_theme(&mut s);
        assert!(!s.is_dark());
        assert_eq!(
            s.theme().control_height,
            base_height * 3 / 2,
            "switching the theme keeps the 150% scale"
        );
    }

    #[test]
    fn the_icons_page_searches_pages_and_picks() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Icons);
        s.frame(&mut r).unwrap();
        let f = s.tree().find(pages::wid::ICON_FIELD).unwrap();
        tap(&mut s, f);
        App::text(&mut s, "arrow-up");
        assert_eq!(s.model().icon_query.as_str(), "arrow-up");
        assert_eq!(s.model().x.icon_page, 1);
        s.send(pages::PageMsg::IconPage(2));
        assert_eq!(s.model().x.icon_page, 2);
        s.send(pages::PageMsg::IconPick(fusuma::Icon::Zap as u16));
        assert_eq!(s.model().status.text(), "zap");
        App::text(&mut s, "-right");
        assert_eq!(
            s.model().x.icon_page,
            1,
            "a new search starts at the first page"
        );
        s.frame(&mut r).unwrap();
        // The search is by name, whatever the case.
        assert!(pages::has("arrow-up-right", "ARROW-UP"));
        assert!(!pages::has("house", "arrow"));
        assert!(s.tree().len() < NODES);
        // Filled in, the same icons: the grid's buttons and the pick draw them filled.
        s.send(pages::PageMsg::IconFill(1));
        assert!(s.model().x.icon_filled);
        App::edit(&mut s, fusuma::Edit::SelectAll);
        App::text(&mut s, "circle-");
        s.frame(&mut r).unwrap();
        if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
            let png = fusuma::sumie::png(&r).unwrap();
            std::fs::write(std::format!("{dir}/icons-filled.png"), png).unwrap();
        }
    }

    #[test]
    fn the_corners_choice_changes_the_shape_and_the_size_of_every_box() {
        use fusuma::{CornerKind, CornerSet, CornerStyle};
        let (mut s, mut r) = app();
        go(&mut s, Page::Shape);
        let design = *s.theme();
        let radii = design.radii;
        // As the design says: nothing changes.
        assert_eq!(s.model().x.roundness, 250);
        // A cut on the diagonal.
        s.send(pages::PageMsg::CornerShape(2));
        s.send(pages::PageMsg::CornerSet(1));
        assert_eq!(
            s.theme().corner_style,
            CornerStyle {
                kind: CornerKind::Chamfer,
                set: CornerSet::DIAGONAL
            }
        );
        // Each shape and each set, alone.
        for (shape, kind) in [(1, CornerKind::Round), (3, CornerKind::Scoop)] {
            s.send(pages::PageMsg::CornerShape(shape));
            assert_eq!(s.theme().corner_style.kind, kind, "shape {shape}");
        }
        s.send(pages::PageMsg::CornerShape(4));
        assert_eq!(s.theme().corner_style, CornerStyle::SQUARE);
        s.send(pages::PageMsg::CornerShape(2));
        for (set, want) in [
            (0, CornerSet::ALL),
            (1, CornerSet::DIAGONAL),
            (2, CornerSet::TOP),
            (3, CornerSet::TOP_LEFT),
        ] {
            s.send(pages::PageMsg::CornerSet(set));
            assert_eq!(s.theme().corner_style.set, want, "set {set}");
        }
        // Back to the design.
        s.send(pages::PageMsg::CornerShape(0));
        assert_eq!(s.theme().corner_style, design.corner_style);
        // The size: twice, none.
        s.send(pages::PageMsg::Roundness(500));
        let twice = s.theme().radii;
        assert_eq!(
            (twice.sm, twice.md, twice.lg),
            (radii.sm * 2, radii.md * 2, radii.lg * 2)
        );
        s.send(pages::PageMsg::Roundness(0));
        assert_eq!(s.theme().radii.lg, 0);
        s.send(pages::PageMsg::Roundness(5000));
        assert_eq!(
            s.model().x.roundness,
            1000,
            "the slider stops at four times"
        );
        // And the pictures differ.
        let mut seen = std::vec::Vec::new();
        for (shape, size) in [(0, 250), (1, 1000), (2, 1000), (3, 1000), (4, 1000)] {
            s.send(pages::PageMsg::CornerShape(shape));
            s.send(pages::PageMsg::Roundness(size));
            s.frame(&mut r).unwrap();
            seen.push(fusuma::sumie::png(&r).unwrap());
            if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
                std::fs::write(
                    std::format!("{dir}/corners-{shape}.png"),
                    &seen[seen.len() - 1],
                )
                .unwrap();
            }
        }
        for i in 1..seen.len() {
            assert_ne!(seen[0], seen[i], "shape {i} shows");
        }
        // The cyberdeck design comes with cut corners on the diagonal; fusuma's is round.
        s.send(pages::PageMsg::CornerShape(0));
        s.send(pages::PageMsg::Roundness(250));
        assert_eq!(s.theme().corner_style, CornerStyle::ROUND);
        s.send(Msg::Design(1));
        assert_eq!(s.theme().corner_style, CornerStyle::CYBER);
        s.frame(&mut r).unwrap();
        if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
            std::fs::write(
                std::format!("{dir}/corners-cyberdeck.png"),
                fusuma::sumie::png(&r).unwrap(),
            )
            .unwrap();
        }
    }

    #[test]
    fn regression_page_tiles_stay_flat_for_every_shadow_style() {
        let (mut s, mut r) = app();
        go(&mut s, Page::AgentGrid);
        let mut seen = std::vec::Vec::new();
        for (i, name) in ["design", "sheets", "blur", "off"].into_iter().enumerate() {
            s.send(pages::PageMsg::Shadows(i as u8));
            s.frame(&mut r).unwrap();
            assert!(s.tree().len() < NODES);
            let png = fusuma::sumie::png(&r).unwrap();
            if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
                std::fs::write(std::format!("{dir}/elevation-{name}.png"), &png).unwrap();
            }
            seen.push(png);
        }
        // Page tiles remain flat even when a floating panel's shadow style is changed.
        assert_eq!(seen[0], seen[1]);
        assert_eq!(seen[1], seen[2]);
        assert_eq!(seen[2], seen[3]);
        // The card that shows them all, scrolled into view.
        if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
            go(&mut s, Page::Elevation);
            s.send(pages::PageMsg::Shadows(2));
            s.send(pages::PageMsg::Blur(500));
            s.frame(&mut r).unwrap();
            let mut shot = |s: &mut Showcase, v: u16| {
                s.send(pages::PageMsg::Blur(v));
                s.frame(&mut r).unwrap();
                App::tick(s, 1000);
                s.redraw_all();
                s.frame(&mut r).unwrap();
                fusuma::sumie::png(&r).unwrap()
            };
            let soft = shot(&mut s, 1000);
            let hard = shot(&mut s, 0);
            assert!(soft != hard, "the softness changes the shadow");
            let png = shot(&mut s, 500);
            std::fs::write(std::format!("{dir}/elevation-card.png"), png).unwrap();
        }
    }

    #[test]
    fn regression_text_page_field_has_a_stable_accessible_name() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Text);
        s.frame(&mut r).unwrap();
        let field = s.widgets().field.unwrap();
        let semantic = s.tree().semantic(field).unwrap();
        assert_eq!(semantic.role, fusuma::Role::TextField);
        assert_eq!(semantic.hint, "Text to submit");
        tap(&mut s, field);
        App::edit(&mut s, fusuma::Edit::SelectAll);
        App::edit(&mut s, fusuma::Edit::Backspace);
        s.frame(&mut r).unwrap();
        let semantic = s.tree().semantic(field).unwrap();
        assert_eq!(semantic.name, "");
        assert_eq!(semantic.hint, "Text to submit");
    }

    #[test]
    fn the_text_page_edits_echoes_and_keeps_the_text_when_the_page_is_left() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Text);
        s.frame(&mut r).unwrap();
        let f = s.widgets().field.unwrap();
        assert_eq!(s.tree().text(f), Some("Hello"));
        tap(&mut s, f);
        assert!(App::wants_text(&s), "the field has the focus");
        App::text(&mut s, ", world");
        assert_eq!(
            s.tree().text(s.tree().find(pages::wid::ECHO).unwrap()),
            Some("You typed: Hello, world")
        );
        App::edit(&mut s, fusuma::Edit::Backspace);
        assert_eq!(s.tree().text(f), Some("Hello, worl"));
        App::edit(&mut s, fusuma::Edit::SelectAll);
        assert_eq!(App::selected_text(&s), Some("Hello, worl"));
        s.frame(&mut r).unwrap();
        assert!(
            App::text_cursor(&s).is_some(),
            "the platform can place an input method"
        );
        s.key(Key::Activate);
        assert_eq!(
            s.tree().text(s.find(wid::STATUS).unwrap()),
            Some("Submitted: Hello, worl")
        );
        go(&mut s, Page::Buttons);
        assert!(!App::wants_text(&s));
        go(&mut s, Page::Text);
        assert_eq!(
            s.tree().text(s.widgets().field.unwrap()),
            Some("Hello, worl"),
            "kept"
        );
    }

    fn phone() -> (Showcase, fusuma::sumie::Rgba) {
        let mut s = Showcase::new(600, 800);
        s.send(Msg::Sliding(false));
        s.set_page(Page::Buttons);
        let mut r = fusuma::sumie::new(600, 800).unwrap();
        s.frame(&mut r).unwrap();
        (s, r)
    }

    #[test]
    fn a_phone_gets_no_sidebar_and_a_previous_and_next_row() {
        let (s, _) = phone();
        assert!(s.is_compact() && s.sidebar_item(Page::Buttons).is_none());
        let (prev, next) = s.nav_buttons().unwrap();
        assert_ne!(prev, next);
        let (wide, _) = app();
        assert!(!wide.is_compact() && wide.nav_buttons().is_none());
    }

    #[test]
    fn landing_preference_groups_keep_their_visible_labels_through_rebuild() {
        let groups: [(&str, &[&str]); 4] = [
            ("Animate", &["Off", "On"]),
            ("Speed", &["0.5x", "1x", "2x", "4x"]),
            ("Direction", &["LTR", "RTL"]),
            ("Patterns", &["Design", "Off", "On"]),
        ];
        for (width, height, form) in [
            (320, 640, fusuma::FormFactor::Phone),
            (1024, 600, fusuma::FormFactor::Desktop),
        ] {
            let mut s = Showcase::new(width, height);
            s.send(Msg::Sliding(false));
            App::screen(
                &mut s,
                fusuma::Screen::new(width, height).with_form_factor(form),
            );
            s.send(Msg::Go(Page::Home));
            let mut r = fusuma::sumie::new(width, height).unwrap();
            for round in 0..2 {
                if round == 1 {
                    s.send(pages::PageMsg::Animate(false));
                    s.send(pages::PageMsg::Speed(2));
                    s.send(pages::PageMsg::Rtl(true));
                    s.send(pages::PageMsg::Patterns(2));
                }
                s.frame(&mut r).unwrap();
                for (i, (expected_label, expected_options)) in groups.iter().enumerate() {
                    let label = s.find(Id::new(wid::HOME_PREF_LABEL0.0 + i as u16)).unwrap();
                    let control = s
                        .find(Id::new(wid::HOME_PREF_CONTROL0.0 + i as u16))
                        .unwrap();
                    let label_semantic = s.tree().semantic(label).unwrap();
                    let group = s.tree().semantic(control).unwrap();
                    assert_eq!(label_semantic.name, *expected_label);
                    assert_eq!(group.role, fusuma::Role::Group);
                    assert_eq!(
                        group.accessible_label, *expected_label,
                        "{width}px round {round}"
                    );
                    assert_eq!(s.tree().parent_of(label), s.tree().parent_of(control));
                    let options: std::vec::Vec<_> = s
                        .tree()
                        .children(control)
                        .map(|child| s.tree().semantic(child).unwrap())
                        .collect();
                    let names: std::vec::Vec<_> =
                        options.iter().map(|option| option.name).collect();
                    assert_eq!(names.as_slice(), *expected_options);
                    if round == 1 {
                        let selected = [0, 2, 1, 2][i];
                        for (at, option) in options.iter().enumerate() {
                            assert_eq!(option.selected, Some(at == selected));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn landing_preferences_stack_on_compact_and_align_on_wide() {
        let names: [&[&str]; 4] = [
            &["Off", "On"],
            &["0.5x", "1x", "2x", "4x"],
            &["LTR", "RTL"],
            &["Design", "Off", "On"],
        ];
        for (width, height, compact) in [
            (320, 640, true),
            (350, 700, true),
            (390, 844, true),
            (600, 800, true),
            (1024, 600, false),
        ] {
            let mut s = Showcase::new(width, height);
            s.send(Msg::Sliding(false));
            let form = if compact {
                fusuma::FormFactor::Phone
            } else {
                fusuma::FormFactor::Desktop
            };
            App::screen(
                &mut s,
                fusuma::Screen::new(width, height).with_form_factor(form),
            );
            s.send(Msg::Go(Page::Home));
            let mut r = fusuma::sumie::new(width, height).unwrap();
            s.frame(&mut r).unwrap();
            assert_eq!(s.is_compact(), compact);
            let mut first_control_x = None;
            for (i, expected) in names.iter().enumerate() {
                let i = i as u16;
                let label_id = s.find(Id::new(wid::HOME_PREF_LABEL0.0 + i)).unwrap();
                let control_id = s.find(Id::new(wid::HOME_PREF_CONTROL0.0 + i)).unwrap();
                let label = s.tree().rect(label_id).unwrap();
                let control = s.tree().rect(control_id).unwrap();
                assert!(label.w > 0 && label.h > 0 && control.w > 0 && control.h > 0);
                assert!(label.x >= 0 && control.x >= 0, "{width}px preference {i}");
                assert!(i64::from(label.x) + i64::from(label.w) <= i64::from(width));
                assert!(i64::from(control.x) + i64::from(control.w) <= i64::from(width));
                let options: std::vec::Vec<_> = s.tree().children(control_id).collect();
                let names: std::vec::Vec<_> = options
                    .iter()
                    .map(|child| s.tree().semantic(*child).unwrap().name)
                    .collect();
                assert_eq!(names.as_slice(), *expected, "{width}px preference {i}");
                if compact {
                    for child in options {
                        let option = s.tree().rect(child).unwrap();
                        assert!(option.w > 0 && option.h > 0);
                        assert!(option.x >= control.x, "{width}px preference {i}");
                        assert!(
                            i64::from(option.x) + i64::from(option.w)
                                <= i64::from(control.x) + i64::from(control.w),
                            "{width}px preference {i}"
                        );
                    }
                    assert_eq!(label.x, control.x, "preference {i}");
                    assert!(i64::from(control.y) >= i64::from(label.y) + i64::from(label.h));
                } else {
                    assert!(i64::from(control.x) >= i64::from(label.x) + i64::from(label.w));
                    assert!(
                        i64::from(control.y) < i64::from(label.y) + i64::from(label.h)
                            && i64::from(label.y) < i64::from(control.y) + i64::from(control.h)
                    );
                    if let Some(x) = first_control_x {
                        assert_eq!(control.x, x, "preference {i}");
                    } else {
                        first_control_x = Some(control.x);
                    }
                }
            }
        }
    }

    #[test]
    fn the_app_opens_on_the_landing_page_and_its_cards_open_the_sections() {
        let (mut s, mut r) = app();
        assert_eq!(Showcase::new(1024, 600).page(), Page::Home);
        s.send(Msg::Go(Page::Home));
        s.frame(&mut r).unwrap();
        assert_eq!(pages::ICONS, std::format!("{}", fusuma::Icon::ALL.len()));
        for (i, name) in Page::SECTIONS.iter().enumerate() {
            let id = s.find(Id::new(wid::HOME0.0 + i as u16)).expect(name);
            assert_eq!(s.tree().semantic(id).unwrap().name, *name);
            s.app.tree_mut().focus(id);
            tap(&mut s, id);
            assert_eq!(s.page().section(), *name);
            s.send(Msg::Go(Page::Home));
            s.frame(&mut r).unwrap();
        }
    }

    #[test]
    fn the_sidebar_collapses_to_a_rail_of_icons_and_opens_again() {
        let (mut s, mut r) = app();
        assert!(s.find(wid::SIDE_FILTER).is_some());
        let toggle = s.find(wid::SIDE_TOGGLE).unwrap();
        tap(&mut s, toggle);
        // On a spring: it is on its way for a while, and the pane is between the two widths.
        s.send(Msg::Tick(40));
        s.frame(&mut r).unwrap();
        assert!(s.model().nav.is_moving());
        let (w, full) = (s.model().nav.width(), s.model().nav.openness());
        assert!(full > 0 && full < 1000, "between the ends: {full} ({w} px)");
        run_nav(&mut s);
        s.frame(&mut r).unwrap();
        assert!(s.find(wid::SIDE_FILTER).is_none(), "the filter is gone");
        let section = s.find(Id::new(wid::RAIL0.0 + 4)).expect("a rail button");
        tap(&mut s, section);
        assert_eq!(s.page().section(), Page::SECTIONS[3]);
        s.frame(&mut r).unwrap();
        let toggle = s.find(wid::SIDE_TOGGLE).unwrap();
        tap(&mut s, toggle);
        run_nav(&mut s);
        s.frame(&mut r).unwrap();
        assert!(s.find(wid::SIDE_FILTER).is_some());
    }

    /// Lets the sidebar finish what it is doing.
    fn run_nav(s: &mut Showcase) {
        for _ in 0..400 {
            if !s.model().nav.is_moving() {
                return;
            }
            s.send(Msg::Tick(16));
        }
        panic!("the sidebar never settles");
    }

    #[test]
    fn the_sidebar_is_pulled_in_and_out_by_its_bar_and_keeps_the_speed_of_the_hand() {
        let (mut s, mut r) = app();
        s.frame(&mut r).unwrap();
        let toggle = s.find(wid::SIDE_TOGGLE).unwrap();
        let open = s.rect_of(toggle).unwrap();
        let bar = s.theme().spacing.sm.max(4);
        // The bar is at the sidebar's right edge: the toggle's right edge and the sidebar's padding.
        let edge = open.right() + s.theme().spacing.sm as i32 + (bar / 2) as i32;
        let y = open.y + 200;
        let full = s.model().nav.width();
        assert!(full > 0);
        // A slow pull to the middle and a stop short of the half: it goes back.
        s.pointer(Pointer::Down(Point::new(edge, y)));
        for dx in [10, 20, 30, 40] {
            s.pointer(Pointer::Move(Point::new(edge - dx, y)));
            s.send(Msg::Tick(100));
        }
        assert!(s.model().nav.is_held());
        let held = s.model().nav.width();
        assert!(held < full, "it follows the hand: {held} < {full}");
        s.pointer(Pointer::Up(Point::new(edge - 40, y)));
        run_nav(&mut s);
        assert!(s.model().nav.is_open(), "a short, slow pull goes back");
        assert_eq!(s.model().nav.openness(), 1000);
        // A flick the other way: fast, and short of half the way. It shuts.
        s.frame(&mut r).unwrap();
        s.pointer(Pointer::Down(Point::new(edge, y)));
        for dx in [15, 30, 45, 60] {
            s.pointer(Pointer::Move(Point::new(edge - dx, y)));
            s.send(Msg::Tick(8));
        }
        s.pointer(Pointer::Up(Point::new(edge - 60, y)));
        assert!(!s.model().nav.is_open(), "a flick shuts it");
        run_nav(&mut s);
        s.frame(&mut r).unwrap();
        assert!(s.find(wid::SIDE_FILTER).is_none());
        // And back out, with the button.
        s.send(Msg::SideToggle);
        run_nav(&mut s);
        assert!(s.model().nav.is_open());
    }

    #[test]
    fn on_a_phone_the_sidebar_is_a_drawer_pulled_from_the_edge_by_a_finger() {
        let (mut s, mut r) = window(390, 800);
        s.frame(&mut r).unwrap();
        assert!(s.model().push && !s.model().nav.is_open(), "shut at first");
        assert!(s.find(wid::SIDE_FILTER).is_none());
        // The menu button opens it on a spring, and choosing a page shuts it.
        let menu = s.find(wid::SIDE_OPEN).expect("a menu button");
        tap(&mut s, menu);
        run_nav(&mut s);
        s.frame(&mut r).unwrap();
        assert!(s.model().nav.is_open() && s.find(wid::SIDE_FILTER).is_some());
        go(&mut s, Page::Foundations);
        assert!(!s.model().nav.is_open(), "a choice shuts the drawer");
        run_nav(&mut s);
        s.frame(&mut r).unwrap();
        // A finger put down near the left edge, a little off the bar, and dragged right: the drawer follows and
        // keeps the speed of the flick.
        let (x, y) = (20, 400);
        s.pointer(Pointer::Down(Point::new(x, y)));
        for step in 1..=5 {
            s.pointer(Pointer::Move(Point::new(x + 30 * step, y)));
            s.send(Msg::Tick(8));
        }
        assert!(s.model().nav.is_held() && s.model().nav.width() > 40);
        s.pointer(Pointer::Up(Point::new(x + 150, y)));
        s.pointer(Pointer::Leave);
        assert!(s.model().nav.is_open(), "a flick from the edge opens it");
        run_nav(&mut s);
        assert_eq!(s.model().nav.openness(), 1000);
    }

    #[test]
    fn with_the_animations_off_the_sidebar_jumps_and_is_not_left_moving() {
        let (mut s, mut r) = app();
        s.send(Msg::Animate(false));
        s.send(Msg::SideToggle);
        assert!(!s.model().nav.is_moving());
        s.frame(&mut r).unwrap();
        assert!(s.find(wid::SIDE_FILTER).is_none());
    }

    #[test]
    fn the_preferences_of_the_landing_page_change_the_motion_the_direction_and_the_patterns() {
        let (mut s, mut r) = app();
        s.send(Msg::Go(Page::Home));
        s.frame(&mut r).unwrap();
        let normal = s.theme().motion.normal_ms;
        assert!(normal > 0);
        s.send(Msg::Speed(2));
        assert_eq!(s.theme().motion.normal_ms, normal / 2);
        s.send(Msg::Speed(0));
        assert_eq!(s.theme().motion.normal_ms, normal * 2);
        s.send(Msg::Animate(false));
        assert_eq!(s.theme().motion.normal_ms, 0);
        s.send(Msg::Animate(true));
        s.send(Msg::Patterns(2));
        assert!(s.theme().decor.hatch > 0 && s.theme().decor.dots > 0);
        s.send(Msg::Patterns(1));
        assert!(s.theme().decor.hatch == 0 && s.theme().decor.dots == 0);
        let title = s.find(wid::THEME_BUTTON).unwrap();
        s.frame(&mut r).unwrap();
        let ltr = s.rect_of(title).unwrap().x;
        s.send(Msg::Rtl(true));
        s.frame(&mut r).unwrap();
        assert!(s.rect_of(title).unwrap().x < ltr, "the header mirrors");
        s.send(Msg::Rtl(false));
        s.frame(&mut r).unwrap();
        assert_eq!(s.rect_of(title).unwrap().x, ltr);
    }

    #[test]
    fn next_and_previous_walk_the_pages_and_wrap_round() {
        let (mut s, mut r) = phone();
        let (prev, next) = s.nav_buttons().unwrap();
        for want in Page::ALL
            .iter()
            .skip_while(|p| **p != Page::Buttons)
            .skip(1)
        {
            tap(&mut s, next);
            assert_eq!(s.page(), *want);
            s.frame(&mut r).unwrap();
        }
        tap(&mut s, next);
        assert_eq!(s.page(), Page::Home, "after the last comes the first");
        tap(&mut s, prev);
        assert_eq!(
            s.page(),
            *Page::ALL.last().unwrap(),
            "and before the first the last"
        );
        let want = std::format!("Page: {}", Page::ALL.last().unwrap().name());
        assert_eq!(
            s.tree().text(s.find(wid::STATUS).unwrap()),
            Some(want.as_str())
        );
    }

    #[test]
    fn every_page_fits_the_phone_screen_in_both_themes() {
        for dark in [true, false] {
            let (mut s, mut r) = phone();
            if !dark {
                let b = s.theme_button().unwrap();
                tap(&mut s, b);
            }
            let (_, next) = s.nav_buttons().unwrap();
            for _ in Page::ALL {
                // The page has slid in by now.
                App::tick(&mut s, 1000);
                s.frame(&mut r).unwrap();
                let tree = s.tree();
                let root = tree.rect(tree.root().unwrap()).unwrap();
                assert_eq!(root, Rect::new(0, 0, 600, 800));
                for id in s
                    .widgets()
                    .checks
                    .iter()
                    .chain(&s.widgets().radios)
                    .flatten()
                {
                    let rc = s.rect_of(*id).unwrap();
                    // Taller than the screen is fine (the page scrolls); wider is not.
                    assert!(rc.right() <= 600, "{:?}: {rc:?}", s.page());
                }
                if let Some(rc) = s.widgets().slider.and_then(|i| s.rect_of(i)) {
                    assert!(rc.right() <= 600, "{rc:?}");
                }
                if let Some(rc) = s.widgets().field.and_then(|i| s.rect_of(i)) {
                    assert!(rc.right() <= 600, "the text field fits: {rc:?}");
                }
                if let Some(rc) = s.widgets().list.and_then(|i| s.rect_of(i)) {
                    assert!(rc.right() <= 600 && rc.bottom() <= 800, "{rc:?}");
                }
                tap(&mut s, next);
            }
        }
    }

    #[test]
    fn the_layout_follows_the_width_in_both_directions_and_keeps_the_page_and_the_theme() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Controls);
        toggle_theme(&mut s);
        App::resized(&mut s, 600, 800, 100);
        assert!(s.is_compact());
        assert_eq!((s.page(), s.is_dark()), (Page::Controls, false));
        let mut small = fusuma::sumie::new(600, 800).unwrap();
        s.frame(&mut small).unwrap();
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Washi \u{b7} Light")
        );
        App::resized(&mut s, 1024, 600, 100);
        assert!(!s.is_compact() && s.sidebar_item(Page::Controls).is_some());
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Washi \u{b7} Light")
        );
        // A 2x screen of 1280 physical pixels is 640 logical: not compact; 1200 is.
        App::resized(&mut s, 1200, 800, 200);
        assert!(s.is_compact());
        App::resized(&mut s, 1280, 800, 200);
        assert!(!s.is_compact());
        let _ = &mut r;
    }

    /// The fusuma design on every page in both modes and in each of its washi palettes: it draws, its own colours and
    /// shapes are on show, and the lattice and the bar are painted (the PNG is written when asked).
    #[test]
    fn every_page_draws_in_the_fusuma_design_in_both_modes() {
        for dark in [true, false] {
            for p in Page::ALL {
                let (mut s, mut r) = app();
                comparison_density(&mut s);
                if !dark {
                    toggle_theme(&mut s);
                }
                go(&mut s, p);
                s.frame(&mut r).unwrap();
                let t = s.theme();
                assert_eq!(
                    (t.radii.sm, t.elevation, t.fonts.body),
                    (Theme::FUSUMA.radii.sm, 0, Theme::FUSUMA.fonts.body)
                );
                assert_eq!(
                    (t.decor.lattice, t.decor.bar, t.decor.outline),
                    (0, 4, false)
                );
                assert_eq!(t.elevation_style, fusuma::ElevationStyle::Sheets);
                assert_eq!(
                    t.colors,
                    if dark {
                        Palette::WASHI.dark
                    } else {
                        Palette::WASHI.light
                    }
                );
                assert_eq!(r.pixel(1023, 599).unwrap(), t.colors.background);
                if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
                    let name = std::format!(
                        "{dir}/fusuma-{}-{}.png",
                        if dark { "dark" } else { "light" },
                        p.name()
                    );
                    std::fs::write(name, fusuma::sumie::png(&r).unwrap()).unwrap();
                }
            }
        }
    }

    #[test]
    fn regression_components_has_no_unlabelled_standalone_mascot() {
        let (mut s, mut r) = app();
        comparison_density(&mut s);
        choose_design(&mut s, Design::Cyberdeck);
        toggle_theme(&mut s);
        go(&mut s, Page::Components);
        s.frame(&mut r).unwrap();
        let primary = s.theme().colors.primary;
        let mascot_pixels = (180..206)
            .flat_map(|y| (296..330).map(move |x| (x, y)))
            .filter(|&(x, y)| r.pixel(x, y) == Some(primary))
            .count();
        assert_eq!(mascot_pixels, 0, "an unlabelled mascot precedes the tiles");
    }

    #[test]
    fn regression_material3_design_is_selectable_and_draws_the_baseline_pages() {
        for dark in [true, false] {
            for page in [
                Page::Buttons,
                Page::Controls,
                Page::List,
                Page::Navigation,
                Page::Pickers,
            ] {
                let (mut s, mut r) = app();
                comparison_density(&mut s);
                choose_design(&mut s, Design::Material3);
                if !dark {
                    toggle_theme(&mut s);
                }
                go(&mut s, page);
                s.frame(&mut r).unwrap();
                assert_eq!(s.palette().design(), Design::Material3);
                assert_eq!(s.theme().colors, Palette::MATERIAL3.colors(dark));
                assert!(s.theme().m3.is_some());
                if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
                    let name = std::format!(
                        "{dir}/material3-{}-{}.png",
                        if dark { "dark" } else { "light" },
                        page.name()
                    );
                    std::fs::write(name, fusuma::sumie::png(&r).unwrap()).unwrap();
                }
            }
        }
    }

    /// Elevation is Fusuma's own: Cyberdeck has no such page, and choosing it while on the page leaves for Foundations.
    #[test]
    fn the_elevation_page_is_only_in_the_fusuma_design() {
        let (mut s, mut r) = app();
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Elevation).is_some());
        go(&mut s, Page::Elevation);
        choose_design(&mut s, Design::Cyberdeck);
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Elevation).is_none());
        assert_eq!(s.page(), Page::Foundations);
        choose_design(&mut s, Design::Fusuma);
        s.frame(&mut r).unwrap();
        assert!(s.sidebar_item(Page::Elevation).is_some());
    }

    /// The cyberdeck design on every page in both modes: it draws, nothing overflows, and its own colours and shapes are
    /// the ones on show (the PNG is written when asked).
    #[test]
    fn every_page_draws_in_the_cyberdeck_design_in_both_modes() {
        for dark in [true, false] {
            for p in Page::ALL.into_iter().filter(|&p| p != Page::Elevation) {
                let (mut s, mut r) = app();
                comparison_density(&mut s);
                choose_design(&mut s, Design::Cyberdeck);
                if !dark {
                    toggle_theme(&mut s);
                }
                go(&mut s, p);
                s.frame(&mut r).unwrap();
                let t = s.theme();
                assert_eq!(
                    (t.radii.sm, t.elevation, t.fonts.body),
                    (4, 0, fusuma::render::Font::Mono)
                );
                assert_ne!(t.decor, fusuma::Decor::NONE);
                assert_eq!(
                    t.colors,
                    if dark {
                        Palette::CYBERDECK.dark
                    } else {
                        Palette::CYBERDECK.light
                    }
                );
                assert_eq!(r.pixel(1023, 599).unwrap(), t.colors.background);
                if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
                    let name = std::format!(
                        "{dir}/cyberdeck-{}-{}.png",
                        if dark { "dark" } else { "light" },
                        p.name()
                    );
                    std::fs::write(name, fusuma::sumie::png(&r).unwrap()).unwrap();
                }
            }
        }
    }

    #[test]
    fn regression_only_glass_opts_into_the_backdrop_scene() {
        let (mut s, mut r) = app();
        assert_eq!(s.tree().backdrop(), fusuma::Backdrop::None);
        choose_design(&mut s, Design::Glass);
        s.frame(&mut r).unwrap();
        assert_eq!(s.tree().backdrop(), fusuma::Backdrop::Blobs);
        for design in [Design::Cyberdeck, Design::Fusuma] {
            choose_design(&mut s, design);
            s.frame(&mut r).unwrap();
            assert_eq!(s.tree().backdrop(), fusuma::Backdrop::None, "{design:?}");
        }
    }

    /// The glass design on every page in both modes: it draws, its colours let the page show through, and nothing is left
    /// of an earlier frame (the PNG is written when asked).
    #[test]
    fn every_page_draws_in_the_glass_design_in_both_modes() {
        for dark in [true, false] {
            for p in Page::ALL.into_iter().filter(|&p| p != Page::Elevation) {
                let (mut s, mut r) = app();
                comparison_density(&mut s);
                choose_design(&mut s, Design::Glass);
                if !dark {
                    toggle_theme(&mut s);
                }
                go(&mut s, p);
                s.frame(&mut r).unwrap();
                let t = s.theme();
                assert_eq!(t.colors.primary, Palette::GLASS.colors(dark).primary);
                assert!(!t.colors.surface.is_opaque());
                assert_eq!(t.radii.md, 16);
                if let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") {
                    let name = std::format!(
                        "{dir}/glass-{}-{}.png",
                        if dark { "dark" } else { "light" },
                        p.name()
                    );
                    std::fs::write(name, fusuma::sumie::png(&r).unwrap()).unwrap();
                }
            }
        }
    }

    #[test]
    fn the_phone_pictures_are_written_when_asked() {
        let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") else {
            return;
        };
        let (mut s, mut r) = phone();
        let (_, next) = s.nav_buttons().unwrap();
        for p in Page::ALL {
            s.frame(&mut r).unwrap();
            std::fs::write(
                std::format!("{dir}/phone-{}.png", p.name()),
                fusuma::sumie::png(&r).unwrap(),
            )
            .unwrap();
            tap(&mut s, next);
        }
    }

    fn watch() -> (Showcase, fusuma::sumie::Rgba) {
        let mut s = Showcase::new(410, 502);
        s.send(Msg::Sliding(false));
        let mut r = fusuma::sumie::new(410, 502).unwrap();
        s.frame(&mut r).unwrap();
        (s, r)
    }

    #[test]
    fn a_tiny_panel_is_a_list_with_no_palette_and_its_pages_stack_what_sat_side_by_side() {
        let micro = |w, h| {
            let mut s = Showcase::new(w, h);
            s.send(Msg::Sliding(false));
            let mut r = fusuma::sumie::new(w, h).unwrap();
            s.frame(&mut r).unwrap();
            (s, r)
        };
        let (mut s, mut r) = micro(128, 296);
        assert!(s.micro());
        assert_eq!(
            s.theme_button(),
            None,
            "no palette switcher on a panel with no colours"
        );
        assert!(s.find(wid::THEME_MENU).is_none());
        // One tile to a row, all the same width, one under the other.
        let rects: std::vec::Vec<_> = Page::ALL
            .iter()
            .filter_map(|p| s.tile(*p))
            .filter_map(|id| s.rect_of(id))
            .collect();
        assert!(rects.len() >= 4, "{rects:?}");
        assert!(
            rects
                .windows(2)
                .all(|w| w[0].x == w[1].x && w[0].w == w[1].w && w[1].y > w[0].y)
        );
        assert!(rects[0].right() <= 128, "inside the 128 px: {:?}", rects[0]);
        // A page: the two buttons are one under the other, both inside the screen.
        let id = s.tile(Page::Buttons).unwrap();
        s.app.tree_mut().focus(id);
        tap(&mut s, id);
        s.frame(&mut r).unwrap();
        let (a, b) = (
            s.rect_of(s.tree().find(pages::wid::CLICK_ME).unwrap())
                .unwrap(),
            s.rect_of(s.tree().find(pages::wid::DELETE).unwrap())
                .unwrap(),
        );
        assert!(b.y >= a.bottom() && a.x == b.x, "{a:?} {b:?}");
        assert!(a.right() <= 128 && b.right() <= 128, "{a:?} {b:?}");
        // A declared Panel (a touch board, not a watch) with the same pixels is not a micro board.
        let mut p = Showcase::new(128, 296);
        App::screen(
            &mut p,
            fusuma::Screen::new(128, 296).with_form_factor(fusuma::FormFactor::Panel),
        );
        assert!(!p.micro() && p.class() == Class::Watch);
        // And the watch and the phone are not.
        assert!(!Showcase::new(410, 502).micro() && !Showcase::new(800, 480).micro());
    }

    fn open(s: &mut Showcase, p: Page) {
        let id = s.tile(p).unwrap();
        // A tile below the window is scrolled to first, as a keyboard user would by tabbing to it.
        s.app.tree_mut().focus(id);
        tap(s, id);
    }

    fn close(s: &mut Showcase) {
        let id = s.back_button().unwrap();
        tap(s, id);
    }

    /// Opens the theme dropdown and picks the other mode.
    fn toggle_theme(s: &mut Showcase) {
        let id = s.theme_button().unwrap();
        tap(s, id);
        let row = s.theme_row(if s.is_dark() { 1 } else { 2 }).unwrap();
        tap(s, row);
    }

    /// Picks the palette after the current one from the theme dropdown.
    fn next_palette(s: &mut Showcase) {
        let id = s.theme_button().unwrap();
        tap(s, id);
        let next = Showcase::palette(s).next_in_design();
        let at = Palette::ALL
            .iter()
            .position(|p| p.name == next.name)
            .unwrap();
        let row = s.find(nth(wid::PALETTE_ROW0, at)).unwrap();
        tap(s, row);
    }

    /// Picks a design from its dropdown.
    fn choose_design(s: &mut Showcase, d: Design) {
        // A wide screen has a dropdown for the designs; the others have it in the theme dropdown.
        let id = s.design_button().or_else(|| s.theme_button()).unwrap();
        tap(s, id);
        let at = Design::ALL.iter().position(|x| *x == d).unwrap();
        let row = s.find(nth(wid::DESIGN_ROW0, at)).unwrap();
        tap(s, row);
    }

    #[test]
    fn the_class_follows_the_logical_width() {
        for (w, c) in [
            (0, Class::Watch),
            (410, Class::Watch),
            (479, Class::Watch),
            (480, Class::Phone),
            (639, Class::Phone),
            (640, Class::Tablet),
            (1024, Class::Tablet),
            (1099, Class::Tablet),
            (1100, Class::Desktop),
            (u32::MAX, Class::Desktop),
        ] {
            assert_eq!(Class::of(w), c, "{w}");
        }
        assert!(Class::Watch.is_compact() && Class::Phone.is_compact());
        assert!(!Class::Tablet.is_compact() && !Class::Desktop.is_compact());
    }

    #[test]
    fn a_watch_starts_on_a_grid_of_tiles_and_a_tile_opens_its_page_with_a_back_button() {
        let (mut s, mut r) = watch();
        assert_eq!(s.class(), Class::Watch);
        assert!(!s.is_open() && s.back_button().is_none() && s.nav_buttons().is_none());
        for p in Page::ALL.into_iter().filter(|p| *p != Page::Home) {
            assert!(s.tile(p).is_some(), "{p:?}");
        }
        open(&mut s, Page::Controls);
        assert!(s.is_open() && s.page() == Page::Controls);
        assert!(s.tile(Page::Controls).is_none(), "the grid is gone");
        s.frame(&mut r).unwrap();
        assert!(s.widgets().switch.is_some() && s.widgets().slider.is_some());
        let back = s.back_button().unwrap();
        tap(&mut s, back);
        assert!(!s.is_open() && s.tile(Page::Controls).is_some());
    }

    #[test]
    fn the_watch_shows_fewer_components_than_the_tablet() {
        let (mut s, _) = watch();
        open(&mut s, Page::Selection);
        let w = s.widgets();
        assert!(w.checks[2].is_none(), "the third checkbox is left out");
        let small = s.tree().len();
        let (mut big, _) = app();
        go(&mut big, Page::Selection);
        assert!(
            small + 6 < big.tree().len(),
            "{small} against {}",
            big.tree().len()
        );
        let (mut s, _) = watch();
        open(&mut s, Page::Buttons);
        fn count(tree: &Tree<NODES>, root: NodeId) -> usize {
            1 + tree
                .children(root)
                .map(|child| count(tree, child))
                .sum::<usize>()
        }
        // Measure page content, not host chrome or the stable keyboard-inset frame.
        let small = count(s.tree(), s.find(wid::CONTENT).unwrap());
        assert!(
            s.widgets().click_me.is_some(),
            "watch keeps the counter button"
        );
        go(&mut big, Page::Buttons);
        let large = count(big.tree(), big.find(wid::CONTENT).unwrap());
        assert!(
            small + 6 < large,
            "watch Buttons: {small}; tablet Buttons: {large}"
        );
    }

    #[test]
    fn state_survives_opening_and_closing_pages_on_the_watch() {
        let (mut s, mut r) = watch();
        open(&mut s, Page::Buttons);
        s.frame(&mut r).unwrap();
        let b = s.widgets().click_me.unwrap();
        tap(&mut s, b);
        tap(&mut s, b);
        close(&mut s);
        open(&mut s, Page::Buttons);
        assert_eq!(s.clicks(), 2);
        assert!(
            s.tree()
                .text(s.tree().find(pages::wid::COUNTER).unwrap())
                .unwrap()
                .contains('2')
        );
        close(&mut s);
        open(&mut s, Page::Controls);
        s.frame(&mut r).unwrap();
        let sl = s.rect_of(s.widgets().slider.unwrap()).unwrap();
        let y = sl.y + (sl.h / 2) as i32;
        s.pointer(Pointer::Down(Point::new(sl.right() - 2, y)));
        s.pointer(Pointer::Up(Point::new(sl.right() - 2, y)));
        close(&mut s);
        open(&mut s, Page::Controls);
        assert_eq!(
            s.tree().slider_value(s.widgets().slider.unwrap()),
            Some(1000)
        );
    }

    #[test]
    fn every_watch_page_fits_the_screen_and_a_change_of_size_changes_the_layout() {
        for dark in [true, false] {
            let (mut s, mut r) = watch();
            if !dark {
                toggle_theme(&mut s);
            }
            for p in Page::ALL.into_iter().filter(|p| *p != Page::Home) {
                open(&mut s, p);
                s.frame(&mut r).unwrap();
                let w = s.widgets();
                let ids = w
                    .checks
                    .iter()
                    .chain(&w.radios)
                    .chain(&w.items)
                    .chain([
                        &w.click_me,
                        &w.bar,
                        &w.start,
                        &w.reset,
                        &w.switch,
                        &w.slider,
                        &w.field,
                        &w.list,
                    ])
                    .flatten();
                for id in ids {
                    let rect = s.rect_of(*id).unwrap();
                    assert!(
                        rect.right() <= 410,
                        "{p:?}: {rect:?} is wider than the watch"
                    );
                }

                close(&mut s);
                s.frame(&mut r).unwrap();
            }
        }
        let (mut s, _) = watch();
        open(&mut s, Page::List);
        App::resized(&mut s, 1024, 600, 100);
        assert_eq!((s.class(), s.is_open()), (Class::Tablet, false));
        assert!(s.sidebar_item(Page::List).is_some());
        App::resized(&mut s, 300, 300, 100);
        assert_eq!(s.class(), Class::Watch);
        assert!(s.tile(Page::List).is_some());
    }

    #[test]
    fn the_watch_pictures_are_written_when_asked() {
        let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") else {
            return;
        };
        let (mut s, mut r) = watch();
        std::fs::write(
            std::format!("{dir}/watch-Home.png"),
            fusuma::sumie::png(&r).unwrap(),
        )
        .unwrap();
        for p in Page::ALL.into_iter().filter(|p| *p != Page::Home) {
            open(&mut s, p);
            s.frame(&mut r).unwrap();
            std::fs::write(
                std::format!("{dir}/watch-{}.png", p.name()),
                fusuma::sumie::png(&r).unwrap(),
            )
            .unwrap();
            close(&mut s);
            s.frame(&mut r).unwrap();
        }
    }

    /// Whether the point (x, y) is on the visible part of a `w` x `h` screen with rounded corners of radius `r`.
    fn visible(x: i32, y: i32, w: i32, h: i32, r: i32) -> bool {
        let (cx, cy) = (x.clamp(r, w - r), y.clamp(r, h - r));
        let (dx, dy) = (i64::from(x - cx), i64::from(y - cy));
        x >= 0 && y >= 0 && x < w && y < h && dx * dx + dy * dy <= i64::from(r) * i64::from(r)
    }

    #[test]
    fn on_a_rounded_screen_every_widget_corner_is_on_the_visible_part() {
        for r in [40u32, 60, 90] {
            let mut s = Showcase::new(410, 502);
            App::shape(&mut s, fusuma::Shape::Rounded(r));
            let mut screen = fusuma::sumie::new(410, 502).unwrap();
            s.frame(&mut screen).unwrap();
            let mut ids = std::vec![s.theme_button().unwrap()];
            ids.extend(Page::ALL.iter().filter_map(|p| s.tile(*p)));
            let window = s.rect_of(s.find(wid::CONTENT).unwrap()).unwrap();
            for id in ids {
                // What is scrolled out of its window is clipped there; judge the part that shows.
                let rc = s.rect_of(id).unwrap();
                let rc = if id == s.theme_button().unwrap() {
                    rc
                } else {
                    rc.intersect(&window)
                };
                if rc.w == 0 || rc.h == 0 {
                    continue;
                }
                for (x, y) in [
                    (rc.x, rc.y),
                    (rc.right() - 1, rc.y),
                    (rc.x, rc.bottom() - 1),
                    (rc.right() - 1, rc.bottom() - 1),
                ] {
                    assert!(
                        visible(x, y, 410, 502, r as i32),
                        "radius {r}: corner ({x}, {y}) of {rc:?} is cut off"
                    );
                }
            }
        }
    }

    #[test]
    fn a_reflective_glass_stops_the_motion_and_a_micro_board_gets_the_small_layout() {
        let mut s = Showcase::new(296, 128);
        let before = s.theme().motion;
        assert!(before.normal_ms > 0, "an ordinary screen moves");
        App::screen(
            &mut s,
            fusuma::Screen::new(296, 128)
                .with_form_factor(fusuma::FormFactor::Micro)
                .with_glass(fusuma::DisplayKind::Reflective, 1, 300),
        );
        assert_eq!(s.theme().motion.normal_ms, 0, "e-ink does not animate");
        assert_eq!(s.theme().motion.fast_ms, 0);
        assert_eq!(s.class(), Class::Watch);
        // A resize afterwards keeps what the device is.
        App::resized(&mut s, 296, 128, 100);
        assert!(s.device().is_reflective());
        assert_eq!(s.theme().motion.normal_ms, 0);
        // A phone told its glass is 68 mm wide gets the phone layout though 360 logical px is under the watch limit.
        let mut p = Showcase::new(1080, 2400);
        App::screen(
            &mut p,
            fusuma::Screen::new(1080, 2400).with_size_mm(68, 150),
        );
        App::resized(&mut p, 1080, 2400, 300);
        assert_eq!(p.class(), Class::Phone);
    }

    #[test]
    fn a_rectangular_screen_is_laid_out_exactly_as_before() {
        let (mut plain, _) = watch();
        let before = plain.rect_of(plain.theme_button().unwrap()).unwrap();
        App::shape(&mut plain, fusuma::Shape::Rect);
        assert_eq!(plain.rect_of(plain.theme_button().unwrap()), Some(before));
        let mut round = Showcase::new(410, 502);
        App::shape(&mut round, fusuma::Shape::Rounded(60));
        let mut r = fusuma::sumie::new(410, 502).unwrap();
        round.frame(&mut r).unwrap();
        let moved = round.rect_of(round.theme_button().unwrap()).unwrap();
        assert!(
            moved.x < before.x && moved.y > before.y,
            "{moved:?} against {before:?}"
        );
        assert!(
            moved.right() < before.right(),
            "the button moved in from the right edge"
        );
    }

    #[test]
    fn the_screen_edges_choice_gives_the_page_the_bars_the_whole_screen_or_one_axis() {
        let bars = fusuma::Insets {
            top: 40,
            right: 12,
            bottom: 30,
            left: 12,
        };
        let place = |msg: Option<pages::PageMsg>, host: fusuma::InsetsMode| {
            let mut s = Showcase::new(400, 800);
            s.send(Msg::Sliding(false));
            App::screen(
                &mut s,
                fusuma::Screen::new(400, 800)
                    .with_system_insets(bars)
                    .with_insets_mode(host),
            );
            if let Some(m) = msg {
                s.send(m);
            }
            let mut r = fusuma::sumie::new(400, 800).unwrap();
            s.frame(&mut r).unwrap();
            s.rect_of(s.theme_button().unwrap()).unwrap()
        };
        let respect = place(None, fusuma::InsetsMode::Respect);
        let whole = place(Some(pages::PageMsg::Edges(1)), fusuma::InsetsMode::Respect);
        let vertical = place(Some(pages::PageMsg::Edges(2)), fusuma::InsetsMode::Respect);
        assert!(
            whole.y + 40 <= respect.y + 1 && whole.y < respect.y,
            "{whole:?} {respect:?}"
        );
        assert!(
            whole.right() > respect.right(),
            "the page reaches the right edge"
        );
        assert_eq!(vertical.y, respect.y, "the top bar is kept clear");
        assert!(vertical.right() > respect.right(), "the sides are used");
        assert_eq!(
            place(
                Some(pages::PageMsg::Edges(0)),
                fusuma::InsetsMode::EdgeToEdge
            ),
            whole,
            "as the host says: the host's whole screen"
        );
    }

    #[test]
    fn the_shape_survives_a_resize_and_a_page_open_and_works_on_a_circle() {
        let mut s = Showcase::new(466, 466);
        App::shape(&mut s, fusuma::Shape::Circle);
        let mut r = fusuma::sumie::new(466, 466).unwrap();
        s.frame(&mut r).unwrap();
        let tile = s.tile(Page::Shape).unwrap();
        let rc = s.rect_of(tile).unwrap();
        assert!(visible(rc.x, rc.y, 466, 466, 233), "{rc:?} on a circle");
        open(&mut s, Page::Shape);
        App::resized(&mut s, 466, 466, 100);
        s.frame(&mut r).unwrap();
        let b = s.rect_of(s.theme_button().unwrap()).unwrap();
        assert!(
            visible(b.right() - 1, b.y, 466, 466, 233),
            "{b:?} still inside after a resize"
        );
    }

    #[test]
    fn the_rounded_watch_pictures_are_written_when_asked() {
        let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") else {
            return;
        };
        let mut s = Showcase::new(410, 502);
        App::shape(&mut s, fusuma::Shape::Rounded(70));
        let mut r = fusuma::sumie::new(410, 502).unwrap();
        s.frame(&mut r).unwrap();
        // The glass: what is outside the rounded corners is black, as on the real screen.
        for y in 0..502 {
            for x in 0..410 {
                if !visible(x, y, 410, 502, 70) {
                    r.fill_rect(Rect::new(x, y, 1, 1), 0, fusuma::render::Color::BLACK)
                        .unwrap();
                }
            }
        }
        std::fs::write(
            std::format!("{dir}/watch-rounded-home.png"),
            fusuma::sumie::png(&r).unwrap(),
        )
        .unwrap();
    }

    fn tap_id(s: &mut Showcase, id: NodeId) {
        tap(s, id);
    }

    #[test]
    fn the_delete_button_opens_a_dialog_that_cancel_dismiss_and_delete_close() {
        let (mut s, mut r) = app();
        let [d, cancel, ok] = s.dialog_nodes().map(Option::unwrap);
        assert!(!s.tree().is_dialog_open(d));
        let del = s.widgets().delete.unwrap();
        tap_id(&mut s, del);
        assert!(s.tree().is_dialog_open(d));
        s.frame(&mut r).unwrap();
        // The page behind does not answer while it is open.
        let click = s.widgets().click_me.unwrap();
        // A point of the button that the dialog does not cover (the dialog is centred, the button is on the page).
        let (c, dr) = (s.rect_of(click).unwrap(), s.rect_of(d).unwrap());
        let p = [
            Point::new(c.x + 2, c.y + (c.h / 2) as i32),
            Point::new(c.right() - 2, c.y + (c.h / 2) as i32),
            Point::new(c.x + (c.w / 2) as i32, c.y + 2),
            Point::new(c.x + (c.w / 2) as i32, c.bottom() - 2),
        ]
        .into_iter()
        .find(|p| !dr.contains(*p))
        .expect("a point of the button is outside the dialog");
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            s.pointer(e);
        }
        assert_eq!(s.clicks(), 0, "the press behind the dialog did not count");
        assert!(
            !s.tree().is_dialog_open(d),
            "a press outside asked to close it, and the app did"
        );
        assert_eq!(
            s.tree().text(s.find(wid::STATUS).unwrap()),
            Some("Cancelled")
        );
        // Reopen, then Cancel.
        tap_id(&mut s, del);
        s.frame(&mut r).unwrap();
        tap_id(&mut s, cancel);
        assert!(!s.tree().is_dialog_open(d));
        assert_eq!(
            s.tree().text(s.find(wid::STATUS).unwrap()),
            Some("Cancelled")
        );
        // Reopen, then Delete.
        tap_id(&mut s, del);
        s.frame(&mut r).unwrap();
        tap_id(&mut s, ok);
        assert!(!s.tree().is_dialog_open(d));
        assert_eq!(s.tree().text(s.find(wid::STATUS).unwrap()), Some("Deleted"));
        // Reopen, then Escape.
        tap_id(&mut s, del);
        s.frame(&mut r).unwrap();
        s.key(Key::Cancel);
        assert!(!s.tree().is_dialog_open(d), "Escape dismisses it");
    }

    #[test]
    fn the_dialog_fits_every_screen_class_and_is_clear_of_a_rounded_corner() {
        for (w, h, shape) in [
            (410, 502, fusuma::Shape::Rounded(70)),
            (600, 800, fusuma::Shape::Rect),
            (1024, 600, fusuma::Shape::Rect),
            (466, 466, fusuma::Shape::Circle),
        ] {
            let mut s = Showcase::new(w, h);
            App::shape(&mut s, shape);
            let mut r = fusuma::sumie::new(w, h).unwrap();
            s.frame(&mut r).unwrap();
            if let Some(tile) = s.tile(Page::Buttons) {
                tap_id(&mut s, tile);
            } else {
                s.set_page(Page::Buttons);
            }
            s.frame(&mut r).unwrap();
            if s.page() != Page::Buttons {
                // The tile is below the fold of a round screen: the page list scrolls, so go there directly.
                s.set_page(Page::Buttons);
                s.frame(&mut r).unwrap();
            }
            let del = s.widgets().delete.unwrap();
            tap_id(&mut s, del);
            s.frame(&mut r).unwrap();
            let rc = s.rect_of(s.dialog_nodes()[0].unwrap()).unwrap();
            assert!(
                rc.w > 0 && rc.h > 0 && rc.right() <= w as i32 && rc.bottom() <= h as i32,
                "{w}x{h}: {rc:?}"
            );
            if let fusuma::Shape::Circle = shape {
                assert!(
                    visible(rc.x, rc.y, w as i32, h as i32, (w / 2) as i32),
                    "{rc:?} corner on a circle"
                );
            }
        }
    }

    /// The gallery as a desktop host shows it, `w` x `h` pixels: never a watch, whatever the width.
    fn window(w: u32, h: u32) -> (Showcase, fusuma::sumie::Rgba) {
        let mut s = Showcase::new(w, h);
        s.send(Msg::Sliding(false));
        App::screen(
            &mut s,
            fusuma::Screen::new(w, h).with_form_factor(fusuma::FormFactor::Desktop),
        );
        let mut r = fusuma::sumie::new(w, h).unwrap();
        s.frame(&mut r).unwrap();
        (s, r)
    }

    /// Headless gallery layout only: insets model a keyboard occluding the bottom of the
    /// surface. This does not start a host, keyboard, compositor or device.
    #[test]
    fn mobile_gallery_pages_and_parts_are_reachable_in_phone_viewports() {
        let profiles = [
            ("narrow portrait", 320, 640, 0),
            ("portrait", 390, 844, 0),
            ("landscape", 844, 390, 0),
            ("keyboard inset", 390, 844, 300),
        ];
        for (profile, w, h, bottom) in profiles {
            let mut s = Showcase::new(w, h);
            s.send(Msg::Sliding(false));
            App::screen(
                &mut s,
                fusuma::Screen::new(w, h)
                    .with_form_factor(fusuma::FormFactor::Phone)
                    .with_system_insets(fusuma::Insets {
                        top: 0,
                        right: 0,
                        bottom,
                        left: 0,
                    }),
            );
            App::density(&mut s, fusuma::Density::Comfortable);
            s.set_page(Page::ALL[0]);
            let mut r = fusuma::sumie::new(w, h).unwrap();
            for (index, page) in Page::ALL.iter().enumerate() {
                s.frame(&mut r).unwrap();
                assert_eq!(s.page(), *page, "{profile}: page {index}");
                let content = s.find(wid::CONTENT).expect("page content");
                let viewport = s.rect_of(content).expect("page viewport");
                assert!(
                    viewport.w > 0 && viewport.h > 0,
                    "{profile}: {page:?}: {viewport:?}"
                );
                assert!(
                    viewport.x >= 0
                        && viewport.right() <= w as i32
                        && viewport.y >= 0
                        && viewport.bottom() <= (h - bottom) as i32,
                    "{profile}: {page:?}: page outside usable screen {viewport:?}"
                );
                assert!(
                    s.tree().scroll_max(content).is_some(),
                    "{profile}: {page:?}: page does not scroll"
                );
                for title in page.parts() {
                    let part = s
                        .tree()
                        .find_text(content, title)
                        .unwrap_or_else(|| panic!("{profile}: {page:?}: missing part {title}"));
                    let before = s.rect_of(part).expect("part bounds");
                    let offset = s.tree().scroll_offset(content).unwrap();
                    s.app
                        .tree_mut()
                        .scroll_to(content, offset + before.y - viewport.y);
                    s.frame(&mut r).unwrap();
                    let after = s.rect_of(part).expect("scrolled part bounds");
                    assert!(
                        after.y < viewport.bottom() && after.bottom() > viewport.y,
                        "{profile}: {page:?}: {title} remains outside page after scrolling: {after:?}, {viewport:?}"
                    );
                }
                let (_, next) = s.nav_buttons().expect("compact page navigation");
                let nav = s.rect_of(next).expect("next bounds");
                assert!(
                    nav.w > 0
                        && nav.h > 0
                        && nav.x >= 0
                        && nav.y >= 0
                        && nav.right() <= w as i32
                        && nav.bottom() <= (h - bottom) as i32,
                    "{profile}: {page:?}: next outside usable screen {nav:?}"
                );
                tap(&mut s, next);
                assert_eq!(
                    s.page(),
                    Page::ALL[(index + 1) % Page::COUNT],
                    "{profile}: tapping Next from {page:?}"
                );
            }
        }
    }

    /// Compact page controls name their direction and remain keyboard-operable in both designs.
    #[test]
    fn compact_page_navigation_has_named_visible_keyboard_actions() {
        for (width, height) in [(320, 640), (360, 780), (320, 240), (844, 390)] {
            for (design, dark) in [(0_u8, false), (0, true), (1, false), (1, true)] {
                let mut s = Showcase::new(width, height);
                s.send(Msg::Sliding(false));
                s.set_design(design);
                s.set_start(None, Some(dark), None, true, false);
                App::screen(
                    &mut s,
                    fusuma::Screen::new(width, height).with_form_factor(fusuma::FormFactor::Phone),
                );
                let mut r = fusuma::sumie::new(width, height).unwrap();
                for page in Page::ALL {
                    s.set_page(page);
                    s.frame(&mut r).unwrap();
                    let (prev, next) = s.nav_buttons().expect("compact navigation");
                    for (id, name) in [(prev, "Prev"), (next, "Next")] {
                        let semantic = s.tree().semantic(id).expect("button semantic");
                        assert_eq!(semantic.name, name, "{width}x{height}, design {design}");
                        let rect = s.rect_of(id).expect("button bounds");
                        assert!(
                            rect.w > 0
                                && rect.h > 0
                                && rect.x >= 0
                                && rect.y >= 0
                                && rect.right() <= width as i32
                                && rect.bottom() <= height as i32,
                            "{width}x{height}, design {design}, {page:?}, {name}: {rect:?}"
                        );
                    }
                    let title = s.find(wid::NAV_LABEL).expect("page title");
                    assert_eq!(s.tree().semantic(title).unwrap().name, page.name());
                    let (prev, title, next) = (
                        s.rect_of(prev).unwrap(),
                        s.rect_of(title).unwrap(),
                        s.rect_of(next).unwrap(),
                    );
                    assert!(
                        prev.right() <= title.x && title.right() <= next.x,
                        "{width}x{height}, design {design}, {page:?}: {prev:?} {title:?} {next:?}"
                    );
                }
                s.set_page(Page::Buttons);
                s.frame(&mut r).unwrap();
                let (_, next) = s.nav_buttons().expect("compact navigation");
                assert!(s.app.tree_mut().focus(next));
                assert_eq!(s.tree().focused(), Some(next));
                s.key(Key::Activate);
                assert_eq!(s.page(), Page::List);
                s.frame(&mut r).unwrap();
                let (prev, _) = s.nav_buttons().expect("navigation after rebuild");
                assert!(s.app.tree_mut().focus(prev));
                s.key(Key::Activate);
                assert_eq!(s.page(), Page::Buttons);
            }
        }
    }

    /// A touch-like pointer sequence, not a native touch or compositor test.
    #[test]
    fn mobile_gallery_page_scrolls_by_pointer_drag() {
        let (w, h) = (390, 844);
        let mut s = Showcase::new(w, h);
        s.send(Msg::Sliding(false));
        App::screen(
            &mut s,
            fusuma::Screen::new(w, h).with_form_factor(fusuma::FormFactor::Phone),
        );
        App::density(&mut s, fusuma::Density::Comfortable);
        s.set_page(Page::Buttons);
        let mut r = fusuma::sumie::new(w, h).unwrap();
        s.frame(&mut r).unwrap();
        let content = s.find(wid::CONTENT).unwrap();
        let view = s.rect_of(content).unwrap();
        assert!(s.tree().scroll_max(content).unwrap() > 0);
        // The leftmost 18px belongs to the closed phone navigation drawer's
        // widened splitter hit target. Its edge drag is tested separately by
        // `on_a_phone_the_sidebar_is_a_drawer_pulled_from_the_edge_by_a_finger`.
        // Start in the actual page interior to exercise vertical scrolling.
        let from = Point::new(
            view.x + (view.w as i32 / 2),
            view.y + (view.h as i32 * 3 / 4),
        );
        let to = Point::new(from.x, from.y - 100);
        assert_eq!(
            s.tree().scroll_offset(content),
            Some(0),
            "drag starts at the top"
        );
        s.pointer(Pointer::Down(from));
        s.pointer(Pointer::Move(to));
        let during_drag = s.tree().scroll_offset(content).unwrap();
        assert!(
            !s.model().nav.is_held(),
            "interior drag must not own the drawer"
        );
        assert!(
            during_drag > 0,
            "finger movement did not scroll the real Buttons page: view={view:?}, from={from:?}, to={to:?}, max={:?}",
            s.tree().scroll_max(content),
        );
        s.pointer(Pointer::Up(to));
        let after_release = s.tree().scroll_offset(content).unwrap();
        s.pointer(Pointer::Leave);
        s.frame(&mut r).unwrap();
        assert!(
            s.tree().scroll_offset(content).unwrap() > 0,
            "drag position was lost after release/frame: during={during_drag}, released={after_release}, view={view:?}"
        );
    }

    /// Models a bottom keyboard inset arriving after a field is focused. No actual
    /// keyboard is involved; `App::text` tests the shared editor path only.
    #[test]
    fn mobile_gallery_focused_field_survives_keyboard_inset() {
        let (w, h) = (390, 844);
        let mut s = Showcase::new(w, h);
        s.send(Msg::Sliding(false));
        let screen = fusuma::Screen::new(w, h).with_form_factor(fusuma::FormFactor::Phone);
        App::screen(&mut s, screen);
        App::density(&mut s, fusuma::Density::Comfortable);
        s.set_page(Page::Text);
        let mut r = fusuma::sumie::new(w, h).unwrap();
        s.frame(&mut r).unwrap();
        let field = s.widgets().field.unwrap();
        tap(&mut s, field);
        assert!(
            App::wants_text(&s),
            "touch-like tap must focus the actual field"
        );
        App::screen(
            &mut s,
            screen.with_system_insets(fusuma::Insets {
                top: 0,
                right: 0,
                bottom: 300,
                left: 0,
            }),
        );
        s.frame(&mut r).unwrap();
        assert!(App::wants_text(&s), "system inset must not discard focus");
        let content = s.find(wid::CONTENT).unwrap();
        let viewport = s.rect_of(content).unwrap();
        let inset_field = s.widgets().field.unwrap();
        assert_eq!(field, inset_field, "insets must preserve editor identity");
        let rect = s.rect_of(field).unwrap();
        let offset = s.tree().scroll_offset(content).unwrap();
        s.app
            .tree_mut()
            .scroll_to(content, offset + rect.y - viewport.y);
        s.frame(&mut r).unwrap();
        let rect = s.rect_of(field).unwrap();
        assert!(
            rect.y < viewport.bottom() && rect.bottom() > viewport.y,
            "focused field must be reachable above the modeled keyboard: {rect:?}, {viewport:?}"
        );
        // A tap places the caret at the tapped glyph, not necessarily at the end.
        // Explicitly move to the end before checking the insertion result.
        App::edit(&mut s, fusuma::Edit::End(false));
        App::text(&mut s, "!");
        assert_eq!(s.tree().text(field), Some("Hello!"));
        App::screen(&mut s, screen);
        s.frame(&mut r).unwrap();
        assert_eq!(
            s.widgets().field,
            Some(field),
            "closing keyboard must preserve editor identity"
        );
        assert!(
            App::wants_text(&s),
            "closing keyboard must not discard focus"
        );
        App::text(&mut s, "?");
        assert_eq!(s.tree().text(field), Some("Hello!?"));
    }

    #[test]
    fn the_layout_follows_the_responsive_rules_of_the_screen() {
        // Navigation: a phone upright and sideways have the buttons, a tablet and a desktop the sidebar.
        for (w, h, side) in [
            (390, 844, false),
            (844, 390, false),
            (820, 1180, true),
            (1280, 800, true),
            (1920, 1080, true),
        ] {
            let (s, _) = window(w, h);
            assert_eq!(s.sidebar_item(Page::Buttons).is_some(), side, "{w}x{h}");
            assert_eq!(s.nav_buttons().is_some(), !side, "{w}x{h}");
        }
        // A phone sideways keeps the way between the pages on the row of the title: the page starts higher up.
        let (up, _) = window(390, 844);
        let (side, _) = window(844, 390);
        let top = |s: &Showcase| s.rect_of(s.nav_buttons().unwrap().0).unwrap().y;
        assert!(top(&side) < top(&up), "{} {}", top(&side), top(&up));
        // A wide window is filled to its edge: the layout follows the window.
        let (wide, _) = window(1920, 1080);
        let bar = wide.rect_of(wide.theme_button().unwrap()).unwrap();
        assert!(bar.right() > 1920 - 100, "fills the window: {bar:?}");
        let (mid, _) = window(1280, 800);
        assert!(
            mid.rect_of(mid.theme_button().unwrap()).unwrap().right() > 1280 - 40,
            "a window of the widest content fills"
        );
    }

    #[test]
    fn the_header_and_the_way_between_pages_fit_a_narrow_phone() {
        for w in (280..=420).step_by(10) {
            let (s, _) = window(w, 640);
            let (prev, next) = s.nav_buttons().unwrap();
            let theme = s.theme_button().unwrap();
            for (what, id) in [("next", next), ("prev", prev), ("theme", theme)] {
                let r = s.rect_of(id).unwrap();
                assert!(r.x >= 0 && r.right() <= w as i32, "{what} at {w}: {r:?}");
            }
        }
    }

    #[test]
    fn the_responsive_pictures_are_written_when_asked() {
        let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") else {
            return;
        };
        let only = std::env::var("FUSUMA_SHOWCASE_PAGES").unwrap_or_default();
        for (name, w, h) in [
            ("watch", 410, 502),
            ("small-phone", 360, 640),
            ("phone", 390, 844),
            ("phone-land", 844, 390),
            ("tablet", 820, 1180),
            ("desktop", 1280, 800),
            ("wide", 1920, 1080),
        ] {
            for page in Page::ALL {
                if !only.is_empty() && !only.split(',').any(|p| p == page.name()) {
                    continue;
                }
                let mut s = Showcase::new(w, h);
                s.send(Msg::Sliding(false));
                // As a desktop host (and so a phone's) declares itself: never a watch, whatever the width.
                let form = if name == "watch" {
                    fusuma::FormFactor::Watch
                } else {
                    fusuma::FormFactor::Desktop
                };
                App::screen(&mut s, fusuma::Screen::new(w, h).with_form_factor(form));
                let mut r = fusuma::sumie::new(w, h).unwrap();
                s.frame(&mut r).unwrap();
                s.set_page(page);
                settle(&mut s);
                s.frame(&mut r).unwrap();
                std::fs::write(
                    std::format!("{dir}/r-{name}-{}.png", page.name()),
                    fusuma::sumie::png(&r).unwrap(),
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn the_dialog_pictures_are_written_when_asked() {
        let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") else {
            return;
        };
        for (name, w, h, shape) in [
            ("tablet", 1024, 600, fusuma::Shape::Rect),
            ("watch", 410, 502, fusuma::Shape::Rounded(70)),
        ] {
            let mut s = Showcase::new(w, h);
            App::shape(&mut s, shape);
            let mut r = fusuma::sumie::new(w, h).unwrap();
            s.frame(&mut r).unwrap();
            if let Some(tile) = s.tile(Page::Buttons) {
                tap_id(&mut s, tile);
            } else {
                s.set_page(Page::Buttons);
            }
            s.frame(&mut r).unwrap();
            let del = s.widgets().delete.unwrap();
            tap_id(&mut s, del);
            s.frame(&mut r).unwrap();
            std::fs::write(
                std::format!("{dir}/dialog-{name}.png"),
                fusuma::sumie::png(&r).unwrap(),
            )
            .unwrap();
        }
    }

    /// Lets the page that slid in settle, and lays it out.
    fn settle(s: &mut Showcase) {
        App::tick(s, 2000);
        let measure = fusuma::sumie::new(8, 8).unwrap();
        s.layout(&measure);
    }

    #[test]
    fn regression_a_start_in_the_look_it_has_is_kept_when_the_system_turns() {
        // A browser in a light scheme took the web screenshots asking for `dark=1`: the start was dark already, so it
        // stayed on the system's look, and the light appearance told after it turned the page light.
        for dark in [true, false] {
            let (mut s, _) = app();
            App::appearance(&mut s, dark);
            s.set_start(Some("Buttons"), Some(dark), None, true, false);
            App::appearance(&mut s, !dark);
            assert_eq!(s.is_dark(), dark);
        }
    }

    #[test]
    fn the_parts_made_only_when_what_they_show_changes_follow_everything_they_show() {
        // The sidebar, the dropdown and a watch's tiles are skipped on a pass where their key is as it was, so the key has
        // to name all they show: the page, the mode, the palette, the design.
        let (mut s, _) = app();
        let checked = |s: &Showcase, id: Id| s.tree().is_checked(s.find(id).unwrap());
        let at = |p: &Palette| Palette::ALL.iter().position(|x| x.name == p.name).unwrap();
        s.send(Msg::ThemeMenu(true));
        assert!(checked(&s, nth(wid::THEME_ROW0, 0)) && !checked(&s, nth(wid::THEME_ROW0, 1)));
        s.send(Msg::UseDark(false));
        assert!(
            !checked(&s, nth(wid::THEME_ROW0, 0)) && checked(&s, nth(wid::THEME_ROW0, 1)),
            "the dropdown follows the mode"
        );
        let (washi, ocean) = (at(&Palette::WASHI), at(&Palette::OCEAN));
        assert!(checked(&s, nth(wid::PALETTE_ROW0, washi)));
        s.send(Msg::UsePalette(ocean as u8, 255));
        assert!(
            checked(&s, nth(wid::PALETTE_ROW0, ocean))
                && !checked(&s, nth(wid::PALETTE_ROW0, washi)),
            "and the palette"
        );
        // The sidebar: the page that is on, and the pages the design has.
        assert!(s.tree().is_checked(s.sidebar_item(Page::Buttons).unwrap()));
        s.send(Msg::Show(Page::List));
        assert!(s.tree().is_checked(s.sidebar_item(Page::List).unwrap()));
        assert!(!s.tree().is_checked(s.sidebar_item(Page::Buttons).unwrap()));
        assert!(s.sidebar_item(Page::Elevation).is_some());
        s.send(Msg::UsePalette(at(&Design::Cyberdeck.palette()) as u8, 255));
        assert_eq!(
            s.sidebar_item(Page::Elevation),
            None,
            "Cyberdeck has no such page"
        );
        s.send(Msg::UsePalette(washi as u8, 255));
        assert!(s.sidebar_item(Page::Elevation).is_some());

        // A watch's header button names the palette, and the design decides the tiles.
        let (mut w, _) = watch();
        let label = |w: &Showcase| {
            let mut b = Buf::new();
            let _ = b.write_str(w.tree().text(w.theme_button().unwrap()).unwrap());
            b
        };
        let before = label(&w);
        w.send(Msg::UsePalette(ocean as u8, 255));
        assert_ne!(
            label(&w).text(),
            before.text(),
            "the button follows the palette"
        );
        assert!(w.tile(Page::Elevation).is_some());
        w.send(Msg::UsePalette(at(&Design::Cyberdeck.palette()) as u8, 255));
        assert_eq!(w.tile(Page::Elevation), None);
    }

    #[test]
    fn a_message_is_no_bigger_than_the_text_it_can_carry() {
        // Every widget that answers has a place in the table of handlers, and a place is as big as a message: with a
        // palette in one (144 bytes) the table of 256 was 40 KB of a chip's memory.
        assert!(
            core::mem::size_of::<Msg>() <= core::mem::size_of::<fusuma::InputText>() + 8,
            "{} bytes",
            core::mem::size_of::<Msg>()
        );
    }

    #[test]
    fn the_messages_of_a_session_played_again_lead_to_the_same_state() {
        // What a person did is a list of messages, and the state is those messages applied in order: a host can record a
        // session and a test can play it back with no screen at all.
        let mut app: Runner<Demo, NODES, HANDLERS, 128> = Runner::new(1024, 600);
        let mut r = fusuma::sumie::new(1024, 600).unwrap();
        let press = |app: &mut Runner<Demo, NODES, HANDLERS, 128>, r: &mut _, id: Id| {
            app.frame(r).unwrap();
            let node = app.tree().find(id).unwrap_or_else(|| panic!("no {id:?}"));
            let at = app.tree().rect(node).unwrap();
            let p = Point::new(at.x + (at.w / 2) as i32, at.y + (at.h / 2) as i32);
            for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
                app.pointer(e);
            }
            app.tick(300);
        };
        // The sidebar scrolls, so a page far down it is asked for as its row would.
        app.send(Msg::Go(Page::Buttons));
        press(&mut app, &mut r, wid::CLICK_ME);
        press(&mut app, &mut r, wid::CLICK_ME);
        press(&mut app, &mut r, wid::DELETE);
        press(&mut app, &mut r, wid::DIALOG_OK);
        app.send(Msg::Go(Page::Selection));
        press(&mut app, &mut r, wid::CHECK1);
        press(&mut app, &mut r, nth(wid::RADIO0, 2));
        app.send(Msg::Go(Page::Text));
        press(&mut app, &mut r, wid::FIELD);
        App::text(&mut app, " there");
        app.key(Key::Activate);
        app.send(Msg::Go(Page::Progress));
        press(&mut app, &mut r, wid::START);
        for _ in 0..20 {
            app.tick(100);
            app.frame(&mut r).unwrap();
        }
        press(&mut app, &mut r, wid::THEME_BUTTON);
        press(&mut app, &mut r, nth(wid::THEME_ROW0, 1));
        press(&mut app, &mut r, wid::DESIGN_BUTTON);
        press(&mut app, &mut r, nth(wid::DESIGN_ROW0, 1));
        App::resized(&mut app, 600, 800, 100);
        press(&mut app, &mut r, wid::NEXT);

        let now = app.state().clone();
        assert_eq!(
            (now.clicks, now.dark, now.palette.design(), now.page),
            (2, false, Design::Cyberdeck, Page::Overview),
            "the session did what it was meant to: {}",
            now.status.text()
        );
        assert_eq!(now.typed.as_str(), "Hello there");
        assert!(
            now.fill_ms > 0 && now.location && now.size == 2,
            "{} {} {}",
            now.fill_ms,
            now.location,
            now.size
        );
        assert_eq!(app.lost(), fusuma::Lost::default(), "nothing was dropped");
        let log: std::vec::Vec<Msg> = app.log().map(|(_, m)| m).collect();
        assert!(log.len() > 30 && log.len() < 128, "{} messages", log.len());
        let again = Runner::<Demo, NODES, HANDLERS, 128>::replay(Model::new(), log);
        assert_eq!(again, now);
    }

    #[test]
    fn the_new_page_slides_in_from_the_right_and_settles_in_its_place() {
        let (mut s, mut r) = app();
        s.send(Msg::Sliding(true));
        go(&mut s, Page::Navigation);
        s.frame(&mut r).unwrap();
        let c = s.find(wid::CONTENT).unwrap();
        let (dx, _) = s.tree().slide_offset(c).unwrap();
        assert!(dx > 0, "it starts to the right: {dx}");
        let mut last = dx;
        while App::tick(&mut s, 16) {
            s.frame(&mut r).unwrap();
            let now = s.tree().slide_offset(c).unwrap().0;
            assert!(now <= last, "it only comes closer");
            last = now;
        }
        assert_eq!(s.tree().slide_offset(c), Some((0, 0)));
    }

    #[test]
    fn the_tabs_choose_one_page_of_the_navigation_page_and_say_so() {
        let (mut s, _) = app();
        go(&mut s, Page::Navigation);
        settle(&mut s);
        let tabs = s.widgets().tabs.map(Option::unwrap);
        assert!(s.tree().is_checked(tabs[0]));
        tap(&mut s, tabs[2]);
        assert!(s.tree().is_checked(tabs[2]) && !s.tree().is_checked(tabs[0]));
        assert_eq!(
            s.tree().text(s.tree().find(pages::wid::TAB_LABEL).unwrap()),
            Some("Settings tab")
        );
        // The choice is kept when the page is left and come back to.
        go(&mut s, Page::Buttons);
        go(&mut s, Page::Navigation);
        settle(&mut s);
        assert!(s.tree().is_checked(s.widgets().tabs[2].unwrap()));
    }

    #[test]
    fn the_menu_opens_below_its_button_a_row_shows_a_toast_and_the_dialog_is_not_dismissed() {
        let (mut s, _) = app();
        go(&mut s, Page::Navigation);
        settle(&mut s);
        let w = s.widgets();
        let (button, menu, toast) = (w.menu_button.unwrap(), w.menu.unwrap(), w.toast.unwrap());
        assert!(!s.tree().is_menu_open(menu));
        tap(&mut s, button);
        assert!(s.tree().is_menu_open(menu));
        settle(&mut s);
        let (m, b) = (s.rect_of(menu).unwrap(), s.rect_of(button).unwrap());
        assert!(m.y >= b.bottom(), "below the button: {m:?} {b:?}");
        let row = s.widgets().menu_items[1].unwrap();
        tap(&mut s, row);
        assert!(!s.tree().is_menu_open(menu), "choosing closes it");
        assert!(
            s.tree().is_toast_shown(toast),
            "and a toast says what was chosen"
        );
        assert_eq!(s.tree().text(s.find(wid::STATUS).unwrap()), Some("Edit"));
        // Dismissing the menu is not a dismissal of the confirmation dialog.
        tap(&mut s, button);
        let outside = Point::new(s.device().width as i32 - 3, s.device().height as i32 - 3);
        for e in [Pointer::Down(outside), Pointer::Up(outside), Pointer::Leave] {
            s.pointer(e);
        }
        assert!(!s.tree().is_menu_open(menu));
        assert_ne!(
            s.tree().text(s.find(wid::STATUS).unwrap()),
            Some("Cancelled")
        );
        assert!(!s.tree().is_dialog_open(s.dialog_nodes()[0].unwrap()));
    }

    #[test]
    fn a_swipe_and_a_long_press_on_the_card_are_counted_and_shown() {
        let (mut s, _) = app();
        go(&mut s, Page::Navigation);
        settle(&mut s);
        let card = s.widgets().card.unwrap();
        let r = s.rect_of(card).unwrap();
        let p = Point::new(r.x + 20, r.y + (r.h / 2) as i32);
        s.pointer(Pointer::Down(p));
        s.pointer(Pointer::Move(Point::new(p.x + 60, p.y)));
        s.pointer(Pointer::Up(Point::new(p.x + 60, p.y)));
        s.pointer(Pointer::Leave);
        assert_eq!(
            s.tree()
                .text(s.tree().find(pages::wid::CARD_LABEL).unwrap()),
            Some("Swiped Right (1)")
        );
        s.pointer(Pointer::Down(p));
        App::tick(&mut s, 600);
        s.pointer(Pointer::Up(p));
        s.pointer(Pointer::Leave);
        assert!(s.tree().is_toast_shown(s.widgets().toast.unwrap()));
    }

    #[test]
    fn the_components_page_answers_every_part_and_says_what_happened() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Components);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let by = |s: &Showcase, name: &str| {
            s.tree()
                .semantics()
                .find(|n| n.name == name)
                .map(|n| n.id)
                .unwrap_or_else(|| panic!("no '{name}' on the page"))
        };
        // The page scrolls: a part below the window is focused (which scrolls to it) before it is pressed.
        let press = |s: &mut Showcase, r: &mut _, id| {
            s.app.tree_mut().focus(id);
            s.frame(r).unwrap();
            tap(s, id);
        };
        let status = |s: &Showcase| {
            s.find(wid::STATUS)
                .and_then(|id| s.tree().text(id))
                .map(std::string::ToString::to_string)
        };
        // The segmented control.
        let week = by(&s, "Week");
        press(&mut s, &mut r, week);
        assert_eq!(s.model().segment, 1);
        assert_eq!(status(&s).as_deref(), Some("Week"));
        // A chip toggles, and several can be on.
        let bt = by(&s, "Bluetooth");
        press(&mut s, &mut r, bt);
        assert_eq!(s.model().chips, [true, true, false]);
        assert_eq!(status(&s).as_deref(), Some("Bluetooth on"));
        let wifi = by(&s, "Wi-Fi");
        press(&mut s, &mut r, wifi);
        assert_eq!(s.model().chips, [false, true, false]);
        // Pagination: page 3 is current, the next arrow goes to 4, a number goes there.
        assert_eq!(s.model().page_no, 3);
        let next = by_icon(&s, Icon::ChevronRight);
        press(&mut s, &mut r, next);
        assert_eq!(s.model().page_no, 4);
        assert_eq!(status(&s).as_deref(), Some("Page 4"));
        let last = by(&s, "24");
        press(&mut s, &mut r, last);
        assert_eq!(s.model().page_no, 24);
        s.frame(&mut r).unwrap();
        assert!(
            s.tree().is_disabled(by_icon(&s, Icon::ChevronRight)),
            "no page after the last"
        );
        // The steps move on, and come round to the first again.
        let more = by(&s, "Next step");
        press(&mut s, &mut r, more);
        assert_eq!((s.model().step, status(&s).as_deref()), (2, Some("Step 3")));
        press(&mut s, &mut r, more);
        assert_eq!(s.model().step, 0);
        // The snackbar and a breadcrumb.
        let undo = by(&s, "Undo");
        press(&mut s, &mut r, undo);
        assert_eq!(status(&s).as_deref(), Some("Undone"));
        let home = by(&s, "Home");
        press(&mut s, &mut r, home);
        assert_eq!(status(&s).as_deref(), Some("Back to Home"));
    }

    #[test]
    fn the_platform_appearance_switches_dark_and_light_and_a_repeat_changes_nothing() {
        let (mut s, mut r) = app();
        let was = s.is_dark();
        App::appearance(&mut s, !was);
        assert_eq!(s.is_dark(), !was);
        s.frame(&mut r).unwrap();
        App::appearance(&mut s, !was);
        assert_eq!(s.is_dark(), !was, "the same again keeps it");
        App::appearance(&mut s, was);
        assert_eq!(s.is_dark(), was);
    }

    #[test]
    fn a_kept_mode_comes_back_and_a_stale_word_is_ignored() {
        for m in Mode::ALL {
            assert_eq!(Mode::from_key(m.key()), Some(m));
        }
        assert_eq!(Mode::from_key("Dark"), None);
        assert_eq!(Mode::from_key(""), None);
        let (mut s, _) = app();
        assert_eq!(s.mode(), Mode::System);
        s.set_start_mode(Mode::Dark);
        assert!(s.is_dark() && s.mode() == Mode::Dark);
        s.set_start_mode(Mode::Light);
        assert!(!s.is_dark() && s.mode() == Mode::Light);
        // The same mode again changes nothing.
        s.set_start_mode(Mode::Light);
        assert_eq!(s.mode(), Mode::Light);
    }

    #[test]
    fn system_follows_the_platform_and_light_or_dark_do_not_until_system_is_chosen_again() {
        let (mut s, mut r) = app();
        assert_eq!(s.model().mode, Mode::System, "the app starts by following");
        App::appearance(&mut s, false);
        assert!(!s.is_dark(), "it follows");
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Washi \u{b7} System")
        );
        s.send(Msg::Mode(2));
        assert!(
            s.is_dark() && s.model().mode == Mode::Dark,
            "Dark is chosen"
        );
        App::appearance(&mut s, true);
        App::appearance(&mut s, false);
        assert!(s.is_dark(), "a chosen mode does not follow the platform");
        s.send(Msg::Mode(1));
        App::appearance(&mut s, true);
        assert!(!s.is_dark(), "Light stays light");
        // System again: it takes what the platform said last, at once.
        s.send(Msg::Mode(0));
        assert!(s.is_dark(), "the platform said dark last");
        App::appearance(&mut s, false);
        assert!(!s.is_dark());
        s.frame(&mut r).unwrap();
        assert_eq!(r.pixel(1023, 599).unwrap(), s.theme().colors.background);
        assert_eq!(
            s.tree().text(s.theme_button().unwrap()),
            Some("Washi \u{b7} System")
        );
    }

    #[test]
    fn the_theme_dropdown_has_system_light_dark_and_the_palettes_and_the_design_has_its_own() {
        let (mut s, mut r) = app();
        // A wide screen: the design is in a dropdown of its own, the theme dropdown has no design rows.
        let design = s.design_button().unwrap();
        tap(&mut s, design);
        s.frame(&mut r).unwrap();
        assert!(s.find(nth(wid::DESIGN_ROW0, 1)).is_some());
        assert!(s.tree().is_menu_open(s.find(wid::DESIGN_MENU).unwrap()));
        assert!(!s.tree().is_menu_open(s.find(wid::THEME_MENU).unwrap()));
        // A press outside closes it (and is not a press on what is under it).
        let theme = s.theme_button().unwrap();
        tap(&mut s, theme);
        s.frame(&mut r).unwrap();
        assert!(!s.tree().is_menu_open(s.find(wid::DESIGN_MENU).unwrap()));
        tap(&mut s, theme);
        s.frame(&mut r).unwrap();
        assert!(
            s.tree().is_menu_open(s.find(wid::THEME_MENU).unwrap())
                && !s.tree().is_menu_open(s.find(wid::DESIGN_MENU).unwrap()),
            "one dropdown at a time"
        );
        for (i, name) in ["System", "Light", "Dark"].into_iter().enumerate() {
            assert_eq!(s.tree().text(s.theme_row(i).unwrap()), Some(name));
        }
        assert!(s.tree().is_checked(s.theme_row(0).unwrap()), "System is on");
        assert_eq!(
            (0..Palette::ALL.len())
                .filter(|i| s.find(nth(wid::PALETTE_ROW0, *i)).is_some())
                .count(),
            palette_order(Design::Fusuma).count()
        );
        // A phone has one dropdown with the designs in it, and no button of the design.
        let mut p = Showcase::new(500, 900);
        assert!(p.design_button().is_none());
        let theme = p.theme_button().unwrap();
        tap(&mut p, theme);
        let mut r = fusuma::sumie::new(500, 900).unwrap();
        p.frame(&mut r).unwrap();
        assert!(p.find(nth(wid::DESIGN_ROW0, 1)).is_some());
        assert!(p.theme_row(2).is_some());
    }

    #[test]
    fn the_images_page_shows_one_picture_filled_and_placed_eight_ways() {
        use fusuma::{Anchor, Fit};
        let (mut s, mut r) = app();
        go(&mut s, Page::Images);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let ids: std::vec::Vec<_> = (0..8)
            .map(|k| s.find(nth(wid::IMAGE0, k)).unwrap())
            .collect();
        assert_eq!(ids.len(), 8);
        let fits: std::vec::Vec<_> = ids
            .iter()
            .map(|i| s.tree().image_fit(*i).unwrap())
            .collect();
        for fit in [Fit::Own, Fit::Fill, Fit::Contain, Fit::Cover] {
            assert!(fits.contains(&fit), "{fit:?}");
        }
        let anchors: std::vec::Vec<_> = ids
            .iter()
            .map(|i| s.tree().image_anchor(*i).unwrap())
            .collect();
        assert!(anchors.contains(&Anchor::TOP_LEFT) && anchors.contains(&Anchor::BOTTOM_RIGHT));
        // Cover and Contain differ in what they draw in the same box.
        let rect = |fit| {
            let id = *ids
                .iter()
                .find(|i| s.tree().image_fit(**i) == Some(fit))
                .unwrap();
            s.rect_of(id).unwrap()
        };
        assert_eq!(
            rect(Fit::Cover).w,
            rect(Fit::Contain).w,
            "the boxes are alike"
        );
    }

    #[test]
    fn the_long_list_shows_a_few_rows_of_two_thousand_and_a_row_sends_its_own_number() {
        let (mut s, mut r) = app();
        go(&mut s, Page::LongList);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let list = s.find(wid::LONG).unwrap();
        let before = s.tree().len();
        let names = |s: &Showcase| -> std::vec::Vec<usize> {
            s.tree()
                .semantics()
                .filter_map(|n| n.name.split(' ').nth(1)?.parse().ok())
                .collect()
        };
        let first = names(&s);
        assert_eq!(first.first(), Some(&0));
        assert!(first.len() < 12, "a pool, not 2000: {first:?}");
        // Wheel far down: other rows, the same tree.
        let lr = s.rect_of(list).unwrap();
        s.pointer(Pointer::Wheel(Point::new(lr.x + 10, lr.y + 10), 90_000));
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let now = names(&s);
        assert!(now[0] > 1000, "{now:?}");
        assert!(now.windows(2).all(|w| w[1] == w[0] + 1), "{now:?}");
        assert_eq!(s.tree().len(), before, "the tree did not grow");
        // The button of a row sends that row's number.
        let lr = s.rect_of(list).unwrap();
        let (k, pick) = s
            .tree()
            .semantics()
            .filter(|n| n.name == "Pick")
            .map(|n| n.id)
            .enumerate()
            .find(|(_, id)| {
                let r = s.rect_of(*id).unwrap();
                r.y >= lr.y && r.y + r.h as i32 <= lr.y + lr.h as i32
            })
            .unwrap();
        tap(&mut s, pick);
        let row = |k: usize| {
            now[k + (now.len() - s.tree().semantics().filter(|n| n.name == "Pick").count())]
        };
        assert_eq!(usize::from(s.model().x.long_pick), row(k));
    }

    #[test]
    fn the_long_list_rows_follow_the_text_size_and_the_loading_request_is_answered_later() {
        let (mut s, mut r) = app();
        go(&mut s, Page::LongList);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let row_h = |s: &Showcase| {
            let ids: std::vec::Vec<_> = s
                .tree()
                .semantics()
                .filter(|n| n.name == "Pick")
                .map(|n| s.rect_of(n.id).unwrap())
                .collect();
            ids[1].y - ids[0].y
        };
        let small = row_h(&s);
        s.set_text_scale(200);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        assert!(row_h(&s) > small, "{} then {small}", row_h(&s));
        s.set_text_scale(100);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        // The request: on its way at once, answered 1.2 s later, and again the next time.
        assert_eq!(s.model().x.load, 0);
        let load = s.find(wid::LOAD).unwrap();
        tap(&mut s, load);
        assert_eq!(s.model().x.load, 1, "on its way");
        s.frame(&mut r).unwrap();
        let named = |s: &Showcase, name: &str| s.tree().semantics().any(|n| n.name == name);
        assert!(named(&s, "Loading..."), "the button says so");
        assert!(
            s.tree()
                .semantics()
                .any(|n| n.role == fusuma::Role::Progress),
            "a spinner turns"
        );
        App::tick(&mut s, 1000);
        assert_eq!(s.model().x.load, 1, "not yet");
        App::tick(&mut s, 400);
        assert_eq!((s.model().x.load, s.model().x.loaded), (2, 1), "answered");
        s.frame(&mut r).unwrap();
        assert!(named(&s, "Load") && !named(&s, "Loading..."));
        assert!(
            !s.tree()
                .semantics()
                .any(|n| n.role == fusuma::Role::Progress),
            "the spinner stops"
        );
        assert!(
            s.tree().semantics().any(|n| n.name == "Answered 1 time(s)"),
            "and the answer shows"
        );
        let load = s.find(wid::LOAD).unwrap();
        tap(&mut s, load);
        App::tick(&mut s, 1300);
        assert_eq!(s.model().x.loaded, 2);
    }

    #[test]
    fn the_effects_page_draws_its_swatches_and_its_shader_moves() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Effects);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        use fusuma::render::Probe;
        let grab = |r: &fusuma::sumie::Rgba| {
            let mut v = std::vec::Vec::new();
            for y in (0..600).step_by(3) {
                for x in (0..1024).step_by(3) {
                    v.push(r.pixel(x, y));
                }
            }
            v
        };
        let first = grab(&r);
        assert!(
            first
                .iter()
                .any(|c| c.is_some_and(|c| c.r > 200 && c.b < 100)),
            "the sun colour is drawn"
        );
        App::tick(&mut s, 600);
        s.frame(&mut r).unwrap();
        assert_ne!(first, grab(&r), "the shader moved the picture");
    }

    #[test]
    fn live_effects_are_off_until_asked_and_then_draw() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Effects);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        assert!(!s.model().x.live_effects, "off by default");
        let off = s.tree().len();
        s.send(pages::PageMsg::LiveEffects(true));
        settle(&mut s);
        s.frame(&mut r).unwrap();
        assert!(s.model().x.live_effects);
        assert!(
            s.tree().len() > off + 20,
            "the moving light is built only when on"
        );
        s.send(pages::PageMsg::LiveEffects(false));
        settle(&mut s);
        s.frame(&mut r).unwrap();
        assert_eq!(s.tree().len(), off, "and gone again when off");
    }

    /// When screenshots are requested, show the Effects controls below the first viewport as well.
    #[test]
    fn the_glass_frost_controls_are_written_when_asked() {
        let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") else {
            return;
        };
        for dark in [true, false] {
            let (mut s, mut r) = app();
            choose_design(&mut s, Design::Glass);
            if !dark {
                toggle_theme(&mut s);
            }
            go(&mut s, Page::Effects);
            s.frame(&mut r).unwrap();
            s.pointer(Pointer::Wheel(Point::new(700, 400), 400));
            s.frame(&mut r).unwrap();
            std::fs::write(
                std::format!(
                    "{dir}/glass-{}-Effects-scrolled.png",
                    if dark { "dark" } else { "light" }
                ),
                fusuma::sumie::png(&r).unwrap(),
            )
            .unwrap();
        }
    }

    #[test]
    fn regression_glass_frost_controls_keep_explicit_values_and_the_other_default() {
        let (mut s, mut r) = app();
        choose_design(&mut s, Design::Glass);
        go(&mut s, Page::Effects);
        s.frame(&mut r).unwrap();
        assert_eq!(
            (s.theme().decor.frost_blur, s.theme().decor.frost_tint),
            (14, 232)
        );
        assert_eq!(
            s.model().frost_values(),
            (14, 910),
            "the sliders show the design defaults"
        );
        assert!(
            s.tree()
                .semantics()
                .any(|n| n.name == "Tint may be raised to keep text readable.")
        );
        s.send(pages::PageMsg::FrostTint(400));
        s.frame(&mut r).unwrap();
        assert_eq!(
            (s.theme().decor.frost_blur, s.theme().decor.frost_tint),
            (14, 102)
        );
        s.send(pages::PageMsg::FrostBlur(6));
        s.send(pages::PageMsg::FrostTint(550));
        s.frame(&mut r).unwrap();
        assert_eq!(
            (s.theme().decor.frost_blur, s.theme().decor.frost_tint),
            (6, 140)
        );
        assert_eq!(
            s.model().frost_values(),
            (6, 550),
            "returning to the old values stays explicit"
        );
        let (mut second, mut second_renderer) = app();
        choose_design(&mut second, Design::Glass);
        second.send(pages::PageMsg::FrostBlur(9));
        second.frame(&mut second_renderer).unwrap();
        assert_eq!(
            (
                second.theme().decor.frost_blur,
                second.theme().decor.frost_tint
            ),
            (9, 232),
            "changing blur keeps the design tint"
        );
    }

    #[test]
    fn the_effects_page_chooses_the_shimmer_way_and_speed_and_the_frost() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Effects);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        assert_eq!(
            (s.model().x.shimmer_way, s.model().x.shimmer_tenths),
            (0, 14)
        );
        s.send(pages::PageMsg::ShimmerWay(2));
        s.send(pages::PageMsg::ShimmerTenths(5));
        s.send(pages::PageMsg::FrostBlur(99));
        s.send(pages::PageMsg::FrostTint(400));
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let x = &s.model().x;
        assert_eq!((x.shimmer_way, x.shimmer_tenths), (2, 5));
        assert_eq!((x.frost_blur, x.frost_tint), (24, 400), "blur is capped");
        // The theme the page is drawn with carries the glass.
        let t = s
            .model()
            .theme(&fusuma::Env::new(fusuma::Screen::new(1024, 600)));
        assert_eq!((t.decor.frost_blur, t.decor.frost_tint), (24, 102));
    }

    #[test]
    fn the_pickers_page_edits_tags_opens_the_palette_and_the_side_sheet() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Pickers);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let press = |s: &mut Showcase, r: &mut fusuma::sumie::Rgba, name: &str| {
            let id = s
                .tree()
                .semantics()
                .find(|n| n.name == name)
                .map(|n| n.id)
                .unwrap_or_else(|| panic!("no {name}"));
            let _ = s.app.tree_mut().focus(id);
            s.frame(r).unwrap();
            s.layout(&fusuma::sumie::new(8, 8).unwrap());
            let at = s.rect_of(id).expect("placed");
            let p = Point::new(at.x + (at.w / 2) as i32, at.y + (at.h / 2) as i32);
            for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
                s.pointer(e);
            }
            settle(s);
            s.frame(r).unwrap();
        };
        let tags = |s: &Showcase| {
            let x = s.model().x;
            (x.tag_n, x.tags[0], x.tags[1])
        };
        let (n, a, b) = tags(&s);
        assert_eq!((n, a.as_str(), b.as_str()), (2, "rust", "ui"));
        press(&mut s, &mut r, "rust");
        let (n, a, _) = tags(&s);
        assert_eq!(
            (n, a.as_str()),
            (1, "ui"),
            "the tag pressed goes, the others stay"
        );
        // The palette: opens, a command runs and it closes.
        press(&mut s, &mut r, "Command palette");
        assert!(s.model().x.palette_open);
        press(&mut s, &mut r, "Save as");
        assert!(!s.model().x.palette_open);
        assert_eq!(s.model().status.text(), "Ran Save as");
        // The side sheet.
        press(&mut s, &mut r, "Side sheet");
        assert!(s.model().x.drawer_open);
        press(&mut s, &mut r, "Close");
        assert!(!s.model().x.drawer_open);
        // The navigation drawer opens and a destination closes it.
        press(&mut s, &mut r, "Navigation drawer");
        assert!(s.model().x.nav_open);
        press(&mut s, &mut r, "Library");
        assert!(!s.model().x.nav_open);
        // The number stepper counts up from 3 to its ceiling of 10 and stops there.
        assert_eq!(s.model().x.count, 3);
        let names: std::vec::Vec<std::string::String> = s
            .tree()
            .semantics()
            .map(|n| std::string::String::from(n.name))
            .collect();
        // The sidebar's counts come first; the stepper's number is the last "3" before its "+".
        let at = names.iter().rposition(|n| n == "3").expect("the number");
        press(&mut s, &mut r, &names[at + 1]);
        assert_eq!(s.model().x.count, 4);
    }

    #[test]
    fn the_patterns_page_dismisses_opens_selects_and_splits() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Patterns);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let has = |s: &Showcase, name: &str| s.tree().semantics().any(|n| n.name == name);
        let press = |s: &mut Showcase, r: &mut fusuma::sumie::Rgba, name: &str| {
            let id = s
                .tree()
                .semantics()
                .find(|n| n.name == name)
                .map(|n| n.id)
                .unwrap_or_else(|| panic!("no {name}"));
            // A part of a page that scrolls is brought into view first, as a keyboard would.
            let _ = s.app.tree_mut().focus(id);
            s.frame(r).unwrap();
            s.layout(&fusuma::sumie::new(8, 8).unwrap());
            let at = s.rect_of(id).expect("placed");
            let p = Point::new(at.x + (at.w / 2) as i32, at.y + (at.h / 2) as i32);
            for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
                s.pointer(e);
            }
            settle(s);
            s.frame(r).unwrap();
        };
        assert!(has(&s, "No messages") && has(&s, "Low battery"));
        // `grid_tracks`: a label column of a fixed width and a value column that takes the rest.
        assert!(has(&s, "Grace Hopper") && has(&s, "Analyst"));
        // The alert is dismissed, and asked for again.
        let close = s
            .tree()
            .semantics()
            .find(|n| n.name.contains("ismiss") || n.name == "x" || n.name == "\u{d7}")
            .map(|n| n.id)
            .expect("the alert has a way to dismiss it");
        tap(&mut s, close);
        assert!(!s.model().x.alert_open);
        assert!(!has(&s, "Low battery"));
        press(&mut s, &mut r, "Show the alert again");
        assert!(s.model().x.alert_open && has(&s, "Low battery"));
        // The sheet opens from its button and closes from its own.
        assert!(!has(&s, "Copy link"), "a closed sheet is not there");
        press(&mut s, &mut r, "Open the sheet");
        assert!(s.model().x.sheet_open);
        assert!(has(&s, "Copy link"));
        App::tick(&mut s, 600);
        s.frame(&mut r).unwrap();
        press(&mut s, &mut r, "Copy link");
        assert!(!s.model().x.sheet_open);
        // The rail chooses a place.
        press(&mut s, &mut r, "Settings");
        assert_eq!(s.model().x.rail, 2);
        // The hover card shows when the pointer rests on its anchor.
        assert!(!has(&s, "Ada Lovelace"));
        let ada = s
            .tree()
            .semantics()
            .find(|n| n.name == "Ada")
            .map(|n| n.id)
            .unwrap();
        let _ = s.app.tree_mut().focus(ada);
        s.frame(&mut r).unwrap();
        s.layout(&fusuma::sumie::new(8, 8).unwrap());
        let at = s.rect_of(ada).unwrap();
        s.pointer(Pointer::Move(Point::new(at.x + 5, at.y + 5)));
        for _ in 0..6 {
            App::tick(&mut s, 200);
            s.frame(&mut r).unwrap();
        }
        assert!(has(&s, "Ada Lovelace"), "it shows after a rest");
        s.pointer(Pointer::Leave);
        for _ in 0..6 {
            App::tick(&mut s, 200);
            s.frame(&mut r).unwrap();
        }
        assert!(!has(&s, "Ada Lovelace"), "and goes when the pointer leaves");
        // The stacked split keeps its bar between a tenth and nine tenths.
        s.send(Msg::VSplit(300));
        assert_eq!(s.model().x.vsplit, 300);
        s.send(Msg::VSplit(5));
        assert_eq!(s.model().x.vsplit, 100);
    }

    #[test]
    fn an_embedded_gallery_is_only_the_page_in_one_column() {
        let (mut s, _r) = app();
        assert!(s.theme_button().is_some() && s.sidebar_item(Page::Buttons).is_some());
        s.set_start(Some("Buttons"), None, None, true, false);
        s.set_embed(true);
        settle(&mut s);
        assert!(s.theme_button().is_none(), "no header");
        assert!(s.design_button().is_none());
        assert!(s.sidebar_item(Page::Buttons).is_none(), "no sidebar");
        s.set_embed(false);
        settle(&mut s);
        assert!(s.theme_button().is_some(), "and back");
    }

    #[test]
    fn the_calendar_keeps_its_days_wide_enough_to_press_on_a_big_screen_and_a_small_one() {
        let (mut s, mut r) = app();
        go(&mut s, Page::DateTime);
        for (w, h) in [(1024, 600), (2048, 1200), (500, 900)] {
            App::resized(&mut s, w, h, 100);
            settle(&mut s);
            s.frame(&mut r).unwrap();
            let rect = |name: &str| {
                s.tree()
                    .semantics()
                    .filter(|n| n.name == name)
                    .last()
                    .map(|n| n.rect)
                    .unwrap_or_else(|| panic!("{w}x{h}: no '{name}'"))
            };
            let (mo, su) = (rect("Mo"), rect("Su"));
            let day = rect("20");
            assert!(
                day.w >= 28 && day.h >= 28,
                "{w}x{h}: a day is {}x{}, big enough to press",
                day.w,
                day.h
            );
            assert!(
                (su.x - mo.x) as u32 >= 6 * 28,
                "{w}x{h}: the week is {} wide",
                su.x - mo.x
            );
            assert!(
                (su.x - mo.x) as u32 <= 6 * 56,
                "{w}x{h}: and not wider than a month needs"
            );
        }
    }

    #[test]
    fn the_date_and_time_page_writes_out_what_the_pickers_hold() {
        let (mut s, mut r) = app();
        go(&mut s, Page::DateTime);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let has = |s: &Showcase, t: &str| s.tree().semantics().any(|n| n.name == t);
        assert!(has(&s, "Thursday") && has(&s, "26 November 2026") && has(&s, "at 09:30"));
        s.send(Msg::Day(27));
        s.send(Msg::TimeStep(fusuma::TimePart::Minute, 1));
        settle(&mut s);
        s.frame(&mut r).unwrap();
        assert!(has(&s, "Friday") && has(&s, "27 November 2026") && has(&s, "at 09:35"));
    }

    #[test]
    fn the_interaction_page_suggests_cities_moves_tasks_and_cuts_panes() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Interaction);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let has = |s: &Showcase, t: &str| s.tree().semantics().any(|n| n.name == t);
        assert!(!has(&s, "Lisbon"), "nothing typed, nothing suggested");
        // Typing "li" suggests the two cities that start so; choosing the second writes it in the box.
        s.send(Msg::CityInput(fusuma::InputText::new("li")));
        settle(&mut s);
        s.frame(&mut r).unwrap();
        assert!(has(&s, "Lima") && has(&s, "Lisbon") && !has(&s, "London"));
        s.send(Msg::CityPick(1));
        assert_eq!(s.model().x.city.as_str(), "Lisbon");
        assert_eq!(pages::cities_for("LISB"), ["Lisbon"], "any case");
        assert!(pages::cities_for("x").is_empty());
        // A task picked up and dropped in the other lane stays there; a drop with nothing carried moves nothing.
        assert_eq!(s.model().x.lanes, [0, 0, 1]);
        s.send(Msg::DropIn(1));
        assert_eq!(s.model().x.lanes, [0, 0, 1]);
        s.send(Msg::Carry(1));
        s.send(Msg::DropIn(1));
        assert_eq!(s.model().x.lanes, [0, 1, 1]);
        assert_eq!(s.model().x.carrying, 0);
        s.send(Msg::Carry(0));
        s.send(Msg::DropEnd);
        s.send(Msg::DropIn(1));
        assert_eq!(
            s.model().x.lanes,
            [0, 1, 1],
            "a cancelled drag drops nothing"
        );
        // The tiling starts with two panes, gains two, then starts again.
        assert_eq!(s.model().x.tiles.panes(), 2);
        s.send(Msg::TileAdd);
        s.send(Msg::TileAdd);
        assert_eq!(s.model().x.tiles.panes(), 4);
        s.send(Msg::TileResize(0, 300));
        s.send(Msg::TileAdd);
        assert_eq!(s.model().x.tiles.panes(), 2);
        s.send(Msg::Shift);
        assert!(s.model().x.shifted);
        settle(&mut s);
        s.frame(&mut r).unwrap();
    }

    #[cfg(feature = "charts")]
    #[test]
    fn the_charts_page_has_every_kind_and_a_tap_reads_a_value() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Charts);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let charts: std::vec::Vec<_> = s
            .tree()
            .semantics()
            .filter(|n| n.role == fusuma::ui::Role::Image)
            .map(|n| (n.id, n.rect))
            .collect();
        assert!(charts.len() >= 15, "{} charts", charts.len());
        // A tap on the first chart (the area chart) chooses a month, and the tree says which.
        let (id, at) = charts[0];
        let p = Point::new(at.x + (at.w / 2) as i32, at.y + (at.h / 2) as i32);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            s.app.tree_mut().pointer(e);
        }
        let value = s
            .tree()
            .semantics()
            .find(|n| n.id == id)
            .and_then(|n| n.value);
        assert!(
            value.is_some_and(|v| v >= 0),
            "a point is chosen: {value:?}"
        );
    }

    #[cfg(feature = "vector")]
    #[test]
    fn the_vector_page_plays_its_animations_and_holds_the_paused_one() {
        use fusuma::render::Probe;
        let (mut s, mut r) = app();
        go(&mut s, Page::Vector);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let grab = |r: &fusuma::sumie::Rgba| {
            let mut v = std::vec::Vec::new();
            for y in (0..600).step_by(2) {
                for x in (0..1024).step_by(2) {
                    v.push(r.pixel(x, y));
                }
            }
            v
        };
        let first = grab(&r);
        assert!(
            first
                .iter()
                .any(|c| c.is_some_and(|c| c.r > 200 && c.g < 120 && c.b < 100)),
            "the turning square is drawn in its red"
        );
        App::tick(&mut s, 400);
        s.frame(&mut r).unwrap();
        let later = grab(&r);
        assert_ne!(first, later, "the animations moved the picture");
        assert!(
            s.tree()
                .semantics()
                .filter(|n| n.role == fusuma::ui::Role::Image)
                .count()
                >= 8,
            "four animations and four pictures are told to a screen reader"
        );
    }

    #[test]
    fn the_data_and_pickers_pages_answer_every_part_and_keep_their_state() {
        let (mut s, mut r) = app();
        let by = |s: &Showcase, name: &str| {
            s.tree()
                .semantics()
                .filter(|n| n.name == name)
                .last()
                .map(|n| n.id)
                .unwrap_or_else(|| panic!("no '{name}' on the page"))
        };
        let press = |s: &mut Showcase, r: &mut _, name: &str| {
            let id = by(s, name);
            s.app.tree_mut().focus(id);
            s.frame(r).unwrap();
            tap(s, id);
        };
        let status = |s: &Showcase| {
            s.find(wid::STATUS)
                .and_then(|id| s.tree().text(id))
                .map(std::string::ToString::to_string)
        };
        // Data: a star, a carousel arrow.
        go(&mut s, Page::Data);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let stars: std::vec::Vec<_> = s
            .tree()
            .semantics()
            .filter(|n| n.name == "*")
            .map(|n| n.id)
            .collect();
        assert_eq!(stars.len(), 5);
        s.app.tree_mut().focus(stars[4]);
        s.frame(&mut r).unwrap();
        tap(&mut s, stars[4]);
        assert_eq!(s.model().x.rating, 5);
        assert_eq!(status(&s).as_deref(), Some("5 of 5"));
        tap_icon(&mut s, &mut r, Icon::ChevronRight);
        assert_eq!(s.model().x.slide, 1);
        assert!(s.tree().semantics().any(|n| n.name == "Pick a theme"));
        // Date and time: the calendar and the time.
        let press_icon = |s: &mut Showcase, r: &mut _, icon: Icon, nth: usize| {
            let id = s
                .tree()
                .semantics()
                .filter(|n| n.icon == Some(icon))
                .nth(nth)
                .map(|n| n.id)
                .unwrap_or_else(|| panic!("no {icon:?} on the page"));
            s.app.tree_mut().focus(id);
            s.frame(r).unwrap();
            tap(s, id);
        };
        go(&mut s, Page::DateTime);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        press(&mut s, &mut r, "20");
        assert_eq!(s.model().x.day, 20);
        assert_eq!(status(&s).as_deref(), Some("20 November 2026"));
        press_icon(&mut s, &mut r, Icon::ChevronRight, 0);
        assert_eq!((s.model().x.year, s.model().x.month), (2026, 12));
        press_icon(&mut s, &mut r, Icon::ChevronRight, 0);
        press_icon(&mut s, &mut r, Icon::ChevronLeft, 0);
        assert_eq!((s.model().x.year, s.model().x.month), (2026, 12));
        for _ in 0..12 {
            press_icon(&mut s, &mut r, Icon::ChevronRight, 0);
        }
        assert_eq!(
            (s.model().x.year, s.model().x.month),
            (2027, 12),
            "a year on"
        );
        // 31 December selected is held to the month's length when the month changes.
        s.send(Msg::Day(31));
        press_icon(&mut s, &mut r, Icon::ChevronLeft, 0);
        assert_eq!((s.model().x.month, s.model().x.day), (11, 30));
        // The hour's arrow up.
        press_icon(&mut s, &mut r, Icon::ChevronUp, 0);
        assert_eq!((s.model().x.hour, s.model().x.minute), (10, 30));
        assert_eq!(status(&s).as_deref(), Some("10:30"));
        // The minute's arrow down (the last on the page: the dropdowns above have arrows too) moves it back five.
        let down = s
            .tree()
            .semantics()
            .filter(|n| n.icon == Some(Icon::ChevronDown))
            .last()
            .map(|n| n.id)
            .unwrap();
        s.app.tree_mut().focus(down);
        s.frame(&mut r).unwrap();
        tap(&mut s, down);
        assert_eq!((s.model().x.hour, s.model().x.minute), (10, 25));
        // Pickers: the select, the tree, the fold.
        go(&mut s, Page::Pickers);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        // The select opens, and picking closes it and shows the choice.
        press(&mut s, &mut r, "Medium");
        assert!(s.model().x.size_open);
        press(&mut s, &mut r, "Large");
        assert_eq!((s.model().x.size, s.model().x.size_open), (Some(2), false));
        // The tree: folding hides the children and selects the folder.
        let before = s.tree().semantics().filter(|n| n.name == "lib.rs").count();
        assert_eq!(before, 1);
        // The page's own bar has chevrons too (the design and the palette); the fold is the last one.
        let fold = s
            .tree()
            .semantics()
            .filter(|n| n.icon == Some(Icon::ChevronDown))
            .last()
            .map(|n| n.id)
            .unwrap();
        s.app.tree_mut().focus(fold);
        s.frame(&mut r).unwrap();
        tap(&mut s, fold);
        assert!(!s.model().x.tree_open);
        assert_eq!(
            s.tree().semantics().filter(|n| n.name == "lib.rs").count(),
            0
        );
        // The fold opens.
        press(&mut s, &mut r, "More");
        assert!(s.model().x.fold);
        assert!(
            s.tree()
                .semantics()
                .any(|n| n.name == "Hidden until opened")
        );
    }

    #[test]
    fn a_bigger_font_size_makes_the_text_and_the_controls_bigger_and_keeps_the_page() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Buttons);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let before = s
            .rect_of(s.tree().find(pages::wid::CLICK_ME).unwrap())
            .unwrap();
        s.set_text_scale(150);
        s.frame(&mut r).unwrap();
        assert_eq!(s.text_scale(), 150);
        assert_eq!(s.page(), Page::Buttons, "the page is kept");
        let after = s
            .rect_of(s.tree().find(pages::wid::CLICK_ME).unwrap())
            .unwrap();
        assert!(
            after.h > before.h && after.w > before.w,
            "{before:?} {after:?}"
        );
        assert!(
            s.theme().text.body.line_height > Theme::DARK.text.body.line_height,
            "bigger text"
        );
        // The same value again changes nothing, and it is held to 50 to 400.
        let nodes = s.tree().len();
        s.set_text_scale(150);
        assert_eq!(s.tree().len(), nodes);
        s.set_text_scale(9000);
        assert_eq!(s.text_scale(), 400);
        s.set_text_scale(100);
        s.frame(&mut r).unwrap();
        assert_eq!(
            s.rect_of(s.tree().find(pages::wid::CLICK_ME).unwrap()),
            Some(before)
        );
    }

    #[test]
    fn right_to_left_mirrors_the_app_and_every_button_still_works() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Buttons);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let click = s.tree().find(pages::wid::CLICK_ME).unwrap();
        let del = s.tree().find(pages::wid::DELETE).unwrap();
        let (a, b) = (s.rect_of(click).unwrap(), s.rect_of(del).unwrap());
        assert!(a.x < b.x, "left to right: Click me is first, on the left");
        s.set_rtl(true);
        s.frame(&mut r).unwrap();
        let (a2, b2) = (s.rect_of(click).unwrap(), s.rect_of(del).unwrap());
        assert!(
            a2.x > b2.x,
            "right to left: Click me is on the right of Delete: {a2:?} {b2:?}"
        );
        // What was pressable still is, where it is now.
        tap(&mut s, click);
        assert!(
            s.tree()
                .text(s.tree().find(pages::wid::COUNTER).unwrap())
                .is_some_and(|t| t.contains('1'))
        );
        // The sidebar and the page are inside the screen.
        for n in s.tree().semantics() {
            assert!(
                n.rect.x >= 0 && n.rect.right() <= i32::try_from(s.device().width).unwrap() + 1,
                "{n:?}"
            );
        }
        s.set_rtl(false);
        s.frame(&mut r).unwrap();
        assert_eq!(s.rect_of(click), Some(a));
    }

    #[test]
    fn the_reading_page_wraps_its_text_and_scrolls_it() {
        let (mut s, mut r) = app();
        go(&mut s, Page::Reading);
        settle(&mut s);
        s.frame(&mut r).unwrap();
        let [_, para] = s.widgets().reading.map(Option::unwrap);
        let desktop = s.rect_of(para).unwrap();
        assert!(
            desktop.h > s.theme().text.body.line_height,
            "the desktop paragraph must wrap to more than one line: {desktop:?}"
        );
        // At the default size the updated font metrics let the desktop text fit in
        // 120px. Enlarge text, not the display scale, to create real overflow
        // while exercising the same Reading page and its native scroll view.
        s.set_text_scale(200);
        s.frame(&mut r).unwrap();
        let [view, para] = s.widgets().reading.map(Option::unwrap);
        let (v, p) = (s.rect_of(view).unwrap(), s.rect_of(para).unwrap());
        assert!(p.h > v.h, "more lines than fit: {p:?} in {v:?}");
        let max = s.tree().scroll_max(view).unwrap();
        assert!(max > 0, "overflow must expose a scroll range");
        assert_eq!(s.tree().scroll_offset(view), Some(0));
        let step = max.min(48);
        s.pointer(Pointer::Wheel(Point::new(v.x + 10, v.y + 10), step));
        assert_eq!(s.tree().scroll_offset(view), Some(step));
        s.frame(&mut r).unwrap();
        let moved = s.rect_of(para).unwrap();
        assert_eq!(moved.y, p.y - step, "paragraph moves with the scroll");
        assert_eq!(moved.h, p.h, "scrolling must not rewrap the text");
        // On a phone the same text at the default size is narrower, so it is taller.
        let (mut ph, mut pr) = phone();
        let (_, next) = ph.nav_buttons().unwrap();
        for _ in Page::ALL
            .iter()
            .skip_while(|p| **p != Page::Buttons)
            .take_while(|p| **p != Page::Reading)
            .skip(1)
        {
            tap(&mut ph, next);
        }
        tap(&mut ph, next);
        settle(&mut ph);
        ph.frame(&mut pr).unwrap();
        assert_eq!(ph.page(), Page::Reading);
        let phone_para = ph.widgets().reading[1].unwrap();
        let phone_rect = ph.rect_of(phone_para).unwrap();
        assert!(
            phone_rect.w < desktop.w,
            "phone {phone_rect:?}, desktop {desktop:?}"
        );
        assert!(
            phone_rect.h > desktop.h,
            "phone {phone_rect:?}, desktop {desktop:?}"
        );
    }

    /// The text of a frame of the text UI, a row to a line.
    fn cells_text(s: &mut Showcase, cols: u16, rows: u16) -> std::string::String {
        let mut g = fusuma::cells::Grid::new(
            cols,
            rows,
            std::vec![fusuma::cells::Cell::BLANK; usize::from(cols) * usize::from(rows)],
        )
        .unwrap();
        s.frame_cells(&mut g, &fusuma::CellTheme::UNICODE);
        let mut out = std::string::String::new();
        for y in 0..rows {
            let line: std::string::String = g
                .row(y)
                .unwrap()
                .iter()
                .filter(|c| !c.is_tail())
                .map(|c| c.ch)
                .collect();
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }

    fn tap_cells(s: &mut Showcase, id: NodeId) {
        s.layout(&fusuma::CellMeasure);
        let r = s.rect_of(id).unwrap();
        let p = Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            s.pointer(e);
        }
    }

    #[test]
    fn the_text_ui_draws_every_page_at_a_few_sizes() {
        for (cols, rows) in [(80u16, 24u16), (100, 30), (50, 24)] {
            let mut s = Showcase::new_cells(u32::from(cols), u32::from(rows));
            let want_class = Class::of(u32::from(cols) * CELL_PX);
            assert_eq!(s.class(), want_class, "{cols}x{rows}");
            for p in Page::ALL {
                if want_class == Class::Watch {
                    // The tile grid: open the page by its tile.
                    s.send(Msg::Back);
                    s.layout(&fusuma::CellMeasure);
                    if let Some(t) = s.tile(p) {
                        let _ = s.app.tree_mut().focus(t);
                        tap_cells(&mut s, t);
                    }
                } else {
                    s.set_page(p);
                }
                App::tick(&mut s, 1000);
                let text = cells_text(&mut s, cols, rows);
                if want_class == Class::Watch {
                    assert!(text.contains(p.name()), "{cols}x{rows} {p:?}:\n{text}");
                } else {
                    assert!(text.contains("Fusuma"), "{cols}x{rows} {p:?}:\n{text}");
                }
                if !want_class.is_compact() {
                    assert!(
                        text.contains(p.name()),
                        "{cols}x{rows}: the page's name\n{text}"
                    );
                }
                if p == Page::Selection && !want_class.is_compact() {
                    assert!(
                        text.contains("[x] Notifications") && text.contains("(•) Medium"),
                        "{text}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_text_ui_takes_taps_in_cells() {
        let mut s = Showcase::new_cells(100, 30);
        s.set_page(Page::Buttons);
        let click = s.widgets().click_me.unwrap();
        tap_cells(&mut s, click);
        assert_eq!(s.clicks(), 1);
        let text = cells_text(&mut s, 100, 30);
        assert!(text.contains("Clicked 1 times"), "{text}");
    }

    #[test]
    fn the_dropdown_pictures_are_written_when_asked() {
        let Ok(dir) = std::env::var("FUSUMA_SHOWCASE_PNG") else {
            return;
        };
        let (mut s, mut r) = app();
        let b = s.theme_button().unwrap();
        tap(&mut s, b);
        App::tick(&mut s, 1000);
        s.frame(&mut r).unwrap();
        std::fs::write(
            std::format!("{dir}/dropdown.png"),
            fusuma::sumie::png(&r).unwrap(),
        )
        .unwrap();
        // The design dropdown, and the theme dropdown on a phone (one dropdown for both).
        let (mut s, mut r) = app();
        let b = s.design_button().unwrap();
        tap(&mut s, b);
        App::tick(&mut s, 1000);
        s.frame(&mut r).unwrap();
        std::fs::write(
            std::format!("{dir}/dropdown-design.png"),
            fusuma::sumie::png(&r).unwrap(),
        )
        .unwrap();
        let mut s = Showcase::new(500, 900);
        let mut r = fusuma::sumie::new(500, 900).unwrap();
        let b = s.theme_button().unwrap();
        tap(&mut s, b);
        App::tick(&mut s, 1000);
        s.frame(&mut r).unwrap();
        std::fs::write(
            std::format!("{dir}/dropdown-phone.png"),
            fusuma::sumie::png(&r).unwrap(),
        )
        .unwrap();
    }

    /// What the web build draws at 1024 x 600 on a computer for the start `start` (`set_start`'s arguments), made as
    /// `fusuma-platform-web` makes it: its `fusuma.toml` (fonts, palette), then the palette, a desktop screen with a
    /// pointer and keys, the size, the start, the system's appearance, and frames. (The `text` feature, run-time
    /// glyphs at every size, is on as the web host has it: without it a heading is drawn from the nearest smaller
    /// atlas, and every page differed.)
    fn as_on_the_web(start: (Option<&str>, Option<bool>, bool)) -> fusuma::sumie::Rgba {
        use fusuma::{Input, Shell};
        let settings =
            fusuma::platform::Settings::from_toml(include_str!("../../showcase-web/fusuma.toml"))
                .unwrap();
        let fonts = fusuma::fonts::FontSet::choose(
            settings.fonts.preset.as_deref(),
            settings.fonts.sans.as_deref(),
            settings.fonts.mono.as_deref(),
        )
        .unwrap();
        let palette = fusuma::Palette::choose(
            settings.theme.palette.as_deref(),
            settings.theme.accent.as_deref(),
        )
        .unwrap();
        let mut r = fusuma::sumie::new(1024, 600).unwrap();
        r.set_fonts(fonts);
        let mut shell = Shell::new(Showcase::new(1024, 600));
        shell.input(Input::Palette(palette));
        shell.input(Input::Screen(
            fusuma::Screen::new(0, 0)
                .with_form_factor(fusuma::FormFactor::Desktop)
                .with_inputs(fusuma::Inputs::POINTER.with(fusuma::Inputs::KEYS)),
        ));
        shell.input(Input::Resize {
            width: 1024,
            height: 600,
            scale_percent: 100,
        });
        let (page, dark, menu) = start;
        shell.app.set_start(page, dark, None, true, menu);
        // A headless browser's scheme is light: what the address asks for wins over it.
        shell.input(Input::Appearance(false));
        for now in [0, 2000] {
            shell.frame(now, &mut r).unwrap();
        }
        r
    }

    /// The pictures the web build must draw, as it makes them (`as_on_the_web`). `scripts/web_shots.nu` compares a
    /// browser's screenshots with them.
    #[test]
    fn the_web_reference_pictures_are_written_when_asked() {
        let Ok(dir) = std::env::var("FUSUMA_WEB_REFERENCE") else {
            return;
        };
        let write = |name: std::string::String, r: fusuma::sumie::Rgba| {
            std::fs::write(
                std::format!("{dir}/{name}.png"),
                fusuma::sumie::png(&r).unwrap(),
            )
            .unwrap();
        };
        for (dark, mode) in [(true, "dark"), (false, "light")] {
            for p in Page::ALL {
                write(
                    std::format!("{mode}-{}", p.name()),
                    as_on_the_web((Some(p.name()), Some(dark), false)),
                );
            }
        }
        // The dropdown open, over the first page.
        write("dark-menu".into(), as_on_the_web((None, Some(true), true)));
    }
}
