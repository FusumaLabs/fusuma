#![allow(clippy::unwrap_used)]
//! Render the shared tab strip; PNG output is opt-in and stays outside Git.

use fusuma::render::Rect;
use fusuma::{Density, Host, Icon, Length, Palette, Style, Theme, Tree, tab, tab_bar};

#[test]
fn regression_tabs_render_labels_selection_icons_and_disabled_in_each_design() {
    for (name, base, palette) in [
        ("fusuma", Theme::FUSUMA, Palette::WASHI),
        ("glass", Theme::GLASS, Palette::GLASS),
        ("cyberdeck", Theme::CYBERDECK, Palette::CYBERDECK),
        ("material3", Theme::MATERIAL3, Palette::MATERIAL3),
    ] {
        for (mode, colors) in [("dark", palette.dark), ("light", palette.light)] {
            for (density_name, density) in [
                ("compact", Density::Compact),
                ("comfortable", Density::Comfortable),
            ] {
                for width in [240, 480] {
                    let theme = base.with_colors(colors).with_density(density);
                    let mut tree = Tree::<16>::new();
                    let root = tree
                        .column(None, Style::new().background(fusuma::Surface::Raised))
                        .unwrap();
                    let mut host = Host::<(), 8>::new();
                    let view = tab_bar((
                        tab("Plan", true).icon(Icon::House).on_select(()),
                        tab("Section", false).enabled(false).on_select(()),
                        tab("3D", false).on_select(()),
                    ))
                    .width(Length::Fixed(width));
                    host.sync_themed(&mut tree, Some(root), &view, &theme)
                        .unwrap();
                    let mut screen = fusuma::sumie::new(width, 120).unwrap();
                    let bounds = Rect::new(0, 0, width, 120);
                    tree.update(&screen, &theme, bounds);
                    tree.paint_frame(&mut screen, &theme, bounds).unwrap();
                    let plan = tree.semantics().find(|s| s.name == "Plan").unwrap();
                    let section = tree.semantics().find(|s| s.name == "Section").unwrap();
                    assert_eq!(plan.selected, Some(true));
                    assert_eq!(plan.icon, Some(Icon::House));
                    assert!(section.disabled);
                    for entry in [plan, section] {
                        let r = tree.rect(entry.id).unwrap();
                        assert!(
                            r.x >= 0 && r.right() <= width as i32,
                            "{name} {density_name}: {r:?}"
                        );
                    }
                    if let Ok(dir) = std::env::var("FUSUMA_TAB_BAR_PNG") {
                        let path = format!("{dir}/{name}-{mode}-{density_name}-{width}.png");
                        std::fs::write(path, fusuma::sumie::png(&screen).unwrap()).unwrap();
                    }
                }
            }
        }
    }
}
