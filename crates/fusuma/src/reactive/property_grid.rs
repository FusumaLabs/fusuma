//! Composition for application-owned inspector properties.

use core::fmt::Write;

use fusuma_ui::{Axis, BuildError, CrossAlign, Length, NodeId, SmallText, Style, TextRole};

use super::leaf::{FmtText, text_fmt};
use super::{Children, Cx, View, ViewMarker, button, text};

/// A proposed value for an application-owned property, identified by its stable key.
///
/// An editor can put this in its message; the application chooses the current
/// property by `id` and calls [`PropertyEdit::apply_to`] in its update. The proposal
/// is not itself a committed value. IDs and their lifetime belong to the application.
///
/// This adapter only guards the supplied state slot. It does not prevent an editor
/// from changing its transient widget state, enforce read-only, validate raw text,
/// associate an error with accessibility, or provide a multi-property transaction.
/// The application must rebuild its controlled view after accepting or rejecting an
/// edit; a control may retain a transient value while it is actively being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertyEdit<T> {
    /// Application-owned stable property identity, not a row index.
    pub id: u32,
    /// The proposed, not yet committed, typed value.
    pub value: T,
}

/// A proposal that could not be applied to the supplied property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckedEditError<T, E> {
    /// The target key did not match; validation was not called.
    WrongProperty(PropertyEdit<T>),
    /// Validation rejected the proposal. Both the proposal and reason are returned.
    Rejected {
        /// The unchanged proposal, which the app may retain or inspect.
        edit: PropertyEdit<T>,
        /// The application's validation error.
        error: E,
    },
}

impl<T> PropertyEdit<T> {
    /// A typed proposal for `id`.
    #[must_use]
    pub const fn new(id: u32, value: T) -> Self {
        Self { id, value }
    }

    /// Applies this proposal only when `id` matches and `validate` accepts it.
    ///
    /// The validator receives the current and proposed values, in that order. On
    /// either error, this method does not assign to `current`, and returns the
    /// original proposal. The caller must pass the key and slot of the same live
    /// property, and is responsible for stale revisions and validator side effects.
    ///
    /// # Errors
    /// Returns [`CheckedEditError::WrongProperty`] for a mismatched key, without
    /// invoking `validate`, or [`CheckedEditError::Rejected`] with its error.
    ///
    /// # Example
    /// ```
    /// use fusuma::{CheckedEditError, PropertyEdit};
    /// let mut opacity = 500_u16;
    /// let edit = PropertyEdit::new(70000, 1100);
    /// let result = edit.apply_to(70000, &mut opacity, |_, next| {
    ///     if *next <= 1000 { Ok(()) } else { Err("out of range") }
    /// });
    /// assert_eq!(opacity, 500);
    /// assert_eq!(result, Err(CheckedEditError::Rejected { edit, error: "out of range" }));
    /// ```
    pub fn apply_to<E>(
        self,
        id: u32,
        current: &mut T,
        validate: impl FnOnce(&T, &T) -> Result<(), E>,
    ) -> Result<(), CheckedEditError<T, E>> {
        if self.id != id {
            return Err(CheckedEditError::WrongProperty(self));
        }
        if let Err(error) = validate(current, &self.value) {
            return Err(CheckedEditError::Rejected { edit: self, error });
        }
        *current = self.value;
        Ok(())
    }
}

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
    keep_error: bool,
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
        if !self.keep_error {
            cx.tree.set_labelled_stack_error(node, None);
        }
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
/// The application supplies the editor and owns its edit state. For a static value,
/// use [`property_read_only`]; for a mixed boolean, use [`property_boolean`]; for a
/// text input with an accessible validation error, use [`property_validated_text`].
/// [`PropertyEdit`] can help check typed proposals before changing application state.
/// The label names the editor's root node only; composite editors must name individual
/// focusable children. Compose separate text if an informational caption is needed.
///
/// # Migration
/// The former fifth `status` argument has been removed. Use the typed row APIs
/// above for actual read-only, mixed, or validation state; a decorative string
/// never enforced or exposed those states to assistive technology.
///
/// # Example
/// ```
/// use fusuma::{property_row, text_field};
/// let view = property_row("Name", text_field("Ada"), 100, false);
/// assert!(fusuma::doc::built::<(), _>(&view).texts().contains(&"Name"));
/// ```
#[must_use]
pub fn property_row<'a, M: Clone + 'a, V: View<M> + 'a>(
    label: &'a str,
    editor: V,
    label_width: u32,
    narrow: bool,
) -> impl View<M> + 'a {
    TransactionalColumn {
        children: (
            Pair {
                label,
                editor,
                width: label_width,
                narrow,
                keep_error: false,
            },
            // Reserve the error slot so a later validated rebuild can expose an
            // error even when the fixed-capacity tree is otherwise full.
            text("").caption(),
        ),
        style: Style::DEFAULT.width(Length::Fill(1)).gap(2).padding(4),
    }
}

/// A controlled text-field property with a structurally associated validation error.
///
/// `error` is application-owned validation state: `Some` marks the text field invalid
/// and links it to the visible message in accessibility bridges; `None` clears it.
/// Supply a meaningful nonempty, localized explanation. This reports validation; it
/// does not validate, reject edits, or commit a value. The field sends proposals through
/// its usual `on_input` handler. The app must rebuild with its current value and error.
/// Only this exact text field is marked, never a composite editor or a decorative status.
///
/// # Example
/// ```
/// use fusuma::{property_validated_text, text_field};
///
/// #[derive(Clone)]
/// enum Msg { WidthEdited(String) }
/// fn width_edited(value: &str) -> Msg { Msg::WidthEdited(value.to_owned()) }
///
/// // The application owns the text and recomputes its error after each proposal.
/// let width = "-2";
/// let error = match width.parse::<u32>() {
///     Ok(n) if n > 0 => None,
///     _ => Some("Enter a positive whole number"),
/// };
/// let row = property_validated_text(
///     "Width", text_field(width).on_input(width_edited), 100, false, error,
/// );
/// assert_eq!(error, Some("Enter a positive whole number"));
/// # let _ = row;
/// ```
#[must_use]
pub fn property_validated_text<'a, M: Clone + 'a>(
    label: &'a str,
    editor: super::TextField<'a, M>,
    label_width: u32,
    narrow: bool,
    error: Option<&'a str>,
) -> impl View<M> + 'a {
    ValidatedText {
        label,
        editor,
        label_width,
        narrow,
        error,
    }
}

struct ValidatedText<'a, M> {
    label: &'a str,
    editor: super::TextField<'a, M>,
    label_width: u32,
    narrow: bool,
    error: Option<&'a str>,
}
impl<M> ViewMarker for ValidatedText<'_, M> {}
impl<'a, M: Clone> ValidatedText<'a, M> {
    fn inner(&self) -> impl View<M> + '_ {
        TransactionalColumn {
            children: (
                Pair {
                    label: self.label,
                    editor: self.editor.clone(),
                    width: self.label_width,
                    narrow: self.narrow,
                    keep_error: true,
                },
                text(self.error.unwrap_or("")).caption(),
            ),
            style: Style::DEFAULT.width(Length::Fill(1)).gap(2).padding(4),
        }
    }

    fn link<const N: usize>(&self, tree: &mut fusuma_ui::Tree<N>, node: NodeId) {
        if let Some(pair) = tree.first_child(node) {
            let error = self.error.and_then(|_| tree.next_sibling(pair));
            tree.set_labelled_stack_error(pair, error);
        }
    }
}
impl<M: Clone> View<M> for ValidatedText<'_, M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.inner().build(cx, parent)?;
        self.link(cx.tree, node);
        Ok(node)
    }
    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        // TextField's generic rebuild does not check kind: never apply validation to a
        // previous row's button, composite editor, named node, or gesture-bearing node.
        let editor = cx
            .tree
            .first_child(node)
            .and_then(|pair| cx.tree.first_child(pair))
            .and_then(|label| cx.tree.next_sibling(label));
        if !editor.and_then(|id| cx.tree.semantic(id)).is_some_and(|s| {
            s.role == fusuma_ui::Role::TextField && s.app_id.is_none() && !s.gestures
        }) {
            cx.replace(self, node);
            return;
        }
        self.inner().rebuild(cx, node);
        self.link(cx.tree, node);
    }
}

/// An aligned, non-editable property value formatted from a typed value.
///
/// The application owns the value and supplies it again when it changes. The value
/// is rendered as ordinary static text, not a disabled text field; this row sends no
/// edit messages and is not a keyboard focus stop. It has no selection or copy
/// affordance. `label_width` and `narrow` have the same meaning as in [`property_row`].
///
/// Formatting uses the fixed-size [`fusuma_ui::SmallText`] buffer and truncates at
/// a UTF-8 character boundary when the formatted value exceeds [`fusuma_ui::TEXT_CAP`]
/// bytes. As with [`text_fmt`], an error returned by a `Display` implementation stops
/// formatting. The caller should choose an appropriate display form, including units.
/// The row does not implement mixed values or validation semantics.
///
/// # Example
/// ```
/// use fusuma::property_read_only;
/// let row = property_read_only::<(), _>("Count", 42_u32, 100, false);
/// # let _ = row;
/// ```
#[must_use]
pub fn property_read_only<'a, M: Clone + 'a, T: core::fmt::Display + 'a>(
    label: &'a str,
    value: T,
    label_width: u32,
    narrow: bool,
) -> impl View<M> + 'a {
    let value = ReadOnlyText(text_fmt(format_args!("{value}")));
    property_row(label, value, label_width, narrow)
}

/// Static text that will not reuse a foreign interactive or gesture-bearing node.
struct ReadOnlyText(FmtText);

impl ViewMarker for ReadOnlyText {}
impl<M: Clone> View<M> for ReadOnlyText {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        self.0.build(cx, parent)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.tree.is_label(node)
            || !cx
                .tree
                .semantic(node)
                .is_some_and(|s| !s.gestures && s.app_id.is_none())
        {
            cx.replace(self, node);
            return;
        }
        // A previous static value may have carried its own style or disabled state.
        cx.tree.set_enabled(node, true);
        cx.tree.set_style(node, Style::DEFAULT);
        cx.tree.set_class(node, 0);
        self.0.rebuild(cx, node);
    }
}

/// The application-owned value of a boolean property across a non-empty selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyBoolean {
    /// Every selected item has this value, including `false`.
    Uniform(bool),
    /// Selected items have different values.
    Mixed,
}

impl PropertyBoolean {
    /// Computes the value of a selection without allocating. An empty selection
    /// is `None`, not a mixed value or `Uniform(false)`.
    #[must_use]
    pub fn from_values(values: &[bool]) -> Option<Self> {
        let (&first, rest) = values.split_first()?;
        Some(if rest.iter().all(|&value| value == first) {
            Self::Uniform(first)
        } else {
            Self::Mixed
        })
    }

    const fn description(self) -> &'static str {
        match self {
            Self::Uniform(true) => "On",
            Self::Uniform(false) => "Off",
            Self::Mixed => "Multiple values",
        }
    }
}

/// A controlled boolean property across multiple selected items.
///
/// The row displays `On`, `Off`, or `Multiple values`; mixed is not represented as
/// an unchecked checkbox. The two explicitly named buttons request setting all
/// items on or off. Focusing, viewing, or rebuilding the row sends no message.
/// `set_on` and `set_off` are application messages (typically checked proposals
/// carrying a stable property ID); the application validates and applies them and
/// supplies the resulting state. This view does not mutate or atomically update
/// the selected items. An empty selection should not be rendered as `Mixed`.
///
/// This is a pair of ordinary buttons, not a tri-state checkbox: assistive tools
/// receive the visible state text and individually named actions, not
/// `aria-checked="mixed"`. The state and action words are currently fixed English.
/// Action names include the property label, are stored in [`SmallText`], and are
/// truncated at [`fusuma_ui::TEXT_CAP`] bytes. `label_width` and `narrow` are as
/// in [`property_row`].
///
/// # Example
/// ```
/// use fusuma::{PropertyBoolean, property_boolean};
/// #[derive(Clone)]
/// enum Msg { SetVisible(bool) }
/// let row = property_boolean("Visible", PropertyBoolean::Mixed,
///     Msg::SetVisible(true), Msg::SetVisible(false), 100, false);
/// # let _ = row;
/// ```
#[must_use]
pub fn property_boolean<'a, M: Clone + 'a>(
    label: &'a str,
    state: PropertyBoolean,
    set_on: M,
    set_off: M,
    label_width: u32,
    narrow: bool,
) -> impl View<M> + 'a {
    let mut on_name = SmallText::EMPTY;
    let mut off_name = SmallText::EMPTY;
    let _ = write!(on_name, "Set all on: {label}");
    let _ = write!(off_name, "Set all off: {label}");
    property_row(
        label,
        BooleanControls {
            state,
            set_on,
            set_off,
            on_name,
            off_name,
        },
        label_width,
        narrow,
    )
}

/// The stable group containing the current state and the two explicit requests.
struct BooleanControls<M> {
    state: PropertyBoolean,
    set_on: M,
    set_off: M,
    on_name: SmallText,
    off_name: SmallText,
}

impl<M: Clone> BooleanControls<M> {
    fn parts(&self) -> impl Children<M> + '_ {
        (
            text(self.state.description()),
            button(self.on_name.as_str()).on_press(self.set_on.clone()),
            button(self.off_name.as_str()).on_press(self.set_off.clone()),
        )
    }

    fn style() -> Style {
        Style::DEFAULT
            .width(Length::Fill(1))
            .align(CrossAlign::Stretch)
            .gap(4)
    }
}

impl<M> ViewMarker for BooleanControls<M> {}
impl<M: Clone> View<M> for BooleanControls<M> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        TransactionalColumn {
            children: self.parts(),
            style: Self::style(),
        }
        .build(cx, parent)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let valid_group = cx.tree.is_column(node)
            && cx
                .tree
                .semantic(node)
                .is_some_and(|s| !s.gestures && s.app_id.is_none());
        let first = cx.tree.first_child(node);
        let second = first.and_then(|id| cx.tree.next_sibling(id));
        let third = second.and_then(|id| cx.tree.next_sibling(id));
        let clean = |id| {
            cx.tree
                .semantic(id)
                .is_some_and(|s| !s.gestures && s.app_id.is_none() && s.accessible_label.is_empty())
        };
        let valid_children = match (first, second, third) {
            (Some(a), Some(b), Some(c)) => {
                cx.tree.is_label(a)
                    && cx.tree.is_button(b)
                    && cx.tree.is_button(c)
                    && cx.tree.next_sibling(c).is_none()
                    && clean(a)
                    && clean(b)
                    && clean(c)
            }
            _ => false,
        };
        if !valid_group || !valid_children {
            cx.replace(self, node);
            return;
        }
        // Clear presentation left by a foreign view before reusing its nodes.
        cx.tree.set_enabled(node, true);
        cx.tree.set_class(node, 0);
        for child in [first, second, third].into_iter().flatten() {
            cx.tree.set_enabled(child, true);
            cx.tree.set_style(child, Style::DEFAULT);
            cx.tree.set_class(child, 0);
        }
        TransactionalColumn {
            children: self.parts(),
            style: Self::style(),
        }
        .rebuild(cx, node);
    }
}
