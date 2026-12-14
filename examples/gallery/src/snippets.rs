//! The usage shown under the gallery's pages ("Code for this page").
//!
//! Every function below is real code, built into a tree by a test: when the API changes this file stops building or its test
//! fails, so an example cannot be out of date. What a page shows is the body of the function between
//! `// snippet: <page> / <part>` and `// end snippet`; the line `// uses: a, b` names the items of
//! `crates/fusuma/src/reactive` whose source goes with it (`build.rs` reads this file and writes the text the gallery shows).
//! The page is a page of `Page::ALL` by its name, the part one of its `Page::parts` (none for a page that has none).
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    // `Msg` carries an `InputText`, as an app's does; it grows with the workspace's features.
    clippy::large_enum_variant,
    reason = "the functions are shown as text, and built by the tests"
)]

use fusuma::*;

/// What the examples send.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Msg {
    Save,
    Cancel,
    Delete,
    Toggled(bool),
    Chose(usize),
    Moved(u16),
    Typed(InputText),
    Page(u32),
    Rate(u8),
    Pair(u16, u16),
    Step(TimePart, i32),
    Swiped(SwipeDir),
    Drop,
}

// snippet: Foundations / Colour
// uses: card, section
fn colour() -> impl View<Msg> {
    // A swatch: a box filled with one of the theme's colours, so it follows the design and the mode.
    let swatch = |name, fill| {
        column((
            row(())
                .background(fill)
                .round(Round::Small)
                .width(Length::Fixed(44))
                .height(Length::Fixed(44)),
            text(name).caption(),
        ))
        .gap(4)
        .align(CrossAlign::Center)
    };
    card((
        section("Colour"),
        wrap((
            swatch("Page", Surface::Background),
            swatch("Card", Surface::Surface),
            swatch("Raised", Surface::Raised),
            swatch("Border", Surface::Border),
            swatch("Primary", Surface::Primary),
            swatch("Danger", Surface::Tone(Tone::Danger)),
        ))
        .gap(12),
    ))
}
// end snippet

// snippet: Foundations / Corners
fn corners() -> impl View<Msg> {
    // `Round` names a step of the design's radii: a square design makes them all small, a soft one makes them large.
    row((
        row(())
            .background(Surface::Border)
            .round(Round::None)
            .width(Length::Fixed(44))
            .height(Length::Fixed(44)),
        row(())
            .background(Surface::Border)
            .round(Round::Small)
            .width(Length::Fixed(44))
            .height(Length::Fixed(44)),
        row(())
            .background(Surface::Border)
            .round(Round::Medium)
            .width(Length::Fixed(44))
            .height(Length::Fixed(44)),
        row(())
            .background(Surface::Border)
            .round(Round::Large)
            .width(Length::Fixed(44))
            .height(Length::Fixed(44)),
        row(())
            .background(Surface::Border)
            .round(Round::Full)
            .width(Length::Fixed(44))
            .height(Length::Fixed(44)),
    ))
    .gap(12)
}
// end snippet

// snippet: Foundations / Spacing
fn spacing() -> impl View<Msg> {
    // The theme's four steps. Take them from it, not from numbers, so a denser design closes up everything at once.
    let sp = Theme::FUSUMA.spacing;
    column((text("A heading"), text("Its lines are sm apart").caption()))
        .padding(sp.md)
        .gap(sp.sm)
}
// end snippet

// snippet: Foundations / Screen edges
fn screen_edges() -> impl View<Msg> {
    // What the host says is covered (the status bar, a notch) is kept clear of; the app can ask for the whole screen.
    column((
        radio("As the host says", true).on_select(Msg::Chose(0)),
        radio("Whole screen", false).on_select(Msg::Chose(1)),
        radio("Top and bottom only", false).on_select(Msg::Chose(2)),
    ))
}
// end snippet

// snippet: Foundations / Type
fn type_scale() -> impl View<Msg> {
    column((
        text("Title").title(),
        text("Body: the quick brown fox"),
        text("Caption: the quiet text under things").caption(),
        text("Code: let x = 42;").code(),
    ))
    .gap(4)
}
// end snippet

// snippet: Foundations / Icons
fn icons() -> impl View<Msg> {
    // Lucide's icons, linked only when asked for (the `icons` feature): one colour, any size, outline or filled.
    row((
        icon(Icon::House),
        icon(Icon::Settings).filled(true),
        button("Save").icon(Icon::Save).on_press(Msg::Save),
    ))
    .gap(12)
    .align(CrossAlign::Center)
}
// end snippet

// snippet: Typography / Title
fn title() -> impl View<Msg> {
    // Inter Bold: a page's title.
    text("Inter Bold: titles").title()
}
// end snippet

// snippet: Typography / Body
// uses: paragraph
fn body() -> impl View<Msg> {
    // Text on one line is `text`; `paragraph` wraps at the width its parent gives it and breaks a word that is too long.
    column((
        text("A line of text"),
        paragraph("Inter Regular: the quick brown fox jumps over the lazy dog."),
    ))
    .gap(8)
}
// end snippet

// snippet: Typography / Caption
fn caption() -> impl View<Msg> {
    // The quiet text under things: hints, units and labels. `paragraph(..).caption()` wraps; `text(..).caption()` is one line.
    paragraph("The quiet text under things: hints, units and labels.").caption()
}
// end snippet

// snippet: Typography / Code
// uses: code_block, code_view
fn code() -> impl View<Msg> {
    // The mono font. `code_block` is one line; `code_view` is lines of code that live for ever (a constant).
    column((
        text("let x = 42; // mono").code(),
        code_block("let x = 42;"),
        code_view("fn main() {\n    run();\n}"),
    ))
    .gap(8)
}
// end snippet

// snippet: Icons
// uses: icon, IconView
fn icon_search() -> impl View<Msg> {
    // `Icon::ALL` is every Lucide icon: filter it by name for a search box, and show a page of it at a time.
    let query = "arrow";
    let found = Icon::ALL.iter().filter(|i| i.name().contains(query));
    column((
        row((
            icon(Icon::Search),
            text_field(query)
                .placeholder("Search")
                .on_input(|t| Msg::Typed(InputText::new(t))),
        ))
        .gap(8),
        text_fmt(format_args!(
            "{} of {} icons",
            found.count(),
            Icon::ALL.len()
        ))
        .caption(),
        icon(Icon::ArrowRight).filled(false),
        pagination(1, 12, Msg::Page),
    ))
    .gap(8)
}
// end snippet

// snippet: Shape / Corners
fn shape_corners() -> impl View<Msg> {
    // Every box takes its corners from the design (Cyberdeck cuts two of them, Fusuma rounds all four). Choose a step with
    // `Round`, or a number of pixels with `round_px`.
    column((
        segmented(&["Design", "Round", "Cut", "Scoop", "Square"], 0, |i| {
            Msg::Chose(i)
        }),
        segmented(&["All", "Diagonal", "Top", "One"], 0, Msg::Chose),
    ))
    .gap(8)
}
// end snippet

// snippet: Shape / Sizes
fn shape_sizes() -> impl View<Msg> {
    let step = |name, round| {
        column((
            row(())
                .background(Surface::Border)
                .round(round)
                .width(Length::Fixed(44))
                .height(Length::Fixed(44)),
            text(name).caption(),
        ))
        .gap(4)
        .align(CrossAlign::Center)
    };
    wrap((
        step("None", Round::None),
        step("Small", Round::Small),
        step("Medium", Round::Medium),
        step("Large", Round::Large),
        step("Full", Round::Full),
    ))
    .gap(12)
}
// end snippet

// snippet: Shape / On widgets
fn shape_on_widgets() -> impl View<Msg> {
    // A button, a checkbox and a slider all draw their box with the design's corners: nothing to set on them.
    column((
        row((
            button("Primary").primary().on_press(Msg::Save),
            button("Secondary").on_press(Msg::Cancel),
            button("Disabled").primary().enabled(false),
        ))
        .gap(8),
        checkbox("A checkbox", true).on_toggle(Msg::Toggled),
        slider(400).on_change(Msg::Moved),
    ))
    .gap(8)
}
// end snippet

// snippet: Elevation / Style
// uses: elevated
fn elevation_style() -> impl View<Msg> {
    // The app says how high a box sits; the theme says how that looks (sheets, a blur, or nothing).
    row((
        elevated(
            Elevation::Flat,
            (text("Flat"), text("on the page").caption()),
        )
        .padding(12),
        elevated(
            Elevation::Raised,
            (text("Raised"), text("a card").caption()),
        )
        .padding(12),
        elevated(
            Elevation::Lifted,
            (text("Lifted"), text("a menu").caption()),
        )
        .padding(12),
    ))
    .gap(16)
}
// end snippet

// snippet: Elevation / On components
// uses: card
fn elevation_on_components() -> impl View<Msg> {
    column((
        elevated(
            Elevation::Raised,
            (
                text("A card").title(),
                text("Raised: it sits just above the page.").caption(),
                divider(),
                row((text("Status"), spacer(), tag(Tone::Success, "ok"))).align(CrossAlign::Center),
            ),
        )
        .gap(8),
        elevated(
            Elevation::Lifted,
            (
                text("A menu or a dialog").title(),
                text("Lifted: the highest it gets.").caption(),
            ),
        )
        .gap(8),
    ))
    .gap(16)
}
// end snippet

// snippet: Effects / Gradients
// uses: card
fn gradients() -> impl View<Msg> {
    // From the theme's colours: a `Surface::Gradient` fades down the box and follows the design and the mode.
    row((
        column((text("Sheen"),))
            .width(Length::Fill(1))
            .height(Length::Fixed(64))
            .padding(8)
            .round(Round::Medium)
            .background(Surface::Gradient(Fade::Sheen)),
        column((text("Primary"),))
            .width(Length::Fill(1))
            .height(Length::Fixed(64))
            .padding(8)
            .round(Round::Medium)
            .background(Surface::Gradient(Fade::Primary)),
        column((text("Danger"),))
            .width(Length::Fill(1))
            .height(Length::Fixed(64))
            .padding(8)
            .round(Round::Medium)
            .background(Surface::Gradient(Fade::Tone(Tone::Danger))),
    ))
    .gap(8)
}
// end snippet

// snippet: Effects / Strokes
fn strokes() -> impl View<Msg> {
    // A custom widget draws on a `Canvas`: `stroke_path` is solid, `stroke_path_dashed` takes a `Dash` (on, off, and a phase to
    // march it). Lengths are along the path; each dash is a stroke width longer than `on` for its round ends.
    use fusuma::render::{Color, Dash, PathCmd, Point, Size};

    struct Wave;
    impl Widget for Wave {
        type Props = ();
        type State = ();

        fn measure(&self, _: &MeasureCx<'_>, (): &(), (): &()) -> Size {
            Size::new(120, 64)
        }

        fn paint(&self, cx: &PaintCx<'_, (), ()>, canvas: &mut dyn Canvas) {
            let ink = Color::rgb(120, 220, 170);
            let curve = [
                PathCmd::MoveTo(Point::new(4, 32)),
                PathCmd::CubicTo(Point::new(44, -8), Point::new(80, 72), Point::new(116, 32)),
            ];
            canvas.stroke_path(&curve, 3, ink);
            canvas.stroke_path_dashed(&curve, 3, Dash::new(8, 5), ink);
            canvas.stroke_path_dashed(&curve, 3, Dash::new(3, 7).from(4), ink);
        }
    }
    static WAVE: Wave = Wave;
    widget::<Wave, Msg>(&WAVE, ())
}
// end snippet

// snippet: Effects / Frosted glass
fn frosted_glass() -> impl View<Msg> {
    // `Surface::Frost` blurs what is behind the box and lays the card colour over it. A box that is pinned lies over its
    // siblings instead of beside them, so the colours under it are the page behind the glass.
    row((
        column(())
            .width(Length::Fill(1))
            .height(Length::Fixed(150))
            .background(Surface::Primary),
        column(())
            .width(Length::Fill(1))
            .height(Length::Fixed(150))
            .background(Surface::Tone(Tone::Info)),
        column((text("Frost").title(), text("blurred").caption()))
            .width(Length::Fixed(250))
            .height(Length::Fixed(88))
            .padding(8)
            .round(Round::Medium)
            .background(Surface::Frost)
            .pin(Pin::TopLeft, 40, 14),
    ))
}
// end snippet

// snippet: Effects / Light that moves
fn light_that_moves() -> impl View<Msg> {
    // Effects that redraw every frame cost power: keep them behind a switch, as the gallery does.
    column((
        switch("Live effects", true).on_toggle(Msg::Toggled),
        effect(FxSpec::shimmer().direction(Sweep::Right).period(1500))
            .width(Length::Fill(1))
            .height(Length::Fixed(104)),
        effect(FxSpec::aurora())
            .width(Length::Fill(1))
            .height(Length::Fixed(104)),
        loading(Length::Fixed(200), 28),
    ))
    .gap(8)
}
// end snippet

// snippet: Motion
fn motion() -> impl View<Msg> {
    use fusuma::anim::{Easing, Fx, Spring, SpringConfig};

    // Easings are functions of time from 0 to 1; a spring is stepped with the frame time and settles on its target.
    let eased = Easing::CubicOut.apply(Fx::from_ratio(400, 1600));
    let mut spring = Spring::new(
        SpringConfig::from_response(500, Fx::from_ratio(50, 100)),
        Fx::ZERO,
    );
    spring.set_target(Fx::ONE);
    spring.step(16);
    column((
        text_fmt(format_args!("ease {:?}", eased.round())),
        text_fmt(format_args!("spring {:?}", spring.position().round())),
    ))
}
// end snippet

// snippet: Buttons
// uses: button, split_button, chip
fn buttons() -> impl View<Msg> {
    column((
        row((
            button("Click me").primary().on_press(Msg::Save),
            button("Delete...").on_press(Msg::Delete),
            button("Tonal").tonal().on_press(Msg::Save),
            button("Ghost").ghost().on_press(Msg::Save),
            button("Remove").danger().on_press(Msg::Delete),
            button("Disabled").primary().enabled(false),
        ))
        .gap(8),
        // With an icon before the label; with no label it is an icon button.
        row((
            button("Save")
                .primary()
                .icon(Icon::Save)
                .on_press(Msg::Save),
            button("")
                .ghost()
                .icon(Icon::Settings)
                .on_press(Msg::Cancel),
            button("")
                .ghost()
                .icon(Icon::Heart)
                .icon_filled(true)
                .on_press(Msg::Cancel),
        ))
        .gap(8),
        // A group: a split button, chips (one is chosen) and a Cancel and Apply pair.
        split_button("Send", Msg::Save, Msg::Cancel),
        row((
            chip("Design", true).on_press(Msg::Save),
            chip("Code", false).on_press(Msg::Save),
        ))
        .gap(8),
        row((
            button("Cancel").on_press(Msg::Cancel),
            button("Apply").primary().on_press(Msg::Save),
        ))
        .gap(8),
    ))
    .gap(12)
}
// end snippet

// snippet: Selection
// uses: checkbox, radio
fn selection() -> impl View<Msg> {
    column((
        checkbox("Notifications", true).on_toggle(Msg::Toggled),
        checkbox("Location", false).on_toggle(Msg::Toggled),
        checkbox("Analytics", false).enabled(false),
        radio("Small", true).on_select(Msg::Chose(0)),
        radio("Medium", false).on_select(Msg::Chose(1)),
        radio("Large", false).on_select(Msg::Chose(2)),
    ))
    .gap(8)
}
// end snippet

// snippet: List
// uses: each, item
fn list() -> impl View<Msg> {
    // `each` makes a row for every item of a slice and keeps it by its key, so a row that moves keeps its state.
    static ROWS: [(u32, &str); 4] = [(0, "Inbox"), (1, "Sent"), (2, "Drafts"), (3, "Trash")];
    let chosen = 1;
    scroll((each(
        &ROWS,
        |r| r.0,
        move |r| item(r.1, chosen == r.0 as usize).on_select(Msg::Chose(r.0 as usize)),
    ),))
    .height(Length::Fixed(260))
    .gap(2)
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Progress
// uses: progress, segments, gauge, spinner
fn progress_demo() -> impl View<Msg> {
    // A value is in thousandths, 0 to 1000.
    let value = 640;
    column((
        progress(value),
        progress(value).tall(40),
        segments(value).count(10),
        row((gauge(value, "64").size(72), spinner().size(32)))
            .gap(16)
            .align(CrossAlign::Center),
    ))
    .gap(12)
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Controls
fn controls() -> impl View<Msg> {
    // A switch acts at once; a checkbox waits for a Save. A control that cannot be used keeps its place, dimmed.
    column((
        switch("Wi-Fi", true).on_toggle(Msg::Toggled),
        slider(500).on_change(Msg::Moved),
        checkbox("Analytics", true).enabled(false),
        button("Delete").enabled(false),
    ))
    .gap(8)
}
// end snippet

// snippet: Text
// uses: text_field, form_field
fn text_input() -> impl View<Msg> {
    let typed = "Ada";
    column((
        text_field(typed)
            .on_input(|t| Msg::Typed(InputText::new(t)))
            .on_submit(Msg::Save),
        text_fmt(format_args!("You typed: {typed}")),
        form_field(
            "Display name",
            text_field(typed)
                .placeholder("Your name")
                .on_input(|t| Msg::Typed(InputText::new(t))),
            "Shown on your profile.",
            if typed.is_empty() {
                "A name is required."
            } else {
                ""
            },
        ),
    ))
    .gap(8)
}
// end snippet

// snippet: Navigation
// uses: tab_bar, menu
fn navigation() -> impl View<Msg> {
    // `named` gives a view an id, so a menu can open from the button it names.
    const BUTTON: Id = Id(1);
    column((
        tab_bar((
            tab("Home", true).icon(Icon::House).on_select(Msg::Chose(0)),
            tab("Search", false)
                .icon(Icon::Search)
                .on_select(Msg::Chose(1)),
            tab("Settings", false)
                .icon(Icon::Settings)
                .on_select(Msg::Chose(2)),
        )),
        named(
            BUTTON,
            button("Menu")
                .icon(Icon::EllipsisVertical)
                .on_press(Msg::Save),
        ),
        menu(
            true,
            BUTTON,
            (
                item("Share", false)
                    .icon(Icon::Share2)
                    .on_select(Msg::Chose(0)),
                item("Rename", false)
                    .icon(Icon::Pencil)
                    .on_select(Msg::Chose(1)),
                item("Delete", false)
                    .icon(Icon::Trash2)
                    .on_select(Msg::Delete),
            ),
        )
        .padding(2)
        .on_dismiss(Msg::Cancel),
        // A card that hears a swipe and a long press.
        gestures(
            row((text("Swipe or hold this card"),))
                .padding(12)
                .background(Surface::Raised)
                .round(Round::Medium),
        )
        .on_long_press(Msg::Save)
        .on_swipe(Swipe::Horizontal, Msg::Swiped),
        toast(),
    ))
    .gap(8)
}
// end snippet

// snippet: Reading
fn reading() -> impl View<Msg> {
    // A paragraph wraps at the width it is given; inside a `scroll` a long text scrolls.
    scroll((paragraph("A long text goes here. It wraps at the width of its parent and scrolls when it is taller than the box."),))
        .height(Length::Fixed(120))
        .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Components / Who and what
// uses: tag, icon_badge, avatar_group, stat_card, key_value
fn who_and_what() -> impl View<Msg> {
    column((
        row((
            tag(Tone::Success, "Online"),
            tag(Tone::Warning, "Away"),
            tag(Tone::Danger, "Busy"),
        ))
        .gap(8),
        row((
            icon_badge(Icon::Bell, 3),
            avatar_group(&["Ada", "Bo", "Cy", "Di", "Ed"], 32, 3),
        ))
        .gap(12),
        stat_card("Revenue", "$12.4k", "+8%", Tone::Success),
        key_value("Plan", "Team"),
    ))
    .gap(8)
}
// end snippet

// snippet: Components / Messages
// uses: alert, banner, snackbar, dismissible_alert
fn messages() -> impl View<Msg> {
    column((
        alert(Tone::Info, "Heads up", "A new version is ready."),
        alert(Tone::Danger, "Failed", "The file could not be saved."),
        banner(Tone::Warning, "You are offline"),
        dismissible_alert(
            Tone::Success,
            "Saved",
            "All changes are stored.",
            Msg::Cancel,
        ),
        snackbar("Message sent", "Undo", Msg::Cancel),
    ))
    .gap(8)
}
// end snippet

// snippet: Components / Choose
// uses: segmented, chip, chip_group
fn choose() -> impl View<Msg> {
    column((
        segmented(&["Day", "Week", "Month"], 1, Msg::Chose),
        row((
            chip("Design", true).on_press(Msg::Save),
            chip("Code", false).on_press(Msg::Save),
        ))
        .gap(8),
        chip_group(&["One", "Two", "Three"], 0b101, Msg::Chose),
    ))
    .gap(8)
}
// end snippet

// snippet: Components / Where you are
// uses: breadcrumbs, pagination, steps
fn where_you_are() -> impl View<Msg> {
    column((
        breadcrumbs(&["Home", "Library", "Data"], Msg::Chose),
        pagination(3, 12, Msg::Page),
        steps(&["Cart", "Address", "Pay"], 1),
    ))
    .gap(12)
}
// end snippet

// snippet: Data / Charts
// uses: line_chart, bar_chart, area_chart
fn data_charts() -> impl View<Msg> {
    // Charts take a slice of values; a theme colours them.
    let values = [3, 7, 4, 9, 6, 11, 8];
    row((
        line_chart(&values).fill(120),
        bar_chart(&values).range(&values, 0, 12).fill(120),
        area_chart(&values).fill(120),
    ))
    .gap(8)
}
// end snippet

// snippet: Data / Table
// uses: table
fn data_table() -> impl View<Msg> {
    table(
        &["Name", "Role"],
        &[
            &["Ada", "Engineer"],
            &["Bo", "Designer"],
            &["Cy", "Manager"],
        ],
    )
}
// end snippet

// snippet: Data / Timeline
// uses: timeline
fn data_timeline() -> impl View<Msg> {
    timeline(
        &[
            ("09:00", "Stand-up"),
            ("11:30", "Review"),
            ("15:00", "Release"),
        ],
        1,
    )
}
// end snippet

// snippet: Data / More
// uses: rating, carousel, page_dots, kbd, spinner
fn data_more() -> impl View<Msg> {
    column((
        rating(3, Msg::Rate),
        carousel(1, 3, Msg::Chose, text("Slide 2")),
        page_dots(3, 1),
        row((kbd("Ctrl"), kbd("K"))).gap(4),
        spinner(),
    ))
    .gap(8)
}
// end snippet

// snippet: Images / Fit
// uses: image
fn image_fit() -> impl View<Msg> {
    // Pixels (RGBA, 4 bytes each) are drawn into the box as `Fit` says: contain, cover, fill or none.
    static PIXELS: [u8; 16] = [
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    row((
        image(2, 2, &PIXELS).fit(Fit::Contain).boxed(56, 56),
        image(2, 2, &PIXELS).fit(Fit::Cover).boxed(56, 56),
        image(2, 2, &PIXELS).fit(Fit::Fill).boxed(56, 56),
    ))
    .gap(8)
}
// end snippet

// snippet: Images / Anchor (the part that shows)
// uses: image
fn image_anchor() -> impl View<Msg> {
    // With `Cover` part of the picture is cut off: `Anchor` says which part stays.
    static PIXELS: [u8; 16] = [
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    row((
        image(2, 2, &PIXELS)
            .fit(Fit::Cover)
            .anchor(Anchor::TOP_LEFT)
            .boxed(56, 28),
        image(2, 2, &PIXELS)
            .fit(Fit::Cover)
            .anchor(Anchor::CENTER)
            .boxed(56, 28),
        image(2, 2, &PIXELS)
            .fit(Fit::Cover)
            .anchor(Anchor::BOTTOM_RIGHT)
            .boxed(56, 28),
    ))
    .gap(8)
}
// end snippet

// snippet: Pickers / Select
// uses: select
fn pick_select() -> impl View<Msg> {
    select(
        &["Small", "Medium", "Large"],
        Some(1),
        false,
        Msg::Save,
        Msg::Chose,
        Msg::Cancel,
    )
    .placeholder("Size")
}
// end snippet

// snippet: Pickers / Tree
// uses: tree_item
fn pick_tree() -> impl View<Msg> {
    column((
        tree_item("src", 0, Some(true), false, Msg::Save, Msg::Chose(0)),
        tree_item("lib.rs", 1, None, true, Msg::Save, Msg::Chose(1)),
        tree_item("main.rs", 1, None, false, Msg::Save, Msg::Chose(2)),
    ))
}
// end snippet

// snippet: Pickers / Accordion
// uses: accordion
fn pick_accordion() -> impl View<Msg> {
    accordion("More", true, Msg::Save, (text("Hidden until opened"),))
}
// end snippet

// snippet: Pickers / Split view
// uses: split_view, splitter
fn pick_split() -> impl View<Msg> {
    column((split_view(
        500,
        Msg::Moved,
        (text("Left").caption(),),
        (text("Right").caption(),),
    ),))
    .height(Length::Fixed(60))
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Pickers / Tags
// uses: tag_field
fn pick_tags() -> impl View<Msg> {
    tag_field(
        &["rust", "ui"],
        "",
        |t| Msg::Typed(InputText::new(t)),
        Msg::Save,
        |t| Msg::Typed(InputText::new(t)),
    )
}
// end snippet

// snippet: Pickers / One-time code
// uses: otp_input
fn pick_otp() -> impl View<Msg> {
    otp_input("12", 4, |t| Msg::Typed(InputText::new(t)))
}
// end snippet

// snippet: Pickers / Range
// uses: range_slider, range_ordered
fn pick_range() -> impl View<Msg> {
    // The two handles may cross: `range_ordered` puts the low one first.
    let (low, high) = range_ordered(700, 200);
    column((
        range_slider(low, high, Msg::Moved, Msg::Moved),
        text_fmt(format_args!("{}% to {}%", low / 10, high / 10)).caption(),
    ))
    .gap(4)
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Pickers / Drop zone
// uses: file_drop
fn pick_drop() -> impl View<Msg> {
    file_drop("Drop files here", Msg::Drop)
}
// end snippet

// snippet: Pickers / Overlays
// uses: command_palette
fn pick_overlays() -> impl View<Msg> {
    // A command palette, a side sheet and a navigation drawer are opened by a message and drawn over the page.
    wrap((
        button("Command palette").on_press(Msg::Save),
        button("Side sheet").on_press(Msg::Save),
        button("Navigation drawer").on_press(Msg::Save),
    ))
    .gap(8)
}
// end snippet

// snippet: Pickers / Markdown
// uses: markdown
fn pick_markdown() -> impl View<Msg> {
    markdown(
        "### Markdown\nHeadings, **lists** and code:\n- one thing\n- another\n```\nlet x = 42;\n```",
    )
}
// end snippet

// snippet: Interaction / Combobox: a field that suggests
// uses: combobox
fn combobox_demo() -> impl View<Msg> {
    // The app filters its own list as the text changes and hands the matches back.
    let typed = "Po";
    static CITIES: [&str; 2] = ["Porto", "Poznan"];
    combobox(
        typed,
        "A city",
        |t| Msg::Typed(InputText::new(t)),
        &CITIES,
        Msg::Chose,
    )
}
// end snippet

// snippet: Interaction / Draggable and drop target: move a task
// uses: draggable, drop_target
fn drag_and_drop() -> impl View<Msg> {
    // A lane is a drop target; a task in it is draggable. The messages say which task is carried and where it landed.
    let lane = |name: &'static str, has_task: bool| {
        drop_target(
            column((
                text(name).caption(),
                show(
                    has_task,
                    draggable(button("Write docs"), Msg::Chose(0)).on_cancel(Msg::Cancel),
                ),
            ))
            .gap(8)
            .width(Length::Fill(1))
            .height(Length::Fixed(120))
            .padding(8)
            .background(Surface::Raised),
            Msg::Drop,
        )
    };
    row((lane("To do", true), lane("Done", false)))
        .gap(8)
        .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Interaction / Tiling: panes with bars to drag
// uses: tiling
fn tiling_demo() -> impl View<Msg> {
    // `Tiles` holds the layout (a split tree of at most 8 panes); the app keeps it and resizes it from the message.
    static TILES: Tiles<8> = Tiles::new(1);
    column((tiling(&TILES, Msg::Pair, |pane| {
        card((text_fmt(format_args!("Pane {pane}")),))
            .padding(8)
            .width(Length::Fill(1))
            .height(Length::Fill(1))
    }),))
    .width(Length::Fill(1))
    .height(Length::Fixed(160))
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Interaction / Grid areas: a layout by name
// uses: grid_areas, area
fn grid_areas_demo() -> impl View<Msg> {
    // The layout is a picture: each word is a cell, and a word that repeats spans them.
    const PAGE: &str = "head head / nav main";
    grid_areas(
        PAGE,
        (
            area(PAGE, "head", (text("Header").title(),)),
            area(PAGE, "nav", (text("Menu"),)),
            area(
                PAGE,
                "main",
                (text("The rest of the page goes here.").caption(),),
            ),
        ),
    )
    .width(Length::Fill(1))
    .gap(8)
}
// end snippet

// snippet: Date and time / Date
// uses: calendar
fn date() -> impl View<Msg> {
    // The app keeps the year, month and day; the calendar sends the day picked or the months to move by.
    let (year, month, day) = (2026, 11, 14);
    calendar(
        year,
        month,
        Some(day),
        |d| Msg::Chose(usize::from(d)),
        |by| Msg::Step(TimePart::Hour, by),
    )
    .today(14)
}
// end snippet

// snippet: Date and time / Time
// uses: time_picker
fn time() -> impl View<Msg> {
    // Hours step by one, minutes by five: the message says which part and by how much.
    column((
        time_picker(9, 30, Msg::Step),
        text("Hours step by one, minutes by five.").caption(),
    ))
    .gap(12)
    .align(CrossAlign::Center)
}
// end snippet

// snippet: Patterns / Messages and cards
// uses: empty_state, skeleton, dismissible_alert, hover_card
fn pattern_messages() -> impl View<Msg> {
    const WHO: Id = Id(2);
    column((
        empty_state("No messages", "New ones will show up here."),
        // A placeholder where the content will load.
        column((
            skeleton(Length::Fixed(240), 14),
            skeleton(Length::Fixed(160), 14),
        ))
        .gap(8),
        dismissible_alert(Tone::Warning, "Low battery", "Plug in soon.", Msg::Cancel),
        // A card that shows when its anchor is hovered.
        row((
            named(WHO, button("Ada")),
            hover_card(
                WHO,
                (
                    text("Ada Lovelace"),
                    text("Wrote the first program.").caption(),
                ),
            ),
        ))
        .gap(8),
    ))
    .gap(12)
}
// end snippet

// snippet: Patterns / Rail and a row that scrolls
// uses: navigation_rail, scroll_x
fn pattern_rail() -> impl View<Msg> {
    column((
        navigation_rail(&["Home", "Search", "Settings"], 0b010, Msg::Chose),
        scroll_x((
            button("One"),
            button("Two"),
            button("Three"),
            button("Four"),
            button("Five"),
        ))
        .width(Length::Fixed(240)),
    ))
    .gap(8)
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Patterns / A split and aligned columns
// uses: split_view_vertical, grid_tracks
fn pattern_split() -> impl View<Msg> {
    column((
        styled(
            Style::new().height(Length::Fixed(120)),
            split_view_vertical(
                500,
                Msg::Moved,
                (text("Editor").caption(),),
                (text("Console").caption(),),
            ),
        ),
        // Two tracks: a label column of 80 px and one that takes the rest.
        grid_tracks(
            &[Track::fixed(80), Track::fill(1)],
            (
                text("Name").caption(),
                text("Grace Hopper"),
                text("Role").caption(),
                text("Analyst"),
            ),
        )
        .width(Length::Fill(1))
        .gap(8),
    ))
    .gap(12)
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Bars / Top bar and tools
// uses: top_bar, toolbar, toggle_group, button_group
fn bars_top() -> impl View<Msg> {
    column((
        top_bar("Garage", (button("Edit"),)),
        toolbar((toggle_group(&["Bold", "Italic"], 0b01, Msg::Chose),)),
        toolbar((button_group(&["Cut", "Copy", "Paste"], Msg::Chose),)),
    ))
    .gap(8)
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Bars / Fields
// uses: search_bar, form_field, key_value
fn bars_fields() -> impl View<Msg> {
    column((
        search_bar(Icon::Search, "", |_| Msg::Save, Msg::Cancel),
        form_field("Name", text_field("Ana Maria"), "As on the card", ""),
        key_value("Range", "412 km"),
    ))
    .gap(8)
    .align(CrossAlign::Stretch)
}
// end snippet

// snippet: Bars / Choose and act
// uses: chip_group, split_button, fab, icon_badge, avatar_group
fn bars_actions() -> impl View<Msg> {
    column((
        chip_group(&["Fast", "Free", "Open now"], 0b001, Msg::Chose),
        wrap((
            split_button("Charge", Msg::Save, Msg::Cancel),
            fab(Icon::Pencil, "Add").on_press(Msg::Save),
            icon_badge(Icon::Bell, 3),
        ))
        .gap(16)
        .align(CrossAlign::Center),
        avatar_group(&["Ada", "Bo", "Cy", "Di"], 32, 3),
    ))
    .gap(16)
}
// end snippet

// snippet: Bars / Bottom bar
// uses: navigation_bar
fn bars_bottom() -> impl View<Msg> {
    // Bits say which are chosen: 0b010 is the second.
    navigation_bar(&["Home", "Search", "Settings"], 0b010, Msg::Chose)
}
// end snippet

// snippet: Account
// uses: card, avatar, badge, stepper, stat_card
fn overview() -> impl View<Msg> {
    // An account screen made of the widgets of the other pages.
    column((
        card((
            row((
                avatar("AM", 44),
                column((text("Ana Maria"), text("Designer, Porto").caption())),
            ))
            .gap(12)
            .align(CrossAlign::Center),
            divider(),
            row((
                badge("Pro", true),
                badge("Team", false),
                badge("Online", false),
            ))
            .gap(8),
        ))
        .padding(12)
        .gap(8),
        card((
            section("Plan"),
            row((
                text("Seats"),
                stepper("3").on_dec(Msg::Cancel).on_inc(Msg::Save),
            ))
            .gap(12)
            .align(CrossAlign::Center),
            divider(),
            section("Storage"),
            progress(640),
            text("6.4 of 10 GB used").caption(),
        ))
        .padding(12)
        .gap(8),
        stat_card("Steps today", "8,412", "+12%", Tone::Success),
    ))
    .gap(12)
}
// end snippet

// snippet: Climate
// uses: tab_bar, elevated, item
fn climate() -> impl View<Msg> {
    column((
        tab_bar((
            tab("Overview", true),
            tab("Climate", false),
            tab("Settings", false),
        )),
        elevated(
            Elevation::Raised,
            (
                row((
                    text("TEMPERATURE").caption(),
                    spacer(),
                    text("KYOTO").caption(),
                ))
                .width(Length::Fill(1)),
                divider(),
                row((text("21.4°").title(), text("C").caption()))
                    .gap(2)
                    .align(CrossAlign::End),
                progress(590),
            ),
        )
        .gap(8),
        card((
            item("Living room", true).icon(Icon::DoorOpen),
            item("Garden", false),
            item("Entrance", false),
        ))
        .padding(2)
        .gap(2),
        row((
            tag(Tone::Success, "Online"),
            tag(Tone::Info, "Update"),
            tag(Tone::Warning, "Low battery"),
        ))
        .gap(8),
        row((button("Apply").primary(), button("Cancel"))).gap(8),
    ))
    .gap(8)
}
// end snippet

// snippet: Agent grid
// uses: tile, sprite, page_dots
fn agent_grid() -> impl View<Msg> {
    // Pixel art is rows of text: `o` is a pixel of the text colour and `.` is empty.
    const CRAB: &[&str] = &[
        "..o.....o..",
        "...o...o...",
        "..ooooooo..",
        ".oo.ooo.oo.",
        "ooooooooooo",
        "o.ooooooo.o",
        "o.o.....o.o",
        "...oo.oo...",
    ];
    column((
        wrap((
            tile(CRAB, "Agents Deck", "hungry", true, Length::Fixed(148)),
            tile(CRAB, "CMM server", "running", false, Length::Fixed(148)),
        ))
        .gap(8),
        page_dots(4, 0),
    ))
    .gap(8)
}
// end snippet

// snippet: Agent detail
// uses: elevated, sprite, segments, key_value
fn agent_detail() -> impl View<Msg> {
    const CRAB: &[&str] = &[
        "..o.....o..",
        "...o...o...",
        "..ooooooo..",
        ".oo.ooo.oo.",
        "ooooooooooo",
        "o.ooooooo.o",
        "o.o.....o.o",
        "...oo.oo...",
    ];
    elevated(
        Elevation::Raised,
        (
            row((
                sprite(CRAB),
                column((
                    text("Agents Deck 2").title(),
                    text("personal · hungry · 2m").caption(),
                ))
                .shrink(1),
                spacer(),
                tag(Tone::Warning, "hungry"),
            ))
            .gap(12)
            .align(CrossAlign::Center),
            divider(),
            row((text("context"), text("34%"))).gap(8),
            segments(340),
            divider(),
            wrap((
                key_value("tokens out", "1.4m"),
                key_value("cost", "$379.99"),
                key_value("turns", "189"),
            ))
            .width(Length::Fill(1))
            .gap(12),
            wrap((button("continue on work").primary(), button("stop")))
                .width(Length::Fill(1))
                .gap(8),
        ),
    )
    .padding(12)
    .gap(8)
    .align(CrossAlign::Stretch)
    .width(Length::Fill(1))
}
// end snippet

// snippet: Agent watch
// uses: elevated, segments
fn agent_watch() -> impl View<Msg> {
    // The same session for a small round screen: a maximum width and margins that centre it.
    elevated(
        Elevation::Raised,
        (
            row((text("CMM server"), tag(Tone::Success, "running 3m")))
                .gap(8)
                .align(CrossAlign::Center),
            text("doing now").caption(),
            row((text("context"), segments(340), text("34%")))
                .gap(8)
                .align(CrossAlign::Center),
            row((
                button("").icon(Icon::SquareTerminal),
                button("").icon(Icon::Pause),
            ))
            .gap(12),
        ),
    )
    .padding(8)
    .gap(2)
    .align(CrossAlign::Stretch)
    .width(Length::Fill(1))
    .max_size(200, 0)
    .margin_auto(true, false, true, false)
}
// end snippet

// snippet: Charts
// uses: ChartBox
fn charts() -> impl View<Msg> {
    use fusuma::charts::{Chart, ChartBox, Fixed, Kind, Series, Show};

    // A chart is data (series of numbers, labels, a unit) held in a static; a `ChartBox` draws the one a view asks for by its
    // number, and a tap on it picks a point.
    static SOLAR: [f32; 4] = [120.0, 260.0, 410.0, 330.0];
    static USE: [f32; 4] = [310.0, 260.0, 210.0, 225.0];
    static SERIES: [Series<'static>; 2] = [Series::new("Solar", &SOLAR), Series::new("Use", &USE)];
    static QUARTERS: [&str; 4] = ["Q1", "Q2", "Q3", "Q4"];
    static CHARTS: Fixed = Fixed(&[
        Chart::new(Kind::Area, &SERIES)
            .labels(&QUARTERS)
            .unit(" kWh")
            .smooth(true)
            .title("Solar and use"),
        Chart::new(Kind::Bars, &SERIES)
            .labels(&QUARTERS)
            .title("The same as bars"),
    ]);
    static BOX: ChartBox = ChartBox::new(&CHARTS);

    column((
        widget::<ChartBox, Msg>(&BOX, Show::of(0))
            .width(Length::Fill(1))
            .height(Length::Fixed(220)),
        widget::<ChartBox, Msg>(&BOX, Show::of(1))
            .width(Length::Fill(1))
            .height(Length::Fixed(220)),
    ))
    .gap(8)
}
// end snippet

// snippet: Vector
// uses: LottieBox, SvgBox
fn vector() -> impl View<Msg> {
    use fusuma::{LottieBox, Play, SvgBox};

    // Both are kept in a `static` and read the first time they are drawn. A Lottie plays with the frame clock; an SVG that
    // paints with `currentColor` takes the colour of the text.
    static DOT: LottieBox = LottieBox::new(
        r#"{"fr":30,"ip":0,"op":45,"w":100,"h":100,"layers":[
  {"ty":4,"ind":1,"ip":0,"op":45,"ks":{"p":{"a":1,"k":[{"t":0,"s":[50,20]},{"t":22,"s":[50,80]},{"t":45,"s":[50,20]}]}},
   "shapes":[{"ty":"el","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[24,24]}},
              {"ty":"fl","c":{"a":0,"k":[0.35,0.8,0.5,1]},"o":{"a":0,"k":100}}]}]}"#,
    );
    static STAR: SvgBox = SvgBox::new(
        r#"<svg viewBox="0 0 24 24"><path d="M12 2 L15 9 L22 9.5 L16.5 14 L18.5 21 L12 17 L5.5 21 L7.5 14 L2 9.5 L9 9 Z" fill="currentColor"/></svg>"#,
    );
    wrap((
        widget(&DOT, Play::looping())
            .width(Length::Fixed(96))
            .height(Length::Fixed(96)),
        widget(&STAR, ())
            .width(Length::Fixed(32))
            .height(Length::Fixed(32)),
    ))
    .gap(16)
    .align(CrossAlign::Center)
}
// end snippet

// snippet: Long list
// uses: virtual_rows
fn long_list() -> impl View<Msg> {
    // 2 000 rows, a pool of a few in the tree: `virtual_rows` rebuilds a pool row for whichever index scrolls into view.
    virtual_rows(2000, 40, 8, |i| {
        row((
            text_fmt(format_args!("ACME {i}")),
            spacer(),
            button("Pick").on_press(Msg::Chose(i)),
        ))
        .gap(8)
        .width(Length::Fill(1))
        .align(CrossAlign::Center)
    })
    .height(Length::Fixed(260))
}
// end snippet

#[cfg(test)]
fn check<V: View<Msg>>(view: &V) {
    let mut tree = Tree::<512>::new();
    let mut host = Host::<Msg, 128>::new();
    let root = tree.column(None, Style::new()).expect("a root");
    host.sync(&mut tree, Some(root), view)
        .expect("the snippet builds");
    assert!(tree.len() > 1, "the snippet built nothing");
}

#[cfg(test)]
include!(concat!(env!("OUT_DIR"), "/snippet_tests.rs"));
