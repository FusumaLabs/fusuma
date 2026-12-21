//! A labelled stack lays out like an ordinary stack and only associates its exact target.
use fusuma_render::Rect;
use fusuma_ui::{Axis, Style, TextRole, Theme, Tree};

#[test]
fn a_labelled_row_has_the_same_geometry_as_an_ordinary_row() {
    let mut ordinary = Tree::<8>::new();
    let mut labelled = Tree::<8>::new();
    let style = Style::new().gap(8).padding(4);
    let a = ordinary.row(None, style).unwrap();
    let b = labelled.labelled_stack(None, Axis::Row, style).unwrap();
    let a_label = ordinary.label(Some(a), "Width", TextRole::Caption).unwrap();
    let a_field = ordinary.text_input(Some(a), "2.5").unwrap();
    let b_label = labelled.label(Some(b), "Width", TextRole::Caption).unwrap();
    let b_field = labelled.text_input(Some(b), "2.5").unwrap();
    assert!(labelled.set_labelled_stack(b, Axis::Row, b_label, b_field));
    let renderer: sumie::Rgba = sumie::new(300, 100).unwrap();
    let bounds = Rect::new(0, 0, 300, 100);
    ordinary.update(&renderer, &Theme::DARK, bounds);
    labelled.update(&renderer, &Theme::DARK, bounds);
    assert_eq!(ordinary.rect(a), labelled.rect(b));
    assert_eq!(ordinary.rect(a_label), labelled.rect(b_label));
    assert_eq!(ordinary.rect(a_field), labelled.rect(b_field));
    assert!(ordinary.focus(a_field));
    assert!(labelled.focus(b_field));
    assert!(labelled.semantic(b_field).unwrap().focused);
}

#[test]
fn splitter_in_a_labelled_column_matches_an_ordinary_column() {
    let mut ordinary = Tree::<8>::new();
    let mut labelled = Tree::<8>::new();
    let style = Style::new().gap(4);
    let a = ordinary.column(None, style).unwrap();
    let b = labelled.labelled_stack(None, Axis::Column, style).unwrap();
    ordinary.label(Some(a), "Width", TextRole::Caption).unwrap();
    let a_split = ordinary.splitter(Some(a), 500).unwrap();
    let b_label = labelled.label(Some(b), "Width", TextRole::Caption).unwrap();
    let b_split = labelled.splitter(Some(b), 500).unwrap();
    assert!(labelled.set_labelled_stack(b, Axis::Column, b_label, b_split));
    let renderer: sumie::Rgba = sumie::new(300, 100).unwrap();
    let bounds = Rect::new(0, 0, 300, 100);
    ordinary.update(&renderer, &Theme::DARK, bounds);
    labelled.update(&renderer, &Theme::DARK, bounds);
    assert_eq!(ordinary.rect(a_split), labelled.rect(b_split));
}
