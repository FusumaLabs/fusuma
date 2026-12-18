#![no_main]
//! Random operations on a retained tree never panic and never break its links: adding under stale or
//! wrong parents, removing, changing text and style, disabling, pointer events in any order,
//! layout in absurd bounds, animation and painting.

use fusuma_render::{Along, Anchor, Fit, Point, Rect, Renderer};
use sumie::{Embedded, Frame};
use fusuma_ui::{
    Align, BuildError, ButtonVariant, ChartStyle, CrossAlign, Cue, SnapAlign, Intrinsic, Justify, Key, Length,
    NodeId, Pin, Pointer, SelfAlign, Side, Style, TextRole, Theme, Track, Tree,
};
use libfuzzer_sys::fuzz_target;

const N: usize = 12;

fn screen_renderer() -> Embedded<Frame<Vec<u16>>> {
    Embedded::new(Frame::new(48, 40, vec![0u16; 48 * 40]).unwrap())
}

fn length(a: u8, b: u8) -> Length {
    match a % 4 {
        0 => Length::Content,
        1 => Length::Fixed(u32::from(b) << (a % 25)),
        2 => Length::Percent(b),
        _ => Length::Fill(u16::from(b)),
    }
}

fn place(a: u8) -> SelfAlign {
    [
        SelfAlign::Auto,
        SelfAlign::Start,
        SelfAlign::Center,
        SelfAlign::End,
        SelfAlign::Stretch,
        SelfAlign::Baseline,
    ][usize::from(a) % 6]
}

/// The parts of a style that the box model adds: least and most size, margins (and auto ones), spreading, shrinking, a ratio, a
/// basis, spans, a pin, tracks and where a child sits in its cell.
fn boxed(s: Style, a: u8, b: u8) -> Style {
    let s = match a % 15 {
        7 => s.wrap_to(match b % 4 {
            0 => Intrinsic::MinContent,
            1 => Intrinsic::MaxContent,
            2 => Intrinsic::FitContent,
            _ => Intrinsic::Auto,
        }),
        8 => s.fit_content(u16::from(b)),
        10 => s.reverse(b.is_multiple_of(2)),
        11 => s.sticky(b.is_multiple_of(2)),
        12 => s.snap(b.is_multiple_of(2)),
        13 => s.dense(b.is_multiple_of(2)),
        14 => s.sticky_bottom(b.is_multiple_of(2)),
        9 => s.align_content(match b % 6 {
            0 => Justify::Center,
            1 => Justify::End,
            2 => Justify::SpaceBetween,
            3 => Justify::SpaceAround,
            4 => Justify::SpaceEvenly,
            _ => Justify::Start,
        }),
        0 => s
            .min_size(u16::from(b), u16::from(a))
            .max_size(u16::from(a) << 2, u16::from(b) << 2),
        5 => s
            .min_percent(a % 101, b % 101)
            .max_percent(b % 101, a % 101)
            .min_content(b.is_multiple_of(2))
            .safe(a.is_multiple_of(2)),
        6 => s.min_size(u16::MAX, u16::from(a)).max_percent(a, b),
        1 => s
            .margin_sides(a % 12, b % 9, a % 7, b % 11)
            .margin_auto(
            b.is_multiple_of(2),
            b.is_multiple_of(3),
            b.is_multiple_of(5),
            b.is_multiple_of(7),
        ),
        2 => s
            .justify(
                [
                    Justify::Start,
                    Justify::Center,
                    Justify::End,
                    Justify::SpaceBetween,
                    Justify::SpaceAround,
                    Justify::SpaceEvenly,
                ][usize::from(b) % 6],
            )
            .shrink(b),
        3 => s
            .aspect(u16::from(a), u16::from(b))
            .basis(u16::from(b) << (a % 9)),
        _ => s.pin(
            [
                Pin::Flow,
                Pin::TopLeft,
                Pin::TopRight,
                Pin::BottomLeft,
                Pin::BottomRight,
                Pin::Center,
                Pin::Top,
                Pin::Bottom,
                Pin::Left,
                Pin::Right,
            ][usize::from(b) % 10],
            i16::from(a) - 100,
            i16::from(b) - 100,
        ),
    };
    match b % 6 {
        0 => s.span(a % 5).row_span(b % 4),
        1 => s
            .rows(Track::fixed(u16::from(a)))
            .first_row(Track::fixed(u16::from(b))),
        2 => s.rows(Track::fill(u16::from(a))).row_gap(u32::from(b)),
        3 => s.justify_self(place(a)).justify_items(place(b)),
        4 => s.align_self(place(b)),
        _ => s.padding_sides(a % 9, b % 9, a % 5, b % 7),
    }
}

fn style(a: u8, b: u8) -> Style {
    boxed(plain(a, b), b, a)
}

fn plain(a: u8, b: u8) -> Style {
    Style::new()
        .width(length(a, b))
        .height(length(b, a))
        .padding(u32::from(a) << (b % 26))
        .gap(u32::from(b) << (a % 26))
        .align(
            [
                CrossAlign::Start,
                CrossAlign::Center,
                CrossAlign::End,
                CrossAlign::Stretch,
            ][usize::from(a >> 4) % 4],
        )
}

/// Boxes with padding in a row or a column of their own, at any room: a box is never smaller than its padding, whatever
/// length or most it was given, and each begins no sooner than where the one before it ends.
fn padded(a: u8, b: u8, op: u8) {
    let mut t = Tree::<8>::new();
    let row = a.is_multiple_of(2);
    let (w, h) = (u32::from(a) * 2, u32::from(b) * 2);
    let size = Style::new()
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .gap(u32::from(op >> 5));
    let Ok(root) = (if row {
        t.row(None, size)
    } else {
        t.column(None, size)
    }) else {
        return;
    };
    let mut kids = Vec::new();
    for k in 0..4u8 {
        let (x, y) = (
            a.rotate_left(u32::from(k) * 2),
            b.rotate_left(u32::from(k) * 2),
        );
        let pad = u32::from(x % 14);
        let main = match y % 4 {
            0 => Length::Fill(u16::from(y >> 2) % 4),
            1 => Length::Fixed(u32::from(y >> 2)),
            2 => Length::Percent(y >> 1),
            _ => Length::Content,
        };
        let cross = match x % 3 {
            0 => Length::Fill(1),
            1 => Length::Fixed(u32::from(x >> 3)),
            _ => Length::Content,
        };
        let (width, height) = if row { (main, cross) } else { (cross, main) };
        let st = Style::new()
            .width(width)
            .height(height)
            .padding(pad)
            .max_size(u16::from(y % 30), u16::from(x % 30))
            .shrink(k % 3);
        if let Ok(id) = t.spacer(Some(root), st) {
            kids.push((id, pad * 2));
        }
    }
    let screen = screen_renderer();
    t.update(&screen, &Theme::DARK, Rect::new(0, 0, w, h));
    let mut end = i64::MIN;
    for (id, pad) in kids {
        let r = t.rect(id).unwrap();
        assert!(r.w >= pad && r.h >= pad, "{r:?} is under its padding {pad}");
        let at = i64::from(if row { r.x } else { r.y });
        assert!(
            at >= end,
            "a box begins at {at}, before {end} where the last one ends"
        );
        end = at + i64::from(if row { r.w } else { r.h });
    }
}

/// Flexible children in multiple wrapped lines, with bounds, auto margins and every justification.
fn wrapped_flex(a: u8, b: u8) {
    let mut t = Tree::<12>::new();
    let justify = [Justify::Start, Justify::Center, Justify::End, Justify::SpaceBetween, Justify::SpaceAround, Justify::SpaceEvenly][usize::from(a) % 6];
    let root = t.flow(None, Style::new().width(Length::Fixed(30 + u32::from(a))).gap(u32::from(b % 8)).justify(justify)).unwrap();
    for k in 0..6u8 {
        let n = b.rotate_left(u32::from(k));
        let width = if n % 2 == 0 { Length::Fill(1 + u16::from(n % 4)) } else { Length::Fixed(10 + u32::from(n)) };
        let style = Style::new().width(width).height(Length::Fixed(10)).basis(u16::from(n)).shrink(n % 3).min_size(u16::from(a % 20), 0).max_size(u16::from(20 + b % 100), 100).margin_auto(n % 3 == 0, false, n % 5 == 0, false);
        t.spacer(Some(root), style).unwrap();
    }
    t.update(&screen_renderer(), &Theme::DARK, Rect::new(0, 0, 48, 40));
}

fn check<const M: usize>(t: &Tree<M>, ids: &[NodeId]) {
    // The tree grows past its first `M` places when `alloc` is on (the other crates of this package turn it on), up to what an id can hold.
    assert!(t.len() <= M.max(usize::from(u16::MAX)));
    for &id in ids {
        for c in t.children(id) {
            assert_eq!(t.parent(c), Some(id), "a child knows its parent");
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let mut tree = Tree::<N>::new();
    let mut ids: Vec<NodeId> = Vec::new();
    let mut screen = Embedded::new(Frame::new(48, 40, vec![0u16; 48 * 40]).unwrap());
    // The renderer that can move pixels, which a platform frame uses.
    let mut frame_screen = sumie::new(48, 40).unwrap();
    let theme = if data.first().is_some_and(|b| b & 1 == 1) {
        Theme::LIGHT
    } else {
        Theme::DARK
    };
    let mut it = data.iter().copied();
    while let (Some(op), Some(a), Some(b)) = (it.next(), it.next(), it.next()) {
        let pick = |ids: &[NodeId], k: u8| ids.get(usize::from(k) % ids.len().max(1)).copied();
        let point = Point::new(i32::from(a) * 3 - 30, i32::from(b) * 3 - 30);
        match op % 25 {
            0..=4 => {
                // The parent is sometimes none, sometimes stale, sometimes a leaf.
                let parent = if a % 5 == 0 { None } else { pick(&ids, a) };
                let added: Result<NodeId, BuildError> = match op % 22 {
                    0 => tree.column(parent, style(a, b)),
                    1 => tree.row(parent, style(b, a)),
                    2 => tree.label(
                        parent,
                        &"éa".repeat(usize::from(b % 30)),
                        [TextRole::Title, TextRole::Body, TextRole::Caption][usize::from(a) % 3],
                    ),
                    3 => tree.button(
                        parent,
                        "ok",
                        [ButtonVariant::Primary, ButtonVariant::Secondary][usize::from(a) % 2],
                    ),
                    _ => tree.spacer(parent, style(a, b)),
                };
                if let Ok(id) = added {
                    ids.push(id);
                }
            }
            5 => {
                if let Some(id) = pick(&ids, a) {
                    tree.remove(id);
                }
            }
            6 => {
                if let Some(id) = pick(&ids, a) {
                    tree.set_text(id, &"x".repeat(usize::from(b)));
                }
            }
            7 => {
                if let Some(id) = pick(&ids, a) {
                    tree.set_style(id, style(a, b));
                }
            }
            8 => {
                if let Some(id) = pick(&ids, a) {
                    tree.set_hidden(id, b % 3 == 0);
                    tree.set_enabled(id, b % 2 == 0);
                    tree.set_variant(id, ButtonVariant::Secondary);
                }
            }
            9 => tree.pointer(
                [
                    Pointer::Down(point),
                    Pointer::Move(point),
                    Pointer::Up(point),
                    Pointer::Leave,
                ][usize::from(b) % 4],
            ),
            10 => {
                let bounds = match b % 4 {
                    0 => Rect::new(0, 0, 48, 40),
                    1 => Rect::new(
                        i32::from(a) - 100,
                        i32::from(b),
                        u32::from(a) * 40,
                        u32::from(b) * 40,
                    ),
                    2 => Rect::new(i32::MIN, i32::MAX, u32::MAX, u32::MAX),
                    _ => Rect::new(0, 0, 0, 0),
                };
                tree.update(&screen, &theme, bounds);
            }
            11 => {
                let _ = tree.advance(&theme, u32::from(a) << (b % 25));
                // A frame as a platform runs it: only what changed, shifting a scroll's pixels.
                let bounds = Rect::new(0, 0, 48, 40);
                tree.update(&frame_screen, &theme, bounds);
                if let Ok(Some(shown)) = tree.paint_frame(&mut frame_screen, &theme, bounds) {
                    assert!(
                        shown.x >= 0 && shown.y >= 0 && shown.right() <= 48 && shown.bottom() <= 40,
                        "{shown:?}"
                    );
                    let _ = fusuma_render::Probe::pixel(&frame_screen, 0, 0);
                }
            }
            12 => {
                let _ = screen.clear(theme.colors.background);
                let _ = tree.paint(&mut screen, &theme);
            }
            13 => {
                while tree.pop_action().is_some() {}
                // Damage: limited to the screen it always fits, and redrawing it never fails.
                let screen = Rect::new(0, 0, 48, 40);
                if let Some(d) = tree.take_damage_in(screen) {
                    assert!(
                        d.x >= 0 && d.y >= 0 && d.right() <= 48 && d.bottom() <= 40,
                        "{d:?} leaves the screen"
                    );
                    let _ = tree.paint_region(&mut screen_renderer(), &theme, d);
                }
                let _ = tree.take_damage();
            }
            15 => {
                // The widgets with state, and the scroll container that holds them.
                let parent = if a % 5 == 0 { None } else { pick(&ids, a) };
                let added = match b % 8 {
                    0 => tree.scroll(parent, style(a, b)),
                    7 => tree.scroll_x(parent, style(a, b)),
                    1 => tree.checkbox(parent, "c", a % 2 == 0),
                    2 => tree.switch(parent, "s", a % 2 == 0),
                    3 => tree.slider(parent, u16::from(a) * 7),
                    4 => tree.list_item(parent, "l", a % 2 == 0),
                    6 => tree.dialog(parent, style(a, b)),
                    5 if a % 3 == 0 => tree.text_input(parent, "héllo wörld"),
                    _ => tree.radio(parent, "r", a % 2 == 0),
                };
                if let Ok(id) = added {
                    ids.push(id);
                }
            }
            16 => {
                tree.pointer(Pointer::Wheel(point, i32::from(a) * 13 - 1500));
                // A sideways turn, and the question a framing page asks (neither may panic, whatever is under the point).
                tree.pointer(Pointer::WheelX(point, i32::from(b) * 11 - 1400));
                let _ = tree.wheel_moves(point, a % 2 == 0, i32::from(a) - 128);
                if let Some(id) = pick(&ids, b) {
                    tree.scroll_to(id, i32::from(a) * i32::from(b) - 5000);
                    // What a scroll container shows at rest, and a press that is held, lifted and walks away (a long press that
                    // opens a card and keeps it).
                    tree.set_scroll_cue(
                        id,
                        [Cue::None, Cue::Bar, Cue::Fade, Cue::Both][usize::from(a % 4)],
                    );
                    tree.set_max_lines(id, b % 5);
                    tree.set_flow_lines(id, a % 4);
                    tree.set_snap_align(
                        id,
                        [SnapAlign::Start, SnapAlign::Center, SnapAlign::End][usize::from(b % 3)],
                    );
                    tree.set_snap_proximity(id, a % 2 == 0);
                    tree.set_scroll_padding(id, b);
                    tree.pointer(Pointer::Down(point));
                    tree.pointer(Pointer::Up(point));
                    tree.pointer(Pointer::Leave);
                    tree.set_slider(id, u16::from(a) * 9);
                    // Dialogs: opening and closing whatever is picked (most picks are not dialogs, which is a no-op).
                    if a % 2 == 0 {
                        tree.open_dialog(id);
                    } else {
                        tree.close_dialog(id);
                    }
                    let _ = tree.is_dialog_open(id);
                    if let Some(anchor) = pick(&ids, a) {
                        match b % 3 {
                            0 => tree.open_popover(id, anchor),
                            1 => tree.open_on_hover(id, anchor, u16::from(b)),
                            _ => tree.set_popover_side(id, Side::Left, Align::End),
                        }
                    }
                    let _ = (
                        tree.scroll_offset(id),
                        tree.scroll_max(id),
                        tree.slider_value(id),
                        tree.is_checked(id),
                    );
                }
            }
            17 => {
                if let Some(id) = pick(&ids, b) {
                    let _ = tree.focus(id);
                }
                tree.key(
                    [
                        Key::Next,
                        Key::Prev,
                        Key::Up,
                        Key::Down,
                        Key::Activate,
                        Key::Left,
                        Key::Right,
                        Key::Cancel,
                    ][usize::from(a) % 8],
                );
            }
            18 => {
                // Typing, edit commands, an input method and a clipboard read, on whatever has the focus.
                let words = [
                    "",
                    "a",
                    "é",
                    "日本語",
                    "x\ny\tz",
                    " ",
                    "héllo wörld, a longer piece of text to fill the field up",
                ];
                if let Some(id) = pick(&ids, b) {
                    let _ = tree.focus(id);
                    tree.set_input_cursor(id, usize::from(a));
                    let _ = tree.input_cursor(id);
                }
                match a % 5 {
                    0 => tree.type_text(words[usize::from(b) % words.len()]),
                    1 => tree.set_preedit(words[usize::from(b) % words.len()]),
                    2 => {
                        use fusuma_ui::Edit::{
                            Backspace, Delete, End, Home, Left, Right, SelectAll,
                        };
                        let all = [
                            Backspace,
                            Delete,
                            Left(true),
                            Left(false),
                            Right(true),
                            Right(false),
                            Home(true),
                            End(false),
                            SelectAll,
                        ];
                        tree.edit(all[usize::from(b) % all.len()]);
                    }
                    3 => {
                        let _ = (
                            tree.selected_text(),
                            tree.text_cursor(),
                            tree.wants_text(),
                            tree.preedit().len(),
                        );
                    }
                    _ => {
                        if let Some(id) = pick(&ids, a) {
                            tree.set_text(id, words[usize::from(b) % words.len()]);
                        }
                    }
                }
            }
            19 => {
                // The newer nodes: wrapping rows and grids, charts, gauges, spinners, splitters, images, text areas, sheets.
                static PIXELS: [u8; 16] =
                    [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 9];
                let parent = if a % 5 == 0 { None } else { pick(&ids, a) };
                let samples: Vec<u8> = (0..usize::from(b % 40))
                    .map(|i| (i as u8).wrapping_mul(a))
                    .collect();
                let added = match b % 13 {
                    0 => tree.flow(parent, style(a, b)),
                    1 => tree.grid(parent, a % 9, style(b, a)),
                    2 => tree.chart(
                        parent,
                        [ChartStyle::Line, ChartStyle::Area, ChartStyle::Bars][usize::from(a) % 3],
                        &samples,
                    ),
                    3 => tree.gauge(parent, u16::from(a) * 9, &"7".repeat(usize::from(b % 6))),
                    4 => tree.spinner(parent),
                    5 => tree.splitter(parent, u16::from(a) * 9),
                    6 => tree
                        .image(parent, u32::from(a % 3) + 1, u32::from(b % 3) + 1, &PIXELS)
                        .inspect(|&image| {
                            // In a box of any size, filled every way.
                            tree.set_style(image, style(b, a));
                            let fit = [Fit::Own, Fit::Fill, Fit::Contain, Fit::Cover];
                            tree.set_image_fit(image, fit[usize::from(a / 3) % 4]);
                            let along = [Along::Start, Along::Middle, Along::End];
                            tree.set_image_anchor(
                                image,
                                Anchor::new(
                                    along[usize::from(b / 3) % 3],
                                    along[usize::from(a / 12) % 3],
                                ),
                            );
                        }),
                    7 => tree.text_area(parent, "one\ntwo\nthree", a % 6),
                    8 => tree.bottom_sheet(parent, style(a, b)),
                    9 => tree.menu(parent, style(a, b)),
                    10 => tree.popover(
                        parent,
                        [Side::Below, Side::Above, Side::Right, Side::Left][usize::from(a) % 4],
                        [Align::Start, Align::Center, Align::End][usize::from(b) % 3],
                        style(a, b),
                    ),
                    11 => match pick(&ids, a) {
                        Some(anchor) => tree.tooltip(parent, anchor, "tip", Side::Above),
                        None => tree.spinner(parent),
                    },
                    _ => tree.text_input(parent, "x"),
                };
                if let Ok(id) = added {
                    ids.push(id);
                }
            }
            20 => {
                // Interaction state that is set on whatever is picked: a drag and a drop, direction, charts and gauges changed.
                if let Some(id) = pick(&ids, a) {
                    tree.set_draggable(id, b % 2 == 0);
                    tree.set_drop_target(id, b % 3 == 0);
                    tree.set_gauge(id, u16::from(b) * 11);
                    tree.set_chart(id, ChartStyle::Bars, &[b, a, b]);
                    let _ = (
                        tree.chart_samples(id),
                        tree.gauge_value(id),
                        tree.spinner_phase(id),
                    );
                }
                tree.set_rtl(a % 2 == 0);
                let _ = (tree.dragging(), tree.drag_over(), tree.drag_ghost());
                // A drag in any order: down, far moves, up, leave, escape.
                for e in [
                    Pointer::Down(point),
                    Pointer::Move(Point::new(point.x + 40, point.y + 30)),
                    Pointer::Move(point),
                    Pointer::Up(point),
                ] {
                    tree.pointer(e);
                }
                if b % 4 == 0 {
                    tree.key(Key::Cancel);
                }
            }
            21 => {
                // Text areas: line breaks, moves between lines, on whatever has the focus.
                if let Some(id) = pick(&ids, b) {
                    let _ = tree.focus(id);
                    tree.set_input_cursor(id, usize::from(a));
                }
                use fusuma_ui::Edit::{Down, End, Home, Newline, SelectAll, Up};
                let all = [
                    Newline,
                    Up(false),
                    Down(false),
                    Up(true),
                    Down(true),
                    Home(false),
                    End(true),
                    SelectAll,
                ];
                tree.edit(all[usize::from(a) % all.len()]);
                tree.key([Key::Activate, Key::Up, Key::Down][usize::from(b) % 3]);
                tree.type_text(["a\nb", "\n\n", "é"][usize::from(a) % 3]);
            }
            22 => padded(a, b, op),
            23 => {
                // A label in a box narrower than its text (it ends in an ellipsis), with characters of every width.
                let words = [
                    "Temperature",
                    "éàü ñ ç",
                    "日本語のラベル",
                    "a  b  c  d",
                    "x\u{301}y\u{301}z",
                    "🙂🙂🙂🙂",
                ];
                if let Some(id) = pick(&ids, a) {
                    tree.set_text(id, words[usize::from(b) % words.len()]);
                    tree.set_style(
                        id,
                        Style::new()
                            .width(Length::Fixed(u32::from(a % 60)))
                            .padding(u32::from(a % 7)),
                    );
                }
                tree.update(&screen, &theme, Rect::new(0, 0, 48, 40));
                let _ = screen_renderer().clear(theme.colors.background);
                let _ = tree.paint(&mut screen_renderer(), &theme);
            }
            _ => {
                wrapped_flex(a, b);
                if let Some(id) = pick(&ids, a) {
                    let _ = (
                        tree.rect(id),
                        tree.text(id),
                        tree.is_hovered(id),
                        tree.is_active(id),
                        tree.is_disabled(id),
                        tree.button_blend(id),
                    );
                }
                let _ = tree.needs_frame();
            }
        }
        check(&tree, &ids);
    }
});
