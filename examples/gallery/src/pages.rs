//! The showcase's pages as views: each is a function of the app's state, built from the same widgets as before, and the
//! messages they send are the one place the app's state changes (`Showcase::page_message`).

use fusuma::grid;
use fusuma::{
    Children, accordion, alert, area_chart, avatar, badge, banner, breadcrumbs, button, card,
    checkbox, chip, code_block, column, divider, each, elevated, gauge, gestures, icon, item, menu,
    named, pagination, paragraph, progress, property_grid, property_read_only, property_row, radio,
    row, scroll, section, segmented, slider, snackbar, spacer, stat_card, stepper, steps, switch,
    tab, tab_bar, tag, text, text_field, text_fmt, toast, wrap,
};
use fusuma::{CrossAlign, Either, Elevation, Icon, Id, Length, Round, Surface, Swipe, SwipeDir};
use fusuma::{Fade, Tone};
use fusuma::{Style, View, styled};
use fusuma::{
    avatar_group, button_group, chip_group, fab, form_field, icon_badge, key_value, marks,
    navigation_bar, search_bar, split_button, toggle_group, toolbar, top_bar,
};
use fusuma::{
    bar_chart, calendar, carousel, kbd, line_chart, rating, segments, select, show, spinner,
    split_view, sprite, table, tile, time_picker, timeline, tree_item, virtual_rows, widget,
};
use fusuma::{
    dismissible_alert, empty_state, hover_card, navigation_rail, scroll_x, skeleton,
    split_view_vertical,
};
use fusuma::{draggable, drop_target};

/// The names the app gives the widgets the tests and the rest of the app look for.
pub mod wid {
    use fusuma::Id;

    pub const COUNTER: Id = Id::new(1);
    pub const TIP: Id = Id::new(253);
    pub const TIP_RICH: Id = Id::new(254);
    pub const CLICK_ME: Id = Id::new(2);
    pub const DELETE: Id = Id::new(3);
    pub const CHECK0: Id = Id::new(4);
    pub const CHECK1: Id = Id::new(5);
    pub const CHECK2: Id = Id::new(6);
    pub const RADIO0: Id = Id::new(7);
    pub const RADIO_LABEL: Id = Id::new(10);
    pub const LIST: Id = Id::new(11);
    pub const LIST_LABEL: Id = Id::new(12);
    pub const SWITCH: Id = Id::new(13);
    pub const SLIDER: Id = Id::new(14);
    pub const SLIDER_LABEL: Id = Id::new(15);
    pub const BAR: Id = Id::new(16);
    pub const BAR_LABEL: Id = Id::new(17);
    pub const START: Id = Id::new(18);
    pub const RESET: Id = Id::new(19);
    pub const FIELD: Id = Id::new(20);
    pub const ECHO: Id = Id::new(21);
    pub const TAB0: Id = Id::new(22);
    pub const TAB_LABEL: Id = Id::new(25);
    pub const MENU_BUTTON: Id = Id::new(26);
    pub const MENU: Id = Id::new(27);
    pub const MENU_ITEM0: Id = Id::new(28);
    pub const TOAST: Id = Id::new(31);
    pub const CARD: Id = Id::new(32);
    pub const CARD_LABEL: Id = Id::new(33);
    pub const READING: Id = Id::new(34);
    pub const READING_TEXT: Id = Id::new(35);
    /// The search field of the Icons page.
    pub const ICON_FIELD: Id = Id::new(36);
    /// The first of the twelve rows of the list.
    pub const ITEM0: Id = Id::new(40);

    // The parts of the screen around the page.
    /// The page on show (on a watch's home screen, the grid of tiles).
    pub const CONTENT: Id = Id::new(101);
    /// The line that says what happened.
    pub const STATUS: Id = Id::new(102);
    /// A watch's back button.
    pub const BACK: Id = Id::new(103);
    /// A phone's Previous button, the name of the page and the Next button.
    pub const PREV: Id = Id::new(104);
    pub const NAV_LABEL: Id = Id::new(105);
    pub const NEXT: Id = Id::new(106);
    /// The button of the theme dropdown, the dropdown, and its System, Light and Dark rows.
    pub const THEME_BUTTON: Id = Id::new(107);
    pub const THEME_MENU: Id = Id::new(108);
    pub const THEME_ROW0: Id = Id::new(109);
    /// The dropdown's rows of the designs (Fusuma, Cyberdeck, Glass).
    pub const DESIGN_ROW0: Id = Id::new(470);
    /// The button of the design dropdown and the dropdown (a wide screen).
    pub const DESIGN_BUTTON: Id = Id::new(119);
    pub const DESIGN_MENU: Id = Id::new(120);
    /// A watch's palette tile.
    /// The confirmation dialog, its Cancel button and its Delete button.
    pub const DIALOG: Id = Id::new(114);
    pub const DIALOG_CANCEL: Id = Id::new(115);
    pub const DIALOG_OK: Id = Id::new(116);
    /// The sidebar's entry of the first page; the others follow in `Page::ALL`'s order.
    pub const SIDEBAR0: Id = Id::new(130);
    pub const SIDE_FILTER: Id = Id::new(255);
    pub const SIDE_ROW0: Id = Id::new(300);
    /// A watch's tile of the first page.
    pub const TILE0: Id = Id::new(160);
    /// The dropdown's row of the first palette, in `Palette::ALL`'s order.
    pub const PALETTE_ROW0: Id = Id::new(200);
    /// The pictures of the Images page (eight).
    pub const IMAGE0: Id = Id::new(240);
    /// The long list and its button.
    pub const LONG: Id = Id::new(250);
    pub const LOAD: Id = Id::new(251);
    /// The anchor of the hover card on the Patterns page.
    pub const HOVER: Id = Id::new(252);
    /// The Code button under a page, the chips of its parts (twelve) and the chips of the tabs of a part's code (six).
    #[cfg(feature = "code")]
    pub const CODE_BUTTON: Id = Id::new(400);
    #[cfg(feature = "code")]
    pub const CODE_PART0: Id = Id::new(401);
    #[cfg(feature = "code")]
    pub const CODE_TAB0: Id = Id::new(420);
    /// The section button of the first of the landing page's category cards (nine).
    pub const HOME0: Id = Id::new(440);
    /// Landing-page preference labels and controls, four consecutive IDs each.
    pub const HOME_PREF_LABEL0: Id = Id::new(500);
    pub const HOME_PREF_CONTROL0: Id = Id::new(504);
    /// The sidebar's collapse button, and the rail's buttons (the landing page and nine sections) when it is collapsed.
    /// The phone's menu button, which opens the drawer.
    pub const SIDE_OPEN: Id = Id::new(449);
    pub const SIDE_TOGGLE: Id = Id::new(450);
    pub const RAIL0: Id = Id::new(451);
}

/// What the pages send.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PageMsg {
    /// The primary button of the Buttons page.
    Click,
    /// The Delete button: ask for confirmation.
    AskDelete,
    /// The Notifications checkbox.
    Notify(bool),
    /// The Location checkbox.
    Location(bool),
    /// A radio button of the size group.
    Size(u8),
    /// A radio button of the screen edges group on the Foundations page.
    Edges(u8),
    /// A row of the list.
    Pick(u8),
    /// A row of the long list, by its number.
    LongPick(u16),
    /// The long list asks for more, which comes later.
    Load,
    /// What the long list asked for has come.
    Loaded,
    /// The Wi-Fi switch.
    Wifi(bool),
    /// The volume slider, in thousandths.
    Volume(u16),
    /// Start or pause the progress bar.
    StartStop,
    /// Reset the progress bar.
    Reset,
    /// The text field changed to this.
    Typed(fusuma::InputText),
    /// Enter was pressed in the text field.
    Submit,
    /// A tab was chosen.
    Tab(u8),
    /// The Menu button.
    MenuOpen,
    /// A row of the menu was pressed.
    MenuChoice(u8),
    /// The menu was dismissed.
    MenuDismiss,
    /// The card was swiped.
    Swiped(SwipeDir),
    /// The card was held.
    Held,
    /// Fewer seats.
    Fewer,
    /// More seats.
    More,
    /// A segment of the segmented control.
    Segment(u8),
    /// A page of the pagination.
    PageTo(u32),
    /// The search field of the Icons page changed to this.
    IconQuery(fusuma::InputText),
    /// Enter in the search field: back to the first page of what was found.
    IconSubmit,
    /// A page of the Icons page.
    IconPage(u32),
    /// Outline (0) or filled (1) on the Icons page.
    IconFill(u8),
    /// How the elevation is drawn: 0 as the design says, 1 sheets, 2 blur, 3 off.
    Shadows(u8),
    /// The softness of the blurred elevation, in thousandths.
    Blur(u16),
    /// The shape of the corners: 0 as the design says, 1 round, 2 cut, 3 scooped, 4 square.
    CornerShape(u8),
    /// The corners that are shaped: 0 all, 1 top right and bottom left, 2 the two on top, 3 the top left one.
    CornerSet(u8),
    /// The corner lines: 0 the design's own, 1 off, 2 short, 3 long.
    CornerLines(u8),
    /// The way the shimmer sweeps: 0 right, 1 left, 2 down, 3 up.
    ShimmerWay(u8),
    /// How long one sweep of the shimmer takes, in tenths of a second (0 stops it).
    ShimmerTenths(u16),
    /// Live effects (moving light, shaders, radiance) on or off. Off until asked: they cost CPU every frame.
    LiveEffects(bool),
    /// What the chosen item does when chosen (an index in `SelectFx::ALL`).
    SelectFx(u8),
    /// How far the frosted glass blurs, in pixels.
    FrostBlur(u16),
    /// How much of the card colour lies over the frosted glass, 0 to 1000.
    FrostTint(u16),
    /// How round, a quarter of a percent (250 is the design's own).
    Roundness(u16),
    /// An icon of the Icons page, by its index.
    IconPick(u16),
    /// A chip.
    Chip(u8),
    /// A step is chosen (the Components page moves on to it).
    StepTo(u8),
    /// A part of the breadcrumbs.
    Crumb(u8),
    /// The snackbar's action.
    Undo,
    /// The split view's bar moved to this many thousandths.
    Split(u16),
    /// The vertical split's bar moved to this many thousandths.
    VSplit(u16),
    /// The alert was dismissed (`true`) or asked for again.
    AlertDismiss(bool),
    /// The bottom sheet opens or closes.
    Sheet(bool),
    /// The tag field's draft changed to this.
    TagInput(fusuma::InputText),
    /// Enter in the tag field: the draft becomes a tag.
    TagAdd,
    /// This tag was pressed: it goes.
    TagRemove(fusuma::InputText),
    /// The code boxes' field changed to this.
    OtpInput(fusuma::InputText),
    /// An end of the range moved (thousandths).
    RangeLow(u16),
    /// The other end of the range moved.
    RangeHigh(u16),
    /// A swatch of the colour picker.
    Swatch(u8),
    /// Something was dropped on the drop zone.
    Dropped,
    /// The command palette opens or closes.
    CommandPalette(bool),
    /// The palette's search changed to this.
    PaletteQuery(fusuma::InputText),
    /// A command of the palette, by its place among those shown.
    PalettePick(u8),
    /// The side sheet opens or closes.
    Drawer(bool),
    /// The navigation drawer opens or closes.
    NavDrawer(bool),
    /// The number stepper holds this.
    Count(i32),
    /// A place of the navigation rail.
    Rail(u8),
    /// A day of the calendar.
    Day(u8),
    /// The calendar's arrows: a month back or on.
    MonthBy(i32),
    /// A step of the time picker.
    TimeStep(fusuma::TimePart, i32),
    /// The select's button, an option of it, or a press outside its menu.
    SelectToggle,
    /// An option of the select.
    SelectPick(usize),
    /// A press outside the select's menu.
    SelectClose,
    /// A star of the rating.
    Rate(u8),
    /// A place of the navigation bar or rail.
    BarNav(u8),
    /// A part of the toggle group.
    BarToggle(u8),
    /// A chip of the chip group.
    BarChip(u8),
    /// A part of the button group.
    BarAct(u8),
    /// The split button's main part, and its arrow.
    BarMain,
    /// The split button's arrow.
    BarMore,
    /// The floating action button: one more person in the group.
    BarAdd,
    /// The search bar's text changed, or Enter was pressed in it.
    BarSearch,
    /// Enter in the search bar.
    BarSubmit,
    /// A page of the carousel.
    Slide(usize),
    /// The accordion's heading.
    Fold,
    /// A tree row's triangle (the folder) or the row itself.
    TreeToggle,
    /// A row of the tree.
    TreeSelect(u8),

    // What the screen around the page sends.
    /// An entry of the sidebar: show the page and say so.
    Go(crate::Page),
    /// A section or group row of the sidebar: fold it or open it (the bit of `Model::fold`).
    FoldRow(u8),
    /// The sidebar's collapse button: down to a rail of icons, or back.
    SideToggle,
    /// The bar beside the sidebar was pulled to this share of the row, in thousandths.
    SideDrag(u16),
    /// The bar was let go.
    SideRelease,
    /// The landing page's preferences.
    Animate(bool),
    /// The animation speed, an index of `SPEEDS`.
    Speed(u8),
    /// The layout direction: right to left or not.
    Rtl(bool),
    /// The patterns: the design's own (0), off (1) or on (2).
    Patterns(u8),
    /// The filter box of the sidebar was typed in.
    SideFilter(fusuma::InputText),
    /// A jump row under the page on show: scroll to the part of the page it names (its place in `Page::parts`).
    Jump(u8),
    /// The "Code" row under the page on show: open the code and scroll to it.
    #[cfg(feature = "code")]
    JumpToCode,
    /// Show the page, from the host (an address, a script): nothing is said.
    Show(crate::Page),
    /// A tile of a watch's home screen: open the page.
    Open(crate::Page),
    /// A watch's back button.
    Back,
    /// A phone's Previous and Next buttons.
    Prev,
    /// A phone's Next button.
    Next,
    /// Open or close the theme dropdown.
    ThemeMenu(bool),
    /// Open or close the design dropdown (a wide screen has one for the design and one for the theme).
    DesignMenu(bool),
    /// The dropdown's System (0), Light (1) or Dark (2) row.
    Mode(u8),
    /// What the platform says it is now, dark (`true`) or light: it shows when the mode is System.
    System(bool),
    /// A palette of the dropdown, by its place in `Palette::ALL`.
    Palette(u8),
    /// A design of the dropdown, by its place in `Design::ALL`: it starts with its own palette.
    Design(u8),
    /// The colours the host's settings ask for: a palette by its place in `Palette::ALL`, and the main action put on it
    /// by its place in `Accent::ALL` (255 for the palette's own). Two numbers and not the colours themselves, which
    /// would make every message, and every widget's place in the table of handlers, 150 bytes.
    UsePalette(u8, u8),
    /// The dialog's Cancel button, its Delete button, and a press outside it.
    DialogCancel,
    /// The dialog's Delete button.
    DialogDelete,
    /// A press outside the dialog.
    DialogDismiss,
    /// A frame went by, so many milliseconds long (only while the progress bar runs).
    Tick(u32),
    /// The device or its window changed in a way a layout cares about.
    Device(fusuma::Screen),
    /// The host's control-density choice.
    Density(fusuma::Density),
    /// Dark or light, as a host's settings say it (nothing is said in the status line).
    UseDark(bool),
    /// Whether a page that is chosen slides in (not for a host that takes pictures).
    Sliding(bool),
    /// Whether only the page is shown, with no header, sidebar or status line (for a page that frames the gallery).
    Embed(bool),
    /// The text of the city box on the Interaction page.
    CityInput(fusuma::InputText),
    /// A suggestion of the city box, by its place among those that match.
    CityPick(u8),
    /// A task is picked up (its number).
    Carry(u8),
    /// What is carried is dropped in a lane.
    DropIn(u8),
    /// The drag ended over nothing.
    DropEnd,
    /// The panel that moves, slides in and reorders.
    Shift,
    /// A bar between two panes was dragged: the cut and its place in thousandths.
    TileResize(u16, u16),
    /// Cut the biggest pane in two, or put the panes back as they were.
    TileAdd,
    /// The Code button under the page: open the code or close it.
    Code,
    /// A part of the page, in the chips over the code (its place in `Page::parts`).
    CodePart(u8),
    /// A tab of the code of that part.
    CodeTab(u8),
    /// Nothing: the view is made again (a benchmark).
    Idle,
    /// A value the page shows changes (a benchmark).
    Bench,
}

/// What the Data and Pickers pages keep: the split, the date and time, the select, the rating, the carousel, the accordion and
/// the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extra {
    /// Which codes are open, and the tab each shows.
    pub code: crate::code::CodeState,
    pub split: u16,
    pub vsplit: u16,
    pub alert_open: bool,
    pub sheet_open: bool,
    /// The tags of the tag field, how many there are, and the draft of the next.
    pub tags: [fusuma::InputText; 5],
    pub tag_n: u8,
    pub tag_draft: fusuma::InputText,
    /// What the one-time code holds.
    pub otp: fusuma::InputText,
    /// The ends of the range, in thousandths.
    pub range: (u16, u16),
    /// The swatch chosen.
    pub swatch: u8,
    /// How many times something was dropped on the drop zone.
    pub dropped: u8,
    pub palette_open: bool,
    pub palette_query: fusuma::InputText,
    pub drawer_open: bool,
    pub nav_open: bool,
    pub count: i32,
    pub rail: u8,
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub size: Option<usize>,
    pub size_open: bool,
    pub rating: u8,
    pub slide: usize,
    pub fold: bool,
    pub tree_open: bool,
    pub tree_row: u8,
    pub bar_nav: u8,
    pub toggles: [bool; 3],
    pub filters: [bool; 4],
    pub people: usize,
    /// The page of icons on show, from 1.
    pub icon_page: u32,
    /// The icon chosen on the Icons page, by index.
    pub icon_pick: u16,
    /// Whether the Icons page shows the icons filled in.
    pub icon_filled: bool,
    /// How the elevation is drawn (see [`PageMsg::Shadows`]).
    pub shadows: u8,
    /// How soft the blurred elevation is, in thousandths.
    pub blur: u16,
    /// The corner shape (see [`PageMsg::CornerShape`]).
    pub corner_shape: u8,
    /// Which corners are shaped (see [`PageMsg::CornerSet`]).
    pub corner_set: u8,
    /// The corner lines of the Shape page (see [`PageMsg::CornerLines`]).
    pub corner_lines: u8,
    pub shimmer_way: u8,
    pub shimmer_tenths: u16,
    /// Whether the moving effects are drawn (off by default: they run every frame).
    pub live_effects: bool,
    pub frost_blur: u16,
    pub frost_tint: u16,
    /// Whether the Effects controls override the design's frost settings.
    pub frost_custom: bool,
    /// What the item just chosen does (an index in `SelectFx::ALL`, 0 is nothing).
    pub select_fx: u8,
    /// The size of the radii: 0 to 1000, 250 as the design says (see [`PageMsg::Roundness`]).
    pub roundness: u16,
    /// The row of the long list that was picked.
    pub long_pick: u16,
    /// The long list's request: 0 none, 1 on its way, 2 answered, and how many times it was answered.
    pub load: u8,
    pub loaded: u8,
    /// What the city box on the Interaction page holds.
    pub city: fusuma::InputText,
    /// Where each of the three tasks is: lane 0 or lane 1.
    pub lanes: [u8; 3],
    /// The task being carried, from 1 (0 for none).
    pub carrying: u8,
    /// Whether the panel is at its second place (and the list reversed).
    pub shifted: bool,
    /// The panes of the tiling.
    pub tiles: fusuma::Tiles<8>,
}

impl Extra {
    /// The state a session starts in: [`Self::START`] with the tiling cut in two.
    #[must_use]
    pub fn start() -> Self {
        let mut x = Self::START;
        let _ = x.tiles.split(1, false, 2);
        x.tags[0] = fusuma::InputText::new("rust");
        x.tags[1] = fusuma::InputText::new("ui");
        x.tag_n = 2;
        x.otp = fusuma::InputText::new("48");
        x
    }

    pub const START: Self = Self {
        code: crate::code::CodeState::NONE,
        split: 400,
        vsplit: 600,
        alert_open: true,
        sheet_open: false,
        tags: [fusuma::InputText::EMPTY; 5],
        tag_n: 0,
        tag_draft: fusuma::InputText::EMPTY,
        otp: fusuma::InputText::EMPTY,
        range: (200, 700),
        swatch: 0,
        dropped: 0,
        palette_open: false,
        palette_query: fusuma::InputText::EMPTY,
        drawer_open: false,
        nav_open: false,
        count: 3,
        rail: 0,
        year: 2026,
        month: 11,
        day: 26,
        hour: 9,
        minute: 30,
        size: Some(1),
        size_open: false,
        rating: 3,
        slide: 0,
        fold: false,
        tree_open: true,
        tree_row: 1,
        bar_nav: 0,
        toggles: [false, true, false],
        filters: [true, false, false, true],
        people: 5,
        icon_page: 1,
        icon_pick: Icon::House as u16,
        icon_filled: false,
        shadows: 0,
        blur: 1000,
        corner_shape: 0,
        corner_set: 0,
        corner_lines: 0,
        shimmer_way: 0,
        shimmer_tenths: 14,
        live_effects: false,
        select_fx: 0,
        frost_blur: 6,
        frost_tint: 550,
        frost_custom: false,
        roundness: 250,
        long_pick: 0,
        load: 0,
        loaded: 0,
        city: fusuma::InputText::EMPTY,
        lanes: [0, 0, 1],
        carrying: 0,
        shifted: false,
        tiles: fusuma::Tiles::new(1),
    };
}

/// The names on the Bars page.
pub const BAR_NAV: [&str; 3] = ["Home", "Cars", "Me"];
pub const BAR_TOGGLES: [&str; 3] = ["Bold", "Italic", "Underline"];
pub const BAR_CHIPS: [&str; 4] = ["Wi-Fi", "Bluetooth", "NFC", "GPS"];
pub const BAR_ACTIONS: [&str; 3] = ["Cut", "Copy", "Paste"];
pub const PEOPLE: [&str; 5] = ["Ana Maria", "Bob Stone", "Cleo Fox", "Dan Hill", "Eve Moon"];
/// The sizes the select offers.
pub const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
/// A week of readings for the charts.
pub const READINGS: [i32; 12] = [4, 7, 5, 9, 12, 8, 6, 10, 14, 11, 9, 13];
/// The rows of the table.
pub const TABLE_HEAD: [&str; 3] = ["Item", "Qty", "Price"];
const ROW1: [&str; 3] = ["Bolt", "10", "0.50"];
const ROW2: [&str; 3] = ["Nut", "25", "0.20"];
const ROW3: [&str; 3] = ["Washer", "7", "0.10"];
pub const TABLE_ROWS: [&[&str]; 3] = [&ROW1, &ROW2, &ROW3];
/// The steps of the order timeline.
pub const TIMELINE: [(&str, &str); 3] =
    [("Ordered", "Mon"), ("Shipped", "Tue"), ("Delivered", "Thu")];
/// The carousel's pages.
pub const SLIDES: [&str; 3] = ["Welcome", "Pick a theme", "All set"];

/// How a page is laid out on the screen it is on.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// A narrow screen stacks things.
    pub compact: bool,
    /// A watch leaves out the title and the extras.
    pub lite: bool,
    /// A tiny panel (128 px wide): what sits side by side is stacked, and the words are short.
    pub micro: bool,
    /// The spacings.
    pub xs: u32,
    /// Small.
    pub sm: u32,
    /// Medium.
    pub md: u32,
    /// Large.
    pub lg: u32,
    /// The width of the list on a wide screen.
    pub list_w: u32,
    /// The height of the list.
    pub list_h: u32,
    /// The side of the avatar.
    pub avatar: u32,
    /// The height of the reading view.
    pub reading_h: u32,
    /// How high a row of the long list is: as high as its button, so it follows the screen's scale and the text size.
    pub row_h: u32,
    /// How many columns of cards the page holds (1 on a phone).
    pub columns: u8,
    /// Fusuma's pixel gallery policy (not the cell UI).
    pub fusuma_panels: bool,
    /// Whether this design enforces a minimum readable frost tint.
    pub frost_floor: bool,
    /// Inset inside a page card.
    pub panel_padding: u32,
    /// Gap inside a page card.
    pub panel_gap: u32,
    /// The room between two cards.
    pub gutter: u32,
    /// How wide what is inside one card can be (0 where cards do not apply).
    pub card_w: u32,
}

/// The segments, the chips, the breadcrumbs and the steps of the Components page, and how many pages it pretends to have.
pub const SEGMENT_NAMES: [&str; 3] = ["Day", "Week", "Month"];
pub const CHIP_NAMES: [&str; 3] = ["Wi-Fi", "Bluetooth", "GPS"];
pub const CRUMB_NAMES: [&str; 3] = ["Home", "Settings", "Display"];
pub const STEP_NAMES: [&str; 3] = ["Account", "Details", "Done"];
pub const PAGES: u32 = 24;

/// What the pages show: the app's state, borrowed.
#[derive(Clone, Copy, Debug)]
pub struct State<'a> {
    pub clicks: u32,
    pub notify: bool,
    pub location: bool,
    pub size: u8,
    /// Which of [`EDGE_NAMES`] the Foundations page has chosen.
    pub edges: u8,
    /// The landing page's preferences: animation on, the speed (an index of [`SPEEDS`]), right to left, and the patterns (design's own, off, on).
    pub animate: bool,
    /// See [`PageMsg::Speed`].
    pub speed: u8,
    /// See [`PageMsg::Rtl`].
    pub rtl: bool,
    /// See [`PageMsg::Patterns`].
    pub patterns: u8,
    pub chosen: u8,
    pub wifi: bool,
    pub volume: u16,
    pub permille: u16,
    pub running: bool,
    pub typed: &'a str,
    /// What the Icons page's search field holds.
    pub icon_query: &'a str,
    /// What the city box of the Interaction page holds.
    pub city: &'a str,
    /// The tags of the Pickers page's tag field that there are, its draft, the code typed and the palette's search.
    pub tags: &'a [&'a str],
    pub tag_draft: &'a str,
    pub otp: &'a str,
    /// The panes of the Interaction page's tiling.
    pub tiles: &'a fusuma::Tiles<8>,
    pub tab: u8,
    pub menu_open: bool,
    pub swipes: u32,
    pub swiped: Option<SwipeDir>,
    pub quantity: u32,
    pub segment: u8,
    pub page_no: u32,
    pub step: u8,
    pub chips: [bool; 3],
    pub x: Extra,
}

/// The icons of the Foundations page.
pub const ICON_ROW: [Icon; 8] = [
    Icon::House,
    Icon::Settings,
    Icon::Wifi,
    Icon::Bluetooth,
    Icon::Palette,
    Icon::BatteryFull,
    Icon::Bell,
    Icon::PlugZap,
];

pub const RADIO_NAMES: [&str; 3] = ["Small", "Medium", "Large"];

/// What the Foundations page can do about the parts of the screen the system covers.
pub const EDGE_NAMES: [&str; 3] = ["As the host says", "Whole screen", "Top and bottom only"];
pub const TAB_NAMES: [&str; 3] = ["Home", "Search", "Settings"];
pub const MENU_NAMES: [&str; 3] = ["Share", "Edit", "Delete"];
pub const ITEM_NAMES: [&str; 12] = [
    "Aurora", "Birch", "Cedar", "Dune", "Ember", "Fjord", "Glacier", "Harbor", "Island", "Juniper",
    "Kelp", "Lagoon",
];
/// The rows of the list, each with the key it is found by.
const ROWS: [(u32, &str); 12] = [
    (0, "Aurora"),
    (1, "Birch"),
    (2, "Cedar"),
    (3, "Dune"),
    (4, "Ember"),
    (5, "Fjord"),
    (6, "Glacier"),
    (7, "Harbor"),
    (8, "Island"),
    (9, "Juniper"),
    (10, "Kelp"),
    (11, "Lagoon"),
];
/// What the Reading page shows: long enough to wrap onto many lines and scroll.
pub const READING: &str = "Fusuma draws the same widgets on a watch, a phone and a desktop. Text wraps to the room it has: on a watch it takes many short lines, on a desktop a few long ones, and a text view scrolls when there are more lines than fit. A word that is too long for a line is broken where it no longer fits, and a newline always starts a new line.\nDrag this text, turn the wheel, or move the focus.\nThe lines are worked out with the renderer's own measuring, so the same words break at the same places on a chip and in a window. Nothing here is a web page: it is a retained tree of widgets, drawn by a renderer that fits in a few kilobytes.";

fn name_of(base: Id, i: usize) -> Id {
    Id::new(base.0 + u16::try_from(i).unwrap_or(0))
}

/// A filled square with its name under it: a colour or a corner of the theme, as it is drawn.
fn swatch<'a>(
    look: Look,
    name: &'a str,
    fill: Surface,
    round: Round,
) -> impl fusuma::View<PageMsg> + 'a {
    let side = if look.lite { 28 } else { 44 }; // px: fixed foundation swatch sizes
    column((
        row(())
            .background(fill)
            .round(round)
            .width(Length::Fixed(side))
            .height(Length::Fixed(side)),
        text(name).caption(),
    ))
    .gap(look.xs)
    .align(CrossAlign::Center)
}

/// A bar as wide as a spacing step, with its name and size under it.
fn gap_bar<'a>(look: Look, name: &'a str, px: u32) -> impl fusuma::View<PageMsg> + 'a {
    column((
        row(())
            .background(Surface::Primary)
            .round(Round::Small)
            .width(Length::Fixed(px.max(2))) // px: visible minimum of the spacing diagram
            .height(Length::Fixed(12)), // px: fixed diagram bar height
        text_fmt(format_args!("{name} {px}")).caption(),
    ))
    .gap(look.xs)
    .align(CrossAlign::Start)
}

/// The Foundations page: what every widget is made from, drawn from the theme in force (the colours, the corners and the
/// type), so it changes with the design and the palette.
pub fn foundations<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let colours = card((
        section("Colour"),
        wrap((
            swatch(look, "Page", Surface::Background, Round::Small),
            swatch(look, "Card", Surface::Surface, Round::Small),
            swatch(look, "Raised", Surface::Raised, Round::Small),
            swatch(look, "Border", Surface::Border, Round::Small),
            swatch(look, "Primary", Surface::Primary, Round::Small),
        ))
        .width(Length::Fill(1))
        .gap(look.md),
        (!look.micro).then(|| section("Tones")),
        (!look.micro).then(|| {
            wrap((
                swatch(look, "Info", Surface::Tone(Tone::Info), Round::Small),
                swatch(look, "Success", Surface::Tone(Tone::Success), Round::Small),
                swatch(look, "Warning", Surface::Tone(Tone::Warning), Round::Small),
                swatch(look, "Danger", Surface::Tone(Tone::Danger), Round::Small),
            ))
            .width(Length::Fill(1))
            .gap(look.md)
        }),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let shape = card((
        section("Corners"),
        wrap((
            swatch(look, "None", Surface::Border, Round::None),
            swatch(look, "Small", Surface::Border, Round::Small),
            swatch(look, "Medium", Surface::Border, Round::Medium),
            swatch(look, "Large", Surface::Border, Round::Large),
            swatch(look, "Full", Surface::Border, Round::Full),
        ))
        .width(Length::Fill(1))
        .gap(look.md),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let type_scale = card((
        section("Type"),
        text("Title").title(),
        text("Body: the quick brown fox"),
        text("Caption: the quiet text under things").caption(),
        text("Code: let x = 42;").code(),
    ))
    .padding(look.panel_padding)
    .gap(if look.fusuma_panels {
        look.panel_gap
    } else {
        look.xs
    })
    .width(Length::Fill(1));
    let space = card((
        section("Spacing"),
        row((
            gap_bar(look, "xs", look.xs),
            gap_bar(look, "sm", look.sm),
            gap_bar(look, "md", look.md),
            gap_bar(look, "lg", look.lg),
        ))
        .gap(look.md)
        .align(CrossAlign::End),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let edges = card((
        section("Screen edges"),
        radio(EDGE_NAMES[0], s.edges == 0).on_select(PageMsg::Edges(0)),
        radio(EDGE_NAMES[1], s.edges == 1).on_select(PageMsg::Edges(1)),
        radio(EDGE_NAMES[2], s.edges == 2).on_select(PageMsg::Edges(2)),
        paragraph("What to keep clear of: the status and gesture bars, a notch, rounded corners.")
            .caption(),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let icon_card = card((
        section("Icons"),
        IconRow(ICON_ROW, look.md, false),
        IconRow(ICON_ROW, look.md, true),
        paragraph("Lucide: one colour, any size. Outline above, filled below.").caption(),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    (
        (!look.lite).then(|| text("Foundations").title()),
        (!look.lite).then(|| text("What every widget is made from.").caption()),
        // The cards in as many columns as the page holds.
        grid(
            look.columns,
            (
                colours,
                (!look.lite).then_some(shape),
                (!look.lite).then_some(space),
                (!look.lite).then_some(edges),
                (!look.lite).then_some(type_scale),
                (!look.lite).then_some(icon_card),
            ),
        )
        .align(CrossAlign::Stretch)
        .width(Length::Fill(1))
        .gap(look.gutter),
    )
}

/// The icon, the blurb and the first page of each section, for the landing page.
pub(crate) const SECTION_INFO: [(Icon, &str); 9] = [
    (
        Icon::Layers,
        "Colour, type, icons, corners, elevation and motion: what every widget is made from.",
    ),
    (
        Icon::Sparkles,
        "Gradients, dashed strokes and shaders that move.",
    ),
    (
        Icon::Play,
        "Buttons of every look, enabled, disabled and pressed.",
    ),
    (
        Icon::Table,
        "Lists, reading views, pictures, tables and long lists.",
    ),
    (
        Icon::ChartColumn,
        "Line, area, bars, donut, gauge, scatter, heat map and sparkline.",
    ),
    (
        Icon::Menu,
        "Tabs, bars, rails, menus, patterns and the small parts around them.",
    ),
    (
        Icon::SlidersHorizontal,
        "Checkboxes, switches, sliders, text, dates, pickers and drag and drop.",
    ),
    (Icon::Loader, "Progress that runs, skeletons and spinners."),
    (
        Icon::LayoutGrid,
        "Whole screens made from the widgets: an account, a climate panel, agents on a watch.",
    ),
];

/// The numbers as words: how many pages, sections and designs the landing page counts.
pub(crate) const NUMS: [&str; 40] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31", "32",
    "33", "34", "35", "36", "37", "38", "39",
];

const PAGE_COUNTS: [&str; 13] = [
    "no pages", "1 page", "2 pages", "3 pages", "4 pages", "5 pages", "6 pages", "7 pages",
    "8 pages", "9 pages", "10 pages", "11 pages", "12 pages",
];

/// The animation speeds the landing page offers, in percent, and their names.
pub const SPEEDS: [u32; 4] = [50, 100, 200, 400];

/// How many widgets the catalog (`design/components.toml`) names and how many icons Lucide gives: checked by a test.
pub const WIDGETS: &str = "123";
/// How many Lucide icons are linked.
pub const ICONS: &str = "2431";

/// A visible preference label names the segmented control's root group.
struct HomePreference<'a> {
    look: Look,
    index: u16,
    label: &'static str,
    control: fusuma::Segmented<'a, PageMsg>,
}

impl fusuma::ViewMarker for HomePreference<'_> {}

impl HomePreference<'_> {
    fn axis(&self) -> fusuma::Axis {
        if self.look.compact {
            fusuma::Axis::Column
        } else {
            fusuma::Axis::Row
        }
    }

    fn style(&self) -> Style {
        if self.look.compact {
            Style::new().width(Length::Fill(1)).gap(self.look.xs)
        } else {
            Style::new().gap(self.look.md).align(CrossAlign::Center)
        }
    }

    fn label_style(&self) -> Style {
        if self.look.compact {
            Style::DEFAULT
        } else {
            // px: reserve four large spacing units for the wide preference caption column
            Style::new().width(Length::Fixed(self.look.lg.saturating_mul(4)))
        }
    }

    fn name_children<const N: usize>(
        &self,
        tree: &mut fusuma::Tree<N>,
        label: fusuma::NodeId,
        control: fusuma::NodeId,
    ) {
        tree.set_id(label, Id::new(wid::HOME_PREF_LABEL0.0 + self.index));
        tree.set_id(control, Id::new(wid::HOME_PREF_CONTROL0.0 + self.index));
    }
}

impl fusuma::View<PageMsg> for HomePreference<'_> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, PageMsg, N, K>,
        parent: Option<fusuma::NodeId>,
    ) -> Result<fusuma::NodeId, fusuma::BuildError> {
        let pair = cx.tree.labelled_stack(parent, self.axis(), self.style())?;
        let result = (|| {
            let label = cx
                .tree
                .label(Some(pair), self.label, fusuma::TextRole::Caption)?;
            cx.tree.set_style(label, self.label_style());
            // Segmented installs handlers only after all of its children have mounted.
            let control = self.control.build(cx, Some(pair))?;
            self.name_children(cx.tree, label, control);
            let associated = cx
                .tree
                .set_labelled_stack(pair, self.axis(), label, control);
            debug_assert!(associated);
            Ok(pair)
        })();
        if result.is_err() {
            cx.tree.remove(pair);
        }
        result
    }

    fn rebuild<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, PageMsg, N, K>,
        pair: fusuma::NodeId,
    ) {
        if !cx.tree.is_labelled_stack(pair) {
            cx.replace(self, pair);
            return;
        }
        let Some(label) = cx.tree.first_child(pair) else {
            cx.replace(self, pair);
            return;
        };
        let Some(control) = cx.tree.next_sibling(label) else {
            cx.replace(self, pair);
            return;
        };
        if !cx.tree.is_label(label) {
            cx.replace(self, pair);
            return;
        }
        cx.tree.set_style(pair, self.style());
        cx.tree.set_text_role(label, fusuma::TextRole::Caption);
        cx.tree.set_text(label, self.label);
        cx.tree.set_style(label, self.label_style());
        let control = cx.rebuild(&self.control, control);
        self.name_children(cx.tree, label, control);
        let associated = cx
            .tree
            .set_labelled_stack(pair, self.axis(), label, control);
        debug_assert!(associated);
    }
}

/// Align labels beside their controls on a wide page and above them on a compact page.
fn home_preference<'a>(
    look: Look,
    index: u16,
    label: &'static str,
    control: fusuma::Segmented<'a, PageMsg>,
) -> HomePreference<'a> {
    HomePreference {
        look,
        index,
        label,
        control,
    }
}

/// The landing page: the hero, the numbers, and a card for each section that opens its first page.
pub fn home<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let stat = |n: &'static str, label: &'static str| {
        column((text(n).title(), text(label).caption()))
            .width(Length::Fill(1))
            .gap(look.xs)
    };
    let hero = card((
        text("A UI TOOLKIT · RUST · FROM CHIP TO DESKTOP").caption(),
        row((icon(Icon::Layers), text("Fusuma").title()))
            .gap(look.md)
            .align(CrossAlign::Center),
        paragraph("One set of tokens, widgets, charts and shaders. Swappable designs, every screen from a watch to a desk."),
        divider(),
        grid(
            if look.compact { 2 } else { 5 },
            (
            stat(WIDGETS, "WIDGETS"),
            stat(NUMS[SECTION_INFO.len()], "SECTIONS"),
            stat(NUMS[crate::Design::ALL.len()], "DESIGNS"),
            stat(ICONS, "ICONS"),
            stat(NUMS[crate::Page::COUNT - 1], "PAGES"),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.md),
    ))
    .padding(look.panel_padding)
    .gap(if look.fusuma_panels { look.panel_gap } else { look.md })
    .width(Length::Fill(1));
    let prefs = card((
        text("Preferences").title(),
        home_preference(
            look,
            0,
            "Animate",
            segmented(&["Off", "On"], usize::from(s.animate), |i| {
                PageMsg::Animate(i == 1)
            }),
        ),
        home_preference(
            look,
            1,
            "Speed",
            segmented(&["0.5x", "1x", "2x", "4x"], usize::from(s.speed), |i| {
                PageMsg::Speed(i as u8)
            }),
        ),
        home_preference(
            look,
            2,
            "Direction",
            segmented(&["LTR", "RTL"], usize::from(s.rtl), |i| {
                PageMsg::Rtl(i == 1)
            }),
        ),
        home_preference(
            look,
            3,
            "Patterns",
            segmented(&["Design", "Off", "On"], usize::from(s.patterns), |i| {
                PageMsg::Patterns(i as u8)
            }),
        ),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let category = |i: usize| {
        let name = crate::Page::SECTIONS[i];
        let first = crate::Page::ALL
            .iter()
            .copied()
            .find(|p| *p != crate::Page::Home && p.section() == name)
            .unwrap_or(crate::Page::Foundations);
        let count = crate::Page::ALL
            .iter()
            .filter(|p| **p != crate::Page::Home && p.section() == name)
            .count();
        let (symbol, blurb) = SECTION_INFO[i];
        card((
            row((icon(symbol), text(name).title()))
                .gap(look.md)
                .align(CrossAlign::Center),
            text(PAGE_COUNTS[count.min(PAGE_COUNTS.len() - 1)]).caption(),
            paragraph(blurb).caption(),
            named(
                Id::new(wid::HOME0.0 + i as u16),
                button(name)
                    .icon(Icon::ChevronRight)
                    .on_press(PageMsg::Go(first)),
            ),
        ))
        .padding(look.panel_padding)
        .gap(look.panel_gap)
        .width(Length::Fill(1))
    };
    (
        hero,
        prefs,
        text("Browse by section").title(),
        grid(
            look.columns,
            (
                category(0),
                category(1),
                category(2),
                category(3),
                category(4),
                category(5),
                category(6),
                category(7),
                category(8),
            ),
        )
        .align(CrossAlign::Stretch)
        .width(Length::Fill(1))
        .gap(look.gutter),
    )
}

/// The Shape page: the corners of every box, chosen here and seen on the swatches and on real widgets.
pub fn shape_page<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let controls = card((
        section("Corners"),
        segmented(
            &["Design", "Round", "Cut", "Scoop", "Square"],
            usize::from(s.x.corner_shape),
            |i| PageMsg::CornerShape(i as u8),
        ),
        segmented(
            &["All", "Diagonal", "Top", "One"],
            usize::from(s.x.corner_set),
            |i| PageMsg::CornerSet(i as u8),
        ),
        text("Corner lines").caption(),
        segmented(
            &["Design", "Off", "Short", "Long"],
            usize::from(s.x.corner_lines),
            |i| PageMsg::CornerLines(i as u8),
        ),
        row((
            text("Size").caption(),
            slider(s.x.roundness).on_change(PageMsg::Roundness),
        ))
        .width(Length::Fill(1))
        .gap(look.sm)
        .align(CrossAlign::Center),
        paragraph("Every box takes its corners from the design. Cyberdeck cuts two of them, Fusuma rounds all four; here you choose.")
            .caption(),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let sizes = card((
        section("Sizes"),
        wrap((
            swatch(look, "None", Surface::Border, Round::None),
            swatch(look, "Small", Surface::Border, Round::Small),
            swatch(look, "Medium", Surface::Border, Round::Medium),
            swatch(look, "Large", Surface::Border, Round::Large),
            swatch(look, "Full", Surface::Border, Round::Full),
        ))
        .width(Length::Fill(1))
        .gap(look.md),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let widgets = card((
        section("On widgets"),
        side_by_side(
            look,
            (
                button("Primary").primary().on_press(PageMsg::Click),
                button("Secondary").on_press(PageMsg::Click),
                (!look.lite).then(|| button("Disabled").primary().enabled(false)),
            ),
        ),
        (!look.lite).then(|| checkbox("A checkbox", s.notify).on_toggle(PageMsg::Notify)),
        (!look.lite).then(|| slider(s.volume).on_change(PageMsg::Volume)),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    (
        (!look.lite).then(|| text("Shape").title()),
        (!look.lite).then(|| text("Round, cut or scooped: the corners of every box.").caption()),
        grid(
            look.columns,
            (controls, sizes, (!look.lite).then_some(widgets)),
        )
        .align(CrossAlign::Stretch)
        .width(Length::Fill(1))
        .gap(look.gutter),
    )
}

/// One box at one level, as wide to look at as the others (a lifted box reserves room for its shadow) and in a slot as wide as
/// the others, so the gaps between the three are the same.
fn slot(level: Elevation, name: &'static str, what: &'static str) -> impl fusuma::View<PageMsg> {
    let room = level.margin() * 2; // px: reserve the shadow margin on both sides
    column((elevated(level, (text(name), text(what).caption()))
        .gap(4) // px: legacy elevation comparison spacing
        .width(Length::Fixed(116 + room)),)) // px: fixed elevation sample width
    .width(Length::Fixed(146)) // px: equal comparison slots
    .align(CrossAlign::Center)
}

/// The Elevation page: the style, how soft a blur is, and the three levels on real boxes.
pub fn elevation<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let lift = card((
        section("Style"),
        segmented(
            &["Design", "Sheets", "Blur", "Off"],
            usize::from(s.x.shadows),
            |i| PageMsg::Shadows(i as u8),
        ),
        row((
            text("Softness").caption(),
            slider(s.x.blur).on_change(PageMsg::Blur),
        ))
        .width(Length::Fill(1))
        .gap(look.sm)
        .align(CrossAlign::Center),
        wrap((
            slot(Elevation::Flat, "Flat", "on the page"),
            slot(Elevation::Raised, "Raised", "a card"),
            slot(Elevation::Lifted, "Lifted", "a menu"),
        ))
        .width(Length::Fill(1))
        .gap(look.sm)
        .align(CrossAlign::Center),
        paragraph("The app requests a level; the theme can keep page cards flat and chooses how floats look.").caption(),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let stack = column((
        section("On components"),
        elevated(
            Elevation::Raised,
            (
                text("A card").title(),
                text("Raised: this design keeps page cards flat.").caption(),
                divider(),
                row((text("Status"), fusuma::spacer(), tag(Tone::Success, "ok")))
                    .width(Length::Fill(1))
                    .align(CrossAlign::Center),
            ),
        )
        .gap(look.sm)
        .width(Length::Fill(1)),
        elevated(
            Elevation::Lifted,
            (
                text("A menu or a dialog").title(),
                text("Lifted: the highest it gets.").caption(),
                divider(),
                row((text("Cost"), fusuma::spacer(), text("$379.99")))
                    .width(Length::Fill(1))
                    .align(CrossAlign::Center),
            ),
        )
        .gap(look.sm)
        .width(Length::Fill(1)),
    ))
    .padding(look.md)
    .gap(look.md)
    .width(Length::Fill(1));
    (
        (!look.lite).then(|| text("Elevation").title()),
        (!look.lite)
            .then(|| paragraph("How high a box sits, and how the theme draws it.").caption()),
        lift,
        (!look.lite).then_some(stack),
    )
}

/// The Examples page for a room: tabs, a reading with a bar, a list with a selected row and a few tags, as a small control panel.
pub fn climate<'a>(look: Look, _s: State<'a>) -> impl Children<PageMsg> + 'a {
    let reading = elevated(
        Elevation::Raised,
        (
            row((
                text("TEMPERATURE").caption(),
                fusuma::spacer(),
                text("KYOTO").caption(),
            ))
            .width(Length::Fill(1)),
            divider(),
            row((text("21.4°").title(), text("C").caption()))
                .gap(look.xs)
                .align(CrossAlign::End),
            progress(590),
        ),
    )
    .gap(look.sm);
    let rooms = card((
        item("Living room", true).icon(Icon::DoorOpen),
        item("Garden", false),
        item("Entrance", false),
    ))
    .padding(if look.fusuma_panels {
        look.panel_padding
    } else {
        look.xs
    })
    .gap(if look.fusuma_panels {
        look.panel_gap
    } else {
        look.xs
    })
    .width(Length::Fill(1));
    (
        (!look.lite).then(|| text("Fusuma").title()),
        tab_bar((
            tab("Overview", true),
            tab("Climate", false),
            tab("Settings", false),
        )),
        reading,
        rooms,
        row((
            tag(Tone::Success, "Online"),
            tag(Tone::Info, "Update"),
            tag(Tone::Warning, "Low battery"),
        ))
        .gap(look.sm),
        row((button("Apply").primary(), button("Cancel"))).gap(look.sm),
    )
}

/// The Examples page: one account screen put together from the widgets the other pages show one by one.
pub fn overview<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let profile = card((
        row((
            avatar("AM", look.avatar),
            column((text("Ana Maria"), text("Designer, Porto").caption())),
        ))
        .gap(look.md)
        .align(CrossAlign::Center),
        divider(),
        row((
            badge("Pro", true),
            badge("Team", false),
            badge("Online", false),
        ))
        .gap(look.sm),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let plan = card((
        section("Plan"),
        row((
            text("Seats"),
            stepper(seats_text(s.quantity).as_str())
                .on_dec(PageMsg::Fewer)
                .on_inc(PageMsg::More),
        ))
        .gap(look.md)
        .align(CrossAlign::Center),
        (!look.lite).then(divider),
        (!look.lite).then(|| section("Storage")),
        (!look.lite).then(|| progress(640)),
        (!look.lite).then(|| text("6.4 of 10 GB used").caption()),
    ))
    .padding(look.panel_padding)
    .gap(look.panel_gap)
    .width(Length::Fill(1));
    let body = (profile, plan);
    let gap = if look.fusuma_panels {
        look.gutter
    } else {
        look.md
    };
    let cards = if look.compact {
        column(body).gap(gap)
    } else {
        row(body).gap(gap).align(CrossAlign::Stretch)
    };
    (
        (!look.lite).then(|| text("Account").title()),
        (!look.lite).then(|| {
            paragraph("An account screen made from the widgets on the other pages.").caption()
        }),
        cards,
        (!look.lite).then(|| stat_card("Steps today", "8,412", "+12%", Tone::Success)),
    )
}

/// A pixel mascot: the body in the main action's colour, eyes cut out.
pub const CRAB: &[&str] = &[
    "..o.....o..",
    "...o...o...",
    "..ooooooo..",
    ".oo.ooo.oo.",
    "ooooooooooo",
    "o.ooooooo.o",
    "o.o.....o.o",
    "...oo.oo...",
];

/// A grey robot under a hat in a tone (`i`, `s`, `w`, `d`): the same shape four times over.
pub const BOT_INFO: &[&str] = &[
    "..iiiii..",
    ".ibbbbbi.",
    "bb#bbb#bb",
    "bbbbbbbbb",
    "b.b.b.b.b",
];
pub const BOT_OK: &[&str] = &[
    "..sssss..",
    ".sbbbbbs.",
    "bb#bbb#bb",
    "bbbbbbbbb",
    "b.b.b.b.b",
];
pub const BOT_WARN: &[&str] = &[
    "..wwwww..",
    ".wbbbbbw.",
    "bb#bbb#bb",
    "bbbbbbbbb",
    "b.b.b.b.b",
];
pub const BOT_BAD: &[&str] = &[
    "..ddddd..",
    ".dbbbbbd.",
    "bb#bbb#bb",
    "bbbbbbbbb",
    "b.b.b.b.b",
];

/// A number as text, held on the stack until the view that shows it is made.
fn seats_text(n: u32) -> fusuma::SmallText {
    let mut t = fusuma::SmallText::EMPTY;
    let _ = core::fmt::Write::write_fmt(&mut t, format_args!("{n}"));
    t
}

/// What the three agent screens show: a name, the state under it, its art and whether it needs a look.
const SESSIONS: [(&str, &str, &[&str], bool); 8] = [
    ("Agents Deck 2", "hungry · feed me", CRAB, true),
    ("CMM OS", "hungry · feed me", CRAB, true),
    ("CMM server", "bash · 18% ctx", CRAB, false),
    ("Agents Deck", "done · 42d ago", BOT_OK, false),
    ("TV Hacker", "done · 42d ago", BOT_INFO, false),
    ("Warden Tray", "done · 42d ago", BOT_WARN, false),
    ("Heritage", "done · 42d ago", BOT_INFO, false),
    ("Wall Panel", "done · 4mo ago", BOT_BAD, false),
];

/// A key for a session from its name (FNV-1a). The lengths of the name and the state are not one: two sessions had both.
fn name_key(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// Example: a grid of sessions, each a tile with its picture, name and state, and the page dots under it.
pub fn agent_grid<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let shown = if look.lite {
        2
    } else if look.compact {
        4
    } else {
        SESSIONS.len()
    };
    (
        (!look.lite).then(|| text("Agent grid").title()),
        (!look.lite).then(|| {
            paragraph("Pixel art, tiles and page dots: a dashboard of things that run.").caption()
        }),
        wrap((each(
            &SESSIONS[..shown],
            |t| name_key(t.0),
            move |&(name, state, art, hot)| {
                tile(
                    art,
                    name,
                    state,
                    hot,
                    Length::Fixed(if look.lite { 104 } else { 148 }), // px: agent grid example tiles
                )
            },
        ),))
        .width(Length::Fill(1))
        .gap(look.sm),
        row((fusuma::page_dots(4, usize::from(s.tab) % 4),)).padding(look.xs),
    )
}

/// Example: one session: its state, how much of the context it has used, its numbers and the two things to do.
pub fn agent_detail<'a>(look: Look, _: State<'a>) -> impl Children<PageMsg> + 'a {
    let stats = wrap((
        key_value("tokens out", "1.4m"),
        key_value("cache read", "465m"),
        key_value("cost", "$379.99"),
        key_value("turns", "189"),
    ))
    .width(Length::Fill(1))
    .gap(look.md);
    let session_title = column((
        text("Agents Deck 2").title(),
        text("personal · hungry · 2m").caption(),
    ));
    #[cfg(feature = "box-model")]
    let session_title = session_title.shrink(1);
    (
        (!look.lite).then(|| text("Agent detail").title()),
        elevated(
            Elevation::Raised,
            (
            row((
                sprite(CRAB),
                session_title,
                fusuma::spacer(),
                tag(Tone::Warning, "hungry"),
            ))
            .gap(look.md)
            .align(CrossAlign::Center),
            divider(),
            column((
                text("session").caption(),
                text("session transfer from work account"),
            ))
            .gap(look.xs),
            divider(),
            row((
                text("context"),
                text_fmt(format_args!("{}%", 340 / 10)),
            ))
            .gap(look.sm),
            segments(340),
            divider(),
            stats,
            divider(),
            column((
                text("last prompt").caption(),
                paragraph("fast fix, when we are in the details of the agents, shake is turning on the sick and not release!"),
            ))
            .gap(look.xs),
            wrap((
                button("continue on work").primary(),
                button("stop"),
            ))
            .width(Length::Fill(1))
            .gap(look.sm),
        ),
        )
        .padding(look.panel_padding)
        .gap(look.panel_gap)
        .align(CrossAlign::Stretch)
        .width(Length::Fill(1)),
    )
}

/// Example: the same session on a watch: a small face with the name, its state, the level and two round buttons.
pub fn agent_watch<'a>(look: Look, _: State<'a>) -> impl Children<PageMsg> + 'a {
    let watch = elevated(
        Elevation::Raised,
        (
            row((
                sprite(CRAB).boxed(30, 24), // px: pixel-art sample aspect
                text("CMM server"),
                tag(Tone::Success, "running 3m"),
            ))
            .gap(look.sm)
            .align(CrossAlign::Center),
            text("doing now").caption(),
            text("bash · null; do sleep 15"),
            row((
                text("context"),
                segments(340),
                text_fmt(format_args!("{}%", 340 / 10)),
            ))
            .gap(look.sm)
            .align(CrossAlign::Center),
            wrap((
                key_value("tokens", "6.2m"),
                key_value("cost", "$1085"),
                key_value("turns", "1267"),
            ))
            .width(Length::Fill(1))
            .gap(look.sm),
            row((
                button("").icon(Icon::SquareTerminal),
                button("").icon(Icon::Pause),
            ))
            .gap(look.md),
        ),
    )
    .padding(if look.fusuma_panels {
        look.panel_padding
    } else {
        look.sm
    })
    .gap(if look.fusuma_panels {
        look.panel_gap
    } else {
        look.xs
    })
    .align(CrossAlign::Stretch)
    // At most a watch's width, centred in a wide page; a narrow page narrows it.
    .width(Length::Fill(1));
    #[cfg(feature = "box-model")]
    let watch = watch
        .max_size(if look.lite { 200 } else { 320 }, 0) // px: watch example width, unbounded height
        .margin_auto(true, false, true, false);
    ((!look.lite).then(|| text("Agent watch").title()), watch)
}

/// `children` side by side, wrapping onto the next line where the screen is too narrow (a tiny panel stacks them).
fn side_by_side<'a, C: Children<PageMsg> + 'a>(
    look: Look,
    children: C,
) -> impl fusuma::View<PageMsg> + 'a {
    wrap(children).width(Length::Fill(1)).gap(look.sm)
}

/// The Components page: messages, a segmented control, chips, breadcrumbs, pagination and steps. A tiny panel gets the
/// few that fit, one under the other; a screen gets them in cards by what they are for.
pub fn components<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let mut shown = fusuma::SmallText::EMPTY;
    let _ = core::fmt::Write::write_fmt(&mut shown, format_args!("{}", s.page_no));
    let chips = || {
        side_by_side(
            look,
            (
                chip(CHIP_NAMES[0], s.chips[0]).on_press(PageMsg::Chip(0)),
                chip(CHIP_NAMES[1], s.chips[1]).on_press(PageMsg::Chip(1)),
                chip(CHIP_NAMES[2], s.chips[2]).on_press(PageMsg::Chip(2)),
            ),
        )
    };
    let who = || {
        // Fit both matching tiles in a card at either density; on a narrow card they still wrap.
        let tile_width = if look.fusuma_panels {
            156_u32.min(look.card_w.saturating_sub(look.md) / 2) // px: legacy tile cap, two tiles
        } else {
            156 // px: legacy non-Fusuma tile width
        };
        wrap((
            tile(
                BOT_INFO,
                "Wall Panel",
                "done · 4mo ago",
                false,
                Length::Fixed(tile_width),
            ),
            tile(
                CRAB,
                "Agents Deck",
                "hungry · feed me",
                !look.fusuma_panels,
                Length::Fixed(tile_width),
            ),
        ))
        .width(Length::Fill(1))
        .gap(look.md)
        .align(CrossAlign::Center)
    };
    let messages = || {
        column((
            alert(Tone::Warning, "Low battery", "12 percent left"),
            banner(Tone::Success, "Saved"),
            row((tag(Tone::Info, "New"), tag(Tone::Danger, "Offline"))).gap(look.sm),
        ))
        .gap(look.sm)
        .align(CrossAlign::Stretch)
    };
    let gauge_ = || {
        row((
            gauge(
                u16::try_from(s.page_no * 1000 / PAGES).unwrap_or(1000),
                shown.as_str(),
            )
            .size(if look.micro { 48 } else { 72 }), // px: gauge comparison sizes
            column((
                text("Gauge").caption(),
                text("The page number below").caption(),
            ))
            .gap(2), // px: legacy gauge caption spacing
        ))
        .gap(look.md)
        .align(CrossAlign::Center)
    };
    let seg = || {
        segmented(&SEGMENT_NAMES, usize::from(s.segment), |i| {
            PageMsg::Segment(i as u8)
        })
    };
    let step = || {
        column((
            steps(&STEP_NAMES, usize::from(s.step)),
            button("Next step").on_press(PageMsg::StepTo((s.step + 1) % 3)),
        ))
        .gap(look.sm)
    };
    let plain = look.lite.then(|| {
        column((
            messages(),
            gauge_(),
            seg(),
            chips(),
            step(),
            snackbar("Message deleted", "Undo", PageMsg::Undo),
        ))
        .gap(look.sm)
    });
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(2),
            (
                boxed(
                    look,
                    "Who and what",
                    column((
                        who(),
                        stat_card("Steps today", "8,412", "+12%", Tone::Success),
                    ))
                    .gap(look.md),
                ),
                boxed(
                    look,
                    "Messages",
                    column((
                        messages(),
                        snackbar("Message deleted", "Undo", PageMsg::Undo),
                    ))
                    .gap(look.sm)
                    .align(CrossAlign::Stretch),
                ),
                boxed(
                    look,
                    "Choose",
                    column((seg(), chips(), gauge_())).gap(look.md),
                ),
                boxed(
                    look,
                    "Where you are",
                    column((
                        breadcrumbs(&CRUMB_NAMES, |i| PageMsg::Crumb(i as u8)),
                        pagination(s.page_no, PAGES, PageMsg::PageTo),
                        step(),
                    ))
                    .gap(look.md),
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    (
        (!look.lite).then(|| text("Components").title()),
        plain,
        cards,
    )
}

/// The Data page: numbers and how they change.
pub fn data<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let h = if look.micro {
        48 // px: micro chart sample height
    } else if look.lite {
        70 // px: watch chart sample height
    } else if look.card_w > 0 {
        look.card_w.clamp(120, 420) * 3 / 8 // px: chart sample width limits and aspect
    } else {
        90 // px: fallback chart sample height
    };
    let stat = || stat_card("Steps today", "8,412", "+12%", Tone::Success);
    let charts = || {
        column((
            line_chart(&READINGS).fill(h),
            area_chart(&READINGS).fill(h),
            bar_chart(&READINGS).range(&READINGS, 0, 16).fill(h),
        ))
        .gap(look.sm)
        .align(CrossAlign::Stretch)
    };
    let carousel_ = || {
        carousel(
            s.x.slide,
            SLIDES.len(),
            PageMsg::Slide,
            text(SLIDES[s.x.slide.min(SLIDES.len() - 1)]),
        )
    };
    let rating_ = || {
        row((rating(s.x.rating, PageMsg::Rate), spinner().size(24))) // px: sample spinner size
            .gap(look.md)
            .align(CrossAlign::Center)
    };
    let keys = || {
        row((
            text("Press").caption(),
            kbd("Ctrl"),
            kbd("K"),
            code_block("let x = 42;"),
        ))
        .gap(look.sm)
        .align(CrossAlign::Center)
    };
    // The sample uses the gallery's existing controlled text and volume state.
    let properties = || {
        property_grid((
            property_row(
                "Name",
                text_field(s.typed).on_input(|t| PageMsg::Typed(fusuma::InputText::new(t))),
                88,
            ),
            property_row("Volume", slider(s.volume).on_change(PageMsg::Volume), 88),
            property_read_only("Format", "Stereo", 88),
        ))
    };
    // A tiny panel has no room for cards: everything one under the other, as it was.
    let plain = look.lite.then(|| {
        column((
            stat(),
            charts(),
            table(&TABLE_HEAD, &TABLE_ROWS),
            timeline(&TIMELINE, 1),
            carousel_(),
            rating_(),
            keys(),
            properties(),
        ))
        .gap(look.sm)
    });
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(2),
            (
                boxed(look, "Charts", column((stat(), charts())).gap(look.sm)),
                boxed(look, "Table", table(&TABLE_HEAD, &TABLE_ROWS)),
                boxed(look, "Timeline", timeline(&TIMELINE, 1)),
                boxed(look, "Properties", properties()),
                boxed(
                    look,
                    "More",
                    column((carousel_(), rating_(), keys())).gap(look.sm),
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    ((!look.lite).then(|| text("Data").title()), plain, cards)
}

/// The Effects page: what the renderer draws beyond boxes and text. The shader moves.
pub fn effects<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    use crate::effects::{BANDS, Effect, SWATCH};
    let swatch = move |e: Effect, n: u32| {
        column((widget(&SWATCH, n), text(e.name()).caption())).gap(look.sm)
    };
    (
        (!look.lite).then(|| text("Effects").title()),
        (!look.micro).then(|| section("Gradients")),
        wrap((
            swatch(Effect::Linear, 0),
            swatch(Effect::Stops, 1),
            swatch(Effect::Radial, 2),
            column((
                widget(
                    &BANDS,
                    fusuma::ui::ShaderProps::new()
                        .radius(12) // px: shader example radius
                        .animated()
                        .param(0, 40),
                )
                .width(Length::Fixed(120)) // px: shader sample canvas
                .height(Length::Fixed(64)), // px: shader sample canvas
                text("Shader, animated").caption(),
            ))
            .gap(look.sm),
        ))
        .width(Length::Fill(1))
        .gap(look.md),
        (!look.micro).then(|| text("From the theme's colours").caption()),
        row((
            fade_card(look, "Sheen", Fade::Sheen),
            fade_card(look, "Primary", Fade::Primary),
            fade_card(look, "Danger", Fade::Tone(Tone::Danger)),
        ))
        .gap(look.sm),
        column((
            (!look.micro).then(|| section("Strokes")),
            wrap((
                swatch(Effect::Solid, 4),
                swatch(Effect::Dashes, 3),
                swatch(Effect::Dots, 5),
                swatch(Effect::Long, 6),
                swatch(Effect::Thick, 7),
                swatch(Effect::Frame, 8),
            ))
            .width(Length::Fill(1))
            .gap(look.md),
        ))
        .gap(look.sm),
        (!look.micro).then(|| section("Frosted glass")),
        (!look.micro).then(|| text("The page behind it, blurred").caption()),
        (look.frost_floor && !look.micro)
            .then(|| text("Tint may be raised to keep text readable.").caption()),
        #[cfg(feature = "box-model")]
        frost_demo(look),
        (!look.micro).then(|| {
            row((
                text("Blur").caption(),
                slider(s.x.frost_blur * 1000 / 24).on_change(|p| PageMsg::FrostBlur(p * 24 / 1000)),
                text("Tint").caption(),
                slider(s.x.frost_tint).on_change(PageMsg::FrostTint),
            ))
            .gap(look.sm)
            .align(CrossAlign::Center)
        }),
        column((
            (!look.micro).then(|| section("Light that moves")),
            (!look.micro).then(|| section("On choosing")),
            (!look.micro).then(|| text("A burst on the tab or row you choose").caption()),
            segmented(
                &["None", "Glitch", "Flicker", "Scan", "Split"],
                usize::from(s.x.select_fx),
                |i| PageMsg::SelectFx(i as u8),
            ),
            (!look.micro).then(|| section("Moving light")),
            switch("Live effects: moving light, shadows", s.x.live_effects)
                .on_toggle(PageMsg::LiveEffects),
            (!look.micro && !s.x.live_effects)
                .then(|| text("Off by default: they redraw every frame and cost CPU.").caption()),
            s.x.live_effects.then(|| motion_demo(look, s)),
        ))
        .gap(look.sm),
    )
}

/// The moving effects with the shimmer's way and speed chosen by the controls under them.
fn motion_demo<'a>(look: Look, s: State<'a>) -> impl fusuma::View<PageMsg> + 'a {
    use fusuma::{FxSpec, Sweep, effect, loading};
    let way =
        [Sweep::Right, Sweep::Left, Sweep::Down, Sweep::Up][usize::from(s.x.shimmer_way.min(3))];
    let shimmer = FxSpec::shimmer()
        .direction(way)
        .period(s.x.shimmer_tenths * 100);
    let tile = |name: &'a str, note: &'a str, spec: FxSpec| {
        column((
            effect(spec)
                .width(Length::Fill(1))
                .height(Length::Fixed(if look.micro { 40 } else { 104 })), // px: effect demo canvas
            text(name).title(),
            (!look.micro).then(|| text(note).caption()),
        ))
        .width(Length::Fixed(if look.micro { 120 } else { 320 })) // px: effect demo canvas
        .padding(look.sm)
        .gap(look.sm)
        .round(Round::Medium)
        .background(Surface::Raised)
    };
    column((
        wrap((
            tile("Shimmer", "band of light", shimmer),
            column((
                column((
                    loading(Length::Fill(1), 28), // px: loading effect sample height
                    loading(Length::Fixed(if look.micro { 70 } else { 200 }), 28), // px: loading sample geometry
                    loading(Length::Fixed(if look.micro { 40 } else { 120 }), 28), // px: loading sample geometry
                ))
                .gap(look.xs)
                .height(Length::Fixed(if look.micro { 40 } else { 104 })), // px: loading demo canvas
                text("Loading").title(),
                (!look.micro).then(|| text("chase here, shimmer elsewhere").caption()),
            ))
            .width(Length::Fixed(if look.micro { 120 } else { 320 })) // px: loading demo canvas
            .padding(look.sm)
            .gap(look.sm)
            .round(Round::Medium)
            .background(Surface::Raised),
            tile("Scanlines", "CRT lines, roll", FxSpec::scanlines()),
            tile("Glow", "lit edge, breathing", FxSpec::glow()),
            tile("Aurora", "drifting colour", FxSpec::aurora()),
            tile("Chase", "spot on the border", FxSpec::chase().round(6)), // px: chase example radius
            tile("Glint", "slanted clear coat", FxSpec::glint()),
            tile("Sheen", "crosses, then rests", FxSpec::sheen()),
            tile("Glitch", "split colour bursts", FxSpec::glitch()),
        ))
        .width(Length::Fill(1))
        .gap(look.md),
        (!look.micro).then(|| {
            column((
                loading(Length::Fill(1), 14),    // px: loading effect sample height
                loading(Length::Fixed(220), 14), // px: loading sample geometry
                loading(Length::Fixed(140), 14), // px: loading sample geometry
            ))
            .gap(look.sm)
        }),
        (!look.micro).then(|| section("Edges and depth")),
        (!look.micro).then(|| {
            wrap((
                tile("Depth", "inner shadow", FxSpec::depth()),
                tile("Brackets", "corner marks", FxSpec::brackets()),
                tile("Rim", "lit from the top left", FxSpec::rim()),
            ))
            .width(Length::Fill(1))
            .gap(look.md)
        }),
        (!look.micro).then(|| section("Textures")),
        (!look.micro).then(|| {
            wrap((
                tile("Hatch", "diagonal lines", FxSpec::hatch()),
                tile("Crosshatch", "both ways", FxSpec::crosshatch()),
                tile("Grid", "a stronger fifth", FxSpec::grid()),
                tile("Dots", "a dot grid", FxSpec::dots()),
                tile("Stripes", "slanted", FxSpec::stripes()),
                tile("Checker", "cells", FxSpec::checker()),
                tile("Hazard", "warning tape", FxSpec::hazard()),
                tile("Snow", "new every frame", FxSpec::snow()),
            ))
            .width(Length::Fill(1))
            .gap(look.md)
        }),
        (!look.micro).then(|| {
            segmented(
                &["Right", "Left", "Down", "Up"],
                usize::from(s.x.shimmer_way),
                |i| PageMsg::ShimmerWay(i as u8),
            )
        }),
        (!look.micro).then(|| {
            row((
                text("Speed").caption(),
                slider(s.x.shimmer_tenths * 1000 / 30)
                    .on_change(|p| PageMsg::ShimmerTenths(p * 30 / 1000)),
            ))
            .gap(look.sm)
            .align(CrossAlign::Center)
        }),
    ))
    .gap(look.sm)
}

/// A card whose background fades from the top to the bottom: a [`Surface::Gradient`] of the theme's colours.
fn fade_card<'a>(look: Look, name: &'a str, fade: Fade) -> impl fusuma::View<PageMsg> + 'a {
    column((text(name),))
        .width(Length::Fill(1))
        .height(Length::Fixed(64)) // px: gradient sample height
        .padding(look.sm)
        .round(Round::Medium)
        .background(Surface::Gradient(fade))
}

/// A box of the Images page: the picture in a box of 56 x 56, filled as `fit` says and placed as `at` says, with its name.
fn picture<'a>(
    look: Look,
    n: u16,
    name: &'a str,
    fit: fusuma::Fit,
    at: fusuma::Anchor,
) -> impl fusuma::View<PageMsg> + 'a {
    use crate::effects::{PICTURE, PICTURE_H, PICTURE_W};
    column((
        named(
            Id::new(wid::IMAGE0.0 + n),
            fusuma::image(PICTURE_W, PICTURE_H, &PICTURE)
                .boxed(56, 56) // px: fixed image-fit demonstration
                .fit(fit)
                .anchor(at),
        ),
        text(name).caption(),
    ))
    .gap(look.sm)
}

/// The Images page: one picture in a box of another shape, filled the four ways a box can fill, then placed three ways.
pub fn images<'a>(look: Look, _s: State<'a>) -> impl Children<PageMsg> + 'a {
    use fusuma::{Along, Anchor, Fit};
    (
        (!look.lite).then(|| text("Images").title()),
        (!look.micro).then(|| section("Fit")),
        wrap((
            picture(look, 0, "Own size", Fit::Own, Anchor::CENTER),
            picture(look, 1, "Fill", Fit::Fill, Anchor::CENTER),
            picture(look, 2, "Contain", Fit::Contain, Anchor::CENTER),
            picture(look, 3, "Cover", Fit::Cover, Anchor::CENTER),
        ))
        .width(Length::Fill(1))
        .gap(look.md),
        (!look.micro).then(|| section("Anchor (the part that shows)")),
        wrap((
            picture(look, 4, "Top left", Fit::Cover, Anchor::TOP_LEFT),
            picture(look, 5, "Middle", Fit::Cover, Anchor::CENTER),
            picture(look, 6, "Bottom right", Fit::Cover, Anchor::BOTTOM_RIGHT),
            picture(
                look,
                7,
                "Left, middle",
                Fit::Cover,
                Anchor::new(Along::Start, Along::Middle),
            ),
        ))
        .width(Length::Fill(1))
        .gap(look.md),
    )
}

/// The Vector page: Lottie animations that play with the frame clock, and SVG pictures.
#[cfg(feature = "vector")]
pub fn vector<'a>(look: Look, _s: State<'a>) -> impl Children<PageMsg> + 'a {
    use crate::vector::{BADGE, BOUNCE, SPINNER, STAR};
    use fusuma::Play;
    let big = |w: fusuma::Hosted<fusuma::LottieBox, PageMsg>| {
        w.width(Length::Fixed(96)).height(Length::Fixed(96)) // px: vector example canvas
    };
    let small = |w: fusuma::Hosted<fusuma::SvgBox, PageMsg>, px: u32| {
        w.width(Length::Fixed(px)).height(Length::Fixed(px))
    };
    (
        (!look.lite).then(|| text("Vector").title()),
        boxed(
            look,
            "Lottie: it plays with the frame clock",
            wrap((
                column((
                    big(widget(&SPINNER, Play::looping())),
                    text("Loops").caption(),
                ))
                .gap(look.sm),
                column((
                    big(widget(&BOUNCE, Play::looping())),
                    text("Another movement").caption(),
                ))
                .gap(look.sm),
                column((
                    big(widget(&SPINNER, Play::looping().paused(true))),
                    text("Held").caption(),
                ))
                .gap(look.sm),
                column((
                    big(widget(&BOUNCE, Play::once())),
                    text("Once, then it rests").caption(),
                ))
                .gap(look.sm),
            ))
            .width(Length::Fill(1))
            .gap(look.md),
        ),
        boxed(
            look,
            "SVG: any size, in the colour of the text",
            wrap((
                small(widget(&STAR, ()), 16),
                small(widget(&STAR, ()), 32),
                small(widget(&STAR, ()), 64),
                small(widget(&BADGE, ()), 64),
            ))
            .width(Length::Fill(1))
            .gap(look.md)
            .align(CrossAlign::Center),
        ),
    )
}

/// Without the `vector` feature the page says so.
#[cfg(not(feature = "vector"))]
pub fn vector<'a>(look: Look, _s: State<'a>) -> impl Children<PageMsg> + 'a {
    (
        (!look.lite).then(|| text("Vector").title()),
        text("This build has no vector pictures (the `vector` feature)."),
    )
}

/// The Charts page: one of each kind the toolkit draws, in the theme's colours. Tap or drag on a chart to read a value (or use
/// the arrow keys once it has the focus).
#[cfg(feature = "charts")]
pub fn charts<'a>(look: Look, _s: State<'a>) -> impl Children<PageMsg> + 'a {
    use crate::charts::{self as c, BOX};
    use fusuma::charts::{ChartBox, Show};
    let chart = |id: u16, h: u32| {
        widget::<ChartBox, PageMsg>(&BOX, Show::of(id))
            .width(Length::Fill(1))
            .height(Length::Fixed(h))
    };
    let gauge = |id: u16| {
        widget::<ChartBox, PageMsg>(&BOX, Show::of(id))
            .width(Length::Fixed(if look.micro { 96 } else { 150 })) // px: chart sample width
            .height(Length::Fixed(if look.micro { 84 } else { 130 })) // px: chart sample height
    };
    let tall = if look.compact { 200 } else { 230 }; // px: chart sample heights
    // A tiny panel has no room for cards: a trend and a gauge.
    let plain = look.lite.then(|| {
        column((
            widget::<ChartBox, PageMsg>(&BOX, Show::of(c::SPARK))
                .width(Length::Fill(1))
                .height(Length::Fixed(32)), // px: compact sparkline sample
            gauge(c::GAUGE_LOAD),
        ))
        .gap(look.sm)
    });
    let two = look.columns.min(2);
    let full = (!look.lite).then(|| {
        column((
            text("Over time").caption(),
            boxed(
                look,
                "Area: solar generation against use, tap a month",
                chart(c::ENERGY, tall + 20), // px: energy chart sample height
            ),
            grid(
                two,
                (
                    boxed(
                        look,
                        "Line: two series with a legend",
                        chart(c::WEATHER, tall),
                    ),
                    boxed(
                        look,
                        "Log axis: every gridline is ten times the last",
                        chart(c::TRAFFIC_LOG, tall),
                    ),
                ),
            )
            .width(Length::Fill(1))
            .gap(look.gutter),
            text("Comparing").caption(),
            grid(
                two,
                (
                    boxed(look, "Bars: grouped", chart(c::REGIONS, tall)),
                    boxed(
                        look,
                        "Stacked: the parts of each quarter",
                        chart(c::STACKED, tall),
                    ),
                    boxed(look, "Ranking: who did most", chart(c::RANKING, tall - 20)), // px: ranking chart height
                    boxed(
                        look,
                        "Histogram: how response times spread",
                        chart(c::HISTOGRAM, tall - 20), // px: histogram sample height
                    ),
                ),
            )
            .width(Length::Fill(1))
            .gap(look.gutter),
            text("Parts of a whole").caption(),
            grid(
                two,
                (
                    boxed(
                        look,
                        "Donut: shares, the total in the middle",
                        chart(c::SHARES_ID, 190), // px: donut sample height
                    ),
                    boxed(
                        look,
                        "Pie: the share written in each slice",
                        chart(c::PIE, 190), // px: pie sample height
                    ),
                ),
            )
            .width(Length::Fill(1))
            .gap(look.gutter),
            text("Several measures, two variables").caption(),
            grid(
                two,
                (
                    boxed(
                        look,
                        "Radar: two models on six measures",
                        chart(c::RADAR, tall + 80), // px: radar sample height
                    ),
                    boxed(
                        look,
                        "Scatter: two numbers per point",
                        chart(c::GROWTH, tall + 80), // px: scatter sample height
                    ),
                ),
            )
            .width(Length::Fill(1))
            .gap(look.gutter),
            boxed(
                look,
                "Heat map: a grid shaded by value",
                chart(c::ACTIVITY, 150), // px: heat-map sample height
            ),
            text("One value: the first gauge turns amber from 70 and red from 90").caption(),
            boxed(
                look,
                "Gauges and a sparkline",
                wrap((
                    gauge(c::GAUGE_LOAD),
                    gauge(c::GAUGE_TEMP),
                    gauge(c::GAUGE_CHARGE),
                    column((
                        text("Visits").caption(),
                        text("13").title(),
                        widget::<ChartBox, PageMsg>(&BOX, Show::of(c::SPARK))
                            .width(Length::Fixed(140)) // px: sparkline sample width
                            .height(Length::Fixed(40)), // px: sparkline sample height
                    ))
                    .gap(look.sm),
                ))
                .width(Length::Fill(1))
                .gap(look.md)
                .align(CrossAlign::Center),
            ),
        ))
        .gap(look.gutter)
    });
    ((!look.lite).then(|| text("Charts").title()), plain, full)
}

/// Without the `charts` feature the page says so.
#[cfg(not(feature = "charts"))]
pub fn charts<'a>(look: Look, _s: State<'a>) -> impl Children<PageMsg> + 'a {
    (
        (!look.lite).then(|| text("Charts").title()),
        text("This build has no charts (the `charts` feature)."),
    )
}

/// A box of colours with a frosted card pinned over the seams: what is under the card is blurred, and where a renderer
/// cannot blur (no room for a layer) the card is nearly solid instead.
#[cfg(feature = "box-model")]
fn frost_demo<'a>(look: Look) -> impl fusuma::View<PageMsg> + 'a {
    let band = |surface| {
        column(())
            .width(Length::Fill(1))
            .height(Length::Fixed(150)) // px: frost demonstration backdrop
            .background(surface)
    };
    let card = |title, note, x, y| {
        column((text(title).title(), text(note).caption()))
            .width(Length::Fixed(if look.compact { 150 } else { 250 })) // px: frost demonstration pane
            .height(Length::Fixed(88)) // px: frost demonstration pane
            .padding(look.sm)
            .round(Round::Medium)
            .background(Surface::Frost)
            .pin(fusuma::Pin::TopLeft, x, y)
    };
    row((
        band(Surface::Primary),
        band(Surface::Tone(Tone::Info)),
        band(Surface::Tone(Tone::Success)),
        band(Surface::Tone(Tone::Danger)),
        card("Frost", "blurred", 40, 14), // px: frost sample position
        (look.columns >= 3).then(|| card("Seam", "blended", 330, 48)), // px: frost sample position
    ))
}

/// The rows of the long list.
pub const LONG: usize = 2000;

const SYMS: [&str; 8] = [
    "ACME", "BOLT", "CRUX", "DYNO", "EXPO", "FLUX", "GRID", "HALO",
];

/// The Long list page: 2 000 rows from a pool of a few (the tree holds what shows, however long the list is), each row a
/// name, a number and a button that sends its own number; and a request that is answered later while the page goes on.
pub fn long_list<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let pool = ((look.list_h / look.row_h.max(1)) as usize + 2).min(24);
    (
        (!look.lite).then(|| text("Long list").title()),
        (!look.micro).then(|| {
            text_fmt(format_args!(
                "{LONG} rows, {pool} in the tree. Picked: {}",
                s.x.long_pick
            ))
            .caption()
        }),
        named(
            wid::LONG,
            virtual_rows(LONG, look.row_h, pool, move |i| {
                row((
                    text_fmt(format_args!("{} {i}", SYMS[i % SYMS.len()])),
                    spacer(),
                    button("Pick").on_press(PageMsg::LongPick(i as u16)),
                ))
                .gap(look.sm)
                .width(Length::Fill(1))
                .align(CrossAlign::Center)
            })
            .height(Length::Fixed(look.list_h)),
        ),
        row((
            named(
                wid::LOAD,
                button(if s.x.load == 1 { "Loading..." } else { "Load" }).on_press(PageMsg::Load),
            ),
            show(s.x.load == 1, spinner().size(24)), // px: legacy loading spinner size
            show(
                s.x.load == 2,
                text_fmt(format_args!("Answered {} time(s)", s.x.loaded)).caption(),
            ),
        ))
        .gap(look.sm)
        .align(CrossAlign::Center),
    )
}

/// The Pickers page: a date, a time, a choice, a tree, a fold and a split view.
pub fn pickers<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let x = s.x;
    let sel = || {
        select(
            &SIZES,
            x.size,
            x.size_open,
            PageMsg::SelectToggle,
            PageMsg::SelectPick,
            PageMsg::SelectClose,
        )
        .placeholder("Size")
    };
    let tree = || {
        column((
            tree_item(
                "src",
                0,
                Some(x.tree_open),
                x.tree_row == 0,
                PageMsg::TreeToggle,
                PageMsg::TreeSelect(0),
            ),
            show(
                x.tree_open,
                column((
                    tree_item(
                        "lib.rs",
                        1,
                        None,
                        x.tree_row == 1,
                        PageMsg::TreeToggle,
                        PageMsg::TreeSelect(1),
                    ),
                    tree_item(
                        "main.rs",
                        1,
                        None,
                        x.tree_row == 2,
                        PageMsg::TreeToggle,
                        PageMsg::TreeSelect(2),
                    ),
                )),
            ),
        ))
    };
    let fold = || {
        accordion(
            "More",
            x.fold,
            PageMsg::Fold,
            (text("Hidden until opened"),),
        )
    };
    let (low, high) = fusuma::range_ordered(x.range.0, x.range.1);
    let tags = || {
        fusuma::tag_field(
            s.tags,
            s.tag_draft,
            |t| PageMsg::TagInput(fusuma::InputText::new(t)),
            PageMsg::TagAdd,
            |t| PageMsg::TagRemove(fusuma::InputText::new(t)),
        )
    };
    let code = || fusuma::otp_input(s.otp, 4, |t| PageMsg::OtpInput(fusuma::InputText::new(t)));
    let range = || {
        column((
            fusuma::range_slider(x.range.0, x.range.1, PageMsg::RangeLow, PageMsg::RangeHigh),
            text_fmt(format_args!("{}% to {}%", low / 10, high / 10)).caption(),
        ))
        .gap(look.sm)
        .align(CrossAlign::Stretch)
    };
    let colour = || fusuma::swatch_picker(usize::from(x.swatch), |i| PageMsg::Swatch(i as u8));
    let drop = || fusuma::file_drop("Drop files here", PageMsg::Dropped);
    let overlays = || {
        wrap((
            button("Command palette").on_press(PageMsg::CommandPalette(true)),
            button("Side sheet").on_press(PageMsg::Drawer(true)),
            button("Navigation drawer").on_press(PageMsg::NavDrawer(true)),
        ))
        .gap(look.sm)
    };
    let tips = || {
        column((
            row((
                named(wid::TIP, button("Hover me")),
                fusuma::tooltip(wid::TIP, "A short hint"),
                named(wid::TIP_RICH, button("And me")),
                fusuma::rich_tooltip(
                    wid::TIP_RICH,
                    "Rich tooltip",
                    "A title and a line of detail.",
                ),
            ))
            .gap(look.sm),
            row((
                text("Number").caption(),
                fusuma::number_stepper(x.count, 0, 10, PageMsg::Count),
            ))
            .gap(look.sm)
            .align(CrossAlign::Center),
        ))
        .gap(look.md)
    };
    let notes = || {
        fusuma::markdown(
            "### Markdown\nHeadings, **lists** and code:\n- one thing\n- another\n```\nlet x = 42;\n```",
        )
    };
    let halves = || {
        column((split_view(
            x.split,
            PageMsg::Split,
            (text("Left").caption(),),
            (text("Right").caption(),),
        ),))
        .height(Length::Fixed(look.row_h + look.md))
        .align(CrossAlign::Stretch)
    };
    let plain = look.lite.then(|| {
        column((
            sel(),
            tree(),
            fold(),
            halves(),
            tags(),
            code(),
            range(),
            colour(),
            overlays(),
        ))
        .gap(look.sm)
    });
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(2),
            (
                boxed(look, "Select", sel()),
                boxed(look, "Tree", tree()),
                boxed(
                    look,
                    "Accordion",
                    column((fold(),)).align(CrossAlign::Stretch),
                ),
                boxed_wide(look, "Split view", halves()),
                boxed(look, "Tags", tags()),
                boxed(look, "One-time code", code()),
                boxed(look, "Range", range()),
                boxed(look, "Colour", colour()),
                boxed(look, "Drop zone", drop()),
                boxed(look, "Overlays", overlays()),
                boxed(look, "Tooltips and number", tips()),
                boxed_wide(look, "Markdown", notes()),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    ((!look.lite).then(|| text("Pickers").title()), plain, cards)
}

/// The commands of the palette.
pub const COMMANDS: [&str; 6] = ["Open", "Save", "Save as", "Search", "Settings", "Quit"];

/// The commands that start with `typed` (any case), a run of [`COMMANDS`] when they are together, else all that contain it first.
#[must_use]
pub fn commands_for(typed: &str) -> &'static [&'static str] {
    if typed.is_empty() {
        return &COMMANDS;
    }
    let starts = |c: &str| {
        c.len() >= typed.len() && c.as_bytes()[..typed.len()].eq_ignore_ascii_case(typed.as_bytes())
    };
    match COMMANDS.iter().position(|c| starts(c)) {
        Some(i) => {
            let n = COMMANDS[i..].iter().take_while(|c| starts(c)).count();
            &COMMANDS[i..i + n]
        }
        None => &COMMANDS[..0],
    }
}

/// The cities the combobox suggests, in order: what is typed matches a run of them.
pub const CITIES: [&str; 8] = [
    "Lagos", "Lima", "Lisbon", "London", "Oslo", "Osaka", "Paris", "Prague",
];

/// The cities that start with `typed`, whatever its case: a run of [`CITIES`], so it needs no room of its own.
#[must_use]
pub fn cities_for(typed: &str) -> &'static [&'static str] {
    // Nothing typed, nothing suggested; and once a whole name is typed the one suggestion is the name itself.
    if typed.is_empty() {
        return &CITIES[..0];
    }
    let starts = |c: &str| {
        c.len() >= typed.len() && c.as_bytes()[..typed.len()].eq_ignore_ascii_case(typed.as_bytes())
    };
    let first = CITIES.iter().position(|c| starts(c));
    match first {
        Some(i) => {
            let n = CITIES[i..].iter().take_while(|c| starts(c)).count();
            &CITIES[i..i + n]
        }
        None => &CITIES[..0],
    }
}

/// The names of the three tasks the Interaction page moves between lanes.
pub const TASKS: [&str; 3] = ["Write", "Review", "Ship"];
/// The names of the lanes.
pub const LANES: [&str; 2] = ["To do", "Done"];
/// The names of the panes of the tiling.
const PANES: [&str; 5] = ["", "One", "Two", "Three", "Four"];
const NAMES: [&str; 40] = [
    "Ada",
    "Grace",
    "Linus",
    "Margaret",
    "Dennis",
    "Barbara",
    "Ken",
    "Frances",
    "Tim",
    "Radia",
    "Guido",
    "Hedy",
    "Alan",
    "Edsger",
    "Donald",
    "Leslie",
    "Bjarne",
    "Katherine",
    "John",
    "Annie",
    "Niklaus",
    "Shafi",
    "Vint",
    "Lynn",
    "Yukihiro",
    "Anders",
    "James",
    "Sophie",
    "Brian",
    "Rob",
    "Joan",
    "Whitfield",
    "Fran",
    "Judea",
    "Manuel",
    "Butler",
    "Jean",
    "Robin",
    "Carol",
    "Ivan",
];

/// The Interaction page: what is picked up, dropped, cut, moved or typed into: a box that suggests, tasks that move between lanes,
/// panes with bars to drag, a layout named in areas, a panel that slides, and a long list.
pub fn interaction<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let x = s.x;
    let moved = i32::from(x.shifted) * 56; // px: movement demonstration distance
    let lane = move |l: u8| {
        drop_target(
            column((
                text(LANES[usize::from(l)]).caption(),
                show(
                    x.lanes[0] == l,
                    draggable(button(TASKS[0]), PageMsg::Carry(0)).on_cancel(PageMsg::DropEnd),
                ),
                show(
                    x.lanes[1] == l,
                    draggable(button(TASKS[1]), PageMsg::Carry(1)).on_cancel(PageMsg::DropEnd),
                ),
                show(
                    x.lanes[2] == l,
                    draggable(button(TASKS[2]), PageMsg::Carry(2)).on_cancel(PageMsg::DropEnd),
                ),
            ))
            .gap(look.sm)
            .width(Length::Fill(1))
            .height(Length::Fixed(look.row_h * 4 + 24)) // px: four rows plus example lane header
            .padding(look.sm)
            .background(Surface::Raised),
            PageMsg::DropIn(l),
        )
    };
    let areas = || {
        #[cfg(feature = "box-model")]
        {
            const PAGE: &str = "head head / nav main";
            Some(
                fusuma::grid_areas(
                    PAGE,
                    (
                        fusuma::area(PAGE, "head", (text("Header").title(),)),
                        fusuma::area(PAGE, "nav", (text("Menu"),)),
                        fusuma::area(
                            PAGE,
                            "main",
                            (text("The rest of the page goes here.").caption(),),
                        ),
                    ),
                )
                .width(Length::Fill(1))
                .gap(look.sm),
            )
        }
        #[cfg(not(feature = "box-model"))]
        {
            None::<fusuma::Column<()>>
        }
    };
    (
        (!look.lite).then(|| text("Interaction").title()),
        grid(
            look.columns.min(2),
            (
                boxed_wide(
                    look,
                    "Combobox: a field that suggests",
                    fusuma::combobox(
                        s.city,
                        "A city",
                        |t| PageMsg::CityInput(fusuma::InputText::new(t)),
                        cities_for(s.city),
                        |i| PageMsg::CityPick(i as u8),
                    ),
                ),
                boxed_wide(
                    look,
                    "Draggable and drop target: move a task",
                    row((lane(0), lane(1)))
                        .gap(look.sm)
                        .align(CrossAlign::Stretch),
                ),
                boxed_wide(
                    look,
                    "Tiling: panes with bars to drag",
                    column((
                        column((fusuma::tiling(s.tiles, PageMsg::TileResize, |pane| {
                            card((text(PANES[usize::from(pane).min(4)]),))
                                .padding(8) // px: legacy tiling callback cannot capture the theme
                                .width(Length::Fill(1))
                                .height(Length::Fill(1))
                        }),))
                        .width(Length::Fill(1))
                        .height(Length::Fixed(look.row_h * 4)) // px: four row units, not fixed pixels
                        .align(CrossAlign::Stretch),
                        button(if x.tiles.panes() < 4 {
                            "Cut a pane"
                        } else {
                            "Start again"
                        })
                        .on_press(PageMsg::TileAdd),
                    ))
                    .gap(look.sm)
                    .align(CrossAlign::Stretch),
                ),
                areas().map(|a| boxed_wide(look, "Grid areas: a layout by name", a)),
                boxed_wide(
                    look,
                    "Animate, present and flipping",
                    column((
                        button(if x.shifted { "Move back" } else { "Move" })
                            .on_press(PageMsg::Shift),
                        fusuma::animate(
                            tag(Tone::Info, "Glides on a spring"),
                            (moved, 0), // px: horizontal animation, no vertical offset
                            fusuma::anim::SpringConfig::SPATIAL,
                        ),
                        fusuma::present(
                            x.shifted,
                            (0, 12), // px: vertical transition demonstration
                            fusuma::anim::SpringConfig::SPATIAL,
                            alert(Tone::Success, "Slides in", "and out, on the same spring"),
                        ),
                        fusuma::flipping(
                            fusuma::anim::SpringConfig::SPATIAL,
                            column((
                                show(!x.shifted, text("First")),
                                text("Second"),
                                show(x.shifted, text("First")),
                            ))
                            .gap(look.xs),
                        ),
                    ))
                    .gap(look.md)
                    .align(CrossAlign::Start),
                ),
                boxed_wide(
                    look,
                    "Virtual list: forty names, a few rows built",
                    fusuma::virtual_list(NAMES.len(), look.row_h, 6, |i| NAMES[i])
                        .height(Length::Fixed(look.row_h * 4)), // px: four row units, not fixed pixels
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter),
    )
}

/// The names of the days, from Monday.
const DAY_NAMES: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// The Date and time page: a month to choose a day from and a time to set, with what they hold written out.
pub fn date_time<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let x = s.x;
    let month = fusuma::MONTHS[usize::from(x.month.clamp(1, 12) - 1)];
    let day_name = DAY_NAMES[usize::from(fusuma::weekday(x.year, x.month, x.day))];
    // Today, in this demo, is the 14th of November 2026: it is outlined while that month is shown.
    let mut cal = calendar(x.year, x.month, Some(x.day), PageMsg::Day, PageMsg::MonthBy);
    if x.year == 2026 && x.month == 11 {
        cal = cal.today(14);
    }
    let summary = || {
        column((
            text_fmt(format_args!("{day_name}")).caption(),
            text_fmt(format_args!("{} {month} {}", x.day, x.year)).title(),
            text_fmt(format_args!("at {:02}:{:02}", x.hour, x.minute)),
        ))
        .gap(2) // px: legacy date summary spacing
    };
    (
        (!look.lite).then(|| text("Date and time").title()),
        summary(),
        grid(
            look.columns.min(2),
            (
                boxed(look, "Date", cal),
                boxed(
                    look,
                    "Time",
                    column((
                        time_picker(x.hour, x.minute, PageMsg::TimeStep),
                        text("Hours step by one, minutes by five.").caption(),
                    ))
                    .gap(look.md)
                    .align(CrossAlign::Center),
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter),
    )
}

/// The Patterns page: the parts that are not a widget of a kind but a way to show something: nothing to show, something still
/// loading, a message to dismiss, a sheet, a card on hover, a rail, a row that scrolls sideways and a split that is stacked.
pub fn patterns<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let x = s.x;
    let empty = || {
        column((
            empty_state("No messages", "New ones will show up here."),
            column((
                skeleton(Length::Fixed(240), 14), // px: skeleton example geometry
                skeleton(Length::Fixed(160), 14), // px: skeleton example geometry
                skeleton(Length::Fixed(200), 14), // px: skeleton example geometry
            ))
            .gap(8), // px: legacy skeleton example spacing
        ))
        .gap(look.md)
        .align(CrossAlign::Center)
    };
    let alerts = || {
        column((
            x.alert_open.then(|| {
                dismissible_alert(
                    Tone::Warning,
                    "Low battery",
                    "Plug in soon.",
                    PageMsg::AlertDismiss(true),
                )
            }),
            (!x.alert_open)
                .then(|| button("Show the alert again").on_press(PageMsg::AlertDismiss(false))),
            row((
                named(wid::HOVER, button("Ada")),
                hover_card(
                    wid::HOVER,
                    (
                        text("Ada Lovelace"),
                        text("Wrote the first program.").caption(),
                    ),
                ),
                button("Open the sheet").on_press(PageMsg::Sheet(true)),
            ))
            .gap(8) // px: legacy hover-card example spacing
            .align(CrossAlign::Center),
        ))
        .gap(look.sm)
        .align(CrossAlign::Stretch)
    };
    let rail = || {
        column((
            navigation_rail(&RAIL, 1 << x.rail.min(2), |i| PageMsg::Rail(i as u8)),
            scroll_x((
                button("One"),
                button("Two"),
                button("Three"),
                button("Four"),
                button("Five"),
                button("Six"),
                button("Seven"),
                button("Eight"),
            ))
            .width(Length::Fixed(if look.lite { 260 } else { 240 })), // px: horizontal scrolling example viewport
        ))
        .gap(look.sm)
        .align(CrossAlign::Stretch)
    };
    let split = || {
        column((
            styled(
                Style::new().height(Length::Fixed(120)), // px: split-view demonstration height
                split_view_vertical(
                    x.vsplit,
                    PageMsg::VSplit,
                    (text("Editor").caption(),),
                    (text("Console").caption(),),
                ),
            ),
            // Columns by their widths: a fixed label column, the rest for the value.
            fusuma::grid_tracks(
                &[fusuma::Track::fixed(80), fusuma::Track::fill(1)], // px: grid-track demonstration width
                (
                    text("Name").caption(),
                    text("Grace Hopper"),
                    text("Role").caption(),
                    text("Analyst"),
                ),
            )
            .width(Length::Fill(1))
            .gap(look.sm),
        ))
        .gap(look.md)
        .align(CrossAlign::Stretch)
    };
    let plain = look
        .lite
        .then(|| column((empty(), alerts(), rail(), split())).gap(look.md));
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(2),
            (
                boxed(look, "Nothing yet, and loading", empty()),
                boxed(look, "Messages and cards", alerts()),
                boxed(look, "Rail and a row that scrolls", rail()),
                boxed(look, "A split and aligned columns", split()),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    ((!look.lite).then(|| text("Patterns").title()), plain, cards)
}

const RAIL: [&str; 3] = ["Home", "Search", "Settings"];

/// The Bars page: the bars, groups and fields that frame a screen. A tiny panel gets them in one column; a screen gets cards.
pub fn bars<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let x = s.x;
    let nav = 1u32 << x.bar_nav.min(2);
    let top = || top_bar("Garage", (button("Edit"),));
    // Two toolbars: side by side in one, the groups were squeezed to fit and their labels cut.
    let tools = || {
        column((
            toolbar((toggle_group(&BAR_TOGGLES, marks(&x.toggles), |i| {
                PageMsg::BarToggle(i as u8)
            }),)),
            toolbar((button_group(&BAR_ACTIONS, |i| PageMsg::BarAct(i as u8)),)),
        ))
        .gap(look.sm)
        .align(CrossAlign::Stretch)
    };
    let fields = || {
        column((
            search_bar(
                Icon::Search,
                s.typed,
                |_| PageMsg::BarSearch,
                PageMsg::BarSubmit,
            ),
            form_field("Name", text_field("Ana Maria"), "As on the card", ""),
            key_value("Range", "412 km"),
        ))
        .gap(look.sm)
        .align(CrossAlign::Stretch)
    };
    let chips = || chip_group(&BAR_CHIPS, marks(&x.filters), |i| PageMsg::BarChip(i as u8));
    let actions = || {
        wrap((
            split_button("Charge", PageMsg::BarMain, PageMsg::BarMore),
            fab(Icon::Pencil, "Add").on_press(PageMsg::BarAdd),
            icon_badge(Icon::Bell, 3),
        ))
        .gap(look.md)
        .align(CrossAlign::Center)
    };
    let people = || avatar_group(&PEOPLE[..x.people], look.avatar.max(24), 3);
    let nav_bar = || navigation_bar(&BAR_NAV, nav, |i| PageMsg::BarNav(i as u8));
    let plain = look.lite.then(|| {
        column((
            top(),
            tools(),
            fields(),
            chips(),
            actions(),
            people(),
            nav_bar(),
        ))
        .padding(8) // px: legacy watch example spacing
        .gap(8) // px: legacy watch example spacing
        .align(CrossAlign::Center)
        .width(Length::Fill(1))
        .background(Surface::Surface)
    });
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(2),
            (
                boxed(
                    look,
                    "Top bar and tools",
                    column((top(), tools()))
                        .gap(look.sm)
                        .align(CrossAlign::Stretch),
                ),
                boxed(look, "Fields", fields()),
                boxed(
                    look,
                    "Choose and act",
                    column((chips(), actions(), people())).gap(look.md),
                ),
                boxed(look, "Bottom bar", nav_bar()),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    ((!look.lite).then(|| text("Bars").title()), plain, cards)
}

/// The Buttons page.
pub fn buttons<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let counter = || {
        named(
            wid::COUNTER,
            if look.micro {
                text_fmt(format_args!("Clicked {}", s.clicks))
            } else {
                text_fmt(format_args!("Clicked {} times", s.clicks))
            },
        )
    };
    let click_me = || {
        named(
            wid::CLICK_ME,
            button("Click me").primary().on_press(PageMsg::Click),
        )
    };
    let delete = || {
        named(
            wid::DELETE,
            button("Delete...").on_press(PageMsg::AskDelete),
        )
    };
    // A tiny panel has no room for cards: the two buttons and the counter, as they were.
    let plain = look
        .lite
        .then(|| side_by_side(look, (click_me(), delete())));
    let plain_counter = look.lite.then(counter);
    let variants = (!look.lite).then(|| {
        card((
            section("Variants"),
            side_by_side(
                look,
                (
                    click_me(),
                    delete(),
                    button("Tonal").tonal().on_press(PageMsg::Click),
                    button("Ghost").ghost().on_press(PageMsg::Click),
                    button("Remove").danger().on_press(PageMsg::Click),
                    button("Disabled").primary().enabled(false),
                ),
            ),
            counter(),
            paragraph("Primary is the one action of a page; tonal and secondary are the others. Hover or press to see the fade. Tab and Enter work too.").caption(),
        ))
        .padding(look.panel_padding)
        .gap(look.panel_gap)
        .width(Length::Fill(1))
    });
    let icons = (!look.lite).then(|| {
        card((
            section("With an icon"),
            side_by_side(
                look,
                (
                    button("Save")
                        .primary()
                        .icon(Icon::Save)
                        .on_press(PageMsg::Click),
                    button("Download")
                        .icon(Icon::Download)
                        .on_press(PageMsg::Click),
                    button("Share")
                        .tonal()
                        .icon(Icon::Share)
                        .on_press(PageMsg::Click),
                    button("Delete")
                        .danger()
                        .icon(Icon::Trash)
                        .on_press(PageMsg::Click),
                    button("")
                        .ghost()
                        .icon(Icon::Settings)
                        .on_press(PageMsg::Click),
                    button("")
                        .ghost()
                        .icon(Icon::Heart)
                        .icon_filled(true)
                        .on_press(PageMsg::Click),
                ),
            ),
            paragraph("An icon goes before the label; with no label it is an icon button.")
                .caption(),
        ))
        .padding(look.panel_padding)
        .gap(look.panel_gap)
        .width(Length::Fill(1))
    });
    let groups = (!look.lite).then(|| {
        card((
            section("Groups"),
            split_button("Send", PageMsg::Click, PageMsg::Click),
            side_by_side(
                look,
                (
                    chip("Design", true).on_press(PageMsg::Click),
                    chip("Code", false).on_press(PageMsg::Click),
                    chip("Review", false).on_press(PageMsg::Click),
                ),
            ),
            side_by_side(
                look,
                (
                    button("Cancel").on_press(PageMsg::Click),
                    button("Apply").primary().on_press(PageMsg::Click),
                ),
            ),
        ))
        .padding(look.panel_padding)
        .gap(look.panel_gap)
        .width(Length::Fill(1))
    });
    (
        (!look.lite).then(|| text("Buttons").title()),
        plain,
        plain_counter,
        (!look.lite).then(|| {
            grid(look.columns.min(2), (variants, icons, groups))
                .width(Length::Fill(1))
                .gap(look.gutter)
        }),
    )
}

/// The Selection page.
pub fn selection<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let checks = || {
        column((
            named(
                wid::CHECK0,
                checkbox("Notifications", s.notify).on_toggle(PageMsg::Notify),
            ),
            named(
                wid::CHECK1,
                checkbox("Location", s.location).on_toggle(PageMsg::Location),
            ),
            (!look.lite).then(|| named(wid::CHECK2, checkbox("Analytics", false).enabled(false))),
        ))
        .gap(look.xs)
    };
    let radios = || {
        column((
            named(
                wid::RADIO0,
                radio(RADIO_NAMES[0], s.size == 0).on_select(PageMsg::Size(0)),
            ),
            named(
                name_of(wid::RADIO0, 1),
                radio(RADIO_NAMES[1], s.size == 1).on_select(PageMsg::Size(1)),
            ),
            named(
                name_of(wid::RADIO0, 2),
                radio(RADIO_NAMES[2], s.size == 2).on_select(PageMsg::Size(2)),
            ),
        ))
        .gap(look.xs)
    };
    let label = || {
        named(
            wid::RADIO_LABEL,
            text_fmt(format_args!(
                "Size: {}",
                RADIO_NAMES[usize::from(s.size).min(2)]
            )),
        )
    };
    // A tiny panel has no room for cards: the boxes one under the other, as they were.
    let plain = look
        .lite
        .then(|| column((checks(), radios(), label())).gap(look.md));
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(2),
            (
                boxed(look, "Checkboxes", checks()),
                boxed(
                    look,
                    "Radio buttons",
                    column((radios(), label())).gap(look.sm),
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    (
        (!look.lite).then(|| text("Selection").title()),
        plain,
        cards,
    )
}

/// A card with a heading over what is in it: the way a page groups its parts.
fn boxed<'a, V: fusuma::View<PageMsg> + 'a>(
    look: Look,
    title: &'a str,
    content: V,
) -> impl fusuma::View<PageMsg> + 'a {
    let card = card((heading(look, title), content))
        .padding(look.panel_padding)
        .gap(look.panel_gap)
        .width(Length::Fill(1))
        .align(CrossAlign::Stretch);
    #[cfg(feature = "box-model")]
    let card = card.align_self(fusuma::SelfAlign::Stretch);
    card
}

/// A card like [`boxed`] whose content is as wide as the card: what holds a tiling, lanes or a box with suggestions.
fn boxed_wide<'a, V: fusuma::View<PageMsg> + 'a>(
    look: Look,
    title: &'a str,
    content: V,
) -> impl fusuma::View<PageMsg> + 'a {
    boxed(look, title, content)
}

/// The title of a card: a small bar in the brand colour (the tick of the cyberdeck, the seal of the washi) and the name.
fn heading<'a>(look: Look, title: &'a str) -> impl fusuma::View<PageMsg> + 'a {
    let title_row = row((
        // A grid of text cells has no room for a 3 px mark.
        (look.card_w > 0).then(|| {
            row(())
                .background(Surface::Primary)
                .round(Round::Small)
                .width(Length::Fixed(3)) // px: legacy heading seal mark
                .height(Length::Fixed(12)) // px: legacy heading seal mark
        }),
        // In a column that takes what is left, so a long title is cut to the card and not the card to the title.
        column((section(title),))
            .width(Length::Fill(1))
            .align(CrossAlign::Start),
    ))
    .gap(6) // px: legacy heading mark-to-label spacing
    .width(Length::Fill(1))
    .align(CrossAlign::Center);
    // Extra room above the heading distinguishes it from the content below without changing the card inset.
    #[cfg(feature = "box-model")]
    let title_row = {
        let none = 0; // px: no additional inset on other sides
        let top = if look.fusuma_panels {
            u8::try_from(look.xs).unwrap_or(u8::MAX)
        } else {
            none
        };
        title_row.padding_sides(none, top, none, none)
    };
    #[cfg(feature = "box-model")]
    {
        title_row
    }
    #[cfg(not(feature = "box-model"))]
    {
        let top = if look.fusuma_panels { look.xs } else { 0 }; // px: no inset for other designs
        column((row(()).height(Length::Fixed(top)), title_row)).width(Length::Fill(1))
    }
}

/// The List page.
pub fn list<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let list = || {
        named(
            wid::LIST,
            scroll((each(
                &ROWS,
                |r| r.0,
                move |r| {
                    let i = r.0 as usize;
                    named(
                        name_of(wid::ITEM0, i),
                        item(r.1, usize::from(s.chosen) == i).on_select(PageMsg::Pick(r.0 as u8)),
                    )
                },
            ),))
            .width(if look.compact || !look.lite {
                Length::Fill(1)
            } else {
                Length::Fixed(look.list_w)
            })
            .height(Length::Fixed(look.list_h))
            .gap(look.xs)
            .align(CrossAlign::Stretch),
        )
    };
    let label = || {
        named(
            wid::LIST_LABEL,
            text_fmt(format_args!(
                "Chosen: {}",
                ITEM_NAMES[usize::from(s.chosen).min(11)]
            )),
        )
    };
    let plain = look.lite.then(|| column((list(), label())).gap(look.sm));
    let cards = (!look.lite).then(|| {
        boxed(
            look,
            "Items",
            column((
                list(),
                label(),
                paragraph("Press a row, or move with the arrow keys and press Enter.").caption(),
            ))
            .gap(look.panel_gap),
        )
    });
    ((!look.lite).then(|| text("List").title()), plain, cards)
}

/// The Controls page.
pub fn controls<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let switch_ = || {
        named(
            wid::SWITCH,
            switch("Wi-Fi", s.wifi).on_toggle(PageMsg::Wifi),
        )
    };
    let label = || {
        named(
            wid::SLIDER_LABEL,
            text_fmt(format_args!("Volume: {}%", s.volume / 10)),
        )
    };
    let slider_ = || named(wid::SLIDER, slider(s.volume).on_change(PageMsg::Volume));
    let plain = look
        .lite
        .then(|| column((switch_(), label(), slider_())).gap(look.sm));
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(3),
            (
                boxed(
                    look,
                    "Switch",
                    column((
                        switch_(),
                        switch("Notifications", s.notify).on_toggle(PageMsg::Notify),
                        paragraph("A switch acts at once, with no Save after it; a checkbox waits for one.")
                            .caption(),
                    ))
                    .gap(look.sm),
                ),
                boxed(
                    look,
                    "Slider",
                    column((
                        label(),
                        slider_(),
                        paragraph("Drag the slider, or focus it and use Left and Right.").caption(),
                    ))
                    .gap(look.sm),
                ),
                boxed(
                    look,
                    "Disabled",
                    column((
                        checkbox("Analytics", true).enabled(false),
                        button("Delete").enabled(false),
                        paragraph("A control that cannot be used keeps its place, dimmed.")
                            .caption(),
                    ))
                    .gap(look.sm),
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    ((!look.lite).then(|| text("Controls").title()), plain, cards)
}

/// The Progress page.
pub fn progress_page<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let mut label_text = fusuma::SmallText::EMPTY;
    let _ = core::fmt::Write::write_fmt(&mut label_text, format_args!("{}", s.permille / 10));
    let bar = || named(wid::BAR, progress(s.permille));
    let label = || {
        named(
            wid::BAR_LABEL,
            text_fmt(format_args!("{}%", s.permille / 10)),
        )
    };
    let start = || {
        named(
            wid::START,
            button(if s.running { "Pause" } else { "Start" })
                .primary()
                .on_press(PageMsg::StartStop),
        )
    };
    let reset = || named(wid::RESET, button("Reset").on_press(PageMsg::Reset));
    // A tiny panel has no room for cards: the bar, its value, a row of segments and the two buttons.
    let plain = look.lite.then(|| {
        column((
            bar(),
            label(),
            segments(s.permille),
            side_by_side(look, (start(), reset())),
        ))
        .gap(look.sm)
    });
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(3),
            (
                boxed(
                    look,
                    "Linear",
                    column((bar(), label(), progress(s.permille).tall(40)))
                        .gap(look.sm)
                        .align(CrossAlign::Stretch),
                ),
                boxed(
                    look,
                    "Segmented",
                    column((
                        segments(s.permille).count(10),
                        segments(s.permille).count(20),
                        side_by_side(look, (start(), reset())),
                    ))
                    .gap(look.sm)
                    .align(CrossAlign::Stretch),
                ),
                boxed(
                    look,
                    "Gauge and spinner",
                    row((
                        gauge(s.permille, label_text.as_str()).size(72), // px: progress demonstration gauge
                        spinner().size(32), // px: progress demonstration spinner
                    ))
                    .gap(look.md)
                    .align(CrossAlign::Center),
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    ((!look.lite).then(|| text("Progress").title()), plain, cards)
}

/// The Text page.
pub fn text_page<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let field = || {
        named(
            wid::FIELD,
            text_field(s.typed)
                .placeholder("Text to submit")
                .on_input(|t| PageMsg::Typed(fusuma::InputText::new(t)))
                .on_submit(PageMsg::Submit),
        )
    };
    let echo = || named(wid::ECHO, text_fmt(format_args!("You typed: {}", s.typed)));
    let plain = look.lite.then(|| column((field(), echo())).gap(look.sm));
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(2),
            (
                boxed(
                    look,
                    "Text field",
                    column((
                        field(),
                        echo(),
                        paragraph("Type, select with Shift+arrows, copy and paste, or use an input method. Enter submits.")
                            .caption(),
                    ))
                    .gap(look.sm),
                ),
                boxed(
                    look,
                    "With a label and a hint",
                    form_field(
                        "Display name",
                        text_field(s.typed)
                            .placeholder("Your name")
                            .on_input(|t| PageMsg::Typed(fusuma::InputText::new(t))),
                        "Shown on your profile.",
                        if s.typed.is_empty() { "A name is required." } else { "" },
                    ),
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    ((!look.lite).then(|| text("Text").title()), plain, cards)
}

/// Most icons the Icons page shows at once.
pub const ICONS_PER_PAGE: usize = 24;

/// Whether `name` has `query` in it, whatever the case.
pub fn has(name: &str, query: &str) -> bool {
    query.is_empty()
        || name
            .as_bytes()
            .windows(query.len())
            .any(|w| w.eq_ignore_ascii_case(query.as_bytes()))
}

/// The Icons page: all of Lucide, found by name and turned through pages.
pub fn icons_page<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let query = s.icon_query.trim();
    let per = if look.lite {
        6
    } else if look.compact {
        12
    } else {
        ICONS_PER_PAGE
    };
    let found = || Icon::ALL.iter().filter(|i| has(i.name(), query));
    let total = found().count();
    let pages = u32::try_from(total.div_ceil(per).max(1)).unwrap_or(1);
    let page = s.x.icon_page.clamp(1, pages);
    let mut grid = [Icon::House; ICONS_PER_PAGE];
    let mut n = 0;
    for (slot, icon) in grid
        .iter_mut()
        .zip(found().skip((page as usize - 1) * per).take(per))
    {
        *slot = *icon;
        n += 1;
    }
    let pick = Icon::ALL[usize::from(s.x.icon_pick).min(Icon::ALL.len() - 1)];
    (
        (!look.lite).then(|| text("Icons").title()),
        row((
            icon(Icon::Search),
            named(
                wid::ICON_FIELD,
                text_field(s.icon_query)
                    .placeholder("Search")
                    .on_input(|t| PageMsg::IconQuery(fusuma::InputText::new(t)))
                    .on_submit(PageMsg::IconSubmit),
            ),
        ))
        .gap(look.sm)
        .align(CrossAlign::Center),
        segmented(&["Outline", "Filled"], usize::from(s.x.icon_filled), |i| {
            PageMsg::IconFill(i as u8)
        }),
        text_fmt(format_args!("{total} of {} icons", Icon::ALL.len())).caption(),
        row((
            icon(pick).filled(s.x.icon_filled),
            text_fmt(format_args!("{pick}")),
        ))
        .gap(look.md)
        .align(CrossAlign::Center),
        IconGrid {
            icons: grid,
            n,
            gap: look.sm,
            pick: s.x.icon_pick,
            filled: s.x.icon_filled,
        },
        (!look.lite).then(|| pagination(page, pages, PageMsg::IconPage)),
    )
}

/// The icons of a page of the Icons page, as buttons that wrap.
#[derive(Clone, Copy, Debug)]
struct IconGrid {
    icons: [Icon; ICONS_PER_PAGE],
    n: usize,
    gap: u32,
    pick: u16,
    filled: bool,
}

impl IconGrid {
    fn view(&self) -> impl fusuma::View<PageMsg> + '_ {
        let (pick, filled) = (self.pick, self.filled);
        wrap((each(
            &self.icons[..self.n],
            |i| *i as u32,
            move |i| {
                let b = button("")
                    .icon(*i)
                    .icon_filled(filled)
                    .on_press(PageMsg::IconPick(*i as u16));
                if *i as u16 == pick { b.primary() } else { b }
            },
        ),))
        .width(Length::Fill(1))
        .gap(self.gap)
    }
}

impl fusuma::ViewMarker for IconGrid {}

impl fusuma::View<PageMsg> for IconGrid {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, PageMsg, N, K>,
        parent: Option<fusuma::NodeId>,
    ) -> Result<fusuma::NodeId, fusuma::BuildError> {
        self.view().build(cx, parent)
    }

    fn rebuild<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, PageMsg, N, K>,
        node: fusuma::NodeId,
    ) {
        self.view().rebuild(cx, node);
    }
}

/// The Typography page: each role of the type scale on its own card.
pub fn typography<'a>(look: Look, _s: State<'a>) -> impl Children<PageMsg> + 'a {
    let plain = look.lite.then(|| {
        column((
            text("Inter Regular: the quick brown fox jumps over the lazy dog."),
            text("Romanian: ăâîșț ĂÂÎȘȚ, and more: éüñß €"),
            text("let x = 42; // JetBrains Mono, fixed width").code(),
        ))
        .gap(look.sm)
    });
    let cards = (!look.lite).then(|| {
        grid(
            look.columns.min(3),
            (
                boxed(look, "Title", text("Inter Bold: titles").title()),
                boxed(
                    look,
                    "Body",
                    paragraph("Inter Regular: the quick brown fox jumps over the lazy dog."),
                ),
                boxed(
                    look,
                    "Caption",
                    paragraph("The quiet text under things: hints, units and labels.").caption(),
                ),
                boxed(look, "Code", text("let x = 42; // mono").code()),
                boxed(
                    look,
                    "Many languages",
                    column((text("Romanian: ăâîșț ĂÂÎȘȚ"), text("More: éüñß € ŁĄĘ"))).gap(look.xs),
                ),
                boxed(
                    look,
                    "No font bundled",
                    paragraph("With none, text is the bitmap font.").caption(),
                ),
            ),
        )
        .width(Length::Fill(1))
        .gap(look.gutter)
    });
    (
        (!look.lite).then(|| text("Typography").title()),
        plain,
        cards,
    )
}

/// The Navigation page.
pub fn navigation<'a>(look: Look, s: State<'a>) -> impl Children<PageMsg> + 'a {
    let tab_of = move |i: usize, icon: Icon| {
        named(name_of(wid::TAB0, i), {
            let t = tab(TAB_NAMES[i], usize::from(s.tab) == i)
                .on_select(PageMsg::Tab(u8::try_from(i).unwrap_or(0)));
            // On a narrow screen the icons would take the room of the labels ("H...").
            if look.columns > 1 { t.icon(icon) } else { t }
        })
    };
    let menu_row = move |i: usize, icon: Icon| {
        named(
            name_of(wid::MENU_ITEM0, i),
            item(MENU_NAMES[i], false)
                .on_select(PageMsg::MenuChoice(u8::try_from(i).unwrap_or(0)))
                .icon(icon),
        )
    };
    let tabs = || {
        column((
            tab_bar((
                tab_of(0, Icon::House),
                tab_of(1, Icon::Search),
                tab_of(2, Icon::Settings),
            )),
            named(
                wid::TAB_LABEL,
                text_fmt(format_args!("{} tab", TAB_NAMES[usize::from(s.tab).min(2)])),
            ),
        ))
        .gap(look.sm)
        .align(CrossAlign::Stretch)
    };
    let menu_ = || {
        column((
            row((named(
                wid::MENU_BUTTON,
                button("Menu")
                    .on_press(PageMsg::MenuOpen)
                    .icon(Icon::EllipsisVertical),
            ),))
            .gap(look.md),
            named(
                wid::MENU,
                menu(
                    s.menu_open,
                    wid::MENU_BUTTON,
                    (
                        menu_row(0, Icon::Share2),
                        menu_row(1, Icon::Pencil),
                        menu_row(2, Icon::Trash2),
                    ),
                )
                .padding(look.xs)
                .gap(look.xs)
                .align(CrossAlign::Stretch)
                .on_dismiss(PageMsg::MenuDismiss),
            ),
        ))
    };
    let swipe = || {
        named(
            wid::CARD,
            gestures(
                row((named(
                    wid::CARD_LABEL,
                    match s.swiped {
                        Some(d) => text_fmt(format_args!("Swiped {d:?} ({})", s.swipes)),
                        None => text_fmt(format_args!("Swipe or hold this card ({})", s.swipes)),
                    },
                ),))
                .padding(look.md)
                .background(fusuma::Surface::Raised)
                .round(fusuma::Round::Medium),
            )
            .on_long_press(PageMsg::Held)
            .on_swipe(Swipe::Horizontal, PageMsg::Swiped),
        )
    };
    let plain = look
        .lite
        .then(|| column((tabs(), menu_(), swipe())).gap(look.sm));
    let cards = (!look.lite).then(|| {
        // The tabs get the whole width: three tabs with an icon and a name need more than half a card.
        column((
            grid(
                look.columns.min(2),
                (
                    boxed(look, "Menu", menu_()),
                    boxed_wide(look, "Gestures", swipe()),
                ),
            )
            .width(Length::Fill(1))
            .gap(look.gutter),
            boxed_wide(look, "Tabs", tabs()),
        ))
        .width(Length::Fill(1))
        .gap(look.gutter)
        .align(CrossAlign::Stretch)
    });
    (
        (!look.lite).then(|| text("Navigation").title()),
        plain,
        cards,
        named(wid::TOAST, toast()),
    )
}

/// The Reading page.
pub fn reading<'a>(look: Look, _: State<'a>) -> impl Children<PageMsg> + 'a {
    (
        (!look.lite).then(|| text("Reading").title()),
        named(
            wid::READING,
            scroll((named(wid::READING_TEXT, paragraph(READING)),))
                .height(Length::Fixed(look.reading_h))
                .align(CrossAlign::Stretch),
        ),
    )
}

/// A row of icons, a key each (the icon's own index).
#[derive(Clone, Copy, Debug)]
struct IconRow([Icon; 8], u32, bool);

impl fusuma::ViewMarker for IconRow {}

impl fusuma::View<PageMsg> for IconRow {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, PageMsg, N, K>,
        parent: Option<fusuma::NodeId>,
    ) -> Result<fusuma::NodeId, fusuma::BuildError> {
        let filled = self.2;
        row((each(&self.0, |i| *i as u32, |i| icon(*i).filled(filled)),))
            .gap(self.1)
            .build(cx, parent)
    }

    fn rebuild<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, PageMsg, N, K>,
        node: fusuma::NodeId,
    ) {
        let filled = self.2;
        row((each(&self.0, |i| *i as u32, |i| icon(*i).filled(filled)),))
            .gap(self.1)
            .rebuild(cx, node);
    }
}

/// The Motion page: every easing and spring drawn as a graph with a dot that runs along it, so they can be compared.
pub fn motion<'a>(look: Look, _s: State<'a>) -> impl Children<PageMsg> + 'a {
    use crate::motion::{COUNT, MotionBox, name};
    static MOTION: MotionBox = MotionBox;
    const INDEX: [u8; COUNT] = {
        let mut a = [0; COUNT];
        let mut i = 0;
        while i < COUNT {
            a[i] = i as u8;
            i += 1;
        }
        a
    };
    (
        (!look.lite).then(|| text("Motion").title()),
        (!look.micro).then(|| {
            paragraph("The same run of 1.6 s with each curve: the graph is value over time, the track below is the value as a position.")
                .caption()
        }),
        wrap((each(
            &INDEX[..],
            |i| u32::from(*i),
            move |i| {
                column((
                    widget::<MotionBox, PageMsg>(&MOTION, *i)
                        .width(Length::Fill(1))
                        .height(Length::Fixed(if look.micro { 64 } else { 120 })), // px: motion illustration height
                    text(name(usize::from(*i))).caption(),
                ))
                .width(Length::Fixed(if look.compact { 150 } else { 220 })) // px: motion illustration width
                .gap(look.xs)
            },
        ),))
        .gap(look.sm),
    )
}
