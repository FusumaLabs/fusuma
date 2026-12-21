//! Composition for application-owned inspector properties.

use fusuma_ui::{Axis, BuildError, CrossAlign, Length, NodeId, Style, TextRole};

use super::{Children, Cx, View, ViewMarker, text};

/// A column of inspector property rows. The caller supplies a shared label width to each wide row.
///
/// # Example
/// ```
/// use fusuma::{property_grid, text};
/// let grid = property_grid((text("Empty"),));
/// assert_eq!(fusuma::doc::built::<(), _>(&grid).texts(), ["Empty"]);
/// ```
#[must_use]
pub fn property_grid<M: Clone, C: Children<M>>(rows: C) -> impl View<M> {
    TransactionalColumn {
        children: rows,
        style: Style::DEFAULT
            .width(Length::Fill(1))
            .align(CrossAlign::Stretch),
    }
}

/// A column whose initial mount either installs all children or removes the new subtree.
struct TransactionalColumn<C> {
    children: C,
    style: Style,
}

impl<C> ViewMarker for TransactionalColumn<C> {}
impl<M: Clone, C: Children<M>> View<M> for TransactionalColumn<C> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.column(parent, self.style)?;
        cx.tree.set_select_fx(node, None);
        let handlers = cx.msgs.len();
        let (shift, parts) = (cx.branch_shift, cx.parts);
        if let Err(error) = self.children.build_all(cx, node) {
            cx.tree.remove(node);
            cx.msgs.truncate(handlers);
            // Some Children implementations restore this context only on success.
            (cx.branch_shift, cx.parts) = (shift, parts);
            return Err(error);
        }
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_style(node, self.style);
        cx.tree.set_select_fx(node, None);
        self.children.rebuild_all(cx, node);
    }
}

/// One row: the editor is the direct, exact target of its label.
#[derive(Clone, Copy, Debug)]
struct Pair<'a, V> {
    label: &'a str,
    editor: V,
    width: u32,
    narrow: bool,
}

impl<V> ViewMarker for Pair<'_, V> {}
impl<M: Clone, V: View<M>> View<M> for Pair<'_, V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = cx.tree.labelled_stack(parent, self.axis(), self.style())?;
        let handlers = cx.msgs.len();
        let (shift, parts) = (cx.branch_shift, cx.parts);
        let result = (|| {
            let label = cx.tree.label(Some(node), self.label, TextRole::Caption)?;
            cx.tree.set_style(label, self.label_style());
            let editor = self.editor.build(cx, Some(node))?;
            cx.tree.set_labelled_stack(node, self.axis(), label, editor);
            Ok(node)
        })();
        if result.is_err() {
            cx.tree.remove(node);
            cx.msgs.truncate(handlers);
            (cx.branch_shift, cx.parts) = (shift, parts);
        }
        result
    }
    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.tree.is_labelled_stack(node) {
            cx.replace(self, node);
            return;
        }
        cx.tree.set_style(node, self.style());
        let Some(label) = cx.tree.first_child(node) else {
            cx.replace(self, node);
            return;
        };
        let Some(editor) = cx.tree.next_sibling(label) else {
            cx.replace(self, node);
            return;
        };
        if !cx.tree.is_label(label) {
            cx.replace(self, node);
            return;
        }
        cx.tree.set_text(label, self.label);
        cx.tree.set_style(label, self.label_style());
        let editor = cx.rebuild(&self.editor, editor);
        cx.tree.set_labelled_stack(node, self.axis(), label, editor);
    }
}
impl<V> Pair<'_, V> {
    fn axis(&self) -> Axis {
        if self.narrow { Axis::Column } else { Axis::Row }
    }
    fn style(&self) -> Style {
        Style::new()
            .width(Length::Fill(1))
            .gap(8)
            .align(CrossAlign::Center)
    }
    fn label_style(&self) -> Style {
        Style::new().width(if self.narrow {
            Length::Fill(1)
        } else {
            Length::Fixed(self.width)
        })
    }
}

/// An aligned property row. `narrow` is chosen by the app from the available panel width;
/// narrow rows stack the editor below the label. `label_width` is shared by all wide rows.
/// The application supplies the editor, all edit/validation state, and a visible explanation
/// such as "Read only", "Mixed", or a validation error. The label names the editor's root
/// node only; composite editors must provide their own names for individual focusable children.
///
/// # Example
/// ```
/// use fusuma::{property_row, text_field};
/// let view = property_row("Name", text_field("Ada"), 100, false, "");
/// assert!(fusuma::doc::built::<(), _>(&view).texts().contains(&"Name"));
/// ```
#[must_use]
pub fn property_row<'a, M: Clone + 'a, V: View<M> + 'a>(
    label: &'a str,
    editor: V,
    label_width: u32,
    narrow: bool,
    status: &'a str,
) -> impl View<M> + 'a {
    TransactionalColumn {
        children: (
            Pair {
                label,
                editor,
                width: label_width,
                narrow,
            },
            text(status).caption(),
        ),
        style: Style::DEFAULT.width(Length::Fill(1)).gap(2).padding(4),
    }
}
