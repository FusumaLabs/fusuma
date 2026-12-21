#![allow(clippy::unwrap_used)]
//! Themed dismissible alerts keep their named action and hit target through layout and theme changes.
use fusuma::render::{Point, Rect};
use fusuma::{Host, Tone, dismissible_alert};
use fusuma_ui::{CellMeasure, CrossAlign, Length, Pointer, Role, Style, Theme, Tree};

#[test]
fn alert_follows_themes_and_keeps_named_action_hittable() {
    let mut tree = Tree::<16>::new();
    let root = tree
        .column(
            None,
            Style::new()
                .width(Length::Fixed(240))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let mut host = Host::<u8, 8>::new();
    let view = dismissible_alert(Tone::Warning, "Title", "Body", 7);
    let bounds = Rect::new(0, 0, 240, 240);
    let mut custom = Theme::MATERIAL3;
    custom.spacing.md = 13;
    custom.spacing.xs = 9;
    let themes = [Theme::FUSUMA, Theme::MATERIAL3, custom, Theme::FUSUMA];
    let mut previous = None;
    for (index, theme) in themes.into_iter().enumerate() {
        let width = if index % 2 == 0 { 160 } else { 240 };
        tree.set_style(
            root,
            Style::new()
                .width(Length::Fixed(width))
                .align(CrossAlign::Stretch),
        );
        host.sync_themed(&mut tree, Some(root), &view, &theme)
            .unwrap();
        tree.update(&CellMeasure, &theme, bounds);
        let title = tree.semantics().find(|s| s.name == "Title").unwrap();
        let title_rect = tree.rect(title.id).unwrap();
        let body = tree.semantics().find(|s| s.name == "Body").unwrap();
        let body_rect = tree.rect(body.id).unwrap();
        assert_eq!(body_rect.y - title_rect.bottom(), theme.spacing.xs as i32);
        let action = tree.semantics().find(|s| s.name == "Dismiss").unwrap();
        assert_eq!(action.role, Role::Button);
        let id = action.id;
        let r = tree.rect(id).unwrap();
        if let Some(old) = previous {
            assert_eq!(id, old);
        }
        previous = Some(id);
        let alert = tree.first_child(root).unwrap();
        let a = tree.rect(alert).unwrap();
        assert_eq!(title_rect.x - a.x, theme.spacing.md as i32);
        assert!(r.x >= a.x && r.right() <= a.right() && r.y >= a.y && r.bottom() <= a.bottom());
        for p in [
            Point::new(r.x, r.y),
            Point::new(r.right() - 1, r.bottom() - 1),
            Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32),
        ] {
            tree.pointer(Pointer::Down(p));
            tree.pointer(Pointer::Up(p));
            tree.pointer(Pointer::Leave);
            let event = tree.pop_action().unwrap();
            assert_eq!(host.message(&tree, event), Some(7));
        }
        let min = theme
            .m3
            .map_or(0, |m| (m.size.touch_target * theme.m3_scale + 50) / 100);
        let extra = min.saturating_sub(r.w);
        let hit_right = r.x - (extra / 2) as i32 + (r.w + extra) as i32;
        if hit_right > r.right() {
            let expanded = Point::new(hit_right - 1, r.y + (r.h / 2) as i32);
            tree.pointer(Pointer::Down(expanded));
            tree.pointer(Pointer::Up(expanded));
            tree.pointer(Pointer::Leave);
            let event = tree.pop_action().unwrap();
            assert_eq!(host.message(&tree, event), Some(7));
        }
        let outside = Point::new(hit_right, r.y + (r.h / 2) as i32);
        tree.pointer(Pointer::Down(outside));
        tree.pointer(Pointer::Up(outside));
        tree.pointer(Pointer::Leave);
        assert!(tree.pop_action().is_none());
    }
}
