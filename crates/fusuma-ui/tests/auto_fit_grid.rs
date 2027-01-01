//! Opt-in auto-fit snapshots use actual toolkit placement, not only the count helper.
#![allow(clippy::unwrap_used)]

use fusuma_render::Rect;
use fusuma_ui::{AutoFitError, BuildError, CellMeasure, Length, Style, Theme, Tree};

#[test]
fn definite_auto_fit_uses_only_occupied_columns() {
    for (count, expected) in [
        (1, vec![(7, 11, 320, 20)]),
        (2, vec![(7, 11, 155, 20), (172, 11, 155, 20)]),
        (
            4,
            vec![
                (7, 11, 100, 20),
                (117, 11, 100, 20),
                (227, 11, 100, 20),
                (7, 41, 100, 20),
            ],
        ),
    ] {
        let mut tree = Tree::<12>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let grid = tree
            .grid_auto_fit(
                Some(root),
                100,
                8,
                count,
                Style::new().width(Length::Fixed(320)).gap(10),
            )
            .unwrap()
            .unwrap();
        let children: Vec<_> = (0..count)
            .map(|_| {
                tree.spacer(
                    Some(grid),
                    Style::new()
                        .width(Length::Fill(1))
                        .height(Length::Fixed(20)),
                )
                .unwrap()
            })
            .collect();
        tree.update(&CellMeasure, &Theme::CELLS, Rect::new(7, 11, 400, 200));
        for (child, (x, y, w, h)) in children.into_iter().zip(expected) {
            assert_eq!(tree.rect(child), Some(Rect::new(x, y, w, h)));
        }
    }
}

#[test]
fn auto_fit_counts_gaps_before_wrapping() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let grid = tree
        .grid_auto_fit(
            Some(root),
            100,
            8,
            3,
            Style::new().width(Length::Fixed(300)).gap(10),
        )
        .unwrap()
        .unwrap();
    let children: Vec<_> = (0..3)
        .map(|_| {
            tree.spacer(
                Some(grid),
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fixed(20)),
            )
            .unwrap()
        })
        .collect();
    tree.update(&CellMeasure, &Theme::CELLS, Rect::new(7, 11, 400, 200));
    for (id, rect) in children.into_iter().zip([
        Rect::new(7, 11, 145, 20),
        Rect::new(162, 11, 145, 20),
        Rect::new(7, 41, 145, 20),
    ]) {
        assert_eq!(tree.rect(id), Some(rect));
    }
}

#[test]
fn auto_fit_cap_limits_tracks_and_changes_wrapping() {
    let mut tree = Tree::<8>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let grid = tree
        .grid_auto_fit(
            Some(root),
            100,
            2,
            3,
            Style::new().width(Length::Fixed(320)).gap(10),
        )
        .unwrap()
        .unwrap();
    let children: Vec<_> = (0..3)
        .map(|_| {
            tree.spacer(
                Some(grid),
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fixed(20)),
            )
            .unwrap()
        })
        .collect();
    tree.update(&CellMeasure, &Theme::CELLS, Rect::new(7, 11, 400, 200));
    for (id, rect) in children.into_iter().zip([
        Rect::new(7, 11, 155, 20),
        Rect::new(172, 11, 155, 20),
        Rect::new(7, 41, 155, 20),
    ]) {
        assert_eq!(tree.rect(id), Some(rect));
    }
}

#[test]
fn auto_fit_rejects_indefinite_or_padded_styles_and_empty_adds_nothing() {
    let mut tree = Tree::<4>::new();
    assert_eq!(
        tree.grid_auto_fit(None, 100, 8, 1, Style::new()),
        Err(AutoFitError::UnsupportedStyle)
    );
    assert_eq!(
        tree.grid_auto_fit(None, 100, 8, 1, Style::new().width(Length::Fill(1))),
        Err(AutoFitError::UnsupportedStyle)
    );
    let fixed = Style::new().width(Length::Fixed(320));
    assert_eq!(
        tree.grid_auto_fit(None, 321, 8, 1, fixed),
        Err(AutoFitError::MinimumExceedsWidth)
    );
    assert_eq!(
        tree.grid_auto_fit(None, 100, 8, 1, fixed.padding(1)),
        Err(AutoFitError::UnsupportedStyle)
    );
    assert_eq!(tree.grid_auto_fit(None, 100, 8, 0, fixed), Ok(None));
    assert_eq!(tree.grid_auto_fit(None, 100, 0, 1, fixed), Ok(None));
    let root = tree.column(None, Style::new()).unwrap();
    let leaf = tree.spacer(Some(root), Style::new()).unwrap();
    assert_eq!(
        tree.grid_auto_fit(Some(leaf), 100, 8, 1, fixed),
        Err(AutoFitError::Build(BuildError::NotContainer))
    );
    // The usual builder remains unchanged, including its legacy zero-column policy.
    assert!(tree.grid(Some(root), 0, fixed).is_ok());

    #[cfg(not(feature = "alloc"))]
    {
        let mut full = Tree::<1>::new();
        let root = full.column(None, Style::new()).unwrap();
        assert_eq!(
            full.grid_auto_fit(Some(root), 100, 8, 1, fixed),
            Err(AutoFitError::Build(BuildError::Full))
        );
    }
}

#[cfg(feature = "box-model")]
#[test]
fn existing_grid_spans_remain_explicit() {
    let mut tree = Tree::<6>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let grid = tree
        .grid(
            Some(root),
            3,
            Style::new().width(Length::Fixed(320)).gap(10),
        )
        .unwrap();
    let spanning = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fill(1))
                .height(Length::Fixed(20))
                .span(2),
        )
        .unwrap();
    let next = tree
        .spacer(
            Some(grid),
            Style::new()
                .width(Length::Fill(1))
                .height(Length::Fixed(20)),
        )
        .unwrap();
    tree.update(&CellMeasure, &Theme::CELLS, Rect::new(7, 11, 400, 200));
    assert_eq!(tree.rect(spanning), Some(Rect::new(7, 11, 210, 20)));
    assert_eq!(tree.rect(next), Some(Rect::new(227, 11, 100, 20)));
}

#[cfg(feature = "box-model")]
#[test]
fn auto_fit_rejects_width_changing_box_styles() {
    let mut tree = Tree::<4>::new();
    let fixed = Style::new().width(Length::Fixed(320));
    for style in [
        fixed.min_size(1, 0),
        fixed.max_size(300, 0),
        fixed.shrink(1),
        fixed.basis(1),
        fixed.dense(true),
        fixed.padding_sides(1, 0, 0, 0),
    ] {
        assert_eq!(
            tree.grid_auto_fit(None, 100, 8, 1, style),
            Err(AutoFitError::UnsupportedStyle)
        );
    }
}
