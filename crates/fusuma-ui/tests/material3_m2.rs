//! Material 3 baseline dimensions and state layers are design data, not the Fusuma defaults.

use fusuma_render::{Color, Point, Rect};
use fusuma_ui::{
    ButtonState, ButtonVariant, CellMeasure, Density, Design, Elevation, M3Surface, Palette,
    PanelKind, Pointer, Style, Theme, Tree, state_layer,
};

#[test]
fn regression_material3_is_a_selectable_design() {
    let design = Design::named("material3").expect("Material 3 design");
    let palette = Palette::named("material3").expect("Material 3 palette");
    assert_eq!(palette.design(), design);
    assert_eq!(design.palette(), *palette);
    assert_eq!(design.title(), "Material 3");
}

#[test]
fn regression_material3_control_paint_and_touch_target_are_distinct() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new().padding(10)).unwrap();
    let button = tree
        .button(Some(root), "Go", ButtonVariant::Primary)
        .unwrap();
    let field = tree.text_input(Some(root), "").unwrap();
    let theme = Theme::MATERIAL3;
    tree.update(&CellMeasure, &theme, Rect::new(0, 0, 300, 200));
    let b = tree.rect(button).unwrap();
    assert_eq!(b.h, 40);
    assert_eq!(tree.rect(field).unwrap().h, 56);
    let p = Point::new(b.x + (b.w / 2) as i32, b.y - 3);
    tree.pointer(Pointer::Down(p));
    tree.pointer(Pointer::Up(p));
    assert_eq!(tree.pop_action().map(|a| a.source), Some(button));
}

#[test]
fn regression_touch_expansion_does_not_steal_a_neighbour_or_apply_to_compact() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new().padding(10)).unwrap();
    let first = tree
        .button(Some(root), "First", ButtonVariant::Primary)
        .unwrap();
    let second = tree
        .button(Some(root), "Second", ButtonVariant::Primary)
        .unwrap();
    let bounds = Rect::new(0, 0, 300, 200);
    tree.update(&CellMeasure, &Theme::MATERIAL3, bounds);
    let r = tree.rect(second).unwrap();
    let p = Point::new(r.x + 1, r.y + 1);
    tree.pointer(Pointer::Down(p));
    tree.pointer(Pointer::Up(p));
    assert_eq!(tree.pop_action().map(|a| a.source), Some(second));
    let compact = Theme::MATERIAL3.with_density(Density::Compact);
    tree.invalidate();
    tree.update(&CellMeasure, &compact, bounds);
    let r = tree.rect(first).unwrap();
    let p = Point::new(r.x + 1, r.y - 3);
    tree.pointer(Pointer::Down(p));
    tree.pointer(Pointer::Up(p));
    assert!(tree.pop_action().is_none());
}

#[test]
fn regression_material3_tokens_keep_levels_and_surfaces_independent() {
    let theme = Theme::MATERIAL3;
    let m = theme.m3.unwrap();
    assert_eq!(
        [
            m.shape.none,
            m.shape.extra_small,
            m.shape.small,
            m.shape.medium,
            m.shape.large,
            m.shape.extra_large
        ],
        [0, 4, 8, 12, 16, 28]
    );
    assert!(m.shape.full >= 2048);
    let enormous = Theme {
        m3_scale: u32::MAX,
        ..theme
    };
    assert_eq!(
        enormous
            .button(ButtonVariant::Primary, ButtonState::Idle)
            .radius,
        u32::MAX
    );
    assert_eq!(
        [m.state.hover, m.state.focus, m.state.press, m.state.drag],
        [80, 100, 100, 160]
    );
    assert_eq!(m.elevation.levels, [0, 1, 3, 6, 8, 12]);
    assert_eq!(
        [
            m.elevation.level(Elevation::Flat),
            m.elevation.level(Elevation::Raised),
            m.elevation.level(Elevation::Lifted)
        ],
        [0, 1, 3]
    );
    assert_eq!(
        [m.surface.dialog, m.surface.menu, m.surface.toast],
        [
            M3Surface::ContainerHigh,
            M3Surface::Container,
            M3Surface::Inverse
        ]
    );
    let roles = Palette::MATERIAL3.m3.unwrap().dark;
    assert_eq!(
        theme.panel(PanelKind::Dialog).fill,
        roles.surface_container_high
    );
    assert_eq!(theme.panel(PanelKind::Menu).fill, roles.surface_container);
    assert!(theme.panel(PanelKind::Dialog).shadow.is_some());
    assert_eq!(
        state_layer(theme.colors.primary, theme.colors.on_primary, m.state.focus),
        Color::rgb(0xc1, 0xac, 0xf1)
    );
    assert_ne!(
        state_layer(theme.colors.primary, theme.colors.on_primary, m.state.drag),
        theme.colors.primary
    );
}

#[test]
fn regression_material3_dimensions_follow_screen_scale() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let field = tree.text_input(Some(root), "").unwrap();
    let check = tree.checkbox(Some(root), "", false).unwrap();
    let theme = Theme::MATERIAL3.scaled(200);
    tree.update(&CellMeasure, &theme, Rect::new(0, 0, 1000, 1000));
    assert_eq!(tree.rect(field).unwrap().h, 112);
    assert_eq!(tree.rect(check).unwrap().w, 36 + theme.pad_md());
    let theme = Theme::MATERIAL3.with_text_scale(200);
    tree.invalidate();
    tree.update(&CellMeasure, &theme, Rect::new(0, 0, 1000, 1000));
    assert_eq!(
        tree.rect(check).unwrap().w,
        18 + theme.pad_md(),
        "text scaling does not enlarge marks"
    );
    assert!(
        tree.rect(field).unwrap().h >= theme.control(),
        "field grows for text"
    );
}

#[test]
fn regression_material3_list_and_tab_states_use_state_layers() {
    let t = Theme::MATERIAL3;
    let hover = t.item(ButtonState::Hovered, false);
    assert_eq!(hover.fill, Some(t.colors.text.with_alpha(20)));
    assert_eq!(t.item(ButtonState::Idle, false).fill, None);
    assert_eq!(
        t.item(ButtonState::Pressed, false).fill,
        Some(t.colors.text.with_alpha(26))
    );
    let pressed = t.tab(ButtonState::Pressed, false);
    assert_eq!(pressed.fill, Some(t.colors.text_muted.with_alpha(26)));
    assert_eq!(
        t.tab(ButtonState::Hovered, false).fill,
        Some(t.colors.text_muted.with_alpha(20))
    );
    assert_eq!(t.tab(ButtonState::Idle, false).fill, None);
    assert_eq!(
        t.tab(ButtonState::Idle, true).indicator,
        Some(t.colors.primary)
    );
    assert_eq!(t.tab(ButtonState::Idle, false).indicator, None);
    assert_eq!(t.tab(ButtonState::Disabled, true).indicator, None);
    let roles = Palette::MATERIAL3.m3.unwrap().dark;
    assert_eq!(
        t.item(ButtonState::Idle, true).fill,
        Some(roles.secondary_container)
    );
}

#[test]
fn regression_material3_selection_geometry_follows_tokens() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let check = tree.checkbox(Some(root), "", false).unwrap();
    let radio = tree.radio(Some(root), "", false).unwrap();
    let switch = tree.switch(Some(root), "", false).unwrap();
    let theme = Theme::MATERIAL3;
    tree.update(&CellMeasure, &theme, Rect::new(0, 0, 300, 300));
    let pad = theme.pad_md();
    assert_eq!(tree.rect(check).unwrap().w, 18 + pad);
    assert_eq!(tree.rect(radio).unwrap().w, 20 + pad);
    assert_eq!(tree.rect(switch).unwrap().w, 52 + pad);
}

#[test]
fn regression_material3_button_variants_use_content_layers_and_disabled_ink() {
    for colors in [Palette::MATERIAL3.dark, Palette::MATERIAL3.light] {
        let t = Theme::MATERIAL3.with_colors(colors);
        let idle = t.button(ButtonVariant::Ghost, ButtonState::Idle);
        let hover = t.button(ButtonVariant::Ghost, ButtonState::Hovered);
        let pressed = t.button(ButtonVariant::Secondary, ButtonState::Pressed);
        assert_eq!(idle.background.a, 0);
        assert_eq!(hover.background, colors.primary.with_alpha(20));
        assert_eq!(pressed.background, colors.primary.with_alpha(26));
        assert_eq!(pressed.border, Some(colors.border_strong));
        let disabled = t.button(ButtonVariant::Primary, ButtonState::Disabled);
        assert_eq!(
            disabled.background,
            state_layer(colors.background, colors.text, 120)
        );
        assert_eq!(
            disabled.text,
            state_layer(colors.background, colors.text, 380)
        );
        let roles = if colors == Palette::MATERIAL3.dark {
            Palette::MATERIAL3.m3.unwrap().dark
        } else {
            Palette::MATERIAL3.m3.unwrap().light
        };
        let tonal = t.button(ButtonVariant::Tonal, ButtonState::Idle);
        assert_eq!(
            (tonal.background, tonal.text),
            (roles.secondary_container, roles.on_secondary_container)
        );
    }
}

#[test]
fn regression_material3_uses_the_m3_control_and_state_layers() {
    let t = Theme::MATERIAL3
        .with_colors(Palette::MATERIAL3.dark)
        .with_density(Density::Comfortable);
    assert_eq!(t.control(), 40);
    let idle = t.button(ButtonVariant::Primary, ButtonState::Idle);
    let hover = t.button(ButtonVariant::Primary, ButtonState::Hovered);
    let press = t.button(ButtonVariant::Primary, ButtonState::Pressed);
    assert_eq!(idle.background, Color::rgb(0xd0, 0xbc, 0xff));
    assert_eq!(hover.background, Color::rgb(0xc4, 0xaf, 0xf4));
    assert_eq!(press.background, Color::rgb(0xc1, 0xac, 0xf1));
    assert!(idle.radius >= t.control() / 2);
}
