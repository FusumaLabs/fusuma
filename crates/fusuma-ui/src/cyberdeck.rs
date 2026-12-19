//! The `cyberdeck` design: near-black, white mono text, one vermilion accent, 1 pixel outlines, square corners, no shadows,
//! and four decorations drawn from straight lines (corner ticks, a hatch on the chosen row, a dotted track, a progress bar
//! round the frame).
//!
//! The colours (`design/palettes/cyberdeck*`) and the numbers (`design/systems/cyberdeck.toml`: shapes, sizes, fonts, motion,
//! decoration) are the design's source; `nu scripts/design.nu generate` writes them to `generated.rs`, and [`PALETTE`] and
//! [`THEME`] here are those plus the [`hooks`](HOOKS), which map them to widgets and are the only code of the design.

use fusuma_render::Color;

use crate::theme::{
    ButtonState, ButtonStyle, ButtonVariant, Class, Hooks, ItemStyle, Palette, PanelKind,
    PanelStyle, TabStyle, Theme, mix,
};

/// The colours, dark and light.
pub(crate) const PALETTE: Palette = crate::generated::CYBERDECK;

/// The orange the design started with.
pub(crate) const ORANGE: Palette = crate::generated::CYBERDECK_ORANGE;
pub(crate) const CYAN: Palette = crate::generated::CYBERDECK_CYAN;
pub(crate) const LIME: Palette = crate::generated::CYBERDECK_LIME;
pub(crate) const MAGENTA: Palette = crate::generated::CYBERDECK_MAGENTA;
pub(crate) const AMBER: Palette = crate::generated::CYBERDECK_AMBER;
pub(crate) const VIOLET: Palette = crate::generated::CYBERDECK_VIOLET;

/// The hooks that put the palette on the widgets.
pub(crate) const HOOKS: Hooks = Hooks {
    button: Some(button),
    item: Some(item),
    tab: Some(tab),
    panel: Some(panel),
    ..Hooks::NONE
};

/// The theme: the numbers and choices of `design/systems/cyberdeck.toml` (generated) with this design's hooks.
pub(crate) const THEME: Theme = Theme {
    hooks: HOOKS,
    ..crate::generated::CYBERDECK_THEME
};

fn button(t: &Theme, _: Class, variant: ButtonVariant, state: ButtonState) -> ButtonStyle {
    let c = &t.colors;
    let r = t.radii.sm;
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
                ButtonState::Hovered => c.surface_raised,
                ButtonState::Pressed => c.border,
                _ => c.surface,
            },
            border: Some(c.border_strong),
            text: c.text,
            radius: r,
        },
        (s, ButtonVariant::Ghost) => ButtonStyle {
            background: match s {
                ButtonState::Hovered => c.surface_raised,
                ButtonState::Pressed => c.border,
                _ => c.surface_raised.with_alpha(0),
            },
            border: None,
            text: c.text,
            radius: r,
        },
        (s, v) => t.tinted_button(v, s, r),
    }
}

/// The chosen row or tab is hatched; where the hatch is not drawn (a glass without greys) it is solid.
fn item(t: &Theme, _: Class, state: ButtonState, selected: bool) -> ItemStyle {
    let c = &t.colors;
    let r = t.radii.sm;
    let (fill, text) = match (state, selected) {
        (ButtonState::Disabled, _) => (None, c.text_disabled),
        (_, true) if t.decor.hatch == 0 => (Some(c.primary), c.on_primary),
        (_, true) => (Some(c.surface), c.text),
        (ButtonState::Pressed, _) => (Some(c.border), c.text),
        (ButtonState::Hovered, _) => (Some(c.surface_raised), c.text),
        (ButtonState::Idle, _) => (None, c.text),
    };
    ItemStyle {
        fill,
        text,
        radius: r,
    }
}

fn tab(t: &Theme, _: Class, state: ButtonState, selected: bool) -> TabStyle {
    let c = &t.colors;
    let hatched = t.decor.hatch != 0;
    let (fill, text) = match (state, selected) {
        (ButtonState::Disabled, _) => (None, c.text_disabled),
        (_, true) if !hatched => (Some(c.primary), c.on_primary),
        (_, true) => (Some(c.surface), c.text),
        (ButtonState::Pressed, _) => (Some(c.border), c.text),
        (ButtonState::Hovered, _) => (Some(c.surface_raised), c.text),
        (ButtonState::Idle, _) => (None, c.text_muted),
    };
    TabStyle {
        fill,
        text,
        indicator: (selected && state != ButtonState::Disabled && hatched).then_some(c.primary),
        radius: t.radii.sm,
    }
}

/// Panels are outlined, flat, and a step lighter than the page.
fn panel(t: &Theme, _: Class, kind: PanelKind) -> PanelStyle {
    let c = &t.colors;
    match kind {
        PanelKind::Dialog | PanelKind::Menu => PanelStyle {
            fill: c.surface,
            border: Some(c.border_strong),
            text: c.text,
            radius: t.radii.md,
            shadow: None,
        },
        PanelKind::Toast => PanelStyle {
            fill: c.surface_raised,
            border: Some(c.primary),
            text: c.text,
            radius: t.radii.md,
            shadow: None,
        },
    }
}

/// The colour of the hatch lines on a chosen row or tab: the accent, thinned so the text on top stays clear.
pub(crate) fn hatch_color(t: &Theme) -> Color {
    mix(t.colors.surface, t.colors.primary, 300)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decor::Decor;
    use crate::theme::Fonts;
    use crate::tree::{Style, Tree};
    use fusuma_render::Font;
    use fusuma_render::{Probe, Rect, Renderer};
    use sumie::Rgba;

    const T: Theme = Theme {
        fonts: Fonts {
            body: Font::Bitmap,
            title: Font::Bitmap,
            mono: Font::Bitmap,
            icons: Font::Bitmap,
        },
        ..THEME
    };

    fn lum(c: Color) -> f64 {
        let f = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn regression_selected_hatch_keeps_text_readable_in_all_palettes() {
        for p in [PALETTE, ORANGE, CYAN, LIME, MAGENTA, AMBER, VIOLET] {
            for colors in [p.dark, p.light] {
                let theme = Theme { colors, ..T };
                let stripe = hatch_color(&theme);
                let ratio = contrast(colors.text, stripe);
                assert!(ratio >= 7.0, "{} text on hatch: {ratio:.2}", p.name);
                let visibility = contrast(stripe, colors.surface);
                assert!(
                    visibility >= 1.1,
                    "{} hatch on surface: {visibility:.2}",
                    p.name
                );
            }
        }
    }

    #[test]
    fn the_palette_reads_in_both_modes_and_is_listed() {
        assert!(Palette::ALL.iter().any(|p| p.name == "cyberdeck"));
        assert_eq!(Palette::named("cyberdeck"), Some(&PALETTE));
        for (mode, c) in [PALETTE, ORANGE, CYAN, LIME, MAGENTA, AMBER, VIOLET]
            .into_iter()
            .flat_map(|p| [(p.name, p.dark), (p.name, p.light)])
        {
            for (what, ink, bg) in [
                ("text", c.text, c.background),
                ("text on a card", c.text, c.surface),
                ("text on a raised card", c.text, c.surface_raised),
                ("muted", c.text_muted, c.surface),
                ("on primary", c.on_primary, c.primary),
                ("on primary hovered", c.on_primary, c.primary_hover),
                ("on primary pressed", c.on_primary, c.primary_active),
                ("danger", c.danger, c.surface),
                ("success", c.success, c.surface),
                ("warning", c.warning, c.surface),
                ("info", c.info, c.surface),
            ] {
                let k = contrast(ink, bg);
                assert!(k >= 4.5, "{mode}: {what} {k:.2}");
            }
            assert!(
                contrast(c.border_strong, c.surface) >= 3.0,
                "{mode} outline"
            );
        }
    }

    #[test]
    fn the_accents_are_cyberdeck_palettes_and_listed() {
        for p in [ORANGE, CYAN, LIME, MAGENTA, AMBER, VIOLET] {
            assert!(
                p.is_cyberdeck() && Palette::named(p.name) == Some(&p),
                "{}",
                p.name
            );
            assert_eq!(
                p.dark.background, PALETTE.dark.background,
                "only the accent differs"
            );
            assert_ne!(p.dark.primary, PALETTE.dark.primary);
        }
        assert!(!Palette::EMBER.is_cyberdeck());
    }

    #[test]
    fn the_shapes_are_flat_cut_and_big_enough_to_touch() {
        assert_eq!((T.radii.sm, T.radii.md, T.radii.lg), (4, 8, 12));
        assert_eq!((T.elevation, T.border_width), (0, 1));
        const { assert!(THEME.control_height >= 44) };
        assert_eq!(
            (THEME.fonts.body, THEME.fonts.title),
            (Font::Mono, Font::Mono)
        );
        assert_ne!(T, Theme::DARK);
        assert_eq!(Theme::DARK.decor, Decor::NONE, "the default is untouched");
        let (p, f) = (T.hooks.panel.unwrap(), T.hooks.item.unwrap());
        assert!(p(&T, 0, PanelKind::Dialog).shadow.is_none());
        assert!(f(&T, 0, ButtonState::Idle, true).fill.is_some());
    }

    #[test]
    fn a_reflective_glass_keeps_the_lines_and_loses_the_patterns() {
        let flat = THEME.decor.flat();
        assert_eq!((flat.hatch, flat.dots), (0, 0));
        assert_eq!((flat.ticks, flat.frame), (THEME.decor.ticks, true));
        // Without the hatch a chosen row is a solid fill, not a grey pattern.
        let t = Theme {
            decor: flat,
            ..THEME
        };
        let look = t.item_in(0, ButtonState::Idle, true);
        assert_eq!(
            (look.fill, look.text),
            (Some(t.colors.primary), t.colors.on_primary)
        );
    }

    fn picture(
        permille: u16,
        w: u32,
        h: u32,
        theme: &Theme,
    ) -> (Rgba, Tree<8>, crate::tree::NodeId) {
        let mut tree = Tree::<8>::new();
        let root = tree
            .column(
                None,
                Style::new()
                    .padding(4)
                    .align(crate::tree::CrossAlign::Stretch)
                    .background(crate::theme::Surface::Background),
            )
            .unwrap();
        let bar = tree.progress_bar(Some(root), permille).unwrap();
        let mut s = sumie::new(w, h).unwrap();
        tree.update(&s, theme, Rect::new(0, 0, w, h));
        s.clear(theme.colors.background).unwrap();
        tree.paint(&mut s, theme).unwrap();
        (s, tree, bar)
    }

    #[test]
    fn a_bar_is_solid_then_dots_and_a_box_is_a_frame() {
        let c = T.colors;
        // A bar: the first half is the accent, the rest is dotted (some columns lit, some dark).
        let (s, tree, bar) = picture(500, 100, 30, &T);
        let r = tree.rect(bar).unwrap();
        let y = r.y + (r.h / 2) as i32;
        assert_eq!(s.pixel(r.x + 5, y), Some(c.primary));
        let lit = (r.x + (r.w / 2) as i32 + 2..r.right())
            .filter(|&x| s.pixel(x, y) == Some(c.border_strong))
            .count();
        assert!(lit > 5 && lit < (r.w / 2) as usize, "dots: {lit}");
        // A frame: nothing in the middle, the accent along the top edge, the track along the bottom.
        let mut tree = Tree::<8>::new();
        let root = tree
            .column(
                None,
                Style::new()
                    .align(crate::tree::CrossAlign::Stretch)
                    .background(crate::theme::Surface::Background),
            )
            .unwrap();
        let framed = tree.progress_bar(Some(root), 400).unwrap();
        tree.set_style(framed, Style::new().height(crate::tree::Length::Fixed(60)));
        let mut s = sumie::new(100, 60).unwrap();
        tree.update(&s, &T, Rect::new(0, 0, 100, 60));
        s.clear(c.background).unwrap();
        tree.paint(&mut s, &T).unwrap();
        let r = tree.rect(framed).unwrap();
        assert!(r.h > T.track_height * 2 && r.w > 50, "{r:?}");
        {
            assert_eq!(
                s.pixel(r.x + 3, r.y),
                Some(c.primary),
                "the top edge fills first"
            );
            assert_eq!(
                s.pixel(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32),
                Some(c.background)
            );
            assert_eq!(
                s.pixel(r.x + 3, r.bottom() - 1),
                Some(c.border),
                "the end is still track"
            );
        }
    }

    #[test]
    fn ticks_sit_in_the_four_corners_and_nowhere_else() {
        let mut tree = Tree::<8>::new();
        let card = tree
            .column(
                None,
                Style::new()
                    .padding(10)
                    .background(crate::theme::Surface::Surface),
            )
            .unwrap();
        tree.label(Some(card), "x", crate::theme::TextRole::Body)
            .unwrap();
        let mut s = sumie::new(80, 60).unwrap();
        tree.update(&s, &T, Rect::new(0, 0, 80, 60));
        s.clear(T.colors.background).unwrap();
        tree.paint(&mut s, &T).unwrap();
        let (r, hi) = (tree.rect(card).unwrap(), T.colors.border_strong);
        for (x, y) in [
            (r.x + 2, r.y),
            (r.x, r.y + 2),
            (r.right() - 3, r.bottom() - 1),
            (r.right() - 1, r.bottom() - 3),
        ] {
            assert_eq!(s.pixel(x, y), Some(hi), "tick at {x},{y}");
        }
        // Mid-edge is the quiet outline.
        assert_eq!(s.pixel(r.x + (r.w / 2) as i32, r.y), Some(T.colors.border));
    }

    /// A card of the large round on a 90x60 glass painted with `theme`.
    fn round_card(theme: &Theme) -> (sumie::Rgba, Rect) {
        let mut s = sumie::new(90, 60).unwrap();
        let mut tree = Tree::<8>::new();
        let card = tree
            .column(
                None,
                Style::new()
                    .background(crate::theme::Surface::Surface)
                    .round(crate::theme::Round::Large),
            )
            .unwrap();
        tree.update(&s, theme, Rect::new(0, 0, 90, 60));
        s.clear(theme.colors.background).unwrap();
        tree.paint(&mut s, theme).unwrap();
        let r = tree.rect(card).unwrap();
        (s, r)
    }

    #[test]
    fn the_corner_lines_can_be_turned_off_and_resized_on_any_theme() {
        let t = T.with_ticks(0);
        assert_eq!((t.decor.ticks, t.decor.hatch), (0, T.decor.hatch));
        assert_eq!(T.with_ticks(14).decor.ticks, 14);
        let (s, r) = round_card(
            &T.with_ticks(0)
                .with_corner_style(fusuma_render::CornerStyle::SQUARE),
        );
        // No ticks and no outline: the card is a plain fill to its corner.
        assert_ne!(s.pixel(r.x, r.y), Some(T.colors.border_strong));
    }

    #[test]
    fn a_round_corner_gets_its_highlight_as_an_arc_that_follows_the_curve() {
        use fusuma_render::CornerStyle;
        let theme = T.with_corner_style(CornerStyle::ROUND);
        let hi = T.colors.border_strong;
        let (s, r) = round_card(&theme);
        let radius = theme.radius(crate::theme::Round::Large) as i32;
        // The arc is one pixel wide, so on the diagonal it falls between two pixel centres: a pixel there differs from the
        // plain outline of the same card with the ticks off.
        let mut off = theme;
        off.decor.ticks = 0;
        off.decor.outline = true;
        let (plain, _) = round_card(&off);
        let m = (radius as f32 * 0.2929) as i32;
        let spots = [
            (r.x + m, r.y + m),
            (r.right() - 1 - m, r.y + m),
            (r.right() - 1 - m, r.bottom() - 1 - m),
            (r.x + m, r.bottom() - 1 - m),
        ];
        for (x, y) in spots {
            let near = |dx: i32, dy: i32| {
                let at = (x + dx, y + dy);
                s.pixel(at.0, at.1) != plain.pixel(at.0, at.1)
            };
            assert!(
                near(0, 0) || near(1, 1) || near(-1, -1) || near(1, -1) || near(-1, 1),
                "arc at {x},{y}"
            );
        }
        assert_eq!(s.pixel(r.x + radius + 2, r.y), Some(hi), "the arm");
        // Mid-edge stays the quiet outline.
        assert_eq!(
            s.pixel(r.x + (r.w / 2) as i32, r.y),
            Some(theme.colors.border)
        );
    }

    /// The page painted by sumie as on a microcontroller (RGB565) and on a 1 bit glass.
    fn card_on<R: Renderer + Probe>(s: &mut R, theme: &Theme, w: u32, h: u32) {
        let mut tree = Tree::<8>::new();
        let root = tree
            .column(
                None,
                Style::new()
                    .padding(6)
                    .align(crate::tree::CrossAlign::Stretch)
                    .background(crate::theme::Surface::Surface),
            )
            .unwrap();
        tree.list_item(Some(root), "Chosen", true).unwrap();
        tree.progress_bar(Some(root), 500).unwrap();
        tree.update(s, theme, Rect::new(0, 0, w, h));
        s.clear(theme.colors.background).unwrap();
        tree.paint(s, theme).unwrap();
    }

    /// A card of `round` on a 90x60 glass: the pixel at each corner, clockwise from the top left.
    fn card_corners(theme: &Theme, round: crate::theme::Round) -> [Color; 4] {
        let mut s = sumie::new(90, 60).unwrap();
        let mut tree = Tree::<8>::new();
        tree.column(
            None,
            Style::new()
                .background(crate::theme::Surface::Surface)
                .round(round),
        )
        .unwrap();
        tree.update(&s, theme, Rect::new(0, 0, 90, 60));
        s.clear(theme.colors.background).unwrap();
        tree.paint(&mut s, theme).unwrap();
        [(0, 0), (89, 0), (89, 59), (0, 59)].map(|(x, y)| s.pixel(x, y).unwrap())
    }

    #[test]
    fn a_card_is_cut_at_the_top_right_and_bottom_left_and_square_elsewhere() {
        use crate::theme::Round;
        let [tl, tr, br, bl] = card_corners(&T, Round::Large);
        let page = T.colors.background;
        // The cut corners show the page, and carry no tick; the square ones are drawn to their last pixel.
        assert_eq!((tr, bl), (page, page));
        assert_ne!(tl, page);
        assert_ne!(br, page);
        // No radius, no cut.
        assert!(card_corners(&T, Round::None).iter().all(|&c| c != page));
        // The same design with round corners all round, and with the cuts turned off.
        let plain = Theme {
            decor: Decor::NONE,
            ..T
        };
        let round = plain.with_corner_style(fusuma_render::CornerStyle::ROUND);
        assert_eq!(card_corners(&round, Round::Large), [page; 4]);
        let square = plain.with_corner_style(fusuma_render::CornerStyle::SQUARE);
        assert!(
            card_corners(&square, Round::Large)
                .iter()
                .all(|&c| c != page)
        );
        let cut = plain.with_corner_style(fusuma_render::CornerStyle::CUT);
        assert_eq!(
            card_corners(&cut, Round::Large),
            [page; 4],
            "cut on all four"
        );
    }

    #[test]
    fn it_draws_on_the_integer_renderer_of_a_microcontroller() {
        use sumie::{Embedded, Frame};
        let (w, h) = (120u32, 90u32);
        let frame = Frame::new(w as u16, h as u16, std::vec![0u16; (w * h) as usize]).unwrap();
        let mut s = Embedded::new(frame);
        card_on(&mut s, &T, w, h);
        let lit = (0..h as i32)
            .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                // RGB565 keeps the top 5 or 6 bits of a channel.
                s.pixel(x, y).is_some_and(|p| {
                    let c = T.colors.primary;
                    p.r.abs_diff(c.r) < 9 && p.g.abs_diff(c.g) < 5 && p.b.abs_diff(c.b) < 9
                })
            })
            .count();
        assert!(lit > 50, "the accent is drawn: {lit}");
    }

    #[test]
    fn on_a_one_bit_glass_the_patterns_are_gone_and_only_ink_and_paper_remain() {
        use sumie::{Dither, MonoFrame};
        let (w, h) = (120u32, 90u32);
        let paper = Palette::PAPER.dark;
        let flat = Theme {
            colors: paper,
            decor: THEME.decor.flat(),
            fonts: T.fonts,
            ..THEME
        };
        let bits = std::vec![0u8; MonoFrame::<std::vec::Vec<u8>>::stride_of(w as u16) * h as usize];
        let mut s = sumie::Embedded::new(
            MonoFrame::new(w as u16, h as u16, bits, Dither::Threshold(128)).unwrap(),
        );
        card_on(&mut s, &flat, w, h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let p = s.pixel(x, y).unwrap();
                assert!(
                    p == Color::rgb(0, 0, 0) || p == Color::rgb(255, 255, 255),
                    "({x},{y}) is a grey {p:?}"
                );
            }
        }
    }
}
