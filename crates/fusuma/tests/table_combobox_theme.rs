#![allow(clippy::unwrap_used)]
//! Table and combobox dimensions track the active theme while retaining their data and state.
use fusuma::render::{Point, Rect};
use fusuma::{Host, View, combobox, lazy, table};
use fusuma_ui::{CellMeasure, Density, Length, Pointer, Role, Style, Theme, Tree};

const BOUNDS: Rect = Rect::new(0, 0, 800, 800);
const HEAD: [&str; 2] = ["Name", "Qty"];
const ROW: [&str; 2] = ["Bolt", "5"];
const ROWS: [&[&str]; 1] = [&ROW];
const OPTIONS: [&str; 2] = ["Berlin", "Bergen"];
fn typed(_: &str) -> u32 {
    99
}
fn pick(i: usize) -> u32 {
    i as u32
}

fn themes() -> [Theme; 6] {
    let mut custom = Theme::FUSUMA;
    custom.spacing.xs = 3;
    custom.spacing.sm = 7;
    custom.spacing.md = 13;
    [
        custom,
        Theme::MATERIAL3,
        Theme::MATERIAL3.scaled(200),
        custom.with_density(Density::Compact),
        Theme::CELLS,
        custom,
    ]
}

fn check_table<V: View<()>>(view: &V) {
    let mut tree = Tree::<24>::new();
    let root = tree
        .column(None, Style::new().width(Length::Fixed(500)))
        .unwrap();
    let mut host = Host::<(), 4>::new();
    let mut identity = None;
    for theme in themes() {
        host.sync_themed(&mut tree, Some(root), view, &theme)
            .unwrap();
        tree.update(&CellMeasure, &theme, BOUNDS);
        let grid = tree.first_child(root).unwrap();
        let cell = tree.first_child(grid).unwrap();
        let label = tree.first_child(cell).unwrap();
        if let Some(old) = identity {
            assert_eq!(old, (grid, cell, label));
        }
        identity = Some((grid, cell, label));
        assert_eq!(
            tree.rect(label).unwrap().x - tree.rect(cell).unwrap().x,
            theme.pad_sm() as i32
        );
        assert_eq!(tree.children(grid).count(), 4);
        assert!(tree.semantics().any(|s| s.name == "Bolt"));
    }
}

#[test]
fn table_cells_follow_theme_and_preserve_grid() {
    check_table(&table(&HEAD, &ROWS));
    check_table(&lazy(&0, || table(&HEAD, &ROWS)));
}

fn check_combo<V: View<u32>>(view: &V) {
    let mut tree = Tree::<32>::new();
    let root = tree
        .column(None, Style::new().width(Length::Fixed(300)))
        .unwrap();
    let mut host = Host::<u32, 8>::new();
    let mut identity = None;
    for theme in themes() {
        host.sync_themed(&mut tree, Some(root), view, &theme)
            .unwrap();
        tree.update(&CellMeasure, &theme, BOUNDS);
        let group = tree.first_child(root).unwrap();
        let field = tree.first_child(group).unwrap();
        let list = tree.next_sibling(field).unwrap();
        let first = tree.first_child(list).unwrap();
        let second = tree.next_sibling(first).unwrap();
        let empty = tree.next_sibling(second).unwrap();
        if let Some(old) = identity {
            assert_eq!(old, (group, field, list, first, second));
        }
        identity = Some((group, field, list, first, second));
        assert!(tree.is_hidden(empty));
        assert_eq!(tree.semantic(field).unwrap().role, Role::TextField);
        let f = tree.rect(field).unwrap();
        let l = tree.rect(list).unwrap();
        let a = tree.rect(first).unwrap();
        let b = tree.rect(second).unwrap();
        let gap = theme.component_spacing().xs as i32;
        assert_eq!(l.y - f.bottom(), gap);
        assert_eq!(b.y - a.bottom(), gap);
        assert!(tree.focus(field));
        let p = Point::new(b.x + (b.w / 2) as i32, b.y + (b.h / 2) as i32);
        tree.pointer(Pointer::Down(p));
        tree.pointer(Pointer::Up(p));
        tree.pointer(Pointer::Leave);
        let event = tree.pop_action().unwrap();
        assert_eq!(host.message(&tree, event), Some(1));
    }
}

#[test]
fn combobox_spacing_hidden_slots_and_actions_survive_theme_switch() {
    check_combo(&combobox("be", "City", typed, &OPTIONS, pick));
    check_combo(&lazy(&0, || combobox("be", "City", typed, &OPTIONS, pick)));
}
