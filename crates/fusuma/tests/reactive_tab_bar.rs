#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Grouped tabs reuse the existing tab and keyed view; identities belong to the caller, not an index.

use fusuma::{Host, Icon, Length, Pointer, Style, Theme, Tree, View, each, tab, tab_bar};
use fusuma_render::{Point, Rect};

#[derive(Clone, Copy)]
struct Item {
    id: u32,
    label: &'static str,
    enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Pick(u32),
}

fn tabs(items: &[Item], selected: u32) -> impl View<Msg> + use<'_> {
    tab_bar((each(
        items,
        |item| item.id,
        move |item: &Item| {
            tab(item.label, selected == item.id)
                .icon(Icon::House)
                .enabled(item.enabled)
                .on_select(Msg::Pick(item.id))
        },
    ),))
    .width(Length::Fixed(300))
}

fn frame(tree: &mut Tree<24>, r: &mut sumie::Rgba) {
    let bounds = Rect::new(0, 0, 320, 120);
    tree.update(r, &Theme::FUSUMA, bounds);
    tree.paint_frame(r, &Theme::FUSUMA, bounds).unwrap();
}

#[test]
fn regression_tabs_keep_identity_and_disabled_state_after_reorder() {
    let mut tree = Tree::<24>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let mut host = Host::<Msg, 16>::new();
    let mut r = sumie::new(320, 120).unwrap();
    let items = [
        Item {
            id: 70001,
            label: "Plan",
            enabled: true,
        },
        Item {
            id: 42,
            label: "Elevation",
            enabled: false,
        },
        Item {
            id: 9,
            label: "Volume",
            enabled: true,
        },
    ];
    host.sync(&mut tree, Some(root), &tabs(&items, 70001))
        .unwrap();
    frame(&mut tree, &mut r);
    let find = |tree: &Tree<24>, name| tree.semantics().find(|s| s.name == name).unwrap().id;
    let plan = find(&tree, "Plan");
    let elevation = find(&tree, "Elevation");
    let volume = find(&tree, "Volume");
    assert_eq!(tree.icon_of(plan), Some(Icon::House));
    assert!(tree.is_disabled(elevation));
    assert!(!tree.is_disabled(plan));
    assert!(tree.focus(plan));
    let reordered = [items[2], items[1], items[0]];
    host.sync(&mut tree, Some(root), &tabs(&reordered, 70001))
        .unwrap();
    frame(&mut tree, &mut r);
    assert_eq!(find(&tree, "Plan"), plan);
    assert_eq!(find(&tree, "Elevation"), elevation);
    assert_eq!(find(&tree, "Volume"), volume);
    assert_eq!(tree.focused(), Some(plan));
    assert!(tree.is_checked(plan));
    assert!(!tree.is_checked(volume));
    let allocations = allocation_counter::measure(|| {
        host.sync(&mut tree, Some(root), &tabs(&reordered, 70001))
            .unwrap();
    });
    assert_eq!(
        allocations.count_total, 0,
        "an unchanged keyed tab bar stays allocation-free"
    );
    let bounds = Rect::new(0, 0, 320, 120);
    tree.update(&r, &Theme::FUSUMA, bounds);
    assert_eq!(
        tree.paint_frame(&mut r, &Theme::FUSUMA, bounds).unwrap(),
        None
    );

    let rect = tree.rect(elevation).unwrap();
    let p = Point::new(rect.x + (rect.w / 2) as i32, rect.y + (rect.h / 2) as i32);
    tree.pointer(Pointer::Down(p));
    tree.pointer(Pointer::Up(p));
    assert_eq!(tree.pop_action(), None, "disabled tab sends no selection");
    assert!(tree.is_checked(plan));

    let mut enabled = reordered;
    enabled[1].enabled = true;
    host.sync(&mut tree, Some(root), &tabs(&enabled, 70001))
        .unwrap();
    frame(&mut tree, &mut r);
    assert_eq!(find(&tree, "Elevation"), elevation);
    assert!(!tree.is_disabled(elevation));
    tree.pointer(Pointer::Down(p));
    tree.pointer(Pointer::Up(p));
    let action = tree.pop_action().unwrap();
    assert_eq!(host.message(&tree, action), Some(Msg::Pick(42)));
    // The existing primitive optimistically checks on activation. A host that rejects a request
    // must rebuild with its unchanged controlled value and get its original selection back.
    host.sync(&mut tree, Some(root), &tabs(&enabled, 70001))
        .unwrap();
    frame(&mut tree, &mut r);
    assert!(tree.is_checked(plan));
    assert!(!tree.is_checked(elevation));
    host.sync(&mut tree, Some(root), &tabs(&enabled, 42))
        .unwrap();
    frame(&mut tree, &mut r);
    assert!(!tree.is_checked(plan));
    assert!(tree.is_checked(elevation));
}
