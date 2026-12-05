//! The responsive part of the design system: what a layout needs to know to fit any screen, worked out from the [`Screen`]
//! alone. One value ([`Screen::responsive`]) says how the app navigates (tiles, a stack of pages, a sidebar), how wide its
//! margins are, how wide its content may grow, how many columns a grid may have and how wide the sidebar is, so that no app
//! keeps its own breakpoints. Everything is in pixels already (the screen's scale applied), like [`Metrics`](crate::Metrics).

use crate::screen::{Class, Screen, SizeClass};

/// The height class: by logical height, because a phone held sideways is wide and short, and a sidebar does not fit it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeightClass {
    /// Under 480 logical px: a phone in landscape, a watch. Room is scarce: no sidebar, no big headers.
    Short,
    /// 480 to 899.
    Medium,
    /// 900 and taller.
    Tall,
}

impl HeightClass {
    /// Shorter than this is `Short`.
    pub const MEDIUM_FROM: u32 = 480;
    /// Taller than this is `Tall`.
    pub const TALL_FROM: u32 = 900;

    /// The height class of `logical_height`.
    #[must_use]
    pub const fn of(logical_height: u32) -> Self {
        if logical_height < Self::MEDIUM_FROM {
            Self::Short
        } else if logical_height < Self::TALL_FROM {
            Self::Medium
        } else {
            Self::Tall
        }
    }
}

/// How an app moves between its pages on this screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    /// A home screen of tiles, then one page with a back button (a watch, a tiny panel).
    Tiles,
    /// One page at a time, with buttons to move between them (a phone, a short window).
    Stack,
    /// The list of pages beside the page (a tablet, a desktop window).
    Sidebar,
}

/// What a layout needs to fit this screen, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Responsive {
    /// The size class by width.
    pub width: SizeClass,
    /// The size class by height.
    pub height: HeightClass,
    /// How the app navigates.
    pub nav: Nav,
    /// The room between the edge of the screen and the app.
    pub margin: u32,
    /// The room between two cards of a grid, or two columns.
    pub gutter: u32,
    /// The widest the app's content grows; wider screens leave the rest empty (`u32::MAX`: no limit).
    pub max_content: u32,
    /// How many columns a grid of cards may have.
    /// What the page can use across: the screen (or the widest content) less the margins and the sidebar.
    pub content: u32,
    /// How many columns of at least [`min_column`](Self::min_column) the page holds (at least 1).
    pub columns: u8,
    /// How wide the sidebar is (0 when the navigation is not a sidebar).
    pub sidebar: u32,
    /// The least width of one column of an auto-fitting grid, so that a card never gets narrower than it can show.
    pub min_column: u32,
}

/// The widest content grows to, in logical pixels.
const MAX_CONTENT: u32 = 1440;
/// The least width of a column of cards, in logical pixels.
const MIN_COLUMN: u32 = 300;

/// `logical` pixels at `scale` percent.
const fn px(logical: u32, scale: u32) -> u32 {
    (logical as u64 * scale as u64 / 100) as u32
}

impl Responsive {
    /// The answers for `screen`.
    #[must_use]
    pub const fn of(screen: &Screen) -> Self {
        let scale = screen.scale();
        let width = SizeClass::of(screen.logical_width());
        let height = HeightClass::of(screen.logical_height());
        let nav = match screen.class() {
            Class::Watch => Nav::Tiles,
            c if c.is_compact() || matches!(height, HeightClass::Short) => Nav::Stack,
            _ => Nav::Sidebar,
        };
        let margin = match (screen.class(), width) {
            (Class::Watch, _) => 8,
            // Height is the scarce thing: a phone held sideways keeps its room for the content.
            (_, _) if matches!(height, HeightClass::Short) => 12,
            (_, SizeClass::Compact) => 16,
            (_, SizeClass::Medium) => 24,
            (_, SizeClass::Expanded) => 32,
        };
        let margin = px(margin, scale);
        let gutter = margin / 2;
        let sidebar = match (nav, width) {
            (Nav::Sidebar, SizeClass::Medium) => px(200, scale),
            (Nav::Sidebar, _) => px(240, scale),
            _ => 0,
        };
        let max_content = match width {
            SizeClass::Expanded => px(MAX_CONTENT, scale),
            _ => u32::MAX,
        };
        let min_column = px(MIN_COLUMN, scale);
        // What is left for the page once the margins and the sidebar are taken: as many columns of at least `min_column` as fit.
        let total = if screen.width < max_content {
            screen.width
        } else {
            max_content
        };
        let beside = if sidebar > 0 { sidebar + gutter } else { 0 };
        let content = total.saturating_sub(2 * margin + beside);
        let fit = (content + gutter) / (min_column + gutter);
        let columns = if matches!(nav, Nav::Tiles) || fit < 1 {
            1
        } else if fit > 255 {
            255
        } else {
            fit as u8
        };
        Self {
            width,
            height,
            nav,
            margin,
            gutter,
            max_content,
            content,
            columns,
            sidebar,
            min_column,
        }
    }
}

impl Screen {
    /// The height in logical pixels (pixels divided by the scale).
    #[must_use]
    pub const fn logical_height(&self) -> u32 {
        let h = self.height as u64 * 100 / self.scale() as u64;
        if h > u32::MAX as u64 {
            u32::MAX
        } else {
            h as u32
        }
    }

    /// What a layout needs to fit this screen: the navigation, the margins, the widest content, the columns.
    #[must_use]
    pub const fn responsive(&self) -> Responsive {
        Responsive::of(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::screen::FormFactor;

    /// A window of a desktop host: whatever its size, never a watch.
    fn at(w: u32, h: u32) -> Responsive {
        Screen::new(w, h)
            .with_form_factor(FormFactor::Desktop)
            .responsive()
    }

    fn watch() -> Responsive {
        Screen::new(410, 502)
            .with_form_factor(FormFactor::Watch)
            .responsive()
    }

    #[test]
    fn the_height_class_follows_the_logical_height() {
        for (h, c) in [
            (0, HeightClass::Short),
            (479, HeightClass::Short),
            (480, HeightClass::Medium),
            (899, HeightClass::Medium),
            (900, HeightClass::Tall),
        ] {
            assert_eq!(HeightClass::of(h), c, "{h}");
        }
        assert_eq!(Screen::new(10, 1000).logical_height(), 1000);
        let mut s = Screen::new(10, 1000);
        s.scale_percent = 200;
        assert_eq!(s.logical_height(), 500);
    }

    #[test]
    fn each_device_gets_its_navigation() {
        assert_eq!(watch().nav, Nav::Tiles, "a watch");
        assert_eq!(at(390, 844).nav, Nav::Stack, "a phone");
        assert_eq!(
            at(844, 390).nav,
            Nav::Stack,
            "a phone sideways is wide and short"
        );
        assert_eq!(at(820, 1180).nav, Nav::Sidebar, "a tablet");
        assert_eq!(at(1280, 800).nav, Nav::Sidebar, "a desktop window");
        assert_eq!(at(1280, 479).nav, Nav::Stack, "a short window");
        assert_eq!(at(639, 900).nav, Nav::Stack, "a narrow window");
        assert_eq!(
            at(640, 900).nav,
            Nav::Sidebar,
            "the least width of a sidebar"
        );
    }

    #[test]
    fn margins_grow_with_the_room_and_content_stops_growing() {
        let (p, t, d) = (at(390, 844), at(700, 900), at(1920, 1080));
        assert_eq!((p.margin, t.margin, d.margin), (16, 24, 32));
        assert_eq!(watch().margin, 8);
        assert_eq!(at(844, 390).margin, 12, "short: a phone sideways");
        assert_eq!(at(844, 480).margin, 32, "not short");
        assert_eq!(p.max_content, u32::MAX);
        assert_eq!(t.max_content, u32::MAX);
        assert_eq!(d.max_content, 1440);
        let mut big = Screen::new(2400, 1600);
        big.scale_percent = 200;
        let r = big.responsive();
        assert_eq!(
            (r.margin, r.max_content, r.columns),
            (64, 2880, 2),
            "in pixels"
        );
    }

    #[test]
    fn the_columns_are_as_many_as_the_page_holds_beside_the_sidebar() {
        let cols = |w, h| at(w, h).columns;
        assert_eq!(cols(390, 844), 1, "a phone");
        assert_eq!(cols(700, 900), 1, "a small tablet: 440 left of the page");
        assert_eq!(
            cols(820, 1180),
            1,
            "a tablet: 560 left, two columns need 612"
        );
        assert_eq!(cols(844, 390), 2, "a phone sideways has no sidebar");
        assert_eq!(cols(1280, 800), 3);
        assert_eq!(cols(1920, 1080), 3, "the content stops at 1440");
        assert_eq!(watch().columns, 1);
        let r = at(1920, 1080);
        assert_eq!((r.content, r.gutter, r.sidebar), (1120, 16, 240));
        assert_eq!(at(10, 10).columns, 1, "never none");
        assert_eq!(
            cols(624, 400),
            1,
            "a column is 300 and the gutters count: 600 left is not two"
        );
        assert_eq!(cols(630, 400), 2);
        assert_eq!(
            cols(2000, 400),
            4,
            "a short window has no sidebar: four columns of the widest content"
        );
        let mut huge = Screen::new(8000, 3000).with_form_factor(FormFactor::Desktop);
        huge.scale_percent = 100;
        assert_eq!(
            huge.responsive().columns,
            3,
            "capped by the widest content, and by four"
        );
        assert_eq!((at(390, 844).sidebar, at(844, 390).sidebar), (0, 0));
        assert_eq!(at(700, 900).sidebar, 200);
        assert_eq!(at(1280, 800).sidebar, 240);
    }

    #[test]
    fn the_sizes_follow_the_scale() {
        let mut s = Screen::new(2160, 3200);
        s.scale_percent = 300;
        // 720 x 1066 logical: a medium window.
        let r = s.responsive();
        assert_eq!(
            (r.width, r.margin, r.sidebar, r.min_column),
            (SizeClass::Medium, 72, 600, 900)
        );
    }
}
